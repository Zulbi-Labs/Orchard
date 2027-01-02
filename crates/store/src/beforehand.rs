//! What the owner approved to start by itself. See [`orchard_core::beforehand`].

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    AccountKind, Budget, Disposition, Pace, RoutePolicy, Trigger,
    accept::CHECKS_ACCEPT,
    beforehand::{Decision, Ended, Model, Moment, Payer, Since, decide, ended},
    handoff::{Asker, Blocked},
    needs_person::Action,
    phase::Status,
    request_checks::REQUEST_CHECKS,
    tries::{MOST, says},
};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    Store,
    board::tick,
    commands::{Refusal, Tap, Tapped, Touches},
    needs_person::{About, NeedsPerson, held_since},
    pauses::{For, PauseShown, is_paced, pace},
    projects::{Agent, kind_named, set_agent, starts_from, stored_policy},
    read::{Limits, limits, turns},
    results::outdate_proposal,
    tasks::project_of,
    tries::{due, went_on},
    values::json,
    workers::{Asks, Handed, Next, Order, Worker, first_worker, hand_over, startable},
};

/// A complete exception to the task choice. A missing model lets this tool choose.
#[derive(Clone, Debug)]
pub struct StepAgent {
    pub same_model: bool,
    pub phase: String,
    pub account: String,
    pub policy: RoutePolicy,
    pub signed_in: Option<String>,
    pub asks: Asks,
}

/// Which phases start by themselves, and where.
#[derive(Clone, Copy, Debug)]
pub struct ByItself<'a> {
    pub agents: &'a [StepAgent],
    pub account: &'a str,
    /// Each ID with its newest generation, or 0. A design approval may name a finished
    /// step as the template for its counterpart in a new change. Only the copy starts.
    pub phases: &'a [(String, i64)],
    /// The Host's policy for the account.
    pub policy: RoutePolicy,
    /// Who is signed in to the tool, in a form that shows nobody. `None` if it does not say.
    pub signed_in: Option<&'a str>,
    /// The newest approval that the page knew.
    pub before: StartsShown,
    /// Each of them asks its tool for this.
    pub asks: &'a Asks,
    pub pause: PauseShown,
    /// The project has this account and these choices from now on, unless it has some already.
    pub keep: bool,
    /// [`crate::ProjectView::starts_from`] on screen.
    pub starts_from: &'a str,
    /// How often Orchard may send work back by itself, for all phases of each change together. See
    /// [`orchard_core::tries`].
    pub tries: i64,
    /// Every check that passes may accept a step for which another one follows, see
    /// [`orchard_core::accept::Step`].
    pub checks_accept: Option<&'a [crate::ProjectCheck]>,
    /// The checks of its pull request count too, see [`orchard_core::request_checks`].
    pub request_checks: bool,
}

/// How a task stood on the page when the owner said yes to more than one start of now. Whatever
/// changed since can make that another yes, so the tap counts only if all of it is still so.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen<'a> {
    /// The newest approval of a design, or 0.
    pub publication: i64,
    /// The newest revision.
    pub newest: i64,
    /// See [`crate::PlanView::version`].
    pub plan: i64,
    /// The phases that the tap is about, each with its newest generation or 0. Also one that was
    /// stopped, because nothing works then, as before it started.
    pub phases: &'a [(String, i64)],
    /// `None` if nothing starts.
    pub pause: Option<PauseShown>,
    /// As [`ByItself::starts_from`]. `None` if nothing starts.
    pub starts_from: Option<&'a str>,
}

/// The newest approval when the page was made: its number and whether it still held, also if nothing
/// of it was left to show. If there never was one, 0 and false. A pair never comes back, because the
/// number only goes up and an approval that ended stays ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartsShown {
    pub number: i64,
    pub holds: bool,
}

/// The same for a task whose design is approved already, with what was on screen.
#[derive(Clone, Copy, Debug)]
pub struct StartsByItself<'a> {
    pub starts: ByItself<'a>,
    /// The newest approval.
    pub publication: i64,
    /// The newest revision, which can be another one than the approved one.
    pub newest: i64,
    /// See [`crate::PlanView::version`].
    pub plan: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartsView {
    /// A sign-in pause leaves the approval in force, so the owner can still take it back.
    pub waiting: bool,
    /// The possible retry, followed by unstarted steps, in dispatch order.
    pub upcoming: Vec<Upcoming>,
    pub agents: Vec<(String, Agent)>,
    pub same_models: Vec<String>,
    pub number: i64,
    pub account: String,
    pub by: String,
    /// In Unix milliseconds.
    pub at: i64,
    /// The phases that it names and that got no worker since.
    pub phases: Vec<String>,
    pub asks: Asks,
    pub ended: Option<Ended>,
    /// See [`ByItself::tries`], and how many of them were used.
    pub tries: i64,
    pub used: i64,
    /// What starts when, or why nothing does any more.
    pub says: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upcoming {
    pub phase: String,
    pub again: bool,
    pub agent: Agent,
    pub may_spend: bool,
}

/// The owner answered a question or sent a result back, and the phase goes on because of that tap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoesOnView {
    pub waiting: Option<String>,
    /// As [`StartsView::number`]. [`Store::ask_first`] takes it back.
    pub number: i64,
    /// The one of the run that asked, and what the owner chose for that.
    pub account: String,
    pub asks: Asks,
    pub ended: Option<Ended>,
}

/// The run handed to the Host and the limits that hold now, including after a wait for disk space.
pub struct LaunchTerms {
    pub allowed_as: Option<String>,
    pub account: String,
    pub asks: Asks,
    pub person: Option<String>,
    pub exact: Option<bool>,
    pub answer: bool,
    pub same: bool,
    pub automatic: bool,
    pub limited: bool,
    pub paused: bool,
}

/// A phase that may start or go on now, because the owner said so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToStart {
    pub same_model: bool,
    pub exact_models: bool,
    /// Resume may start this only after the comparison of the preceding step.
    pub after_files: bool,
    pub task: String,
    pub phase: String,
    pub account: String,
    pub asks: Asks,
    /// The account reached its usage limit, and that is not over yet.
    pub limited: bool,
    /// The generation that the new worker follows, or 0 for the first one.
    pub follows: i64,
    /// It is a try, so the last result or the lack of one goes back. See [`orchard_core::tries`].
    pub again: bool,
    /// It is for an answer, and not for the approval of a design.
    pub answers: bool,
    /// The number of that approval, and when it was given in Unix milliseconds.
    pub approval: i64,
    pub at: i64,
    /// Whom it was given for, see [`ByItself::signed_in`].
    pub signed_in: Option<String>,
    /// See [`crate::GoesOn::without`].
    pub without: Option<String>,
    /// The owner keeps this start for a person, so it rests.
    pub needs: Option<NeedsPerson>,
    /// Its project is paused too.
    pub paused: bool,
    /// It rested, and since then its turn went away, such as when the phase before it was opened again.
    pub away: bool,
}

#[derive(Clone)]
pub(crate) struct ApprovedAgent {
    pub same_model: bool,
    pub account: String,
    pub name: String,
    pub kind: AccountKind,
    pub asks: Asks,
    pub may_spend: bool,
    pub signed_in: Option<String>,
}

/// The newest one of a task, or for a phase with an answer.
#[derive(Clone)]
pub(crate) struct Beforehand {
    pub exact_models: bool,
    pub number: i64,
    pub default: ApprovedAgent,
    pub agents: BTreeMap<String, ApprovedAgent>,
    pub by: String,
    pub at: i64,
    pub ended: Option<Ended>,
    pub lost: Option<String>,
    pub uncertain: bool,
    /// One of its phases that works now.
    pub working: Option<String>,
    /// It is for an answer, and names the phase that asked.
    pub answers: bool,
    pub without: Option<String>,
    /// Those that got no worker since, in order.
    pub phases: Vec<Named>,
    /// Those that got one, in order. A try is for one of them.
    pub begun: Vec<Named>,
    /// See [`ByItself::tries`]. Each change has that many.
    pub tries: i64,
    /// By all changes together.
    pub used: i64,
    /// See [`ByItself::checks_accept`].
    pub checks_accept: bool,
    pub request_checks: bool,
    pub request_stop: Option<String>,
}

#[derive(Clone)]
pub(crate) struct Named {
    pub id: String,
    /// Its place in the workflow.
    pub place: u32,
    /// The change that it builds. `None` if an agent designs in it.
    pub line: Option<String>,
    pub name: String,
    /// The last step of its change that changes files.
    pub is_change: bool,
    /// How many tries that change used.
    pub used: i64,
    /// See [`ToStart::follows`].
    pub follows: i64,
    /// Accepted or left out.
    pub over: bool,
    pub unidentified: bool,
    pub parallel: Option<String>,
}

fn first_open(begun: &[Named], tries: i64) -> impl Iterator<Item = &Named> {
    let open = begun.iter().filter(|phase| !phase.over);
    let mut seen = BTreeMap::new();
    open.filter(move |phase| match seen.entry(&phase.line) {
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(&phase.parallel);
            true
        }
        std::collections::btree_map::Entry::Occupied(entry) => {
            phase.parallel.is_some() && *entry.get() == &phase.parallel
        }
    })
    .filter(move |phase| phase.used < tries)
}

#[test]
fn only_the_first_unfinished_step_of_each_change_can_retry() {
    let step = |place, line: &str, over, used| Named {
        place,
        line: Some(line.to_owned()),
        over,
        used,
        follows: 0,
        id: place.to_string(),
        name: String::new(),
        is_change: true,
        unidentified: false,
        parallel: None,
    };
    let begun = [
        step(1, "data", true, 0),
        step(2, "data", false, 0),
        step(3, "data", false, 0),
        step(4, "page", false, 0),
        step(5, "watch", false, 1),
        step(6, "watch", false, 0),
    ];
    let due: Vec<_> = first_open(&begun, 1).map(|step| step.place).collect();
    assert_eq!(due, [2, 4]);
}

impl Beforehand {
    pub(crate) fn decision(&self, at: Moment) -> Decision {
        let payer = match self.lost.as_deref() {
            None => Payer::Same,
            Some(_) if self.ended.is_some() => Payer::Changed,
            Some(_) if self.uncertain => Payer::Uncertain,
            Some(id) if self.on(id).signed_in.is_none() && !self.on(id).kind.says_who() => {
                Payer::CannotProve
            }
            Some(_) => Payer::SignedOut,
        };
        decide(at, payer, Model::Known)
    }

    pub(crate) fn waiting(&self, at: Moment, step: &str) -> Option<String> {
        let agent = self.on(self.lost.as_deref()?);
        if agent.same_model && agent.asks.model.is_none() {
            return Some(orchard_core::beforehand::choose_model(step));
        }
        self.decision(at).reason(at, &agent.name, step)
    }

    pub fn on(&self, phase: &str) -> &ApprovedAgent {
        self.agents.get(phase).unwrap_or(&self.default)
    }

    pub fn shown(&self) -> StartsShown {
        StartsShown {
            number: self.number,
            holds: self.ended.is_none(),
        }
    }

    /// The first phase that a try can still be for. Not one that has not begun, because its own start
    /// says that.
    pub fn may_try(&self) -> Option<&Named> {
        self.may_be_tried().next()
    }

    /// The first open phase of each change, if a try can still be for it.
    pub fn may_be_tried(&self) -> impl Iterator<Item = &Named> {
        first_open(&self.begun, self.tries)
    }

    /// The first change with a try left, in the same order as the scheduler.
    pub fn tries_for(&self) -> Option<&Named> {
        self.may_try()
            .or_else(|| self.phases.iter().find(|p| !p.over && p.used < self.tries))
    }

    pub fn upcoming(&self) -> impl Iterator<Item = (&Named, &ApprovedAgent, bool)> {
        let retries = self.may_be_tried();
        retries.map(|step| (step, self.on(&step.id), true)).chain(
            self.phases
                .iter()
                .map(|step| (step, self.on(&step.id), false)),
        )
    }

    /// What its tries lead to, or nothing without one.
    pub fn says_tries(&self) -> Option<String> {
        let next = self.tries_for()?;
        let mut open = self.begun.iter().chain(&self.phases);
        let change = open.find(|phase| phase.line == next.line && !phase.over && phase.is_change);
        Some(says(
            change.map(|phase| &*phase.name),
            self.tries - next.used,
            next.used,
        ))
    }

    /// What it lets the checks do, as long as a step follows that it starts.
    pub fn says_checks(&self) -> Option<String> {
        (self.checks_accept && !self.phases.is_empty()).then(|| CHECKS_ACCEPT.into())
    }

    /// Whether the checks of the pull request matter to either of them.
    pub fn says_request_checks(&self) -> Option<String> {
        let matters = self.says_checks().is_some() || self.says_tries().is_some();
        (self.request_checks && matters).then(|| REQUEST_CHECKS.into())
    }

    /// Something can still start because of it.
    fn has_left(&self) -> bool {
        !self.phases.is_empty() || self.may_try().is_some()
    }

    /// By phase, for one with an answer.
    pub fn goes_on(&self) -> impl Iterator<Item = (String, GoesOnView)> {
        self.phases.iter().map(|phase| {
            let view = GoesOnView {
                waiting: self.waiting(Moment::Answer, "the start"),
                number: self.number,
                account: self.default.account.clone(),
                asks: self.default.asks.clone(),
                ended: self.ended,
            };
            (phase.id.clone(), view)
        })
    }
}

impl Store {
    /// The owner approves that phases of a task start by themselves. It takes the place of an
    /// earlier one. Gives its number.
    pub async fn start_by_itself(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: StartsByItself<'_>,
    ) -> Result<Tapped<i64>> {
        let space = tap.space;
        let what = json(&(
            ("start by itself", task),
            (shown.publication, shown.newest, shown.plan),
        )) + &told(Some(shown.starts));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        // For steps that design, `publication` is the yes to the brief, and nothing is approved yet.
        let first = shown.starts.phases.first().map(|(phase, _)| phase);
        let (designs, yes): (bool, i64) = sqlx::query_as(
            "SELECT coalesce((SELECT designs FROM phases WHERE space=?1 AND task=?2 AND id=?3), 0),
            (SELECT coalesce(max(number),0) FROM step_yeses WHERE space=?1 AND phase=?3)",
        )
        .bind(space)
        .bind(task)
        .bind(first)
        .fetch_one(&mut *tx)
        .await?;
        let seen = Seen {
            publication: if designs { 0 } else { shown.publication },
            newest: shown.newest,
            plan: shown.plan,
            phases: shown.starts.phases,
            pause: Some(shown.starts.pause),
            starts_from: Some(shown.starts.starts_from),
        };
        let same = shown.publication > 0
            && (!designs || shown.publication == yes)
            && is_as_seen(&mut tx, space, task, seen).await?
            && is_as_shown(&mut tx, space, task, shown.starts).await?;
        if !same {
            return Ok(Refusal::Outdated.into());
        }
        if shown.starts.keep {
            keep_agent(&mut tx, space, &project, shown.starts).await?;
        }
        let number = match add(&mut tx, tap, task, shown.starts, Had::Nobody).await? {
            Ok(number) => number,
            Err(refusal) => return Ok(refusal.into()),
        };
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(number))
    }

    /// From now on the owner is asked before each start of the task, or before the one that an answer
    /// is for. `number` is what they saw. A phase that started already goes on, and the owner stops it
    /// there.
    pub async fn ask_first(&self, tap: Tap<'_>, task: &str, number: i64) -> Result<Tapped<()>> {
        let what = json(&("ask first", task, number));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let mut all = answered(&mut tx, tap.space, Some(task)).await?;
        all.extend(read(&mut tx, tap.space, Some(task)).await?);
        let Some((_, one)) = all.into_iter().find(|(_, one)| one.number == number) else {
            return Ok(Refusal::Outdated.into());
        };
        if !one.has_left()
            && let Some(phase) = one.working
        {
            return Ok(Refusal::HasStarted(phase).into());
        }
        if !end(&mut tx, number, "taken_back").await? {
            return Ok(Refusal::Outdated.into());
        }
        let project = project_of(&mut tx, tap.space, task).await?;
        tap.record(&mut tx, &what, task, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    pub async fn launch_terms(&self, worker: &Worker) -> Result<LaunchTerms> {
        let mut tx = self.0.begin().await?;
        let row = sqlx::query(
            "SELECT r.account, r.allowed_as, r.asked_model, r.asked_effort, w.automatic, b.exact_models,
            b.answers IS NOT NULL AS answer, s.keep_model IS NOT NULL AS same_model,
            CASE WHEN s.agent IS NOT NULL THEN s.person WHEN b.number IS NOT NULL THEN b.signed_in
                ELSE r.signed_in END AS person,
            EXISTS (SELECT 1 FROM held_tasks h WHERE h.space=p.space AND h.task=p.task) AS paused
            FROM runs r JOIN workers w USING(space,phase,generation)
            JOIN phases p ON p.space=r.space AND p.id=r.phase
            LEFT JOIN beforehand b ON b.space=r.space AND b.number=r.approved_by
            LEFT JOIN beforehand_phases s ON s.number=b.number AND s.phase=r.phase
            WHERE r.space=? AND r.phase=? AND r.generation=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&mut *tx)
        .await?;
        let account: String = row.try_get("account")?;
        let person: Option<String> = row.try_get("person")?;
        let asks = Asks::from(&row)?;
        Ok(LaunchTerms {
            allowed_as: row.try_get("allowed_as")?,
            limited: crate::limits::is_at_limit(&mut tx, worker).await?,
            account,
            asks,
            person,
            exact: row.try_get("exact_models")?,
            answer: row.try_get("answer")?,
            same: row.try_get("same_model")?,
            automatic: row.try_get("automatic")?,
            paused: row.try_get("paused")?,
        })
    }

    /// The phases that may start now without another tap. The Host starts each with
    /// [`Store::start_approved`], which looks at everything again.
    pub async fn to_start(&self, space: &str) -> Result<Vec<ToStart>> {
        ready(&mut *self.0.begin().await?, space, None, None).await
    }

    /// What starts as soon as the owner allows this account without a limit, because they approved it
    /// before and only the budget holds it. The page names it before that tap.
    pub async fn starts_when_allowed(&self, space: &str, account: &str) -> Result<Vec<ToStart>> {
        held_by_budget(&mut *self.0.begin().await?, space, account).await
    }

    /// Start the next worker of a phase, because the owner approved that beforehand or with an answer. If
    /// it is a try, what goes back is worked out here anew, and it is counted in the same step.
    /// `base` counts for the first worker of a task, and is the newest commit of the base branch.
    /// `signed_in` is who is signed in to the tool now, see [`ByItself::signed_in`].
    pub async fn start_approved(
        &self,
        space: &str,
        phase: &str,
        base: &str,
        order: Order<'_>,
        signed_in: Option<&str>,
    ) -> Result<std::result::Result<Handed, Refusal>> {
        let mut tx = self.write().await?;
        let task: Option<Option<String>> =
            sqlx::query_scalar("SELECT task FROM phases WHERE space=? AND id=?")
                .bind(space)
                .bind(phase)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(task) = task.flatten() else {
            return Ok(Err(Refusal::Missing));
        };
        let found = given(&mut tx, space, Some(&task)).await?;
        let names = |one: &Beforehand| {
            let one = one.phases.iter().find(|one| one.id == phase);
            one.map(|one| one.follows)
        };
        let mut again = None;
        let mut found = (found.iter()).find_map(|(_, one)| Some((one.clone(), names(one)?)));
        if found.is_none()
            && let Some((one, last, no)) = due(&mut tx, space, &task, phase).await?
        {
            found = Some((one, last));
            again = Some(no);
        }
        let same = |one: &Beforehand| {
            let agent = one.on(phase);
            (&*agent.account, &agent.asks) == (order.account, order.asks)
        };
        let Some((one, follows)) = found.filter(|(one, _)| same(one)) else {
            return Ok(Err(Refusal::Handoff(Blocked::AskOwner)));
        };
        if let Some((artifact, open)) =
            crate::review_requests::recheck(&mut tx, space, one.number, phase, follows).await?
            && (!open
                || crate::review_requests::merging(&mut tx, space, &artifact).await?
                || crate::projects::dispatch(
                    &mut tx,
                    space,
                    order.account,
                    order.policy,
                    Trigger::ReviewRequest,
                    For::Phase(phase),
                )
                .await?
                    != Some(orchard_core::Disposition::EligibleForDispatch))
        {
            return Ok(Err(Refusal::Handoff(Blocked::Denied)));
        }
        // Where the way names somebody now, a yes that names nobody can have been for another payer.
        let agent = one.on(phase);
        let at = if one.answers {
            Moment::Answer
        } else if again.is_some() {
            Moment::Retry
        } else {
            Moment::Start
        };
        let payer = match (agent.signed_in.as_deref(), signed_in) {
            (Some(_), None) => Payer::Uncertain,
            (None, None) if agent.kind.says_who() => Payer::Uncertain,
            (expected, seen) if expected != seen => Payer::Changed,
            _ => Payer::Same,
        };
        let hold = match decide(at, payer, Model::Known) {
            Decision::Start => None,
            Decision::Wait => {
                Some("UPDATE beforehand_phases SET unidentified=1 WHERE number=?1 AND phase=?2")
            }
            Decision::AskAgain => {
                Some("UPDATE beforehand SET ended='signed_in', lost_phase=?2 WHERE number=?1")
            }
            Decision::Refuse(_) => return Ok(Err(Refusal::Handoff(Blocked::Denied))),
        };
        if let Some(sql) = hold {
            sqlx::query(sql)
                .bind(one.number)
                .bind(phase)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(Err(Refusal::Handoff(Blocked::AskOwner)));
        }
        let tapped = one.answers.then_some(one.at);
        match pace(&mut tx, space, For::Phase(phase), tapped).await? {
            Pace::Paused => return Ok(Err(Refusal::Handoff(Blocked::Paused))),
            Pace::NeedsPerson => return Ok(Err(Refusal::Handoff(Blocked::NeedsPerson))),
            Pace::Runs => {}
        }
        // Another run can have found the limit a moment ago.
        if limits(&mut *tx, space, 0).await?.holds(
            order.account,
            signed_in,
            order.asks.model.as_deref(),
        ) {
            return Ok(Err(Refusal::Handoff(Blocked::Denied)));
        }
        if again.is_some() {
            outdate_proposal(&mut tx, space, phase).await?;
        }
        let handed = if follows == 0 {
            let by = Trigger::ApprovedStart;
            let first = first_worker(&mut tx, space, phase, base, &order, by).await?;
            first.map(|(handed, _)| handed)
        } else {
            let facts = match startable(&mut tx, space, phase, &order).await? {
                Ok(facts) => facts,
                Err(refusal) => return Ok(Err(refusal)),
            };
            let old = Worker {
                space: space.into(),
                phase: phase.into(),
                generation: follows,
            };
            let asker = match one.answers {
                true => Asker::Answer,
                false => Asker::Approval,
            };
            match hand_over(&mut tx, &old, asker, &order, facts).await? {
                Next::Handed(handed) => Ok(handed),
                Next::Blocked(why) => Err(Refusal::Handoff(why)),
                Next::NotFenced => Err(Refusal::Outdated),
                Next::Refused(refusal) => Err(refusal),
            }
        };
        if let Ok(handed) = &handed {
            sqlx::query("UPDATE runs SET approved_by=? WHERE space=? AND phase=? AND generation=?")
                .bind(one.number)
                .bind(space)
                .bind(phase)
                .bind(handed.worker.generation)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE beforehand_phases SET keep_model=? WHERE number=? AND phase=? AND keep_model IS NOT NULL")
                .bind(handed.worker.generation).bind(one.number).bind(phase).execute(&mut *tx).await?;
            if let Some(no) = &again {
                went_on(&mut tx, &handed.worker, &one, no).await?;
            }
            tx.commit().await?;
        }
        Ok(handed)
    }
}

/// `as_word` is one of those that the table allows. False if it ended before.
async fn end(tx: &mut SqliteConnection, number: i64, as_word: &str) -> Result<bool> {
    let ended = sqlx::query("UPDATE beforehand SET ended=? WHERE number=? AND ended IS NULL")
        .bind(as_word)
        .bind(number)
        .execute(tx)
        .await?;
    Ok(ended.rows_affected() == 1)
}

/// The owner takes this one back.
pub(crate) async fn take_back(tx: &mut SqliteConnection, number: i64) -> Result<bool> {
    end(tx, number, "taken_back").await
}

/// When the owner answered, so that this phase goes on.
pub(crate) async fn answered_at(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
) -> Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT max(b.at) FROM beforehand b JOIN beforehand_phases s USING(number)
        WHERE b.space=? AND s.phase=? AND b.answers IS NOT NULL AND b.ended IS NULL",
    )
    .bind(space)
    .bind(phase)
    .fetch_one(tx)
    .await
}

/// What the owner took back or changed for more than one yes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Because<'a> {
    /// What this account may spend.
    Budget(&'a str),
    /// Where the work of this project starts.
    StartsFrom(&'a str),
}

/// Ends every yes that this counts for and that still waits for something. It stays ended, also if the
/// owner changes it back. One with a try left can wait again although all its phases are accepted: the
/// owner can reopen one.
pub(crate) async fn end_because(
    tx: &mut SqliteConnection,
    space: &str,
    because: Because<'_>,
) -> Result<()> {
    let project = match because {
        Because::Budget(account) => return lost_choice(tx, space, account, Loss::Budget).await,
        Because::StartsFrom(project) => project,
    };
    sqlx::query(
        "UPDATE beforehand SET ended='taken_back', because='starts_from'
        WHERE space=?1 AND ended IS NULL AND task IN (SELECT id FROM tasks WHERE space=?1 AND project=?2)
        AND EXISTS (SELECT 1 FROM beforehand_phases s
            WHERE s.number=beforehand.number AND (NOT EXISTS (SELECT 1 FROM workers w
                WHERE w.space=s.space AND w.phase=s.phase AND w.generation>s.follows)
            -- Each change has its own, so this can end one that has none left. That one waits for nothing.
            OR tries*(SELECT count(*) FROM lines l WHERE l.space=s.space AND l.task=beforehand.task)
                >(SELECT coalesce(sum(review_rounds),0) FROM beforehand_phases WHERE number=s.number)+(SELECT count(n) FROM went_on g WHERE g.number=s.number)))",
    ).bind(space).bind(project).execute(tx).await?;
    Ok(())
}

/// Everything that holds and has something left, each with its task. What an answer lets go on comes
/// first.
async fn given(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<Vec<(String, Beforehand)>> {
    let all = grants(tx, space, task).await?;
    eligible(tx, space, all).await
}

async fn grants(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<Vec<(String, Beforehand)>> {
    let mut all = answered(tx, space, task).await?;
    all.extend(read(tx, space, task).await?);
    all.retain(|(_, one)| {
        one.ended.is_none()
            && one.decision(if one.answers {
                Moment::Answer
            } else {
                Moment::Start
            }) == Decision::Start
            && one.has_left()
    });
    Ok(all)
}

async fn eligible(
    tx: &mut SqliteConnection,
    space: &str,
    all: Vec<(String, Beforehand)>,
) -> Result<Vec<(String, Beforehand)>> {
    // Both the queue and the handoff read this. A look can come between them.
    let mut ready = Vec::new();
    for (task, mut one) in all {
        if one.request_checks {
            let lines: BTreeSet<_> = one.phases.iter().filter_map(|p| p.line.clone()).collect();
            for line in lines {
                if crate::request_checks::holds_next(tx, space, &one, &line).await? {
                    one.phases
                        .retain(|phase| phase.line.as_ref() != Some(&line));
                }
            }
        }
        if one.has_left() {
            ready.push((task, one));
        }
    }
    Ok(ready)
}

/// The phases that may start now without another tap, or the ones that only the pause of this project
/// holds.
pub(crate) async fn ready(
    tx: &mut SqliteConnection,
    space: &str,
    paused: Option<&str>,
    active: Option<&Limits>,
) -> Result<Vec<ToStart>> {
    let all = given(tx, space, None).await?;
    starts_in(tx, space, paused, active, all, false).await
}

/// Compare all grants that have reached their step, before scheduling
/// chooses one worker or waits for pull request checks.
pub(crate) async fn armed(tx: &mut SqliteConnection, space: &str) -> Result<Vec<ToStart>> {
    let all = grants(tx, space, None).await?;
    starts_in(tx, space, None, None, all, true).await
}

async fn starts_in(
    tx: &mut SqliteConnection,
    space: &str,
    paused: Option<&str>,
    active: Option<&Limits>,
    mut all: Vec<(String, Beforehand)>,
    preview: bool,
) -> Result<Vec<ToStart>> {
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let held: Vec<String> = sqlx::query_scalar("SELECT task FROM held_tasks WHERE space=?")
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
    let held: BTreeSet<_> = held.into_iter().collect();
    all.retain(|(task, _)| held.contains(task) == paused.is_some());
    let limited = match active {
        Some(snapshot) => snapshot,
        None => &limits(&mut *tx, space, 0).await?,
    };
    let mut found: Vec<ToStart> = Vec::new();
    let tasks: Vec<_> = all.iter().map(|(task, _)| task.as_str()).collect();
    for turn in turns(tx, space, &tasks, paused).await? {
        let here = found.len();
        for (_, one) in all.iter().filter(|(of, _)| *of == turn.task) {
            let can = |phase: &Named| {
                let status = turn.phases.get(&phase.id).copied();
                match phase.follows {
                    0 => status == Some(Status::Ready),
                    _ => matches!(
                        status,
                        Some(Status::Continue | Status::Stopped | Status::Waits)
                    ),
                }
            };
            let mut after = None;
            if paused.is_some() && one.checks_accept && !one.phases.iter().any(can) {
                for waiting in &one.begun {
                    if turn.phases.get(&waiting.id) == Some(&Status::Result)
                        && let Some(next) = crate::checks_accept::after_acceptance(
                            tx,
                            space,
                            &turn.task,
                            one,
                            &waiting.id,
                        )
                        .await?
                    {
                        after = Some(next);
                        break;
                    }
                }
            }
            for (phase, agent, again) in one.upcoming() {
                if !preview
                    && turn.phases.iter().any(|(id, status)| {
                        *status == Status::Working && !turn.peers(id, &phase.id)
                    })
                {
                    continue;
                }
                let after_files = !again
                    && after
                        .as_ref()
                        .is_some_and(|id| *id == phase.id || turn.peers(id, &phase.id));
                let follows = if again {
                    let Some((_, last, _)) = due(tx, space, &turn.task, &phase.id).await? else {
                        continue;
                    };
                    last
                } else if after_files || can(phase) {
                    phase.follows
                } else {
                    continue;
                };
                let phase = phase.id.clone();
                if found.iter().any(|other| other.phase == phase) {
                    continue;
                }
                let (about, tapped) = (About::Phase(&phase), one.answers.then_some(one.at));

                let needs = held_since(&mut *tx, space, Action::Start, about, tapped).await?;
                let waits = limited.holds(
                    &agent.account,
                    agent.signed_in.as_deref(),
                    agent.asks.model.as_deref(),
                );
                // Only peers of one change run together. As before, a held answer
                // can yield to another change when no member can start.
                let chosen = &found[here..];
                if !preview
                    && let Some(other) = chosen.first()
                    && !turn.peers(&other.phase, &phase)
                {
                    if chosen.iter().any(|one| !one.limited && one.needs.is_none())
                        || waits
                        || needs.is_some()
                        || turn.lines.get(&other.phase) == turn.lines.get(&phase)
                    {
                        continue;
                    }
                    found.truncate(here);
                }
                found.push(ToStart {
                    same_model: agent.same_model,
                    exact_models: one.exact_models,
                    after_files,
                    needs,
                    task: turn.task.clone(),
                    phase,
                    limited: waits,
                    follows,
                    again,
                    answers: one.answers,
                    account: agent.account.clone(),
                    asks: agent.asks.clone(),
                    approval: one.number,
                    at: one.at,
                    signed_in: agent.signed_in.clone(),
                    without: one.without.clone(),
                    paused: paused.is_some(),
                    away: false,
                });
            }
        }
    }
    Ok(found)
}

/// Remembers what has its turn and only rests because a person has to start it, so that whoever ends that
/// later sees it also if its turn goes away before. **Whatever can bring a turn calls this.** A try is
/// only for the no that it answers, and another no is something new.
pub(crate) async fn note_rests(tx: &mut SqliteConnection, space: &str) -> Result<()> {
    let any: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM needs_person
        WHERE space=? AND action='start' AND ended_at IS NULL)",
    )
    .bind(space)
    .fetch_one(&mut *tx)
    .await?;
    if !any {
        return Ok(());
    }
    let mut all = ready_or_paused(tx, space).await?;
    all.retain(|one| one.needs.is_some() && !one.again);
    set_rested(tx, &all, true).await
}

pub(crate) async fn set_rested(
    tx: &mut SqliteConnection,
    all: &[ToStart],
    rested: bool,
) -> Result<()> {
    for one in all {
        sqlx::query("UPDATE beforehand_phases SET rested=?1 WHERE number=?2 AND phase=?3")
            .bind(rested)
            .bind(one.approval)
            .bind(&one.phase)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// What has its turn, whether a pause is in its way too or not. An archived project is paused as well.
pub(crate) async fn ready_or_paused(
    tx: &mut SqliteConnection,
    space: &str,
) -> Result<Vec<ToStart>> {
    let mut all = ready(tx, space, None, None).await?;
    let paused: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT project FROM held_tasks WHERE space=?")
            .bind(space)
            .fetch_all(&mut *tx)
            .await?;
    for project in &paused {
        all.extend(ready(tx, space, Some(project), None).await?);
    }
    Ok(all)
}

/// What is kept for a person now of all that may start: what has its turn, and what rested before its turn
/// went away.
pub(crate) async fn resting(tx: &mut SqliteConnection, space: &str) -> Result<Vec<ToStart>> {
    let mut all = ready_or_paused(tx, space).await?;
    let rested: Vec<(i64, String)> = sqlx::query_as(
        "SELECT s.number, s.phase FROM beforehand_phases s JOIN beforehand b USING(number)
        WHERE b.space=? AND b.ended IS NULL AND s.rested=1",
    )
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    if !rested.is_empty() {
        let rested: BTreeSet<_> = rested.into_iter().collect();
        for (task, one) in given(tx, space, None).await? {
            for phase in &one.phases {
                if !rested.contains(&(one.number, phase.id.clone()))
                    || all.iter().any(|other| other.phase == phase.id)
                {
                    continue;
                }
                let (about, tapped) = (About::Phase(&phase.id), one.answers.then_some(one.at));
                let agent = one.on(&phase.id);
                all.push(ToStart {
                    same_model: agent.same_model,
                    exact_models: one.exact_models,
                    after_files: false,
                    needs: held_since(&mut *tx, space, Action::Start, about, tapped).await?,
                    task: task.clone(),
                    phase: phase.id.clone(),
                    limited: false,
                    follows: phase.follows,
                    again: false,
                    answers: one.answers,
                    account: agent.account.clone(),
                    asks: agent.asks.clone(),
                    approval: one.number,
                    at: one.at,
                    signed_in: agent.signed_in.clone(),
                    without: one.without.clone(),
                    paused: false,
                    away: true,
                });
            }
        }
    }
    all.retain(|one| one.needs.is_some());
    Ok(all)
}

/// What [`Store::allow`] lets start on this account. Not what a person has to start there.
pub(crate) async fn held_by_budget(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
) -> Result<Vec<ToStart>> {
    let budget = stored_policy(tx, space, account)
        .await?
        .map(|policy| policy.budget);
    let holds = |one: &ToStart| match budget {
        // An answer goes without a budget, so this tap does not start it.
        Some(Budget::NotSet) => !one.answers,
        Some(Budget::Spent) => true,
        Some(Budget::NoLimit | Budget::Left) | None => false,
    };
    let mut all = ready(tx, space, None, None).await?;
    all.retain(|one| one.account == account && one.needs.is_none() && holds(one));
    if matches!(budget, Some(Budget::NotSet | Budget::Spent)) {
        all.extend(Box::pin(crate::review_requests::after_budget(tx, space, account)).await?);
    }
    Ok(all)
}

/// Compare it in the transaction of the tap, before that changes anything.
pub(crate) async fn is_as_seen(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    seen: Seen<'_>,
) -> Result<bool> {
    let now: Option<(String, i64, i64, i64)> = sqlx::query_as(
        "SELECT t.project,
        (SELECT coalesce(max(number),0) FROM publications WHERE space=?1 AND task=?2),
        (SELECT max(number) FROM revisions WHERE space=?1 AND task=?2), p.version
        FROM tasks t JOIN plans p ON p.space=t.space AND p.task=t.id WHERE t.space=?1 AND t.id=?2",
    )
    .bind(space)
    .bind(task)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((project, publication, newest, plan)) = now else {
        return Ok(false);
    };
    if (publication, newest, plan) != (seen.publication, seen.newest, seen.plan) {
        return Ok(false);
    }
    if let Some(shown) = seen.starts_from
        && starts_from(&mut *tx, space, &project).await?.as_deref() != Some(shown)
    {
        return Ok(false);
    }
    for (phase, generation) in seen.phases {
        // Also one that this tap switches on. Whether it is one of the task that may start is what
        // `add` asks, once that is done.
        let now: i64 = sqlx::query_scalar(
            "SELECT coalesce(max(generation),0) FROM workers WHERE space=? AND phase=?",
        )
        .bind(space)
        .bind(phase)
        .fetch_one(&mut *tx)
        .await?;
        if now != *generation {
            return Ok(false);
        }
    }
    match seen.pause {
        None => Ok(true),
        Some(pause) => is_paced(tx, space, &project, task, pause).await,
    }
}

pub(crate) async fn keep_agent(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    starts: ByItself<'_>,
) -> Result<()> {
    let agent = Agent {
        account: starts.account.into(),
        asks: starts.asks.clone(),
    };
    set_agent(tx, space, project, Some(&agent), true).await
}

/// Whether the owner saw what is there now. Otherwise a late tap could bring back what they took
/// back since. Ask this before the tap changes anything.
pub(crate) async fn is_as_shown(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    starts: ByItself<'_>,
) -> Result<bool> {
    let now = read(tx, space, Some(task)).await?.remove(task);
    Ok(now.map_or_else(StartsShown::default, |one| one.shown()) == starts.before)
}

/// What a tap that also approves the design has to compare. Empty without one, as it was before.
pub(crate) fn told(starts: Option<ByItself<'_>>) -> String {
    starts.map_or_else(String::new, |starts| {
        let phases: BTreeSet<_> = starts.phases.iter().collect();
        let StartsShown { number, holds } = starts.before;
        let before = (number, holds);
        let what = (starts.account, phases, before, starts.pause, starts.keep);
        let said = starts.asks.with(json(&(what, starts.starts_from)));
        let said = with_checks(with_tries(said, starts.tries), starts.checks_accept);
        let said = with_request_checks(said, starts.request_checks);
        if starts.agents.is_empty() {
            return said;
        }
        let agents: Vec<_> = starts
            .agents
            .iter()
            .map(|a| (&a.phase, &a.account, &a.signed_in, &a.asks, a.same_model))
            .collect();
        json(&(said, starts.signed_in, agents))
    })
}

/// The same for a tap that does not let the checks accept anything.
pub(crate) fn with_checks(said: String, accept: Option<&[crate::ProjectCheck]>) -> String {
    match accept {
        None => said,
        Some(checks) => json(&(said, "checks accept", checks)),
    }
}

/// The same for one whose page did not say that the checks of the pull request count.
pub(crate) fn with_request_checks(said: String, count: bool) -> String {
    match count {
        false => said,
        true => json(&(said, "request checks")),
    }
}

/// A tap without a number says what it always said, so that it can come again after an update.
pub(crate) fn with_tries(said: String, tries: i64) -> String {
    match tries {
        0 => said,
        tries => json(&(said, "tries", tries)),
    }
}

/// Which phases an approval can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Had {
    /// Only those that never had a worker.
    Nobody,
    /// Also those whose worker ended with this tap or before. The next one goes on from its save.
    Workers,
}

/// Save it for the design and the waits of now.
pub(crate) async fn add(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    task: &str,
    starts: ByItself<'_>,
    had: Had,
) -> Result<std::result::Result<i64, Refusal>> {
    let space = tap.space;
    if let Some(checks) = starts.checks_accept {
        let same: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM checks_of WHERE space=? AND task=? AND list=?)",
        )
        .bind(space)
        .bind(task)
        .bind(json(checks))
        .fetch_one(&mut *tx)
        .await?;
        if !same {
            return Ok(Err(Refusal::Outdated));
        }
    }
    let account = starts.account;
    let phases: BTreeSet<_> = starts.phases.iter().map(|(id, _)| &**id).collect();
    if !(0..=MOST).contains(&starts.tries) {
        return Ok(Err(Refusal::TooManyTries));
    }
    let mut named = BTreeMap::new();
    for agent in starts.agents {
        if !phases.contains(agent.phase.as_str())
            || named.insert(agent.phase.as_str(), agent).is_some()
        {
            return Ok(Err(Refusal::Outdated));
        }
    }
    let choices = std::iter::once((account, starts.policy, starts.signed_in))
        .filter(|_| phases.len() != named.len())
        .chain(
            starts
                .agents
                .iter()
                .map(|a| (a.account.as_str(), a.policy, a.signed_in.as_deref())),
        );
    for (account, policy, person) in choices {
        let Some(stored) = stored_policy(tx, space, account).await? else {
            return Ok(Err(Refusal::Missing));
        };
        // Nothing starts yet, so what can be over by then does not count here: a pause and a budget. Both
        // count at the start.
        let may_ever = |policy: RoutePolicy| {
            let policy = RoutePolicy {
                budget: Budget::NoLimit,
                ..policy
            };
            policy.evaluate(Trigger::ApprovedStart, Pace::Runs)
        };
        match may_ever(stored).min(may_ever(policy)) {
            Disposition::EligibleForDispatch => {}
            Disposition::Inbox => return Ok(Err(Refusal::Handoff(Blocked::AskOwner))),
            Disposition::Block => return Ok(Err(Refusal::Handoff(Blocked::Denied))),
        }
        let kind: String = sqlx::query_scalar("SELECT kind FROM accounts WHERE space=? AND id=?")
            .bind(space)
            .bind(account)
            .fetch_one(&mut *tx)
            .await?;
        if person.is_none() && kind_named(&kind).says_who() {
            return Ok(Err(Refusal::NobodyNamed));
        }
    }
    if !named.is_empty() {
        let pairs: Vec<(String,String)> = sqlx::query_as(
            "SELECT a.phase, a.step FROM one_agent a JOIN phases p ON p.space=a.space AND p.id=a.phase
            WHERE p.space=? AND p.task=? AND a.phase<a.step")
            .bind(space).bind(task).fetch_all(&mut *tx).await?;
        let choice = |id: &str| {
            named
                .get(id)
                .map_or((account, starts.signed_in, starts.asks), |a| {
                    (a.account.as_str(), a.signed_in.as_deref(), &a.asks)
                })
        };
        for (a, b) in pairs {
            if phases.contains(a.as_str())
                && phases.contains(b.as_str())
                && choice(&a) != choice(&b)
            {
                return Ok(Err(Refusal::Outdated));
            }
        }
    }
    // Without a yes of the owner that it could work from, a step waits for nothing that this can give.
    let open: Vec<(String, i64)> = sqlx::query_as(
        "SELECT phase, coalesce(generation,0) FROM phase_facts
        WHERE space=? AND task=? AND accepted=0 AND left_out=0 AND publication>0",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let open: BTreeMap<_, _> = open.iter().map(|(id, last)| (&**id, *last)).collect();
    let may = |last: &i64| *last == 0 || had == Had::Workers;
    if phases.is_empty() || !phases.iter().all(|phase| open.get(phase).is_some_and(may)) {
        return Ok(Err(Refusal::Outdated));
    }
    let phases: Vec<_> = phases.iter().map(|phase| (*phase, open[phase])).collect();
    let on = On {
        agents: starts.agents,
        account,
        signed_in: starts.signed_in,
        asks: starts.asks,
        answers: None,
        without: None,
        tries: starts.tries,
        checks_accept: starts.checks_accept.is_some(),
        request_checks: starts.request_checks,
    };
    Ok(Ok(write(tx, tap, task, on, &phases).await?))
}

struct On<'a> {
    agents: &'a [StepAgent],
    account: &'a str,
    signed_in: Option<&'a str>,
    asks: &'a Asks,
    answers: Option<&'a str>,
    without: Option<&'a str>,
    tries: i64,
    checks_accept: bool,
    request_checks: bool,
}

/// The phase that asked goes on, on the account of the run with this generation and for whoever was
/// signed in to its tool then. The caller made sure that this run is what was on screen. `about` is
/// the request, or the result that was sent back.
pub(crate) async fn add_answer(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    about: &str,
    phase: &str,
    generation: i64,
    without: Option<&str>,
) -> Result<()> {
    let run = sqlx::query(
        "SELECT p.task, r.account, r.signed_in, r.asked_model, r.asked_effort, c.model AS recorded
        FROM runs r JOIN phases p ON p.space=r.space AND p.id=r.phase
        LEFT JOIN conversations c ON c.space=r.space AND c.phase=coalesce(r.conversation_in,r.phase)
            AND c.began=r.conversation
        WHERE r.space=? AND r.phase=? AND r.generation=?",
    )
    .bind(tap.space)
    .bind(phase)
    .bind(generation)
    .fetch_one(&mut *tx)
    .await?;
    let mut asks = Asks::from(&run)?;
    if let Some(name) = asks.model.as_deref() {
        asks.model = orchard_core::same_agent::kept_model(
            (Some(name), Some(name)),
            run.try_get("recorded")?,
        )
        .map(str::to_owned);
    }
    let on = On {
        agents: &[],
        account: run.try_get("account")?,
        signed_in: run.try_get("signed_in")?,
        asks: &asks,
        answers: Some(about),
        without,
        // The yes to the design keeps its own.
        tries: 0,
        checks_accept: false,
        request_checks: false,
    };
    write(tx, tap, run.try_get("task")?, on, &[(phase, generation)]).await?;
    Ok(())
}

/// Each phase comes with the generation that its next worker follows.
async fn write(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    task: &str,
    on: On<'_>,
    phases: &[(&str, i64)],
) -> Result<i64> {
    let space = tap.space;
    let at = tick(tx).await?;
    let number: i64 = sqlx::query_scalar(
        "INSERT INTO beforehand(exact_models,space,task,at,by,account,signed_in,asked_model,asked_effort,
            answers,without,tries,checks_accept,request_checks,designs,publication,revision,plan)
        SELECT 1,?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
            -- Where the owner set who accepts, no yes has this, also not once they take that back.
            ?13 AND NOT EXISTS (SELECT 1 FROM tasks_with_setting c WHERE c.space=?1 AND c.task=?2),
            ?14, p.designs,
            (SELECT max(number) FROM step_yeses WHERE space=?1 AND phase=p.id),
            (SELECT max(number) FROM revisions WHERE space=?1 AND task=?2),
            (SELECT version FROM plans WHERE space=?1 AND task=?2)
        FROM phases p WHERE p.space=?1 AND p.id=?12 RETURNING number",
    )
    .bind(space)
    .bind(task)
    .bind(at)
    .bind(tap.owner)
    .bind(on.account)
    .bind(on.signed_in)
    .bind(&on.asks.model)
    .bind(&on.asks.effort)
    .bind(on.answers)
    .bind(on.without)
    .bind(on.tries)
    .bind(phases.first().map(|(phase, _)| *phase))
    .bind(on.checks_accept)
    .bind(on.request_checks)
    .fetch_one(&mut *tx)
    .await?;
    for (phase, follows) in phases {
        let agent = on.agents.iter().find(|a| a.phase == *phase);
        sqlx::query("INSERT INTO beforehand_phases(number,space,phase,follows,agent,person,model,effort,keep_model) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(number)
            .bind(space)
            .bind(phase)
            .bind(follows)
            .bind(agent.map(|a| &a.account))
            .bind(agent.and_then(|a| a.signed_in.as_ref()))
            .bind(agent.and_then(|a| a.asks.model.as_ref()))
            .bind(agent.and_then(|a| a.asks.effort.as_ref()))
            .bind(agent.filter(|a| a.same_model).map(|_| 0_i64))
            .execute(&mut *tx)
            .await?;
    }
    note_rests(tx, space).await?;
    Ok(number)
}

/// The newest approval of each task, or of one task.
pub(crate) async fn read(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<BTreeMap<String, Beforehand>> {
    let newest = "b.answers IS NULL AND b.number=(SELECT max(o.number) FROM beforehand o
        WHERE o.space=b.space AND o.task=b.task AND o.answers IS NULL)";
    Ok(select(tx, space, task, newest).await?.into_iter().collect())
}

/// What the newest answer for each phase lets go on, with its task. Not one that went on since.
pub(crate) async fn answered(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<Vec<(String, Beforehand)>> {
    let newest = "b.number IN (SELECT max(o.number) FROM beforehand o
        JOIN beforehand_phases s ON s.number=o.number
        WHERE o.space=?1 AND o.answers IS NOT NULL GROUP BY s.phase
        HAVING s.follows=(SELECT max(w.generation) FROM workers w
            WHERE w.space=s.space AND w.phase=s.phase))";
    select(tx, space, task, newest).await
}

/// The owner went on without the rest of the change that the step `p` builds, after the yes `b`.
const LEFT_OUT_SINCE: &str =
    "EXISTS (SELECT 1 FROM left_out o JOIN results r ON r.space=o.space AND r.id=o.result
    JOIN phases q ON q.space=r.space AND q.id=r.phase
    WHERE o.space=b.space AND o.task=b.task AND o.at>b.at AND q.line IS p.line)";

/// `which` is SQL of the store's own about `b`.
async fn select(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    which: &str,
) -> Result<Vec<(String, Beforehand)>> {
    let sql = format!(
        "SELECT b.number, b.exact_models, b.task, b.account, a.name, a.kind, b.by, b.at, b.ended, b.because, b.signed_in, b.lost_phase,
        b.answers IS NOT NULL AS answers, b.without, b.asked_model, b.asked_effort, b.tries, b.checks_accept,
        b.request_checks, b.request_stop,
        (SELECT count(n) FROM went_on g WHERE g.number=b.number) AS used,
        (SELECT p.name FROM beforehand_phases s JOIN phases p ON p.space=s.space AND p.id=s.phase
            JOIN workers w ON w.space=p.space AND w.phase=p.id
            WHERE s.number=b.number AND w.state='active' AND w.generation>s.follows LIMIT 1)
            AS working,
        b.answers IS NOT NULL AND EXISTS (SELECT 1 FROM beforehand_phases s
            JOIN phases p ON p.space=s.space AND p.id=s.phase
            WHERE s.number=b.number AND p.redo_after>=s.follows) AS reopened,
        a.budget NOT IN ('not_set', 'spent') AS may_spend,
        -- A design that an agent wrote is no other brief, or it would end the yes that it came from.
        -- Once the owner approved one, the yes to the brief is used up.
        iif(b.designs=1, b.publication<>(SELECT max(y.number) FROM brief_yes y
                WHERE y.space=b.space AND y.task=b.task)
            OR EXISTS (SELECT 1 FROM publications n WHERE n.space=b.space AND n.task=b.task)
            OR EXISTS (SELECT 1 FROM revisions r WHERE r.space=b.space AND r.task=b.task
                AND r.number>b.revision AND NOT EXISTS (SELECT 1 FROM design_versions v
                    WHERE v.space=r.space AND v.task=r.task AND v.revision=r.number)),
            b.publication<>(SELECT max(n.number) FROM publications n
                WHERE n.space=b.space AND n.task=b.task)
            OR b.revision<>(SELECT max(r.number) FROM revisions r
                WHERE r.space=b.space AND r.task=b.task)) AS design,
        b.plan<>p.version AS waits,
        EXISTS (SELECT 1 FROM drops d WHERE d.space=b.space AND d.task=b.task AND d.at>b.at)
            AS dropped,
        -- Going on without the rest of one change ends nothing for the others, see below.
        EXISTS (SELECT 1 FROM left_out o WHERE o.space=b.space AND o.task=b.task AND o.at>b.at)
            AND NOT EXISTS (SELECT 1 FROM beforehand_phases s
                JOIN phases p ON p.space=s.space AND p.id=s.phase
                WHERE s.number=b.number AND NOT {LEFT_OUT_SINCE}) AS left_out
        FROM beforehand b JOIN accounts a ON a.space=b.space AND a.id=b.account
        JOIN plans p ON p.space=b.space AND p.task=b.task
        WHERE b.space=?1 AND (?2 IS NULL OR b.task=?2) AND {which} ORDER BY b.number"
    );
    let rows = sqlx::query(&sql).bind(space).bind(task);
    let rows = rows.fetch_all(&mut *tx).await?;
    let mut all = Vec::new();
    for row in &rows {
        let number: i64 = row.try_get("number")?;
        let tries: i64 = row.try_get("tries")?;
        // Only a yes with tries asks further, because this is read for every task again and again.
        let phases = format!(
            "SELECT p.id, coalesce(p.place,p.position) AS place, p.line, p.name, CASE WHEN p.parallel THEN p.part_of END AS review_group, s.unidentified, s.agent, s.person, s.model, s.effort, s.keep_model IS NOT NULL AS same_model, a.name AS agent_name, a.kind, a.budget NOT IN ('not_set','spent') AS may_spend, s.follows, p.read_only=0
                AND NOT EXISTS (SELECT 1 FROM phases l WHERE l.space=p.space AND l.task=p.task
                    AND l.line IS p.line AND l.position>p.position AND l.read_only=0
                    AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space=l.space AND x.phase=l.id))
                AS is_change,
            iif(?2=0, 0, (SELECT coalesce(sum(v.review_rounds),0) FROM beforehand_phases v
                JOIN phases q ON q.space=v.space AND q.id=v.phase WHERE v.number=s.number AND q.line IS p.line)
                +(SELECT count(g.n) FROM went_on g JOIN phases q ON q.space=g.space
                AND q.id=g.phase WHERE g.number=s.number AND q.line IS p.line)) AS used,
            EXISTS (SELECT 1 FROM workers w
                WHERE w.space=p.space AND w.phase=p.id AND w.generation>s.follows) AS begun,
            (SELECT c.seq FROM repair_rechecks c JOIN review_questions q ON q.space=c.space AND q.seq=c.seq
                JOIN review_batches batch ON batch.space=q.space AND batch.id=q.batch JOIN review_rights a ON a.number=batch.allowed_by
                WHERE c.space=p.space AND c.phase=p.id AND c.follows=s.follows AND a.starts_with=s.number ORDER BY c.seq DESC LIMIT 1) AS recheck,
            ?2=0 OR coalesce((SELECT f.accepted OR f.left_out FROM phase_facts f
                WHERE f.space=p.space AND f.phase=p.id), 1) AS over
            FROM beforehand_phases s JOIN phases p ON p.space=s.space AND p.id=s.phase
            JOIN beforehand b USING(number)
            LEFT JOIN accounts a ON a.space=s.space AND a.id=s.agent WHERE s.retired=0 AND s.number=?1 AND s.request_stop IS NULL AND (?3 OR NOT {LEFT_OUT_SINCE}) ORDER BY p.position"
        );
        let phases = sqlx::query(&phases)
            .bind(number)
            .bind(tries)
            .bind(row.try_get::<bool, _>("left_out")?)
            .fetch_all(&mut *tx)
            .await?;
        let end: Option<&str> = row.try_get("ended")?;
        let because: Option<&str> = row.try_get("because")?;
        let since = Since {
            taken_back: end == Some("taken_back") && because.is_none(),
            budget: because == Some("budget"),
            starts_from: because == Some("starts_from"),
            account: end == Some("account"),
            signed_in: end == Some("signed_in"),
            dropped: row.try_get("dropped")?,
            left_out: row.try_get("left_out")?,
            design: row.try_get("design")?,
            waits: row.try_get("waits")?,
            reopened: row.try_get("reopened")?,
        };
        let mut agents = BTreeMap::new();
        let mut begun = Vec::new();
        let mut pending = Vec::new();
        let mut lost: Option<String> = row.try_get("lost_phase")?;
        let mut uncertain = false;
        let used: i64 = row.try_get("used")?;
        for step in phases {
            use crate::review_requests::{Permission, Scope, standing};
            // A completed Review is part of the history the next repair needs.
            // Only an outstanding start spends the earlier request's permission.
            let started: bool = step.try_get("begun")?;
            if !started
                && let Some(seq) = step.try_get::<Option<i64>, _>("recheck")?
                && standing(tx, space, Scope::Request(seq)).await? != Permission::Live
            {
                continue;
            }
            let paused: i64 = step.try_get("unidentified")?;
            let phase = Named {
                id: step.try_get("id")?,
                place: step.try_get("place")?,
                line: step.try_get("line")?,
                name: step.try_get("name")?,
                is_change: step.try_get("is_change")?,
                used: step.try_get("used")?,
                follows: step.try_get("follows")?,
                over: step.try_get("over")?,
                unidentified: paused != 0,
                parallel: step.try_get("review_group")?,
            };
            if let Some(account) = step.try_get("agent")? {
                agents.insert(
                    phase.id.clone(),
                    ApprovedAgent {
                        same_model: step.try_get("same_model")?,
                        account,
                        name: step.try_get("agent_name")?,
                        kind: kind_named(step.try_get("kind")?),
                        asks: Asks {
                            model: step.try_get("model")?,
                            effort: step.try_get("effort")?,
                        },
                        signed_in: step.try_get("person")?,
                        may_spend: step.try_get("may_spend")?,
                    },
                );
            }
            let needs_model = agents
                .get(&phase.id)
                .is_some_and(|a| a.same_model && a.asks.model.is_none());
            if lost.is_none()
                && (paused != 0 || needs_model)
                && (!started || (!phase.over && phase.used < tries))
            {
                lost = Some(phase.id.clone());
                uncertain = paused == 2;
            }
            if started {
                begun.push(phase);
            } else {
                pending.push(phase);
            }
        }
        let one = Beforehand {
            number,
            exact_models: row.try_get("exact_models")?,
            default: ApprovedAgent {
                same_model: false,
                account: row.try_get("account")?,
                name: row.try_get("name")?,
                kind: kind_named(row.try_get("kind")?),
                asks: Asks::from(row)?,
                signed_in: row.try_get("signed_in")?,
                may_spend: row.try_get("may_spend")?,
            },
            agents,
            lost,
            uncertain,
            by: row.try_get("by")?,
            at: row.try_get("at")?,
            ended: ended(since),
            working: row.try_get("working")?,
            answers: row.try_get("answers")?,
            without: row.try_get("without")?,
            phases: pending,
            begun,
            tries,
            used,
            checks_accept: row.try_get("checks_accept")?,
            request_checks: row.try_get("request_checks")?,
            request_stop: row.try_get("request_stop")?,
        };
        all.push((row.try_get("task")?, one));
    }
    Ok(all)
}

/// Only a definite answer. Some tools can confirm sign-in without identifying the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignIn {
    Uncertain,
    Out,
    In(Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckSignIn {
    Earlier,
    SignedOut(String),
    Another(String),
}

impl CheckSignIn {
    pub(crate) fn read(row: &sqlx::sqlite::SqliteRow) -> Result<Option<Self>> {
        Ok(match row.try_get::<Option<&str>, _>("sign_in_change")? {
            None => None,
            Some("out") => Some(Self::SignedOut(row.try_get("check_account")?)),
            Some("another") => Some(Self::Another(row.try_get("check_account")?)),
            Some(_) => Some(Self::Earlier),
        })
    }
}

// Either name can prove a return, but neither can contradict the permission.
// SQL comparisons with a missing name leave the decision to the other name
// or, if neither is known on both sides, to the count.
macro_rules! sign_in_change {
    ($account:literal, $person:literal, $count:literal, $name:literal) => {
        concat!(
            "(CASE WHEN ",
            $account,
            ".signed_out=1 THEN 'out' ",
            "WHEN ",
            $person,
            "<>",
            $account,
            ".observed_person OR ",
            $name,
            "<>",
            $account,
            ".checked_name THEN 'another' ",
            "WHEN ",
            $person,
            "=",
            $account,
            ".observed_person OR ",
            $name,
            "=",
            $account,
            ".checked_name THEN NULL ",
            "WHEN ",
            $count,
            " IS NULL THEN 'earlier' ",
            "WHEN ",
            $count,
            "<>",
            $account,
            ".sign_outs THEN 'out' END)"
        )
    };
}
pub(crate) use sign_in_change;

macro_rules! confirmed_sign_in {
    ($account:literal, $person:literal, $count:literal, $name:literal) => {
        concat!(
            "(",
            crate::beforehand::sign_in_change!($account, $person, $count, $name),
            " IS NULL)"
        )
    };
}
pub(crate) use confirmed_sign_in;

pub(crate) fn sign_in_notice(needs_check: bool, earlier: bool) -> Option<&'static str> {
    needs_check.then_some(if earlier {
        "Orchard doesn't know who was signed in when you allowed this."
    } else {
        "The sign-in changed."
    })
}

impl Store {
    /// Accounts whose return can release work, also when no page is open.
    pub async fn waiting_for_sign_in(&self, space: &str) -> Result<BTreeSet<String>> {
        let mut tx = self.0.begin().await?;
        let any: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM beforehand_phases s
            JOIN beforehand b ON b.number=s.number WHERE s.space=? AND s.unidentified<>0
            AND s.retired=0 AND b.ended IS NULL)",
        )
        .bind(space)
        .fetch_one(&mut *tx)
        .await?;
        let mut accounts = BTreeSet::new();
        if any {
            let mut all = answered(&mut tx, space, None).await?;
            all.extend(read(&mut tx, space, None).await?);
            for (_, one) in all {
                if one.ended.is_none()
                    && one.has_left()
                    && let Some(lost) = &one.lost
                {
                    accounts.insert(one.on(lost).account.clone());
                }
            }
        }
        let returning: Vec<String> = sqlx::query_scalar(concat!(
            "SELECT DISTINCT r.account FROM runs r JOIN accounts a ON a.space=r.space AND a.id=r.account
            WHERE r.space=? AND (r.signed_in IS NOT NULL OR r.allowed_as IS NOT NULL) AND r.generation=(
                SELECT max(w.generation) FROM workers w WHERE w.space=r.space AND w.phase=r.phase)
            AND NOT ", confirmed_sign_in!("a", "r.signed_in", "r.sign_outs", "r.allowed_as"),
            " AND (EXISTS (SELECT 1 FROM news_waits n WHERE n.space=r.space AND n.phase=r.phase
                AND n.generation=r.generation AND n.by_news=1)
            OR EXISTS (SELECT 1 FROM after_limits l JOIN limit_choices c ON c.number=l.choice
                WHERE l.space=r.space AND l.phase=r.phase AND l.generation=r.generation
                AND l.next IS NULL AND c.ended IS NULL))"
        ))
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        accounts.extend(returning);
        Ok(accounts)
    }

    /// Some tools identify the person separately from their sign-in status.
    /// Silence cannot undo an earlier observation. Only a sign-out clears it.
    pub async fn observed_name(
        &self,
        space: &str,
        account: &str,
        name: Option<&str>,
    ) -> Result<bool> {
        let Some(name) = name else { return Ok(false) };
        let mut tx = self.write().await?;
        let result = sqlx::query(
            "UPDATE accounts SET checked_name=?3 WHERE space=?1 AND id=?2
             AND signed_out IS NOT 1 AND checked_name IS NOT ?3",
        )
        .bind(space)
        .bind(account)
        .bind(name)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(result.rows_affected() > 0)
    }

    /// Only a different identity ends an approval. While signed out, even a later step
    /// waits. A tool without identities cannot prove a return to the same account.
    pub async fn observed_person(&self, space: &str, account: &str, sign_in: SignIn) -> Result<()> {
        let mut tx = self.write().await?;
        match &sign_in {
            SignIn::Uncertain => {}
            SignIn::Out => {
                sqlx::query(
                    "UPDATE accounts SET sign_outs=sign_outs+1, signed_out=1, observed_person=NULL, checked_name=NULL
                    WHERE space=? AND id=? AND signed_out IS NOT 1",
                )
                .bind(space)
                .bind(account)
                .execute(&mut *tx)
                .await?;
                sqlx::query(
                    "UPDATE limit_choices SET ended='person',sign_in_end='signed_out' WHERE space=?1 AND ended IS NULL
                    AND (account=?2 AND person IS NULL AND known_as IS NULL
                        OR onto=?2 AND onto_person IS NULL AND onto_known_as IS NULL)",
                )
                .bind(space)
                .bind(account)
                .execute(&mut *tx)
                .await?;
            }
            SignIn::In(who) => {
                sqlx::query(
                    "UPDATE accounts SET signed_out=0, observed_person=coalesce(?,observed_person) WHERE space=? AND id=?",
                )
                .bind(who)
                .bind(space)
                .bind(account)
                .execute(&mut *tx)
                .await?;
            }
        }
        if let SignIn::In(Some(who)) = &sign_in {
            lost_choice(&mut tx, space, account, Loss::Person(who)).await?;
            sqlx::query(
                "UPDATE beforehand_phases AS s SET unidentified=0
                FROM beforehand b WHERE s.space=? AND s.number=b.number AND b.ended IS NULL
                AND s.unidentified<>0 AND coalesce(s.agent,b.account)=?
                AND iif(s.agent IS NULL,b.signed_in,s.person)=?",
            )
            .bind(space)
            .bind(account)
            .bind(who)
            .execute(&mut *tx)
            .await?;
        } else {
            // A temporary failure can be cleared by a definite answer on a tool
            // without identities. A real sign-out always needs the original payer.
            // An accepted reviewer can be asked back on the same approval for a repair.
            let uncertain = sign_in == SignIn::Uncertain;
            let anonymous = sign_in == SignIn::In(None);
            sqlx::query("UPDATE beforehand_phases AS s SET unidentified=
                CASE WHEN ?3 THEN 2 WHEN ?4 AND iif(s.agent IS NULL,b.signed_in,s.person) IS NULL THEN 0 ELSE 1 END
                FROM beforehand b, phase_facts f
                WHERE s.space=?1 AND s.number=b.number AND b.ended IS NULL
                AND f.space=s.space AND f.phase=s.phase AND s.retired=0
                AND coalesce(s.agent,b.account)=?2 AND s.unidentified<>1
                AND (NOT ?3 OR s.unidentified=0)
                AND NOT f.left_out AND (NOT f.accepted OR EXISTS (
                    SELECT 1 FROM phases p WHERE p.space=s.space AND p.id=s.phase AND p.parallel=1))
                AND (coalesce(f.generation,0)<=s.follows
                    OR b.tries>(SELECT coalesce(sum(v.review_rounds),0) FROM beforehand_phases v
                JOIN phases q ON q.space=v.space AND q.id=v.phase WHERE v.number=b.number AND q.line IS f.line)
                +(SELECT count(*) FROM went_on g JOIN phases q ON q.space=g.space AND q.id=g.phase
                        WHERE g.number=b.number AND q.line IS f.line))")
                .bind(space).bind(account).bind(uncertain).bind(anonymous).execute(&mut *tx).await?;
        }
        tx.commit().await
    }
}

pub(crate) async fn lost_account(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
) -> Result<()> {
    lost_choice(tx, space, account, Loss::Removed).await
}

enum Loss<'a> {
    Removed,
    Budget,
    Person(&'a str),
}

/// A completed step no longer needs the account. It cannot use the old yes again if reopened.
async fn lost_choice(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
    loss: Loss<'_>,
) -> Result<()> {
    let (end, why) = match loss {
        Loss::Budget => ("taken_back", Some("budget")),
        Loss::Removed => ("account", None),
        Loss::Person(_) => ("signed_in", None),
    };
    let person = match loss {
        Loss::Person(who) => Some(who),
        _ => None,
    };
    let affected: Vec<(i64, String, bool)> = sqlx::query_as(
        "SELECT b.number,s.phase,f.accepted OR f.left_out
        FROM beforehand b JOIN beforehand_phases s USING(number)
        JOIN phase_facts f ON f.space=s.space AND f.phase=s.phase
        WHERE b.space=?1 AND b.ended IS NULL AND s.retired=0 AND coalesce(s.agent,b.account)=?2
        AND (?3 OR iif(s.agent IS NULL,b.signed_in,s.person) IS NOT ?4)
        AND (coalesce(f.generation,0)<=s.follows
            OR b.tries>(SELECT coalesce(sum(v.review_rounds),0) FROM beforehand_phases v
                JOIN phases q ON q.space=v.space AND q.id=v.phase WHERE v.number=b.number AND q.line IS f.line)
                +(SELECT count(*) FROM went_on g JOIN phases q ON q.space=g.space AND q.id=g.phase
                WHERE g.number=b.number AND q.line IS f.line))
        ORDER BY f.position",
    )
    .bind(space)
    .bind(account)
    .bind(person.is_none())
    .bind(person)
    .fetch_all(&mut *tx)
    .await?;
    for (number, phase, finished) in affected {
        if finished {
            sqlx::query("UPDATE beforehand_phases SET retired=1 WHERE number=? AND phase=?")
                .bind(number)
                .bind(phase)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query("UPDATE beforehand SET ended=?,because=?,lost_phase=? WHERE number=? AND ended IS NULL")
                .bind(end).bind(why).bind(phase).bind(number).execute(&mut *tx).await?;
        }
    }
    Ok(())
}

/// An answer covers only its own step. A peer can start on a different account while that step waits.
/// A start on another account ends the approval for the plan as a whole, unless this
/// is the backup that the owner chose for the limit of that one. The next phase starts as approved then.
/// An agent that goes on after an interrupt is where it was before, so that changes nothing here either.
pub(crate) async fn started_on(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    account: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE beforehand SET ended='account', lost_phase=?2 WHERE space=?1 AND ended IS NULL
        AND (answers IS NULL OR EXISTS (SELECT 1 FROM beforehand_phases s
            WHERE s.number=beforehand.number AND s.phase=?2))
        AND coalesce((SELECT agent FROM beforehand_phases s WHERE s.number=beforehand.number AND s.phase=?2),account)<>?3
        AND task=(SELECT task FROM phases WHERE space=?1 AND id=?2)
        AND NOT EXISTS (SELECT 1 FROM after_limits a WHERE a.space=?1 AND a.phase=?2
            AND a.next=(SELECT max(generation) FROM workers WHERE space=?1 AND phase=?2))
        AND NOT EXISTS (SELECT 1 FROM interrupts i WHERE i.space=?1 AND i.phase=?2
            AND i.started=(SELECT max(generation) FROM workers WHERE space=?1 AND phase=?2))",
    )
    .bind(space)
    .bind(phase)
    .bind(account)
    .execute(tx)
    .await?;
    Ok(())
}

/// A run of this worker's phase works for `signed_in`. What was approved for somebody else on its
/// account does not hold any more, also once that person is back.
pub(crate) async fn started_for(
    tx: &mut SqliteConnection,
    worker: &Worker,
    signed_in: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE beforehand SET ended='signed_in', lost_phase=?2 WHERE space=?1 AND ended IS NULL
        AND task=(SELECT task FROM phases WHERE space=?1 AND id=?2)
        AND EXISTS (SELECT 1 FROM beforehand_phases s JOIN runs r ON r.space=s.space
            AND r.phase=?2 AND r.generation=?4
            WHERE s.number=beforehand.number AND coalesce(s.agent,beforehand.account)=r.account
            AND iif(s.agent IS NULL,beforehand.signed_in,s.person) IS NOT ?3
            AND (s.phase=?2 OR NOT EXISTS (SELECT 1 FROM phase_facts f
                WHERE f.space=s.space AND f.phase=s.phase AND f.accepted)))",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(signed_in)
    .bind(worker.generation)
    .execute(tx)
    .await?;
    Ok(())
}
