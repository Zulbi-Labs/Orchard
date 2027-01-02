//! The right to open a draft for one task without a tap, which the owner gives with the approval of its
//! design. It says nothing about starting, accepting, making ready or merging. See decision 014.

use orchard_core::{
    artifact::Who,
    may_create::{Bound, Right},
};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    Store,
    commands::{Refusal, Tap, Tapped, Touches},
    tasks::project_of,
    values::{from_json, json},
    wishes::{CreateRule, Gives, Stops, StoredBound, ToCreate},
};

/// What the owner says yes to beside the design: the place, the artifact type that opens one there with the digest
/// of how, and the whole sentence.
#[derive(Clone, Copy, Debug)]
pub struct DraftRight<'a> {
    pub bound: &'a Bound,
    pub kind: &'a str,
    pub digest: &'a str,
    pub says: &'a str,
}

/// The newest one of a task, for the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftRightView {
    pub number: i64,
    pub says: String,
    pub by: String,
    pub at: i64,
    pub reviews: Option<crate::ReviewPermission>,
}

/// Those that count, whatever became of them so far. One that is out of this list never comes back,
/// because each number in it only goes up.
const COUNT: &str = "a.ended_at IS NULL
    AND a.publication=(SELECT max(b.number) FROM publications b WHERE b.space=a.space AND b.task=a.task)
    AND a.revision=(SELECT max(v.number) FROM revisions v WHERE v.space=a.space AND v.task=a.task)
    AND NOT EXISTS (SELECT 1 FROM pauses p JOIN tasks t ON t.space=p.space AND t.project=p.project
        WHERE t.space=a.space AND t.id=a.task AND p.number>a.pause)";

/// Only accept reserves the rest of this change under this approval, including a draft already on its way.
const RESERVED: &str = "SELECT h.line FROM result_decisions d
    JOIN results r ON r.space=d.space AND r.id=d.result
    JOIN phases h ON h.space=r.space AND h.id=r.phase
    WHERE d.space=a.space AND h.task=a.task AND r.publication=a.publication
        AND d.only_accept=1 AND h.line IS NOT NULL";
// The owner's acceptance can be for a later phase than the draft, even when the files are the same.
const OWNER_SENDS: &str =
    "EXISTS (SELECT 1 FROM task_results t JOIN result_decisions d USING(space,result)
    WHERE t.space=a.space AND t.task=a.task AND t.line=p.line AND d.pending_send IS NOT NULL)";

/// The project is paused since before the right was given, so it waits until the project goes on.
const PAUSED: &str = "EXISTS (SELECT 1 FROM pauses p JOIN tasks t ON t.space=p.space
    AND t.project=p.project WHERE t.space=a.space AND t.id=a.task AND p.ended_at IS NULL)";

/// In the transaction that approved the design, for that approval. Every earlier one ends with an
/// approval, also with one that gives none.
pub(crate) async fn give(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    task: &str,
    right: DraftRight<'_>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO draft_rights(space,task,publication,revision,pause,kind,digest,binds,says,set_by,
            set_at)
        SELECT ?1, ?2, (SELECT max(number) FROM publications WHERE space=?1 AND task=?2),
            (SELECT max(number) FROM revisions WHERE space=?1 AND task=?2),
            (SELECT coalesce(max(p.number),0) FROM pauses p JOIN tasks t ON t.space=p.space
                AND t.project=p.project WHERE t.space=?1 AND t.id=?2),
            ?3, ?4, ?5, ?6, ?7, CAST(unixepoch('subsec')*1000 AS INTEGER)",
    )
    .bind(tap.space)
    .bind(task)
    .bind(right.kind)
    .bind(right.digest)
    .bind(json(&StoredBound::from(right.bound)))
    .bind(right.says)
    .bind(tap.owner)
    .execute(tx)
    .await?;
    Ok(())
}

// Retire unstarted reviews with the owner's stop. A trigger on review_rights
// would run on restore too, including in copies without beforehand_phases.
pub(crate) async fn stop_rechecks(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE beforehand_phases AS p SET retired=1
        WHERE p.space=?1 AND EXISTS (
            SELECT 1 FROM repair_rechecks c JOIN review_questions q ON q.space=c.space AND q.seq=c.seq
            JOIN review_batches b ON b.space=q.space AND b.id=q.batch
            JOIN review_rights a ON a.space=b.space AND a.number=b.allowed_by
            WHERE c.space=p.space AND c.phase=p.phase AND c.follows=p.follows
              AND a.task=?2 AND a.starts_with=p.number AND (a.ended IS NOT NULL OR EXISTS (
                SELECT 1 FROM review_repairs f WHERE f.space=c.space AND f.seq=c.seq AND f.taken_over))
              AND NOT EXISTS (SELECT 1 FROM workers w WHERE w.space=c.space AND w.phase=c.phase AND w.generation>c.follows))")
        .bind(space).bind(task).execute(tx).await?;
    Ok(())
}

/// The owner takes it back, or said no to a pull request of this task.
pub(crate) async fn end(
    tx: &mut SqliteConnection,
    (space, task): (&str, &str),
    by: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE draft_rights SET ended_by=?, ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
        WHERE space=? AND task=? AND ended_at IS NULL",
    )
    .bind(by)
    .bind(space)
    .bind(task)
    .execute(&mut *tx)
    .await?;
    stop_rechecks(tx, space, task).await
}

pub(crate) async fn disconnect(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    project: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE draft_rights SET ended_by=?1, ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
        WHERE space=?2 AND ended_at IS NULL AND task IN
            (SELECT id FROM tasks WHERE space=?2 AND project=?3)",
    )
    .bind(tap.owner)
    .bind(tap.space)
    .bind(project)
    .execute(tx)
    .await?;
    Ok(())
}

/// What a tap that also gives this has to compare. Empty without it, as it was before.
pub(crate) fn told(right: Option<DraftRight<'_>>) -> String {
    right.map_or_else(String::new, |right| json(&("drafts", right.says)))
}

/// Each result that a draft can be opened for now, or that goes onto the one that is open, with its files.
/// Only the newest one of the last phase that is on and changes files, handed in under the same approval, and not
/// sent back. If somebody closed or merged that draft, changed it, or the owner sent something themselves,
/// nothing goes there without them.
pub(crate) async fn due(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    after_pause: bool,
) -> Result<Vec<(ToCreate, String)>> {
    find(tx, space, task, "s.state<>'opened'", after_pause).await
}

/// What will be due once the draft that is on its way now is open.
pub(crate) async fn due_then(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<(ToCreate, String)>> {
    find(tx, space, Some(task), "0", false).await
}

/// `keeps` says which states of a sending keep the next one away.
async fn find(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    keeps: &str,
    after_pause: bool,
) -> Result<Vec<(ToCreate, String)>> {
    let rows = sqlx::query(&format!(
        "SELECT p.project, p.task, p.line, r.id AS result, r.files, a.number, a.kind,
            (SELECT s.artifact FROM sendings s WHERE s.space=p.space AND s.line=p.line
                AND s.state<>'set_aside' AND s.later IS NULL) artifact
        FROM draft_rights a
        JOIN phases p ON p.space=a.space AND p.task=a.task AND p.read_only=0
            AND NOT EXISTS (SELECT 1 FROM phases l WHERE l.space=p.space AND l.task=p.task
                AND l.line=p.line AND l.position>p.position AND l.read_only=0
                AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space=l.space AND x.phase=l.id))
        JOIN results r ON r.space=p.space AND r.phase=p.id AND r.superseded=0
            AND r.publication=a.publication AND r.decision IS NOT 'sent_back'
        WHERE a.space=?1 AND (?2 IS NULL OR a.task=?2) AND {COUNT} AND (?3 OR NOT {PAUSED})
        AND NOT {OWNER_SENDS}
        AND p.line NOT IN ({RESERVED})
        AND NOT EXISTS (SELECT 1 FROM phase_facts f JOIN phases b ON b.space=f.space AND b.id=f.phase
            WHERE f.space=p.space AND f.task=p.task AND f.is_first AND b.line=p.line
            AND f.started_from IS r.files)
        AND NOT EXISTS (SELECT 1 FROM create_wishes n WHERE n.space=p.space AND n.line=p.line
            AND n.state='declined' AND n.back IS NULL)
        AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=a.space AND d.task=a.task
            AND d.taken_up IS NULL)
        AND NOT EXISTS (SELECT 1 FROM sendings s WHERE s.space=p.space AND s.line=p.line
            AND s.state<>'set_aside' AND s.later IS NULL
            AND (s.by_design IS NULL OR {keeps} OR s.files=r.files
                OR s.state='opened' AND (s.stood<>'open' OR s.as_sent=0)))
        ORDER BY r.rowid"
    ))
    .bind(space)
    .bind(task)
    .bind(after_pause)
    .fetch_all(&mut *tx)
    .await?;
    let mut due = Vec::new();
    for row in &rows {
        if let Some(id) = row.try_get::<Option<&str>, _>("artifact")?
            && crate::artifacts::place_rest_in(tx, space, id)
                .await?
                .is_some()
        {
            continue;
        }
        let one = ToCreate {
            kind: row.try_get("kind")?,
            project: row.try_get("project")?,
            line: row.try_get("line")?,
            task: row.try_get("task")?,
            result: row.try_get("result")?,
            rule: Gives::Design(row.try_get("number")?),
            wish: None,
            required_how: None,
            is_new: true,
            came_back: None,
            needs: None,
        };
        due.push((one, row.try_get("files")?));
    }
    Ok(due)
}

/// Why this one does nothing now, or `None` if it counts.
pub(crate) async fn rests(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    number: i64,
    result: &str,
) -> Result<Option<Stops>> {
    let found: Option<(bool, bool)> = sqlx::query_as(&format!(
        "SELECT {COUNT} AND NOT {OWNER_SENDS} AND p.line NOT IN ({RESERVED}), {PAUSED} FROM draft_rights a JOIN phases p ON p.space=a.space AND p.task=a.task JOIN results r ON r.space=p.space AND r.phase=p.id AND r.id=?4
        WHERE a.space=?1 AND a.task=?2 AND a.number=?3"
    ))
    .bind(space)
    .bind(task)
    .bind(number)
    .bind(result)
    .fetch_optional(tx)
    .await?;
    Ok(match found {
        Some((true, false)) => None,
        Some((_, true)) => Some(Stops::Paused),
        _ => Some(Stops::RuleEnded),
    })
}

pub(crate) async fn rule(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    number: i64,
    line: Option<&str>,
) -> Result<Option<CreateRule>> {
    let row = sqlx::query(&format!(
        "SELECT a.* FROM draft_rights a WHERE a.space=? AND a.task=? AND a.number=? AND {COUNT}
            AND (?4 IS NULL OR ?4 NOT IN ({RESERVED}))"
    ))
    .bind(space)
    .bind(task)
    .bind(number)
    .bind(line)
    .fetch_optional(tx)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let bound: StoredBound = from_json(row.try_get("binds")?)?;
    Ok(Some(CreateRule {
        number,
        kind: row.try_get("kind")?,
        right: Right {
            who: Who::ByItself,
            draft: true,
            words: false,
            bound: bound.into(),
        },
        says: row.try_get("says")?,
        digest: row.try_get("digest")?,
        by: row.try_get("set_by")?,
        at: row.try_get("set_at")?,
    }))
}

/// The one that counts for this task.
pub(crate) async fn view(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Option<DraftRightView>> {
    let row: Option<(i64, String, String, i64)> = sqlx::query_as(&format!(
        "SELECT a.number, a.says, a.set_by, a.set_at FROM draft_rights a
        WHERE a.space=? AND a.task=? AND {COUNT} ORDER BY a.number DESC LIMIT 1"
    ))
    .bind(space)
    .bind(task)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((number, says, by, at)) = row else {
        return Ok(None);
    };
    let current = sqlx::query(
        "SELECT a.builder, coalesce(h.agent,b.account) AS account,
        a.reviewers, a.starts, a.rounds, a.answer, a.known_as,
        (SELECT 1 FROM repair_rights WHERE number=a.number) AS repair FROM review_rights a
        JOIN beforehand b ON b.number=a.starts_with AND b.ended IS NULL
        JOIN beforehand_phases h ON h.number=b.number AND h.phase=a.builder AND NOT h.retired
        WHERE a.space=? AND a.task=? AND a.draft=? AND a.ended IS NULL",
    )
    .bind(space)
    .bind(task)
    .bind(number)
    .fetch_optional(tx)
    .await?;
    let reviews = current
        .map(|row| -> Result<_> {
            Ok(crate::ReviewPermission {
                builder: row.try_get("builder")?,
                account: row.try_get("account")?,
                known_as: row.try_get("known_as")?,
                repair: row.try_get("repair")?,
                reviewers: from_json(row.try_get("reviewers")?)?,
                starts: row.try_get("starts")?,
                rounds: row.try_get("rounds")?,
                answer: row.try_get("answer")?,
            })
        })
        .transpose()?;
    Ok(Some(DraftRightView {
        reviews,
        number,
        says,
        by,
        at,
    }))
}

impl Store {
    pub async fn drafts_after_move(
        &self,
        space: &str,
        artifact: &str,
    ) -> Result<Vec<(String, i64)>> {
        sqlx::query_as(&format!(
            "SELECT DISTINCT a.task,a.number FROM draft_rights a JOIN sendings s
            ON s.space=a.space AND s.by_design=a.number AND s.task=a.task
            WHERE a.space=? AND s.artifact=? AND s.later IS NULL AND NOT s.let_be
            AND (s.state='opened' AND s.is_draft AND s.stood='open' AND s.as_sent
                OR s.state IN ('sending','half') AND NOT s.rule_ended) AND {COUNT}"
        ))
        .bind(space)
        .bind(artifact)
        .fetch_all(&self.0)
        .await
    }

    /// The one that counts for this task now.
    pub async fn draft_right(&self, space: &str, task: &str) -> Result<Option<DraftRightView>> {
        view(&mut *self.0.begin().await?, space, task).await
    }

    /// The draft number identifies the one review choice made with that same approval.
    pub async fn end_review_reads(
        &self,
        tap: Tap<'_>,
        task: &str,
        draft: i64,
    ) -> Result<Tapped<()>> {
        let what = json(&("end review reads", task, draft));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let done = sqlx::query(
            "UPDATE review_rights SET ended=CAST(unixepoch('subsec')*1000 AS INTEGER)
            WHERE space=? AND task=? AND draft=? AND ended IS NULL",
        )
        .bind(tap.space)
        .bind(task)
        .bind(draft)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(Refusal::Outdated.into());
        }
        stop_rechecks(&mut tx, tap.space, task).await?;
        let project = project_of(&mut tx, tap.space, task).await?;
        tap.record(&mut tx, &what, task, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// From now on nothing of this task goes to its place without the owner. What is there stays.
    /// `number` is what they saw.
    pub async fn end_drafts(&self, tap: Tap<'_>, task: &str, number: i64) -> Result<Tapped<()>> {
        let what = json(&("end drafts", task, number));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let there = view(&mut tx, tap.space, task).await?;
        if there.is_none_or(|one| one.number != number) {
            return Ok(Refusal::Outdated.into());
        }
        end(&mut tx, (tap.space, task), tap.owner).await?;
        let project = project_of(&mut tx, tap.space, task).await?;
        tap.record(&mut tx, &what, task, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}
