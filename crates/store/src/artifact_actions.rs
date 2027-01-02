//! What Orchard does to things outside. Each action is saved as running before the program of its artifact type
//! starts, so after a crash everybody knows that it may have happened.

use orchard_core::{RunFor, artifact::Values, needs_person::Action};
use serde::{Deserialize, Serialize};
use sqlx::{Executor, Result, Row, Sqlite, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    action_rules::{rest_on, rule_by_itself, what_it_is},
    artifact_links::{About, LinkedBy, NewLink, link},
    artifacts::{ArtifactView, OfKind, values, values_json},
    commands::{Refusal, Tap, Tapped, Touches},
    drafted::{DraftYes, is_overtaken, keep_yes, names_all},
    holds::{MergeBy, Start},
    leads::may_act,
    overrides::counts,
    requests_outside::{self, AskedView, Bound, COLUMNS, answered, begin, held, settle},
    values::{PhaseFacts, from_json, json, new_id},
    workers::Worker,
};

const MOST_ACTIONS: i64 = 50;
pub(crate) const MOST_WANTED: usize = 10;

/// Between an action and the next reading, even after a restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionProgress {
    Running,
    Unknown,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionState {
    /// The owner has to answer.
    Asks,
    Declined,
    /// It was not answered in time.
    Outdated,
    /// Its program was asked, or Orchard ended before that.
    Running,
    Did,
    /// Its program only asked for it. [`ActionView::request`] has what came of it.
    Asked,
    Refused,
    /// Nobody knows whether it happened.
    Unsure,
    /// It was unsure, and it did not happen.
    DidNot,
}

impl ActionState {
    const ALL: [Self; 9] = [
        Self::Asks,
        Self::Declined,
        Self::Outdated,
        Self::Running,
        Self::Did,
        Self::Asked,
        Self::Refused,
        Self::Unsure,
        Self::DidNot,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Asks => "asks",
            Self::Declined => "declined",
            Self::Outdated => "outdated",
            Self::Running => "running",
            Self::Did => "did",
            Self::Asked => "asked",
            Self::Refused => "refused",
            Self::Unsure => "unsure",
            Self::DidNot => "did_not",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionBy {
    Owner,
    Agent,
    Lead,
    Kind,
    Rule,
}

impl ActionBy {
    const ALL: [Self; 5] = [Self::Owner, Self::Agent, Self::Lead, Self::Kind, Self::Rule];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Agent => "agent",
            Self::Lead => "lead",
            Self::Kind => "kind",
            Self::Rule => "rule",
        }
    }

    pub(crate) fn named(name: &str) -> Result<Self> {
        let known = Self::ALL.into_iter().find(|one| one.name() == name);
        known.ok_or_else(|| sqlx::Error::Decode(format!("no action has {name}").into()))
    }
}

/// What the owner read before the yes, in the words of the artifact type at that time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionWords {
    pub title: String,
    pub changes: String,
    pub protects: String,
    pub risk: Option<String>,
    pub acts_as: Option<String>,
    pub seen_by_others: bool,
    pub can_be_undone: bool,
}

/// A yes to exactly this.
#[derive(Clone, Copy, Debug)]
pub struct NewAction<'a> {
    pub artifact: &'a str,
    pub action: &'a str,
    /// The action of the artifact type that its program gets.
    pub runs: &'a str,
    /// What the owner said about it.
    pub given: &'a Values,
    /// All that its program gets, also what is fixed.
    pub input: &'a Values,
    /// What was on screen.
    pub version: &'a str,
    pub reading: i64,
    /// Stands for the action as it was on screen, see [`crate::CanAct::digest`].
    pub shown: &'a str,
    pub kind: &'a OfKind,
    pub words: &'a ActionWords,
    /// Its source can recognize a second try of the same one by this.
    pub operation: &'a str,
    /// The draft that it answers.
    pub proposal: Option<&'a str>,
    /// One that nobody knows the outcome of, and that the owner tries again all the same.
    pub again_of: Option<&'a str>,
    /// What the owner read that their rules do here from then on, if it ends a draft.
    pub names: &'a [String],
    /// As in [`DraftYes::places`].
    pub places: &'a [OfKind],
    /// The tasks whose rules those are.
    pub tasks: &'a [String],
    pub retry_of: Option<&'a str>,
}

/// What the owner's page sent for it. The same again is the same tap.
#[derive(Clone, Copy, Debug)]
pub struct SentYes<'a> {
    pub artifact: &'a str,
    pub action: &'a str,
    pub given: &'a Values,
    pub version: &'a str,
    pub reading: i64,
    pub shown: &'a str,
    pub proposal: Option<&'a str>,
    pub again_of: Option<&'a str>,
    pub retry_of: Option<&'a str>,
}

impl SentYes<'_> {
    fn what(&self) -> String {
        // Keep earlier tap keys byte for byte when there is no retry.
        let key = json(&(
            ("act", self.artifact, self.action, values_json(self.given)),
            (self.version, self.reading, self.shown),
            (self.proposal, self.again_of),
        ));
        match self.retry_of {
            Some(previous) => json(&(key, previous)),
            None => key,
        }
    }
}

impl<'a> NewAction<'a> {
    fn sent(&self) -> SentYes<'a> {
        SentYes {
            artifact: self.artifact,
            action: self.action,
            given: self.given,
            version: self.version,
            reading: self.reading,
            shown: self.shown,
            proposal: self.proposal,
            again_of: self.again_of,
            retry_of: self.retry_of,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made<'a> {
    /// Only the creating action itself can give a receipt.
    pub direct: bool,
    pub theirs: &'a str,
    /// Where its artifact type said that it is.
    pub place: Option<&'a str>,
    pub title: &'a str,
    pub link: Option<&'a str>,
}

/// What an agent wants done. The owner answers it.
#[derive(Clone, Copy, Debug)]
pub struct WantedAction<'a> {
    pub artifact: &'a str,
    pub action: &'a str,
    pub input: &'a Values,
    pub kind: &'a OfKind,
    /// The reading that the agent decided on.
    pub reading: i64,
    pub digest: &'a str,
    pub words: &'a ActionWords,
    pub why: &'a str,
    /// The same call again is the same draft, also after it was answered.
    pub call: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// It waits for the owner now, or the same one did already.
    There(String),
    Fenced,
    /// It is not linked to a task of this agent.
    NotLinked,
    /// The artifact has this reading now.
    Newer(i64),
    /// So many wait there for the owner that another one only hides them.
    TooMany,
    Refused(Refusal),
}

/// How an action ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionEnd<'a> {
    /// [`ActionState::Asked`] if it did its part and the change comes later or not at all.
    pub state: ActionState,
    pub says: &'a str,
    /// The version of the artifact after it.
    pub version: Option<&'a str>,
    /// The entry that it wrote.
    pub entry: Option<&'a str>,
    /// Another artifact that came of it.
    pub made: Option<Made<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActionView {
    pub id: String,
    pub artifact: String,
    /// The title of that artifact now.
    pub of: String,
    pub kind: String,
    /// The ID that its artifact type gave the artifact.
    pub theirs: String,
    pub action: String,
    /// The action of the artifact type that its program got.
    pub runs: String,
    /// All that its program gets, also what the owner fixed.
    pub input: Values,
    /// What its program was told besides.
    pub settings: Values,
    pub version: String,
    /// The files of its artifact type.
    pub digest: String,
    pub operation: Option<String>,
    pub words: ActionWords,
    pub state: ActionState,
    pub by: ActionBy,
    pub task: Option<String>,
    /// That one, or else the first that its artifact is linked to.
    pub for_task: Option<String>,
    /// It was for a task of a deleted project. Only the owner may read what it said.
    pub task_gone: bool,
    pub why: Option<String>,
    pub at: i64,
    pub decided_by: Option<String>,
    pub rule: Option<String>,
    pub decided_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub says: Option<String>,
    pub made: Option<String>,
    /// The version of the artifact after it, if anybody said that.
    pub after: Option<String>,
    pub again_of: Option<String>,
    /// A later attempt has taken over this question or settled it.
    pub tried_again: bool,
    pub merge_stopped: bool,
    /// If it only asks for something.
    pub request: Option<AskedView>,
}

impl ActionView {
    /// Whether an agent of this task may read it.
    pub fn is_for(&self, task: &str) -> bool {
        !self.task_gone && self.for_task.as_deref() == Some(task)
    }
}

pub(crate) async fn only_archived(
    db: impl Executor<'_, Database = Sqlite>,
    space: &str,
    artifact: &str,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT count(*)>0 AND count(*)=count(j.project) FROM artifact_links l
        JOIN tasks t ON t.space=l.space AND t.id=l.task
        LEFT JOIN archived_projects j ON j.space=t.space AND j.project=t.project
        WHERE l.space=? AND l.artifact=? AND l.ended IS NULL",
    )
    .bind(space)
    .bind(artifact)
    .fetch_one(db)
    .await
}

impl Store {
    /// What this tap did before, if it did. That stays true whatever the action is called now, and also
    /// if there is none any more.
    pub async fn acted_before(
        &self,
        tap: Tap<'_>,
        sent: SentYes<'_>,
    ) -> Result<Option<Tapped<String>>> {
        let mut tx = self.0.acquire().await?;
        let what = sent.what();
        let earlier = tap.earlier(&mut tx, &what, Touches::NoWork).await?;
        Ok(earlier.map(Into::into))
    }

    /// Whether every task that this artifact is linked to is in an archived project, so that nothing is
    /// done there.
    pub async fn only_archived(&self, space: &str, artifact: &str) -> Result<bool> {
        only_archived(&self.0, space, artifact).await
    }

    /// A rule can leave an agent's draft with the owner, too. Only a question written by
    /// the rule itself has the owner's words. Edits and retries keep the draft's origin.
    pub async fn needs_credit(&self, space: &str, sent: SentYes<'_>) -> Result<bool> {
        sqlx::query_scalar(
            "WITH RECURSIVE tries(id) AS (
                SELECT ?4 UNION SELECT a.again_of FROM artifact_actions a JOIN tries ON a.id=tries.id
                WHERE a.space=?1 AND a.artifact=?2 AND a.action=?3 AND a.again_of IS NOT NULL
            ) SELECT (?5 IS NOT NULL AND NOT EXISTS(
                SELECT 1 FROM artifact_actions WHERE space=?1 AND artifact=?2 AND action=?3 AND id=?5
                AND version=?6 AND by='rule' AND proposed_by IS NULL AND moment IS NULL AND again_of IS NULL
            )) OR EXISTS(SELECT 1 FROM artifact_actions a JOIN tries ON tries.id=a.id
                WHERE a.space=?1 AND a.artifact=?2 AND a.action=?3
                AND (a.proposed_by IS NOT NULL OR a.moment IS NOT NULL OR a.by IN ('agent','lead','kind')))"
        ).bind(space).bind(sent.artifact).bind(sent.action)
            .bind(sent.again_of.or(sent.retry_of)).bind(sent.proposal).bind(sent.version)
            .fetch_one(&self.0).await
    }

    /// The owner's yes. It is saved as running, and only then its program may start. There is no
    /// second one of the same action while nobody knows whether the first happened, unless the owner
    /// names that one, and none if it was done since the reading on screen.
    pub async fn begin_action(
        &self,
        tap: Tap<'_>,
        new: NewAction<'_>,
        now: i64,
    ) -> Result<Tapped<String>> {
        let what = new.sent().what();
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let found: Option<(String, i64, bool, String, i64, i64)> = sqlx::query_as(
            "SELECT version, reading, gone, kind, drafted_again, merge_after FROM artifacts WHERE space=? AND id=?",
        )
        .bind(tap.space)
        .bind(new.artifact)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((version, reading, gone, kind, again, after)) = found else {
            return Ok(Refusal::Missing.into());
        };
        // A page from before the archive still shows the button.
        if only_archived(&mut *tx, tap.space, new.artifact).await? {
            return Ok(Refusal::ProjectArchived.into());
        }
        let over = counts(&mut tx, tap.space, &kind).await?.unwrap_or(0);
        if gone || version != new.version || new.reading > reading || over != new.kind.over {
            return Ok(Refusal::Outdated.into());
        }
        let is_yes = new.kind.ends_draft(new.runs);
        if is_yes
            && (!crate::drafted::can_name_actions(&mut tx, tap.space, new.artifact, new.kind)
                .await?
                || is_overtaken(&mut tx, tap.space, new.artifact).await?
                || !names_all(&mut tx, tap.space, new.artifact, new.tasks).await?)
        {
            return Ok(Refusal::Outdated.into());
        }
        let open: Vec<(String, Option<i64>)> = sqlx::query_as(
            "SELECT o.id, iif(r.state IN ('asked','running'), r.asked_at, NULL) FROM open_actions o
            LEFT JOIN action_requests r ON r.space=o.space AND r.action=o.id
            WHERE o.space=? AND o.artifact=? AND o.action=?
            AND o.state IN ('running','unsure','asked')",
        )
        .bind(tap.space)
        .bind(new.artifact)
        .bind(new.action)
        .fetch_all(&mut *tx)
        .await?;
        if let Some(at) = open.iter().find_map(|(_, at)| *at) {
            return Ok(Refusal::AlreadyAsked(at).into());
        }
        let open: Vec<_> = open.iter().map(|(id, _)| &**id).collect();
        if let Some(previous) = new.retry_of {
            let failed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM artifact_actions a
                 LEFT JOIN action_requests r ON r.space=a.space AND r.action=a.id
                 WHERE a.space=? AND a.artifact=? AND a.action=? AND a.id=?
                 AND (a.state IN ('refused','outdated','did_not') OR (a.state='asked' AND r.state='failed')))"
            ).bind(tap.space).bind(new.artifact).bind(new.action).bind(previous)
             .fetch_one(&mut *tx).await?;
            if !failed || new.again_of.is_some() || new.proposal.is_some() {
                return Ok(Refusal::Outdated.into());
            }
        }
        match new.again_of {
            None if !open.is_empty() => return Ok(Refusal::StillUnsure.into()),
            // Another one is unsure now than on screen, or none.
            Some(shown) if open != [shown] => return Ok(Refusal::Outdated.into()),
            _ => {}
        }
        if done_since(&mut tx, tap.space, new.artifact, new.action, new.reading).await? {
            return Ok(Refusal::DoneMeanwhile.into());
        }
        let outcome = new.kind.later(new.action);
        if let Some(outcome) = outcome
            && let Some(held) = held(&mut tx, tap.space, new.artifact, outcome).await?
        {
            return Ok(Refusal::from(held).into());
        }
        let by = MergeBy::Tap {
            reading: new.reading,
            after,
            ends_draft: is_yes,
        };
        let start = Start {
            space: tap.space,
            artifact: new.artifact,
            kind: (&kind, new.kind),
            version: new.version,
            action: new.action,
            input: new.input,
            runs: Some(new.runs),
            words: new.words,
            operation: new.operation,
            owner: tap.owner,
            proposal: new.proposal,
            again_of: new.again_of.or(new.retry_of),
            rule: None,
        };
        if let Some(draft) = new.proposal {
            let stale: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM artifact_actions
                WHERE space=? AND id=? AND kept AND reading>?)",
            )
            .bind(tap.space)
            .bind(draft)
            .bind(new.reading)
            .fetch_one(&mut *tx)
            .await?;
            if stale {
                return Ok(Refusal::Outdated.into());
            }
            is_answered(&mut tx, tap.space, draft, now).await?;
        }
        let id = match start.begin(&mut tx, by, now).await? {
            Ok(id) => id,
            Err(no) => return Ok(no.into()),
        };
        rest_on(&mut tx, tap.space, &id, new.kind).await?;
        if is_yes {
            let yes = DraftYes {
                artifact: new.artifact,
                version: new.version,
                reading: new.reading,
                again,
                names: new.names,
                places: new.places,
                tasks: new.tasks,
                kind: new.kind,
            };
            keep_yes(&mut tx, tap, yes, Some(&id), now).await?;
        }
        if let Some(outcome) = outcome {
            let here = (tap.space, new.artifact, new.action);
            let rule = rule_by_itself(&mut tx, here, new.kind).await?;
            let bound = Bound::to(&mut tx, here, new.kind, rule.as_ref()).await?;
            begin(&mut tx, tap.space, &id, outcome, &bound, true).await?;
        }
        tap.record(&mut tx, &what, &id, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(id))
    }

    /// An agent wants something done, and leaves that to the owner.
    pub async fn propose_action(
        &self,
        worker: &Worker,
        new: WantedAction<'_>,
        now: i64,
    ) -> Result<Wanted> {
        let space = &*worker.space;
        let mut tx = self.write().await?;
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(Wanted::Fenced);
        }
        let call = json(&(&worker.phase, worker.generation, new.call));
        let same: Option<String> =
            sqlx::query_scalar("SELECT id FROM artifact_actions WHERE space=? AND proposed_by=?")
                .bind(space)
                .bind(&call)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(same) = same {
            return Ok(Wanted::There(same));
        }
        let facts = PhaseFacts::read(&mut tx, space, &worker.phase).await?;
        let (by, own, project) = match facts.map(|facts| facts.is_for) {
            Some(RunFor::Task { task, project }) => (ActionBy::Agent, Some(task), project),
            Some(RunFor::Lead { project }) => (ActionBy::Lead, None, project),
            _ => return Ok(Wanted::NotLinked),
        };
        let task: Option<String> = sqlx::query_scalar(
            "SELECT l.task FROM artifact_links l
            JOIN tasks t ON t.space=l.space AND t.id=l.task
            WHERE l.space=?1 AND l.artifact=?2 AND l.ended IS NULL AND t.project=?3
            AND (?4 IS NULL OR l.task=?4) ORDER BY l.at, l.id LIMIT 1",
        )
        .bind(space)
        .bind(new.artifact)
        .bind(project)
        .bind(own)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(task) = task else {
            return Ok(Wanted::NotLinked);
        };
        if let Some(why) = Touches::Task(&task).refused(&mut tx, space).await? {
            return Ok(Wanted::Refused(why));
        }
        let (kind, version, reading, gone): (String, String, i64, bool) = sqlx::query_as(
            "SELECT kind, version, reading, gone FROM artifacts WHERE space=? AND id=?",
        )
        .bind(space)
        .bind(new.artifact)
        .fetch_one(&mut *tx)
        .await?;
        if reading != new.reading || gone {
            return Ok(Wanted::Newer(reading));
        }
        let input = values_json(new.input);
        let open: Vec<(String, bool)> = sqlx::query_as(
            "SELECT id, action=? AND input=? AND version=? AND task=? AND by=? FROM artifact_actions
            WHERE space=? AND artifact=? AND state='asks'",
        )
        .bind(new.action)
        .bind(&input)
        .bind(&version)
        .bind(&task)
        .bind(by.name())
        .bind(space)
        .bind(new.artifact)
        .fetch_all(&mut *tx)
        .await?;
        if let Some((same, _)) = open.iter().find(|(_, is_same)| *is_same) {
            return Ok(Wanted::There(same.clone()));
        }
        if open.len() >= MOST_WANTED {
            return Ok(Wanted::TooMany);
        }
        let does = what_it_is((&kind, new.kind), new.action, new.input).into_iter();
        let does: Vec<_> = does.map(Action::name).collect();
        let id = new_id(&mut tx, "x").await?;
        sqlx::query(
            "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,
                state,by,proposed_by,task,why,at,reading,does)
            VALUES (?,?,?,?,?,?,?,?,'asks',?,?,?,?,?,?,?)",
        )
        .bind(space)
        .bind(&id)
        .bind(new.artifact)
        .bind(new.action)
        .bind(input)
        .bind(version)
        .bind(new.digest)
        .bind(json(new.words))
        .bind(by.name())
        .bind(call)
        .bind(task)
        .bind(new.why)
        .bind(now)
        .bind(reading)
        .bind(json(&does))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Wanted::There(id))
    }

    /// Keep how it ended, with the link to what it made. `false` if it ended before, or if the owner
    /// said meanwhile whether it happened.
    pub async fn end_action(
        &self,
        space: &str,
        id: &str,
        end: ActionEnd<'_>,
        now: i64,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let done = sqlx::query(
            "UPDATE artifact_actions SET state=?1, says=?2, after=?3, entry=?4, ended_at=?5
            WHERE space=?6 AND id=?7 AND state IN ('running','unsure')",
        )
        .bind(end.state.name())
        .bind(end.says)
        .bind(end.version)
        .bind(end.entry)
        .bind(now)
        .bind(space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(false);
        }
        // A program failure still uses a try, even when the program failed before asking.
        crate::action_rules::finish_attempt(&mut tx, space, id, false).await?;
        crate::flag_ends::attempted(&mut tx, space, Some(id)).await?;
        answered(&mut tx, space, id, end.state, now).await?;
        if let Some(made) = end.made {
            let created = made.direct && end.state == ActionState::Did && !sqlx::query_scalar::<_,bool>(
                "SELECT EXISTS(SELECT 1 FROM artifact_actions x JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
                JOIN artifacts other ON other.space=a.space AND other.kind=a.kind AND other.theirs=?3
                WHERE x.space=?1 AND x.id=?2)"
            ).bind(space).bind(id).bind(made.theirs).fetch_one(&mut *tx).await?;
            let artifact = keep_made(&mut tx, space, id, &made, now).await?;
            sqlx::query("UPDATE artifact_actions SET made=?,created=? WHERE space=? AND id=?")
                .bind(artifact)
                .bind(created)
                .bind(space)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    /// An interrupted action is uncertain unless Orchard never let its program write.
    pub async fn cut_off_actions(&self, space: &str, says: &str, now: i64) -> Result<usize> {
        let mut tx = self.write().await?;
        // Older Hosts filled decided_at even before dispatch. Those moves stay uncertain.
        let never_sent = sqlx::query(
            "UPDATE artifact_actions SET state='did_not', ended_at=?,
                says='Orchard stopped before it allowed this move.'
            WHERE space=? AND state='running' AND decided_at IS NULL
            AND EXISTS (SELECT 1 FROM rollout_moves m
                WHERE m.space=artifact_actions.space AND m.action=artifact_actions.id)",
        )
        .bind(now)
        .bind(space)
        .execute(&mut *tx)
        .await?;
        let stopped =
            crate::holds::stop_waiting(&mut tx, space, crate::holds::Stop::Restart(now)).await?;
        crate::flag_ends::attempted(&mut tx, space, None).await?;
        let unsure = sqlx::query(
            "UPDATE artifact_actions SET state='unsure', says=?, ended_at=?
            WHERE space=? AND state='running'",
        )
        .bind(says)
        .bind(now)
        .bind(space)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        let count = never_sent.rows_affected() + unsure.rows_affected();
        Ok(usize::try_from(count)
            .unwrap_or(usize::MAX)
            .saturating_add(stopped))
    }

    /// The owner found out whether an unsure one happened, or what became of a request without an
    /// answer. One that was tried as often as the owner allows can only stay as it is.
    pub async fn settle_action(
        &self,
        tap: Tap<'_>,
        id: &str,
        happened: bool,
        now: i64,
    ) -> Result<Tapped<String>> {
        let what = json(&("settle action", id, happened));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let artifact: Option<String> = sqlx::query_scalar(
            "SELECT artifact FROM artifact_actions WHERE space=?1 AND id=?2
            AND (state<>'unsure' OR EXISTS (SELECT 1 FROM open_actions WHERE space=?1 AND id=?2))",
        )
        .bind(tap.space)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(artifact) = artifact else {
            return Ok(Refusal::Outdated.into());
        };
        let request = settle(&mut tx, tap.space, id, happened, now).await?;
        let to = match (happened, request) {
            (true, false) => ActionState::Did,
            // Nowhere does a request read as done.
            (true, true) => ActionState::Asked,
            (false, _) => ActionState::DidNot,
        };
        let unsure = sqlx::query(
            "UPDATE artifact_actions SET state=? WHERE space=? AND id=? AND state='unsure'",
        )
        .bind(to.name())
        .bind(tap.space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if !request && unsure.rows_affected() != 1 {
            return Ok(Refusal::Outdated.into());
        }
        count_anew(&mut tx, tap.space, &artifact).await?;
        tap.record(&mut tx, &what, id, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(id.into()))
    }

    /// No to a draft.
    pub async fn decline_action(&self, tap: Tap<'_>, id: &str, now: i64) -> Result<Tapped<String>> {
        let what = json(&("decline action", id));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let artifact: Option<String> = sqlx::query_scalar(
            "UPDATE artifact_actions SET state='declined', decided_by=?, decided_at=?
            WHERE space=? AND id=? AND state='asks' RETURNING artifact",
        )
        .bind(tap.owner)
        .bind(now)
        .bind(tap.space)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(artifact) = artifact else {
            return Ok(Refusal::Outdated.into());
        };
        is_answered(&mut tx, tap.space, id, now).await?;
        count_anew(&mut tx, tap.space, &artifact).await?;
        tap.record(&mut tx, &what, id, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(id.into()))
    }

    pub async fn action(&self, space: &str, id: &str) -> Result<Option<ActionView>> {
        let found = actions(&mut *self.0.begin().await?, space, "x.id=?2", id).await?;
        Ok(found.into_iter().next())
    }

    /// A receipt advances the reading before the source has caught up. Also check
    /// the caller's reading, which can be older than both the receipt and the refresh.
    pub async fn action_progress(
        &self,
        space: &str,
        there: &ArtifactView,
        action: &str,
    ) -> Result<Option<ActionProgress>> {
        Self::action_progress_in(&mut *self.0.acquire().await?, space, there, action).await
    }

    pub(crate) async fn action_progress_in(
        tx: &mut SqliteConnection,
        space: &str,
        there: &ArtifactView,
        action: &str,
    ) -> Result<Option<ActionProgress>> {
        let state: Option<String> = sqlx::query_scalar(
            "SELECT CASE WHEN a.state='did' OR r.state='happened' THEN 'done'
                    WHEN a.state='unsure' OR r.state='no_answer' THEN 'unknown'
                    ELSE 'running' END
             FROM artifact_actions a
             LEFT JOIN action_requests r ON r.space=a.space AND r.action=a.id AND r.replaced=0
             WHERE a.space=?1 AND a.artifact=?2 AND a.action=?3 AND a.version=?4
             AND ((a.state='did' AND (a.read=0 OR a.done>?5 OR a.ended_at>coalesce(?6,0)))
                OR (r.state='happened' AND (a.done>?5 OR r.ended_at>=coalesce(?6,0)))
                OR (a.state IN ('running','unsure','asked') AND EXISTS (
                    SELECT 1 FROM open_actions o WHERE o.space=a.space AND o.id=a.id)))
             ORDER BY a.rowid DESC LIMIT 1",
        )
        .bind(space)
        .bind(&there.id)
        .bind(action)
        .bind(&there.version)
        .bind(there.reading)
        .bind(there.read_at)
        .fetch_optional(tx)
        .await?;
        Ok(state.map(|one| match one.as_str() {
            "done" => ActionProgress::Done,
            "unknown" => ActionProgress::Unknown,
            _ => ActionProgress::Running,
        }))
    }

    /// Those that only the owner can bring on: drafts, those of which nobody knows whether they
    /// happened, and requests without an answer or a next try.
    pub async fn open_actions(&self, space: &str) -> Result<Vec<ActionView>> {
        let open = concat!(
            "x.id IN (SELECT o.id FROM actions_for_owner o WHERE o.space=?1) AND ?2='' AND NOT ",
            asked_twice!()
        );
        actions(&mut *self.0.begin().await?, space, open, "").await
    }
}

/// Whether two rows are the same question of the same rule, `x` and `y`. Each task that came back has one of its own,
/// because the owner lets rules act for each alone. They see it once and answer it once.
macro_rules! same_question {
    () => {
        "y.space=x.space AND y.artifact=x.artifact AND y.action=x.action AND y.version=x.version
        AND y.by='rule' AND x.by='rule' AND y.rests=x.rests AND y.input=x.input
        AND (SELECT t.project FROM tasks t WHERE t.space=y.space AND t.id=y.task)
            =(SELECT t.project FROM tasks t WHERE t.space=x.space AND t.id=x.task)"
    };
}

/// What stands at a question that the owner answered at another task.
macro_rules! answered_elsewhere {
    () => {
        "You answered this already."
    };
}

/// Whether another task had this question `x` first, so that it stands there. One that ended for a reason of its own
/// stands for itself.
macro_rules! asked_twice {
    () => {
        concat!(
            "EXISTS (SELECT 1 FROM artifact_actions y WHERE y.rowid<x.rowid AND y.task<>x.task
            AND (x.state='asks' AND y.state='asks' OR x.state='outdated' AND (x.why='",
            crate::artifact_actions::answered_elsewhere!(),
            "' OR y.state='asks' OR y.state='outdated' AND y.why=x.why)) AND ",
            crate::artifact_actions::same_question!(),
            ")"
        )
    };
}
pub(crate) use {answered_elsewhere, asked_twice, same_question};

/// The owner answered this question, so nobody has to answer the same one of another task.
async fn is_answered(tx: &mut SqliteConnection, space: &str, id: &str, now: i64) -> Result<()> {
    sqlx::query(concat!(
        "UPDATE artifact_actions SET state='outdated', why='",
        answered_elsewhere!(),
        "', ended_at=?3
        WHERE space=?1 AND state='asks' AND id IN (SELECT y.id FROM artifact_actions x JOIN artifact_actions y ON ",
        same_question!(),
        " WHERE x.space=?1 AND x.id=?2 AND x.rests IS NOT NULL AND y.id<>x.id)"
    ))
    .bind(space)
    .bind(id)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// Recent history and every decision still waiting for the owner, newest first.
pub(crate) async fn actions_of(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Vec<ActionView>> {
    let which = format!(
        "x.artifact=?2 AND (x.id IN (
            SELECT x.id FROM artifact_actions x WHERE x.space=?1 AND x.artifact=?2 AND NOT {duplicate}
            ORDER BY x.at DESC, x.rowid DESC LIMIT {MOST_ACTIONS})
        OR (x.id IN (SELECT id FROM actions_for_owner WHERE space=?1 AND artifact=?2)
            AND NOT {duplicate}))",
        duplicate = asked_twice!()
    );
    actions(tx, space, &which, artifact).await
}

async fn actions(
    tx: &mut SqliteConnection,
    space: &str,
    which: &str,
    of: &str,
) -> Result<Vec<ActionView>> {
    let rows = sqlx::query(&format!(
        "SELECT x.space, x.id, x.artifact, x.action, x.runs, x.input, x.settings, x.version, x.digest,
            x.operation, x.words, x.state, x.by, x.task, x.task_gone, x.why, x.at, x.decided_by,
            x.rule, x.decided_at, x.ended_at, x.says, x.made, x.after, x.again_of,
            {COLUMNS}, iif(a.access_denied, 'Access denied', a.title) AS title, a.kind, a.theirs,
            CASE WHEN x.state='unsure' THEN NOT EXISTS
                (SELECT 1 FROM open_actions o WHERE o.space=x.space AND o.id=x.id)
                ELSE 0 END AS tried_again,
            EXISTS(SELECT 1 FROM merge_failures f WHERE f.space=x.space AND f.artifact=x.artifact
                AND f.action=x.action AND f.last=x.id AND f.next_at IS NULL
                AND EXISTS(SELECT 1 FROM actions_for_owner o WHERE o.space=x.space AND o.id=x.id)) AS merge_stopped,
            coalesce(x.task, (SELECT l.task
            FROM artifact_links l WHERE l.space=x.space AND l.artifact=x.artifact
            AND (l.ended IS NULL OR r.replaced=0 AND r.state='no_answer')
            ORDER BY l.ended IS NOT NULL, l.at, l.id LIMIT 1)) AS for_task
        FROM artifact_actions x
        JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
        LEFT JOIN action_requests r ON r.space=x.space AND r.action=x.id
        WHERE x.space=?1 AND {which} ORDER BY x.at DESC, x.rowid DESC"
    ))
    .bind(space)
    .bind(of)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for row in &rows {
        all.push(view(tx, row).await?);
    }
    Ok(all)
}

/// Whether this action was done here since a reading that somebody decided on.
pub(crate) async fn done_since(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    action: &str,
    reading: i64,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artifact_actions
            WHERE space=? AND artifact=? AND action=? AND done>?)",
    )
    .bind(space)
    .bind(artifact)
    .bind(action)
    .bind(reading)
    .fetch_one(tx)
    .await
}

/// The owner did something here, so what rules allow by themselves is counted anew.
pub(crate) async fn count_anew(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<()> {
    sqlx::query("UPDATE artifacts SET in_a_row=0 WHERE space=? AND id=?")
        .bind(space)
        .bind(artifact)
        .execute(tx)
        .await?;
    Ok(())
}

/// What came of an action belongs to the task that it was for, and otherwise to each task of the
/// artifact. Whoever let the action happen read nothing of the rules that count for the new one, so the
/// owner confirms the link first. One that they confirmed before stays so.
async fn keep_made(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    made: &Made<'_>,
    now: i64,
) -> Result<Option<String>> {
    let (kind, words): (String, String) = sqlx::query_as(
        "SELECT a.kind, x.words FROM artifact_actions x
        JOIN artifacts a ON a.space=x.space AND a.id=x.artifact WHERE x.space=? AND x.id=?",
    )
    .bind(space)
    .bind(action)
    .fetch_one(&mut *tx)
    .await?;
    let words: ActionWords = from_json(&words)?;
    let tasks: Vec<String> = sqlx::query_scalar(
        "SELECT l.task FROM artifact_actions x JOIN artifact_links l
            ON l.space=x.space AND l.artifact=x.artifact AND l.ended IS NULL
        WHERE x.space=? AND x.id=? AND x.task_gone=0 AND (x.task IS NULL OR x.task=l.task)
        ORDER BY l.at, l.id",
    )
    .bind(space)
    .bind(action)
    .fetch_all(&mut *tx)
    .await?;
    let role = format!("Came of “{}”", words.title);
    for task in &tasks {
        let new = NewLink {
            kind: &kind,
            theirs: made.theirs,
            place: made.place,
            title: made.title,
            link: made.link,
            task,
            about: About {
                role: &role,
                wants: &[],
                phase: None,
            },
        };
        link(&mut *tx, space, new, (LinkedBy::Owner, action, false), now).await?;
    }
    // Or a rule that makes one after the other would never come to its limit.
    sqlx::query_scalar(
        "UPDATE artifacts SET in_a_row=max(in_a_row, (SELECT a.in_a_row FROM artifact_actions x
            JOIN artifacts a ON a.space=x.space AND a.id=x.artifact WHERE x.space=?1 AND x.id=?4))
        WHERE space=?1 AND kind=?2 AND theirs=?3 RETURNING id",
    )
    .bind(space)
    .bind(kind)
    .bind(made.theirs)
    .bind(action)
    .fetch_optional(tx)
    .await
}

async fn view(tx: &mut SqliteConnection, row: &SqliteRow) -> Result<ActionView> {
    let state: &str = row.try_get("state")?;
    let other = |what: &str| sqlx::Error::Decode(format!("no action has {what}").into());
    let action: String = row.try_get("action")?;
    let runs: Option<String> = row.try_get("runs")?;
    Ok(ActionView {
        id: row.try_get("id")?,
        artifact: row.try_get("artifact")?,
        of: row.try_get("title")?,
        kind: row.try_get("kind")?,
        theirs: row.try_get("theirs")?,
        runs: runs.unwrap_or_else(|| action.clone()),
        action,
        input: values(row.try_get("input")?)?,
        settings: values(row.try_get("settings")?)?,
        version: row.try_get("version")?,
        digest: row.try_get("digest")?,
        operation: row.try_get("operation")?,
        words: from_json(row.try_get("words")?)?,
        state: (ActionState::ALL.into_iter())
            .find(|one| one.name() == state)
            .ok_or_else(|| other(state))?,
        by: ActionBy::named(row.try_get("by")?)?,
        task: row.try_get("task")?,
        for_task: row.try_get("for_task")?,
        task_gone: row.try_get("task_gone")?,
        why: row.try_get("why")?,
        at: row.try_get("at")?,
        decided_by: row.try_get("decided_by")?,
        rule: row.try_get("rule")?,
        decided_at: row.try_get("decided_at")?,
        ended_at: row.try_get("ended_at")?,
        says: row.try_get("says")?,
        made: row.try_get("made")?,
        after: row.try_get("after")?,
        again_of: row.try_get("again_of")?,
        tried_again: row.try_get("tried_again")?,
        merge_stopped: row.try_get("merge_stopped")?,
        request: requests_outside::view(tx, row).await?,
    })
}
