//! The owner pauses a project, and then only their own taps start anything in it. See decision 003.

use orchard_core::{
    artifact::{Decision, Who},
    merging::{
        Merging,
        confirmed::{Next, Step, Waiting},
    },
    resume::{Forecast, InProject},
};
use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{Pace, lead::Skip, needs_person::Action};
use serde::Serialize;
use sqlx::{Result, SqliteConnection};

use crate::{
    Store, ToStart, Worker,
    beforehand::{note_rests, ready},
    board::tick,
    commands::{Refusal, Tap, Tapped, Touches},
    leads::{Which, hand_up, hand_up_held},
    needs_person::{About, held_since},
    runs::{AtWork, Of, at_work, cut_off, end_unbegun, end_waiting, workers},
    tasks::project_of,
    values::json,
};

/// What this project's pause alone keeps from going ahead without another tap.
#[derive(Default)]
pub struct AfterPause {
    pub stopped_repairs: BTreeSet<(String, &'static str)>,
    pub starts: BTreeMap<String, (String, StartAfterPause)>,
    pub retries: Vec<crate::SendingView>,
    pub checking: Vec<crate::SendingView>,
    pub flags: Vec<crate::FlagAfterPause>,
    pub unchecked_flags: Vec<crate::ChangedFlag>,
    pub changed_flags: Vec<crate::ChangedFlag>,
    pub openings: Vec<crate::ToCreate>,
    pub rules: Vec<(String, crate::RuleHere, Decision)>,
    pub unchecked: Vec<UncheckedRule>,
    pub confirmed: Vec<(String, String, Step, Forecast)>,
}

#[derive(Clone, Copy)]
pub enum StartAfterPause {
    Approved,
    News,
    Limit,
}

pub struct UncheckedRule {
    pub return_to: Option<String>,
    pub artifact: String,
    pub title: String,
    pub task: String,
    pub action: String,
}

impl AfterPause {
    /// The dispatch queues only contain work ready right now. An approval
    /// can outlast a missing model, a limit, a check or a wait for news.
    async fn starts_for(
        &mut self,
        tx: &mut SqliteConnection,
        space: &str,
        project: &str,
    ) -> Result<()> {
        use orchard_core::{
            Disposition, Trigger,
            beforehand::{Decision, Moment},
        };
        let tasks: BTreeSet<String> =
            sqlx::query_scalar("SELECT task FROM held_tasks WHERE space=? AND project=?")
                .bind(space)
                .bind(project)
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .collect();
        let mut grants = crate::beforehand::answered(tx, space, None).await?;
        grants.extend(crate::beforehand::read(tx, space, None).await?);
        for (task, grant) in grants {
            if !tasks.contains(&task) || grant.ended.is_some() {
                continue;
            }
            match grant.decision(if grant.answers {
                Moment::Answer
            } else {
                Moment::Start
            }) {
                Decision::AskAgain => continue,
                Decision::Start | Decision::Wait | Decision::Refuse(_) => {}
            }
            for (phase, _, _) in grant.upcoming() {
                let tapped = grant.answers.then_some(grant.at);
                if held_since(tx, space, Action::Start, About::Phase(&phase.id), tapped)
                    .await?
                    .is_none()
                {
                    self.starts
                        .insert(phase.id.clone(), (task.clone(), StartAfterPause::Approved));
                }
            }
        }

        let news: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT p.task,w.phase,r.account FROM news_waits w
             JOIN phases p ON p.space=w.space AND p.id=w.phase
             JOIN runs r ON r.space=w.space AND r.phase=w.phase AND r.generation=w.generation
             JOIN held_tasks h ON h.space=w.space AND h.task=p.task
             WHERE w.space=? AND h.project=? AND (w.ended IS NULL OR w.by_news=1)
             AND NOT EXISTS (SELECT 1 FROM workers n WHERE n.space=w.space AND n.phase=w.phase AND n.generation>w.generation)")
             .bind(space).bind(project).fetch_all(&mut *tx).await?;
        let limits = crate::limits::waiting_after_pause(tx, space, &tasks).await?;
        for (rows, trigger, cause) in [
            (news, Trigger::Awaited, StartAfterPause::News),
            (limits, Trigger::AfterLimit, StartAfterPause::Limit),
        ] {
            for (task, phase, account) in rows {
                if held_since(tx, space, Action::Start, About::Phase(&phase), None)
                    .await?
                    .is_some()
                {
                    continue;
                }
                let policy = crate::projects::stored_policy(tx, space, &account).await?;
                match policy.map(|one| one.evaluate(trigger, Pace::Runs)) {
                    Some(Disposition::Inbox) => continue,
                    Some(Disposition::EligibleForDispatch | Disposition::Block) | None => {
                        self.starts.insert(phase, (task, cause));
                    }
                }
            }
        }
        Ok(())
    }

    fn rules_for(
        &mut self,
        there: &crate::ArtifactView,
        tasks: &BTreeSet<String>,
        kind: Option<&crate::OfKind>,
        rules: crate::ApprovalRules,
        scheduled: bool,
    ) {
        use crate::RuleOutcome::{Impossible, OnCard, OwnerOnly};
        let mut stored = BTreeSet::new();
        let mut checked = BTreeSet::new();
        let mut unchecked = BTreeSet::new();
        for row in &rules.stored {
            if !tasks.contains(&row.task) {
                continue;
            }
            let key = (row.task.as_str(), row.action.as_str());
            stored.insert(key);
            match rules.resolve(row, there) {
                OwnerOnly | Impossible => {}
                OnCard(Some(_)) => {
                    checked.insert(key);
                }
                OnCard(None) => {
                    unchecked.insert(key);
                }
            }
        }
        for &(task, action) in &unchecked {
            self.unchecked.push(UncheckedRule {
                return_to: there.place.before.clone(),
                artifact: there.id.clone(),
                title: there.title.clone(),
                task: task.into(),
                action: action.into(),
            });
        }
        let Some(kind) = kind else { return };
        for one in rules.effective {
            let key = (one.task.as_str(), one.rule.action.as_str());
            if !tasks.contains(&one.task)
                || one.rule.choice.who != Who::ByItself
                || (stored.contains(&key) && !checked.contains(&key))
                || unchecked.contains(&key)
            {
                continue;
            }
            let decision = one.automatic_decision(kind);
            if decision.armed() {
                if scheduled {
                    // HasSchedule blocks the rule only until the schedule ends.
                    self.unchecked.push(UncheckedRule {
                        return_to: None,
                        artifact: there.id.clone(),
                        title: there.title.clone(),
                        task: one.task,
                        action: one.rule.action,
                    });
                } else {
                    self.rules.push((there.id.clone(), one, decision));
                }
            }
        }
    }
}

/// A source hold can disappear at the next reading. The owner's hold
/// applies to every card for the change and needs a tap to release.
async fn in_project(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    merging: Merging,
) -> Result<InProject> {
    let held = merging == Merging::Held && crate::holds::hold_on(tx, space, id).await?.is_some();
    let opposed = if merging == Merging::Opposed {
        let version: String =
            sqlx::query_scalar("SELECT version FROM artifacts WHERE space=? AND id=?")
                .bind(space)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        crate::holds::in_orchard(tx, (space, id), &version, None)
            .await?
            .0
            .opposed
    } else {
        false
    };
    Ok(InProject { held, opposed })
}

/// Where an action can run, including the draft and ready forms of a pull request.
pub struct PauseArtifact {
    pub id: String,
    pub kind: crate::OfKind,
    pub places: Vec<crate::OfKind>,
    pub flags: Vec<crate::PauseFlag>,
}

/// What the owner reads of a run that a pause ended.
pub const ENDED_BY_PAUSE: &str = "Stopped because you paused its project.";

/// How a project stands with its pauses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PauseView {
    /// The newest pause, also if it ended, or 0. It only goes up.
    pub number: i64,
    /// That pause, if it has not ended.
    pub now: Option<Paused>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paused {
    /// In Unix milliseconds.
    pub at: i64,
    pub by: String,
    /// The tasks that go on meanwhile, because the owner chose or started them.
    pub goes_on: Vec<String>,
}

impl PauseView {
    /// The pause that counts now, or 0.
    pub fn open(&self) -> i64 {
        self.now.as_ref().map_or(0, |_| self.number)
    }
}

/// What was on screen about the pause when the owner tapped, for a tap that lets something go on or
/// starts it. While the project is paused both have to be those of now, and otherwise only the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PauseShown {
    /// The pause that counted, or 0. See [`PauseView::open`].
    pub number: i64,
    /// That of the task, see [`crate::PlanView::pace`]. A project's Lead has none.
    pub pace: i64,
}

/// What becomes of the workers that run, with the tap that pauses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running<'a> {
    MayFinish,
    /// The same, but these did not begin, each phase with its generation. What did not begin is no
    /// worker that finishes, so the pause ends it.
    MayFinishBut {
        /// Those the Host still sees waiting, across projects.
        waits: &'a [(String, i64)],
        /// Those the page promised would end.
        shown: &'a [(String, i64)],
    },
    /// The ones on screen, each phase with its generation. Nobody stops one that they did not see.
    Stop(&'a [(String, i64)]),
}

/// What something starts for, so that the pause of its project counts.
#[derive(Clone, Copy, Debug)]
pub(crate) enum For<'a> {
    /// Work on the phase of a task, or its question.
    Phase(&'a str),
    /// The project's own Lead, for no task in particular.
    Lead(&'a str),
    /// A thread. It belongs to no project, so no pause counts for it.
    Thread,
    /// Nothing starts with this answer. It is about what the owner saves for later, or what a
    /// Lead that runs already may keep.
    Nothing,
}

impl Store {
    /// Pause a project. Nothing in it starts by itself from here on, also in the next Host. `newest`
    /// is [`PauseView::number`] as it was on screen. The Host must stop the workers this gives.
    pub async fn pause(
        &self,
        tap: Tap<'_>,
        project: &str,
        newest: i64,
        running: Running<'_>,
    ) -> Result<Tapped<Vec<Worker>>> {
        let space = tap.space;
        let shown: Option<BTreeSet<_>> = match running {
            Running::MayFinish | Running::MayFinishBut { .. } => None,
            Running::Stop(shown) => Some(shown.iter().map(|(id, g)| (&**id, *g)).collect()),
        };
        let mut what = json(&("pause", project, newest, &shown));
        if let Running::MayFinishBut { shown, .. } = running {
            with_waits(&mut what, shown);
        }
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(project))
            .await?
        {
            return Ok(earlier.into());
        }
        let known: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM projects WHERE space=? AND id=?)")
                .bind(space)
                .bind(project)
                .fetch_one(&mut *tx)
                .await?;
        if !known {
            return Ok(Refusal::Missing.into());
        }
        let before = read(&mut tx, space, project).await?;
        if before.now.is_some() || before.number != newest {
            return Ok(Refusal::Outdated.into());
        }
        let at = tick(&mut tx).await?;
        sqlx::query("INSERT INTO pauses(space,project,at,by) VALUES (?,?,?,?)")
            .bind(space)
            .bind(project)
            .bind(at)
            .bind(tap.owner)
            .execute(&mut *tx)
            .await?;
        let mut stopped = Vec::new();
        if let Some(shown) = shown {
            stopped = cut_off(&mut tx, space, Of::Project(project)).await?;
            let seen = |one: &Worker| shown.contains(&(&*one.phase, one.generation));
            if !stopped.iter().all(seen) {
                return Ok(Refusal::Outdated.into());
            }
            hand_up(&mut tx, space, project, Which::All, Skip::Paused).await?;
        }
        if let Running::MayFinishBut { waits, shown } = running {
            let ended = end_waiting(&mut tx, space, Of::Project(project), waits, shown).await?;
            let Some(ended) = ended else {
                return Ok(Refusal::Outdated.into());
            };
            stopped = ended;
        }
        mark_pause(&mut tx, space, project, None).await?;
        hand_up_held(&mut tx, space, project).await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(stopped))
    }

    /// Every worker that runs in this project now, its Lead last, also one whose agent the Host still
    /// prepares. The page shows them before the tap that pauses, and [`Running::Stop`] takes them.
    pub async fn running_in(&self, space: &str, project: &str) -> Result<Vec<AtWork>> {
        at_work(&self.0, space, Of::Project(project)).await
    }

    /// What starts as soon as the project goes on, because the owner approved it beforehand and it
    /// got ready meanwhile. The page shows it before the tap.
    pub async fn starts_when_it_goes_on(&self, space: &str, project: &str) -> Result<Vec<ToStart>> {
        only_paused(&mut *self.0.begin().await?, space, project).await
    }

    /// Ask the same questions as the workers, with just this pause lifted. Roll back the
    /// preview, including any change notices, before showing the answer.
    pub async fn after_pause(
        &self,
        space: &str,
        project: &str,
        pause: i64,
        artifacts: &[PauseArtifact],
        now: i64,
    ) -> Result<AfterPause> {
        let mut tx = self.write().await?;
        let unfinished: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT s.task, s.id, s.tries FROM sendings s
             JOIN tasks t ON t.space=s.space AND t.id=s.task
             JOIN lines l ON l.space=s.space AND l.id=s.line
             WHERE s.space=? AND t.project=? AND s.state IN ('half','sending') AND s.let_be=0
               AND l.out_by IS NULL ORDER BY s.rowid",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&mut *tx)
        .await?;
        let mut all = AfterPause::default();
        all.starts_for(&mut tx, space, project).await?;
        all.stopped_repairs(&mut tx, space, project).await?;
        let ended = sqlx::query(
            "UPDATE pauses SET ended_at=at, ended_by='preview'
             WHERE space=? AND project=? AND number=? AND ended_at IS NULL",
        )
        .bind(space)
        .bind(project)
        .bind(pause)
        .execute(&mut *tx)
        .await?;
        if ended.rows_affected() != 1 {
            return Ok(AfterPause::default());
        }
        for (task, id, tries) in unfinished {
            use crate::sendings::Retry;
            match Self::retry(&mut tx, space, &task, (&id, tries)).await? {
                Retry::Ready(one) => all.retries.push(*one),
                Retry::Checking(one) => all.checking.push(*one),
                Retry::Ended | Retry::Owner => {}
            }
        }
        all.openings = crate::wishes::due(&mut tx, space, None, None).await?;
        all.openings.retain(|one| one.project == project);
        let tasks: BTreeSet<String> =
            sqlx::query_scalar("SELECT id FROM tasks WHERE space=? AND project=?")
                .bind(space)
                .bind(project)
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .collect();
        crate::rollouts::after_pause(&mut tx, space, project, artifacts, &mut all).await?;
        for there in crate::artifacts::views(&mut tx, space, None).await? {
            if !there.links.iter().any(|link| tasks.contains(&link.task)) {
                continue;
            }
            let id = &there.id;
            let known = artifacts.iter().find(|one| one.id == *id);
            let scheduled = crate::rollouts::is_moved(&mut tx, space, id).await?;
            let rules =
                crate::ApprovalRules::read(&mut tx, space, &there, known.map(|one| &one.kind), now)
                    .await?;
            all.rules_for(&there, &tasks, known.map(|one| &one.kind), rules, scheduled);
            if crate::place_rest(&there.place).is_none()
                && let Some(yes) = crate::confirmed_actions::latest(&mut tx, space, id).await?
                && yes.ended.is_none()
                && tasks.contains(&yes.task)
            {
                let next = if let Some(PauseArtifact { kind, places, .. }) = known {
                    let at = crate::ReviewAt {
                        task: &yes.task,
                        artifact: id,
                        sending: &yes.sending,
                        result: &yes.result,
                        target: &yes.target,
                        kind,
                        places,
                    };
                    yes.next(&mut tx, space, &at, yes.progress).await?
                } else {
                    yes.expected().next(yes.progress, None)
                };
                // Missing evidence can return. A known different head has no confirmation.
                if next == Next::Wait(Waiting::Evidence)
                    && there.version != yes.target.head
                    && there.why.is_none()
                    && there.read_at.is_some()
                {
                    continue;
                }
                let facts = if let Next::Wait(Waiting::Merge(why)) = next {
                    in_project(&mut tx, space, id, why).await?
                } else {
                    InProject::default()
                };
                if let Some((step, when)) = facts.confirmed(next) {
                    all.confirmed.push((id.clone(), yes.task, step, when));
                }
            }
        }
        tx.rollback().await?;
        Ok(all)
    }

    /// End the pause with this number. `starts` is what [`Store::starts_when_it_goes_on`] gave, each
    /// phase with its [`ToStart::approval`]. If anything else would start by now, nothing changes,
    /// and the owner looks again. This starts nothing itself. The Host starts each of these with
    /// [`Store::start_approved`], which looks at everything as it always does.
    pub async fn go_on(
        &self,
        tap: Tap<'_>,
        project: &str,
        pause: i64,
        starts: &[(String, i64)],
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let shown: BTreeSet<_> = starts.iter().map(|(id, n)| (&**id, *n)).collect();
        let what = json(&("go on", project, pause, &shown));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(project))
            .await?
        {
            return Ok(earlier.into());
        }
        let now = only_paused(&mut tx, space, project).await?;
        let now: BTreeSet<_> = now.iter().map(|one| (&*one.phase, one.approval)).collect();
        if now != shown {
            return Ok(Refusal::Outdated.into());
        }
        let at = tick(&mut tx).await?;
        let ended = sqlx::query(
            "UPDATE pauses SET ended_at=?, ended_by=?
            WHERE space=? AND project=? AND number=? AND ended_at IS NULL",
        )
        .bind(at)
        .bind(tap.owner)
        .bind(space)
        .bind(project)
        .bind(pause)
        .execute(&mut *tx)
        .await?;
        if ended.rows_affected() == 0 {
            return Ok(Refusal::Outdated.into());
        }
        crate::flag_ends::changed(&mut tx, space, None, Some(project)).await?;
        note_rests(&mut tx, space).await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// One task goes on while the rest of its project stays paused. For it everything is as if
    /// nobody had paused, until the owner holds it again or pauses the next time.
    pub async fn choose_task(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: PauseShown,
    ) -> Result<Tapped<()>> {
        let what = json(&("choose", task, shown));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, tap.space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        if shown.number == 0 || !goes_on(&mut tx, tap.space, &project, task, shown).await? {
            return Ok(Refusal::Outdated.into());
        }
        note_rests(&mut tx, tap.space).await?;
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The pause counts for this task again. Whatever runs in it goes on, and the owner stops it
    /// there. `waits` did not begin, see [`Running::MayFinishBut`]. The Host must stop what this gives.
    pub async fn hold_task(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: PauseShown,
        waits: &[(String, i64)],
        on_screen: &[(String, i64)],
    ) -> Result<Tapped<Vec<Worker>>> {
        let space = tap.space;
        let mut what = json(&("hold", task, shown));
        with_waits(&mut what, on_screen);
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Around(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let open = read(&mut tx, space, &project).await?.open();
        let (pace, held) = stands(&mut tx, space, task).await?;
        if open == 0 || held || shown != (PauseShown { number: open, pace }) {
            return Ok(Refusal::Outdated.into());
        }
        say(&mut tx, space, task, open, false).await?;
        let ended = end_waiting(&mut tx, space, Of::Task(task), waits, on_screen).await?;
        let Some(ended) = ended else {
            return Ok(Refusal::Outdated.into());
        };
        mark_pause(&mut tx, space, &project, Some(task)).await?;
        hand_up_held(&mut tx, space, &project).await?;
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(ended))
    }
}

/// What only the pause of this project holds.
async fn only_paused(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<Vec<ToStart>> {
    let mut all = ready(tx, space, Some(project), None).await?;
    all.retain(|one| one.needs.is_none());
    Ok(all)
}

/// The only place that says whether something may start with a pause, or where the owner keeps every
/// start for a person. Read in the transaction that acts on it, so that no tap of the owner lands in
/// between. `tapped` is when they tapped for exactly this start, if they did.
pub(crate) async fn pace(
    tx: &mut SqliteConnection,
    space: &str,
    start: For<'_>,
    tapped: Option<i64>,
) -> Result<Pace> {
    let (held, id, about) = match start {
        For::Thread | For::Nothing => return Ok(Pace::Runs),
        For::Phase(id) => (
            "SELECT EXISTS (SELECT 1 FROM held_tasks h JOIN phase_owners p USING(space,task)
                WHERE p.space=? AND p.phase=?)",
            id,
            About::Phase(id),
        ),
        For::Lead(id) => (
            "SELECT EXISTS (SELECT 1 FROM pauses
                WHERE space=? AND project=? AND ended_at IS NULL)",
            id,
            About::Project(id),
        ),
    };
    let held = sqlx::query_scalar(held).bind(space).bind(id);
    if held.fetch_one(&mut *tx).await? {
        return Ok(Pace::Paused);
    }
    let needs = held_since(tx, space, Action::Start, about, tapped).await?;
    Ok(match needs {
        Some(_) => Pace::NeedsPerson,
        None => Pace::Runs,
    })
}

/// Preserve receipts from before a page could name waiters. A retry compares only what the
/// owner sent, even when the first request has already ended those waits.
fn with_waits(what: &mut String, shown: &[(String, i64)]) {
    if !shown.is_empty() {
        *what = json(&(&*what, shown.iter().collect::<BTreeSet<_>>()));
    }
}

/// A disk wait can become known only after Resume. Transaction order also distinguishes a Lead
/// started by the owner in this pause from one started in the same millisecond just before it.
pub(super) async fn mark_pause(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    task: Option<&str>,
) -> Result<()> {
    sqlx::query(concat!(
        "UPDATE workers SET paused_since_start=1
        WHERE space=?1 AND state='active' AND paused_since_start=0 AND phase IN (
            SELECT w.phase FROM ",
        workers!(),
        " WHERE w.space=?1 AND coalesce(p.project,t.project)=?2 AND (?3 IS NULL OR t.id=?3))"
    ))
    .bind(space)
    .bind(project)
    .bind(task)
    .execute(tx)
    .await?;
    Ok(())
}

/// Ends this worker, of which nothing began yet, if a pause came after the tap that started it. The pause
/// itself ends only those of which the Host knew by then that they wait. True if it did. Its end is
/// recorded at once, so that nobody ever reads that it stopped without reading why, also after a crash.
pub(crate) async fn end_if_paused_since(
    tx: &mut SqliteConnection,
    worker: &Worker,
) -> Result<bool> {
    let project: Option<String> = sqlx::query_scalar(concat!(
        "SELECT coalesce(p.project,t.project) FROM ",
        workers!(),
        " JOIN runs r USING(space,phase,generation)
            JOIN ran_on o USING(space,phase,generation)
        WHERE w.space=? AND w.phase=? AND w.generation=? AND w.state='active'
            AND r.ending IS NULL AND o.let_go=0 AND w.paused_since_start=1"
    ))
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(project) = project else {
        return Ok(false);
    };
    cut_off(tx, &worker.space, Of::Phase(&worker.phase)).await?;
    // The pause left what the owner gave this Lead, because it was at work.
    hand_up_held(tx, &worker.space, &project).await?;
    end_unbegun(tx, worker, ENDED_BY_PAUSE).await?;
    Ok(true)
}

/// The projects that are paused now, the oldest pause first.
pub(crate) async fn paused(tx: &mut SqliteConnection, space: &str) -> Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT project FROM pauses WHERE space=? AND ended_at IS NULL ORDER BY number",
    )
    .bind(space)
    .fetch_all(tx)
    .await
}

pub(crate) async fn read(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<PauseView> {
    let newest: Option<(i64, i64, String, bool)> = sqlx::query_as(
        "SELECT number, at, by, ended_at IS NOT NULL FROM pauses
        WHERE space=? AND project=? ORDER BY number DESC LIMIT 1",
    )
    .bind(space)
    .bind(project)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((number, at, by, ended)) = newest else {
        return Ok(PauseView::default());
    };
    if ended {
        return Ok(PauseView { number, now: None });
    }
    let goes_on = sqlx::query_scalar(
        "SELECT task FROM pause_words w WHERE pause=? AND goes_on=1 AND NOT EXISTS (
            SELECT 1 FROM pause_words n WHERE n.space=w.space AND n.task=w.task
            AND n.pause=w.pause AND n.number>w.number) ORDER BY task",
    )
    .bind(number)
    .fetch_all(tx)
    .await?;
    let now = Some(Paused { at, by, goes_on });
    Ok(PauseView { number, now })
}

/// Whether the pause that counts for this project now is the one with this number, or 0 for none.
pub(crate) async fn is_same(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    shown: i64,
) -> Result<bool> {
    Ok(read(tx, space, project).await?.open() == shown)
}

/// The number of a task, see [`crate::PlanView::pace`], and whether a pause holds it.
async fn stands(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<(i64, bool)> {
    sqlx::query_as(
        "SELECT pace, EXISTS (SELECT 1 FROM held_tasks h WHERE h.space=t.space AND h.task=t.task)
        FROM task_paces t WHERE t.space=? AND t.task=?",
    )
    .bind(space)
    .bind(task)
    .fetch_one(tx)
    .await
}

async fn say(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    pause: i64,
    goes_on: bool,
) -> Result<()> {
    sqlx::query("INSERT INTO pause_words(pause,space,task,goes_on) VALUES (?,?,?,?)")
        .bind(pause)
        .bind(space)
        .bind(task)
        .bind(goes_on)
        .execute(tx)
        .await?;
    Ok(())
}

/// The owner wants this task to go on. False if they did not know what stays paused, or what they
/// said about this task since: that it is held again, or that something of it starts by itself.
/// Ask this before the tap changes anything.
pub(crate) async fn goes_on(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    task: &str,
    shown: PauseShown,
) -> Result<bool> {
    if !is_paced(tx, space, project, task, shown).await? {
        return Ok(false);
    }
    if shown.number != 0 && stands(tx, space, task).await?.1 {
        say(tx, space, task, shown.number, true).await?;
    }
    Ok(true)
}

/// Whether this is what counts for the task now.
pub(crate) async fn is_paced(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    task: &str,
    shown: PauseShown,
) -> Result<bool> {
    let same = is_same(tx, space, project, shown.number).await?;
    Ok(same && (shown.number == 0 || stands(tx, space, task).await?.0 == shown.pace))
}
