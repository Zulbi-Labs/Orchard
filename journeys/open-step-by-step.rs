// Guards rights, tap, data: a flag stops and holds when it has to
// Runs with: any
// In Orchard: yes
//! A flag opens by the schedule that the owner approved, one step after the other, whatever happens to
//! Orchard, its clock or the flag in between. The flag, the place and the numbers are stand-ins, and
//! the test says what time it is.

#[allow(dead_code)] // Each journey uses its own part of it.
mod cuts;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
mod moved_place;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;
mod with_logs;

const FIXTURE: &str = "flags";

fn after_move(action: &str, step: moved_place::Movement) {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(with_logs::after_move(action, step))
        .unwrap();
}

use orchard_store::FlagPass::Schedule;
use std::collections::BTreeMap;

use cuts::{Cuts, cut_short};
use desk::*;
use orchard_core::{
    artifact::{
        ByShare, Condition, Contained, Contains, Field, Look, Measured, Of, Reading, Test, Type,
        Value, Values,
    },
    needs_person::Action,
    point::Point,
    rollout::{Ask, Crossed, Hold, Next, Why},
};
use orchard_store::{
    About, ActionEnd, ActionState, ActionWords, Aim, Allowed, Approve, AtPlace, ByRule,
    ChangesShown, Completing, Dropping, FlagMove, Kept, LogsHere, Looked, MayMove, NeedsAt,
    NewLink, NewPhase, NewTask, NotNow, OfKind, Refusal, RolloutEnd, RolloutTap, RolloutView,
    Running, Seen, SeenArchiving, TakingUp, Tapped, ToActFor, Told, Way,
};
use outside::link;
use sqlx::Result;

const HOUR: i64 = 60 * 60_000;
const DAY: i64 = 24 * HOUR;
const BEGIN: i64 = 1_800_000_000_000;
const DIGEST: &str = "what set and off do";
const SAYS: &str = "Orchard moves “menu” by itself.";

const STEPS: &str = "10% for 24 hours, 50% for 2 days, 100% for 1 day";
const OTHER_STEPS: &str = "10% for 24 hours, 20% for 2 days, 100% for 1 day";

fn block(steps: &str) -> String {
    format!(
        "flag: menu\nwith: variant = new\nneeds: this change\nruns in: production\nsteps: {steps}\n\
         watch: errors, good up to 0.1, off from 0.2, at least 500\n\
         if a number turns bad: turn it off\noff is enough: yes\n\
         clean up: 14 days after everyone has it"
    )
}

fn design(block: &str) -> String {
    format!("# A new menu\n\n```rollout\n{block}\n```\n")
}

fn by_share() -> ByShare {
    ByShare {
        field: "share".into(),
        set: "roll_out".into(),
        input: "share".into(),
        off_if: vec![Condition {
            of: Of::Field("on".into()),
            test: Test::Is(Value::YesNo(false)),
        }],
        off: "turn_off".into(),
        off_input: Values::new(),
    }
}

fn flags() -> OfKind {
    let field = |name: &str, of| Field {
        name: name.into(),
        of,
        per_version: false,
    };
    OfKind {
        digest: "files".into(),
        share: Some(by_share()),
        fields: vec![
            field("on", Type::YesNo),
            field("share", Type::Number),
            field("variant", Type::Text),
        ],
        acts: ["roll_out", "turn_off"]
            .map(|name| (name.into(), outside::as_the_kind_has_it(name, DIGEST)))
            .into(),
        ..OfKind::default()
    }
}

fn words() -> ActionWords {
    ActionWords {
        title: "Move it".into(),
        changes: String::new(),
        protects: String::new(),
        risk: None,
        acts_as: None,
        seen_by_others: true,
        can_be_undone: true,
    }
}

/// The flag outside. Its version counts everything that anybody wrote.
#[derive(Clone, Debug)]
struct Flag {
    place: Option<String>,
    share: Option<f64>,
    variant: &'static str,
    version: i64,
}

/// A task whose change is merged and live, with the flag that it needs.
struct Menu {
    desk: Desk,
    task: String,
    flag: String,
    place: String,
    errors: String,
    outside: Flag,
    now: i64,
    /// The worst that is measured from now on.
    worst: f64,
    /// Since when anything is measured.
    measures: i64,
    /// Whether the change runs, if anybody can say it.
    runs: Contains,
    /// The same for the merge `c2` of a second change.
    second_runs: Option<Contains>,
    third_runs: Option<Contains>,
    digest: &'static str,
    /// Whether the artifact type of the flag can do anything.
    is_usable: bool,
    /// Each write to the flag outside, as its share.
    wrote: Vec<f64>,
    /// Whoever reads a log before each step.
    logs: Option<with_logs::Reading>,
}

impl Menu {
    async fn open() -> Result<Self> {
        let mut menu = Self::designed(&design(&block(STEPS))).await?;
        done(menu.approve(1, 1, 0, true).await?);
        menu.merge().await?;
        menu.runs = Contains::Yes;
        menu.look_at_place().await?;
        Ok(menu)
    }

    async fn designed(design: &str) -> Result<Self> {
        let desk = Desk::open().await?;
        let task = new_task(&desk, design).await?;
        let mut ids = vec![];
        for theirs in ["menu", "production", "errors"] {
            ids.push(
                link(&desk.store, "home", linked(theirs, &task))
                    .await?
                    .artifact,
            );
        }
        let mut ids = ids.into_iter();
        let mut next = || ids.next().unwrap();
        let menu = Self {
            flag: next(),
            place: next(),
            errors: next(),
            desk,
            task,
            outside: Flag {
                place: None,
                share: Some(0.0),
                variant: "old",
                version: 1,
            },
            now: BEGIN,
            worst: 0.05,
            measures: 0,
            runs: Contains::No,
            second_runs: None,
            third_runs: None,
            digest: DIGEST,
            is_usable: true,
            wrote: vec![],
            logs: None,
        };
        menu.look_at_flag().await?;
        menu.look_at_place().await?;
        Ok(menu)
    }

    async fn approve(
        &mut self,
        revision: i64,
        newest: i64,
        publication: i64,
        moves: bool,
    ) -> Result<Tapped<()>> {
        let before = self.before().await?;
        self.approve_from(before.as_deref(), (revision, newest, publication), moves)
            .await
    }

    /// What the page of now says about the flag before a yes.
    async fn before(&self) -> Result<Option<String>> {
        let all = self.desk.store.flags_before("home", &self.task).await?;
        assert!(all.len() <= 1);
        Ok(all.into_iter().next().map(|one| one.shown))
    }

    /// From a page that showed this.
    async fn approve_from(
        &self,
        before: Option<&str>,
        (revision, newest, publication): (i64, i64, i64),
        moves: bool,
    ) -> Result<Tapped<()>> {
        let design = self.desk.store.revision("home", &self.task, revision);
        let design = design.await?.unwrap();
        let lines = design.split("```rollout\n").nth(1).unwrap();
        let schedule = lines.split("\n```").next().unwrap();
        let rights = [MayMove {
            before,
            ..self.may_move(schedule)
        }];
        let changes = self
            .desk
            .store
            .changes_named("home", &self.task, revision)
            .await?
            .unwrap();
        let named: Vec<_> = changes
            .changes
            .iter()
            .map(|one| one.name.clone())
            .zip(changes.lines)
            .collect();
        let shown = Approve {
            revision,
            newest,
            publication,
            plan: self.desk.plan(&self.task).await?.version,
            accepted: 0,
            closes: &[],
            stops: &[],
            outdates: &[],
            left_out: None,
            review: None,
            starts: None,
            drafts: None,
            optional: &[],
            rollouts: if moves { &rights } else { &[] },
            changes: ChangesShown {
                named: &named,
                ..ChangesShown::default()
            },
        };
        let approved = self.desk.store.approve(tap(), &self.task, shown).await?;
        Ok(match approved {
            Tapped::Done(_) => Tapped::Done(()),
            Tapped::Refused(why) => Tapped::Refused(why),
            Tapped::Repeat(_) => panic!("nobody made this tap before"),
        })
    }

    fn may_move<'a>(&'a self, schedule: &'a str) -> MayMove<'a> {
        MayMove {
            schedule,
            flag: &self.flag,
            place: (!schedule.contains("runs in: ask me")).then_some(&self.place),
            numbers: std::slice::from_ref(&self.errors),
            logs: self.logs.as_ref().map(with_logs::Reading::chosen),
            says: SAYS,
            digest: DIGEST,
            name: Some("menu"),
            share: self.outside.share.unwrap(),
            before: None,
            now: self.now,
        }
    }

    /// The owner approves a design with other steps, and that Orchard goes on with the flag.
    async fn approves_other_steps(&mut self) -> Result<()> {
        let store = &self.desk.store;
        let other = design(&block(OTHER_STEPS));
        done(store.revise(tap(), &self.task, &other, 1).await?);
        done(self.approve(2, 2, 1, true).await?);
        Ok(())
    }

    /// A move that is saved as running, and whose program did nothing yet.
    async fn begins(&self) -> Result<FlagMove> {
        let place = AtPlace::Looked(self.look_at_place().await?);
        let moved = self.decide(self.view().await?.turn, place).await?;
        assert!(matches!(moved, FlagMove::Now { .. }), "{moved:?}");
        Ok(moved)
    }

    /// The owner drops the task and takes it up again.
    async fn is_dropped_for_a_while(&self) -> Result<()> {
        let store = &self.desk.store;
        let shown = Dropping {
            publication: 1,
            ..Default::default()
        };
        let dropped = store.drop_task(tap(), &self.task, shown).await?;
        assert!(matches!(dropped, Tapped::Done(_)), "{dropped:?}");
        let shown = TakingUp {
            publication: 1,
            ..Default::default()
        };
        done(store.take_up(tap(), &self.task, shown).await?);
        Ok(())
    }

    fn by_hand(&mut self, share: f64) {
        self.outside.share = Some(share);
        self.outside.version += 1;
    }

    async fn merge(&self) -> Result<()> {
        // The result that was merged is of no interest here, so nobody made one.
        self.merge_of("r", "c1").await
    }

    /// The newest merge of this task is one of this result, as this commit.
    async fn merge_of(&self, result: &str, commit: &str) -> Result<()> {
        self.merge_of_change(1, result, commit).await
    }

    async fn merge_of_change(&self, number: i64, result: &str, commit: &str) -> Result<()> {
        let line = format!("{}-{number}", self.task);
        let mut raw = self.desk.raw.acquire().await?;
        sqlx::query("PRAGMA foreign_keys=OFF")
            .execute(&mut *raw)
            .await?;
        sqlx::query("UPDATE sendings SET later=? WHERE later IS NULL AND line=?")
            .bind(commit)
            .bind(&line)
            .execute(&mut *raw)
            .await?;
        sqlx::query(
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
                files,author,title,text,credit,at,sent_by,commit_id,state,request_there,number,stood,merged_as,
                merge,line)
            SELECT 'home',?2,?1,?3,'github','github.com','cafe/shop',0,'main','b','p','[]','Kim','A','',
                '',1,'Kim','w','opened','yes',1,'merged',?2,count(*),?4 FROM sendings",
        )
        .bind(&self.task)
        .bind(commit)
        .bind(result)
        .bind(&line)
        .execute(&mut *raw)
        .await?;
        sqlx::query("PRAGMA foreign_keys=ON")
            .execute(&mut *raw)
            .await?;
        Ok(())
    }

    async fn keep(&self, id: &str, kind: &OfKind, seen: Seen<'_>) -> Result<i64> {
        let store = &self.desk.store;
        let look = store.begin_look("home", id, self.now).await?.unwrap();
        let kept = store.keep_look("home", id, look, kind, seen, self.now);
        match kept.await? {
            Kept::Kept { .. } => Ok(look),
            Kept::Late | Kept::Older => panic!("nobody else looked, and nothing says a time"),
        }
    }

    async fn look_at_flag(&self) -> Result<i64> {
        let Some(share) = self.outside.share else {
            let gone = Seen::Unknown("Nobody answers.", None);
            return self.keep(&self.flag, &flags(), gone).await;
        };
        let fields = [
            ("on", Value::YesNo(share > 0.0)),
            ("share", Value::Number(share)),
            ("variant", Value::Text(self.outside.variant.into())),
        ];
        let version = self.outside.version.to_string();
        let mut look = look("menu", version, fields.into(), None);
        look.place = self.outside.place.clone();
        self.keep(&self.flag, &flags(), Seen::Reading(&look)).await
    }

    /// As the Host looks before a tap that would end the right. Says whether that is news.
    async fn sees_who_has(&self) -> Result<bool> {
        let look = self.look_at_flag().await?;
        let look = self.outside.share.map(|_| look);
        let (id, share) = (self.last_right().await?, by_share());
        let (with, shows) = (Values::new(), BTreeMap::new());
        let way = Way {
            share: &share,
            with: &with,
            shows: &shows,
        };
        let store = &self.desk.store;
        store
            .saw_flag("home", &id, (look, Some(way)), self.now)
            .await
    }

    /// An older Orchard ran in between. As `copy.rs` does it.
    async fn went_back(&self) -> Result<()> {
        let ends = "UPDATE rollouts SET ended='over', ended_by='Orchard', ended_at=max(?1,asked_at)
            WHERE ended IS NULL OR (ended='over' AND ended_by='Orchard')";
        let ends = sqlx::query(ends).bind(self.now);
        ends.execute(&self.desk.raw).await?;
        Ok(())
    }

    /// How many are looked at although their right ended, and whether this one asks.
    async fn left_behind(&self) -> Result<(usize, bool)> {
        let all = self.desk.store.rollouts_left_behind("home").await?;
        Ok((all.len(), self.view().await?.unwatched))
    }

    async fn last_right(&self) -> Result<String> {
        let id = "SELECT id FROM rollouts ORDER BY rowid DESC LIMIT 1";
        sqlx::query_scalar(id).fetch_one(&self.desk.raw).await
    }

    async fn look_at_place(&self) -> Result<i64> {
        let third = self.third_runs.map(|is| Contained {
            is,
            ..Contained::cannot_tell("c3", "Release 8 is there.")
        });
        let answer = Contained {
            is: self.runs,
            ..Contained::cannot_tell("c1", "Release 7 is there.")
        };
        let second = self.second_runs.map(|is| Contained {
            is,
            ..Contained::cannot_tell("c2", "Release 7 is there.")
        });
        let answers = [answer].into_iter().chain(second).chain(third).collect();
        let look = look("production", "7".into(), vec![], Some(answers));
        let kind = OfKind {
            digest: "places".into(),
            ..OfKind::default()
        };
        self.keep(&self.place, &kind, Seen::Reading(&look)).await
    }

    fn measured(&self, from: i64) -> Option<Measured> {
        (self.measures < self.now).then_some(Measured {
            highest: self.worst,
            lowest: 0.0,
            samples: 800.0,
            from: from.max(self.measures),
            until: self.now,
        })
    }

    async fn view(&self) -> Result<RolloutView> {
        let mut all = self.desk.store.rollouts_of("home", &self.task).await?;
        assert_eq!(all.len(), 1);
        Ok(all.remove(0))
    }

    async fn says(&self) -> Result<Next> {
        Ok(self.view().await?.stands.unwrap().0)
    }

    /// What a page sends back for a yes to the question of now.
    async fn asked(&self) -> Result<String> {
        Ok(orchard_store::asks(&self.view().await?.stands.unwrap()).unwrap())
    }

    /// One decision after a look at everything, as the Host makes it.
    async fn decide(&self, turn: i64, place: AtPlace) -> Result<FlagMove> {
        let look = self.look_at_flag().await?;
        self.decide_after(turn, look, place).await
    }

    async fn decide_after(&self, turn: i64, flag: i64, place: AtPlace) -> Result<FlagMove> {
        let one = self.view().await?;
        let moved = self.decide_with(turn, flag, place, one.may_be_open).await;
        let mut moved = moved?;
        if moved == FlagMove::LookAtNumbers {
            moved = self.decide_with(turn, flag, place, true).await?;
        }
        if let FlagMove::LookAtLogs(from) = moved {
            let fetched = self.logs.as_ref().unwrap().fetched(from, self.now);
            moved = self
                .decide_reading(turn, flag, place, LogsHere::Here(fetched))
                .await?;
        }
        Ok(moved)
    }

    async fn decide_with(
        &self,
        turn: i64,
        flag: i64,
        place: AtPlace,
        measures: bool,
    ) -> Result<FlagMove> {
        self.decide_as(turn, flag, place, (measures, LogsHere::NotYet))
            .await
    }

    async fn decide_reading(
        &self,
        turn: i64,
        flag: i64,
        place: AtPlace,
        logs: LogsHere<'_>,
    ) -> Result<FlagMove> {
        self.decide_as(turn, flag, place, (true, logs)).await
    }

    async fn decide_as(
        &self,
        turn: i64,
        flag: i64,
        place: AtPlace,
        (measures, logs): (bool, LogsHere<'_>),
    ) -> Result<FlagMove> {
        let one = self.view().await?;
        let numbers = [self
            .measured(one.at.read_to)
            .map(orchard_core::artifact::Measurement::Values)];
        let share = by_share();
        let with = Values::from([("variant".into(), Value::Text("new".into()))]);
        let shows = BTreeMap::from([("variant".to_owned(), "variant".to_owned())]);
        let looked = Looked {
            rollout: &one.id,
            turn,
            flag: self.outside.share.map(|_| flag),
            place,
            measured: measures.then_some(&numbers),
            logs,
            way: self.is_usable.then_some(Way {
                share: &share,
                with: &with,
                shows: &shows,
            }),
            kind: &flags(),
            digest: self.digest,
            operation: &outside::request(),
            words: &|_, given, _| Ok((given.clone(), words())),
        };
        self.desk
            .store
            .move_on("home", looked, Schedule, self.now)
            .await
    }

    /// What the program of the flag does. It gets the version that Orchard saw.
    fn write(&mut self, moved: &FlagMove) {
        let FlagMove::Now {
            action,
            version,
            input,
            ..
        } = moved
        else {
            panic!("nothing to do: {moved:?}")
        };
        assert_eq!(*version, self.outside.version.to_string());
        let share = match (&**action, input.get("share")) {
            ("roll_out", Some(Value::Number(share))) => {
                assert_eq!(input["variant"], Value::Text("new".into()));
                self.outside.variant = "new";
                *share
            }
            ("turn_off", None) => 0.0,
            other => panic!("{other:?}"),
        };
        self.outside.share = Some(share);
        self.outside.version += 1;
        self.wrote.push(share);
    }

    async fn ends(&self, moved: &FlagMove, state: ActionState) -> Result<()> {
        let FlagMove::Now { id, .. } = moved else {
            panic!("nothing ran: {moved:?}")
        };
        let end = ActionEnd {
            state,
            says: "The file is locked.",
            version: None,
            entry: None,
            made: None,
        };
        let store = &self.desk.store;
        assert!(store.end_action("home", id, end, self.now).await?);
        Ok(())
    }

    /// Everything that the Host does at one time: look, move, and look again until nothing is to do.
    async fn tick(&mut self) -> Result<Next> {
        let mut place = AtPlace::NotYet;
        for _ in 0..6 {
            let turn = self.view().await?.turn;
            match self.decide(turn, place).await? {
                FlagMove::Stands => break,
                FlagMove::Stale | FlagMove::LookAgain => {}
                FlagMove::LookAtPlace => place = AtPlace::Looked(self.look_at_place().await?),
                FlagMove::Reads(handed) => {
                    self.logs.as_mut().unwrap().reads = Some(handed.worker);
                    break;
                }
                moved => {
                    let FlagMove::Now { id, .. } = &moved else {
                        unreachable!()
                    };
                    let store = &self.desk.store;
                    assert!(store.may_still_move("home", id, Schedule, self.now).await?);
                    self.write(&moved);
                    self.ends(&moved, ActionState::Did).await?;
                }
            }
        }
        self.says().await
    }

    async fn later(&mut self, by: i64) -> Result<Next> {
        self.now += by;
        self.tick().await
    }

    async fn taps(&self, wants: RolloutTap<'_>) -> Result<Tapped<()>> {
        let id = self.view().await?.id;
        let store = &self.desk.store;
        Ok(
            match store.tap_rollout(tap(), &id, wants, self.now).await? {
                Tapped::Done(_) => Tapped::Done(()),
                Tapped::Refused(why) => Tapped::Refused(why),
                Tapped::Repeat(id) => Tapped::Repeat(id),
            },
        )
    }

    /// From a page that is up to date. The question can be an older one.
    async fn yes(&self, asks: &str) -> Result<Tapped<()>> {
        let shown = &self.view().await?.shown;
        self.taps(RolloutTap::Yes { asks, shown }).await
    }

    async fn goes_on(&self) -> Result<Tapped<()>> {
        let shown = self.view().await?.shown;
        self.taps(RolloutTap::GoOn(&shown)).await
    }

    async fn leaves(&self) -> Result<Tapped<()>> {
        let shown = self.view().await?.shown;
        self.taps(RolloutTap::Leave(&shown)).await
    }

    /// How often its program was started.
    async fn started(&self) -> Result<i64> {
        let all = "SELECT count(*) FROM artifact_actions WHERE state<>'refused'";
        sqlx::query_scalar(all).fetch_one(&self.desk.raw).await
    }

    async fn is_archived(&self) -> Result<()> {
        let (store, project) = (&self.desk.store, &self.desk.project);
        let shown = store.archiving("home", project).await?;
        let seen = SeenArchiving {
            newest: shown.newest,
            stops: &[],
            open_tasks: shown.open_tasks,
            pull_requests: &[],
            waited_for_by: &[],
        };
        done(store.archive_project(tap(), project, seen).await?);
        Ok(())
    }

    /// The archived project, with what the page shows of it now.
    async fn deletes(&self) -> Result<Tapped<()>> {
        let store = &self.desk.store;
        let one = store.archived_projects("home").await?.remove(0);
        store
            .delete_project(
                tap(),
                &one.id,
                one.pause,
                &one.name,
                one.only_here(&Default::default()),
                Default::default(),
            )
            .await
    }

    /// Ten of a hundred have it, and nothing was wrong until now.
    async fn at_ten() -> Result<Self> {
        let mut menu = Self::open().await?;
        assert_eq!(menu.tick().await?, watching(0, DAY));
        assert_eq!(menu.wrote, [10.0]);
        Ok(menu)
    }
}

fn look(
    title: &str,
    version: String,
    fields: Vec<(&str, Value)>,
    has: Option<Vec<Contained>>,
) -> Look {
    Look {
        title: title.into(),
        link: None,
        acts_as: None,
        reading: Reading {
            version,
            source_at: None,
            fields: fields
                .into_iter()
                .map(|(name, value)| (name.into(), value))
                .collect(),
            entries: vec![],
            more: false,
        },
        signed: vec![],
        data: "null".into(),
        parts: None,
        contains: has,
        place: None,
        measured: None,
        logs: None,
        details: None,
        why_failed: None,
    }
}

fn linked<'a>(theirs: &'a str, task: &'a str) -> NewLink<'a> {
    NewLink {
        place: None,
        kind: "file",
        theirs,
        title: theirs,
        link: None,
        task,
        about: About {
            role: "What this task needs",
            wants: &[],
            phase: None,
        },
    }
}

async fn new_task(desk: &Desk, design: &str) -> Result<String> {
    let phase = |name| NewPhase {
        name,
        purpose: "",
        proof: "",
        read_only: false,
        review: false,
        designs: false,
        part_of: None,
        parallel: false,
        shares_agent: false,
        skills: &[],
    };
    let task = NewTask {
        optional: &[],
        advice: &[],
        project: &desk.project,
        title: "A new menu",
        outcome: "",
        design,
        workflow: "feature",
        snapshot: "{}",
        phases: &PHASES.map(phase),
        initiative: None,
    };
    Ok(done(desk.store.create_task(tap(), task, None).await?))
}

fn watching(over: i64, of: i64) -> Next {
    Next::Stands(Why::Watching { over, of })
}

#[tokio::test]
async fn it_goes_up_by_its_steps_and_then_ends() -> Result<()> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    assert_eq!(menu.tick().await?, Next::Stands(Why::NotMerged));
    menu.merge().await?;
    menu.look_at_place().await?;
    let not_there = || Next::Stands(Why::NotLive("Release 7 is there.".into()));
    assert_eq!(menu.tick().await?, not_there());
    assert_eq!(menu.wrote, [0.0; 0], "merged is not live");

    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.later(DAY - 1).await?, watching(DAY - 1, DAY));
    assert_eq!(menu.wrote, [10.0]);
    assert_eq!(menu.later(1).await?, watching(0, 2 * DAY));
    assert_eq!(menu.later(2 * DAY).await?, watching(0, DAY));
    let turn = menu.view().await?.turn;
    menu.now += DAY;
    assert_eq!(menu.decide(turn, AtPlace::NotYet).await?, FlagMove::Stands);
    let view = menu.view().await?;
    assert_eq!(view.ended.unwrap().0, RolloutEnd::Done);
    assert_eq!(menu.wrote, [10.0, 50.0, 100.0]);
    let moves = view.moves.iter().rev();
    let moves: Vec<_> = moves.map(|one| (one.was, one.becomes)).collect();
    assert_eq!(moves, [(0.0, 10.0), (10.0, 50.0), (50.0, 100.0)]);
    assert!(view.moves.iter().all(|one| one.seen_at.is_some()));
    Ok(())
}

/// Before each step the place is asked once more, because the change can be gone since its last look.
#[tokio::test]
async fn a_change_that_is_not_there_any_more_holds_the_flag() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.runs = Contains::No;
    let gone = Next::Stands(Why::NotLive("Release 7 is there.".into()));
    assert_eq!(menu.later(DAY).await?, gone);
    assert_eq!(menu.wrote, [10.0], "it stays where it is");
    menu.runs = Contains::CannotTell;
    menu.look_at_place().await?;
    assert!(matches!(
        menu.tick().await?,
        Next::Stands(Why::CannotTellLive(_))
    ));
    // Nobody else has to look there for it, and the time in which it was away does not count.
    menu.runs = Contains::Yes;
    assert_eq!(menu.later(HOUR).await?, watching(HOUR, DAY));

    // The yes from before is no yes if nobody can look now.
    menu.now += DAY;
    let turn = menu.view().await?.turn;
    let moved = menu.decide(turn, AtPlace::NotYet).await?;
    assert_eq!(moved, FlagMove::LookAtPlace);
    let moved = menu.decide(turn, AtPlace::Failed).await?;
    assert_eq!(moved, FlagMove::Stands);
    let said = menu.says().await?;
    assert!(matches!(said, Next::Stands(Why::CannotTellLive(_))));
    Ok(())
}

#[tokio::test]
async fn whoever_is_cut_off_moves_it_once() -> Result<()> {
    let mut menu = Menu::open().await?;
    let mut cuts = Cuts::default();
    let mut moved = None;
    for _ in 0..Cuts::TRIES {
        let turn = menu.view().await?.turn;
        let place = AtPlace::Looked(menu.look_at_place().await?);
        let flag = menu.look_at_flag().await?;
        let one = cut_short(cuts.pauses, menu.decide_after(turn, flag, place)).await;
        // A call that was cut short may still be committing. What is read after this is final.
        let writer = menu.desk.raw.begin_with("BEGIN IMMEDIATE").await?;
        writer.rollback().await?;
        menu.desk.restart().await?;
        assert!(menu.started().await? <= 1);
        moved = one;
        if menu.started().await? == 1 {
            break;
        }
        cuts.enough(false);
    }
    assert!(cuts.made > 0, "nothing was cut short");
    assert_eq!(menu.started().await?, 1);
    // The Orchard that saved it is gone or is still at it. Nobody else begins.
    assert_eq!(menu.tick().await?, Next::Stands(Why::Moving));
    assert_eq!(menu.started().await?, 1);
    drop(moved);
    Ok(())
}

#[tokio::test]
async fn of_two_hosts_one_moves_it() -> Result<()> {
    let menu = Menu::open().await?;
    let turn = menu.view().await?.turn;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    let flag = menu.look_at_flag().await?;
    let both = tokio::try_join!(
        menu.decide_after(turn, flag, place),
        menu.decide_after(turn, flag, place)
    )?;
    let moves = [&both.0, &both.1].map(|one| matches!(one, FlagMove::Now { .. }));
    assert_ne!(moves[0], moves[1], "{both:?}");
    assert!([both.0, both.1].contains(&FlagMove::Stale));
    assert_eq!(menu.started().await?, 1);
    Ok(())
}

/// Somebody else looked after this Host did, so what it saw is old.
#[tokio::test]
async fn only_the_newest_look_at_the_flag_decides() -> Result<()> {
    let menu = Menu::open().await?;
    let turn = menu.view().await?.turn;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    let old = menu.look_at_flag().await?;
    menu.look_at_flag().await?;
    let moved = menu.decide_after(turn, old, place).await?;
    assert_eq!(moved, FlagMove::Stale);
    assert_eq!(menu.started().await?, 0);
    Ok(())
}

#[tokio::test]
async fn only_a_move_stopped_before_permission_is_known_not_to_have_run() -> Result<()> {
    for allowed in [false, true] {
        let mut menu = Menu::open().await?;
        let FlagMove::Now { id, .. } = menu.begins().await? else {
            unreachable!()
        };
        if allowed {
            assert!(
                menu.desk
                    .store
                    .may_still_move("home", &id, Schedule, menu.now)
                    .await?
            );
        }
        menu.desk.restart().await?;
        let store = &menu.desk.store;
        assert_eq!(
            store.cut_off_actions("home", "Stopped.", menu.now).await?,
            1
        );
        let action = store.action("home", &id).await?.unwrap();
        assert!(
            !store
                .may_still_move("home", &id, Schedule, menu.now)
                .await?
        );
        if allowed {
            assert_eq!(action.state, ActionState::Unsure);
            assert_eq!(menu.later(HOUR).await?, Next::Asks(Ask::Unsure));
            assert!(menu.wrote.is_empty());
        } else {
            assert_eq!(action.state, ActionState::DidNot);
            assert_eq!(menu.later(HOUR).await?, watching(0, DAY));
            assert_eq!(menu.wrote, [10.0]);
        }
    }
    Ok(())
}

/// What nobody knows is found out at the flag itself.
#[tokio::test]
async fn a_lost_answer_is_neither_done_again_nor_taken_for_done() -> Result<()> {
    // It did it, and then the answer was lost.
    let mut menu = Menu::open().await?;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    let moved = menu.decide(menu.view().await?.turn, place).await?;
    menu.write(&moved);
    menu.ends(&moved, ActionState::Unsure).await?;
    assert_eq!(menu.later(60_000).await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);

    // It did not, and nobody can know that it never will.
    let mut menu = Menu::open().await?;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    let moved = menu.decide(menu.view().await?.turn, place).await?;
    menu.ends(&moved, ActionState::Unsure).await?;
    let asks = Next::Asks(Ask::Unsure);
    assert_eq!(menu.later(DAY).await?, asks);
    assert_eq!(menu.started().await?, 1);
    let shown = menu.asked().await?;
    done(menu.yes(&shown).await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn what_does_not_work_is_tried_three_times() -> Result<()> {
    let mut menu = Menu::open().await?;
    for tries in 1..=3 {
        let place = AtPlace::Looked(menu.look_at_place().await?);
        let moved = menu.decide(menu.view().await?.turn, place).await?;
        menu.ends(&moved, ActionState::Refused).await?;
        let says = menu.tick().await?;
        match tries {
            3 => assert_eq!(says, Next::Asks(Ask::CannotMove)),
            _ => assert!(matches!(says, Next::Stands(Why::TriesAt(_))), "{says:?}"),
        }
        menu.now += HOUR;
    }
    assert_eq!(menu.later(DAY).await?, Next::Asks(Ask::CannotMove));
    Ok(())
}

/// Orchard stopped right after it wrote, so it never saw that somebody has the flag. The numbers from
/// then on count all the same.
#[tokio::test]
async fn a_limit_that_was_crossed_before_the_first_look_turns_it_off() -> Result<()> {
    for ended in [ActionState::Did, ActionState::Unsure] {
        let mut menu = Menu::open().await?;
        let turn = menu.view().await?.turn;
        let place = AtPlace::Looked(menu.look_at_place().await?);
        let moved = menu.decide(turn, place).await?;
        menu.write(&moved);
        menu.ends(&moved, ended).await?;
        let one = menu.view().await?;
        assert_eq!((one.at.share, one.may_be_open), (0.0, true));
        menu.look_at_flag().await?;
        menu.worst = 0.3;
        menu.now += HOUR;
        // Nobody can read the flag, and off is safe without that.
        let there = menu.outside.clone();
        menu.outside.share = None;
        let turn = menu.view().await?.turn;
        let moved = menu.decide(turn, AtPlace::NotYet).await?;
        menu.outside = there;
        menu.write(&moved);
        menu.ends(&moved, ActionState::Did).await?;
        assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(10.0)));
        assert_eq!(menu.wrote, [10.0, 0.0], "{ended:?}");
    }
    Ok(())
}

/// Nobody knows yet whether the first step happened. So the task does not end, and the owner can turn it
/// off.
#[tokio::test]
async fn a_first_step_that_nobody_saw_yet_counts_as_open() -> Result<()> {
    let mut menu = Menu::open().await?;
    let turn = menu.view().await?.turn;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    let moved = menu.decide(turn, place).await?;
    menu.write(&moved);
    menu.ends(&moved, ActionState::Unsure).await?;
    let store = &menu.desk.store;
    let dropping = orchard_store::Dropping {
        publication: 1,
        result: None,
        stops: &[],
        waited_for_by: &[],
        note: "Not worth it",
    };
    let dropped = store.drop_task(tap(), &menu.task, dropping).await?;
    let open = Refusal::FlagIsOpen("menu".into());
    assert!(matches!(dropped, Tapped::Refused(why) if why == open));
    let none = design("").replace("```rollout\n\n```\n", "");
    done(store.revise(tap(), &menu.task, &none, 1).await?);
    let shown = Approve {
        revision: 2,
        newest: 2,
        publication: 1,
        plan: menu.desk.plan(&menu.task).await?.version,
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
    let approved = store.approve(tap(), &menu.task, shown).await?;
    assert!(matches!(approved, Tapped::Refused(why) if why == open));

    done(menu.taps(RolloutTap::Off).await?);
    let at = menu.view().await?.at;
    assert_eq!((at.share, at.off), (10.0, true));
    assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);
    Ok(())
}

#[tokio::test]
async fn a_flag_that_somebody_opened_by_hand_is_watched() -> Result<()> {
    let mut menu = Menu::open().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    assert_eq!(menu.tick().await?, Next::Stands(Why::Hold(Hold::Owner)));
    menu.now += HOUR;
    menu.outside.share = Some(20.0);
    menu.outside.version += 1;
    let one = menu.view().await?;
    assert!(!one.may_be_open);
    let look = menu.look_at_flag().await?;
    let moved = menu.decide_with(one.turn, look, AtPlace::NotYet, false);
    assert_eq!(moved.await?, FlagMove::LookAtNumbers);
    assert_eq!(menu.tick().await?, Next::Asks(Ask::MovedByHand(20.0)));
    assert!(menu.view().await?.may_be_open);
    menu.worst = 0.3;
    assert_eq!(menu.later(HOUR).await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [0.0]);
    Ok(())
}

/// A yes and another approval come while Orchard was away, and nobody read the numbers since.
#[tokio::test]
async fn a_yes_forgets_no_number_that_nobody_read_yet() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.outside.share = Some(30.0);
    menu.outside.version += 1;
    let asks = Next::Asks(Ask::MovedByHand(30.0));
    assert_eq!(menu.later(HOUR).await?, asks);
    let read_to = menu.now;
    menu.now += HOUR;
    let shown = menu.asked().await?;
    done(menu.yes(&shown).await?);
    let at = menu.view().await?.at;
    assert_eq!((at.since, at.read_to), (menu.now, read_to));

    let store = &menu.desk.store;
    let slower = design(&block("30% for 24 hours, 100% for 1 day"));
    done(store.revise(tap(), &menu.task, &slower, 1).await?);
    done(menu.approve(2, 2, 1, true).await?);
    let at = menu.view().await?.at;
    assert_eq!((at.share, at.since, at.read_to), (30.0, menu.now, read_to));
    menu.worst = 0.3;
    assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(30.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);

    // If they were good, the step has its time without another wait.
    let mut menu = Menu::at_ten().await?;
    menu.outside.share = Some(30.0);
    menu.outside.version += 1;
    assert_eq!(menu.later(HOUR).await?, asks);
    menu.now += HOUR;
    done(menu.yes(&shown).await?);
    assert_eq!(menu.later(2 * HOUR).await?, watching(2 * HOUR, DAY));
    Ok(())
}

/// The owner reopened the work, such as for a design that only now brings the flag.
#[tokio::test]
async fn a_merge_of_work_that_is_done_again_opens_nothing() -> Result<()> {
    let mut menu = Menu::designed("# First, without a flag\n").await?;
    menu.desk.approve(&menu.task).await?;
    let result = menu.desk.accept_all(&menu.task).await?;
    menu.merge_of(&result, "c1").await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    let store = &menu.desk.store;
    assert!(store.is_merged("home", &menu.task).await?);
    done(
        store
            .revise(tap(), &menu.task, &design(&block(STEPS)), 1)
            .await?,
    );
    let undoes = orchard_store::Undoes {
        publication: 1,
        ..orchard_store::Undoes::default()
    };
    let again = store.reopen(tap(), &result, undoes, "Now with the flag");
    done(again.await?);
    assert!(!store.is_merged("home", &menu.task).await?);
    done(menu.approve(2, 2, 1, true).await?);
    assert_eq!(menu.tick().await?, Next::Stands(Why::NotMerged));
    assert_eq!(menu.wrote, [0.0; 0]);
    Ok(())
}

/// Something happened after the page was drawn, and the new question reads like the old one.
#[tokio::test]
async fn a_yes_counts_only_for_the_question_that_was_shown() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.worst = 0.2;
    let asks = Next::Asks(Ask::Again(10.0));
    assert_eq!(menu.later(HOUR).await?, asks);
    let old = menu.asked().await?;
    assert_eq!(menu.later(HOUR).await?, asks);
    assert_eq!(menu.asked().await?, old, "nothing happened");
    done(menu.yes(&old).await?);
    menu.worst = 0.05;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.worst = 0.9;
    assert_eq!(menu.later(HOUR).await?, asks);
    let refused = Tapped::Refused(Refusal::Outdated);
    assert_eq!(menu.yes(&old).await?, refused);

    // "It runs" is about one merge.
    let ask_me = |text: &str| text.replace("runs in: production", "runs in: ask me");
    let mut menu = Menu::designed(&ask_me(&design(&block(STEPS)))).await?;
    let schedule = ask_me(&block(STEPS));
    let mut right = menu.may_move(&schedule);
    right.place = None;
    let shown = Approve {
        revision: 1,
        newest: 1,
        publication: 0,
        plan: menu.desk.plan(&menu.task).await?.version,
        accepted: 0,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        review: None,
        starts: None,
        drafts: None,
        optional: &[],
        rollouts: &[right],
        changes: ChangesShown::default(),
    };
    done(menu.desk.store.approve(tap(), &menu.task, shown).await?);
    menu.merge_of("r1", "c1").await?;
    let is_live = |change: &str| Next::Asks(Ask::IsLive(change.into()));
    assert_eq!(menu.tick().await?, is_live("c1"));
    let old = menu.asked().await?;
    menu.merge_of("r2", "c2").await?;
    // Nobody looked since, so this still answers what the page asked, and nothing about the other one.
    done(menu.yes(&old).await?);
    assert_eq!(menu.later(1).await?, is_live("c2"));
    assert_eq!(menu.yes(&old).await?, refused);
    done(menu.yes(&menu.asked().await?).await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));

    // One question about all changes of the task.
    menu.desk.another_change(&menu.task).await?;
    assert_eq!(menu.tick().await?, Next::Stands(Why::NotMerged));
    menu.merge_of_change(2, "r3", "c3").await?;
    assert_eq!(menu.tick().await?, is_live("c2 c3"));
    done(menu.yes(&menu.asked().await?).await?);
    assert!(matches!(
        menu.tick().await?,
        Next::Stands(Why::Watching { .. })
    ));
    Ok(())
}

/// The first two changes have the same title. Only their names and approved lines distinguish them.
async fn three_changes(needs: &str) -> Result<Menu> {
    three_changes_at(needs, "production").await
}

async fn three_changes_at(needs: &str, place: &str) -> Result<Menu> {
    let mut menu = named_menu(needs, place, &block(STEPS)).await?;
    merge_first_two(&mut menu).await?;
    Ok(menu)
}

async fn named_menu(needs: &str, place: &str, schedule: &str) -> Result<Menu> {
    let mut text = design(
        &schedule
            .replace("this change", needs)
            .replace("production", place),
    );
    for (name, below) in [("data", "nothing"), ("page", "data"), ("help", "nothing")] {
        text.push_str(&format!(
            "\n```change\nname: {name}\ntitle: Menu\nstands on: {below}\n```\n"
        ));
    }
    let mut menu = Menu::designed(&text).await?;
    done(menu.approve(1, 1, 0, true).await?);
    Ok(menu)
}

async fn merge_first_two(menu: &mut Menu) -> Result<()> {
    let mut results = vec![];
    for line in 0..2 {
        let mut result = String::new();
        for phase in 0..PHASES.len() {
            result = menu
                .desk
                .accept(&menu.task, line * PHASES.len() + phase)
                .await?;
        }
        menu.desk
            .store
            .report(repository(&menu.task, &result, true))
            .await?;
        results.push(result);
    }
    menu.merge_of_change(1, &results[0], "c1").await?;
    menu.merge_of_change(2, &results[1], "c2").await?;
    menu.runs = Contains::Yes;
    menu.second_runs = Some(Contains::Yes);
    menu.look_at_place().await?;
    Ok(())
}

async fn starts_as_shown(menu: &mut Menu, merged: Contains) -> Result<()> {
    let shown = menu
        .desk
        .store
        .merged_for_flags("home", &menu.task, 1)
        .await?;
    assert_eq!(
        shown.contains("data"),
        merged == Contains::Yes,
        "before the tap"
    );
    let next = menu.tick().await?;
    if merged == Contains::Yes {
        assert_eq!(next, watching(0, DAY));
        assert_eq!(menu.wrote, [10.0]);
    } else {
        let why = if merged == Contains::No {
            Why::NotLive("data is not merged.".into())
        } else {
            Why::CannotTellLive("data is not merged.".into())
        };
        assert_eq!(next, Next::Stands(why));
        assert!(menu.wrote.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn an_open_pull_request_is_a_wait_for_a_merge_without_a_warning() -> Result<()> {
    for everyone in [false, true] {
        let mut menu = if everyone {
            three_changes("page").await?
        } else {
            named_menu("data", "production", &block(STEPS)).await?
        };
        let line = if everyone { 3 } else { 1 };
        let mut result = String::new();
        for phase in 0..PHASES.len() {
            result = menu
                .desk
                .accept(&menu.task, (line - 1) * PHASES.len() + phase)
                .await?;
        }
        menu.merge_of_change(line as i64, &result, "open").await?;
        sqlx::query("UPDATE sendings SET stood='open', merged_as=NULL, merge=NULL WHERE id='open'")
            .execute(&menu.desk.raw)
            .await?;
        menu.desk
            .store
            .report(repository(&menu.task, &result, false))
            .await?;
        if everyone {
            menu.tick().await?;
            menu.later(DAY).await?;
            menu.later(2 * DAY).await?;
            assert_eq!(menu.wrote, [10.0, 50.0, 100.0]);
            assert_eq!(
                menu.later(DAY).await?,
                Next::Stands(Why::CannotTellLive("help is not merged.".into()))
            );
            assert_eq!(menu.view().await?.unread_place, None);
            assert!(menu.desk.plan(&menu.task).await?.done.is_none());
            menu.second_runs = None;
            menu.look_at_place().await?;
            menu.look_at_flag().await?;
            let (warning, _) = menu.view().await?.unread_place.unwrap();
            assert!(
                warning.contains(
                    "waits because help is not merged, nobody can tell whether page runs there."
                ),
                "{warning}"
            );
            menu.second_runs = Some(Contains::Yes);
        } else {
            starts_as_shown(&mut menu, Contains::CannotTell).await?;
        }
        // A confirmation grants permission. Only the report of the merge names
        // the commit to ask about, and the place still has to have it.
        let merged = orchard_store::SendingState::Opened {
            number: 1,
            as_sent: true,
            draft: false,
            stood: orchard_store::Stood::Merged,
            merged_as: Some(format!("c{line}")),
            by_us: true,
            created: true,
        };
        menu.desk.store.stands("home", "open", &merged).await?;
        if !everyone {
            menu.runs = Contains::No;
        }
        menu.third_runs = Some(Contains::No);
        menu.look_at_place().await?;
        let name = if everyone { "help" } else { "data" };
        let wait = menu.tick().await?;
        assert!(
            matches!(wait, Next::Stands(Why::NotLive(ref why)) if why.contains(&format!("{name} is not running there"))),
            "{wait:?}"
        );
        assert!(menu.view().await?.ended.is_none());
        menu.runs = Contains::Yes;
        menu.third_runs = Some(Contains::Yes);
        menu.look_at_place().await?;
        if everyone {
            menu.later(DAY).await?;
            assert!(menu.view().await?.ended.is_some());
            assert_eq!(menu.wrote, [10.0, 50.0, 100.0]);
        } else {
            starts_as_shown(&mut menu, Contains::Yes).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_flag_approval_counts_only_a_confirmed_merge() -> Result<()> {
    for as_sent in [true, false] {
        let mut menu = named_menu("data", "production", &block(STEPS)).await?;
        let mut result = String::new();
        for phase in 0..PHASES.len() {
            result = menu.desk.accept(&menu.task, phase).await?;
        }
        menu.merge_of_change(1, &result, "c1").await?;
        if !as_sent {
            // Somebody pushed another commit and merged that one.
            sqlx::query("UPDATE sendings SET as_sent=0,merged_as=NULL WHERE id='c1'")
                .execute(&menu.desk.raw)
                .await?;
        }
        menu.runs = Contains::Yes;
        menu.look_at_place().await?;
        starts_as_shown(
            &mut menu,
            if as_sent {
                Contains::Yes
            } else {
                Contains::CannotTell
            },
        )
        .await?;
    }
    Ok(())
}

#[tokio::test]
async fn a_review_after_the_merge_counts_only_for_the_work_that_was_merged() -> Result<()> {
    for (files, owner) in [("base", false), ("base", true), ("different", true)] {
        let mut menu = named_menu("data", "production", &block(STEPS)).await?;
        menu.desk.accept(&menu.task, 0).await?;
        let sent = menu.desk.accept(&menu.task, 1).await?;
        // The pull request went out while the last step was skipped. It merges while that step is back.
        menu.merge_of_change(1, &sent, "c1").await?;
        menu.runs = Contains::Yes;
        menu.look_at_place().await?;
        assert!(matches!(menu.tick().await?, Next::Stands(Why::NotLive(_))));
        let handed = done(menu.desk.start(&menu.task, 2).await?);
        let desk = &menu.desk;
        desk.store.lease(&handed.worker, order().policy).await?;
        let result = desk.propose_files(&handed, files).await?;
        done(desk.decide_files(tap(), &result, files).await?);
        starts_as_shown(
            &mut menu,
            if files == "base" {
                Contains::CannotTell
            } else {
                Contains::No
            },
        )
        .await?;
        let desk = &menu.desk;
        if owner {
            let plan = desk.plan(&menu.task).await?;
            let says = orchard_store::Says {
                result: Some(&result),
                flag: plan.flag.as_deref(),
                newest: plan.words.iter().map(|word| word.at).max().unwrap_or(0),
                point: Point::Merged,
                reached: true,
                note: "",
            };
            done(desk.store.say(tap(), &menu.task, says).await?.unwrap());
        } else {
            desk.store
                .report(repository(&menu.task, &result, true))
                .await?;
        }
        starts_as_shown(
            &mut menu,
            if files == "base" {
                Contains::Yes
            } else {
                Contains::No
            },
        )
        .await?;
    }
    Ok(())
}

async fn at_everyone() -> Result<(Menu, String)> {
    everyone_using(Input::Pull).await
}

async fn everyone_using(input: Input) -> Result<(Menu, String)> {
    let stays = block(STEPS).replace(
        "14 days after everyone has it",
        "stays, because support needs it",
    );
    everyone_with_schedule(input, &stays).await
}

async fn everyone_with_schedule(input: Input, schedule: &str) -> Result<(Menu, String)> {
    let place = if input == Input::OwnerLive {
        "ask me"
    } else {
        "production"
    };
    let mut menu = named_menu("page", place, schedule).await?;
    merge_first_two(&mut menu).await?;
    let help = menu.desk.accept_all(&menu.task).await?;
    if input == Input::Review {
        let before = menu.desk.phases(&menu.task).await?[3 * PHASES.len() - 2]
            .3
            .clone()
            .unwrap();
        menu.merge_of_change(3, &before, "c3").await?;
    } else if input != Input::Repository {
        menu.merge_of_change(3, &help, "c3").await?;
    }
    menu.desk
        .store
        .report(repository(&menu.task, &help, true))
        .await?;
    let wait = menu.desk.ready("Next menu").await?;
    done(
        menu.desk
            .set(&wait, None, &[until(&menu.task, Point::FlagEveryone)])
            .await?
            .unwrap(),
    );
    done(menu.desk.by_itself(&wait, &[0]).await?);
    if input == Input::OwnerLive {
        let Next::Asks(Ask::IsLive(proof)) = menu.tick().await? else {
            panic!("the first step needs the owner's answer")
        };
        assert_eq!(RolloutView::asked_changes(&proof), ["data", "page"]);
        done(menu.yes(&menu.asked().await?).await?);
    }
    menu.tick().await?;
    menu.later(DAY).await?;
    menu.later(2 * DAY).await?;
    assert_eq!(menu.wrote, [10.0, 50.0, 100.0]);
    Ok((menu, wait))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Input {
    Repository,
    Review,
    Pull,
    Deployment,
    Flag,
    Hold,
    OwnerLive,
    OwnerMerge,
}

#[tokio::test]
async fn only_the_owner_can_answer_for_the_place_or_take_back_a_merge() -> Result<()> {
    for input in [Input::OwnerLive, Input::OwnerMerge] {
        for restart in [false, true] {
            let (mut menu, wait) = everyone_using(input).await?;
            let task = menu.task.clone();
            menu.third_runs = Some(Contains::Yes);
            menu.look_at_place().await?;
            menu.tick().await?;
            let mut after = 0;
            menu.desk.news(&mut after).await?;
            if restart {
                menu.desk.restart().await?;
                let phases = menu.desk.phases(&task).await?;
                for change in phases.chunks_exact(PHASES.len()) {
                    let result = change.last().unwrap().3.as_deref().unwrap();
                    menu.desk
                        .store
                        .report(repository(&task, result, true))
                        .await?;
                }
                menu.look_at_place().await?;
            }
            menu.look_at_flag().await?;
            let case = format!("{input:?} restart={restart}");
            let starts = async |menu: &Menu| -> Result<bool> {
                Ok(menu
                    .desk
                    .store
                    .to_start("home")
                    .await?
                    .iter()
                    .any(|one| one.task == wait))
            };
            if input == Input::OwnerLive {
                let Next::Asks(Ask::IsLive(proof)) = menu.tick().await? else {
                    panic!("{case}: the third change needs its own confirmation")
                };
                assert_eq!(RolloutView::asked_changes(&proof), ["data", "page", "help"]);
                let plan = menu.desk.plan(&task).await?;
                assert!(!starts(&menu).await?, "{case}");
                assert!(plan.done.is_none(), "{case}");
                assert!(
                    !plan
                        .words
                        .iter()
                        .any(|w| w.point == Point::FlagEveryone && w.fresh),
                    "{case}"
                );
                assert!(menu.desk.news(&mut after).await?.is_empty(), "{case}");
                done(menu.yes(&menu.asked().await?).await?);
                menu.tick().await?;
                menu.look_at_flag().await?;
            } else {
                assert!(starts(&menu).await?, "{case}");
                assert!(menu.desk.plan(&task).await?.done.is_some(), "{case}");
                done(menu.desk.say(&task, Point::Merged, false).await?.unwrap());
                menu.look_at_place().await?;
                menu.look_at_flag().await?;
                assert!(!starts(&menu).await?, "{case}");
                assert!(menu.desk.plan(&task).await?.done.is_none(), "{case}");
                let news = menu.desk.news(&mut after).await?;
                assert!(
                    news.iter().any(|one| one.contains("waits again")),
                    "{case} {news:?}"
                );
                done(menu.desk.say(&task, Point::Merged, true).await?.unwrap());
                menu.look_at_flag().await?;
                // Changing the merge invalidates the last deployment reading.
                assert!(!starts(&menu).await?, "{case}");
                menu.look_at_place().await?;
                menu.look_at_flag().await?;
            }
            assert!(starts(&menu).await?, "{case}");
            let finished = menu.desk.plan(&task).await?.done;
            assert!(finished.is_some(), "{case}");
            menu.desk.news(&mut after).await?;
            menu.desk.restart().await?;
            menu.look_at_flag().await?;
            assert_eq!(menu.desk.plan(&task).await?.done, finished, "{case}");
            assert!(menu.desk.news(&mut after).await?.is_empty(), "{case}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn each_flag_input_distinguishes_a_no_from_a_failed_read_even_after_restart() -> Result<()> {
    use Contains::*;
    use Input::*;
    for input in [Repository, Review, Pull, Deployment, Flag, Hold] {
        for restart in [false, true] {
            for answer in [CannotTell, No, Yes] {
                let case = format!("{input:?} {answer:?} restart={restart}");
                let (mut menu, wait) = everyone_using(input).await?;
                menu.third_runs = Some(Yes);
                menu.look_at_place().await?;
                if input == Repository {
                    assert!(matches!(menu.tick().await?, Next::Asks(Ask::IsLive(_))));
                    done(menu.yes(&menu.asked().await?).await?);
                }
                menu.tick().await?;
                if input != Hold && restart {
                    menu.later(DAY).await?;
                    assert!(menu.view().await?.ended.is_some(), "{case}");
                }
                let task = menu.task.clone();
                let finished = menu.desk.plan(&task).await?.done;
                assert!(finished.is_some(), "{case}");
                let mut after = 0;
                menu.desk.news(&mut after).await?;
                if restart {
                    menu.desk.restart().await?;
                }
                let desk = &menu.desk;
                let results = desk.phases(&task).await?;
                let help = results.last().unwrap().3.as_deref().unwrap();
                let by_repo = matches!(input, Repository | Review | Pull);
                if restart {
                    for change in results.chunks_exact(PHASES.len()) {
                        let result = change.last().unwrap().3.as_deref().unwrap();
                        if result != help || !by_repo {
                            desk.store.report(repository(&task, result, true)).await?;
                        }
                    }
                }
                if by_repo {
                    match answer {
                        Yes | No => {
                            desk.store
                                .report(repository(&task, help, answer == Yes))
                                .await?;
                        }
                        CannotTell if !restart => {
                            desk.store
                                .cannot_read(
                                    "home",
                                    orchard_core::point::Source::Repository,
                                    &desk.project,
                                    Some((&task, Some(help))),
                                )
                                .await?;
                        }
                        CannotTell => {}
                    }
                }
                if input == Deployment {
                    menu.third_runs = Some(answer);
                }
                menu.look_at_place().await?;
                if input == Flag {
                    menu.outside.share = match answer {
                        Yes => Some(100.0),
                        No => Some(50.0),
                        CannotTell => None,
                    };
                    menu.outside.version += 1;
                }
                if input == Hold {
                    // A pause or an unavailable artifact type holds moves, not evidence of a rollback.
                    match answer {
                        Yes => {}
                        No => done(menu.taps(RolloutTap::Pause).await?),
                        CannotTell => {
                            menu.is_usable = false;
                            menu.digest = "";
                        }
                    }
                    let movement = menu.tick().await?;
                    match answer {
                        Yes => assert!(
                            matches!(movement, Next::Stands(Why::Watching { .. })),
                            "{movement:?}"
                        ),
                        No => assert_eq!(
                            movement,
                            Next::Stands(Why::Hold(orchard_core::rollout::Hold::Owner))
                        ),
                        CannotTell => assert_eq!(
                            movement,
                            Next::Stands(Why::Hold(orchard_core::rollout::Hold::KindChanged))
                        ),
                    }
                }
                menu.look_at_flag().await?;
                if answer == CannotTell && matches!(input, Repository | Review) {
                    assert_eq!(
                        menu.view().await?.unread_place,
                        Some((
                            "Orchard waits because nobody can tell whether help is merged.".into(),
                            None
                        )),
                        "{case}"
                    );
                }
                let starts = menu
                    .desk
                    .store
                    .to_start("home")
                    .await?
                    .iter()
                    .any(|one| one.task == wait);
                let now = menu.desk.plan(&task).await?.done;
                let news = menu.desk.news(&mut after).await?;
                let rollback = answer == No && input != Hold;
                assert_eq!(
                    now,
                    if rollback { None } else { finished },
                    "{case} {news:?}"
                );
                // A pause forbids moves but leaves a reading intact. Without a usable
                // artifact type Orchard cannot tell whether the flag has the agreed meaning.
                let may_start = answer == Yes || (input == Hold && answer == No);
                assert_eq!(starts, may_start, "{case} {news:?}");
                let changed = news
                    .iter()
                    .any(|one| one.contains("waits again") || one.contains("not on for everyone"));
                assert_eq!(changed, rollback, "{case} {news:?}");
                if !rollback {
                    assert!(news.is_empty(), "{case} {news:?}");
                }
                if answer == CannotTell && (by_repo || input == Hold) {
                    if input == Hold {
                        (menu.is_usable, menu.digest) = (true, DIGEST);
                        menu.tick().await?;
                    } else {
                        menu.desk
                            .store
                            .report(repository(&task, help, true))
                            .await?;
                    }
                    menu.look_at_flag().await?;
                    assert!(
                        menu.desk
                            .store
                            .to_start("home")
                            .await?
                            .iter()
                            .any(|one| one.task == wait),
                        "{case}"
                    );
                    assert_eq!(menu.desk.plan(&task).await?.done, finished, "{case}");
                    assert!(menu.desk.news(&mut after).await?.is_empty(), "{case}");
                }
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_known_rollback_counts_beside_an_unread_commit() -> Result<()> {
    let (mut menu, wait) = at_everyone().await?;
    Place::Says(Contains::Yes).read(&mut menu).await?;
    assert!(menu.desk.plan(&menu.task).await?.done.is_some());
    let mut after = 0;
    menu.desk.news(&mut after).await?;
    menu.runs = Contains::No;
    Place::Omitted.read(&mut menu).await?;
    assert!(menu.desk.plan(&menu.task).await?.done.is_none());
    assert!(
        !menu
            .desk
            .store
            .to_start("home")
            .await?
            .iter()
            .any(|one| one.task == wait)
    );
    let news = menu.desk.news(&mut after).await?;
    assert!(
        news.iter()
            .any(|s| s.contains("not on for everyone any more")),
        "{news:?}"
    );
    Place::Failed.read(&mut menu).await?;
    assert!(menu.desk.news(&mut after).await?.is_empty());
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Place {
    Failed,
    Omitted,
    Says(Contains),
}

impl Place {
    async fn read(self, menu: &mut Menu) -> Result<()> {
        menu.now += 1000;
        if matches!(self, Self::Failed) {
            let kind = OfKind {
                digest: "places".into(),
                ..OfKind::default()
            };
            menu.keep(&menu.place, &kind, Seen::Unknown("No answer.", None))
                .await?;
        } else {
            menu.third_runs = if let Self::Says(answer) = self {
                Some(answer)
            } else {
                None
            };
            menu.look_at_place().await?;
        }
        menu.look_at_flag().await?;
        Ok(())
    }

    fn known(self) -> Option<bool> {
        match self {
            Self::Says(Contains::Yes) => Some(true),
            Self::Says(Contains::No) => Some(false),
            _ => None,
        }
    }
}

#[tokio::test]
async fn an_unreadable_place_stops_a_start_without_announcing_a_rollback() -> Result<()> {
    use Contains::*;
    use Place::*;
    for (finished, over) in [(true, true), (true, false), (false, false)] {
        for first in [Failed, Omitted, Says(CannotTell), Says(Yes), Says(No)] {
            for next in [Says(Yes), Says(No)] {
                let (mut menu, wait) = at_everyone().await?;
                let start = if finished { Yes } else { No };
                Says(start).read(&mut menu).await?;
                let last = menu.now;
                if over {
                    menu.later(DAY).await?;
                }
                assert_eq!(menu.view().await?.ended.is_some(), over);
                let mut before = menu.desk.plan(&menu.task).await?.done.is_some();
                assert_eq!(before, finished);
                let mut seen = 0;
                menu.desk.news(&mut seen).await?;
                for read in [first, next] {
                    read.read(&mut menu).await?;
                    let case = format!(
                        "finished {finished}, over {over}, {first:?} then {next:?}, now {read:?}"
                    );
                    let warning = menu.view().await?.unread_place;
                    match read {
                        Failed => {
                            let (why, at) = warning.unwrap();
                            assert!(why.contains("could not read"), "{case}: {why}");
                            assert_eq!(at, Some(last), "{case}");
                        }
                        Omitted | Says(CannotTell) => {
                            let (why, at) = warning.unwrap();
                            assert!(why.contains("help"), "{case}: {why}");
                            assert_eq!(at, Some(menu.now), "{case}");
                        }
                        Says(Yes | No) => assert!(warning.is_none(), "{case}"),
                    }
                    let desk = &menu.desk;
                    let starts = desk
                        .store
                        .to_start("home")
                        .await?
                        .iter()
                        .any(|one| one.task == wait);
                    let done = desk.plan(&menu.task).await?.done.is_some();
                    let news = desk.news(&mut seen).await?;
                    assert_eq!(starts, read.known() == Some(true), "{case}, {news:?}");
                    assert_eq!(done, read.known().unwrap_or(before), "{case}, {news:?}");
                    let about: Vec<_> = news
                        .iter()
                        .filter(|one| one.contains("Next menu") || one.contains("The flag of"))
                        .collect();
                    if before == done {
                        assert!(about.is_empty(), "{case}, {news:?}");
                    } else {
                        assert_eq!(about.len(), 1, "{case}, {news:?}");
                        assert!(
                            about[0].contains(if done {
                                "on for everyone."
                            } else {
                                "not on for everyone any more."
                            }),
                            "{case}, {news:?}"
                        );
                    }
                    before = done;
                }
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn what_ends_each_wait_for_the_changes_of_a_flag() -> Result<()> {
    use orchard_core::artifact::{DecidedBy, FlagWait};
    let (mut menu, wait) = everyone_with_schedule(Input::Pull, &block(STEPS)).await?;
    let starts = async |menu: &Menu| -> Result<bool> {
        Ok(menu
            .desk
            .store
            .to_start("home")
            .await?
            .iter()
            .any(|one| one.task == wait))
    };
    let check = async |menu: &Menu, everyone: bool, ended: bool| -> Result<()> {
        for &reason in FlagWait::ALL {
            let (actual, expected) = match reason {
                FlagWait::Increase => (menu.wrote == [10.0, 50.0, 100.0], true),
                FlagWait::Everyone => (starts(menu).await?, everyone),
                FlagWait::End => {
                    let open = menu.desk.store.open_flag_ends("home").await?;
                    assert_eq!(open.len(), usize::from(ended));
                    (menu.view().await?.ended.is_some(), ended)
                }
            };
            assert_eq!(reason.decided_by(), DecidedBy::Itself);
            assert_eq!(
                actual,
                expected,
                "{reason:?} waits until {}",
                reason.ends_when()
            );
        }
        Ok(())
    };
    menu.later(DAY).await?;
    check(&menu, false, false).await?;
    Place::Says(Contains::Yes).read(&mut menu).await?;
    check(&menu, true, false).await?;
    menu.later(DAY).await?;
    check(&menu, true, true).await?;
    Place::Says(Contains::No).read(&mut menu).await?;
    check(&menu, false, true).await?;
    Ok(())
}

#[tokio::test]
async fn everyone_waits_for_the_whole_task_even_when_the_flag_stays() -> Result<()> {
    let (mut menu, wait) = at_everyone().await?;
    let next = menu.later(DAY).await?;
    assert!(
        matches!(&next, Next::Stands(Why::CannotTellLive(why)) if why.contains("help")),
        "{next:?}"
    );
    let desk = &menu.desk;
    let rollout = menu.view().await?.id;
    let ready = async || {
        Ok::<_, sqlx::Error>(
            desk.store
                .to_start("home")
                .await?
                .iter()
                .any(|one| one.task == wait),
        )
    };
    desk.store.report_flags("home", &rollout).await?;
    assert!(!ready().await?);
    assert!(desk.plan(&menu.task).await?.done.is_none());
    assert!(
        desk.plan(&menu.task)
            .await?
            .words
            .iter()
            .any(|w| w.point == Point::FlagSome && w.reached && w.fresh)
    );
    menu.third_runs = Some(Contains::Yes);
    menu.look_at_place().await?;
    desk.store.report_flags("home", &rollout).await?;
    assert!(ready().await?);
    assert!(desk.plan(&menu.task).await?.done.is_some());
    // No new report yet. The old yes cannot start another task after a rollback.
    menu.third_runs = None;
    menu.look_at_place().await?;
    assert!(!ready().await?);
    Ok(())
}

#[tokio::test]
async fn only_the_changes_of_the_flag_let_it_open_but_all_let_it_end() -> Result<()> {
    let mut menu = three_changes("page").await?;
    assert!(!menu.desk.store.is_merged("home", &menu.task).await?);
    let moved = menu.begins().await?;
    let FlagMove::Now { id, .. } = &moved else {
        unreachable!()
    };
    for answer in [Contains::No, Contains::CannotTell] {
        for (first, second) in [(answer, Contains::Yes), (Contains::Yes, answer)] {
            (menu.runs, menu.second_runs) = (first, Some(second));
            menu.look_at_place().await?;
            menu.look_at_flag().await?;
            assert!(
                !menu
                    .desk
                    .store
                    .may_still_move("home", id, Schedule, menu.now)
                    .await?
            );
            (menu.runs, menu.second_runs) = (Contains::Yes, Some(Contains::Yes));
            menu.look_at_place().await?;
            menu.look_at_flag().await?;
            assert!(
                menu.desk
                    .store
                    .may_still_move("home", id, Schedule, menu.now)
                    .await?
            );
        }
    }
    menu.write(&moved);
    menu.ends(&moved, ActionState::Did).await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.later(DAY).await?, watching(0, 2 * DAY));
    menu.later(2 * DAY).await?;
    assert_eq!(menu.wrote, [10.0, 50.0, 100.0]);
    let wait = menu.later(DAY).await?;
    assert!(
        matches!(&wait, Next::Stands(Why::NotLive(why)) if why.contains("help")),
        "{wait:?}"
    );
    assert!(menu.view().await?.ended.is_none());
    assert!(menu.desk.store.open_flag_ends("home").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn every_missing_change_is_named_and_none_can_hold_off() -> Result<()> {
    let mut menu = three_changes("data, page").await?;
    menu.runs = Contains::No;
    menu.second_runs = Some(Contains::CannotTell);
    menu.look_at_place().await?;
    let wait = menu.tick().await?;
    assert!(
        matches!(&wait, Next::Stands(Why::CannotTellLive(why)) if why.contains("data") && why.contains("page")),
        "{wait:?}"
    );
    assert!(menu.wrote.is_empty());
    menu.runs = Contains::Yes;
    menu.second_runs = Some(Contains::Yes);
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.runs = Contains::CannotTell;
    menu.look_at_place().await?;
    menu.worst = 0.3;
    menu.later(HOUR).await?;
    assert_eq!(menu.wrote, [10.0, 0.0]);
    Ok(())
}

/// Orchard can see the merges in another order than they happened, so the one that it saw last says nothing
/// about the others.
#[tokio::test]
async fn a_flag_waits_until_each_change_of_its_task_runs() -> Result<()> {
    let mut menu = Menu::open().await?;
    menu.desk.another_change(&menu.task).await?;
    assert_eq!(menu.tick().await?, Next::Stands(Why::NotMerged));
    menu.merge_of_change(2, "r2", "c2").await?;
    let not_live = Next::Stands(Why::NotLive("Release 7 is there.".into()));
    for (first, second) in [(Contains::No, Contains::Yes), (Contains::Yes, Contains::No)] {
        (menu.runs, menu.second_runs) = (first, Some(second));
        menu.look_at_place().await?;
        assert_eq!(menu.later(HOUR).await?, not_live, "{first:?} {second:?}");
    }
    assert_eq!(menu.wrote, [0.0; 0]);
    menu.second_runs = Some(Contains::Yes);
    menu.look_at_place().await?;
    assert_eq!(menu.later(HOUR).await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// Its artifact type got a new version, or the owner took back the yes to it.
#[tokio::test]
async fn only_what_the_owner_agreed_to_turns_it_off() -> Result<()> {
    let bad = Some(Crossed {
        watch: 0,
        value: 0.3,
    });
    // Another way up is none of the way down.
    let mut menu = Menu::at_ten().await?;
    menu.digest = "what another set and off do";
    menu.worst = 0.3;
    assert_eq!(menu.later(HOUR).await?, Next::Asks(Ask::Again(10.0)));

    let mut menu = Menu::at_ten().await?;
    menu.digest = "what set and off are";
    menu.worst = 0.3;
    let asks = Next::Asks(Ask::MayTurnOff(bad));
    assert_eq!(menu.later(HOUR).await?, asks);
    assert_eq!(menu.wrote, [10.0]);
    done(menu.yes(&menu.asked().await?).await?);
    assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);

    let mut menu = Menu::at_ten().await?;
    menu.is_usable = false;
    menu.digest = "";
    let held = Next::Stands(Why::Hold(Hold::KindChanged));
    assert_eq!(menu.later(HOUR).await?, held);
    menu.worst = 0.3;
    let asks = Next::Asks(Ask::CannotTurnOff(bad));
    assert_eq!(menu.later(HOUR).await?, asks);
    done(menu.taps(RolloutTap::Off).await?);
    assert_eq!(menu.tick().await?, asks, "a tap cannot do it either");
    assert_eq!(menu.wrote, [10.0]);
    (menu.is_usable, menu.digest) = (true, DIGEST);
    assert_eq!(menu.later(HOUR).await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);
    Ok(())
}

/// Two days are the time of the next step as well, and it still goes up by one.
#[tokio::test]
async fn a_computer_that_slept_reads_the_time_that_it_missed() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    assert_eq!(menu.later(4 * DAY).await?, watching(0, 2 * DAY));
    assert_eq!(menu.wrote, [10.0, 50.0]);

    // It was bad in that time, and the number says so.
    menu.worst = 0.3;
    menu.now += 2 * DAY;
    let says = menu.tick().await?;
    assert_eq!(says, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 50.0, 0.0]);

    // Nobody measured while it slept, so that time is none.
    let mut menu = Menu::at_ten().await?;
    menu.now += 2 * DAY;
    menu.measures = menu.now - HOUR;
    assert_eq!(menu.tick().await?, Next::Stands(Why::Gap(0)));
    assert_eq!(menu.later(HOUR).await?, watching(2 * HOUR, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn a_clock_that_goes_back_begins_the_step_again() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.later(DAY - HOUR).await?;
    assert_eq!(
        menu.later(-10 * DAY).await?,
        Next::Stands(Why::ClockWentBack)
    );
    assert_eq!(menu.later(DAY - HOUR).await?, watching(DAY - HOUR, DAY));
    assert_eq!(menu.wrote, [10.0]);
    menu.later(HOUR).await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    Ok(())
}

#[tokio::test]
async fn nothing_goes_up_while_a_number_is_unknown_or_not_good() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.measures = i64::MAX;
    assert_eq!(
        menu.later(2 * DAY).await?,
        Next::Stands(Why::NumberUnknown(0))
    );
    menu.measures = 0;
    menu.worst = 0.15;
    let says = menu.tick().await?;
    assert!(matches!(says, Next::Stands(Why::NotGood(_))), "{says:?}");
    menu.worst = 0.05;
    assert_eq!(menu.later(DAY - 1).await?, watching(DAY - 1, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// A pause of the project holds back what goes up, and nothing that protects people.
#[tokio::test]
async fn a_crossed_limit_turns_it_off_and_only_the_owner_begins_again() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    let store = &menu.desk.store;
    let paused = store.pause(tap(), &menu.desk.project, 0, Running::MayFinish);
    done(paused.await?);
    assert_eq!(
        menu.later(DAY).await?,
        Next::Stands(Why::Hold(Hold::Project))
    );
    menu.worst = 0.2;
    let asks = Next::Asks(Ask::Again(10.0));
    assert_eq!(menu.later(60_000).await?, asks);
    assert_eq!(menu.wrote, [10.0, 0.0]);
    let crossed = menu.view().await?.moves[0].crossed.unwrap();
    assert_eq!((crossed.watch, crossed.value), (0, 0.2));

    // However good it is after that.
    let mut projects = menu.desk.store.projects("home").await?.into_iter();
    let pause = projects.next().unwrap().pause.open();
    let resumed = menu.desk.store.go_on(tap(), &menu.desk.project, pause, &[]);
    done(resumed.await?);
    menu.worst = 0.0;
    assert_eq!(menu.later(5 * DAY).await?, asks);
    // An old page asked something else.
    let old = menu.yes("is_live").await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    let shown = menu.asked().await?;
    done(menu.yes(&shown).await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0, 0.0, 10.0]);
    Ok(())
}

/// Turning off is tried for as long as it needs, also if nobody can read the flag.
#[tokio::test]
async fn off_comes_again_until_the_flag_shows_it() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.worst = 0.5;
    for _ in 0..5 {
        let moved = menu
            .decide(menu.view().await?.turn, AtPlace::NotYet)
            .await?;
        menu.ends(&moved, ActionState::Refused).await?;
        menu.now += 2 * HOUR;
    }
    let there = menu.outside.clone();
    menu.outside.share = None;
    let moved = menu
        .decide(menu.view().await?.turn, AtPlace::NotYet)
        .await?;
    menu.outside = there;
    menu.write(&moved);
    menu.ends(&moved, ActionState::Unsure).await?;
    assert_eq!(menu.later(HOUR).await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);
    Ok(())
}

#[tokio::test]
async fn somebody_else_who_moves_it_makes_orchard_ask() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.outside.share = Some(30.0);
    menu.outside.version += 1;
    let asks = Next::Asks(Ask::MovedByHand(30.0));
    assert_eq!(menu.later(DAY).await?, asks);
    assert_eq!(menu.later(10 * DAY).await?, asks);
    let shown = menu.asked().await?;

    // It moved once more after the page was drawn.
    menu.outside.share = Some(31.0);
    menu.outside.version += 1;
    menu.tick().await?;
    let old = menu.yes(&shown).await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    let shown = menu.asked().await?;
    done(menu.yes(&shown).await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);

    menu.outside.variant = "old";
    menu.outside.version += 1;
    assert_eq!(menu.later(HOUR).await?, Next::Asks(Ask::ChangedByHand));
    Ok(())
}

#[tokio::test]
async fn the_owner_pauses_turns_off_and_takes_it_over() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    assert_eq!(
        menu.later(3 * DAY).await?,
        Next::Stands(Why::Hold(Hold::Owner))
    );
    done(menu.goes_on().await?);
    assert_eq!(menu.later(HOUR).await?, watching(HOUR, DAY));

    done(menu.taps(RolloutTap::Off).await?);
    assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);

    let id = menu.view().await?.id;
    let one = named("takes it over");
    let store = &menu.desk.store;
    let shown = menu.view().await?.shown;
    let leave = || store.tap_rollout(one, &id, RolloutTap::Leave(&shown), menu.now);
    done(leave().await?);
    assert_eq!(leave().await?, Tapped::Repeat(id.clone()));
    let turn = menu.view().await?.turn;
    assert_eq!(
        menu.decide(turn, AtPlace::NotYet).await?,
        FlagMove::Stale,
        "it is over"
    );
    assert_eq!(menu.view().await?.ended.unwrap().0, RolloutEnd::Left);
    Ok(())
}

/// An initiative is completed only while nobody has its flags. If it is opened again, the schedule of one does not
/// begin by that alone.
#[tokio::test]
async fn a_flag_stands_still_after_its_initiative_was_opened_again() -> Result<()> {
    // Its flag stays, because one that still has to go keeps the task open.
    let goes = "14 days after everyone has it";
    let stays = block(STEPS).replace(goes, "stays, because support needs it");
    let mut menu = Menu::designed(&design(&stays)).await?;
    done(menu.approve(1, 1, 0, true).await?);
    let result = menu.desk.accept_all(&menu.task).await?;
    menu.merge_of(&result, "c1").await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    // Completing drops a task that is not done, and that ends the right for its flag. This one is done, because
    // the owner said so by hand while nobody has the flag.
    let said = menu.desk.say(&menu.task, Point::Done, true).await?;
    done(said.unwrap());
    let store = &menu.desk.store;
    let (it, version) = menu.desk.completes(&menu.task).await?;
    done(store.open_initiative(tap(), &it, version).await?);
    let paused = Next::Stands(Why::Hold(Hold::Owner));
    assert_eq!(menu.tick().await?, paused);
    assert_eq!(menu.later(3 * DAY).await?, paused);
    assert!(menu.wrote.is_empty());
    done(menu.goes_on().await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// Two tabs are open, and the older one shows what is over.
#[tokio::test]
async fn an_old_page_ends_no_newer_pause_and_leaves_no_open_flag_alone() -> Result<()> {
    let refused = Refusal::Outdated.into();
    let mut menu = Menu::at_ten().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    let old = menu.view().await?.shown;
    done(menu.goes_on().await?);
    done(menu.taps(RolloutTap::Pause).await?);
    assert_eq!(menu.taps(RolloutTap::GoOn(&old)).await?, refused);
    assert_eq!(menu.taps(RolloutTap::Leave(&old)).await?, refused);
    assert!(menu.view().await?.paused);
    done(menu.goes_on().await?);

    // A step can be on its way before a look shows it.
    let mut other = Menu::at_ten().await?;
    other.now += DAY;
    let view = other.view().await?;
    let place = AtPlace::Looked(other.look_at_place().await?);
    let moved = other.decide(view.turn, place).await?;
    assert!(matches!(moved, FlagMove::Now { .. }), "{moved:?}");
    let leave = RolloutTap::Leave(&view.shown);
    assert_eq!(other.taps(leave).await?, refused);

    // Somebody else can open it further.
    let mut other = Menu::at_ten().await?;
    let old = other.view().await?.shown;
    other.outside.share = Some(60.0);
    other.outside.version += 1;
    other.later(HOUR).await?;
    let leave = RolloutTap::Leave(&old);
    assert_eq!(other.taps(leave).await?, refused);

    // Looking alone changes nothing on the page, and a step does.
    let old = menu.view().await?.shown;
    menu.later(HOUR).await?;
    assert_eq!(menu.view().await?.shown, old);
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    assert_eq!(menu.taps(RolloutTap::Leave(&old)).await?, refused);
    // Stopping counts from any page, and nobody takes that back from an old one before it happened.
    let old = menu.view().await?.shown;
    done(menu.taps(RolloutTap::Off).await?);
    assert_eq!(menu.taps(RolloutTap::Leave(&old)).await?, refused);
    menu.tick().await?;

    // It asks, and was paused since this page was read. A yes would end that.
    let (asks, shown) = (menu.asked().await?, menu.view().await?.shown);
    done(menu.taps(RolloutTap::Pause).await?);
    let yes = |shown| RolloutTap::Yes { asks: &asks, shown };
    assert_eq!(menu.taps(yes(&shown)).await?, refused);
    assert!(menu.view().await?.paused);
    let shown = menu.view().await?.shown;
    done(menu.taps(yes(&shown)).await?);
    assert!(!menu.view().await?.paused);
    Ok(())
}

impl Menu {
    async fn paused_flag(&self, pause: i64) -> Result<orchard_store::AfterPause> {
        use orchard_store::{PauseArtifact, PauseFlag};
        let view = self.view().await?;
        let artifact = PauseArtifact {
            id: self.flag.clone(),
            kind: flags(),
            places: vec![],
            flags: vec![PauseFlag {
                id: view.id,
                turn: view.turn,
                digest: self.digest.into(),
                now: self.now,
                reader: self.logs.as_ref().map(|_| order().policy),
            }],
        };
        self.desk
            .store
            .after_pause("home", &self.desk.project, pause, &[artifact], self.now)
            .await
    }
}

#[tokio::test]
async fn resume_rechecks_a_newer_turn_only_for_the_same_live_schedule() -> Result<()> {
    use orchard_store::{PauseArtifact, PauseFlag};
    let menu = Menu::at_ten().await?;
    let store = &menu.desk.store;
    let project = &menu.desk.project;
    done(store.pause(tap(), project, 0, Running::MayFinish).await?);
    let view = menu.view().await?;
    let preview = async |id: &str| {
        let artifact = PauseArtifact {
            id: id.into(),
            kind: flags(),
            places: vec![],
            flags: vec![PauseFlag {
                id: view.id.clone(),
                turn: view.turn - 1,
                digest: menu.digest.into(),
                now: menu.now,
                reader: None,
            }],
        };
        store
            .after_pause("home", project, 1, &[artifact], menu.now)
            .await
    };
    let stale = preview(&menu.flag).await?;
    assert!(stale.flags.is_empty());
    assert_eq!(stale.changed_flags.len(), 1);
    assert_eq!(stale.changed_flags[0].turn, view.turn);
    let foreign = preview(&menu.errors).await?;
    assert!(foreign.flags.is_empty() && foreign.changed_flags.is_empty());
    done(menu.leaves().await?);
    let ended = preview(&menu.flag).await?;
    assert!(ended.flags.is_empty() && ended.changed_flags.is_empty());
    Ok(())
}

#[tokio::test]
async fn resume_leaves_the_release_question_to_the_owner() -> Result<()> {
    for named in [false, true] {
        let mut menu = if named {
            named_menu("page", "ask me", &block(STEPS)).await?
        } else {
            let mut menu =
                Menu::designed(&design(&block(STEPS).replace("production", "ask me"))).await?;
            done(menu.approve(1, 1, 0, true).await?);
            menu
        };
        assert!(matches!(menu.tick().await?, Next::Stands(_)));
        let store = &menu.desk.store;
        let project = &menu.desk.project;
        done(store.pause(tap(), project, 0, Running::MayFinish).await?);
        let page = menu.paused_flag(1).await?;
        done(store.go_on(tap(), project, 1, &[]).await?);
        if named {
            merge_first_two(&mut menu).await?;
        } else {
            menu.merge().await?;
        }
        assert!(matches!(menu.later(DAY).await?, Next::Asks(Ask::IsLive(_))));
        assert!(menu.wrote.is_empty());
        assert!(
            page.flags.is_empty() && page.unchecked_flags.is_empty(),
            "named: {named}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn resume_checks_for_a_newer_design_behind_a_retry() -> Result<()> {
    let mut menu = Menu::open().await?;
    let moved = menu.begins().await?;
    menu.ends(&moved, ActionState::Refused).await?;
    assert!(matches!(menu.tick().await?, Next::Stands(Why::TriesAt(_))));
    let store = &menu.desk.store;
    let project = &menu.desk.project;
    done(store.pause(tap(), project, 0, Running::MayFinish).await?);
    assert_eq!(menu.paused_flag(1).await?.flags.len(), 1);
    done(
        store
            .revise(tap(), &menu.task, &design(&block(OTHER_STEPS)), 1)
            .await?,
    );
    assert!(menu.paused_flag(1).await?.flags.is_empty());
    done(store.go_on(tap(), project, 1, &[]).await?);
    assert_eq!(
        menu.later(HOUR).await?,
        Next::Stands(Why::Hold(Hold::NewerDesign))
    );
    Ok(())
}

#[tokio::test]
async fn resume_lists_a_retry_until_the_schedule_needs_the_owner() -> Result<()> {
    use orchard_core::rollout::WaitFor;
    let mut menu = Menu::open().await?;
    for attempt in 1..=3 {
        let moved = menu.begins().await?;
        menu.ends(&moved, ActionState::Refused).await?;
        menu.tick().await?;
        let store = &menu.desk.store;
        let project = &menu.desk.project;
        let pause = attempt;
        done(
            store
                .pause(tap(), project, attempt - 1, Running::MayFinish)
                .await?,
        );
        let page = menu.paused_flag(pause).await?;
        if attempt < 3 {
            assert_eq!(page.flags.len(), 1);
            assert_eq!(page.flags[0].waits, WaitFor::Retry);
        } else {
            assert!(page.flags.is_empty());
        }
        done(store.go_on(tap(), project, pause, &[]).await?);
        menu.now += HOUR;
    }
    assert_eq!(menu.tick().await?, Next::Asks(Ask::CannotMove));
    Ok(())
}

#[tokio::test]
async fn resume_leaves_a_scheduled_flag_to_its_schedule() -> Result<()> {
    use orchard_core::artifact::{Choice, Who};
    use orchard_store::{ChosenOver, PauseArtifact};
    let menu = Menu::at_ten().await?;
    let mut kind = flags();
    kind.acts.get_mut("turn_off").unwrap().who = Some(ChosenOver {
        choice: Choice {
            who: Who::ByItself,
            conditions: vec![],
            input: BTreeMap::new(),
            every_hours: None,
            ready: None,
            again: None,
        },
        says: "Turn it off".into(),
        by: "owner".into(),
        at: 5,
    });
    let artifact = PauseArtifact {
        id: menu.flag.clone(),
        kind,
        places: vec![],
        flags: vec![],
    };
    let store = &menu.desk.store;
    let project = &menu.desk.project;
    done(
        store
            .agree_to_kind(tap(), "file", "files", &BTreeMap::new(), None)
            .await?,
    );
    let flag = store.artifact("home", &menu.flag).await?.unwrap().artifact;
    let link = &flag.links[0];
    let access = store
        .link_access("home", &menu.flag, &menu.task, &artifact.kind)
        .await?
        .unwrap();
    let grant = orchard_store::AccessChange {
        link: link.id.clone(),
        number: link.number,
        shown: access.shown,
        action: "change".into(),
        allow: true,
    };
    done(
        store
            .set_access(tap(), &grant, &artifact.kind, menu.now)
            .await?,
    );
    done(store.pause(tap(), project, 0, Running::MayFinish).await?);
    let page = async || {
        store
            .after_pause(
                "home",
                project,
                1,
                std::slice::from_ref(&artifact),
                menu.now,
            )
            .await
    };
    let scheduled = page().await?;
    assert!(scheduled.rules.is_empty());
    assert_eq!(scheduled.unchecked.len(), 1);
    assert_eq!(scheduled.unchecked[0].action, "turn_off");
    done(menu.leaves().await?);
    let rules = page().await?.rules;
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].1.rule.action, "turn_off");
    assert!(
        rules[0].1.without_owner() && rules[0].1.may.is_ok(),
        "{rules:?}"
    );
    Ok(())
}

/// Neither a rule of the owner nor an agent with one, for as long as Orchard moves it.
#[tokio::test]
async fn nobody_else_moves_a_flag_with_a_schedule() -> Result<()> {
    let menu = Menu::at_ten().await?;
    let by_rule = async || {
        let wanted = ByRule {
            look: menu.look_at_flag().await?,
            what: ToActFor {
                artifact: &menu.flag,
                action: "roll_out",
                task: &menu.task,
                draft: None,
            },
            kind: &flags(),
            operation: &outside::request(),
            words: &|given, _| Ok((given.clone(), words())),
        };
        let store = &menu.desk.store;
        store.begin_by_rule("home", wanted, menu.now).await
    };
    assert_eq!(by_rule().await?, Allowed::No(NotNow::HasSchedule));
    done(menu.leaves().await?);
    assert_ne!(by_rule().await?, Allowed::No(NotNow::HasSchedule));
    Ok(())
}

/// A tap can come while the program of a move is about to write.
#[tokio::test]
async fn a_tap_stops_what_did_not_write_yet() -> Result<()> {
    for wants in ["pause", "off", "leave"] {
        let menu = Menu::open().await?;
        let place = AtPlace::Looked(menu.look_at_place().await?);
        let moved = menu.decide(menu.view().await?.turn, place).await?;
        let FlagMove::Now { id, .. } = &moved else {
            panic!("{moved:?}")
        };
        done(match wants {
            "pause" => menu.taps(RolloutTap::Pause).await?,
            "off" => menu.taps(RolloutTap::Off).await?,
            _ => menu.leaves().await?,
        });
        let store = &menu.desk.store;
        assert!(
            !store.may_still_move("home", id, Schedule, menu.now).await?,
            "{wants:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn another_design_holds_it_and_its_approval_ends_the_old_right() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    let slower = design(&block("10% for 24 hours, 20% for 2 days, 100% for 1 day"));
    let store = &menu.desk.store;
    done(store.revise(tap(), &menu.task, &slower, 1).await?);
    assert_eq!(
        menu.later(DAY).await?,
        Next::Stands(Why::Hold(Hold::NewerDesign))
    );
    assert_eq!(menu.wrote, [10.0]);

    // Without the right for the new one, nobody would watch what is open.
    let open = menu.approve(2, 2, 1, false).await?;
    assert_eq!(open, Tapped::Refused(Refusal::FlagIsOpen("menu".into())));
    let first = menu.view().await?.id;
    done(menu.approve(2, 2, 1, true).await?);
    assert_ne!(menu.view().await?.id, first);
    let old = menu.desk.store.rollout("home", &first).await?.unwrap();
    assert_eq!(old.ended.unwrap().0, RolloutEnd::Replaced);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [10.0, 20.0]);
    Ok(())
}

/// Going on is a tap of its own, also after the approval of another design.
#[tokio::test]
async fn a_pause_stays_after_another_approval() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    menu.approves_other_steps().await?;
    assert!(menu.view().await?.paused);
    let paused = Next::Stands(Why::Hold(Hold::Owner));
    assert_eq!(menu.later(3 * DAY).await?, paused);
    assert_eq!(menu.wrote, [10.0]);
    done(menu.goes_on().await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [10.0, 20.0]);
    Ok(())
}

/// The first approval says nothing about the flag, and its yes comes later.
#[tokio::test]
async fn a_pause_stays_until_a_yes_that_comes_after_the_approval() -> Result<()> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    menu.tick().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    let store = &menu.desk.store;
    let other = block(OTHER_STEPS);
    done(store.revise(tap(), &menu.task, &design(&other), 1).await?);
    done(menu.approve(2, 2, 1, false).await?);
    assert_eq!(menu.view().await?.ended.unwrap().0, RolloutEnd::Replaced);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    let before = menu.before().await?;
    let rights = [MayMove {
        before: before.as_deref(),
        ..menu.may_move(&other)
    }];
    let store = &menu.desk.store;
    done(store.let_move(tap(), &menu.task, (2, 2), &rights).await?);
    let paused = Next::Stands(Why::Hold(Hold::Owner));
    assert_eq!(menu.later(DAY).await?, paused);
    assert!(menu.wrote.is_empty());
    Ok(())
}

/// Its program failed until now, so people still have the flag.
#[tokio::test]
async fn off_goes_on_after_another_approval_until_the_flag_shows_it() -> Result<()> {
    let again = Next::Asks(Ask::Again(10.0));
    for by_owner in [true, false] {
        let mut menu = Menu::at_ten().await?;
        match by_owner {
            true => done(menu.taps(RolloutTap::Off).await?),
            false => menu.worst = 0.5,
        }
        menu.now += HOUR;
        let off = menu.begins().await?;
        menu.ends(&off, ActionState::Refused).await?;
        menu.worst = 0.0;
        menu.approves_other_steps().await?;
        assert_eq!(menu.later(HOUR).await?, again, "{by_owner}");
        assert_eq!(menu.wrote, [10.0, 0.0], "{by_owner}");
        assert_eq!(menu.later(3 * DAY).await?, again, "{by_owner}");
        assert_eq!(menu.wrote, [10.0, 0.0], "{by_owner}");
    }

    // The artifact type does something else for it since, which only the owner's own "off" agrees to.
    let mut menu = Menu::at_ten().await?;
    done(menu.taps(RolloutTap::Off).await?);
    menu.approves_other_steps().await?;
    menu.digest = "what set and off do now";
    assert_eq!(menu.tick().await?, again);
    Ok(())
}

/// Whoever turned it off, it begins again with a tap that says so and not with the next design.
#[tokio::test]
async fn a_flag_that_is_off_asks_once_more_after_another_approval() -> Result<()> {
    let again = Next::Asks(Ask::Again(10.0));
    for by_owner in [true, false] {
        let mut menu = Menu::at_ten().await?;
        match by_owner {
            true => done(menu.taps(RolloutTap::Off).await?),
            false => menu.worst = 0.5,
        }
        assert_eq!(menu.later(HOUR).await?, again);
        menu.worst = 0.0;
        menu.approves_other_steps().await?;
        assert_eq!(menu.tick().await?, again, "{by_owner}");
        assert_eq!(menu.later(3 * DAY).await?, again, "{by_owner}");
        assert_eq!(menu.wrote, [10.0, 0.0], "{by_owner}");
        let shown = menu.asked().await?;
        done(menu.yes(&shown).await?);
        assert_eq!(menu.tick().await?, watching(0, DAY));
        assert_eq!(menu.wrote, [10.0, 0.0, 10.0], "{by_owner}");
    }
    Ok(())
}

#[tokio::test]
async fn a_move_by_hand_still_asks_after_another_approval() -> Result<()> {
    // Orchard saw it before the approval, or only after it.
    for seen in [true, false] {
        let mut menu = Menu::at_ten().await?;
        menu.by_hand(30.0);
        let asks = Next::Asks(Ask::MovedByHand(30.0));
        if seen {
            assert_eq!(menu.later(HOUR).await?, asks);
        }
        menu.approves_other_steps().await?;
        assert_eq!(menu.tick().await?, asks, "{seen}");
        assert_eq!(menu.later(3 * DAY).await?, asks, "{seen}");
        assert_eq!(menu.wrote, [10.0], "{seen}");
        let shown = menu.asked().await?;
        done(menu.yes(&shown).await?);
        assert_eq!(menu.tick().await?, watching(0, 2 * DAY));
    }
    Ok(())
}

#[tokio::test]
async fn a_lost_answer_still_asks_after_another_approval() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.now += DAY;
    let lost = menu.begins().await?;
    menu.ends(&lost, ActionState::Unsure).await?;
    menu.approves_other_steps().await?;
    let asks = Next::Asks(Ask::Unsure);
    assert_eq!(menu.tick().await?, asks);
    assert_eq!(menu.later(3 * DAY).await?, asks);
    assert_eq!(menu.started().await?, 2);
    // It asks after a third design as well.
    let third = design(&block(STEPS));
    let store = &menu.desk.store;
    done(store.revise(tap(), &menu.task, &third, 2).await?);
    done(menu.approve(3, 3, 2, true).await?);
    assert_eq!(menu.tick().await?, asks);
    let shown = menu.asked().await?;
    done(menu.yes(&shown).await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    Ok(())
}

#[tokio::test]
async fn what_failed_three_times_still_asks_after_another_approval() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.now += DAY;
    for _ in 0..3 {
        let failed = menu.begins().await?;
        menu.ends(&failed, ActionState::Refused).await?;
        menu.now += HOUR;
    }
    assert_eq!(menu.tick().await?, Next::Asks(Ask::CannotMove));
    menu.approves_other_steps().await?;
    assert_eq!(menu.later(DAY).await?, Next::Asks(Ask::CannotMove));
    assert_eq!(menu.started().await?, 1, "nothing was tried since");
    Ok(())
}

/// A task that comes back is the same task, so nothing about its flag is answered.
#[tokio::test]
async fn what_holds_a_flag_holds_it_after_its_task_was_dropped() -> Result<()> {
    let again = Next::Asks(Ask::Again(10.0));
    for by_owner in [true, false] {
        let mut menu = Menu::at_ten().await?;
        match by_owner {
            true => done(menu.taps(RolloutTap::Off).await?),
            false => menu.worst = 0.5,
        }
        assert_eq!(menu.later(HOUR).await?, again);
        menu.worst = 0.0;
        menu.is_dropped_for_a_while().await?;
        assert_eq!(menu.view().await?.ended.unwrap().0, RolloutEnd::Over);
        menu.approves_other_steps().await?;
        assert_eq!(menu.tick().await?, again, "{by_owner}");
        assert_eq!(menu.wrote, [10.0, 0.0], "{by_owner}");
    }

    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    menu.tick().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    menu.is_dropped_for_a_while().await?;
    menu.approves_other_steps().await?;
    let paused = Next::Stands(Why::Hold(Hold::Owner));
    assert_eq!(menu.tick().await?, paused);
    assert!(menu.wrote.is_empty());
    Ok(())
}

/// Going back to an older Orchard ends every right while people have the flag.
#[tokio::test]
async fn what_holds_a_flag_holds_it_after_an_older_orchard() -> Result<()> {
    let all = ["pause", "off", "lost", "a number"];
    for (holds, looks) in all.map(|holds| [(holds, false), (holds, true)]).concat() {
        let mut menu = Menu::at_ten().await?;
        menu.now += DAY;
        match holds {
            "pause" => done(menu.taps(RolloutTap::Pause).await?),
            "off" => {
                done(menu.taps(RolloutTap::Off).await?);
                let off = menu.begins().await?;
                menu.ends(&off, ActionState::Refused).await?;
            }
            "lost" => {
                let lost = menu.begins().await?;
                menu.ends(&lost, ActionState::Unsure).await?;
            }
            // It crossed its limit while nobody read it, and nobody knows since when.
            _ => menu.worst = 0.5,
        }
        menu.went_back().await?;
        let read_to = menu.view().await?.at.read_to;
        menu.now += HOUR;
        if looks {
            assert!(menu.sees_who_has().await?);
            assert_eq!(menu.left_behind().await?, (1, true), "{holds}");
        }
        menu.approves_other_steps().await?;
        // Somebody had it all the while, so the numbers since then count.
        assert_eq!(menu.view().await?.at.read_to, read_to, "{holds}");
        let (says, wrote) = match holds {
            "pause" => (Next::Stands(Why::Hold(Hold::Owner)), &[10.0][..]),
            "lost" => (Next::Asks(Ask::Unsure), &[10.0][..]),
            _ => (Next::Asks(Ask::Again(10.0)), &[10.0, 0.0][..]),
        };
        assert_eq!(menu.tick().await?, says, "{holds}");
        assert_eq!(menu.later(DAY).await?, says, "{holds}");
        assert_eq!(menu.wrote, wrote, "{holds}");
    }
    Ok(())
}

/// Nobody watches it then, so the owner hears of it as long as somebody can have it.
#[tokio::test]
async fn a_flag_that_an_older_orchard_left_behind_asks_until_the_owner_answers() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.went_back().await?;
    assert_eq!(menu.left_behind().await?, (1, false), "nobody looked since");
    menu.now += HOUR;
    assert!(menu.sees_who_has().await?, "the first look is news");
    assert_eq!(menu.left_behind().await?, (1, true));
    menu.now += HOUR;
    assert!(!menu.sees_who_has().await?, "it is as it was");
    menu.by_hand(0.0);
    assert!(menu.sees_who_has().await?);
    assert_eq!(menu.left_behind().await?, (1, false), "it is off");
    menu.outside.share = None;
    assert!(menu.sees_who_has().await?);
    assert_eq!(menu.left_behind().await?, (1, true), "it can be open");
    let old = menu.view().await?.shown;
    menu.by_hand(20.0);
    assert!(menu.sees_who_has().await?);

    // Only the yes with its sentence lets anything move it again.
    let shown = menu.view().await?.shown;
    for wants in [
        RolloutTap::Pause,
        RolloutTap::Off,
        RolloutTap::GoOn(&shown),
        RolloutTap::Yes {
            asks: "again 10%",
            shown: &shown,
        },
        RolloutTap::Leave(&old),
    ] {
        let tapped = menu.taps(wants).await?;
        assert_eq!(tapped, Tapped::Refused(Refusal::Outdated), "{wants:?}");
    }
    assert_eq!(menu.left_behind().await?, (1, true));
    done(menu.leaves().await?);
    let ended = menu.view().await?.ended.unwrap();
    assert_eq!((ended.0, ended.2), (RolloutEnd::Left, menu.now));
    assert_eq!(menu.left_behind().await?, (0, false));
    menu.now += HOUR;
    menu.sees_who_has().await?;
    assert_eq!(menu.left_behind().await?, (0, false));
    assert_eq!(menu.wrote, [10.0], "nothing moved it");

    // One that the owner dropped knowingly is no such flag, and a new yes is an answer too.
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    menu.tick().await?;
    menu.is_dropped_for_a_while().await?;
    menu.by_hand(10.0);
    menu.now += HOUR;
    menu.sees_who_has().await?;
    assert_eq!(menu.left_behind().await?, (0, false));
    let mut menu = Menu::at_ten().await?;
    menu.went_back().await?;
    menu.now += HOUR;
    menu.sees_who_has().await?;
    menu.approves_other_steps().await?;
    assert_eq!(menu.left_behind().await?, (0, false));
    assert_eq!(menu.tick().await?, watching(0, DAY));
    Ok(())
}

/// Nobody had it when the right ended, and somebody else opened it since. What was measured before Orchard
/// saw them says nothing about them, and what was measured since does.
#[tokio::test]
async fn a_look_at_a_flag_left_behind_makes_no_old_number_count() -> Result<()> {
    for looks in 0..3 {
        let mut menu = Menu::designed(&design(&block(STEPS))).await?;
        done(menu.approve(1, 1, 0, true).await?);
        menu.tick().await?;
        menu.went_back().await?;
        menu.now += HOUR;
        menu.by_hand(20.0);
        let mut first = None;
        for _ in 0..looks {
            menu.now += HOUR;
            menu.sees_who_has().await?;
            first.get_or_insert(menu.now);
        }
        menu.now += HOUR;
        menu.approves_other_steps().await?;
        let read_to = menu.view().await?.at.read_to;
        assert_eq!(read_to, first.unwrap_or(menu.now), "{looks}");
    }
    Ok(())
}

/// The clock was ahead while Orchard read the numbers, and somebody set it right. A limit that was crossed
/// since still turns the flag off.
#[tokio::test]
async fn a_corrected_clock_hides_no_crossed_limit_of_a_flag_left_behind() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.now -= 10 * DAY;
    menu.went_back().await?;
    menu.now += HOUR;
    menu.sees_who_has().await?;
    let looked = menu.now;
    menu.now += HOUR;
    menu.approves_other_steps().await?;
    assert_eq!(menu.view().await?.at.read_to, looked);
    menu.worst = 0.5;
    assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);
    Ok(())
}

/// Nobody could read it before either, so nothing about the flag itself is different.
#[tokio::test]
async fn an_open_page_hears_that_nobody_watches_a_flag() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.outside.share = None;
    menu.later(HOUR).await?;
    menu.went_back().await?;
    for hears in [true, false] {
        menu.now += HOUR;
        let store = &menu.desk.store;
        let before = store.changes("home", None).await?.cursor;
        assert_eq!(menu.sees_who_has().await?, hears);
        let heard = store.changes("home", Some(before)).await?;
        assert_eq!(heard.projects.contains(&menu.desk.project), hears);
        assert_eq!(menu.left_behind().await?, (1, true));
    }
    Ok(())
}

/// The older Orchard can have run once more after a look, and what it did then nobody saw either.
#[tokio::test]
async fn going_back_once_more_makes_the_next_look_the_first_one() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.went_back().await?;
    menu.now += HOUR;
    menu.sees_who_has().await?;
    assert_eq!(menu.left_behind().await?, (1, true));
    menu.went_back().await?;
    assert_eq!(menu.left_behind().await?, (1, false), "nobody looked since");
    menu.now += 1;
    assert!(menu.sees_who_has().await?);
    assert_eq!(menu.left_behind().await?, (1, true));
    Ok(())
}

/// The page shows one right for a flag, and its question is gone with the yes.
#[tokio::test]
async fn once_it_is_allowed_again_only_the_new_right_is_shown() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.went_back().await?;
    menu.now += HOUR;
    menu.sees_who_has().await?;
    let old = menu.view().await?;
    done(lets(&menu, (1, 1), &[(&menu.flag, &block(STEPS))]).await?);
    let new = menu.view().await?;
    assert_ne!(new.id, old.id);
    assert_eq!((new.ended, new.publication), (None, old.publication));
    Ok(())
}

#[tokio::test]
async fn allowing_a_flag_again_keeps_the_owners_earlier_decision_to_move_it() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    let first = menu.last_right().await?;
    done(menu.leaves().await?);
    done(lets(&menu, (1, 1), &[(&menu.flag, &block(STEPS))]).await?);
    let second = menu.last_right().await?;
    menu.went_back().await?;
    menu.now += HOUR;
    menu.sees_who_has().await?;
    done(lets(&menu, (1, 1), &[(&menu.flag, &block(STEPS))]).await?);

    let store = &menu.desk.store;
    let all = store.rollouts_of("home", &menu.task).await?;
    let [left, live] = &all[..] else {
        panic!(
            "expected the owner's decision and the new right, got {} rows",
            all.len()
        )
    };
    assert_eq!(left.id, first);
    assert_eq!(left.ended.as_ref().unwrap().0, RolloutEnd::Left);
    assert_ne!(live.id, second);
    assert!(live.ended.is_none());
    assert!(store.rollouts_left_behind("home").await?.is_empty());
    assert_eq!(store.rollouts("home").await?.len(), 1);
    Ok(())
}

/// Another task got the flag after this page was read, and then the owner took it over. The page still says
/// what Orchard would do, but the owner did not say it to a flag that is theirs.
#[tokio::test]
async fn an_old_page_takes_no_flag_back_that_the_owner_took_from_another_task() -> Result<()> {
    for had_one in [true, false] {
        let mut menu = Menu::designed(&design(&block(STEPS))).await?;
        let at = if had_one {
            done(menu.approve(1, 1, 0, true).await?);
            done(menu.leaves().await?);
            let other = design(&block(OTHER_STEPS));
            let store = &menu.desk.store;
            done(store.revise(tap(), &menu.task, &other, 1).await?);
            (2, 2, 1)
        } else {
            (1, 1, 0)
        };
        let old = menu.before().await?;
        assert_eq!(old.is_some(), had_one);

        let other = new_task(&menu.desk, &design(&block(STEPS))).await?;
        for theirs in ["menu", "production", "errors"] {
            link(&menu.desk.store, "home", linked(theirs, &other)).await?;
        }
        let first = std::mem::replace(&mut menu.task, other);
        done(menu.approve(1, 1, 0, true).await?);
        menu.now += HOUR;
        let live = std::mem::replace(&mut menu.task, first.clone());
        let while_it_opens = menu.before().await?;
        menu.task = live;
        done(menu.leaves().await?);
        menu.task = first;
        for page in [&old, &while_it_opens] {
            let approved = menu.approve_from(page.as_deref(), at, true).await?;
            assert_eq!(approved, Tapped::Refused(Refusal::Outdated), "{had_one}");
        }
        done(menu.approve(at.0, at.1, at.2, true).await?);
    }
    Ok(())
}

/// Somebody turned it off meanwhile, so a number until then was about nobody. As with a flag that Orchard
/// moves.
#[tokio::test]
async fn what_was_measured_while_a_flag_left_behind_was_off_never_counts() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.went_back().await?;
    menu.by_hand(0.0);
    for later in [HOUR, DAY] {
        menu.now += later;
        menu.sees_who_has().await?;
    }
    let still_off = menu.now;
    menu.by_hand(20.0);
    menu.now += HOUR;
    menu.sees_who_has().await?;
    menu.approves_other_steps().await?;
    assert_eq!(menu.view().await?.at.read_to, still_off);
    Ok(())
}

/// Its brief is approved, and Orchard moves neither of its flags yet.
async fn with_two_flags() -> Result<(Menu, String, [String; 2])> {
    let menu = block(STEPS);
    let strip = menu.replace("flag: menu", "flag: strip");
    let both = design(&format!("{menu}\n```\n\n```rollout\n{strip}"));
    let mut desk = Menu::designed(&both).await?;
    let other = link(&desk.desk.store, "home", linked("strip", &desk.task)).await?;
    done(desk.approve(1, 1, 0, false).await?);
    Ok((desk, other.artifact, [menu, strip]))
}

/// The yes to these flags of an approval, from a page of now.
async fn lets(menu: &Menu, at: (i64, i64), flags: &[(&str, &str)]) -> Result<Tapped<()>> {
    let store = &menu.desk.store;
    let before = store.flags_before("home", &menu.task).await?;
    let rights = flags.iter().map(|&(flag, schedule)| MayMove {
        flag,
        before: (before.iter().find(|one| one.flag == flag)).map(|one| &*one.shown),
        ..menu.may_move(schedule)
    });
    let rights: Vec<_> = rights.collect();
    store.let_move(tap(), &menu.task, at, &rights).await
}

#[tokio::test]
async fn a_later_yes_leaves_out_only_a_flag_whose_right_has_its_end() -> Result<()> {
    let refused = Tapped::Refused(Refusal::Outdated);
    let (mut menu, strip, [of_menu, of_strip]) = with_two_flags().await?;
    let flag = menu.flag.clone();
    let one = [(&*flag, &*of_menu)];
    let both = [one[0], (&*strip, &*of_strip)];
    assert_eq!(
        lets(&menu, (1, 1), &one).await?,
        refused,
        "it never had one"
    );
    done(lets(&menu, (1, 1), &both).await?);
    assert_eq!(
        lets(&menu, (1, 1), &one).await?,
        refused,
        "Orchard moves it"
    );
    menu.went_back().await?;
    assert_eq!(lets(&menu, (1, 1), &one).await?, refused, "nobody answered");

    menu.flag = strip.clone();
    menu.by_hand(20.0);
    menu.now += HOUR;
    assert!(menu.sees_who_has().await?);
    let all = menu.desk.store.rollouts_of("home", &menu.task).await?;
    let [_, left] = &all[..] else {
        panic!("{all:?}")
    };
    assert!(left.unwatched);
    let leaves = RolloutTap::Leave(&left.shown);
    let store = &menu.desk.store;
    done(store.tap_rollout(tap(), &left.id, leaves, menu.now).await?);
    done(lets(&menu, (1, 1), &one).await?);
    let live = store.rollouts("home").await?;
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].flag, flag, "and the owner still moves the other");
    Ok(())
}

/// The brief of now says nothing about it, and its question still has to say which flag it is.
#[tokio::test]
async fn a_flag_left_behind_is_shown_beside_those_of_a_newer_approval() -> Result<()> {
    let (mut menu, strip, [of_menu, of_strip]) = with_two_flags().await?;
    let flag = menu.flag.clone();
    done(lets(&menu, (1, 1), &[(&flag, &of_menu), (&strip, &of_strip)]).await?);
    menu.went_back().await?;
    menu.now += HOUR;
    let store = &menu.desk.store;
    done(
        store
            .revise(tap(), &menu.task, &design(&of_strip), 1)
            .await?,
    );
    let shown = Approve {
        revision: 2,
        newest: 2,
        publication: 1,
        plan: menu.desk.plan(&menu.task).await?.version,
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
    let approved = store.approve(tap(), &menu.task, shown).await?;
    assert!(matches!(approved, Tapped::Done(_)), "{approved:?}");
    done(lets(&menu, (2, 2), &[(&strip, &of_strip)]).await?);
    let all = store.rollouts_of("home", &menu.task).await?;
    let all: Vec<_> = (all.iter().map(|one| (&*one.flag, one.publication))).collect();
    assert_eq!(all, [(&*flag, 1), (&*strip, 2)]);
    Ok(())
}

/// The clock was set right between the last look and going back. That look is still none after the end.
#[tokio::test]
async fn a_look_before_going_back_is_no_later_one_after_the_clock_was_set_back() -> Result<()> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    menu.now += HOUR;
    menu.tick().await?;
    menu.now -= HOUR / 2;
    menu.went_back().await?;
    menu.now += HOUR;
    menu.by_hand(20.0);
    menu.sees_who_has().await?;
    menu.approves_other_steps().await?;
    assert_eq!(menu.view().await?.at.read_to, menu.now);
    Ok(())
}

/// The clock was set back, so the end of the right is in the future.
#[tokio::test]
async fn a_flag_left_behind_is_told_whatever_the_clock_says() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.went_back().await?;
    menu.now -= DAY;
    assert!(menu.sees_who_has().await?);
    assert_eq!(menu.left_behind().await?, (1, true));
    Ok(())
}

/// The pause before the next try belongs to the right before. Nothing makes "off" wait.
#[tokio::test]
async fn an_approval_never_delays_off() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.worst = 0.5;
    for _ in 0..5 {
        menu.now += 2 * HOUR;
        let off = menu.begins().await?;
        menu.ends(&off, ActionState::Refused).await?;
    }
    menu.now += 60_000;
    let waits = menu.tick().await?;
    assert!(matches!(waits, Next::Stands(Why::TriesAt(_))), "{waits:?}");
    menu.approves_other_steps().await?;
    assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);
    Ok(())
}

/// The owner took the flag over while a step was unsettled, and gives it back.
#[tokio::test]
async fn a_step_that_nobody_knows_about_asks_also_after_the_owner_had_the_flag() -> Result<()> {
    for runs in [true, false] {
        let mut menu = Menu::open().await?;
        let step = menu.begins().await?;
        if !runs {
            menu.ends(&step, ActionState::Unsure).await?;
        }
        done(menu.leaves().await?);
        menu.approves_other_steps().await?;
        let says = menu.later(HOUR).await?;
        match runs {
            true => assert_eq!(says, Next::Stands(Why::Moving)),
            false => assert_eq!(says, Next::Asks(Ask::Unsure)),
        }
        assert_eq!(menu.started().await?, 1, "{runs}");
    }
    // Whatever surely did not happen is over with the right.
    let mut menu = Menu::open().await?;
    for _ in 0..3 {
        let failed = menu.begins().await?;
        menu.ends(&failed, ActionState::Refused).await?;
        menu.now += HOUR;
    }
    done(menu.leaves().await?);
    menu.approves_other_steps().await?;
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// "Off" runs while the owner takes the flag over and gives it back.
#[tokio::test]
async fn off_that_runs_while_the_owner_has_the_flag_is_no_step() -> Result<()> {
    let again = Next::Asks(Ask::Again(10.0));
    for by_owner in [true, false] {
        for works in [true, false] {
            let mut menu = Menu::at_ten().await?;
            match by_owner {
                true => done(menu.taps(RolloutTap::Off).await?),
                false => menu.worst = 0.5,
            }
            menu.now += HOUR;
            let off = menu.begins().await?;
            let store = &menu.desk.store;
            let FlagMove::Now { id, .. } = &off else {
                unreachable!()
            };
            assert!(store.may_still_move("home", id, Schedule, menu.now).await?);
            done(menu.leaves().await?);
            menu.approves_other_steps().await?;
            assert_eq!(menu.tick().await?, Next::Stands(Why::Moving));
            menu.worst = 0.0;
            if works {
                menu.write(&off);
                menu.ends(&off, ActionState::Did).await?;
            } else {
                menu.ends(&off, ActionState::Refused).await?;
            }
            assert_eq!(menu.later(HOUR).await?, again, "{by_owner} {works}");
            assert_eq!(menu.later(DAY).await?, again, "{by_owner} {works}");
            assert_eq!(menu.wrote, [10.0, 0.0], "{by_owner} {works}");
        }
    }
    Ok(())
}

/// "Off" fails in the moment between the page that the Host compared and the approval.
#[tokio::test]
async fn an_approval_counts_only_while_the_last_move_stands_as_it_was_on_screen() -> Result<()> {
    for ends in [ActionState::Refused, ActionState::Unsure, ActionState::Did] {
        let mut menu = Menu::at_ten().await?;
        done(menu.taps(RolloutTap::Off).await?);
        menu.now += HOUR;
        let off = menu.begins().await?;
        done(menu.leaves().await?);
        let store = &menu.desk.store;
        let other = design(&block(OTHER_STEPS));
        done(store.revise(tap(), &menu.task, &other, 1).await?);
        let runs = menu.before().await?;
        menu.ends(&off, ends).await?;
        let approved = menu.approve_from(runs.as_deref(), (2, 2, 1), true).await?;
        assert_eq!(approved, Tapped::Refused(Refusal::Outdated), "{ends:?}");
        assert_eq!(menu.view().await?.ended.unwrap().0, RolloutEnd::Left);
    }
    Ok(())
}

/// Orchard gave it to nobody yet, and somebody else did. Whatever would end its right asks the owner
/// first, or an open flag would be left without anybody who watches it.
#[tokio::test]
async fn nothing_ends_the_right_for_a_flag_that_somebody_else_opened() -> Result<()> {
    // It has 30%, or nobody can read it any more.
    for share in [Some(30.0), None] {
        let mut menu = Menu::designed(&design(&block(STEPS))).await?;
        done(menu.approve(1, 1, 0, true).await?);
        menu.tick().await?;
        let (store, project) = (&menu.desk.store, menu.desk.project.clone());
        let aim = Aim {
            name: "Lunch",
            goal: "There is lunch",
            reached_when: "Somebody eats it",
            wanted_by: None,
        };
        let initiative = done(store.create_initiative(tap(), &project, aim).await?);
        let moved = store.move_task(tap(), &menu.task, None, Some(&initiative));
        done(moved.await?);
        let other = design(&block(OTHER_STEPS));
        done(store.revise(tap(), &menu.task, &other, 1).await?);
        menu.outside.share = share;
        menu.outside.version += 1;
        menu.later(HOUR).await?;
        let one = menu.view().await?;
        assert_eq!((one.at.share, one.seen), (0.0, share));

        let open = || Refusal::FlagIsOpen("menu".into());
        menu.outside.share = Some(30.0);
        let approved = menu.approve(2, 2, 1, false).await?;
        assert_eq!(approved, Tapped::Refused(open()), "{share:?}");
        let store = &menu.desk.store;
        let shown = Dropping {
            publication: 1,
            ..Default::default()
        };
        let dropped = store.drop_task(tap(), &menu.task, shown).await?;
        assert!(matches!(dropped, Tapped::Refused(why) if why == open()));
        let shown = store.archiving("home", &project).await?;
        let seen = SeenArchiving {
            newest: shown.newest,
            stops: &[],
            open_tasks: shown.open_tasks,
            pull_requests: &[],
            waited_for_by: &[],
        };
        let archived = store.archive_project(tap(), &project, seen).await?;
        assert_eq!(shown.flags.len(), 1);
        let flag = &shown.flags[0];
        assert_eq!(flag.flag, "menu");
        assert_eq!(flag.task, menu.task);
        assert_eq!(flag.artifact, one.flag);
        assert_eq!(flag.id, one.id);
        assert_eq!(flag.turn, one.turn);
        assert_eq!(flag.shown, one.shown);
        assert_eq!(flag.share.as_deref(), share.map(|_| "30%"));
        assert_eq!(
            archived,
            Tapped::Refused(Refusal::ArchiveBlocked {
                half_sent: Vec::new(),
                flags: shown.flags,
            })
        );
        let shown = store.initiative("home", &initiative).await?.unwrap();
        let all = shown.warning.unwrap();
        let states = |told: &BTreeMap<String, Told>| -> BTreeMap<String, String> {
            let told = told.iter();
            told.map(|(task, told)| (task.clone(), told.state.clone()))
                .collect()
        };
        let complete = Completing {
            version: shown.version,
            results: &all.results,
            open: &states(&all.open),
            unchecked: &states(&all.unchecked),
            waited_for_by: &all.waited_for_by,
        };
        let completed = store.complete(tap(), &initiative, complete).await?;
        assert!(matches!(completed, Tapped::Refused(why) if why == open()));
        assert!(menu.view().await?.ended.is_none(), "{share:?}");

        // One tap is enough, and then the owner has it.
        done(menu.leaves().await?);
        done(menu.approve(2, 2, 1, false).await?);
    }
    Ok(())
}

/// Nobody had the flag when its right ended, and somebody opens it by hand much later.
#[tokio::test]
async fn numbers_from_before_somebody_had_the_flag_do_not_count() -> Result<()> {
    let mut menu = Menu::open().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    menu.tick().await?;
    menu.is_dropped_for_a_while().await?;
    menu.now += 60 * DAY;
    menu.by_hand(30.0);
    menu.approves_other_steps().await?;
    assert_eq!(menu.view().await?.at.read_to, menu.now);
    Ok(())
}

/// The steps can be other ones, so what was good before says nothing about them.
#[tokio::test]
async fn the_time_of_a_step_begins_again_with_another_approval() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    assert_eq!(menu.later(20 * HOUR).await?, watching(20 * HOUR, DAY));
    menu.approves_other_steps().await?;
    assert_eq!(menu.later(5 * HOUR).await?, watching(5 * HOUR, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// Orchard stops while the program of the old right runs. Nobody knows what it did, whatever was
/// approved in between.
#[tokio::test]
async fn a_step_that_runs_while_another_design_is_approved_is_not_taken_for_undone() -> Result<()> {
    for wrote in [true, false] {
        let mut menu = Menu::at_ten().await?;
        menu.now += DAY;
        let runs = menu.begins().await?;
        let FlagMove::Now { id, .. } = &runs else {
            unreachable!()
        };
        let store = &menu.desk.store;
        assert!(store.may_still_move("home", id, Schedule, menu.now).await?);
        menu.approves_other_steps().await?;
        assert!(menu.view().await?.may_be_open);
        assert_eq!(menu.tick().await?, Next::Stands(Why::Moving));
        assert_eq!(menu.started().await?, 2, "nothing begins beside it");

        if wrote {
            menu.write(&runs);
        }
        menu.desk.restart().await?;
        let store = &menu.desk.store;
        let lost = store.cut_off_actions("home", "Orchard ended.", menu.now);
        assert_eq!(lost.await?, 1);
        let says = menu.later(HOUR).await?;
        match wrote {
            true => assert_eq!(menu.view().await?.at.share, 50.0),
            false => assert_eq!(says, Next::Asks(Ask::Unsure)),
        }
        menu.later(HOUR).await?;
        assert_eq!(menu.started().await?, 2, "{wrote}");
    }
    Ok(())
}

/// The program asks once more right before it writes, and by then its right is over.
#[tokio::test]
async fn a_step_of_the_old_right_does_not_begin_under_the_new_one() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.now += DAY;
    let up = menu.begins().await?;
    menu.approves_other_steps().await?;
    let store = &menu.desk.store;
    let FlagMove::Now { id, .. } = &up else {
        unreachable!()
    };
    assert!(!store.may_still_move("home", id, Schedule, menu.now).await?);
    menu.ends(&up, ActionState::Refused).await?;
    menu.later(HOUR).await?;
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [10.0, 20.0]);

    // Turning it off needs no more than that somebody wanted it.
    let mut menu = Menu::at_ten().await?;
    done(menu.taps(RolloutTap::Off).await?);
    let off = menu.begins().await?;
    menu.approves_other_steps().await?;
    let store = &menu.desk.store;
    let FlagMove::Now { id, .. } = &off else {
        unreachable!()
    };
    assert!(store.may_still_move("home", id, Schedule, menu.now).await?);
    Ok(())
}

/// Two tabs are open, and the older one shows the flag as it was.
#[tokio::test]
async fn an_approval_from_an_old_page_gives_no_right() -> Result<()> {
    let refused = Tapped::Refused(Refusal::Outdated);
    for since in ["pause", "off", "leave", "by hand", "up", "lost"] {
        let mut menu = Menu::at_ten().await?;
        let other = design(&block(OTHER_STEPS));
        if since == "up" {
            menu.now += DAY;
        }
        if since == "lost" {
            menu.now += DAY;
            menu.begins().await?;
        }
        let old = menu.before().await?;
        assert!(old.is_some());
        match since {
            "pause" => done(menu.taps(RolloutTap::Pause).await?),
            "off" => done(menu.taps(RolloutTap::Off).await?),
            "leave" => done(menu.leaves().await?),
            "by hand" => {
                menu.by_hand(30.0);
                menu.later(HOUR).await?;
            }
            "up" => drop(menu.begins().await?),
            _ => {
                let store = &menu.desk.store;
                store
                    .cut_off_actions("home", "Orchard ended.", menu.now)
                    .await?;
            }
        }
        let store = &menu.desk.store;
        done(store.revise(tap(), &menu.task, &other, 1).await?);
        let one = menu.view().await?;
        for before in [old.as_deref(), None] {
            let approved = menu.approve_from(before, (2, 2, 1), true).await?;
            assert_eq!(approved, refused, "{since}");
        }
        assert_eq!(menu.view().await?, one, "{since}");
        // Nothing of the approval was kept either, so the same one counts from the page of now.
        done(menu.approve(2, 2, 1, true).await?);
    }
    Ok(())
}

#[tokio::test]
async fn a_yes_after_the_approval_counts_from_no_old_page_either() -> Result<()> {
    let refused = Tapped::Refused(Refusal::Outdated);
    let whole = block(STEPS);
    let mut menu = Menu::designed(&design(&whole)).await?;
    done(menu.approve(1, 1, 0, false).await?);
    let lets = async |menu: &Menu, before: Option<&str>| {
        let rights = [MayMove {
            before,
            ..menu.may_move(&whole)
        }];
        let store = &menu.desk.store;
        store.let_move(tap(), &menu.task, (1, 1), &rights).await
    };
    // It got its yes in another tab, and was paused there.
    done(lets(&menu, None).await?);
    menu.tick().await?;
    done(menu.taps(RolloutTap::Pause).await?);
    let one = menu.view().await?;
    assert_eq!(lets(&menu, None).await?, refused);
    assert_eq!(menu.view().await?, one);

    // Then the owner took it over.
    let old = menu.before().await?;
    done(menu.leaves().await?);
    let left = menu.view().await?;
    assert_eq!(lets(&menu, old.as_deref()).await?, refused);
    assert_eq!(menu.view().await?, left);
    // Whoever sees that can still give it back, and then it begins anew.
    let now = menu.before().await?;
    done(lets(&menu, now.as_deref()).await?);
    let all = menu.desk.store.rollouts("home").await?;
    assert_eq!((all.len(), all[0].paused), (1, false));
    Ok(())
}

#[tokio::test]
async fn a_design_that_leaves_something_out_is_not_approved() -> Result<()> {
    let whole = block(STEPS);
    let without = whole.replace("runs in: production\n", "");
    let mut menu = Menu::designed(&design(&without)).await?;
    let no = menu.approve(1, 1, 0, false).await?;
    let Tapped::Refused(Refusal::Schedule(why)) = no else {
        panic!("{no:?}")
    };
    assert!(why.contains("“runs in”"), "{why}");

    // The schedule that the owner read is not the one of this design.
    let mut menu = Menu::designed(&design(&whole)).await?;
    let other = block("100% for 1 day");
    let rights = [menu.may_move(&other)];
    let shown = Approve {
        revision: 1,
        newest: 1,
        publication: 0,
        plan: menu.desk.plan(&menu.task).await?.version,
        accepted: 0,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        review: None,
        starts: None,
        drafts: None,
        optional: &[],
        rollouts: &rights,
        changes: ChangesShown::default(),
    };
    let no = menu.desk.store.approve(tap(), &menu.task, shown).await?;
    assert_eq!(no, Tapped::Refused(Refusal::Outdated));

    // The yes for the flag can come later, and only for the design that counts.
    done(menu.approve(1, 1, 0, false).await?);
    assert!(menu.desk.store.rollouts("home").await?.is_empty());
    let rights = [menu.may_move(&whole)];
    let store = &menu.desk.store;
    let old = store.let_move(tap(), &menu.task, (2, 1), &rights).await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    let nobody_linked = ["something else".to_owned()];
    let of_another = MayMove {
        numbers: &nobody_linked,
        ..rights[0]
    };
    let unlinked = store
        .let_move(tap(), &menu.task, (1, 1), &[of_another])
        .await?;
    assert_eq!(unlinked, Tapped::Refused(Refusal::Outdated));
    let once = named("later");
    done(store.let_move(once, &menu.task, (1, 1), &rights).await?);
    let twice = store.let_move(once, &menu.task, (1, 1), &rights).await?;
    assert_eq!(twice, Tapped::Repeat(menu.task.clone()));
    assert_eq!(menu.tick().await?, Next::Stands(Why::NotMerged));

    // One flag has one schedule that moves it, whichever task it is.
    let store = &menu.desk.store;
    let other = new_task(&menu.desk, &design(&whole)).await?;
    let before = store.flags_before("home", &other).await?.remove(0).shown;
    let rights = [MayMove {
        before: Some(&before),
        ..menu.may_move(&whole)
    }];
    for theirs in ["menu", "production", "errors"] {
        link(store, "home", linked(theirs, &other)).await?;
    }
    let shown = Approve {
        plan: menu.desk.plan(&other).await?.version,
        revision: 1,
        newest: 1,
        publication: 0,
        accepted: 0,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        review: None,
        starts: None,
        drafts: None,
        optional: &[],
        rollouts: &rights,
        changes: ChangesShown::default(),
    };
    let no = store.approve(tap(), &other, shown).await?;
    let Tapped::Refused(Refusal::Schedule(why)) = no else {
        panic!("{no:?}")
    };
    assert!(why.contains("“A new menu” already"), "{why}");
    Ok(())
}

#[tokio::test]
async fn it_stands_still_once_the_kind_or_a_link_is_another() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.digest = "something else";
    assert_eq!(
        menu.later(DAY).await?,
        Next::Stands(Why::Hold(Hold::KindChanged))
    );
    menu.digest = DIGEST;
    assert_eq!(menu.later(1).await?, watching(1, DAY));
    sqlx::query("UPDATE artifact_links SET ended=1 WHERE artifact=?")
        .bind(&menu.errors)
        .execute(&menu.desk.raw)
        .await?;
    assert_eq!(
        menu.later(DAY).await?,
        Next::Stands(Why::Hold(Hold::LinkEnded))
    );
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// Nobody would watch it after that, so it goes off first.
#[tokio::test]
async fn a_task_with_an_open_flag_does_not_just_end() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    let drops = || orchard_store::Dropping {
        publication: 1,
        result: None,
        stops: &[],
        waited_for_by: &[],
        note: "Not worth it",
    };
    // One that ended all the same goes nowhere.
    let over = "INSERT INTO drops(space,task,at,by,note) SELECT space,id,1,'Kim','' FROM tasks";
    sqlx::query(over).execute(&menu.desk.raw).await?;
    let held = Next::Stands(Why::Hold(Hold::TaskIsOver));
    assert_eq!(menu.later(DAY).await?, held);
    assert_eq!(menu.wrote, [10.0]);
    sqlx::query("DELETE FROM drops")
        .execute(&menu.desk.raw)
        .await?;

    let store = &menu.desk.store;
    let dropped = store.drop_task(tap(), &menu.task, drops()).await?;
    assert!(
        matches!(dropped, Tapped::Refused(Refusal::FlagIsOpen(_))),
        "{dropped:?}"
    );
    done(menu.taps(RolloutTap::Off).await?);
    menu.tick().await?;
    done(
        menu.desk
            .store
            .drop_task(tap(), &menu.task, drops())
            .await?,
    );
    assert_eq!(menu.view().await?.ended.unwrap().0, RolloutEnd::Over);
    Ok(())
}

/// The owner can still tap at it, because off is possible at any time. No tap opens it.
#[tokio::test]
async fn in_an_archived_project_no_flag_goes_up() -> Result<()> {
    let mut menu = Menu::open().await?;
    let (store, project) = (&menu.desk.store, &menu.desk.project);
    let shown = store.archiving("home", project).await?;
    let requests = shown.pull_requests.iter();
    let requests: Vec<_> = requests.map(|one| (one.task.clone(), one.number)).collect();
    let seen = SeenArchiving {
        newest: shown.newest,
        stops: &[],
        open_tasks: shown.open_tasks,
        pull_requests: &requests,
        waited_for_by: &[],
    };
    done(store.archive_project(tap(), project, seen).await?);

    done(menu.taps(RolloutTap::Pause).await?);
    done(menu.goes_on().await?);
    let held = Next::Stands(Why::Hold(Hold::Project));
    assert_eq!(menu.tick().await?, held);
    assert_eq!(menu.later(DAY).await?, held);
    assert!(menu.wrote.is_empty(), "{:?}", menu.wrote);
    Ok(())
}

#[tokio::test]
async fn held_words_during_a_rollout_still_need_permission_for_an_open_phase() -> Result<()> {
    use orchard_core::artifact::{Event, How, When};
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    let mut kind = flags();
    kind.events.push(orchard_store::OfEvent {
        event: Event {
            name: "variant_changed".into(),
            when: When::Changes("variant".into()),
        },
        says: "The variant changed.".into(),
        suggests: How::Batch,
    });
    let fields = vec![("variant", Value::Text("another".into()))];
    let reading = look("menu", "next".into(), fields, None);
    menu.keep(&menu.flag, &kind, Seen::Reading(&reading))
        .await?;
    let store = &menu.desk.store;
    let page = store.news_on_page("home", &menu.task, false).await?;
    let flag = page
        .iter()
        .find(|one| one.link.artifact == menu.flag)
        .unwrap();
    assert_eq!(flag.held.len(), 1);
    assert_eq!(flag.held[0].event, "variant_changed");
    let inbox = store.news_for_owner("home").await?;
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].artifact, menu.flag);
    assert_eq!(inbox[0].since, flag.held[0].at);
    let raw = store.news_of_task("home", &menu.task).await?;
    assert_eq!(raw, page, "looking gave nothing to the agent");
    Ok(())
}

/// The place changes with each deployment of anybody, for as long as the flag opens.
#[tokio::test]
async fn what_orchard_looks_at_itself_is_no_news_for_the_owner() -> Result<()> {
    let mut menu = Menu::open().await?;
    menu.desk.accept_all(&menu.task).await?;
    let many = async |menu: &Menu| {
        let all = menu.desk.store.news_for_owner("home").await?;
        assert!(all.iter().all(|one| one.artifact == menu.place));
        let count = all.iter().map(|one| one.many).sum::<i64>();
        let page = menu
            .desk
            .store
            .news_on_page("home", &menu.task, false)
            .await?;
        let held = page.iter().flat_map(|one| &one.held);
        assert_eq!(held.count(), usize::try_from(count).unwrap());
        Ok::<_, sqlx::Error>(count)
    };
    menu.runs = Contains::No;
    menu.look_at_place().await?;
    let before = many(&menu).await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(many(&menu).await?, before, "the change is there");
    // The same arrival can instead be the event that wakes a wait.
    let wake = "UPDATE link_news SET wakes=? WHERE seq=
        (SELECT max(seq) FROM artifact_news WHERE event='change.arrived')";
    for wakes in [true, false] {
        let changed = sqlx::query(wake)
            .bind(wakes)
            .execute(&menu.desk.raw)
            .await?;
        assert_eq!(changed.rows_affected(), 1);
        assert_eq!(many(&menu).await?, before + i64::from(wakes));
    }
    menu.runs = Contains::No;
    menu.look_at_place().await?;
    assert_eq!(many(&menu).await?, before + 1, "it was taken back");
    // What came until then stays quiet. Nobody else looks at what comes later.
    done(menu.leaves().await?);
    assert_eq!(many(&menu).await?, before + 1);
    menu.now += HOUR;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(many(&menu).await?, before + 2);
    Ok(())
}

/// Another version of the design can put the changes into another order, and the flag stays one of the task.
#[tokio::test]
async fn a_flag_that_nobody_can_read_counts_for_nothing_whichever_change_is_the_last_one()
-> Result<()> {
    let mut menu = Menu::open().await?;
    let (desk, task) = (&menu.desk, &menu.task);
    desk.another_change(task).await?;
    desk.accept_all(task).await?;
    let id = menu.view().await?.id;
    let everyone = async || {
        let words = desk.plan(task).await?.words.into_iter();
        let words = words.filter(|word| word.point == Point::FlagEveryone && word.reached);
        Ok::<_, sqlx::Error>(words.map(|word| word.fresh).collect::<Vec<_>>())
    };
    menu.outside.variant = "new";
    menu.outside.share = Some(100.);
    menu.outside.version += 1;
    menu.sees_who_has().await?;
    desk.store.report_flags("home", &id).await?;
    assert_eq!(everyone().await?, [true]);
    sqlx::query("UPDATE lines SET number=9 WHERE number=1")
        .execute(&desk.raw)
        .await?;
    desk.store.report_flags("home", &id).await?;
    assert_eq!(everyone().await?, [true]);
    menu.outside.share = None;
    menu.sees_who_has().await?;
    desk.store.report_flags("home", &id).await?;
    assert_eq!(everyone().await?, [false]);
    Ok(())
}

#[tokio::test]
async fn others_hear_how_far_the_flag_of_a_task_is() -> Result<()> {
    let mut menu = Menu::open().await?;
    let on = async |menu: &Menu, point| {
        let id = menu.view().await?.id;
        menu.desk.store.report_flags("home", &id).await?;
        let plan = menu.desk.plan(&menu.task).await?;
        assert_eq!(plan.flag.as_deref(), Some("menu"));
        let word = plan.words.iter().rfind(|word| word.point == point);
        Ok::<_, sqlx::Error>(word.is_some_and(|word| word.reached))
    };
    menu.desk.accept_all(&menu.task).await?;
    assert!(!on(&menu, Point::FlagSome).await?);
    menu.tick().await?;
    assert!(on(&menu, Point::FlagSome).await?);
    assert!(!on(&menu, Point::FlagEveryone).await?);
    menu.later(DAY).await?;
    menu.later(2 * DAY).await?;
    assert!(on(&menu, Point::FlagEveryone).await?);

    // What Orchard gave says nothing once somebody else moved it, or nobody can read it.
    menu.outside.share = Some(30.0);
    menu.outside.version += 1;
    menu.tick().await?;
    assert_eq!(menu.view().await?.seen, Some(30.0));
    assert!(!on(&menu, Point::FlagEveryone).await?);
    menu.outside.share = Some(100.0);
    menu.outside.version += 1;
    menu.tick().await?;
    assert!(on(&menu, Point::FlagEveryone).await?);
    menu.outside.share = None;
    menu.tick().await?;
    assert_eq!(menu.view().await?.seen, None);
    let id = menu.view().await?.id;
    menu.desk.store.report_flags("home", &id).await?;
    let plan = menu.desk.plan(&menu.task).await?;
    let words = plan
        .words
        .iter()
        .filter(|word| word.point == Point::FlagEveryone);
    assert!(words.into_iter().all(|word| !word.fresh));
    menu.outside.share = Some(100.0);
    menu.tick().await?;

    done(menu.taps(RolloutTap::Off).await?);
    menu.tick().await?;
    assert!(!on(&menu, Point::FlagSome).await?);
    Ok(())
}

/// The right that ended is of the same approval as the new one, and says nothing any more.
#[tokio::test]
async fn others_hear_of_a_flag_again_once_it_is_allowed_again() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.desk.accept_all(&menu.task).await?;
    menu.went_back().await?;
    menu.now += HOUR;
    menu.sees_who_has().await?;
    let is_known = async |menu: &Menu| {
        let id = menu.last_right().await?;
        menu.desk.store.report_flags("home", &id).await?;
        let plan = menu.desk.plan(&menu.task).await?;
        let mut some = (plan.words.iter()).filter(|word| word.point == Point::FlagSome);
        Ok::<_, sqlx::Error>(some.any(|word| word.reached && word.fresh))
    };
    assert!(!is_known(&menu).await?, "nobody watches it");
    done(lets(&menu, (1, 1), &[(&menu.flag, &block(STEPS))]).await?);
    assert!(is_known(&menu).await?);
    menu.outside.variant = "other";
    menu.look_at_flag().await?;
    assert!(
        !is_known(&menu).await?,
        "the new right is for the agreed variant only"
    );
    Ok(())
}

/// The older data has a design with a schedule that somebody approved, and that gives no right.
#[tokio::test]
async fn older_data_moves_nothing_until_the_owner_says_so() -> Result<()> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, false).await?);
    menu.merge().await?;
    let before = format!("PRAGMA user_version = {}", orchard_store::VERSION - 1);
    for older in ["DROP TABLE rollout_moves", "DROP TABLE rollouts", &before] {
        sqlx::query(older).execute(&menu.desk.raw).await?;
    }
    menu.desk.restart().await?;
    let number: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&menu.desk.raw)
        .await?;
    assert_eq!(number, orchard_store::VERSION);
    let store = &menu.desk.store;
    assert!(store.rollouts("home").await?.is_empty());
    let schedule = block(STEPS);
    let rights = [menu.may_move(&schedule)];
    done(store.let_move(tap(), &menu.task, (1, 1), &rights).await?);
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// No artifact type has both `share` and `draft`, and nobody adds one that has. If its files change afterwards, its
/// steps still do nothing to a draft.
#[tokio::test]
async fn a_schedule_moves_nothing_that_is_a_draft() -> Result<()> {
    for unfinished in [false, true] {
        let menu = Menu::open().await?;
        let mut kind = flags();
        let more = [
            ("unfinished", Type::YesNo),
            ("ever", Type::YesNo),
            ("again", Type::Number),
        ];
        kind.fields.extend(more.map(|(name, of)| Field {
            name: name.into(),
            of,
            per_version: false,
        }));
        kind.draft = Some(orchard_core::artifact::DraftOf {
            field: "unfinished".into(),
            ever: "ever".into(),
            again: "again".into(),
            ends: "finish".into(),
        });
        let place = AtPlace::Looked(menu.look_at_place().await?);
        let fields = vec![
            ("on", Value::YesNo(false)),
            ("share", Value::Number(0.0)),
            ("variant", Value::Text("old".into())),
            ("unfinished", Value::YesNo(unfinished)),
            ("ever", Value::YesNo(unfinished)),
            ("again", Value::Number(0.0)),
        ];
        let read = look("menu", menu.outside.version.to_string(), fields, None);
        let flag = menu.keep(&menu.flag, &kind, Seen::Reading(&read)).await?;
        let one = menu.view().await?;
        let share = by_share();
        let with = Values::from([("variant".into(), Value::Text("new".into()))]);
        let shows = BTreeMap::from([("variant".to_owned(), "variant".to_owned())]);
        let looked = Looked {
            logs: LogsHere::NotYet,
            rollout: &one.id,
            turn: one.turn,
            flag: Some(flag),
            place,
            measured: None,
            way: Some(Way {
                share: &share,
                with: &with,
                shows: &shows,
            }),
            kind: &kind,
            digest: menu.digest,
            operation: &outside::request(),
            words: &|_, given, _| Ok((given.clone(), words())),
        };
        let moved = menu
            .desk
            .store
            .move_on("home", looked, Schedule, menu.now)
            .await?;
        let begins = matches!(moved, FlagMove::Now { .. });
        assert_eq!(begins, !unfinished, "{moved:?}");
    }
    Ok(())
}

/// The owner keeps opening flags for a person. The schedule goes on looking and asks before each step, also
/// before the first, and one yes is for one step. Turning it off after a crossed limit needs nobody.
#[tokio::test]
async fn each_step_asks_where_opening_a_flag_needs_a_person() -> Result<()> {
    let mut menu = Menu::open().await?;
    let keep = async |menu: &Menu| -> Result<i64> {
        let here = NeedsAt::Project(&menu.desk.project);
        let kept = menu
            .desk
            .store
            .always_needs_person(tap(), here, Action::Flag);
        Ok(done(kept.await?))
    };
    let number = keep(&menu).await?;
    let first = Next::Asks(Ask::NextStep(10.0));
    assert_eq!(menu.tick().await?, first);
    assert_eq!(menu.later(DAY).await?, first);
    assert_eq!(menu.wrote, [0.0; 0]);
    assert_eq!(menu.view().await?.needs.unwrap().number, number);
    done(menu.yes(&menu.asked().await?).await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);

    let second = Next::Asks(Ask::NextStep(50.0));
    assert_eq!(menu.later(DAY).await?, second);
    let old = menu.asked().await?;
    assert_eq!(menu.later(DAY).await?, second);
    assert_eq!(menu.wrote, [10.0]);
    done(menu.yes(&old).await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);

    // It is open for half of them, and a limit is crossed.
    menu.worst = 0.2;
    assert_eq!(menu.later(HOUR).await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 50.0, 0.0]);
    // That yes names the step that it begins with, so nobody asks twice.
    menu.worst = 0.05;
    done(menu.yes(&menu.asked().await?).await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 50.0, 0.0, 10.0]);
    Ok(())
}

/// The owner taps while the program of the flag gets ready. And after they loosen it, a flag goes on only if
/// they say so.
#[tokio::test]
async fn a_flag_stops_for_a_setting_in_between_and_goes_on_only_if_chosen() -> Result<()> {
    for goes_on in [false, true] {
        let mut menu = Menu::open().await?;
        let turn = menu.view().await?.turn;
        let place = AtPlace::Looked(menu.look_at_place().await?);
        let moved = menu.decide(turn, place).await?;
        let FlagMove::Now { id, .. } = &moved else {
            panic!("{moved:?}")
        };
        let project = menu.desk.project.clone();
        let here = NeedsAt::Project(&project);
        let kept = menu
            .desk
            .store
            .always_needs_person(tap(), here, Action::Flag);
        let number = done(kept.await?);
        let still = menu
            .desk
            .store
            .may_still_move("home", id, Schedule, menu.now);
        assert!(!still.await?, "it did not write yet");
        menu.ends(&moved, ActionState::Refused).await?;
        let first = Next::Asks(Ask::NextStep(10.0));
        assert_eq!(menu.later(60_000).await?, first);
        assert_eq!(menu.wrote, [0.0; 0]);

        let store = &menu.desk.store;
        let then = store.goes_on_then("home", number).await?.unwrap();
        let shown = then.shown();
        assert_eq!((shown.len(), then.flags[0].to), (1, 10.0));
        let old = store.needs_no_person(tap(), here, number, (&[], &[]));
        assert_eq!(old.await?, Tapped::Refused(Refusal::Outdated));
        let lets = if goes_on { &shown[..] } else { &[] };
        let ended = store.needs_no_person(tap(), here, number, (&shown, lets));
        done(ended.await?);
        let next = menu.tick().await?;
        if goes_on {
            assert_eq!((next, &*menu.wrote), (watching(0, DAY), &[10.0][..]));
        } else {
            assert_eq!(next, Next::Stands(Why::Hold(Hold::Owner)));
            done(menu.goes_on().await?);
            menu.tick().await?;
            assert_eq!(menu.wrote, [10.0]);
        }
    }
    Ok(())
}

/// Another task has the flag too, and only its initiative keeps it for a person. The owner moves that task
/// away, or takes the flag from it. Neither is a yes to the next step.
#[tokio::test]
async fn a_flag_that_rests_for_another_task_does_not_go_on_when_that_one_leaves() -> Result<()> {
    for moves in [true, false] {
        let mut menu = Menu::open().await?;
        let store = &menu.desk.store;
        let aim = Aim {
            name: "Careful",
            goal: "",
            reached_when: "",
            wanted_by: None,
        };
        let initiative = done(
            store
                .create_initiative(tap(), &menu.desk.project, aim)
                .await?,
        );
        let other = menu.desk.ready("Print the menu").await?;
        let ids = link(store, "home", linked("menu", &other)).await?;
        let moved = store.move_task(tap(), &other, None, Some(&initiative));
        done(moved.await?);
        let at = NeedsAt::Initiative(&initiative);
        done(store.always_needs_person(tap(), at, Action::Flag).await?);
        assert_eq!(menu.tick().await?, Next::Asks(Ask::NextStep(10.0)));

        let store = &menu.desk.store;
        if moves {
            let away = store.move_task(tap(), &other, Some(&initiative), None);
            done(away.await?);
        } else {
            done(store.unlink(tap(), &ids.link, 1, menu.now).await?);
        }
        let stands = Next::Stands(Why::Hold(Hold::Owner));
        assert_eq!(menu.later(DAY).await?, stands, "{moves}");
        assert_eq!(menu.wrote, [0.0; 0]);
        done(menu.goes_on().await?);
        menu.tick().await?;
        assert_eq!(menu.wrote, [10.0]);
    }
    Ok(())
}

/// The page names a step that waited for the owner also if something else is in its way at that moment,
/// because it would come as soon as that is over.
#[tokio::test]
async fn a_flag_that_waited_is_named_whatever_else_is_in_its_way() -> Result<()> {
    for how in ["nothing", "flag unread", "place unknown", "paused"] {
        for moved in [false, true] {
            let mut menu = Menu::open().await?;
            let project = menu.desk.project.clone();
            let aim = Aim {
                name: "Careful",
                goal: "",
                reached_when: "",
                wanted_by: None,
            };
            let made = menu.desk.store.create_initiative(tap(), &project, aim);
            let initiative = done(made.await?);
            let there = menu
                .desk
                .store
                .move_task(tap(), &menu.task, None, Some(&initiative));
            done(there.await?);
            let here = NeedsAt::Initiative(&initiative);
            let kept = menu
                .desk
                .store
                .always_needs_person(tap(), here, Action::Flag);
            let number = done(kept.await?);
            assert_eq!(menu.tick().await?, Next::Asks(Ask::NextStep(10.0)));
            match how {
                "flag unread" => menu.outside.share = None,
                "place unknown" => {
                    menu.runs = Contains::CannotTell;
                    menu.look_at_place().await?;
                }
                "paused" => {
                    let pause = menu
                        .desk
                        .store
                        .pause(tap(), &project, 0, Running::MayFinish);
                    done(pause.await?);
                }
                _ => {}
            }
            menu.later(60_000).await?;
            if moved {
                let out = menu
                    .desk
                    .store
                    .move_task(tap(), &menu.task, Some(&initiative), None);
                done(out.await?);
            } else {
                let then = menu.desk.store.goes_on_then("home", number).await?.unwrap();
                assert_eq!(then.flags.len(), 1, "{how}");
                assert_eq!(then.shown()[0].1, "to 10%");
                let shown = then.shown();
                let ended = menu
                    .desk
                    .store
                    .needs_no_person(tap(), here, number, (&shown, &[]));
                done(ended.await?);
            }
            menu.outside.share = Some(0.0);
            menu.runs = Contains::Yes;
            menu.look_at_place().await?;
            if how == "paused" {
                let paused = menu.desk.sees(&menu.task).await?.number;
                done(menu.desk.store.go_on(tap(), &project, paused, &[]).await?);
            }
            let next = menu.later(DAY).await?;
            assert_eq!(next, Next::Stands(Why::Hold(Hold::Owner)), "{how}");
            assert_eq!(menu.wrote, [0.0; 0], "{how}, moved: {moved}");
        }
    }
    Ok(())
}

/// A yes to a step counts until the owner says that opening a flag needs a person, and after that they are
/// asked again. One from after that counts.
#[tokio::test]
async fn a_yes_to_a_step_is_older_than_what_the_owner_said_after_it() -> Result<()> {
    let mut menu = Menu::open().await?;
    let project = menu.desk.project.clone();
    let here = NeedsAt::Project(&project);
    let kept = menu
        .desk
        .store
        .always_needs_person(tap(), here, Action::Flag);
    done(kept.await?);
    assert_eq!(menu.tick().await?, Next::Asks(Ask::NextStep(10.0)));
    done(menu.yes(&menu.asked().await?).await?);
    menu.runs = Contains::No;
    menu.look_at_place().await?;
    let waits = menu.tick().await?;
    assert!(matches!(waits, Next::Stands(Why::NotLive(_))), "{waits:?}");
    let space = menu
        .desk
        .store
        .always_needs_person(tap(), NeedsAt::Space, Action::Flag);
    let space = done(space.await?);
    // The step waits for the owner by that, also before the next look.
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    let asks = menu.later(DAY).await?;
    assert_eq!(asks, Next::Asks(Ask::NextStep(10.0)));
    assert_eq!(menu.wrote, [0.0; 0]);
    let then = menu.desk.store.goes_on_then("home", space).await?.unwrap();
    assert_eq!(then.flags, [], "the project holds it too");
    done(menu.yes(&menu.asked().await?).await?);
    menu.later(60_000).await?;
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// Another design is no answer to a step that waited for the owner, so the page still names it.
#[tokio::test]
async fn a_step_that_waited_is_named_after_another_approval() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    let project = menu.desk.project.clone();
    let here = NeedsAt::Project(&project);
    let kept = menu
        .desk
        .store
        .always_needs_person(tap(), here, Action::Flag);
    let number = done(kept.await?);
    assert_eq!(menu.later(DAY).await?, Next::Asks(Ask::NextStep(50.0)));
    menu.approves_other_steps().await?;
    menu.outside.share = None;
    menu.later(60_000).await?;
    let then = menu.desk.store.goes_on_then("home", number).await?.unwrap();
    let shown = then.shown();
    assert_eq!(shown[0].1, "to 20%");
    let ended = (menu.desk.store).needs_no_person(tap(), here, number, (&shown, &[]));
    done(ended.await?);
    menu.outside.share = Some(10.0);
    let paused = Next::Stands(Why::Hold(Hold::Owner));
    assert_eq!(menu.later(3 * DAY).await?, paused);
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// The owner kept it for a person at the last moment, and ends that before another look. The page names
/// the step all the same.
#[tokio::test]
async fn a_step_that_stopped_at_the_last_moment_is_named() -> Result<()> {
    let mut menu = Menu::open().await?;
    let project = menu.desk.project.clone();
    let here = NeedsAt::Project(&project);
    let turn = menu.view().await?.turn;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    let moved = menu.decide(turn, place).await?;
    let FlagMove::Now { id, .. } = &moved else {
        panic!("{moved:?}")
    };
    let kept = menu
        .desk
        .store
        .always_needs_person(tap(), here, Action::Flag);
    let number = done(kept.await?);
    let goes = menu
        .desk
        .store
        .may_still_move("home", id, Schedule, menu.now);
    assert!(!goes.await?);
    menu.ends(&moved, ActionState::Refused).await?;
    let then = menu.desk.store.goes_on_then("home", number).await?.unwrap();
    let shown = then.shown();
    assert_eq!(shown[0].1, "to 10%");
    let ended = menu
        .desk
        .store
        .needs_no_person(tap(), here, number, (&shown, &[]));
    done(ended.await?);
    menu.later(HOUR).await?;
    assert_eq!(menu.wrote, [0.0; 0]);
    Ok(())
}

/// Two projects have the flag, and only the other one keeps flags for a person. Deleting that one opens
/// nothing.
#[tokio::test]
async fn deleting_the_project_that_kept_a_flag_opens_it_for_nobody() -> Result<()> {
    let mut menu = Menu::open().await?;
    let other = new_project(&menu.desk.store).await?;
    let own = std::mem::replace(&mut menu.desk.project, other.clone());
    let task = menu.desk.ready("Print the menu").await?;
    menu.desk.project = own;
    link(&menu.desk.store, "home", linked("menu", &task)).await?;
    let there = NeedsAt::Project(&other);
    let kept = menu
        .desk
        .store
        .always_needs_person(tap(), there, Action::Flag);
    done(kept.await?);
    let asks = Next::Asks(Ask::NextStep(10.0));
    assert_eq!(menu.tick().await?, asks);

    let shown = menu.desk.store.archiving("home", &other).await?;
    let seen = SeenArchiving {
        newest: shown.newest,
        stops: &[],
        open_tasks: shown.open_tasks,
        pull_requests: &[],
        waited_for_by: &[],
    };
    done(menu.desk.store.archive_project(tap(), &other, seen).await?);
    assert_eq!(menu.later(DAY).await?, asks, "archived, it still counts");
    let one = menu.desk.store.archived_projects("home").await?.remove(0);
    let gone = menu.desk.store.delete_project(
        tap(),
        &other,
        one.pause,
        &one.name,
        one.only_here(&Default::default()),
        Default::default(),
    );
    done(gone.await?);
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [0.0; 0]);
    assert!(menu.view().await?.paused, "it waits for the owner");
    Ok(())
}

/// No artifact type can have such a step, but what the owner changed about its action can make it one. Nobody would
/// ask for a hold, or whether anybody checked it.
#[tokio::test]
async fn a_schedule_merges_nothing() -> Result<()> {
    for runs in ["roll_out", "merge_it"] {
        let menu = Menu::open().await?;
        let mut kind = flags();
        kind.acts.get_mut("roll_out").unwrap().runs = runs.into();
        let place = AtPlace::Looked(menu.look_at_place().await?);
        let fields = vec![
            ("on", Value::YesNo(false)),
            ("share", Value::Number(0.0)),
            ("variant", Value::Text("old".into())),
        ];
        let read = look("menu", menu.outside.version.to_string(), fields, None);
        let flag = menu.keep(&menu.flag, &kind, Seen::Reading(&read)).await?;
        let one = menu.view().await?;
        let share = by_share();
        let with = Values::from([("variant".into(), Value::Text("new".into()))]);
        let shows = BTreeMap::from([("variant".to_owned(), "variant".to_owned())]);
        let looked = Looked {
            rollout: &one.id,
            turn: one.turn,
            flag: Some(flag),
            place,
            logs: LogsHere::NotYet,
            measured: None,
            way: Some(Way {
                share: &share,
                with: &with,
                shows: &shows,
            }),
            kind: &kind,
            digest: menu.digest,
            operation: &outside::request(),
            words: &|_, given, _| Ok((given.clone(), words())),
        };
        let moved = menu
            .desk
            .store
            .move_on("home", looked, Schedule, menu.now)
            .await?;
        let merges = runs == "merge_it";
        assert_eq!(matches!(moved, FlagMove::Now { .. }), !merges, "{moved:?}");
        let says = "SELECT says FROM artifact_actions";
        let says: Vec<Option<String>> = sqlx::query_scalar(says).fetch_all(&menu.desk.raw).await?;
        assert_eq!(says.len(), 1);
        let why = says[0].as_deref().unwrap_or_default();
        assert_eq!(why.contains("counts as a merge"), merges, "{why}");
    }
    Ok(())
}

/// Before a right ends, the Host looks once more and keeps who has the flag. That moves nothing.
#[tokio::test]
async fn a_look_before_the_end_of_a_right_counts_and_moves_nothing() -> Result<()> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    menu.tick().await?;
    // From here on its first step is due.
    menu.merge().await?;
    menu.now += DAY;
    let before = menu.view().await?;
    assert!(!before.may_be_open);
    assert!(!menu.sees_who_has().await?, "nothing is new");
    menu.by_hand(30.0);
    assert!(menu.sees_who_has().await?);
    let one = menu.view().await?;
    assert_eq!((one.seen, one.may_be_open), (Some(30.0), true));
    assert_eq!(
        (one.at, one.stands, one.moves),
        (before.at, before.stands, before.moves)
    );
    assert_ne!(one.shown, before.shown, "an old page shows somebody else");
    let store = &menu.desk.store;
    let shown = || Dropping {
        publication: 1,
        ..Default::default()
    };
    let dropped = store.drop_task(tap(), &menu.task, shown()).await?;
    assert!(matches!(dropped, Tapped::Refused(Refusal::FlagIsOpen(_))));

    // Nobody can look, so somebody can have it. And once it is seen off, the task ends.
    menu.outside.share = None;
    menu.sees_who_has().await?;
    let one = menu.view().await?;
    assert_eq!((one.seen, one.may_be_open), (None, true));
    let store = &menu.desk.store;
    let dropped = store.drop_task(tap(), &menu.task, shown()).await?;
    assert!(matches!(dropped, Tapped::Refused(Refusal::FlagIsOpen(_))));
    menu.by_hand(0.0);
    menu.sees_who_has().await?;
    done(
        menu.desk
            .store
            .drop_task(tap(), &menu.task, shown())
            .await?,
    );
    menu.by_hand(30.0);
    assert!(!menu.sees_who_has().await?, "its right is over");
    Ok(())
}

/// Orchard asked about the 30%, and then its artifact type cannot be used any more.
#[tokio::test]
async fn a_flag_that_somebody_opened_stays_open_when_its_kind_is_gone() -> Result<()> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    menu.tick().await?;
    menu.by_hand(30.0);
    let asks = Next::Asks(Ask::MovedByHand(30.0));
    assert_eq!(menu.later(HOUR).await?, asks);
    (menu.is_usable, menu.digest) = (false, "");
    let held = Next::Stands(Why::Hold(Hold::KindChanged));
    assert_eq!(menu.later(HOUR).await?, held);
    assert!(menu.view().await?.may_be_open);
    // The owner's "off" is not forgotten, although nothing can do it now.
    done(menu.taps(RolloutTap::Off).await?);
    let asks = Next::Asks(Ask::CannotTurnOff(None));
    assert_eq!(menu.later(HOUR).await?, asks);
    Ok(())
}

/// Something else holds the flag already, and then nobody can turn it off any more. That comes first.
#[tokio::test]
async fn no_other_reason_hides_that_nobody_watches_an_open_flag() -> Result<()> {
    for holds in ["owner", "project", "design", "archive"] {
        let mut menu = Menu::designed(&design(&block(STEPS))).await?;
        done(menu.approve(1, 1, 0, true).await?);
        menu.tick().await?;
        let (store, project) = (&menu.desk.store, &menu.desk.project);
        match holds {
            "owner" => done(menu.taps(RolloutTap::Pause).await?),
            "project" => {
                let paused = store.pause(tap(), project, 0, Running::MayFinish);
                done(paused.await?);
            }
            "design" => {
                let other = design(&block("20% for 24 hours, 100% for 1 day"));
                done(store.revise(tap(), &menu.task, &other, 1).await?);
            }
            _ => {
                let shown = store.archiving("home", project).await?;
                let seen = SeenArchiving {
                    newest: shown.newest,
                    stops: &[],
                    open_tasks: shown.open_tasks,
                    pull_requests: &[],
                    waited_for_by: &[],
                };
                done(store.archive_project(tap(), project, seen).await?);
            }
        }
        let held = menu.later(HOUR).await?;
        assert!(
            matches!(held, Next::Stands(Why::Hold(_))),
            "{holds}: {held:?}"
        );
        menu.by_hand(30.0);
        menu.later(HOUR).await?;
        (menu.is_usable, menu.digest) = (false, "");
        let gone = Next::Stands(Why::Hold(Hold::KindChanged));
        assert_eq!(menu.later(60_000).await?, gone, "{holds}");
        assert!(menu.view().await?.may_be_open, "{holds}");
    }
    Ok(())
}

/// It was off when its project was archived, and is open when the project is deleted.
#[tokio::test]
async fn a_project_with_an_open_flag_is_not_deleted() -> Result<()> {
    open_when_its_project_is_deleted(false).await
}

/// Nobody could ask about it any more.
#[tokio::test]
async fn a_project_with_an_open_flag_left_behind_is_not_deleted() -> Result<()> {
    open_when_its_project_is_deleted(true).await
}

async fn open_when_its_project_is_deleted(left_behind: bool) -> Result<()> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    menu.tick().await?;
    menu.is_archived().await?;
    if left_behind {
        menu.went_back().await?;
    }
    // Before the first look after going back nobody knows it.
    let looks = [
        (None, left_behind.then_some(false)),
        (Some(Some(30.0)), Some(false)),
        (Some(None), Some(false)),
        (Some(Some(0.0)), Some(true)),
    ];
    for (look, may) in looks {
        let Some(may) = may else { continue };
        if let Some(share) = look {
            menu.now += HOUR;
            menu.outside.share = share;
            menu.outside.version += 1;
            menu.sees_who_has().await?;
        }
        let deleted = menu.deletes().await?;
        match may {
            true => done(deleted),
            false => assert!(matches!(deleted, Tapped::Refused(Refusal::FlagIsOpen(_)))),
        }
    }
    Ok(())
}

async fn accepted_menu() -> Result<Menu> {
    let mut menu = Menu::designed(&design(&block(STEPS))).await?;
    done(menu.approve(1, 1, 0, true).await?);
    let result = menu.desk.accept_all(&menu.task).await?;
    menu.merge_of(&result, "c1").await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    Ok(menu)
}

#[tokio::test]
async fn the_owners_no_to_a_merge_stops_every_step_up_until_taken_back() -> Result<()> {
    let mut menu = accepted_menu().await?;
    done(
        menu.desk
            .say(&menu.task, Point::Merged, false)
            .await?
            .unwrap(),
    );
    menu.desk.merged(&menu.task, true).await?;
    assert_eq!(menu.tick().await?, Next::Stands(Why::NotMerged));
    assert!(menu.wrote.is_empty());
    done(
        menu.desk
            .say(&menu.task, Point::Merged, true)
            .await?
            .unwrap(),
    );
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn the_owner_can_still_say_not_merged_just_before_a_step_up() -> Result<()> {
    for off in [false, true] {
        let mut menu = accepted_menu().await?;
        assert_eq!(menu.tick().await?, watching(0, DAY));
        if off {
            done(menu.taps(RolloutTap::Off).await?);
        }
        menu.now += DAY;
        let FlagMove::Now { id, .. } = menu.begins().await? else {
            panic!("a step was due")
        };
        let store = &menu.desk.store;
        done(
            menu.desk
                .say(&menu.task, Point::Merged, false)
                .await?
                .unwrap(),
        );
        menu.desk.merged(&menu.task, true).await?;
        assert_eq!(
            store
                .may_still_move("home", &id, Schedule, menu.now)
                .await?,
            off,
            "off={off}"
        );
        if !off {
            done(
                menu.desk
                    .say(&menu.task, Point::Merged, true)
                    .await?
                    .unwrap(),
            );
            assert!(
                !store
                    .may_still_move("home", &id, Schedule, menu.now)
                    .await?
            );
            menu.look_at_place().await?;
            assert!(
                store
                    .may_still_move("home", &id, Schedule, menu.now)
                    .await?
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_new_deployment_during_a_step_calls_for_the_flag_again() -> Result<()> {
    let mut menu = Menu::open().await?;
    let turn = menu.view().await?.turn;
    menu.runs = Contains::No;
    menu.look_at_place().await?;
    let flag = menu.look_at_flag().await?;
    menu.runs = Contains::Yes;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    assert_eq!(menu.decide_after(turn, flag, place).await?, FlagMove::Stale);
    assert_eq!(menu.started().await?, 0);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn a_merge_report_during_a_step_calls_for_the_place_again() -> Result<()> {
    let mut menu = accepted_menu().await?;
    let turn = menu.view().await?.turn;
    let place = AtPlace::Looked(menu.look_at_place().await?);
    menu.desk.merged(&menu.task, true).await?;
    assert_eq!(menu.decide(turn, place).await?, FlagMove::LookAtPlace);
    assert_eq!(menu.started().await?, 0);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn a_failed_place_during_a_step_does_not_call_the_flag_back() -> Result<()> {
    let menu = Menu::open().await?;
    let turn = menu.view().await?.turn;
    let flag = menu.look_at_flag().await?;
    menu.keep(
        &menu.place,
        &OfKind::default(),
        Seen::Unknown("Offline", None),
    )
    .await?;
    assert_eq!(
        menu.decide_after(turn, flag, AtPlace::Failed).await?,
        FlagMove::Stands
    );
    assert_eq!(menu.started().await?, 0);
    Ok(())
}

#[tokio::test]
async fn ending_a_limit_leaves_a_flag_that_needs_another_yes_with_the_owner() -> Result<()> {
    let mut menu = Menu::open().await?;
    let project = menu.desk.project.clone();
    let here = NeedsAt::Project(&project);
    let number = done(
        menu.desk
            .store
            .always_needs_person(tap(), here, Action::Flag)
            .await?,
    );
    sqlx::query(r#"INSERT INTO task_limits(space,task,workflow,asks) VALUES ('home',?,'[]','["answer:Implement"]')"#)
        .bind(&menu.task).execute(&menu.desk.raw).await?;
    let first = Next::Asks(Ask::NextStep(10.0));
    assert_eq!(menu.tick().await?, first);
    let store = &menu.desk.store;
    let then = store.goes_on_then("home", number).await?.unwrap();
    assert!(then.flags.is_empty());
    assert!(then.asks_again.contains(&menu.task));
    done(
        store
            .needs_no_person(tap(), here, number, (&then.shown(), &[]))
            .await?,
    );
    assert_eq!(menu.tick().await?, first);
    assert!(menu.wrote.is_empty());
    Ok(())
}

#[tokio::test]
async fn upgrading_a_schedule_that_said_this_change_still_waits_for_every_line() -> Result<()> {
    let mut menu = Menu::open().await?;
    menu.desk.another_change(&menu.task).await?;
    sqlx::raw_sql("ALTER TABLE rollouts DROP COLUMN required_lines; PRAGMA user_version=102;")
        .execute(&menu.desk.raw)
        .await?;
    menu.desk.restart().await?;
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, Next::Stands(Why::NotMerged));
    menu.merge_of_change(2, "r2", "c2").await?;
    menu.second_runs = Some(Contains::No);
    menu.look_at_place().await?;
    assert!(matches!(menu.tick().await?, Next::Stands(Why::NotLive(_))));
    assert!(menu.wrote.is_empty());
    menu.second_runs = Some(Contains::Yes);
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    Ok(())
}

#[tokio::test]
async fn the_owners_no_to_a_required_merge_stops_an_increase_already_chosen() -> Result<()> {
    let menu = three_changes("page").await?;
    let FlagMove::Now { id, .. } = menu.begins().await? else {
        unreachable!()
    };
    let data = menu.desk.phases(&menu.task).await?[PHASES.len() - 1]
        .3
        .clone()
        .unwrap();
    let plan = menu.desk.plan(&menu.task).await?;
    let says = orchard_store::Says {
        result: Some(&data),
        flag: plan.flag.as_deref(),
        newest: plan.words.iter().map(|word| word.at).max().unwrap_or(0),
        point: Point::Merged,
        reached: false,
        note: "",
    };
    done(menu.desk.store.say(tap(), &menu.task, says).await?.unwrap());
    menu.look_at_place().await?;
    menu.look_at_flag().await?;
    assert!(
        !menu
            .desk
            .store
            .may_still_move("home", &id, Schedule, menu.now)
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn a_confirmation_of_named_changes_is_for_the_merges_on_screen() -> Result<()> {
    let mut menu = three_changes_at("page", "ask me").await?;
    let Next::Asks(Ask::IsLive(proof)) = menu.tick().await? else {
        panic!("the owner must say where they run")
    };
    assert_eq!(RolloutView::asked_changes(&proof), ["data", "page"]);
    let old = menu.asked().await?;
    let data = menu.desk.phases(&menu.task).await?[PHASES.len() - 1]
        .3
        .clone()
        .unwrap();
    menu.merge_of_change(1, &data, "changed").await?;
    assert!(matches!(menu.tick().await?, Next::Asks(Ask::IsLive(_))));
    assert_eq!(menu.yes(&old).await?, Tapped::Refused(Refusal::Outdated));
    done(menu.yes(&menu.asked().await?).await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    Ok(())
}

#[tokio::test]
async fn a_named_flag_stops_if_a_dependency_changes_before_launch() -> Result<()> {
    let menu = three_changes("page").await?;
    let FlagMove::Now { id, .. } = menu.begins().await? else {
        unreachable!()
    };
    sqlx::query("UPDATE lines SET stands_on=NULL WHERE task=? AND name='page'")
        .bind(&menu.task)
        .execute(&menu.desk.raw)
        .await?;
    assert!(
        !menu
            .desk
            .store
            .may_still_move("home", &id, Schedule, menu.now)
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn the_task_limit_holds_a_named_flag_after_the_changes_arrive_and_at_launch() -> Result<()> {
    for at_launch in [false, true] {
        let mut menu = named_menu("page", "production", &block(STEPS)).await?;
        let limit = r#"INSERT INTO task_limits(space,task,workflow,asks)
            VALUES ('home',?,'[]','["flag:Implement"]')"#;
        if !at_launch {
            sqlx::query(limit)
                .bind(&menu.task)
                .execute(&menu.desk.raw)
                .await?;
        }
        assert!(matches!(
            menu.tick().await?,
            Next::Stands(Why::NotLive(_) | Why::CannotTellLive(_))
        ));
        merge_first_two(&mut menu).await?;
        if at_launch {
            let FlagMove::Now { id, .. } = menu.begins().await? else {
                unreachable!()
            };
            sqlx::query(limit)
                .bind(&menu.task)
                .execute(&menu.desk.raw)
                .await?;
            assert!(
                !menu
                    .desk
                    .store
                    .may_still_move("home", &id, Schedule, menu.now)
                    .await?
            );
        } else {
            assert_eq!(menu.tick().await?, Next::Asks(Ask::NextStep(10.0)));
        }
        let why = menu.view().await?.needs.unwrap();
        assert_eq!(why.level, orchard_core::needs_person::Level::Task);
        assert!(menu.wrote.is_empty());
    }
    Ok(())
}

/// A tap opened the pull request. The last review was reopened and then accepted on
/// the very same head. Only the repository's answer about that result can free the flag.
#[tokio::test]
async fn a_named_flag_waits_for_the_squash_of_the_repeated_review_to_run() -> Result<()> {
    let mut menu = named_menu("data", "production", &block(STEPS)).await?;
    let desk = &menu.desk;
    desk.accept(&menu.task, 0).await?;
    desk.accept(&menu.task, 1).await?;
    let first = desk.accept(&menu.task, 2).await?;
    let undo = orchard_store::Undoes {
        publication: 1,
        ..Default::default()
    };
    done(
        desk.store
            .reopen(tap(), &first, undo, "Check again")
            .await?,
    );
    let current = desk.accept(&menu.task, 2).await?;
    assert_ne!(first, current);

    // What GitHub and the link to the pull request recorded, as played in draft-from-a-design.
    menu.merge_of_change(1, &first, "c1").await?;
    sqlx::query("UPDATE sendings SET files='base' WHERE id='c1'")
        .execute(&desk.raw)
        .await?;
    sqlx::query(
        "INSERT INTO sending_results(space,sending,commit_id,result,first)
        SELECT space,id,commit_id,?,0 FROM sendings WHERE id='c1'",
    )
    .bind(&current)
    .execute(&desk.raw)
    .await?;
    let accepted = desk.store.accepted_commits("home", &desk.project).await?;
    let waited = desk.store.waited_commits("home", &desk.project).await?;
    for commits in [accepted, waited] {
        assert!(
            commits.iter().all(|one| one.result == current),
            "{commits:?}"
        );
        assert!(
            commits
                .iter()
                .any(|one| one.commit == "w" && one.merged_by.is_none()),
            "{commits:?}"
        );
        assert!(
            commits
                .iter()
                .any(|one| one.commit == "c1" && one.merged_by == Some(1)),
            "{commits:?}"
        );
    }
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    starts_as_shown(&mut menu, Contains::CannotTell).await?;
    menu.desk
        .store
        .report(repository(&menu.task, &current, true))
        .await?;
    menu.runs = Contains::No;
    menu.look_at_place().await?;
    assert_eq!(
        menu.tick().await?,
        Next::Stands(Why::NotLive("data is not running there.".into()))
    );
    assert!(menu.wrote.is_empty());
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    starts_as_shown(&mut menu, Contains::Yes).await
}

fn unchecked_schedule(page: &orchard_store::AfterPause, task: &str, reads: bool) {
    assert!(page.flags.is_empty() && page.changed_flags.is_empty());
    assert_eq!(page.unchecked_flags.len(), 1);
    let flag = &page.unchecked_flags[0];
    assert_eq!((flag.task.as_str(), flag.reads), (task, reads));
}

async fn confirmed_release() -> Result<(Menu, String)> {
    let mut menu = named_menu("data", "ask me", &block(STEPS)).await?;
    let mut result = String::new();
    for phase in 0..PHASES.len() {
        result = menu.desk.accept(&menu.task, phase).await?;
    }
    menu.desk
        .store
        .report(repository(&menu.task, &result, true))
        .await?;
    let first = menu.tick().await?;
    assert!(matches!(first, Next::Asks(Ask::IsLive(_))), "{first:?}");
    done(menu.yes(&menu.asked().await?).await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0]);
    Ok((menu, result))
}

#[tokio::test]
async fn resume_has_no_next_step_at_the_final_share_even_without_merge_evidence() -> Result<()> {
    let (mut menu, result) = confirmed_release().await?;
    menu.later(DAY).await?;
    menu.later(2 * DAY).await?;
    assert_eq!(menu.wrote, [10.0, 50.0, 100.0]);
    for lost in [false, true] {
        if lost {
            menu.desk.restart().await?;
            menu.look_at_flag().await?;
        }
        let pause = i64::from(lost);
        done(
            menu.desk
                .store
                .pause(tap(), &menu.desk.project, pause, Running::MayFinish)
                .await?,
        );
        menu.tick().await?;
        let page = menu.paused_flag(pause + 1).await?;
        done(
            menu.desk
                .store
                .go_on(tap(), &menu.desk.project, pause + 1, &[])
                .await?,
        );
        if lost {
            menu.desk
                .store
                .report(repository(&menu.task, &result, true))
                .await?;
        }
        menu.tick().await?;
        assert_eq!(menu.wrote, [10.0, 50.0, 100.0]);
        assert!(
            page.flags.is_empty()
                && page.unchecked_flags.is_empty()
                && page.changed_flags.is_empty(),
            "lost={lost}"
        );
    }
    Ok(())
}

/// The owner said that it is live. Then nobody can tell for a while whether it is merged.
#[tokio::test]
async fn resume_remembers_the_release_yes_while_the_merge_is_unknown() -> Result<()> {
    for lost in [false, true] {
        let (mut menu, result) = confirmed_release().await?;
        if lost {
            menu.desk.restart().await?;
            menu.look_at_flag().await?;
        }
        done(
            menu.desk
                .store
                .pause(tap(), &menu.desk.project, 0, Running::MayFinish)
                .await?,
        );
        let during = menu.tick().await?;
        let page = menu.paused_flag(1).await?;
        assert_eq!(during, Next::Stands(Why::Hold(Hold::Project)));
        done(
            menu.desk
                .store
                .go_on(tap(), &menu.desk.project, 1, &[])
                .await?,
        );
        let resumed = menu.tick().await?;
        if lost {
            menu.desk
                .store
                .report(repository(&menu.task, &result, true))
                .await?;
        }
        menu.tick().await?;
        menu.later(DAY).await?;
        assert_eq!(menu.wrote, [10.0, 50.0]);
        if lost {
            assert!(matches!(resumed, Next::Stands(Why::CannotTellLive(_))));
            unchecked_schedule(&page, &menu.task, false);
        } else {
            assert_eq!(page.flags.len(), 1);
            assert!(page.flags[0].moves && page.flags[0].to == 50.0);
        }
    }
    Ok(())
}

/// Three tries were refused. Then the flag has that share after all.
#[tokio::test]
async fn resume_names_a_refused_move_that_can_be_observed_later() -> Result<()> {
    let mut menu = Menu::open().await?;
    for _ in 0..3 {
        let moved = menu.begins().await?;
        menu.ends(&moved, ActionState::Refused).await?;
        menu.tick().await?;
        menu.now += HOUR;
    }
    let asks = menu.tick().await?;
    done(
        menu.desk
            .store
            .pause(tap(), &menu.desk.project, 0, Running::MayFinish)
            .await?,
    );
    menu.tick().await?;
    let page = menu.paused_flag(1).await?;
    done(
        menu.desk
            .store
            .go_on(tap(), &menu.desk.project, 1, &[])
            .await?,
    );
    menu.outside.variant = "new";
    menu.by_hand(10.0);
    assert_eq!(asks, Next::Asks(Ask::CannotMove));
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.later(DAY).await?;
    assert_eq!(menu.wrote, [50.0]);
    unchecked_schedule(&page, &menu.task, false);
    Ok(())
}

#[tokio::test]
async fn a_reserved_step_waits_for_the_place_before_writing() -> Result<()> {
    let mut menu = Menu::at_ten().await?;
    menu.now += DAY;
    let FlagMove::Now { id, .. } = menu.begins().await? else {
        unreachable!()
    };
    let store = &menu.desk.store;
    assert!(
        store
            .may_still_move("home", &id, Schedule, menu.now)
            .await?
    );
    sqlx::query("UPDATE artifacts SET place_before='previous' WHERE id=?")
        .bind(&menu.flag)
        .execute(&menu.desk.raw)
        .await?;
    assert!(
        !store
            .may_still_move("home", &id, Schedule, menu.now)
            .await?
    );
    Ok(())
}

#[tokio::test]
async fn an_automatic_off_waits_for_the_place_at_both_checks() -> Result<()> {
    for reserved in [false, true] {
        let mut menu = Menu::at_ten().await?;
        menu.outside.place = Some("A".into());
        menu.look_at_flag().await?;
        menu.worst = 0.4;
        menu.now += DAY;
        if reserved {
            let FlagMove::Now { id, .. } = menu.begins().await? else {
                unreachable!()
            };
            menu.outside.place = Some("B".into());
            menu.look_at_flag().await?;
            assert!(
                !menu
                    .desk
                    .store
                    .may_still_move("home", &id, Schedule, menu.now)
                    .await?
            );
        } else {
            menu.outside.place = Some("B".into());
            menu.tick().await?;
            assert_eq!(menu.wrote, [10.0]);
            assert_eq!(menu.started().await?, 1);
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_moved_flag_takes_no_schedule_or_step_approval() -> Result<()> {
    let whole = block(STEPS);
    let mut menu = Menu::designed(&design(&whole)).await?;
    menu.outside.place = Some("A".into());
    menu.look_at_flag().await?;
    menu.outside.place = Some("B".into());
    menu.look_at_flag().await?;
    let refused = |tap| {
        let Tapped::Refused(Refusal::Schedule(why)) = tap else {
            panic!("{tap:?}")
        };
        assert!(why.contains("This is right"), "{why}");
    };
    refused(menu.approve(1, 1, 0, true).await?);
    done(menu.approve(1, 1, 0, false).await?);
    refused(lets(&menu, (1, 1), &[(&menu.flag, &whole)]).await?);
    assert!(menu.before().await?.is_none());
    menu.outside.place = Some("A".into());
    menu.look_at_flag().await?;
    done(lets(&menu, (1, 1), &[(&menu.flag, &whole)]).await?);

    let mut menu = Menu::at_ten().await?;
    menu.outside.place = Some("A".into());
    done(
        menu.desk
            .store
            .always_needs_person(tap(), NeedsAt::Space, Action::Flag)
            .await?,
    );
    assert_eq!(menu.later(DAY).await?, Next::Asks(Ask::NextStep(50.0)));
    let asks = menu.asked().await?;
    menu.outside.place = Some("B".into());
    menu.look_at_flag().await?;
    let before = menu.view().await?;
    refused(menu.yes(&asks).await?);
    assert_eq!(menu.view().await?, before);
    menu.outside.place = Some("A".into());
    assert_eq!(menu.tick().await?, Next::Asks(Ask::NextStep(50.0)));
    assert_eq!(menu.wrote, [10.0]);
    done(menu.yes(&menu.asked().await?).await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    Ok(())
}
