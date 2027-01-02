use orchard_core::{RunFor, lead::Skip};
use sqlx::{Executor, Result, Sqlite, SqliteConnection};

use crate::{
    Store,
    beforehand::started_for,
    commands::{Refusal, Tap, Tapped, Touches},
    interrupts::{self, Over},
    leads::{Which, hand_up},
    limits,
    values::{PhaseFacts, first, json, one_line},
    workers::Worker,
};

/// For a run that ended at a usage limit when nobody said when that resets.
pub const NO_RESET: i64 = 0;

/// A log line longer than this is cut. The runner hands over at most 4,000 characters at a time,
/// and what a search or a helper agent was given has to arrive whole in any script.
const LOG_BYTES: usize = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// It proposed a result, or a Lead handled its questions.
    Finished,
    Asked,
    /// Someone stopped it.
    Stopped,
    Failed,
    /// The Host does not know, for example because it was not running.
    Lost,
}

const ENDINGS: [(Ending, &str); 5] = [
    (Ending::Finished, "finished"),
    (Ending::Asked, "asked"),
    (Ending::Stopped, "stopped"),
    (Ending::Failed, "failed"),
    (Ending::Lost, "lost"),
];

impl Ending {
    pub(crate) fn name(self) -> &'static str {
        let found = ENDINGS.iter().find(|(known, _)| *known == self);
        found.expect("every ending is listed").1
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        let found = ENDINGS.iter().find(|(_, known)| *known == name);
        found.map(|(ending, _)| *ending)
    }
}

/// Why a run ended without what it was for. Stored beside its [`Ending`], which stays as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The agent ended its turn without a result or a question. Only this one is about the work, see
    /// [`orchard_core::tries`].
    NoResult,
    NotStarted,
    /// The agent never used Orchard's tools.
    NotReached,
    Limit,
    Refused,
    NotAllowed,
    SignedOut,
    Connection,
    /// The tool ended with an error that Orchard does not know.
    Crashed,
    /// Orchard was closed.
    Closed,
    /// Orchard was not running, so nobody knows.
    Lost,
}

const REASONS: [(Reason, &str); 11] = [
    (Reason::NoResult, "no_result"),
    (Reason::NotStarted, "not_started"),
    (Reason::NotReached, "not_reached"),
    (Reason::Limit, "limit"),
    (Reason::Refused, "refused"),
    (Reason::NotAllowed, "not_allowed"),
    (Reason::SignedOut, "signed_out"),
    (Reason::Connection, "connection"),
    (Reason::Crashed, "crashed"),
    (Reason::Closed, "closed"),
    (Reason::Lost, "lost"),
];

impl Reason {
    pub(crate) fn name(self) -> &'static str {
        let found = REASONS.iter().find(|(known, _)| *known == self);
        found.expect("every reason is listed").1
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        let found = REASONS.iter().find(|(_, known)| *known == name);
        found.map(|(reason, _)| *reason)
    }
}

/// A process group with its start time, because the system reuses the number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub group: i64,
    pub started: String,
}

/// Edits a worker left after its last save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    pub reference: String,
    pub files: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
    Said,
    Ran,
    Edited,
    Orchard,
    /// What the program in the closed room of a run printed. It is no agent, and much of what it
    /// says is no problem.
    Room,
    Problem,
}

/// How the store names them. [`LogKind::Room`] has a column instead, see `log_lines`.
const LOG_KINDS: [(LogKind, &str); 5] = [
    (LogKind::Said, "said"),
    (LogKind::Ran, "ran"),
    (LogKind::Edited, "edited"),
    (LogKind::Orchard, "orchard"),
    (LogKind::Problem, "problem"),
];

impl LogKind {
    fn name(self) -> &'static str {
        let named = if self == Self::Room {
            Self::Orchard
        } else {
            self
        };
        let found = LOG_KINDS.iter().find(|(known, _)| *known == named);
        found.expect("every kind is listed").1
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        let found = LOG_KINDS.iter().find(|(_, known)| *known == name);
        found.map(|(kind, _)| *kind)
    }
}

/// A line for a phase's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewLine {
    pub kind: LogKind,
    pub text: String,
    /// It goes on where the line of kind `Said` before it ended, with nothing between them.
    pub goes_on: bool,
    /// What the agent's tool did, as JSON. The store does not read it.
    pub step: Option<String>,
    /// The same with its long texts, if `step` leaves some out.
    pub whole: Option<String>,
}

impl From<(LogKind, &str)> for NewLine {
    fn from((kind, text): (LogKind, &str)) -> Self {
        Self {
            kind,
            text: text.into(),
            goes_on: false,
            step: None,
            whole: None,
        }
    }
}

impl Store {
    /// Whoever is signed in to the tool as it starts, see [`crate::ByItself::signed_in`]. It ends what
    /// the owner approved for somebody else.
    pub async fn runs_for(&self, worker: &Worker, signed_in: &str) -> Result<()> {
        let run =
            sqlx::query("UPDATE runs SET signed_in=? WHERE space=? AND phase=? AND generation=?")
                .bind(signed_in)
                .bind(&worker.space)
                .bind(&worker.phase)
                .bind(worker.generation);
        let mut tx = self.write().await?;
        run.execute(&mut *tx).await?;
        started_for(&mut tx, worker, signed_in).await?;
        limits::runs_for(&mut tx, worker, signed_in).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Record the process of a worker before telling it to go. Without a true answer, do not let
    /// it go: it was fenced meanwhile, or another process or a plugin is already recorded.
    pub async fn record_process(&self, worker: &Worker, process: &Process) -> Result<bool> {
        let recorded = self
            .change(
                sqlx::query(
                    "UPDATE runs SET process_group=?1, process_started=?2
            WHERE space=?3 AND phase=?4 AND generation=?5
            AND (process_group IS NULL OR (process_group=?1 AND process_started=?2))
            AND EXISTS (SELECT 1 FROM workers w WHERE w.space=?3 AND w.phase=?4
                AND w.generation=?5 AND w.state='active')
            AND NOT EXISTS (SELECT 1 FROM plugin_runs p WHERE p.space=?3 AND p.phase=?4
                AND p.generation=?5)",
                )
                .bind(process.group)
                .bind(&process.started)
                .bind(&worker.space)
                .bind(&worker.phase)
                .bind(worker.generation),
            )
            .await?;
        Ok(recorded.rows_affected() == 1)
    }

    /// The owner stops a worker, of a phase or a Lead. It can do nothing more from here on. The
    /// Host still has to end its process, then call [`Store::end_run`] and
    /// [`Store::confirm_stopped`].
    pub async fn stop(&self, tap: Tap<'_>, phase: &str, generation: i64) -> Result<Tapped<Worker>> {
        let what = json(&("stop", phase, generation));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let Some(facts) = PhaseFacts::read(&mut tx, tap.space, phase).await? else {
            return Ok(Refusal::Missing.into());
        };
        let worker = Worker {
            space: tap.space.into(),
            phase: phase.into(),
            generation,
        };
        // One that the owner interrupted has stopped already, and only its going on is left to stop.
        if !stop_by_owner(&mut tx, &worker).await?
            && !interrupts::end(&mut tx, &worker, Over::Stopped, "").await?
        {
            return Ok(Refusal::Outdated.into());
        }
        tap.record(&mut tx, &what, phase, facts.is_for.project())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(worker))
    }

    /// Record how a run ended, and fence the worker if nothing else did. The first ending holds,
    /// so false means there was one. This does not say that its process is gone. A run that the
    /// owner stopped ends as stopped, and one that was fenced did not end normally.
    ///
    /// `limited_until` is when a usage limit resets, in Unix seconds, or [`NO_RESET`]. A Lead that ended in any
    /// way but normally gives its open questions to the owner.
    pub async fn end_run(
        &self,
        worker: &Worker,
        ending: Ending,
        detail: &str,
        limited_until: Option<i64>,
    ) -> Result<bool> {
        let mut limit = None;
        if let Some(until) = limited_until {
            let end = self.at_the_end(worker).await?;
            limit = Some(limits::ReachedLimit { until, end });
        }
        self.end_run_for(worker, ending, None, detail, limit).await
    }

    /// The same with the reason, if the Host knows one. A run that the owner stopped or that was fenced
    /// before did not end because of its work.
    pub async fn end_run_for(
        &self,
        worker: &Worker,
        ending: Ending,
        reason: Option<Reason>,
        detail: &str,
        limit: Option<limits::ReachedLimit>,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let ended = close_run_for(&mut tx, worker, ending, reason, detail, limit).await?;
        tx.commit().await?;
        Ok(ended)
    }

    /// Adds what the Host learned only after it had recorded the end. The same is added once.
    pub async fn add_to_end(&self, worker: &Worker, more: &str) -> Result<()> {
        let add = sqlx::query(
            "UPDATE runs SET detail=trim(detail||' '||?1) WHERE space=?2 AND phase=?3
            AND generation=?4 AND ending IS NOT NULL AND instr(detail,?1)=0",
        )
        .bind(more)
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation);
        self.change(add).await?;
        Ok(())
    }

    /// Record what the Host found after the worker's last save, once nothing of it is running.
    /// `None` means there was nothing. False means it may still run or this was recorded before.
    pub async fn set_aside(&self, worker: &Worker, found: Option<&SetAside>) -> Result<bool> {
        let recorded = self
            .change(
                sqlx::query(
                    "UPDATE runs SET aside_ref=?1, aside_files=?2
            WHERE space=?3 AND phase=?4 AND generation=?5 AND aside_files IS NULL
            AND EXISTS (SELECT 1 FROM workers w WHERE w.space=?3 AND w.phase=?4
                AND w.generation=?5 AND w.stopped=1)",
                )
                .bind(found.map(|found| &found.reference))
                .bind(found.map_or(0, |found| found.files))
                .bind(&worker.space)
                .bind(&worker.phase)
                .bind(worker.generation),
            )
            .await?;
        Ok(recorded.rows_affected() == 1)
    }

    /// Add lines to a phase's log and return the number of the last one. A worker that ended can
    /// still have output on its way.
    pub async fn log(&self, worker: &Worker, lines: &[(LogKind, &str)]) -> Result<i64> {
        let lines: Vec<_> = lines.iter().map(|line| (*line).into()).collect();
        self.log_steps(worker, &lines).await
    }

    /// The same for lines that can say what the agent's tool did.
    pub async fn log_steps(&self, worker: &Worker, lines: &[NewLine]) -> Result<i64> {
        let mut tx = self.write().await?;
        let n = add_lines(&mut tx, worker, lines).await?;
        tx.commit().await?;
        Ok(n)
    }
}

/// See [`Store::log`].
pub(crate) async fn add_lines(
    tx: &mut SqliteConnection,
    worker: &Worker,
    lines: &[NewLine],
) -> Result<i64> {
    let shown = lines.iter().map(|line| {
        let shown = first(&line.text, LOG_BYTES);
        let cut = if shown.len() < line.text.len() {
            "…"
        } else {
            ""
        };
        let from_room = i64::from(line.kind == LogKind::Room);
        let text = format!("{shown}{cut}");
        let goes_on = i64::from(line.goes_on);
        (
            line.kind.name(),
            text,
            from_room,
            goes_on,
            &line.step,
            &line.whole,
        )
    });
    // One statement for all of them, because everybody else who writes waits for it.
    sqlx::query(
        "INSERT INTO log_lines(space,phase,n,generation,kind,text,from_room,goes_on,step,whole)
        SELECT ?1,?2,l.key+1+(SELECT coalesce(max(n),0) FROM log_lines WHERE space=?1 AND phase=?2),
            ?3,l.value->>0,l.value->>1,l.value->>2,l.value->>3,l.value->>4,l.value->>5
        FROM json_each(?4) l ORDER BY l.key",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .bind(json(&shown.collect::<Vec<_>>()))
    .execute(&mut *tx)
    .await?;
    sqlx::query_scalar("SELECT coalesce(max(n),0) FROM log_lines WHERE space=? AND phase=?")
        .bind(&worker.space)
        .bind(&worker.phase)
        .fetch_one(tx)
        .await
}

pub(crate) async fn fence(tx: &mut SqliteConnection, worker: &Worker) -> Result<bool> {
    let fenced = sqlx::query(
        "UPDATE workers SET state='fenced'
        WHERE space=? AND phase=? AND generation=? AND state='active'",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .execute(tx)
    .await?;
    Ok(fenced.rows_affected() == 1)
}

/// The owner stops this run. `false` if it was not at work any more.
pub(crate) async fn stop_by_owner(tx: &mut SqliteConnection, worker: &Worker) -> Result<bool> {
    if !fence(tx, worker).await? {
        return Ok(false);
    }
    sqlx::query("UPDATE runs SET owner_stopped=1 WHERE space=? AND phase=? AND generation=?")
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .execute(tx)
        .await?;
    Ok(true)
}

/// See [`Store::end_run`]. Asking and finishing do this in the transaction that saves.
pub(crate) async fn close_run(
    tx: &mut SqliteConnection,
    worker: &Worker,
    ending: Ending,
) -> Result<bool> {
    close_run_for(tx, worker, ending, None, "", None).await
}

/// The end of a run of which nothing began, so nothing has to be waited for. Its log says it too.
pub(crate) async fn end_unbegun(
    tx: &mut SqliteConnection,
    worker: &Worker,
    detail: &str,
) -> Result<()> {
    if close_run_for(tx, worker, Ending::Stopped, None, detail, None).await? {
        add_lines(tx, worker, &[(LogKind::Orchard, detail).into()]).await?;
    }
    Ok(())
}

/// See [`Store::end_run_for`].
pub(crate) async fn close_run_for(
    tx: &mut SqliteConnection,
    worker: &Worker,
    ending: Ending,
    reason: Option<Reason>,
    detail: &str,
    limit: Option<limits::ReachedLimit>,
) -> Result<bool> {
    let was_active = fence(tx, worker).await?;
    let reason = reason.filter(|reason| was_active || *reason != Reason::NoResult);
    let ending = match ending {
        Ending::Finished | Ending::Asked if !was_active => Ending::Stopped,
        _ => ending,
    };
    let ended = sqlx::query(
        "UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),
        ending=iif(owner_stopped=1,'stopped',?), reason=iif(owner_stopped=1,NULL,?), detail=?,
        limited_until=? WHERE space=? AND phase=? AND generation=? AND ending IS NULL",
    )
    .bind(ending.name())
    .bind(reason.map(Reason::name))
    .bind(one_line(detail))
    .bind(limit.map(|limit| limit.until))
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .execute(&mut *tx)
    .await?;
    if ended.rows_affected() == 0 {
        return Ok(false);
    }
    if let Some(limit) = limit {
        limits::reached(tx, worker, limit).await?;
    }
    let facts = PhaseFacts::read(tx, &worker.space, &worker.phase).await?;
    // The end of an older run says nothing about questions the next Lead has.
    let newest = facts.filter(|facts| facts.generation == worker.generation);
    if let Some(RunFor::Lead { project }) = newest.map(|facts| facts.is_for)
        // The same Lead goes on with them in a moment, or whoever ends that hands them up.
        && !interrupts::waits(tx, &worker.space, &worker.phase).await?
    {
        // A normal end leaves the questions that came by themselves meanwhile for the next run.
        let which = match ending {
            Ending::Finished => Which::Its,
            _ => Which::All,
        };
        let why = Skip::NotHandled;
        hand_up(tx, &worker.space, &project, which, why).await?;
    }
    Ok(true)
}

/// `workers w` with their phases `p` and the task `t` that each is for, including
/// readers of logs and review requests. A thread is never a project.
macro_rules! workers {
    () => {
        "workers w JOIN phases p ON p.space=w.space AND p.id=w.phase
        JOIN phase_owners own ON own.space=w.space AND own.phase=w.phase
        LEFT JOIN tasks t ON t.space=p.space AND t.id=own.task"
    };
}
pub(crate) use workers;
const WORKERS: &str = workers!();

/// Whose workers something is about.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Of<'a> {
    Phase(&'a str),
    Task(&'a str),
    /// With its Lead.
    Project(&'a str),
}

impl<'a> Of<'a> {
    /// What selects them from [`WORKERS`], and the one value it needs as `?2`.
    fn sql(self) -> (&'static str, &'a str) {
        match self {
            Self::Phase(id) => ("p.id=?2", id),
            Self::Task(id) => ("t.id=?2", id),
            Self::Project(id) => ("coalesce(p.project,t.project)=?2", id),
        }
    }
}

/// See [`Store::running_in`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtWork {
    pub phase: String,
    pub generation: i64,
    /// `None` in a thread, which belongs to none.
    pub project: Option<String>,
    /// `None` for the project's Lead, and in a thread.
    pub task: Option<String>,
    /// That of the phase.
    pub name: String,
}

/// Every worker that is at work, those of no step last, also one whose agent the Host still prepares.
pub(crate) async fn at_work<'e>(
    db: impl Executor<'e, Database = Sqlite>,
    space: &str,
    of: Of<'_>,
) -> Result<Vec<AtWork>> {
    let (which, id) = of.sql();
    type Row = (String, i64, Option<String>, Option<String>, String);
    let found: Vec<Row> = sqlx::query_as(&format!(
        "SELECT w.phase, w.generation, coalesce(p.project,t.project), t.id, p.name FROM {WORKERS}
        WHERE w.space=?1 AND {which} AND w.state='active' ORDER BY p.task IS NULL, w.rowid"
    ))
    .bind(space)
    .bind(id)
    .fetch_all(db)
    .await?;
    let found = found.into_iter();
    let found = found.map(|(phase, generation, project, task, name)| AtWork {
        phase,
        generation,
        project,
        task,
        name,
    });
    Ok(found.collect())
}

/// Ends those of `waits`, each phase with its generation, that are still at work here. They wait for
/// room on the disk, and nothing of them was made. If a displayed waiter began, the caller must
/// roll back the tap. One that has ended since is no longer among the active generations.
pub(crate) async fn end_waiting(
    tx: &mut SqliteConnection,
    space: &str,
    of: Of<'_>,
    waits: &[(String, i64)],
    shown: &[(String, i64)],
) -> Result<Option<Vec<Worker>>> {
    let mut ended = vec![];
    for one in at_work(&mut *tx, space, of).await? {
        let key = (one.phase, one.generation);
        if waits.contains(&key) {
            ended.extend(cut_off(tx, space, Of::Phase(&key.0)).await?);
        } else if shown.contains(&key) {
            return Ok(None);
        }
    }
    Ok(Some(ended))
}

impl Store {
    /// The workers that were cut off and whose run has no end yet. The Host asks for them if it may
    /// have missed them, because nothing can cut them off a second time. A Lead whose time is up is
    /// for [`Store::hand_up_overdue`].
    pub async fn still_cut_off(&self, space: &str) -> Result<Vec<Worker>> {
        let found: Vec<(String, i64)> = sqlx::query_as(
            "SELECT phase,generation FROM workers JOIN runs USING(space,phase,generation)
            LEFT JOIN run_deadlines d USING(space,phase,generation)
            WHERE space=? AND state='fenced' AND ending IS NULL
            AND (owner_stopped=1 OR d.at IS NULL OR d.at>unixepoch()) ORDER BY phase",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let found = found.into_iter().map(|(phase, generation)| Worker {
            space: space.into(),
            phase,
            generation,
        });
        Ok(found.collect())
    }
}

/// The owner stops all of these. The Host must stop the ones this gives, as after [`Store::stop`].
pub(crate) async fn cut_off(
    tx: &mut SqliteConnection,
    space: &str,
    of: Of<'_>,
) -> Result<Vec<Worker>> {
    let (which, id) = of.sql();
    let these = format!(
        "SELECT w.phase, w.generation FROM {WORKERS}
            WHERE w.space=?1 AND {which} AND w.state='active'"
    );
    sqlx::query(&format!(
        "UPDATE runs SET owner_stopped=1 WHERE space=?1 AND (phase, generation) IN ({these})"
    ))
    .bind(space)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let cut_off: Vec<(String, i64)> = sqlx::query_as(&format!(
        "UPDATE workers SET state='fenced' WHERE space=?1 AND (phase, generation) IN ({these})
        RETURNING phase, generation"
    ))
    .bind(space)
    .bind(id)
    .fetch_all(tx)
    .await?;
    let cut_off = cut_off.into_iter().map(|(phase, generation)| Worker {
        space: space.into(),
        phase,
        generation,
    });
    Ok(cut_off.collect())
}
