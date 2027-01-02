// Guards rights, tap, leaves, data: the owner decides once, on what was on screen, and a token opens one role
// Runs with: rights
// In Orchard: yes
//! The owner decides once, on exactly what was on screen, and nothing else follows from it.
//! Each case runs over two real connections to one SQLite file. Workers, the Host, git and the
//! check runner are stand-ins.

use std::{
    future::{Future, poll_fn},
    pin::{Pin, pin},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    task::Poll,
    time::Duration,
};

use orchard_core::{
    AccountKind, Budget, RoutePolicy,
    delivery::Chosen,
    handoff::Blocked,
    lead::Skip,
    phase::{Blocker, Status},
    question::{Kind, Refused, State},
};
use orchard_store::{
    Answered, Approve, Asked, Asking, Attached, Begun, Call, ChangesShown, CheckOn, CheckState,
    CheckView, Choice, Decide, Ending, FileShown, Finds, Finished, GoesOn, Handed, HowToTry,
    LeadShown, LeadStarted, LeadStatus, LeadView, LeftRun, LogKind, Loose, MOST_EVIDENCE,
    MOST_SHOWN, MessageView, Moved, NewEvidence, NewPhase, NewProject, NewTask, Order, PauseShown,
    PhaseSummary, PhaseView, PluginRun, Process, Progress, ProjectCheck, Published, Reach, Receipt,
    Receiver, Refusal, Reported, RequestView, Role, RunView, Saving, SetAside, Shown, Steered,
    Store, TalkShown, Tap, Tapped, TaskView, Undoes, Verdict, Wording, Worker, Wrote,
};
use sqlx::Result;
use tracing_core::{
    Callsite, Dispatch, Event, Level, Metadata, Subscriber, dispatcher, span, subscriber::Interest,
};

const DESIGN: &str = "# Goal\nQuiet hours\n\n# Acceptance\nNo alerts at night\n";

/// Two connections, as two processes would have, and one approved task with three phases.
struct Team {
    one: Store,
    two: Store,
    raw: sqlx::SqlitePool,
    project: String,
    task: String,
    phases: Vec<String>,
    _dir: tempfile::TempDir,
}

static TAPS: AtomicU64 = AtomicU64::new(0);

/// A new tap of the owner.
fn tap() -> Tap<'static> {
    named(TAPS.fetch_add(1, Ordering::Relaxed).to_string().leak())
}

fn named(request: &str) -> Tap<'_> {
    Tap::new("home", "drew", request)
}

#[track_caller]
fn done<T: std::fmt::Debug>(tapped: Tapped<T>) -> T {
    match tapped {
        Tapped::Done(done) => done,
        other => panic!("{other:?}"),
    }
}

/// A Host that allows everything. What the owner decided about the account still applies.
const OPEN: RoutePolicy = RoutePolicy {
    route: orchard_core::ExecutionRoute::Managed {
        allow_automatic: true,
    },
    source_allowed: true,
    provider_allowed: true,
    data_allowed: true,
    grant_active: true,
    budget: Budget::NoLimit,
    balanced: true,
};

const DENIED: RoutePolicy = RoutePolicy {
    data_allowed: false,
    ..OPEN
};

fn on(account: &str, publication: i64) -> Order<'_> {
    Order {
        account,
        publication,
        plan: 0,
        pause: PauseShown::default(),
        policy: OPEN,
        reach: Reach::HostOnly,
        asks: &orchard_store::Asks::NOTHING,
    }
}

fn saving(after: i64, files: &str) -> Saving<'_> {
    Saving {
        after,
        files,
        note: "",
        handled: &[],
    }
}

fn asking(ask: &str) -> Asking {
    Asking {
        kind: Kind::Clarification,
        blocking: true,
        requested_scope: None,
        section: None,
        wording: Wording {
            ask: ask.into(),
            options: vec![
                ("Yes".into(), "Louder".into()),
                ("No".into(), "Quieter".into()),
            ],
            ..Wording::default()
        },
    }
}

const ACCEPT: Verdict = Verdict::Accept {
    despite_checks: false,
};
const ANYWAY: Verdict = Verdict::Accept {
    despite_checks: true,
};

/// A tap of the owner on a page that shows how things are now.
trait FromThePage {
    async fn answer_now(
        &self,
        tap: Tap<'_>,
        choice: Choice<'_>,
        outdates: Option<&str>,
    ) -> Result<Tapped<Receipt>>;
    async fn note_now(
        &self,
        tap: Tap<'_>,
        phase: &str,
        text: &str,
        publication: i64,
        outdates: Option<&str>,
    ) -> Result<Tapped<()>>;
    async fn rerun_now(&self, tap: Tap<'_>, phase: &str, commit: &str) -> Result<Tapped<()>>;
    async fn shows(&self, phase: &str) -> Result<Option<(PhaseSummary, PhaseView)>>;
}

/// The first worker, which has ended.
const ENDED: Receiver<'static> = Receiver {
    generation: 1,
    working: false,
    outdates: None,
};

fn receiver<'a>(
    shown: Option<(PhaseSummary, PhaseView)>,
    outdates: Option<&'a str>,
) -> Receiver<'a> {
    let last = shown.map(|(phase, _)| (phase.run.map_or(0, |r| r.generation), phase.status));
    let (generation, status) = last.unwrap_or((0, Status::Ready));
    Receiver {
        generation,
        working: status == Status::Working,
        outdates,
    }
}

impl FromThePage for Store {
    async fn answer_now(
        &self,
        tap: Tap<'_>,
        choice: Choice<'_>,
        outdates: Option<&str>,
    ) -> Result<Tapped<Receipt>> {
        let shown = match self.request("home", choice.request).await? {
            Some(request) => self.shows(&request.phase).await?,
            None => None,
        };
        let choices = [choice];
        let answered = self.answer(tap, &choices, receiver(shown, outdates));
        Ok(match answered.await? {
            Tapped::Done(mut receipts) => Tapped::Done(receipts.remove(0)),
            Tapped::Repeat(about) => Tapped::Repeat(about),
            Tapped::Refused(why) => Tapped::Refused(why),
        })
    }

    async fn note_now(
        &self,
        tap: Tap<'_>,
        phase: &str,
        text: &str,
        publication: i64,
        outdates: Option<&str>,
    ) -> Result<Tapped<()>> {
        let receiver = receiver(self.shows(phase).await?, outdates);
        self.note(tap, phase, text, publication, receiver).await
    }

    async fn rerun_now(&self, tap: Tap<'_>, phase: &str, commit: &str) -> Result<Tapped<()>> {
        let checks = self.shows(phase).await?.map_or(vec![], |(_, p)| p.checks);
        let checks: Vec<_> = (checks.into_iter()).map(seen).collect();
        self.rerun_checks(tap, phase, commit, &checks).await
    }

    async fn shows(&self, phase: &str) -> Result<Option<(PhaseSummary, PhaseView)>> {
        let place = self.place("home", phase).await?;
        let Some(task) = place.as_ref().and_then(|place| place.task()) else {
            return Ok(None);
        };
        let task = self.task("home", task).await?.unwrap();
        let mut phases = task.summary.phases.into_iter().zip(task.phases);
        Ok(phases.find(|(p, _)| p.id == phase))
    }
}

async fn set_budget(store: &Store, account: &str, budget: Budget) -> Result<()> {
    let accounts = store.accounts("home").await?;
    let was = accounts.iter().find(|a| a.id == account).unwrap().budget;
    done(store.set_budget(tap(), account, budget, was).await?);
    Ok(())
}

/// What a page shows of a task, or of some of its phases, that a tap can affect.
struct Screen {
    newest: i64,
    publication: i64,
    stops: Vec<(String, i64)>,
    outdates: Vec<String>,
    accepted: Vec<String>,
    closes: Vec<(String, i64)>,
    saves: Vec<(String, i64)>,
}

impl Screen {
    fn of(task: &TaskView) -> Self {
        let phases = task.summary.phases.iter();
        let working = phases.clone().filter(|p| p.status == Status::Working);
        let results = |status| {
            let phases = phases.clone().filter(move |p| p.status == status);
            let results = phases.map(|p| p.result.as_ref().unwrap().id.clone());
            results.collect()
        };
        let open = task.summary.requests.iter();
        let open = open.filter(|q| q.state == State::Open);
        let saves = task.phases.iter();
        let saves = saves.filter_map(|p| Some((p.id.clone(), p.save.as_ref()?.number)));
        Self {
            stops: working
                .map(|p| (p.id.clone(), p.run.as_ref().unwrap().generation))
                .collect(),
            outdates: results(Status::Result),
            newest: task.revisions.iter().map(|r| r.number).max().unwrap(),
            publication: task.summary.publication.as_ref().map_or(0, |p| p.number),
            accepted: results(Status::Done),
            closes: open.map(|q| (q.id.clone(), q.version)).collect(),
            saves: saves.collect(),
        }
    }

    fn undoes(&self) -> Undoes<'_> {
        Undoes {
            publication: self.publication,
            results: &self.accepted,
            closes: &self.closes,
            saves: &self.saves,
            opens: None,
            left_out: None,
            design: None,
        }
    }
}

fn ids(waiting: &[MessageView]) -> Vec<i64> {
    waiting.iter().map(|message| message.id).collect()
}

fn lead_shown(lead: &LeadView) -> LeadShown<'static> {
    LeadShown {
        generation: lead.run.as_ref().map_or(0, |run| run.generation),
        working: lead.status == LeadStatus::Working,
        ..LeadShown::default()
    }
}

impl Team {
    async fn open() -> Result<Self> {
        Self::with_checks(&[]).await
    }

    async fn with_checks(checks: &[&str]) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let db = dir.path().join("orchard.db");
        let (one, two) = (Store::open(&db).await?, Store::open(&db).await?);
        let raw = sqlx::SqlitePool::connect(&format!("sqlite://{}", db.display())).await?;
        for (id, kind) in [
            ("codex", AccountKind::Codex),
            ("claude", AccountKind::Claude),
        ] {
            one.save_account("home", id, id, kind).await?;
            set_budget(&one, id, Budget::NoLimit).await?;
        }
        done(one.set_balanced(tap(), "codex", true, false).await?);
        let checks: Vec<_> = checks
            .iter()
            .map(|name| (name.to_string(), vec!["true".to_string()]).into())
            .collect();
        let mut team = Self {
            one,
            two,
            raw,
            project: String::new(),
            task: String::new(),
            phases: Vec::new(),
            _dir: dir,
        };
        team.project = team.new_project("Orchard", &checks).await?;
        team.task = team.new_task(&team.project).await?;
        team.phases = team.phases_of(&team.task).await?;
        Ok(team)
    }

    async fn new_project(&self, name: &str, checks: &[ProjectCheck]) -> Result<String> {
        let project = NewProject {
            name,
            repo: "/repo",
            git: "/repo/.git",
            base: "main",
            checks,
            how_to_try: None,
        };
        Ok(done(self.one.create_project(tap(), project).await?))
    }

    /// An approved task.
    async fn new_task(&self, project: &str) -> Result<String> {
        let phase = |name| NewPhase {
            name,
            purpose: "",
            proof: "It is quiet",
            read_only: false,
            review: false,
            part_of: None,
            parallel: false,
            shares_agent: false,
            designs: false,
            skills: &[],
        };
        let task = NewTask {
            project,
            title: "Quiet hours",
            outcome: "Sleep",
            design: DESIGN,
            workflow: "feature",
            snapshot: "{}",
            phases: &[phase("build"), phase("review"), phase("polish")],
            initiative: None,
            optional: &[],
            advice: &[],
        };
        let task = done(self.one.create_task(tap(), task, None).await?);
        done(self.approve(tap(), &task, 1, 0, &[]).await?);
        Ok(task)
    }

    async fn phases_of(&self, task: &str) -> Result<Vec<String>> {
        let task = self.one.task("home", task).await?.unwrap();
        Ok(task.phases.into_iter().map(|phase| phase.id).collect())
    }

    async fn approve(
        &self,
        tap: Tap<'_>,
        task: &str,
        revision: i64,
        publication: i64,
        closes: &[(String, i64)],
    ) -> Result<Tapped<Published>> {
        let screen = Screen::of(&self.two.task("home", task).await?.unwrap());
        let shown = Approve {
            revision,
            newest: screen.newest,
            publication,
            plan: 0,
            accepted: 0,
            closes,
            stops: &screen.stops,
            outdates: &screen.outdates,
            left_out: None,
            review: None,
            starts: None,
            drafts: None,
            optional: &[],
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        self.one.approve(tap, task, shown).await
    }

    /// Reopen an accepted result with what the page shows of the phases after it.
    async fn reopen(&self, result: &str, note: &str) -> Result<Tapped<()>> {
        let later = self.after(result).await?;
        self.one.reopen(tap(), result, later.undoes(), note).await
    }

    async fn after(&self, result: &str) -> Result<Screen> {
        let mut task = self.view().await?;
        let phases = task.summary.phases.iter();
        let place = phases.map(|p| p.result.as_ref().is_some_and(|r| r.id == result));
        let place = place.collect::<Vec<_>>().iter().position(|found| *found);
        task.phases.drain(..=place.unwrap());
        let later: Vec<_> = task.phases.iter().map(|phase| phase.id.clone()).collect();
        task.summary
            .phases
            .retain(|phase| later.contains(&phase.id));
        task.summary.requests.retain(|q| later.contains(&q.phase));
        Ok(Screen::of(&task))
    }

    /// The owner asks the Lead with what the page shows of it.
    async fn ask_lead(
        &self,
        id: &str,
        version: i64,
        order: Order<'_>,
    ) -> Result<Tapped<Option<Handed>>> {
        let project = self.question(id).await?.project;
        let lead = self.lead_view(&project).await?;
        let waiting = lead.as_ref().map_or(Vec::new(), |lead| ids(&lead.waiting));
        let shown = LeadShown {
            waiting: &waiting,
            ..lead.as_ref().map_or(LeadShown::default(), lead_shown)
        };
        let ask = self.one.ask_lead(tap(), id, version, shown, "empty", order);
        ask.await
    }

    async fn lead_view(&self, project: &str) -> Result<Option<LeadView>> {
        let mut projects = self.two.projects("home").await?.into_iter();
        Ok(projects.find(|p| p.id == project).unwrap().lead)
    }

    async fn view(&self) -> Result<TaskView> {
        Ok(self.two.task("home", &self.task).await?.unwrap())
    }

    async fn phase(&self, phase: &str) -> Result<PhaseView> {
        let place = self.two.place("home", phase).await?.unwrap();
        let task = self.two.task("home", place.task().unwrap()).await?.unwrap();
        Ok(task.phases.into_iter().find(|p| p.id == phase).unwrap())
    }

    async fn statuses(&self) -> Result<Vec<Status>> {
        let phases = self.view().await?.summary.phases;
        Ok(phases.into_iter().map(|phase| phase.status).collect())
    }

    async fn question(&self, request: &str) -> Result<RequestView> {
        Ok(self.two.request("home", request).await?.unwrap())
    }

    async fn start(&self, phase: &str) -> Result<Worker> {
        let started = self
            .one
            .start(tap(), phase, "base", &[], &[], on("codex", 1));
        Ok(done(started.await?).worker)
    }

    /// What the owner sees of the last worker.
    async fn resume_tap(&self, tap: Tap<'_>, phase: &str) -> Result<Tapped<Handed>> {
        let view = self.phase(phase).await?;
        let publication = self.view().await?.summary.publication.unwrap().number;
        let aside = view.runs[0].set_aside.as_ref();
        let waiting = ids(&view.waiting);
        let shown = Shown {
            generation: view.runs[0].generation,
            base: view.base.as_deref().unwrap(),
            save: view.save.map_or(0, |save| save.number),
            set_aside: aside.map(|aside| &*aside.reference),
            earlier: &[],
            waiting: &waiting,
            newer: None,
            joins: None,
            design: None,
        };
        let order = on("codex", publication);
        self.one.resume(tap, phase, shown, order).await
    }

    async fn resume(&self, phase: &str) -> Result<Handed> {
        Ok(done(self.resume_tap(tap(), phase).await?))
    }

    /// Start a phase that asks this at once.
    async fn ask(&self, phase: &str, asking: &Asking) -> Result<String> {
        let worker = self.start(phase).await?;
        self.ask_as(&worker, 0, asking).await
    }

    async fn ask_as(&self, worker: &Worker, after: i64, asking: &Asking) -> Result<String> {
        let files = format!("{}-{after}", worker.phase);
        let all = std::slice::from_ref(asking);
        let asked = self.one.ask(worker, saving(after, &files), all, OPEN);
        Ok(new(asked.await?).remove(0))
    }

    async fn finish(&self, worker: &Worker, after: i64, files: &str) -> Result<String> {
        self.one.lease(worker, OPEN).await?;
        match self
            .one
            .finish(worker, saving(after, files), "", &[], None)
            .await?
        {
            Finished::Proposed(id) => Ok(id),
            other => panic!("{other:?}"),
        }
    }

    async fn decide(
        &self,
        result: &str,
        commit: &str,
        verdict: Verdict,
        note: &str,
    ) -> Result<Tapped<()>> {
        // The checks as they are now, which is what the owner sees.
        let results = self.view().await?.summary.phases.into_iter();
        let mut phases = results.filter(|p| p.result.as_ref().is_some_and(|r| r.id == result));
        let checks = match phases.next() {
            Some(phase) => self.phase(&phase.id).await?.checks,
            None => Vec::new(),
        };
        let checks: Vec<_> = checks.into_iter().map(seen).collect();
        let decide = Decide {
            touched: None,
            result,
            commit,
            publication: 1,
            checks: &checks,
            verdict,
            note,
        };
        self.one.decide(tap(), decide).await
    }

    /// The worker takes everything that waits and saves it as handled.
    async fn handle_all(&self, worker: &Worker, after: i64) -> Result<()> {
        let ids = self.one.lease(worker, OPEN).await?.unwrap().ids;
        let handled = Saving {
            handled: &ids,
            ..saving(after, "handled")
        };
        let saved = self.one.save(worker, handled).await?;
        assert_eq!(saved, Progress::Saved(after + 1));
        Ok(())
    }

    /// Start a phase from `base`, finish it with `files` and accept that.
    async fn complete(&self, phase: &str, base: &str, files: &str) -> Result<String> {
        let started = self
            .one
            .start(tap(), phase, base, &[], &[], on("codex", 1))
            .await?;
        let result = self.finish(&done(started).worker, 0, files).await?;
        done(self.decide(&result, files, ACCEPT, "").await?);
        Ok(result)
    }
}

/// Words that were written for one worker reach no other one.
#[tokio::test]
async fn words_for_one_worker_never_reach_the_next() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let at_work = |generation| Receiver {
        generation,
        working: true,
        ..ENDED
    };
    let note = async |to| team.one.note(tap(), build, "Discard it", 1, to).await;
    team.start(build).await?;
    done(note(at_work(1)).await?);
    done(team.one.stop(tap(), build, 1).await?);
    for wrong in [at_work(1), at_work(2), Receiver::default()] {
        assert_eq!(note(wrong).await?, refused(Refusal::Outdated), "{wrong:?}");
    }
    done(note(ENDED).await?);
    Ok(())
}

/// A check as the owner sees it.
fn seen(check: CheckView) -> (String, CheckState, i64) {
    (check.name, check.state, check.attempt)
}

/// The answer at `option` of the newest wording, or none of these.
fn choice<'a>(question: &'a RequestView, option: Option<usize>, note: &'a str) -> Choice<'a> {
    Choice {
        request: &question.id,
        version: question.version,
        publication: question.publication,
        wording: question.worded.number,
        response: option.map(|option| &*question.worded.responses[option]),
        note,
    }
}

/// What a phase was told and has handled, as kind and text, and whether it is an old note.
fn taken(phase: &PhaseView) -> Vec<(&str, &str, bool)> {
    let taken = phase.taken_up.iter();
    taken.map(|m| (&*m.kind, &*m.text, m.outdated)).collect()
}

/// What a phase was told and has not handled, as kind and text.
fn told(phase: &PhaseView) -> Vec<(&str, &str)> {
    let waiting = phase.waiting.iter();
    waiting.map(|m| (&*m.kind, &*m.text)).collect()
}

/// Drop the work after it has paused `pauses` times, as a crash would. `None` if it was cut short.
async fn cut_short<T>(pauses: usize, work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    let mut left = pauses;
    poll_fn(|cx| match work.as_mut().poll(cx) {
        Poll::Ready(value) => Poll::Ready(Some(value)),
        Poll::Pending if left == 0 => Poll::Ready(None),
        Poll::Pending => {
            left -= 1;
            Poll::Pending
        }
    })
    .await
}

/// Holds back what a step tells the database, so that a test can stop at the same command each time.
///
/// SQLx runs each command on a thread of its own. If that one is quick, the answer is there before
/// the step waits for it, the step does not pause, and [`cut_short`] cannot cut it there. SQLx enters
/// the tracing span of whoever sent a command before it runs it, and there it waits for this gate.
#[derive(Default)]
struct Gate {
    open: Mutex<bool>,
    opened: Condvar,
    sent: AtomicUsize,
}

struct Step;

static STEP: Metadata<'static> = tracing_core::metadata! {
    name: "step",
    target: "answer-once",
    level: Level::INFO,
    fields: &[],
    callsite: &Step,
    kind: tracing_core::Kind::SPAN,
};

impl Callsite for Step {
    fn set_interest(&self, _: Interest) {}

    fn metadata(&self) -> &Metadata<'_> {
        &STEP
    }
}

impl Subscriber for Gate {
    fn enabled(&self, what: &Metadata<'_>) -> bool {
        what.is_span()
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    /// SQLx asks once for each command that it sends.
    fn current_span(&self) -> span::Current {
        self.sent.fetch_add(1, Ordering::SeqCst);
        span::Current::new(span::Id::from_u64(1), &STEP)
    }

    fn enter(&self, _: &span::Id) {
        let open = self.open.lock().unwrap();
        drop(self.opened.wait_while(open, |open| !*open).unwrap());
    }

    fn exit(&self, _: &span::Id) {}
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn event(&self, _: &Event<'_>) {}
}

impl Gate {
    fn new() -> (Arc<Self>, Dispatch) {
        let gate = Arc::new(Self::default());
        let dispatch = Dispatch::new(gate.clone());
        (gate, dispatch)
    }

    fn set(&self, open: bool) {
        *self.open.lock().unwrap() = open;
        self.opened.notify_all();
    }

    /// Let the work go on until it has sent this many commands. The last one waits for the gate.
    /// `Some` if the work came to its end before.
    async fn until<T>(
        &self,
        dispatch: &Dispatch,
        commands: usize,
        mut work: Pin<&mut impl Future<Output = T>>,
    ) -> Option<T> {
        self.sent.store(0, Ordering::SeqCst);
        poll_fn(|cx| {
            // What the work sends now cannot be answered before it waits for that.
            self.set(false);
            let polled = dispatcher::with_default(dispatch, || work.as_mut().poll(cx));
            if polled.is_pending() && self.sent.load(Ordering::SeqCst) >= commands {
                return Poll::Ready(None);
            }
            self.set(true);
            polled.map(Some)
        })
        .await
    }
}

/// The questions that were just asked.
fn new(asked: Asked) -> Vec<String> {
    match asked {
        Asked::New(ids) => ids,
        other => panic!("{other:?}"),
    }
}

fn refused<T>(why: Refusal) -> Tapped<T> {
    Tapped::Refused(why)
}

fn no<T>(why: Refused) -> Tapped<T> {
    Tapped::Refused(Refusal::Answer(why))
}

#[tokio::test]
async fn of_two_answers_one_counts_and_nothing_starts() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let id = team.ask(build, &asking("Louder?")).await?;
    assert_eq!(team.statuses().await?[0], Status::Asks);
    let question = team.question(&id).await?;
    let (yes, no_) = (
        [choice(&question, Some(0), "")],
        [choice(&question, Some(1), "")],
    );
    let (a, b) = tokio::try_join!(
        team.one.answer(tap(), &yes, ENDED),
        team.two.answer(tap(), &no_, ENDED)
    )?;
    let receipt = match (a, b) {
        (Tapped::Done(mut first), second) | (second, Tapped::Done(mut first)) => {
            assert_eq!(second, no(Refused::Answered));
            first.remove(0)
        }
        other => panic!("{other:?}"),
    };
    let answered = team.question(&id).await?;
    assert_eq!(answered.state, State::Decided);
    assert_eq!(answered.decision.as_ref(), Some(&receipt));
    assert!(receipt.decision && receipt.by == "drew");

    let phase = team.phase(build).await?;
    assert_eq!(told(&phase), [("decision", &*receipt.label)]);
    assert_eq!(phase.waiting[0].about, "Louder?");
    assert_eq!(phase.runs.len(), 1, "an answer starts nothing");
    assert_eq!(team.statuses().await?[0], Status::Continue);
    // Nobody but the phase that asked hears about it.
    for other in &team.phases[1..] {
        assert_eq!(team.phase(other).await?.waiting, []);
    }
    let next = team.resume(build).await?;
    let batch = team.two.lease(&next.worker, OPEN).await?.unwrap();
    assert_eq!(batch.messages[0].value, receipt.label);
    assert_eq!(batch.outdated, [0_i64; 0]);
    Ok(())
}

#[tokio::test]
async fn a_tap_works_once_and_its_id_carries_one_change() -> Result<()> {
    let team = Team::open().await?;
    let id = team.ask(&team.phases[0], &asking("Louder?")).await?;
    let question = team.question(&id).await?;
    let yes = choice(&question, Some(0), "fine");
    done(team.one.answer_now(named("a"), yes, None).await?);
    assert_eq!(
        team.two.answer_now(named("a"), yes, None).await?,
        Tapped::Repeat(id.clone())
    );
    let other = choice(&question, Some(1), "fine");
    let conflict = refused(Refusal::Conflict);
    assert_eq!(
        team.two.answer_now(named("a"), other, None).await?,
        conflict
    );
    let someone = Tap {
        owner: "sam",
        ..named("a")
    };
    assert_eq!(team.two.answer_now(someone, yes, None).await?, conflict);
    // The same ID cannot carry another operation either.
    let note = team
        .two
        .note_now(named("a"), &team.phases[0], "x", 1, None)
        .await?;
    assert_eq!(note, refused(Refusal::Conflict));
    // Another space has its own IDs and none of these questions.
    let elsewhere = Tap {
        space: "work",
        ..named("a")
    };
    let missing = refused(Refusal::Missing);
    assert_eq!(team.two.answer_now(elsewhere, yes, None).await?, missing);
    // The same answer from a second screen is not a second answer.
    assert_eq!(
        team.two.answer_now(tap(), yes, None).await?,
        no(Refused::Answered)
    );
    assert_eq!(team.phase(&team.phases[0]).await?.waiting.len(), 1);
    // A refused tap did not use up its ID.
    let empty = team
        .one
        .note_now(named("b"), &team.phases[0], " ", 1, None)
        .await?;
    assert_eq!(empty, refused(Refusal::NoteNeeded));
    done(
        team.one
            .note_now(named("b"), &team.phases[0], "ok", 1, None)
            .await?,
    );
    Ok(())
}

#[tokio::test]
async fn a_response_belongs_to_one_question_and_none_of_these_needs_a_note() -> Result<()> {
    let team = Team::open().await?;
    let other_task = team.new_task(&team.project).await?;
    let other_phase = &team.phases_of(&other_task).await?[0];
    let first = team.ask(&team.phases[0], &asking("Same?")).await?;
    let second = team.ask(other_phase, &asking("Same?")).await?;
    let (first, second) = (team.question(&first).await?, team.question(&second).await?);
    let borrowed = Choice {
        response: Some(&second.worded.responses[0]),
        ..choice(&first, None, "")
    };
    let answered = team.one.answer_now(tap(), borrowed, None).await?;
    assert_eq!(answered, no(Refused::NotOffered));
    for note in ["", " \n"] {
        let empty = team
            .one
            .answer_now(tap(), choice(&first, None, note), None)
            .await?;
        assert_eq!(empty, no(Refused::NoteNeeded));
    }
    let own = choice(&first, None, " Only on weekdays ");
    let receipt = done(team.one.answer_now(tap(), own, None).await?);
    assert_eq!(
        (receipt.response, &*receipt.note),
        (None, "Only on weekdays")
    );
    let phase = team.phase(&team.phases[0]).await?;
    let text = "None of these\n\nOnly on weekdays";
    assert_eq!(told(&phase), [("decision", text)]);
    assert_eq!(team.question(&second.id).await?.state, State::Open);
    assert_eq!(team.phase(other_phase).await?.waiting, []);
    Ok(())
}

#[tokio::test]
async fn an_old_screen_cannot_answer_after_the_design_changed_and_changed_back() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let id = team.ask(build, &asking("Louder?")).await?;
    let old = team.question(&id).await?;
    let revised = team.one.revise(tap(), &team.task, "# Goal\nLoud\n", 1);
    assert_eq!(done(revised.await?), 2);
    let ids = [(id.clone(), 1)];
    let other = ("q99".to_string(), 1);
    // The approval has to name every open question, and nothing else.
    for closes in [&[][..], &[ids[0].clone(), other.clone()], &[other]] {
        let tapped = team.approve(tap(), &team.task, 2, 1, closes).await?;
        assert_eq!(tapped, refused(Refusal::Outdated));
    }
    let published = team.approve(tap(), &team.task, 2, 1, &ids).await?;
    assert_eq!(done(published).number, 2);
    // The first revision is approved again. Its number is new, so the old screen stays old.
    let published = team.approve(tap(), &team.task, 1, 2, &[]).await?;
    assert_eq!(done(published).number, 3);
    for publication in [1, 2, 3] {
        let late = Choice {
            publication,
            ..choice(&old, Some(0), "")
        };
        assert_eq!(
            team.one.answer_now(tap(), late, None).await?,
            no(Refused::Closed)
        );
    }
    let closed = team.question(&id).await?;
    assert_eq!((closed.state, closed.closed_by), (State::Closed, Some(2)));

    // The same words from the next worker are another question, with responses of its own.
    let next = team.resume(build).await?;
    assert_eq!(next.after, 1);
    let again = team.ask_as(&next.worker, 1, &asking("Louder?")).await?;
    let new = team.question(&again).await?;
    // Publication 3 approved revision 1.
    assert_eq!((new.publication, new.revision), (3, 1));
    let runs = team.phase(build).await?.runs;
    let runs = runs.iter().map(|run| (run.publication, run.revision));
    let mut runs: Vec<_> = runs.collect();
    runs.sort();
    assert_eq!(runs, [(1, 1), (3, 1)]);
    for response in &old.worded.responses {
        let borrowed = Choice {
            response: Some(response),
            ..choice(&new, None, "")
        };
        let answered = team.one.answer_now(tap(), borrowed, None).await?;
        assert_eq!(answered, no(Refused::NotOffered));
    }
    let stale = Choice {
        publication: 1,
        ..choice(&new, Some(0), "")
    };
    assert_eq!(
        team.one.answer_now(tap(), stale, None).await?,
        no(Refused::DesignChanged)
    );
    done(
        team.one
            .answer_now(tap(), choice(&new, Some(0), ""), None)
            .await?,
    );
    Ok(())
}

#[tokio::test]
async fn an_answer_and_an_approval_at_once_leave_one_of_them() -> Result<()> {
    #[derive(Debug)]
    enum Round {
        AnswerFirst,
        ApprovalFirst,
        Race(usize),
    }
    use Round::{AnswerFirst, ApprovalFirst, Race};

    // Polling first does not decide who gets the write lock. Hold the other connection's
    // first command until the winner has committed.
    async fn ahead_of<A, B>(
        first: impl Future<Output = Result<A>>,
        second: impl Future<Output = Result<B>>,
    ) -> Result<(A, B)> {
        let (gate, dispatch) = Gate::new();
        let mut second = pin!(second);
        assert!(gate.until(&dispatch, 1, second.as_mut()).await.is_none());
        let won = first.await;
        gate.set(true);
        Ok((won?, second.await?))
    }

    let team = Team::open().await?;
    for round in [AnswerFirst, ApprovalFirst]
        .into_iter()
        .chain((0..20).map(Race))
    {
        let task = team.new_task(&team.project).await?;
        let phase = &team.phases_of(&task).await?[0];
        let id = team.ask(phase, &asking("Louder?")).await?;
        let question = team.question(&id).await?;
        let closes = [(id.clone(), 1)];
        let shown = Approve {
            revision: 1,
            newest: 1,
            publication: 1,
            plan: 0,
            accepted: 0,
            closes: &closes,
            stops: &[],
            outdates: &[],
            left_out: None,
            review: None,
            starts: None,
            drafts: None,
            optional: &[],
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        let yes = [choice(&question, Some(0), "")];
        let answer = team.one.answer(tap(), &yes, ENDED);
        let approve = team.two.approve(tap(), &task, shown);
        let (answered, approved) = match round {
            AnswerFirst => ahead_of(answer, approve).await?,
            ApprovalFirst => {
                let (approved, answered) = ahead_of(approve, answer).await?;
                (answered, approved)
            }
            Race(n) if n % 2 == 0 => tokio::try_join!(answer, approve)?,
            Race(_) => {
                let (approved, answered) = tokio::try_join!(approve, answer)?;
                (answered, approved)
            }
        };
        let kinds: Vec<_> = team.phase(phase).await?.waiting;
        let kinds: Vec<_> = kinds.iter().map(|m| &*m.kind).collect();
        match (round, answered, approved) {
            (AnswerFirst | Race(_), Tapped::Done(_), Tapped::Refused(Refusal::Outdated)) => {
                assert_eq!(kinds, ["decision"]);
            }
            (
                ApprovalFirst | Race(_),
                Tapped::Refused(Refusal::Answer(Refused::Closed)),
                Tapped::Done(_),
            ) => {
                assert_eq!(kinds, ["design"]);
            }
            other => panic!("{other:?}"),
        }
    }
    Ok(())
}

#[tokio::test]
async fn an_answer_to_an_earlier_approval_is_marked_as_outdated() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let id = team.ask(build, &asking("Louder?")).await?;
    let question = team.question(&id).await?;
    done(
        team.one
            .answer_now(tap(), choice(&question, Some(0), ""), None)
            .await?,
    );
    done(team.approve(tap(), &team.task, 1, 1, &[]).await?);
    let next = team.resume(build).await?;
    let batch = team.one.lease(&next.worker, OPEN).await?.unwrap();
    let kinds: Vec<_> = batch.messages.iter().map(|line| &*line.kind).collect();
    assert_eq!(kinds, ["decision", "design"]);
    assert_eq!(batch.outdated, batch.ids[..1]);

    // Once handled it is not told again, because it decides nothing. A note is.
    done((team.one.note_now(tap(), build, "Mind the ramps", 2, None)).await?);
    team.handle_all(&next.worker, next.after).await?;
    let phase = team.phase(build).await?;
    assert_eq!(taken(&phase), [("note", "Mind the ramps", false)]);

    // Another approval makes the note an old one. It is still told, and says so.
    done(team.approve(tap(), &team.task, 1, 2, &[]).await?);
    let phase = team.phase(build).await?;
    assert_eq!(taken(&phase), [("note", "Mind the ramps", true)]);
    Ok(())
}

/// What one phase was told is settled by its own results only. Once the work before it is reopened,
/// answers from then decide nothing, and a note says that it is from then.
#[tokio::test]
async fn what_a_phase_took_up_is_its_own_and_ages_with_a_reopening() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    let built = team.complete(build, "base", "c1").await?;
    let started = (team.one).start(tap(), review, "c1", &[], &[], on("codex", 1));
    let first = done(started.await?).worker;
    done((team.one.note_now(tap(), review, "Mind the ramps", 1, None)).await?);
    team.handle_all(&first, 0).await?;
    let id = team.ask_as(&first, 1, &asking("Louder?")).await?;
    let phase = team.phase(review).await?;
    assert_eq!(taken(&phase), [("note", "Mind the ramps", false)]);

    let question = team.question(&id).await?;
    done(
        (team
            .one
            .answer_now(tap(), choice(&question, Some(0), ""), None))
        .await?,
    );
    let next = team.resume(review).await?;
    team.handle_all(&next.worker, next.after).await?;
    let phase = team.phase(review).await?;
    let both = [
        ("note", "Mind the ramps", false),
        ("decision", "Yes", false),
    ];
    assert_eq!(taken(&phase), both);

    team.stopped(&next.worker, Ending::Failed).await?;
    done(team.reopen(&built, "Again").await?);
    let phase = team.phase(review).await?;
    assert_eq!(taken(&phase), [("note", "Mind the ramps", true)]);
    Ok(())
}

#[tokio::test]
async fn asking_saves_handles_and_ends_the_run_together() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let other = team.new_task(&team.project).await?;
    let other = &team.phases_of(&other).await?[0];
    let saver = team.start(other).await?;
    done(
        team.one
            .note_now(tap(), build, "Mind the ramps", 1, None)
            .await?,
    );
    let ids = team.one.lease(&worker, OPEN).await?.unwrap().ids;
    let first = Saving {
        handled: &ids,
        note: "Halfway",
        ..saving(0, "c1")
    };
    // If it cannot save, it did not ask.
    for (wrong, why) in [
        (saving(1, "c1"), Progress::OutOfOrder),
        (
            Saving {
                handled: &[99],
                ..first
            },
            Progress::NotHanded,
        ),
    ] {
        let asked = team.one.ask(&worker, wrong, &[asking("A?")], OPEN).await?;
        assert_eq!(asked, Asked::NotSaved(why));
        let finished = team.one.finish(&worker, wrong, "", &[], None).await?;
        assert!(matches!(finished, Finished::NotSaved(_)));
    }
    // Neither can repeating an old save, which would skip what a new one checks.
    for (after, files) in [(0, "c1"), (1, "c2")] {
        let saved = team.one.save(&saver, saving(after, files)).await?;
        assert_eq!(saved, Progress::Saved(after + 1));
    }
    for after in [0, 1] {
        let old = saving(after, ["c1", "c2"][after as usize]);
        let finished = team.one.finish(&saver, old, "", &[], None).await?;
        assert_eq!(finished, Finished::NotSaved(Progress::OutOfOrder));
        let asked = team.one.ask(&saver, old, &[asking("A?")], OPEN).await?;
        assert!(matches!(asked, Asked::NotSaved(_)), "{asked:?}");
    }
    assert_eq!(team.view().await?.summary.requests, []);
    assert_eq!(team.two.latest_save("home", build).await?, None);
    assert_eq!(team.statuses().await?[0], Status::Working);

    let asked = team.one.ask(&worker, first, &[asking("A?")], OPEN).await?;
    let ids = new(asked);
    let again = team.two.ask(&worker, first, &[asking("A?")], OPEN).await?;
    assert_eq!(again, Asked::Already(ids));
    let fenced = Asked::NotSaved(Progress::Fenced);
    let more = [asking("B?")];
    let more = team.two.ask(&worker, saving(1, "c2"), &more, OPEN);
    assert_eq!(more.await?, fenced, "a run asks once");
    let phase = team.phase(build).await?;
    let save = phase.save.unwrap();
    assert_eq!((&*save.commit, &*save.note), ("c1", "Halfway"));
    assert_eq!(phase.waiting, []);
    assert_eq!(phase.runs[0].ending, Some(Ending::Asked));
    assert_eq!(team.one.lease(&worker, OPEN).await?, None);
    // It waits for the owner. Nobody can continue past an open question.
    let resumed = team.resume_tap(tap(), build).await?;
    assert_eq!(resumed, refused(Refusal::Outdated));
    Ok(())
}

#[tokio::test]
async fn an_approval_stops_work_and_outdates_results_and_leaves_finished_phases() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    team.complete(build, "base", "c1").await?;
    let started = team
        .one
        .start(tap(), review, "c1", &[], &[], on("codex", 1))
        .await?;
    let reviewer = done(started).worker;
    let other_task = team.new_task(&team.project).await?;
    let elsewhere = team.start(&team.phases_of(&other_task).await?[0]).await?;
    done(
        team.one
            .revise(tap(), &team.task, "# Goal\nNew\n", 1)
            .await?,
    );
    let stale = team.one.revise(tap(), &team.task, "Mine", 1).await?;
    assert_eq!(stale, refused(Refusal::Outdated), "someone edited it since");
    let shown = Approve {
        revision: 2,
        newest: 2,
        publication: 1,
        plan: 0,
        accepted: 0,
        closes: &[],
        stops: &[(review.clone(), 1)],
        outdates: &[],
        left_out: None,
        review: None,
        starts: None,
        drafts: None,
        optional: &[],
        rollouts: &[],
        changes: ChangesShown::default(),
    };
    let published = team.one.approve(named("p"), &team.task, shown).await?;
    assert_eq!(done(published).fenced, std::slice::from_ref(&reviewer));
    let repeated = team.two.approve(named("p"), &team.task, shown).await?;
    assert_eq!(repeated, Tapped::Repeat(team.task.clone()));
    let stale = team.approve(tap(), &team.task, 2, 1, &[]).await?;
    assert_eq!(stale, refused(Refusal::Outdated));

    let late = team.one.save(&reviewer, saving(0, "late")).await?;
    assert_eq!(late, Progress::Fenced);
    let safe = team.one.save(&elsewhere, saving(0, "x")).await?;
    assert_eq!(safe, Progress::Saved(1), "another task goes on");
    let blocked = Status::Blocked(Blocker::PreviousPhase);
    assert_eq!(
        team.statuses().await?,
        [Status::Done, Status::Continue, blocked]
    );
    let first = team.view().await?.summary.phases.remove(0);
    let (run, result) = (first.run.unwrap(), first.result.unwrap());
    assert_eq!((run.publication, run.revision), (1, 1));
    assert_eq!((result.publication, result.revision), (1, 1));
    assert_eq!(team.phase(build).await?.waiting, [], "it is finished");
    assert_eq!(told(&team.phase(review).await?), [("design", "2")]);
    assert_eq!(
        team.phase(&team.phases[2]).await?.waiting,
        [],
        "nobody began"
    );
    let note = team.one.note_now(tap(), review, "Hm", 1, None).await?;
    assert_eq!(note, refused(Refusal::Outdated));

    // The owner has to have seen the new approval before anything continues.
    let shown = Shown {
        generation: 1,
        base: "base",
        save: 0,
        set_aside: None,
        earlier: &[],
        waiting: &[],
        newer: None,
        joins: None,
        design: None,
    };
    let old = team
        .one
        .resume(tap(), review, shown, on("codex", 1))
        .await?;
    assert_eq!(old, refused(Refusal::Outdated));
    let second = team.resume(review).await?;
    assert_eq!((second.after, &*second.files), (0, "c1"));

    // A result for the earlier approval cannot be accepted any more.
    let result = team.finish(&second.worker, 0, "r1").await?;
    assert_eq!(team.statuses().await?[1], Status::Result);
    done(team.approve(tap(), &team.task, 2, 2, &[]).await?);
    for publication in [2, 3] {
        let decide = Decide {
            touched: None,
            result: &result,
            commit: "r1",
            publication,
            checks: &[],
            verdict: ACCEPT,
            note: "",
        };
        let tapped = team.one.decide(tap(), decide).await?;
        assert_eq!(tapped, refused(Refusal::Outdated));
    }
    assert_eq!(team.statuses().await?[1], Status::Continue);
    let third = team.resume(review).await?;
    assert_eq!((third.after, &*third.files), (1, "r1"), "from its own save");
    Ok(())
}

#[tokio::test]
async fn one_save_holds_only_so_much_evidence() -> Result<()> {
    let team = Team::open().await?;
    let worker = team.start(&team.phases[0]).await?;
    team.one.save(&worker, saving(0, "c0")).await?;
    let attach = async |saw: i64| {
        let saw = saw.to_string();
        team.one
            .attach(&worker, NewEvidence::said("It works", "I ran it", &saw))
            .await
    };
    for n in 0..MOST_EVIDENCE {
        assert_eq!(attach(n).await?, Attached::Done);
    }
    assert_eq!(attach(MOST_EVIDENCE).await?, Attached::TooMany);
    assert_eq!(attach(0).await?, Attached::Done, "a repeat is no more");
    team.one.save(&worker, saving(1, "c1")).await?;
    assert_eq!(attach(0).await?, Attached::Done, "the next save has none");
    let shows = async |claim, size| {
        let file = FileShown {
            name: "now.mp4".into(),
            format: "mp4".into(),
            hash: format!("{claim} {size}"),
            size,
            width: None,
            height: None,
        };
        let evidence = NewEvidence {
            claim,
            file: Some(&file),
            ..NewEvidence::default()
        };
        team.one.attach(&worker, evidence).await
    };
    assert_eq!(shows("a", MOST_SHOWN / 2).await?, Attached::Done);
    team.one.save(&worker, saving(2, "c2")).await?;
    assert_eq!(
        shows("b", MOST_SHOWN / 2 + 1).await?,
        Attached::TooLarge,
        "all saves of a run count"
    );
    assert_eq!(shows("b", MOST_SHOWN / 2).await?, Attached::Done);
    assert_eq!(
        shows("b", MOST_SHOWN / 2).await?,
        Attached::Done,
        "a repeat takes nothing more"
    );
    assert_eq!(shows("b", 1).await?, Attached::ShowsAnother);
    Ok(())
}

/// The next worker goes on from the save of the one before, and can show things of it too.
#[tokio::test]
async fn what_is_shown_of_a_save_that_was_taken_over_counts_too() -> Result<()> {
    let team = Team::open().await?;
    let phase = &team.phases[0];
    let first = team.start(phase).await?;
    team.one.save(&first, saving(0, "c0")).await?;
    team.stopped(&first, Ending::Failed).await?;
    let next = team.resume(phase).await?.worker;
    let shows = async |claim: &str, size| {
        let file = FileShown {
            name: "now.mp4".into(),
            format: "mp4".into(),
            hash: claim.into(),
            size,
            width: None,
            height: None,
        };
        let evidence = NewEvidence {
            claim,
            file: Some(&file),
            ..NewEvidence::default()
        };
        team.one.attach(&next, evidence).await
    };
    assert_eq!(shows("a", MOST_SHOWN).await?, Attached::Done);
    assert_eq!(shows("b", 1).await?, Attached::TooLarge);
    team.one.save(&next, saving(1, "c1")).await?;
    assert_eq!(shows("b", 1).await?, Attached::TooLarge, "nor after a save");
    assert!(team.one.shows_file("a").await?);
    assert!(!team.one.shows_file("b").await?);
    Ok(())
}

/// A sent back result keeps what it showed, and the next one with the same commit does not get it.
#[tokio::test]
async fn evidence_belongs_to_the_first_result_after_it() -> Result<()> {
    let team = Team::open().await?;
    let phase = &team.phases[0];
    let first = team.start(phase).await?;
    team.one.save(&first, saving(0, "c0")).await?;
    let said = |saw| NewEvidence::said("It works", "I ran it", saw);
    team.one.attach(&first, said("first")).await?;
    let of = async || -> Result<Vec<Option<String>>> {
        let evidence = team.phase(phase).await?.evidence.into_iter();
        Ok(evidence.map(|one| one.result).collect())
    };
    assert_eq!(of().await?, [None], "nobody proposed anything yet");
    let sent_back = team.finish(&first, 1, "c0").await?;
    assert_eq!(of().await?, [Some(sent_back.clone())]);
    let no = team.decide(&sent_back, "c0", Verdict::SendBack, "Why?");
    done(no.await?);
    let next = team.resume(phase).await?;
    let accepted = team.finish(&next.worker, next.after, "c0").await?;
    assert_ne!(accepted, sent_back);
    assert_eq!(of().await?, [Some(sent_back)]);
    Ok(())
}

/// What a reopening took back is no proof of a result that comes after it, whatever its commit.
#[tokio::test]
async fn evidence_that_was_taken_back_belongs_to_no_later_result() -> Result<()> {
    let team = Team::open().await?;
    let (build, review) = (&team.phases[0], &team.phases[1]);
    let built = team.complete(build, "base", "c1").await?;
    let lost = done(
        team.one
            .start(tap(), review, "c1", &[], &[], on("codex", 1))
            .await?,
    )
    .worker;
    team.one.save(&lost, saving(0, "r1")).await?;
    let said = NewEvidence::said("It works", "I ran it", "Silence");
    assert_eq!(team.one.attach(&lost, said).await?, Attached::Done);
    team.stopped(&lost, Ending::Failed).await?;
    done(team.reopen(&built, "Ramps").await?);
    let again = team.resume(build).await?;
    let again = team.finish(&again.worker, again.after, "c2").await?;
    done(team.decide(&again, "c2", ACCEPT, "").await?);
    let next = team.resume(review).await?;
    team.finish(&next.worker, next.after, "r1").await?;
    let evidence = team.phase(review).await?.evidence;
    assert_eq!((evidence.len(), &evidence[0].result), (1, &None));
    // Nor once that one is taken back too.
    done(team.reopen(&again, "Steps").await?);
    assert_eq!(team.phase(review).await?.evidence[0].result, None);
    Ok(())
}

/// Before 56 evidence was only words, and no result said how to try it.
#[tokio::test]
async fn evidence_of_number_55_stays_and_new_one_can_show_a_file() -> Result<()> {
    evidence_stays_from("PRAGMA user_version = 55;").await
}

/// Before 55 also no yes said how often to try.
#[tokio::test]
async fn evidence_of_number_54_stays_and_new_one_can_show_a_file() -> Result<()> {
    evidence_stays_from(
        "DROP TABLE went_on; ALTER TABLE beforehand_phases DROP COLUMN review_rounds;
        ALTER TABLE beforehand DROP COLUMN tries;
        ALTER TABLE runs DROP COLUMN reason; PRAGMA user_version = 54;",
    )
    .await
}

async fn evidence_stays_from(number: &'static str) -> Result<()> {
    let team = Team::open().await?;
    let worker = team.start(&team.phases[0]).await?;
    team.one.save(&worker, saving(0, "c0")).await?;
    let said = NewEvidence::said("It works", "I ran it", "Silence");
    assert_eq!(team.one.attach(&worker, said).await?, Attached::Done);
    let before = "DROP TABLE evidence_files; ALTER TABLE evidence DROP COLUMN point;
        ALTER TABLE evidence DROP COLUMN chart; ALTER TABLE results DROP COLUMN how_to_try;";
    sqlx::raw_sql(before).execute(&team.raw).await?;
    sqlx::raw_sql(number).execute(&team.raw).await?;
    let store = Store::open(&team._dir.path().join("orchard.db")).await?;
    let evidence = async || -> Result<_> {
        let task = store.task("home", &team.task).await?.unwrap();
        Ok(task.phases.into_iter().next().unwrap().evidence)
    };
    let old = evidence().await?.remove(0);
    assert_eq!((&*old.claim, &*old.observed), ("It works", "Silence"));
    assert_eq!((old.current, &old.file, &old.chart), (true, &None, &None));
    assert_eq!(store.attach(&worker, said).await?, Attached::Done);
    let file = FileShown {
        name: "now.png".into(),
        format: "png".into(),
        hash: "abc".into(),
        size: 3,
        width: Some(1),
        height: Some(1),
    };
    let shows = NewEvidence {
        claim: "It looks good",
        file: Some(&file),
        ..NewEvidence::default()
    };
    assert_eq!(store.attach(&worker, shows).await?, Attached::Done);
    let all = evidence().await?;
    assert_eq!(all.len(), 2, "the old one was not written twice");
    assert_eq!(all[1].file.as_ref().map(|shown| &shown.file), Some(&file));
    let how = HowToTry {
        command: vec!["node".into()],
        opens: "/".into(),
        note: String::new(),
    };
    let save = saving(1, "c1");
    let how_to_try = Some(&how);
    let finished = store.finish_review(
        &worker,
        save,
        "Built",
        &[],
        None,
        None,
        &[],
        how_to_try,
        &[],
    );
    assert!(matches!(finished.await?, Finished::Proposed(_)));
    let project = store.projects("home").await?.remove(0);
    assert_eq!(project.proposed_to_try.map(|one| one.how), Some(how));
    Ok(())
}

#[tokio::test]
async fn a_result_is_accepted_for_the_commit_on_screen_or_goes_back_with_a_note() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let attach = |worker| {
        team.one
            .attach(worker, NewEvidence::said("It works", "I ran it", "Silence"))
    };
    assert_eq!(attach(&worker).await?, Attached::NothingSaved);
    team.one.save(&worker, saving(0, "c0")).await?;
    for _ in 0..2 {
        assert_eq!(attach(&worker).await?, Attached::Done);
    }
    let gaps = ["Ramps".to_string()];
    let save = saving(1, "c1");
    let finished = team.one.finish(&worker, save, "Built", &gaps, None).await?;
    let Finished::Proposed(result) = finished else {
        panic!()
    };
    let again = team.two.finish(&worker, save, "Built", &gaps, None).await?;
    assert_eq!(again, Finished::Already(result.clone()));
    assert_eq!(attach(&worker).await?, Attached::Fenced);
    let view = team.phase(build).await?;
    let evidence: Vec<_> = view
        .evidence
        .iter()
        .map(|e| (&*e.commit, e.current))
        .collect();
    assert_eq!(evidence, [("c0", false)], "it is about the earlier save");
    let blocked = Status::Blocked(Blocker::PreviousPhase);
    assert_eq!(team.statuses().await?, [Status::Result, blocked, blocked]);

    let outdated = refused(Refusal::Outdated);
    assert_eq!(team.decide(&result, "c0", ACCEPT, "").await?, outdated);
    let missing = team.decide("r99", "c1", ACCEPT, "").await?;
    assert_eq!(missing, refused(Refusal::Missing));
    let silent = team.decide(&result, "c1", Verdict::SendBack, " ").await?;
    assert_eq!(silent, refused(Refusal::NoteNeeded));
    done(
        team.decide(&result, "c1", Verdict::SendBack, "Ramps too")
            .await?,
    );
    assert_eq!(team.decide(&result, "c1", ACCEPT, "").await?, outdated);
    assert_eq!(team.statuses().await?[0], Status::Continue);
    let phase = team.phase(build).await?;
    assert_eq!(told(&phase), [("note", "Ramps too")]);
    let shown = team.view().await?.summary.phases[0].result.clone().unwrap();
    assert!(!shown.decision.unwrap().accepted);

    let next = team.resume(build).await?;
    assert_eq!((next.after, &*next.files), (2, "c1"));
    let result = team.finish(&next.worker, 2, "c2").await?;
    let wrong = Decide {
        touched: None,
        result: &result,
        commit: "c2",
        publication: 2,
        checks: &[],
        verdict: ACCEPT,
        note: "",
    };
    assert_eq!(team.one.decide(tap(), wrong).await?, outdated);
    let right = Decide {
        publication: 1,
        ..wrong
    };
    let (a, b) = tokio::try_join!(team.one.decide(tap(), right), team.two.decide(tap(), right))?;
    assert!(
        (a == Tapped::Done(())) != (b == Tapped::Done(())),
        "{a:?} {b:?}"
    );
    assert_eq!(
        team.statuses().await?,
        [Status::Done, Status::Ready, blocked]
    );
    let note = team.one.note_now(tap(), build, "One more", 1, None).await?;
    assert_eq!(note, refused(Refusal::PhaseDone));

    // The next phase starts from the accepted commit and from nothing else.
    let review = &team.phases[1];
    let start = |base, order| team.one.start(tap(), review, base, &[], &[], order);
    assert_eq!(
        start("c1", on("codex", 1)).await?,
        refused(Refusal::Outdated)
    );
    assert_eq!(
        start("c2", on("codex", 2)).await?,
        refused(Refusal::Outdated)
    );
    let handed = done(start("c2", on("claude", 1)).await?);
    assert_eq!((handed.after, &*handed.files), (0, "c2"));
    assert_eq!(
        start("c2", on("codex", 1)).await?,
        refused(Refusal::Outdated)
    );
    Ok(())
}

#[tokio::test]
async fn only_the_newest_of_two_results_for_one_commit_can_be_decided() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let accept = async |result: &str, publication| {
        let decide = Decide {
            touched: None,
            result,
            commit: "c1",
            publication,
            checks: &[],
            verdict: ACCEPT,
            note: "",
        };
        team.one.decide(tap(), decide).await
    };
    let outdated = refused(Refusal::Outdated);
    let question = team.ask(build, &asking("Louder?")).await?;
    let shown = team.question(&question).await?;
    done(
        team.one
            .answer_now(tap(), choice(&shown, Some(0), ""), None)
            .await?,
    );
    let next = team.resume(build).await?;
    let sent_back = team.finish(&next.worker, next.after, "c1").await?;
    done(
        team.decide(&sent_back, "c1", Verdict::SendBack, "Why?")
            .await?,
    );
    let next = team.resume(build).await?;
    let Progress::Saved(after) = team
        .one
        .save(&next.worker, saving(next.after, "c1"))
        .await?
    else {
        panic!("not saved")
    };
    let attached = team.one.attach(
        &next.worker,
        NewEvidence::said("It works", "I ran it", "Silence"),
    );
    assert_eq!(attached.await?, Attached::Done);
    let replaced = team.finish(&next.worker, after, "c1").await?;
    assert_eq!(accept(&sent_back, 1).await?, outdated);
    let counts = async || Ok::<_, sqlx::Error>(team.phase(build).await?.evidence[0].current);
    assert!(counts().await?);

    done(team.approve(tap(), &team.task, 1, 1, &[]).await?);
    assert!(!counts().await?, "the new approval overtook its result");
    let next = team.resume(build).await?;
    let newest = team.finish(&next.worker, next.after, "c1").await?;
    for publication in [1, 2] {
        assert_eq!(accept(&replaced, publication).await?, outdated);
    }
    // No operation opens a question beside a result. If one did, its answer would come first.
    let state = async |state| {
        sqlx::query("UPDATE requests SET state=?")
            .bind(state)
            .execute(&team.raw)
            .await
    };
    state("open").await?;
    assert_eq!(accept(&newest, 2).await?, outdated);
    state("answered").await?;
    assert_eq!(accept(&newest, 2).await?, Tapped::Done(()));

    // The next worker is told about the result that stands, and all of them have one commit.
    let start = async |earlier: &String| {
        let (review, earlier) = (&team.phases[1], std::slice::from_ref(earlier));
        let order = on("codex", 2);
        (team.one.start(tap(), review, "c1", earlier, &[], order)).await
    };
    for old in [&sent_back, &replaced] {
        assert_eq!(start(old).await?, refused(Refusal::Outdated));
    }
    done(start(&newest).await?);
    Ok(())
}

#[tokio::test]
async fn nothing_starts_before_an_approval_or_against_the_accounts_limits() -> Result<()> {
    let team = Team::open().await?;
    let new = NewTask {
        project: &team.project,
        title: "Draft",
        outcome: "",
        design: "",
        workflow: "feature",
        snapshot: "{}",
        phases: &[NewPhase {
            name: "build",
            purpose: "",
            proof: "It is quiet",
            read_only: true,
            review: false,
            part_of: None,
            parallel: false,
            shares_agent: false,
            designs: false,
            skills: &["review".into()],
        }],
        initiative: None,
        optional: &[],
        advice: &[],
    };
    let draft = done(team.one.create_task(named("draft"), new, None).await?);
    let repeated = team.two.create_task(named("draft"), new, None).await?;
    assert_eq!(repeated, Tapped::Repeat(draft.clone()));
    let nowhere = NewTask {
        project: "j99",
        ..new
    };
    let missing = team.one.create_task(tap(), nowhere, None).await?;
    assert_eq!(missing, refused(Refusal::Missing));
    let phase = &team.phases_of(&draft).await?[0];
    let early = team
        .one
        .start(tap(), phase, "base", &[], &[], on("codex", 0))
        .await?;
    let not_approved = Refusal::PhaseBlocked(Blocker::NotApproved);
    assert_eq!(early, refused(not_approved));
    let unwritten = team.approve(tap(), &draft, 2, 0, &[]).await?;
    assert_eq!(unwritten, refused(Refusal::Missing));
    done(team.approve(tap(), &draft, 1, 0, &[]).await?);

    let later = &team.phases[1];
    let start = |order| team.one.start(tap(), later, "base", &[], &[], order);
    let too_early = Refusal::PhaseBlocked(Blocker::PreviousPhase);
    assert_eq!(start(on("codex", 1)).await?, refused(too_early));

    let start = |order| team.two.start(tap(), phase, "base", &[], &[], order);
    let denied = refused(Refusal::Handoff(Blocked::Denied));
    let by_host = Order {
        policy: DENIED,
        ..on("codex", 1)
    };
    assert_eq!(start(by_host).await?, denied);
    // The Host's policy says yes. The stored decision still holds.
    set_budget(&team.one, "codex", Budget::Spent).await?;
    assert_eq!(start(on("codex", 1)).await?, denied);
    assert_eq!(start(on("nobody", 1)).await?, refused(Refusal::Missing));
    let own = Tap {
        space: "work",
        ..tap()
    };
    let elsewhere = team
        .one
        .start(own, phase, "base", &[], &[], on("codex", 1))
        .await?;
    assert_eq!(elsewhere, refused(Refusal::Missing));
    let (a, b) = tokio::try_join!(start(on("claude", 1)), start(on("claude", 1)))?;
    let started = [a, b].into_iter().filter(|t| matches!(t, Tapped::Done(_)));
    assert_eq!(started.count(), 1);
    Ok(())
}

#[tokio::test]
async fn accepting_past_a_check_that_did_not_pass_needs_the_owner_to_say_so() -> Result<()> {
    let team = Team::with_checks(&["unit", "lint"]).await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let result = team.finish(&worker, 0, "c1").await?;
    let check = |commit, name| CheckOn {
        space: "home",
        project: &team.project,
        commit,
        name,
    };
    let (unit, lint) = (check("c1", "unit"), check("c1", "lint"));
    // Other work in the project has checks of its own.
    for commit in ["c0", "c9"] {
        let task = team.new_task(&team.project).await?;
        let other = team.start(&team.phases_of(&task).await?[0]).await?;
        team.finish(&other, 0, commit).await?;
    }
    let refusal = refused(Refusal::ChecksNotPassed);
    let accept = || team.decide(&result, "c1", ACCEPT, "");
    let states = async || {
        let checks = team.phase(build).await?.checks;
        Ok::<_, sqlx::Error>(checks.iter().map(|c| c.state).collect::<Vec<_>>())
    };
    assert_eq!(states().await?, [CheckState::Waiting; 2]);
    assert_eq!(accept().await?, refusal, "none ran");

    let first = team.one.start_check(unit, build).await?.unwrap();
    // The Host restarted in the middle. The first attempt can no longer report.
    let second = team.two.start_check(unit, build).await?.unwrap();
    let end = |check, attempt, state| team.one.end_check(check, attempt, state, "out");
    assert!(!end(unit, first, CheckState::Pass).await?);
    assert!(!end(unit, second, CheckState::Running).await?, "not an end");
    assert_eq!(accept().await?, refusal, "one runs and one waits");
    assert!(end(unit, second, CheckState::Pass).await?);
    assert!(!end(unit, second, CheckState::Fail).await?, "it ended");
    assert_eq!(team.one.start_check(unit, build).await?, None, "it ran");
    assert_eq!(accept().await?, refusal, "one still waits");
    let attempt = team.one.start_check(lint, build).await?.unwrap();
    let long = format!("start{}é end", "x".repeat(40_000));
    let failed = CheckState::Fail;
    assert!(team.one.end_check(lint, attempt, failed, &long).await?);
    assert_eq!(states().await?, [CheckState::Pass, failed]);
    let output = &team.phase(build).await?.checks[1].output;
    assert!(output.ends_with("é end") && output.len() <= 16 * 1024);
    assert_eq!(accept().await?, refusal, "one failed");
    let phase = team.phase(build).await?;
    let results = [("check_changed", "pass"), ("check_changed", "fail")];
    assert_eq!(told(&phase), results);

    // Sending it back needs no flag.
    let mut second = worker.clone();
    let mut result = result;
    done(
        team.decide(&result, "c1", Verdict::SendBack, "Lint")
            .await?,
    );
    second.generation = team.resume(build).await?.worker.generation;
    team.one.lease(&second, OPEN).await?;
    result = team.finish(&second, 1, "c1").await?;
    let accept = || team.decide(&result, "c1", ACCEPT, "");
    assert_eq!(accept().await?, refusal, "the same commit, the same result");

    // Run them again. The old pass does not count while the new one is on its way.
    let stale = team.one.rerun_now(tap(), build, "c0").await?;
    assert_eq!(stale, refused(Refusal::Outdated));
    done(team.one.rerun_now(tap(), build, "c1").await?);
    assert_eq!(states().await?, [CheckState::Waiting; 2]);
    let replaced = team.one.start_check(lint, build).await?.unwrap();
    done(team.one.rerun_now(tap(), build, "c1").await?);
    let attempt = team.one.start_check(lint, build).await?.unwrap();
    assert!(!end(lint, replaced, CheckState::Pass).await?);
    assert!(end(lint, attempt, CheckState::Pass).await?);
    assert_eq!(accept().await?, refusal);
    let attempt = team.one.start_check(unit, build).await?.unwrap();
    // The override covers only what was on screen, and so does sending it back.
    let shown = async |unit, lint| {
        let mut checks = team.phase(build).await?.checks.into_iter().map(seen);
        let mut next = |state| {
            let (name, _, attempt) = checks.next().unwrap();
            (name, state, attempt)
        };
        Ok::<_, sqlx::Error>([next(unit), next(lint)])
    };
    let running = shown(CheckState::Running, CheckState::Pass).await?;
    let decide = async |request, checks: &[_], verdict| {
        let decide = Decide {
            touched: None,
            result: &result,
            commit: "c1",
            publication: 1,
            checks,
            verdict,
            note: "Hm",
        };
        team.one.decide(named(request), decide).await
    };
    let more = [&running[..], &running[..1]].concat();
    let before = shown(CheckState::Waiting, CheckState::Pass).await?;
    let mut restarted = running.clone();
    restarted[0].2 -= 1;
    for stale in [&before[..], &restarted, &running[1..], &more, &[]] {
        for verdict in [ANYWAY, Verdict::SendBack] {
            let decided = decide("stale", stale, verdict).await?;
            assert_eq!(decided, refused(Refusal::Outdated), "{stale:?}");
        }
    }
    let seen = decide("seen", &running, ACCEPT).await?;
    assert_eq!(seen, refusal, "as shown, and still not passed");
    assert!(end(unit, attempt, CheckState::Unknown).await?);
    assert_eq!(accept().await?, refusal, "nobody knows");
    let kinds = team.phase(build).await?.waiting;
    let kinds: Vec<_> = kinds.iter().map(|m| (&*m.kind, &*m.text)).collect();
    // Lint failed once and passed since. The end of `unit` that nobody knows replaces no result.
    assert_eq!(kinds, [("note", "Lint"), results[0], results[0]]);
    let held = "SELECT count(*) FROM deliveries WHERE state='held'";
    let held: i64 = sqlx::query_scalar(held).fetch_one(&team.raw).await?;
    assert_eq!(held, 0, "and it is not kept from the worker as one");
    done(team.one.rerun_now(tap(), build, "c1").await?);
    for check in [unit, lint] {
        let attempt = team.one.start_check(check, build).await?.unwrap();
        assert!(end(check, attempt, CheckState::Fail).await?);
    }
    done(team.one.rerun_now(tap(), build, "c1").await?);
    let waiting = team.phase(build).await?.waiting.len();
    let attempt = team.one.start_check(unit, build).await?.unwrap();
    let running = shown(CheckState::Running, CheckState::Waiting).await?;
    let before = shown(CheckState::Waiting, CheckState::Waiting).await?;
    let late = decide("late", &before, ANYWAY).await?;
    assert_eq!(late, refused(Refusal::Outdated), "one began since");
    let [one, other] = running.clone();
    done(decide("anyway", &[other, one], ANYWAY).await?);
    let again = decide("anyway", &running, ANYWAY).await?;
    assert!(matches!(again, Tapped::Repeat(_)), "in any order");
    let mut earlier = running.clone();
    earlier[0].2 -= 1;
    for other in [&before, &earlier] {
        let other = decide("anyway", other, ANYWAY).await?;
        assert_eq!(other, refused(Refusal::Conflict), "it showed others");
    }
    let shown = team.view().await?.summary.phases[0].result.clone().unwrap();
    assert!(shown.decision.unwrap().despite_checks);

    let loose = team.two.repair("home").await?.checks;
    let mut loose: Vec<_> = loose.iter().map(|check| &*check.commit).collect();
    loose.sort_unstable();
    assert_eq!(
        loose,
        ["c0", "c0", "c1", "c1", "c9", "c9"],
        "accepted or not"
    );
    for check in [unit, lint] {
        let attempt = match check.name {
            "unit" => attempt,
            _ => team.one.start_check(check, build).await?.unwrap(),
        };
        assert!(end(check, attempt, CheckState::Pass).await?);
    }
    let heard = team.phase(build).await?.waiting.len();
    assert_eq!(heard, waiting, "nobody works on it any more");

    // Another commit starts without results, and all passing needs no flag.
    let review = &team.phases[1];
    let started = team
        .one
        .start(tap(), review, "c1", &[], &[], on("codex", 1))
        .await?;
    let result = team.finish(&done(started).worker, 0, "c2").await?;
    assert_eq!(team.decide(&result, "c2", ACCEPT, "").await?, refusal);
    // A project can name a check that this commit never had. It reads as waiting and counts so.
    let rows = "UPDATE checks SET files='moved' WHERE files='c2'";
    sqlx::query(rows).execute(&team.raw).await?;
    let checks = team.phase(review).await?.checks;
    let checks: Vec<_> = checks.iter().map(|c| c.state).collect();
    assert_eq!(checks, [CheckState::Waiting; 2]);
    assert_eq!(team.decide(&result, "c2", ACCEPT, "").await?, refusal);
    let rows = "UPDATE checks SET files='c2' WHERE files='moved'";
    sqlx::query(rows).execute(&team.raw).await?;
    for name in ["unit", "lint"] {
        let attempt = team
            .one
            .start_check(check("c2", name), review)
            .await?
            .unwrap();
        assert!(end(check("c2", name), attempt, CheckState::Pass).await?);
    }
    done(team.decide(&result, "c2", ANYWAY, "").await?);
    let shown = team.view().await?.summary.phases[1].result.clone().unwrap();
    assert!(!shown.decision.unwrap().despite_checks, "they passed");
    Ok(())
}

#[tokio::test]
async fn a_check_result_alone_is_nothing_to_continue_for() -> Result<()> {
    let team = Team::with_checks(&["unit"]).await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    team.one.save(&worker, saving(0, "c1")).await?;
    team.stopped(&worker, Ending::Failed).await?;
    let check = CheckOn {
        space: "home",
        project: &team.project,
        commit: "c1",
        name: "unit",
    };
    let attempt = team.one.start_check(check, build).await?.unwrap();
    team.one
        .end_check(check, attempt, CheckState::Fail, "")
        .await?;
    assert_eq!(team.phase(build).await?.waiting.len(), 1);
    assert_eq!(team.statuses().await?[0], Status::Stopped);
    Ok(())
}

#[tokio::test]
async fn reopening_a_phase_sends_later_phases_back_to_its_new_commit() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, polish] = &team.phases[..] else {
        panic!()
    };
    let built = team.complete(build, "base", "c1").await?;
    let started = team
        .one
        .start(tap(), review, "c1", &[], &[], on("codex", 1))
        .await?;
    let reviewer = done(started).worker;
    let running = team.reopen(&built, "Again").await?;
    assert_eq!(running, refused(Refusal::LaterPhaseRunning));
    let reviewed = team.finish(&reviewer, 0, "r1").await?;
    done(team.decide(&reviewed, "r1", ACCEPT, "").await?);
    let polished = team.complete(polish, "r1", "p1").await?;
    assert_eq!(team.statuses().await?, [Status::Done; 3]);

    // The owner has to have seen every accepted result this takes back, and only those.
    let later = team.after(&built).await?;
    let accepted = |results| Undoes {
        results,
        ..later.undoes()
    };
    let more = [reviewed.clone(), polished.clone(), "r99".into()];
    for undoes in [&[][..], &more[..1], &more] {
        let tapped = team
            .one
            .reopen(tap(), &built, accepted(undoes), "Ramps")
            .await?;
        assert_eq!(tapped, refused(Refusal::Outdated), "{undoes:?}");
    }
    let undoes = [polished, reviewed.clone()];
    let reopen = |note| team.one.reopen(tap(), &built, accepted(&undoes), note);
    assert_eq!(reopen(" ").await?, refused(Refusal::NoteNeeded));
    done(
        team.one
            .reopen(named("again"), &built, accepted(&undoes), "Ramps")
            .await?,
    );
    let repeated = team
        .two
        .reopen(named("again"), &built, accepted(&undoes), "Ramps")
        .await?;
    assert_eq!(repeated, Tapped::Repeat(built.clone()));
    let other = team
        .two
        .reopen(named("again"), &built, Undoes::default(), "Ramps");
    assert_eq!(other.await?, refused(Refusal::Conflict));
    for undoes in [&undoes[..], &[]] {
        let twice = team
            .one
            .reopen(tap(), &built, accepted(undoes), "Ramps")
            .await?;
        assert_eq!(twice, refused(Refusal::Outdated), "it is not accepted");
    }
    let waits = Status::Blocked(Blocker::PreviousPhase);
    assert_eq!(team.statuses().await?, [Status::Continue, waits, waits]);
    assert_eq!(told(&team.phase(build).await?), [("note", "Ramps")]);
    let old = team.decide(&reviewed, "r1", ACCEPT, "").await?;
    assert_eq!(old, refused(Refusal::Outdated));

    let next = team.resume(build).await?;
    assert_eq!((next.after, &*next.files), (1, "c1"));
    let result = team.finish(&next.worker, 1, "c2").await?;
    done(team.decide(&result, "c2", ACCEPT, "").await?);
    assert_eq!(
        team.statuses().await?,
        [Status::Done, Status::Continue, waits]
    );
    let view = team.phase(review).await?;
    assert_eq!((view.save, view.base.as_deref()), (None, Some("c2")));
    assert_eq!(team.view().await?.summary.phases[1].result, None);
    // Its old save was built on c1. The next worker starts from c2 and keeps counting.
    let next = team.resume(review).await?;
    assert_eq!((next.after, &*next.files), (1, "c2"));
    let result = team.finish(&next.worker, 1, "r2").await?;
    done(team.decide(&result, "r2", ACCEPT, "").await?);
    assert_eq!(
        team.statuses().await?,
        [Status::Done, Status::Done, Status::Continue]
    );
    Ok(())
}

#[tokio::test]
async fn a_phase_reopened_after_a_new_approval_also_hears_of_the_design() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let built = team.complete(build, "base", "c1").await?;
    done(team.approve(tap(), &team.task, 1, 1, &[]).await?);
    let result = team.view().await?.summary.phases[0].result.clone();
    assert_eq!(team.statuses().await?[0], Status::Done);
    assert_eq!(result.unwrap().publication, 1);
    done(team.reopen(&built, "Again").await?);
    let phase = team.phase(build).await?;
    assert_eq!(told(&phase), [("note", "Again"), ("design", "2")]);
    assert_eq!(phase.proof, "It is quiet");

    // Publication 2 approved revision 1 again, and a new result says both.
    let next = team.resume(build).await?;
    team.finish(&next.worker, next.after, "c2").await?;
    let result = team.view().await?.summary.phases[0].result.clone();
    let result = result.unwrap();
    assert_eq!((result.publication, result.revision), (2, 1));
    Ok(())
}

#[tokio::test]
async fn a_process_is_recorded_stopped_and_its_edits_kept_before_another_follows() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let process = |group, started: &str| Process {
        group,
        started: started.into(),
    };
    let mine = process(70, "23:01");
    assert!(team.one.record_process(&worker, &mine).await?);
    assert!(team.two.record_process(&worker, &mine).await?, "a repeat");
    for other in [process(71, "23:01"), process(70, "23:02")] {
        assert!(!team.one.record_process(&worker, &other).await?);
    }
    team.one.save(&worker, saving(0, "c1")).await?;
    let loose = team.two.repair("home").await?.workers;
    assert_eq!((loose.len(), &loose[0].worker), (1, &worker));
    assert!(loose[0].active && loose[0].process.as_ref() == Some(&mine));

    let wrong = team.one.stop(tap(), build, 2).await?;
    assert_eq!(wrong, refused(Refusal::Outdated));
    let stopped = team.one.stop(named("stop"), build, 1).await?;
    assert_eq!(done(stopped), worker);
    let repeated = team.two.stop(named("stop"), build, 1).await?;
    assert_eq!(repeated, Tapped::Repeat(build.clone()));
    assert!(!team.one.record_process(&worker, &mine).await?, "do not go");
    assert!(
        team.one
            .end_run(&worker, Ending::Stopped, "By you\nnow", None)
            .await?
    );
    let late = team.one.end_run(&worker, Ending::Failed, "", None).await?;
    assert!(!late, "the first ending holds");

    let blocked = |why| refused(Refusal::Handoff(why));
    let resume = || team.resume_tap(tap(), build);
    assert_eq!(resume().await?, blocked(Blocked::NotStopped));
    let left = SetAside {
        reference: "refs/orchard/aside/1".into(),
        files: 3,
    };
    let early = team.one.set_aside(&worker, Some(&left)).await?;
    assert!(!early, "it can still write");
    assert!(team.one.confirm_stopped(&worker).await?);
    assert_eq!(resume().await?, blocked(Blocked::EditsNotKept));
    let view = team.phase(build).await?;
    assert_eq!(view.blocked, Some(Blocked::EditsNotKept));
    assert!(!team.two.repair("home").await?.workers[0].edits_kept);
    assert!(team.one.set_aside(&worker, Some(&left)).await?);
    assert!(!team.one.set_aside(&worker, None).await?, "only once");
    assert_eq!(team.two.repair("home").await?.workers, []);
    let view = team.phase(build).await?;
    assert_eq!(view.blocked, None);
    assert_eq!(view.runs[0].set_aside.as_ref(), Some(&left));
    assert_eq!(view.runs[0].detail, "By you");
    assert_eq!(team.statuses().await?[0], Status::Stopped);

    // Continue has to name exactly what the last worker left.
    let shown = Shown {
        generation: 1,
        base: "base",
        save: 1,
        set_aside: Some(&left.reference),
        earlier: &[],
        waiting: &[],
        newer: None,
        joins: None,
        design: None,
    };
    for stale in [
        Shown {
            generation: 2,
            ..shown
        },
        Shown { save: 0, ..shown },
        Shown {
            set_aside: None,
            ..shown
        },
    ] {
        let tapped = team.one.resume(tap(), build, stale, on("codex", 1)).await?;
        assert_eq!(tapped, refused(Refusal::Outdated), "{stale:?}");
    }
    let resume = |host: &'static str| team.one.resume(named(host), build, shown, on("codex", 1));
    let next = done(resume("go").await?);
    assert_eq!((next.after, &*next.files), (1, "c1"));
    assert_eq!(resume("go").await?, Tapped::Repeat(build.clone()));
    assert_eq!(resume("again").await?, refused(Refusal::Outdated));
    let runs = team.phase(build).await?.runs;
    let generations: Vec<_> = runs.iter().map(|run| run.generation).collect();
    assert_eq!(generations, [2, 1]);
    Ok(())
}

#[tokio::test]
async fn a_worker_with_its_own_logins_says_so_and_is_continued_all_the_same() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let order = Order {
        reach: Reach::OwnLogins,
        ..on("claude", 1)
    };
    let worker = done(
        team.one
            .start(tap(), build, "base", &[], &[], order)
            .await?,
    )
    .worker;
    let id = team.ask_as(&worker, 0, &asking("A?")).await?;
    team.one.confirm_stopped(&worker).await?;
    let question = team.question(&id).await?;
    done(
        team.one
            .answer_now(tap(), choice(&question, Some(0), ""), None)
            .await?,
    );
    let view = team.phase(build).await?;
    assert!(view.runs[0].own_logins);
    let waiting = ids(&view.waiting);
    let shown = Shown {
        generation: 1,
        base: "base",
        save: 1,
        set_aside: None,
        earlier: &[],
        waiting: &waiting,
        newer: None,
        joins: None,
        design: None,
    };
    let next = team.one.resume(tap(), build, shown, on("codex", 1));
    assert_eq!(done(next.await?).after, 1);
    assert!(!team.phase(build).await?.runs[0].own_logins);
    Ok(())
}

#[tokio::test]
async fn a_token_opens_one_active_worker_and_only_its_role() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let (hash, other) = ("a".repeat(64), "b".repeat(64));
    for raw in ["token", &"A".repeat(64), &"a".repeat(63)] {
        assert!(team.one.admit(&worker, raw).await.is_err(), "not a hash");
    }
    assert!(team.one.admit(&worker, &hash).await?);
    assert!(!team.one.admit(&worker, &other).await?, "one each");
    let found = team.two.admitted(&hash).await?;
    assert_eq!(found, Some((worker.clone(), Role::Phase)));
    assert_eq!(team.two.admitted(&other).await?, None);
    team.one.fence(&worker).await?;
    assert_eq!(team.two.admitted(&hash).await?, None);
    let next = team.resume(build).await?.worker;
    assert_eq!(team.two.admitted(&hash).await?, None, "not the next one's");
    assert!(!team.one.admit(&worker, &other).await?);
    assert!(team.one.admit(&next, &other).await?);
    team.one.fence(&next).await?;
    let last = team.resume(build).await?.worker;
    team.one.fence(&last).await?;
    let late = team.one.admit(&last, &"d".repeat(64)).await?;
    assert!(!late, "it was replaced before it got one");
    Ok(())
}

#[tokio::test]
async fn the_log_counts_up_and_keeps_only_so_much_of_a_line() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    let worker = team.start(build).await?;
    let (long, whole) = ("é".repeat(9000), "🌙".repeat(4000));
    let lines = [(LogKind::Said, &*whole), (LogKind::Ran, &*long)];
    assert_eq!(team.one.log(&worker, &lines).await?, 2);
    team.one.fence(&worker).await?;
    let next = team.resume(build).await?.worker;
    assert_eq!(team.two.log(&next, &[(LogKind::Problem, "Oh")]).await?, 3);
    let log = team.two.log_after("home", build, 1, 10).await?;
    let found: Vec<_> = log.iter().map(|l| (l.n, l.generation, l.kind)).collect();
    assert_eq!(found, [(2, 1, LogKind::Ran), (3, 2, LogKind::Problem)]);
    assert!(log[0].text.len() < 16_100 && log[0].text.ends_with('…'));
    let first = &team.two.log_after("home", build, 0, 1).await?[0];
    assert!((first.n, &first.text) == (1, &whole));
    assert_eq!(team.two.log_after("home", review, 0, 9).await?, []);
    assert_eq!(team.two.log_after("work", build, 0, 9).await?, []);
    Ok(())
}

#[tokio::test]
async fn an_edit_names_what_it_touches_and_what_approving_it_closes() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    assert_eq!(team.view().await?.edit, None);
    let about_goal = Asking {
        section: Some("Goal".into()),
        ..asking("Which nights?")
    };
    let id = team.ask(build, &about_goal).await?;
    let text = DESIGN.replace("Quiet", "Silent");
    done(team.one.revise(tap(), &team.task, &text, 1).await?);
    let view = team.view().await?;
    let edit = view.edit.unwrap();
    assert_eq!(
        (edit.protected.len(), &*edit.other),
        (0, &["Goal".into()][..])
    );
    assert_eq!(view.closes, std::slice::from_ref(&id));
    let question = team.question(&id).await?;
    done(
        team.one
            .answer_now(tap(), choice(&question, Some(0), ""), None)
            .await?,
    );
    let view = team.view().await?;
    assert_eq!(
        view.edit.unwrap().protected,
        ["Goal"],
        "an answer relies on it"
    );
    assert_eq!(view.closes, Vec::<String>::new());
    done(team.approve(tap(), &team.task, 2, 1, &[]).await?);
    let view = team.view().await?;
    assert_eq!((view.edit, &*view.text), (None, &*text));
    let first = team.two.revision("home", &team.task, 1).await?;
    assert_eq!(first.as_deref(), Some(DESIGN));
    Ok(())
}

/// A database that answers at once lets nothing pause, so nothing could be cut. Here each write
/// counts for a while first.
async fn slow_team() -> Result<Team> {
    let team = Team::open().await?;
    let raw = &team.raw;
    let tables = "SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'";
    for table in sqlx::query_scalar::<_, String>(tables)
        .fetch_all(raw)
        .await?
    {
        for write in ["INSERT", "UPDATE"] {
            let slow = format!(
                "CREATE TRIGGER slow_{write}_{table} AFTER {write} ON {table} BEGIN
                SELECT count(*) FROM (WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n
                LIMIT 1000) SELECT i FROM n); END"
            );
            sqlx::raw_sql(&slow).execute(raw).await?;
        }
    }
    Ok(team)
}

/// Cut each operation after every pause it makes, then repeat it as the client or worker would.
/// `work` returns true if this call did it, and false if an earlier one had.
async fn cuts(
    prepare: impl AsyncFn(&Team) -> Result<(String, Option<Worker>, String)>,
    work: impl AsyncFn(&Team, &Store, &str, Option<&Worker>, &str) -> Result<bool>,
    count: &'static str,
) -> Result<()> {
    let mut team = slow_team().await?;
    for pauses in 0usize..400 {
        // Reading the board of all earlier tasks can add pauses faster than we advance the cut.
        if pauses > 0 && pauses.is_multiple_of(20) {
            team = slow_team().await?;
        }
        let (phase, worker, about) = prepare(&team).await?;
        let rows = async || {
            sqlx::query_scalar::<_, i64>(count)
                .fetch_one(&team.raw)
                .await
        };
        let before = rows().await?;
        let first = work(&team, &team.one, &phase, worker.as_ref(), &about);
        let finished = cut_short(pauses, first).await.transpose()?;
        // This takes the write lock, so whatever was in flight has settled.
        let now = work(&team, &team.two, &phase, worker.as_ref(), &about).await?;
        assert!(finished.is_none() || !now, "done twice after {pauses}");
        assert_eq!(rows().await?, before + 1, "cut after {pauses} pauses");
        if finished.is_some() {
            assert!(pauses >= 5, "only {pauses} cuts");
            return Ok(());
        }
    }
    panic!("never finished")
}

async fn fresh_worker(team: &Team) -> Result<(String, Option<Worker>, String)> {
    let task = team.new_task(&team.project).await?;
    let phase = team.phases_of(&task).await?.remove(0);
    let worker = team.start(&phase).await?;
    Ok((phase, Some(worker), task))
}

#[tokio::test]
async fn a_crash_while_asking_or_finishing_leaves_all_or_nothing() -> Result<()> {
    // Each query counts only rows whose save, ending and fence came with them.
    cuts(
        fresh_worker,
        async |_, host, _, worker, _| {
            let worker = worker.unwrap();
            let questions = [asking("A?"), asking("B?")];
            let asked = host.ask(worker, saving(0, "c1"), &questions, OPEN);
            match asked.await? {
                Asked::New(_) => Ok(true),
                Asked::Already(_) => Ok(false),
                other => panic!("{other:?}"),
            }
        },
        "SELECT count(*) FROM requests JOIN runs USING(space,phase,generation)
        JOIN workers USING(space,phase,generation) JOIN saves USING(space,phase,generation)
        JOIN wordings ON request=id WHERE ending='asked' AND workers.state='fenced' AND place=2",
    )
    .await?;
    cuts(
        fresh_worker,
        async |_, host, _, worker, _| {
            let finished = host.finish(worker.unwrap(), saving(0, "c1"), "", &[], None);
            match finished.await? {
                Finished::Proposed(_) => Ok(true),
                Finished::Already(_) => Ok(false),
                other => panic!("{other:?}"),
            }
        },
        "SELECT count(*) FROM results JOIN runs USING(space,phase,generation)
        JOIN workers USING(space,phase,generation) JOIN saves USING(space,phase,generation)
        WHERE ending='finished' AND workers.state='fenced'",
    )
    .await
}

fn once<T: std::fmt::Debug>(tapped: Tapped<T>) -> bool {
    match tapped {
        Tapped::Done(_) => true,
        Tapped::Repeat(_) => false,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_crash_during_a_tap_leaves_the_whole_change_or_none_of_it() -> Result<()> {
    let asked = async |team: &Team| {
        let (phase, worker, _) = fresh_worker(team).await?;
        let id = team.ask_as(&worker.unwrap(), 0, &asking("A?")).await?;
        Ok((phase, None, id))
    };
    cuts(
        asked,
        async |team, host, _, _, id| {
            let question = team.question(id).await?;
            let request = format!("answer {id}");
            let answered = host.answer_now(named(&request), choice(&question, Some(0), ""), None);
            Ok(once(answered.await?))
        },
        "SELECT count(*) FROM requests r JOIN answers a ON a.request=r.id
        JOIN commands c ON c.about=r.id AND c.request='answer ' || r.id
        JOIN events e ON e.artifact=r.id AND e.kind='decision' JOIN deliveries USING(space,seq)
        WHERE r.state='answered'",
    )
    .await?;
    let approvable = async |team: &Team| {
        let (phase, worker, task) = fresh_worker(team).await?;
        Ok((phase, worker, task))
    };
    cuts(
        approvable,
        async |_, host, phase, _, task| {
            let shown = Approve {
                revision: 1,
                newest: 1,
                publication: 1,
                plan: 0,
                accepted: 0,
                closes: &[],
                stops: &[(phase.into(), 1)],
                outdates: &[],
                left_out: None,
                review: None,
                starts: None,
                drafts: None,
                optional: &[],
                rollouts: &[],
                changes: ChangesShown::default(),
            };
            let request = format!("approve {task}");
            Ok(once(host.approve(named(&request), task, shown).await?))
        },
        "SELECT count(*) FROM publications b JOIN commands c ON c.request='approve ' || b.task
        JOIN phases p ON p.task=b.task JOIN workers w ON w.phase=p.id AND w.state='fenced'
        JOIN events e ON e.artifact=b.task AND e.kind='design' JOIN deliveries d ON d.seq=e.seq
        WHERE b.number=2",
    )
    .await?;
    let finished = async |team: &Team| {
        let (phase, worker, _) = fresh_worker(team).await?;
        let result = team.finish(&worker.unwrap(), 0, "c1").await?;
        Ok((phase, None, result))
    };
    cuts(
        finished,
        async |_, host, _, _, result| {
            let decide = Decide {
                touched: None,
                result,
                commit: "c1",
                publication: 1,
                checks: &[],
                verdict: Verdict::SendBack,
                note: "Ramps",
            };
            let request = format!("decide {result}");
            Ok(once(host.decide(named(&request), decide).await?))
        },
        "SELECT count(*) FROM results r JOIN commands c ON c.request='decide ' || r.id
        JOIN deliveries d ON d.phase=r.phase JOIN events e ON e.seq=d.seq AND e.kind='note'
        WHERE r.decision='sent_back'",
    )
    .await?;
    let ended = async |team: &Team| {
        let (phase, worker, task) = fresh_worker(team).await?;
        team.one.fence(&worker.unwrap()).await?;
        Ok((phase, None, task))
    };
    cuts(
        ended,
        async |team, host, phase, _, _| {
            let shown = Shown {
                generation: 1,
                base: "base",
                save: 0,
                set_aside: None,
                earlier: &[],
                waiting: &[],
                newer: None,
                joins: None,
                design: None,
            };
            let request = format!("resume {phase}");
            let order = on("codex", 1);
            let resumed = host.resume(named(&request), phase, shown, order).await?;
            assert_eq!(team.phase(phase).await?.runs.len(), 2);
            Ok(once(resumed))
        },
        "SELECT count(*) FROM workers w JOIN runs r USING(space,phase,generation)
        JOIN commands c ON c.request='resume ' || w.phase
        WHERE w.generation=2 AND w.state='active'",
    )
    .await
}

impl Team {
    async fn set_lead(&self, project: &str, account: Option<&str>) -> Result<Option<Worker>> {
        let was = self.lead_now(project).await?;
        let was = was.as_ref().map(|(id, starts)| (&**id, *starts));
        let lead = self.lead_view(project).await?;
        let lead = lead.filter(|lead| lead.status == LeadStatus::Working);
        let working = lead.map(|lead| lead.run.unwrap().generation);
        let set = (self.one).set_lead(tap(), project, account, true, was, working);
        Ok(done(set.await?))
    }

    /// The Lead's account and whether it starts by itself, as a page would show it.
    async fn lead_now(&self, project: &str) -> Result<Option<(String, bool)>> {
        let lead = self.lead_view(project).await?;
        Ok(lead.map(|lead| (lead.account, lead.starts_itself)))
    }

    /// A task whose first worker asks this. No tap follows the question.
    async fn question_from(&self, project: &str, asking: &Asking) -> Result<String> {
        let task = self.new_task(project).await?;
        let phase = self.phases_of(&task).await?.remove(0);
        self.ask(&phase, asking).await
    }

    async fn wake(&self, project: &str) -> Result<LeadStarted> {
        let reach = Reach::HostOnly;
        self.one
            .start_lead("home", project, "empty", OPEN, reach)
            .await
    }

    /// The Lead starts for the questions that wait and reads them.
    async fn lead(&self) -> Result<Worker> {
        let LeadStarted::New(handed) = self.wake(&self.project).await? else {
            panic!("the Lead did not start")
        };
        self.one.lease(&handed.worker, OPEN).await?;
        Ok(handed.worker)
    }

    async fn stopped(&self, worker: &Worker, ending: Ending) -> Result<()> {
        self.one.end_run(worker, ending, "", None).await?;
        assert!(self.one.confirm_stopped(worker).await?);
        Ok(())
    }

    /// The owner's own view of who has a question, and why.
    async fn with(&self, request: &str) -> Result<(bool, Option<String>)> {
        let question = self.question(request).await?;
        Ok((question.with_lead, question.owner_because))
    }
}

const WITH_LEAD: (bool, Option<String>) = (true, None);

fn skipped(why: Skip) -> (bool, Option<String>) {
    (false, Some(why.words().into()))
}

#[tokio::test]
async fn a_lead_settles_a_routine_question_and_the_owner_can_replace_that() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team.ask(build, &asking("Louder?")).await?;
    assert_eq!(team.with(&id).await?, WITH_LEAD);
    let lead = team.lead().await?;
    let question = team.question(&id).await?;
    let yes = choice(&question, Some(0), "");
    let unfounded = team.one.interpret(&lead, yes, " ", OPEN).await?;
    assert_eq!(unfounded, Answered::Refused(Refused::BasisNeeded));
    let answered = team.one.interpret(&lead, yes, "Acceptance", OPEN).await?;
    let Answered::Recorded(receipt) = answered else {
        panic!("{answered:?}")
    };
    let said = (receipt.decision, &*receipt.basis, &*receipt.by);
    assert_eq!(said, (false, "Acceptance", "codex"));
    let task = team.one.task("home", &team.task).await?.unwrap();
    assert_eq!(
        task.summary.plan.goes_on,
        [],
        "only the owner's answer does that"
    );
    let again = team.two.interpret(&lead, yes, "Acceptance", OPEN).await?;
    assert_eq!(again, Answered::Already(receipt.clone()));
    let no_ = choice(&question, Some(1), "");
    let changed = team.one.interpret(&lead, no_, "Acceptance", OPEN).await?;
    assert_eq!(changed, Answered::Refused(Refused::Answered));
    let interpreted = team.question(&id).await?;
    assert_eq!(interpreted.state, State::Interpreted);
    assert_eq!(interpreted.decision, None);
    let phase = team.phase(build).await?;
    let text = "Yes\n\nBased on: Acceptance";
    assert_eq!(told(&phase), [("interpretation", text)]);

    // The owner reads that and decides otherwise. Both stay on record and reach the phase.
    let decided = done(team.one.answer_now(tap(), no_, None).await?);
    let question = team.question(&id).await?;
    assert_eq!(question.state, State::Decided);
    assert_eq!(question.interpretation, Some(receipt));
    assert_eq!(question.decision, Some(decided));
    let phase = team.phase(build).await?;
    assert_eq!(told(&phase), [("interpretation", text), ("decision", "No")]);
    assert_eq!(
        team.one.answer_now(tap(), yes, None).await?,
        no(Refused::Answered)
    );
    // The worker gets each with the option that it chose.
    let next = team.resume(build).await?.worker;
    let digest = team.one.lease(&next, OPEN).await?.unwrap().messages;
    let chosen = digest.iter().map(|line| line.chosen.as_ref().unwrap());
    let chosen: Vec<_> = chosen.map(|c| c.consequence.as_deref().unwrap()).collect();
    assert_eq!(chosen, ["Louder", "Quieter"]);
    // Handled, only the one that counts can still be read.
    team.handle_all(&next, 1).await?;
    assert_eq!(
        taken(&team.phase(build).await?),
        [("decision", "No", false)]
    );
    Ok(())
}

/// Another worker went on since and asked something else. Words about the older question reach the next
/// one, and let nobody go on while that waits.
#[tokio::test]
async fn an_older_answer_lets_no_newer_run_go_on() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    team.set_lead(&team.project, Some("codex")).await?;
    let first = team.ask(build, &asking("Louder?")).await?;
    let lead = team.lead().await?;
    let question = team.question(&first).await?;
    let yes = choice(&question, Some(0), "");
    team.one.interpret(&lead, yes, "x", OPEN).await?;
    let next = team.resume(build).await?.worker;
    team.one.lease(&next, OPEN).await?;
    team.ask_as(&next, 1, &asking("Softer?")).await?;
    team.one.confirm_stopped(&next).await?;
    let last = Receiver {
        generation: 2,
        ..ENDED
    };
    let from = team.one.projects("home").await?.remove(0).starts_from();
    let on = GoesOn {
        account: "codex",
        asks: &orchard_store::Asks::NOTHING,
        plan: 0,
        newest: 1,
        pause: PauseShown::default(),
        without: None,
        starts_from: &from,
    };
    let other = choice(&question, Some(1), "");
    let late = team.one.answer_and_go_on(tap(), &[other], last, on).await?;
    assert_eq!(late, refused(Refusal::Outdated));
    done(team.one.answer(tap(), &[other], last).await?);
    assert_eq!(team.view().await?.summary.plan.goes_on, []);
    assert!(team.one.to_start("home").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_finished_phase_is_reopened_before_its_answer_is_replaced() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team.ask(build, &asking("Louder?")).await?;
    let lead = team.lead().await?;
    let question = team.question(&id).await?;
    let yes = choice(&question, Some(0), "");
    team.one.interpret(&lead, yes, "x", OPEN).await?;
    let next = team.resume(build).await?;
    let result = team.finish(&next.worker, 1, "c2").await?;
    done(team.decide(&result, "c2", ACCEPT, "").await?);
    let other = choice(&question, Some(1), "");
    let late = team.one.answer_now(tap(), other, None).await?;
    assert_eq!(late, refused(Refusal::PhaseDone), "nobody would read it");
    done(team.reopen(&result, "I disagree").await?);
    done(team.one.answer_now(tap(), other, None).await?);
    Ok(())
}

#[tokio::test]
async fn a_lead_cannot_decide_or_permit_or_leave_its_project() -> Result<()> {
    let team = Team::open().await?;
    let elsewhere = team.new_project("Other", &[]).await?;
    for project in [&team.project, &elsewhere] {
        team.set_lead(project, Some("codex")).await?;
    }
    let mut ids = Vec::new();
    for asking in [
        Asking {
            kind: Kind::Decision,
            ..asking("A?")
        },
        Asking {
            kind: Kind::Permission,
            ..asking("B?")
        },
        Asking {
            requested_scope: Some("Network".into()),
            ..asking("C?")
        },
    ] {
        ids.push(team.question_from(&team.project, &asking).await?);
    }
    let lead = team.lead().await?;
    for id in &ids {
        let question = team.question(id).await?;
        let yes = choice(&question, Some(0), "");
        let answered = team.one.interpret(&lead, yes, "The design", OPEN).await?;
        assert_eq!(answered, Answered::Refused(Refused::OwnerDecides));
    }
    // The wording can change. What it asks for cannot, so the owner still decides.
    let calm = asking("Just a detail?").wording;
    for id in &ids {
        let moved = team.one.pass_up(&lead, id, 1, "Hm", Some(&calm)).await?;
        assert_eq!(moved, Moved::Done(2));
    }
    // Not even if the owner gives it back to the Lead.
    for id in &ids[..2] {
        let kind = team.question(id).await?.kind;
        assert_ne!(kind, Kind::Clarification);
        let ask = team.ask_lead(id, 2, on("codex", 0));
        assert_eq!(done(ask.await?), None);
        let question = team.question(id).await?;
        assert_eq!((question.kind, question.version), (kind, 3));
        let yes = choice(&question, Some(0), "");
        let answered = team.one.interpret(&lead, yes, "The design", OPEN).await?;
        assert_eq!(answered, Answered::Refused(Refused::OwnerDecides));
    }
    let question = team.question(&ids[2]).await?;
    assert_eq!(question.requested_scope.as_deref(), Some("Network"));
    assert_eq!((question.publication, question.with_lead), (1, false));

    let theirs = team.question_from(&elsewhere, &asking("D?")).await?;
    let question = team.question(&theirs).await?;
    let yes = choice(&question, Some(0), "");
    let answered = team.one.interpret(&lead, yes, "The design", OPEN).await?;
    assert_eq!(answered, Answered::Missing);
    let moved = team.one.pass_up(&lead, &theirs, 1, "", None).await?;
    assert_eq!(moved, Moved::Missing);

    // A phase's worker is not a Lead, and a Lead is not a phase's worker.
    let task = team.new_task(&elsewhere).await?;
    let worker = team.start(&team.phases_of(&task).await?[0]).await?;
    let answered = team.one.interpret(&worker, yes, "The design", OPEN).await?;
    assert_eq!(answered, Answered::Missing);
    let moved = team.one.pass_up(&worker, &theirs, 1, "", None).await?;
    assert_eq!(moved, Moved::Missing);
    let ended = team.one.finish_lead(&worker, saving(0, "x")).await?;
    assert_eq!(ended, Progress::WrongRole);
    let wrong = Asked::NotSaved(Progress::WrongRole);
    let question = [asking("E?")];
    let asked = team.one.ask(&lead, saving(0, "x"), &question, OPEN);
    assert_eq!(asked.await?, wrong);
    let finished = team
        .one
        .finish(&lead, saving(0, "x"), "", &[], None)
        .await?;
    assert_eq!(finished, Finished::NotSaved(Progress::WrongRole));
    let attached = team.one.attach(&lead, NewEvidence::default()).await?;
    assert_eq!(attached, Attached::WrongRole);
    for tapped in [
        team.one.note_now(tap(), &lead.phase, "Hi", 0, None).await?,
        team.one.rerun_now(tap(), &lead.phase, "x").await?,
    ] {
        assert_eq!(tapped, refused(Refusal::Missing));
    }
    let start = team
        .one
        .start(tap(), &lead.phase, "x", &[], &[], on("codex", 0));
    assert_eq!(start.await?, refused(Refusal::Missing));
    let hash = "c".repeat(64);
    team.one.admit(&lead, &hash).await?;
    let role = team.two.admitted(&hash).await?.unwrap().1;
    assert_eq!(role, Role::Lead);
    Ok(())
}

#[tokio::test]
async fn a_reworded_question_gets_new_responses_and_keeps_the_workers_words() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team.ask(&team.phases[0], &asking("Louder?")).await?;
    let lead = team.lead().await?;
    let old = team.question(&id).await?;
    let clear = asking("Should alerts be louder at night?").wording;
    let pass = |note, wording| team.one.pass_up(&lead, &id, 1, note, wording);
    for version in [0, 2, i64::MIN, i64::MAX] {
        let unread = team.one.pass_up(&lead, &id, version, "Unclear", None);
        assert_eq!(unread.await?, Moved::Outdated);
    }
    assert_eq!(pass("Unclear", Some(&clear)).await?, Moved::Done(2));
    assert_eq!(
        pass("Unclear", Some(&clear)).await?,
        Moved::Done(2),
        "a repeat"
    );
    assert_eq!(pass("Other", Some(&clear)).await?, Moved::Outdated);
    assert_eq!(pass("Unclear", None).await?, Moved::Outdated);
    for version in [2, i64::MIN, i64::MAX] {
        let other = team
            .one
            .pass_up(&lead, &id, version, "Unclear", Some(&clear));
        assert_eq!(other.await?, Moved::Outdated, "{version}");
    }
    let other = &old.worded.wording;
    assert_eq!(pass("Unclear", Some(other)).await?, Moved::Outdated);
    let new = team.question(&id).await?;
    assert_eq!((new.version, new.worded.number), (2, 2));
    assert!(new.worded.by_lead);
    assert_eq!(new.lead_note.as_deref(), Some("Unclear"));
    let all = team.two.wordings("home", &id).await?;
    assert_eq!(all, [old.worded.clone(), new.worded.clone()]);
    assert_eq!(
        (&old.original, new.original.as_ref()),
        (&None, Some(&all[0]))
    );
    assert!(
        all[0]
            .responses
            .iter()
            .all(|r| !all[1].responses.contains(r))
    );

    let stale = choice(&old, Some(0), "");
    assert_eq!(
        team.one.answer_now(tap(), stale, None).await?,
        no(Refused::Reworded)
    );
    let mixed = Choice {
        version: 2,
        wording: 2,
        ..stale
    };
    assert_eq!(
        team.one.answer_now(tap(), mixed, None).await?,
        no(Refused::NotOffered)
    );
    let late = team
        .one
        .interpret(&lead, choice(&new, Some(0), ""), "x", OPEN)
        .await?;
    assert_eq!(late, Answered::Refused(Refused::NotWithLead));
    let receipt = done(
        team.one
            .answer_now(tap(), choice(&new, Some(0), ""), None)
            .await?,
    );
    assert_eq!((receipt.version, receipt.wording), (2, 2));
    let phase = team.phase(&team.phases[0]).await?;
    assert_eq!(phase.waiting[0].about, clear.ask);
    assert_eq!(pass("Unclear", Some(&clear)).await?, Moved::Outdated);
    Ok(())
}

#[tokio::test]
async fn the_owner_may_answer_what_the_worker_asked_in_its_own_words() -> Result<()> {
    let clear = asking("Should alerts be louder at night?").wording;
    for option in [Some(0), None] {
        let team = Team::open().await?;
        team.set_lead(&team.project, Some("codex")).await?;
        let id = team.ask(&team.phases[0], &asking("Louder?")).await?;
        let lead = team.lead().await?;
        let old = team.question(&id).await?;
        let passed = team.one.pass_up(&lead, &id, 1, "Unclear", Some(&clear));
        assert_eq!(passed.await?, Moved::Done(2));
        let own = Choice {
            version: 2,
            ..choice(&old, option, "As it was")
        };
        for wording in [0, 3, i64::MIN, i64::MAX] {
            let unknown = team.one.answer_now(tap(), Choice { wording, ..own }, None);
            assert_eq!(unknown.await?, no(Refused::Reworded));
        }
        if option.is_some() {
            let mixed = Choice { wording: 2, ..own };
            let mixed = team.one.answer_now(tap(), mixed, None).await?;
            assert_eq!(mixed, no(Refused::NotOffered));
        }
        let receipt = done(team.one.answer_now(named("own"), own, None).await?);
        assert_eq!((receipt.version, receipt.wording), (2, 1));
        let again = team.two.answer_now(named("own"), own, None);
        assert_eq!(again.await?, Tapped::Repeat(id.clone()));
        // What stands there from before an update has to read the same, or a repeat of that tap is none.
        let what: String = sqlx::query_scalar("SELECT what FROM commands WHERE request='own'")
            .fetch_one(&team.raw)
            .await?;
        let response = own
            .response
            .map_or("null".into(), |one| format!("\"{one}\""));
        let before = format!(
            r#"[["answer","{id}",2],[1,{response},"As it was"],{{"generation":1,"working":false,"outdates":null}}]"#
        );
        assert_eq!(what, before);
        let newest = Choice { wording: 2, ..own };
        let newest = team.two.answer_now(named("own"), newest, None);
        assert_eq!(newest.await?, refused(Refusal::Conflict), "another wording");
        let other = team
            .one
            .answer_now(tap(), Choice { wording: 2, ..own }, None);
        assert_eq!(other.await?, no(Refused::Answered));
        // The next worker reads the question that was answered.
        let phase = team.phase(&team.phases[0]).await?;
        let told = phase.waiting.last().unwrap();
        assert_eq!(told.about, "Louder?");
        assert!(told.text.ends_with("As it was"), "{}", told.text);
        if option.is_some() {
            assert!(told.text.starts_with(&old.worded.wording.options[0].0));
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_lead_and_the_owner_at_once_leave_one_order_of_events() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let (mut replaced, mut first) = (0, 0);
    for round in 0..20 {
        let id = team
            .question_from(&team.project, &asking("Louder?"))
            .await?;
        let lead = team.lead().await?;
        let question = team.question(&id).await?;
        let interpret = team
            .one
            .interpret(&lead, choice(&question, Some(0), ""), "x", OPEN);
        let other = [choice(&question, Some(1), "")];
        let answer = team.two.answer(tap(), &other, ENDED);
        let (lead_said, answered) = if round % 2 == 0 {
            tokio::try_join!(interpret, answer)?
        } else {
            let (answered, lead_said) = tokio::try_join!(answer, interpret)?;
            (lead_said, answered)
        };
        // The owner always ends up with the decision.
        done(answered);
        match lead_said {
            Answered::Recorded(_) => replaced += 1,
            Answered::Refused(Refused::Answered) => first += 1,
            other => panic!("{other:?}"),
        }
        assert_eq!(team.question(&id).await?.state, State::Decided);
        team.one.finish_lead(&lead, saving(round, "notes")).await?;
        assert!(team.one.confirm_stopped(&lead).await?);
    }
    assert!(replaced > 0 && first > 0, "{replaced} {first}");
    Ok(())
}

#[tokio::test]
async fn a_question_skips_a_lead_that_may_not_start_and_says_why() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    let ask = async || {
        let id = team.question_from(project, &asking("Louder?")).await?;
        team.with(&id).await
    };
    assert_eq!(ask().await?, (false, None), "there is no Lead");
    done(
        team.one
            .set_lead(tap(), project, Some("codex"), false, None, None)
            .await?,
    );
    assert_eq!(ask().await?, skipped(Skip::NotAllowed));
    // The owner cannot switch this on for a Claude plan, and policy refuses it as well.
    done(team.one.set_balanced(tap(), "claude", true, false).await?);
    team.set_lead(project, Some("claude")).await?;
    assert_eq!(ask().await?, skipped(Skip::NotAllowed));
    let lead = team.two.projects("home").await?.remove(0).lead.unwrap();
    assert!(!lead.starts_itself);
    sqlx::query("UPDATE projects SET lead_starts_itself=1")
        .execute(&team.raw)
        .await?;
    assert_eq!(ask().await?, skipped(Skip::NotAllowed));

    team.set_lead(project, Some("codex")).await?;
    for (budget, why) in [
        (Budget::NotSet, Skip::NotAllowed),
        (Budget::Spent, Skip::Denied),
    ] {
        // A tap on the account is not one in the project.
        set_budget(&team.one, "codex", budget).await?;
        let task = team.new_task(project).await?;
        let phase = team.phases_of(&task).await?.remove(0);
        let started = team
            .one
            .start(tap(), &phase, "base", &[], &[], on("claude", 1));
        let id = team
            .ask_as(&done(started.await?).worker, 0, &asking("?"))
            .await?;
        assert_eq!(team.with(&id).await?, skipped(why), "{budget:?}");
    }
    set_budget(&team.one, "codex", Budget::NoLimit).await?;
    done(team.one.set_balanced(tap(), "codex", false, true).await?);
    assert_eq!(ask().await?, skipped(Skip::NotAllowed));
    done(team.one.set_balanced(tap(), "codex", true, false).await?);
    let task = team.new_task(project).await?;
    let worker = team.start(&team.phases_of(&task).await?[0]).await?;
    let question = [asking("?")];
    let asked = team.one.ask(&worker, saving(0, "c"), &question, DENIED);
    let id = new(asked.await?).remove(0);
    assert_eq!(team.with(&id).await?, skipped(Skip::Denied), "by the Host");
    assert_eq!(ask().await?, WITH_LEAD);

    // It can also change while a question waits.
    set_budget(&team.one, "codex", Budget::NotSet).await?;
    let woken = team.wake(project).await?;
    assert_eq!(woken, LeadStarted::Skipped(Skip::NotAllowed));
    assert_eq!(team.wake(project).await?, LeadStarted::NothingWaits);
    assert_eq!(team.two.repair("home").await?.leads, Vec::<String>::new());
    Ok(())
}

/// Decision 003: the owner's yes for the account and the one in the project both have to be there,
/// and the first one is only for the settings that the account had then.
#[tokio::test]
async fn paid_by_use_needs_a_yes_for_the_account_and_one_in_the_project() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    let claude = AccountKind::Claude;
    let know = async |id: &str, mark: Option<&str>| {
        let known = team.one.know_account("home", id, id, claude, false, mark);
        known.await
    };
    let shown = async |id: &str| {
        let all = team.two.accounts("home").await?;
        Ok::<_, sqlx::Error>(all.into_iter().find(|one| one.id == id).unwrap())
    };
    let allow = async |may: bool| {
        let shown = shown("work").await?.by_use.unwrap();
        done(team.one.set_starts(tap(), "work", may, &shown).await?);
        Ok::<_, sqlx::Error>(())
    };
    let ask = async || {
        let id = team.question_from(project, &asking("Louder?")).await?;
        team.with(&id).await
    };
    let not_allowed = skipped(Skip::NotAllowed);

    know("work", Some("a")).await?;
    set_budget(&team.one, "work", Budget::NoLimit).await?;
    team.set_lead(project, Some("work")).await?;
    let ticked = Some(("work".into(), true));
    assert_eq!(team.lead_now(project).await?, ticked);
    assert_eq!(ask().await?, not_allowed, "only the project's yes");
    // The tap of another page comes late: it was allowed and taken back since.
    let (late, before) = (tap(), shown("work").await?.by_use.unwrap());
    allow(true).await?;
    allow(false).await?;
    let old = team.two.set_starts(late, "work", true, &before).await?;
    assert_eq!(old, Refusal::Outdated.into());
    assert!(!shown("work").await?.balanced);
    // Nor does one for other settings, and the same tap again only says what it did.
    let now = shown("work").await?.by_use.unwrap();
    let mark = "b".into();
    let other = orchard_store::PaidByUse { mark, ..now };
    let old = team.one.set_starts(tap(), "work", true, &other).await?;
    assert_eq!(old, Refusal::Outdated.into());
    let first = tap();
    done(team.one.set_starts(first, "work", true, &now).await?);
    let again = team.two.set_starts(first, "work", true, &now).await?;
    assert!(matches!(again, Tapped::Repeat(_)), "{again:?}");
    let more = team.two.set_starts(first, "work", true, &other).await?;
    assert_eq!(more, Refusal::Conflict.into());
    let was = Some(("work", true));
    let without = (team.one).set_lead(tap(), project, Some("work"), false, was, None);
    done(without.await?);
    assert_eq!(ask().await?, not_allowed, "only the account's yes");
    team.set_lead(project, Some("work")).await?;
    set_budget(&team.one, "work", Budget::NotSet).await?;
    assert_eq!(ask().await?, not_allowed, "no budget");
    set_budget(&team.one, "work", Budget::NoLimit).await?;
    // The same settings at the next start change nothing.
    know("work", Some("a")).await?;
    assert_eq!(ask().await?, WITH_LEAD);

    // The Host knows it as a plan, whatever is stored.
    let task = team.new_task(project).await?;
    let worker = team.start(&team.phases_of(&task).await?[0]).await?;
    let plan = RoutePolicy {
        route: claude.route(),
        ..OPEN
    };
    let question = [asking("?")];
    let asked = (team.one).ask(&worker, saving(0, "c"), &question, plan);
    let id = new(asked.await?).remove(0);
    assert_eq!(team.with(&id).await?, not_allowed);

    // Other settings, and then a plan in its place.
    know("work", Some("b")).await?;
    assert!(!shown("work").await?.balanced);
    assert_eq!(ask().await?, not_allowed);
    allow(true).await?;
    assert_eq!(ask().await?, WITH_LEAD);
    let before = shown("work").await?.by_use.unwrap();
    know("work", None).await?;
    assert!(!shown("work").await?.balanced);
    let old = team.one.set_starts(tap(), "work", true, &before).await?;
    assert_eq!(old, Refusal::Outdated.into());
    done(team.one.set_balanced(tap(), "work", true, false).await?);
    assert_eq!(ask().await?, not_allowed, "a plan");

    // One that was taken away and comes back is as a new one. The others keep their choices.
    know("work", Some("b")).await?;
    allow(true).await?;
    team.one.forget_by_use("home", "by-use-", &["work"]).await?;
    assert_eq!(ask().await?, WITH_LEAD, "it is still there");
    let codex = shown("codex").await?;
    let before = shown("work").await?.by_use.unwrap();
    // One of these went before there were marks, and only its ID tells.
    know("by-use-old", None).await?;
    set_budget(&team.one, "by-use-old", Budget::NoLimit).await?;
    team.one.forget_by_use("home", "by-use-", &[]).await?;
    assert_eq!(shown("codex").await?, codex);
    let old = shown("by-use-old").await?;
    assert_eq!(old.budget, Budget::NotSet);
    team.one.forget_by_use("home", "by-use-", &[]).await?;
    assert_eq!(shown("by-use-old").await?, old);
    know("work", Some("b")).await?;
    let back = shown("work").await?;
    assert_eq!((back.balanced, back.budget), (false, Budget::NotSet));
    let old = team.one.set_starts(tap(), "work", true, &before).await?;
    assert_eq!(old, Refusal::Outdated.into());
    assert_eq!(ask().await?, not_allowed);

    // Data that calls a plan paid by use is put right before anything starts.
    let wrong = "UPDATE accounts SET by_use='a', balanced=1 WHERE id='claude'";
    sqlx::query(wrong).execute(&team.raw).await?;
    know("claude", None).await?;
    assert!(!shown("claude").await?.balanced);
    set_budget(&team.one, "claude", Budget::NoLimit).await?;
    team.set_lead(project, Some("claude")).await?;
    assert_eq!(
        team.lead_now(project).await?,
        Some(("claude".into(), false))
    );
    assert_eq!(ask().await?, not_allowed);
    let none = "UPDATE accounts SET kind='antigravity', by_use='a' WHERE id='claude'";
    assert!(sqlx::query(none).execute(&team.raw).await.is_err());
    Ok(())
}

#[tokio::test]
async fn a_lead_gets_every_question_and_the_owner_sees_how_many() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let mut workers = Vec::new();
    for _ in 0..13 {
        let task = team.new_task(&team.project).await?;
        workers.push(team.start(&team.phases_of(&task).await?[0]).await?);
    }
    let had = async || {
        let lead = team.two.projects("home").await?.remove(0).lead.unwrap();
        Ok::<_, sqlx::Error>(lead.had)
    };
    let last = workers.pop().unwrap();
    let mut asked = Vec::new();
    for (n, worker) in workers.iter().enumerate() {
        assert_eq!(had().await?, i64::try_from(n).unwrap());
        let id = team.ask_as(worker, 0, &asking("?")).await?;
        assert_eq!(team.with(&id).await?, WITH_LEAD, "{n}");
        asked.push(id);
    }
    team.lead().await?;
    let elsewhere = team.new_project("Other", &[]).await?;
    team.new_task(&elsewhere).await?;
    assert_eq!(had().await?, 12, "another project is not this one");
    let question = team.question(&asked[0]).await?;
    done(
        team.one
            .answer_now(tap(), choice(&question, Some(0), ""), None)
            .await?,
    );
    assert_eq!(had().await?, 0);
    let next = team.ask_as(&last, 0, &asking("?")).await?;
    assert_eq!(team.with(&next).await?, WITH_LEAD);
    assert_eq!(had().await?, 1);
    Ok(())
}

#[tokio::test]
async fn a_question_that_came_while_the_lead_was_busy_waits_for_its_turn() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    team.set_lead(project, Some("codex")).await?;
    assert_eq!(team.wake(project).await?, LeadStarted::NothingWaits);
    let ask = |text| team_question(&team, text);
    let (settled, ignored) = (ask("A?").await?, ask("B?").await?);
    let lead = team.lead().await?;
    assert_eq!(team.wake(project).await?, LeadStarted::NothingWaits);
    let late = ask("C?").await?;
    assert_eq!(team.with(&late).await?, WITH_LEAD);
    assert_eq!(team.wake(project).await?, LeadStarted::Busy);
    let reach = Reach::HostOnly;
    let denied = team.one.start_lead("home", project, "empty", DENIED, reach);
    assert_eq!(denied.await?, LeadStarted::Busy);
    assert_eq!(team.with(&settled).await?, WITH_LEAD, "it has begun");
    let question = team.question(&settled).await?;
    let yes = choice(&question, Some(0), "");
    team.one.interpret(&lead, yes, "x", OPEN).await?;
    let notes = team.one.finish_lead(&lead, saving(0, "notes")).await?;
    assert_eq!(notes, Progress::Saved(1));
    assert_eq!(team.with(&ignored).await?, skipped(Skip::NotHandled));
    assert_eq!(team.with(&late).await?, WITH_LEAD);
    assert_eq!(
        team.two.repair("home").await?.leads,
        std::slice::from_ref(project)
    );
    assert_eq!(
        team.wake(project).await?,
        LeadStarted::Busy,
        "still stopping"
    );
    assert!(team.one.confirm_stopped(&lead).await?);

    // An ordinary next run, without a review, from its own notes.
    let LeadStarted::New(next) = team.wake(project).await? else {
        panic!()
    };
    assert_eq!((next.after, &*next.files), (1, "notes"));
    let batch = team.one.lease(&next.worker, OPEN).await?.unwrap();
    let asked: Vec<_> = batch.messages.iter().map(|line| &*line.about).collect();
    assert_eq!(asked, [&*late], "nothing it no longer has to answer");
    Ok(())
}

async fn team_question(team: &Team, text: &str) -> Result<String> {
    team.question_from(&team.project, &asking(text)).await
}

#[tokio::test]
async fn a_lead_that_dies_leaves_its_questions_to_the_owner_and_stays_down() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    team.set_lead(project, Some("codex")).await?;
    let taken = team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    let waiting = team_question(&team, "B?").await?;
    team.stopped(&lead, Ending::Failed).await?;
    for id in [&taken, &waiting] {
        assert_eq!(team.with(id).await?, skipped(Skip::NotHandled));
    }
    let question = team.question(&taken).await?;
    let yes = choice(&question, Some(0), "");
    let late = team.one.interpret(&lead, yes, "x", OPEN).await?;
    assert_eq!(late, Answered::Fenced);
    let late = team.one.pass_up(&lead, &taken, 1, "", None).await?;
    assert_eq!(late, Moved::Fenced);
    let next = team_question(&team, "C?").await?;
    assert_eq!(team.with(&next).await?, skipped(Skip::Failed));
    let status = async || {
        let lead = team.two.projects("home").await?.remove(0).lead.unwrap();
        Ok::<_, sqlx::Error>((lead.status, lead.skip))
    };
    assert_eq!(status().await?, (LeadStatus::Stopped, Some(Skip::Failed)));

    // The owner's tap starts it again and gives it that question.
    let ask = |version, order| team.ask_lead(&next, version, order);
    let outdated = refused(Refusal::Outdated);
    assert_eq!(ask(2, on("codex", 0)).await?, outdated);
    assert_eq!(ask(1, on("claude", 0)).await?, outdated, "not on screen");
    let denied = Order {
        policy: DENIED,
        ..on("codex", 0)
    };
    let refusal = refused(Refusal::Handoff(Blocked::Denied));
    assert_eq!(ask(1, denied).await?, refusal);
    assert!(!team.with(&next).await?.0, "all or nothing");
    let lead = done(ask(1, on("codex", 0)).await?).unwrap().worker;
    assert_eq!(team.with(&next).await?, WITH_LEAD);
    assert_eq!(status().await?, (LeadStatus::Working, None));
    let batch = team.one.lease(&lead, OPEN).await?.unwrap();
    assert_eq!(batch.messages.len(), 1);
    // While it works, the owner can hand it one more without starting another.
    let more = team.ask_lead(&waiting, 2, on("codex", 0));
    assert_eq!(done(more.await?), None);
    assert_eq!(team.with(&waiting).await?, WITH_LEAD);

    // Nor does it come back by itself after a usage limit, even once that has reset.
    let limit = Some(1);
    let failed = Ending::Failed;
    team.one.end_run(&lead, failed, "Limit", limit).await?;
    team.one.confirm_stopped(&lead).await?;
    let paused = team_question(&team, "D?").await?;
    assert_eq!(team.with(&paused).await?, skipped(Skip::Limited));
    let order = on("codex", 0);
    let ask = team.ask_lead(&paused, 1, order);
    let lead = done(ask.await?).unwrap().worker;
    let by_itself = async || {
        let lead = team.two.projects("home").await?.remove(0).lead.unwrap();
        Ok::<_, sqlx::Error>(lead.run.unwrap().automatic)
    };
    assert!(!by_itself().await?, "the owner started it");
    // After that and a normal end it goes on by itself.
    team.one.finish_lead(&lead, saving(0, "notes")).await?;
    team.one.confirm_stopped(&lead).await?;
    let next = team_question(&team, "E?").await?;
    assert_eq!(team.with(&next).await?, WITH_LEAD);
    team.lead().await?;
    assert!(by_itself().await?);
    Ok(())
}

#[tokio::test]
async fn a_failed_lead_with_its_own_logins_starts_once_it_stopped() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team_question(&team, "A?").await?;
    let order = Order {
        reach: Reach::OwnLogins,
        ..on("codex", 0)
    };
    let ask = async || {
        let version = team.question(&id).await?.version;
        team.ask_lead(&id, version, order).await
    };
    let mut lead = done(ask().await?).unwrap().worker;
    let not = |why| refused(Refusal::Handoff(why));
    for (ending, limit) in [
        (Ending::Lost, None),
        (Ending::Failed, None),
        (Ending::Failed, Some(1)),
        (Ending::Stopped, None),
    ] {
        let last = lead.generation;
        team.one.end_run(&lead, ending, "", limit).await?;
        assert_eq!(ask().await?, not(Blocked::NotStopped));
        team.one.confirm_stopped(&lead).await?;
        let shown = LeadShown {
            generation: last + 1,
            ..LeadShown::default()
        };
        let version = team.question(&id).await?.version;
        let other = (team.one).ask_lead(tap(), &id, version, shown, "empty", order);
        assert_eq!(other.await?, refused(Refusal::Outdated), "another run");
        lead = done(ask().await?).unwrap().worker;
        assert_eq!(lead.generation, last + 1);
    }
    Ok(())
}

/// The owner accepts for an account that an end cannot be proven, and can take that back.
impl Team {
    /// Writes down that a plugin looks after this run, as an Orchard before version 76 did. Then the plugin
    /// either was told to start its agent, or it was not.
    async fn of_a_plugin(&self, worker: &Worker, plugin: &str, goes: bool) -> Result<()> {
        sqlx::query(
            "INSERT INTO plugin_runs(space,phase,generation,plugin,run,go_at)
            VALUES (?1,?2,?3,?4,?2||?3,CASE WHEN ?5 THEN ?6 END)",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .bind(plugin)
        .bind(goes)
        .bind(WENT)
        .execute(&self.raw)
        .await?;
        Ok(())
    }
}

const WENT: &str = "2026-12-23T09:00:00.000Z";

/// Nobody can ask the plugin whether its agent works on. Only the owner says it, for exactly this run.
#[tokio::test]
async fn a_run_that_a_plugin_left_keeps_its_place_until_the_owner_looked() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    let (one, two) = (&team.one, &team.two);
    let worker = team.start(build).await?;
    team.of_a_plugin(&worker, "t3", true).await?;
    let loose = async || -> Result<Option<Loose>> {
        let all = two.repair("home").await?.workers;
        Ok(all.into_iter().find(|loose| loose.worker == worker))
    };
    let run = PluginRun {
        plugin: "t3".into(),
        go_at: Some(WENT.into()),
    };
    let found = loose().await?.unwrap();
    assert_eq!((&found.plugin, &found.process), (&Some(run), &None));

    // As long as Orchard takes it for working, there is nothing to ask the owner.
    let outdated = Tapped::Refused(Refusal::Outdated);
    assert_eq!(two.left_by_plugins("home").await?, []);
    assert_eq!(one.accept_end(tap(), &worker).await?, outdated);
    one.end_run(&worker, Ending::Failed, "", None).await?;
    let left = LeftRun {
        worker: worker.clone(),
        plugin: "t3".into(),
        go_at: WENT.into(),
        account: "codex".into(),
        product: None,
        confirmed: None,
        signed_in: None,
        folder: None,
    };
    assert_eq!(two.left_by_plugins("home").await?, [left]);
    assert_eq!(two.accepted_end(&worker).await?, None);
    let blocked = |why| refused(Refusal::Handoff(why));
    let resume = || team.resume_tap(tap(), build);
    assert_eq!(resume().await?, blocked(Blocked::NotStopped));

    // It counts once, for this run and for no other one.
    let other = Worker {
        generation: worker.generation + 1,
        ..worker.clone()
    };
    assert_eq!(one.accept_end(tap(), &other).await?, outdated);
    let elsewhere = Worker {
        phase: review.clone(),
        ..worker.clone()
    };
    assert_eq!(one.accept_end(tap(), &elsewhere).await?, outdated);
    assert_eq!(two.left_by_plugins("home").await?.len(), 1);
    let first = tap();
    done(one.accept_end(first, &worker).await?);
    let again = two.accept_end(first, &worker).await?;
    assert_eq!(again, Tapped::Repeat(worker.phase.clone()));
    let conflict = two.accept_end(first, &other).await?;
    assert_eq!(conflict, Tapped::Refused(Refusal::Conflict));
    assert_eq!(two.accept_end(tap(), &worker).await?, outdated);
    assert_eq!(two.left_by_plugins("home").await?, []);
    assert!(two.accepted_end(&worker).await?.is_some());

    // Its edits are kept first, as after any other run.
    assert_eq!(resume().await?, blocked(Blocked::NotStopped));
    assert!(one.confirm_stopped(&worker).await?);
    assert_eq!(resume().await?, blocked(Blocked::EditsNotKept));
    assert!(loose().await?.is_some(), "a new Host has to look for edits");
    assert!(one.set_aside(&worker, None).await?);
    assert_eq!(loose().await?, None);
    done(resume().await?);
    Ok(())
}

/// Its result can be accepted, but the next phase would work in the same task as that agent.
#[tokio::test]
async fn no_other_phase_starts_beside_an_agent_that_a_plugin_left() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    let one = &team.one;
    let worker = team.start(build).await?;
    team.of_a_plugin(&worker, "t3", true).await?;
    let result = team.finish(&worker, 0, "c1").await?;
    done(team.decide(&result, "c1", ACCEPT, "").await?);
    let start = || one.start(tap(), review, "c1", &[], &[], on("codex", 1));
    let beside = refused(Refusal::Handoff(Blocked::OtherPhaseRuns));
    assert_eq!(start().await?, beside);
    assert_eq!(
        team.phase(review).await?.blocked,
        Some(Blocked::OtherPhaseRuns)
    );
    // The owner's word alone is not enough. The Host has to have seen it, too.
    done(one.accept_end(tap(), &worker).await?);
    assert_eq!(start().await?, beside);
    assert!(one.confirm_stopped(&worker).await?);
    done(start().await?);
    Ok(())
}

/// Which runs of plugins count for a result, and what they say together about somebody who wrote.
#[tokio::test]
async fn a_result_says_what_the_plugins_of_its_own_runs_know() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    let one = &team.one;
    let known = |wrote, plugins: &[&str]| {
        let plugins = plugins.iter().map(|id| id.to_string()).collect();
        Some(Steered { wrote, plugins })
    };
    let goes = async |worker: &Worker, plugin| team.of_a_plugin(worker, plugin, true).await;
    // What the plugin said once.
    let wrote = async |worker: &Worker, somebody: bool| {
        sqlx::query("UPDATE plugin_runs SET steered=? WHERE phase=? AND generation=?")
            .bind(somebody)
            .bind(&worker.phase)
            .bind(worker.generation)
            .execute(&team.raw)
            .await
    };
    let is_gone = async |worker: &Worker| -> Result<()> {
        assert!(one.confirm_stopped(worker).await?);
        assert!(one.set_aside(worker, None).await?);
        Ok(())
    };
    let fails = async |worker: &Worker| -> Result<()> {
        one.end_run(worker, Ending::Failed, "", None).await?;
        is_gone(worker).await
    };
    let says = async |result: &str| -> Result<Option<Steered>> {
        let results = team.view().await?.summary.phases.into_iter();
        let mut results = results.filter_map(|phase| phase.result);
        Ok(results.find(|one| one.id == result).unwrap().steered)
    };

    let worker = team.start(build).await?;
    goes(&worker, "t3").await?;
    let first = team.finish(&worker, 0, "c1").await?;
    assert_eq!(says(&first).await?, known(Wrote::Unknown, &["t3"]));
    wrote(&worker, false).await?;
    is_gone(&worker).await?;
    assert_eq!(says(&first).await?, None);

    // The next run is no part of the result that was sent back.
    done(
        team.decide(&first, "c1", Verdict::SendBack, "Ramps")
            .await?,
    );
    let worker = team.resume(build).await?.worker;
    goes(&worker, "t3").await?;
    wrote(&worker, true).await?;
    assert_eq!(says(&first).await?, None);
    fails(&worker).await?;

    // An unknown run after a certain one takes nothing back, and one before it adds nothing.
    let worker = team.resume(build).await?.worker;
    goes(&worker, "omnigent").await?;
    fails(&worker).await?;
    let worker = team.resume(build).await?.worker;
    goes(&worker, "third").await?;
    wrote(&worker, true).await?;
    let second = team.finish(&worker, 1, "c2").await?;
    is_gone(&worker).await?;
    assert_eq!(says(&second).await?, known(Wrote::Yes, &["t3", "third"]));
    done(team.decide(&second, "c2", ACCEPT, "").await?);

    // What cannot be known names each plugin once.
    let started = one.start(tap(), review, "c2", &[], &[], on("codex", 1));
    let mut worker = done(started.await?).worker;
    for plugin in ["omnigent", "t3", "t3"] {
        goes(&worker, plugin).await?;
        fails(&worker).await?;
        worker = team.resume(review).await?.worker;
    }
    // This one never told its agent to go, so there was none to write to.
    team.of_a_plugin(&worker, "other", false).await?;
    fails(&worker).await?;
    worker = team.resume(review).await?.worker;
    let reviewed = team.finish(&worker, 0, "r1").await?;
    let unknown = known(Wrote::Unknown, &["omnigent", "t3"]);
    assert_eq!(says(&reviewed).await?, unknown);
    done(team.decide(&reviewed, "r1", ACCEPT, "").await?);

    // After a reopening the later phase begins anew. The reopened one goes on.
    done(team.reopen(&second, "Again").await?);
    let worker = team.resume(build).await?.worker;
    let third = team.finish(&worker, 2, "c3").await?;
    assert_eq!(says(&third).await?, known(Wrote::Yes, &["t3", "third"]));
    done(team.decide(&third, "c3", ACCEPT, "").await?);
    let worker = team.resume(review).await?.worker;
    let anew = team.finish(&worker, 1, "r2").await?;
    assert_eq!(says(&anew).await?, None);
    Ok(())
}

/// The version before knew no plugins.
#[tokio::test]
async fn a_run_from_before_plugins_is_one_of_orchards_own() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let process = Process {
        group: 7,
        started: "23:01".into(),
    };
    assert!(team.one.record_process(&worker, &process).await?);
    let loose = team.two.repair("home").await?.workers;
    let made = "SELECT group_concat(sql, char(10) ORDER BY name) FROM sqlite_master";
    let now: String = sqlx::query_scalar(made).fetch_one(&team.raw).await?;
    let before = "DROP VIEW ran_on; DROP VIEW unsettled; DROP TABLE covered_runs; DROP TABLE accepted_risks; DROP TABLE unproven_ends; DROP TABLE plugin_runs; DROP TABLE taken_back; DROP TABLE plugin_accounts; DROP TABLE plugins; PRAGMA user_version = 4;";
    sqlx::raw_sql(before).execute(&team.raw).await?;

    let store = Store::open(&team._dir.path().join("orchard.db")).await?;
    let upgraded: String = sqlx::query_scalar(made).fetch_one(&team.raw).await?;
    assert_eq!(upgraded, now);
    assert_eq!(store.repair("home").await?.workers, loose);
    assert_eq!(loose[0].process.as_ref(), Some(&process));
    assert_eq!(loose[0].plugin, None);
    store.end_run(&worker, Ending::Stopped, "", None).await?;
    store.confirm_stopped(&worker).await?;
    let view = team.phase(build).await?;
    assert_eq!(view.blocked, Some(Blocked::EditsNotKept), "it was let go");
    Ok(())
}

#[tokio::test]
async fn no_lead_follows_one_of_a_plugin_before_its_edits_are_kept() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    team.of_a_plugin(&lead, "t3", true).await?;
    team_question(&team, "B?").await?;
    team.one.finish_lead(&lead, saving(0, "notes")).await?;
    team.one.confirm_stopped(&lead).await?;
    assert_eq!(team.wake(&team.project).await?, LeadStarted::Busy);
    team.one.set_aside(&lead, None).await?;
    let next = team.wake(&team.project).await?;
    assert!(matches!(next, LeadStarted::New(_)), "{next:?}");
    Ok(())
}

/// The Lead, a thread or a phase, each with one run.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Whose {
    Lead,
    Thread,
    Phase,
}

/// How far its run got before the owner stopped it.
#[derive(Clone, Copy, Debug)]
enum Got {
    NoAgent,
    Process,
    /// The plugin has it, and was not told to go.
    Plugin,
    PluginGoes,
}

impl Team {
    async fn began(&self, whose: Whose) -> Result<Worker> {
        let one = &self.one;
        Ok(match whose {
            Whose::Lead => {
                self.set_lead(&self.project, Some("codex")).await?;
                let shown = TalkShown::default();
                let order = on("codex", 0);
                let wrote = one.write_to_lead(
                    tap(),
                    &self.project,
                    Some("One".into()),
                    shown,
                    "empty",
                    order,
                );
                done(wrote.await?).unwrap().worker
            }
            Whose::Thread => {
                let started = one.start_thread(tap(), "One", None, "empty", on("codex", 0));
                done(started.await?).1.worker
            }
            Whose::Phase => self.start(&self.phases[0]).await?,
        })
    }

    /// Whether the page is told that Orchard still cleans up, if it is told, and the last run.
    async fn cleans_up(&self, whose: Whose) -> Result<(Option<bool>, RunView)> {
        Ok(match whose {
            Whose::Lead => {
                let lead = self.lead_view(&self.project).await?.unwrap();
                (Some(lead.is_ending), lead.run.unwrap())
            }
            Whose::Thread => {
                let thread = self.two.threads("home").await?.remove(0);
                (Some(thread.is_ending), thread.run)
            }
            Whose::Phase => (None, self.phase(&self.phases[0]).await?.runs.remove(0)),
        })
    }

    /// The owner's next tap that would start one, with what the page shows.
    async fn follows(&self, whose: Whose, account: &str) -> Result<Option<Blocked>> {
        let tapped = match whose {
            Whose::Lead => {
                let lead = self.lead_view(&self.project).await?.unwrap();
                let talk = self.two.talk_before("home", &self.project, None, 50);
                let last = talk.await?.pop().unwrap();
                let shown = TalkShown {
                    generation: lead.run.unwrap().generation,
                    newest: last.seq,
                    mark: last.marks.last().map_or(0, |mark| mark.number),
                    ..TalkShown::default()
                };
                let (says, order) = (Some("Two".into()), on(account, 0));
                let wrote =
                    (self.one).write_to_lead(tap(), &self.project, says, shown, "empty", order);
                wrote.await?
            }
            Whose::Thread => {
                let thread = self.two.threads("home").await?.remove(0);
                let shown = TalkShown {
                    generation: thread.run.generation,
                    newest: thread.newest,
                    ..TalkShown::default()
                };
                let finds = Finds {
                    base: "empty",
                    reads: None,
                };
                let (id, order) = (&thread.id, on(account, 0));
                let wrote = (self.one).write_in_thread(tap(), id, Some("Two"), shown, finds, order);
                wrote.await?
            }
            Whose::Phase => match self.resume_tap(tap(), &self.phases[0]).await? {
                Tapped::Refused(refusal) => Tapped::Refused(refusal),
                other => Tapped::Done(Some(done(other))),
            },
        };
        Ok(match tapped {
            Tapped::Refused(Refusal::Handoff(why)) => Some(why),
            other => {
                assert_eq!(done(other).unwrap().worker.generation, 2);
                None
            }
        })
    }
}

/// From the owner's stop on, the page hears that no other run can follow, until one really can.
#[tokio::test]
async fn whoever_is_stopped_is_shown_as_ending_until_another_run_can_follow() -> Result<()> {
    for whose in [Whose::Lead, Whose::Thread, Whose::Phase] {
        for got in [Got::NoAgent, Got::Process, Got::Plugin, Got::PluginGoes] {
            let case = format!("{whose:?}, {got:?}");
            let team = Team::open().await?;
            let one = &team.one;
            let worker = team.began(whose).await?;
            let let_go = matches!(got, Got::Process | Got::PluginGoes);
            if matches!(got, Got::Process) {
                let process = Process {
                    group: 7,
                    started: "23:01".into(),
                };
                assert!(one.record_process(&worker, &process).await?);
            }
            if matches!(got, Got::Plugin | Got::PluginGoes) {
                team.of_a_plugin(&worker, "t3", let_go).await?;
            }
            let is_told = |ending| (whose != Whose::Phase).then_some(ending);
            let (told, run) = team.cleans_up(whose).await?;
            assert_eq!((told, run.settled), (is_told(false), false), "{case}");

            // It is only cut off. Its run has no end yet, and what it had started works on.
            done(one.stop(tap(), &worker.phase, 1).await?);
            let (told, run) = team.cleans_up(whose).await?;
            assert_eq!((told, run.settled), (is_told(true), false), "{case}");
            assert_eq!(run.ended_at, None, "{case}");
            // The next worker of a phase may follow one that never had an agent at once.
            let waits = whose != Whose::Phase || let_go;
            if waits {
                let why = team.follows(whose, "codex").await?;
                assert_eq!(why, Some(Blocked::NotStopped), "{case}");
            }

            one.end_run(&worker, Ending::Stopped, "", None).await?;
            let (told, run) = team.cleans_up(whose).await?;
            assert_eq!((told, run.settled), (is_told(true), false), "{case}");
            assert!(run.ended_at.is_some(), "{case}");
            if waits {
                let why = team.follows(whose, "codex").await?;
                assert_eq!(why, Some(Blocked::NotStopped), "{case}");
            }

            // Nothing of it is left. Only one that had an agent can have left edits.
            assert!(one.confirm_stopped(&worker).await?);
            let (told, run) = team.cleans_up(whose).await?;
            assert_eq!((told, run.settled), (is_told(let_go), !let_go), "{case}");
            if let_go {
                let why = match whose {
                    Whose::Phase => Blocked::EditsNotKept,
                    Whose::Lead | Whose::Thread => Blocked::NotStopped,
                };
                assert_eq!(team.follows(whose, "codex").await?, Some(why), "{case}");
                assert!(one.set_aside(&worker, None).await?);
                let (told, run) = team.cleans_up(whose).await?;
                assert_eq!((told, run.settled), (is_told(false), true), "{case}");
            }
            assert_eq!(team.follows(whose, "codex").await?, None, "{case}");
            let (told, _) = team.cleans_up(whose).await?;
            assert_eq!(told, is_told(false), "{case}: the next one works");
        }
    }
    Ok(())
}

/// Another account cuts the Lead off without a stop of the owner.
#[tokio::test]
async fn a_lead_whose_account_was_changed_is_shown_as_ending() -> Result<()> {
    let team = Team::open().await?;
    let worker = team.began(Whose::Lead).await?;
    let cut_off = team.set_lead(&team.project, Some("claude")).await;
    assert_eq!(cut_off?, Some(worker.clone()));
    let (told, run) = team.cleans_up(Whose::Lead).await?;
    assert_eq!((told, run.ended_at), (Some(true), None));
    let why = team.follows(Whose::Lead, "claude").await?;
    assert_eq!(why, Some(Blocked::NotStopped));
    team.stopped(&worker, Ending::Stopped).await?;
    let (told, _) = team.cleans_up(Whose::Lead).await?;
    assert_eq!(told, Some(false));
    assert_eq!(team.follows(Whose::Lead, "claude").await?, None);
    Ok(())
}

/// The owner looked for its agent and said that it is over. That is no yes to a start without them.
#[tokio::test]
async fn no_lead_starts_itself_after_an_end_that_nobody_proved() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    team.of_a_plugin(&lead, "t3", true).await?;
    team_question(&team, "B?").await?;
    team.one.finish_lead(&lead, saving(0, "notes")).await?;
    done(team.one.accept_end(tap(), &lead).await?);
    team.one.confirm_stopped(&lead).await?;
    team.one.set_aside(&lead, None).await?;
    let next = team.wake(&team.project).await?;
    assert_eq!(next, LeadStarted::Skipped(Skip::Unproven));
    Ok(())
}

#[tokio::test]
async fn a_plugin_that_was_never_told_to_go_ran_nothing() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    team.of_a_plugin(&worker, "t3", false).await?;
    done(team.one.stop(tap(), build, 1).await?);
    team.one.end_run(&worker, Ending::Stopped, "", None).await?;
    assert_eq!(team.two.left_by_plugins("home").await?, []);
    let asked = team.one.accept_end(tap(), &worker).await?;
    assert_eq!(asked, Tapped::Refused(Refusal::Outdated), "there is none");
    assert!(team.one.confirm_stopped(&worker).await?);
    assert_eq!(team.two.repair("home").await?.workers, []);
    done(team.resume_tap(tap(), build).await?);
    Ok(())
}

#[tokio::test]
async fn a_lead_starts_by_itself_only_after_an_end_that_is_accounted_for() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    team.set_lead(project, Some("codex")).await?;
    team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    let process = Process {
        group: 7,
        started: "23:01".into(),
    };
    assert!(team.one.record_process(&lead, &process).await?);
    let waiting = team_question(&team, "B?").await?;
    team.one.finish_lead(&lead, saving(0, "notes")).await?;
    team.one.confirm_stopped(&lead).await?;
    assert_eq!(team.wake(project).await?, LeadStarted::Busy, "edits left");
    team.one.set_aside(&lead, None).await?;
    // Its account ran out while the question waited, and the owner's tap gives a full turn.
    sqlx::query("UPDATE requests SET lead_deadline=unixepoch()+30")
        .execute(&team.raw)
        .await?;
    let order = on("codex", 0);
    let ask = team.ask_lead(&waiting, 1, order);
    let lead = done(ask.await?).unwrap().worker;
    let left = "SELECT max(lead_deadline) - unixepoch() FROM requests";
    let left: i64 = sqlx::query_scalar(left).fetch_one(&team.raw).await?;
    assert!(left > 800, "{left}");
    team.one.lease(&lead, OPEN).await?;

    // The owner stopped it. What its process reports afterwards does not change that.
    done(team.one.stop(tap(), &lead.phase, lead.generation).await?);
    let late = team.one.end_run(&lead, Ending::Failed, "Limit", Some(1));
    assert!(late.await?);
    team.one.confirm_stopped(&lead).await?;
    let next = team_question(&team, "C?").await?;
    assert_eq!(team.with(&next).await?, skipped(Skip::Failed));

    // Another account has not failed.
    let other = AccountKind::Antigravity;
    team.one
        .save_account("home", "other", "other", other)
        .await?;
    set_budget(&team.one, "other", Budget::Left).await?;
    done(team.one.set_balanced(tap(), "other", true, false).await?);
    team.set_lead(project, Some("other")).await?;
    let id = team_question(&team, "D?").await?;
    assert_eq!(team.with(&id).await?, WITH_LEAD);
    Ok(())
}

#[tokio::test]
async fn an_overdue_question_moves_up_and_the_lead_that_had_it_is_stopped() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    assert_eq!(team.one.hand_up_overdue("home").await?, []);
    let minutes = "SELECT (lead_deadline - unixepoch() + 59) / 60 FROM requests";
    let left: i64 = sqlx::query_scalar(minutes).fetch_one(&team.raw).await?;
    assert_eq!(left, 15);
    sqlx::query("UPDATE requests SET lead_deadline=unixepoch()")
        .execute(&team.raw)
        .await?;
    let late = team_question(&team, "B?").await?;
    assert_eq!(
        team.two.repair("home").await?.overdue,
        std::slice::from_ref(&id)
    );
    assert_eq!(team.one.hand_up_overdue("work").await?, []);
    // Trying to start a Lead finds that too. The one it was with is still named to be stopped.
    assert_eq!(team.wake(&team.project).await?, LeadStarted::Busy);
    assert_eq!(team.with(&id).await?, skipped(Skip::TooLate));
    for _ in 0..2 {
        assert_eq!(
            team.one.hand_up_overdue("home").await?,
            std::slice::from_ref(&lead)
        );
    }
    assert_eq!(team.with(&id).await?, skipped(Skip::TooLate));
    assert_eq!(team.with(&late).await?, WITH_LEAD);
    let question = team.question(&id).await?;
    assert_eq!(question.version, 2, "the owner has it now");
    let answered = team
        .one
        .interpret(&lead, choice(&question, Some(0), ""), "x", OPEN);
    assert_eq!(answered.await?, Answered::Fenced);

    // The next Lead keeps its questions when the end of the first one is recorded late.
    assert!(team.one.confirm_stopped(&lead).await?);
    let order = on("codex", 0);
    let ask = team.ask_lead(&late, 1, order);
    assert_eq!(done(ask.await?).unwrap().worker.generation, 2);
    assert_eq!(team.one.hand_up_overdue("home").await?, [], "replaced");
    assert!(team.one.end_run(&lead, Ending::Lost, "", None).await?);
    assert_eq!(team.with(&late).await?, WITH_LEAD);

    // One it never took moves up as well, and nobody has to stop for that.
    let untaken = Team::open().await?;
    untaken.set_lead(&untaken.project, Some("codex")).await?;
    let id = team_question(&untaken, "A?").await?;
    sqlx::query("UPDATE requests SET lead_deadline=unixepoch()")
        .execute(&untaken.raw)
        .await?;
    assert_eq!(untaken.one.hand_up_overdue("home").await?, []);
    assert_eq!(untaken.with(&id).await?, skipped(Skip::TooLate));
    let taken = team_question(&untaken, "B?").await?;
    let lead = untaken.lead().await?;
    let id = team_question(&untaken, "C?").await?;
    sqlx::query("UPDATE requests SET lead_deadline=unixepoch() WHERE id=?")
        .bind(&id)
        .execute(&untaken.raw)
        .await?;
    assert_eq!(untaken.one.hand_up_overdue("home").await?, []);
    assert_eq!(untaken.with(&id).await?, skipped(Skip::TooLate));
    assert_eq!(untaken.with(&taken).await?, WITH_LEAD);
    let notes = untaken.one.finish_lead(&lead, saving(0, "notes")).await?;
    assert_eq!(notes, Progress::Saved(1), "it goes on with the other");
    Ok(())
}

#[tokio::test]
async fn a_question_that_an_approval_closed_no_longer_waits_for_the_lead() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team.ask(&team.phases[0], &asking("Louder?")).await?;
    assert_eq!(team.with(&id).await?, WITH_LEAD);
    done(team.approve(tap(), &team.task, 1, 1, &[(id, 1)]).await?);
    let woken = team.wake(&team.project).await?;
    assert_eq!(woken, LeadStarted::NothingWaits);
    let loose = team.two.repair("home").await?;
    assert_eq!((loose.leads, loose.overdue), (vec![], vec![]));
    Ok(())
}

#[tokio::test]
async fn the_owner_can_take_a_question_over_and_turn_the_lead_off() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    team.set_lead(project, Some("codex")).await?;
    let (first, second) = (
        team_question(&team, "A?").await?,
        team_question(&team, "B?").await?,
    );
    let lead = team.lead().await?;
    let outdated = refused(Refusal::Outdated);
    assert_eq!(team.one.take(tap(), &first, 2).await?, outdated);
    done(team.one.take(tap(), &first, 1).await?);
    for version in [1, 2] {
        let again = team.one.take(tap(), &first, version).await?;
        assert_eq!(again, outdated, "the owner has it");
    }
    assert_eq!(team.with(&first).await?, (false, None));
    let question = team.question(&first).await?;
    let late = team
        .one
        .interpret(&lead, choice(&question, Some(0), ""), "x", OPEN);
    assert_eq!(late.await?, Answered::Refused(Refused::NotWithLead));

    done(
        team.one
            .answer_now(tap(), choice(&question, Some(0), ""), None)
            .await?,
    );
    let ask = |id, version| {
        let order = on("codex", 0);
        team.ask_lead(id, version, order)
    };
    let answered = ask(&first, 2).await?;
    assert_eq!(answered, refused(Refusal::Outdated), "it is answered");
    // The Lead has this one already, so it does not get it twice.
    assert_eq!(done(ask(&second, 1).await?), None);
    let batch = team.one.lease(&lead, OPEN).await?.unwrap();
    assert_eq!(batch.ids.len(), 2);
    let settled = team.question(&second).await?;
    let yes = choice(&settled, Some(0), "");
    let third = team_question(&team, "C?").await?;
    team.one.interpret(&lead, yes, "x", OPEN).await?;
    assert_eq!(team.one.take(tap(), &second, 1).await?, outdated);
    let second = third;

    // Setting the same account again changes nothing for a running Lead.
    assert_eq!(team.set_lead(project, Some("codex")).await?, None);
    assert_eq!(team.with(&second).await?, WITH_LEAD);
    assert_eq!(team.set_lead(project, None).await?, Some(lead.clone()));
    assert_eq!(team.with(&second).await?, skipped(Skip::TurnedOff));
    let ask = |order| team.ask_lead(&second, 1, order);
    assert_eq!(ask(on("codex", 0)).await?, refused(Refusal::NoLead));
    let found = team.two.projects("home").await?.remove(0);
    assert_eq!(found.lead, None);
    let missing = team
        .one
        .set_lead(tap(), project, Some("nobody"), true, None, None)
        .await?;
    assert_eq!(missing, refused(Refusal::Missing));
    Ok(())
}

#[tokio::test]
async fn the_feed_names_what_changed_and_nothing_from_another_space() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    team.two
        .save_account("work", "codex", "x", AccountKind::Codex)
        .await?;
    let mut cursor = team.two.changes("home", None).await?;
    assert!(cursor.everything);
    let mut changed = async |after: Option<i64>| {
        let changes = team
            .two
            .changes("home", after.or(Some(cursor.cursor)))
            .await?;
        cursor = changes.clone();
        Ok::<_, sqlx::Error>((changes.everything, changes.tasks, changes.projects))
    };
    let nothing = || (false, vec![], vec![]);
    let the_task = || (false, vec![team.task.clone()], vec![]);
    let lost = team.two.changes("nobody", Some(-1)).await?;
    assert!(
        lost.everything,
        "no such place, even where nothing happened"
    );
    assert_eq!(changed(None).await?, nothing());
    for lost in [-1, 1_000_000] {
        assert!(changed(Some(lost)).await?.0, "{lost}");
    }
    let both = (false, vec![team.task.clone()], vec![team.project.clone()]);
    let worker = team.start(build).await?;
    assert_eq!(changed(None).await?, both);
    let usage = async || Ok::<_, sqlx::Error>(team.two.projects("home").await?.remove(0).usage);
    assert_eq!(usage().await?.limits.running, [team.task.clone()].into());
    for step in 0..7 {
        match step {
            0 => _ = team.one.log(&worker, &[(LogKind::Said, "x")]).await?,
            1 => _ = team.one.save(&worker, saving(0, "c1")).await?,
            2 => {
                _ = team
                    .one
                    .attach(&worker, NewEvidence::said("a", "b", "c"))
                    .await?
            }
            3 => done(team.one.note_now(tap(), build, "Hi", 1, None).await?),
            4 => _ = team.one.lease(&worker, OPEN).await?,
            5 => _ = done(team.one.revise(tap(), &team.task, "x", 1).await?),
            _ => _ = team.ask_as(&worker, 1, &asking("A?")).await?,
        }
        assert_eq!(changed(None).await?, the_task(), "step {step}");
    }
    assert!(team.one.confirm_stopped(&worker).await?);
    assert_eq!(changed(None).await?, both);
    let after = usage().await?;
    assert!(after.limits.running.is_empty());
    assert_eq!(after.ended, 1);
    let set = team
        .one
        .set_lead(tap(), &team.project, Some("codex"), true, None, None);
    done(set.await?);
    let the_project = (false, vec![], vec![team.project.clone()]);
    assert_eq!(changed(None).await?, the_project);
    let id = team.view().await?.closes.remove(0);
    let order = on("codex", 0);
    done(team.ask_lead(&id, 1, order).await?);
    assert_eq!(changed(None).await?, both);
    set_budget(&team.one, "codex", Budget::Spent).await?;
    assert!(changed(None).await?.0, "an account belongs to everything");
    team.two
        .save_account("work", "codex", "y", AccountKind::Codex)
        .await?;
    assert_eq!(changed(None).await?, nothing());
    Ok(())
}

#[tokio::test]
async fn reads_show_one_space_and_a_restarted_host_finds_what_is_loose() -> Result<()> {
    let team = Team::with_checks(&["unit"]).await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let id = team.ask_as(&worker, 0, &asking("A?")).await?;
    let store = &team.two;
    let accounts = store.accounts("home").await?;
    assert_eq!(accounts.len(), 2);
    let kind = AccountKind::Codex;
    team.one
        .save_account("home", "codex", "codex", kind)
        .await?;
    assert_eq!(store.accounts("home").await?, accounts, "a restart");
    assert_eq!(store.projects("home").await?[0].open_tasks, 1);
    let tasks = store.tasks("home").await?;
    assert_eq!(tasks, [team.view().await?.summary]);
    assert_eq!(tasks[0].requests[0].id, id);
    assert_eq!(tasks[0].requests[0].account, "codex");

    let repair = store.repair("home").await?;
    let checks: Vec<_> = repair
        .checks
        .iter()
        .map(|c| (&*c.commit, &*c.name))
        .collect();
    let commit = format!("{build}-0");
    assert_eq!(checks, [(&*commit, "unit")]);
    assert_eq!(repair.branches, [(build.clone(), commit)]);
    assert_eq!(repair.workers.len(), 1);
    let loose = &repair.workers[0];
    assert!(!loose.active && !loose.stopped && loose.ended);

    assert_eq!(store.accounts("work").await?, []);
    assert_eq!(store.projects("work").await?, []);
    assert_eq!(store.tasks("work").await?, []);
    assert_eq!(store.task("work", &team.task).await?, None);
    assert_eq!(store.request("work", &id).await?, None);
    assert_eq!(store.wordings("work", &id).await?, []);
    assert_eq!(store.revision("work", &team.task, 1).await?, None);
    assert_eq!(store.place("work", build).await?, None);
    assert_eq!(store.repair("work").await?, Default::default());
    Ok(())
}

/// A phase whose worker proposed `files` after the Lead's answer to its question.
async fn proposed_after_an_interpretation(team: &Team, files: &str) -> Result<(String, String)> {
    let build = &team.phases[0];
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team.ask(build, &asking("Louder?")).await?;
    let lead = team.lead().await?;
    let question = team.question(&id).await?;
    let yes = choice(&question, Some(0), "");
    team.one.interpret(&lead, yes, "Acceptance", OPEN).await?;
    let next = team.resume(build).await?.worker;
    let handled = &team.one.lease(&next, OPEN).await?.unwrap().ids;
    let saving = Saving {
        handled,
        ..saving(1, files)
    };
    match team.one.finish(&next, saving, "", &[], None).await? {
        Finished::Proposed(result) => Ok((id, result)),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn what_the_owner_says_outdates_a_result_that_nobody_decided() -> Result<()> {
    for correction in [true, false] {
        let team = Team::open().await?;
        let build = &team.phases[0];
        let (id, result) = proposed_after_an_interpretation(&team, "loud").await?;
        assert_eq!(team.statuses().await?[0], Status::Result);
        let task = team.new_task(&team.project).await?;
        let other = &team.phases_of(&task).await?[0];
        let other = team.finish(&team.start(other).await?, 0, "other").await?;
        let message = if correction {
            let question = team.question(&id).await?;
            let no = choice(&question, Some(1), "");
            done(team.two.answer_now(tap(), no, Some(&result)).await?);
            ("decision", "No")
        } else {
            let note = team
                .two
                .note_now(tap(), build, "Hold off", 1, Some(&result));
            done(note.await?);
            ("note", "Hold off")
        };
        assert_eq!(told(&team.phase(build).await?), [message]);
        let shown = team.view().await?.summary.phases.remove(0);
        assert_eq!((shown.status, shown.result), (Status::Continue, None));
        let untouched = team.decide(&other, "other", ACCEPT, "").await?;
        assert_eq!(untouched, Tapped::Done(()), "it is about another task");
        for verdict in [ACCEPT, ANYWAY, Verdict::SendBack] {
            let late = team.decide(&result, "loud", verdict, "Hm").await?;
            assert_eq!(late, refused(Refusal::Outdated));
        }
        // The worker handles it and proposes again, and that can be accepted.
        let next = team.resume(build).await?.worker;
        let batch = team.one.lease(&next, OPEN).await?.unwrap();
        assert_eq!(batch.messages[0].kind, message.0);
        let again = team.finish(&next, 2, "quiet").await?;
        done(team.decide(&again, "quiet", ACCEPT, "").await?);
    }
    Ok(())
}

#[tokio::test]
async fn a_note_and_an_acceptance_at_once_never_leave_the_note_unread() -> Result<()> {
    let team = Team::open().await?;
    let (mut noted, mut accepted) = (0, 0);
    for round in 0..20 {
        let task = team.new_task(&team.project).await?;
        let phase = &team.phases_of(&task).await?[0];
        let result = team.finish(&team.start(phase).await?, 0, "c1").await?;
        let decide = Decide {
            touched: None,
            result: &result,
            commit: "c1",
            publication: 1,
            checks: &[],
            verdict: ACCEPT,
            note: "",
        };
        // Whoever wrote last is not ready again at once, so each of them is that one in turn.
        let (decides, notes) = match round % 2 {
            0 => (&team.one, &team.two),
            _ => (&team.two, &team.one),
        };
        let decide = decides.decide(tap(), decide);
        let receiver = Receiver {
            outdates: Some(&result),
            ..ENDED
        };
        let note = notes.note(tap(), phase, "Hold off", 1, receiver);
        let (decided, told) = tokio::try_join!(decide, note)?;
        match (decided, told) {
            (Tapped::Done(()), Tapped::Refused(Refusal::PhaseDone)) => accepted += 1,
            (Tapped::Refused(Refusal::Outdated), Tapped::Done(())) => noted += 1,
            other => panic!("{other:?}"),
        }
    }
    assert!(noted > 0 && accepted > 0, "{noted} {accepted}");
    Ok(())
}

/// Where a start is cut short, around its commit.
#[derive(Debug, Clone, Copy)]
enum Cut {
    /// Everything but the commit was sent.
    Before,
    /// The commit was sent, and it runs only after nobody waits for it any more.
    OnItsWay,
    /// The commit is done, and nobody got the answer.
    Unanswered,
}

#[tokio::test]
async fn a_restart_finds_a_worker_whose_start_was_cut_short() -> Result<()> {
    const ROUNDS: usize = 8;
    let team = Team::open().await?;
    let new_phase = async || {
        let task = team.new_task(&team.project).await?;
        Ok::<_, sqlx::Error>(team.phases_of(&task).await?.remove(0))
    };
    let start = async |phase: &str| {
        let order = on("codex", 1);
        team.one.start(tap(), phase, "base", &[], &[], order).await
    };
    let repair = async |phase: &str| {
        let loose = team.two.repair("home").await?.workers;
        Ok::<_, sqlx::Error>(loose.iter().any(|loose| loose.worker.phase == phase))
    };
    // The write that was cut short can still be on its way, so ask each of them first.
    let first = async |round: usize, phase: &str| match round % 2 {
        0 => repair(phase).await,
        _ => Ok(team.two.holder("home", phase).await?.is_some()),
    };
    let (gate, dispatch) = Gate::new();
    let mut met = [0; 3];
    for round in 0..ROUNDS {
        // The commit is the last command of a start.
        let phase = new_phase().await?;
        let whole = gate.until(&dispatch, usize::MAX, pin!(start(&phase))).await;
        done(whole.unwrap()?);
        let commands = gate.sent.load(Ordering::SeqCst);
        for cut in [Cut::Before, Cut::OnItsWay, Cut::Unanswered] {
            let phase = new_phase().await?;
            let sent = match cut {
                Cut::Before => commands - 1,
                Cut::OnItsWay | Cut::Unanswered => commands,
            };
            {
                let mut start = pin!(start(&phase));
                let ended = gate.until(&dispatch, sent, start.as_mut()).await;
                assert!(ended.is_none(), "{cut:?}: {ended:?}");
                if let Cut::Unanswered = cut {
                    gate.set(true);
                    let committed = async {
                        let sql = "SELECT count(*) FROM workers WHERE phase=?";
                        while sqlx::query_scalar::<_, i64>(sql)
                            .bind(&phase)
                            .fetch_one(&team.raw)
                            .await?
                            == 0
                        {
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                        Ok::<_, sqlx::Error>(())
                    };
                    let committed = tokio::time::timeout(Duration::from_secs(60), committed);
                    committed.await.expect("a start that sent its commit")?;
                }
            }
            // Whoever asks has to wait for a commit that is on its way, so it goes on only after that.
            let go_on = async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                gate.set(true);
                Ok(())
            };
            let (early, ()) = tokio::try_join!(first(round, &phase), go_on)?;
            let found = repair(&phase).await?;
            assert_eq!(early, found, "{cut:?}");
            assert_eq!(found, !matches!(cut, Cut::Before), "{cut:?}");
            met[cut as usize] += 1;
        }
        // And wherever else it pauses, which is up to the computer.
        for pauses in 0..60 {
            let phase = new_phase().await?;
            let finished = cut_short(pauses, start(&phase)).await.is_some();
            let early = first(round, &phase).await?;
            let found = repair(&phase).await?;
            assert_eq!(early, found, "cut after {pauses} pauses");
            if finished {
                break;
            }
        }
    }
    assert_eq!(met, [ROUNDS; 3], "each cut in each round");
    Ok(())
}

#[tokio::test]
async fn a_lead_does_not_start_by_itself_on_an_account_at_its_limit() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    team.set_lead(project, Some("codex")).await?;
    let waiting = team_question(&team, "A?").await?;
    assert_eq!(team.with(&waiting).await?, WITH_LEAD);
    // A worker, not the Lead, uses the account up while that question still waits.
    let start = async || {
        let task = team.new_task(project).await?;
        let phase = team.phases_of(&task).await?.remove(0);
        let start = (team.one).start(tap(), &phase, "base", &[], &[], on("codex", 1));
        Ok::<_, sqlx::Error>(done(start.await?).worker)
    };
    let (worker, other) = (start().await?, start().await?);
    let late = Some(32_503_680_000);
    team.one
        .end_run(&worker, Ending::Failed, "Limit", late)
        .await?;
    team.one.confirm_stopped(&worker).await?;
    let limited = LeadStarted::Skipped(Skip::AtLimit);
    assert_eq!(team.wake(project).await?, limited);
    assert_eq!(team.with(&waiting).await?, skipped(Skip::AtLimit));

    // Nor for a new question of a run from before. The owner may start it anyway.
    let next = team.ask_as(&other, 0, &asking("B?")).await?;
    assert_eq!(team.with(&next).await?, skipped(Skip::AtLimit));
    assert_eq!(team.wake(project).await?, LeadStarted::NothingWaits);
    let asked = team.ask_lead(&next, 1, on("codex", 0)).await?;
    let lead = done(asked).unwrap().worker;
    // It got to an end, so the limit is over, and the next question starts it by itself.
    team.one.finish_lead(&lead, saving(0, "notes")).await?;
    team.one.confirm_stopped(&lead).await?;
    let last = team_question(&team, "C?").await?;
    assert_eq!(team.with(&last).await?, WITH_LEAD);
    assert!(matches!(team.wake(project).await?, LeadStarted::New(_)));
    Ok(())
}

#[tokio::test]
async fn a_lead_comes_back_by_itself_only_after_a_normal_end() -> Result<()> {
    let limit = Some(1);
    let failed = Ending::Failed;
    for reach in [Reach::HostOnly, Reach::OwnLogins] {
        for (stop, ending, limit, why) in [
            (false, failed, None, Skip::Failed),
            (false, failed, limit, Skip::Limited),
            (false, Ending::Lost, None, Skip::Failed),
            (true, failed, limit, Skip::Failed),
            (true, Ending::Finished, None, Skip::Failed),
        ] {
            let team = Team::open().await?;
            let project = &team.project;
            team.set_lead(project, Some("codex")).await?;
            let id = team_question(&team, "A?").await?;
            let order = Order {
                reach,
                ..on("codex", 0)
            };
            let lead = done(team.ask_lead(&id, 1, order).await?).unwrap().worker;
            if stop {
                done(team.one.stop(tap(), &lead.phase, 1).await?);
            }
            team.one.end_run(&lead, ending, "", limit).await?;
            team.one.confirm_stopped(&lead).await?;
            let next = team_question(&team, "B?").await?;
            assert_eq!(team.with(&next).await?, skipped(why), "{stop} {ending:?}");
            assert_eq!(team.wake(project).await?, LeadStarted::NothingWaits);
            // The owner starts it again, whatever it could reach.
            assert!(done(team.ask_lead(&next, 1, order).await?).is_some());
        }
    }
    Ok(())
}

#[tokio::test]
async fn an_owners_stop_stays_a_stop_whatever_the_run_reports() -> Result<()> {
    for (stop, reported, recorded) in [
        (true, Ending::Failed, Ending::Stopped),
        (true, Ending::Finished, Ending::Stopped),
        (true, Ending::Lost, Ending::Stopped),
        (false, Ending::Failed, Ending::Failed),
        // Somebody cut it off, so it did not end normally.
        (false, Ending::Finished, Ending::Stopped),
    ] {
        let team = Team::open().await?;
        let build = &team.phases[0];
        let worker = team.start(build).await?;
        if stop {
            done(team.one.stop(tap(), build, 1).await?);
        } else {
            team.one.fence(&worker).await?;
        }
        assert!(team.two.end_run(&worker, reported, "", None).await?);
        let run = team.phase(build).await?.runs.remove(0);
        assert_eq!((run.ending, run.automatic), (Some(recorded), false));
    }
    Ok(())
}

#[tokio::test]
async fn only_a_run_that_the_owner_started_can_reach_the_lead() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let worker = team.start(&team.phases[0]).await?;
    // Nothing in the store makes such a run of a task yet.
    sqlx::query("UPDATE workers SET automatic=1")
        .execute(&team.raw)
        .await?;
    let id = team.ask_as(&worker, 0, &asking("A?")).await?;
    assert_eq!(team.with(&id).await?, skipped(Skip::NotTheirRun));
    assert_eq!(
        team.wake(&team.project).await?,
        LeadStarted::NothingWaits,
        "and it does not start"
    );
    let theirs = team_question(&team, "B?").await?;
    assert_eq!(team.with(&theirs).await?, WITH_LEAD);
    let lead = team.lead().await?;
    let place = team.two.projects("home").await?.remove(0).lead.unwrap();
    assert_eq!(place.phase, lead.phase);
    Ok(())
}

#[tokio::test]
async fn a_question_that_waited_too_long_never_reaches_the_lead() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    team.set_lead(project, Some("codex")).await?;
    let late = async |id: &str| {
        sqlx::query("UPDATE requests SET lead_deadline=unixepoch() WHERE id=?")
            .bind(id)
            .execute(&team.raw)
            .await
    };
    // At its start.
    let first = team_question(&team, "A?").await?;
    late(&first).await?;
    let woken = team.wake(project).await?;
    assert_eq!(woken, LeadStarted::Skipped(Skip::TooLate));
    assert_eq!(team.with(&first).await?, skipped(Skip::TooLate));
    let (second, third) = (
        team_question(&team, "B?").await?,
        team_question(&team, "C?").await?,
    );
    let kept = team_question(&team, "D?").await?;
    late(&second).await?;
    let LeadStarted::New(lead) = team.wake(project).await? else {
        panic!()
    };
    let lead = lead.worker;
    assert_eq!(team.with(&second).await?, skipped(Skip::TooLate));
    // When it reads.
    late(&third).await?;
    let batch = team.one.lease(&lead, OPEN).await?.unwrap();
    let asked: Vec<_> = batch.messages.iter().map(|line| &*line.about).collect();
    assert_eq!(asked, [&*kept]);
    assert_eq!(team.with(&third).await?, skipped(Skip::TooLate));
    // When it answers. The owner has the question after that, and not the answer.
    let question = team.question(&kept).await?;
    late(&kept).await?;
    let yes = choice(&question, Some(0), "");
    let answered = team.one.interpret(&lead, yes, "x", OPEN).await?;
    assert_eq!(answered, Answered::Fenced);
    assert_eq!(team.with(&kept).await?, skipped(Skip::TooLate));
    let question = team.question(&kept).await?;
    assert_eq!((question.state, question.version), (State::Open, 2));
    // The owner can give it another turn, with the next Lead.
    team.stopped(&lead, Ending::Stopped).await?;
    let ask = team.ask_lead(&kept, 2, on("codex", 0));
    let lead = done(ask.await?).unwrap().worker;
    team.one.lease(&lead, OPEN).await?;
    let question = team.question(&kept).await?;
    let yes = choice(&question, Some(0), "");
    let answered = team.one.interpret(&lead, yes, "x", OPEN).await?;
    assert!(matches!(answered, Answered::Recorded(_)), "{answered:?}");
    Ok(())
}

#[tokio::test]
async fn an_account_that_may_not_answer_any_more_is_not_asked() -> Result<()> {
    for by_owner in [false, true] {
        for at_answer in [false, true] {
            let team = Team::open().await?;
            team.set_lead(&team.project, Some("codex")).await?;
            let id = team_question(&team, "A?").await?;
            let order = on("codex", 0);
            let lead = if by_owner {
                let ask = team.ask_lead(&id, 1, order);
                done(ask.await?).unwrap().worker
            } else {
                let LeadStarted::New(lead) = team.wake(&team.project).await? else {
                    panic!()
                };
                lead.worker
            };
            if at_answer {
                let batch = team.one.lease(&lead, OPEN).await?.unwrap();
                assert_eq!(batch.ids.len(), 1);
            }
            let elsewhere = team.new_project("Other", &[]).await?;
            team.set_lead(&elsewhere, Some("codex")).await?;
            let other = team.question_from(&elsewhere, &asking("O?")).await?;
            let question = team.question(&id).await?;
            let read_or_answer = async |policy| {
                if at_answer {
                    let yes = choice(&question, Some(0), "");
                    let said = team.one.interpret(&lead, yes, "x", policy).await?;
                    let refusal = Answered::Refused(Refused::NotWithLead);
                    assert!(said == refusal || matches!(said, Answered::Recorded(_)));
                    return Ok(said != refusal);
                }
                let batch = team.one.lease(&lead, policy).await?.unwrap();
                Ok::<_, sqlx::Error>(!batch.ids.is_empty())
            };
            // Without automatic starts, only what the owner asked it for is still its own.
            done(team.one.set_balanced(tap(), "codex", false, true).await?);
            assert_eq!(read_or_answer(OPEN).await?, by_owner, "{at_answer}");
            if !by_owner {
                assert_eq!(team.with(&id).await?, skipped(Skip::NotAllowed));
                assert_eq!(team.with(&other).await?, WITH_LEAD, "another Lead's");
                continue;
            }
            // Neither the Host nor the stored budget can be got round that way.
            for host in [true, false] {
                let id = team_question(&team, "B?").await?;
                let closed = Order {
                    policy: DENIED,
                    ..order
                };
                let ask = team.ask_lead(&id, 1, closed);
                let denied = refused(Refusal::Handoff(Blocked::Denied));
                assert_eq!(ask.await?, denied, "also while it works");
                let ask = team.ask_lead(&id, 1, order);
                assert_eq!(done(ask.await?), None);
                let policy = if host { DENIED } else { OPEN };
                if !host {
                    let spent = Budget::Spent;
                    set_budget(&team.one, "codex", spent).await?;
                }
                let question = team.question(&id).await?;
                if at_answer {
                    let yes = choice(&question, Some(0), "");
                    let said = team.one.interpret(&lead, yes, "x", policy).await?;
                    assert_eq!(said, Answered::Refused(Refused::NotWithLead));
                } else {
                    let batch = team.one.lease(&lead, policy).await?.unwrap();
                    let has = batch.messages.iter().any(|line| line.about == id);
                    assert!(!has, "{host}");
                }
                assert_eq!(team.with(&id).await?, skipped(Skip::Denied), "{host}");
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_worker_learns_which_option_was_chosen_and_what_it_means() -> Result<()> {
    for option in [Some(0), Some(1), None] {
        let team = Team::open().await?;
        let build = &team.phases[0];
        let mut twins = asking("Where?");
        twins.wording.options = vec![
            ("Ship".into(), "To the team".into()),
            ("Ship".into(), "To everyone".into()),
        ];
        let id = team.ask(build, &twins).await?;
        let question = team.question(&id).await?;
        let note = if option.is_none() { "Later" } else { "" };
        done(
            team.one
                .answer_now(tap(), choice(&question, option, note), None)
                .await?,
        );
        let next = team.resume(build).await?.worker;
        let batch = team.two.lease(&next, OPEN).await?.unwrap();
        let expected = Chosen {
            wording: 1,
            response: option.map(|option| question.worded.responses[option].clone()),
            consequence: option.map(|option| twins.wording.options[option].1.clone()),
        };
        assert_eq!(batch.messages[0].chosen.as_ref(), Some(&expected));
        let note = team.one.note_now(tap(), build, "Hi", 1, None).await?;
        done(note);
        let batch = team.two.lease(&next, OPEN).await?.unwrap();
        assert_eq!(batch.messages[1].chosen, None, "a note chooses nothing");
    }
    Ok(())
}

#[tokio::test]
async fn a_question_that_changed_hands_or_words_is_not_the_one_on_screen() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    let first = team.question(&id).await?;
    let ask = |version| {
        let order = on("codex", 0);
        team.ask_lead(&id, version, order)
    };
    // The owner takes it and gives it back. An answer and a tap from before are for the first.
    done(team.one.take(tap(), &id, 1).await?);
    assert_eq!(ask(1).await?, refused(Refusal::Outdated));
    assert_eq!(done(ask(2).await?), None);
    let old = choice(&first, Some(0), "");
    let late = team.one.interpret(&lead, old, "x", OPEN).await?;
    assert_eq!(late, Answered::Refused(Refused::Reworded));
    let late = team.one.take(tap(), &id, 1).await?;
    assert_eq!(late, refused(Refusal::Outdated));
    let late = team.one.pass_up(&lead, &id, 1, "Hm", None).await?;
    assert_eq!(late, Moved::Outdated);

    // The Lead passes it up with a recommendation. That is another version for the owner too.
    let third = team.question(&id).await?;
    assert_eq!((third.version, third.worded.number), (3, 1));
    let passed = team.one.pass_up(&lead, &id, 3, "Hm", None).await?;
    assert_eq!(passed, Moved::Done(4));
    let old = choice(&third, Some(0), "");
    assert_eq!(
        team.one.answer_now(tap(), old, None).await?,
        no(Refused::Reworded)
    );
    assert_eq!(ask(3).await?, refused(Refusal::Outdated));
    let now = team.question(&id).await?;
    assert_eq!((now.version, now.worded.number), (4, 1), "the same words");
    // Wordings are counted on their own.
    assert_eq!(done(ask(4).await?), None);
    let clear = asking("B?").wording;
    let passed = team.one.pass_up(&lead, &id, 5, "Hm", Some(&clear)).await?;
    assert_eq!(passed, Moved::Done(6));
    let now = team.question(&id).await?;
    assert_eq!((now.version, now.worded.number), (6, 2));
    let receipt = done(
        team.one
            .answer_now(tap(), choice(&now, Some(0), ""), None)
            .await?,
    );
    assert_eq!((receipt.version, receipt.wording), (6, 2));
    Ok(())
}

#[tokio::test]
async fn an_approval_closes_only_the_questions_that_were_read() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team.ask(&team.phases[0], &asking("A?")).await?;
    let lead = team.lead().await?;
    let new = asking("B?").wording;
    let passed = team.one.pass_up(&lead, &id, 1, "", Some(&new)).await?;
    assert_eq!(passed, Moved::Done(2));
    let stale = [(id.clone(), 1)];
    let stale = team.approve(tap(), &team.task, 1, 1, &stale).await?;
    assert_eq!(stale, refused(Refusal::Outdated));
    assert_eq!(team.question(&id).await?.state, State::Open);
    done(team.approve(tap(), &team.task, 1, 1, &[(id, 2)]).await?);
    Ok(())
}

#[tokio::test]
async fn reopening_leaves_nothing_of_the_work_it_discards_to_answer() -> Result<()> {
    for answered in [false, true] {
        for approve in [false, true] {
            let team = Team::open().await?;
            let [build, review, _] = &team.phases[..] else {
                panic!()
            };
            let built = team.complete(build, "base", "c1").await?;
            let order = |publication| on("codex", publication);
            let started = team
                .one
                .start(tap(), review, "c1", &[], &[], order(1))
                .await?;
            let id = team
                .ask_as(&done(started).worker, 0, &asking("On c1?"))
                .await?;
            let question = team.question(&id).await?;
            let yes = choice(&question, Some(0), "");
            if answered {
                done(team.one.answer_now(tap(), yes, None).await?);
            }
            done(team.reopen(&built, "Ramps").await?);
            let left = team.question(&id).await?;
            if answered {
                assert_eq!(left.state, State::Decided);
            } else {
                assert_eq!((left.state, left.closed_by), (State::Closed, None));
                let late = team.one.answer_now(tap(), yes, None).await?;
                assert_eq!(late, no(Refused::Closed));
            }
            assert_eq!(left.worded, question.worded, "it stays on record");
            let publication = if approve {
                done(team.approve(tap(), &team.task, 1, 1, &[]).await?);
                2
            } else {
                1
            };

            let next = team.resume(build).await?;
            let result = team.finish(&next.worker, 1, "c2").await?;
            let decide = Decide {
                touched: None,
                result: &result,
                commit: "c2",
                publication,
                checks: &[],
                verdict: ACCEPT,
                note: "",
            };
            done(team.one.decide(tap(), decide).await?);
            assert_eq!(team.statuses().await?[1], Status::Continue);
            let next = team.resume(review).await?;
            assert_eq!(next.files, "c2");
            let batch = team.one.lease(&next.worker, OPEN).await?.unwrap();
            let answers = batch.messages.iter().filter(|line| line.kind == "decision");
            let answers: Vec<_> = answers.map(|line| line.id).collect();
            assert_eq!(answers.len(), usize::from(answered), "it still reads it");
            assert_eq!(batch.outdated, answers, "but nothing is decided by it");

            // A new question about the new work is an ordinary one.
            let asked = team.ask_as(&next.worker, 1, &asking("On c2?")).await?;
            let question = team.question(&asked).await?;
            done(
                team.one
                    .answer_now(tap(), choice(&question, Some(0), ""), None)
                    .await?,
            );
            let next = team.resume(review).await?;
            let batch = team.one.lease(&next.worker, OPEN).await?.unwrap();
            assert_eq!(batch.outdated, answers, "only the old one");
        }
    }
    Ok(())
}

#[tokio::test]
async fn continue_names_the_commit_it_starts_from() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    let built = team.complete(build, "base", "c1").await?;
    let order = on("codex", 1);
    let started = team
        .one
        .start(named("go"), review, "c1", &[], &[], order)
        .await?;
    let conflict = team
        .two
        .start(named("go"), review, "c2", &[], &[], order)
        .await?;
    assert_eq!(conflict, refused(Refusal::Conflict), "not the same tap");
    team.stopped(&done(started).worker, Ending::Failed).await?;
    let old = Shown {
        generation: 1,
        base: "c1",
        save: 0,
        set_aside: None,
        earlier: &[],
        waiting: &[],
        newer: None,
        joins: None,
        design: None,
    };
    done(team.reopen(&built, "Ramps").await?);
    let next = team.resume(build).await?;
    let result = team.finish(&next.worker, 1, "c2").await?;
    done(team.decide(&result, "c2", ACCEPT, "").await?);
    // Nothing else on that screen changed.
    let stale = team.one.resume(tap(), review, old, order).await?;
    assert_eq!(stale, refused(Refusal::Outdated));
    let new = Shown { base: "c2", ..old };
    let next = done(team.one.resume(named("on"), review, new, order).await?);
    assert_eq!(next.files, "c2");
    let other = team.one.resume(named("on"), review, old, order).await?;
    assert_eq!(other, refused(Refusal::Conflict));
    Ok(())
}

#[tokio::test]
async fn a_repeated_end_of_a_run_has_to_bring_the_same_save() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let question = [asking("A?")];
    let id = team.ask_as(&worker, 0, &question[0]).await?;
    let files = format!("{build}-0");
    let same = saving(0, &files);
    let others = |same| {
        [
            Saving { after: 8, ..same },
            Saving {
                files: "other",
                ..same
            },
            Saving {
                note: "Other",
                ..same
            },
            Saving {
                handled: &[88],
                ..same
            },
        ]
    };
    let ask = |saving| team.two.ask(&worker, saving, &question, OPEN);
    assert_eq!(ask(same).await?, Asked::Already(vec![id.clone()]));
    for other in others(same) {
        let asked = ask(other).await?;
        assert_eq!(asked, Asked::NotSaved(Progress::Fenced), "{other:?}");
    }
    let shown = team.question(&id).await?;
    done(
        team.one
            .answer_now(tap(), choice(&shown, Some(0), ""), None)
            .await?,
    );
    let next = team.resume(build).await?.worker;
    // The same files again are a save of their own, and only the last one ended the run.
    team.one.save(&next, saving(1, "c")).await?;
    let result = team.finish(&next, 2, "c").await?;
    let finish = |saving| team.two.finish(&next, saving, "", &[], None);
    let same = saving(2, "c");
    assert_eq!(finish(same).await?, Finished::Already(result));
    let earlier = Saving { after: 1, ..same };
    for other in others(same).into_iter().chain([earlier]) {
        let finished = finish(other).await?;
        let fenced = Finished::NotSaved(Progress::Fenced);
        assert_eq!(finished, fenced, "{other:?}");
    }
    Ok(())
}

/// Two tabs show the same setting. The one that was looked at first must not undo the other.
#[tokio::test]
async fn an_old_page_cannot_undo_a_newer_setting() -> Result<()> {
    let team = Team::open().await?;
    let (one, two, project) = (&team.one, &team.two, &team.project);
    let was = Budget::NoLimit;
    done(one.set_budget(tap(), "codex", Budget::NotSet, was).await?);
    let old = two.set_budget(tap(), "codex", Budget::Spent, was).await?;
    assert_eq!(old, refused(Refusal::Outdated));
    let accounts = two.accounts("home").await?;
    let codex = accounts.iter().find(|a| a.id == "codex").unwrap();
    assert_eq!(codex.budget, Budget::NotSet);

    let first = tap();
    let set = one.set_lead(first, project, Some("codex"), true, None, None);
    done(set.await?);
    let again = two.set_lead(first, project, Some("codex"), true, None, None);
    assert!(matches!(again.await?, Tapped::Repeat(_)), "the same tap");
    for old in [None, Some(("codex", false)), Some(("claude", true))] {
        let off = two.set_lead(tap(), project, None, false, old, None).await?;
        assert_eq!(off, refused(Refusal::Outdated), "{old:?}");
    }
    let now = Some(("codex".to_owned(), true));
    assert_eq!(team.lead_now(project).await?, now);
    let off = two.set_lead(tap(), project, None, false, Some(("codex", true)), None);
    done(off.await?);
    assert_eq!(team.lead_now(project).await?, None);

    let old = two.set_balanced(tap(), "codex", true, false).await?;
    assert_eq!(old, refused(Refusal::Outdated));
    done(one.set_balanced(tap(), "codex", false, true).await?);
    let old = two.set_balanced(tap(), "codex", true, true).await?;
    assert_eq!(old, refused(Refusal::Outdated));
    assert!(!two.accounts("home").await?.iter().any(|a| a.balanced));
    let none = two.set_balanced(tap(), "nobody", true, false).await?;
    assert_eq!(none, refused(Refusal::Missing));
    Ok(())
}

/// What someone told a worker counts before its result does, even if it arrived a moment ago.
#[tokio::test]
async fn a_worker_cannot_finish_past_a_message_it_never_got() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    let unread = Finished::NotSaved(Progress::Unread);
    let finish = async |after| {
        team.one
            .finish(&worker, saving(after, "c1"), "", &[], None)
            .await
    };

    done(
        team.one
            .note_now(tap(), build, "Mind the alarm", 1, None)
            .await?,
    );
    assert_eq!(finish(0).await?, unread);
    let found = team.phase(build).await?;
    assert_eq!(found.save, None, "nothing was saved");
    assert_eq!(found.runs[0].ended_at, None, "its run goes on");
    // Saving is never refused for this, because it only protects work.
    assert_eq!(
        team.one.save(&worker, saving(0, "c1")).await?,
        Progress::Saved(1)
    );
    team.one.lease(&worker, OPEN).await?;

    assert!(matches!(finish(1).await?, Finished::Proposed(_)));
    Ok(())
}

#[tokio::test]
async fn an_answer_to_a_question_without_options_rejects_none() -> Result<()> {
    let team = Team::open().await?;
    let mut open = asking("How loud?");
    open.wording.options.clear();
    let id = team.ask(&team.phases[0], &open).await?;
    let choice = Choice {
        request: &id,
        version: 1,
        publication: 1,
        wording: 1,
        response: None,
        note: "Much louder",
    };
    let receipt = done(team.one.answer_now(tap(), choice, None).await?);
    assert_eq!(receipt.label, "In their own words");
    Ok(())
}

#[tokio::test]
async fn an_approval_stops_and_outdates_only_what_was_on_screen() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let approve = async |screen: &Screen| {
        let shown = Approve {
            revision: 1,
            newest: 1,
            publication: 1,
            plan: 0,
            accepted: 0,
            closes: &screen.closes,
            stops: &screen.stops,
            outdates: &screen.outdates,
            left_out: None,
            review: None,
            starts: None,
            drafts: None,
            optional: &[],
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        team.one.approve(tap(), &team.task, shown).await
    };
    let screen = async || Ok::<_, sqlx::Error>(Screen::of(&team.view().await?));
    let outdated = refused(Refusal::Outdated);
    let ready = screen().await?;
    let worker = team.start(build).await?;
    assert_eq!(approve(&ready).await?, outdated, "it started since");
    let mut working = screen().await?;
    working.stops[0].1 = 2;
    assert_eq!(approve(&working).await?, outdated, "another run");
    working.stops[0].1 = 1;
    let saved = team.one.save(&worker, saving(0, "c0")).await?;
    assert_eq!(saved, Progress::Saved(1), "nothing stopped it");
    team.one.fence(&worker).await?;
    team.one.confirm_stopped(&worker).await?;
    let worker = team.resume(build).await?.worker;
    assert_eq!(approve(&working).await?, outdated, "the next run");
    working.stops[0].1 = 2;

    let result = team.finish(&worker, 1, "c1").await?;
    assert_eq!(approve(&working).await?, outdated, "it ended since");
    assert_eq!(approve(&ready).await?, outdated, "with a result");
    let mut other = screen().await?;
    other.outdates = vec!["r99".into()];
    assert_eq!(approve(&other).await?, outdated, "another result");
    assert_eq!(team.statuses().await?[0], Status::Result);
    let published = approve(&screen().await?).await?;
    assert_eq!(done(published).fenced, []);
    let late = team.decide(&result, "c1", ACCEPT, "").await?;
    assert_eq!(late, refused(Refusal::Outdated));
    // Nobody can decide that result any more, so the next approval does not name it.
    let again = Approve {
        revision: 1,
        newest: 1,
        publication: 2,
        plan: 0,
        accepted: 0,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        review: None,
        starts: None,
        drafts: None,
        optional: &[],
        rollouts: &[],
        changes: ChangesShown::default(),
    };
    done(team.one.approve(tap(), &team.task, again).await?);
    done(team.one.note_now(tap(), build, "Hm", 3, None).await?);
    Ok(())
}

/// Whether a tap was done, for cases that make different ones.
fn once_or<T: std::fmt::Debug>(tapped: Tapped<T>) -> std::result::Result<(), Refusal> {
    match tapped {
        Tapped::Done(_) => Ok(()),
        Tapped::Refused(why) => Err(why),
        Tapped::Repeat(_) => panic!("{tapped:?}"),
    }
}

#[tokio::test]
async fn a_note_and_a_correction_name_the_result_they_outdate() -> Result<()> {
    for correction in [true, false] {
        let team = Team::open().await?;
        let build = &team.phases[0];
        let (id, result) = proposed_after_an_interpretation(&team, "loud").await?;
        let question = team.question(&id).await?;
        let say = async |outdates| {
            Ok::<_, sqlx::Error>(if correction {
                let no = choice(&question, Some(1), "");
                once_or(team.one.answer_now(tap(), no, outdates).await?)
            } else {
                let note = team.one.note_now(tap(), build, "Hold off", 1, outdates);
                once_or(note.await?)
            })
        };
        let outdated = Err(Refusal::Outdated);
        for shown in [None, Some("r99")] {
            assert_eq!(say(shown).await?, outdated, "{shown:?}");
            assert_eq!(team.statuses().await?[0], Status::Result);
        }
        assert_eq!(say(Some(&result)).await?, Ok(()));
        assert_eq!(team.statuses().await?[0], Status::Continue);
        if !correction {
            assert_eq!(say(Some(&result)).await?, outdated, "it is outdated now");
            assert_eq!(say(None).await?, Ok(()));
        }
    }
    Ok(())
}

/// What the owner said in one step is for whoever judges it in a later one, as long as it counts. A Lead that
/// steers a review could accept it by itself.
#[tokio::test]
async fn a_later_step_is_told_what_still_counts_from_an_earlier_one() -> Result<()> {
    let team = Team::open().await?;
    let build = &team.phases[0];
    let told = async || {
        let all = team.two.told_there("home", &team.task).await?;
        let of = |phase| {
            let all = all.get(phase).into_iter().flatten();
            let all = all.map(|one| {
                (
                    one.publication,
                    one.said.kind.clone(),
                    one.said.text.clone(),
                )
            });
            all.collect::<Vec<_>>()
        };
        Ok::<_, sqlx::Error>([of(build), of(&team.phases[1])])
    };
    let one = |kind: &str, text: &str| vec![(1, kind.to_owned(), text.to_owned())];
    team.set_lead(&team.project, Some("codex")).await?;
    let asker = team.start(build).await?;
    let id = team.ask_as(&asker, 0, &asking("Louder?")).await?;
    let question = team.question(&id).await?;
    let lead = team.lead().await?;
    let yes = choice(&question, Some(0), "");
    team.one.interpret(&lead, yes, "Scope", OPEN).await?;
    team.one.finish_lead(&lead, saving(0, "notes")).await?;
    team.one.confirm_stopped(&asker).await?;
    let next = team.resume(build).await?.worker;
    team.handle_all(&next, 1).await?;
    assert_eq!(told().await?, [vec![], vec![]], "the Lead decides nothing");

    // The owner corrects the Lead.
    let question = team.question(&id).await?;
    done(
        team.one
            .answer_now(tap(), choice(&question, Some(1), ""), None)
            .await?,
    );
    assert_eq!(told().await?, [vec![], vec![]], "nobody got it yet");
    team.one.lease(&next, OPEN).await?;
    assert_eq!(told().await?, [one("decision", "No"), vec![]]);
    let result = team.finish(&next, 2, "built").await?;
    done(team.decide(&result, "built", ACCEPT, "").await?);
    assert_eq!(told().await?, [one("decision", "No"), vec![]]);

    // A later step is told nothing any more of its own work that was undone.
    let review = &team.phases[1];
    let at_work = done(
        team.one
            .start(
                tap(),
                review,
                "built",
                std::slice::from_ref(&result),
                &[],
                on("codex", 1),
            )
            .await?,
    );
    done(
        team.one
            .note_now(tap(), review, "Read it aloud", 1, None)
            .await?,
    );
    team.finish(&at_work.worker, 0, "built").await?;
    assert_eq!(told().await?[1], one("note", "Read it aloud"));
    team.one.confirm_stopped(&at_work.worker).await?;
    done(team.reopen(&result, "Quieter still").await?);
    assert_eq!(told().await?, [one("decision", "No"), vec![]]);

    // What the owner approves again takes the place of every answer before.
    done(team.approve(tap(), &team.task, 1, 1, &[]).await?);
    assert_eq!(told().await?, [vec![], vec![]]);
    Ok(())
}

#[tokio::test]
async fn a_start_names_every_message_the_worker_will_get() -> Result<()> {
    let team = Team::with_checks(&["unit"]).await?;
    let build = &team.phases[0];
    let start = async |waiting: &[i64]| {
        let start = team
            .one
            .start(tap(), build, "base", &[], waiting, on("codex", 1));
        Ok::<_, sqlx::Error>(once_or(start.await?))
    };
    let say = async |text| {
        done(team.one.note_now(tap(), build, text, 1, None).await?);
        Ok::<_, sqlx::Error>(ids(&team.phase(build).await?.waiting))
    };
    let outdated = Err(Refusal::Outdated);
    let one = say("Hold off").await?;
    let both = say("Go on").await?;
    for shown in [&[][..], &one, &[both[0], both[1], 999]] {
        assert_eq!(start(shown).await?, outdated, "{shown:?}");
    }
    assert_eq!(team.phase(build).await?.runs, []);
    assert_eq!(start(&[both[1], both[0]]).await?, Ok(()), "in any order");

    // Continue, after each kind of message that can come while nobody works.
    let project = &team.project;
    for kind in ["note", "decision", "interpretation", "design"] {
        let with_lead = kind == "interpretation";
        team.set_lead(project, with_lead.then_some("codex")).await?;
        let task = team.new_task(project).await?;
        let phase = &team.phases_of(&task).await?[0];
        let worker = team.start(phase).await?;
        let (asks, mut publication) = (matches!(kind, "decision" | "interpretation"), 1);
        let mut save = 1;
        if asks {
            let id = team.ask_as(&worker, 0, &asking("Louder?")).await?;
            let question = team.question(&id).await?;
            let yes = choice(&question, Some(0), "");
            if with_lead {
                let lead = team.lead().await?;
                team.one.interpret(&lead, yes, "Scope", OPEN).await?;
                team.one.finish_lead(&lead, saving(0, "notes")).await?;
            } else {
                done(team.one.answer_now(tap(), yes, None).await?);
            }
        } else {
            save = 0;
            team.one.fence(&worker).await?;
            if kind == "note" {
                done(team.one.note_now(tap(), phase, "Hm", 1, None).await?);
            } else {
                publication = 2;
                done(team.approve(tap(), &task, 1, 1, &[]).await?);
            }
        }
        team.one.confirm_stopped(&worker).await?;
        let waiting = team.phase(phase).await?.waiting;
        assert_eq!((waiting.len(), &*waiting[0].kind), (1, kind));
        let resume = async |waiting: &[i64]| {
            let files = format!("{phase}-0");
            let shown = Shown {
                generation: 1,
                base: "base",
                save,
                set_aside: None,
                earlier: &[],
                waiting,
                newer: None,
                joins: None,
                design: None,
            };
            assert!(save == 0 || team.phase(phase).await?.save.unwrap().commit == files);
            let order = on("codex", publication);
            let resumed = team.one.resume(tap(), phase, shown, order).await?;
            Ok::<_, sqlx::Error>(once_or(resumed))
        };
        assert_eq!(resume(&[]).await?, outdated, "an unseen {kind}");
        assert_eq!(team.phase(phase).await?.runs.len(), 1);
        assert_eq!(resume(&ids(&waiting)).await?, Ok(()), "a {kind}");
    }
    Ok(())
}

#[tokio::test]
async fn a_check_result_that_arrives_late_does_not_refuse_a_continue() -> Result<()> {
    let team = Team::with_checks(&["unit", "lint"]).await?;
    let build = &team.phases[0];
    let worker = team.start(build).await?;
    team.one.save(&worker, saving(0, "c1")).await?;
    let fail = async |name| {
        let on = CheckOn {
            space: "home",
            project: &team.project,
            commit: "c1",
            name,
        };
        let attempt = team.one.start_check(on, build).await?.unwrap();
        let ended = team.one.end_check(on, attempt, CheckState::Fail, "no");
        assert!(ended.await?);
        Ok::<_, sqlx::Error>(ids(&team.phase(build).await?.waiting))
    };
    let seen = fail("unit").await?;
    assert_eq!(seen.len(), 1);
    team.one.fence(&worker).await?;
    team.one.confirm_stopped(&worker).await?;
    let now = fail("lint").await?;
    assert_eq!(now.len(), 2);
    let shown = Shown {
        generation: 1,
        base: "base",
        save: 1,
        set_aside: None,
        earlier: &[],
        waiting: &seen,
        newer: None,
        joins: None,
        design: None,
    };
    done(team.one.note_now(tap(), build, "Hm", 1, None).await?);
    let order = on("codex", 1);
    let unseen = team.one.resume(tap(), build, shown, order).await?;
    assert_eq!(unseen, refused(Refusal::Outdated), "but a note does");
    let note = team.phase(build).await?.waiting.remove(0).id;
    let shown = Shown {
        waiting: &[note, seen[0]],
        ..shown
    };
    let next = done(team.one.resume(tap(), build, shown, order).await?);
    let batch = team.one.lease(&next.worker, OPEN).await?.unwrap();
    assert_eq!(batch.ids, [now[0], now[1], note], "it gets all three once");
    Ok(())
}

#[tokio::test]
async fn asking_the_lead_names_its_run_and_what_waits_for_it() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let ask = async |id: &str, shown: LeadShown<'_>| {
        let ask = team
            .one
            .ask_lead(tap(), id, 1, shown, "empty", on("codex", 0));
        Ok::<_, sqlx::Error>(match ask.await? {
            Tapped::Done(handed) => Ok(handed.is_some()),
            other => Err(once_or(other).unwrap_err()),
        })
    };
    let lead = async || Ok::<_, sqlx::Error>(team.lead_view(&team.project).await?.unwrap());
    let outdated = Err(Refusal::Outdated);
    let first = team_question(&team, "A?").await?;
    let before = ids(&lead().await?.waiting);
    team_question(&team, "B?").await?;
    let waiting = lead().await?.waiting;
    assert_eq!((&*waiting[0].about, &*waiting[1].text), (&*first, "B?"));
    let both = ids(&waiting);
    assert_eq!((before.len(), both.len()), (1, 2));
    let idle = LeadShown::default();
    for waiting in [&[][..], &before, &[both[0], both[1], 999]] {
        let shown = LeadShown { waiting, ..idle };
        assert_eq!(ask(&first, shown).await?, outdated, "{waiting:?}");
    }
    assert_eq!(lead().await?.run, None);
    let shown = LeadShown {
        waiting: &both,
        ..idle
    };
    assert_eq!(ask(&first, shown).await?, Ok(true));

    // It runs now. That is another screen, and what else waits for it is not this tap's doing.
    let running = LeadShown {
        generation: 1,
        working: true,
        ..idle
    };
    assert_eq!(ask(&first, shown).await?, outdated, "it started since");
    let other = LeadShown {
        generation: 2,
        ..running
    };
    assert_eq!(ask(&first, other).await?, outdated, "another run");
    let third = team_question(&team, "C?").await?;
    assert_eq!(ask(&third, running).await?, Ok(false));
    let worker = team
        .one
        .holder("home", &lead().await?.phase)
        .await?
        .unwrap();
    team.one.finish_lead(&worker, saving(0, "notes")).await?;
    team.one.confirm_stopped(&worker).await?;
    let waiting = &ids(&lead().await?.waiting);
    let ended = LeadShown { waiting, ..running };
    assert_eq!(ask(&third, ended).await?, outdated, "it ended since");
    assert_eq!(lead().await?.run.unwrap().generation, 1, "nothing started");
    let ended = LeadShown {
        working: false,
        ..ended
    };
    assert_eq!(ask(&third, ended).await?, Ok(true));
    Ok(())
}

#[tokio::test]
async fn reopening_names_the_later_work_it_discards() -> Result<()> {
    let team = Team::open().await?;
    let [build, review, _] = &team.phases[..] else {
        panic!()
    };
    let built = team.complete(build, "base", "c1").await?;
    let reopen = async |later: &Screen| {
        let undoes = later.undoes();
        let reopened = team.one.reopen(tap(), &built, undoes, "Ramps").await?;
        Ok::<_, sqlx::Error>(once_or(reopened))
    };
    let outdated = Err(Refusal::Outdated);
    let untouched = team.after(&built).await?;
    // It saves, and stops.
    let started = team
        .one
        .start(tap(), review, "c1", &[], &[], on("codex", 1));
    let worker = done(started.await?).worker;
    team.one.save(&worker, saving(0, "r1")).await?;
    team.one.fence(&worker).await?;
    team.one.confirm_stopped(&worker).await?;
    assert_eq!(reopen(&untouched).await?, outdated, "a save");
    let saved = team.after(&built).await?;
    assert_eq!(saved.saves, [(review.clone(), 1)]);
    // Another one asks.
    let worker = team.resume(review).await?.worker;
    let id = team.ask_as(&worker, 1, &asking("A?")).await?;
    team.one.confirm_stopped(&worker).await?;
    assert_eq!(reopen(&saved).await?, outdated, "a question");
    let asked = team.after(&built).await?;
    let mut reworded = team.after(&built).await?;
    reworded.closes[0].1 = 2;
    assert_eq!(reopen(&reworded).await?, outdated, "another version");
    // The owner answers on another screen.
    let question = team.question(&id).await?;
    let yes = choice(&question, Some(0), "");
    done(team.one.answer_now(tap(), yes, None).await?);
    assert_eq!(reopen(&asked).await?, outdated, "an answer");
    let answered = team.after(&built).await?;
    let worker = team.resume(review).await?.worker;
    let result = team.finish(&worker, 2, "r3").await?;
    assert_eq!(reopen(&answered).await?, outdated, "a result");
    let proposed = team.after(&built).await?;
    done(team.decide(&result, "r3", ACCEPT, "").await?);
    assert_eq!(reopen(&proposed).await?, outdated, "it was accepted");
    assert_eq!(team.statuses().await?[..2], [Status::Done; 2]);
    assert_eq!(reopen(&team.after(&built).await?).await?, Ok(()));
    Ok(())
}

#[tokio::test]
async fn turning_the_lead_off_names_the_run_it_stops() -> Result<()> {
    let team = Team::open().await?;
    let project = &team.project;
    team.set_lead(project, Some("codex")).await?;
    team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    let set = async |account, starts, was, working| {
        let was = Some(("codex", was));
        let set = team
            .one
            .set_lead(tap(), project, account, starts, was, working);
        set.await
    };
    for (account, shown) in [(None, None), (None, Some(2)), (Some("claude"), None)] {
        let old = set(account, true, true, shown).await?;
        assert_eq!(old, refused(Refusal::Outdated), "{account:?} {shown:?}");
    }
    let kept = team.one.save(&lead, saving(0, "notes")).await?;
    assert_eq!(kept, Progress::Saved(1), "it works on");
    // Not even a change that stops nothing goes past a run that the page did not show.
    let late = set(Some("codex"), false, true, None).await?;
    assert_eq!(late, refused(Refusal::Outdated));
    done(set(Some("codex"), false, true, Some(1)).await?);
    let off = set(None, false, false, Some(1)).await?;
    assert_eq!(off, Tapped::Done(Some(lead)));
    Ok(())
}

/// The time of the Lead's newest run is up, whatever its questions say.
async fn run_is_due(team: &Team) -> Result<()> {
    let due = "UPDATE run_deadlines SET at=unixepoch()";
    let changed = sqlx::query(due).execute(&team.raw).await?;
    assert_eq!(changed.rows_affected(), 1);
    Ok(())
}

async fn questions_are_due(team: &Team) -> Result<()> {
    let due = "UPDATE requests SET lead_deadline=unixepoch()";
    sqlx::query(due).execute(&team.raw).await?;
    Ok(())
}

#[tokio::test]
async fn a_lead_that_never_takes_its_question_is_stopped_when_that_is_due() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let id = team_question(&team, "A?").await?;
    let LeadStarted::New(lead) = team.wake(&team.project).await? else {
        panic!()
    };
    let lead = lead.worker;
    assert_eq!(team.one.hand_up_overdue("home").await?, []);
    // The question goes to the owner first, so nothing is with the Lead any more.
    questions_are_due(&team).await?;
    assert_eq!(team.one.hand_up_overdue("home").await?, []);
    assert_eq!(team.with(&id).await?, skipped(Skip::TooLate));
    run_is_due(&team).await?;
    assert_eq!(team.one.hand_up_overdue("work").await?, []);
    let stop = std::slice::from_ref(&lead);
    assert_eq!(team.one.hand_up_overdue("home").await?, stop);
    let late = team.one.save(&lead, saving(0, "notes")).await?;
    assert_eq!(late, Progress::Fenced);
    // It is named until the Host recorded its end, in case the Host died in between.
    assert_eq!(team.two.hand_up_overdue("home").await?, stop);
    team.stopped(&lead, Ending::Stopped).await?;
    assert_eq!(team.one.hand_up_overdue("home").await?, []);
    Ok(())
}

#[tokio::test]
async fn whichever_step_finds_a_lead_out_of_time_ends_it() -> Result<()> {
    for run in [true, false] {
        for step in 0..10 {
            let team = Team::open().await?;
            let project = &team.project;
            team.set_lead(project, Some("codex")).await?;
            let id = team_question(&team, "A?").await?;
            let lead = team.lead().await?;
            let question = team.question(&id).await?;
            let call = Call {
                id: "1",
                tool: "finish",
            };
            assert_eq!(team.one.begin_call(&lead, call, "{}").await?, Begun::New);
            let later = team_question(&team, "B?").await?;
            if run {
                run_is_due(&team).await?;
            } else {
                let due = "UPDATE requests SET lead_deadline=unixepoch() WHERE id=?";
                let due = sqlx::query(due).bind(&id);
                due.execute(&team.raw).await?;
            }
            let store = &team.two;
            let yes = choice(&question, Some(0), "");
            let saving = saving(0, "notes");
            let refused_ = match step {
                0 => store.lease(&lead, OPEN).await?.is_none(),
                1 => store.save(&lead, saving).await? == Progress::Fenced,
                2 => store.finish_lead(&lead, saving).await? == Progress::Fenced,
                3 => store.interpret(&lead, yes, "x", OPEN).await? == Answered::Fenced,
                4 => store.pass_up(&lead, &id, 1, "", None).await? == Moved::Fenced,
                5 => {
                    let call = Call { id: "2", ..call };
                    store.begin_call(&lead, call, "{}").await? == Begun::Fenced
                }
                6 => store.keep_feedback(&lead, "1", "{}").await? == Reported::Fenced,
                7 => team.wake(project).await? == LeadStarted::Busy,
                8 => {
                    let order = on("codex", 0);
                    team.ask_lead(&later, 1, order).await? == refused(Refusal::Outdated)
                }
                _ => true,
            };
            assert!(refused_, "step {step}, run {run}");
            if step < 9 {
                let holder = "SELECT state FROM workers WHERE phase=?";
                let holder = sqlx::query_scalar(holder).bind(&lead.phase);
                let state: String = holder.fetch_one(&team.raw).await?;
                assert_eq!(state, "fenced", "by step {step} itself, run {run}");
            }
            let stop = std::slice::from_ref(&lead);
            assert_eq!(team.one.hand_up_overdue("home").await?, stop, "step {step}");
            if !run {
                assert_eq!(team.with(&id).await?, skipped(Skip::TooLate));
            }
            team.stopped(&lead, Ending::Stopped).await?;
            assert_eq!(team.one.hand_up_overdue("home").await?, []);
            assert!(!team.with(&id).await?.0 && !team.with(&later).await?.0);
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_second_question_gives_a_lead_more_time_but_never_past_half_an_hour() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    let now: i64 = sqlx::query_scalar("SELECT unixepoch()")
        .fetch_one(&team.raw)
        .await?;
    // The seconds the case itself takes do not matter.
    let minutes = async || {
        let left = "SELECT (at-?+30)/60 FROM run_deadlines ORDER BY generation DESC";
        let left = sqlx::query_scalar::<_, i64>(left).bind(now);
        left.fetch_one(&team.raw).await
    };
    let began = async |ago: i64| {
        let moved = "UPDATE runs SET started_at=
            strftime('%Y-%m-%dT%H:%M:%fZ', ?, 'unixepoch')";
        let moved = sqlx::query(moved).bind(now - 60 * ago);
        moved.execute(&team.raw).await
    };
    let due = async |id: &str, minute: i64| {
        let due = "UPDATE requests SET lead_deadline=? WHERE id=?";
        let due = sqlx::query(due).bind(now + 60 * minute).bind(id);
        due.execute(&team.raw).await
    };
    let first = team_question(&team, "A?").await?;
    due(&first, 9).await?;
    let lead = team.lead().await?;
    assert_eq!(minutes().await?, 9, "as long as its question may wait");
    // One that arrives gives no time before the Lead takes it.
    team_question(&team, "B?").await?;
    team.one.save(&lead, saving(0, "notes")).await?;
    assert_eq!(minutes().await?, 9);
    team.one.lease(&lead, OPEN).await?;
    assert_eq!(minutes().await?, 15);
    began(20).await?;
    let third = team_question(&team, "C?").await?;
    team.one.lease(&lead, OPEN).await?;
    assert_eq!(minutes().await?, 15, "it never gets less");
    began(16).await?;
    due(&third, 19).await?;
    team.one.lease(&lead, OPEN).await?;
    assert_eq!(minutes().await?, 15, "30 after its start would be 14");
    began(12).await?;
    team.one.lease(&lead, OPEN).await?;
    assert_eq!(minutes().await?, 18, "30 after its start");
    assert_eq!(team.one.hand_up_overdue("home").await?, []);
    // The next run has its own time, also before it takes anything.
    let next = team_question(&team, "D?").await?;
    due(&next, 7).await?;
    team.one.finish_lead(&lead, saving(1, "notes")).await?;
    team.one.confirm_stopped(&lead).await?;
    let started = team.wake(&team.project).await?;
    assert!(matches!(started, LeadStarted::New(_)), "{started:?}");
    assert_eq!(minutes().await?, 7);
    Ok(())
}

#[tokio::test]
async fn a_lead_from_before_runs_had_deadlines_gets_a_quarter_of_an_hour() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    let task_worker = team.start(&team.phases[0]).await?;
    for (minutes, late) in [(14, false), (15, true)] {
        let old = "DELETE FROM run_deadlines";
        sqlx::query(old).execute(&team.raw).await?;
        let old = "UPDATE runs SET started_at=
            strftime('%Y-%m-%dT%H:%M:%fZ', unixepoch()-60*?, 'unixepoch')";
        let old = sqlx::query(old).bind(minutes);
        old.execute(&team.raw).await?;
        let stopped = team.one.hand_up_overdue("home").await?;
        assert_eq!(!stopped.is_empty(), late, "after {minutes}");
        assert!(stopped.iter().all(|worker| *worker == lead));
    }
    let saved = team.one.save(&task_worker, saving(0, "c1")).await?;
    assert_eq!(saved, Progress::Saved(1), "a task's worker has none");
    Ok(())
}

#[tokio::test]
async fn a_lead_that_somebody_stops_is_not_named_as_overdue() -> Result<()> {
    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    done(team.one.stop(tap(), &lead.phase, 1).await?);
    run_is_due(&team).await?;
    questions_are_due(&team).await?;
    assert_eq!(team.one.hand_up_overdue("home").await?, []);

    let team = Team::open().await?;
    team.set_lead(&team.project, Some("codex")).await?;
    team_question(&team, "A?").await?;
    let lead = team.lead().await?;
    let stopped = team.set_lead(&team.project, None).await?;
    assert_eq!(stopped, Some(lead));
    assert_eq!(team.one.hand_up_overdue("home").await?, []);
    Ok(())
}
