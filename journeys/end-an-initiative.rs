// Guards rights, tap, data: only the owner ends work, for what was on screen, all or nothing
// Runs with: rights
// In Orchard: yes
//! Only the owner ends work: they drop a task or complete an initiative, for exactly what was on
//! screen, and it is over once every worker is confirmed stopped. Each case runs over real
//! connections to one SQLite file. The Host, the repository and workers are stand-ins.

mod cuts;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;
mod writers;

use std::collections::{BTreeMap, BTreeSet};

use cuts::{Cuts, cut_short};
use desk::*;
use orchard_core::{
    Budget,
    artifact::{Values, Who},
    handoff::{Asker, Blocked},
    initiative::Standing,
    may_create::{Bound, Right},
    phase::Status,
    point::{Point, Source, Stage},
};
use orchard_store::{
    About, AcceptBrief, ActionWords, Aim, Allowed, Allows, Answered, Approve, Asks, Begins, ByRule,
    CameBack, ChangesShown, Choice, Completing, Decide, Dropping, Ending, FindingChoice,
    FindingChosen, First, FoundSending, GoesOn, InitiativeView, Interrupting, LeadShown,
    LeadStarted, LetAct, Linked, LinkedSending, Moved, NewPhase, NewSending, NewTask, NewWish,
    NewWords, NewsView, NotNow, OwnWords, PauseShown, Plan, Planned, Receiver, Refusal, Replaced,
    Report, Rest, RestsAt, Saving, Sends, Shown, Stops, Store, TakingUp, Tap, Tapped, ToActFor,
    ToCreate, Told, Undoes, UpstreamView, Verdict, Waiting, WaitingWords, WaitsFor, Wanted,
    WantedAction, WarningView, Wished, Worker, Would,
};
use sqlx::Result;
use writers::writers;

const AIM: Aim<'static> = Aim {
    name: "Install in one step",
    goal: "A new person has Orchard running after one command.",
    reached_when: "Somebody who never saw it did that.",
    wanted_by: Some("2027-01-30"),
};

/// What the page sends back when the owner taps Complete.
struct Screen {
    version: i64,
    results: Vec<String>,
    open: BTreeMap<String, String>,
    unchecked: BTreeMap<String, String>,
    waited_for_by: Vec<String>,
}

impl Screen {
    fn of(view: &InitiativeView) -> Self {
        let warning = warning(view);
        let states = |told: &BTreeMap<String, Told>| {
            let told = told.iter();
            told.map(|(task, told)| (task.clone(), told.state.clone()))
                .collect()
        };
        Self {
            version: view.version,
            results: warning.results.clone(),
            open: states(&warning.open),
            unchecked: states(&warning.unchecked),
            waited_for_by: warning.waited_for_by.clone(),
        }
    }

    fn sent(&self) -> Completing<'_> {
        Completing {
            version: self.version,
            results: &self.results,
            open: &self.open,
            unchecked: &self.unchecked,
            waited_for_by: &self.waited_for_by,
        }
    }
}

fn warning(view: &InitiativeView) -> &WarningView {
    view.warning.as_ref().unwrap()
}

impl Desk {
    async fn initiative(&self) -> Result<String> {
        let made = self.store.create_initiative(tap(), &self.project, AIM);
        Ok(done(made.await?))
    }

    async fn with(&self, initiative: &str, task: String) -> Result<String> {
        let moved = self.store.move_task(tap(), &task, None, Some(initiative));
        done(moved.await?);
        Ok(task)
    }

    async fn shows(&self, initiative: &str) -> Result<InitiativeView> {
        let one = self.store.initiative("home", initiative).await?.unwrap();
        // The list says the same, without the warning.
        let all = self.store.initiatives("home").await?;
        // The inbox names those that ask, from the tasks it has read anyway.
        let asks = all.iter().filter(|one| one.standing == Standing::Asks);
        let asks: BTreeSet<_> = asks.map(|one| &*one.id).collect();
        let inbox = self.store.inbox("home").await?;
        let named: BTreeSet<_> = inbox.asking.iter().map(|one| &*one.id).collect();
        assert_eq!(named, asks);
        let listed = all.into_iter().find(|listed| listed.id == initiative);
        let warning = one.warning.clone();
        assert_eq!(
            InitiativeView {
                warning,
                ..listed.unwrap()
            },
            one
        );
        Ok(one)
    }

    async fn complete(&self, initiative: &str) -> Result<Tapped<Vec<Worker>>> {
        let screen = Screen::of(&self.shows(initiative).await?);
        let complete = self.store.complete(tap(), initiative, screen.sent());
        complete.await
    }

    async fn open_again(&self, initiative: &str) -> Result<()> {
        let version = self.shows(initiative).await?.version;
        let opened = self.store.open_initiative(tap(), initiative, version);
        assert_eq!(done(opened.await?), version + 1);
        Ok(())
    }
}

#[tokio::test]
async fn an_initiative_is_kept_and_a_task_is_in_one_of_its_own_project() -> Result<()> {
    let mut desk = Desk::open().await?;
    let first = desk.initiative().await?;
    let task = desk.with(&first, desk.ready("A").await?).await?;
    let elsewhere = new_project(&desk.store).await?;
    let foreign = done(desk.store.create_initiative(tap(), &elsewhere, AIM).await?);
    let second = desk.initiative().await?;
    desk.restart().await?;

    let view = desk.shows(&first).await?;
    let aim = Aim {
        name: &view.name,
        goal: &view.goal,
        reached_when: &view.reached_when,
        wanted_by: view.wanted_by.as_deref(),
    };
    assert_eq!(format!("{aim:?}"), format!("{AIM:?}"));
    assert_eq!((view.version, &view.tasks), (1, &vec![task.clone()]));

    let store = &desk.store;
    let move_to = async |was, to| store.move_task(tap(), &task, was, to).await;
    let missing = Tapped::Refused(Refusal::Missing);
    assert_eq!(move_to(Some(&*first), Some(&*foreign)).await?, missing);
    assert_eq!(move_to(Some(&*first), Some("i99")).await?, missing);
    let outdated = Tapped::Refused(Refusal::Outdated);
    assert_eq!(move_to(None, Some(&*second)).await?, outdated);
    done(move_to(Some(&*first), Some(&*second)).await?);
    assert_eq!(desk.shows(&first).await?.standing, Standing::Empty);
    assert_eq!(desk.shows(&second).await?.tasks, [&*task]);
    done(move_to(Some(&*second), None).await?);
    assert!(desk.shows(&second).await?.tasks.is_empty());

    let shorter = Aim {
        wanted_by: None,
        ..AIM
    };
    let change = store.change_initiative(tap(), &first, 1, shorter);
    assert_eq!(done(change.await?), 2);
    let old = store.change_initiative(tap(), &first, 1, AIM).await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    assert_eq!(desk.shows(&first).await?.wanted_by, None);
    let nowhere = store.create_initiative(tap(), "j99", AIM).await?;
    assert_eq!(nowhere, Tapped::Refused(Refusal::Missing));
    Ok(())
}

/// The owner writes a task for an initiative. It is in it from the start, or there is no task.
#[tokio::test]
async fn a_task_is_written_into_an_open_initiative_of_its_project_or_not_at_all() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let it = desk.initiative().await?;
    let elsewhere = new_project(store).await?;
    let foreign = done(store.create_initiative(tap(), &elsewhere, AIM).await?);
    let over = desk.initiative().await?;
    let task = desk.with(&over, desk.ready("A").await?).await?;
    desk.accept_all(&task).await?;
    desk.merged(&task, true).await?;
    done(desk.complete(&over).await?);
    let phase = NewPhase {
        part_of: None,
        parallel: false,
        shares_agent: false,
        designs: false,
        name: "Implement",
        purpose: "",
        proof: "",
        read_only: false,
        review: false,
        skills: &[],
    };
    let new = |initiative| NewTask {
        project: &desk.project,
        title: "Written",
        outcome: "",
        design: "",
        workflow: "feature",
        snapshot: "{}",
        phases: std::slice::from_ref(&phase),
        initiative,
        optional: &[],
        advice: &[],
    };
    let before = store.tasks("home").await?.len();
    for (initiative, why) in [
        (&*foreign, Refusal::Missing),
        ("i99", Refusal::Missing),
        (&*over, Refusal::InitiativeComplete(AIM.name.into())),
    ] {
        let refused = store
            .create_task(tap(), new(Some(initiative)), None)
            .await?;
        assert_eq!(refused, Tapped::Refused(why));
    }
    assert_eq!(store.tasks("home").await?.len(), before);
    let made = done(
        store
            .create_task(named("one"), new(Some(&it)), None)
            .await?,
    );
    assert_eq!(desk.shows(&it).await?.tasks, [&*made]);
    let again = store
        .create_task(named("one"), new(Some(&it)), None)
        .await?;
    assert_eq!(again, Tapped::Repeat(made));
    let other = store.create_task(named("one"), new(None), None).await?;
    assert!(
        matches!(other, Tapped::Refused(_)),
        "another task: {other:?}"
    );
    assert_eq!(desk.shows(&it).await?.tasks.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_dropped_task_stops_keeps_its_work_and_can_be_taken_up() -> Result<()> {
    let mut desk = Desk::open().await?;
    let (task, waiter) = (desk.ready("A").await?, desk.ready("B").await?);
    done(desk.set(&waiter, None, &[on(&task)]).await?.unwrap());
    let finished = desk.ready("Finished").await?;
    desk.accept_all(&finished).await?;
    desk.merged(&finished, true).await?;
    done(desk.set(&finished, None, &[on(&task)]).await?.unwrap());
    let bystander = desk.ready("Bystander").await?;
    let bystander = done(desk.start(&bystander, 0).await?).worker;
    let result = desk.accept(&task, 0).await?;
    let worker = done(desk.start(&task, 1).await?).worker;
    assert_eq!(desk.plan(&task).await?.waited_for_by, [&*waiter]);
    let mut seen = 0;
    desk.news(&mut seen).await?;

    // Every part of what was on screen has to be so.
    let stops = [(worker.phase.clone(), 1)];
    let waited = [waiter.clone()];
    let shown = Dropping {
        publication: 1,
        result: None,
        stops: &stops,
        waited_for_by: &waited,
        note: "Not worth it",
    };
    let wrong = [
        Dropping {
            publication: 0,
            ..shown
        },
        Dropping {
            result: Some(&result),
            ..shown
        },
        Dropping {
            stops: &[],
            ..shown
        },
        Dropping {
            waited_for_by: &[],
            ..shown
        },
    ];
    for wrong in wrong {
        let refused = desk.store.drop_task(tap(), &task, wrong).await?;
        assert_eq!(refused, Tapped::Refused(Refusal::Outdated), "{wrong:?}");
    }
    assert_eq!(desk.phases(&task).await?[1].1, Status::Working);

    let once = named("drop it");
    let cut_off = desk.store.drop_task(once, &task, shown).await?;
    assert_eq!(cut_off, Tapped::Done(vec![worker.clone()]));
    let again = desk.store.drop_task(once, &task, shown).await?;
    assert_eq!(again, Tapped::Repeat(task.clone()));
    let twice = desk
        .store
        .drop_task(
            tap(),
            &task,
            Dropping {
                stops: &[],
                ..shown
            },
        )
        .await?;
    assert_eq!(twice, Tapped::Refused(Refusal::Dropped));
    assert_eq!(
        desk.news(&mut seen).await?,
        ["“A” was dropped. Choose what Implement of “B” waits for instead."]
    );
    let says = desk.plan(&waiter).await?.says.unwrap();
    assert!(
        says.contains("was dropped, so that will not happen"),
        "{says}"
    );

    // The worker can save nothing more, and whatever it reports, the owner stopped it.
    assert!(!desk.store.fence(&worker).await?);
    assert!(
        desk.store.fence(&bystander).await?,
        "that one works for another task"
    );
    desk.store
        .end_run(&worker, Ending::Failed, "", None)
        .await?;
    let view = desk.store.task("home", &task).await?.unwrap();
    assert_eq!(view.phases[1].runs[0].ending, Some(Ending::Stopped));
    desk.restart().await?;
    let left = desk.store.repair("home").await?.workers;
    assert!(
        left.iter()
            .any(|loose| loose.worker == worker && !loose.stopped)
    );
    desk.store.confirm_stopped(&worker).await?;

    // Nothing of it goes on.
    let dropped = || Refusal::Dropped;
    assert_eq!(desk.plan(&task).await?.stage, Stage::Dropped);
    assert_eq!(desk.start(&task, 1).await?, Tapped::Refused(dropped()));
    let approve = Approve {
        revision: 1,
        newest: 1,
        publication: 1,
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
    let approved = desk.store.approve(tap(), &task, approve).await?;
    assert_eq!(approved, Tapped::Refused(dropped()));
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    let reopened = desk.store.reopen(tap(), &result, undoes, "Again").await?;
    assert_eq!(reopened, Tapped::Refused(dropped()));

    // Its work is as it was.
    for wrong in [
        TakingUp {
            publication: 0,
            ..TakingUp::default()
        },
        TakingUp {
            publication: 1,
            result: Some(&result),
            opens: None,
        },
        TakingUp {
            publication: 1,
            result: None,
            opens: Some(("i1", 1)),
        },
    ] {
        let refused = desk.store.take_up(tap(), &task, wrong).await?;
        assert_eq!(refused, Tapped::Refused(Refusal::Outdated), "{wrong:?}");
    }
    desk.take_up(&task).await?;
    assert_eq!(desk.news(&mut seen).await?, ["“A” is approved."]);
    let phases = desk.phases(&task).await?;
    assert_eq!((phases[0].1, phases[1].1), (Status::Done, Status::Stopped));
    desk.accept_all(&task).await?;

    // One that was proposed cannot be accepted while its task is dropped.
    let other = desk.ready("C").await?;
    let result = desk.propose(&done(desk.start(&other, 0).await?)).await?;
    assert_eq!(desk.drop(&other).await?, []);
    let decided = desk.decide(&desk.store, tap(), &result).await?;
    assert_eq!(decided, Tapped::Refused(dropped()));
    desk.take_up(&other).await?;
    done(desk.decide(&desk.store, tap(), &result).await?);
    Ok(())
}

#[tokio::test]
async fn it_asks_once_nothing_is_open_and_not_twice() -> Result<()> {
    let desk = Desk::open().await?;
    let it = desk.initiative().await?;
    let stands = async || -> Result<Standing> { Ok(desk.shows(&it).await?.standing) };
    assert_eq!(stands().await?, Standing::Empty);
    let task = desk.with(&it, desk.ready("A").await?).await?;
    desk.accept_all(&task).await?;
    assert_eq!(
        stands().await?,
        Standing::UnderWay,
        "accepted is still open"
    );
    desk.merged(&task, true).await?;
    assert_eq!(stands().await?, Standing::Asks);
    desk.unreadable(Source::Repository, None).await?;
    assert_eq!(stands().await?, Standing::Asks);

    let view = desk.shows(&it).await?;
    let says = &warning(&view).unchecked[&task].says;
    assert!(
        says.starts_with("“A” was done when Orchard last looked, on 20"),
        "{says}"
    );
    assert_eq!(done(desk.complete(&it).await?), []);
    let view = desk.shows(&it).await?;
    assert_eq!((view.standing, view.version), (Standing::Completed, 2));
    assert_eq!(view.confirmed.unwrap().1, "drew");
    assert_eq!(
        desk.plan(&task).await?.stage,
        Stage::Done,
        "it was not dropped"
    );

    desk.open_again(&it).await?;
    assert_eq!(stands().await?, Standing::OpenAgain);
    let twice = desk.store.open_initiative(tap(), &it, 3).await?;
    assert_eq!(twice, Tapped::Refused(Refusal::Outdated));
    let next = desk.with(&it, desk.ready("B").await?).await?;
    assert_eq!(stands().await?, Standing::UnderWay);
    desk.drop(&next).await?;
    assert_eq!(stands().await?, Standing::Asks);
    Ok(())
}

/// An initiative with a task in every state, and one elsewhere that waits.
struct Mixed {
    desk: Desk,
    it: String,
    runs: String,
    worker: Worker,
    /// Merged, and its flag is on for some.
    rolling: String,
    result: String,
    /// Done, and nobody can see that now.
    unread: String,
    waiter: String,
}

impl Mixed {
    async fn new() -> Result<Self> {
        let desk = Desk::open().await?;
        let it = desk.initiative().await?;
        let rolling = desk.with(&it, desk.ready("Rolling").await?).await?;
        done(desk.set(&rolling, Some("new-charts"), &[]).await?.unwrap());
        let result = desk.accept_all(&rolling).await?;
        desk.merged(&rolling, true).await?;
        let unread = desk.with(&it, desk.ready("Unread").await?).await?;
        desk.accept_all(&unread).await?;
        desk.merged(&unread, true).await?;
        desk.unreadable(Source::Repository, Some(&unread)).await?;
        let runs = desk.with(&it, desk.ready("Runs").await?).await?;
        done(
            desk.set(&runs, None, &[until(&rolling, Point::Merged)])
                .await?
                .unwrap(),
        );
        let worker = done(desk.start(&runs, 0).await?).worker;
        let waiter = desk.ready("Elsewhere").await?;
        done(
            desk.set(&waiter, None, &[until(&rolling, Point::Done)])
                .await?
                .unwrap(),
        );
        let all = Self {
            desk,
            it,
            runs,
            worker,
            rolling,
            result,
            unread,
            waiter,
        };
        all.on_for("10%").await?;
        Ok(all)
    }

    async fn on_for(&self, on_for: &str) -> Result<()> {
        let report = Report {
            source: FLAGS,
            flag: Some("new-charts"),
            points: &[(Point::FlagSome, true), (Point::FlagEveryone, false)],
            on_for: Some(on_for),
            ..repository(&self.rolling, &self.result, true)
        };
        self.desk.store.report(report).await?;
        Ok(())
    }
}

#[tokio::test]
async fn completing_drops_what_was_shown_and_ends_when_all_has_stopped() -> Result<()> {
    let mut all = Mixed::new().await?;
    let view = all.desk.shows(&all.it).await?;
    assert_eq!(view.standing, Standing::UnderWay);
    assert_eq!(view.running, [all.worker.clone()]);
    let warning = warning(&view);
    let open = [&all.rolling, &all.runs].map(|task| &*warning.open[task].says);
    let expected = [
        "“Rolling” is merged and stays merged. Its flag stays on for 10%.",
        "“Runs” is dropped. Its work so far is kept.",
    ];
    assert_eq!(open, expected);
    assert_eq!(warning.open.len(), 2);
    assert_eq!(warning.unchecked.keys().collect::<Vec<_>>(), [&all.unread]);
    assert_eq!(
        warning.waited_for_by,
        [&*all.waiter],
        "the ones inside go with it"
    );
    assert_eq!(warning.results.len(), 2);

    // What is dropped before is no part of it any more.
    let gone = all
        .desk
        .with(&all.it, all.desk.ready("Gone").await?)
        .await?;
    all.desk.accept_all(&gone).await?;
    all.desk.drop(&gone).await?;
    let now = all.desk.shows(&all.it).await?;
    assert_eq!((self::warning(&now), now.tasks.len()), (warning, 4));

    // With another flag nobody knows how far that is on.
    let desk = &all.desk;
    done(
        desk.set(&all.rolling, Some("other-charts"), &[])
            .await?
            .unwrap(),
    );
    let now = desk.shows(&all.it).await?;
    let says = &self::warning(&now).open[&all.rolling].says;
    let unknown = "“Rolling” is merged and stays merged. Its flag stays as it is.";
    assert_eq!(says, unknown);
    done(
        desk.set(&all.rolling, Some("new-charts"), &[])
            .await?
            .unwrap(),
    );

    // Any difference to what was shown, and nothing happens.
    let refused = Tapped::Refused(Refusal::Outdated);
    let mut wrong: Vec<Screen> = (0..6).map(|_| Screen::of(&view)).collect();
    wrong[0].version = 0;
    wrong[1].results.pop();
    wrong[2].open.remove(&all.runs);
    wrong[3].unchecked.clear();
    wrong[4].waited_for_by.clear();
    wrong[5].open.insert(all.runs.clone(), "ready".into());
    for (number, screen) in wrong.iter().enumerate() {
        let tapped = all.desk.store.complete(tap(), &all.it, screen.sent());
        assert_eq!(tapped.await?, refused, "{number}");
    }
    let screen = Screen::of(&view);
    all.on_for("50%").await?;
    let tapped = all.desk.store.complete(tap(), &all.it, screen.sent());
    assert_eq!(tapped.await?, refused, "more people have it now");
    let screen = Screen::of(&all.desk.shows(&all.it).await?);
    let new = all.desk.ready("New").await?;
    let new = all.desk.with(&all.it, new).await?;
    let tapped = all.desk.store.complete(tap(), &all.it, screen.sent());
    assert_eq!(tapped.await?, refused, "a task came in");
    assert_eq!(all.desk.phases(&all.runs).await?[0].1, Status::Working);

    let words = all.desk.plan(&all.rolling).await?.words;
    let mut seen = 0;
    all.desk.news(&mut seen).await?;
    let once = named("complete it");
    let screen = Screen::of(&all.desk.shows(&all.it).await?);
    let cut_off = all
        .desk
        .store
        .complete(once, &all.it, screen.sent())
        .await?;
    assert_eq!(cut_off, Tapped::Done(vec![all.worker.clone()]));
    let again = all
        .desk
        .store
        .complete(once, &all.it, screen.sent())
        .await?;
    assert_eq!(again, Tapped::Repeat(all.it.clone()));

    // It is over only once the worker has stopped, also for the next Host.
    all.desk.restart().await?;
    let desk = &all.desk;
    let view = desk.shows(&all.it).await?;
    assert_eq!(view.standing, Standing::Completing);
    assert_eq!(view.running, [all.worker.clone()]);
    let left = desk.store.repair("home").await?.workers;
    assert!(left.iter().any(|loose| loose.worker == all.worker));
    desk.store.confirm_stopped(&all.worker).await?;
    assert_eq!(desk.shows(&all.it).await?.standing, Standing::Completed);

    // Nothing merged and no flag was touched, and what was done stays done.
    let unfresh = |words: Vec<orchard_store::WordView>| {
        let words = words.into_iter();
        words
            .map(|word| (word.at, word.point, word.reached, word.on_for))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        unfresh(desk.plan(&all.rolling).await?.words),
        unfresh(words)
    );
    let stages = [
        (&all.rolling, Stage::Dropped),
        (&all.runs, Stage::Dropped),
        (&new, Stage::Dropped),
        (&all.unread, Stage::Done),
    ];
    for (task, stage) in stages {
        assert_eq!(desk.plan(task).await?.stage, stage);
    }
    // No news that one inside waits again. What is merged is news only because one elsewhere waits
    // for more than that.
    let news: Vec<NewsView> = desk.store.news_after("home", seen, 1000).await?;
    let says: Vec<_> = news.iter().map(|news| &*news.says).collect();
    assert_eq!(
        says,
        [
            "“Rolling” was dropped. Choose what Implement of “Elsewhere” waits for instead.",
            "“Runs” was dropped.",
            "“New” was dropped."
        ]
    );
    Ok(())
}

/// Two that it waits for are dropped with one tap.
#[tokio::test]
async fn whoever_waits_for_two_dropped_tasks_hears_once_that_it_waits_again() -> Result<()> {
    let desk = Desk::open().await?;
    let it = desk.initiative().await?;
    let one = desk.with(&it, desk.ready("A").await?).await?;
    let two = desk.with(&it, desk.ready("B").await?).await?;
    let waiter = desk.ready("C").await?;
    let accepted = [until(&one, Point::Accepted), until(&two, Point::Accepted)];
    done(desk.set(&waiter, None, &accepted).await?.unwrap());
    desk.accept_all(&one).await?;
    desk.accept_all(&two).await?;
    let mut seen = 0;
    desk.news(&mut seen).await?;
    done(desk.complete(&it).await?);
    let news = desk.news(&mut seen).await?;
    assert_eq!(news.len(), 2, "{news:?}");
    let again = news.iter().filter(|says| says.contains("waits again"));
    assert_eq!(again.count(), 1, "{news:?}");
    Ok(())
}

#[tokio::test]
async fn a_complete_initiative_stays_so_until_the_owner_opens_it() -> Result<()> {
    let desk = Desk::open().await?;
    let it = desk.initiative().await?;
    let task = desk.with(&it, desk.ready("A").await?).await?;
    let result = desk.accept_all(&task).await?;
    desk.merged(&task, true).await?;
    let dropped = desk.with(&it, desk.ready("B").await?).await?;
    desk.drop(&dropped).await?;
    done(desk.complete(&it).await?);

    let store = &desk.store;
    let closed = Refusal::InitiativeComplete(AIM.name.into());
    let other = desk.ready("C").await?;
    let moved = store.move_task(tap(), &other, None, Some(&it)).await?;
    assert_eq!(moved, Tapped::Refused(closed.clone()));
    let moved = store.move_task(tap(), &task, Some(&it), None).await?;
    assert_eq!(moved, Tapped::Refused(closed.clone()));
    let changed = store.change_initiative(tap(), &it, 2, AIM).await?;
    assert_eq!(changed, Tapped::Refused(closed.clone()));
    assert_eq!(
        desk.complete(&it).await?,
        Tapped::Refused(Refusal::Outdated)
    );

    // A merge that is taken back does not open it.
    done(desk.say(&task, Point::Merged, false).await?.unwrap());
    assert_eq!(desk.shows(&it).await?.standing, Standing::Completed);

    // Going on with one of its tasks does, if the tap says so.
    let undoes = |opens| Undoes {
        publication: 1,
        opens,
        ..Undoes::default()
    };
    for opens in [None, Some((&*it, 1)), Some(("i99", 2))] {
        let reopened = store.reopen(tap(), &result, undoes(opens), "Again").await?;
        assert_eq!(reopened, Tapped::Refused(Refusal::Outdated), "{opens:?}");
    }
    let without = store
        .reopen(tap(), &result, undoes(Some((&*it, 2))), "")
        .await?;
    assert_eq!(without, Tapped::Refused(Refusal::NoteNeeded));
    assert_eq!(desk.shows(&it).await?.version, 2, "a refused tap opened it");
    let reopened = store.reopen(tap(), &result, undoes(Some((&*it, 2))), "Again");
    done(reopened.await?);
    let view = desk.shows(&it).await?;
    assert_eq!((view.standing, view.version), (Standing::UnderWay, 3));
    assert_eq!(desk.plan(&dropped).await?.stage, Stage::Dropped);

    desk.accept_all(&task).await?;
    done(desk.complete(&it).await?);
    let take_up = |opens| TakingUp {
        publication: 1,
        result: None,
        opens,
    };
    let refused = store.take_up(tap(), &dropped, take_up(None)).await?;
    assert_eq!(refused, Tapped::Refused(Refusal::Outdated));
    done(
        store
            .take_up(tap(), &dropped, take_up(Some((&it, 4))))
            .await?,
    );
    assert_eq!(desk.shows(&it).await?.standing, Standing::UnderWay);
    Ok(())
}

#[tokio::test]
async fn a_done_task_that_nobody_can_check_says_when_it_was_last_read() -> Result<()> {
    let desk = Desk::open().await?;
    let it = desk.initiative().await?;
    let task = desk.with(&it, desk.ready("A").await?).await?;
    done(desk.set(&task, Some("new-charts"), &[]).await?.unwrap());
    let result = desk.accept_all(&task).await?;
    desk.merged(&task, true).await?;
    let on = Report {
        source: FLAGS,
        flag: Some("new-charts"),
        points: &[(Point::FlagSome, true), (Point::FlagEveryone, true)],
        ..repository(&task, &result, true)
    };
    desk.store.report(on).await?;
    let last = async || -> Result<Option<i64>> {
        let warning = desk.shows(&it).await?.warning.unwrap();
        let told = warning.unchecked.get(&task);
        Ok(told.map(|told| told.state.parse().unwrap()))
    };
    assert_eq!(last().await?, None);
    let words = desk.plan(&task).await?.words;
    let (merged, flag) = (words[0].read_at, words[1].read_at);
    assert!(merged < flag);
    desk.unreadable(FLAGS, None).await?;
    assert_eq!(last().await?, Some(flag), "the merge can still be read");
    desk.unreadable(Source::Repository, None).await?;
    assert_eq!(
        last().await?,
        Some(merged),
        "since then not all of it was seen"
    );
    Ok(())
}

#[tokio::test]
async fn clients_hear_what_changes_in_an_initiative() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("A").await?;
    let cursor = async || -> Result<i64> { Ok(desk.store.changes("home", None).await?.cursor) };
    let told = async |cursor| -> Result<Vec<String>> {
        Ok(desk.store.changes("home", Some(cursor)).await?.projects)
    };
    let before = cursor().await?;
    let it = desk.initiative().await?;
    assert_eq!(told(before).await?, [&*desk.project]);
    let before = cursor().await?;
    desk.with(&it, task.clone()).await?;
    assert_eq!(told(before).await?, [&*desk.project]);
    let before = cursor().await?;
    done(desk.store.move_task(tap(), &task, Some(&it), None).await?);
    assert_eq!(told(before).await?, [&*desk.project]);
    let before = cursor().await?;
    done(desk.complete(&it).await?);
    assert_eq!(told(before).await?, [&*desk.project]);
    Ok(())
}

#[tokio::test]
async fn a_task_that_comes_in_while_it_is_completed_is_never_left_open() -> Result<()> {
    let desk = Desk::open().await?;
    let other = Store::open(&desk.file).await?;
    let mut both = [0, 0];
    for turn in 0..20 {
        let it = desk.initiative().await?;
        desk.with(&it, desk.ready("A").await?).await?;
        let late = desk.ready("Late").await?;
        let screen = Screen::of(&desk.shows(&it).await?);
        let complete = desk.store.complete(tap(), &it, screen.sent());
        let comes = other.move_task(tap(), &late, None, Some(&it));
        let (completed, came) = if turn % 2 == 0 {
            tokio::join!(complete, comes)
        } else {
            let (came, completed) = tokio::join!(comes, complete);
            (completed, came)
        };
        let view = desk.shows(&it).await?;
        match (completed?, came?) {
            (Tapped::Done(_), Tapped::Refused(Refusal::InitiativeComplete(_))) => {
                assert_eq!((view.standing, view.tasks.len()), (Standing::Completed, 1));
                both[0] += 1;
            }
            (Tapped::Refused(Refusal::Outdated), Tapped::Done(())) => {
                assert_eq!((view.standing, view.tasks.len()), (Standing::UnderWay, 2));
                both[1] += 1;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(both.iter().sum::<i32>(), 20);
    Ok(())
}

#[tokio::test]
async fn a_crash_while_completing_leaves_all_or_nothing() -> Result<()> {
    let complete = async |store: &Store, tap: Tap<'_>, it: &str, screen: &Screen| {
        let done = store.complete(tap, it, screen.sent()).await?;
        assert!(!matches!(done, Tapped::Refused(_)), "{done:?}");
        Ok::<_, sqlx::Error>(matches!(done, Tapped::Done(_)))
    };
    let mut cuts = Cuts::default();
    for _ in 0..Cuts::TRIES {
        let pauses = cuts.pauses;
        let desk = Desk::open().await?;
        let other = Store::open(&desk.file).await?;
        let it = desk.initiative().await?;
        let runs = desk.with(&it, desk.ready("Runs").await?).await?;
        let worker = done(desk.start(&runs, 0).await?).worker;
        desk.with(&it, desk.ready("Waits").await?).await?;
        let mut seen = 0;
        desk.news(&mut seen).await?;
        let screen = Screen::of(&desk.shows(&it).await?);
        let once = named("complete");
        let first = cut_short(pauses, complete(&desk.store, once, &it, &screen));
        let finished = first.await.transpose()?;
        // The write that was cut short can still be on its way, and this waits for it.
        other.holder("home", &worker.phase).await?;
        let view = other.initiative("home", &it).await?.unwrap();
        let dropped = warning(&view).open.is_empty();
        let news = desk.news(&mut seen).await?.len();
        let expected = match view.standing {
            Standing::UnderWay => (false, 0, 1),
            Standing::Completing => (true, 2, 2),
            other => panic!("{other:?} after {pauses}"),
        };
        assert_eq!((dropped, news, view.version), expected, "after {pauses}");
        let active = other.fence(&worker).await?;
        assert_eq!(active, !dropped, "after {pauses}");
        assert!(finished.is_none() || dropped, "after {pauses}");
        if cuts.enough(finished.is_some()) {
            return Ok(());
        }
        if dropped {
            assert!(!complete(&other, once, &it, &screen).await?, "done twice");
        }
    }
    panic!("only {} of {} were cut short", cuts.made, Cuts::TRIES)
}

/// Only the sentence on screen counts, whatever else is known.
#[tokio::test]
async fn the_warning_says_how_far_a_flag_is_on_now() -> Result<()> {
    let desk = Desk::open().await?;
    let it = desk.initiative().await?;
    let task = desk.with(&it, desk.ready("A").await?).await?;
    done(desk.set(&task, Some("new-charts"), &[]).await?.unwrap());
    let result = desk.accept_all(&task).await?;
    let flags = async |name, some, everyone, on_for| -> Result<()> {
        let report = Report {
            source: Source::Connector(name),
            flag: Some("new-charts"),
            points: &[(Point::FlagSome, some), (Point::FlagEveryone, everyone)],
            on_for,
            ..repository(&task, &result, true)
        };
        desk.store.report(report).await?;
        Ok(())
    };
    let ends = async |how: &str| -> Result<()> {
        let says = warning(&desk.shows(&it).await?).open[&task].says.clone();
        assert!(
            says.ends_with(&format!(" Its flag stays {how}.")),
            "{says}, not {how}"
        );
        Ok(())
    };
    // Nobody knows about the merge, so what is known of the flag decides nothing else.
    let old = Screen::of(&desk.shows(&it).await?);
    ends("as it is").await?;
    flags("flags", true, true, None).await?;
    ends("on for everyone").await?;
    let late = desk.store.complete(tap(), &it, old.sent()).await?;
    assert_eq!(
        late,
        Tapped::Refused(Refusal::Outdated),
        "it said something else"
    );

    flags("flags", true, false, Some("10%")).await?;
    ends("on for 10%").await?;
    flags("flags", true, true, Some("100%")).await?;
    ends("on for everyone").await?;
    flags("flags", true, false, Some("20%")).await?;
    flags("flags", false, false, None).await?;
    ends("as it is").await?;
    // The owner knows better, and nobody says how far.
    done(desk.say(&task, Point::FlagSome, true).await?.unwrap());
    ends("on for some people").await?;
    flags("flags", true, false, Some("30%")).await?;
    ends("on for 30%").await?;
    done(desk.say(&task, Point::FlagSome, false).await?.unwrap());
    ends("as it is").await?;
    Ok(())
}

#[tokio::test]
async fn clients_hear_when_work_ends() -> Result<()> {
    let desk = Desk::open().await?;
    let it = desk.initiative().await?;
    let cursor = async || -> Result<i64> { Ok(desk.store.changes("home", None).await?.cursor) };
    let told = async |cursor| -> Result<bool> {
        let changes = desk.store.changes("home", Some(cursor)).await?;
        Ok(changes.projects.contains(&desk.project))
    };
    let merged = desk.with(&it, desk.ready("A").await?).await?;
    desk.accept_all(&merged).await?;
    let before = cursor().await?;
    desk.merged(&merged, true).await?;
    assert!(told(before).await?, "it got done");
    let runs = desk.with(&it, desk.ready("B").await?).await?;
    let worker = done(desk.start(&runs, 0).await?).worker;
    let dropped = desk.with(&it, desk.ready("C").await?).await?;
    let before = cursor().await?;
    desk.drop(&dropped).await?;
    assert!(told(before).await?, "it was dropped");
    let before = cursor().await?;
    desk.take_up(&dropped).await?;
    assert!(told(before).await?, "it was taken up");
    done(desk.complete(&it).await?);
    assert_eq!(desk.shows(&it).await?.standing, Standing::Completing);
    let before = cursor().await?;
    desk.store.confirm_stopped(&worker).await?;
    assert!(told(before).await?, "it is complete");
    let view = desk.shows(&it).await?;
    assert_eq!(view.standing, Standing::Completed);
    assert_eq!(
        view.warning,
        Some(WarningView::default()),
        "nobody can complete it now"
    );
    Ok(())
}

/// Every row of the database, by table.
type Rows = BTreeMap<String, Vec<String>>;

impl Desk {
    async fn rows(&self) -> Result<Rows> {
        let tables =
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'";
        let mut rows = Rows::new();
        for table in sqlx::query_scalar::<_, String>(tables)
            .fetch_all(&self.raw)
            .await?
        {
            let columns = format!(
                "SELECT group_concat('\"' || name || '\"') FROM pragma_table_info('{table}')"
            );
            let columns: String = sqlx::query_scalar(&columns).fetch_one(&self.raw).await?;
            let all = format!("SELECT json_array({columns}) FROM \"{table}\" ORDER BY rowid");
            rows.insert(table, sqlx::query_scalar(&all).fetch_all(&self.raw).await?);
        }
        Ok(rows)
    }

    /// The same without what dropping and taking up write themselves.
    async fn work(&self) -> Result<Rows> {
        let mut rows = self.rows().await?;
        for own in [
            "artifact_moments",
            "changes",
            "clock",
            "commands",
            "drops",
            "news",
            "news_tasks",
            "resting_rules",
            "still_resting",
        ] {
            rows.remove(own);
        }
        Ok(rows)
    }
}

/// What can still happen while a task is dropped, and why.
const STILL: &[(&str, &str)] = &[
    (
        "begin_review",
        "only on a live task with the same accepted work",
    ),
    (
        "may_read_reviews",
        "a dropped task loses the approval to start",
    ),
    (
        "begin_review_repair",
        "requires live approval and accepted work on an open draft",
    ),
    ("reviews_to_read", "no brief after the drop"),
    ("assess_reviews", "no assessment after the drop"),
    (
        "send_review_answer",
        "a dropped task loses the permission to answer",
    ),
    ("refer_review", "only about work that is still open"),
    ("offer_result", "refused, see lead-accepts.rs"),
    ("give_unreadable", "only gives a result to the owner"),
    ("accept_as_lead", "refused, see lead-accepts.rs"),
    ("accept_by_checks", "refused, see checks-accept.rs"),
    ("wait_for_request_checks", "leaves a dropped task out"),
    ("hand_up_result", "refused, see lead-accepts.rs"),
    ("take_result", "refused, see lead-accepts.rs"),
    ("send_by_rule", "refused, see the next test"),
    ("send_on_by_rule", "refused, see the next test"),
    ("wait_for_owner", "refused, see the next test"),
    (
        "ask_what_is_left",
        "only asks the owner, and not for a dropped task",
    ),
    ("rule_ended", "only takes a right away"),
    (
        "found_elsewhere",
        "only takes a right away, and remembers a draft that is open already",
    ),
    ("decline_wish", "only says no"),
    ("put_wish_away", "only takes one off the page"),
    ("let_rule_count", "about a right, which opens nothing here"),
    ("may_push", "refused, see ask-to-open.rs"),
    ("may_ask", "refused, see the next test"),
    ("sent", "how a tap from before went"),
    ("stopped_sending", "how a tap from before went"),
    ("looked", "what GitHub says of a tap from before"),
    ("stands", "what GitHub says of a tap from before"),
    ("was_made", "only reads"),
    ("agreed_before", "only reads a setting receipt"),
    ("saved_workflow", "only reads a workflow receipt"),
    ("made_task", "only reads"),
    ("take_up", "ends it"),
    ("let_rules_act", "refused, see the next test"),
    ("ask_no_more", "only takes back questions"),
    ("say", "a word about what is outside"),
    ("report", "a word about what is outside"),
    ("read_again", "a word about what is outside"),
    ("cannot_read", "a word about what is outside"),
    ("stop", "the worker was cut off already"),
    ("complete", "about an initiative"),
    ("create_initiative", "about an initiative"),
    ("change_initiative", "about an initiative"),
    ("open_initiative", "about an initiative"),
    ("create_task", "about a project"),
    ("create_review", "about a project"),
    ("propose", "about a project, and creates nothing"),
    ("accept_proposal", "about a project, and only adds tasks"),
    ("decline_proposal", "about a project, and creates nothing"),
    ("create_project", "about a project"),
    ("create_empty_project", "creates a project without a task"),
    ("change_project", "about a project"),
    ("rename_project", "only changes the name of the project"),
    ("set_upstream", "about a project"),
    ("save_workflow", "a copy for future tasks only"),
    ("set_who_accepts", "about a project"),
    ("take_back_who_accepts", "about a project"),
    ("set_how_to_try", "about a project"),
    ("set_identity", "about a project"),
    ("set_lead", "about a project"),
    ("pause", "about a project"),
    ("archive_project", "about a project"),
    ("bring_project_back", "about a project"),
    ("delete_project", "about a project"),
    ("deleted", "only says that the folders are gone"),
    ("go_on", "about a project"),
    ("hold_task", "only holds more back"),
    ("choose_lead", "about a project"),
    ("set_project_limit", "about a project"),
    ("choose_agent", "about a project"),
    ("lead_does_not_start", "about the questions of other tasks"),
    ("set_budget", "about an account"),
    (
        "allow",
        "about an account, and names nothing of a dropped task, see the next test",
    ),
    ("set_favorite", "about an account"),
    ("set_balanced", "about an account"),
    ("set_starts", "about an account"),
    ("choose_at_limit", "about an account"),
    ("set_keeps", "about an account"),
    ("limit_choice_is_over", "about an account"),
    ("runs_known_as", "about an account"),
    ("ask_after_limit", "refused, see at-a-limit.rs"),
    ("go_on_after_limit", "refused, see at-a-limit.rs"),
    ("forget_by_use", "about an account"),
    ("save_account", "about an account"),
    ("know_account", "about an account"),
    ("observed_person", "about the sign-in on an account"),
    ("observed_name", "about the sign-in on an account"),
    ("acted_before", "only reads"),
    ("accept_end", "about a run that ended"),
    ("add_to_end", "about a run that ended"),
    ("always_needs_person", "only takes a right away"),
    ("start_is_kept", "only holds a log reader back"),
    (
        "answer_logs",
        "refused after the rollout ends, see with_logs.rs",
    ),
    (
        "needs_no_person",
        "starts nothing, and a dropped task has nothing that would go on",
    ),
    ("allow_reader", "about a connected tool"),
    (
        "let_logs_go",
        "which provider may read a log of the project",
    ),
    ("renew_reader", "about a connected tool"),
    ("take_back_reader", "about a connected tool"),
    ("start_thread", "about a thread, which has no task"),
    ("write_in_thread", "about a thread, which has no task"),
    ("see_thread", "about a thread, which has no task"),
    ("put_away", "about a thread, which has no task"),
    ("wake_threads", "about a thread, which has no task"),
    ("let_draft", "about a connected tool"),
    ("leave_draft", "a text for the owner, and no task"),
    ("opened_draft", "a text for the owner, and no task"),
    ("throw_away_draft", "a text for the owner, and no task"),
    ("end_old_drafts", "a text for the owner, and no task"),
    ("finish_lead", "about the Lead's own run"),
    ("news_for_lead", "about the Lead's own run"),
    ("talk_for_lead", "about the Lead's own run"),
    ("prior_reply", "only a receipt and the run's deadline"),
    ("reply_to_owner", "a word to the owner"),
    ("write_to_lead", "a word to the project's Lead"),
    ("interrupt_lead", "a word to the project's Lead"),
    ("interrupt_thread", "about a thread, which has no task"),
    ("end_interrupt", "only ends a right to go on"),
    (
        "interrupt_is_over",
        "gives what an ended Lead had to the owner",
    ),
    (
        "start_interrupted",
        "the drop ends that right, see `interrupt-an-agent`",
    ),
    (
        "begin_with_lead",
        "the first word to a Lead that it chooses",
    ),
    ("refresh_lead", "about the conversation with the Lead"),
    ("ask", "needs a worker that is not cut off"),
    ("attach", "needs a worker that is not cut off"),
    ("write_design", "needs a worker that is not cut off"),
    ("finish_review", "needs a worker that is not cut off"),
    ("save", "needs a worker that is not cut off"),
    ("lease", "needs a worker that is not cut off"),
    ("admit", "needs a worker that is not cut off"),
    (
        "begins_now",
        "refused, because the drop cut its worker off, see below",
    ),
    ("begin_call", "needs a worker that is not cut off"),
    ("repeat_save", "needs a worker that is not cut off"),
    ("keep_feedback", "needs a worker that is not cut off"),
    ("decide_agent", "needs a worker that is not cut off"),
    ("begin_anew", "needs a worker that is not cut off"),
    ("record_process", "needs a worker that is not cut off"),
    ("end_run_for", "how the last worker ended"),
    ("fence", "how the last worker ended"),
    ("report_usage", "what the last worker spent"),
    ("confirm_stopped", "how the last worker ended"),
    ("runs_for", "how the last worker ended"),
    ("set_aside", "how the last worker ended"),
    ("record_kept", "how the last worker ended"),
    ("keep_left_running", "how the last worker ended"),
    ("log_steps", "how the last worker ended"),
    ("name_model", "how the last worker ended"),
    (
        "name_conversation",
        "only says what is true of the last worker's conversation",
    ),
    (
        "conversation_asks_for",
        "only says what is true of the last worker's conversation",
    ),
    (
        "read_its_brief",
        "only says what is true of the last worker's conversation",
    ),
    (
        "brief_arrived",
        "only says what is true of the last worker's conversation",
    ),
    (
        "brief_may_be_gone",
        "only says what is true of the last worker's conversation",
    ),
    (
        "person_is_unknown",
        "only says what is true of the last worker's conversation",
    ),
    (
        "finished_conversations",
        "only removes the last worker's conversation",
    ),
    (
        "conversation_gone",
        "only says that a conversation is removed",
    ),
    ("reach", "how the last worker ended"),
    ("start_check", "refused, see change-checks.rs"),
    ("end_check", "a check that began before"),
    ("record_given", "a branch that was on its way"),
    ("agree_to_kind", "about an artifact type"),
    ("take_back_kind", "about an artifact type"),
    ("set_priority", "only says how important it is"),
    ("sort_home", "about the first page"),
    ("look_at_answers", "only says that the owner looked"),
    ("next_try_waits", "only says that a rule waits"),
    ("set_override", "about an artifact type"),
    ("confirm_place", "about a thing outside, which has no task"),
    (
        "say_yes_after_draft",
        "about a thing outside, which has no task",
    ),
    ("observe_merge", "records what was held outside"),
    ("may_still_merge", "checks an action that was already begun"),
    ("hold_merge", "about a thing outside, which has no task"),
    ("end_hold", "about a thing outside, which has no task"),
    ("choose_person", "about people"),
    ("begin_look", "about a thing outside, which has no task"),
    ("keep_look", "what is new there waits, and nobody gets it"),
    ("see_news", "about a thing outside, which has no task"),
    ("begin_action", "the owner's own tap about a thing outside"),
    (
        "set_rule",
        "the owner says who may, and nothing happens by it",
    ),
    (
        "set_create_rule",
        "the owner says who may, and nothing happens by it",
    ),
    ("end_rules", "only takes a right away"),
    ("send_prepared", "refused, see ask-and-hear.rs"),
    ("send_tapped", "the owner's own tap about a thing outside"),
    ("rule_did_not_start", "only says why nothing went out"),
    (
        "merge_interrupted",
        "records why a merge never left and limits further starts",
    ),
    ("end_action", "how an action from before went"),
    ("cut_off_actions", "how an action from before went"),
    (
        "forget_moments",
        "about what an artifact type wants to hear",
    ),
    (
        "begin_moment",
        "an artifact type hears that its task was dropped, and nothing older, see below",
    ),
    ("moment_failed", "about a program outside"),
    ("moment_was_not_told", "about the Host"),
    (
        "keep_proposals",
        "that it was dropped is a reason too, and the owner answers",
    ),
    ("settle_action", "how an action from before went"),
    ("decline_action", "only says no"),
    ("wait_for", "needs a worker that is not cut off"),
    ("end_waits", "how a wait ended, and nobody starts for it"),
    ("deployment_kinds", "about the Host"),
    ("forget_reads", "about the Host"),
    ("end_first_look", "about the Host"),
    ("hand_up_overdue", "leaves out dropped tasks, see below"),
    ("move_on", "the drop ended what it would move"),
    ("may_still_move", "the drop ended what it would move"),
    (
        "tap_rollout",
        "the drop ended what it is about, and a flag left behind can only be taken over",
    ),
    (
        "saw_flag",
        "only says who has a flag, see `open-step-by-step`",
    ),
    ("take_back", "inside reopen or tap_flag_end, both refused"),
    ("tap_flag_end", "refused, see `end-of-a-flag`"),
    ("may_still_delete", "refused, see `end-of-a-flag`"),
    (
        "watch_flag_end",
        "what a look says, and the Host asks for none of a dropped task, see `end-of-a-flag`",
    ),
    ("report_flags", "a word about what is outside"),
];

/// The work on a task as it goes to `tide/timer`.
fn sending(result: &str) -> NewSending {
    NewSending {
        result: result.into(),
        host: "github.com".into(),
        repository: "tide/timer".into(),
        public: false,
        internal: false,
        base: "main".into(),
        branch: "orchard/x".into(),
        parent: "base".into(),
        files: "save".into(),
        author: "Kim <kim@example.com>".into(),
        title: "Alarms".into(),
        request_title: None,
        text: String::new(),
        credit: "Made with Orchard".into(),
        at: 1,
        commit: "sent".into(),
        onto: None,
        joined: None,
        stands_on: None,
        draft: false,
        chose: None,
        shown: None,
        opens: None,
        confirms: None,
        operation: String::new(),
    }
}

/// Whoever adds a method that writes has to say here whether a dropped task refuses it.
#[tokio::test]
async fn a_dropped_task_stands_still() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    done(lead.await?);
    // A Lead works on a question of another task when these are dropped.
    desk.ask(&desk.ready("Elsewhere").await?).await?;
    let order = order();
    let lead = store.start_lead("home", &desk.project, "base", order.policy, order.reach);
    let LeadStarted::New(lead) = lead.await? else {
        panic!("no Lead")
    };
    let lead = lead.worker;
    store.lease(&lead, order.policy).await?;

    let undecided = desk.ready("Undecided").await?;
    let result = desk
        .propose(&done(desk.start(&undecided, 0).await?))
        .await?;
    let asks = desk.ready("Asks").await?;
    let question = desk.ask(&asks).await?;
    let half = desk.ready("Half").await?;
    let letter = outside::link(store, "home", outside::letter("one", &half)).await?;
    let accepted = desk.accept(&half, 0).await?;
    let run = done(desk.start(&half, 1).await?).worker;
    // Its worker waits for a letter, and what it waited for came.
    let see = |now, one| outside::see(store, "home", &letter.artifact, now, one);
    let unsigned = outside::Letter::default();
    let words = unsigned.clone().remark("r1", "ana", "Softer");
    let signed = outside::Letter {
        signed: true,
        ..words.clone()
    };
    see(1, &unsigned).await?;
    see(2, &words).await?;
    let saving = Saving {
        after: 0,
        files: "waits",
        note: "",
        handled: &[],
    };
    let on = [WaitsFor {
        artifact: letter.artifact.clone(),
        reading: 2,
        events: vec!["signed".into()],
    }];
    let waited = store.wait_for(&run, saving, &on, 7, 2).await?;
    assert_eq!(waited, Waiting::Began);
    see(3, &signed).await?;
    let kinds = BTreeSet::from(["letter".to_owned()]);
    assert_eq!(store.end_waits("home", &kinds, &|| 60_000).await?.len(), 1);
    assert_eq!(store.to_continue("home").await?.len(), 1);
    let held = store.news_of_task("home", &half).await?.remove(0).held;
    let held = [held[0].id];
    let phase = async |task: &str, position: usize| -> Result<String> {
        Ok(desk.phases(task).await?.remove(position).0)
    };
    let (of_undecided, of_asks) = (phase(&undecided, 0).await?, phase(&asks, 0).await?);
    let of_half = phase(&half, 1).await?;
    // What was sent of it is open, and no artifact type found that yet.
    let open = "INSERT INTO sendings (space,id,task,result,kind,host,repository,public,base,branch,
        parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,request_there,
        line)
        VALUES ('home','of half',?1,?2,'github','github.com','tide/timer',0,'main','orchard/x','base',
        'save','Kim','Alarms','','',1,'owner','sent','opened',7,'open','yes',?1||'-1')";
    let open = sqlx::query(open).bind(&half).bind(&accepted);
    open.execute(&desk.raw).await?;
    let before = desk.work().await?;
    let moments = store.moments("home", i64::MAX).await?;
    assert!(moments.iter().any(|one| one.name == "result_accepted"));
    for task in [&undecided, &asks, &half] {
        desk.drop(task).await?;
    }
    let still = desk.rows().await?;

    let mut tried = BTreeSet::new();
    let mut check = async |name: &str, refused: bool| -> Result<()> {
        assert!(refused, "{name} did something");
        let now = desk.rows().await?;
        for (table, rows) in &still {
            assert_eq!(&now[table], rows, "{name} changed {table}");
        }
        tried.insert(name.to_owned());
        Ok(())
    };
    const NO: Refusal = Refusal::Dropped;
    let none = Receiver {
        generation: 1,
        working: false,
        outdates: Some(&result),
    };
    let said = store.note(tap(), &of_undecided, "Softer", 1, none).await?;
    check("note", said == Tapped::Refused(NO)).await?;
    let now = Interrupting {
        policy: order.policy,
        signed_in: None,
    };
    let said = store.interrupt_with_note(tap(), &of_undecided, "Softer", 1, none, now);
    check("interrupt_with_note", said.await? == Tapped::Refused(NO)).await?;
    let change = NewWords {
        of: OwnWords::Note {
            phase: &of_undecided,
            publication: 1,
        },
        message: 1,
        was: "Loud",
        says: None,
    };
    let said = store.change_words(tap(), change).await?;
    check("change_words", said == Tapped::Refused(NO)).await?;
    let waiting = WaitingWords {
        of: change.of,
        message: change.message,
        was: change.was,
        generation: 1,
    };
    let said = store.interrupt_with_waiting(tap(), waiting, now).await?;
    check("interrupt_with_waiting", said == Tapped::Refused(NO)).await?;
    let said = desk.decide(store, tap(), &result).await?;
    check("decide", said == Tapped::Refused(NO)).await?;
    let merge = orchard_store::ReviewAt {
        task: &half,
        artifact: &letter.artifact,
        result: &accepted,
        sending: "of half",
        target: &orchard_store::MergeTarget {
            repository: "tide/timer".into(),
            number: 7,
            head: "sent".into(),
            base: "main".into(),
            tip: "base".into(),
            from: "base".into(),
            difference: "files".into(),
            method: "merge".into(),
            queue: false,
            account: "owner".into(),
        },
        kind: &orchard_store::OfKind::default(),
        places: &[],
    };
    {
        let order = orchard_store::ConfirmedStep {
            number: 1,
            step: orchard_core::merging::confirmed::Step::Merge,
            at: merge,
            operation: "one",
        };
        let words = orchard_store::ActionWords {
            title: "Merge".into(),
            changes: String::new(),
            protects: String::new(),
            risk: None,
            acts_as: None,
            seen_by_others: true,
            can_be_undone: false,
        };
        let begun = store
            .begin_confirmed("home", &order, Some(&words), 1)
            .await?;
        check("begin_confirmed", begun.is_none()).await?;
        let sent = store.send_confirmed("home", "one", &order).await?;
        check("send_confirmed", !sent).await?;
    }
    let said = store
        .confirm_merge(tap(), merge, "as shown", async {
            panic!("a dropped task cannot reach the acceptance preview")
        })
        .await?;
    check("confirm_merge", said == Tapped::Refused(NO)).await?;
    struct NoRules;
    impl orchard_store::ListRules for NoRules {
        fn kind(&self, _: &orchard_store::ArtifactView) -> Option<orchard_store::OfKind> {
            unreachable!()
        }
        fn says(
            &self,
            _: &orchard_store::ArtifactView,
            _: &orchard_store::RuleHere,
            _: orchard_core::merging::Merging,
            _: Option<&str>,
            _: Option<orchard_store::ActionProgress>,
        ) -> Option<String> {
            unreachable!()
        }
    }
    let list = orchard_store::ChangeList {
        task: &half,
        picks: &[],
        shown: Some("as shown"),
    };
    let receipt = store.list_receipt(tap(), &list).await?;
    check("list_receipt", receipt == Some(Tapped::Refused(NO))).await?;
    let said = store
        .decide_changes(tap(), &list, &BTreeMap::new(), &NoRules, 0)
        .await?;
    check("decide_changes", said == Tapped::Refused(NO)).await?;
    let said = store
        .withdraw_merge(tap(), &half, &letter.artifact, 1)
        .await?;
    check("withdraw_merge", said == Tapped::Refused(NO)).await?;
    let back = Decide {
        touched: None,
        result: &result,
        commit: "base",
        publication: 1,
        checks: &[],
        verdict: Verdict::SendBack,
        note: "Softer",
    };
    let accept = Decide {
        touched: None,
        verdict: Verdict::Accept {
            despite_checks: false,
        },
        ..back
    };
    let said = store.accept_for_sending(tap(), accept, "{}").await?;
    check("accept_for_sending", said == Tapped::Refused(NO)).await?;
    let said = store
        .decide_after(tap(), accept, Some("{}"), "[]", |_| {
            std::future::ready(true)
        })
        .await?;
    check("decide_after", said == Tapped::Refused(NO)).await?;
    let from = desk.starts_from().await?;
    let on = GoesOn {
        account: "codex",
        asks: &Asks::default(),
        plan: 0,
        newest: 1,
        pause: PauseShown::default(),
        without: None,
        starts_from: &from,
    };
    let said = store.send_back_and_go_on(tap(), back, on).await?;
    check("send_back_and_go_on", said == Tapped::Refused(NO)).await?;
    let chosen = [FindingChosen {
        finding: 1,
        choice: FindingChoice::Follow,
        words: "Softer".into(),
    }];
    let sends = Sends {
        others: &[],
        round: None,
        findings: Some(("r99", &chosen)),
        goes_on: Some(on),
    };
    let said = store.send_back_with(tap(), back, sends).await?;
    check("send_back_with", said == Tapped::Refused(NO)).await?;
    let said = store.revise(tap(), &undecided, "Another", 1).await?;
    check("revise", said == Tapped::Refused(NO)).await?;
    let said = store
        .revise_design(tap(), &undecided, "Another", 1, 0)
        .await?;
    check("revise_design", said == Tapped::Refused(NO)).await?;
    let brief = AcceptBrief {
        limits: None,
        revision: 1,
        text: None,
        newest: 1,
        accepted: 0,
        plan: 0,
        closes: &[],
        stops: &[],
        undoes: &[],
        starts: None,
    };
    let said = store.accept_brief(tap(), &undecided, brief).await?;
    check("accept_brief", said == Tapped::Refused(NO)).await?;
    let approve = Approve {
        revision: 1,
        newest: 1,
        publication: 1,
        plan: 0,
        accepted: 0,
        closes: &[],
        stops: &[],
        outdates: std::slice::from_ref(&result),
        left_out: None,
        review: None,
        starts: None,
        drafts: None,
        optional: &[],
        rollouts: &[],
        changes: ChangesShown::default(),
    };
    let said = store.approve(tap(), &undecided, approve).await?;
    check("approve", said == Tapped::Refused(NO)).await?;
    let said = store
        .approve_after(
            tap(),
            &undecided,
            approve,
            &Default::default(),
            "[]",
            |_| std::future::ready(true),
        )
        .await?;
    check("approve_after", said == Tapped::Refused(NO)).await?;
    let said = store.let_move(tap(), &undecided, (1, 1), &[]).await?;
    check("let_move", said == Tapped::Refused(NO)).await?;
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    let said = store.reopen(tap(), &accepted, undoes, "Again").await?;
    check("reopen", said == Tapped::Refused(NO)).await?;
    let said = store
        .reopen_with(tap(), &accepted, undoes, "Again", sends)
        .await?;
    check("reopen_with", said == Tapped::Refused(NO)).await?;
    let said = store.retry_branch(tap(), &accepted, "orchard/x").await?;
    check("retry_branch", said == Tapped::Refused(NO)).await?;
    let new = sending(&result);
    let said = store.send(tap(), &undecided, &new, (None, None)).await?;
    check("send", said == Tapped::Refused(NO)).await?;
    let said = store.send_on(tap(), &undecided, ("s1", 1)).await?;
    check("send_on", said == Tapped::Refused(NO)).await?;
    let said = store.leave_sending(tap(), &undecided, ("s1", 1), None);
    check("leave_sending", said.await? == Tapped::Refused(NO)).await?;
    let rest = Rest {
        publication: 1,
        result: result.clone(),
        phases: vec![],
        last: None,
    };
    let said = store.leave_out(tap(), &undecided, &rest).await?;
    check("leave_out", said == Tapped::Refused(NO)).await?;
    let said = store
        .leave_out_after(tap(), &undecided, &rest, "[]", |_| std::future::ready(true))
        .await?;
    check("leave_out_after", said == Tapped::Refused(NO)).await?;
    let said = store.bring_back(tap(), &undecided, "l1").await?;
    check("bring_back", said == Tapped::Refused(NO)).await?;
    let said = store
        .bring_back_with_links(tap(), &undecided, "l1", &Default::default())
        .await?;
    check("bring_back_with_links", said == Tapped::Refused(NO)).await?;
    let said = store
        .rerun_checks(tap(), &of_undecided, "base", &[])
        .await?;
    check("rerun_checks", said == Tapped::Refused(NO)).await?;
    let said = store
        .renew_checks(tap(), &undecided, &[], &[], None)
        .await?;
    check("renew_checks", said == Tapped::Refused(NO)).await?;
    let said = store
        .choose_task(tap(), &half, PauseShown { number: 1, pace: 0 })
        .await?;
    check("choose_task", said == Tapped::Refused(NO)).await?;
    let first = store
        .start(tap(), &of_half, "base", &[], &[], order)
        .await?;
    check("start", first == Tapped::Refused(NO)).await?;
    let shown_first = First {
        base: "base",
        earlier: &[],
        waiting: &[],
        keep: true,
        design: None,
    };
    let said = store
        .start_first(tap(), &of_half, shown_first, order)
        .await?;
    check("start_first", said == Tapped::Refused(NO)).await?;
    let said = store
        .start_approved("home", &of_asks, "base", order, None)
        .await?;
    let no = Refusal::Handoff(Blocked::AskOwner);
    check("start_approved", said.unwrap_err() == no).await?;
    let said = desk.by_itself(&undecided, &[1]).await?;
    check("start_by_itself", said == Tapped::Refused(NO)).await?;
    let said = store.ask_first(tap(), &undecided, 1).await?;
    check("ask_first", said == Tapped::Refused(NO)).await?;
    let said = store.end_review_reads(tap(), &undecided, 1).await?;
    check("end_review_reads", said == Tapped::Refused(NO)).await?;
    let said = store.end_drafts(tap(), &undecided, 1).await?;
    check("end_drafts", said == Tapped::Refused(NO)).await?;
    let said = store.leave_repair(tap(), &undecided, "r1", 2, 1).await?;
    check("leave_repair", said == Tapped::Refused(NO)).await?;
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
    let said = store.resume(tap(), &of_half, shown, order).await?;
    check("resume", said == Tapped::Refused(NO)).await?;
    let said = store.replace(&run, Asker::Host, order).await?;
    check("replace", said == Replaced::Refused(NO)).await?;
    assert_eq!(store.to_continue("home").await?, []);
    assert_eq!(store.to_look("home", 0).await?, []);
    let said = store.continue_awaited(&run, order, None).await?;
    check("continue_awaited", said.unwrap_err() == NO).await?;
    let about = About {
        role: "Another",
        wants: &[],
        phase: None,
    };
    let new = outside::letter("two", &half);
    let said = store.link_artifact(tap(), new, 4).await?;
    check("link_artifact", said == Tapped::Refused(NO)).await?;
    let said = store.link_for_agent(&lead, new, 4).await?;
    check("link_for_agent", said == Linked::Refused(NO)).await?;
    let found = FoundSending {
        kind: "letter",
        theirs: "seven",
        place: None,
        title: "Alarms",
        link: None,
    };
    let said = store.link_sending("home", "of half", found, 4).await?;
    check("link_sending", said == LinkedSending::Over).await?;
    assert_eq!(store.unlinked_sendings("home").await?.len(), 0);
    let input = Values::new();
    let words = ActionWords {
        title: "Send it".into(),
        changes: "It is sent.".into(),
        protects: String::new(),
        risk: None,
        acts_as: None,
        seen_by_others: true,
        can_be_undone: false,
    };
    let wanted = WantedAction {
        artifact: &letter.artifact,
        action: "send",
        input: &input,
        kind: &outside::letters("files"),
        reading: 1,
        digest: "",
        words: &words,
        why: "It is ready.",
        call: "1",
    };
    let wish = NewWish {
        call: "1",
        task: &half,
        input: &input,
        why: "It is ready.",
        how: "gh",
        change: None,
    };
    let said = store.wish_to_create(&lead, wish, 4).await?;
    check("wish_to_create", said == Wished::Refused(NO)).await?;
    let said = store.propose_action(&lead, wanted, 4).await?;
    check("propose_action", said == Wanted::Refused(NO)).await?;
    let by_itself = ByRule {
        look: 1,
        what: ToActFor {
            artifact: &letter.artifact,
            action: "send",
            task: &half,
            draft: None,
        },
        kind: &outside::letters("one"),
        operation: "o",
        words: &|given, _| Ok((given.clone(), words.clone())),
    };
    let said = store.begin_by_rule("home", by_itself, 4).await?;
    let over = Allowed::No(NotNow::TaskIsOver);
    check("begin_by_rule", said == over).await?;
    let said = store.prepare_action("home", by_itself, 4).await?;
    check("prepare_action", said.is_none()).await?;
    let said = store.change_link(tap(), &letter.link, 1, about).await?;
    check("change_link", said == Tapped::Refused(NO)).await?;
    let access = orchard_store::AccessChange {
        link: letter.link.clone(),
        number: 1,
        shown: String::new(),
        action: "comment".into(),
        allow: true,
    };
    let said = store
        .set_access(tap(), &access, &orchard_store::OfKind::default(), 4)
        .await?;
    check("set_access", said == Tapped::Refused(NO)).await?;
    let earlier = orchard_store::AccessAnswer {
        link: letter.link.clone(),
        shown: String::new(),
        allow: true,
    };
    let said = store
        .allow_earlier(tap(), &[earlier], &Default::default(), 4)
        .await?;
    check(
        "allow_earlier",
        said == Tapped::Done(vec![letter.link.clone()]),
    )
    .await?;
    let said = store.unlink(tap(), &letter.link, 1, 4).await?;
    check("unlink", said == Tapped::Refused(NO)).await?;
    let said = store.handle_news(tap(), &letter.link, &held, true);
    check("handle_news", said.await? == Tapped::Refused(NO)).await?;
    let said = store.move_task(tap(), &half, None, None).await?;
    check("move_task", said == Tapped::Refused(NO)).await?;
    let twice = Dropping {
        publication: 1,
        ..Dropping::default()
    };
    let said = store.drop_task(tap(), &half, twice).await?;
    check("drop_task", said == Tapped::Refused(NO)).await?;
    let plan = Plan {
        version: 0,
        flag: Some("surprise"),
        waits: &[],
    };
    let said = store.set_plan(tap(), &half, plan).await?;
    check("set_plan", said == Ok(Tapped::Refused(NO))).await?;
    let said = store.plan(&lead, &half, plan).await?;
    check("plan", said == Planned::Refused(NO)).await?;

    // The question is with the Lead, and neither it nor the owner can do anything with it.
    let asked = store.request("home", &question).await?.unwrap();
    assert!(asked.with_lead);
    let choice = Choice {
        request: &question,
        version: 1,
        publication: 1,
        wording: 1,
        response: Some(&asked.worded.responses[0]),
        note: "",
    };
    let none = Receiver {
        generation: 1,
        ..Receiver::default()
    };
    let said = store.answer(tap(), &[choice], none).await?;
    check("answer", said == Tapped::Refused(NO)).await?;
    let said = store.answer_and_go_on(tap(), &[choice], none, on).await?;
    check("answer_and_go_on", said == Tapped::Refused(NO)).await?;
    let said = store.take(tap(), &question, 1).await?;
    check("take", said == Tapped::Refused(NO)).await?;
    let shown = LeadShown {
        generation: 1,
        working: true,
        ..LeadShown::default()
    };
    let said = store
        .ask_lead(tap(), &question, 1, shown, "base", order)
        .await?;
    check("ask_lead", said == Tapped::Refused(NO)).await?;
    let said = store
        .interpret(&lead, choice, "The design", order.policy)
        .await?;
    check("interpret", said == Answered::Missing).await?;
    let said = store.pass_up(&lead, &question, 1, "Both fit", None).await?;
    check("pass_up", said == Moved::Missing).await?;
    let batch = store.lease(&lead, order.policy).await?.unwrap();
    check(
        "lease",
        !batch.messages.iter().any(|line| line.about == question),
    )
    .await?;
    let said = store.start_lead("home", &desk.project, "base", order.policy, order.reach);
    check("start_lead", said.await? == LeadStarted::NothingWaits).await?;
    let said = store.start_no_lead("home", &desk.project).await?;
    check("start_no_lead", said == LeadStarted::NothingWaits).await?;
    check(
        "next_check",
        store.next_check("home", &desk.project).await?.is_none(),
    )
    .await?;

    // What an artifact type did not hear before the drop is over.
    for one in moments {
        let begun = store.begin_moment("home", one.number, i64::MAX / 2).await?;
        check("begin_moment", !begun).await?;
    }

    // It does not move to the owner either, however long that takes.
    let overdue = "UPDATE requests SET lead_deadline=1 WHERE id=?";
    let late = sqlx::query("SELECT lead_deadline FROM requests WHERE id=?").bind(&question);
    let deadline: i64 = sqlx::Row::try_get(&late.fetch_one(&desk.raw).await?, 0)?;
    sqlx::query(overdue)
        .bind(&question)
        .execute(&desk.raw)
        .await?;
    store.hand_up_overdue("home").await?;
    assert!(store.request("home", &question).await?.unwrap().with_lead);
    let back = "UPDATE requests SET lead_deadline=? WHERE id=?";
    let back = sqlx::query(back).bind(deadline).bind(&question);
    back.execute(&desk.raw).await?;

    // An artifact type still hears of the drop.
    let moments = store.moments("home", i64::MAX).await?;
    let names: Vec<_> = moments.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["task_dropped"]);
    assert!(store.begin_moment("home", moments[0].number, 9).await?);

    let still: BTreeSet<_> = STILL.iter().map(|(name, _)| (*name).to_owned()).collect();
    tried.remove("lease");
    tried.remove("begin_moment");
    let both: Vec<_> = tried.intersection(&still).collect();
    assert!(both.is_empty(), "{both:?}");
    let known: BTreeSet<_> = tried.union(&still).cloned().collect();
    // These are about a table of the first trial, before there were tasks.
    let first = ["advance_design", "approve_implementation", "acknowledge"].map(str::to_owned);
    let writers: BTreeSet<_> = writers().into_keys().collect();
    let writers: BTreeSet<_> = writers.difference(&first.into()).cloned().collect();
    assert_eq!(known, writers);

    // Taken up again, everything is what it was, but nothing goes on without the owner, see taken-up-again.rs.
    for task in [&undecided, &asks, &half] {
        desk.take_up(task).await?;
    }
    let (mut before, mut now) = (before, desk.work().await?);
    // One row of each says so, and every other row is as before.
    for (table, says) in [("news_waits", &of_half), ("requests", &question)] {
        let (before, now) = (before.remove(table).unwrap(), now.remove(table).unwrap());
        assert_eq!(before.len(), now.len());
        let changed: Vec<_> = (before.iter().zip(&now))
            .filter(|(before, now)| before != now)
            .collect();
        assert_eq!(changed.len(), 1, "{table}: {changed:?}");
        assert!(changed[0].1.contains(&format!("\"{says}\"")), "{table}");
        assert!(
            changed[0].1.contains("You dropped the task meanwhile."),
            "{table}"
        );
    }
    assert_eq!(now, before);
    assert_eq!(store.to_continue("home").await?, []);
    done(desk.decide(store, tap(), &result).await?);
    let answered = store
        .interpret(&lead, choice, "The design", order.policy)
        .await?;
    assert_eq!(
        answered,
        Answered::Refused(orchard_core::question::Refused::NotWithLead)
    );
    let mine = Choice {
        version: 2,
        ..choice
    };
    done(store.answer(tap(), &[mine], none).await?);
    Ok(())
}

/// Allowing an account without a limit starts what only its budget held. A dropped task is no part of that:
/// the page does not name it, and a tap from before the drop changes nothing.
#[tokio::test]
async fn allowing_an_account_names_nothing_of_a_dropped_task() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let none = store.set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit);
    done(none.await?);
    let (gone, stays) = (desk.ready("Gone").await?, desk.ready("Stays").await?);
    for task in [&gone, &stays] {
        done(desk.by_itself(task, &[0]).await?);
    }
    let named = async || -> Result<Vec<_>> {
        let all = store.starts_when_allowed("home", "codex").await?;
        Ok(all
            .into_iter()
            .map(|one| (one.phase, one.approval))
            .collect())
    };
    let both = named().await?;
    assert_eq!(both.len(), 2, "{both:?}");
    desk.drop(&gone).await?;
    let left = named().await?;
    let of_stays = desk.phases(&stays).await?.remove(0).0;
    assert!(
        matches!(&*left, [(phase, _)] if *phase == of_stays),
        "{left:?}"
    );
    let allows = |starts| Allows {
        starts,
        goes_on: &[],
        later: true,
    };
    let old = store.allow(tap(), "codex", Budget::NotSet, allows(&both), &|| 1);
    let old = old.await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    let now = store.allow(tap(), "codex", Budget::NotSet, allows(&left), &|| 1);
    done(now.await?);
    Ok(())
}

/// The Host asks what it may open first, and the owner can drop the task before it is written down.
#[tokio::test]
async fn a_right_opens_nothing_for_a_task_that_was_dropped_meanwhile() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let place = UpstreamView {
        host: "github.com".into(),
        repository: "tide/timer".into(),
        branch: "main".into(),
        opens: None,
    };
    done(
        store
            .set_upstream(tap(), &desk.project, Some(&place), None)
            .await?,
    );
    let right = Right {
        who: Who::ByItself,
        draft: true,
        words: false,
        bound: Bound::default(),
    };
    let new = Some((&right, "By itself.", "", "digest"));
    done(
        store
            .set_create_rule(tap(), &desk.project, new, 0, 1)
            .await?,
    );
    let ready = async |title: &str| -> Result<ToCreate> {
        let task = desk.ready(title).await?;
        for position in 0..desk.phases(&task).await?.len() {
            desk.accept(&task, position).await?;
        }
        let mut due = store.to_create("home").await?;
        due.retain(|one| one.task == task);
        Ok(due.remove(0))
    };
    let with = (None, "gh");
    let of = ready("Opened").await?;
    let new = NewSending {
        files: "base".into(),
        ..sending(&of.result)
    };
    desk.drop(&of.task).await?;
    let said = store.send_by_rule("home", &of, &new, with, 4).await?;
    assert_eq!(said, None);
    let at = RestsAt::Task(&of.task);
    let since = LetAct {
        task: of.task.clone(),
        since: 0,
        then: BTreeSet::new(),
    };
    let let_act = store.let_rules_act(tap(), at, &[since]).await?;
    assert_eq!(let_act, Tapped::Refused(Refusal::Dropped));
    desk.take_up(&of.task).await?;
    let said = store.send_by_rule("home", &of, &new, with, 4).await?;
    assert_eq!(said, None, "the owner did not let it");
    desk.lets_rules_act(&of.task).await?;
    let sent = store.send_by_rule("home", &of, &new, with, 4).await?;
    let sent = sent.expect("they let it, so it goes");
    let this = (&*sent.id, sent.tries);
    desk.drop(&of.task).await?;
    assert_eq!(store.may_ask("home", this).await?, Err(Stops::Dropped));
    desk.take_up(&of.task).await?;
    let rests = Err(Stops::CameBack(CameBack::TakenUp));
    assert_eq!(store.may_push("home", this).await?, rests);
    assert_eq!(store.may_ask("home", this).await?, rests);
    // It is still on its way, and the tap would let it go on, so the page says so.
    let goes_on = [(sent.id.clone(), Would::GoOn)];
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(rest.then, goes_on);
    desk.lets_rules_act(&of.task).await?;
    assert_eq!(store.may_ask("home", this).await?, Ok(()));
    desk.drop(&of.task).await?;
    desk.take_up(&of.task).await?;
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(rest.then, [], "it is asked for already, so no tap lets it");
    // They let rules act for something else, and this one is cut short after all. One more try was not on their list.
    desk.lets_rules_act_as_listed(&of.task).await?;
    store.stopped_sending().await?;
    let shown = (&*sent.id, sent.tries);
    let said = store.send_on_by_rule("home", &of.task, shown).await?;
    assert_eq!(said, None, "nobody saw it");
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(rest.then, goes_on);
    desk.drop(&of.task).await?;
    let said = store.send_on_by_rule("home", &of.task, shown).await?;
    assert_eq!(said, None);
    desk.take_up(&of.task).await?;
    let said = store.send_on_by_rule("home", &of.task, shown).await?;
    assert_eq!(said, None, "the owner did not let it");
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(rest.then, goes_on);
    desk.lets_rules_act(&of.task).await?;
    // The sending is free now. Lifting a different project's pause must not list it.
    let elsewhere = new_project(store).await?;
    done(
        store
            .pause(tap(), &elsewhere, 0, orchard_store::Running::MayFinish)
            .await?,
    );
    assert!(
        store
            .after_pause("home", &elsewhere, 1, &[], 0)
            .await?
            .retries
            .is_empty()
    );
    let said = store.send_on_by_rule("home", &of.task, shown).await?;
    assert!(said.is_some(), "they let it, so it goes on");

    let of = ready("Asked").await?;
    let why = ("gh", "A check did not pass.");
    desk.drop(&of.task).await?;
    assert!(!store.wait_for_owner("home", &of, None, why, 5).await?);
    assert_eq!(store.wish("home", &format!("{}-1", of.task)).await?, None);
    desk.take_up(&of.task).await?;
    desk.lets_rules_act(&of.task).await?;
    assert!(store.wait_for_owner("home", &of, None, why, 5).await?);
    Ok(())
}

/// A run waits for room on the disk before anything of it is made, and the owner drops its task. Its time
/// does not begin anew, nothing of it starts, and taking the task up again does not bring this run back.
#[tokio::test]
async fn a_run_that_waited_for_room_does_not_begin_once_its_task_is_dropped() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let task = desk.ready("Alarms").await?;
    let waits = done(desk.start(&task, 0).await?).worker;
    assert_eq!(store.begins_now(&waits).await?, Begins::Now);
    desk.drop(&task).await?;
    let dropped = desk.rows().await?;
    assert_eq!(store.begins_now(&waits).await?, Begins::No);
    assert!(!store.admit(&waits, "token").await?);
    assert_eq!(desk.rows().await?, dropped);
    desk.take_up(&task).await?;
    assert_eq!(store.begins_now(&waits).await?, Begins::No);
    assert!(!store.admit(&waits, "token").await?);
    Ok(())
}

/// The others go to the owner, because the Lead cannot start by itself.
#[tokio::test]
async fn a_question_of_a_dropped_task_stays_with_a_lead_that_cannot_start() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    done(lead.await?);
    let other = desk.ask(&desk.ready("Elsewhere").await?).await?;
    let dropped = desk.ready("Dropped").await?;
    let question = desk.ask(&dropped).await?;
    desk.drop(&dropped).await?;
    let before = store.request("home", &question).await?.unwrap();
    assert!(before.with_lead);
    let why = orchard_core::lead::Skip::NotOffered;
    store
        .lead_does_not_start("home", &desk.project, why)
        .await?;
    assert_eq!(store.request("home", &question).await?, Some(before));
    assert!(!store.request("home", &other).await?.unwrap().with_lead);
    Ok(())
}

/// Not even the Lead, who may otherwise make a plan stricter.
#[tokio::test]
async fn nobody_changes_a_finished_task_of_a_complete_initiative() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    done(lead.await?);
    desk.ask(&desk.ready("Elsewhere").await?).await?;
    let order = order();
    let lead = store.start_lead("home", &desk.project, "base", order.policy, order.reach);
    let LeadStarted::New(lead) = lead.await? else {
        panic!("no Lead")
    };
    let it = desk.initiative().await?;
    let task = desk.with(&it, desk.ready("A").await?).await?;
    desk.accept_all(&task).await?;
    desk.merged(&task, true).await?;
    done(desk.complete(&it).await?);
    let flag = Plan {
        version: 0,
        flag: Some("surprise"),
        waits: &[],
    };
    let closed = Refusal::InitiativeComplete(AIM.name.into());
    let planned = store.plan(&lead.worker, &task, flag).await?;
    assert_eq!(planned, Planned::Refused(closed.clone()));
    let planned = store.set_plan(tap(), &task, flag).await?;
    assert_eq!(planned, Ok(Tapped::Refused(closed.clone())));
    let revised = store.revise(tap(), &task, "Another", 1).await?;
    assert_eq!(revised, Tapped::Refused(closed.clone()));
    assert_eq!(desk.plan(&task).await?.stage, Stage::Done);
    desk.open_again(&it).await?;
    assert_eq!(
        store.plan(&lead.worker, &task, flag).await?,
        Planned::Set(1)
    );
    Ok(())
}
