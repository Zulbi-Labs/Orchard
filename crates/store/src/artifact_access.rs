// Decides: data, rights
//! The owner's permission on one link limits a rule. It never replaces a rule or the owner's own tap.

use orchard_core::{
    artifact::{Choice, Values, Who},
    effective::{Effect, addresses_a_bot},
    needs_person::Action,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{Executor, Result, Row, SqliteConnection};
use std::collections::BTreeMap;

use crate::{
    OfKind, Refusal, Store, Tap, Tapped,
    action_rules::{RulesFor, kind_allowed, rules_for, what_it_is},
    artifact_links::shown_link,
    commands::Touches,
    overrides,
    tasks::project_of,
    values::json,
};

pub(crate) async fn upgrade(tx: &mut SqliteConnection) -> Result<()> {
    // Older versions saved a number even if only the author and text matched after a lost answer.
    tx.execute(
        "INSERT OR IGNORE INTO earlier_publications(space,link,through,kind_number)
         SELECT l.space,l.id,coalesce((SELECT max(r.number) FROM action_rules r
             WHERE r.space=l.space AND r.project=t.project),0),
             coalesce((SELECT number FROM kind_overrides o
             WHERE o.space=l.space AND o.kind=a.kind AND o.ended_at IS NULL),0)
         FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
         JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
         WHERE l.ended IS NULL AND l.confirmed AND NOT EXISTS
             (SELECT 1 FROM accepted_tasks r WHERE r.space=l.space AND r.task=l.task)
         AND NOT EXISTS (SELECT 1 FROM plans p WHERE p.space=l.space AND p.task=l.task AND p.done IS NOT NULL)
         AND NOT EXISTS (SELECT 1 FROM members m JOIN initiatives i ON i.space=m.space AND i.id=m.initiative
             WHERE m.space=l.space AND m.task=l.task AND i.confirmed IS NOT NULL)
         AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=l.space AND d.task=l.task AND d.taken_up IS NULL)
         AND EXISTS (SELECT 1 FROM sendings s WHERE s.space=l.space AND s.artifact=l.artifact
             AND s.task=l.task AND s.state='opened' AND s.stood='open' AND s.onto IS NULL)"
    ).await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessChange {
    pub link: String,
    pub number: i64,
    pub shown: String,
    pub action: String,
    pub allow: bool,
}

#[derive(Debug)]
pub struct LinkAccess {
    pub shown: String,
    pub comment: Option<bool>,
    pub change: Option<bool>,
    pub published: Option<i64>,
    before_approval: bool,
    finished: bool,
    declined: bool,
    scopes: [Option<String>; 2],
}

const ACTIONS: [&str; 2] = ["comment", "change"];

fn fingerprint(value: &impl Serialize) -> String {
    format!("{:x}", Sha256::digest(json(value)))
}

/// Merge rules, including a command to a bot, keep their own existing checks.
fn class(name: &str, kind: &OfKind, action: &str, says: &Values) -> Option<usize> {
    let Some(act) = kind.acts.get(action) else {
        return Some(1);
    };
    if kind.ends_draft(&act.runs) || what_it_is((name, kind), action, says).contains(&Action::Merge)
    {
        return None;
    }
    Some(usize::from(!plain_words(kind, action, says)))
}

pub(crate) fn plain_words(kind: &OfKind, action: &str, says: &Values) -> bool {
    let Some(act) = kind.acts.get(action) else {
        return false;
    };
    act.effect == Effect::Comment
        && act.later.is_none()
        && [action, &act.runs]
            .iter()
            .all(|key| kind.sets.get(*key).is_none_or(Vec::is_empty))
        && !addresses_a_bot(&act.fixed)
        && !addresses_a_bot(says)
}

/// The same decision for a proposed rule, its saved form and its last check before acting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleAccess {
    Allowed,
    Needs(&'static str),
    Owner,
    ApproveFirst(Option<&'static str>),
    Ended(&'static str),
    PossibleMerge { before_approval: bool },
    EndsDraft,
}

impl RuleAccess {
    pub fn asks_once(self) -> Option<&'static str> {
        match self {
            Self::PossibleMerge {
                before_approval: false,
            } => Some("This might merge work. Only you can do it."),
            Self::Ended("comment") => Some("Comment ended when the task was accepted."),
            Self::Ended(_) => Some("Change ended when the task was accepted."),
            _ => None,
        }
    }

    pub fn missing(self) -> Option<&'static str> {
        match self {
            Self::Needs(which) | Self::ApproveFirst(Some(which)) => Some(which),
            _ => None,
        }
    }
}

pub(crate) fn decide(
    (name, kind): (&str, &OfKind),
    action: &str,
    choice: &Choice,
    access: Option<&LinkAccess>,
    actual: Option<&Values>,
) -> RuleAccess {
    use RuleAccess::*;
    let Some(act) = kind.acts.get(action) else {
        return Owner;
    };
    if choice.who == Who::Owner || act.may_differ {
        return Owner;
    }
    if kind.ends_draft(&act.runs) {
        return EndsDraft;
    }
    let fixed = choice.says_already();
    let input = actual.unwrap_or(&fixed);
    let before_approval = access.is_some_and(|one| one.before_approval);
    if act.effect == Effect::Merge {
        return if before_approval {
            ApproveFirst(None)
        } else {
            Allowed
        };
    }
    if what_it_is((name, kind), action, input).contains(&Action::Merge) {
        return PossibleMerge { before_approval };
    }
    let Some(index) = class(name, kind, action, &fixed) else {
        return Owner;
    };
    // An agent cannot turn a rule for plain words into a new command.
    if class(name, kind, action, input) != Some(index) {
        return Owner;
    }
    let Some(access) = access else { return Allowed };
    if access.finished {
        return Ended(ACTIONS[index]);
    }
    if access.before_approval {
        return ApproveFirst(Some(ACTIONS[index]));
    }
    match [access.comment, access.change][index] {
        Some(true) => Allowed,
        Some(false) => Needs(ACTIONS[index]),
        None => Owner,
    }
}

pub(crate) async fn read(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    task: &str,
    kind: &OfKind,
) -> Result<Option<LinkAccess>> {
    permissions(tx, space, artifact, task, kind, false).await
}

async fn permissions(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    task: &str,
    kind: &OfKind,
    proposal: bool,
) -> Result<Option<LinkAccess>> {
    let row = sqlx::query(
        "SELECT l.id,l.number,a.kind,a.version,a.place,a.place_before,a.theirs,a.link,a.acts_as,a.fields,a.title,t.title AS task_title,a.gone,l.confirmed,
         (SELECT count(*) FROM drops d WHERE d.space=l.space AND d.task=l.task) AS drops,
         (SELECT max(number) FROM action_rules WHERE space=l.space AND project=t.project) AS rules,
         (SELECT count(*) FROM action_rules WHERE space=l.space AND project=t.project AND ended_at IS NOT NULL) AS ended,
         (SELECT max(number) FROM kind_overrides WHERE space=l.space AND kind=a.kind) AS latest_override,
         (SELECT number FROM kind_yes WHERE space=l.space AND kind=a.kind AND ended_at IS NULL) AS agreed,
         (SELECT max(number) FROM pauses WHERE space=l.space AND project=t.project) AS paused,
         EXISTS(SELECT 1 FROM earlier_publications e WHERE e.space=l.space AND e.link=l.id AND e.declined) AS declined,
         (SELECT max(number) FROM publications p WHERE p.space=l.space AND p.task=l.task) AS approval,
         (SELECT count(*) FROM left_out o WHERE o.space=l.space AND o.task=l.task) AS skipped,
         (SELECT through FROM earlier_publications e WHERE e.space=l.space AND e.link=l.id
            AND e.kind_number=?4 AND EXISTS (SELECT 1 FROM sendings s WHERE s.space=l.space
                AND s.task=l.task AND s.artifact=l.artifact AND s.stood='open' AND s.state='opened' AND s.onto IS NULL)) AS published,
         EXISTS (SELECT 1 FROM accepted_tasks r WHERE r.space=l.space AND r.task=l.task)
             OR EXISTS (SELECT 1 FROM plans p WHERE p.space=l.space AND p.task=l.task AND p.done IS NOT NULL) AS finished,
         EXISTS (SELECT 1 FROM artifact_actions x WHERE x.space=l.space AND x.task=l.task
             AND x.made=l.artifact AND x.created AND x.state='did' AND x.id=l.who)
             OR EXISTS (SELECT 1 FROM sendings s WHERE s.space=l.space AND s.task=l.task
                 AND s.artifact=l.artifact AND s.created=1 AND s.onto IS NULL AND s.state='opened'
                 AND NOT EXISTS (SELECT 1 FROM artifact_links prev WHERE prev.space=l.space
                     AND prev.task=l.task AND prev.artifact=l.artifact AND prev.ended IS NOT NULL)) AS made,
         (SELECT s.stood FROM sendings s WHERE s.space=l.space AND s.task=l.task
             AND s.artifact=l.artifact AND s.state='opened' ORDER BY s.rowid DESC LIMIT 1) AS stood
         FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
         JOIN tasks t ON t.space=l.space AND t.id=l.task
         WHERE l.space=?1 AND l.artifact=?2 AND l.task=?3 AND l.ended IS NULL",
    ).bind(space).bind(artifact).bind(task).bind(kind.over).fetch_optional(&mut *tx).await?;
    let Some(row) = row else {
        let (approved, finished): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM publications WHERE space=?1 AND task=?2),
             EXISTS(SELECT 1 FROM accepted_tasks WHERE space=?1 AND task=?2)
             OR EXISTS(SELECT 1 FROM plans WHERE space=?1 AND task=?2 AND done IS NOT NULL)",
        )
        .bind(space)
        .bind(task)
        .fetch_one(&mut *tx)
        .await?;
        return Ok(Some(LinkAccess {
            before_approval: !approved,
            finished,
            ..LinkAccess::ungranted()
        }));
    };
    if !proposal && row.try_get::<Option<i64>, _>("approval")?.is_none() {
        return Ok(Some(LinkAccess {
            before_approval: true,
            ..closed()
        }));
    }
    // Acceptance ends grants on other people's artifacts. Creation needs no grant.
    if row.try_get::<bool, _>("made")? {
        // A later push can carry the latest reading of the same pull request.
        if matches!(
            row.try_get::<Option<&str>, _>("stood")?,
            Some("closed" | "merged")
        ) {
            return Ok(Some(closed()));
        }
        return Ok(None);
    }
    if !proposal && row.try_get::<bool, _>("finished")? {
        return Ok(Some(LinkAccess {
            finished: true,
            ..closed()
        }));
    }
    if row.try_get::<bool, _>("gone")? || Touches::Task(task).refused(tx, space).await?.is_some() {
        return Ok(Some(closed()));
    }
    if !row.try_get::<bool, _>("confirmed")? {
        return Ok(Some(LinkAccess::ungranted()));
    }
    let name: &str = row.try_get("kind")?;
    let id: &str = row.try_get("id")?;
    let granted: Vec<(String, String)> = sqlx::query_as(
        "SELECT action,scope FROM link_access WHERE space=? AND link=? AND (active OR ?)",
    )
    .bind(space)
    .bind(id)
    .bind(proposal)
    .fetch_all(&mut *tx)
    .await?;
    let latest: Option<i64> = row.try_get("latest_override")?;
    let about = crate::needs_person::About::Artifact { artifact, task };
    let mut scopes = [None, None];
    for (index, effect) in [Action::Comment, Action::Change].into_iter().enumerate() {
        if crate::needs_person::held(tx, space, effect, about)
            .await?
            .is_some()
        {
            continue;
        }
        let mut acts = Vec::new();
        for (key, act) in &kind.acts {
            if act.may_differ
                || !match class(name, kind, key, &act.fixed) {
                    Some(0) => index == 0 || act.accepts_words,
                    Some(1) => index == 1,
                    _ => false,
                }
            {
                continue;
            }
            let effects = what_it_is((name, kind), key, &act.fixed);
            if crate::action_rules::needs_at(tx, space, about, effects)
                .await?
                .is_none()
            {
                acts.push((key, &act.digest));
            }
        }
        scopes[index] =
            (!acts.is_empty()).then(|| fingerprint(&(name, &kind.digest, kind.over, latest, acts)));
    }
    let limits: Vec<(String, String)> = sqlx::query_as(
        "SELECT t.task,t.revision FROM task_limits t
        JOIN artifact_links l ON t.space=l.space AND t.task=l.task
        WHERE t.space=? AND l.artifact=? AND l.ended IS NULL ORDER BY t.task",
    )
    .bind(space)
    .bind(artifact)
    .fetch_all(&mut *tx)
    .await?;
    let [comment, change] = [0, 1].map(|i| {
        scopes[i]
            .as_ref()
            .map(|scope| granted.iter().any(|(a, s)| a == ACTIONS[i] && s == scope))
    });
    let shown = fingerprint(&(
        id,
        row.try_get::<i64, _>("number")?,
        row.try_get::<i64, _>("drops")?,
        // A new timestamp in the source's history can advance the reading
        // without changing the target, identity or terms of this grant.
        (
            row.try_get::<&str, _>("theirs")?,
            row.try_get::<Option<&str>, _>("link")?,
            row.try_get::<Option<&str>, _>("acts_as")?,
            row.try_get::<Option<&str>, _>("place_before")?,
            row.try_get::<&str, _>("fields")?,
        ),
        row.try_get::<&str, _>("title")?,
        row.try_get::<&str, _>("task_title")?,
        row.try_get::<Option<&str>, _>("version")?,
        row.try_get::<Option<&str>, _>("place")?,
        row.try_get::<Option<i64>, _>("rules")?,
        row.try_get::<Option<i64>, _>("ended")?,
        row.try_get::<Option<i64>, _>("agreed")?,
        row.try_get::<Option<i64>, _>("paused")?,
        (
            row.try_get::<Option<i64>, _>("approval")?,
            row.try_get::<i64, _>("skipped")?,
            proposal,
            comment,
            change,
        ),
        (&scopes, &limits),
    ));
    Ok(Some(LinkAccess {
        shown,
        comment,
        change,
        published: row.try_get("published")?,
        before_approval: false,
        finished: false,
        declined: row.try_get("declined")?,
        scopes,
    }))
}

impl LinkAccess {
    pub(crate) fn ungranted() -> Self {
        Self {
            comment: Some(false),
            change: Some(false),
            ..closed()
        }
    }
}

pub(crate) fn closed() -> LinkAccess {
    LinkAccess {
        shown: String::new(),
        comment: None,
        change: None,
        published: None,
        before_approval: false,
        finished: false,
        declined: false,
        scopes: [None, None],
    }
}

impl Store {
    pub async fn rule_access(
        &self,
        space: &str,
        artifact: &str,
        task: &str,
        of_kind: (&str, &OfKind),
        action: &str,
        choice: &Choice,
    ) -> Result<(RuleAccess, crate::RuleQuestions)> {
        let mut tx = self.0.begin().await?;
        let access = read(&mut tx, space, artifact, task, of_kind.1).await?;
        let about = crate::needs_person::About::Artifact { artifact, task };
        let needs =
            crate::action_rules::rule_questions(&mut tx, space, about, of_kind, (action, choice))
                .await?;
        Ok((
            decide(of_kind, action, choice, access.as_ref(), None),
            needs,
        ))
    }

    pub async fn link_access(
        &self,
        space: &str,
        artifact: &str,
        task: &str,
        kind: &OfKind,
    ) -> Result<Option<LinkAccess>> {
        let mut tx = self.0.begin().await?;
        Ok(read(&mut tx, space, artifact, task, kind)
            .await?
            .filter(|one| !one.shown.is_empty() && (one.comment.is_some() || one.change.is_some())))
    }

    pub async fn set_access(
        &self,
        tap: Tap<'_>,
        new: &AccessChange,
        kind: &OfKind,
        now: i64,
    ) -> Result<Tapped<String>> {
        let mut tx = self.write().await?;
        let what = json(&("link access", new));
        let (ids, task) = match shown_link(&mut tx, tap, &what, &new.link, Some(new.number)).await?
        {
            Ok(found) => found,
            Err(old) => return Ok(old.map(|ids| ids.artifact)),
        };
        let Some(index) = ACTIONS.iter().position(|name| *name == new.action) else {
            return Ok(Refusal::Outdated.into());
        };
        let Some(access) = read(&mut tx, tap.space, &ids.artifact, &task, kind).await? else {
            return Ok(Refusal::Outdated.into());
        };
        let Some(scope) = access.scopes[index].as_ref() else {
            return Ok(Refusal::Outdated.into());
        };
        let name: String = sqlx::query_scalar("SELECT kind FROM artifacts WHERE space=? AND id=?")
            .bind(tap.space)
            .bind(&ids.artifact)
            .fetch_one(&mut *tx)
            .await?;
        if access.shown != new.shown
            || [access.comment, access.change][index] != Some(!new.allow)
            || !kind_allowed(&mut tx, tap.space, &ids.artifact, &kind.digest).await?
            || overrides::counts(&mut tx, tap.space, &name)
                .await?
                .unwrap_or(0)
                != kind.over
        {
            return Ok(Refusal::Outdated.into());
        }
        write(&mut tx, tap, &ids.link, index, new.allow, scope, now).await?;
        let project = project_of(&mut tx, tap.space, &task).await?;
        tap.record(&mut tx, &what, &ids.artifact, project.as_deref())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(ids.artifact))
    }
}

async fn write(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    link: &str,
    index: usize,
    allow: bool,
    scope: &str,
    now: i64,
) -> Result<()> {
    if allow {
        sqlx::query("INSERT OR REPLACE INTO link_access(space,link,action,scope,owner,at) VALUES(?,?,?,?,?,?)")
            .bind(tap.space).bind(link).bind(ACTIONS[index]).bind(scope).bind(tap.owner).bind(now).execute(&mut *tx).await?;
    } else {
        sqlx::query("DELETE FROM link_access WHERE space=? AND link=? AND action=?")
            .bind(tap.space)
            .bind(link)
            .bind(ACTIONS[index])
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE artifact_links SET number=number+1 WHERE space=? AND id=?")
        .bind(tap.space)
        .bind(link)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM earlier_publications WHERE space=? AND link=?")
        .bind(tap.space)
        .bind(link)
        .execute(tx)
        .await?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct AccessAnswer {
    pub link: String,
    pub shown: String,
    pub allow: bool,
}

pub struct WaitingForAccess {
    pub task: String,
    pub artifact: String,
    pub link: String,
    pub comment: bool,
    pub change: bool,
    pub earlier: Option<String>,
}

async fn waiting(
    tx: &mut SqliteConnection,
    space: &str,
    link: &str,
    kinds: &BTreeMap<String, OfKind>,
) -> Result<Option<(WaitingForAccess, LinkAccess)>> {
    let found: Option<(String, String, String)> = sqlx::query_as(
        "SELECT l.task,l.artifact,a.kind FROM artifact_links l JOIN artifacts a
        ON a.space=l.space AND a.id=l.artifact WHERE l.space=? AND l.id=?
        AND l.ended IS NULL AND l.confirmed AND NOT a.gone",
    )
    .bind(space)
    .bind(link)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((task, artifact, name)) = found else {
        return Ok(None);
    };
    let Some(kind) = kinds.get(&artifact) else {
        return Ok(None);
    };
    let rules = rules_for(
        tx,
        space,
        RulesFor::Task(&task, Some(&artifact)),
        (&name, kind),
        &[Who::ByItself],
    )
    .await?;
    if rules.is_empty() {
        return Ok(None);
    }
    let Some(access) = read(tx, space, &artifact, &task, kind).await? else {
        return Ok(None);
    };
    if access.declined
        || access.shown.is_empty()
        || !kind_allowed(tx, space, &artifact, &kind.digest).await?
        || overrides::counts(tx, space, &name).await?.unwrap_or(0) != kind.over
    {
        return Ok(None);
    }
    let mut wanted = [false; 2];
    let mut old = [false; 2];
    for rule in rules {
        if let RuleAccess::Needs(which) = decide(
            (&name, kind),
            &rule.action,
            &rule.choice,
            Some(&access),
            None,
        ) && let Some(i) = ACTIONS.iter().position(|&action| action == which)
        {
            wanted[i] = true;
            if access
                .published
                .is_some_and(|through| rule.number <= through)
            {
                old[i] = true;
            }
        }
    }
    if !wanted.contains(&true) {
        return Ok(None);
    }
    let earlier = old
        .contains(&true)
        .then(|| fingerprint(&(&access.shown, old)));
    let [comment, change] = if earlier.is_some() { old } else { wanted };
    let question = WaitingForAccess {
        task,
        artifact,
        link: link.into(),
        comment,
        change,
        earlier,
    };
    Ok(Some((question, access)))
}

impl Store {
    pub async fn waiting_for_access(
        &self,
        space: &str,
        kinds: &BTreeMap<String, OfKind>,
    ) -> Result<Vec<WaitingForAccess>> {
        let mut tx = self.0.begin().await?;
        let links: Vec<String> = sqlx::query_scalar(
            "SELECT l.id FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
             JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
             WHERE l.space=? AND l.confirmed AND l.ended IS NULL AND NOT a.gone
             AND (EXISTS (SELECT 1 FROM action_rules r WHERE r.space=l.space AND r.project=t.project
                 AND r.kind=a.kind AND r.who='by_itself' AND r.ended_at IS NULL)
                OR EXISTS (SELECT 1 FROM kind_overrides o WHERE o.space=l.space AND o.kind=a.kind
                    AND o.ended_at IS NULL))
             ORDER BY l.at,l.id",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let mut questions = vec![];
        for link in links {
            if let Some((one, _)) = waiting(&mut tx, space, &link, kinds).await? {
                questions.push(one);
            }
        }
        Ok(questions)
    }

    /// The client chooses links. Only the Host chooses which classes their old rules used.
    pub async fn allow_earlier(
        &self,
        tap: Tap<'_>,
        answers: &[AccessAnswer],
        kinds: &BTreeMap<String, OfKind>,
        now: i64,
    ) -> Result<Tapped<Vec<String>>> {
        let mut tx = self.write().await?;
        let what = json(&("earlier publications", answers));
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let mut skipped = vec![];
        for answer in answers {
            let one = waiting(&mut tx, tap.space, &answer.link, kinds).await?;
            let Some((one, access)) =
                one.filter(|(q, _)| q.earlier.as_ref() == Some(&answer.shown))
            else {
                skipped.push(answer.link.clone());
                continue;
            };
            if answer.allow {
                for (i, grant) in [one.comment, one.change].into_iter().enumerate() {
                    if grant && let Some(scope) = &access.scopes[i] {
                        write(&mut tx, tap, &one.link, i, true, scope, now).await?;
                    }
                }
            } else {
                sqlx::query("UPDATE earlier_publications SET declined=1 WHERE space=? AND link=?")
                    .bind(tap.space)
                    .bind(&answer.link)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE artifact_links SET number=number+1 WHERE space=? AND id=?")
                    .bind(tap.space)
                    .bind(&answer.link)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        if skipped.len() == answers.len() {
            return Ok(Tapped::Done(skipped));
        }
        tap.record(&mut tx, &what, &json(&skipped), None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(skipped))
    }
}

/// The choices beside an approval, including the previous selection the page offered.
#[derive(Serialize, Debug, Clone, Default)]
pub struct LinkChoice {
    pub link: String,
    pub shown: String,
    pub comment: Option<bool>,
    pub change: Option<bool>,
}

#[derive(Default)]
pub struct ApprovalLinks {
    pub reviews: Option<crate::ReviewPermission>,
    pub now: i64,
    pub places: BTreeMap<String, Vec<OfKind>>,
    pub behind: Option<String>,
    pub limits: Option<String>,
    pub choices: Vec<LinkChoice>,
    pub kinds: BTreeMap<String, OfKind>,
}

impl ApprovalLinks {
    pub(crate) fn told(&self) -> String {
        if let Some(reviews) = &self.reviews {
            if self.behind.is_none() && self.limits.is_none() {
                return json(&("links", &self.choices, "reviews", reviews));
            }
            return json(&(
                "links",
                &self.choices,
                "reviews",
                reviews,
                &self.behind,
                &self.limits,
            ));
        }
        if let (Some(behind), Some(limits)) = (&self.behind, &self.limits) {
            json(&("limits", limits, &self.choices, behind))
        } else if let Some(behind) = &self.behind {
            json(&("links", &self.choices, behind))
        } else if let Some(limits) = &self.limits {
            json(&("limits", limits, &self.choices))
        } else if self.choices.is_empty() {
            String::new()
        } else {
            json(&("links", &self.choices))
        }
    }

    pub(crate) async fn checked(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
        task: &str,
    ) -> Result<Option<Vec<AccessForApproval>>> {
        let links: Vec<(String,String,String)> = sqlx::query_as(
            "SELECT l.id,l.artifact,a.kind FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
             WHERE l.space=? AND l.task=? AND l.confirmed AND l.ended IS NULL AND NOT a.gone")
            .bind(space).bind(task).fetch_all(&mut *tx).await?;
        let mut checked = vec![];
        for (link, artifact, name) in links {
            let Some(kind) = self.kinds.get(&artifact) else {
                continue;
            };
            let Some(access) = permissions(tx, space, &artifact, task, kind, true).await? else {
                continue;
            };
            if access.change.is_none() && access.comment.is_none() {
                continue;
            }
            let Some(choice) = self.choices.iter().find(|one| one.link == link) else {
                return Ok(None);
            };
            if access.shown != choice.shown
                || access.comment.is_some() != choice.comment.is_some()
                || access.change.is_some() != choice.change.is_some()
                || !kind_allowed(tx, space, &artifact, &kind.digest).await?
                || overrides::counts(tx, space, &name).await?.unwrap_or(0) != kind.over
            {
                return Ok(None);
            }
            checked.push(AccessForApproval {
                choice: choice.clone(),
                access,
            });
        }
        Ok((checked.len() == self.choices.len()).then_some(checked))
    }
}

pub(crate) struct AccessForApproval {
    choice: LinkChoice,
    access: LinkAccess,
}

pub(crate) async fn give(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    checked: Vec<AccessForApproval>,
    now: i64,
) -> Result<()> {
    for AccessForApproval { choice, access } in checked {
        for (index, selected) in [choice.comment, choice.change].into_iter().enumerate() {
            if let (Some(allow), Some(scope)) = (selected, access.scopes[index].as_ref())
                && (allow || [access.comment, access.change][index] == Some(true))
            {
                write(tx, tap, &choice.link, index, allow, scope, now).await?;
            }
        }
    }
    Ok(())
}

impl Store {
    pub async fn proposed_access(
        &self,
        space: &str,
        artifact: &str,
        task: &str,
        kind: &OfKind,
    ) -> Result<Option<LinkAccess>> {
        let mut tx = self.0.begin().await?;
        Ok(permissions(&mut tx, space, artifact, task, kind, true)
            .await?
            .filter(|one| one.comment.is_some() || one.change.is_some()))
    }
}
