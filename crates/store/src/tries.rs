//! What Orchard sends back by itself because a yes of the owner allows it, and what became of it. See
//! [`orchard_core::tries`].

use std::collections::BTreeMap;

use orchard_core::{
    phase::Status,
    tries::{Check, Ended, Failed, Next, No, Standing, next},
};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    beforehand::{Beforehand, read},
    checks::CheckState,
    request_checks,
    runs::Reason,
    values::{PhaseFacts, from_json, json},
    workers::Worker,
};

/// How a phase stands with the tries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriesView {
    pub waiting: Option<String>,
    /// Of the yes that holds and names this phase, see [`crate::StartsView`]. Otherwise both are 0.
    pub allowed: i64,
    pub used: i64,
    pub next: Next,
    /// Every one that this phase had, oldest first, also under an earlier yes.
    pub all: Vec<TryView>,
}

/// It begins when Orchard sends the work back and ends with the next result, or when the owner opens
/// earlier work again. A run that they continued after a crash is still within it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TryView {
    /// The run that Orchard started for it.
    pub generation: i64,
    /// Which one of how many, counted over the phases of this change under the same approval.
    pub n: i64,
    pub of: i64,
    pub at: String,
    /// What it answers.
    pub no: No,
    pub from: String,
    /// The last save within it.
    pub to: Option<String>,
    /// The agent's own words about its result.
    pub summary: Option<String>,
    /// It did not end yet, so the newest run belongs to it. Whoever wants to know that asks here.
    pub is_open: bool,
}

impl TriesView {
    pub fn is_due(&self) -> bool {
        matches!(self.next, Next::Again(_))
    }

    /// The one that the newest run belongs to.
    pub fn open(&self) -> Option<&TryView> {
        self.all.iter().find(|one| one.is_open)
    }
}

/// How the checks that failed are stored.
fn kept(no: &No) -> (&'static str, String) {
    match no {
        No::NoResult => ("no_result", "[]".into()),
        No::Checks(failed) => {
            let failed = failed
                .iter()
                .map(|one| (&one.name, one.attempt, &one.output));
            ("checks", json(&failed.collect::<Vec<_>>()))
        }
    }
}

fn no(row: &SqliteRow) -> Result<No> {
    if row.try_get::<&str, _>("because")? == "no_result" {
        return Ok(No::NoResult);
    }
    let failed: Vec<(String, i64, String)> = from_json(row.try_get("failed")?)?;
    let failed = failed.into_iter().map(|(name, attempt, output)| Failed {
        name,
        attempt,
        output,
    });
    Ok(No::Checks(failed.collect()))
}

/// The yes under which this phase goes on with a try now, its newest generation, and what goes back.
/// Ask it in the transaction that starts it.
pub(crate) async fn due(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
) -> Result<Option<(Beforehand, i64, No)>> {
    let Some((one, facts)) = covered(tx, space, task, phase).await? else {
        return Ok(None);
    };
    let (last, status) = (facts.generation, facts.status);
    Ok(match next_of(tx, space, &one, phase, status).await? {
        Next::Again(no) => Some((one, last, no)),
        _ => None,
    })
}

/// The newest yes of the task, if it still allows a try, and how the phase stands.
async fn covered(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
) -> Result<Option<(Beforehand, PhaseFacts)>> {
    let one = read(tx, space, Some(task)).await?.remove(task);
    let Some(one) = one.filter(|one| {
        one.may_try().is_some()
            && one.decision(orchard_core::beforehand::Moment::Retry)
                == orchard_core::beforehand::Decision::Start
    }) else {
        return Ok(None);
    };
    Ok(PhaseFacts::read(tx, space, phase)
        .await?
        .map(|facts| (one, facts)))
}

/// Whether the result goes back to its agent first, or can still do that because not every check ended.
/// Nobody else has it until then.
pub(crate) async fn goes_back(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<bool> {
    let task: Option<String> = sqlx::query_scalar("SELECT task FROM phases WHERE space=? AND id=?")
        .bind(space)
        .bind(phase)
        .fetch_one(&mut *tx)
        .await?;
    let Some(task) = task else { return Ok(false) };
    let Some((one, facts)) = covered(tx, space, &task, phase).await? else {
        return Ok(false);
    };
    let next = next_of(tx, space, &one, phase, facts.status).await?;
    Ok(matches!(next, Next::Again(_) | Next::Later))
}

async fn next_of(
    tx: &mut SqliteConnection,
    space: &str,
    one: &Beforehand,
    phase: &str,
    status: Status,
) -> Result<Next> {
    let named = one.begun.iter().find(|named| named.id == phase);
    let Some(named) = named.filter(|_| one.ended.is_none() && one.tries > 0) else {
        return Ok(Next::Nothing);
    };
    let row = sqlx::query(
        "SELECT f.files, n.reason, n.signed_in, p.read_only, f.generation<=f.redo_after AS undone,
        EXISTS(SELECT 1 FROM review_repairs fix WHERE fix.space=f.space AND fix.phase=f.phase AND fix.generation=f.generation) AS repair,
        p.read_only=0 AND NOT EXISTS (SELECT 1 FROM phases l WHERE l.space=p.space
            AND l.task=p.task AND l.line=p.line AND l.position>p.position AND l.read_only=0
            AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space=l.space AND x.phase=l.id))
            AS last_to_change,
        (SELECT r.files FROM results r WHERE r.space=f.space AND r.phase=f.phase
            AND r.generation=f.generation AND r.decision IS NULL AND r.superseded=0
            AND r.publication=f.publication) AS proposed
        FROM phase_facts f JOIN phases p ON p.space=f.space AND p.id=f.phase
        JOIN runs n ON n.space=f.space AND n.phase=f.phase AND n.generation=f.generation
        WHERE f.space=? AND f.phase=?",
    )
    .bind(space)
    .bind(phase)
    .fetch_one(&mut *tx)
    .await?;
    // The owner opened earlier work again since. Or it ran for somebody else than the yes names, or
    // nobody knows for whom.
    if row.try_get("repair")?
        || row.try_get("undone")?
        || row.try_get::<Option<String>, _>("signed_in")? != one.on(phase).signed_in
    {
        return Ok(Next::Nothing);
    }
    let files: Option<String> = row.try_get("files")?;
    let proposed: Option<String> = row.try_get("proposed")?;
    let reason = row.try_get::<Option<&str>, _>("reason")?;
    let no_result = reason.and_then(Reason::named) == Some(Reason::NoResult);
    let ended = match status {
        // Checks are only known for the current save, and a result always is one.
        Status::Result if proposed.is_some() && proposed == files => {
            let mut all = checks(tx, space, phase).await?;
            let of_request = request_checks::of_step(tx, space, one, phase).await?;
            of_request.beside(&mut all);
            Ended::Result(all)
        }
        Status::Stopped | Status::Continue if no_result => Ended::NoResult,
        _ => Ended::Otherwise,
    };
    let rows = sqlx::query(
        "SELECT g.because, g.failed, n.base, (SELECT coalesce(sum(o.aside_files),0) FROM runs o
            WHERE o.space=g.space AND o.phase=g.phase AND o.generation>=g.generation) AS aside
        FROM went_on g JOIN runs n USING(space,phase,generation)
        JOIN workers w USING(space,phase,generation) WHERE g.space=? AND g.phase=? AND g.number=?
            AND g.n IS NOT NULL AND w.undone_after IS NULL ORDER BY g.generation",
    )
    .bind(space)
    .bind(phase)
    .bind(one.number)
    .fetch_all(&mut *tx)
    .await?;
    let mut changed: bool = row.try_get("read_only")?;
    if let Some(last) = rows.last() {
        // Edits that nobody saved are no part of a result, but they are work.
        let unsaved = ended == Ended::NoResult && last.try_get::<i64, _>("aside")? > 0;
        let from: String = last.try_get("base")?;
        changed |= unsaved || files.is_some_and(|files| files != from);
    }
    let before = rows.iter().map(no).collect::<Result<Vec<_>>>()?;
    let next = next(Standing {
        allowed: one.tries,
        used: named.used,
        ended: &ended,
        last_to_change: row.try_get("last_to_change")?,
        before: &before,
        changed,
    });
    // What Orchard left to the owner stays theirs, also if a check runs again and fails.
    if matches!(next, Next::Again(_) | Next::Later)
        && matches!(ended, Ended::Result(_))
        && request_checks::is_left(tx, space, phase, one.number).await?
    {
        return Ok(Next::Nothing);
    }
    Ok(next)
}

async fn checks(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<Vec<Check>> {
    let rows: Vec<(String, String, i64, String, bool)> = sqlx::query_as(
        "SELECT name, state, attempt, output, counts FROM check_states WHERE space=? AND phase=?
        ORDER BY place",
    )
    .bind(space)
    .bind(phase)
    .fetch_all(tx)
    .await?;
    let checks = rows
        .into_iter()
        .map(
            |(name, state, attempt, output, counts)| match CheckState::named(&state) {
                // Another task ran another command under this name on the same commit. Nothing runs
                // this one again before the owner says so.
                _ if !counts => Check::NoAnswer,
                CheckState::Waiting | CheckState::Running => Check::Open,
                CheckState::Pass => Check::Passed,
                CheckState::Fail => Check::Failed(Failed {
                    name,
                    attempt,
                    output,
                }),
                CheckState::Cancelled | CheckState::Skipped | CheckState::Unknown => {
                    Check::NoAnswer
                }
            },
        );
    Ok(checks.collect())
}

/// Counts it, in the transaction that made this worker.
pub(crate) async fn went_on(
    tx: &mut SqliteConnection,
    worker: &Worker,
    one: &Beforehand,
    no: &No,
) -> Result<()> {
    let (because, failed) = kept(no);
    sqlx::query(
        "INSERT INTO went_on(space,phase,generation,number,n,because,failed) VALUES (?,?,?,?,?,?,?)",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .bind(one.number)
    .bind(one.used + 1)
    .bind(because)
    .bind(failed)
    .execute(tx)
    .await?;
    Ok(())
}

/// Every try of each phase, oldest first.
pub(crate) async fn all(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<BTreeMap<String, Vec<TryView>>> {
    let rows = sqlx::query(
        "WITH had AS (SELECT g.*, w.undone_after, (SELECT min(o.generation)-1 FROM went_on o WHERE o.space=g.space
                AND o.phase=g.phase AND o.n IS NOT NULL AND o.generation>g.generation) AS before_next
            FROM went_on g JOIN phases p ON p.space=g.space AND p.id=g.phase
            JOIN workers w ON (w.space,w.phase,w.generation)=(g.space,g.phase,g.generation)
            WHERE g.space=?1 AND g.n IS NOT NULL AND (?2 IS NULL OR p.task=?2)),
        bound AS (SELECT h.*, coalesce(min(h.before_next,h.undone_after),h.before_next,
                h.undone_after) AS last FROM had h),
        ended AS (SELECT h.*, (SELECT min(r.generation) FROM results r WHERE r.space=h.space
                AND r.phase=h.phase AND r.generation>=h.generation
                AND (h.last IS NULL OR r.generation<=h.last)) AS result FROM bound h)
        SELECT e.phase, e.generation, (SELECT count(*) FROM went_on o JOIN phases q ON q.space=o.space
            AND q.id=o.phase JOIN phases p ON p.space=e.space AND p.id=e.phase
            WHERE o.number=e.number AND o.n<=e.n AND q.line IS p.line) AS n, b.tries, n.started_at, n.base, e.because, e.failed,
        e.last IS NULL AND e.result IS NULL AS is_open,
        (SELECT r.summary FROM results r WHERE r.space=e.space AND r.phase=e.phase
            AND r.generation=e.result) AS summary,
        (SELECT s.files FROM saves s WHERE s.space=e.space AND s.phase=e.phase
            AND s.generation>=e.generation AND (e.last IS NULL OR s.generation<=e.last)
            AND (e.result IS NULL OR s.generation<=e.result) ORDER BY s.number DESC LIMIT 1) AS until
        FROM ended e JOIN runs n USING(space,phase,generation)
        JOIN beforehand b ON b.number=e.number ORDER BY e.phase, e.generation",
    )
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await?;
    let mut all: BTreeMap<String, Vec<TryView>> = BTreeMap::new();
    for row in &rows {
        let one = TryView {
            generation: row.try_get("generation")?,
            n: row.try_get("n")?,
            of: row.try_get("tries")?,
            at: row.try_get("started_at")?,
            no: no(row)?,
            from: row.try_get("base")?,
            to: row.try_get("until")?,
            summary: row.try_get("summary")?,
            is_open: row.try_get("is_open")?,
        };
        all.entry(row.try_get("phase")?).or_default().push(one);
    }
    Ok(all)
}

/// `one` is the newest yes of the task.
pub(crate) async fn view(
    tx: &mut SqliteConnection,
    space: &str,
    one: Option<&Beforehand>,
    phase: &str,
    status: Status,
    all: Vec<TryView>,
) -> Result<TriesView> {
    let holds = one.and_then(|one| {
        let mut named = one.phases.iter().chain(&one.begun);
        let named = named.find(|named| named.id == phase);
        named
            .filter(|_| one.ended.is_none())
            .map(|named| (one, named.used))
    });
    Ok(match holds {
        Some((one, used)) => {
            let next = next_of(tx, space, one, phase, status).await?;
            let waiting = match next {
                Next::Again(_) | Next::Later => {
                    one.waiting(orchard_core::beforehand::Moment::Retry, "the retry")
                }
                _ => None,
            };
            TriesView {
                allowed: one.tries,
                used,
                next: if waiting.is_some() {
                    Next::Nothing
                } else {
                    next
                },
                waiting,
                all,
            }
        }
        None => TriesView {
            waiting: None,
            allowed: 0,
            used: 0,
            next: Next::Nothing,
            all,
        },
    })
}
