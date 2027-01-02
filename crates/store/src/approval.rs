// Decides: rights, start
//! Read the queues on both sides of the publication, in its own transaction.
use std::collections::{BTreeMap, BTreeSet};

use orchard_core::merging::confirmed::{Next, Step};
use sqlx::{Connection, Result, Row, SqliteConnection};

use crate::{
    ActionProgress, ApprovalLinks, ArtifactView, OfKind, ReviewAt, RuleHere, SendingView, Store,
    ToCreate, ToStart, beforehand, confirmed_actions, wishes,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReviewAction {
    Read,
    Reply,
    Repair,
}

pub struct ReviewRule {
    pub task: String,
    pub action: ReviewAction,
    pub identity: String,
    pub armed: bool,
}

impl Store {
    pub async fn reviews_after_move(&self, space: &str, artifact: &str) -> Result<Vec<ReviewRule>> {
        review_rules(&mut *self.0.begin().await?, space, artifact, None, true).await
    }

    pub async fn reviews_after_accepting(
        &self,
        space: &str,
        artifact: &str,
        result: &str,
    ) -> Result<Vec<ReviewRule>> {
        review_rules(
            &mut *self.0.begin().await?,
            space,
            artifact,
            Some(result),
            false,
        )
        .await
    }
}

// Count each grant even if the draft is no longer eligible. As with action rules,
// a future request can be covered before there is a conversation to act on.
async fn review_rules(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    accepting: Option<&str>,
    after_move: bool,
) -> Result<Vec<ReviewRule>> {
    use crate::needs_person::{About, held};
    use ReviewAction::*;
    use orchard_core::needs_person::Action;
    let rows=sqlx::query(concat!(
        "SELECT a.task,a.number,a.builder,a.answer,a.starts_with,s.id,s.commit_id,
         EXISTS(SELECT 1 FROM repair_rights WHERE number=a.number) repair,
         a.starts>(SELECT count(*) FROM review_batches b WHERE b.allowed_by=a.number) reads,
         s.state='opened' AND s.stood='open' AND s.as_sent AND s.verified AND s.is_draft AND s.by_us
         AND NOT s.let_be AND s.unsure_since IS NULL AND EXISTS (
             SELECT 1 FROM artifacts d JOIN kind_yes y ON y.space=d.space AND y.number=a.kind_yes
             WHERE d.space=s.space AND d.id=s.artifact AND d.version=s.commit_id AND NOT d.gone
             AND d.kind=y.kind AND d.digest=y.digest AND y.ended_at IS NULL
             AND d.fields->>'state'='open' AND d.fields->>'draft'=1)
         AND EXISTS (SELECT 1 FROM beforehand f JOIN beforehand_phases h ON h.number=f.number
             JOIN accounts payer ON payer.space=f.space AND payer.id=coalesce(h.agent,f.account)
             JOIN plans plan ON plan.space=f.space AND plan.task=f.task AND plan.version=f.plan AND plan.done IS NULL
             WHERE f.number=a.starts_with AND f.ended IS NULL AND h.phase=a.builder AND NOT h.retired
             AND h.request_stop IS NULL AND ",crate::beforehand::confirmed_sign_in!(
                "payer","iif(h.agent IS NULL,f.signed_in,h.person)","a.sign_outs","a.known_as"
             ),")
         AND a.overrides=(SELECT coalesce(max(number),0) FROM kind_overrides
             WHERE space=a.space AND kind='orchard/pull-request')
         AND NOT EXISTS(SELECT 1 FROM kind_overrides WHERE space=a.space AND kind='orchard/pull-request'
             AND number=a.overrides AND ended_at>=a.at)
         AND EXISTS (SELECT 1 FROM results r WHERE r.space=a.space AND r.phase=a.builder
             AND r.publication=a.publication AND r.files=s.files AND NOT r.superseded
             AND (r.decision='accepted' OR r.id=?3 AND r.decision IS NULL))
         AND EXISTS (SELECT 1 FROM artifact_links l WHERE l.space=s.space AND l.artifact=s.artifact
             AND l.task=a.task AND l.confirmed AND l.ended IS NULL)
         AND NOT EXISTS (SELECT 1 FROM artifact_links l WHERE l.space=s.space AND l.artifact=s.artifact
             AND l.task=a.task AND l.ended IS NOT NULL) AS current
         FROM review_rights a JOIN sendings s ON s.space=a.space AND s.task=a.task AND s.by_design=a.draft
         WHERE a.space=?1 AND s.artifact=?2 AND s.later IS NULL AND a.ended IS NULL
         ORDER BY a.number,s.id"
    )).bind(space).bind(artifact).bind(accepting).fetch_all(&mut *tx).await?;
    let mut rules = vec![];
    let placed = after_move
        || rows.is_empty()
        || crate::artifacts::place_rest_in(tx, space, artifact)
            .await?
            .is_none();
    for row in rows {
        let task: String = row.try_get("task")?;
        let builder: &str = row.try_get("builder")?;
        let sending: &str = row.try_get("id")?;
        let head: &str = row.try_get("commit_id")?;
        let number: i64 = row.try_get("number")?;
        let starts: i64 = row.try_get("starts_with")?;
        let (_, work) = crate::holds::work_when(tx, space, artifact, head, accepting).await?;
        let preview = work
            .as_ref()
            .filter(|(_, id)| Some(id.as_str()) == accepting);
        let current = placed
            && row.try_get::<bool, _>("current")?
            && work.as_ref().is_some_and(|(id, _)| id == sending)
            && (accepting.is_none() || preview.is_some())
            && !crate::review_requests::changing_after(tx, space, artifact, preview).await?
            && crate::draft_rights::view(tx, space, &task)
                .await?
                .is_some_and(|d| d.reviews.is_some());
        let start = current
            && held(tx, space, Action::Start, About::Phase(builder))
                .await?
                .is_none();
        let mut add = |action: ReviewAction, armed| {
            rules.push(ReviewRule {
                task: task.clone(),
                action,
                armed,
                identity: format!("{artifact}@{head}@reviews{number}@{sending}"),
            })
        };
        add(Read, start && row.try_get("reads")?);
        if row.try_get("answer")? {
            add(
                Reply,
                current
                    && held(
                        tx,
                        space,
                        Action::Answer,
                        About::Artifact {
                            artifact,
                            task: &task,
                        },
                    )
                    .await?
                    .is_none(),
            );
        }
        if row.try_get("repair")? {
            use crate::review_requests::{Permission, Scope, standing};
            let left = start
                && standing(tx, space, Scope::Grant(number)).await? == Permission::Live
                && beforehand::read(tx, space, Some(&task))
                    .await?
                    .get(&task)
                    .is_some_and(|yes| {
                        yes.number == starts
                            && yes.ended.is_none()
                            && yes.on(builder).may_spend
                            && yes.begun.iter().any(|p| {
                                p.id == builder
                                    && p.is_change
                                    && !p.unidentified
                                    && p.used < yes.tries
                            })
                    });
            add(Repair, left);
        }
    }
    Ok(rules)
}

pub struct AtApproval {
    pub artifact: ArtifactView,
    pub lines: BTreeSet<String>,
    pub rules: ApprovalRules,
    pub progress: Option<ActionProgress>,
    pub confirmed: Option<(i64, Step, bool)>,
}

/// A rule as written, before resolving its type, place, action or scope.
pub struct StoredRule {
    pub task: String,
    pub number: i64,
    pub action: String,
    pub place: Option<String>,
    pub identity: String,
    pub owner_only: bool,
}

pub enum RuleOutcome<T> {
    OnCard(T),
    OwnerOnly,
    Impossible,
}

#[derive(Default)]
pub struct ApprovalRules {
    pub stored: Vec<StoredRule>,
    pub reviews: Vec<ReviewRule>,
    pub effective: Vec<RuleHere>,
    merged: bool,
}

impl Store {
    pub async fn approval_rules(
        &self,
        space: &str,
        there: &ArtifactView,
        kind: Option<&crate::OfKind>,
        now: i64,
    ) -> Result<ApprovalRules> {
        ApprovalRules::read(&mut *self.0.begin().await?, space, there, kind, now).await
    }
}

impl ApprovalRules {
    pub(crate) async fn read(
        tx: &mut SqliteConnection,
        space: &str,
        there: &ArtifactView,
        kind: Option<&crate::OfKind>,
        now: i64,
    ) -> Result<Self> {
        let id = &there.id;
        let mut stored = stored_rules(tx, space, RuleTarget::Linked(id)).await?;
        let reviews = review_rules(tx, space, id, None, false).await?;
        if crate::review_requests::changing(tx, space, id).await? {
            for row in stored.iter_mut().filter(|r| r.action == "merge") {
                row.owner_only = true;
            }
        }
        let merged = there.kind == "orchard/pull-request"
            && matches!(there.fields.get("state"), Some(orchard_core::artifact::Value::Text(s)) if s == "merged")
            || sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM sendings
                WHERE space=? AND artifact=? AND state='opened' AND stood='merged')",
            )
            .bind(space)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        let effective = match kind {
            Some(kind) => Store::rules_here_in(tx, space, id, kind, now).await?,
            None => vec![],
        };
        Ok(Self {
            stored,
            reviews,
            effective,
            merged,
        })
    }

    /// None on a card means the rule can return but it cannot be checked now.
    pub fn resolve(
        &self,
        row: &StoredRule,
        there: &ArtifactView,
    ) -> RuleOutcome<Option<&RuleHere>> {
        use RuleOutcome::*;
        if row.owner_only {
            return OwnerOnly;
        }
        // A merged pull request cannot reopen. A merely closed one can.
        if row.action == "merge" && self.merged {
            return Impossible;
        }
        // After the first known place only the owner can confirm a move.
        // Until then only the last confirmed place can regain its rights.
        if there.place.counted().is_some() {
            let here = |name: &String| there.place.is_known_at(name);
            if row.place.as_ref().is_some_and(|name| !here(name)) {
                return OwnerOnly;
            }
            // A choice for this place also overrides the default.
            if row.number == 0
                && row.place.is_none()
                && self.stored.iter().any(|other| {
                    other.task == row.task
                        && other.number == 0
                        && other.action == row.action
                        && other.place.as_ref().is_some_and(here)
                })
            {
                return OwnerOnly;
            }
        }
        let Some(one) = self
            .effective
            .iter()
            .find(|r| r.task == row.task && r.rule.action == row.action)
        else {
            return OnCard(None);
        };
        // The narrower saved choice remains in force until the owner changes it.
        if one.rule.number != row.number {
            return OwnerOnly;
        }
        if one.standing.unplaced || one.standing.rests {
            return OnCard(None);
        }
        OnCard(Some(one))
    }

    pub fn account<T>(&self, rows: impl IntoIterator<Item = RuleOutcome<T>>) -> Option<Vec<T>> {
        RuleOutcome::account(self.stored.len() + self.reviews.len(), rows)
    }
}

impl<T> RuleOutcome<T> {
    pub fn account(expected: usize, rows: impl IntoIterator<Item = Self>) -> Option<Vec<T>> {
        let mut card = Vec::new();
        let (mut owner, mut impossible) = (0, 0);
        for row in rows {
            match row {
                RuleOutcome::OnCard(line) => card.push(line),
                RuleOutcome::OwnerOnly => owner += 1,
                RuleOutcome::Impossible => impossible += 1,
            }
        }
        (card.len() + owner + impossible == expected).then_some(card)
    }
}

enum RuleTarget<'a> {
    Linked(&'a str),
    Opening {
        task: &'a str,
        kind: &'a str,
        place: &'a str,
    },
}

impl Store {
    /// Saved rules that cannot be read from the current artifact type. Before opening,
    /// the task and repository are known but there is no artifact to link yet.
    pub async fn unchecked_after_opening(
        &self,
        space: &str,
        task: &str,
        kind: &str,
        place: &str,
        current: Option<&OfKind>,
    ) -> Result<Vec<StoredRule>> {
        let mut tx = self.0.begin().await?;
        let target = RuleTarget::Opening { task, kind, place };
        let mut stored = stored_rules(&mut tx, space, target).await?;
        // A resolved rule is already compared by the ordinary path, including
        // any requirement that the owner act in person.
        if let Some(current) = current {
            let resolved = crate::action_rules::rules_for(
                &mut tx,
                space,
                crate::RulesFor::Task(task, None),
                (kind, current),
                &[orchard_core::artifact::Who::ByItself],
            )
            .await?;
            stored.retain(|row| {
                !resolved
                    .iter()
                    .any(|rule| rule.action == row.action && rule.number == row.number)
            });
        }
        Ok(stored)
    }
}

// A row with binds opens a new artifact. It cannot act on this one and is
// compared in the opening queue. Overrides can survive the entire type folder.
async fn stored_rules(
    tx: &mut SqliteConnection,
    space: &str,
    target: RuleTarget<'_>,
) -> Result<Vec<StoredRule>> {
    let (artifact, opening) = match target {
        RuleTarget::Linked(id) => (Some(id), None),
        RuleTarget::Opening { task, kind, place } => {
            (None, Some((task, kind, place.to_lowercase())))
        }
    };
    let rows = sqlx::query(
        "WITH links AS (
            SELECT DISTINCT l.task,t.project,a.kind FROM artifact_links l
            JOIN tasks t ON t.space=l.space AND t.id=l.task
            JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
            WHERE l.space=?1 AND l.artifact=?2 AND l.ended IS NULL
            UNION ALL
            SELECT t.id,t.project,?4 FROM tasks t WHERE t.space=?1 AND t.id=?3
        ), layers AS (
            SELECT o.kind,o.number,NULL place,json_extract(o.text,'$.defaults.actions') actions
            FROM kind_overrides o WHERE o.space=?1 AND o.ended_at IS NULL
            UNION ALL
            SELECT o.kind,o.number,p.key,json_extract(p.value,'$.actions')
            FROM kind_overrides o,json_each(o.text,'$.places') p
            WHERE o.space=?1 AND o.ended_at IS NULL
        )
        SELECT l.task,r.number,r.action,NULL place,0 overrides,r.who='by_itself' automatic,
            CASE WHEN r.task IS NULL THEN 2 ELSE 3 END priority
        FROM links l JOIN action_rules r ON r.space=?1 AND r.project=l.project AND r.kind=l.kind
        WHERE r.ended_at IS NULL AND r.binds IS NULL AND (r.task IS NULL OR r.task=l.task)
            AND (r.artifact IS NULL OR r.artifact=?2)
        UNION ALL
        SELECT l.task,0,a.key,o.place,o.number,json_extract(a.value,'$.who.may') IS 'by_itself',o.place IS NOT NULL
        FROM links l JOIN layers o ON l.kind=o.kind,json_each(o.actions) a
        WHERE json_type(a.value,'$.who') IS NOT NULL
        ORDER BY 1,2,3,4",
    )
    .bind(space)
    .bind(artifact)
    .bind(opening.as_ref().map(|o| o.0))
    .bind(opening.as_ref().map(|o| o.1))
    .fetch_all(&mut *tx)
    .await?;
    let mut stored = Vec::with_capacity(rows.len());
    let mut over_by_task = BTreeMap::new();
    let mut following = BTreeMap::new();
    for row in rows {
        let task: String = row.try_get("task")?;
        let number: i64 = row.try_get("number")?;
        let action: String = row.try_get("action")?;
        let place: Option<String> = row.try_get("place")?;
        let over: i64 = row.try_get("overrides")?;
        let identity = crate::values::json(&(&task, number, &action, &place, over));
        if let Some((_, _, here)) = &opening {
            if place
                .as_ref()
                .is_some_and(|name| name.to_lowercase() != *here)
            {
                continue;
            }
            let priority: i64 = row.try_get("priority")?;
            let entry = following.entry(action.clone()).or_insert((-1, None));
            if priority > entry.0 {
                let automatic = row.try_get::<bool, _>("automatic")?;
                *entry = (
                    priority,
                    automatic.then_some(StoredRule {
                        task,
                        number,
                        action,
                        place,
                        identity,
                        owner_only: false,
                    }),
                );
            }
            continue;
        }
        // Only a new owner decision can bring back a change that stays out.
        let inactive = match over_by_task.get(&task) {
            Some(is_over) => *is_over,
            None => {
                let is_over = crate::action_rules::is_over(
                    tx,
                    space,
                    (&task, artifact.expect("linked rule")),
                    orchard_core::artifact::Who::ByItself,
                )
                .await?;
                over_by_task.insert(task.clone(), is_over);
                is_over
            }
        };
        let owner_only = inactive || !row.try_get::<bool, _>("automatic")?;
        stored.push(StoredRule {
            task,
            number,
            action,
            place,
            identity,
            owner_only,
        });
    }
    stored.extend(following.into_values().filter_map(|(_, row)| row));
    Ok(stored)
}

#[derive(Default)]
pub(crate) struct ApprovalState {
    whole: Vec<String>,
    openings: Vec<ToCreate>,
    resumes: Vec<SendingView>,
    starts: Vec<ToStart>,
    linked: Vec<AtApproval>,
}

pub struct ApprovalEffects {
    pub endings: Vec<String>,
    pub openings: Vec<ToCreate>,
    pub resumes: Vec<SendingView>,
    pub starts: Vec<(ToStart, String, String)>,
    pub scheduled: BTreeSet<String>,
    pub before: Vec<AtApproval>,
    pub after: Vec<AtApproval>,
}

impl ApprovalState {
    pub(crate) async fn read(
        tx: &mut SqliteConnection,
        space: &str,
        task: &str,
        links: &ApprovalLinks,
    ) -> Result<Self> {
        // A pause delays every queue. Compare both sides after the same resume,
        // then discard even the change notices before the real publication proceeds.
        let paused: BTreeSet<String> = sqlx::query_scalar(
            "SELECT t.id FROM tasks t JOIN pauses p USING(space,project)
             WHERE t.space=? AND p.ended_at IS NULL",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
        if paused.is_empty() {
            return Box::pin(Self::queues(tx, space, task, links, &paused)).await;
        }
        let held: BTreeSet<String> =
            sqlx::query_scalar("SELECT task FROM held_tasks WHERE space=?")
                .bind(space)
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .collect();
        let mut save = tx.begin().await?;
        sqlx::query(
            "UPDATE pauses SET ended_by='preview', ended_at=at WHERE space=? AND ended_at IS NULL",
        )
        .bind(space)
        .execute(&mut *save)
        .await?;
        let mut state = Box::pin(Self::queues(&mut save, space, task, links, &paused)).await?;
        save.rollback().await?;
        for start in &mut state.starts {
            start.paused = held.contains(&start.task);
        }
        Ok(state)
    }

    async fn queues(
        tx: &mut SqliteConnection,
        space: &str,
        task: &str,
        links: &ApprovalLinks,
        paused: &BTreeSet<String>,
    ) -> Result<Self> {
        let mut state = Self {
            whole: wishes::whole(tx, space, task).await?,
            openings: wishes::due(tx, space, Some(task), None).await?,
            starts: beforehand::armed(tx, space).await?,
            ..Self::default()
        };
        for (of, sending) in Store::half_in(tx, space).await? {
            if of == task
                && let Some(one) =
                    Store::resume_in(tx, space, task, (&sending.id, sending.tries)).await?
            {
                state.resumes.push(one);
            }
        }
        let mut there = crate::artifacts::views(tx, space, None).await?;
        there.retain(|a| a.links.iter().any(|l| l.task == task));
        let ids: Vec<_> = there.iter().map(|a| a.id.as_str()).collect();
        let mut lines = Store::linked_changes_in(tx, space, &ids).await?;
        for artifact in there {
            let id = &artifact.id;
            let kind = links.kinds.get(id);
            let mut rules = ApprovalRules::read(tx, space, &artifact, kind, links.now).await?;
            for one in &mut rules.effective {
                one.standing.paused = paused.contains(&one.task);
            }
            let progress = Store::action_progress_in(tx, space, &artifact, "merge").await?;
            let mut confirmed = None;
            if let Some(kind) = kind
                && let Some(yes) = confirmed_actions::latest(tx, space, id).await?
                && yes.ended.is_none()
            {
                let at = ReviewAt {
                    task: &yes.task,
                    artifact: id,
                    sending: &yes.sending,
                    result: &yes.result,
                    target: &yes.target,
                    kind,
                    places: links.places.get(id).map_or(&[], Vec::as_slice),
                };
                if let Next::Start(step) = yes.next(tx, space, &at, yes.progress).await? {
                    confirmed = Some((yes.number, step, paused.contains(&yes.task)));
                }
            }
            state.linked.push(AtApproval {
                lines: lines.remove(id).unwrap_or_default(),
                artifact,
                rules,
                progress,
                confirmed,
            });
        }
        Ok(state)
    }

    pub(crate) async fn difference(
        self,
        tx: &mut SqliteConnection,
        space: &str,
        task: &str,
        links: &ApprovalLinks,
    ) -> Result<ApprovalEffects> {
        let after = Self::read(tx, space, task, links).await?;
        // The ordinary selection skips paused projects. For an ending, include what
        // the same right can send when the owner lets the project go on.
        let (endings, due): (Vec<_>, Vec<_>) = wishes::endings(tx, space, task, self.whole)
            .await?
            .into_iter()
            .unzip();
        let openings = after
            .openings
            .into_iter()
            .filter(|one| !self.openings.contains(one) && !endings.contains(&one.result))
            // A right is counted once, whether or not its change also finishes.
            .chain(due.into_iter().flatten())
            .collect();
        let resumes = after
            .resumes
            .into_iter()
            .filter(|one| !self.resumes.contains(one))
            .collect();
        let mut starts = vec![];
        for start in after.starts {
            if start.needs.is_none()
                && !self.starts.contains(&start)
                && let Some(summary) = crate::read::summaries(tx, space, Some(&start.task))
                    .await?
                    .pop()
                && let Some(phase) = summary.phases.iter().find(|p| p.id == start.phase)
            {
                starts.push((start, summary.title, phase.name.clone()));
            }
        }
        let scheduled =
            sqlx::query_scalar("SELECT artifact FROM rollouts WHERE space=? AND ended IS NULL")
                .bind(space)
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .collect();
        Ok(ApprovalEffects {
            scheduled,
            endings,
            openings,
            resumes,
            starts,
            before: self.linked,
            after: after.linked,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_includes_each_review_right_even_when_it_cannot_act() {
        use RuleOutcome::*;
        let rules = ApprovalRules {
            reviews: [
                ReviewAction::Read,
                ReviewAction::Reply,
                ReviewAction::Repair,
            ]
            .into_iter()
            .map(|action| ReviewRule {
                task: "task".into(),
                action,
                identity: "draft".into(),
                armed: action != ReviewAction::Repair,
            })
            .collect(),
            ..ApprovalRules::default()
        };
        assert_eq!(rules.account([OnCard("read"), OnCard("reply")]), None);
        assert_eq!(
            rules.account([OnCard("read"), OnCard("reply"), OwnerOnly]),
            Some(vec!["read", "reply"])
        );
    }

    #[test]
    fn a_rule_missing_from_the_account_refuses_the_card() {
        use RuleOutcome::*;
        let rules = ApprovalRules {
            stored: (1..=3)
                .map(|number| StoredRule {
                    task: "task".into(),
                    number,
                    action: "merge".into(),
                    place: None,
                    identity: number.to_string(),
                    owner_only: false,
                })
                .collect(),
            ..ApprovalRules::default()
        };
        assert_eq!(
            rules.account([OnCard("wait"), OwnerOnly, Impossible]),
            Some(vec!["wait"])
        );
        assert_eq!(rules.account([OnCard("wait"), OwnerOnly]), None);
        assert_eq!(
            rules.account([OnCard("wait"), OwnerOnly, Impossible, Impossible]),
            None
        );
    }
}
