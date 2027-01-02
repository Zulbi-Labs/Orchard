use std::collections::BTreeSet;

use orchard_core::{
    Disposition, RoutePolicy, RunFor, Trigger,
    delivery::{DECISION, Delivery, INTERPRETATION, NEWS},
    handoff::{Asker, Blocked, Fenced, may_replace},
    phase::Status,
};
use serde::{Deserialize, Serialize};
use sqlx::{Executor, Result, Row as _, Sqlite, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    artifact_links::{GivenNews, given, goes_on as waits_no_more, settle, take_news},
    beforehand::started_on,
    checks::expect_checks,
    commands::{Refusal, Tap, Tapped, Touches},
    events::deliveries,
    leads::{allow_time, may_act, withdraw_refused, withdraw_settled},
    pauses::{For, PauseShown, goes_on},
    projects::{Agent, dispatch, set_agent},
    runs::fence,
    values::{PhaseFacts, json},
};

/// One worker of one phase. Take it from the worker's session, never from its messages.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Worker {
    pub space: String,
    pub phase: String,
    pub generation: i64,
}

/// What a worker can touch. This decides what must be checked before it is replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// It has no sign-in anywhere, so it changes nothing outside without Orchard.
    HostOnly,
    /// It also has its own login somewhere, such as a GitHub token.
    OwnLogins,
}

/// What the owner asked a tool for, in its own words. Without a word it takes its own default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asks {
    pub model: Option<String>,
    pub effort: Option<String>,
}

// A choice of model or effort wraps the original tap in a string, see Asks::with.
macro_rules! start_tap {
    () => {
        "CASE json_type(c.what,'$[0]') WHEN 'text' THEN c.what->>'$[0]' ELSE c.what END"
    };
}
pub(crate) use start_tap;

impl Asks {
    pub const NOTHING: Self = Self {
        model: None,
        effort: None,
    };

    /// What a tap says, with this. A tap without a choice is stored as it always was, so that it can
    /// come again after an update.
    pub(crate) fn with(&self, what: String) -> String {
        match *self == Self::NOTHING {
            true => what,
            false => json(&(what, self)),
        }
    }

    /// From the two columns of a run or an approval.
    pub(crate) fn from(row: &SqliteRow) -> Result<Self> {
        Ok(Self {
            model: row.try_get("asked_model")?,
            effort: row.try_get("asked_effort")?,
        })
    }
}

/// Here a tap once said whether the owner had read what the last run did. It keeps its place, so
/// that a tap from before that can come again.
pub(crate) const LOOKED: bool = false;

/// Where to run the next worker of a phase.
#[derive(Clone, Copy, Debug)]
pub struct Order<'a> {
    pub account: &'a str,
    /// The design approval that was on screen.
    pub publication: i64,
    /// The version of the task's flag and waits that was on screen, and 0 for a Lead. See
    /// [`crate::PlanView::version`].
    pub plan: i64,
    /// Only the owner's own taps carry a pause. One that starts or continues work on a task lets
    /// that task go on.
    pub pause: PauseShown,
    /// The Host's policy for this account. The stored account's own settings apply as well.
    pub policy: RoutePolicy,
    pub reach: Reach,
    pub asks: &'a Asks,
}

/// The rest of what the owner saw at a first start.
#[derive(Clone, Copy)]
pub struct First<'a> {
    pub base: &'a str,
    pub earlier: &'a [String],
    pub waiting: &'a [i64],
    /// The project has this account and these choices from now on, unless it has some already.
    pub keep: bool,
    /// See [`Shown::design`].
    pub design: Option<i64>,
}

/// What the owner saw of the last worker when they tapped Continue.
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    pub generation: i64,
    /// Where the work started, or will after earlier work changed. See [`crate::PhaseView::base`].
    pub base: &'a str,
    /// The newest save, or 0.
    pub save: i64,
    /// Where its later edits are kept, if it left any.
    pub set_aside: Option<&'a str>,
    /// The accepted results of earlier phases that the next worker is told about.
    pub earlier: &'a [String],
    /// The messages that waited for the next worker. See [`crate::PhaseView::waiting`].
    pub waiting: &'a [i64],
    /// A newer commit of the base branch that they want in the work first. The work counts as begun
    /// there from then on.
    pub newer: Option<&'a str>,
    /// What the Host made of both. Only a tap that comes again can do without it.
    pub joins: Option<Joins<'a>>,
    /// The version that a reviewer of the design would read. `None` for any other step.
    pub design: Option<i64>,
}

/// The work so far and the newer commit of the base branch, which the Host joined already.
#[derive(Clone, Copy, Debug)]
pub struct Joins<'a> {
    pub branch: &'a str,
    /// Both together.
    pub files: &'a str,
    /// The files that did not fit.
    pub conflicts: &'a [String],
    /// Files whose work was taken out of the base branch again, and so out of this work too.
    pub taken_back: &'a [String],
    pub note: &'a str,
}

/// A new worker and where it starts. It does not run until the Host launches it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handed {
    pub worker: Worker,
    /// Build the first save on this number.
    pub after: i64,
    /// Start from exactly this commit.
    pub files: String,
}

/// The owner started a phase or continued it, with what was on screen then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartTap {
    pub phase: String,
    /// Where the work on the phase began, or begins since this tap.
    pub base: String,
    /// The version of the task's flag and waits, see [`Order::plan`].
    pub plan: i64,
    /// In Unix milliseconds.
    pub at: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Replaced {
    /// Start from these files and build the next save on this number. `None` means nothing was
    /// saved. Anything the old worker left after that is unfinished, so set it aside.
    By(Worker, Option<(i64, String)>),
    Blocked(Blocked),
    /// Fence it first, or someone else already replaced it.
    NotFenced,
    /// The phase does not need another worker now, or the order is out of date.
    Refused(Refusal),
}

/// Everything the worker has been handed and not yet handled.
#[derive(Debug, PartialEq)]
pub struct Batch {
    /// The deliveries of all of it.
    pub ids: Vec<i64>,
    /// What Orchard itself, the owner or a Lead said, oldest first.
    pub messages: Vec<Delivery>,
    /// What changed at artifacts that are linked to its task, oldest first.
    pub news: Vec<GivenNews>,
    /// Answers in it about an earlier approval or about work that was discarded when an earlier
    /// phase was reopened. They decide nothing now.
    pub outdated: Vec<i64>,
}

/// Files the Host already wrote as a commit, and what the worker did with its messages.
#[derive(Clone, Copy, Debug)]
pub struct Saving<'a> {
    /// The save this one builds on, or 0.
    pub after: i64,
    pub files: &'a str,
    pub note: &'a str,
    pub handled: &'a [i64],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    /// The save's number. Pass it as `after` next time.
    Saved(i64),
    /// This does not follow the latest save. Nothing changed.
    OutOfOrder,
    /// It names a delivery this worker was not handed or already handled. Nothing changed.
    NotHanded,
    /// The owner wrote or an answer came, and this worker never got it. It has to read that
    /// before it can propose a result. Nothing changed.
    Unread,
    /// The owner wrote to this Lead and has no answer yet. Nothing changed.
    OwnerWaits,
    /// A Lead tried what only a phase's worker does, or the other way round.
    WrongRole,
    Fenced,
}

impl Store {
    /// Start the phase's first worker, on the owner's tap. `base` is the exact commit it starts
    /// from. After the first phase that has to be the one the previous phase was accepted at.
    /// `earlier` are the accepted results it will be told about, and `waiting` the messages it will
    /// get, as shown. See [`crate::PhaseView::waiting`]. Only the Host knows the workflow, so it
    /// makes sure that none is missing. Here every one of them must still stand.
    ///
    /// Only this, [`Store::start_approved`], [`Store::resume`], [`Store::go_on`],
    /// [`Store::go_on_after_limit`], [`Store::replace`], the project's Lead and a thread make a worker.
    pub async fn start(
        &self,
        tap: Tap<'_>,
        phase: &str,
        base: &str,
        earlier: &[String],
        waiting: &[i64],
        order: Order<'_>,
    ) -> Result<Tapped<Handed>> {
        let first = First {
            base,
            earlier,
            waiting,
            keep: false,
            design: None,
        };
        self.start_first(tap, phase, first, order).await
    }

    /// The same as [`Store::start`], with all that the owner saw.
    pub async fn start_first(
        &self,
        tap: Tap<'_>,
        phase: &str,
        first: First<'_>,
        order: Order<'_>,
    ) -> Result<Tapped<Handed>> {
        let base = first.base;
        let waiting: BTreeSet<_> = first.waiting.iter().copied().collect();
        let earlier: BTreeSet<_> = first.earlier.iter().map(String::as_str).collect();
        let what = json(&(
            ("start", phase, base),
            (order.account, order.publication, order.plan),
            (&earlier, &waiting),
        ));
        let what = with_pause(what, order.pause);
        let what = match what.strip_suffix(']') {
            Some(open) if first.keep => format!("{open},\"keep\"]"),
            _ => what,
        };
        let what = order.asks.with(with_design(what, first.design));
        // RETURNING answers before the commit, so commit here. Otherwise a worker whose commit
        // failed would look real.
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Phase(phase)).await? {
            return Ok(earlier.into());
        }
        // The start itself can end what was approved for another account.
        let knew = knew_the_pause(&mut tx, tap.space, phase, order.pause).await?;
        let by = Trigger::OwnerRequest;
        let started = first_worker(&mut tx, tap.space, phase, base, &order, by).await?;
        let (handed, is_for) = match started {
            Ok(started) => started,
            Err(refusal) => return Ok(refusal.into()),
        };
        let seen = knew
            && sees_design(&mut tx, tap.space, phase, first.design).await?
            && sees_waiting(&mut tx, tap.space, phase, &waiting).await?
            && still_stand(&mut tx, tap.space, phase, &earlier).await?;
        if !seen {
            return Ok(Refusal::Outdated.into());
        }
        if let (true, Some(project)) = (first.keep, is_for.project()) {
            let agent = Agent {
                account: order.account.into(),
                asks: order.asks.clone(),
            };
            set_agent(&mut tx, tap.space, project, Some(&agent), true).await?;
        }
        tap.record(&mut tx, &what, phase, is_for.project()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(handed))
    }

    /// The owner continues a phase whose worker ended, after seeing what it left.
    pub async fn resume(
        &self,
        tap: Tap<'_>,
        phase: &str,
        shown: Shown<'_>,
        order: Order<'_>,
    ) -> Result<Tapped<Handed>> {
        let waiting: BTreeSet<_> = shown.waiting.iter().copied().collect();
        let earlier: BTreeSet<_> = shown.earlier.iter().map(String::as_str).collect();
        let seen = (
            (
                "resume",
                phase,
                order.account,
                order.publication,
                order.plan,
            ),
            (
                shown.generation,
                shown.base,
                shown.save,
                shown.set_aside,
                LOOKED,
                (&earlier, &waiting),
            ),
        );
        let what = match shown.newer {
            // As it was before there was a choice.
            None => json(&seen),
            Some(newer) => json(&(&seen.0, &seen.1, newer)),
        };
        let what = with_design(with_pause(what, order.pause), shown.design);
        let what = order.asks.with(what);
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Phase(phase)).await? {
            return Ok(earlier.into());
        }
        let facts = match startable(&mut tx, tap.space, phase, &order).await? {
            Ok(facts) => facts,
            Err(refusal) => return Ok(refusal.into()),
        };
        let old = Worker {
            space: tap.space.into(),
            phase: phase.into(),
            generation: shown.generation,
        };
        let aside: Option<Option<String>> = sqlx::query_scalar(
            "SELECT aside_ref FROM runs WHERE space=? AND phase=? AND generation=?",
        )
        .bind(tap.space)
        .bind(phase)
        .bind(shown.generation)
        .fetch_optional(&mut *tx)
        .await?;
        // An older generation is no longer fenced, which `hand_over` refuses.
        let current = facts.save == shown.save
            && facts.started_from.as_deref() == Some(shown.base)
            && aside.flatten().as_deref() == shown.set_aside
            && sees_design(&mut tx, tap.space, phase, shown.design).await?
            && sees_waiting(&mut tx, tap.space, phase, &waiting).await?
            && still_stand(&mut tx, tap.space, phase, &earlier).await?
            && knew_the_pause(&mut tx, tap.space, phase, order.pause).await?;
        if !current {
            return Ok(Refusal::Outdated.into());
        }
        let (is_for, builds_on) = (facts.is_for.clone(), facts.base.is_some());
        let handed = match hand_over(&mut tx, &old, Asker::Owner, &order, facts).await? {
            Next::Handed(handed) => handed,
            Next::Blocked(why) => return Ok(Refusal::Handoff(why).into()),
            Next::NotFenced => return Ok(Refusal::Outdated.into()),
            Next::Refused(refusal) => return Ok(refusal.into()),
        };
        let handed = match (shown.newer, shown.joins) {
            (None, None) => handed,
            // Only where the work on the whole task begins.
            (Some(newer), Some(joins)) if !builds_on => {
                match join(&mut tx, tap.owner, handed, newer, joins).await? {
                    Some(handed) => handed,
                    None => return Ok(Refusal::Outdated.into()),
                }
            }
            _ => return Ok(Refusal::Outdated.into()),
        };
        tap.record(&mut tx, &what, phase, is_for.project()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(handed))
    }

    /// Each start and Continue that the owner tapped in a task. A tap whose form is from an older
    /// Orchard is left out, because nobody knows what was on screen.
    pub async fn start_taps(&self, space: &str, task: &str) -> Result<Vec<StartTap>> {
        // The third part of a Continue is a commit or a pause.
        let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(concat!(
            "WITH told AS (SELECT c.about, c.at, ",
            start_tap!(),
            " AS what FROM phases p JOIN commands c ON c.space=p.space AND c.about=p.id
                WHERE p.space=? AND p.task=? AND json_valid(c.what))
            SELECT phase, base, plan, at FROM (SELECT about AS phase,
                CASE what->>'$[0][0]' WHEN 'start' THEN what->>'$[0][2]'
                    WHEN 'resume' THEN iif(json_type(what,'$[2]')='text', what->>'$[2]',
                        what->>'$[1][1]') END AS base,
                CASE what->>'$[0][0]' WHEN 'start' THEN what->>'$[1][2]'
                    WHEN 'resume' THEN what->>'$[0][4]' END AS plan,
                CAST(round(unixepoch(at,'subsec')*1000) AS INTEGER) AS at
                FROM told WHERE json_valid(what))
            WHERE typeof(base)='text' AND typeof(plan)='integer' ORDER BY at"
        ))
        .bind(space)
        .bind(task)
        .fetch_all(&self.0)
        .await?;
        let taps = rows.into_iter().map(|(phase, base, plan, at)| StartTap {
            phase,
            base,
            plan,
            at,
        });
        Ok(taps.collect())
    }

    /// The worker that holds the phase, active or fenced. A Host that restarted finds it here.
    pub async fn holder(&self, space: &str, phase: &str) -> Result<Option<Worker>> {
        // A write lock waits for a cancelled call whose commit is still running.
        let mut tx = self.write().await?;
        let generation: Option<i64> = sqlx::query_scalar(
            "SELECT generation FROM workers WHERE space=? AND phase=? AND state<>'replaced'",
        )
        .bind(space)
        .bind(phase)
        .fetch_optional(&mut *tx)
        .await?;
        Ok(generation.map(|generation| Worker {
            space: space.into(),
            phase: phase.into(),
            generation,
        }))
    }

    /// Cut a worker off at once. False means it was already fenced or replaced.
    pub async fn fence(&self, worker: &Worker) -> Result<bool> {
        let mut tx = self.write().await?;
        let fenced = fence(&mut tx, worker).await?;
        tx.commit().await?;
        Ok(fenced)
    }

    /// The runner confirmed that a fenced worker is no longer running.
    pub async fn confirm_stopped(&self, worker: &Worker) -> Result<bool> {
        let stopped = self
            .change(
                sqlx::query(
                    "UPDATE workers SET stopped=1
            WHERE space=? AND phase=? AND generation=? AND state='fenced'",
                )
                .bind(&worker.space)
                .bind(&worker.phase)
                .bind(worker.generation),
            )
            .await?;
        Ok(stopped.rows_affected() == 1)
    }

    /// Hand a fenced worker's phase to a new one. Everything it had not handled moves over.
    ///
    /// For the owner's own tap use [`Store::resume`], which also checks what they saw. The Host
    /// never replaces a task's worker by itself, so it always gets a blocker here.
    pub async fn replace(&self, old: &Worker, asker: Asker, order: Order<'_>) -> Result<Replaced> {
        let mut tx = self.write().await?;
        let facts = match startable(&mut tx, &old.space, &old.phase, &order).await? {
            Ok(facts) => facts,
            Err(refusal) => return Ok(Replaced::Refused(refusal)),
        };
        let handed = match hand_over(&mut tx, old, asker, &order, facts).await? {
            Next::Handed(handed) => handed,
            Next::Blocked(why) => return Ok(Replaced::Blocked(why)),
            Next::NotFenced => return Ok(Replaced::NotFenced),
            Next::Refused(refusal) => return Ok(Replaced::Refused(refusal)),
        };
        tx.commit().await?;
        let save = (handed.after > 0).then_some((handed.after, handed.files));
        Ok(Replaced::By(handed.worker, save))
    }

    /// Hand over everything outstanding, with the words of others that may send themselves. Safe to
    /// repeat. `None` means the worker was fenced.
    ///
    /// `policy` belongs to the account this worker runs on. Nothing sends itself before this
    /// point, so moving a phase to another account always applies that account's setting. A Lead
    /// gets only questions that it may still have. The owner gets the others here.
    pub async fn lease(&self, worker: &Worker, policy: RoutePolicy) -> Result<Option<Batch>> {
        let mut tx = self.write().await?;
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(None);
        }
        let Worker {
            space,
            phase,
            generation,
        } = worker;
        let account: Option<String> = sqlx::query_scalar(
            "SELECT account FROM runs WHERE space=? AND phase=? AND generation=?",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(account) = account {
            take_news(&mut tx, worker, &account, policy).await?;
        }
        withdraw_refused(&mut tx, worker, policy).await?;
        withdraw_settled(&mut tx, space, phase).await?;
        sqlx::query(
            "UPDATE deliveries SET state='leased', generation=?,
                given=strftime('%Y-%m-%dT%H:%M:%fZ','now')
            WHERE space=? AND phase=? AND state='pending'
            AND seq NOT IN (SELECT seq FROM resting_questions WHERE space=deliveries.space)",
        )
        .bind(generation)
        .bind(space)
        .bind(phase)
        .execute(&mut *tx)
        .await?;
        allow_time(&mut tx, worker).await?;
        let leased = deliveries(&mut *tx, space, phase, "leased", Some(*generation)).await?;
        let outdated = sqlx::query_scalar(
            "SELECT d.id FROM deliveries d JOIN events e USING(space,seq)
            JOIN requests r ON r.space=d.space AND r.id=e.artifact
            JOIN phases p ON p.space=d.space AND p.id=d.phase
            WHERE d.space=? AND d.phase=? AND d.state='leased' AND d.generation=?
            AND e.kind IN (?,?) AND (r.generation<=p.redo_after OR r.publication<>
                (SELECT max(b.number) FROM step_yeses b WHERE b.space=r.space AND b.phase=r.phase))
            ORDER BY d.seq",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .bind(DECISION)
        .bind(INTERPRETATION)
        .fetch_all(&mut *tx)
        .await?;
        let news = given(&mut tx, worker).await?;
        tx.commit().await?;
        Ok(Some(Batch {
            ids: leased.iter().map(|delivery| delivery.id).collect(),
            messages: (leased.into_iter())
                .filter(|delivery| delivery.kind != NEWS)
                .collect(),
            news,
            outdated,
        }))
    }

    /// Save the files and mark deliveries handled, together or not at all. Repeating a save
    /// returns its number.
    pub async fn save(&self, worker: &Worker, saving: Saving<'_>) -> Result<Progress> {
        let mut tx = self.write().await?;
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(Progress::Fenced);
        }
        if let Some(number) = made(&mut tx, worker, saving).await? {
            return Ok(Progress::Saved(number));
        }
        let progress = save_in(&mut tx, worker, saving).await?;
        if matches!(progress, Progress::Saved(_)) {
            tx.commit().await?;
        }
        Ok(progress)
    }

    /// The latest save's number and files.
    pub async fn latest_save(&self, space: &str, phase: &str) -> Result<Option<(i64, String)>> {
        latest_save(&self.0, space, phase).await
    }
}

/// What was joined becomes the first save of the new worker, which goes on from there. `None` if it
/// cannot be saved now.
async fn join(
    tx: &mut SqliteConnection,
    owner: &str,
    handed: Handed,
    newer: &str,
    joins: Joins<'_>,
) -> Result<Option<Handed>> {
    let saving = Saving {
        after: handed.after,
        files: joins.files,
        note: joins.note,
        handled: &[],
    };
    let Progress::Saved(number) = save_in(tx, &handed.worker, saving).await? else {
        return Ok(None);
    };
    sqlx::query(
        "INSERT INTO joined(space,phase,save,branch,start,into_work,conflicts,taken_back,by)
        VALUES (?,?,?,?,?,?,?,?,?)",
    )
    .bind(&handed.worker.space)
    .bind(&handed.worker.phase)
    .bind(number)
    .bind(joins.branch)
    .bind(newer)
    .bind(&handed.files)
    .bind(json(joins.conflicts))
    .bind(json(joins.taken_back))
    .bind(owner)
    .execute(tx)
    .await?;
    Ok(Some(Handed {
        after: number,
        files: joins.files.into(),
        ..handed
    }))
}

/// The number of this exact save, if this worker made it before.
async fn made(
    tx: &mut SqliteConnection,
    worker: &Worker,
    saving: Saving<'_>,
) -> Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT number FROM saves WHERE space=? AND phase=? AND number-1=?
        AND generation=? AND files=? AND handled=? AND note=?",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(saving.after)
    .bind(worker.generation)
    .bind(saving.files)
    .bind(list(&saving.handled.iter().copied().collect()))
    .bind(saving.note)
    .fetch_optional(tx)
    .await
}

/// True if this worker's last save is exactly this one. Asking and finishing end the run, so a
/// repeat of either comes with the save that ended it.
pub(crate) async fn ended_with(
    tx: &mut SqliteConnection,
    worker: &Worker,
    saving: Saving<'_>,
) -> Result<bool> {
    let number = made(tx, worker, saving).await?;
    let last: Option<i64> = sqlx::query_scalar(
        "SELECT max(number) FROM saves WHERE space=? AND phase=? AND generation=?",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_one(tx)
    .await?;
    Ok(number.is_some() && number == last)
}

fn list(handled: &BTreeSet<i64>) -> String {
    let ids: Vec<String> = handled.iter().map(i64::to_string).collect();
    ids.join(",")
}

/// A new save. The caller commits, and only if this returns [`Progress::Saved`].
///
/// A repeat is out of order here. What ends a run builds on this, and an old save must not
/// stand in for the newest one or skip the check for unknown results.
pub(crate) async fn save_in(
    tx: &mut SqliteConnection,
    worker: &Worker,
    saving: Saving<'_>,
) -> Result<Progress> {
    let Saving {
        after,
        files,
        note,
        handled,
    } = saving;
    let handled: BTreeSet<i64> = handled.iter().copied().collect();
    if !is_active(tx, worker).await? {
        return Ok(Progress::Fenced);
    }
    let Worker {
        space,
        phase,
        generation,
    } = worker;
    let latest = latest_save(&mut *tx, space, phase).await?;
    let latest = latest.map_or(0, |(number, _)| number);
    if after != latest {
        return Ok(Progress::OutOfOrder);
    }
    let number = latest + 1;
    sqlx::query(
        "INSERT INTO saves(space,phase,number,generation,files,handled,note) VALUES (?,?,?,?,?,?,?)",
    )
    .bind(space)
    .bind(phase)
    .bind(number)
    .bind(generation)
    .bind(files)
    .bind(list(&handled))
    .bind(note)
    .execute(&mut *tx)
    .await?;
    for id in handled {
        let done = sqlx::query(
            "UPDATE deliveries SET state='done'
            WHERE id=? AND space=? AND phase=? AND generation=? AND state='leased'",
        )
        .bind(id)
        .bind(space)
        .bind(phase)
        .bind(generation)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(Progress::NotHanded);
        }
        settle(tx, id).await?;
    }
    expect_checks(tx, space, phase, files).await?;
    Ok(Progress::Saved(number))
}

/// Whether the owner saw every message from a person or the Lead that the next worker will get.
///
/// Check results and news of artifacts do not count. They come by themselves, so they could refuse one
/// tap after another, and the owner's own settings decide whose words an agent gets.
async fn sees_waiting(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    shown: &BTreeSet<i64>,
) -> Result<bool> {
    let rows: Vec<(i64, bool, bool)> = sqlx::query_as(
        "SELECT d.id, e.connection IS NULL
            AND e.kind IN ('decision','interpretation','note','design'),
        d.state IN ('pending','leased')
        FROM deliveries d JOIN events e USING(space,seq) WHERE d.space=? AND d.phase=?",
    )
    .bind(space)
    .bind(phase)
    .fetch_all(tx)
    .await?;
    let mut messages = BTreeSet::new();
    let mut named = shown.clone();
    for (id, message, waits) in rows {
        if !message {
            named.remove(&id);
        } else if waits {
            messages.insert(id);
        }
    }
    Ok(named == messages)
}

/// The owner starts a phase, so its task goes on while the rest of the project stays paused. False
/// as in [`goes_on`]. The caller then gives up its changes, as it does for a phase that is none.
pub(crate) async fn knew_the_pause(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    shown: PauseShown,
) -> Result<bool> {
    let facts = PhaseFacts::read(tx, space, phase).await?;
    let Some(RunFor::Task { project, task }) = facts.map(|facts| facts.is_for) else {
        return Ok(false);
    };
    goes_on(tx, space, &project, &task, shown).await
}

/// Without a pause a tap says what it always said, so that one from before an update is known again.
pub(crate) fn with_pause(what: String, pause: PauseShown) -> String {
    match what.strip_suffix(']') {
        Some(open) if pause.number != 0 => format!("{open},{}]", json(&pause)),
        _ => what,
    }
}

fn with_design(what: String, design: Option<i64>) -> String {
    match (what.strip_suffix(']'), design) {
        (Some(open), Some(_)) => format!("{open},{}]", json(&("design", design))),
        _ => what,
    }
}

/// Whether this is the version that a reviewer who starts now would read. Any other step reads none.
async fn sees_design(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    design: Option<i64>,
) -> Result<bool> {
    let newest: Option<i64> = sqlx::query_scalar(
        "SELECT max(d.revision) FROM phases p
        JOIN design_versions d ON d.space=p.space AND d.task=p.task
        WHERE p.space=? AND p.id=? AND p.designs=1 AND p.review=1",
    )
    .bind(space)
    .bind(phase)
    .fetch_one(tx)
    .await?;
    Ok(newest == design)
}

/// Whether each of these is still the accepted result of a phase before this one.
async fn still_stand(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    results: &BTreeSet<&str>,
) -> Result<bool> {
    for result in results {
        let stands: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM results r
            JOIN phases q ON q.space=r.space AND q.id=r.phase
            JOIN phases p ON p.space=q.space AND p.task=q.task AND p.line IS q.line
                AND p.position>q.position
            AND (p.parallel=0 OR p.part_of IS NOT q.part_of)
            WHERE p.space=? AND p.id=? AND r.id=? AND r.decision='accepted' AND r.superseded=0)",
        )
        .bind(space)
        .bind(phase)
        .bind(*result)
        .fetch_one(&mut *tx)
        .await?;
        if !stands {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Make a phase's first worker, and say what it is for. The caller commits, or gives it up.
pub(crate) async fn first_worker(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    base: &str,
    order: &Order<'_>,
    trigger: Trigger,
) -> Result<std::result::Result<(Handed, RunFor), Refusal>> {
    let facts = match startable(tx, space, phase, order).await? {
        Ok(facts) => facts,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let expected = facts.base.as_deref().unwrap_or(base);
    if facts.status != Status::Ready || expected != base {
        return Ok(Err(Refusal::Outdated));
    }
    let start = For::Phase(phase);
    match dispatch(tx, space, order.account, order.policy, trigger, start).await? {
        None => return Ok(Err(Refusal::Missing)),
        Some(Disposition::EligibleForDispatch) => {}
        Some(_) => return Ok(Err(Refusal::Handoff(Blocked::Denied))),
    }
    let handed = Handed {
        worker: Worker {
            space: space.into(),
            phase: phase.into(),
            generation: 1,
        },
        after: 0,
        files: base.into(),
    };
    let automatic = trigger != Trigger::OwnerRequest;
    insert_worker(tx, &handed, order, automatic).await?;
    Ok(Ok((handed, facts.is_for)))
}

/// The phase an order is for, if it is still what was on screen and work may go on there.
pub(crate) async fn startable(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    order: &Order<'_>,
) -> Result<std::result::Result<PhaseFacts, Refusal>> {
    let facts = PhaseFacts::read(tx, space, phase).await?;
    // A Lead has its own way to start.
    let Some(facts) = facts.filter(|facts| facts.is_for.task().is_some()) else {
        return Ok(Err(Refusal::Missing));
    };
    // An owner's tap was asked this before. The Host's replacement was not.
    if let Some(why) = Touches::Phase(phase).refused(tx, space).await? {
        return Ok(Err(why));
    }
    let plan: i64 = sqlx::query_scalar("SELECT version FROM plans WHERE space=? AND task=?")
        .bind(space)
        .bind(facts.is_for.task())
        .fetch_one(&mut *tx)
        .await?;
    let other_runs: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM unsettled WHERE space=? AND task=? AND phase<>?)",
    )
    .bind(space)
    .bind(facts.is_for.task())
    .bind(phase)
    .fetch_one(tx)
    .await?;
    Ok(match facts.status {
        _ if (facts.publication, plan) != (order.publication, order.plan) => Err(Refusal::Outdated),
        Status::Blocked(why) => Err(Refusal::PhaseBlocked(why)),
        Status::Done => Err(Refusal::PhaseDone),
        Status::LeftOut => Err(Refusal::PhaseLeftOut),
        _ if other_runs => Err(Refusal::Handoff(Blocked::OtherPhaseRuns)),
        _ => Ok(facts),
    })
}

pub(crate) enum Next {
    Handed(Handed),
    Blocked(Blocked),
    NotFenced,
    Refused(Refusal),
}

pub(crate) async fn same_sign_in(tx: &mut SqliteConnection, worker: &Worker) -> Result<bool> {
    sqlx::query_scalar(concat!(
        "SELECT EXISTS(SELECT 1 FROM runs r JOIN accounts a ON a.space=r.space AND a.id=r.account
        WHERE r.space=? AND r.phase=? AND r.generation=? AND ",
        crate::beforehand::confirmed_sign_in!("a", "r.signed_in", "r.sign_outs", "r.allowed_as"),
        ")"
    ))
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_one(tx)
    .await
}

impl Store {
    /// A worker can have waited for room since the decision to start it.
    pub async fn sign_in_change(&self, worker: &Worker) -> Result<Option<crate::CheckSignIn>> {
        let row = sqlx::query(concat!(
            "SELECT a.name AS check_account, ",
            crate::beforehand::sign_in_change!("a", "r.signed_in", "r.sign_outs", "r.allowed_as"),
            " AS sign_in_change FROM runs r JOIN accounts a ON a.space=r.space AND a.id=r.account
            WHERE r.space=? AND r.phase=? AND r.generation=?"
        ))
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&self.0)
        .await?;
        crate::CheckSignIn::read(&row)
    }
}

pub(crate) async fn hand_over(
    tx: &mut SqliteConnection,
    old: &Worker,
    asker: Asker,
    order: &Order<'_>,
    facts: PhaseFacts,
) -> Result<Next> {
    let Some(fenced) = fenced(tx, old).await? else {
        return Ok(Next::NotFenced);
    };
    let trigger = match asker {
        Asker::Owner => Trigger::OwnerRequest,
        Asker::Host => Trigger::Replacement,
        Asker::News => Trigger::Awaited,
        Asker::Limit => Trigger::AfterLimit,
        Asker::Answer => Trigger::Answered,
        Asker::Interrupt => Trigger::Interrupted,
        Asker::Approval => Trigger::ApprovedStart,
    };
    let policy = dispatch(
        tx,
        &old.space,
        order.account,
        order.policy,
        trigger,
        For::Phase(&old.phase),
    )
    .await?;
    let Some(policy) = policy else {
        return Ok(Next::Refused(Refusal::Missing));
    };
    if let Err(blocked) = may_replace(fenced, policy, asker) {
        return Ok(Next::Blocked(blocked));
    }
    // The rule in core would allow one automatic replacement. The MVP makes none.
    if asker == Asker::Host {
        return Ok(Next::Blocked(Blocked::AskOwner));
    }
    // An open question or a result waits for the owner first.
    if !matches!(
        facts.status,
        Status::Stopped | Status::Continue | Status::Waits
    ) {
        return Ok(Next::Refused(Refusal::Outdated));
    }
    // An approval has its own choice for this step. News and a limit continue the old run.
    if matches!(asker, Asker::News) && !same_sign_in(tx, old).await? {
        return Ok(Next::Refused(Refusal::Outdated));
    }
    let automatic = !matches!(asker, Asker::Owner | Asker::Answer | Asker::Interrupt);
    use crate::review_requests::Carry;
    let repair = match crate::review_requests::carry_repair(tx, old, order).await? {
        Carry::Blocked(_) if automatic => return Ok(Next::Refused(Refusal::Outdated)),
        Carry::Blocked(seq) => Carry::Owner(seq),
        Carry::Repair(seq) if asker == Asker::Answer => Carry::Owner(seq),
        other => other,
    };
    let handed = follow(tx, old, facts, order, automatic).await?;
    crate::review_requests::carried(tx, old, repair).await?;
    // These continue the same work. An approval can start new work even with news ready.
    if matches!(asker, Asker::Answer | Asker::Interrupt | Asker::News) {
        crate::limits::continued(tx, old).await?;
    }
    Ok(Next::Handed(handed))
}

/// Put a new worker in the old one's place, with its unhandled messages and its last save.
pub(crate) async fn follow(
    tx: &mut SqliteConnection,
    old: &Worker,
    facts: PhaseFacts,
    order: &Order<'_>,
    automatic: bool,
) -> Result<Handed> {
    let Worker {
        space,
        phase,
        generation,
    } = old;
    // Replacement requires proof of the stop or a fence before launch.
    sqlx::query(
        "UPDATE workers SET state='replaced', stopped=1
        WHERE space=? AND phase=? AND generation=?",
    )
    .bind(space)
    .bind(phase)
    .bind(generation)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE deliveries SET generation=NULL, state='pending'
        WHERE space=? AND phase=? AND state='leased'",
    )
    .bind(space)
    .bind(phase)
    .execute(&mut *tx)
    .await?;
    let started_from: String =
        sqlx::query_scalar("SELECT base FROM runs WHERE space=? AND phase=? AND generation=?")
            .bind(space)
            .bind(phase)
            .bind(generation)
            .fetch_one(&mut *tx)
            .await?;
    // Saves made before earlier work was reopened no longer count, but keep their numbers.
    let after = latest_save(&mut *tx, space, phase).await?;
    let handed = Handed {
        worker: Worker {
            generation: generation + 1,
            ..old.clone()
        },
        after: after.map_or(0, |(number, _)| number),
        files: (facts.files.or(facts.base).or(facts.begins_again)).unwrap_or(started_from),
    };
    insert_worker(tx, &handed, order, automatic).await?;
    Ok(handed)
}

pub(crate) async fn insert_worker(
    tx: &mut SqliteConnection,
    handed: &Handed,
    order: &Order<'_>,
    automatic: bool,
) -> Result<()> {
    let Worker {
        space,
        phase,
        generation,
    } = &handed.worker;
    crate::project_limits::check(tx, space, phase, automatic).await?;
    sqlx::query(
        "INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
        VALUES (?,?,?,'active',?,?)",
    )
    .bind(space)
    .bind(phase)
    .bind(generation)
    .bind(automatic)
    .bind(order.reach == Reach::OwnLogins)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO runs(space,phase,generation,account,publication,base,asked_model,asked_effort,paid_key,sign_outs,allowed_as)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,(SELECT by_use IS NOT NULL FROM accounts WHERE space=?1 AND id=?4),(SELECT sign_outs FROM accounts WHERE space=?1 AND id=?4),
            CASE WHEN ?9 THEN (SELECT coalesce(j.lead_known_as,l.known_as) FROM phases p
                LEFT JOIN projects j ON j.space=p.space AND j.id=p.project AND j.lead_account=?4
                LEFT JOIN log_readers l ON l.space=p.space AND l.phase=p.id AND l.account=?4
                WHERE p.space=?1 AND p.id=?2 AND p.task IS NULL) END)",
    )
    .bind(space)
    .bind(phase)
    .bind(generation)
    .bind(order.account)
    .bind(order.publication)
    .bind(&handed.files)
    .bind(&order.asks.model)
    .bind(&order.asks.effort)
    .bind(automatic)
    .execute(&mut *tx)
    .await?;
    waits_no_more(tx, space, phase, !automatic).await?;
    started_on(tx, space, phase, order.account).await
}

/// What the Host knows about a fenced worker. `None` if it is active, replaced or unknown.
pub(crate) async fn fenced(tx: &mut SqliteConnection, worker: &Worker) -> Result<Option<Fenced>> {
    let facts: Option<(bool, bool, bool, bool, bool)> = sqlx::query_as(
        "SELECT own_logins, stopped, automatic, let_go, aside_files IS NOT NULL
        FROM workers JOIN runs USING(space,phase,generation)
        JOIN ran_on USING(space,phase,generation)
        WHERE space=? AND phase=? AND generation=? AND state='fenced'",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((own_logins, stopped, automatic, had_process, edits_kept)) = facts else {
        return Ok(None);
    };
    Ok(Some(Fenced {
        own_logins,
        stopped,
        automatic,
        had_process,
        edits_kept,
    }))
}

pub(crate) async fn latest_save(
    db: impl Executor<'_, Database = Sqlite>,
    space: &str,
    phase: &str,
) -> Result<Option<(i64, String)>> {
    sqlx::query_as(
        "SELECT number,files FROM saves WHERE space=? AND phase=? ORDER BY number DESC LIMIT 1",
    )
    .bind(space)
    .bind(phase)
    .fetch_optional(db)
    .await
}

/// Check inside the transaction that acts on it, so a fence cannot land in between.
pub(crate) async fn is_active(tx: &mut SqliteConnection, worker: &Worker) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM workers
        WHERE space=? AND phase=? AND generation=? AND state='active')",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_one(tx)
    .await
}
