// Guards rights, tap, data: what the owner keeps for a person is never done without one, and only they give it back
// Runs with: rights, start
// In Orchard: yes
//! The owner keeps an action for a person, in the whole space, a project or an initiative. Whatever they
//! allowed before then rests, and only they give it back. Each case runs over real connections to one
//! SQLite file. The Host, its Leads and workers are stand-ins. What each of the other actions does about it
//! is tried where that action is: rules in act-only-once.rs, pull requests in a-right-to-open.rs, results in
//! lead-accepts.rs, flags in open-step-by-step.rs and news in follow-an-artifact.rs.

#[allow(dead_code)] // Each journey uses its own part of it.
mod cuts;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
mod writers;

use std::collections::{BTreeMap, BTreeSet};

use cuts::{Cuts, cut_short};
use desk::*;
use orchard_core::{
    Budget,
    handoff::Blocked,
    lead::Skip,
    needs_person::{Action, Level},
    phase::Status,
};
use orchard_store::{
    Aim, Asks, Begins, Choice, Ending, GoesOn, LeadShown, LeadStarted, NeedsAt, NeedsPerson, Order,
    PauseShown, Reason, Receiver, Refusal, Running, Store, TalkShown, Tapped, ThenShown, ToStart,
    Undoes, Word, Worker, end_what_was_allowed,
};
use sqlx::Result;
use writers::writers;

const HELD: Refusal = Refusal::Handoff(Blocked::NeedsPerson);
const OLD: Tapped<()> = Tapped::Refused(Refusal::Outdated);
const AIM: Aim<'static> = Aim {
    name: "Install in one step",
    goal: "A new person has Orchard running after one command.",
    reached_when: "Somebody who never saw it did that.",
    wanted_by: None,
};

impl Desk {
    fn here(&self) -> NeedsAt<'_> {
        NeedsAt::Project(&self.project)
    }

    async fn keeps(&self, at: NeedsAt<'_>, action: Action) -> Result<i64> {
        let kept = self.store.always_needs_person(tap(), at, action);
        Ok(done(kept.await?))
    }

    /// What the page shows before the tap that ends this one.
    async fn then(&self, number: i64) -> Result<Vec<ThenShown>> {
        let then = self.store.goes_on_then("home", number).await?;
        Ok(then.expect("it counts").shown())
    }

    /// The owner ends it from a page of now, and lets these go on.
    async fn ends(&self, at: NeedsAt<'_>, number: i64, lets: &[ThenShown]) -> Result<()> {
        let shown = self.then(number).await?;
        let ended = (self.store).needs_no_person(tap(), at, number, (&shown, lets));
        done(ended.await?);
        Ok(())
    }

    async fn initiative(&self) -> Result<String> {
        let made = self.store.create_initiative(tap(), &self.project, AIM);
        Ok(done(made.await?))
    }

    async fn moves(&self, task: &str, was: Option<&str>, to: Option<&str>) -> Result<()> {
        done(self.store.move_task(tap(), task, was, to).await?);
        Ok(())
    }

    /// What keeps an action at this task for a person, by its page.
    async fn kept(&self, task: &str, action: Action) -> Result<Option<(Level, i64)>> {
        let all = self.store.kept_at_task("home", task).await?;
        let one = all.into_iter().find(|one| one.action == action);
        Ok(one.map(|one| (one.level, one.number)))
    }

    /// What starts without a tap now. One that rests is not in it.
    async fn free(&self) -> Result<Vec<String>> {
        let all = self.store.to_start("home").await?.into_iter();
        Ok(all
            .filter(|one| one.needs.is_none())
            .map(|one| one.task)
            .collect())
    }

    async fn rests(&self, task: &str) -> Result<Option<NeedsPerson>> {
        let mut all = self.store.to_start("home").await?.into_iter();
        Ok(all.find(|one| one.task == task).and_then(|one| one.needs))
    }

    /// The Host starts it although nothing said that it may, as one does that asked a moment ago.
    async fn starts(&self, task: &str, position: usize) -> Result<Option<Refusal>> {
        let phase = self.phases(task).await?.remove(position).0;
        let start =
            (self.store).start_approved("home", &phase, "base", order(), Some(named("").owner));
        Ok(start.await?.err())
    }

    async fn approved(&self, title: &str) -> Result<String> {
        let task = self.ready(title).await?;
        done(self.by_itself(&task, &[0]).await?);
        Ok(task)
    }
}

#[tokio::test]
async fn any_level_keeps_it_and_no_other_one_gives_it_back() -> Result<()> {
    let mut desk = Desk::open().await?;
    let initiative = desk.initiative().await?;
    let inside = desk.approved("Inside").await?;
    desk.moves(&inside, None, Some(&initiative)).await?;
    let beside = desk.approved("In no initiative").await?;
    let own = std::mem::replace(&mut desk.project, new_project(&desk.store).await?);
    let elsewhere = desk.approved("Elsewhere").await?;
    desk.project = own;
    let all = [&inside, &beside, &elsewhere];
    let [space, project, small] = [
        NeedsAt::Space,
        NeedsAt::Project(&desk.project),
        NeedsAt::Initiative(&initiative),
    ];
    for (at, level, holds) in [
        (space, Level::Space, [true, true, true]),
        (project, Level::Project, [true, true, false]),
        (small, Level::Initiative, [true, false, false]),
    ] {
        let number = desk.keeps(at, Action::Start).await?;
        for (task, is_held) in all.into_iter().zip(holds) {
            let says = is_held.then_some((level, number));
            assert_eq!(desk.kept(task, Action::Start).await?, says);
            let rests = desk.rests(task).await?;
            assert_eq!(rests.map(|one| (one.level, one.number)), says);
            assert_eq!(desk.kept(task, Action::Merge).await?, None, "only this");
            if is_held {
                assert_eq!(desk.starts(task, 0).await?, Some(HELD), "{level:?}");
            }
        }
        // Each of them would go on, and goes on resting with the owner's next one.
        let then = desk.then(number).await?;
        assert_eq!(then.len(), holds.into_iter().filter(|held| *held).count());
        desk.ends(at, number, &then).await?;
        assert_eq!(desk.free().await?.len(), 3);
    }

    // With all three the widest one is named, and each of them is enough.
    let mut numbers = BTreeMap::new();
    for at in [small, project, space] {
        numbers.insert(format!("{at:?}"), desk.keeps(at, Action::Start).await?);
    }
    let left = [
        (space, Some(Level::Project)),
        (project, Some(Level::Initiative)),
        (small, None),
    ];
    assert_eq!(
        desk.kept(&inside, Action::Start).await?.unwrap().0,
        Level::Space
    );
    for (at, next) in left {
        let number = numbers[&format!("{at:?}")];
        let then = desk.then(number).await?;
        desk.ends(at, number, &then).await?;
        let now = desk.kept(&inside, Action::Start).await?;
        assert_eq!(now.map(|one| one.0), next);
        assert_eq!(desk.starts(&inside, 0).await?, next.map(|_| HELD));
    }
    Ok(())
}

/// What the settings show: what was said here, and what a wider place says already.
#[tokio::test]
async fn each_place_shows_its_own_and_what_holds_above_it() -> Result<()> {
    let desk = Desk::open().await?;
    let initiative = desk.initiative().await?;
    let small = NeedsAt::Initiative(&initiative);
    let merge = async |at| -> Result<(bool, Option<Level>)> {
        let all = desk.store.needs_person("home", at).await?.unwrap();
        let actions: Vec<_> = all.iter().map(|one| one.action).collect();
        assert_eq!(actions, Action::ALL);
        let one = all.into_iter().find(|one| one.action == Action::Merge);
        let one = one.unwrap();
        Ok((one.here.is_some(), one.above.map(|above| above.level)))
    };
    assert_eq!(merge(small).await?, (false, None));
    desk.keeps(desk.here(), Action::Merge).await?;
    assert_eq!(merge(NeedsAt::Space).await?, (false, None));
    assert_eq!(merge(desk.here()).await?, (true, None));
    assert_eq!(merge(small).await?, (false, Some(Level::Project)));
    desk.keeps(small, Action::Merge).await?;
    desk.keeps(NeedsAt::Space, Action::Merge).await?;
    assert_eq!(merge(small).await?, (true, Some(Level::Space)));
    assert_eq!(merge(desk.here()).await?, (true, Some(Level::Space)));

    for nowhere in [NeedsAt::Project("j99"), NeedsAt::Initiative("i99")] {
        assert_eq!(desk.store.needs_person("home", nowhere).await?, None);
        let kept = (desk.store).always_needs_person(tap(), nowhere, Action::Merge);
        assert_eq!(kept.await?, Tapped::Refused(Refusal::Missing));
        let ended = (desk.store).needs_no_person(tap(), nowhere, 1, (&[], &[]));
        assert_eq!(ended.await?, Tapped::Refused(Refusal::Missing));
    }
    Ok(())
}

/// The Host asks what may start, prepares it, and starts it a moment later. The owner can tap in between.
#[tokio::test]
async fn a_start_that_was_approved_before_rests_over_a_restart() -> Result<()> {
    let mut desk = Desk::open().await?;
    let task = desk.approved("Approved").await?;
    assert_eq!(desk.free().await?, [&*task]);
    let number = desk.keeps(desk.here(), Action::Start).await?;
    let before = desk.plan(&task).await?.starts;
    for _ in 0..2 {
        assert_eq!(desk.starts(&task, 0).await?, Some(HELD));
        assert_eq!(desk.free().await?, [""; 0]);
        let says = desk.rests(&task).await?.unwrap().says();
        let should = "Starting an agent always needs a person in “Orchard”.";
        assert_eq!(says, should);
        // It rests and did not end.
        assert_eq!(desk.plan(&task).await?.starts, before);
        desk.restart().await?;
    }
    // What the owner approves now rests too, and their own start works as always.
    let later = desk.approved("Later").await?;
    assert_eq!(desk.starts(&later, 0).await?, Some(HELD));
    let handed = done(desk.start(&task, 0).await?);
    desk.finish(&handed).await?;
    let then = desk.then(number).await?;
    assert_eq!(then.len(), 1, "that one has started");
    desk.ends(desk.here(), number, &then).await?;
    assert_eq!(desk.start_approved().await?.len(), 1);
    assert_eq!(desk.phases(&later).await?[0].1, Status::Working);
    Ok(())
}

/// Nothing that was held just goes on. The owner says of each whether it does.
#[tokio::test]
async fn loosening_starts_only_what_the_owner_chose() -> Result<()> {
    let desk = Desk::open().await?;
    let (a, b) = (desk.approved("A").await?, desk.approved("B").await?);
    let number = desk.keeps(desk.here(), Action::Start).await?;
    let then = desk.store.goes_on_then("home", number).await?.unwrap();
    let of = |task: &str| {
        let at = then.starts.iter().position(|one| one.task == task);
        then.shown()[at.unwrap()].clone()
    };
    let (of_a, of_b) = (of(&a), of(&b));
    let end = async |shown: &[ThenShown], lets: &[ThenShown]| {
        (desk.store)
            .needs_no_person(tap(), desk.here(), number, (shown, lets))
            .await
    };
    // Everything that would go on has to have been on screen, and only that can be chosen.
    let both = [of_a.clone(), of_b.clone()];
    assert_eq!(end(&[], &[]).await?, OLD);
    assert_eq!(end(&both[..1], &both[..1]).await?, OLD);
    assert_eq!(end(&both, &[(of_a.0.clone(), "yes 99".into())]).await?, OLD);
    let more = desk.approved("Meanwhile").await?;
    assert_eq!(end(&both, &both).await?, OLD);
    done(
        desk.store
            .ask_first(tap(), &more, yes_of(&desk, &more).await?)
            .await?,
    );
    assert_eq!(desk.starts(&a, 0).await?, Some(HELD), "nothing changed");

    done(end(&both, std::slice::from_ref(&of_a)).await?);
    assert_eq!(desk.free().await?, [&*a]);
    let ask = Some(Refusal::Handoff(Blocked::AskOwner));
    assert_eq!(desk.starts(&b, 0).await?, ask, "that yes is taken back");
    assert_eq!(desk.phases(&b).await?[0].1, Status::Ready);
    done(desk.start(&b, 0).await?);
    Ok(())
}

async fn yes_of(desk: &Desk, task: &str) -> Result<i64> {
    let all = desk.store.to_start("home").await?;
    let one: Option<ToStart> = all.into_iter().find(|one| one.task == task);
    Ok(one.expect("it waits").approval)
}

/// Said anew it is another setting. A page from before it knows only the old one.
#[tokio::test]
async fn an_old_page_loosens_no_newer_setting() -> Result<()> {
    let desk = Desk::open().await?;
    let (here, store) = (desk.here(), &desk.store);
    let first = desk.keeps(here, Action::Merge).await?;
    // An old page may always take away, also what is taken away already.
    assert_eq!(desk.keeps(here, Action::Merge).await?, first);
    let end = async |at, number| store.needs_no_person(tap(), at, number, (&[], &[])).await;
    assert_eq!(end(NeedsAt::Space, first).await?, OLD, "not from there");
    let elsewhere = new_project(store).await?;
    assert_eq!(end(NeedsAt::Project(&elsewhere), first).await?, OLD);
    done(end(here, first).await?);
    let second = desk.keeps(here, Action::Merge).await?;
    assert_ne!(second, first);
    assert_eq!(end(here, first).await?, OLD);
    let task = desk.ready("A").await?;
    let kept = desk.kept(&task, Action::Merge).await?;
    assert_eq!(kept, Some((Level::Project, second)));
    assert_eq!(store.goes_on_then("home", first).await?, None);

    // An answer that got lost is found again, and does nothing a second time.
    let once = store.needs_no_person(named("end"), here, second, (&[], &[]));
    done(once.await?);
    let third = desk.keeps(here, Action::Merge).await?;
    let again = store.needs_no_person(named("end"), here, second, (&[], &[]));
    assert!(matches!(again.await?, Tapped::Repeat(_)));
    let kept = desk.kept(&task, Action::Merge).await?;
    assert_eq!(kept, Some((Level::Project, third)));
    let other = store.needs_no_person(named("end"), here, third, (&[], &[]));
    assert_eq!(other.await?, Tapped::Refused(Refusal::Conflict));
    Ok(())
}

/// A task that leaves what held it goes nowhere by that. In the new place its settings count.
#[tokio::test]
async fn moving_a_task_starts_nothing() -> Result<()> {
    let desk = Desk::open().await?;
    let (strict, other) = (desk.initiative().await?, desk.initiative().await?);
    desk.keeps(NeedsAt::Initiative(&strict), Action::Start)
        .await?;
    let task = desk.approved("A").await?;
    desk.moves(&task, None, Some(&strict)).await?;
    assert_eq!(desk.starts(&task, 0).await?, Some(HELD));
    desk.moves(&task, Some(&strict), Some(&other)).await?;
    let ask = Some(Refusal::Handoff(Blocked::AskOwner));
    assert_eq!(desk.starts(&task, 0).await?, ask);
    assert_eq!(desk.free().await?, [""; 0]);

    // Held there too, its yes goes on resting.
    let task = desk.approved("B").await?;
    desk.moves(&task, None, Some(&strict)).await?;
    desk.keeps(NeedsAt::Initiative(&other), Action::Start)
        .await?;
    desk.moves(&task, Some(&strict), Some(&other)).await?;
    assert_eq!(desk.starts(&task, 0).await?, Some(HELD));
    // And one that nothing held keeps its yes wherever it goes.
    let free = desk.approved("C").await?;
    let third = desk.initiative().await?;
    desk.moves(&free, None, Some(&third)).await?;
    desk.moves(&free, Some(&third), None).await?;
    assert_eq!(desk.starts(&free, 0).await?, None);
    Ok(())
}

/// A pause and this are two things. Neither ends the other, and no choice about a pause gives this back.
#[tokio::test]
async fn a_pause_that_ends_gives_nothing_back() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.approved("A").await?;
    let paused = desk
        .store
        .pause(tap(), &desk.project, 0, Running::MayFinish);
    done(paused.await?);
    let number = desk.keeps(desk.here(), Action::Start).await?;
    let shown = desk.sees(&task).await?;
    done(desk.store.choose_task(tap(), &task, shown).await?);
    assert_eq!(desk.starts(&task, 0).await?, Some(HELD));
    let shown = desk.sees(&task).await?;
    done(desk.store.hold_task(tap(), &task, shown, &[], &[]).await?);
    let held = desk.store.starts_when_it_goes_on("home", &desk.project);
    assert_eq!(held.await?, [], "going on starts nothing");
    let go_on = desk.store.go_on(tap(), &desk.project, shown.number, &[]);
    done(go_on.await?);
    assert_eq!(desk.starts(&task, 0).await?, Some(HELD));
    assert_eq!(desk.then(number).await?.len(), 1);
    Ok(())
}

/// No Lead starts for a question where a person starts every agent. One that runs already answers it.
#[tokio::test]
async fn a_question_goes_to_the_owner_where_no_lead_may_start() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    done(lead.await?);
    let start = || {
        let Order { policy, reach, .. } = order();
        store.start_lead("home", &desk.project, "base", policy, reach)
    };
    let with = async |question: &str| -> Result<(bool, Option<String>)> {
        let asked = store.request("home", question).await?.unwrap();
        Ok((asked.with_lead, asked.owner_because))
    };
    let initiative = desk.initiative().await?;
    let strict = desk.ready("Strict").await?;
    desk.moves(&strict, None, Some(&initiative)).await?;
    let before = desk.ask(&strict).await?;
    assert_eq!(with(&before).await?, (true, None));
    let at = NeedsAt::Initiative(&initiative);
    let number = desk.keeps(at, Action::Start).await?;
    let skipped = LeadStarted::Skipped(Skip::NeedsPerson);
    assert_eq!(start().await?, skipped);
    let says = "Starting an agent always needs a person in the initiative “Install in one step”.";
    assert_eq!(with(&before).await?, (false, Some(says.into())));
    // It stays with the owner.
    desk.ends(at, number, &[]).await?;
    assert_eq!(start().await?, LeadStarted::NothingWaits);

    let number = desk.keeps(NeedsAt::Space, Action::Start).await?;
    let asked = desk.ask(&desk.ready("Anywhere").await?).await?;
    let (with_lead, why) = with(&asked).await?;
    assert!(!with_lead);
    let why = why.unwrap();
    assert!(why.contains("always needs a person"), "{why}");
    assert_eq!(start().await?, LeadStarted::NothingWaits);
    desk.ends(NeedsAt::Space, number, &[]).await?;
    desk.ask(&desk.ready("Now").await?).await?;
    assert!(matches!(start().await?, LeadStarted::New(_)));
    Ok(())
}

/// The Host found something else in the way too, such as little left of a limit. Ending that would change
/// nothing for a question that is kept.
#[tokio::test]
async fn a_question_that_is_kept_says_so_whatever_else_stops_the_lead() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    done(lead.await?);
    let initiative = desk.initiative().await?;
    let strict = desk.ready("Strict").await?;
    desk.moves(&strict, None, Some(&initiative)).await?;
    let kept = desk.ask(&strict).await?;
    let other = desk.ask(&desk.ready("Another").await?).await?;
    let at = NeedsAt::Initiative(&initiative);
    desk.keeps(at, Action::Start).await?;
    let why = Skip::KeepsRest;
    store
        .lead_does_not_start("home", &desk.project, why)
        .await?;
    let says = "Starting an agent always needs a person in the initiative “Install in one step”.";
    for (question, says) in [(kept, says), (other, why.words())] {
        let asked = store.request("home", &question).await?.unwrap();
        assert!(!asked.with_lead);
        assert_eq!(asked.owner_because.as_deref(), Some(says));
    }
    Ok(())
}

/// Getting a Lead ready can take hours too, and only the task whose question it starts for is in the initiative.
#[tokio::test]
async fn a_lead_that_did_not_begin_yet_asks_again_for_the_initiative() -> Result<()> {
    for wide in [true, false] {
        let desk = Desk::open().await?;
        let store = &desk.store;
        done(store.set_balanced(tap(), "codex", true, false).await?);
        let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
        done(lead.await?);
        let initiative = desk.initiative().await?;
        let strict = desk.ready("Strict").await?;
        desk.moves(&strict, None, Some(&initiative)).await?;
        desk.ask(&strict).await?;
        let Order { policy, reach, .. } = order();
        let started = store.start_lead("home", &desk.project, "base", policy, reach);
        let LeadStarted::New(lead) = started.await? else {
            panic!("the Lead starts for it")
        };
        assert_eq!(store.start_is_kept(&lead.worker).await?, None);
        let at = match wide {
            true => NeedsAt::Project(&desk.project),
            false => NeedsAt::Initiative(&initiative),
        };
        let number = desk.keeps(at, Action::Start).await?;
        let kept = store.start_is_kept(&lead.worker).await?;
        assert_eq!(kept.map(|one| one.number), Some(number), "wide: {wide}");
        // It begins for what nothing keeps, whichever of the two is first.
        desk.ask(&desk.ready("Another").await?).await?;
        let kept = store.start_is_kept(&lead.worker).await?;
        assert_eq!(kept.is_some(), wide);
    }
    Ok(())
}

impl Desk {
    /// A Lead that Orchard started for a question of a task in this initiative.
    async fn lead_for(&self, initiative: &str) -> Result<Worker> {
        done((self.store.set_balanced(tap(), "codex", true, false)).await?);
        let lead = (self.store).set_lead(tap(), &self.project, Some("codex"), true, None, None);
        done(lead.await?);
        let strict = self.ready("Strict").await?;
        self.moves(&strict, None, Some(initiative)).await?;
        self.ask(&strict).await?;
        let Order { policy, reach, .. } = order();
        let started = (self.store).start_lead("home", &self.project, "base", policy, reach);
        let LeadStarted::New(lead) = started.await? else {
            panic!("the Lead starts for it")
        };
        Ok(lead.worker)
    }
}

/// It waits for the disk while another run finds the limit of the account. No agent of it began, so its end
/// says nothing about that limit.
#[tokio::test]
async fn a_lead_that_did_not_begin_ends_no_limit() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let initiative = desk.initiative().await?;
    let works = done(desk.start(&desk.ready("Works").await?, 0).await?).worker;
    let lead = desk.lead_for(&initiative).await?;
    let until: i64 = sqlx::query_scalar("SELECT unixepoch()+1800")
        .fetch_one(&desk.raw)
        .await?;
    assert!((store.end_run(&works, Ending::Failed, "Limit", Some(until))).await?);
    assert!(store.confirm_stopped(&works).await?);
    let at_limit = async || {
        let all = store.accounts("home").await?;
        let own = all.into_iter().find(|one| one.id == "codex");
        Ok::<_, sqlx::Error>(own.unwrap().limit.is_some())
    };
    assert!(at_limit().await?);
    // Now there is room, and the owner had said it meanwhile.
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert_eq!(store.begins_now(&lead).await?, Begins::Now);
    desk.keeps(NeedsAt::Initiative(&initiative), Action::Start)
        .await?;
    assert!(store.start_is_kept(&lead).await?.is_some());
    let why = Some(Reason::NotStarted);
    let end = store.end_run_for(&lead, Ending::Finished, why, "It did not begin.", None);
    assert!(end.await?);
    assert!(at_limit().await?, "nobody used the account since");
    Ok(())
}

/// The setting brought the owner a question, and they gave it to the Lead that still gets ready.
#[tokio::test]
async fn a_lead_that_gets_ready_begins_for_what_the_owner_gave_it() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let initiative = desk.initiative().await?;
    let lead = desk.lead_for(&initiative).await?;
    desk.keeps(NeedsAt::Initiative(&initiative), Action::Start)
        .await?;
    assert!(store.start_is_kept(&lead).await?.is_some());
    let other = desk.ready("Also strict").await?;
    desk.moves(&other, None, Some(&initiative)).await?;
    let question = desk.ask(&other).await?;
    let asked = store.request("home", &question).await?.unwrap();
    assert!(!asked.with_lead);
    let shown = LeadShown {
        generation: lead.generation,
        working: true,
        ..LeadShown::default()
    };
    let gives = store.ask_lead(tap(), &question, asked.version, shown, "base", order());
    assert_eq!(
        done(gives.await?),
        None,
        "it goes to the one that gets ready"
    );
    assert_eq!(store.start_is_kept(&lead).await?, None);
    assert!(!store.lead_has_nothing(&lead).await?);
    Ok(())
}

/// A message that comes while a Lead gets ready is a tap for exactly this start too.
#[tokio::test]
async fn a_lead_that_gets_ready_begins_for_a_message_of_the_owner() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let initiative = desk.initiative().await?;
    let lead = desk.lead_for(&initiative).await?;
    desk.keeps(NeedsAt::Initiative(&initiative), Action::Start)
        .await?;
    assert!(store.start_is_kept(&lead).await?.is_some());
    let shown = TalkShown {
        generation: lead.generation,
        working: true,
        ..TalkShown::default()
    };
    let word = Some(Word::from("What is left?"));
    let wrote = store.write_to_lead(tap(), &desk.project, word, shown, "base", order());
    assert_eq!(done(wrote.await?), None);
    assert_eq!(store.start_is_kept(&lead).await?, None);
    Ok(())
}

/// The owner took over the only question while the Lead got ready. An agent would begin with nothing to do.
/// What this very run has read is still with it, and it goes on.
#[tokio::test]
async fn a_lead_that_gets_ready_has_nothing_left() -> Result<()> {
    for has_read in [false, true] {
        let desk = Desk::open().await?;
        let store = &desk.store;
        let initiative = desk.initiative().await?;
        let lead = desk.lead_for(&initiative).await?;
        if has_read {
            let read = store.lease(&lead, order().policy).await?;
            assert_eq!(read.unwrap().ids.len(), 1);
        }
        assert!(!store.lead_has_nothing(&lead).await?);
        let question: String = sqlx::query_scalar("SELECT id FROM requests")
            .fetch_one(&desk.raw)
            .await?;
        let asked = store.request("home", &question).await?.unwrap();
        assert!(asked.with_lead);
        done(store.take(tap(), &question, asked.version).await?);
        assert_eq!(store.start_is_kept(&lead).await?, None);
        assert_eq!(store.lead_has_nothing(&lead).await?, !has_read);
    }
    Ok(())
}

/// To answer and go on is the owner's own tap for exactly this start. Only what they say after it counts
/// more.
#[tokio::test]
async fn an_answer_goes_on_unless_the_setting_is_newer() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let answers = async |task: &str| -> Result<()> {
        let question = desk.ask(task).await?;
        let asked = store.request("home", &question).await?.unwrap();
        let from = store.projects("home").await?.remove(0).starts_from();
        let on = GoesOn {
            account: "codex",
            asks: &Asks::NOTHING,
            plan: 0,
            newest: 1,
            pause: PauseShown::default(),
            without: None,
            starts_from: &from,
        };
        let choice = Choice {
            request: &question,
            version: 1,
            publication: 1,
            wording: 1,
            response: Some(&asked.worded.responses[0]),
            note: "",
        };
        let last = Receiver {
            generation: 1,
            ..Receiver::default()
        };
        // As the Host notes it once the tool runs.
        sqlx::query("UPDATE runs SET signed_in=?")
            .bind(named("").owner)
            .execute(&desk.raw)
            .await?;
        done(store.answer_and_go_on(tap(), &[choice], last, on).await?);
        Ok(())
    };
    let number = desk.keeps(desk.here(), Action::Start).await?;
    let older = desk.ready("Answered after it").await?;
    answers(&older).await?;
    assert_eq!(desk.starts(&older, 0).await?, None);
    desk.ends(desk.here(), number, &[]).await?;

    let newer = desk.ready("Answered before it").await?;
    answers(&newer).await?;
    let number = desk.keeps(desk.here(), Action::Start).await?;
    assert_eq!(desk.starts(&newer, 0).await?, Some(HELD));
    assert_eq!(desk.then(number).await?.len(), 1);
    desk.ends(desk.here(), number, &[]).await?;
    let ask = Some(Refusal::Handoff(Blocked::AskOwner));
    assert_eq!(desk.starts(&newer, 0).await?, ask);
    Ok(())
}

/// A tap that is cut off anywhere is made or not made, and never half.
#[tokio::test]
async fn a_tap_that_is_cut_off_is_whole_or_nothing() -> Result<()> {
    let mut cuts = Cuts::default();
    for _ in 0..Cuts::TRIES {
        let desk = Desk::open().await?;
        let task = desk.approved("A").await?;
        let number = desk.keeps(desk.here(), Action::Start).await?;
        let shown = desk.then(number).await?;
        let end = (desk.store).needs_no_person(named("end"), desk.here(), number, (&shown, &[]));
        let ended = cut_short(cuts.pauses, end).await;
        // What was still committing is over once somebody else can write.
        let writer = desk.raw.begin_with("BEGIN IMMEDIATE").await?;
        writer.rollback().await?;
        let is_kept = desk.kept(&task, Action::Start).await?.is_some();
        let has_yes = desk.store.to_start("home").await?.len() == 1;
        assert_eq!(is_kept, has_yes, "after {} steps", cuts.pauses);
        let finished = ended.is_some();
        if let Some(ended) = ended {
            done(ended?);
            assert!(!is_kept);
        }
        if cuts.enough(finished) {
            return Ok(());
        }
    }
    panic!("only {} of {} were cut short", cuts.made, Cuts::TRIES)
}

/// Data from before this has no setting, so everything goes on as it did. And after going back nothing goes
/// by itself: neither what was held, nor what that older Orchard cannot know to be held.
#[tokio::test]
async fn older_data_goes_on_and_going_back_starts_nothing() -> Result<()> {
    let mut desk = Desk::open().await?;
    let task = desk.approved("A").await?;
    sqlx::raw_sql("DROP TABLE needs_person; PRAGMA user_version = 66;")
        .execute(&desk.raw)
        .await?;
    let copy = desk.file.with_file_name("copy.db");
    orchard_store::copy_data(&desk.file, &copy).await?;
    assert_eq!(orchard_store::data_number(&copy).await?, Some(66));
    desk.restart().await?;
    assert_eq!(desk.kept(&task, Action::Start).await?, None);
    assert_eq!(desk.free().await?, [&*task]);
    desk.keeps(NeedsAt::Space, Action::Start).await?;
    assert_eq!(desk.starts(&task, 0).await?, Some(HELD));

    end_what_was_allowed(&copy, &desk.file).await?;
    let older = Store::open(&copy).await?;
    assert_eq!(older.to_start("home").await?, []);
    let phase = desk.phases(&task).await?.remove(0).0;
    let start = older.start_approved("home", &phase, "base", order(), Some(named("").owner));
    let ask = Refusal::Handoff(Blocked::AskOwner);
    assert_eq!(start.await?.unwrap_err(), ask);
    Ok(())
}

/// The owner answered, so the phase goes on although the project keeps starts. The initiative is newer
/// than that answer, and leaving it lets nobody start.
#[tokio::test]
async fn moving_a_task_out_takes_back_an_answer_that_rested() -> Result<()> {
    for project_too in [false, true] {
        let desk = Desk::open().await?;
        if project_too {
            desk.keeps(desk.here(), Action::Start).await?;
        }
        let initiative = desk.initiative().await?;
        let task = desk.ready("Alarms").await?;
        desk.moves(&task, None, Some(&initiative)).await?;
        let question = desk.ask(&task).await?;
        let asked = desk.store.request("home", &question).await?.unwrap();
        let from = desk.starts_from().await?;
        let on = GoesOn {
            account: "codex",
            asks: &Asks::NOTHING,
            plan: desk.plan(&task).await?.version,
            newest: 1,
            pause: desk.sees(&task).await?,
            without: None,
            starts_from: &from,
        };
        let choice = Choice {
            request: &question,
            version: asked.version,
            publication: asked.publication,
            wording: asked.worded.number,
            response: Some(&asked.worded.responses[0]),
            note: "",
        };
        let receiver = Receiver {
            generation: 1,
            ..Receiver::default()
        };
        done((desk.store.answer_and_go_on(tap(), &[choice], receiver, on)).await?);
        assert_eq!(desk.free().await?, [&*task], "newer than the project's");
        let at = NeedsAt::Initiative(&initiative);
        desk.keeps(at, Action::Start).await?;
        assert_eq!(desk.free().await?, [""; 0]);
        desk.moves(&task, Some(&initiative), None).await?;
        assert_eq!(desk.free().await?, [""; 0], "project too: {project_too}");
        assert!(desk.starts(&task, 0).await?.is_some());
    }
    Ok(())
}

mod automatic_writes;
use automatic_writes::{BY_ITSELF, ByItself};

/// **Whoever adds a method that writes without a tap says here what it does by itself.** One that does
/// something that a person could want to do asks `needs_person::held` first, and gets its case in the test
/// of that action. See decision 021.
#[test]
fn every_way_by_itself_is_known() {
    let mut known = BTreeSet::new();
    let mut asked = BTreeSet::new();
    for (does, names) in BY_ITSELF {
        match does {
            ByItself::Asks(actions) => asked.extend(actions.iter().copied()),
            ByItself::No(why) => assert!(!why.is_empty()),
        }
        for name in *names {
            assert!(known.insert((*name).to_owned()), "{name} is there twice");
        }
    }
    let all = writers().into_iter().filter(|(_, by_tap)| !by_tap);
    let all: BTreeSet<_> = all.map(|(name, _)| name).collect();
    assert_eq!(known, all);
    assert_eq!(
        Vec::from_iter(asked.iter().copied()),
        Action::ALL,
        "each one stops something"
    );
    // The two choices at a link split Outside. Only the owner can end a draft.
    assert!(asked.remove(&Action::Outside));
    asked.extend([Action::Comment, Action::Change, Action::Ready]);
    assert_eq!(
        asked,
        BTreeSet::from(Action::TASK),
        "each write needs a task row"
    );
}

/// It rested, and its turn went away before the owner ended that. The page still names it, and it starts
/// only if they chose it.
#[tokio::test]
async fn a_start_that_rested_is_named_also_if_its_turn_went_away() -> Result<()> {
    for (reopened, before, chosen) in [
        (true, true, false),
        (true, false, false),
        (true, true, true),
        (false, true, false),
        (false, false, false),
        (false, true, true),
    ] {
        let how = format!("reopened {reopened}, kept before its turn {before}, chosen {chosen}");
        let desk = Desk::open().await?;
        let [task, other] = [desk.ready("Verify").await?, desk.ready("First").await?];
        let position = usize::from(reopened);
        if !reopened {
            desk.accept_all(&other).await?;
            let version = desk.plan(&task).await?.version;
            let first = on(&other);
            let waits = [first];
            let waits = plan(version, &waits);
            done(desk.store.set_plan(tap(), &task, waits).await?.unwrap());
        }
        done(desk.by_itself(&task, &[position]).await?);
        let comes = async || -> Result<()> {
            if reopened {
                desk.accept(&task, 0).await?;
            } else {
                desk.merged(&other, true).await?;
            }
            Ok(())
        };
        let number = if before {
            let number = desk.keeps(desk.here(), Action::Start).await?;
            comes().await?;
            number
        } else {
            comes().await?;
            desk.keeps(desk.here(), Action::Start).await?
        };
        assert!(desk.rests(&task).await?.is_some(), "{how}");
        if reopened {
            let result = desk.phases(&task).await?[0].3.clone().unwrap();
            let undoes = Undoes {
                publication: 1,
                ..Undoes::default()
            };
            done(desk.store.reopen(tap(), &result, undoes, "Again").await?);
        } else {
            desk.merged(&other, false).await?;
        }
        assert!(desk.rests(&task).await?.is_none(), "{how}");

        let then = desk.store.goes_on_then("home", number).await?.unwrap();
        assert_eq!(then.starts.len(), 1, "{how}");
        assert!(then.starts[0].away);
        let shown = then.shown();
        desk.ends(desk.here(), number, if chosen { &shown } else { &[] })
            .await?;
        comes().await?;
        let free = desk.free().await?;
        assert_eq!(free.contains(&task), chosen, "{how}");
    }
    Ok(())
}

/// One that never had its turn did not wait for that, so nobody asks about it.
#[tokio::test]
async fn a_start_whose_turn_never_came_is_as_before() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Later").await?;
    done(desk.by_itself(&task, &[1]).await?);
    let number = desk.keeps(desk.here(), Action::Start).await?;
    assert_eq!(desk.then(number).await?, []);
    desk.ends(desk.here(), number, &[]).await?;
    desk.accept(&task, 0).await?;
    assert_eq!(desk.free().await?, [task]);
    Ok(())
}

/// A pause is in its way too. The page says that, and not that its turn went away.
#[tokio::test]
async fn a_start_in_a_paused_project_is_named_with_the_pause() -> Result<()> {
    for paused_first in [false, true] {
        let desk = Desk::open().await?;
        let task = desk.approved("Rests twice").await?;
        let pauses = async || -> Result<()> {
            let pause = desk
                .store
                .pause(tap(), &desk.project, 0, Running::MayFinish);
            done(pause.await?);
            Ok(())
        };
        if paused_first {
            pauses().await?;
        }
        let number = desk.keeps(desk.here(), Action::Start).await?;
        if !paused_first {
            pauses().await?;
        }
        let then = desk.store.goes_on_then("home", number).await?.unwrap();
        let [one] = &then.starts[..] else {
            panic!("{then:?}")
        };
        assert!(one.paused && !one.away, "paused first: {paused_first}");
        // Not chosen, so the end of the pause starts nothing either.
        desk.ends(desk.here(), number, &[]).await?;
        assert_eq!(
            desk.store
                .starts_when_it_goes_on("home", &desk.project)
                .await?,
            []
        );
        let ask = Some(Refusal::Handoff(Blocked::AskOwner));
        assert_eq!(desk.starts(&task, 0).await?, ask);
    }
    Ok(())
}

/// An archived project is paused as well. Nobody would name it again if its turn is away once it is back.
#[tokio::test]
async fn a_start_in_an_archived_project_is_named_with_the_pause() -> Result<()> {
    for archived_first in [false, true] {
        for (away, chosen) in [(false, false), (true, false), (true, true)] {
            let desk = Desk::open().await?;
            let task = desk.ready("Rests in the archive").await?;
            done(desk.by_itself(&task, &[1]).await?);
            desk.accept(&task, 0).await?;
            if archived_first {
                desk.goes_to_the_archive().await?;
            }
            let number = desk.keeps(NeedsAt::Space, Action::Start).await?;
            if !archived_first {
                desk.goes_to_the_archive().await?;
            }
            if away {
                desk.comes_back().await?;
                let result = desk.phases(&task).await?[0].3.clone().unwrap();
                let undoes = Undoes {
                    publication: 1,
                    ..Undoes::default()
                };
                done(desk.store.reopen(tap(), &result, undoes, "Again").await?);
            }
            let then = desk.store.goes_on_then("home", number).await?.unwrap();
            let [one] = &then.starts[..] else {
                panic!("{then:?}")
            };
            assert_eq!((one.paused, one.away), (!away, away));
            let shown = then.shown();
            let lets = if chosen { &shown[..] } else { &[] };
            desk.ends(NeedsAt::Space, number, lets).await?;
            if !away {
                desk.comes_back().await?;
            }
            let pause = desk.sees(&task).await?.number;
            done(desk.store.go_on(tap(), &desk.project, pause, &[]).await?);
            if away {
                desk.accept(&task, 0).await?;
            }
            let free = desk.free().await?.len();
            assert_eq!(free, usize::from(chosen), "first: {archived_first}");
        }
    }
    Ok(())
}

/// Only its budget and the setting hold it. Allowing the account does not start it, so that page does not name
/// it, and the one that ends the setting still does.
#[tokio::test]
async fn allowing_an_account_names_nothing_that_a_person_starts() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let none = store.set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit);
    done(none.await?);
    let task = desk.approved("Rests").await?;
    assert_eq!(store.starts_when_allowed("home", "codex").await?.len(), 1);
    let number = desk.keeps(desk.here(), Action::Start).await?;
    assert_eq!(store.starts_when_allowed("home", "codex").await?, []);
    done(
        store
            .allow(
                tap(),
                "codex",
                Budget::NotSet,
                orchard_store::Allows {
                    later: true,
                    ..Default::default()
                },
                &|| 1,
            )
            .await?,
    );
    assert_eq!(desk.free().await?, [""; 0]);
    assert_eq!(desk.starts(&task, 0).await?, Some(HELD));
    let shown = desk.then(number).await?;
    assert_eq!(shown.len(), 1);
    desk.ends(desk.here(), number, &shown).await?;
    assert_eq!(desk.free().await?, [task]);
    Ok(())
}

async fn limited_task(desk: &Desk, title: &str) -> Result<String> {
    let task = desk.approved(title).await?;
    sqlx::query(r#"INSERT INTO task_limits(space,task,workflow,asks) VALUES ('home',?,'[]','["answer:Implement"]')"#)
        .bind(&task).execute(&desk.raw).await?;
    Ok(task)
}

#[tokio::test]
async fn ending_a_limit_lists_only_the_starts_that_can_follow() -> Result<()> {
    let desk = Desk::open().await?;
    let at = desk.here();
    let number = desk.keeps(at, Action::Start).await?;
    let held = limited_task(&desk, "Ask again").await?;
    let free = desk.approved("Start").await?;
    let then = desk.store.goes_on_then("home", number).await?.unwrap();
    assert_eq!(then.asks_again, BTreeSet::from([held.clone()]));
    assert_eq!(then.starts.len(), 1);
    assert_eq!(then.starts[0].task, free);
    let shown = then.shown();
    assert_eq!(
        desk.store
            .needs_no_person(tap(), at, number, (&shown, &shown))
            .await?,
        OLD
    );
    desk.ends(at, number, &shown[..1]).await?;
    assert_eq!(desk.free().await?, [free.as_str()]);
    assert_eq!(desk.starts(&free, 0).await?, None);
    assert_eq!(desk.starts(&held, 0).await?, Some(HELD));
    Ok(())
}

#[tokio::test]
async fn another_sign_in_invalidates_the_task_choice() -> Result<()> {
    let desk = Desk::open().await?;
    let task = limited_task(&desk, "One payer").await?;
    desk.store
        .observed_person(
            "home",
            "codex",
            orchard_store::SignIn::In(Some("another".into())),
        )
        .await?;
    assert_eq!(
        desk.store
            .task_limits("home", &task)
            .await?
            .changed
            .as_deref(),
        Some("An account changed.")
    );
    Ok(())
}

#[tokio::test]
async fn moving_between_initiatives_requires_a_new_choice() -> Result<()> {
    let desk = Desk::open().await?;
    let (first, second) = (desk.initiative().await?, desk.initiative().await?);
    let task = desk.approved("Move").await?;
    desk.moves(&task, None, Some(&first)).await?;
    sqlx::query(r#"INSERT INTO task_limits(space,task,workflow,asks) VALUES ('home',?,'[]','["answer:Implement"]')"#)
        .bind(&task).execute(&desk.raw).await?;
    desk.moves(&task, Some(&first), Some(&second)).await?;
    assert_eq!(
        desk.store
            .task_limits("home", &task)
            .await?
            .changed
            .as_deref(),
        Some("The initiative changed.")
    );
    assert_eq!(desk.starts(&task, 0).await?, Some(HELD));
    Ok(())
}

#[tokio::test]
async fn the_lead_asks_again_when_the_sign_in_changed() -> Result<()> {
    use orchard_store::SignIn;
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let allow = |was| store.set_lead(tap(), &desk.project, Some("codex"), true, was, None);
    done(allow(None).await?);
    let start = || {
        let Order { policy, reach, .. } = order();
        store.start_lead("home", &desk.project, "base", policy, reach)
    };
    desk.ask(&desk.ready("First").await?).await?;
    for sign_in in [SignIn::Out, SignIn::In(None)] {
        store.observed_person("home", "codex", sign_in).await?;
    }
    assert!(matches!(start().await?, LeadStarted::Skipped(_)));
    done(allow(Some(("codex", false))).await?);
    desk.ask(&desk.ready("Next").await?).await?;
    assert!(matches!(start().await?, LeadStarted::New(_)));
    Ok(())
}

/// Follow each automatic write to the decision made in its transaction.
/// A fresh opening has no artifact yet. Ordinary starts and the Lead’s own acceptance are local.
#[test]
fn every_automatic_action_at_an_artifact_checks_its_place() {
    let mut ways = BY_ITSELF
        .iter()
        .filter(|(does, _)| matches!(does, ByItself::Asks(_)))
        .flat_map(|(_, names)| names.iter().copied())
        .collect::<BTreeSet<_>>();
    for local in [
        "start_is_kept",
        "start_approved",
        "continue_awaited",
        "go_on_after_limit",
        "start_lead",
        "accept_as_lead",
    ] {
        assert!(ways.remove(local));
    }
    ways.extend(["begin_confirmed", "send_confirmed"]);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for (file, steps) in [
        (
            "action_rules",
            &[
                ("begin_by_rule", "ready("),
                ("prepare_action", "ready("),
                ("ready", "allowed("),
                ("send_prepared", "allowed("),
                ("allowed", "standing("),
                ("standing", "there.moved"),
                ("known", "crate::place_rest("),
                ("may_still_merge", "last_permission("),
                ("last_permission", "place_rest_in("),
            ][..],
        ),
        (
            "checks_accept",
            &[
                ("results_for_checks", "is_due("),
                ("accept_by_checks", "is_due("),
                ("is_due", "request_checks::holds("),
            ],
        ),
        (
            "request_checks",
            &[
                ("holds", "of_result("),
                ("of_result", "of_step("),
                ("holds_next", "of_step("),
                ("of_step", "now("),
                ("now", "place_rest_in("),
            ],
        ),
        (
            "confirmed_actions",
            &[
                ("begin_confirmed", "yes.next("),
                ("send_confirmed", "permit("),
                ("permit", "yes.next("),
                ("next", "place_rest_in("),
            ],
        ),
        (
            "review_requests",
            &[
                ("begin_review", "pending("),
                ("may_read_reviews", "pending("),
                ("send_review_answer", "pending("),
                ("pending", "current("),
                ("current", "place_rest_in("),
            ],
        ),
        (
            "review_repairs",
            &[
                ("begin_review_repair", "pending("),
                ("authorized", "current("),
                ("recheck", "place_rest_in("),
            ],
        ),
        (
            "rollouts",
            &[
                ("begin", "wait_to_schedule("),
                ("tap_rollout", "wait_to_schedule("),
                ("wait_to_schedule", "crate::place_rest("),
                ("move_on", "place_rest_in(&mut tx, space, flag)"),
                ("move_on", "place_rest_in(&mut tx, space, log)"),
                ("move_on", "log_rest("),
                ("move_on", "pass.live_off("),
                ("may_still_move", "pass.live_off("),
                ("may_still_move", "place_rest_in("),
                ("forecast", "place_rest_in("),
            ],
        ),
        (
            "log_readers",
            &[
                ("may_dispatch", "place_rest_in("),
                ("log_reader_rest", "place_rest_in("),
                ("log_reader_rest", "log_rest("),
                ("log_rest", "place_rest(fetched)"),
                ("log_rest", "place_rest(current)"),
            ],
        ),
        (
            "sendings",
            &[
                ("send_by_rule", "wishes::is_due("),
                ("send_on_by_rule", "resume_in("),
                ("resume_in", "Self::retry("),
                ("retry", "place_rest_in("),
                ("may_push", "still_goes("),
                ("may_ask", "still_goes("),
                ("still_goes", "what_stops("),
                ("what_stops", "place_rest_in("),
            ],
        ),
        (
            "wishes",
            &[("is_due", "due("), ("due", "draft_rights::due(")],
        ),
        (
            "draft_rights",
            &[("due", "find("), ("find", "place_rest_in(")],
        ),
    ] {
        let source = std::fs::read_to_string(root.join(format!("{file}.rs"))).unwrap();
        for &(name, asks) in steps {
            ways.remove(name);
            let (before, after) = source
                .split_once(&format!("fn {name}("))
                .unwrap_or_else(|| panic!("{file}::{name}"));
            let indent = before
                .lines()
                .last()
                .unwrap()
                .chars()
                .take_while(|c| c.is_whitespace())
                .count();
            let end = format!("\n{spaces}}}\n", spaces = " ".repeat(indent));
            let body = after.split_once(&end).unwrap().0;
            assert!(body.contains(asks), "{file}::{name} must ask {asks}");
        }
    }
    assert!(
        ways.is_empty(),
        "Does each new action need a confirmed place? {ways:?}"
    );
}
