// Guards rights, tap, data: taking up or bringing back starts no agent, and the news come once
// Runs with: start
// In Orchard: yes
//! The owner puts work aside and takes it up again. That starts nothing, whatever they had allowed before, and
//! the next agent reads once what came meanwhile. Each case runs over real connections to one SQLite file.
//! The Host, the letters and the agents are stand-ins.

mod cuts;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicI64, Ordering},
    time::Duration,
};

use cuts::{Cuts, cut_short};
use desk::*;
use orchard_core::{AccountKind, Budget, phase::Status, wait::Step};
use orchard_store::{
    Aim, Allows, Approve, Batch, ChangesShown, Clock, Completing, Ending, LeadStarted, LinkIds,
    NewWait, Refusal, Running, Saving, Store, TakingUp, Tap, Tapped, Undoes, Waiting, WaitsFor,
    Worker,
};
use outside::Letter;
use sqlx::Result;

const DROPPED: &str = "You dropped the task meanwhile.";
const WENT_ON: &str = "You went on without this phase meanwhile.";
const REOPENED: &str = "You opened earlier work again meanwhile.";
const APPROVED: &str = "You approved another brief meanwhile.";
const ALLOWED: &str = "You allowed its account without a limit meanwhile.";

/// What an agent waits for. The artifact type says of the second one that a task only observes it, so without the wait
/// nobody would get it.
const EVENTS: [&str; 2] = ["signed", "longer"];

/// An agent that ended its run to wait for news of its letter.
struct Waits {
    event: &'static str,
    task: String,
    phase: String,
    run: Worker,
    letter: LinkIds,
}

impl Waits {
    async fn begin(desk: &Desk, task: String, position: usize) -> Result<Self> {
        Self::for_event(desk, task, position, "signed").await
    }

    async fn for_event(
        desk: &Desk,
        task: String,
        position: usize,
        event: &'static str,
    ) -> Result<Self> {
        let run = done(desk.start(&task, position).await?).worker;
        Self::with(desk, task, run, 0, event).await
    }

    /// `after` is the newest save of its phase.
    async fn with(
        desk: &Desk,
        task: String,
        run: Worker,
        after: i64,
        event: &'static str,
    ) -> Result<Self> {
        let store = &desk.store;
        let letter = outside::followed(store, "home", &run.phase, &Letter::default()).await?;
        let on = [WaitsFor {
            artifact: letter.artifact.clone(),
            reading: 1,
            events: vec![event.into()],
        }];
        let saving = Saving {
            after,
            files: "base",
            note: "",
            handled: &[],
        };
        assert_eq!(
            store.wait_for(&run, saving, &on, 7, 1).await?,
            Waiting::Began
        );
        store.confirm_stopped(&run).await?;
        Ok(Self {
            event,
            task,
            phase: run.phase.clone(),
            run,
            letter,
        })
    }

    async fn news_comes(&self, store: &Store) -> Result<()> {
        let now = Letter {
            signed: self.event == "signed",
            pages: i64::from(self.event == "longer"),
            ..Letter::default()
        };
        let news = outside::see(store, "home", &self.letter.artifact, 2, &now).await?;
        assert_eq!(news, 1);
        Ok(())
    }

    /// Nobody goes on by itself, also not a Host that found the phase before.
    async fn rests(&self, store: &Store, why: &str) -> Result<()> {
        host_looks(store).await?;
        assert_eq!(store.to_continue("home").await?, []);
        let went = store.continue_awaited(&self.run, order(), None).await?;
        assert_eq!(went.unwrap_err(), Refusal::Outdated);
        let wait = store.news_waits("home", Some(&self.task)).await?.remove(0);
        assert_eq!(wait.why.as_deref(), Some(why));
        Ok(())
    }

    /// The page has the news before anybody starts.
    async fn is_shown(&self, store: &Store) -> Result<()> {
        let news = store.news_of_task("home", &self.task).await?.remove(0);
        let waiting: Vec<_> = news.waiting.iter().map(|one| &*one.event).collect();
        assert_eq!(waiting, [self.event]);
        Ok(())
    }

    /// The owner starts the phase, and that agent hears the news. The one after it does not.
    async fn is_told_once(&self, desk: &Desk) -> Result<()> {
        self.is_told(desk, false).await
    }

    /// `seen_before` says that another agent of the task had it and did not deal with it.
    async fn is_told(&self, desk: &Desk, seen_before: bool) -> Result<()> {
        let store = &desk.store;
        let phases = desk.phases(&self.task).await?;
        let at = phases.iter().position(|one| one.0 == self.phase).unwrap();
        assert_eq!(phases[at].1, Status::Continue, "it asks the owner");
        self.is_shown(store).await?;
        let next = done(desk.start(&self.task, at).await?).worker;
        let batch = store.lease(&next, order().policy).await?.unwrap();
        assert_eq!(events(&batch), [self.event]);
        assert_eq!(batch.news[0].seen_before, seen_before);
        let saving = Saving {
            after: 1,
            files: "base",
            note: "",
            handled: &batch.ids,
        };
        store.finish(&next, saving, "", &[], None).await?;
        store.confirm_stopped(&next).await?;
        let left = store.news_of_task("home", &self.task).await?.remove(0);
        assert_eq!((left.waiting.len(), left.given.len()), (0, 0));
        Ok(())
    }
}

fn events(batch: &Batch) -> Vec<&str> {
    batch.news.iter().map(|one| &*one.news.event).collect()
}

/// Long after any news came.
const LATER: i64 = 60_000;
const CLOCK: Clock<'static> = &|| LATER;

/// The Host looks at the clock.
async fn host_looks(store: &Store) -> Result<Vec<String>> {
    let kinds = BTreeSet::from(["letter".to_owned()]);
    store.end_waits("home", &kinds, CLOCK).await
}

/// A page that said everything and named these agents.
fn names(goes_on: &[(String, i64)]) -> Allows<'_> {
    Allows {
        starts: &[],
        goes_on,
        later: true,
    }
}

/// On its account agents may start by themselves.
async fn free() -> Result<Desk> {
    let desk = Desk::open().await?;
    let balanced = desk.store.set_balanced(tap(), "codex", true, false);
    done(balanced.await?);
    Ok(desk)
}

/// A task whose phases after the first one only read, with that one accepted.
async fn reads_at_the_end(desk: &Desk, title: &str) -> Result<String> {
    let task = desk.ready(title).await?;
    let reads = sqlx::query("UPDATE phases SET read_only=1 WHERE task=? AND position>1");
    reads.bind(&task).execute(&desk.raw).await?;
    desk.accept(&task, 0).await?;
    Ok(task)
}

/// When the news comes, seen from the time in which the work was put aside.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Comes {
    Before,
    Meanwhile,
    Afterwards,
}

const COMES: [Comes; 3] = [Comes::Before, Comes::Meanwhile, Comes::Afterwards];

#[tokio::test]
async fn a_task_that_is_taken_up_again_starts_no_agent_and_loses_no_news() -> Result<()> {
    for (event, comes) in EVENTS
        .iter()
        .flat_map(|event| COMES.map(|when| (*event, when)))
    {
        println!("{event} {comes:?}");
        let desk = free().await?;
        let store = &desk.store;
        let waits = Waits::for_event(&desk, desk.ready("A").await?, 0, event).await?;
        if comes == Comes::Before {
            waits.news_comes(store).await?;
            host_looks(store).await?;
            assert_eq!(store.to_continue("home").await?.len(), 1, "it would go on");
        }
        desk.drop(&waits.task).await?;
        if comes == Comes::Meanwhile {
            waits.news_comes(store).await?;
            host_looks(store).await?;
        }
        assert_eq!(store.to_continue("home").await?, []);
        desk.take_up(&waits.task).await?;
        if comes == Comes::Afterwards {
            waits.news_comes(store).await?;
        }
        waits.rests(store, DROPPED).await?;
        waits.is_told_once(&desk).await?;
    }
    Ok(())
}

/// What the next agent waits for is the owner's newer word, so it goes on by itself again.
#[tokio::test]
async fn an_agent_that_the_owner_started_since_may_wait_and_go_on() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    let other = Waits::begin(&desk, desk.ready("Other").await?, 0).await?;
    let task = desk.ready("A").await?;
    let first = done(desk.start(&task, 0).await?).worker;
    desk.drop(&task).await?;
    store.confirm_stopped(&first).await?;
    desk.take_up(&task).await?;
    let waits = Waits::begin(&desk, task, 0).await?;
    waits.news_comes(store).await?;
    // Another task that nobody dropped is not touched by any of it.
    other.news_comes(store).await?;
    host_looks(store).await?;
    let ready = store.to_continue("home").await?.into_iter();
    let ready: BTreeSet<_> = ready.map(|one| one.task).collect();
    assert_eq!(ready, BTreeSet::from([other.task, waits.task.clone()]));

    // It goes on. That its news came stays true, whatever happens to the task afterwards.
    store
        .continue_awaited(&waits.run, order(), None)
        .await?
        .unwrap();
    desk.drop(&waits.task).await?;
    desk.take_up(&waits.task).await?;
    let came = sqlx::query_scalar::<_, bool>("SELECT by_news FROM news_waits WHERE phase=?");
    assert_eq!(came.bind(&waits.phase).fetch_all(&desk.raw).await?, [true]);
    Ok(())
}

#[tokio::test]
async fn a_crash_while_a_task_is_taken_up_starts_nothing_and_loses_nothing() -> Result<()> {
    let take_up = async |store: &Store, tap: Tap<'_>, task: &str| {
        let shown = TakingUp {
            publication: 1,
            ..TakingUp::default()
        };
        let up = store.take_up(tap, task, shown).await?;
        assert!(!matches!(up, Tapped::Refused(_)), "{up:?}");
        Ok::<_, sqlx::Error>(())
    };
    let mut cuts = Cuts::default();
    for _ in 0..Cuts::TRIES {
        let pauses = cuts.pauses;
        let mut desk = free().await?;
        let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
        waits.news_comes(&desk.store).await?;
        host_looks(&desk.store).await?;
        desk.drop(&waits.task).await?;
        let once = named("take up");
        let cut = cut_short(pauses, take_up(&desk.store, once, &waits.task));
        let finished = cut.await.transpose()?.is_some();
        desk.restart().await?;
        assert_eq!(
            desk.store.to_continue("home").await?,
            [],
            "after {pauses} pauses"
        );
        if cuts.enough(finished) {
            return Ok(());
        }
        // The page sends the same tap again.
        take_up(&desk.store, once, &waits.task).await?;
        waits.rests(&desk.store, DROPPED).await?;
        waits.is_told_once(&desk).await?;
    }
    panic!("only {} of {} were cut short", cuts.made, Cuts::TRIES)
}

/// The cuts above hit each step only by chance. Here each write of the tap fails in turn, as on a full disk.
#[tokio::test]
async fn a_take_up_that_cannot_write_everything_writes_nothing() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
    waits.news_comes(store).await?;
    host_looks(store).await?;
    desk.drop(&waits.task).await?;
    let shown = TakingUp {
        publication: 1,
        ..TakingUp::default()
    };
    for write in [
        "UPDATE ON drops",
        "UPDATE ON news_waits",
        "INSERT ON resting_rules",
        "INSERT ON commands",
    ] {
        let full =
            format!("CREATE TRIGGER full BEFORE {write} BEGIN SELECT RAISE(ABORT, 'full'); END");
        sqlx::query(&full).execute(&desk.raw).await?;
        let failed = store.take_up(tap(), &waits.task, shown).await;
        assert!(failed.is_err(), "{write}");
        sqlx::query("DROP TRIGGER full").execute(&desk.raw).await?;
        let dropped = "SELECT count(*) FROM drops WHERE taken_up IS NULL";
        let dropped: i64 = sqlx::query_scalar(dropped).fetch_one(&desk.raw).await?;
        assert_eq!(dropped, 1, "{write}");
        assert_eq!(store.to_continue("home").await?, [], "{write}");
    }
    desk.take_up(&waits.task).await?;
    waits.rests(store, DROPPED).await?;
    waits.is_told_once(&desk).await
}

/// Completing an initiative drops what is open in it. Opening it again starts nothing, and neither does taking
/// its task up, which opens it too.
#[tokio::test]
async fn an_initiative_that_is_opened_again_starts_no_agent() -> Result<()> {
    for opened_first in [true, false] {
        let desk = free().await?;
        let store = &desk.store;
        let aim = Aim {
            name: "Install in one step",
            goal: "",
            reached_when: "",
            wanted_by: None,
        };
        let it = done(store.create_initiative(tap(), &desk.project, aim).await?);
        let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
        done(store.move_task(tap(), &waits.task, None, Some(&it)).await?);
        waits.news_comes(store).await?;
        host_looks(store).await?;
        let shown = store.initiative("home", &it).await?.unwrap();
        let warning = shown.warning.unwrap();
        let states = |told: std::collections::BTreeMap<String, orchard_store::Told>| {
            let told = told.into_iter();
            told.map(|(task, told)| (task, told.state)).collect()
        };
        let (open, unchecked) = (states(warning.open), states(warning.unchecked));
        let complete = Completing {
            version: shown.version,
            results: &warning.results,
            open: &open,
            unchecked: &unchecked,
            waited_for_by: &warning.waited_for_by,
        };
        done(store.complete(tap(), &it, complete).await?);
        let version = shown.version + 1;
        assert_eq!(store.to_continue("home").await?, []);
        if opened_first {
            done(store.open_initiative(tap(), &it, version).await?);
            host_looks(store).await?;
            assert_eq!(store.to_continue("home").await?, []);
        }
        let shown = TakingUp {
            publication: 1,
            result: None,
            opens: (!opened_first).then_some((&*it, version)),
        };
        done(store.take_up(tap(), &waits.task, shown).await?);
        waits.rests(store, DROPPED).await?;
        waits.is_told_once(&desk).await?;
    }
    Ok(())
}

/// How a phase returns that the owner went on without.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Returns {
    /// "Review is back. Nothing has started."
    BroughtBack,
    /// They open the work before it again, and accept that anew.
    Reopened,
    /// They approve another design, and start nothing with it.
    ApprovedAgain,
}

#[tokio::test]
async fn a_phase_that_was_left_out_starts_no_agent_and_loses_no_news() -> Result<()> {
    let ways = [
        Returns::BroughtBack,
        Returns::Reopened,
        Returns::ApprovedAgain,
    ];
    for (event, comes) in EVENTS
        .iter()
        .flat_map(|event| COMES.map(|when| (*event, when)))
    {
        for way in ways {
            println!("{event} {comes:?} {way:?}");
            let desk = free().await?;
            let store = &desk.store;
            let task = reads_at_the_end(&desk, "A").await?;
            let waits = Waits::for_event(&desk, task, 1, event).await?;
            let task = &waits.task;
            if comes == Comes::Before {
                waits.news_comes(store).await?;
                host_looks(store).await?;
                assert_eq!(store.to_continue("home").await?.len(), 1, "it would go on");
            }
            let rest = only_line(store, task).await?.rest;
            let rest = rest.expect("the rest only reads");
            done(store.leave_out(tap(), task, &rest).await?);
            host_looks(store).await?;
            if comes == Comes::Meanwhile {
                waits.news_comes(store).await?;
                // Nobody asks the owner to look at what only that agent wanted.
                let asks = store.news_for_owner("home").await?.len();
                assert_eq!(asks, usize::from(event == "signed"));
            }
            let left = only_line(store, task).await?.left_out;
            let left = left.unwrap().id;
            match way {
                Returns::BroughtBack => done(store.bring_back(tap(), task, &left).await?),
                Returns::Reopened => {
                    let undoes = Undoes {
                        publication: 1,
                        saves: &[(waits.phase.clone(), 1)],
                        left_out: Some(&left),
                        ..Undoes::default()
                    };
                    done(store.reopen(tap(), &rest.result, undoes, "Again").await?);
                    desk.accept(task, 0).await?;
                }
                Returns::ApprovedAgain => {
                    done(store.revise(tap(), task, "Another", 1).await?);
                    let shown = Approve {
                        revision: 2,
                        newest: 2,
                        publication: 1,
                        plan: desk.plan(task).await?.version,
                        accepted: 0,
                        closes: &[],
                        stops: &[],
                        outdates: &[],
                        left_out: Some(&left),
                        review: None,
                        starts: None,
                        drafts: None,
                        optional: &[],
                        rollouts: &[],
                        changes: ChangesShown::default(),
                    };
                    done(store.approve(tap(), task, shown).await?);
                }
            }
            if comes == Comes::Afterwards {
                waits.news_comes(store).await?;
            }
            waits.rests(store, WENT_ON).await?;
            match way {
                // The desk starts only what the first approval allows.
                Returns::ApprovedAgain => waits.is_shown(store).await?,
                // The agent that did the earlier work anew had it on the way.
                Returns::Reopened => waits.is_told(&desk, comes != Comes::Afterwards).await?,
                Returns::BroughtBack => waits.is_told_once(&desk).await?,
            }
        }
    }
    Ok(())
}

/// A later phase waits for news while the owner goes back to what comes before it: they open that work again and
/// accept it anew, or approve another design and start nothing with it.
async fn goes_back_with(way: Returns) -> Result<()> {
    let cases = EVENTS.iter().flat_map(|event| {
        COMES
            .iter()
            .flat_map(move |when| [false, true].map(|own| (*event, *when, own)))
    });
    // The letter can belong to the whole task or to the later phase itself, and then nobody else gets its news.
    for (event, comes, own) in cases {
        println!("{event} {comes:?} {way:?}, its own: {own}");
        let desk = free().await?;
        let store = &desk.store;
        let task = desk.ready("A").await?;
        let result = desk.accept(&task, 0).await?;
        let waits = Waits::for_event(&desk, task, 1, event).await?;
        let task = &waits.task;
        if own {
            let link = sqlx::query("UPDATE artifact_links SET phase=? WHERE id=?");
            let link = link.bind(&waits.phase).bind(&waits.letter.link);
            link.execute(&desk.raw).await?;
        }
        if comes == Comes::Before {
            waits.news_comes(store).await?;
            host_looks(store).await?;
            assert_eq!(store.to_continue("home").await?.len(), 1, "it would go on");
        }
        let why = match way {
            Returns::Reopened => {
                let undoes = Undoes {
                    publication: 1,
                    saves: &[(waits.phase.clone(), 1)],
                    ..Undoes::default()
                };
                done(store.reopen(tap(), &result, undoes, "Again").await?);
                if comes == Comes::Meanwhile {
                    waits.news_comes(store).await?;
                }
                desk.accept(task, 0).await?;
                REOPENED
            }
            _ => {
                done(store.revise(tap(), task, "Another", 1).await?);
                if comes == Comes::Meanwhile {
                    waits.news_comes(store).await?;
                }
                let shown = Approve {
                    revision: 2,
                    newest: 2,
                    publication: 1,
                    accepted: 0,
                    plan: desk.plan(task).await?.version,
                    closes: &[],
                    stops: &[],
                    outdates: &[],
                    left_out: None,
                    starts: None,
                    review: None,
                    drafts: None,
                    optional: &[],
                    rollouts: &[],
                    changes: ChangesShown::default(),
                };
                done(store.approve(tap(), task, shown).await?);
                APPROVED
            }
        };
        if comes == Comes::Afterwards {
            waits.news_comes(store).await?;
        }
        waits.rests(store, why).await?;
        match way {
            // The desk starts only what the first approval allows.
            Returns::ApprovedAgain => waits.is_shown(store).await?,
            // The agent that did the earlier work anew had it on the way.
            _ => {
                waits
                    .is_told(&desk, !own && comes != Comes::Afterwards)
                    .await?
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn earlier_work_that_is_opened_again_starts_no_later_agent() -> Result<()> {
    goes_back_with(Returns::Reopened).await
}

#[tokio::test]
async fn another_design_without_a_start_starts_no_agent() -> Result<()> {
    goes_back_with(Returns::ApprovedAgain).await
}

/// How the wait of a later agent ended without its news.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Over {
    Late,
    TakenUp,
    LeftOut,
    /// The news even came while the phase was left out.
    CameMeanwhile,
}

/// The owner opens earlier work again, and its agent waits for something else of the same letter. What the later
/// one missed goes to whoever comes next, and that is no reason to start.
#[tokio::test]
async fn what_an_ended_wait_missed_starts_no_other_agent() -> Result<()> {
    for over in [
        Over::Late,
        Over::TakenUp,
        Over::LeftOut,
        Over::CameMeanwhile,
    ] {
        println!("{over:?}");
        let desk = free().await?;
        let store = &desk.store;
        let task = reads_at_the_end(&desk, "A").await?;
        let later = Waits::for_event(&desk, task.clone(), 1, "longer").await?;
        let first = desk.phases(&task).await?.remove(0).3.unwrap();
        let mut left = None;
        match over {
            Over::Late => {
                let kinds = BTreeSet::from(["letter".to_owned()]);
                let ended = store
                    .end_waits("home", &kinds, &|| 8 * 24 * 60 * 60_000)
                    .await?;
                assert_eq!(ended, std::slice::from_ref(&later.phase));
            }
            Over::TakenUp => {
                desk.drop(&task).await?;
                desk.take_up(&task).await?;
            }
            Over::LeftOut | Over::CameMeanwhile => {
                let rest = only_line(store, &task).await?.rest.unwrap();
                done(store.leave_out(tap(), &task, &rest).await?);
                let shown = only_line(store, &task).await?.left_out;
                left = Some(shown.unwrap().id);
                if over == Over::CameMeanwhile {
                    later.news_comes(store).await?;
                }
            }
        }
        let undoes = Undoes {
            publication: 1,
            saves: &[(later.phase.clone(), 1)],
            left_out: left.as_deref(),
            ..Undoes::default()
        };
        done(store.reopen(tap(), &first, undoes, "Again").await?);
        let next = done(desk.start(&task, 0).await?);
        let on = [WaitsFor {
            artifact: later.letter.artifact.clone(),
            reading: 1,
            events: vec!["signed".into()],
        }];
        let saving = Saving {
            after: next.after,
            files: "base",
            note: "",
            handled: &[],
        };
        let began = store.wait_for(&next.worker, saving, &on, 7, 1).await?;
        assert_eq!(began, Waiting::Began);
        store.confirm_stopped(&next.worker).await?;
        if over != Over::CameMeanwhile {
            later.news_comes(store).await?;
        }
        later.is_shown(store).await?;
        host_looks(store).await?;
        assert_eq!(store.to_continue("home").await?, []);
        let went = store.continue_awaited(&next.worker, order(), None).await?;
        assert_eq!(went.unwrap_err(), Refusal::Outdated);
    }
    Ok(())
}

/// An agent of the task dealt with it, and the owner linked the letter anew since.
#[tokio::test]
async fn news_that_was_dealt_with_does_not_come_again() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    let task = reads_at_the_end(&desk, "A").await?;
    let waits = Waits::begin(&desk, task.clone(), 1).await?;
    waits.news_comes(store).await?;
    let first = desk.phases(&task).await?.remove(0).3.unwrap();
    let undoes = Undoes {
        publication: 1,
        saves: &[(waits.phase.clone(), 1)],
        ..Undoes::default()
    };
    done(store.reopen(tap(), &first, undoes, "Again").await?);
    let next = done(desk.start(&task, 0).await?);
    let batch = store.lease(&next.worker, order().policy).await?.unwrap();
    assert_eq!(events(&batch), ["signed"]);
    let saving = Saving {
        after: next.after,
        files: "base",
        note: "",
        handled: &batch.ids,
    };
    store.finish(&next.worker, saving, "", &[], None).await?;
    store.confirm_stopped(&next.worker).await?;

    let known = store.artifact("home", &waits.letter.artifact).await?;
    let theirs = known.unwrap().artifact.theirs;
    done(store.unlink(tap(), &waits.letter.link, 1, 3).await?);
    outside::link(store, "home", outside::letter(&theirs, &task)).await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let news = store.news_of_task("home", &task).await?.remove(0);
    assert_eq!(news.waiting, []);
    Ok(())
}

/// The Lead would start for a question that nobody read yet. One that a Lead has read stays with that one.
#[tokio::test]
async fn a_question_of_a_task_that_is_taken_up_starts_no_lead() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    done(lead.await?);
    let (policy, reach) = (order().policy, order().reach);
    let start = || store.start_lead("home", &desk.project, "base", policy, reach);

    let new = desk.ready("New").await?;
    let question = desk.ask(&new).await?;
    desk.drop(&new).await?;
    desk.take_up(&new).await?;
    let asked = store.request("home", &question).await?.unwrap();
    assert!(!asked.with_lead);
    assert_eq!(asked.owner_because.as_deref(), Some(DROPPED));
    assert_eq!(start().await?, LeadStarted::NothingWaits);

    let read = desk.ready("Read").await?;
    let question = desk.ask(&read).await?;
    let LeadStarted::New(lead) = start().await? else {
        panic!("no Lead")
    };
    let batch = store.lease(&lead.worker, policy).await?.unwrap();
    assert!(batch.messages.iter().any(|line| line.about == question));
    desk.drop(&read).await?;
    desk.take_up(&read).await?;
    assert!(store.request("home", &question).await?.unwrap().with_lead);
    Ok(())
}

/// What keeps an agent back whose news came, so that the page cannot say that it goes on.
#[derive(Clone, Copy, Debug)]
enum Back {
    EarlierWork,
    AnotherTask,
    ALimit,
    APause,
}

/// A run of this task ends at the limit of its account.
async fn hits_a_limit(desk: &Desk, task: &str) -> Result<()> {
    let run = done(desk.start(task, 0).await?).worker;
    let soon = sqlx::query_scalar("SELECT unixepoch()+1800");
    let soon: i64 = soon.fetch_one(&desk.raw).await?;
    let end = (desk.store).end_run(&run, Ending::Failed, "Usage limit reached.", Some(soon));
    assert!(end.await?);
    desk.store.confirm_stopped(&run).await?;
    Ok(())
}

async fn the_limit_is_over(desk: &Desk) -> Result<()> {
    let over = "UPDATE runs SET limited_until=limited_until-7200 WHERE limited_until>0";
    sqlx::query(over).execute(&desk.raw).await?;
    Ok(())
}

/// The news of an agent came on an account without a budget. While something else holds it back too, the owner
/// allows that account without a limit, and the page names nobody. Its wait is over also if no look of the Host has
/// noticed that yet.
async fn is_named_or_asks(back: Back) -> Result<()> {
    for looked in [true, false] {
        // Before that look the news goes to the earlier phase first, so this agent still waits.
        if !looked && matches!(back, Back::EarlierWork) {
            continue;
        }
        println!("{back:?}, looked: {looked}");
        asks_later(back, looked).await?;
    }
    Ok(())
}

async fn asks_later(back: Back, looked: bool) -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    done(
        store
            .set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit)
            .await?,
    );
    let task = desk.ready("A").await?;
    let result = desk.accept(&task, 0).await?;
    let other = desk.ready("Other").await?;
    let waits = Waits::begin(&desk, task, 1).await?;
    waits.news_comes(store).await?;
    if looked {
        host_looks(store).await?;
    }
    let named = async || (store.continues_when_allowed("home", "codex", CLOCK)).await;
    assert_eq!(named().await?.unwrap().len(), 1, "only the budget holds it");
    match back {
        Back::EarlierWork => {
            let undoes = Undoes {
                publication: 1,
                saves: &[(waits.phase.clone(), 1)],
                ..Undoes::default()
            };
            done(store.reopen(tap(), &result, undoes, "Again").await?);
        }
        Back::AnotherTask => {
            let wait = NewWait {
                step: Step::Phase(2),
                ..on(&other)
            };
            done(desk.set(&waits.task, None, &[wait]).await?.unwrap());
        }
        Back::ALimit => {
            hits_a_limit(&desk, &other).await?;
        }
        Back::APause => {
            let pause = store.pause(tap(), &desk.project, 0, Running::MayFinish);
            done(pause.await?);
        }
    }
    assert_eq!(named().await?.unwrap(), [], "the page names nobody");
    done(
        store
            .allow(tap(), "codex", Budget::NotSet, names(&[]), CLOCK)
            .await?,
    );
    assert_eq!(store.to_continue("home").await?, []);
    match back {
        Back::EarlierWork => {
            desk.accept(&waits.task, 0).await?;
        }
        Back::AnotherTask => {
            desk.accept_all(&other).await?;
            desk.merged(&other, true).await?;
        }
        Back::ALimit => {
            the_limit_is_over(&desk).await?;
        }
        Back::APause => {
            let then = store.continues_when_it_goes_on("home", &desk.project);
            assert_eq!(then.await?, [], "that tap names nobody either");
            done(store.go_on(tap(), &desk.project, 1, &[]).await?);
        }
    }
    // Opening the earlier work again ended this wait already, so the later tap finds none.
    let why = match back {
        Back::EarlierWork => REOPENED,
        _ => ALLOWED,
    };
    waits.rests(store, why).await?;
    // The agent that did the earlier work again got the news too.
    waits
        .is_told(&desk, matches!(back, Back::EarlierWork))
        .await
}

#[tokio::test]
async fn allowing_an_account_starts_no_agent_later_whose_earlier_work_is_open() -> Result<()> {
    is_named_or_asks(Back::EarlierWork).await
}

#[tokio::test]
async fn allowing_an_account_starts_no_agent_later_that_another_task_holds() -> Result<()> {
    is_named_or_asks(Back::AnotherTask).await
}

#[tokio::test]
async fn allowing_an_account_starts_no_agent_once_its_limit_is_over() -> Result<()> {
    is_named_or_asks(Back::ALimit).await
}

#[tokio::test]
async fn allowing_an_account_in_a_pause_starts_no_agent_at_its_end() -> Result<()> {
    is_named_or_asks(Back::APause).await
}

/// The tap counts for the agents that stood beside it, and for nobody else.
#[tokio::test]
async fn allowing_an_account_lets_only_the_named_agents_go_on() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    done(
        store
            .set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit)
            .await?,
    );
    let one = Waits::begin(&desk, desk.ready("One").await?, 0).await?;
    let two = Waits::begin(&desk, desk.ready("Two").await?, 0).await?;
    let later = Waits::begin(&desk, desk.ready("Later").await?, 0).await?;
    let claude = AccountKind::Claude;
    store
        .save_account("home", "claude", "Claude", claude)
        .await?;
    let elsewhere = Waits::begin(&desk, desk.ready("Elsewhere").await?, 0).await?;
    elsewhere.news_comes(store).await?;
    sqlx::query("UPDATE runs SET account='claude' WHERE phase=?")
        .bind(&elsewhere.phase)
        .execute(&desk.raw)
        .await?;
    one.news_comes(store).await?;
    two.news_comes(store).await?;
    host_looks(store).await?;
    let there = async || store.news_waits("home", Some(&elsewhere.task)).await;
    let before = there().await?;
    let agent = |waits: &Waits| (waits.phase.clone(), waits.run.generation);
    let old = [agent(&one)];
    let both = [agent(&one), agent(&two)];
    let made_up = [&both[..], &[agent(&later)]].concat();
    let allow = async |request, goes_on: &[(String, i64)]| {
        (store.allow(
            named(request),
            "codex",
            Budget::NotSet,
            names(goes_on),
            CLOCK,
        ))
        .await
    };
    for (request, shown) in [("nobody", &[][..]), ("old", &old), ("made up", &made_up)] {
        let tapped = allow(request, shown).await?;
        assert_eq!(tapped, Tapped::Refused(Refusal::Outdated), "{request}");
    }
    let still = store.continues_when_allowed("home", "codex", CLOCK);
    let still = still.await?;
    assert_eq!(still.unwrap().len(), 2, "a refused tap takes nothing away");
    done(allow("both", &both).await?);
    // Its answer was lost, so the page sends it again.
    assert!(!matches!(allow("both", &both).await?, Tapped::Refused(_)));
    let other = allow("both", &old).await?;
    assert_eq!(other, Tapped::Refused(Refusal::Conflict));
    assert_eq!(there().await?, before, "the tap is about one account");
    let goes_on = async || -> Result<BTreeSet<_>> {
        let all = store.to_continue("home").await?.into_iter();
        let here = all.filter(|one| one.account == "codex");
        Ok(here.map(|one| (one.phase, one.generation)).collect())
    };
    assert_eq!(goes_on().await?, BTreeSet::from(both));
    // The news of this one comes after the tap. The page says of an account whether that starts an agent.
    later.news_comes(store).await?;
    host_looks(store).await?;
    assert_eq!(goes_on().await?.len(), 3);
    let on_a_claude_plan = store.continues_when_allowed("home", "claude", CLOCK);
    assert_eq!(
        on_a_claude_plan.await?,
        None,
        "no news starts an agent there"
    );
    Ok(())
}

/// The page names an agent, and not a phase. Since it was read, the owner approved another brief and started a new
/// agent, whose news came as well.
#[tokio::test]
async fn allowing_an_account_lets_no_newer_agent_of_a_named_phase_go_on() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    done(
        store
            .set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit)
            .await?,
    );
    let first = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
    first.news_comes(store).await?;
    host_looks(store).await?;
    let read = store.continues_when_allowed("home", "codex", CLOCK).await?;
    let read = read.unwrap().into_iter();
    let read: Vec<_> = read.map(|one| (one.phase, one.generation)).collect();

    done(store.revise(tap(), &first.task, "Another", 1).await?);
    let another = Approve {
        revision: 2,
        newest: 2,
        publication: 1,
        accepted: 0,
        plan: desk.plan(&first.task).await?.version,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        starts: None,
        review: None,
        drafts: None,
        optional: &[],
        rollouts: &[],
        changes: ChangesShown::default(),
    };
    done(store.approve(tap(), &first.task, another).await?);
    let run = done(desk.start_with(&first.task, 0, 2).await?).worker;
    let newer = Waits::with(&desk, first.task.clone(), run, 1, "signed").await?;
    assert_eq!(newer.phase, first.phase);
    newer.news_comes(store).await?;
    host_looks(store).await?;

    let tapped = (store.allow(tap(), "codex", Budget::NotSet, names(&read), CLOCK)).await?;
    assert_eq!(tapped, Tapped::Refused(Refusal::Outdated));
    assert_eq!(
        store.to_continue("home").await?.len(),
        1,
        "it still waits for that tap"
    );
    Ok(())
}

/// Its news is there. Until that has been quiet for a while the agent still waits, and the page says of all such agents
/// that they go on. After that it is named, whether a look of the Host has noticed the end or not.
#[tokio::test]
async fn allowing_an_account_names_an_agent_as_soon_as_its_wait_is_over() -> Result<()> {
    for now in [20_000, 40_000] {
        println!("{now}");
        let desk = free().await?;
        let store = &desk.store;
        done(
            store
                .set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit)
                .await?,
        );
        let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
        waits.news_comes(store).await?;
        let read = store
            .continues_when_allowed("home", "codex", &|| now)
            .await?;
        let read = read.unwrap().into_iter();
        let read: Vec<_> = read.map(|one| (one.phase, one.generation)).collect();
        let is_over = now > 30_002;
        assert_eq!(read.len(), usize::from(is_over));
        assert_eq!(
            store.to_continue("home").await?,
            [],
            "a question ends nothing"
        );
        let allow = async |goes_on| {
            let said = names(goes_on);
            (store.allow(tap(), "codex", Budget::NotSet, said, &|| now)).await
        };
        if is_over {
            assert_eq!(allow(&[]).await?, Tapped::Refused(Refusal::Outdated));
        }
        done(allow(&read).await?);
        host_looks(store).await?;
        assert_eq!(store.to_continue("home").await?.len(), 1);
    }
    Ok(())
}

/// The page read the account and what goes on there one after the other, so the sentence can be missing beside the tap.
#[tokio::test]
async fn a_page_that_did_not_say_what_goes_on_later_allows_nothing() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    done(
        store
            .set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit)
            .await?,
    );
    let claude = AccountKind::Claude;
    store
        .save_account("home", "claude", "Claude", claude)
        .await?;
    let silent = Allows {
        later: false,
        ..names(&[])
    };
    let tapped = store
        .allow(tap(), "codex", Budget::NotSet, silent, CLOCK)
        .await?;
    assert_eq!(tapped, Tapped::Refused(Refusal::Outdated));
    // No news starts an agent there, so there is nothing to say.
    done(
        store
            .allow(tap(), "claude", Budget::NotSet, silent, CLOCK)
            .await?,
    );
    Ok(())
}

/// Another account may let agents go on already. Its waits end at the next look of the Host, as always.
#[tokio::test]
async fn allowing_an_account_ends_no_wait_of_another_one() -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    done(
        store
            .set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit)
            .await?,
    );
    let other = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
    store
        .save_account("home", "other", "Other", AccountKind::Codex)
        .await?;
    sqlx::query("UPDATE runs SET account='other' WHERE phase=?")
        .bind(&other.phase)
        .execute(&desk.raw)
        .await?;
    other.news_comes(store).await?;
    let there = async || store.news_waits("home", Some(&other.task)).await;
    let before = there().await?;
    done(
        store
            .allow(tap(), "codex", Budget::NotSet, names(&[]), CLOCK)
            .await?,
    );
    assert_eq!(there().await?, before);
    assert_eq!(host_looks(store).await?, [other.phase]);
    Ok(())
}

/// The Host's look or the tap waited for another writer, and news came meanwhile. It is not from the future, so the
/// agent still waits, and the pause that holds it takes nothing from it.
#[tokio::test]
async fn a_wait_meets_the_clock_only_once_nobody_else_can_write() -> Result<()> {
    for by_tap in [false, true] {
        println!("by a tap: {by_tap}");
        let desk = free().await?;
        let store = &desk.store;
        done(
            store
                .set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit)
                .await?,
        );
        let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
        done((store.pause(tap(), &desk.project, 0, Running::MayFinish)).await?);
        let news = Letter {
            signed: true,
            ..Letter::default()
        };
        outside::see(store, "home", &waits.letter.artifact, 5_000, &news).await?;
        let clock = AtomicI64::new(4_000);
        let now = || clock.load(Ordering::SeqCst);
        let kinds = BTreeSet::from(["letter".to_owned()]);
        let looks = async {
            if by_tap {
                let tapped = store.allow(tap(), "codex", Budget::NotSet, names(&[]), &now);
                done(tapped.await?);
            } else {
                assert!(store.end_waits("home", &kinds, &now).await?.is_empty());
            }
            Ok::<_, sqlx::Error>(())
        };
        let writer = desk.raw.begin_with("BEGIN IMMEDIATE").await?;
        let (looked, freed) = tokio::join!(looks, async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            clock.store(6_000, Ordering::SeqCst);
            writer.rollback().await
        });
        freed?;
        looked?;
        let wait = store.news_waits("home", Some(&waits.task)).await?.remove(0);
        assert_eq!((wait.ended, wait.why), (None, None));
    }
    Ok(())
}

#[tokio::test]
async fn a_cancelled_wait_cannot_wake_the_next_one_from_a_second_batch() -> Result<()> {
    cancelled_with_backlog("longer").await
}

#[tokio::test]
async fn an_independent_wake_survives_the_cancelled_wait() -> Result<()> {
    cancelled_with_backlog("signed").await
}

async fn cancelled_with_backlog(event: &'static str) -> Result<()> {
    let desk = free().await?;
    let store = &desk.store;
    let task = desk.ready("Letters").await?;
    let a = Waits::for_event(&desk, task.clone(), 0, event).await?;
    for _ in 0..50 {
        outside::draft(store, "home", &a.phase).await?;
    }
    a.news_comes(store).await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let next = done(desk.start(&task, 0).await?);
    let batch = store.lease(&next.worker, order().policy).await?.unwrap();
    assert_eq!(events(&batch), ["drafted"; 50]);
    let b = outside::followed(store, "home", &a.phase, &Letter::default()).await?;
    let on = [WaitsFor {
        artifact: b.artifact.clone(),
        reading: 1,
        events: vec!["signed".into()],
    }];
    let saving = Saving {
        after: next.after,
        files: "base",
        note: "",
        handled: &batch.ids,
    };
    assert_eq!(
        store.wait_for(&next.worker, saving, &on, 7, 3).await?,
        Waiting::Began
    );
    assert!(store.confirm_stopped(&next.worker).await?);
    host_looks(store).await?;
    if event == "signed" {
        assert_eq!(store.to_continue("home").await?.len(), 1);
        return Ok(());
    }
    assert_eq!(store.to_continue("home").await?, []);
    let signed = Letter {
        signed: true,
        ..Letter::default()
    };
    assert_eq!(
        outside::see(store, "home", &b.artifact, 4, &signed).await?,
        1
    );
    assert_eq!(host_looks(store).await?, [a.phase]);
    let resumed = store
        .continue_awaited(&next.worker, order(), None)
        .await?
        .unwrap();
    let both = store.lease(&resumed.worker, order().policy).await?.unwrap();
    assert_eq!(events(&both), ["longer", "signed"]);
    let saving = Saving {
        after: resumed.after,
        files: "base",
        note: "",
        handled: &both.ids,
    };
    store.finish(&resumed.worker, saving, "", &[], None).await?;
    store.confirm_stopped(&resumed.worker).await?;
    let left = store.news_of_task("home", &task).await?;
    assert!(
        left.iter()
            .all(|one| one.waiting.is_empty() && one.given.is_empty())
    );
    Ok(())
}

#[tokio::test]
async fn an_older_wait_hears_new_events_even_without_a_new_reading() -> Result<()> {
    let mut desk = free().await?;
    let a = Waits::for_event(&desk, desk.ready("Letters").await?, 0, "longer").await?;
    sqlx::raw_sql("ALTER TABLE news_waits DROP COLUMN through; PRAGMA user_version=84;")
        .execute(&desk.raw)
        .await?;
    desk.restart().await?;
    a.news_comes(&desk.store).await?;
    // A request outcome can arrive on the same reading.
    sqlx::query("UPDATE artifact_news SET reading=1 WHERE event='longer'")
        .execute(&desk.raw)
        .await?;
    assert_eq!(host_looks(&desk.store).await?, [a.phase]);
    Ok(())
}

#[tokio::test]
async fn a_waiting_task_asks_again_when_the_sign_in_changed() -> Result<()> {
    use orchard_store::SignIn;
    let desk = free().await?;
    let store = &desk.store;
    store
        .observed_person("home", "codex", SignIn::In(None))
        .await?;
    let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
    store.observed_person("home", "codex", SignIn::Out).await?;
    store
        .observed_person("home", "codex", SignIn::In(None))
        .await?;
    waits.news_comes(store).await?;
    host_looks(store).await?;
    let ready = store.to_continue("home").await?;
    let next = store.continue_awaited(&waits.run, order(), None).await?;
    assert!(next.is_err(), "listed {}, got {next:?}", ready.len());
    assert!(ready.is_empty());
    let view = store.news_waits("home", Some(&waits.task)).await?.remove(0);
    assert_eq!(
        view.check_account,
        Some(orchard_store::CheckSignIn::SignedOut("Codex".into()))
    );
    waits.is_told_once(&desk).await
}

#[tokio::test]
async fn the_same_person_can_continue_after_a_restart() -> Result<()> {
    use orchard_store::SignIn;
    let mut desk = free().await?;
    let task = desk.ready("A").await?;
    let first = SignIn::In(Some("one".into()));
    desk.store
        .observed_person("home", "codex", first.clone())
        .await?;
    let worker = done(desk.start(&task, 0).await?).worker;
    desk.store.runs_for(&worker, "one").await?;
    let waits = Waits::with(&desk, task, worker, 0, "signed").await?;
    waits.news_comes(&desk.store).await?;
    host_looks(&desk.store).await?;
    assert_eq!(desk.store.to_continue("home").await?.len(), 1);
    desk.store
        .observed_person("home", "codex", SignIn::Out)
        .await?;
    desk.restart().await?;
    let store = &desk.store;
    for sign_in in [
        SignIn::Out,
        SignIn::In(None),
        SignIn::In(Some("two".into())),
    ] {
        store.observed_person("home", "codex", sign_in).await?;
        assert!(store.to_continue("home").await?.is_empty());
        assert_eq!(
            store
                .continue_awaited(&waits.run, order(), Some("one"))
                .await?
                .unwrap_err(),
            Refusal::Outdated
        );
    }
    store.observed_person("home", "codex", first).await?;
    assert_eq!(store.to_continue("home").await?.len(), 1);
    let next = store
        .continue_awaited(&waits.run, order(), Some("one"))
        .await?
        .unwrap();
    store.runs_for(&next.worker, "one").await?;
    assert_eq!(store.sign_in_change(&next.worker).await?, None);
    assert_eq!(
        events(&store.lease(&next.worker, order().policy).await?.unwrap()),
        ["signed"]
    );
    Ok(())
}

#[tokio::test]
async fn a_wait_keeps_its_sign_in_until_the_next_run_begins() -> Result<()> {
    use orchard_store::SignIn;
    let desk = free().await?;
    let store = &desk.store;
    let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
    waits.news_comes(store).await?;
    host_looks(store).await?;
    store
        .observed_person("home", "codex", SignIn::Uncertain)
        .await?;
    store
        .observed_person("home", "codex", SignIn::In(None))
        .await?;
    let next = store
        .continue_awaited(&waits.run, order(), None)
        .await?
        .unwrap();
    store
        .save_account("home", "another", "Another", AccountKind::Codex)
        .await?;
    store
        .observed_person("home", "another", SignIn::Out)
        .await?;
    assert_eq!(store.sign_in_change(&next.worker).await?, None);
    for sign_in in [SignIn::Out, SignIn::Out, SignIn::In(None)] {
        store.observed_person("home", "codex", sign_in).await?;
        assert_eq!(
            store.sign_in_change(&next.worker).await?,
            Some(orchard_store::CheckSignIn::SignedOut("Codex".into()))
        );
    }
    let count: i64 = sqlx::query_scalar("SELECT sign_outs FROM accounts WHERE id='codex'")
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(count, 1);
    Ok(())
}

#[tokio::test]
async fn an_earlier_wait_asks_once_and_keeps_the_news() -> Result<()> {
    let mut desk = free().await?;
    let waits = Waits::begin(&desk, desk.ready("A").await?, 0).await?;
    sqlx::raw_sql(
        "ALTER TABLE runs DROP COLUMN sign_outs;
        ALTER TABLE accounts DROP COLUMN sign_outs; ALTER TABLE accounts DROP COLUMN signed_out;
        ALTER TABLE accounts DROP COLUMN observed_person; PRAGMA user_version=105;",
    )
    .execute(&desk.raw)
    .await?;
    desk.restart().await?;
    waits.news_comes(&desk.store).await?;
    host_looks(&desk.store).await?;
    assert!(desk.store.to_continue("home").await?.is_empty());
    let wait = desk
        .store
        .news_waits("home", Some(&waits.task))
        .await?
        .remove(0);
    assert_eq!(
        wait.check_account,
        Some(orchard_store::CheckSignIn::Earlier)
    );
    waits.is_told_once(&desk).await?;
    Ok(())
}

#[tokio::test]
async fn a_wait_keeps_the_last_name_when_the_tool_says_nothing_more() -> Result<()> {
    use orchard_store::{CheckSignIn, SignIn};
    for separate in [false, true] {
        let mut desk = free().await?;
        let task = desk.ready("A").await?;
        let worker = done(desk.start(&task, 0).await?).worker;
        if separate {
            desk.store.runs_known_as(&worker, "kim", true).await?;
        } else {
            desk.store.runs_for(&worker, "kim").await?;
        }
        let waits = Waits::with(&desk, task, worker, 0, "signed").await?;
        waits.news_comes(&desk.store).await?;
        host_looks(&desk.store).await?;
        let person = (!separate).then_some("kim");
        for name in [Some("lee"), None, Some("kim")] {
            let primary = if separate {
                None
            } else {
                name.map(str::to_owned)
            };
            desk.store
                .observed_person("home", "codex", SignIn::In(primary))
                .await?;
            if separate {
                desk.store.observed_name("home", "codex", name).await?;
            }
            if name == Some("kim") {
                assert_eq!(desk.store.to_continue("home").await?.len(), 1);
                let next = desk
                    .store
                    .continue_awaited(&waits.run, order(), person)
                    .await?
                    .unwrap();
                assert_eq!(
                    events(
                        &desk
                            .store
                            .lease(&next.worker, order().policy)
                            .await?
                            .unwrap()
                    ),
                    ["signed"]
                );
            } else {
                assert!(desk.store.to_continue("home").await?.is_empty());
                assert_eq!(
                    desk.store
                        .continue_awaited(&waits.run, order(), person)
                        .await?
                        .unwrap_err(),
                    Refusal::Outdated
                );
                let view = desk
                    .store
                    .news_waits("home", Some(&waits.task))
                    .await?
                    .remove(0);
                assert_eq!(
                    view.check_account,
                    Some(CheckSignIn::Another("Codex".into()))
                );
                desk.restart().await?;
            }
        }
    }
    Ok(())
}
