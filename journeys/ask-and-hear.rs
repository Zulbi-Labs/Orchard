// Guards rights, data: what was asked for happens once, only where it may, and never reads as done too early
// Runs with: none
// In Orchard: yes
//! Some actions only ask for something, and what comes of it is known later: a comment asks a bot to
//! merge, and its job does that or fails. The artifact type, its bot and the clock are stand-ins, and the clock
//! moves only when a case says so.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    os::unix::process::ExitStatusExt,
};

use desk::*;
use orchard_core::{
    artifact::{
        Asker, Choice, Condition, DraftOf, FAILED, Field, Followed, HAPPENED, Look, NO_ANSWER, No,
        Of, Reading, Test, Type, Value, Values, Who,
    },
    effective::{Again, Later, Part, PartState},
    merging::{MergeOf, Merging},
    needs_person::Action,
    request::{State, Unmet, Why, in_the_way},
};
use orchard_store::{
    ActionEnd, ActionState, ActionView, ActionWords, Allowed, ArtifactNewsView, AskedView, ByRule,
    CanAct, ChosenOver, ComesLater, Held, LinkIds, NeedsAt, NewAction, NewRule, NewSending, NotNow,
    OfKind, Refusal, RuleHere, RulePlace, Running, Seen, Stopped, Store, Tapped, ToActFor,
    UpstreamView,
};
use sqlx::{ConnectOptions, Connection, Result, sqlite::SqliteConnectOptions};

const MINUTE: i64 = 60_000;
const MERGE: &str = "merge";
const CI: &str = "run_ci";
const JOB: &str = "acme/merge";
const SMOKE: &str = "acme/merge-smoke";
const E2E: &str = "acme/e2e";
const DEPLOY: &str = "acme/deploy";

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn is(of: Of, value: Value) -> Condition {
    Condition {
        of,
        test: Test::Is(value),
    }
}

fn field(name: &str) -> Of {
    Of::Field(name.into())
}

fn part(name: &str) -> Of {
    Of::Part(name.into())
}

fn words(title: &str) -> ActionWords {
    ActionWords {
        title: title.into(),
        changes: "A comment asks for it.".into(),
        protects: String::new(),
        risk: None,
        acts_as: None,
        seen_by_others: true,
        can_be_undone: false,
    }
}

/// Merging stands in for the button of the source. The other one has a name of its own.
fn pulls(files: &str) -> OfKind {
    let field_of = |name: &str, of, per_version| Field {
        name: name.into(),
        of,
        per_version,
    };
    let later = |part_of: &str| Later {
        part: Some(part_of.into()),
        also: vec![],
        happened: vec![],
        instead: vec![],
        failed: vec![],
        minutes: 60,
        flaky: vec![],
        real: vec![],
    };
    let merge = Later {
        also: vec![SMOKE.into()],
        happened: vec![
            is(field("state"), text("closed")),
            is(part(JOB), text("passed")),
        ],
        instead: vec![is(field("state"), text("merged"))],
        flaky: vec!["timed_out".into(), SMOKE.into()],
        real: vec!["action_required".into()],
        ..later(JOB)
    };
    let comes = |action, later, holds| CanAct {
        later: Some(ComesLater { later, holds }),
        ..outside::as_the_kind_has_it(action, files)
    };
    OfKind {
        digest: files.into(),
        fields: vec![
            field_of("state", Type::Choice, false),
            field_of("checks", Type::Choice, true),
            field_of("draft", Type::YesNo, false),
            field_of("was_draft", Type::YesNo, false),
            field_of("drafts_again", Type::Number, false),
            field_of("on_hold", Type::YesNo, false),
            field_of("reviewed", Type::YesNo, true),
        ],
        events: vec![],
        checks: None,
        sets: BTreeMap::new(),
        acts: [
            (MERGE.into(), comes(MERGE, merge, true)),
            (CI.into(), comes(CI, later(E2E), false)),
        ]
        .into(),
        settings: Values::new(),
        share: None,
        rollout_inputs: None,
        review: false,
        over: 0,
        draft: Some(DraftOf {
            field: "draft".into(),
            ever: "was_draft".into(),
            again: "drafts_again".into(),
            ends: "make_ready".into(),
        }),
        // Nothing merges by itself without that, and here only the outcome is of interest.
        merge: Some(MergeOf {
            hold: "on_hold".into(),
            unopposed: vec![is(field("reviewed"), Value::YesNo(true))],
            checked: vec![is(field("reviewed"), Value::YesNo(true))],
            reviewed: vec![is(field("reviewed"), Value::YesNo(true))],
            ..MergeOf::default()
        }),
    }
}

/// One pull request, with everything that its source would say now.
struct World {
    desk: Desk,
    kind: OfKind,
    task: String,
    ids: LinkIds,
    now: Cell<i64>,
    version: Cell<i64>,
    state: Cell<&'static str>,
    checks: Cell<&'static str>,
    place: Cell<Option<&'static str>>,
    /// When its source last changed it, if that says so.
    changed: Cell<Option<i64>>,
    /// `None` if the source cannot tell.
    runs: RefCell<Option<Vec<Part>>>,
    /// The last look did not ask about this part.
    unasked: Cell<&'static str>,
}

impl World {
    async fn open() -> Result<Self> {
        Self::at_place(Some("github.com/acme/site")).await
    }

    async fn at_place(place: Option<&'static str>) -> Result<Self> {
        let desk = Desk::open().await?;
        let task = desk.ready("New menu").await?;
        let mut new = outside::letter("one", &task);
        new.kind = "pulls";
        new.link = Some("https://github.com/acme/site/pull/12");
        let ids = outside::link(&desk.store, "home", new).await?;
        let world = Self {
            desk,
            kind: pulls("files"),
            task,
            ids,
            now: Cell::new(MINUTE),
            version: Cell::new(1),
            state: Cell::new("open"),
            checks: Cell::new("passed"),
            place: Cell::new(place),
            changed: Cell::new(None),
            runs: Some(vec![]).into(),
            unasked: Cell::new(""),
        };
        world.look().await?;
        Ok(world)
    }

    async fn allow_jobs(&self) -> Result<()> {
        let store = &self.desk.store;
        done(
            store
                .agree_to_kind(tap(), "pulls", "files", &BTreeMap::new(), None)
                .await?,
        );
        let access = store
            .link_access("home", &self.ids.artifact, &self.task, &self.kind)
            .await?
            .unwrap();
        assert_eq!(access.change, Some(false));
        let grant = orchard_store::AccessChange {
            link: self.ids.link.clone(),
            number: 1,
            shown: access.shown,
            action: "change".into(),
            allow: true,
        };
        done(store.set_access(tap(), &grant, &self.kind, 1).await?);
        Ok(())
    }

    /// Everything that is ready merges by itself.
    async fn by_itself() -> Result<Self> {
        let world = Self::open().await?;
        world
            .rule(MERGE, vec![is(field("checks"), text("passed"))], None)
            .await?;
        Ok(world)
    }

    /// Nothing that it does has an outcome to come.
    fn only_does(&mut self) {
        let acts = self.kind.acts.values_mut();
        acts.for_each(|act| act.later = None);
    }

    async fn rule(
        &self,
        action: &str,
        conditions: Vec<Condition>,
        again: Option<Again>,
    ) -> Result<()> {
        let choice = Choice {
            who: Who::ByItself,
            conditions,
            input: BTreeMap::new(),
            every_hours: None,
            ready: None,
            again,
        };
        self.says(action, Some(&choice)).await
    }

    async fn says(&self, action: &str, choice: Option<&Choice>) -> Result<()> {
        let (store, project) = (&self.desk.store, &self.desk.project);
        let rules = store.rules("home", project).await?;
        let was = rules.iter().find(|rule| rule.action == action);
        let new = NewRule {
            kind: "pulls",
            action,
            place: RulePlace::Project,
            choice,
            says: "As soon as it can",
            digest: &self.kind.acts[action].digest,
            was: was.map_or(0, |rule| rule.number),
        };
        done(store.set_rule(tap(), project, new, self.now.get()).await?);
        Ok(())
    }

    fn wait(&self, minutes: i64) {
        self.now.set(self.now.get() + minutes * MINUTE);
    }

    /// The source shows this run as the newest one of its name.
    fn run(&self, name: &str, run: &str, state: PartState, outcome: Option<&str>) {
        self.run_of(self.version.get(), name, run, state, outcome);
    }

    fn run_of(&self, version: i64, name: &str, run: &str, state: PartState, outcome: Option<&str>) {
        let mut runs = self.runs.borrow_mut();
        let runs = runs.as_mut().expect("the source can tell");
        runs.retain(|one| one.run != run);
        let one = Part {
            name: name.into(),
            version: format!("c{version}"),
            run: run.into(),
            state,
            outcome: outcome.map(Into::into),
            link: Some(format!("https://ci.test/{run}")),
        };
        runs.insert(0, one);
    }

    fn reads(&self) -> Look {
        let version = format!("c{}", self.version.get());
        let versions: Vec<_> = (1..=self.version.get()).map(|n| format!("c{n}")).collect();
        let names = [JOB, SMOKE, E2E, DEPLOY];
        let names = names.iter().filter(|name| **name != self.unasked.get());
        let asked = names.flat_map(|name| {
            let versions = versions.iter();
            versions.map(|of| ((*name).to_owned(), of.clone()))
        });
        let fields = [("state", self.state.get()), ("checks", self.checks.get())];
        let fields = fields.map(|(name, is)| (name.to_owned(), text(is)));
        let ready = [
            ("on_hold".to_owned(), Value::YesNo(false)),
            ("reviewed".to_owned(), Value::YesNo(true)),
            ("draft".to_owned(), Value::YesNo(false)),
            ("was_draft".to_owned(), Value::YesNo(false)),
            ("drafts_again".to_owned(), Value::Number(0.0)),
        ];
        let runs = self.runs.borrow().clone();
        let look = Look {
            title: "New menu".into(),
            link: Some("https://github.com/acme/site/pull/12".into()),
            acts_as: None,
            reading: Reading {
                version,
                source_at: self.changed.get(),
                fields: fields.into_iter().chain(ready).collect(),
                entries: vec![],
                more: false,
            },
            signed: vec![],
            data: "null".into(),
            place: self.place.get().map(Into::into),
            contains: None,
            measured: None,
            logs: None,
            details: None,
            why_failed: None,
            parts: runs.map(|runs| Followed {
                asked: asked.collect(),
                runs,
            }),
        };
        look.with_parts()
    }

    async fn look(&self) -> Result<i64> {
        let (store, now, id) = (&self.desk.store, self.now.get(), &self.ids.artifact);
        let look = store.begin_look("home", id, now).await?.unwrap();
        let said = self.reads();
        (store.keep_look("home", id, look, &self.kind, Seen::Reading(&said), now)).await?;
        Ok(look)
    }

    /// Nobody can read it now.
    async fn look_in_vain(&self, seen: Seen<'_>) -> Result<i64> {
        let (store, now, id) = (&self.desk.store, self.now.get(), &self.ids.artifact);
        let look = store.begin_look("home", id, now).await?.unwrap();
        store
            .keep_look("home", id, look, &self.kind, seen, now)
            .await?;
        Ok(look)
    }

    /// One round of the Host: it looks, and does what the rule wants. The answer is what it began.
    async fn begins(&self, action: &str) -> Result<Allowed> {
        self.round(self.look().await?, action).await
    }

    async fn round(&self, look: i64, action: &str) -> Result<Allowed> {
        let (store, now, id) = (&self.desk.store, self.now.get(), &self.ids.artifact);
        for here in store.rules_here("home", id, &self.kind, now).await? {
            let part = self.kind.acts[action]
                .later
                .as_ref()
                .and_then(|request| request.later.part.as_deref());
            let none = Values::new();
            let may =
                (here.rule.choice).allows(Asker::Orchard, &none, &here.fields, here.standing, part);
            if let Err(no) = may
                && here.rule.action == action
                && here.next_try.is_some()
            {
                let choice = &here.rule.choice;
                if let Some(unmet) = in_the_way(choice, Some(&no), None, &here.fields) {
                    store.next_try_waits("home", &here, id, unmet, now).await?;
                }
                return Ok(Allowed::No(NotNow::Rule(no)));
            }
        }
        self.begins_after(look, action).await
    }

    async fn begins_after(&self, look: i64, action: &str) -> Result<Allowed> {
        let wanted = ByRule {
            look,
            what: ToActFor {
                artifact: &self.ids.artifact,
                action,
                task: &self.task,
                draft: None,
            },
            kind: &self.kind,
            operation: &outside::request(),
            words: &|given, _| Ok((given.clone(), words(action))),
        };
        (self.desk.store)
            .begin_by_rule("home", wanted, self.now.get())
            .await
    }

    async fn can_send() -> Result<Self> {
        let world = Self::by_itself().await?;
        done(
            world
                .desk
                .store
                .agree_to_kind(tap(), "pulls", &world.kind.digest, &BTreeMap::new(), None)
                .await?,
        );
        Ok(world)
    }

    async fn permit_merge(&self, id: &str) -> Result<()> {
        let store = &self.desk.store;
        let action = store.action("home", id).await?.unwrap();
        let operation = action.operation.as_deref().unwrap();
        assert!(
            store
                .may_still_merge("home", id, operation, &self.kind, None)
                .await?
                .is_ok()
        );
        Ok(())
    }

    async fn links_a_second_task(&self) -> Result<String> {
        let task = self.desk.ready("Another menu").await?;
        let mut new = outside::letter("one", &task);
        new.kind = "pulls";
        new.link = Some("https://github.com/acme/site/pull/12");
        let ids = outside::link(&self.desk.store, "home", new).await?;
        assert_eq!(ids.artifact, self.ids.artifact);
        Ok(task)
    }

    /// The rule for a merge as each linked task has it now.
    async fn found_for_each_task(&self) -> Result<Vec<RuleHere>> {
        let (store, now) = (&self.desk.store, self.now.get());
        let mut all = (store.rules_here("home", &self.ids.artifact, &self.kind, now)).await?;
        all.retain(|one| one.rule.action == MERGE);
        Ok(all)
    }

    /// The same, and its program says that it asked.
    async fn asks(&self, action: &str) -> Result<Option<String>> {
        Ok(match self.begins(action).await? {
            Allowed::No(_) => None,
            Allowed::Now { id, .. } => {
                self.ends(&id, ActionState::Asked).await?;
                Some(id)
            }
        })
    }

    /// Why nothing was asked for now.
    async fn holds(&self, action: &str) -> Result<NotNow> {
        match self.begins(action).await? {
            Allowed::No(why) => Ok(why),
            Allowed::Now { .. } => panic!("it asked"),
        }
    }

    async fn ends(&self, id: &str, state: ActionState) -> Result<()> {
        let end = ActionEnd {
            state,
            says: "The comment is there.",
            version: None,
            entry: None,
            made: None,
        };
        let now = self.now.get();
        assert!(self.desk.store.end_action("home", id, end, now).await?);
        Ok(())
    }

    async fn taps(&self, action: &str, again_of: Option<&str>) -> Result<Tapped<String>> {
        let there = self.desk.store.artifact("home", &self.ids.artifact).await?;
        let there = there.unwrap().artifact;
        let new = NewAction {
            artifact: &self.ids.artifact,
            action,
            runs: action,
            given: &Values::new(),
            input: &Values::new(),
            version: &there.version,
            reading: there.reading,
            shown: &self.kind.acts[action].digest,
            kind: &self.kind,
            words: &words(action),
            operation: &outside::request(),
            proposal: None,
            again_of,
            names: &[],
            places: &[],
            tasks: &[],
            retry_of: None,
        };
        (self.desk.store)
            .begin_action(tap(), new, self.now.get())
            .await
    }

    async fn tapped(&self, action: &str) -> Result<String> {
        self.look().await?;
        let id = done(self.taps(action, None).await?);
        self.ends(&id, ActionState::Asked).await?;
        Ok(id)
    }

    async fn all(&self) -> Result<Vec<ActionView>> {
        let there = self.desk.store.artifact("home", &self.ids.artifact).await?;
        Ok(there.unwrap().actions)
    }

    async fn request(&self, id: &str) -> Result<AskedView> {
        let one = self.desk.store.action("home", id).await?.unwrap();
        assert_eq!(one.state, ActionState::Asked, "it never reads as done");
        Ok(one.request.expect("it asked"))
    }

    async fn is(&self, id: &str) -> Result<State> {
        Ok(self.request(id).await?.state.expect("it asked"))
    }

    async fn news(&self) -> Result<Vec<ArtifactNewsView>> {
        let there = self.desk.store.artifact("home", &self.ids.artifact).await?;
        let mut news = there.unwrap().news;
        news.retain(|one| one.request.is_some());
        Ok(news)
    }

    /// The events and why, the newest one first.
    async fn told(&self) -> Result<Vec<(String, Option<String>)>> {
        let all = self.news().await?.into_iter();
        Ok(all
            .map(|one| (one.event, one.request.unwrap().0.why))
            .collect())
    }

    /// What only the owner can bring on.
    async fn needs_owner(&self) -> Result<Vec<String>> {
        let all = self.desk.store.open_actions("home").await?;
        Ok(all.into_iter().map(|one| one.id).collect())
    }

    /// The job of the last ask runs and ends like this.
    async fn job(&self, run: &str, state: PartState, outcome: Option<&str>) -> Result<()> {
        self.run(JOB, run, state, outcome);
        self.look().await?;
        Ok(())
    }
}

fn told(event: &str, why: Option<&str>) -> (String, Option<String>) {
    (event.into(), why.map(Into::into))
}

/// B1 and B2
#[tokio::test]
async fn what_was_asked_for_reads_as_done_only_once_it_happened() -> Result<()> {
    let world = World::by_itself().await?;
    let reading = |there: Option<orchard_store::WholeArtifact>| there.unwrap().artifact.reading;
    let store = &world.desk.store;
    let id = world.asks(MERGE).await?.expect("it is ready");
    let before = reading(store.artifact("home", &world.ids.artifact).await?);
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Asked);
    assert_eq!(world.told().await?, []);
    assert_eq!(world.holds(MERGE).await?, NotNow::Unsure);

    world.job("1", PartState::Running, None).await?;
    let request = world.request(&id).await?;
    assert_eq!(request.state, Some(State::Running));
    assert_eq!(request.link.as_deref(), Some("https://ci.test/1"));

    // The job passed, and nobody sees the change yet.
    world.job("1", PartState::Passed, None).await?;
    assert_eq!(world.is(&id).await?, State::Asked);
    world.state.set("closed");
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Happened);
    assert_eq!(world.told().await?, [told(HAPPENED, None)]);
    let after = reading(store.artifact("home", &world.ids.artifact).await?);
    assert!(
        after > before + 1,
        "its end is a reading: {before}, {after}"
    );
    assert_eq!(world.needs_owner().await?, <[String; 0]>::default());

    // A merge by hand proves it as well, without any job.
    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.state.set("merged");
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Happened);
    Ok(())
}

/// B3
#[tokio::test]
async fn closed_by_somebody_else_is_not_merged() -> Result<()> {
    for run in [None, Some(PartState::Failed)] {
        let world = World::by_itself().await?;
        let id = world.asks(MERGE).await?.unwrap();
        if let Some(state) = run {
            world.run(JOB, "1", state, Some("failure"));
        }
        world.state.set("closed");
        world.look().await?;
        assert_ne!(world.is(&id).await?, State::Happened);
    }
    Ok(())
}

/// B4 and B5
#[tokio::test]
async fn a_failure_is_tried_again_after_growing_pauses_and_then_the_owner_decides() -> Result<()> {
    let world = World::by_itself().await?;
    let first = world.asks(MERGE).await?.unwrap();
    world.wait(2);
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    let request = world.request(&first).await?;
    assert_eq!(
        (request.state, request.why),
        (Some(State::Failed), Some(Why::Flaky))
    );
    assert_eq!(request.next_at, Some(world.now.get() + 5 * MINUTE));
    world.wait(4);
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::Pause));
    world.wait(1);
    let second = world.asks(MERGE).await?.expect("the pause is over");
    assert!(world.request(&first).await?.replaced);
    assert_eq!(world.told().await?, [], "nobody has to hear of it");
    assert_eq!(world.needs_owner().await?, <[String; 0]>::default());

    world.job("2", PartState::Failed, Some("weird")).await?;
    assert_eq!(world.request(&second).await?.why, Some(Why::Unknown));
    world.wait(14);
    assert_eq!(world.asks(MERGE).await?, None);
    world.wait(1);
    let third = world.asks(MERGE).await?.expect("the longer pause is over");
    world.job("3", PartState::Failed, None).await?;
    let request = world.request(&third).await?;
    assert_eq!(
        (request.next_at, request.stopped),
        (None, Some(Stopped::LastTry))
    );
    assert_eq!(world.told().await?, [told(FAILED, Some("last_try"))]);
    assert_eq!(world.needs_owner().await?, [&*third]);
    // It stands there once, and not a second time as news.
    assert_eq!(world.desk.store.news_for_owner("home").await?, []);
    for _ in 0..5 {
        world.wait(500);
        assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::NoMoreTries));
    }

    // One tap asks once more, and three count again from there.
    let fourth = world.tapped(MERGE).await?;
    assert!(world.request(&fourth).await?.new_count);
    assert_eq!(world.needs_owner().await?, <[String; 0]>::default());
    world.job("4", PartState::Failed, None).await?;
    let next = world.request(&fourth).await?.next_at;
    assert_eq!(next, Some(world.now.get() + 5 * MINUTE));
    world.wait(5);
    assert!(world.asks(MERGE).await?.is_some());
    Ok(())
}

/// The owner says how often.
#[tokio::test]
async fn the_rule_says_how_often_and_a_real_reason_ends_it_at_once() -> Result<()> {
    let ready = || vec![is(field("checks"), text("passed"))];
    let world = World::open().await?;
    let again = |tries, minutes| Some(Again { tries, minutes });
    world.rule(MERGE, ready(), again(2, 1)).await?;
    world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    world.wait(1);
    let last = world.asks(MERGE).await?.unwrap();
    world.job("2", PartState::Failed, None).await?;
    assert_eq!(world.request(&last).await?.stopped, Some(Stopped::LastTry));

    let world = World::open().await?;
    world.rule(MERGE, ready(), again(1, 1)).await?;
    let only = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    assert_eq!(world.request(&only).await?.stopped, Some(Stopped::LastTry));

    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    // Both lists name something, so it is the worse one.
    world.run(SMOKE, "s", PartState::Failed, None);
    world
        .job("1", PartState::Failed, Some("action_required"))
        .await?;
    let request = world.request(&id).await?;
    assert_eq!(
        (request.why, request.stopped),
        (Some(Why::Real), Some(Stopped::Real))
    );
    assert_eq!(request.also, [SMOKE]);
    let news = world.news().await?;
    let (said, link) = news[0].request.clone().unwrap();
    assert_eq!((news.len(), said.why.as_deref()), (1, Some("real")));
    assert_eq!(
        (said.name.as_str(), said.outcome.as_deref()),
        (MERGE, Some("action_required"))
    );
    assert_eq!(link.as_deref(), Some("https://ci.test/1"));
    assert!(news[0].closed, "nothing in it is a word of others");
    world.wait(1000);
    assert_eq!(world.asks(MERGE).await?, None);
    assert_eq!(world.needs_owner().await?, <[String; 0]>::default());
    Ok(())
}

/// B6, B7, B8 and B12: the job is started by a rule of its own, and the merge waits for it.
#[tokio::test]
async fn a_missing_part_uses_up_no_try_and_a_failed_one_is_a_real_reason() -> Result<()> {
    let conditions = || {
        let ready = is(field("checks"), text("passed"));
        vec![ready, is(part(E2E), text("passed"))]
    };
    let missing = || vec![is(part(E2E), text("missing"))];
    let world = World::open().await?;
    world.allow_jobs().await?;
    world.rule(MERGE, conditions(), None).await?;
    world.rule(CI, missing(), None).await?;
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::Condition(1)));
    let ci = world.asks(CI).await?.expect("it is missing");
    world.run(E2E, "e1", PartState::Running, None);
    world.look().await?;
    assert_eq!(world.is(&ci).await?, State::Running);

    // It timed out, so it is not missing any more. It is asked for again all the same.
    world.run(E2E, "e1", PartState::Failed, Some("timed_out"));
    world.look().await?;
    world.wait(5);
    let ci = world.asks(CI).await?.expect("its next try is due");
    world.run(E2E, "e2", PartState::Passed, None);
    world.look().await?;
    assert_eq!(world.is(&ci).await?, State::Happened);
    let merge = world.asks(MERGE).await?.expect("now it is ready");
    assert_eq!(world.all().await?.len(), 3);

    // The merge failed, and meanwhile the test runs again. That passes, so nobody is told yet.
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    world.run(E2E, "e3", PartState::Running, None);
    world.wait(5);
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::Condition(1)));
    assert_eq!(world.request(&merge).await?.stopped, None);
    world.wait(59);
    world.asks(MERGE).await?;
    assert_eq!(world.told().await?.len(), 1, "only that the test ran");
    world.wait(1);
    world.asks(MERGE).await?;
    world.asks(MERGE).await?;
    let all = world.told().await?;
    assert_eq!(all[0], told(FAILED, Some("waits")));
    assert_eq!(all.len(), 2, "it says so once");
    // Once the test is there it goes on, and all three tries are left but one.
    world.run(E2E, "e3", PartState::Passed, None);
    let second = world.asks(MERGE).await?.expect("it goes on");
    world.job("2", PartState::Failed, Some("timed_out")).await?;

    // Now the test really failed, so asking again cannot help.
    world.run(E2E, "e4", PartState::Failed, Some("failure"));
    world.wait(15);
    assert_eq!(world.asks(MERGE).await?, None);
    let request = world.request(&second).await?;
    assert_eq!(request.stopped, Some(Stopped::Condition));
    assert_eq!(world.told().await?[0], told(FAILED, Some("real")));
    // B7: nor is that test started again.
    assert_eq!(world.asks(CI).await?, None);
    Ok(())
}

/// Nothing else that comes counts any more, but somebody has to know that this went wrong.
#[tokio::test]
async fn a_failure_still_needs_the_owner_once_its_task_is_dropped() -> Result<()> {
    let world = World::by_itself().await?;
    let store = &world.desk.store;
    world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    world.checks.set("failed");
    world.wait(5);
    world.look().await?;
    assert_eq!(world.asks(MERGE).await?, None);
    assert_eq!(world.told().await?, [told(FAILED, Some("real"))]);
    assert_eq!(store.news_for_owner("home").await?, [], "its agent gets it");
    world.desk.drop(&world.task).await?;
    let news = store.news_for_owner("home").await?;
    assert_eq!(news.len(), 1);
    assert_eq!(news[0].after_task.map(|(many, _)| many), Some(1));
    Ok(())
}

/// B13, B14 and B15
#[tokio::test]
async fn a_new_version_waits_for_the_end_of_the_old_request_and_counts_anew() -> Result<()> {
    let world = World::by_itself().await?;
    let old = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Running, None).await?;
    world.version.set(2);
    assert_eq!(world.holds(MERGE).await?, NotNow::Unsure);
    world.run_of(1, JOB, "1", PartState::Failed, None);
    world.look().await?;
    assert_eq!(
        world.request(&old).await?.stopped,
        Some(Stopped::NewVersion)
    );
    // The fields are the same as before, and it asks all the same, without any pause.
    let new = world.asks(MERGE).await?.expect("it is another version");
    assert_eq!(world.told().await?, []);
    // What is seen at the new version says nothing about the old one, and the other way around.
    world.run_of(1, JOB, "9", PartState::Failed, Some("action_required"));
    world.look().await?;
    assert_eq!(world.is(&new).await?, State::Asked);
    for run in ["2", "3", "4"] {
        world.job(run, PartState::Failed, None).await?;
        world.wait(45);
        world.asks(MERGE).await?;
    }
    let asked = world.all().await?;
    assert_eq!(
        asked.len(),
        4,
        "one for the first commit, three for the second"
    );

    // It is merged although another commit came meanwhile. Both the action and the news say so.
    let world = World::by_itself().await?;
    let old = world.asks(MERGE).await?.unwrap();
    world.version.set(2);
    world.state.set("merged");
    world.look().await?;
    assert_eq!(world.is(&old).await?, State::Happened);
    let one = world.desk.store.action("home", &old).await?.unwrap();
    assert_eq!((&*one.version, one.after.as_deref()), ("c1", Some("c2")));
    let news = world.news().await?;
    assert_eq!(news[0].version, "c2");
    let (said, _) = news[0].request.clone().unwrap();
    assert_eq!(said.asked_for.as_deref(), Some("c1"));
    Ok(())
}

/// B16
#[tokio::test]
async fn a_run_from_before_counts_for_nothing_and_a_newer_one_decides() -> Result<()> {
    let world = World::by_itself().await?;
    world.run(JOB, "old", PartState::Failed, None);
    world.run(JOB, "older", PartState::Running, None);
    // Somebody else started that one, so nobody could tell the two apart.
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::AtWork));
    let refused = world.taps(MERGE, None).await?;
    let link = Some("https://ci.test/older".to_owned());
    assert_eq!(refused, Tapped::Refused(Refusal::AtWork(link)));
    world.run(JOB, "older", PartState::Passed, None);
    let id = world.asks(MERGE).await?.unwrap();
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Asked);
    world.run(JOB, "new", PartState::Failed, None);
    world.run(JOB, "newer", PartState::Running, None);
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Running);
    Ok(())
}

/// B17: a stop at each point, as far as the store knows of it.
#[tokio::test]
async fn a_crash_never_makes_a_second_ask_for_one_try() -> Result<()> {
    // Before final permission nothing left. The next attempt is still the first.
    let world = World::can_send().await?;
    let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
        panic!("it is ready");
    };
    let store = &world.desk.store;
    store.cut_off_actions("home", "It was cut off.", 2).await?;
    let cancelled = store.action("home", &id).await?.unwrap();
    assert_eq!(cancelled.state, ActionState::Refused);
    assert!(cancelled.request.is_none());
    assert!(world.needs_owner().await?.is_empty());
    assert!(world.asks(MERGE).await?.is_some());
    let tried = world
        .all()
        .await?
        .into_iter()
        .filter(|one| one.request.is_some());
    assert_eq!(tried.count(), 1);

    // After final permission, before its program answered. The owner decides.
    let world = World::can_send().await?;
    let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
        panic!("it is ready");
    };
    let store = &world.desk.store;
    world.permit_merge(&id).await?;
    store.cut_off_actions("home", "It was cut off.", 2).await?;
    world.wait(1000);
    assert_eq!(world.holds(MERGE).await?, NotNow::Unsure);
    assert_eq!(world.needs_owner().await?, [&*id]);
    // The trace says that it asked. The run that began meanwhile counts for it.
    world.run(JOB, "1", PartState::Failed, Some("timed_out"));
    world.ends(&id, ActionState::Asked).await?;
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Failed);
    world.wait(5);

    // After it failed, and right in the next try. What is stored goes on.
    let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
        panic!("its next try is due");
    };
    world.permit_merge(&id).await?;
    store.cut_off_actions("home", "It was cut off.", 2).await?;
    // The source knows that nothing was asked, so that is a try that failed.
    world.ends(&id, ActionState::DidNot).await?;
    world.wait(15);
    assert!(world.asks(MERGE).await?.is_some());
    assert_eq!(world.all().await?.len(), 3);
    Ok(())
}

/// B18 and B19
#[tokio::test]
async fn no_answer_is_no_failure_and_a_later_one_still_counts() -> Result<()> {
    // Orchard was off until long after the deadline, and it happened meanwhile.
    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.wait(500);
    world.run(JOB, "1", PartState::Passed, None);
    world.state.set("closed");
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Happened);

    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.wait(59);
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Asked);
    world.wait(1);
    world.look().await?;
    let request = world.request(&id).await?;
    assert_eq!(
        (request.state, request.why),
        (Some(State::NoAnswer), Some(Why::Silent))
    );
    for _ in 0..3 {
        world.wait(100);
        assert_eq!(world.holds(MERGE).await?, NotNow::Unsure);
    }
    assert_eq!(world.told().await?, [told(NO_ANSWER, Some("silent"))]);
    assert_eq!(world.needs_owner().await?, [&*id]);
    let refused = world.taps(MERGE, None).await?;
    assert_eq!(refused, Tapped::Refused(Refusal::StillUnsure));
    world.job("1", PartState::Failed, None).await?;
    let request = world.request(&id).await?;
    assert_eq!(request.state, Some(State::Failed));
    assert!(request.next_at.is_some(), "a later answer is one");

    // The owner tries it again, or says how it went.
    let world = World::by_itself().await?;
    let first = world.asks(MERGE).await?.unwrap();
    world.wait(60);
    world.look().await?;
    let second = done(world.taps(MERGE, Some(&first)).await?);
    world.ends(&second, ActionState::Asked).await?;
    assert_eq!(world.needs_owner().await?, <[String; 0]>::default());
    world.wait(60);
    world.look().await?;
    let store = &world.desk.store;
    done(
        store
            .settle_action(tap(), &second, true, world.now.get())
            .await?,
    );
    assert_eq!(world.is(&second).await?, State::Happened);
    assert_eq!(world.asks(MERGE).await?, None);

    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.wait(60);
    world.look().await?;
    let store = &world.desk.store;
    done(
        store
            .settle_action(tap(), &id, false, world.now.get())
            .await?,
    );
    assert_eq!(world.request(&id).await?.stopped, Some(Stopped::Settled));
    world.wait(1000);
    assert_eq!(
        world.asks(MERGE).await?,
        None,
        "the owner did not say to go on"
    );
    assert_eq!(world.needs_owner().await?, <[String; 0]>::default());
    Ok(())
}

/// B20 and B30
#[tokio::test]
async fn one_at_a_time_and_a_next_try_needs_what_allowed_it() -> Result<()> {
    let world = World::by_itself().await?;
    let id = world.tapped(MERGE).await?;
    let at = world.request(&id).await?.asked_at.unwrap();
    let refused = world.taps(MERGE, None).await?;
    assert_eq!(refused, Tapped::Refused(Refusal::AlreadyAsked(at)));
    let refused = world.taps(MERGE, Some(&id)).await?;
    assert_eq!(
        refused,
        Tapped::Refused(Refusal::AlreadyAsked(at)),
        "it is not late yet"
    );
    assert_eq!(world.asks(MERGE).await?, None);
    let store = &world.desk.store;
    let now = world.now.get();
    let refused = store.settle_action(tap(), &id, false, now).await?;
    assert_eq!(refused, Tapped::Refused(Refusal::Outdated));

    // The rule would have asked too, so it goes on with what the owner began.
    world.job("1", PartState::Failed, None).await?;
    assert!(world.request(&id).await?.next_at.is_some());
    // The same rule again is another one.
    world
        .rule(MERGE, vec![is(field("checks"), text("passed"))], None)
        .await?;
    world.wait(5);
    assert_eq!(world.asks(MERGE).await?, None);
    assert_eq!(world.request(&id).await?.stopped, Some(Stopped::Rule));

    // It became another one between the look and the ask.
    let world = World::by_itself().await?;
    world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    world.wait(5);
    let look = world.look().await?;
    world
        .rule(MERGE, vec![is(field("checks"), text("passed"))], None)
        .await?;
    let answer = world.begins_after(look, MERGE).await?;
    assert!(matches!(answer, Allowed::No(_)), "{answer:?}");

    let mut world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    world.kind.acts.get_mut(MERGE).unwrap().digest = "another comment".into();
    world.wait(5);
    assert_eq!(world.asks(MERGE).await?, None);
    assert_eq!(world.request(&id).await?.stopped, Some(Stopped::Kind));

    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    world.place.set(Some("github.com/acme/handbook"));
    world.wait(5);
    world.look().await?;
    assert_eq!(world.request(&id).await?.stopped, Some(Stopped::Place));

    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    world.place.set(None);
    world.wait(5);
    assert_eq!(world.asks(MERGE).await?, None);
    assert_eq!(world.request(&id).await?.stopped, Some(Stopped::Place));

    // A place that disappears blocks even the first attempt until it returns.
    let world = World::by_itself().await?;
    let known = world.place.replace(None);
    assert_eq!(world.asks(MERGE).await?, None);
    world.place.set(known);
    assert!(world.asks(MERGE).await?.is_some());

    // Nobody ever knew the place, and now the owner changed the action somewhere.
    let mut world = World::at_place(None).await?;
    world
        .rule(MERGE, vec![is(field("checks"), text("passed"))], None)
        .await?;
    world.look().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    world.kind.acts.get_mut(MERGE).unwrap().may_differ = true;
    world.wait(5);
    assert_eq!(world.asks(MERGE).await?, None);
    assert_eq!(world.request(&id).await?.stopped, Some(Stopped::Place));
    assert_eq!(world.told().await?, [told(FAILED, Some("unknown"))]);

    // Without a rule nothing is tried again, and whoever asked hears of it.
    let world = World::open().await?;
    let id = world.tapped(MERGE).await?;
    world.job("1", PartState::Failed, None).await?;
    assert_eq!(world.request(&id).await?.stopped, Some(Stopped::NoRule));
    assert_eq!(world.told().await?, [told(FAILED, Some("unknown"))]);
    Ok(())
}

/// What an override says has no number that tells one from another.
#[tokio::test]
async fn a_next_try_goes_by_what_the_override_said() -> Result<()> {
    let mut world = World::open().await?;
    let who = |says: &str| {
        Some(ChosenOver {
            choice: Choice {
                who: Who::ByItself,
                conditions: vec![is(field("checks"), text("passed"))],
                input: BTreeMap::new(),
                every_hours: None,
                ready: None,
                again: Some(Again {
                    tries: 2,
                    minutes: 7,
                }),
            },
            says: says.into(),
            by: "drew".into(),
            at: 1,
        })
    };
    world.kind.acts.get_mut(MERGE).unwrap().who = who("Everywhere");
    let first = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    let next = world.request(&first).await?.next_at;
    assert_eq!(next, Some(world.now.get() + 7 * MINUTE));
    world.wait(7);
    let second = world.asks(MERGE).await?.expect("the same words");
    world.job("2", PartState::Failed, None).await?;
    let stopped = world.request(&second).await?.stopped;
    assert_eq!(stopped, Some(Stopped::LastTry));

    let mut world = World::open().await?;
    world.kind.acts.get_mut(MERGE).unwrap().who = who("Everywhere");
    let first = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, None).await?;
    world.kind.acts.get_mut(MERGE).unwrap().who = who("Only in one place");
    world.wait(7);
    assert_eq!(world.asks(MERGE).await?, None);
    assert_eq!(world.request(&first).await?.stopped, Some(Stopped::Rule));
    Ok(())
}

/// B21
#[tokio::test]
async fn nothing_is_tried_again_where_nothing_may_happen() -> Result<()> {
    let failed = async || {
        let world = World::by_itself().await?;
        world.asks(MERGE).await?.unwrap();
        world.job("1", PartState::Failed, None).await?;
        world.wait(5);
        Ok::<_, sqlx::Error>(world)
    };
    let world = failed().await?;
    let store = &world.desk.store;
    let paused = store.pause(tap(), &world.desk.project, 0, Running::MayFinish);
    done(paused.await?);
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::Paused));

    let world = failed().await?;
    world.desk.drop(&world.task).await?;
    assert_eq!(world.holds(MERGE).await?, NotNow::TaskIsOver);

    let world = failed().await?;
    let store = &world.desk.store;
    done(store.unlink(tap(), &world.ids.link, 1, 1).await?);
    assert_eq!(world.asks(MERGE).await?, None);

    let world = failed().await?;
    world.says(MERGE, None).await?;
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::NotTheirs));

    let world = failed().await?;
    sqlx::query("UPDATE artifacts SET in_a_row=10")
        .execute(&world.desk.raw)
        .await?;
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::TooOften));
    Ok(())
}

/// The program runs, so nobody can know yet how it went.
#[tokio::test]
async fn nobody_says_how_it_went_while_it_is_on_its_way() -> Result<()> {
    for happened in [true, false] {
        let world = World::can_send().await?;
        let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
            panic!("it is ready");
        };
        let store = &world.desk.store;
        let settles = async || store.settle_action(tap(), &id, happened, 5).await;
        assert_eq!(settles().await?, Tapped::Refused(Refusal::Outdated));
        world.ends(&id, ActionState::Asked).await?;
        assert_eq!(world.is(&id).await?, State::Asked);

        let world = World::can_send().await?;
        let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
            panic!("it is ready");
        };
        let store = &world.desk.store;
        world.permit_merge(&id).await?;
        store.cut_off_actions("home", "It was cut off.", 2).await?;
        done(store.settle_action(tap(), &id, happened, 5).await?);
        let one = store.action("home", &id).await?.unwrap();
        let (state, request) = match happened {
            true => (ActionState::Asked, State::Happened),
            false => (ActionState::DidNot, State::Failed),
        };
        assert_eq!(
            (one.state, one.request.unwrap().state),
            (state, Some(request))
        );
    }
    Ok(())
}

const GONE: Seen<'static> = Seen::Gone("It is no more.");
const UNREAD: Seen<'static> = Seen::Unknown("The line is dead.", None);

#[tokio::test]
async fn what_nobody_can_read_any_more_has_no_answer_after_its_deadline() -> Result<()> {
    for (seen, patience) in [(GONE, 0), (UNREAD, 60)] {
        let world = World::by_itself().await?;
        let id = world.asks(MERGE).await?.unwrap();
        world.job("1", PartState::Running, None).await?;
        world.wait(59);
        world.look_in_vain(seen).await?;
        assert_eq!(world.is(&id).await?, State::Running);
        world.wait(1);
        world.look_in_vain(seen).await?;
        if patience > 0 {
            // The line can be dead for a moment, such as right after a start.
            assert_eq!(world.is(&id).await?, State::Running);
            world.wait(patience);
        }
        for _ in 0..3 {
            world.look_in_vain(seen).await?;
            world.wait(1);
        }
        let request = world.request(&id).await?;
        assert_eq!(
            (request.state, request.why),
            (Some(State::NoAnswer), Some(Why::Unknown))
        );
        assert_eq!(request.link.as_deref(), Some("https://ci.test/1"));
        assert_eq!(world.told().await?, [told(NO_ANSWER, Some("unknown"))]);
        assert_eq!(world.needs_owner().await?, [&*id]);
        assert_eq!(world.desk.store.next_of_requests("home").await?, []);
        let store = &world.desk.store;
        done(store.settle_action(tap(), &id, false, 5).await?);
        assert_eq!(world.needs_owner().await?, <[String; 0]>::default());
    }
    // It is there again, and it happened.
    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.wait(60);
    world.look_in_vain(GONE).await?;
    assert_eq!(world.is(&id).await?, State::NoAnswer);
    world.state.set("merged");
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Happened);
    Ok(())
}

/// Its last task was unlinked meanwhile. Nothing more is asked for there.
#[tokio::test]
async fn what_waits_for_its_answer_is_looked_at_without_any_task() -> Result<()> {
    let asked = async || {
        let world = World::by_itself().await?;
        let id = world.asks(MERGE).await?.unwrap();
        let store = &world.desk.store;
        done(store.unlink(tap(), &world.ids.link, 1, 1).await?);
        assert_eq!(store.to_look("home", world.now.get()).await?.len(), 1);
        Ok::<_, sqlx::Error>((world, id))
    };
    let (world, id) = asked().await?;
    world.job("1", PartState::Running, None).await?;
    let looks = async |world: &World| {
        let all = world.desk.store.to_look("home", world.now.get()).await?;
        Ok::<_, sqlx::Error>(all.len())
    };
    assert_eq!(looks(&world).await?, 1);
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    let request = world.request(&id).await?;
    assert_eq!(
        (request.next_at, request.stopped),
        (None, Some(Stopped::Rule))
    );
    assert_eq!(looks(&world).await?, 0);
    world.wait(500);
    assert_eq!(world.asks(MERGE).await?, None);

    // A tap is for no task in particular.
    let world = World::open().await?;
    let id = world.tapped(MERGE).await?;
    let store = &world.desk.store;
    done(store.unlink(tap(), &world.ids.link, 1, 1).await?);
    world.wait(60);
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::NoAnswer);
    assert_eq!(looks(&world).await?, 0);
    let open = world.desk.store.open_actions("home").await?;
    let of: Vec<_> = open.iter().map(|one| one.for_task.as_deref()).collect();
    assert_eq!(of, [Some(&*world.task)], "it still stands at that task");
    Ok(())
}

/// The owner named it only as a proof, and not as the part of the request.
#[tokio::test]
async fn a_part_that_is_only_a_proof_counts_like_any_other() -> Result<()> {
    type Named = fn(&mut Later) -> &mut Vec<Condition>;
    let named: [(Named, &str); 2] = [
        (|later| &mut later.happened, "passed"),
        (|later| &mut later.failed, "failed"),
    ];
    for (list, state) in named {
        let mut world = World::open().await?;
        let act = world.kind.acts.get_mut(MERGE).unwrap();
        let later = &mut act.later.as_mut().unwrap().later;
        *later = Later {
            part: None,
            also: vec![],
            happened: vec![is(field("state"), text("closed"))],
            ..later.clone()
        };
        list(later).push(is(part(DEPLOY), text(state)));
        world
            .rule(MERGE, vec![is(field("checks"), text("passed"))], None)
            .await?;
        world.run(DEPLOY, "1", PartState::Running, None);
        assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::AtWork));
        let link = Some("https://ci.test/1".to_owned());
        let refused = world.taps(MERGE, None).await?;
        assert_eq!(refused, Tapped::Refused(Refusal::AtWork(link)));

        // An old run that nobody saw would count for this request.
        world.run(DEPLOY, "1", PartState::Passed, None);
        world.unasked.set(DEPLOY);
        assert_eq!(world.holds(MERGE).await?, NotNow::Held(Held::Unknown));
        let refused = world.taps(MERGE, None).await?;
        assert_eq!(refused, Tapped::Refused(Refusal::PartsUnknown));
        world.unasked.set("");
        assert!(world.asks(MERGE).await?.is_some());
    }
    Ok(())
}

/// The rule holds for the last state and for the old one, and nobody knows what is there now.
#[tokio::test]
async fn an_older_answer_lets_no_rule_act() -> Result<()> {
    let world = World::by_itself().await?;
    let says = |version, changed| {
        world.version.set(version);
        world.changed.set(Some(changed));
    };
    says(2, 20);
    world.look().await?;
    says(1, 19);
    assert_eq!(world.holds(MERGE).await?, NotNow::Unknown);
    says(2, 20);
    assert!(world.asks(MERGE).await?.is_some());
    Ok(())
}

/// A slow copy says for hours that it was closed, as it was before somebody opened it again. That would be a
/// failed merge.
#[tokio::test]
async fn an_older_answer_never_says_how_a_request_went() -> Result<()> {
    for merges in [true, false] {
        let mut world = World::by_itself().await?;
        let merge = world.kind.acts.get_mut(MERGE).unwrap();
        merge.later.as_mut().unwrap().later.failed = vec![is(field("state"), text("closed"))];
        let says = |world: &World, state, changed| {
            world.state.set(state);
            world.changed.set(Some(changed));
        };
        says(&world, "open", 20);
        let id = world.asks(MERGE).await?.unwrap();
        says(&world, "closed", 10);
        for _ in 0..4 {
            world.wait(61);
            world.look().await?;
        }
        let request = world.request(&id).await?;
        assert_eq!(
            (request.state, request.why),
            (Some(State::NoAnswer), Some(Why::Unknown))
        );
        assert_eq!(world.told().await?, [told(NO_ANSWER, Some("unknown"))]);
        let store = &world.desk.store;
        let there = async || store.artifact("home", &world.ids.artifact).await;
        let why = |there: orchard_store::WholeArtifact| there.artifact.why;
        assert!(why(there().await?.unwrap()).is_some());
        if merges {
            says(&world, "merged", 21);
            world.look().await?;
            assert_eq!(world.is(&id).await?, State::Happened);
        } else {
            // Once the owner said it, nothing hangs on it, and its state is taken.
            done(store.settle_action(tap(), &id, false, 5).await?);
            world.look().await?;
            assert_eq!(why(there().await?.unwrap()), None);
        }
    }
    Ok(())
}

#[tokio::test]
async fn an_old_success_never_answers_for_a_failed_request() -> Result<()> {
    for failure in ["retry", "real", "refused", "previous version"] {
        let world = World::open().await?;
        let again = (failure == "previous version").then_some(Again {
            tries: 1,
            minutes: 1,
        });
        world
            .rule(MERGE, vec![is(field("checks"), text("passed"))], again)
            .await?;
        world.changed.set(Some(20));
        let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
            panic!("it is ready");
        };
        if failure == "refused" {
            world.ends(&id, ActionState::Refused).await?;
        } else {
            world.ends(&id, ActionState::Asked).await?;
            let reason = if failure == "real" {
                "action_required"
            } else {
                "timed_out"
            };
            world.job("1", PartState::Failed, Some(reason)).await?;
        }
        let store = &world.desk.store;
        let failed = async || {
            let one = store.action("home", &id).await?.unwrap();
            let expected = if failure == "refused" {
                ActionState::Refused
            } else {
                ActionState::Asked
            };
            assert_eq!(one.state, expected);
            assert_eq!(one.request.unwrap().state, Some(State::Failed), "{failure}");
            Ok::<_, sqlx::Error>(())
        };
        if failure == "previous version" {
            assert_eq!(world.needs_owner().await?, [&*id]);
            world.version.set(2);
            world.changed.set(Some(21));
            world.look().await?;
            assert!(world.needs_owner().await?.is_empty());
        }
        let before = world.told().await?;
        world.changed.set(Some(10));
        world.state.set("merged");
        let mut elapsed = 0;
        for minutes in [0, 59, 1, 1] {
            world.wait(minutes);
            elapsed += minutes;
            world.look().await?;
            failed().await?;
            if failure == "previous version" && elapsed < 60 {
                assert!(world.needs_owner().await?.is_empty());
            }
        }
        assert_eq!(world.needs_owner().await?, [&*id]);
        let news = world.told().await?;
        assert_eq!(news.len(), 1);
        if before.is_empty() {
            assert_eq!(news, [told(FAILED, Some("last_try"))]);
        } else {
            assert_eq!(news, before);
        }
        let why = async || {
            let there = store.artifact("home", &world.ids.artifact).await?;
            Ok::<_, sqlx::Error>(there.unwrap().artifact.why)
        };
        assert_eq!(why().await?.as_deref(), Some(orchard_store::OLDER));
        done(
            store
                .settle_action(tap(), &id, false, world.now.get())
                .await?,
        );
        world.look().await?;
        assert_eq!(why().await?, None);
        failed().await?;
        assert_eq!(world.told().await?, news);
        assert!(world.needs_owner().await?.is_empty());
    }
    Ok(())
}

/// Another version is there only in the old state, so the count does not begin anew. The owner hears of it
/// and decides.
#[tokio::test]
async fn a_try_that_an_older_state_ends_is_no_secret() -> Result<()> {
    let world = World::by_itself().await?;
    let says = |version, changed| {
        world.version.set(version);
        world.changed.set(Some(changed));
    };
    says(2, 20);
    let id = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    assert!(world.request(&id).await?.next_at.is_some());
    says(1, 10);
    world.look().await?;
    world.wait(59);
    world.look().await?;
    assert!(world.request(&id).await?.next_at.is_some());
    assert_eq!(world.told().await?, []);
    world.wait(1);
    world.look().await?;
    let request = world.request(&id).await?;
    assert_eq!(
        (request.next_at, request.stopped),
        (None, Some(Stopped::LastTry))
    );
    assert_eq!(world.told().await?, [told(FAILED, Some("last_try"))]);
    says(2, 20);
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::NoMoreTries));
    assert_eq!(world.needs_owner().await?, [&*id]);
    assert_eq!(world.told().await?.len(), 1);
    Ok(())
}

/// A job ran, and at the deadline nobody could tell what became of it.
#[tokio::test]
async fn the_last_known_run_stays_when_the_source_cannot_tell() -> Result<()> {
    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Running, None).await?;
    world.runs.replace(None);
    world.look().await?;
    let known = |request: AskedView| (request.state, request.why, request.link);
    let link = || Some("https://ci.test/1".to_owned());
    let now = known(world.request(&id).await?);
    assert_eq!(now, (Some(State::Running), None, link()));
    world.wait(60);
    world.look().await?;
    let now = known(world.request(&id).await?);
    assert_eq!(now, (Some(State::NoAnswer), Some(Why::Unknown), link()));
    assert_eq!(world.told().await?, [told(NO_ANSWER, Some("unknown"))]);
    Ok(())
}

/// Whatever is in the way of a next try, whoever asked hears of it once.
#[tokio::test]
async fn a_next_try_never_waits_without_a_word() -> Result<()> {
    let failed = async || {
        let world = World::by_itself().await?;
        world.asks(MERGE).await?.unwrap();
        world.job("1", PartState::Failed, Some("timed_out")).await?;
        world.wait(5);
        Ok::<_, sqlx::Error>(world)
    };
    type InTheWay = fn(&World);
    let at_work: InTheWay = |world| world.run(JOB, "theirs", PartState::Running, None);
    let unknown: InTheWay = |world| drop(world.runs.replace(None));
    let ways = [
        (at_work, NotNow::Rule(No::AtWork)),
        (unknown, NotNow::Held(Held::Unknown)),
    ];
    for (happens, why) in ways {
        let world = failed().await?;
        happens(&world);
        assert_eq!(world.holds(MERGE).await?, why);
        world.wait(59);
        world.holds(MERGE).await?;
        assert_eq!(world.told().await?, []);
        for _ in 0..3 {
            world.wait(1);
            world.holds(MERGE).await?;
        }
        assert_eq!(world.told().await?, [told(FAILED, Some("waits"))]);
        // It goes on, and all tries are left but one.
        world.runs.replace(Some(vec![]));
        assert!(world.asks(MERGE).await?.is_some());
    }
    let world = failed().await?;
    world.wait(60);
    for _ in 0..2 {
        let look = world.look_in_vain(GONE).await?;
        let why = world.round(look, MERGE).await?;
        assert!(matches!(why, Allowed::No(_)), "{why:?}");
    }
    assert_eq!(world.told().await?, [told(FAILED, Some("waits"))]);
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Drop,
    TakeUp,
    NeverBack,
    Archive,
    Complete,
    EndRule,
}

#[tokio::test]
async fn a_retry_that_rests_keeps_its_time_and_tells_the_other_task_once() -> Result<()> {
    use Change::*;
    for change in [Drop, TakeUp, NeverBack, Archive, Complete, EndRule] {
        for shared in [false, true] {
            for heard in [false, true] {
                retry_after(change, shared, heard).await?;
            }
        }
    }
    Ok(())
}

async fn retry_after(change: Change, shared: bool, heard: bool) -> Result<()> {
    use Change::*;
    let case = format!("{change:?}, shared={shared}, heard={heard}");
    let mut world = World::open().await?;
    let other = if shared {
        let own = world.desk.project.clone();
        if change == Archive {
            world.desk.project = new_project(&world.desk.store).await?;
        }
        let other = world.links_a_second_task().await?;
        world.desk.project = own;
        Some(other)
    } else {
        None
    };
    let (desk, task) = (&world.desk, &world.task);
    let store = &desk.store;
    let choice = Choice {
        who: Who::ByItself,
        conditions: vec![is(field("checks"), text("passed"))],
        input: BTreeMap::new(),
        every_hours: None,
        ready: None,
        again: None,
    };
    let rule = NewRule {
        kind: "pulls",
        action: MERGE,
        place: RulePlace::Task(task),
        choice: Some(&choice),
        says: "As soon as it can",
        digest: &world.kind.acts[MERGE].digest,
        was: 0,
    };
    done(
        store
            .set_rule(tap(), &desk.project, rule, world.now.get())
            .await?,
    );
    let id = world.asks(MERGE).await?.expect("it asked");
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    let at = world.request(&id).await?.next_at.unwrap();
    world.wait(66);
    let before = world.found_for_each_task().await?.remove(0);
    let waits = async || {
        store
            .next_try_waits(
                "home",
                &before,
                &world.ids.artifact,
                Unmet::Passes,
                world.now.get(),
            )
            .await
    };
    if heard {
        assert!(waits().await?, "{case}");
    }
    let mut complete = None;
    match change {
        Complete => {
            desk.accept_all(task).await?;
            desk.merged(task, true).await?;
            complete = Some(desk.completes(task).await?);
            assert_eq!(world.holds(MERGE).await?, NotNow::TaskIsOver, "{case}");
        }
        Archive => desk.goes_to_the_archive().await?,
        EndRule => done(
            store
                .end_rules(
                    tap(),
                    &desk.project,
                    &|_, _| unreachable!(),
                    world.now.get(),
                )
                .await?,
        ),
        _ => {
            desk.drop(task).await?;
        }
    }
    let notices = if change == EndRule {
        if heard {
            assert_eq!(
                world.told().await?,
                [told(FAILED, Some("flaky")), told(FAILED, Some("waits"))],
                "{case}"
            );
        }
        1 + usize::from(heard)
    } else {
        usize::from(heard || shared)
    };
    assert_eq!(world.told().await?.len(), notices, "{case}");
    assert!(!waits().await?, "old reading, {case}");
    if let Some(other) = &other {
        let news = store.news_of_task("home", other).await?;
        let heard = news[0]
            .waiting
            .iter()
            .filter(|one| one.event == FAILED)
            .count();
        assert_eq!(heard, notices, "{case}");
    }
    if !heard && change != EndRule {
        assert!(store.news_for_owner("home").await?.is_empty(), "{case}");
    }
    if change == NeverBack {
        if let Some(other) = &other {
            // The other task still needs the source. Looking again cannot resume this retry.
            let again = world.now.get() + 2 * MINUTE;
            world
                .look_in_vain(Seen::Unknown("Busy", Some(again)))
                .await?;
            let looks = store.to_look("home", world.now.get()).await?;
            assert_eq!(looks.len(), 1, "{case}");
            assert_eq!(looks[0].id, world.ids.artifact, "{case}");
            assert!(!looks[0].due(MINUTE, again - 1, None), "{case}");
            assert!(looks[0].due(MINUTE, again, None), "{case}");
            world.wait(2);
            assert_eq!(world.asks(MERGE).await?, None, "{case}");
            assert!(world.request(&id).await?.retry_waits, "{case}");
            assert_eq!(store.next_of_requests("home").await?, [], "{case}");
            desk.accept_all(other).await?;
            desk.merged(other, true).await?;
        }
        world.wait(60 * 24 * 10);
        assert!(store.to_look("home", i64::MAX).await?.is_empty(), "{case}");
    }
    for _ in 0..2 {
        world.look().await?;
        let shown = world.request(&id).await?;
        assert_eq!(shown.next_at, None, "{case}");
        assert_eq!(shown.retry_waits, change != EndRule, "{case}");
        assert_eq!(
            shown.stopped,
            (change == EndRule).then_some(Stopped::Rule),
            "{case}"
        );
        assert_eq!(store.next_of_requests("home").await?, [], "{case}");
        assert_eq!(world.told().await?.len(), notices, "{case}");
        let saved: Option<i64> =
            sqlx::query_scalar("SELECT next_at FROM action_requests WHERE action=?")
                .bind(&id)
                .fetch_one(&desk.raw)
                .await?;
        assert_eq!(saved, (change != EndRule).then_some(at), "{case}");
    }
    match change {
        TakeUp => desk.take_up(task).await?,
        Complete => {
            let (it, version) = complete.unwrap();
            done(store.open_initiative(tap(), &it, version).await?);
        }
        Archive => desk.comes_back().await?,
        _ => return Ok(()),
    }
    assert_eq!(world.request(&id).await?.next_at, Some(at), "{case}");
    assert_eq!(world.asks(MERGE).await?, None, "{case}");
    assert_eq!(world.asks(MERGE).await?, None, "{case}");
    assert_eq!(world.told().await?, [told(FAILED, Some("waits"))], "{case}");
    if change == TakeUp {
        world.checks.set("failed");
        for _ in 0..2 {
            assert_eq!(world.asks(MERGE).await?, None, "{case}");
        }
        assert_eq!(
            world.told().await?,
            [told(FAILED, Some("real")), told(FAILED, Some("waits"))],
            "{case}"
        );
        let end = world.news().await?[0].id;
        for link in std::iter::once(task).chain(other.as_ref()) {
            let news = store.news_of_task("home", link).await?;
            assert_eq!(
                news[0].waiting.iter().filter(|one| one.id == end).count(),
                1,
                "{case}, task {link}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_waiting_notice_never_hides_how_the_request_ends() -> Result<()> {
    for restart in [false, true] {
        for works in [false, true] {
            let mut world = World::by_itself().await?;
            let id = world.asks(MERGE).await?.unwrap();
            world.job("1", PartState::Failed, Some("timed_out")).await?;
            world.wait(66);
            let here = world.found_for_each_task().await?.remove(0);
            for first in [true, false] {
                if !first && restart {
                    world.desk.restart().await?;
                }
                let sent = world
                    .desk
                    .store
                    .next_try_waits(
                        "home",
                        &here,
                        &world.ids.artifact,
                        Unmet::Passes,
                        world.now.get(),
                    )
                    .await?;
                assert_eq!(sent, first);
                assert_eq!(world.told().await?, [told(FAILED, Some("waits"))]);
            }
            let end = if works {
                world.state.set("merged");
                world.look().await?;
                assert_eq!(world.is(&id).await?, State::Happened);
                told(HAPPENED, None)
            } else {
                world.checks.set("failed");
                assert_eq!(world.asks(MERGE).await?, None);
                assert_eq!(world.request(&id).await?.stopped, Some(Stopped::Condition));
                told(FAILED, Some("real"))
            };
            world.look().await?;
            assert_eq!(world.told().await?, [end, told(FAILED, Some("waits"))]);
            let news = world.desk.store.news_of_task("home", &world.task).await?;
            for notice in world.news().await?.iter().filter(|one| one.event == FAILED) {
                assert_eq!(
                    news[0]
                        .waiting
                        .iter()
                        .filter(|one| one.id == notice.id)
                        .count(),
                    1
                );
            }
        }
    }
    Ok(())
}

/// Two tasks share the artifact and the rule, and each finds the same failed test at the same moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_real_failure_is_told_once_however_many_tasks_find_it() -> Result<()> {
    for _ in 0..12 {
        let world = World::by_itself().await?;
        world.links_a_second_task().await?;
        let id = world.asks(MERGE).await?.unwrap();
        world.job("1", PartState::Failed, Some("timed_out")).await?;
        world.checks.set("failed");
        world.wait(5);
        world.look().await?;
        let together = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        let mut all = tokio::task::JoinSet::new();
        let found = world.found_for_each_task().await?;
        assert_eq!(found.len(), 2);
        for here in found {
            let store = Store::open(&world.desk.file).await?;
            let (together, now) = (together.clone(), world.now.get());
            let artifact = world.ids.artifact.clone();
            all.spawn(async move {
                together.wait().await;
                (store.next_try_waits("home", &here, &artifact, Unmet::Real, now)).await
            });
        }
        let mut told_it = 0;
        while let Some(one) = all.join_next().await {
            told_it += usize::from(one.expect("it ended")?);
        }
        assert_eq!(told_it, 1);
        assert_eq!(world.told().await?, [told(FAILED, Some("real"))]);
        let stopped = world.request(&id).await?.stopped;
        assert_eq!(stopped, Some(Stopped::Condition));
    }
    Ok(())
}

#[tokio::test]
async fn a_late_word_about_a_request_never_ends_the_one_that_took_its_place() -> Result<()> {
    let world = World::by_itself().await?;
    let first = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    world.checks.set("failed");
    world.wait(5);
    world.look().await?;
    let late = world.found_for_each_task().await?.remove(0);
    assert_eq!(late.next_try.as_ref(), Some(&first));

    // Before that word is written, the test passes, the next try goes and fails, and all looks as before.
    world.checks.set("passed");
    let second = world.asks(MERGE).await?.expect("its next try");
    world.job("2", PartState::Failed, Some("timed_out")).await?;
    world.checks.set("failed");
    world.wait(15);
    world.look().await?;
    let (store, now) = (&world.desk.store, world.now.get());
    let artifact = &world.ids.artifact;
    for why in [Unmet::Real, Unmet::Passes] {
        assert!(!(store.next_try_waits("home", &late, artifact, why, now)).await?);
    }
    let request = world.request(&second).await?;
    assert_eq!((request.stopped, request.next_at.is_some()), (None, true));
    assert_eq!(world.told().await?, []);

    let now_found = world.found_for_each_task().await?.remove(0);
    assert_eq!(now_found.next_try, Some(second));
    assert!((store.next_try_waits("home", &now_found, artifact, Unmet::Real, now)).await?);
    assert_eq!(world.told().await?, [told(FAILED, Some("real"))]);
    Ok(())
}

/// A run of somebody else only holds it up, and the failed test is the end of it.
#[tokio::test]
async fn a_failed_test_ends_the_tries_also_while_something_else_is_at_work() -> Result<()> {
    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    world.run(JOB, "theirs", PartState::Running, None);
    world.checks.set("failed");
    world.wait(5);
    assert_eq!(world.holds(MERGE).await?, NotNow::Rule(No::Condition(0)));
    let stopped = world.request(&id).await?.stopped;
    assert_eq!(stopped, Some(Stopped::Condition));
    assert_eq!(world.told().await?, [told(FAILED, Some("real"))]);
    Ok(())
}

/// B20: a tap, a second window and a rule, each at the same moment as the others.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_comes_at_the_same_moment_only_one_asks() -> Result<()> {
    for _ in 0..12 {
        let world = World::by_itself().await?;
        let look = world.look().await?;
        let there = world
            .desk
            .store
            .artifact("home", &world.ids.artifact)
            .await?;
        let there = std::sync::Arc::new(there.unwrap().artifact);
        let (kind, task) = (world.kind.clone(), world.task.clone());
        let together = std::sync::Arc::new(tokio::sync::Barrier::new(4));
        let mut all = tokio::task::JoinSet::new();
        for who in 0..4 {
            // Each window and the rule have a connection of their own.
            let store = Store::open(&world.desk.file).await?;
            let (kind, task) = (kind.clone(), task.clone());
            let (there, together) = (there.clone(), together.clone());
            let now = world.now.get();
            all.spawn(async move {
                let operation = outside::request();
                together.wait().await;
                if who < 2 {
                    let wanted = ByRule {
                        look,
                        what: ToActFor {
                            artifact: &there.id,
                            action: MERGE,
                            task: &task,
                            draft: None,
                        },
                        kind: &kind,
                        operation: &operation,
                        words: &|given, _| Ok((given.clone(), words(MERGE))),
                    };
                    let said = store.begin_by_rule("home", wanted, now).await?;
                    return Ok::<_, sqlx::Error>(match said {
                        Allowed::Now { .. } => true,
                        Allowed::No(why) => {
                            assert_eq!(why, NotNow::Unsure);
                            false
                        }
                    });
                }
                let new = NewAction {
                    artifact: &there.id,
                    action: MERGE,
                    runs: MERGE,
                    given: &Values::new(),
                    input: &Values::new(),
                    version: &there.version,
                    reading: there.reading,
                    shown: &kind.acts[MERGE].digest,
                    kind: &kind,
                    words: &words(MERGE),
                    operation: &operation,
                    proposal: None,
                    again_of: None,
                    names: &[],
                    places: &[],
                    tasks: &[],
                    retry_of: None,
                };
                Ok(match store.begin_action(tap(), new, now).await? {
                    Tapped::Done(_) => true,
                    refused => {
                        assert_eq!(refused, Tapped::Refused(Refusal::StillUnsure));
                        false
                    }
                })
            });
        }
        let mut began = 0;
        while let Some(one) = all.join_next().await {
            began += usize::from(one.expect("it ended")?);
        }
        assert_eq!(began, 1);
        assert_eq!(world.all().await?.len(), 1);
    }
    Ok(())
}

/// GitHub merges at once where nothing waits in line, so there is nothing to follow.
#[tokio::test]
async fn what_was_done_at_once_is_no_request() -> Result<()> {
    let world = World::by_itself().await?;
    let id = done(world.taps(MERGE, None).await?);
    world.ends(&id, ActionState::Did).await?;
    let all = world.all().await?;
    assert_eq!((all[0].state, &all[0].request), (ActionState::Did, &None));
    assert_eq!(
        world
            .desk
            .store
            .to_follow("home", &world.ids.artifact)
            .await?,
        []
    );
    Ok(())
}

/// B22: what only does things is not repeated, whatever came of it.
#[tokio::test]
async fn an_action_without_an_outcome_to_come_stays_once_for_each_version() -> Result<()> {
    let mut world = World::by_itself().await?;
    world.only_does();
    let Allowed::Now { id, .. } = world.begins_after(world.look().await?, MERGE).await? else {
        panic!("it is ready");
    };
    world.ends(&id, ActionState::Refused).await?;
    world.wait(1000);
    let again = world.begins_after(world.look().await?, MERGE).await?;
    assert_eq!(again, Allowed::No(NotNow::Rule(No::Already)));
    Ok(())
}

/// B23
#[tokio::test]
async fn what_the_source_cannot_tell_is_not_missing() -> Result<()> {
    let world = World::open().await?;
    world.allow_jobs().await?;
    world
        .rule(CI, vec![is(part(E2E), text("missing"))], None)
        .await?;
    world.runs.replace(None);
    assert_eq!(world.holds(CI).await?, NotNow::Rule(No::Condition(0)));
    let refused = world.taps(CI, None).await?;
    assert_eq!(refused, Tapped::Refused(Refusal::PartsUnknown));
    world.runs.replace(Some(vec![]));
    let id = world.asks(CI).await?.expect("it is missing");
    world.run(E2E, "1", PartState::Running, None);
    world.look().await?;
    // One look that cannot tell changes nothing about what is known.
    let runs = world.runs.replace(None);
    world.look().await?;
    assert_eq!(world.is(&id).await?, State::Running);
    world.runs.replace(runs);
    Ok(())
}

/// B27: the source itself says no at once.
#[tokio::test]
async fn a_definite_no_is_a_try_that_failed_and_an_unsure_one_is_none() -> Result<()> {
    let world = World::by_itself().await?;
    let refused = async || {
        let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
            return Ok::<_, sqlx::Error>(None);
        };
        world.ends(&id, ActionState::Refused).await?;
        world.wait(200);
        Ok(Some(id))
    };
    for _ in 0..3 {
        assert!(refused().await?.is_some());
    }
    assert_eq!(refused().await?, None);
    assert_eq!(world.told().await?, [told(FAILED, Some("last_try"))]);
    assert_eq!(world.needs_owner().await?.len(), 1);

    let world = World::by_itself().await?;
    let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
        panic!("it is ready");
    };
    world.ends(&id, ActionState::Unsure).await?;
    world.wait(1000);
    assert_eq!(world.holds(MERGE).await?, NotNow::Unsure);
    Ok(())
}

/// B29: a commit in between would be merged, or lost.
#[tokio::test]
async fn a_later_commit_and_a_merge_that_was_asked_for_wait_for_each_other() -> Result<()> {
    let world = World::open().await?;
    let result = world.desk.accept_all(&world.task).await?;
    let (store, task) = (&world.desk.store, &*world.task);
    let goes_to = UpstreamView {
        host: "github.com".into(),
        repository: "acme/site".into(),
        branch: "main".into(),
        opens: None,
    };
    let set = store.set_upstream(tap(), &world.desk.project, Some(&goes_to), None);
    done(set.await?);
    let files: String = sqlx::query_scalar("SELECT files FROM task_results")
        .fetch_one(&world.desk.raw)
        .await?;
    let new = NewSending {
        result,
        host: "github.com".into(),
        repository: "acme/site".into(),
        public: false,
        internal: false,
        base: "main".into(),
        branch: "orchard/x".into(),
        parent: "base".into(),
        files,
        author: "Kim <kim@example.com>".into(),
        title: "New menu".into(),
        request_title: None,
        text: String::new(),
        credit: String::new(),
        at: 1,
        commit: "sent".into(),
        onto: None,
        joined: None,
        stands_on: None,
        draft: false,
        chose: None,
        opens: None,
        shown: None,
        confirms: None,
        operation: String::new(),
    };
    let sent = done(store.send(tap(), task, &new, (None, None)).await?);
    // As if this opened the pull request, and the next one is a commit on top.
    let half = "UPDATE sendings SET state='half', onto=12, branch_there='no', request_there='no'";
    sqlx::query(half).execute(&world.desk.raw).await?;
    let sends = async || {
        let said = store.send_on(tap(), task, (&sent.id, 1)).await?;
        Ok::<_, sqlx::Error>(said)
    };
    let ci = world.tapped(CI).await?;
    let asked = world.tapped(MERGE).await?;
    assert_eq!(sends().await?, Tapped::Refused(Refusal::AskedFor));
    world.wait(60);
    world.look().await?;
    assert_eq!(world.is(&asked).await?, State::NoAnswer);
    assert_eq!(sends().await?, Tapped::Refused(Refusal::AskedFor));
    done(store.settle_action(tap(), &asked, false, 1).await?);
    // Only the other one is open, and this commit may be its repair.
    assert_eq!(world.is(&ci).await?, State::NoAnswer);
    done(sends().await?);
    world.look().await?;
    assert_eq!(
        world.taps(MERGE, None).await?,
        Tapped::Refused(Refusal::BeingSent)
    );
    Ok(())
}

/// Nobody waits for a task that is done, but what was asked for there still has an end.
#[tokio::test]
async fn orchard_goes_on_looking_until_what_was_asked_for_has_an_end() -> Result<()> {
    let world = World::by_itself().await?;
    let id = world.asks(MERGE).await?.unwrap();
    world.desk.accept_all(&world.task).await?;
    world.desk.merged(&world.task, true).await?;
    let store = &world.desk.store;
    let long_after = 1000 * 24 * 60 * MINUTE;
    let looks = async || Ok::<_, sqlx::Error>(store.to_look("home", long_after).await?.len());
    assert_eq!(looks().await?, 1);
    // Also not when its project is archived before that.
    for archive in [
        "INSERT INTO pauses(space,project,at,by) SELECT space,id,1,'drew' FROM projects",
        "INSERT INTO archives(pause) SELECT max(number) FROM pauses",
    ] {
        sqlx::query(archive).execute(&world.desk.raw).await?;
    }
    assert_eq!(looks().await?, 1);
    let back = "UPDATE archives SET back_at=2, back_by='drew'";
    sqlx::query(back).execute(&world.desk.raw).await?;
    let until = world.request(&id).await?.until.unwrap();
    let next = store.next_of_requests("home").await?;
    assert_eq!(next, [(world.ids.artifact.clone(), until)]);
    world.job("1", PartState::Failed, None).await?;
    let next = store.next_of_requests("home").await?;
    assert_eq!(
        next,
        [(world.ids.artifact.clone(), world.now.get() + 5 * MINUTE)]
    );
    assert_eq!(looks().await?, 1);
    world.state.set("merged");
    world.look().await?;
    assert_eq!(
        world.is(&id).await?,
        State::Happened,
        "somebody else did it"
    );
    assert_eq!(store.next_of_requests("home").await?, []);
    assert_eq!(looks().await?, 0);
    Ok(())
}

/// Not a case of its own. The next one runs it as a program that dies in the middle.
#[tokio::test]
#[ignore = "the next case runs it"]
async fn opens_what_it_is_given() -> Result<()> {
    if let Some(file) = std::env::var_os("ORCHARD_OPENS") {
        Store::open(std::path::Path::new(&file))
            .await?
            .close()
            .await;
    }
    Ok(())
}

#[tokio::test]
async fn data_from_before_keeps_everything_or_stays_as_it_was() -> Result<()> {
    upgrade_from(41, include_str!("from-41.sql")).await?;
    upgrade_from(42, include_str!("from-42.sql")).await
}

/// Each table with the names of its columns, however they are ordered.
async fn columns(file: &std::path::Path) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut one = SqliteConnectOptions::new().filename(file).connect().await?;
    let all = "SELECT m.name, c.name FROM sqlite_master m, pragma_table_info(m.name) c
        WHERE m.type IN ('table', 'view')";
    let all: Vec<(String, String)> = sqlx::query_as(all).fetch_all(&mut one).await?;
    let mut tables = BTreeMap::<_, BTreeSet<_>>::new();
    for (table, column) in all {
        tables.entry(table).or_default().insert(column);
    }
    Ok(tables)
}

/// What an older table has, as it is in `file`.
async fn rows(file: &std::path::Path, table: &str, of: &BTreeSet<String>) -> Result<Vec<String>> {
    let mut one = SqliteConnectOptions::new().filename(file).connect().await?;
    let of: Vec<_> = of.iter().map(|name| format!("\"{name}\"")).collect();
    let all = format!(
        "SELECT json_array({}) FROM \"{table}\" ORDER BY 1",
        of.join(",")
    );
    sqlx::query_scalar(&all).fetch_all(&mut one).await
}

/// `dump` is what the program with the data of that number wrote.
async fn upgrade_from(version: i64, dump: &str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let [older, file, fresh] = ["older", "file", "fresh"].map(|name| dir.path().join(name));
    let options = SqliteConnectOptions::new().create_if_missing(true);
    for file in [&older, &file] {
        let mut one = options.clone().filename(file).connect().await?;
        sqlx::raw_sql(dump).execute(&mut one).await?;
        one.close().await?;
    }
    for file in [&file, &fresh] {
        Store::open(file).await?.close().await;
    }
    assert_eq!(columns(&file).await?, columns(&fresh).await?, "{version}");
    for (table, columns) in columns(&older).await? {
        // A view that went with the plugins. The rows that it read are compared like all others.
        if table == "risks" {
            continue;
        }
        let [was, is] = [&older, &file].map(|file| rows(file, &table, &columns));
        assert_eq!(is.await?, was.await?, "{version}, {table}");
    }
    let (old, new) = (whole(&older).await?, whole(&file).await?);
    assert_eq!((old.0, old.1["artifact_actions"].len()), (version, 3));

    let steps = [
        ("artifact_actions renamed", false),
        ("artifact_actions made", false),
        ("artifact_actions copied", false),
        ("artifact_actions dropped", false),
        ("artifact_actions checked", false),
        ("upgraded", false),
        ("committed", true),
    ];
    for (step, is_over) in steps {
        let copy = dir.path().join(step);
        let mut from = SqliteConnectOptions::new()
            .filename(&older)
            .connect()
            .await?;
        sqlx::query("VACUUM INTO ?")
            .bind(copy.to_str())
            .execute(&mut from)
            .await?;
        from.close().await?;
        let died = std::process::Command::new(std::env::current_exe()?)
            .args(["--ignored", "--exact", "opens_what_it_is_given"])
            .env("ORCHARD_OPENS", &copy)
            .env("ORCHARD_DIE_AT", step)
            .output()?;
        assert_eq!(died.status.signal(), Some(9), "{step}: {died:?}");
        if !is_over {
            assert_eq!(whole(&copy).await?, old, "{version}, {step}");
        }
        // The next start does it.
        Store::open(&copy).await?.close().await;
        assert_eq!(whole(&copy).await?, new, "{version}, after {step}");
    }
    Ok(())
}

#[tokio::test]
async fn a_prepared_retry_reports_what_keeps_it_waiting() -> Result<()> {
    let world = World::by_itself().await?;
    world.asks(MERGE).await?.unwrap();
    world.job("1", PartState::Failed, Some("timed_out")).await?;
    world.wait(5);
    world.runs.replace(None);
    for _ in 0..2 {
        let wanted = ByRule {
            look: world.look().await?,
            what: ToActFor {
                artifact: &world.ids.artifact,
                action: MERGE,
                task: &world.task,
                draft: None,
            },
            kind: &world.kind,
            operation: &outside::request(),
            words: &|given, _| Ok((given.clone(), words(MERGE))),
        };
        assert!(
            world
                .desk
                .store
                .prepare_action("home", wanted, world.now.get())
                .await?
                .is_none()
        );
        world.wait(61);
    }
    assert_eq!(world.told().await?, [told(FAILED, Some("waits"))]);
    Ok(())
}

/// Its program was reading when the owner dropped the task, or also took it up again.
#[tokio::test]
async fn a_prepared_action_of_a_dropped_task_never_goes_out() -> Result<()> {
    drops_what_is_prepared(false).await?;
    drops_what_is_prepared(true).await
}

async fn drops_what_is_prepared(taken_up: bool) -> Result<()> {
    let world = World::by_itself().await?;
    let wanted = ByRule {
        look: world.look().await?,
        what: ToActFor {
            artifact: &world.ids.artifact,
            action: MERGE,
            task: &world.task,
            draft: None,
        },
        kind: &world.kind,
        operation: &outside::request(),
        words: &|given, _| Ok((given.clone(), words(MERGE))),
    };
    let (store, now) = (&world.desk.store, world.now.get());
    let plan = store.prepare_action("home", wanted, now).await?.unwrap();
    world.desk.drop(&world.task).await?;
    // What only waits for the owner was never asked for, so nothing but the question stands there.
    let (why, state) = match taken_up {
        true => (
            "The task came back, so your rules ask you first.",
            ActionState::Asks,
        ),
        false => ("The task or its initiative ended.", ActionState::Outdated),
    };
    if taken_up {
        world.desk.take_up(&world.task).await?;
    }
    let said = store.send_prepared("home", &plan, now).await?;
    assert_eq!(said, Err(why));
    let there = store.artifact("home", &world.ids.artifact).await?.unwrap();
    let all: Vec<_> = there.actions.iter().map(|one| one.state).collect();
    assert_eq!(all, [state]);
    Ok(())
}

/// Its program was reading when the owner kept merging for a person. So the merge waits for their tap, with
/// the words that were ready.
#[tokio::test]
async fn a_prepared_action_that_needs_a_person_by_now_waits_for_the_owner() -> Result<()> {
    let world = World::by_itself().await?;
    let wanted = || ByRule {
        look: 0,
        what: ToActFor {
            artifact: &world.ids.artifact,
            action: MERGE,
            task: &world.task,
            draft: None,
        },
        kind: &world.kind,
        operation: "one",
        words: &|given, _| Ok((given.clone(), words(MERGE))),
    };
    let look = world.look().await?;
    let (store, now) = (&world.desk.store, world.now.get());
    let plan = store.prepare_action("home", ByRule { look, ..wanted() }, now);
    let plan = plan.await?.unwrap();
    let kept = store.always_needs_person(tap(), NeedsAt::Space, Action::Merge);
    done(kept.await?);
    let said = store.send_prepared("home", &plan, now).await?;
    assert_eq!(said, Err("You chose that this needs a person here."));
    let there = store.artifact("home", &world.ids.artifact).await?.unwrap();
    let states: Vec<_> = there.actions.iter().map(|one| one.state).collect();
    assert_eq!(states, [ActionState::Asks]);
    // It is asked once, and nothing is prepared for it any more.
    let again = store.prepare_action("home", ByRule { look, ..wanted() }, now);
    assert!(again.await?.is_none());
    Ok(())
}

/// Each history begins with a genuine failed request. All of the obstacles
/// below come after its retry falls due, but before it has permission to leave.
#[tokio::test]
async fn a_cancelled_retry_keeps_its_due_time_and_its_place() -> Result<()> {
    for event in ["hold", "stop", "pause", "draft", "new commit", "last check"] {
        let world = World::can_send().await?;
        let previous = world.asks(MERGE).await?.unwrap();
        world.job("1", PartState::Failed, Some("timed_out")).await?;
        let before = world.request(&previous).await?;
        assert!(before.next_at.is_some(), "{event}");
        assert!(world.asks(MERGE).await?.is_none());
        world.wait(5);
        let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
            panic!("retry: {event}")
        };
        let store = &world.desk.store;
        let artifact = &world.ids.artifact;
        let action = store.action("home", &id).await?.unwrap();
        let operation = action.operation.unwrap();
        match event {
            "hold" => {
                let number = done(store.hold_merge(tap(), artifact).await?);
                done(store.end_hold(tap(), artifact, number).await?);
            }
            "stop" => {
                store
                    .observe_merge(
                        "home",
                        artifact,
                        orchard_store::Observation::Stopped(&id, "Orchard is stopping."),
                    )
                    .await?
            }
            "pause" => {
                sqlx::query("INSERT INTO pauses(space,project,at,by) SELECT 'home',id,1,'Kim' FROM projects").execute(&world.desk.raw).await?;
            }
            "draft" => {
                let mut look = world.reads();
                look.reading
                    .fields
                    .insert("draft".into(), Value::YesNo(true));
                world.look_in_vain(Seen::Reading(&look)).await?;
            }
            "new commit" => {
                world.version.set(2);
                world.look().await?;
            }
            _ => {
                let mut look = world.reads();
                look.reading
                    .fields
                    .insert("reviewed".into(), Value::YesNo(false));
                world.look_in_vain(Seen::Reading(&look)).await?;
            }
        }
        assert!(
            store
                .may_still_merge("home", &id, &operation, &world.kind, None)
                .await?
                .is_err(),
            "{event}"
        );
        let stopped = store.action("home", &id).await?.unwrap();
        assert_eq!(stopped.state, ActionState::Refused, "{event}");
        assert!(stopped.request.is_none(), "{event}");
        if event == "new commit" || event == "draft" {
            continue;
        }
        if event == "pause" {
            sqlx::query("UPDATE pauses SET ended_at=2,ended_by='Kim'")
                .execute(&world.desk.raw)
                .await?;
        }
        world.checks.set("passed");
        world.look().await?;
        let restored = world.request(&previous).await?;
        assert_eq!(restored.next_at, before.next_at, "{event}");
        assert!(!restored.replaced, "{event}");
        let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
            panic!("free to retry: {event}")
        };
        world.permit_merge(&id).await?;
        world.ends(&id, ActionState::Asked).await?;
        assert_eq!(
            world
                .all()
                .await?
                .iter()
                .filter(|one| one.request.is_some())
                .count(),
            2
        );
    }
    Ok(())
}

/// Before the handoff every form of the order sees the same result. After the
/// handoff, Orchard reports what can still happen instead of claiming to undo it.
#[tokio::test]
async fn a_merge_order_only_counts_the_result_of_its_commit() -> Result<()> {
    for how in ["rule", "bot", "retry", "already sent"] {
        for (case, allowed) in [
            ("outside", true),
            ("first", true),
            ("back", false),
            ("same by checks", false),
            ("same by owner", true),
            ("different", true),
        ] {
            let mut world = World::can_send().await?;
            if how == "rule" {
                world.only_does();
            }
            let desk = &world.desk;
            let store = &desk.store;
            let id = &world.ids.artifact;
            let send = async |result: &str, commit: &str| {
                sqlx::query("UPDATE sendings SET later=? WHERE later IS NULL")
                    .bind(result)
                    .execute(&desk.raw)
                    .await?;
                sqlx::query("INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
                    parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,
                    branch_there,request_there,artifact,line)
                    SELECT space,id,?2,id,'github','github.com','acme/site',0,'main','orchard/x','base',
                    files,'Kim','Menu','','',1,'Kim',?3,'opened',12,'open','yes','yes',?4,?2||'-1'
                    FROM results WHERE id=?1")
                    .bind(result).bind(&world.task).bind(commit).bind(id).execute(&desk.raw).await?;
                Ok::<_, sqlx::Error>(())
            };
            if case != "outside" {
                let result = desk.accept_all(&world.task).await?;
                send(&result, "c1").await?;
            }
            if how == "retry" {
                world.asks(MERGE).await?.unwrap();
                world.job("1", PartState::Failed, Some("timed_out")).await?;
                world.wait(5);
            }
            let Allowed::Now { id: op, .. } = world.begins(MERGE).await? else {
                panic!("ready: {how} {case}")
            };
            if how == "already sent" {
                world.permit_merge(&op).await?;
                world.ends(&op, ActionState::Asked).await?;
            }
            if case != "outside" && case != "first" {
                desk.take_back(&world.task).await?;
                if case != "back" {
                    let result = desk.accept_all(&world.task).await?;
                    if case != "same by owner" {
                        sqlx::query("UPDATE result_decisions SET role='checks',permission='beforehand',beforehand=1 WHERE result=?")
                            .bind(&result).execute(&desk.raw).await?;
                    }
                    if case == "different" {
                        send(&result, "c2").await?;
                    }
                }
            }
            let view = store.merge_view("home", id, ("pulls", &world.kind)).await?;
            let same = allowed && case != "different";
            assert_eq!(view.taken_back.is_none(), same, "{how} {case}");
            if how == "already sent" {
                assert!(view.under_way, "{case}");
                assert_eq!(
                    store.action("home", &op).await?.unwrap().state,
                    ActionState::Asked
                );
                continue;
            }
            let operation = store.action("home", &op).await?.unwrap().operation.unwrap();
            let answer = store
                .may_still_merge("home", &op, &operation, &world.kind, None)
                .await?;
            if case == "same by owner" {
                assert_eq!(answer, Err(Merging::REPLACED), "{how}");
                let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
                    panic!("new acceptance: {how}")
                };
                world.permit_merge(&id).await?;
            } else {
                assert_eq!(answer.is_ok(), same, "{how} {case}: {answer:?}");
            }
            if case == "different" {
                world.version.set(2);
                world.look().await?;
                let next = store.merge_view("home", id, ("pulls", &world.kind)).await?;
                assert_eq!(next.taken_back, None);
                let Allowed::Now { id, .. } = world.begins(MERGE).await? else {
                    panic!("new commit: {how}")
                };
                world.permit_merge(&id).await?;
            }
        }
    }
    Ok(())
}

/// A failed order is the only real try. Arbitrary changes on the way to
/// the next permission cannot turn an unsent reservation into another one.
#[tokio::test]
async fn two_hundred_histories_on_the_way_to_a_retry() -> Result<()> {
    #[derive(Debug, Clone, Copy)]
    enum Event {
        Due,
        Retry,
        Commit,
        OtherCard,
        Pause,
        Stop,
        Draft,
        Refuse,
        Hold,
    }
    use Event::*;
    let events = [
        Due, Retry, Commit, OtherCard, Pause, Stop, Draft, Refuse, Hold,
    ];
    let mut seed = 19_u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..200 {
        let mut history = vec![Due, Retry];
        for _ in 0..2 + next(4) {
            let at = next(history.len() + 1);
            history.insert(at, events[next(events.len())]);
        }
        let world = World::can_send().await?;
        let previous = world.asks(MERGE).await?.unwrap();
        world.job("1", PartState::Failed, Some("timed_out")).await?;
        let desk = &world.desk;
        let store = &desk.store;
        let artifact = &world.ids.artifact;
        let mut waiting = None;
        let mut other = None;
        let mut paused = false;
        for event in &history {
            match event {
                Due => world.wait(5),
                Retry if waiting.is_none() => {
                    if let Allowed::Now { id, .. } = world.begins(MERGE).await? {
                        waiting = Some(id);
                    }
                }
                Commit => {
                    world.version.set(world.version.get() + 1);
                    world.look().await?;
                }
                OtherCard if other.is_none() => {
                    let mut new = outside::letter("another", &world.task);
                    new.kind = "pulls";
                    new.link = Some("https://github.com/acme/site/pull/12");
                    other = Some(outside::link(store, "home", new).await?.artifact);
                }
                Pause if !paused => {
                    sqlx::query("INSERT INTO pauses(space,project,at,by) SELECT 'home',id,1,'Kim' FROM projects").execute(&desk.raw).await?;
                    paused = true;
                }
                Stop => {
                    if let Some(id) = waiting.take() {
                        store
                            .observe_merge(
                                "home",
                                artifact,
                                orchard_store::Observation::Stopped(&id, "Orchard is stopping."),
                            )
                            .await?;
                    }
                }
                Draft => {
                    let mut look = world.reads();
                    look.reading
                        .fields
                        .insert("draft".into(), Value::YesNo(true));
                    world.look_in_vain(Seen::Reading(&look)).await?;
                }
                Refuse => {
                    if let Some(id) = waiting.take() {
                        let mut look = world.reads();
                        look.reading
                            .fields
                            .insert("reviewed".into(), Value::YesNo(false));
                        world.look_in_vain(Seen::Reading(&look)).await?;
                        let operation =
                            store.action("home", &id).await?.unwrap().operation.unwrap();
                        assert!(
                            store
                                .may_still_merge("home", &id, &operation, &world.kind, None)
                                .await?
                                .is_err(),
                            "{history:?}"
                        );
                    }
                }
                Hold => {
                    let at = other.as_ref().unwrap_or(artifact);
                    let number = done(store.hold_merge(tap(), at).await?);
                    done(store.end_hold(tap(), at, number).await?);
                    if let Some(id) = waiting.take() {
                        assert_eq!(
                            store.action("home", &id).await?.unwrap().state,
                            ActionState::Refused,
                            "{history:?}"
                        );
                    }
                }
                _ => {}
            }
        }
        store
            .cut_off_actions("home", "Stopped.", world.now.get())
            .await?;
        let tried: Vec<_> = world
            .all()
            .await?
            .into_iter()
            .filter(|one| one.request.is_some())
            .map(|one| one.id)
            .collect();
        assert_eq!(tried, [previous], "{history:?}");
    }
    Ok(())
}

/// A rule may have reserved its turn before the owner or the worker acts.
/// GitHub may already have the head even when its answer has not come back.
mod replacement {
    use super::*;

    #[tokio::test]
    async fn rule() -> Result<()> {
        replacements("rule").await
    }

    #[tokio::test]
    async fn bot() -> Result<()> {
        replacements("bot").await
    }

    #[tokio::test]
    async fn retry() -> Result<()> {
        replacements("retry").await
    }

    #[tokio::test]
    async fn queued() -> Result<()> {
        replacements("queued").await
    }
}

async fn replacements(how: &str) -> Result<()> {
    let start = World::can_send().await?;
    let desk = &start.desk;
    let task = &start.task;
    let last = desk.phases(task).await?.len() - 1;
    for position in 0..last {
        desk.accept(task, position).await?;
    }
    let handed = done(desk.start(task, last).await?);
    desk.store.lease(&handed.worker, order().policy).await?;
    let first = desk.propose(&handed).await?;
    // No case writes to this desk. Include the first proposal in every private copy.
    let busy: i64 = sqlx::query_scalar("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(busy, 0);
    let prepared = Proposal {
        start,
        last,
        worker: handed.worker,
        first,
    };
    for withdrawn in [false, true] {
        for change in ["same", "another commit", "other files"] {
            for state in ["sending", "half", "opened", "merged"] {
                for owner in [true, false] {
                    check_replacement(&prepared, how, withdrawn, change, state, owner).await?;
                }
            }
        }
    }
    Ok(())
}

struct Proposal {
    start: World,
    last: usize,
    worker: orchard_store::Worker,
    first: String,
}

async fn check_replacement(
    prepared: &Proposal,
    how: &str,
    withdrawn: bool,
    change: &str,
    state: &str,
    owner: bool,
) -> Result<()> {
    let start = &prepared.start;
    let last = prepared.last;
    let first = &prepared.first;
    let task = &start.task;
    let case = format!("{how} {withdrawn} {change} {state} {owner}");
    let mut world = World {
        desk: start.desk.copy().await?,
        kind: start.kind.clone(),
        task: start.task.clone(),
        ids: start.ids.clone(),
        now: start.now.clone(),
        version: start.version.clone(),
        state: start.state.clone(),
        checks: start.checks.clone(),
        place: start.place.clone(),
        changed: start.changed.clone(),
        runs: start.runs.clone(),
        unasked: start.unasked.clone(),
    };
    if how == "rule" {
        world.only_does();
    }
    let desk = &world.desk;
    let store = &desk.store;
    let artifact = &world.ids.artifact;
    if withdrawn {
        done(desk.decide(store, tap(), first).await?);
    }
    let send = async |result: &str, head: &str| {
        sqlx::query("UPDATE sendings SET later=? WHERE later IS NULL")
            .bind(result)
            .execute(&desk.raw)
            .await?;
        sqlx::query("INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
                                parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,
                                branch_there,request_there,artifact,line)
                                SELECT space,id,?2,id,'github','github.com','acme/site',0,'main','orchard/x','base',
                                files,'Kim','Menu','','',1,'Kim',?3,'opened',12,'open','yes','yes',?4,?2||'-1'
                                FROM results WHERE id=?1")
                                .bind(result).bind(task).bind(head).bind(artifact).execute(&desk.raw).await?;
        Ok::<_, sqlx::Error>(())
    };
    // An earlier version could reserve the merge before it knew the
    // sending. Reproduce that race by linking it after the reservation.
    if withdrawn {
        send(first, "c1").await?;
    } else if how != "queued" {
        send(first, "c1").await?;
        assert_eq!(
            world.holds(MERGE).await?,
            NotNow::Rule(No::Merging(Merging::Unaccepted)),
            "{case}"
        );
        sqlx::query("UPDATE sendings SET artifact=NULL,number=13")
            .execute(&desk.raw)
            .await?;
    }
    if how == "retry" {
        world.asks(MERGE).await?.unwrap();
        world.job("1", PartState::Failed, Some("timed_out")).await?;
        world.wait(5);
    }
    let Allowed::Now { id: op, .. } = world.begins(MERGE).await? else {
        panic!("before {case}")
    };
    if how == "queued" {
        world.permit_merge(&op).await?;
        world.ends(&op, ActionState::Asked).await?;
    }
    if withdrawn {
        desk.take_back(task).await?;
    } else {
        if how == "queued" {
            send(first, "c1").await?;
        } else {
            sqlx::query("UPDATE sendings SET artifact=?,number=12")
                .bind(artifact)
                .execute(&desk.raw)
                .await?;
        }
        let receiver = orchard_store::Receiver {
            generation: prepared.worker.generation,
            working: false,
            outdates: Some(first),
        };
        done(
            store
                .note(
                    tap(),
                    &prepared.worker.phase,
                    "What about the menu?",
                    1,
                    receiver,
                )
                .await?,
        );
    }
    let next = done(desk.start(task, last).await?);
    let batch = store.lease(&next.worker, order().policy).await?;
    let handled = batch.map(|one| one.ids).unwrap_or_default();
    let files = if change == "other files" {
        "changed"
    } else {
        "base"
    };
    let save = orchard_store::Saving {
        after: next.after,
        files,
        note: "",
        handled: &handled,
    };
    let orchard_store::Finished::Proposed(second) =
        store.finish(&next.worker, save, "", &[], None).await?
    else {
        panic!("result {case}")
    };
    store.confirm_stopped(&next.worker).await?;
    if change != "same" {
        send(&second, "c2").await?;
    }
    if matches!(state, "half" | "sending") {
        sqlx::query("UPDATE sendings SET state=?1,number=NULL,stood=NULL,onto=12,
                                request_there=iif(?1='half','maybe','no'),unsure_since=iif(?1='half',1,NULL),
                                artifact=NULL WHERE later IS NULL").bind(state).execute(&desk.raw).await?;
    } else if state == "merged" {
        sqlx::query("UPDATE sendings SET stood='merged',merged_as='by-hand' WHERE later IS NULL")
            .execute(&desk.raw)
            .await?;
    }
    done(desk.decide(store, tap(), &second).await?);
    if !owner {
        sqlx::query("UPDATE result_decisions SET role='checks',permission='beforehand',beforehand=1 WHERE result=?")
                                .bind(&second).execute(&desk.raw).await?;
    }
    let view = store
        .merge_view("home", artifact, ("pulls", &world.kind))
        .await?;
    let waiting = matches!(state, "sending" | "half");
    let back = withdrawn && !(change == "same" && owner && state == "opened");
    assert_eq!(view.taken_back.is_some(), back, "{case}");
    assert_eq!(view.sending, waiting && change == "same", "{case}");
    if how == "queued" {
        assert!(view.under_way, "{case}");
        assert_eq!(
            store.action("home", &op).await?.unwrap().state,
            ActionState::Asked
        );
        world.state.set("merged");
        world.look().await?;
        assert_eq!(world.is(&op).await?, State::Happened, "{case}");
    } else {
        let operation = store.action("home", &op).await?.unwrap().operation.unwrap();
        let allowed = store
            .may_still_merge("home", &op, &operation, &world.kind, None)
            .await?;
        let why = if back {
            "You took this work back."
        } else if view.sending {
            "Orchard is still checking what reached GitHub."
        } else if change == "same" && state == "merged" {
            Merging::UNACCEPTED
        } else {
            Merging::REPLACED
        };
        assert_eq!(allowed, Err(why), "{case}");
        assert_eq!(
            store.action("home", &op).await?.unwrap().state,
            ActionState::Refused,
            "{case}"
        );
    }
    if change != "same" {
        world.version.set(2);
        world.look().await?;
        let new = store
            .merge_view("home", artifact, ("pulls", &world.kind))
            .await?;
        assert_eq!(new.taken_back, None, "{case}");
        assert_eq!(new.sending, waiting, "{case}");
    }
    if how != "queued" && state == "opened" && (change != "same" || !back) {
        let allowed = world.begins(MERGE).await?;
        let Allowed::Now { id, .. } = allowed else {
            panic!("new acceptance {case}: {allowed:?}")
        };
        world.permit_merge(&id).await?;
    }
    Ok(())
}
