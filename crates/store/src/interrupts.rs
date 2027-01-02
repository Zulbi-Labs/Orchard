//! The owner interrupts an agent at work and gives it their words first. One tap keeps the words, ends
//! the run and is the right to start the same agent once more in the same conversation. See decision 003.

use std::time::{Duration, SystemTime};

use orchard_core::{
    Disposition, RoutePolicy, RunFor, Trigger,
    handoff::{Asker, Blocked},
    lead::Skip,
    needs_person::Action,
};
use sqlx::{Result, SqliteConnection, sqlite::SqliteRow};
use tokio::time::Instant;

use crate::{
    Store,
    board::tick,
    commands::{Refusal, Tap},
    conversations::goes_on_after,
    leads::{Which, allow_time, hand_up, next_run},
    limits::is_at_limit,
    needs_person::{About, held_since},
    pauses::{For, PauseShown},
    projects::{dispatch, kind_named},
    runs::stop_by_owner,
    values::{PhaseFacts, from_json},
    workers::{
        Asks, Handed, Next, Order, Progress, Reach, Saving, Worker, hand_over, save_in, startable,
    },
};

/// The moment after which an interrupt starts nothing any more.
#[derive(Clone, Copy, Debug)]
pub struct Until {
    steady: Instant,
    clock: SystemTime,
}

impl Until {
    pub fn after(time: Duration) -> Self {
        Self {
            steady: Instant::now() + time,
            clock: SystemTime::now() + time,
        }
    }

    /// By either of them. The steady one stands still while the computer sleeps, and somebody can set the
    /// other one back.
    pub fn is_over(self) -> bool {
        Instant::now() >= self.steady || SystemTime::now() >= self.clock
    }
}

/// For how many seconds the tap counts, including time spent waiting for a task place.
const COUNTS: i64 = 60 * 60;

/// What stands in the log of the saves. The agent made these edits and had not saved them.
const EDITS: &str = "What it had not saved when you interrupted it";

/// Why nothing started, although the owner interrupted an agent. Their words wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// The owner stopped it after all.
    Stopped,
    Paused,
    Dropped,
    NewDesign,
    LeadChanged,
    /// The owner refreshed the project's Lead.
    Refreshed,
    /// Something else that the agent works from is another one.
    Changed,
    /// Another run began there.
    Overtaken,
    /// The owner took the words back.
    TakenBack,
    Limit,
    /// Somebody else is signed in, or nobody knows who.
    SignedIn,
    /// Nobody could prove that the run is over.
    NotConfirmed,
    /// Too much time passed since the tap.
    TooLate,
    /// What the agent had not saved is not all there.
    Edits,
    /// The same agent cannot go on.
    NotSame,
    /// The account or its tool cannot be used now, or a person starts every agent there since. A sentence
    /// says why.
    Refused,
    /// Orchard went back to older data.
    GoneBack,
}

const OVERS: [(Over, &str); 17] = [
    (Over::Stopped, "stopped"),
    (Over::Paused, "paused"),
    (Over::Dropped, "dropped"),
    (Over::NewDesign, "new_design"),
    (Over::LeadChanged, "lead_changed"),
    (Over::Refreshed, "refreshed"),
    (Over::Changed, "changed"),
    (Over::Overtaken, "overtaken"),
    (Over::TakenBack, "taken_back"),
    (Over::Limit, "limit"),
    (Over::SignedIn, "signed_in"),
    (Over::NotConfirmed, "not_confirmed"),
    (Over::TooLate, "too_late"),
    (Over::Edits, "edits"),
    (Over::NotSame, "not_same"),
    (Over::Refused, "refused"),
    (Over::GoneBack, "gone_back"),
];

impl Over {
    fn name(self) -> &'static str {
        let found = OVERS.iter().find(|(known, _)| *known == self);
        found.expect("every end is listed").1
    }

    fn named(name: &str) -> Option<Self> {
        let found = OVERS.iter().find(|(_, known)| *known == name);
        found.map(|(over, _)| *over)
    }
}

/// What became of the owner's interrupt of a run, as long as no other run began with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterruptView {
    /// The same agent goes on as soon as the end of this run is proven.
    GoesOn,
    /// It does not, and the words wait. Beside it Orchard's own sentence, or nothing.
    Over(Over, String),
}

/// Who gets the edits that an interrupted run had not saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditsTo {
    /// Its agent, as soon as it goes on.
    Next,
    /// The run with this number began with them.
    Run(i64),
}

impl InterruptView {
    /// From the column that [`interrupt`] makes: what still stands of it, and who gets the edits.
    pub(crate) fn from(row: &SqliteRow) -> Result<(Option<Self>, Option<EditsTo>)> {
        use sqlx::Row;
        let Some(written) = row.try_get::<Option<&str>, _>("interrupt")? else {
            return Ok((None, None));
        };
        let (started, ended, says, takes): (Option<i64>, Option<String>, String, i64) =
            from_json(written)?;
        let gets = |edits_to| (takes == 1).then_some(edits_to);
        Ok(match (started, ended) {
            (Some(next), _) => (None, gets(EditsTo::Run(next))),
            (None, None) => (Some(Self::GoesOn), gets(EditsTo::Next)),
            (None, Some(ended)) => {
                let over = Over::named(&ended).unwrap_or(Over::Changed);
                (Some(Self::Over(over, says)), None)
            }
        })
    }
}

/// Whether an agent that goes on in the phase `p` takes along what it had not saved. A step that only
/// reads begins with untouched files, and a thread keeps none.
macro_rules! takes_edits {
    () => {
        "(p.task IS NOT NULL AND p.read_only=0 OR p.task IS NULL AND p.project IS NOT NULL)"
    };
}

/// The interrupt of the run `r` and the run that began with it, as JSON.
macro_rules! interrupt {
    () => {
        concat!(
            "(SELECT json_array(i.started,i.ended,i.says,",
            crate::interrupts::takes_edits!(),
            ") FROM interrupts i JOIN phases p ON p.space=i.space AND p.id=i.phase
            WHERE i.space=r.space AND i.phase=r.phase AND i.generation=r.generation) AS interrupt"
        )
    };
}
pub(crate) use {interrupt, takes_edits};

/// Under which conditions the owner may interrupt this agent now.
#[derive(Clone, Copy, Debug)]
pub struct Interrupting<'a> {
    /// The Host's policy for the account of the run.
    pub policy: RoutePolicy,
    /// Whoever is signed in there now, see [`crate::ByItself::signed_in`].
    pub signed_in: Option<&'a str>,
}

/// An interrupt that still waits for the end of its run, or of which something is left to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interrupt {
    /// The run that the owner ended.
    pub worker: Worker,
    pub is_for: RunFor,
    pub account: String,
    pub asks: Asks,
    /// Nothing started because of it, and nothing will.
    pub is_over: bool,
    /// Time left on the original tap when this was read.
    pub time_left: Duration,
    /// Nothing of the run is left, and Orchard looked for what it had not saved.
    pub settled: bool,
    /// How many files it changed after its last save that the next run has to have. Nothing in the folder
    /// of a thread is kept, and nobody saves what a phase that only reads wrote.
    pub edits: i64,
}

/// What the Host found right before the agent goes on.
#[derive(Clone, Copy, Debug)]
pub struct Interrupted<'a> {
    pub policy: RoutePolicy,
    pub reach: Reach,
    pub signed_in: Option<&'a str>,
    /// The commit with what the agent had not saved.
    pub edits: Option<&'a str>,
    /// The page promised that nothing starts after that. Everything before the start can take long, also the
    /// wait for the data, so the store looks at it last.
    pub until: Until,
}

impl Store {
    /// Every interrupt that waits, and each of a Lead whose questions somebody still has to give to the
    /// owner because nothing started.
    pub async fn interrupts(&self, space: &str) -> Result<Vec<Interrupt>> {
        let waiting: Vec<(String, i64)> = sqlx::query_as(
            "SELECT i.phase, i.generation FROM interrupts i WHERE i.space=? AND i.started IS NULL
            AND (i.ended IS NULL OR EXISTS (SELECT 1 FROM lead_queue q WHERE q.space=i.space
                AND q.lead=i.phase AND q.taken=1) AND i.generation=(SELECT max(w.generation)
                    FROM workers w WHERE w.space=i.space AND w.phase=i.phase))
            ORDER BY i.at",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let mut found = Vec::new();
        for (phase, generation) in waiting {
            let worker = Worker {
                space: space.into(),
                phase,
                generation,
            };
            found.extend(self.interrupt(&worker).await?);
        }
        Ok(found)
    }

    /// `None` if the owner never interrupted this run, if the same agent went on with it, or if its step is
    /// off now.
    pub async fn interrupt(&self, worker: &Worker) -> Result<Option<Interrupt>> {
        read(&mut *self.0.acquire().await?, worker).await
    }

    /// Nothing starts because of it any more. False if it was used or over before. The words wait.
    pub async fn end_interrupt(&self, worker: &Worker, over: Over, says: &str) -> Result<bool> {
        let mut tx = self.write().await?;
        let ended = end(&mut tx, worker, over, says).await?;
        tx.commit().await?;
        Ok(ended)
    }

    /// Whatever its Lead had goes to the owner now, as it does when any other Lead was stopped. Call it once
    /// nothing starts because of the interrupt.
    pub async fn interrupt_is_over(&self, worker: &Worker) -> Result<()> {
        let mut tx = self.write().await?;
        let facts = PhaseFacts::read(&mut tx, &worker.space, &worker.phase).await?;
        let newest = facts.filter(|facts| facts.generation == worker.generation);
        let Some(RunFor::Lead { project }) = newest.map(|facts| facts.is_for) else {
            return Ok(());
        };
        let is_left: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM interrupts JOIN runs r USING(space,phase,generation)
                WHERE space=? AND phase=? AND generation=? AND ended IS NOT NULL
                AND r.ending IS NOT NULL)",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&mut *tx)
        .await?;
        if is_left {
            hand_up(
                &mut tx,
                &worker.space,
                &project,
                Which::All,
                Skip::NotHandled,
            )
            .await?;
            tx.commit().await?;
        }
        Ok(())
    }

    /// The same agent goes on, by the tap that interrupted it. This uses that right up in the same moment
    /// in which it makes the worker, so no crash can make two of one tap or lose it. If anything is not as
    /// it was then, nothing starts, and that is for good: the right ends here.
    pub async fn start_interrupted(
        &self,
        old: &Worker,
        now: Interrupted<'_>,
    ) -> Result<std::result::Result<Handed, Over>> {
        let mut tx = self.write().await?;
        let until = now.until;
        let begun = begin(&mut tx, old, now).await?;
        // Last of all, because everything before this can take long too.
        let is_late = begun.is_ok() && until.is_over();
        match begun {
            _ if is_late => {
                tx.rollback().await?;
                self.end_interrupt(old, Over::NotConfirmed, "").await?;
                Ok(Err(Over::NotConfirmed))
            }
            Ok(handed) => {
                tx.commit().await?;
                Ok(Ok(handed))
            }
            Err(over) => {
                // Whatever the start had written already must not stay.
                tx.rollback().await?;
                self.end_interrupt(old, over, "").await?;
                Ok(Err(over))
            }
        }
    }
}

async fn begin(
    tx: &mut SqliteConnection,
    old: &Worker,
    now: Interrupted<'_>,
) -> Result<std::result::Result<Handed, Over>> {
    let space = &*old.space;
    let Some(one) = read(tx, old).await?.filter(|one| !one.is_over) else {
        // The reason that it ended for stays.
        return Ok(Err(Over::Overtaken));
    };
    let (is_proven, signed_in, publication): (bool, Option<String>, i64) = sqlx::query_as(
        "SELECT w.stopped=1 AND NOT EXISTS (SELECT 1 FROM unproven_ends u WHERE u.space=w.space
            AND u.phase=w.phase AND u.generation=w.generation),
            r.signed_in, r.publication
        FROM workers w JOIN runs r USING(space,phase,generation)
        JOIN interrupts i USING(space,phase,generation)
        WHERE space=? AND phase=? AND generation=?",
    )
    .bind(space)
    .bind(&old.phase)
    .bind(old.generation)
    .fetch_one(&mut *tx)
    .await?;
    if !is_proven || !one.settled {
        return Ok(Err(Over::NotConfirmed));
    }
    if one.time_left.is_zero() {
        return Ok(Err(Over::TooLate));
    }
    let is_moved: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM kept WHERE space=? AND phase=? AND generation=?)",
    )
    .bind(space)
    .bind(&old.phase)
    .bind(old.generation)
    .fetch_one(&mut *tx)
    .await?;
    if is_moved || (one.edits > 0) != now.edits.is_some() {
        return Ok(Err(Over::Edits));
    }
    if !is_same_person(tx, old, &one.account, (signed_in.as_deref(), now.signed_in)).await? {
        return Ok(Err(Over::SignedIn));
    }
    // It can have found the limit with its last words.
    if is_at_limit(tx, old).await? {
        return Ok(Err(Over::Limit));
    }
    let start = match &one.is_for {
        RunFor::Task { .. } => For::Phase(&old.phase),
        RunFor::Lead { project } => For::Lead(project),
        RunFor::Thread => For::Thread,
        // Nobody can write to it, so nobody interrupts it.
        RunFor::ReviewRequest { .. } | RunFor::Logs { .. } => return Ok(Err(Over::Changed)),
    };
    match dispatch(
        tx,
        space,
        &one.account,
        now.policy,
        Trigger::Interrupted,
        start,
    )
    .await?
    {
        Some(Disposition::EligibleForDispatch) => {}
        Some(Disposition::Inbox) => return Ok(Err(Over::Paused)),
        Some(Disposition::Block) | None => return Ok(Err(Over::Refused)),
    }
    // Before the worker, whose row ends every right that is still open there.
    let used = sqlx::query(
        "UPDATE interrupts SET started=generation+1 WHERE space=? AND phase=? AND generation=?
        AND started IS NULL AND ended IS NULL",
    )
    .bind(space)
    .bind(&old.phase)
    .bind(old.generation)
    .execute(&mut *tx)
    .await?;
    if used.rows_affected() != 1 {
        return Ok(Err(Over::Overtaken));
    }
    let mut order = Order {
        account: &one.account,
        publication,
        plan: 0,
        pause: PauseShown::default(),
        policy: now.policy,
        reach: now.reach,
        asks: &one.asks,
    };
    let handed = match &one.is_for {
        RunFor::Task { task, .. } => {
            order.plan = sqlx::query_scalar("SELECT version FROM plans WHERE space=? AND task=?")
                .bind(space)
                .bind(task)
                .fetch_one(&mut *tx)
                .await?;
            let Ok(facts) = startable(tx, space, &old.phase, &order).await? else {
                return Ok(Err(Over::Changed));
            };
            match hand_over(tx, old, Asker::Interrupt, &order, facts).await? {
                Next::Handed(handed) => handed,
                Next::Blocked(Blocked::NotStopped | Blocked::EditsNotKept) => {
                    return Ok(Err(Over::NotConfirmed));
                }
                Next::Blocked(_) | Next::NotFenced | Next::Refused(_) => {
                    return Ok(Err(Over::Changed));
                }
            }
        }
        // Another Lead, or another run here, ended the right already.
        RunFor::Lead { .. } => {
            let handed = next_run(tx, space, &old.phase, Some(old), "", &order, false).await?;
            allow_time(tx, &handed.worker).await?;
            handed
        }
        RunFor::ReviewRequest { .. } | RunFor::Logs { .. } => return Ok(Err(Over::Changed)),
        RunFor::Thread => {
            let handed = next_run(tx, space, &old.phase, Some(old), "", &order, false).await?;
            // The commit that it read so far. Another one would contradict its conversation.
            sqlx::query(
                "INSERT INTO thread_reads(space,phase,generation,branch,version)
                SELECT space, phase, ?, branch, version FROM thread_reads
                WHERE space=? AND phase=? AND generation=?",
            )
            .bind(handed.worker.generation)
            .bind(space)
            .bind(&old.phase)
            .bind(old.generation)
            .execute(&mut *tx)
            .await?;
            handed
        }
    };
    let Some(files) = now.edits else {
        return Ok(Ok(handed));
    };
    let saving = Saving {
        after: handed.after,
        files,
        note: EDITS,
        handled: &[],
    };
    let Progress::Saved(after) = save_in(tx, &handed.worker, saving).await? else {
        return Ok(Err(Over::Edits));
    };
    Ok(Ok(Handed {
        after,
        files: files.into(),
        ..handed
    }))
}

/// Ends the run of this worker by the owner's tap, and writes down that the same agent goes on once with
/// their words. A refusal comes before anything is stopped, or the owner would lose an agent for nothing.
/// The caller gives up its changes then.
pub(crate) async fn give(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    worker: &Worker,
    message: i64,
    start: For<'_>,
    now: Interrupting<'_>,
) -> Result<std::result::Result<(), Refusal>> {
    let space = tap.space;
    let (account, signed_in): (String, Option<String>) = sqlx::query_as(
        "SELECT account, signed_in FROM runs WHERE space=? AND phase=? AND generation=?",
    )
    .bind(space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_one(&mut *tx)
    .await?;
    match dispatch(tx, space, &account, now.policy, Trigger::Interrupted, start).await? {
        Some(Disposition::EligibleForDispatch) => {}
        Some(Disposition::Inbox) => return Ok(Err(Refusal::Handoff(Blocked::Paused))),
        Some(Disposition::Block) | None => return Ok(Err(Refusal::Handoff(Blocked::Denied))),
    }
    if is_at_limit(tx, worker).await? {
        return Ok(Err(Refusal::AtLimit));
    }
    let people = (signed_in.as_deref(), now.signed_in);
    if !is_same_person(tx, worker, &account, people).await? {
        return Ok(Err(Refusal::SomebodyElse));
    }
    if !goes_on_after(tx, worker).await? {
        return Ok(Err(Refusal::NothingToGoOn));
    }
    if !stop_by_owner(tx, worker).await? {
        return Ok(Err(Refusal::Outdated));
    }
    let turn = tick(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO interrupts(space,phase,generation,message,by,turn) VALUES (?,?,?,?,?,?)",
    )
    .bind(space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .bind(message)
    .bind(tap.owner)
    .bind(turn)
    .execute(tx)
    .await?;
    Ok(Ok(()))
}

/// Whether whoever pays now is who paid for the run.
async fn is_same_person(
    tx: &mut SqliteConnection,
    worker: &Worker,
    account: &str,
    (then, now): (Option<&str>, Option<&str>),
) -> Result<bool> {
    if then != now || !crate::workers::same_sign_in(tx, worker).await? {
        return Ok(false);
    }
    let kind: String = sqlx::query_scalar("SELECT kind FROM accounts WHERE space=? AND id=?")
        .bind(&worker.space)
        .bind(account)
        .fetch_one(tx)
        .await?;
    Ok(then.is_some() || !kind_named(&kind).says_who())
}

/// False if there was none that waits.
pub(crate) async fn end(
    tx: &mut SqliteConnection,
    worker: &Worker,
    over: Over,
    says: &str,
) -> Result<bool> {
    let ended = sqlx::query(
        "UPDATE interrupts SET ended=?, says=? WHERE space=? AND phase=? AND generation=?
        AND started IS NULL AND ended IS NULL",
    )
    .bind(over.name())
    .bind(says)
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .execute(tx)
    .await?;
    Ok(ended.rows_affected() == 1)
}

/// The owner gave these words another wording, which is another message for a phase, or took them back.
/// Without the words there is nothing to go on for.
pub(crate) async fn reworded(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    message: i64,
    now: Option<i64>,
) -> Result<()> {
    sqlx::query(
        "UPDATE interrupts SET message=coalesce(?1,message), ended=iif(?1 IS NULL,?2,NULL)
        WHERE space=?3 AND phase=?4 AND message=?5 AND started IS NULL AND ended IS NULL",
    )
    .bind(now)
    .bind(Over::TakenBack.name())
    .bind(space)
    .bind(phase)
    .bind(message)
    .execute(tx)
    .await?;
    Ok(())
}

/// Ends each interrupt that waits where a person starts every agent, if the owner said that after they
/// interrupted it. **Whatever can bring such a word to a task calls this.** A thread starts only by taps anyway.
pub(crate) async fn need_person(tx: &mut SqliteConnection, space: &str) -> Result<()> {
    let waiting: Vec<(String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT i.phase, i.generation, i.turn FROM interrupts i
        JOIN phases p ON p.space=i.space AND p.id=i.phase
        WHERE i.space=? AND i.started IS NULL AND i.ended IS NULL AND p.project IS NOT NULL",
    )
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    for (phase, generation, turn) in waiting {
        let about = About::Phase(&phase);
        let newer = held_since(&mut *tx, space, Action::Start, about, turn).await?;
        if let Some(kept) = newer {
            let worker = Worker {
                space: space.into(),
                phase,
                generation,
            };
            end(&mut *tx, &worker, Over::Refused, &kept.says()).await?;
        }
    }
    Ok(())
}

/// Whether the agent of this phase goes on as soon as the end of its last run is proven.
pub(crate) async fn waits(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM interrupts WHERE space=? AND phase=? AND started IS NULL
            AND ended IS NULL)",
    )
    .bind(space)
    .bind(phase)
    .fetch_one(tx)
    .await
}

async fn read(tx: &mut SqliteConnection, worker: &Worker) -> Result<Option<Interrupt>> {
    use sqlx::Row;
    let row = sqlx::query(concat!(
        "SELECT i.ended IS NOT NULL AS is_over, r.account, r.asked_model, r.asked_effort,
            max(0,unixepoch(i.at)+?+1-unixepoch()) AS time_left, ",
        crate::read::settled!(),
        " AS settled, iif(",
        takes_edits!(),
        ", coalesce(r.aside_files,0), 0) AS edits
        FROM interrupts i JOIN runs r USING(space,phase,generation)
        JOIN workers w USING(space,phase,generation)
        JOIN phases p ON p.space=i.space AND p.id=i.phase
        WHERE i.space=? AND i.phase=? AND i.generation=? AND i.started IS NULL"
    ))
    .bind(COUNTS)
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    // A step that the owner switched off has none. The approval that did it ended the right.
    let Some(facts) = PhaseFacts::read(tx, &worker.space, &worker.phase).await? else {
        return Ok(None);
    };
    Ok(Some(Interrupt {
        worker: worker.clone(),
        is_for: facts.is_for,
        account: row.try_get("account")?,
        asks: Asks::from(&row)?,
        is_over: row.try_get("is_over")?,
        time_left: Duration::from_secs(row.try_get::<i64, _>("time_left")?.unsigned_abs()),
        settled: row.try_get("settled")?,
        edits: row.try_get("edits")?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_is_over_by_whichever_clock_says_so_first() {
        let minute = Duration::from_secs(60);
        let now = Until::after(minute);
        assert!(!now.is_over());
        // The computer slept.
        let slept = Until {
            clock: SystemTime::now() - minute,
            ..now
        };
        assert!(slept.is_over());
        // Somebody set the clock back.
        let set_back = Until {
            steady: Instant::now(),
            ..now
        };
        assert!(set_back.is_over());
    }
}
