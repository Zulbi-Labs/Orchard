// Guards rights, tap, data: one tap accepts exactly the list that was on screen, all or nothing
// Runs with: rights
// In Orchard: yes
//! The Lead proposes a list of new tasks, and the owner accepts exactly that list, without what they
//! leave out, or nothing. The contract is in `contracts/proposal`. The Host and the Lead are stand-ins.

#[allow(dead_code)] // Each journey uses its own part of it.
mod cuts;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;

use std::{
    collections::{BTreeMap, BTreeSet},
    future::{Future, poll_fn},
    pin::pin,
};

use cuts::cut_short;
use desk::*;
use orchard_core::{
    AccountKind, Budget, RoutePolicy,
    accept::CHECKS_ACCEPT,
    beforehand::Ended,
    handoff::Blocked,
    phase::{Blocker, Status},
    point::Point,
    priority::{Priority, SaidBy},
    wait::{Refused, Step},
};
use orchard_store::{
    Accept, Advice, Agent, Aim, Asks, Chosen, Completing, Ending, Handed, LeadSaid, Left, Line,
    LineWait, List, Misfit, NewDraft, NewWords, NotAccepted, On, OpenList, Optional, Order,
    OwnWords, Part, ProjectView, Proposed, Refusal, Running, Saving, Settings, StartsOn, Store,
    Suggested, TalkShown, Tap, Tapped, Unfit, UpTo, UpstreamView, Word, Worker, Workflow,
    WorkflowPhase,
};
use sqlx::Result;

const CHANGE: &str = "engineering/small-change";

fn workflows() -> BTreeMap<String, Workflow> {
    let phases = PHASES.map(|name| WorkflowPhase {
        name: name.into(),
        purpose: "Do it".into(),
        proof: "It works".into(),
        read_only: name == "Review",
        review: false,
        part_of: None,
        parallel: false,
        shares_agent: false,
        designs: false,
        skills: vec!["review".into()],
    });
    let change = Workflow {
        origin: None,
        name: "Build a change".into(),
        snapshot: r#"{"version":1}"#.into(),
        phases: phases.into(),
        optional: vec![],
    };
    let unused = Workflow {
        origin: None,
        name: "Unused".into(),
        snapshot: "{}".into(),
        phases: vec![],
        optional: vec![],
    };
    BTreeMap::from([(CHANGE.into(), change), ("unused".into(), unused)])
}

/// The snapshots that the Host reads from the packs at the tap.
fn today() -> BTreeMap<String, String> {
    let all = workflows().into_iter();
    all.map(|(name, one)| (name, one.snapshot)).collect()
}

fn line(key: &str, title: &str) -> Line {
    Line {
        key: key.into(),
        title: title.into(),
        outcome: "A file".into(),
        ask_me: vec![],
        workflow: CHANGE.into(),
        initiative: None,
        flag: None,
        thread: None,
        priority: None,
        waits: vec![],
        draft: None,
        design: format!("How {title} works"),
        is_brief: false,
        accept: false,
        starts: None,
        optional: vec![],
    }
}

fn wait(on: On, until: Point) -> LineWait {
    LineWait {
        step: Step::Phase(1),
        on,
        until,
        why: "It calls that code".into(),
    }
}

fn new(key: &str) -> On {
    On::New(key.into())
}

/// The example of the contract. The first task starts by itself and the second one waits for it.
fn example() -> List {
    let format = Line {
        accept: true,
        starts: Some(Suggested {
            agents: BTreeMap::new(),
            account: "codex".into(),
            phases: PHASES.map(str::to_owned).into(),
        }),
        ..line("format", "Write a month as CSV")
    };
    let button = Line {
        waits: vec![wait(new("format"), Point::Merged)],
        priority: Some("high".into()),
        ..line("button", "Export button")
    };
    List {
        why: "Times can leave Tide as a file.".into(),
        tasks: vec![format, button],
    }
}

type Starts = BTreeMap<&'static str, &'static str>;

fn starts() -> Starts {
    BTreeMap::from([("format", "codex")])
}

type Accepted = std::result::Result<Tapped<BTreeMap<String, String>>, NotAccepted>;

/// What the owner's page shows beside the list, and what they choose.
struct Screen {
    limits: Vec<String>,
    checks_accept: Vec<(&'static str, &'static str)>,
    drafts: bool,
    leaves: BTreeSet<&'static str>,
    starts: Starts,
    asks: BTreeMap<&'static str, Asks>,
    kind: AccountKind,
    policy: RoutePolicy,
    base: String,
    from: String,
    flags: BTreeMap<String, Option<String>>,
    usual: Option<Option<Agent>>,
    pause: Option<i64>,
}

impl Screen {
    /// As it is now.
    async fn of(store: &Store, number: i64) -> Result<Self> {
        let view = store.proposal("home", number).await?;
        let limits = view
            .iter()
            .flat_map(|v| {
                v.list
                    .tasks
                    .iter()
                    .filter_map(move |line| v.limits.get(&line.key)?.shown.clone())
            })
            .collect();
        let (project, base, flags) = view
            .map(|view| (view.project, view.base, view.flags))
            .unwrap_or_default();
        let projects = store.projects("home").await?;
        let its = projects.iter().find(|one| one.id == project);
        Ok(Self {
            limits,
            checks_accept: vec![],
            drafts: false,
            leaves: BTreeSet::new(),
            starts: starts(),
            asks: BTreeMap::new(),
            kind: AccountKind::Codex,
            policy: order().policy,
            base,
            from: its.map_or_else(String::new, ProjectView::starts_from),
            flags,
            usual: None,
            pause: None,
        })
    }

    async fn accept(&self, store: &Store, tap: Tap<'_>, number: i64) -> Result<Accepted> {
        self.accept_with(store, tap, number, &BTreeMap::new()).await
    }

    async fn accept_with(
        &self,
        store: &Store,
        tap: Tap<'_>,
        number: i64,
        optional: &BTreeMap<&str, Vec<Chosen>>,
    ) -> Result<Accepted> {
        let on = StartsOn {
            kind: self.kind,
            policy: self.policy,
            signed_in: Some("drew"),
        };
        let accounts = self.starts.values().map(|account| (*account, on));
        let bound = orchard_core::may_create::Bound::default();
        let accept = Accept {
            limits: &self.limits,
            agents: &BTreeMap::new(),
            tries: 2,
            checks_accept: &self.checks_accept,
            request_checks: false,
            number,
            leaves: &self.leaves,
            starts: &self.starts,
            asks: &self.asks,
            accounts: &accounts.collect(),
            base: &self.base,
            starts_from: &self.from,
            flags: &self.flags,
            usual: self.usual.as_ref().map(Option::as_ref),
            pause: self.pause,
            drafts: self.drafts.then_some(orchard_store::DraftRight {
                bound: &bound,
                kind: "letter",
                digest: "files",
                says: "Open the work as a draft.",
            }),
            optional,
        };
        store.accept_proposal(tap, accept, &today()).await
    }
}

impl Desk {
    /// The owner writes to the project's Lead, and that starts it.
    async fn lead(&self) -> Result<Worker> {
        self.lead_of(&self.project).await
    }

    async fn lead_of(&self, project: &str) -> Result<Worker> {
        let lead = (self.store).set_lead(tap(), project, Some("codex"), false, None, None);
        done(lead.await?);
        let (shown, says) = (TalkShown::default(), Some("Plan the export.".into()));
        let wrote = (self.store).write_to_lead(tap(), project, says, shown, "base", order());
        Ok(done(wrote.await?).unwrap().worker)
    }

    async fn sends(&self, lead: &Worker, call: &str, list: &List) -> Result<i64> {
        self.sends_for(lead, call, None, list).await
    }

    async fn sends_for(
        &self,
        lead: &Worker,
        call: &str,
        message: Option<i64>,
        list: &List,
    ) -> Result<i64> {
        let workflows = workflows();
        let sent = self.store.propose(lead, call, message, list, &workflows);
        let proposed = sent.await?;
        let Proposed::Open(number) = proposed else {
            panic!("{proposed:?}")
        };
        Ok(number)
    }

    async fn accepts(&self, tap: Tap<'_>, number: i64) -> Result<Accepted> {
        self.accepts_with(tap, number, &starts()).await
    }

    async fn accepts_with(&self, tap: Tap<'_>, number: i64, starts: &Starts) -> Result<Accepted> {
        let screen = Screen {
            starts: starts.clone(),
            ..Screen::of(&self.store, number).await?
        };
        screen.accept(&self.store, tap, number).await
    }

    async fn count(&self) -> Result<usize> {
        Ok(self.store.tasks("home").await?.len())
    }

    async fn is_open(&self, number: i64) -> Result<bool> {
        let open = self.store.open_proposals("home").await?;
        Ok(open.iter().any(|open| open.number == number))
    }
}

fn unfit<T>(line: &str, why: Unfit) -> std::result::Result<T, NotAccepted> {
    let line = line.into();
    Err(NotAccepted::Misfit(Misfit { line, why }))
}

async fn with_checks() -> Result<Desk> {
    let desk = Desk::open().await?;
    let was = Settings {
        name: "Orchard",
        base: "main",
        checks: &[],
    };
    let checks = [("Tests".to_owned(), vec!["true".to_owned()]).into()];
    let now = Settings {
        checks: &checks,
        ..was
    };
    done(
        desk.store
            .change_project(tap(), &desk.project, now, was)
            .await?,
    );
    Ok(desk)
}

#[tokio::test]
async fn the_tick_is_for_exactly_the_named_steps_even_when_a_setting_changes() -> Result<()> {
    use orchard_core::accept::Who;
    use orchard_store::{Accepts, SetNow, SetPhase, SetWhoAccepts};
    let desk = with_checks().await?;
    let store = &desk.store;
    let lead = desk.lead().await?;
    let mut flows = workflows();
    flows.get_mut("unused").unwrap().phases = flows[CHANGE].phases.clone();
    let mut list = example();
    list.tasks[1].accept = true;
    list.tasks[1].workflow = "unused".into();
    let Proposed::Open(number) = store.propose(&lead, "c1", None, &list, &flows).await? else {
        panic!()
    };
    let mut screen = Screen::of(store, number).await?;
    screen.starts.insert("button", "codex");
    screen.checks_accept = vec![("format", "Implement"), ("format", "Verify")];
    let stale = Ok(Tapped::Refused(Refusal::Outdated));
    assert_eq!(screen.accept(store, tap(), number).await?, stale);
    let phases = PHASES.map(|name| SetPhase {
        read_only: name == "Review",
        is_review: false,
        designs: false,
        accepts: Accepts {
            phase: name.into(),
            who: Who::Owner,
            needs: vec![],
        },
    });
    let setting = SetWhoAccepts {
        fingerprint: "shown",
        workflow: "unused",
        snapshot: "{}",
        lead: None,
        phases: &phases,
    };
    let set = done(
        store
            .set_who_accepts(tap(), &desk.project, setting, None)
            .await?,
    );
    assert!(matches!(set, SetNow::Set(_)));
    for wrong in [
        vec![("button", "Implement"), ("button", "Verify")],
        vec![("format", "Implement"), ("format", "Review")],
        vec![
            ("format", "Implement"),
            ("format", "Verify"),
            ("button", "Implement"),
            ("button", "Verify"),
        ],
    ] {
        let right = std::mem::replace(&mut screen.checks_accept, wrong);
        assert_eq!(screen.accept(store, tap(), number).await?, stale);
        screen.checks_accept = right;
    }
    assert_eq!(desk.count().await?, 0);
    let tasks = done(screen.accept(store, tap(), number).await?.unwrap());
    for (key, allowed) in [("format", true), ("button", false)] {
        let task = store.task("home", &tasks[key]).await?.unwrap();
        assert_eq!(
            task.summary
                .plan
                .starts
                .unwrap()
                .says
                .contains(CHECKS_ACCEPT),
            allowed
        );
    }
    Ok(())
}

#[tokio::test]
async fn one_tap_creates_exactly_the_list_and_keeps_who_decided() -> Result<()> {
    let mut desk = with_checks().await?;
    let lead = desk.lead().await?;
    let number = desk.sends(&lead, "c1", &example()).await?;
    assert_eq!(desk.sends(&lead, "c1", &example()).await?, number);
    assert_eq!(desk.count().await?, 0, "until the tap no task exists");
    // It waits for the owner, not for the Lead.
    desk.store.fence(&lead).await?;
    desk.store.end_run(&lead, Ending::Stopped, "", None).await?;
    desk.restart().await?;
    let store = &desk.store;
    let open = store.open_proposals("home").await?;
    let (project, message) = (desk.project.clone(), None);
    let there = OpenList {
        project,
        message,
        number,
        at: open[0].at.clone(),
    };
    assert_eq!(open, [there]);
    let shown = store.proposal("home", number).await?.unwrap();
    assert_eq!((&shown.list, shown.decision), (&example(), None));
    assert_eq!((&*shown.account, &shown.run), ("codex", &lead));
    assert_eq!(shown.workflows.len(), 1, "only what the list names");

    let mut screen = Screen::of(store, number).await?;
    screen.checks_accept = vec![("format", "Implement"), ("format", "Verify")];
    let tasks = done(screen.accept(store, named("yes"), number).await?.unwrap());
    let (format, button) = (&tasks["format"], &tasks["button"]);
    let same = screen.accept(store, named("yes"), number).await?;
    screen.checks_accept.pop();
    assert_eq!(
        screen.accept(store, named("yes"), number).await?,
        Ok(Tapped::Refused(Refusal::Conflict))
    );
    assert_eq!(same, Ok(Tapped::Repeat(number.to_string())));
    let second = desk.accepts(tap(), number).await?;
    assert_eq!(second, Ok(Tapped::Refused(Refusal::Outdated)));
    let late = store.decline_proposal(tap(), number).await?;
    assert_eq!(late, Tapped::Refused(Refusal::Outdated));
    assert_eq!(desk.count().await?, 2);
    assert!(!desk.is_open(number).await?);

    let decision = store.proposal("home", number).await?.unwrap().decision;
    let decision = decision.unwrap();
    assert!(decision.accepted);
    assert_eq!((&*decision.decided_by, &*decision.who), ("owner", "drew"));
    assert_eq!(decision.permission, "own_tap");
    let chosen = BTreeMap::from([("format".to_owned(), "codex".to_owned())]);
    assert_eq!((decision.starts, &decision.tasks), (chosen, &tasks));
    let approved = "SELECT line, publication FROM proposal_tasks ORDER BY line";
    let approved: Vec<(String, Option<i64>)> =
        sqlx::query_as(approved).fetch_all(&desk.raw).await?;
    let expected = [("button".into(), None), ("format".into(), Some(1))];
    assert_eq!(approved, expected);

    let first = store.task("home", format).await?.unwrap();
    assert_eq!(first.summary.title, "Write a month as CSV");
    assert_eq!(first.summary.workflow, "Build a change");
    assert_eq!(first.text, "How Write a month as CSV works");
    assert_eq!(first.revisions[0].author, "codex", "the Lead wrote it");
    assert_eq!(first.summary.publication.as_ref().unwrap().by, "drew");
    let starts = first.summary.plan.starts.as_ref().unwrap();
    assert_eq!(starts.tries, 2);
    assert!(starts.says.contains(CHECKS_ACCEPT), "{}", starts.says);
    let second = store.task("home", button).await?.unwrap();
    assert!(second.summary.publication.is_none(), "it is a draft");
    let ranked =
        [&first.summary, &second.summary].map(|task| (task.ranked.priority, task.ranked.by));
    let expected = [
        (Priority::Normal, SaidBy::Nobody),
        (Priority::High, SaidBy::Own),
    ];
    assert_eq!(
        ranked, expected,
        "what the Lead proposed and the owner accepted"
    );
    let waits = &second.summary.plan.waits;
    assert_eq!((&waits[0].wait.on, waits[0].by_owner), (format, true));

    // Nothing started in the tap. The first one may, and the second one needs a merge and a tap.
    let ready = store.to_start("home").await?;
    assert_eq!((ready.len(), &ready[0].task), (1, format));
    for (position, name) in PHASES.into_iter().enumerate() {
        let mut started = desk.start_approved().await?;
        let (phase, handed) = started.pop().unwrap();
        assert_eq!((&*phase, started.len()), (name, 0));
        store.lease(&handed.worker, order().policy).await?;
        let result = desk.propose(&handed).await?;
        while let Some(next) = store.next_check("home", &desk.project).await? {
            let on = orchard_store::CheckOn {
                space: "home",
                project: &desk.project,
                commit: &next.commit,
                name: &next.name,
            };
            let attempt = store.start_check(on, &next.phase).await?.unwrap();
            assert!(
                store
                    .end_check(on, attempt, orchard_store::CheckState::Pass, "")
                    .await?
            );
        }
        let view = store.task("home", format).await?.unwrap();
        let checks = view.phases[position]
            .checks
            .iter()
            .map(|c| (c.name.clone(), c.state, c.attempt))
            .collect::<Vec<_>>();
        assert_eq!(checks.len(), 1);
        done(
            store
                .decide(
                    tap(),
                    orchard_store::Decide {
                        touched: None,
                        result: &result,
                        commit: "base",
                        publication: 1,
                        checks: &checks,
                        verdict: orchard_store::Verdict::Accept {
                            despite_checks: false,
                        },
                        note: "",
                    },
                )
                .await?,
        );
    }
    desk.approve(button).await?;
    let held = Status::Blocked(Blocker::OtherTask);
    assert_eq!(desk.phases(button).await?[0].1, held);
    desk.merged(format, true).await?;
    assert_eq!(desk.phases(button).await?[0].1, Status::Ready);
    assert!(desk.start_approved().await?.is_empty());
    Ok(())
}

/// The case that fails in the contract: the account cannot be used any more.
#[tokio::test]
async fn one_line_that_cannot_start_creates_nothing_until_it_asks_first() -> Result<()> {
    let desk = Desk::open().await?;
    let number = desk.sends(&desk.lead().await?, "c1", &example()).await?;
    let screen = Screen {
        policy: RoutePolicy {
            grant_active: false,
            ..order().policy
        },
        ..Screen::of(&desk.store, number).await?
    };
    let refused = screen.accept(&desk.store, tap(), number).await?;
    let denied = Refusal::Handoff(Blocked::Denied);
    assert_eq!(refused, unfit("format", Unfit::Start(denied)));
    assert_eq!(
        desk.count().await?,
        0,
        "not even the one that starts nothing"
    );
    assert!(desk.is_open(number).await?);

    // A line whose design is a draft cannot start, whatever the tap says.
    let both = BTreeMap::from([("button", "codex")]);
    let refused = desk.accepts_with(tap(), number, &both);
    assert_eq!(refused.await?, unfit("button", Unfit::CannotStart));

    let none = BTreeMap::new();
    let accept = desk.accepts_with(tap(), number, &none);
    let tasks = done(accept.await?.unwrap());
    assert!(desk.store.to_start("home").await?.is_empty());
    assert_eq!(desk.phases(&tasks["format"]).await?[0].1, Status::Ready);
    Ok(())
}

impl Desk {
    /// The owner leaves these lines out, and these start by themselves.
    async fn accepts_without(
        &self,
        tap: Tap<'_>,
        number: i64,
        leaves: &[&'static str],
        starts: Starts,
    ) -> Result<Accepted> {
        let screen = Screen {
            leaves: leaves.iter().copied().collect(),
            starts,
            ..Screen::of(&self.store, number).await?
        };
        screen.accept(&self.store, tap, number).await
    }
}

/// What the owner leaves out is no task, and the rest is created, approved and started as if the Lead
/// had never proposed the other one.
#[tokio::test]
async fn the_owner_leaves_out_a_line_and_accepts_the_rest() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let list = says_nothing_of_starts();
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    // What waits for a line cannot stay without it. Its wait would be gone, and it could start too early.
    let alone = desk.accepts_without(tap(), number, &["format"], Starts::new());
    let why = Unfit::LeftOut(new("format"));
    assert_eq!(alone.await?, unfit("button", why));
    // What is left out cannot start either.
    let left = desk.accepts_without(tap(), number, &["button"], [("button", "codex")].into());
    assert_eq!(left.await?, unfit("button", Unfit::CannotStart));
    let every = desk.accepts_without(tap(), number, &["format", "button", "draft"], Starts::new());
    assert_eq!(every.await?, Err(NotAccepted::NothingLeft));
    let unknown = desk.accepts_without(tap(), number, &["else"], Starts::new());
    let why = NotAccepted::NoSuchLine("else".into());
    assert_eq!(unknown.await?, Err(why));
    assert_eq!(desk.count().await?, 0);
    assert!(desk.is_open(number).await?);

    let accept = desk.accepts_without(named("yes"), number, &["button"], starts());
    let tasks = done(accept.await?.unwrap());
    assert_eq!(Vec::from_iter(tasks.keys()), ["draft", "format"]);
    assert_eq!(desk.count().await?, 2);
    assert!(!desk.is_open(number).await?);
    let ready = store.to_start("home").await?;
    assert_eq!((ready.len(), &ready[0].task), (1, &tasks["format"]));
    let draft = store.task("home", &tasks["draft"]).await?.unwrap();
    assert!(draft.summary.publication.is_none(), "it is still a draft");
    let shown = store.proposal("home", number).await?.unwrap();
    assert_eq!(shown.left_out(), ["Export button"]);
    assert_eq!(shown.list, list, "the whole list is kept");
    // The same tap again shows what it did, and one that leaves out something else is another tap.
    let same = desk.accepts_without(named("yes"), number, &["button"], starts());
    assert_eq!(same.await?, Ok(Tapped::Repeat(number.to_string())));
    let other = desk.accepts_without(named("yes"), number, &[], starts());
    assert_ne!(other.await?, Ok(Tapped::Repeat(number.to_string())));
    assert_eq!(desk.count().await?, 2);
    Ok(())
}

/// One line that cannot be created any more holds back the others only until the owner leaves it out.
#[tokio::test]
async fn a_line_that_does_not_fit_any_more_can_be_left_out() -> Result<()> {
    let desk = Desk::open().await?;
    let there = desk.ready("There").await?;
    let mut list = says_nothing_of_starts();
    list.tasks[2].waits = vec![wait(On::Task(there.clone()), Point::Merged)];
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    desk.drop(&there).await?;
    let refused = desk.accepts(tap(), number).await?;
    assert_eq!(refused, unfit("draft", Unfit::Dropped(there)));
    let accept = desk.accepts_without(tap(), number, &["draft"], starts());
    assert_eq!(done(accept.await?.unwrap()).len(), 2);

    // Its workflow is not in the packs of today any more.
    let desk = Desk::open().await?;
    let (mut list, mut then) = (says_nothing_of_starts(), workflows());
    then.insert("gone".into(), then[CHANGE].clone());
    list.tasks[2].workflow = "gone".into();
    let lead = desk.lead().await?;
    let sent = desk.store.propose(&lead, "c1", None, &list, &then);
    let Proposed::Open(number) = sent.await? else {
        panic!("this list fits")
    };
    let refused = desk.accepts(tap(), number).await?;
    assert_eq!(refused, Err(NotAccepted::WorkflowChanged("gone".into())));
    let accept = desk.accepts_without(tap(), number, &["draft"], starts());
    assert_eq!(done(accept.await?.unwrap()).len(), 2);
    Ok(())
}

/// Three tasks, and the Lead says of none that it starts by itself: one that nothing holds, one that
/// waits for it, and one whose design is a draft.
fn says_nothing_of_starts() -> List {
    let accepted = |key, title| Line {
        accept: true,
        ..line(key, title)
    };
    List {
        why: "Times can leave Tide as a file.".into(),
        tasks: vec![
            accepted("format", "Write a month as CSV"),
            Line {
                waits: vec![wait(new("format"), Point::Merged)],
                ..accepted("button", "Export button")
            },
            line("draft", "Export a year"),
        ],
    }
}

/// The owner's tap approves the design, and so it can let the work start too.
#[tokio::test]
async fn an_approved_task_starts_when_ready_also_if_the_lead_said_nothing() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let list = says_nothing_of_starts();
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    let shown = store.proposal("home", number).await?.unwrap();
    let may = (shown.list.tasks.iter()).map(|line| shown.may_start(line, &[]));
    let every = Some(PHASES.map(str::to_owned).to_vec());
    assert_eq!(Vec::from_iter(may), [every.clone(), every, None]);

    // Approving the design stays a right of its own, whatever the tap says.
    let all = BTreeMap::from([("format", "codex"), ("draft", "codex")]);
    let refused = desk.accepts_with(tap(), number, &all).await?;
    assert_eq!(refused, unfit("draft", Unfit::CannotStart));
    assert_eq!(desk.count().await?, 0);

    let both = BTreeMap::from([("format", "codex"), ("button", "codex")]);
    let tasks = desk.accepts_with(named("yes"), number, &both).await?;
    let tasks = done(tasks.unwrap());
    let [format, button, draft] = ["format", "button", "draft"].map(|key| &tasks[key]);
    let same = desk.accepts_with(named("yes"), number, &both).await?;
    assert_eq!(same, Ok(Tapped::Repeat(number.to_string())));
    assert_eq!(desk.count().await?, 3);
    let approvals = "SELECT count(*) FROM beforehand";
    let approvals: i64 = sqlx::query_scalar(approvals).fetch_one(&desk.raw).await?;
    assert_eq!(approvals, 2, "one for each of the two, and none twice");

    // Every phase in its turn, and nothing of the others.
    for name in PHASES {
        let ready = store.to_start("home").await?;
        assert_eq!((ready.len(), &ready[0].task), (1, format));
        let mut started = desk.start_approved().await?;
        let (phase, handed) = started.pop().unwrap();
        assert_eq!((&*phase, started.len()), (name, 0));
        desk.finish(&handed).await?;
    }
    assert!(store.to_start("home").await?.is_empty());
    desk.merged(format, true).await?;
    let ready = store.to_start("home").await?;
    assert_eq!((ready.len(), &ready[0].task), (1, button));
    assert!(desk.phases(draft).await?.iter().all(|phase| phase.2 == 0));
    // Its own approval lets nothing start that nobody was asked about.
    desk.approve(draft).await?;
    assert_eq!(store.to_start("home").await?.len(), 1);
    Ok(())
}

/// "Accept, start later" pauses nothing. Each task is ready as soon as nothing holds it.
#[tokio::test]
async fn a_list_that_starts_later_waits_for_a_tap_on_each_task() -> Result<()> {
    let desk = Desk::open().await?;
    let list = says_nothing_of_starts();
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    let tasks = desk.accepts_with(tap(), number, &BTreeMap::new()).await?;
    let tasks = done(tasks.unwrap());
    let first = async |key: &str| -> Result<Status> { Ok(desk.phases(&tasks[key]).await?[0].1) };
    assert_eq!(first("format").await?, Status::Ready);
    assert_eq!(first("button").await?, Status::Blocked(Blocker::OtherTask));
    assert!(matches!(first("draft").await?, Status::Blocked(_)));
    desk.approve(&tasks["draft"]).await?;
    assert_eq!(first("draft").await?, Status::Ready);
    desk.accept_all(&tasks["format"]).await?;
    desk.merged(&tasks["format"], true).await?;
    assert_eq!(first("button").await?, Status::Ready);
    assert!(desk.store.to_start("home").await?.is_empty());
    Ok(())
}

/// A line that neither the Lead nor the owner gave an agent takes the project's. If that is another
/// one by the time of the tap, the page showed something else than what would start.
#[tokio::test]
async fn the_usual_agent_is_the_one_on_screen() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let list = says_nothing_of_starts();
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    let agent = |model: Option<&str>| Agent {
        account: "codex".into(),
        asks: Asks {
            model: model.map(str::to_owned),
            effort: None,
        },
    };
    let tapped = async |request, agent: Option<Agent>| {
        let screen = Screen {
            usual: Some(agent),
            ..Screen::of(store, number).await?
        };
        screen.accept(store, named(request), number).await
    };
    let outdated = Ok(Tapped::Refused(Refusal::Outdated));
    assert_eq!(tapped("early", Some(agent(None))).await?, outdated);
    let project = &desk.project;
    let six = agent(Some("six"));
    done((store.choose_agent(tap(), project, Some(&six), None)).await?);
    // It had none on screen, or one that asks for something else.
    assert_eq!(tapped("none", None).await?, outdated);
    assert_eq!(tapped("other", Some(agent(None))).await?, outdated);
    assert_eq!(desk.count().await?, 0);

    done(tapped("yes", Some(six.clone())).await?.unwrap());
    // The same tap is known again also after the project took another one, and says one thing only.
    done((store.choose_agent(tap(), project, None, Some(&six))).await?);
    let same = tapped("yes", Some(six)).await?;
    assert_eq!(same, Ok(Tapped::Repeat(number.to_string())));
    let conflict = Ok(Tapped::Refused(Refusal::Conflict));
    assert_eq!(tapped("yes", None).await?, conflict);
    Ok(())
}

/// “Nothing starts before the project goes on” has to hold for as long as the page says it, and a
/// page that shows no pause promises a start.
#[tokio::test]
async fn the_pause_is_the_one_on_screen() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let (project, lead) = (&desk.project, desk.lead().await?);
    let number = desk.sends(&lead, "c1", &example()).await?;
    let tapped = async |request, number, pause, starts| {
        let screen = Screen {
            pause,
            starts,
            ..Screen::of(store, number).await?
        };
        screen.accept(store, named(request), number).await
    };
    let outdated = Ok(Tapped::Refused(Refusal::Outdated));
    assert_eq!(tapped("early", number, Some(1), starts()).await?, outdated);
    done(store.pause(tap(), project, 0, Running::MayFinish).await?);
    // Also a page from before that says nothing of it.
    assert_eq!(tapped("none", number, None, starts()).await?, outdated);
    assert_eq!(tapped("other", number, Some(2), starts()).await?, outdated);
    done(store.go_on(tap(), project, 1, &[]).await?);
    assert_eq!(tapped("late", number, Some(1), starts()).await?, outdated);
    assert_eq!(desk.count().await?, 0);

    done(store.pause(tap(), project, 1, Running::MayFinish).await?);
    let yes = tapped("yes", number, Some(2), starts()).await?;
    done(yes.unwrap());
    // The same tap is known again also after the project went on, and says one thing only.
    let ready = store.starts_when_it_goes_on("home", project).await?;
    let ready = Vec::from_iter(ready.into_iter().map(|one| (one.phase, one.approval)));
    assert_eq!(ready.len(), 1, "it waited for the pause");
    done(store.go_on(tap(), project, 2, &ready).await?);
    let same = tapped("yes", number, Some(2), starts()).await?;
    assert_eq!(same, Ok(Tapped::Repeat(number.to_string())));
    let conflict = Ok(Tapped::Refused(Refusal::Conflict));
    assert_eq!(tapped("yes", number, None, starts()).await?, conflict);

    // Where nothing starts, a pause is no news.
    let second = desk.sends(&lead, "c2", &example()).await?;
    done(store.pause(tap(), project, 2, Running::MayFinish).await?);
    done(tapped("later", second, None, Starts::new()).await?.unwrap());
    Ok(())
}

/// The owner takes another account than the one that the Lead suggested.
#[tokio::test]
async fn the_owner_chooses_the_account() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let other = AccountKind::Codex;
    store
        .save_account("home", "second", "Second", other)
        .await?;
    let budget = store.set_budget(tap(), "second", Budget::NoLimit, Budget::NotSet);
    done(budget.await?);
    let number = desk.sends(&desk.lead().await?, "c1", &example()).await?;
    let chosen = BTreeMap::from([("format", "second")]);
    let accept = desk.accepts_with(named("yes"), number, &chosen);
    done(accept.await?.unwrap());
    // The same tap cannot say something else the next time.
    let conflict = desk.accepts(named("yes"), number).await?;
    assert_eq!(conflict, Ok(Tapped::Refused(Refusal::Conflict)));
    assert_eq!(store.to_start("home").await?[0].account, "second");
    Ok(())
}

/// They also choose what the workers of a line ask their tool for. Nothing else can start then.
#[tokio::test]
async fn the_owner_chooses_the_model_of_a_line() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let number = desk.sends(&desk.lead().await?, "c1", &example()).await?;
    let asks = Asks {
        model: Some("six".into()),
        effort: Some("ultra".into()),
    };
    let mut screen = Screen::of(store, number).await?;
    screen.asks.insert("format", asks.clone());
    let accept = async |screen: &Screen| screen.accept(store, named("yes"), number).await;
    let tasks = done(accept(&screen).await?.unwrap());
    assert!(matches!(accept(&screen).await?, Ok(Tapped::Repeat(_))));
    let without = desk.accepts(named("yes"), number).await?;
    assert_eq!(without, Ok(Tapped::Refused(Refusal::Conflict)));

    let one = store.to_start("home").await?.remove(0);
    assert_eq!((&one.task, &one.asks), (&tasks["format"], &asks));
    let order = Order {
        plan: desk.plan(&one.task).await?.version,
        ..order()
    };
    let start =
        async |order| (store.start_approved("home", &one.phase, "base", order, Some("drew"))).await;
    let other = Refusal::Handoff(Blocked::AskOwner);
    assert_eq!(start(order).await?.unwrap_err(), other);
    let asks = &one.asks;
    let handed = start(Order { asks, ..order }).await?.unwrap();
    let standing = store.standing(&handed.worker).await?.unwrap();
    assert_eq!(&standing.asks, asks);
    Ok(())
}

#[tokio::test]
async fn only_the_newest_list_as_it_was_shown_counts() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let lead = desk.lead().await?;
    let old = desk.sends(&lead, "c1", &example()).await?;
    let newer = desk.sends(&lead, "c2", &example()).await?;
    assert!(newer > old && !desk.is_open(old).await?);
    let outdated = Tapped::Refused(Refusal::Outdated);
    assert_eq!(desk.accepts(tap(), old).await?, Ok(outdated));
    let missing = desk.accepts(tap(), newer + 1).await?;
    assert_eq!(missing, Ok(Tapped::Refused(Refusal::Missing)));

    // The phases on screen would not be those that run.
    let mut later = today();
    later.insert(CHANGE.into(), r#"{"version":2}"#.into());
    let screen = Screen::of(store, newer).await?;
    let accept = Accept {
        limits: &[],
        agents: &BTreeMap::new(),
        tries: 0,
        checks_accept: &[],
        request_checks: false,
        leaves: &BTreeSet::new(),
        number: newer,
        starts: &BTreeMap::new(),
        asks: &BTreeMap::new(),
        accounts: &BTreeMap::new(),
        base: &screen.base,
        starts_from: &screen.from,
        flags: &screen.flags,
        usual: None,
        pause: None,
        drafts: None,
        optional: &BTreeMap::new(),
    };
    for workflows in [later, BTreeMap::new()] {
        let refused = store.accept_proposal(tap(), accept, &workflows);
        let changed = NotAccepted::WorkflowChanged(CHANGE.into());
        assert_eq!(refused.await?, Err(changed));
    }

    // Nor would the checks be those that test it.
    let was = Settings {
        name: "Orchard",
        base: "main",
        checks: &[],
    };
    let checks = [("Tests".to_owned(), vec!["true".to_owned()]).into()];
    let now = Settings {
        checks: &checks,
        ..was
    };
    done(store.change_project(tap(), &desk.project, now, was).await?);
    let refused = desk.accepts(tap(), newer).await?;
    assert_eq!(refused, Err(NotAccepted::ChecksChanged));
    assert!(desk.is_open(newer).await?);
    let third = desk.sends(&lead, "c3", &example()).await?;
    let shown = store.proposal("home", third).await?.unwrap();
    assert_eq!(shown.checks, checks);

    done(store.decline_proposal(named("no"), third).await?);
    let again = store.decline_proposal(named("no"), third).await?;
    assert_eq!(again, Tapped::Repeat(third.to_string()));
    let declined = desk.accepts(tap(), third).await?;
    assert_eq!(declined, Ok(Tapped::Refused(Refusal::Outdated)));
    let decision = store.proposal("home", third).await?.unwrap().decision;
    assert!(!decision.unwrap().accepted);
    assert!(store.open_proposals("home").await?.is_empty());
    assert_eq!(desk.count().await?, 0);
    Ok(())
}

/// Each of these is refused as a whole, with the line that it is about.
#[tokio::test]
async fn a_list_that_does_not_fit_is_no_proposal() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let lead = desk.lead().await?;
    let there = desk.ready("There").await?;
    let elsewhere = new_project(store).await?;
    let aim = Aim {
        name: "Export",
        goal: "",
        reached_when: "",
        wanted_by: None,
    };
    let foreign = done(store.create_initiative(tap(), &elsewhere, aim).await?);
    sqlx::query(
        "INSERT INTO plugins(space,id,folder,name) VALUES ('home','t3-code','/a','t3-code')",
    )
    .execute(&desk.raw)
    .await?;
    (store.save_account("home", "plugged", "Plugged", AccountKind::Codex)).await?;
    sqlx::query(
        "INSERT INTO plugin_accounts(space,account,plugin,theirs,pays,reach,shown)
        VALUES ('home','plugged','t3-code','codex-abc','chatgpt_plan','own_logins','')",
    )
    .execute(&desk.raw)
    .await?;
    let started = |account: &str, phase: &str| {
        Some(Suggested {
            agents: BTreeMap::new(),
            account: account.into(),
            phases: vec![phase.into()],
        })
    };
    let task = |id: &str| On::Task(id.into());
    let (merged, flagged) = (Point::Merged, Point::FlagEveryone);
    type Change<'a> = Box<dyn Fn(&mut List) + 'a>;
    let format =
        |change: fn(&mut Line)| -> Change<'_> { Box::new(move |list| change(&mut list.tasks[0])) };
    let waits = |on: On, until| -> Change<'_> {
        Box::new(move |list| list.tasks[0].waits = vec![wait(on.clone(), until)])
    };
    let designing = |on: On, until| -> Change<'_> {
        let wait = LineWait {
            step: Step::Designing,
            ..wait(on, until)
        };
        Box::new(move |list| list.tasks[0].waits = vec![wait.clone()])
    };
    let starts = |account, phase| -> Change<'_> {
        Box::new(move |list| list.tasks[0].starts = started(account, phase))
    };
    let cases: Vec<(Change<'_>, Unfit)> = vec![
        (
            format(|line| line.ask_me = vec!["publish:Implement".into()]),
            Unfit::NoSuchPhase("publish:Implement".into()),
        ),
        (
            format(|line| line.ask_me = vec!["start:Unknown".into()]),
            Unfit::NoSuchPhase("start:Unknown".into()),
        ),
        (
            format(|line| line.ask_me = vec!["accept:Review".into(); 2]),
            Unfit::NoSuchPhase("accept:Review".into()),
        ),
        (
            format(|line| line.workflow = "gone".into()),
            Unfit::NoSuchWorkflow,
        ),
        (
            format(|line| line.initiative = Some("i99".into())),
            Unfit::NoSuchInitiative,
        ),
        (
            Box::new(|list| list.tasks[0].initiative = Some(foreign.clone())),
            Unfit::NoSuchInitiative,
        ),
        (
            format(|line| line.flag = Some(" ".into())),
            Unfit::EmptyFlag,
        ),
        (format(|line| line.title = " ".into()), Unfit::EmptyTitle),
        (format(|line| line.accept = false), Unfit::CannotStart),
        (
            designing(new("button"), Point::DesignApproved),
            Unfit::DesignWaits(new("button")),
        ),
        (
            designing(task(&there), merged),
            Unfit::DesignWaits(task(&there)),
        ),
        (starts("nobody", "Implement"), Unfit::NoSuchAccount),
        // Nothing starts any more where a plugin started the agents.
        (starts("plugged", "Implement"), Unfit::NoSuchAccount),
        (starts("codex", "Paint"), Unfit::NoSuchPhase("Paint".into())),
        (waits(new("format"), merged), Unfit::Wait(Refused::Itself)),
        (
            waits(new("nothing"), merged),
            Unfit::Wait(Refused::NoSuchTask(new("nothing"))),
        ),
        (
            waits(task("t99"), merged),
            Unfit::Wait(Refused::NoSuchTask(task("t99"))),
        ),
        (
            waits(task(&there), flagged),
            Unfit::Wait(Refused::NoFlag(task(&there))),
        ),
    ];
    for (n, (change, why)) in cases.into_iter().enumerate() {
        let mut list = example();
        change(&mut list);
        let proposed = (store.propose(&lead, &format!("c{n}"), None, &list, &workflows())).await?;
        let line = "format".into();
        assert_eq!(proposed, Proposed::Misfit(Misfit { line, why }));
    }
    let refused = async |change: fn(&mut List)| -> Result<Unfit> {
        let mut list = example();
        change(&mut list);
        match store.propose(&lead, "c", None, &list, &workflows()).await? {
            Proposed::Misfit(misfit) => Ok(misfit.why),
            other => panic!("{other:?}"),
        }
    };
    let twice = refused(|list| list.tasks[1].key = "format".into());
    assert_eq!(twice.await?, Unfit::SameKey);
    let circle = refused(|list| list.tasks[0].waits = vec![wait(new("button"), Point::Merged)]);
    assert!(matches!(
        circle.await?,
        Unfit::Wait(Refused::Circle(circle)) if circle.len() == 2
    ));
    assert!(store.open_proposals("home").await?.is_empty());

    // A list of nothing does not take the place of a good one.
    let good = desk.sends(&lead, "good", &example()).await?;
    let nothing = List {
        tasks: vec![],
        ..example()
    };
    let empty = (store.propose(&lead, "empty", None, &nothing, &workflows())).await?;
    assert_eq!(empty, Proposed::Empty);
    assert!(desk.is_open(good).await?);

    // Only a Lead that is at work proposes.
    let worker = done(desk.start(&there, 0).await?).worker;
    let (list, workflows) = (example(), workflows());
    let wrong = store.propose(&worker, "c", None, &list, &workflows);
    assert_eq!(wrong.await?, Proposed::WrongRole);
    store.fence(&lead).await?;
    let late = store.propose(&lead, "c", None, &list, &workflows);
    assert_eq!(late.await?, Proposed::Fenced);
    Ok(())
}

/// What the list builds on can change while it waits for the owner.
#[tokio::test]
async fn the_tap_looks_again_at_everything_the_list_builds_on() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let lead = desk.lead().await?;
    let there = desk.ready("There").await?;
    let aim = Aim {
        name: "Export",
        goal: "",
        reached_when: "",
        wanted_by: None,
    };
    let export = done(store.create_initiative(tap(), &desk.project, aim).await?);
    let mut list = example();
    list.tasks[0].flag = Some("export".into());
    list.tasks[0].initiative = Some(export.clone());
    // A line can wait for the flag of one that comes after it.
    list.tasks.reverse();
    list.tasks[0].waits = vec![
        wait(On::Task(there.clone()), Point::Merged),
        wait(new("format"), Point::FlagEveryone),
    ];
    let number = desk.sends(&lead, "c1", &list).await?;

    desk.drop(&there).await?;
    let dropped = desk.accepts(tap(), number).await?;
    assert_eq!(dropped, unfit("button", Unfit::Dropped(there.clone())));
    desk.take_up(&there).await?;
    let complete = Completing {
        version: 1,
        results: &[],
        open: &BTreeMap::new(),
        unchecked: &BTreeMap::new(),
        waited_for_by: &[],
    };
    done(store.complete(tap(), &export, complete).await?);
    let closed = desk.accepts(tap(), number).await?;
    let why = Unfit::InitiativeComplete("Export".into());
    assert_eq!(closed, unfit("format", why));
    done(store.open_initiative(tap(), &export, 2).await?);
    assert_eq!(desk.count().await?, 1);

    let tasks = done(desk.accepts(tap(), number).await?.unwrap());
    let format = tasks["format"].clone();
    let one = store.initiative("home", &export).await?.unwrap();
    assert_eq!(one.tasks, [&*format]);
    assert_eq!(desk.plan(&format).await?.flag.as_deref(), Some("export"));
    assert_eq!(desk.plan(&tasks["button"]).await?.waits.len(), 2);
    assert_eq!(store.to_start("home").await?[0].task, format);
    Ok(())
}

/// The tap approves a design only if nothing holds back designing any more. Otherwise a third task
/// that waits for this design would start too early.
#[tokio::test]
async fn a_design_that_still_waits_stays_a_draft() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let there = desk.ready("There").await?;
    let list = |accept, until| {
        let designing = |on, until| LineWait {
            step: Step::Designing,
            ..wait(on, until)
        };
        let mut list = example();
        list.tasks[1].accept = accept;
        list.tasks[1].waits = vec![
            designing(On::Task(there.clone()), Point::DesignApproved),
            designing(new("format"), until),
        ];
        list
    };
    let early = list(true, Point::Merged);
    let refused = (desk
        .store
        .propose(&lead, "early", None, &early, &workflows()))
    .await?;
    let (line, why) = ("button".into(), Unfit::DesignWaits(new("format")));
    assert_eq!(refused, Proposed::Misfit(Misfit { line, why }));

    for (accept, until) in [(false, Point::Merged), (true, Point::DesignApproved)] {
        let call = format!("accept {accept}");
        let number = desk.sends(&lead, &call, &list(accept, until)).await?;
        let tasks = done(desk.accepts(tap(), number).await?.unwrap());
        let button = desk.store.task("home", &tasks["button"]).await?.unwrap();
        assert_eq!(button.summary.publication.is_some(), accept);
    }
    Ok(())
}

#[tokio::test]
async fn only_the_named_phases_start_by_themselves() -> Result<()> {
    let desk = Desk::open().await?;
    let mut list = example();
    list.tasks[0].starts.as_mut().unwrap().phases = vec!["Implement".into()];
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    let tasks = done(desk.accepts(tap(), number).await?.unwrap());
    let mut started = desk.start_approved().await?;
    let (phase, handed) = started.pop().unwrap();
    assert_eq!((&*phase, started.len()), ("Implement", 0));
    desk.finish(&handed).await?;
    assert_eq!(desk.phases(&tasks["format"]).await?[1].1, Status::Ready);
    assert!(desk.store.to_start("home").await?.is_empty());
    Ok(())
}

/// The same workflow leaves Verify to the owner, as the step of an optional phase.
fn with_a_choice() -> BTreeMap<String, Workflow> {
    let mut all = workflows();
    let change = all.get_mut(CHANGE).unwrap();
    change.phases[1].part_of = Some("Rollout".into());
    change.optional = vec![Optional {
        part: Part::Phase,
        name: "Rollout".into(),
        worth: "When members get it behind a flag.".into(),
    }];
    all
}

fn advises(name: &str, on: bool) -> Advice {
    Advice {
        part: Part::Phase,
        name: name.into(),
        on,
        why: "It changes for everybody".into(),
    }
}

/// The Lead's design says yes or no to everything that the workflow leaves open, and to nothing else.
#[tokio::test]
async fn a_design_has_to_say_what_it_wants_of_the_workflow() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let part = |name: &str| (Part::Phase, name.to_owned());
    let missing = Unfit::NotAdvised(part("Rollout").0, part("Rollout").1);
    let wrong = [
        (vec![], missing),
        (
            vec![advises("Rollout", true), advises("Launch", true)],
            Unfit::NoSuchOptional(Part::Phase, "Launch".into()),
        ),
        (
            vec![advises("Rollout", true), advises("Rollout", false)],
            Unfit::AdvisedTwice(Part::Phase, "Rollout".into()),
        ),
        (
            vec![advises("Rollout", false)],
            Unfit::StartsOff("Verify".into()),
        ),
    ];
    let workflows = with_a_choice();
    for (at, (says, why)) in wrong.into_iter().enumerate() {
        let mut list = example();
        list.tasks[1].optional = vec![advises("Rollout", false)];
        list.tasks[0].optional = says;
        let call = format!("wrong {at}");
        let sent = (desk.store).propose(&lead, &call, None, &list, &workflows);
        let line = "format".into();
        assert_eq!(sent.await?, Proposed::Misfit(Misfit { line, why }));
    }
    assert!(desk.store.open_proposals("home").await?.is_empty());
    Ok(())
}

/// The owner's choice for each line counts, whatever its design says.
#[tokio::test]
async fn a_tap_on_a_list_holds_for_what_the_owner_switched_on() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let mut list = example();
    list.tasks[0].starts = None;
    list.tasks[0].optional = vec![advises("Rollout", true)];
    list.tasks[1].optional = vec![advises("Rollout", true)];
    let workflows = with_a_choice();
    let sent = (desk.store).propose(&lead, "c1", None, &list, &workflows);
    let Proposed::Open(number) = sent.await? else {
        panic!("not open")
    };
    let choice = |name: &str| Chosen {
        part: Part::Phase,
        name: name.into(),
        on: false,
    };
    let screen = Screen::of(&desk.store, number).await?;
    let wrong = [
        BTreeMap::new(),
        BTreeMap::from([("format", vec![choice("Launch")])]),
        // The tap leaves this design a draft.
        BTreeMap::from([
            ("format", vec![choice("Rollout")]),
            ("button", vec![choice("Rollout")]),
        ]),
        BTreeMap::from([
            ("format", vec![choice("Rollout")]),
            ("other", vec![choice("Rollout")]),
        ]),
    ];
    for optional in &wrong {
        let accepted = screen.accept_with(&desk.store, tap(), number, optional);
        assert_eq!(
            accepted.await?,
            Ok(Tapped::Refused(Refusal::Outdated)),
            "{optional:?}"
        );
    }
    assert_eq!(desk.count().await?, 0);
    let off = BTreeMap::from([("format", vec![choice("Rollout")])]);
    let accepted = screen.accept_with(&desk.store, named("yes"), number, &off);
    let tasks = done(accepted.await?.unwrap());
    let view = |key: &str| {
        let (store, task) = (&desk.store, tasks[key].clone());
        async move { Ok::<_, sqlx::Error>(store.task("home", &task).await?.unwrap()) }
    };
    let names = |view: &orchard_store::TaskView| {
        let phases = view.summary.phases.iter().map(|one| one.name.clone());
        phases.collect::<Vec<_>>()
    };
    let format = view("format").await?;
    assert_eq!(names(&format), ["Implement", "Review"]);
    let its = &format.optional[0];
    assert_eq!(
        (its.on, its.advice.as_ref().unwrap().on),
        (Some(false), true)
    );
    // The one that is still a draft keeps what its design says, for the tap that approves it.
    let button = view("button").await?;
    assert_eq!(names(&button), ["Implement", "Review"]);
    assert_eq!(button.optional[0].on, None);
    let list = desk.store.proposal("home", number).await?.unwrap();
    assert_eq!(list.decision.unwrap().optional["format"], off["format"]);

    // Everything that is on starts, and nothing else.
    let mut started = desk.start_approved().await?;
    desk.finish(&started.pop().unwrap().1).await?;
    let next = desk.store.to_start("home").await?;
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].phase, format.summary.phases[1].id);
    // The same request is no other choice.
    let on = BTreeMap::from([(
        "format",
        vec![Chosen {
            on: true,
            ..choice("Rollout")
        }],
    )]);
    let again = screen.accept_with(&desk.store, named("yes"), number, &on);
    assert!(matches!(again.await?, Ok(Tapped::Refused(_))));
    Ok(())
}

/// An agent designs first in the same workflow.
fn with_a_design() -> BTreeMap<String, Workflow> {
    let mut all = with_a_choice();
    let change = all.get_mut(CHANGE).unwrap();
    change.phases[0] = WorkflowPhase {
        name: "Draft the design".into(),
        part_of: Some("Design".into()),
        read_only: true,
        designs: true,
        ..change.phases[0].clone()
    };
    all
}

/// The phase in which an agent designs comes before the approved design. So two new tasks cannot wait
/// for that of each other there, and the Lead hears it before the owner gets the list.
#[tokio::test]
async fn two_new_designs_never_wait_for_each_other() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let both = |is_brief| {
        let one = |key: &str, other: &str| Line {
            is_brief,
            waits: vec![wait(new(other), Point::DesignApproved)],
            ..line(key, key)
        };
        List {
            tasks: vec![one("format", "button"), one("button", "format")],
            ..example()
        }
    };
    let (list, workflows) = (both(true), with_a_design());
    let refused = desk.store.propose(&lead, "c1", None, &list, &workflows);
    let Proposed::Misfit(refused) = refused.await? else {
        panic!("it became a list");
    };
    assert!(matches!(
        refused.why,
        Unfit::Wait(Refused::Circle(circle)) if circle.len() == 2
    ));
    // Where nobody designs, the same phase comes after the design of its own task.
    let (list, workflows) = (both(false), self::workflows());
    let builds = desk.store.propose(&lead, "c2", None, &list, &workflows);
    assert!(matches!(builds.await?, Proposed::Open(_)));
    Ok(())
}

/// Each line that brings a brief gets the owner's yes to that brief. It lets agents design, and builds
/// nothing.
#[tokio::test]
async fn one_tap_accepts_several_briefs_and_starts_only_their_designs() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let workflows = with_a_design();
    let brief = |key, title| Line {
        is_brief: true,
        accept: true,
        ..line(key, title)
    };
    let starts_with = |phase: &str| {
        Some(Suggested {
            agents: BTreeMap::new(),
            account: "codex".into(),
            phases: vec![phase.into()],
        })
    };
    let wrong = [
        // The Lead writes no design where an agent does, and no brief where none does.
        (line("wrong", "A design"), Unfit::NeedsBrief),
        (
            Line {
                starts: starts_with("Verify"),
                ..brief("wrong", "Builds at once")
            },
            Unfit::StartsLater("Verify".into()),
        ),
        // Nobody designed anything yet, so nobody can say what of it needs a rollout.
        (
            Line {
                optional: vec![advises("Launch", true)],
                ..brief("wrong", "Knows too much")
            },
            Unfit::NoSuchOptional(Part::Phase, "Launch".into()),
        ),
        // The owner would be asked twice for the same.
        (
            Line {
                accept: false,
                ..brief("wrong", "Left as a draft")
            },
            Unfit::BeginsWithList,
        ),
    ];
    for (one, why) in wrong {
        let call = one.title.clone();
        let list = List {
            tasks: vec![one],
            ..example()
        };
        let sent = (desk.store).propose(&lead, &call, None, &list, &workflows);
        let line = "wrong".into();
        assert_eq!(sent.await?, Proposed::Misfit(Misfit { line, why }));
    }
    let only_a_brief = List {
        tasks: vec![brief("small", "No agent designs this")],
        ..example()
    };
    let plain = self::workflows();
    let sent = (desk.store).propose(&lead, "plain", None, &only_a_brief, &plain);
    let (line, why) = ("small".into(), Unfit::NeedsDesign);
    assert_eq!(sent.await?, Proposed::Misfit(Misfit { line, why }));

    let list = List {
        tasks: vec![
            // Its schedule is only text for whoever designs, so the list can be accepted, and no flag moves.
            Line {
                design: "```rollout\nflag: menu\nwith: variant = new\nneeds: this change\nruns in: production\n\
                    steps: 10% for 24 hours, 100% for 1 day\n```"
                    .into(),
                ..brief("format", "Write a month as CSV")
            },
            brief("button", "Export button"),
            // Nobody can design it yet, so it may stay a draft.
            Line {
                accept: false,
                waits: vec![wait(new("format"), Point::Merged)],
                ..brief("draft", "Export a year")
            },
        ],
        ..example()
    };
    let sent = (desk.store).propose(&lead, "right", None, &list, &workflows);
    let Proposed::Open(number) = sent.await? else {
        panic!("not open")
    };
    let shown = desk.store.proposal("home", number).await?.unwrap();
    let may = (shown.list.tasks.iter()).map(|line| shown.may_start(line, &[]));
    let design = Some(vec!["Draft the design".to_owned()]);
    assert_eq!(Vec::from_iter(may), [design.clone(), design, None]);

    let both = BTreeMap::from([("format", "codex"), ("button", "codex")]);
    let tasks = desk.accepts_with(named("yes"), number, &both).await?;
    let tasks = done(tasks.unwrap());
    let same = desk.accepts_with(named("yes"), number, &both).await?;
    assert_eq!(same, Ok(Tapped::Repeat(number.to_string())));
    assert_eq!(desk.count().await?, 3);
    for (key, accepted) in [("format", true), ("button", true), ("draft", false)] {
        let view = desk.store.task("home", &tasks[key]).await?.unwrap();
        assert_eq!(view.summary.publication, None, "{key} is not approved");
        let designing = view.summary.designing.unwrap();
        assert_eq!(designing.accepted.is_some(), accepted, "{key}");
    }
    let mut started = desk.start_approved().await?;
    started.sort_by(|one, other| one.1.worker.phase.cmp(&other.1.worker.phase));
    assert_eq!(started.len(), 2);
    for (_, handed) in &started {
        let designer = &handed.worker;
        desk.store
            .write_design(designer, 1, "v1", &[advises("Rollout", true)], &[])
            .await?;
        let saving = Saving {
            after: handed.after,
            files: "base",
            note: "",
            handled: &[],
        };
        let finished = desk.store.finish(designer, saving, "", &[], None).await?;
        assert!(matches!(finished, orchard_store::Finished::Proposed(_)));
        desk.store.confirm_stopped(designer).await?;
    }
    // Each design waits for a yes of its own.
    assert!(desk.store.to_start("home").await?.is_empty());
    for key in ["format", "button"] {
        let phases = desk.phases(&tasks[key]).await?;
        let blocked = Status::Blocked(Blocker::NotApproved);
        assert_eq!((phases[0].1, phases[1].1), (Status::Done, blocked));
    }
    Ok(())
}

/// Of a line that the owner leaves out nothing is approved, so the tap says nothing about its phases either.
#[tokio::test]
async fn a_line_that_is_left_out_has_no_choice() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let mut list = example();
    list.tasks[0].starts = None;
    list.tasks[1].accept = true;
    for line in &mut list.tasks {
        line.optional = vec![advises("Rollout", true)];
    }
    let workflows = with_a_choice();
    let sent = (desk.store).propose(&lead, "c1", None, &list, &workflows);
    let Proposed::Open(number) = sent.await? else {
        panic!("not open")
    };
    let off = |key| {
        let rollout = Chosen {
            part: Part::Phase,
            name: "Rollout".into(),
            on: false,
        };
        (key, vec![rollout])
    };
    let [one, both] = [
        BTreeMap::from([off("format")]),
        BTreeMap::from([off("format"), off("button")]),
    ];
    let mut screen = Screen::of(&desk.store, number).await?;
    for (leaves, optional) in [(vec![], &one), (vec!["button"], &both)] {
        screen.leaves = leaves.into_iter().collect();
        let accepted = screen.accept_with(&desk.store, tap(), number, optional);
        assert_eq!(accepted.await?, Ok(Tapped::Refused(Refusal::Outdated)));
    }
    let accepted = screen.accept_with(&desk.store, tap(), number, &one);
    let tasks = done(accepted.await?.unwrap());
    assert!(tasks.keys().eq(["format"]));
    Ok(())
}

/// What stands beside the list can change after the page showed it. Then nothing is created, and a
/// tap on the new screen works.
#[tokio::test]
async fn a_tap_is_for_the_screen_it_was_made_on() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let there = desk.ready("There").await?;
    let flag = async |name| -> Result<()> {
        done(desk.set(&there, Some(name), &[]).await?.unwrap());
        Ok(())
    };
    flag("one").await?;
    let mut list = example();
    list.tasks[0].waits = vec![wait(On::Task(there.clone()), Point::FlagEveryone)];
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    let tapped = async |screen: Screen| screen.accept(store, tap(), number).await;
    let outdated = Ok(Tapped::Refused(Refusal::Outdated));

    let screen = Screen::of(store, number).await?;
    let one = BTreeMap::from([(there.clone(), Some("one".into()))]);
    assert_eq!((&*screen.base, &screen.flags), ("main", &one));
    flag("two").await?;
    assert_eq!(tapped(screen).await?, outdated);

    let screen = Screen::of(store, number).await?;
    let was = Settings {
        name: "Orchard",
        base: "main",
        checks: &[],
    };
    let now = Settings {
        base: "next",
        ..was
    };
    done(store.change_project(tap(), &desk.project, now, was).await?);
    assert_eq!(tapped(screen).await?, outdated);

    // The base branch keeps its name, but outside it is another one.
    let screen = Screen::of(store, number).await?;
    let place = UpstreamView {
        host: "github.com".into(),
        repository: "tide/timer".into(),
        branch: "next".into(),
        opens: None,
    };
    done(
        store
            .set_upstream(tap(), &desk.project, Some(&place), None)
            .await?,
    );
    assert_eq!(tapped(screen).await?, outdated);

    // The same account is another tool now.
    let kind = async |kind| store.save_account("home", "codex", "Codex", kind).await;
    kind(AccountKind::Claude).await?;
    assert_eq!(tapped(Screen::of(store, number).await?).await?, outdated);
    kind(AccountKind::Codex).await?;
    assert_eq!(desk.count().await?, 1);
    let tasks = done(tapped(Screen::of(store, number).await?).await?.unwrap());

    // Another flag of the task that it waits for takes nothing back.
    let holds = async || -> Result<bool> {
        let format = store.task("home", &tasks["format"]).await?.unwrap();
        Ok(format.summary.plan.starts_shown.holds)
    };
    flag("three").await?;
    assert!(holds().await?);
    // Another base branch does. The work was to start from the one on the list.
    done(store.change_project(tap(), &desk.project, was, now).await?);
    let format = store.task("home", &tasks["format"]).await?.unwrap();
    let starts = format.summary.plan.starts.unwrap();
    let why = "It does not start by itself any more, because you changed where its project's work \
               starts.";
    assert_eq!(
        (starts.ended, &*starts.says),
        (Some(Ended::StartsFrom), why)
    );
    Ok(())
}

/// A newer list of another project replaces nothing here.
#[tokio::test]
async fn each_project_has_its_own_newest_list() -> Result<()> {
    let desk = Desk::open().await?;
    let elsewhere = new_project(&desk.store).await?;
    let number = desk.sends(&desk.lead().await?, "c1", &example()).await?;
    let other = desk.lead_of(&elsewhere).await?;
    let newer = desk.sends(&other, "c1", &example()).await?;
    assert!(newer > number);
    for number in [number, newer] {
        assert!(desk.is_open(number).await?);
        done(desk.accepts(tap(), number).await?.unwrap());
    }
    Ok(())
}

/// The Host dies during the tap. After it there are all tasks or none.
#[tokio::test]
async fn a_crash_during_the_tap_leaves_all_or_nothing() -> Result<()> {
    const CUTS: usize = 24;
    let mut whole = 0;
    let mut kept = 0;
    // The first time only counts how often the tap waits for something.
    for cut in 0..=CUTS {
        let desk = Desk::open().await?;
        let other = Store::open(&desk.file).await?;
        let number = desk.sends(&desk.lead().await?, "c1", &example()).await?;
        let accept = desk.accepts(named("yes"), number);
        if cut == 0 {
            let mut accept = pin!(accept);
            let count = poll_fn(|cx| {
                let now = accept.as_mut().poll(cx).map(|_| ());
                whole += usize::from(now.is_pending());
                now
            });
            count.await;
            assert!(whole > CUTS, "only {whole} moments");
            continue;
        }
        let finished = cut_short(whole * (cut - 1) / CUTS, accept).await;
        // This takes the write lock, so whatever was in flight has settled.
        other.forget_reads().await?;
        let decided = other.proposal("home", number).await?.unwrap().decision;
        let made = if decided.is_some() { 2 } else { 0 };
        assert_eq!(desk.count().await?, made, "cut {cut} of {whole}");
        kept += made;
        if finished.is_some() {
            assert_eq!(made, 2);
        }
        let screen = Screen::of(&other, number).await?;
        let again = screen.accept(&other, named("yes"), number);
        assert!(!matches!(again.await?.unwrap(), Tapped::Refused(_)));
        assert_eq!(desk.count().await?, 2, "cut {cut} of {whole}");
    }
    assert!(kept < 2 * CUTS, "no cut came before the end");
    Ok(())
}

/// Two wishes at once, and the owner changes the first one later. No list takes the place of one that is
/// for something else.
#[tokio::test]
async fn a_newer_list_replaces_only_the_one_for_the_same_message() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let mut lead = desk.lead().await?;
    let write = async |says: &'static str| -> Result<i64> {
        let newest = store.talk_before("home", &desk.project, None, 1).await?;
        let shown = TalkShown {
            generation: 1,
            working: true,
            newest: newest.last().map_or(0, |line| line.seq),
            mark: 0,
        };
        let says = Some(says.into());
        let wrote = store.write_to_lead(tap(), &desk.project, says, shown, "base", order());
        assert!(done(wrote.await?).is_none(), "it is at work");
        let talk = store.talk_before("home", &desk.project, None, 1).await?;
        // One that waits comes along, however few are asked for.
        Ok(talk.last().unwrap().seq)
    };
    let export = store.talk_before("home", &desk.project, None, 1).await?[0].seq;
    let named = |title: &str| List {
        tasks: vec![line("one", title)],
        ..example()
    };
    let workflows = workflows();
    let tries = async |lead: &Worker, message, call| {
        (store.propose(lead, call, message, &named("No"), &workflows)).await
    };
    // Nobody knows yet what the owner wrote.
    let sent = tries(&lead, Some(export), "c0").await?;
    assert_eq!(sent, Proposed::NoSuchMessage(export));
    store.talk_for_lead(&lead, 20).await?.unwrap();
    let alarm = write("And an alarm.").await?;
    let sent = tries(&lead, Some(alarm), "c0").await?;
    assert_eq!(sent, Proposed::NoSuchMessage(alarm), "it did not read it");
    store.talk_for_lead(&lead, 20).await?.unwrap();
    assert_eq!(tries(&lead, None, "c0").await?, Proposed::ForWhat);
    let first = (desk.sends_for(&lead, "c1", Some(export), &named("Export"))).await?;
    let second = (desk.sends_for(&lead, "c2", Some(alarm), &named("Alarm"))).await?;
    assert!(desk.is_open(first).await? && desk.is_open(second).await?);
    let answered = store.reply_to_owner(&lead, "c3", alarm, "Two lists wait.");
    let LeadSaid::Kept(own) = answered.await? else {
        panic!("it was asked")
    };
    let sent = tries(&lead, Some(own), "c4").await?;
    assert_eq!(sent, Proposed::NoSuchMessage(own), "the Lead wrote that");

    // Another run changes the first one, long after it answered the message.
    let after = store.standing(&lead).await?.unwrap().after;
    let saving = Saving {
        after,
        files: "base",
        handled: &[],
        note: "",
    };
    store.finish_lead(&lead, saving).await?;
    assert!(store.confirm_stopped(&lead).await?);
    store.set_aside(&lead, None).await?;
    let shown = TalkShown {
        generation: 1,
        working: false,
        newest: own,
        mark: 0,
    };
    let says = Some("Make the export smaller.".into());
    let wrote = store.write_to_lead(tap(), &desk.project, says, shown, "base", order());
    lead = done(wrote.await?).unwrap().worker;
    store.talk_for_lead(&lead, 20).await?.unwrap();
    let third = (desk.sends_for(&lead, "c1", Some(export), &named("Small export"))).await?;
    let read = async || -> Result<Vec<(i64, i64, String)>> {
        let all = store.proposals("home", &desk.project, 1).await?.into_iter();
        let all = all.map(|one| {
            let (message, says) = one.message.unwrap();
            (one.number, message, says)
        });
        Ok(all.collect())
    };
    let wish = |number, message, says: &str| (number, message, says.to_owned());
    let alarm = wish(second, alarm, "And an alarm.");
    let export = wish(third, export, "Plan the export.");
    assert_eq!(read().await?, [alarm.clone(), export.clone()]);
    let none = BTreeMap::new();
    let outdated = Ok(Tapped::Refused(Refusal::Outdated));
    assert_eq!(desk.accepts_with(tap(), first, &none).await?, outdated);

    // A yes to one says nothing about the other, and the last one that is decided stays in sight.
    done(desk.accepts_with(tap(), third, &none).await?.unwrap());
    assert_eq!(read().await?, [alarm.clone(), export]);
    done(store.decline_proposal(tap(), second).await?);
    assert_eq!(read().await?, [alarm]);
    assert!(store.open_proposals("home").await?.is_empty());

    // The same words in another project are not this project's.
    let elsewhere = new_project(store).await?;
    let other = desk.lead_of(&elsewhere).await?;
    let sent = tries(&other, Some(own - 1), "c1").await?;
    assert_eq!(sent, Proposed::NoSuchMessage(own - 1));
    Ok(())
}

/// Before 46 a project had one list at most. Those stay for no message, so an old one that was replaced
/// does not come back.
#[tokio::test]
async fn data_of_number_44_keeps_its_one_open_list() -> Result<()> {
    let mut desk = Desk::open().await?;
    let lead = desk.lead().await?;
    desk.sends(&lead, "c1", &example()).await?;
    let open = desk.sends(&lead, "c2", &example()).await?;
    let before = "ALTER TABLE proposals DROP COLUMN message; PRAGMA user_version = 44;";
    sqlx::raw_sql(before).execute(&desk.raw).await?;
    desk.restart().await?;
    let all = desk.store.proposals("home", &desk.project, 9).await?;
    assert_eq!(
        (all.len(), all[0].number, &all[0].message),
        (1, open, &None)
    );
    let talk = desk.store.talk_for_lead(&lead, 20).await?.unwrap();
    let wish = Some(talk.lines[0].seq);
    let next = desk.sends_for(&lead, "c3", wish, &example()).await?;
    assert!(desk.is_open(open).await? && desk.is_open(next).await?);
    done(desk.accepts(tap(), open).await?.unwrap());
    Ok(())
}

/// Number 11 had no lists.
#[tokio::test]
async fn data_of_number_11_gets_the_lists() -> Result<()> {
    let mut desk = Desk::open().await?;
    let before = "DROP TABLE proposal_tasks; DROP TABLE proposal_decisions; DROP TABLE proposals;
        PRAGMA user_version = 11;";
    sqlx::raw_sql(before).execute(&desk.raw).await?;
    let lead = desk.lead().await?;
    desk.restart().await?;
    let version = sqlx::query_scalar("PRAGMA user_version");
    let version: i64 = version.fetch_one(&desk.raw).await?;
    assert!(version > 11, "an Orchard of number 11 would open this");
    let number = desk.sends(&lead, "c1", &example()).await?;
    done(desk.accepts(tap(), number).await?.unwrap());
    Ok(())
}

/// The link says where a task comes from, so a Lead cannot name just any thread. The owner reads it
/// before the tap, and both sides have it afterwards.
#[tokio::test]
async fn a_line_names_only_a_thread_that_its_lead_got() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let thread = async |says| -> Result<String> {
        let begun = store.start_thread(tap(), says, None, "empty", order());
        Ok(done(begun.await?).0)
    };
    let (slow, other) = (
        thread("Why is it slow?\nTell me.").await?,
        thread("Other").await?,
    );
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    let newest = store.thread("home", &slow).await?.unwrap().newest;
    let word = Word {
        says: "Do that.",
        thread: Some(UpTo {
            thread: &slow,
            newest,
        }),
        about: None,
        initiative: None,
        aim: None,
        draft: None,
    };
    let shown = TalkShown::default();
    let wrote = store.write_to_lead(tap(), &desk.project, Some(word), shown, "base", order());
    let lead = done(wrote.await?).unwrap().worker;
    let from = |thread: &str| {
        let mut list = example();
        list.tasks[1].thread = Some(thread.into());
        list
    };
    let refused = async |lead: &Worker, message, thread: &str| -> Result<()> {
        let (list, workflows) = (from(thread), workflows());
        let sent = store.propose(lead, "c0", message, &list, &workflows);
        let why = Misfit {
            line: "button".into(),
            why: Unfit::NotGiven(thread.into()),
        };
        assert_eq!(sent.await?, Proposed::Misfit(why));
        Ok(())
    };
    // It has not read it yet.
    refused(&lead, None, &slow).await?;
    let talk = store.talk_for_lead(&lead, 20).await?.unwrap();
    let wish = Some(talk.lines[0].seq);
    refused(&lead, wish, &other).await?;
    refused(&lead, wish, "h99").await?;
    // Another Lead's first run got nothing by that.
    let elsewhere = new_project(store).await?;
    refused(&desk.lead_of(&elsewhere).await?, None, &slow).await?;
    let number = desk.sends_for(&lead, "c1", wish, &from(&slow)).await?;
    let shown = store.proposal("home", number).await?.unwrap();
    let begins = BTreeMap::from([(slow.clone(), "Why is it slow?".to_owned())]);
    assert_eq!(shown.threads, begins);
    assert_eq!(store.thread("home", &slow).await?.unwrap().became, []);

    let tasks = done(desk.accepts(tap(), number).await?.unwrap());
    let button = store.task("home", &tasks["button"]).await?.unwrap();
    assert_eq!(button.came_from.unwrap().thread, slow);
    let format = store.task("home", &tasks["format"]).await?.unwrap();
    assert_eq!(format.came_from, None);
    let became = store.thread("home", &slow).await?.unwrap().became;
    assert_eq!((became.len(), &became[0].task), (1, &tasks["button"]));

    // Neither has the next run, until it reads for itself.
    let last = talk.lines[0].seq;
    store.reply_to_owner(&lead, "c2", last, "Done").await?;
    let after = store.standing(&lead).await?.unwrap().after;
    let saving = Saving {
        after,
        files: "base",
        handled: &[],
        note: "",
    };
    store.finish_lead(&lead, saving).await?;
    assert!(store.confirm_stopped(&lead).await?);
    store.set_aside(&lead, None).await?;
    let said = store.talk_before("home", &desk.project, None, 1).await?;
    let shown = TalkShown {
        generation: lead.generation,
        working: false,
        newest: said.last().unwrap().seq,
        mark: 0,
    };
    let says = Some("And now?".into());
    let wrote = store.write_to_lead(tap(), &desk.project, says, shown, "base", order());
    let next = done(wrote.await?).unwrap().worker;
    refused(&next, wish, &slow).await?;
    store.talk_for_lead(&next, 20).await?.unwrap();
    desk.sends_for(&next, "c3", wish, &from(&slow)).await?;
    Ok(())
}

/// Nothing is missing in silence. The Lead answers the oldest message, and then the next thread has room.
#[tokio::test]
async fn threads_that_are_too_long_together_reach_the_lead_one_after_the_other() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let project = &desk.project;
    let lead = store.set_lead(tap(), project, Some("codex"), false, None, None);
    done(lead.await?);
    let thread = async |long| -> Result<String> {
        let begun = store.start_thread(tap(), "Why?", None, "empty", order());
        let (id, handed) = done(begun.await?);
        let asked = store.talk_for_lead(&handed.worker, 20).await?.unwrap();
        let (says, last) = ("b".repeat(long), asked.lines[0].seq);
        let said = store.reply_to_owner(&handed.worker, "a", last, &says);
        said.await?;
        Ok(id)
    };
    let (long, short) = (thread(59_000).await?, thread(3_000).await?);
    let hand = async |thread: &str, shown| -> Result<Option<Worker>> {
        let newest = store.thread("home", thread).await?.unwrap().newest;
        let word = Word {
            says: "Do it",
            thread: Some(UpTo { thread, newest }),
            about: None,
            initiative: None,
            aim: None,
            draft: None,
        };
        let wrote = store.write_to_lead(tap(), project, Some(word), shown, "base", order());
        Ok(done(wrote.await?).map(|handed| handed.worker))
    };
    let nothing = TalkShown::default();
    let lead = hand(&long, nothing).await?.unwrap();
    let first = store.talk_for_lead(&lead, 20).await?.unwrap().lines[0].seq;
    let shown = TalkShown {
        generation: lead.generation,
        working: true,
        newest: first,
        mark: 0,
    };
    assert!(hand(&short, shown).await?.is_none(), "it is at work");

    let read = async || -> Result<Vec<(String, usize, i64)>> {
        let talk = store.talk_for_lead(&lead, 20).await?.unwrap();
        let entries = talk.threads.into_iter();
        Ok(entries
            .map(|one| (one.thread, one.lines.len(), one.left_out))
            .collect())
    };
    let mut list = example();
    list.tasks[1].thread = Some(short.clone());
    let one_first = [(long.clone(), 2, 0), (short.clone(), 0, 2)];
    assert_eq!(read().await?, one_first);
    let workflows = workflows();
    let sent = store
        .propose(&lead, "c0", Some(first), &list, &workflows)
        .await?;
    let why = Misfit {
        line: "button".into(),
        why: Unfit::NotGiven(short.clone()),
    };
    assert_eq!(sent, Proposed::Misfit(why));
    store.reply_to_owner(&lead, "c1", first, "Done").await?;
    assert_eq!(read().await?, [(short, 2, 0), (long, 0, 2)]);
    desk.sends_for(&lead, "c2", Some(first), &list).await?;
    Ok(())
}

const DRAFT: &str = "## Outcome\n\nThe file has a line for each day.\n\n## Money\n\nNothing.";

/// Drafts of a connected tool that wait for the owner, one for each of these designs.
async fn drafts(desk: &Desk, designs: &[&str]) -> Result<Vec<i64>> {
    let (store, token) = (&desk.store, &*"t".repeat(64));
    let reader = done(store.allow_reader(tap(), "Claude Code", token).await?);
    done(store.let_draft(tap(), &reader, true, 0).await?);
    let mut numbers = vec![];
    for (call, design) in designs.iter().enumerate() {
        let new = NewDraft {
            project: &desk.project,
            title: "Export a month",
            outcome: "A file",
            design,
        };
        let call = call.to_string();
        let left = store.leave_draft("home", token, &call, new);
        let Left::Here { number, .. } = left.await? else {
            panic!("no draft")
        };
        numbers.push(number);
    }
    Ok(numbers)
}

/// The owner writes this to a Lead and gives it the draft.
async fn gives(
    store: &Store,
    project: &str,
    draft: i64,
    shown: TalkShown,
) -> Result<Tapped<Option<Handed>>> {
    let word = Word {
        draft: Some(draft),
        ..Word::from("Do this.")
    };
    let wrote = store.write_to_lead(tap(), project, Some(word), shown, "base", order());
    wrote.await
}

/// The Lead names the number of a draft in place of a design. Then the owner accepts exactly what the
/// tool wrote, and a Lead can name only what the owner gave it.
#[tokio::test]
async fn a_line_can_take_the_design_of_a_draft_word_for_word() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let [given, kept, empty] = drafts(&desk, &[DRAFT, "Mine", ""]).await?[..] else {
        panic!("three drafts")
    };
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    let nothing = TalkShown::default();
    let handed = done(gives(store, &desk.project, given, nothing).await?);
    let lead = handed.unwrap().worker;
    // It waits for nobody else any more, and all of it can still be read.
    let waits: Vec<_> = store.drafts("home").await?;
    assert_eq!(
        waits.iter().map(|one| one.number).collect::<Vec<_>>(),
        [kept, empty]
    );
    let (shown, to) = store.draft("home", given).await?.unwrap();
    assert_eq!((&*shown.design, to), (DRAFT, Some(desk.project.clone())));
    let away = store.throw_away_draft(tap(), given).await?;
    assert_eq!(away, Refusal::Outdated.into());
    let elsewhere = new_project(store).await?;
    let lead_there = store.set_lead(tap(), &elsewhere, Some("codex"), false, None, None);
    done(lead_there.await?);
    let twice = gives(store, &elsewhere, given, nothing).await?;
    assert!(
        matches!(twice, Tapped::Refused(Refusal::Outdated)),
        "{twice:?}"
    );

    let with = |draft| {
        let mut list = example();
        list.tasks[0].draft = Some(draft);
        // Whatever the Lead writes beside the number counts for nothing.
        list.tasks[0].design = "Not this".into();
        list
    };
    let misfit = async |lead: &Worker, wish, draft, why| -> Result<()> {
        let (list, workflows) = (with(draft), workflows());
        let sent = store.propose(lead, "c0", wish, &list, &workflows).await?;
        let line = "format".into();
        assert_eq!(sent, Proposed::Misfit(Misfit { line, why }));
        Ok(())
    };
    // The Lead has not read it yet.
    misfit(&lead, None, given, Unfit::NoSuchDraft(given)).await?;
    let talk = store.talk_for_lead(&lead, 20).await?.unwrap();
    let read = &talk.drafts[0];
    assert_eq!(
        (read.number, &*read.design, read.left_out),
        (given, DRAFT, 0)
    );
    let line = talk.lines[0].draft.as_ref().unwrap();
    assert_eq!((line.number, &*line.tool), (given, "Claude Code"));
    let wish = Some(talk.lines[0].seq);
    // Nobody gave it these.
    misfit(&lead, wish, kept, Unfit::NoSuchDraft(kept)).await?;
    misfit(&lead, wish, 99, Unfit::NoSuchDraft(99)).await?;

    let number = desk.sends_for(&lead, "c1", wish, &with(given)).await?;
    let list = store.proposal("home", number).await?.unwrap();
    let [shown] = &list.drafts[..] else {
        panic!("{:?}", list.drafts)
    };
    assert_eq!((shown.draft.number, shown.earlier), (given, false));
    let first = &list.list.tasks[0];
    assert_eq!((first.draft, &*first.design), (Some(given), DRAFT));
    assert_eq!(list.list.tasks[1].draft, None);

    let tasks = done(desk.accepts(tap(), number).await?.unwrap());
    let format = store.task("home", &tasks["format"]).await?.unwrap();
    assert_eq!(format.drafted_by.as_deref(), Some("Claude Code"));
    assert_eq!(format.text, DRAFT);
    let button = store.task("home", &tasks["button"]).await?.unwrap();
    assert_eq!(button.drafted_by, None);
    // It stays, also once the tool is gone.
    let reader = shown.draft.reader.clone();
    done(store.take_back_reader(tap(), &reader).await?);
    assert!(store.drafts("home").await?.is_empty());
    assert_eq!(store.draft("home", given).await?.unwrap().0.design, DRAFT);
    Ok(())
}

/// Where an agent designs, the words of the tool are the brief. The tap lets that agent begin with exactly
/// them, and no draft counts as a design.
#[tokio::test]
async fn a_brief_can_be_a_draft_word_for_word_and_is_no_design() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let given = drafts(&desk, &[DRAFT]).await?[0];
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    let wrote = gives(store, &desk.project, given, TalkShown::default()).await?;
    let lead = done(wrote).unwrap().worker;
    let wish = Some(store.talk_for_lead(&lead, 20).await?.unwrap().lines[0].seq);
    let taken = Line {
        draft: Some(given),
        design: "Not this".into(),
        accept: true,
        ..line("format", "Write a month as CSV")
    };
    let workflows = with_a_design();
    let list = |line| List {
        tasks: vec![line],
        ..example()
    };
    let as_design = list(taken.clone());
    let sent = store.propose(&lead, "c1", wish, &as_design, &workflows);
    let (line, why) = ("format".into(), Unfit::NeedsBrief);
    assert_eq!(sent.await?, Proposed::Misfit(Misfit { line, why }));

    let as_brief = list(Line {
        is_brief: true,
        ..taken
    });
    // Nobody but its tool wrote it, so the Lead may leave it to the owner. Then nothing begins with the list.
    let mut later = as_brief.clone();
    later.tasks[0].accept = false;
    let sent = store.propose(&lead, "later", wish, &later, &workflows);
    let Proposed::Open(number) = sent.await? else {
        panic!("not open")
    };
    let shown = store.proposal("home", number).await?.unwrap();
    assert_eq!(shown.may_start(&shown.list.tasks[0], &[]), None);

    let sent = store.propose(&lead, "c2", wish, &as_brief, &workflows);
    let Proposed::Open(number) = sent.await? else {
        panic!("not open")
    };
    let tasks = done(desk.accepts(tap(), number).await?.unwrap());
    let task = store.task("home", &tasks["format"]).await?.unwrap();
    assert_eq!(task.drafted_by.as_deref(), Some("Claude Code"));
    assert_eq!((&*task.text, task.summary.publication), (DRAFT, None));
    let designing = task.summary.designing.unwrap();
    assert!(designing.accepted.is_some(), "the brief has its yes");
    Ok(())
}

/// The tool that wrote the draft knows nothing of the workflow, so its yes or no comes from the Lead.
#[tokio::test]
async fn a_design_that_is_a_draft_says_what_it_wants_of_the_workflow_too() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let given = drafts(&desk, &[DRAFT]).await?[0];
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    let wrote = gives(store, &desk.project, given, TalkShown::default()).await?;
    let lead = done(wrote).unwrap().worker;
    let wish = Some(store.talk_for_lead(&lead, 20).await?.unwrap().lines[0].seq);
    let mut list = example();
    (list.tasks[0].draft, list.tasks[0].starts) = (Some(given), None);
    list.tasks[1].optional = vec![advises("Rollout", false)];
    let workflows = with_a_choice();
    let silent = store.propose(&lead, "c1", wish, &list, &workflows).await?;
    let (line, why) = (
        "format".into(),
        Unfit::NotAdvised(Part::Phase, "Rollout".into()),
    );
    assert_eq!(silent, Proposed::Misfit(Misfit { line, why }));

    list.tasks[0].optional = vec![advises("Rollout", true)];
    let sent = store.propose(&lead, "c2", wish, &list, &workflows).await?;
    let Proposed::Open(number) = sent else {
        panic!("{sent:?}")
    };
    let open = store.proposal("home", number).await?.unwrap();
    let first = &open.list.tasks[0];
    assert_eq!((first.draft, &*first.design), (Some(given), DRAFT));
    assert_eq!(first.optional, [advises("Rollout", true)]);
    Ok(())
}

/// A Lead can ask back and answer the next message with its list. The owner still sees that they gave
/// it a draft, until they accept such a list.
#[tokio::test]
async fn a_draft_from_an_earlier_message_stands_at_the_list() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let given = drafts(&desk, &[DRAFT]).await?[0];
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    let wrote = gives(store, &desk.project, given, TalkShown::default()).await?;
    let lead = done(wrote).unwrap().worker;
    let first = store.talk_for_lead(&lead, 20).await?.unwrap().lines[0].seq;
    let asked = store.reply_to_owner(&lead, "r1", first, "Which month?");
    let LeadSaid::Kept(newest) = asked.await? else {
        panic!("it was asked")
    };
    let shown = TalkShown {
        generation: 1,
        working: true,
        newest,
        mark: 0,
    };
    let word = Some(Word::from("Any month."));
    let wrote = store.write_to_lead(tap(), &desk.project, word, shown, "base", order());
    done(wrote.await?);
    let talk = store.talk_for_lead(&lead, 20).await?.unwrap();
    let second = talk.lines.iter().map(|line| line.seq).max();
    assert_ne!(second, Some(first));

    let shows = async |number| -> Result<Vec<(i64, bool)>> {
        let list = store.proposal("home", number).await?.unwrap();
        let drafts = list.drafts.iter();
        Ok(drafts.map(|one| (one.draft.number, one.earlier)).collect())
    };
    let one = desk.sends_for(&lead, "c1", second, &example()).await?;
    assert_eq!(shows(one).await?, [(given, true)]);
    let newer = desk.sends_for(&lead, "c2", second, &example()).await?;
    assert_eq!(shows(newer).await?, [(given, true)]);
    done(desk.accepts(tap(), newer).await?.unwrap());
    // They saw it with that one, and a list never changes what it says of itself.
    assert_eq!(shows(newer).await?, [(given, true)]);
    let later = desk.sends_for(&lead, "c3", second, &example()).await?;
    assert_eq!(shows(later).await?, []);
    // Unless a line takes its design after all.
    let mut taken = example();
    taken.tasks[0].draft = Some(given);
    let last = desk.sends_for(&lead, "c4", second, &taken).await?;
    assert_eq!(shows(last).await?, [(given, true)]);
    let own = desk.sends_for(&lead, "c5", Some(first), &example()).await?;
    assert_eq!(shows(own).await?, [(given, false)]);
    Ok(())
}

/// A tool can leave only a title and an outcome. Then the Lead has to write the design.
#[tokio::test]
async fn a_draft_without_a_design_is_none_for_a_line() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let empty = drafts(&desk, &[""]).await?[0];
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    let handed = gives(store, &desk.project, empty, TalkShown::default());
    let lead = done(handed.await?).unwrap().worker;
    let talk = store.talk_for_lead(&lead, 20).await?.unwrap();
    let wish = Some(talk.lines[0].seq);
    let mut list = example();
    list.tasks[0].draft = Some(empty);
    let sent = store
        .propose(&lead, "c0", wish, &list, &workflows())
        .await?;
    let (line, why) = ("format".into(), Unfit::DraftWithoutDesign(empty));
    assert_eq!(sent, Proposed::Misfit(Misfit { line, why }));
    Ok(())
}

/// The owner takes a message back before any Lead got it. Its draft waits for them again.
#[tokio::test]
async fn a_draft_comes_back_with_the_message_that_the_owner_takes_back() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let draft = drafts(&desk, &[DRAFT]).await?[0];
    // This Lead is at work, so the message only waits.
    let lead = desk.lead().await?;
    store.talk_for_lead(&lead, 20).await?.unwrap();
    let said = store.talk_before("home", &desk.project, None, 1).await?;
    let shown = TalkShown {
        generation: lead.generation,
        working: true,
        newest: said[0].seq,
        mark: 0,
    };
    assert!(done(gives(store, &desk.project, draft, shown).await?).is_none());
    assert!(store.drafts("home").await?.is_empty());
    let said = store.talk_before("home", &desk.project, None, 9).await?;
    let mine = said.iter().find(|line| line.draft.is_some()).unwrap();
    let change = NewWords {
        of: OwnWords::Lead(&desk.project),
        message: mine.seq,
        was: "Do this.",
        says: None,
    };
    done(store.change_words(tap(), change).await?);
    let back = store.drafts("home").await?;
    assert_eq!((back[0].number, &*back[0].design), (draft, DRAFT));
    assert_eq!(store.draft("home", draft).await?.unwrap().1, None);
    Ok(())
}

/// Drafts are older than this number, and the ones that wait go on waiting.
#[tokio::test]
async fn drafts_of_number_65_still_wait_and_can_be_given() -> Result<()> {
    let mut desk = Desk::open().await?;
    let draft = drafts(&desk, &[DRAFT]).await?[0];
    let sql: String = sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE name='open_drafts'")
        .fetch_one(&desk.raw)
        .await?;
    let given = "AND number NOT IN (SELECT draft FROM given_drafts)";
    assert!(sql.contains(given), "{sql}");
    let before = format!(
        "DROP VIEW open_drafts; {}; DROP TABLE given_drafts; DROP TABLE draft_tasks;
        PRAGMA user_version = 65;",
        sql.replace(given, "")
    );
    sqlx::raw_sql(&before).execute(&desk.raw).await?;
    desk.restart().await?;
    let store = &desk.store;
    assert_eq!(store.drafts("home").await?[0].number, draft);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    done(gives(store, &desk.project, draft, TalkShown::default()).await?);
    assert!(store.drafts("home").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn only_approved_work_in_a_mixed_list_gets_the_right_to_open_a_draft() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let mut workflows = workflows();
    let mut design = with_a_design().remove(CHANGE).unwrap();
    design.snapshot = "{}".into();
    workflows.insert("unused".into(), design);
    let list = List {
        tasks: vec![
            Line {
                accept: true,
                ..line("small", "A short plan")
            },
            Line {
                accept: true,
                is_brief: true,
                workflow: "unused".into(),
                ..line("design", "A brief")
            },
            line("later", "For later"),
        ],
        ..example()
    };
    let proposed = desk
        .store
        .propose(&lead, "mixed", None, &list, &workflows)
        .await?;
    let Proposed::Open(number) = proposed else {
        panic!("{proposed:?}")
    };
    let mut screen = Screen::of(&desk.store, number).await?;
    screen.starts = BTreeMap::from([("small", "codex"), ("design", "codex")]);
    screen.drafts = true;
    let tasks = done(screen.accept(&desk.store, tap(), number).await?.unwrap());
    for key in ["small", "design", "later"] {
        let right = desk.store.draft_right("home", &tasks[key]).await?;
        assert_eq!(right.is_some(), key == "small", "{key}");
    }
    let brief = desk.store.task("home", &tasks["design"]).await?.unwrap();
    assert!(brief.summary.designing.unwrap().accepted.is_some());
    assert_eq!(brief.summary.publication, None);
    Ok(())
}

#[tokio::test]
async fn a_list_cannot_approve_a_flag_without_showing_its_links() -> Result<()> {
    let desk = Desk::open().await?;
    let lead = desk.lead().await?;
    let mut list = example();
    list.tasks[0]
        .design
        .push_str("\n```behind\nflag: menu\nruns in: shop\n```");
    let number = desk.sends(&lead, "flag", &list).await?;
    assert!(matches!(
        desk.accepts(tap(), number).await?,
        Ok(Tapped::Refused(Refusal::Schedule(_)))
    ));
    assert_eq!(desk.count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_concurrent_copy_stops_both_a_proposal_and_its_acceptance() -> Result<()> {
    for scope in ["all", "project"] {
        let desk = Desk::open().await?;
        let lead = desk.lead().await?;
        let list = says_nothing_of_starts();
        let number = desk.sends(&lead, "first", &list).await?;
        let project = if scope == "all" {
            None
        } else {
            Some(desk.project.as_str())
        };
        let new = orchard_store::NewWorkflowVersion {
            workflow: CHANGE,
            project,
            base: None,
            source: "pack",
            snapshot: r#"{"copy":1}"#,
        };
        let before = desk.store.changes("home", None).await?.cursor;
        done(desk.store.save_workflow(tap(), "first", new).await?);
        let seen = desk.store.changes("home", Some(before)).await?;
        assert!(seen.cursor > before);
        assert_eq!(seen.everything, project.is_none());
        if let Some(project) = project {
            assert_eq!(seen.projects, [project]);
        }
        assert_eq!(
            desk.store
                .propose(&lead, "first", None, &list, &workflows())
                .await?,
            Proposed::Open(number)
        );
        assert_eq!(
            desk.store
                .propose(&lead, "second", None, &list, &workflows())
                .await?,
            Proposed::WorkflowChanged
        );
        assert_eq!(
            desk.accepts(tap(), number).await?,
            Err(NotAccepted::WorkflowChanged(CHANGE.into()))
        );
        assert_eq!(desk.count().await?, 0);
    }
    Ok(())
}

#[tokio::test]
async fn a_stricter_line_stays_with_its_task() -> Result<()> {
    use orchard_core::needs_person::{Action, Level};
    let mut desk = Desk::open().await?;
    let mut list = says_nothing_of_starts();
    list.tasks[0].ask_me = vec!["start:Implement".into()];
    list.tasks[1].waits.clear();
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    let mut screen = Screen::of(&desk.store, number).await?;
    screen.starts.insert("button", "codex");
    assert_eq!(screen.limits.len(), 1);
    let shown = screen.limits.pop().unwrap();
    assert_eq!(
        screen.accept(&desk.store, tap(), number).await?,
        Ok(Tapped::Refused(Refusal::Outdated))
    );
    assert_eq!(desk.count().await?, 0);
    screen.limits.push(shown);
    let tasks = done(screen.accept(&desk.store, tap(), number).await?.unwrap());
    let first = &tasks["format"];
    let second = &tasks["button"];
    desk.restart().await?;
    let store = &desk.store;
    let rules = store.task_limits("home", first).await?;
    assert_eq!(rules.at("Implement", Action::Start), Some(Level::Task));
    assert_eq!(rules.at("Review", Action::Start), None);
    let ready = store.to_start("home").await?;
    let held = ready.iter().find(|r| &r.task == first).unwrap();
    assert_eq!(held.needs.as_ref().unwrap().level, Level::Task);
    let free = ready.iter().find(|r| &r.task == second).unwrap();
    assert!(free.needs.is_none());
    assert_eq!(
        store
            .start_approved(
                "home",
                &held.phase,
                "base",
                Order {
                    plan: desk.plan(first).await?.version,
                    ..order()
                },
                held.signed_in.as_deref()
            )
            .await?
            .err(),
        Some(Refusal::Handoff(Blocked::NeedsPerson))
    );
    assert!(
        store
            .start_approved(
                "home",
                &free.phase,
                "base",
                Order {
                    plan: desk.plan(second).await?.version,
                    ..order()
                },
                free.signed_in.as_deref()
            )
            .await?
            .is_ok()
    );
    assert_eq!(desk.phases(first).await?[0].2, 0);
    assert_eq!(desk.phases(second).await?[0].2, 1);
    Ok(())
}

#[tokio::test]
async fn a_stricter_line_checks_the_project_again_after_waiting() -> Result<()> {
    use orchard_core::needs_person::{Action, Level};
    let mut desk = Desk::open().await?;
    let mut list = says_nothing_of_starts();
    list.tasks[0].ask_me = vec!["answer:Implement".into()];
    let number = desk.sends(&desk.lead().await?, "c1", &list).await?;
    let tasks = done(desk.accepts(tap(), number).await?.unwrap());
    let task = &tasks["format"];
    let wait = desk.store.to_start("home").await?.remove(0);
    assert!(wait.needs.is_none());
    let here = orchard_store::NeedsAt::Project(&desk.project);
    done(
        desk.store
            .always_needs_person(tap(), here, Action::Start)
            .await?,
    );
    desk.restart().await?;
    let rules = desk.store.task_limits("home", task).await?;
    assert_eq!(rules.at("Implement", Action::Start), Some(Level::Project));
    let order = Order {
        plan: desk.plan(task).await?.version,
        ..order()
    };
    assert_eq!(
        desk.store
            .start_approved(
                "home",
                &wait.phase,
                "base",
                order,
                wait.signed_in.as_deref()
            )
            .await?
            .err(),
        Some(Refusal::Handoff(Blocked::NeedsPerson))
    );
    assert_eq!(desk.phases(task).await?[0].2, 0);
    Ok(())
}
