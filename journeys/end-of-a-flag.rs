// Guards rights, tap, data: only the owner deletes a flag, exactly as shown, once, and after its code is gone everywhere
// Runs with: outside
// In Orchard: yes
//! A flag that everyone has goes out of the code, and once that runs everywhere the owner deletes it.
//! The flag, the places and the merges are stand-ins, and the test says what time it is.

#[allow(dead_code)] // Each journey uses its own part of it.
mod cuts;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicI64, Ordering},
};

use cuts::{Cuts, cut_short};
use desk::*;
use orchard_core::{
    artifact::{
        ByShare, Condition, Contained, Contains, Field, Look, Measured, Of, Reading, Test, Type,
        Value, Values,
    },
    flag_end::{Ask, Next, Reads, Runs, Why},
    point::{Point, Stage},
    rollout::Ended,
};
use orchard_store::{
    About, ActionEnd, ActionState, ActionWords, Allowed, Approve, AtPlace, ByRule, DeleteNow,
    EndLooked, EndTap, EndView, FlagMove, FlagOver, Kept, Looked, MayMove, NewDelete, NewLink,
    NewPhase, NewTask, NotNow, OfKind, ReadsIn, Refusal, Saving, Seen, SeenArchiving, SendingState,
    Stood, Store, Tap, Tapped, ToActFor, Undoes, Waiting, WaitsFor, Way,
};
use outside::{Letter, link};
use sqlx::Result;

const HOUR: i64 = 60 * 60_000;
const DAY: i64 = 24 * HOUR;
const BEGIN: i64 = 1_800_000_000_000;
const DIGEST: &str = "what set and off do";
const DELETES: &str = "what delete does";
const TOLD: &str = "Take the flag out of the code.";
const EVERYONE: f64 = 100.0;
const DAYS: &str = "14 days after everyone has it";

static MERGES: AtomicI64 = AtomicI64::new(1);

fn block(flag: &str, clean_up: &str) -> String {
    format!(
        "```rollout\nflag: {flag}\nwith: variant = new\nneeds: this change\nruns in: production\nsteps: 100% for 1 hour\n\
         watch: errors, good up to 0.1, off from 0.2, at least 500\n\
         if a number turns bad: turn it off\noff is enough: yes\nclean up: {clean_up}\n```\n"
    )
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
        rollout_inputs: Some(vec![orchard_core::artifact::Input {
            name: "variant".into(),
            title: "Which menu".into(),
            of: Type::Text,
            values: vec![],
            value_titles: Default::default(),
            at_least: None,
            at_most: None,
            optional: false,
            starts_with: Some("variant".into()),
            values_from: None,
            entries: vec![],
        }]),
        fields: vec![
            field("on", Type::YesNo),
            field("share", Type::Number),
            field("reads", Type::Number),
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
        title: "Delete the flag".into(),
        changes: "It goes for good.".into(),
        protects: "Other flags stay.".into(),
        risk: None,
        acts_as: None,
        seen_by_others: true,
        can_be_undone: false,
    }
}

/// What people get by the design.
fn with() -> (Values, BTreeMap<String, String>) {
    let variant = || "variant".to_owned();
    (
        [(variant(), Value::Text("new".into()))].into(),
        [(variant(), variant())].into(),
    )
}

/// One flag outside. Its version counts everything that anybody wrote.
#[derive(Clone, Debug)]
struct Flag {
    id: String,
    rollout: String,
    share: f64,
    /// What those get who have it.
    variant: &'static str,
    version: i64,
    is_there: bool,
    answers: bool,
}

/// A task whose flags everyone has.
struct Shop {
    desk: Desk,
    task: String,
    flags: BTreeMap<&'static str, Flag>,
    /// Each place with what it says of a commit.
    places: BTreeMap<&'static str, (String, BTreeMap<String, Contains>)>,
    errors: String,
    now: i64,
    /// How often the source says that a flag is read. `None` if it does not say it now.
    reads: Option<f64>,
    /// Whether the artifact type has a field for that.
    counts: bool,
    deletes: Option<&'static str>,
    names: Vec<String>,
    /// How often a program deleted something outside.
    deleted: Vec<&'static str>,
}

impl Shop {
    async fn everyone_has(names: &[&'static str]) -> Result<Self> {
        Self::with(names, DAYS).await
    }

    async fn with(names: &[&'static str], clean_up: &str) -> Result<Self> {
        let mut shop = Self::designed(names, clean_up).await?;
        for name in names {
            shop.opens(name).await?;
        }
        Ok(shop)
    }

    /// Its change is merged and live, and nobody has a flag yet.
    async fn designed(names: &[&'static str], clean_up: &str) -> Result<Self> {
        let desk = Desk::open().await?;
        let blocks: Vec<_> = names.iter().map(|name| block(name, clean_up)).collect();
        let design = format!("# A new menu\n\n{}", blocks.join("\n"));
        let task = new_task(&desk, &design).await?;
        let linked = async |theirs| Ok::<_, sqlx::Error>(in_task(&desk, theirs, &task).await?);
        let mut flags = BTreeMap::new();
        for name in names {
            let flag = Flag {
                id: linked(name).await?,
                rollout: String::new(),
                share: 0.0,
                variant: "new",
                version: 1,
                is_there: true,
                answers: true,
            };
            flags.insert(*name, flag);
        }
        let place = linked("production").await?;
        let errors = linked("errors").await?;
        let mut shop = Self {
            desk,
            task,
            flags,
            places: [("production", (place, BTreeMap::new()))].into(),
            errors,
            now: BEGIN,
            reads: Some(0.0),
            counts: true,
            deletes: Some(DELETES),
            names: vec!["src/menu.rs".into()],
            deleted: vec![],
        };
        shop.look_everywhere().await?;
        shop.approve(1, 0, names, clean_up).await?;
        let commit = shop.merges().await?;
        shop.runs("production", &commit, Contains::Yes).await?;
        Ok(shop)
    }

    async fn approve(
        &mut self,
        revision: i64,
        publication: i64,
        names: &[&'static str],
        clean_up: &str,
    ) -> Result<()> {
        let store = &self.desk.store;
        let blocks: Vec<_> = names.iter().map(|name| block(name, clean_up)).collect();
        let schedules = blocks.iter().map(|block| {
            let block = block.trim_start_matches("```rollout\n");
            block.split("\n```").next().unwrap()
        });
        let before = store.flags_before("home", &self.task).await?;
        let place = &self.places["production"].0;
        let rights: Vec<_> = (names.iter().zip(schedules))
            .map(|(name, schedule)| MayMove {
                schedule,
                flag: &self.flags[name].id,
                place: Some(place),
                numbers: std::slice::from_ref(&self.errors),
                logs: None,
                says: "Orchard moves it by itself.",
                digest: DIGEST,
                name: Some(name),
                share: self.flags[name].share,
                before: (before.iter())
                    .find(|one| one.flag == self.flags[name].id)
                    .map(|one| &*one.shown),
                now: self.now,
            })
            .collect();
        let view = store.task("home", &self.task).await?.unwrap();
        let left_out = view
            .change(None)
            .unwrap()
            .line
            .left_out
            .map(|left_out| left_out.id);
        let shown = Approve {
            changes: orchard_store::ChangesShown::default(),
            revision,
            newest: revision,
            accepted: 0,
            drafts: None,
            review: None,
            publication,
            plan: self.desk.plan(&self.task).await?.version,
            closes: &[],
            stops: &[],
            outdates: &[],
            left_out: left_out.as_deref(),
            starts: None,
            optional: &[],
            rollouts: &rights,
        };
        assert!(matches!(
            store.approve(tap(), &self.task, shown).await?,
            Tapped::Done(_)
        ));
        for view in store.rollouts_of("home", &self.task).await? {
            let mut flags = self.flags.values_mut();
            let flag = flags.find(|flag| flag.id == view.flag).unwrap();
            if view.ended.is_none() {
                flag.rollout = view.id;
            }
        }
        Ok(())
    }

    /// The work of now is accepted and merged. Gives the commit.
    async fn merges(&self) -> Result<String> {
        let result = self.desk.accept_all(&self.task).await?;
        self.sent(&result).await
    }

    /// This result is merged as a new commit.
    async fn sent(&self, result: &str) -> Result<String> {
        let commit = self.records(result).await?;
        (self.desk.store)
            .report(repository(&self.task, result, true))
            .await?;
        Ok(commit)
    }

    async fn records(&self, result: &str) -> Result<String> {
        let commit = format!("c{}", MERGES.fetch_add(1, Ordering::Relaxed));
        let raw = &self.desk.raw;
        sqlx::query("UPDATE sendings SET later=? WHERE later IS NULL")
            .bind(&commit)
            .execute(raw)
            .await?;
        sqlx::query(
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
                files,author,title,text,credit,at,sent_by,commit_id,state,request_there,number,stood,merged_as,
                merge,line)
            SELECT 'home',?2,?1,?3,'github','github.com','cafe/shop',0,'main','b','p','[]','Kim','A','',
                '',1,'Kim','w','opened','yes',1,'merged',?2,count(*),?1||'-1' FROM sendings",
        )
        .bind(&self.task)
        .bind(&commit)
        .bind(result)
        .execute(raw)
        .await?;
        Ok(commit)
    }

    /// A pull request with this result is open, and its source has not said yet that it was merged.
    async fn opened(&self, result: &str) -> Result<String> {
        let id = self.records(result).await?;
        sqlx::query(
            "UPDATE sendings SET stood='open', as_sent=1, merged_as=NULL, merge=NULL WHERE id=?",
        )
        .bind(&id)
        .execute(&self.desk.raw)
        .await?;
        Ok(id)
    }

    /// The pull requests that Orchard still asks about.
    async fn asks_about(&self) -> Result<usize> {
        let all = (self.desk.store).open_sendings("home", &self.desk.project);
        Ok(all.await?.len())
    }

    /// The owner takes the flag from this task.
    async fn unlinks(&self, task: &str) -> Result<()> {
        self.takes_from(task, &self.flags["menu"].id).await
    }

    async fn takes_from(&self, task: &str, artifact: &str) -> Result<()> {
        let link =
            "SELECT id, number FROM artifact_links WHERE task=? AND artifact=? AND ended IS NULL";
        let (id, number): (String, i64) = sqlx::query_as(link)
            .bind(task)
            .bind(artifact)
            .fetch_one(&self.desk.raw)
            .await?;
        done(
            (self.desk.store)
                .unlink(tap(), &id, number, self.now)
                .await?,
        );
        Ok(())
    }

    /// The tasks whose places the Host asks before anybody deletes this flag.
    async fn asked(&self) -> Result<Vec<String>> {
        let flag = &self.flags["menu"].id;
        self.desk.store.who_takes_out("home", flag).await
    }

    /// This place says it of this commit from now on.
    async fn runs(&mut self, place: &'static str, commit: &str, is: Contains) -> Result<()> {
        let (_, said) = self.places.get_mut(place).unwrap();
        said.insert(commit.into(), is);
        self.look_at_place(place).await?;
        Ok(())
    }

    async fn keep(&self, id: &str, kind: &OfKind, seen: Seen<'_>) -> Result<i64> {
        let store = &self.desk.store;
        let look = store.begin_look("home", id, self.now).await?.unwrap();
        match (store.keep_look("home", id, look, kind, seen, self.now)).await? {
            Kept::Kept { .. } => Ok(look),
            Kept::Older => panic!("no older reading"),
            Kept::Late => panic!("nobody else looked"),
        }
    }

    async fn look_at_flag(&self, name: &str) -> Result<i64> {
        let flag = &self.flags[name];
        if !flag.answers {
            let unknown = Seen::Unknown("Nobody answers.", None);
            return self.keep(&flag.id, &flags(), unknown).await;
        }
        if !flag.is_there {
            return self
                .keep(&flag.id, &flags(), Seen::Gone("It is not in the file."))
                .await;
        }
        let mut fields = vec![
            ("on", Value::YesNo(flag.share > 0.0)),
            ("share", Value::Number(flag.share)),
            ("variant", Value::Text(flag.variant.into())),
        ];
        fields.extend(self.reads.map(|reads| ("reads", Value::Number(reads))));
        let look = look(name, flag.version.to_string(), fields, None);
        self.keep(&flag.id, &flags(), Seen::Reading(&look)).await
    }

    async fn look_at_place(&self, name: &str) -> Result<i64> {
        let (id, said) = &self.places[name];
        let said = said.iter().map(|(commit, is)| Contained {
            is: *is,
            ..Contained::cannot_tell(commit, "Release 7 is there.")
        });
        let look = look(name, "7".into(), vec![], Some(said.collect()));
        let kind = OfKind {
            digest: "places".into(),
            ..OfKind::default()
        };
        self.keep(id, &kind, Seen::Reading(&look)).await
    }

    /// The looks that a tap makes, by the artifact.
    async fn look_everywhere(&self) -> Result<BTreeMap<String, i64>> {
        let mut looks = BTreeMap::new();
        for (name, flag) in &self.flags {
            looks.insert(flag.id.clone(), self.look_at_flag(name).await?);
        }
        for (name, (id, _)) in &self.places {
            looks.insert(id.clone(), self.look_at_place(name).await?);
        }
        Ok(looks)
    }

    /// The flag goes to everyone by its schedule.
    async fn opens(&mut self, name: &'static str) -> Result<()> {
        self.opens_as(name, ActionState::Did).await
    }

    /// Its source shows it for everyone, and the program that should do that ended like this.
    async fn opens_as(&mut self, name: &'static str, ended: ActionState) -> Result<()> {
        for _ in 0..8 {
            match self.steps(name).await? {
                None => return Ok(()),
                Some(FlagMove::Now { id, .. }) => {
                    let flag = self.flags.get_mut(name).unwrap();
                    flag.share = EVERYONE;
                    flag.version += 1;
                    self.ended(&id, ended).await?;
                }
                Some(_) => self.now += HOUR,
            }
        }
        panic!("it did not open")
    }

    /// The Host looks at everything and asks for the next step of its schedule. `None` if all are over.
    async fn steps(&self, name: &str) -> Result<Option<FlagMove>> {
        let rollout = &self.flags[name].rollout;
        let store = &self.desk.store;
        let one = store.rollout("home", rollout).await?.unwrap();
        if one.ended.is_some() {
            return Ok(None);
        }
        let flag = self.look_at_flag(name).await?;
        let place = AtPlace::Looked(self.look_at_place("production").await?);
        let numbers = [Some(orchard_core::artifact::Measurement::Values(
            Measured {
                highest: 0.01,
                lowest: 0.0,
                samples: 800.0,
                from: one.at.read_to,
                until: self.now,
            },
        ))];
        let (share, (with, shows)) = (by_share(), with());
        let looked = Looked {
            rollout,
            turn: one.turn,
            flag: Some(flag),
            place,
            measured: Some(&numbers),
            logs: orchard_store::LogsHere::NotYet,
            way: Some(Way {
                share: &share,
                with: &with,
                shows: &shows,
            }),
            kind: &flags(),
            digest: DIGEST,
            operation: &outside::request(),
            words: &|_, given, _| Ok((given.clone(), words())),
        };
        Ok(Some(
            store
                .move_on("home", looked, orchard_store::FlagPass::Schedule, self.now)
                .await?,
        ))
    }

    /// All of its steps are over, because everyone had the flag before.
    async fn everyone_has_it_already(&self) -> Result<()> {
        sqlx::query("UPDATE rollouts SET ended='done', ended_at=?, since=? WHERE id=?")
            .bind(self.now)
            .bind(self.now)
            .bind(&self.flags["menu"].rollout)
            .execute(&self.desk.raw)
            .await?;
        self.ticks().await
    }

    async fn archive(&self) -> Result<()> {
        let (store, project) = (&self.desk.store, &self.desk.project);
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
        Ok(())
    }

    async fn ended(&self, action: &str, state: ActionState) -> Result<()> {
        let end = ActionEnd {
            state,
            says: "The file is locked.",
            version: None,
            entry: None,
            made: None,
        };
        let store = &self.desk.store;
        assert!(store.end_action("home", action, end, self.now).await?);
        Ok(())
    }

    /// Calls this with what the Host knows of the artifact types, as it is now.
    async fn with_looked<T>(
        &self,
        fresh: Option<&BTreeMap<String, i64>>,
        call: impl AsyncFnOnce(EndLooked<'_>) -> Result<T>,
    ) -> Result<T> {
        let (share, (with, shows)) = (by_share(), with());
        let places: Vec<_> = self.places.values().map(|(id, _)| id.clone()).collect();
        call(EndLooked {
            way: Some(Way {
                share: &share,
                with: &with,
                shows: &shows,
            }),
            deletes: self.deletes,
            reads: match self.counts {
                true => ReadsIn::Field("reads"),
                false => ReadsIn::Nowhere,
            },
            places: &places,
            names: Some(Some(&self.names)),
            fresh,
        })
        .await
    }

    async fn view(&self, name: &str) -> Result<EndView> {
        let rollout = &self.flags[name].rollout;
        let view = self.with_looked(None, async |looked| {
            let store = &self.desk.store;
            store.flag_end("home", rollout, looked, self.now).await
        });
        Ok(view.await?.unwrap())
    }

    /// What the Host does by itself: it looks everywhere and keeps what that says.
    async fn ticks(&self) -> Result<()> {
        self.look_everywhere().await?;
        for flag in self.flags.values() {
            let watched = self.with_looked(None, async |looked| {
                let store = &self.desk.store;
                store
                    .watch_flag_end("home", &flag.rollout, looked, self.now)
                    .await
            });
            watched.await?;
        }
        Ok(())
    }

    async fn says(&self, name: &str) -> Result<Next> {
        self.ticks().await?;
        Ok(self.view(name).await?.next.unwrap())
    }

    async fn later(&mut self, by: i64) -> Result<()> {
        self.now += by;
        self.ticks().await
    }

    /// One tap at a page that showed this, with a look at everything before it.
    async fn taps(
        &self,
        tap: Tap<'_>,
        (name, shown): (&str, &str),
        wants: &str,
    ) -> Result<Tapped<Option<DeleteNow>>> {
        let fresh = self.look_everywhere().await?;
        self.taps_with(&self.desk.store, &fresh, tap, (name, shown), wants)
            .await
    }

    async fn taps_with(
        &self,
        store: &Store,
        fresh: &BTreeMap<String, i64>,
        tap: Tap<'_>,
        (name, shown): (&str, &str),
        wants: &str,
    ) -> Result<Tapped<Option<DeleteNow>>> {
        let rollout = &self.flags[name].rollout;
        let (kind, words, operation) = (flags(), words(), outside::request());
        let wants = match wants {
            "take out" => EndTap::TakeOut(TOLD),
            "is live" => EndTap::IsLive,
            "delete" => EndTap::Delete(NewDelete {
                kind: &kind,
                words: &words,
                operation: &operation,
            }),
            why => EndTap::Keep(why.strip_prefix("keep ").unwrap()),
        };
        self.with_looked(Some(fresh), async |looked| {
            store
                .tap_flag_end(tap, (rollout, shown), wants, looked, self.now)
                .await
        })
        .await
    }

    /// From a page that is up to date.
    async fn tapped(&self, name: &str, wants: &str) -> Result<Tapped<Option<DeleteNow>>> {
        self.ticks().await?;
        let view = self.view(name).await?;
        let shown = if wants.starts_with("keep ") {
            view.keep_shown
        } else {
            view.shown
        };
        self.taps(tap(), (name, &shown), wants).await
    }

    /// An agent took the flag out, and the owner accepted that and merged it. Gives the commit.
    async fn is_taken_out(&mut self, name: &str) -> Result<String> {
        self.later(14 * DAY).await?;
        assert_eq!(done(self.tapped(name, "take out").await?), None);
        self.names = vec![];
        let commit = self.merges().await?;
        self.ticks().await?;
        Ok(commit)
    }

    /// The same, and it runs in production.
    async fn is_ready(&mut self, name: &str) -> Result<String> {
        let commit = self.is_taken_out(name).await?;
        self.runs("production", &commit, Contains::Yes).await?;
        assert_eq!(self.says(name).await?, Next::Asks(Ask::Delete));
        Ok(commit)
    }

    /// An agent links it to this task, and the owner did not confirm that. Gives the artifact.
    async fn agent_links(&self, theirs: &str, task: &str) -> Result<String> {
        let id = in_task(&self.desk, theirs, task).await?;
        let only_said =
            "UPDATE artifact_links SET confirmed=0, by='agent' WHERE task=? AND artifact=?";
        let link = sqlx::query(only_said).bind(task).bind(&id);
        assert_eq!(link.execute(&self.desk.raw).await?.rows_affected(), 1);
        Ok(id)
    }

    /// It is accepted, and the owner says that it is merged. Orchard does not know as which commit.
    async fn merges_unseen(&self) -> Result<String> {
        let result = self.desk.accept_all(&self.task).await?;
        let sent = self.opened(&result).await?;
        self.owner_says_merged(true).await?;
        Ok(sent)
    }

    /// The owner goes on without the last steps, which only read. Gives the result of the whole task.
    async fn leaves_out_the_rest(&self) -> Result<String> {
        let store = &self.desk.store;
        let rest = store
            .task("home", &self.task)
            .await?
            .unwrap()
            .change(None)
            .unwrap()
            .line
            .rest;
        let rest = rest.expect("the rest only reads");
        done(store.leave_out(tap(), &self.task, &rest).await?);
        Ok(rest.result)
    }

    /// The flag is out of the code, merged and live, and the owner went on without the last steps. Gives the
    /// result.
    async fn is_taken_out_without_the_rest(&mut self) -> Result<String> {
        let only_read = "UPDATE phases SET read_only=1 WHERE task=? AND position>1";
        let only_read = sqlx::query(only_read).bind(&self.task);
        assert_eq!(only_read.execute(&self.desk.raw).await?.rows_affected(), 2);
        self.later(14 * DAY).await?;
        done(self.tapped("menu", "take out").await?);
        self.names = vec![];
        let built = self.desk.accept(&self.task, 0).await?;
        assert_eq!(self.leaves_out_the_rest().await?, built);
        let commit = self.sent(&built).await?;
        self.runs("production", &commit, Contains::Yes).await?;
        self.ticks().await?;
        Ok(built)
    }

    async fn is_ready_without_the_rest(&mut self) -> Result<String> {
        let built = self.is_taken_out_without_the_rest().await?;
        assert_eq!(self.says("menu").await?, Next::Asks(Ask::Delete));
        Ok(built)
    }

    /// The owner opens the work with this result again.
    async fn opens_again(&self, result: &str, publication: i64) -> Result<()> {
        let undoes = Undoes {
            publication,
            ..Undoes::default()
        };
        let store = &self.desk.store;
        done(store.reopen(tap(), result, undoes, "One is left").await?);
        Ok(())
    }

    async fn owner_says_merged(&self, is_merged: bool) -> Result<()> {
        let said = self.desk.say(&self.task, Point::Merged, is_merged).await?;
        done(said.unwrap());
        Ok(())
    }

    /// Its source says now as which commit this was merged.
    async fn seen_as(&self, sent: &str, commit: &str) -> Result<()> {
        let is_merged = SendingState::Opened {
            number: 1,
            as_sent: true,
            draft: false,
            stood: Stood::Merged,
            merged_as: Some(commit.to_owned()),
            by_us: true,
            created: false,
        };
        self.desk.store.stands("home", sent, &is_merged).await
    }

    /// The tap that deletes it. Nothing happened outside yet.
    async fn begins(&self, name: &str) -> Result<DeleteNow> {
        Ok(done(self.tapped(name, "delete").await?).unwrap())
    }

    /// What its program does.
    async fn deletes(&mut self, name: &'static str, begun: &DeleteNow) -> Result<()> {
        assert!(self.may_delete(begun).await?);
        assert_eq!(begun.theirs, name);
        let flag = self.flags.get_mut(name).unwrap();
        assert_eq!(begun.version, flag.version.to_string());
        flag.is_there = false;
        self.deleted.push(name);
        Ok(())
    }

    async fn is_done(&self) -> Result<bool> {
        Ok(self.desk.plan(&self.task).await?.done.is_some())
    }

    async fn over(&self, name: &str) -> Result<Option<FlagOver>> {
        Ok(self.view(name).await?.over.map(|(over, ..)| over))
    }

    /// Whether the program of this tap may still start, by the last looks.
    async fn may_delete(&self, begun: &DeleteNow) -> Result<bool> {
        self.with_looked(None, async |looked| {
            let store = &self.desk.store;
            store
                .may_still_delete("home", begun, looked, (self.now, self.now))
                .await
        })
        .await
    }

    /// Another task has the same flag, by its own right. From here on the shop is about that one. Gives
    /// the task and the rollout from before.
    async fn another_task(&mut self) -> Result<(String, String)> {
        let design = format!("# The next menu\n\n{}", block("menu", DAYS));
        let task = new_task(&self.desk, &design).await?;
        for theirs in ["menu", "production", "errors"] {
            in_task(&self.desk, theirs, &task).await?;
        }
        let first = (
            std::mem::replace(&mut self.task, task),
            self.flags["menu"].rollout.clone(),
        );
        self.approve(1, 0, MENU, DAYS).await?;
        assert_ne!(self.flags["menu"].rollout, first.1);
        Ok(first)
    }

    /// From here on the shop is about this one again. Gives the one from before.
    fn turns_to(&mut self, (task, rollout): (String, String)) -> (String, String) {
        let flag = self.flags.get_mut("menu").unwrap();
        (
            std::mem::replace(&mut self.task, task),
            std::mem::replace(&mut flag.rollout, rollout),
        )
    }

    /// How often anybody began to delete something.
    async fn tries(&self) -> Result<i64> {
        let all = "SELECT count(*) FROM flag_deletes";
        sqlx::query_scalar(all).fetch_one(&self.desk.raw).await
    }
}

fn look(
    title: &str,
    version: String,
    fields: Vec<(&str, Value)>,
    contains: Option<Vec<Contained>>,
) -> Look {
    let fields = fields.into_iter();
    Look {
        title: title.into(),
        link: None,
        acts_as: None,
        reading: Reading {
            source_at: None,
            version,
            fields: fields.map(|(name, value)| (name.into(), value)).collect(),
            entries: vec![],
            more: false,
        },
        signed: vec![],
        data: "null".into(),
        parts: None,
        contains,
        place: None,
        measured: None,
        logs: None,
        details: None,
        why_failed: None,
    }
}

async fn in_task(desk: &Desk, theirs: &str, task: &str) -> Result<String> {
    in_kind(desk, theirs, task, "file").await
}

async fn in_kind(desk: &Desk, theirs: &str, task: &str, kind: &str) -> Result<String> {
    let new = NewLink {
        place: None,
        kind,
        theirs,
        title: theirs,
        link: None,
        task,
        about: About {
            role: "What this task needs",
            wants: &[],
            phase: None,
        },
    };
    Ok(link(&desk.store, "home", new).await?.artifact)
}

async fn new_task(desk: &Desk, design: &str) -> Result<String> {
    let phase = |name| NewPhase {
        parallel: false,
        name,
        purpose: "",
        proof: "",
        read_only: false,
        review: false,
        designs: false,
        part_of: None,
        shares_agent: false,
        skills: &[],
    };
    let task = NewTask {
        project: &desk.project,
        title: "A new menu",
        outcome: "",
        design,
        workflow: "feature",
        snapshot: "{}",
        phases: &PHASES.map(phase),
        initiative: None,
        optional: &[],
        advice: &[],
    };
    Ok(done(desk.store.create_task(tap(), task, None).await?))
}

fn refused<T: std::fmt::Debug>(tapped: &Tapped<T>, why: &str) {
    let is_refused = matches!(tapped, Tapped::Refused(Refusal::Outdated));
    assert!(is_refused, "{why}: {tapped:?}");
}

const MENU: &[&str] = &["menu"];

#[tokio::test]
async fn a_flag_goes_out_of_the_code_and_then_the_owner_deletes_it() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let since = shop.now;
    let Next::Stands(Why::Waits(until)) = shop.says("menu").await? else {
        panic!("its days go by")
    };
    assert!((13 * DAY..=14 * DAY).contains(&(until - since)));
    assert!(!shop.is_done().await?, "the flag is still in the code");
    refused(&shop.tapped("menu", "take out").await?, "it is too early");

    let commit = shop.is_taken_out("menu").await?;
    let there = shop.says("menu").await?;
    assert_eq!(there, Next::Stands(Why::CannotTellLive(0)), "nobody asked");
    refused(&shop.tapped("menu", "delete").await?, "unknown is not live");
    shop.runs("production", &commit, Contains::No).await?;
    let not_live = Next::Stands(Why::NotLive(0));
    assert_eq!(shop.says("menu").await?, not_live, "merged is not live");
    refused(&shop.tapped("menu", "delete").await?, "it does not run");

    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    assert!(!shop.is_done().await?);
    let begun = shop.begins("menu").await?;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Deleting));
    shop.deletes("menu", &begun).await?;
    shop.ended(&begun.action, ActionState::Did).await?;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    assert!(shop.is_done().await?);
    assert_eq!((shop.tries().await?, shop.deleted.len()), (1, 1));
    Ok(())
}

/// The change that takes a flag out is another one than the change that others wait for.
#[tokio::test]
async fn whoever_waited_for_the_change_does_not_wait_again() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let other = shop.desk.task("Next menu").await?;
    let waits = [
        until(&shop.task, Point::Merged),
        until(&shop.task, Point::FlagEveryone),
    ];
    shop.ticks().await?;
    for wait in waits {
        done(shop.desk.set(&other, None, &[wait]).await?.unwrap());
        let is_met = async || {
            let plan = shop.desk.plan(&other).await?;
            Ok::<_, sqlx::Error>(plan.waits[0].reads == orchard_core::point::Reading::Reached)
        };
        assert!(is_met().await?);
    }
    shop.later(14 * DAY).await?;
    let store = &shop.desk.store;
    let before = store.accepted_commits("home", &shop.desk.project).await?;
    let before = before.into_iter().filter(|one| one.task == shop.task);
    let before: Vec<_> = before.map(|one| one.commit).collect();
    assert!(!before.is_empty());
    done(shop.tapped("menu", "take out").await?);
    let met = async |shop: &Shop| {
        let plan = shop.desk.plan(&other).await?;
        Ok::<_, sqlx::Error>(plan.waits[0].reads)
    };
    let reached = orchard_core::point::Reading::Reached;
    assert_eq!(met(&shop).await?, reached, "while it is taken out");
    // Whoever begins now needs the commit that they waited for, and that one is there.
    let needs = async |shop: &Shop| -> Result<Vec<String>> {
        let plan = shop.desk.plan(&other).await?;
        assert!(!plan.waits[0].not_in_base, "the base branch has it");
        let store = &shop.desk.store;
        let all = store.waited_commits("home", &shop.desk.project).await?;
        let all = all.into_iter().filter(|one| one.task == shop.task);
        Ok(all.map(|one| one.commit).collect())
    };
    assert_eq!(needs(&shop).await?, before);
    let stage = async |shop: &Shop| Ok::<_, sqlx::Error>(shop.desk.plan(&shop.task).await?.stage);
    assert_eq!(stage(&shop).await?, Stage::Open, "an agent works on it");
    shop.names = vec![];
    let taken_out = shop.desk.accept_all(&shop.task).await?;
    assert_eq!(needs(&shop).await?, before, "accepted and not merged");
    assert_eq!(stage(&shop).await?, Stage::OnItsWay);
    let commit = shop.sent(&taken_out).await?;
    assert_eq!(needs(&shop).await?, before, "merged as another commit");
    assert_eq!(met(&shop).await?, reached, "after its merge");
    // Somebody turns the flag off at its source. That takes nothing away once no code asks for it.
    shop.flags.get_mut("menu").unwrap().share = 0.0;
    shop.ticks().await?;
    let not_yet = orchard_core::point::Reading::NotYet;
    assert_eq!(met(&shop).await?, not_yet, "the old code still runs");
    shop.runs("production", &commit, Contains::Yes).await?;
    shop.ticks().await?;
    assert_eq!(met(&shop).await?, reached, "it runs without the flag");
    let runs = "production";
    shop.runs(runs, &commit, Contains::CannotTell).await?;
    let unknown = Next::Stands(Why::CannotTellLive(0));
    assert_eq!(shop.says("menu").await?, unknown);
    assert_eq!(
        met(&shop).await?,
        orchard_core::point::Reading::Unknown,
        "a failed look cannot prove everyone has it"
    );
    shop.runs(runs, &commit, Contains::Yes).await?;
    assert_eq!(
        met(&shop).await?,
        reached,
        "the first clear look restores it"
    );
    shop.runs(runs, &commit, Contains::No).await?;
    shop.ticks().await?;
    assert_eq!(met(&shop).await?, not_yet, "somebody took it back");
    shop.runs(runs, &commit, Contains::Yes).await?;
    let begun = shop.begins("menu").await?;
    shop.deletes("menu", &begun).await?;
    shop.ended(&begun.action, ActionState::Did).await?;
    shop.ticks().await?;
    assert_eq!(met(&shop).await?, reached, "after the flag is gone");
    assert!(shop.is_done().await?);
    Ok(())
}

/// The owner approves the same version once more, such as with another optional step. What an older page
/// shows does not count any more, and the end goes on as it was.
#[tokio::test]
async fn the_same_design_approved_again_leaves_the_end_as_it_is() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(14 * DAY).await?;
    let before = shop.view("menu").await?;
    let rollout = shop.flags["menu"].rollout.clone();
    shop.approve(1, 1, &[], DAYS).await?;
    assert_eq!(shop.flags["menu"].rollout, rollout, "nothing began anew");
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::TakeOut));
    let tapped = shop.taps(tap(), ("menu", &before.shown), "take out");
    refused(&tapped.await?, "the page is from before that yes");
    done(shop.tapped("menu", "take out").await?);

    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    shop.approve(1, 1, &[], DAYS).await?;
    let begun = shop.begins("menu").await?;
    shop.deletes("menu", &begun).await?;
    shop.ended(&begun.action, ActionState::Did).await?;
    shop.ticks().await?;
    assert!(shop.is_done().await?);
    Ok(())
}

/// The step that built it is optional and off since. Nobody can work there, so the next one takes it out.
#[tokio::test]
async fn a_step_that_is_off_takes_nothing_out() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    sqlx::query("INSERT INTO optional_parts(space,task,part,name) VALUES ('home',?,'step',?)")
        .bind(&shop.task)
        .bind(PHASES[0])
        .execute(&shop.desk.raw)
        .await?;
    shop.later(14 * DAY).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::TakeOut));
    done(shop.tapped("menu", "take out").await?);
    let told: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT p.name FROM phases p JOIN results r ON r.space=p.space AND r.phase=p.id
        WHERE p.task=? AND r.superseded=0",
    )
    .bind(&shop.task)
    .fetch_all(&shop.desk.raw)
    .await?;
    assert_eq!(told, [PHASES[0]], "only what is off keeps its result");
    Ok(())
}

/// The owner takes away the only place that could say it, and the design names none.
#[tokio::test]
async fn a_removed_place_cannot_prove_everyone_has_it() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let place = shop.places["production"].0.clone();
    sqlx::query("UPDATE rollouts SET place=NULL")
        .execute(&shop.desk.raw)
        .await?;
    let other = shop.desk.task("Next menu").await?;
    shop.is_ready("menu").await?;
    let wait = until(&shop.task, Point::FlagEveryone);
    done(shop.desk.set(&other, None, &[wait]).await?.unwrap());
    let met = async |shop: &Shop| {
        let plan = shop.desk.plan(&other).await?;
        Ok::<_, sqlx::Error>(plan.waits[0].reads == orchard_core::point::Reading::Reached)
    };
    shop.flags.get_mut("menu").unwrap().share = 0.0;
    shop.ticks().await?;
    assert!(met(&shop).await?);
    shop.takes_from(&shop.task, &place).await?;
    assert!(shop.view("menu").await?.missing_place);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    refused(&shop.tapped("menu", "delete").await?, "nobody can say it");
    assert_eq!(
        shop.desk.plan(&other).await?.waits[0].reads,
        orchard_core::point::Reading::Unknown
    );
    Ok(())
}

/// Its owner turns the flag off first, and leaves it there or deletes it. Both end the task.
#[tokio::test]
async fn a_flag_that_is_off_and_that_no_code_reads_ends_its_task_as_well() -> Result<()> {
    for wants in ["keep Its history is needed", "delete"] {
        let mut shop = Shop::everyone_has(MENU).await?;
        shop.is_ready("menu").await?;
        shop.flags.get_mut("menu").unwrap().share = 0.0;
        shop.ticks().await?;
        if let Some(begun) = done(shop.tapped("menu", wants).await?) {
            shop.deletes("menu", &begun).await?;
            shop.ended(&begun.action, ActionState::Did).await?;
        }
        shop.ticks().await?;
        assert!(shop.is_done().await?, "{wants}");
    }
    // One look finds all of it, and nobody looks at this flag again.
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_taken_out("menu").await?;
    shop.runs("production", &commit, Contains::No).await?;
    shop.flags.get_mut("menu").unwrap().share = 0.0;
    shop.ticks().await?;
    assert!(!shop.is_done().await?);
    shop.runs("production", &commit, Contains::Yes).await?;
    shop.flags.get_mut("menu").unwrap().is_there = false;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    assert!(shop.is_done().await?, "live and gone at once");
    // Another flag of the same task that stays in the code changes nothing about it.
    let mut shop = Shop::everyone_has(&["menu", "menu-eu"]).await?;
    done(shop.tapped("menu", "keep Support needs it").await?);
    let commit = shop.is_taken_out("menu-eu").await?;
    shop.runs("production", &commit, Contains::Yes).await?;
    shop.flags.get_mut("menu-eu").unwrap().share = 0.0;
    let begun = shop.begins("menu-eu").await?;
    shop.deletes("menu-eu", &begun).await?;
    shop.ended(&begun.action, ActionState::Did).await?;
    shop.ticks().await?;
    assert!(shop.is_done().await?, "one kept and one gone");
    Ok(())
}

/// Each of these alone, between the page and the tap.
#[tokio::test]
async fn a_tap_deletes_only_what_the_card_showed() -> Result<()> {
    let changes = [
        "nothing",
        "somebody turned it down",
        "somebody else wrote the flag",
        "a place says no",
        "a place cannot tell",
        "a new place",
        "a new place whose artifact type is gone",
        "the code names it again",
        "somebody reads it",
        "nobody knows who reads it",
        "nobody can read the flag",
        "its artifact type does something else",
        "its artifact type cannot do it",
        "it is not linked any more",
    ];
    for change in changes {
        let mut shop = Shop::everyone_has(MENU).await?;
        let commit = shop.is_ready("menu").await?;
        let shown = shop.view("menu").await?.shown;
        let flag = shop.flags.get_mut("menu").unwrap();
        match change {
            "nothing" => {}
            "somebody turned it down" => (flag.share, flag.version) = (50.0, flag.version + 1),
            "somebody else wrote the flag" => flag.version += 1,
            "a place says no" => shop.runs("production", &commit, Contains::No).await?,
            "a place cannot tell" => {
                (shop.runs("production", &commit, Contains::CannotTell)).await?;
            }
            "a new place" => {
                let id = in_task(&shop.desk, "staging", &shop.task).await?;
                let said = [(commit, Contains::Yes)].into();
                shop.places.insert("staging", (id, said));
                let before = shop.view("menu").await?.shown;
                assert_ne!(before, shown, "nobody has looked there yet");
            }
            "a new place whose artifact type is gone" => {
                let id = in_task(&shop.desk, "staging", &shop.task).await?;
                shop.places.insert("staging", (id, BTreeMap::new()));
                shop.runs("staging", &commit, Contains::Yes).await?;
                shop.places.remove("staging");
            }
            "the code names it again" => shop.names = vec!["src/again.rs".into()],
            "somebody reads it" => shop.reads = Some(3.0),
            "nobody knows who reads it" => shop.reads = None,
            "nobody can read the flag" => flag.answers = false,
            "its artifact type does something else" => shop.deletes = Some("another program"),
            "its artifact type cannot do it" => shop.deletes = None,
            "it is not linked any more" => {
                sqlx::query("UPDATE artifact_links SET ended=1 WHERE artifact=?")
                    .bind(&flag.id)
                    .execute(&shop.desk.raw)
                    .await?;
            }
            other => panic!("{other}"),
        }
        let tapped = shop.taps(tap(), ("menu", &shown), "delete").await?;
        if change == "nothing" {
            assert!(matches!(tapped, Tapped::Done(Some(_))), "{tapped:?}");
        } else {
            refused(&tapped, change);
            assert_eq!(shop.tries().await?, 0, "{change}");
            assert_ne!(
                shop.view("menu").await?.shown,
                shown,
                "{change}: shown anew"
            );
        }
    }
    Ok(())
}

/// What a tap could not look at is unknown, whatever was stored before.
#[tokio::test]
async fn an_old_look_deletes_nothing() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    let looks = shop.look_everywhere().await?;
    for missing in looks.keys() {
        let mut some = looks.clone();
        some.remove(missing);
        let store = &shop.desk.store;
        let tapped = shop.taps_with(store, &some, tap(), ("menu", &shown), "delete");
        refused(&tapped.await?, missing);
    }
    assert_eq!(shop.tries().await?, 0);
    Ok(())
}

#[tokio::test]
async fn what_the_source_does_not_count_is_unknown_and_no_lock() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.counts = false;
    shop.is_ready("menu").await?;
    assert_eq!(shop.view("menu").await?.reads, Reads::NobodyCounts);
    shop.counts = true;
    shop.reads = Some(2.0);
    assert_eq!(
        shop.says("menu").await?,
        Next::Stands(Why::StillRead(2.0)),
        "a source that counts holds it"
    );
    shop.reads = None;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::ReadsUnknown));
    Ok(())
}

#[tokio::test]
async fn a_deployment_that_is_taken_back_holds_it() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_ready("menu").await?;
    shop.runs("production", &commit, Contains::No).await?;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::TakenBack(0)));
    let place = &shop.view("menu").await?.places[0];
    assert_eq!(place.runs, Runs::No { before: true });
    refused(&shop.tapped("menu", "delete").await?, "it was taken back");
    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    Ok(())
}

/// No agent, no Lead, no rule, no moment and no ordinary button.
#[tokio::test]
async fn only_a_tap_of_the_owner_deletes() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let (flag, rollout) = {
        let flag = &shop.flags["menu"];
        (flag.id.clone(), flag.rollout.clone())
    };
    // The two ways by which a rule acts, with an action of the artifact type and with a name that it made up.
    for action in ["turn_off", "end"] {
        let wanted = ByRule {
            look: shop.look_at_flag("menu").await?,
            what: ToActFor {
                artifact: &flag,
                action,
                task: &shop.task,
                draft: None,
            },
            kind: &flags(),
            operation: &outside::request(),
            words: &|given, _| Ok((given.clone(), words())),
        };
        let store = &shop.desk.store;
        let allowed = store.begin_by_rule("home", wanted, shop.now).await?;
        assert!(matches!(allowed, Allowed::No(_)), "{action}: {allowed:?}");
        if action == "turn_off" {
            assert_eq!(allowed, Allowed::No(NotNow::HasSchedule));
        }
    }
    // Whatever else gets into the data, a try to delete belongs to an action of the owner alone.
    let raw = &shop.desk.raw;
    for (n, (by, more)) in [
        ("agent", "proposed_by='call'"),
        ("lead", "proposed_by='call'"),
        ("rule", "rule=1"),
        ("kind", "moment=1"),
        ("owner", "proposed_by='call'"),
        ("owner", "rule=1"),
        ("owner", "moment=1"),
        ("owner", "decided_by=NULL"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("x-forged-{n}");
        let mut one = raw.acquire().await?;
        sqlx::query("PRAGMA foreign_keys=OFF; PRAGMA ignore_check_constraints=ON")
            .execute(&mut *one)
            .await?;
        sqlx::query(
            "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,operation,
                state,by,task,at,decided_by,decided_at,runs)
            VALUES ('home',?,?,'end','{}','2','files','{}',?,'refused',?,?,1,'drew',1,'end')",
        )
        .bind(&id)
        .bind(&flag)
        .bind(&id)
        .bind(by)
        .bind(&shop.task)
        .execute(&mut *one)
        .await?;
        let more = more.replace("'call'", &format!("'call-{n}'"));
        sqlx::query(&format!("UPDATE artifact_actions SET {more} WHERE id=?"))
            .bind(&id)
            .execute(&mut *one)
            .await?;
        let forged = sqlx::query("INSERT INTO flag_deletes VALUES ('home',?,99,?,1)")
            .bind(&rollout)
            .bind(&id)
            .execute(&mut *one)
            .await;
        let why = forged.expect_err(&more).to_string();
        assert!(why.contains("only the owner deletes"), "{by} {more}: {why}");
        let begun = DeleteNow {
            action: id,
            theirs: "menu".into(),
            version: String::new(),
            rests: String::new(),
        };
        assert!(!shop.may_delete(&begun).await?);
        one.detach();
    }
    assert_eq!(shop.tries().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_flag_that_orchard_did_not_open_is_not_deleted_here() -> Result<()> {
    let mut shop = Shop::designed(MENU, DAYS).await?;
    let flag = shop.flags.get_mut("menu").unwrap();
    (flag.share, flag.version) = (EVERYONE, 2);
    shop.look_at_flag("menu").await?;
    // Somebody else gave it to everyone, and the owner goes on from there.
    shop.everyone_has_it_already().await?;
    let commit = shop.is_taken_out("menu").await?;
    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::DeleteThere));
    assert!(!shop.view("menu").await?.opened_here);
    refused(&shop.tapped("menu", "delete").await?, "it only watched");
    // Somebody deletes it at its source, and that ends it.
    shop.flags.get_mut("menu").unwrap().is_there = false;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    assert!(shop.is_done().await?);
    Ok(())
}

/// The source refused it, and somebody else gave the flag to everyone in that moment.
#[tokio::test]
async fn a_flag_is_opened_here_only_if_its_program_did_it() -> Result<()> {
    let not_here = [
        ActionState::Refused,
        ActionState::Outdated,
        ActionState::Unsure,
    ];
    for ended in not_here {
        let mut shop = Shop::designed(MENU, DAYS).await?;
        shop.opens_as("menu", ended).await?;
        let commit = shop.is_taken_out("menu").await?;
        shop.runs("production", &commit, Contains::Yes).await?;
        let there = Next::Asks(Ask::DeleteThere);
        assert_eq!(shop.says("menu").await?, there, "{ended:?}");
        refused(&shop.tapped("menu", "delete").await?, "somebody else did");
        if ended == ActionState::Unsure {
            // The owner found out that it did.
            let id = "SELECT action FROM rollout_moves";
            let id: String = sqlx::query_scalar(id).fetch_one(&shop.desk.raw).await?;
            let store = &shop.desk.store;
            done(store.settle_action(tap(), &id, true, shop.now).await?);
            assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
        }
    }
    Ok(())
}

/// Its program did it, and nobody heard of it.
#[tokio::test]
async fn a_lost_answer_is_looked_up_and_nothing_is_deleted_twice() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    let same = named("one tap");
    let begun = done(shop.taps(same, ("menu", &shown), "delete").await?).unwrap();
    let again = shop.taps(same, ("menu", &shown), "delete").await?;
    assert!(matches!(&again, Tapped::Repeat(id) if *id == begun.action));
    refused(&shop.tapped("menu", "delete").await?, "its program runs");
    shop.deletes("menu", &begun).await?;
    // Orchard ends before it hears of it, and another one starts.
    shop.desk.restart().await?;
    let store = &shop.desk.store;
    let cut = store.cut_off_actions("home", "Orchard ended.", shop.now);
    assert_eq!(cut.await?, 1);
    assert_eq!(
        shop.view("menu").await?.next,
        Some(Next::Stands(Why::Shows))
    );
    shop.ticks().await?;
    assert_eq!(
        shop.over("menu").await?,
        None,
        "the first absence preceded the first deployment answer"
    );
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    assert_eq!((shop.tries().await?, shop.deleted.len()), (1, 1));
    let state: String = sqlx::query_scalar("SELECT state FROM artifact_actions WHERE id=?")
        .bind(&begun.action)
        .fetch_one(&shop.desk.raw)
        .await?;
    assert_eq!(state, "unsure", "absence is no receipt for our own attempt");
    Ok(())
}

/// It did not happen, and that shows only after a while.
#[tokio::test]
async fn a_try_that_nobody_knows_waits_for_a_look_before_the_next() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let begun = shop.begins("menu").await?;
    shop.ended(&begun.action, ActionState::Unsure).await?;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Shows));
    refused(&shop.tapped("menu", "delete").await?, "nobody knows it yet");
    shop.later(10 * 60_000).await?;
    let view = shop.view("menu").await?;
    assert_eq!(view.next, Some(Next::Asks(Ask::Delete)));
    assert_eq!(view.tried.unwrap().ended, Ended::Unsure);
    let first = begun.action;
    let begun = shop.begins("menu").await?;
    shop.deletes("menu", &begun).await?;
    shop.ended(&begun.action, ActionState::Did).await?;
    shop.ticks().await?;
    assert!(shop.is_done().await?);
    assert_eq!((shop.tries().await?, shop.deleted.len()), (2, 1));
    let answer: String = sqlx::query_scalar("SELECT state FROM artifact_actions WHERE id=?")
        .bind(&first)
        .fetch_one(&shop.desk.raw)
        .await?;
    let open: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM open_actions WHERE id=?)")
        .bind(&first)
        .fetch_one(&shop.desk.raw)
        .await?;
    assert!(!open, "a successful retry closes the question");
    for happened in [true, false] {
        assert!(
            matches!(
                shop.desk
                    .store
                    .settle_action(tap(), &first, happened, shop.now)
                    .await?,
                Tapped::Refused(Refusal::Outdated)
            ),
            "a stale page cannot answer the earlier attempt"
        );
    }
    assert_eq!(
        answer, "unsure",
        "a second try says nothing about the first"
    );
    Ok(())
}

/// Wherever the Host is cut off, there is one try or none.
#[tokio::test]
async fn whoever_is_cut_off_begins_to_delete_once() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    let mut cuts = Cuts::default();
    for _ in 0..Cuts::TRIES {
        let fresh = shop.look_everywhere().await?;
        let store = &shop.desk.store;
        let tapping = shop.taps_with(store, &fresh, named("cut"), ("menu", &shown), "delete");
        let _ = cut_short(cuts.pauses, tapping).await;
        // A call that was cut short may still be committing. What is read after this is final.
        let writer = shop.desk.raw.begin_with("BEGIN IMMEDIATE").await?;
        writer.rollback().await?;
        shop.desk.restart().await?;
        if shop.tries().await? == 1 {
            break;
        }
        cuts.enough(false);
    }
    assert!(cuts.made > 0, "nothing was cut short");
    let began = "SELECT count(*) FROM artifact_actions WHERE action='end' AND state='running'";
    let began: i64 = sqlx::query_scalar(began).fetch_one(&shop.desk.raw).await?;
    assert_eq!((shop.tries().await?, began), (1, 1));
    let again = shop.taps(named("cut"), ("menu", &shown), "delete").await?;
    assert!(matches!(again, Tapped::Repeat(_)), "{again:?}");
    Ok(())
}

/// One flag at two sources is two cards. If one of them fails, the next tap is about that one alone.
#[tokio::test]
async fn a_second_tap_does_only_what_is_left() -> Result<()> {
    let mut shop = Shop::everyone_has(&["menu", "menu-eu"]).await?;
    let commit = shop.is_taken_out("menu").await?;
    shop.runs("production", &commit, Contains::Yes).await?;
    // The other one is still in the code.
    assert_eq!(shop.says("menu-eu").await?, Next::Asks(Ask::TakeOut));
    let commit = {
        done(shop.tapped("menu-eu", "take out").await?);
        shop.merges().await?
    };
    shop.runs("production", &commit, Contains::Yes).await?;
    for name in ["menu", "menu-eu"] {
        assert_eq!(shop.says(name).await?, Next::Asks(Ask::Delete), "{name}");
    }
    let (first, second) = (shop.begins("menu").await?, shop.begins("menu-eu").await?);
    shop.deletes("menu", &first).await?;
    shop.ended(&first.action, ActionState::Did).await?;
    shop.ended(&second.action, ActionState::Refused).await?;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    assert!(!shop.is_done().await?, "one of them is left");
    let left = shop.view("menu-eu").await?;
    assert_eq!(left.next, Some(Next::Asks(Ask::Delete)));
    let tried = left.tried.unwrap();
    assert_eq!(tried.ended, Ended::Refused);
    assert_eq!(tried.says.as_deref(), Some("The file is locked."));
    refused(&shop.tapped("menu", "delete").await?, "it is gone");
    let again = shop.begins("menu-eu").await?;
    shop.deletes("menu-eu", &again).await?;
    shop.ended(&again.action, ActionState::Did).await?;
    shop.ticks().await?;
    assert_eq!(shop.deleted, ["menu", "menu-eu"], "each of them once");
    assert!(shop.is_done().await?);
    Ok(())
}

#[tokio::test]
async fn a_flag_that_is_gone_already_is_no_error() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.flags.get_mut("menu").unwrap().is_there = false;
    // The code still asks for it, whatever its days are.
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::TakeOutGone));
    done(shop.tapped("menu", "take out").await?);
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Leaves));
    assert!(!shop.is_done().await?);
    let commit = shop.merges().await?;
    // What runs there still asks for it.
    shop.runs("production", &commit, Contains::No).await?;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::NotLive(0)));
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, None);
    assert!(!shop.is_done().await?);
    shop.runs("production", &commit, Contains::Yes).await?;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    assert!(shop.is_done().await?);
    assert_eq!(shop.tries().await?, 0);
    Ok(())
}

#[tokio::test]
async fn somebody_who_turns_it_back_stops_its_days() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(13 * DAY).await?;
    shop.flags.get_mut("menu").unwrap().share = 50.0;
    let back = Next::Asks(Ask::TurnedBack(Some(50.0)));
    assert_eq!(shop.says("menu").await?, back);
    shop.flags.get_mut("menu").unwrap().share = EVERYONE;
    shop.later(2 * DAY).await?;
    let said = shop.says("menu").await?;
    assert!(matches!(said, Next::Stands(Why::Waits(_))), "{said:?}");
    shop.later(14 * DAY).await?;
    done(shop.tapped("menu", "take out").await?);
    // The change would give the new way to everyone, so the owner has to know it.
    shop.flags.get_mut("menu").unwrap().share = 50.0;
    assert_eq!(shop.says("menu").await?, back);
    refused(
        &shop.tapped("menu", "keep Later").await?,
        "it is on its way",
    );
    Ok(())
}

/// Somebody turned it back and on again, and each was read before anybody asked about its end. Orchard can
/// also have ended in between.
#[tokio::test]
async fn a_flag_that_was_back_between_two_looks_begins_its_days_again() -> Result<()> {
    let turns: [(&str, f64, &str); 3] = [
        ("half of the people", 50.0, "new"),
        ("the wrong variant", EVERYONE, "other"),
        ("nobody", 0.0, "new"),
    ];
    for (what, share, variant) in turns {
        let mut shop = Shop::everyone_has(MENU).await?;
        shop.later(13 * DAY).await?;
        shop.now += 2 * DAY;
        for (share, variant) in [(share, variant), (EVERYONE, "new")] {
            let flag = shop.flags.get_mut("menu").unwrap();
            (flag.share, flag.variant) = (share, variant);
            flag.version += 1;
            shop.look_at_flag("menu").await?;
        }
        shop.desk.restart().await?;
        let end = shop.view("menu").await?;
        assert!(end.awaiting_look);
        assert_eq!(end.next, Some(Next::Stands(Why::FlagUnknown)));
        shop.look_at_flag("menu").await?;
        let Some(Next::Stands(Why::Waits(until))) = shop.view("menu").await?.next else {
            panic!("{what}: its days begin again")
        };
        assert_eq!(until, shop.now + 14 * DAY, "{what}");
        refused(&shop.tapped("menu", "take out").await?, what);
        // It was said once and is not said again.
        let since = shop.now;
        shop.later(DAY).await?;
        let waits = Next::Stands(Why::Waits(since + 14 * DAY));
        assert_eq!(shop.says("menu").await?, waits, "{what}");
        shop.later(13 * DAY).await?;
        assert_eq!(shop.says("menu").await?, Next::Asks(Ask::TakeOut));
    }
    // It was gone for a moment, and is back as it was.
    let mut gone = Shop::everyone_has(MENU).await?;
    gone.later(13 * DAY).await?;
    gone.now += 2 * DAY;
    for is_there in [false, true] {
        gone.flags.get_mut("menu").unwrap().is_there = is_there;
        gone.look_at_flag("menu").await?;
    }
    let again = Next::Stands(Why::Waits(gone.now + 14 * DAY));
    assert_eq!(gone.says("menu").await?, again);
    // What says nothing about who has it begins nothing again, however often it changes.
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(13 * DAY).await?;
    shop.now += 2 * DAY;
    for reads in 0..5 {
        shop.reads = Some(f64::from(reads));
        shop.look_at_flag("menu").await?;
    }
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::TakeOut));
    // Nobody asked for so long that not every reading was kept.
    for reads in 0..=101 {
        shop.reads = Some(f64::from(reads));
        shop.look_at_flag("menu").await?;
    }
    let again = Next::Stands(Why::Waits(shop.now + 14 * DAY));
    assert_eq!(shop.says("menu").await?, again);
    Ok(())
}

/// Its last step gives it to everyone and still goes on. Whoever turns it back then begins its days anew.
#[tokio::test]
async fn a_flag_that_was_back_in_its_last_step_begins_its_days_at_the_end_of_that() -> Result<()> {
    for (is_back, looks_again) in [(false, false), (true, false), (true, true)] {
        let mut shop = Shop::designed(MENU, DAYS).await?;
        let Some(FlagMove::Now { id, .. }) = shop.steps("menu").await? else {
            panic!("it opens")
        };
        let flag = shop.flags.get_mut("menu").unwrap();
        (flag.share, flag.version) = (EVERYONE, 2);
        shop.ended(&id, ActionState::Did).await?;
        shop.steps("menu").await?;
        let mut since = shop.now;
        shop.now += HOUR / 2;
        if is_back {
            for share in [50.0, EVERYONE] {
                let flag = shop.flags.get_mut("menu").unwrap();
                (flag.share, flag.version) = (share, flag.version + 1);
                shop.look_at_flag("menu").await?;
            }
            if looks_again {
                since = shop.now;
                shop.steps("menu").await?;
            }
        }
        shop.now += HOUR;
        let ends = shop.now;
        while shop.steps("menu").await?.is_some() {}
        if is_back && !looks_again {
            since = ends;
        }
        let waits = Next::Stands(Why::Waits(since + 14 * DAY));
        let case = format!("back: {is_back}, a look after that: {looks_again}");
        assert_eq!(shop.says("menu").await?, waits, "{case}");
    }
    Ok(())
}

/// People get something else, also if everyone gets it.
#[tokio::test]
async fn the_wrong_variant_lets_nobody_go_on() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let other = shop.desk.task("Next menu").await?;
    let waits = [until(&shop.task, Point::FlagEveryone)];
    done(shop.desk.set(&other, None, &waits).await?.unwrap());
    let goes_on = async |shop: &Shop| {
        shop.ticks().await?;
        let plan = shop.desk.plan(&other).await?;
        Ok::<_, sqlx::Error>(plan.waits[0].reads == orchard_core::point::Reading::Reached)
    };
    assert!(goes_on(&shop).await?);
    for (share, variant, goes) in [
        (0.0, "new", false),
        (EVERYONE, "other", false),
        (0.0, "other", false),
        (EVERYONE, "new", true),
        (EVERYONE, "other", false),
    ] {
        let flag = shop.flags.get_mut("menu").unwrap();
        (flag.share, flag.variant) = (share, variant);
        assert_eq!(goes_on(&shop).await?, goes, "{share}% of {variant}");
    }
    Ok(())
}

/// The same while Orchard still opens it, whoever looked.
#[tokio::test]
async fn the_wrong_variant_lets_nobody_go_on_while_it_opens() -> Result<()> {
    let mut shop = Shop::designed(MENU, DAYS).await?;
    let other = shop.desk.task("Next menu").await?;
    let waits = [until(&shop.task, Point::FlagEveryone)];
    done(shop.desk.set(&other, None, &waits).await?.unwrap());
    let is_met = async |shop: &Shop| {
        let plan = shop.desk.plan(&other).await?;
        Ok::<_, sqlx::Error>(plan.waits[0].reads == orchard_core::point::Reading::Reached)
    };
    // As the Host does after each step, and nowhere else.
    let goes_on = async |shop: &Shop| {
        let store = &shop.desk.store;
        store
            .report_flags("home", &shop.flags["menu"].rollout)
            .await?;
        is_met(shop).await
    };
    let Some(FlagMove::Now { id, .. }) = shop.steps("menu").await? else {
        panic!("it opens")
    };
    let flag = shop.flags.get_mut("menu").unwrap();
    (flag.share, flag.version, flag.variant) = (EVERYONE, 2, "other");
    shop.ended(&id, ActionState::Did).await?;
    shop.steps("menu").await?;
    assert!(!goes_on(&shop).await?, "they get the other variant");
    shop.flags.get_mut("menu").unwrap().variant = "new";
    shop.steps("menu").await?;
    assert!(goes_on(&shop).await?);

    // A look before a tap that moves nothing.
    shop.flags.get_mut("menu").unwrap().variant = "other";
    let look = shop.look_at_flag("menu").await?;
    let (share, (with, shows)) = (by_share(), with());
    let way = Way {
        share: &share,
        with: &with,
        shows: &shows,
    };
    let rollout = shop.flags["menu"].rollout.clone();
    let store = &shop.desk.store;
    let saw = store.saw_flag("home", &rollout, (Some(look), Some(way)), shop.now);
    assert!(!saw.await?, "it is the same share");
    assert!(!is_met(&shop).await?, "that look says it by itself");

    // The owner approved the design again, and nobody looked since.
    let design = format!("# Another menu\n\n{}", block("menu", DAYS));
    done(store.revise(tap(), &shop.task, &design, 1).await?);
    shop.approve(2, 1, MENU, DAYS).await?;
    assert!(!goes_on(&shop).await?, "nobody read what they get");
    Ok(())
}

#[tokio::test]
async fn the_owner_keeps_a_flag_with_a_reason() -> Result<()> {
    let shop = Shop::everyone_has(MENU).await?;
    let nothing = shop.tapped("menu", "keep  ").await?;
    assert!(matches!(nothing, Tapped::Refused(Refusal::NoteNeeded)));
    assert!(!shop.is_done().await?);
    done(shop.tapped("menu", "keep Support needs it").await?);
    let view = shop.view("menu").await?;
    let (over, _, by) = view.over.unwrap();
    assert_eq!((over, by.as_deref()), (FlagOver::Kept, Some("drew")));
    assert_eq!(view.why.as_deref(), Some("Support needs it"));
    assert!(shop.is_done().await?);
    refused(&shop.tapped("menu", "take out").await?, "it stays");
    Ok(())
}

/// The archived project keeps the end of its flag, and a deleted one leaves no word of it.
#[tokio::test]
async fn a_deleted_project_leaves_nothing_of_the_end_of_a_flag() -> Result<()> {
    let mut shop = Shop::everyone_has(&["menu", "menu-eu"]).await?;
    done(shop.tapped("menu", "keep Secret reason").await?);
    let commit = shop.is_taken_out("menu-eu").await?;
    shop.runs("production", &commit, Contains::Yes).await?;
    let begun = shop.begins("menu-eu").await?;
    shop.ended(&begun.action, ActionState::Refused).await?;
    let (store, project) = (&shop.desk.store, &shop.desk.project);
    shop.archive().await?;
    assert_eq!(store.open_flag_ends("home").await?, []);
    let away = store.archived_projects("home").await?.remove(0);
    let gone = store.delete_project(
        tap(),
        project,
        away.pause,
        &away.name,
        away.only_here(&BTreeSet::new()),
        Default::default(),
    );
    done(gone.await?);
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM flag_ends)+(SELECT count(*) FROM flag_deletes)
            +(SELECT count(*) FROM commands WHERE what LIKE '%Secret reason%')",
    )
    .fetch_one(&shop.desk.raw)
    .await?;
    assert_eq!(left, 0);
    Ok(())
}

#[tokio::test]
async fn a_flag_that_the_design_keeps_has_no_end() -> Result<()> {
    let shop = Shop::with(MENU, "stays, because support needs it").await?;
    let rollout = &shop.flags["menu"].rollout;
    let end = shop.with_looked(None, async |looked| {
        let store = &shop.desk.store;
        store.flag_end("home", rollout, looked, shop.now).await
    });
    assert_eq!(end.await?, None);
    Ok(())
}

/// Without a place that can say it, the owner says it once, and only for this change.
#[tokio::test]
async fn a_merge_that_nobody_saw_is_live_when_the_owner_says_so() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(14 * DAY).await?;
    done(shop.tapped("menu", "take out").await?);
    let sent = shop.merges_unseen().await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    refused(&shop.tapped("menu", "delete").await?, "nobody said it");
    done(shop.tapped("menu", "is live").await?);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    // Orchard goes on asking as which commit. Once its source says that, its place is asked, whatever
    // somebody said.
    assert_eq!(shop.asks_about().await?, 1, "nobody knows the commit yet");
    let commit = "c".repeat(40);
    shop.seen_as(&sent, &commit).await?;
    assert_eq!(shop.asks_about().await?, 0, "there is nothing left to ask");
    let unknown = Next::Stands(Why::CannotTellLive(0));
    assert_eq!(shop.says("menu").await?, unknown);
    shop.runs("production", &commit, Contains::No).await?;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::NotLive(0)));
    refused(&shop.tapped("menu", "delete").await?, "it does not run");
    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    Ok(())
}

/// The owner was wrong about it, and says so before or after a look.
#[tokio::test]
async fn a_merge_that_the_owner_takes_back_is_live_no_more() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(14 * DAY).await?;
    done(shop.tapped("menu", "take out").await?);
    shop.merges_unseen().await?;
    shop.ticks().await?;
    let old = shop.view("menu").await?.shown;
    done(shop.tapped("menu", "is live").await?);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    let shown = shop.view("menu").await?.shown;
    shop.owner_says_merged(false).await?;
    let leaves = Next::Stands(Why::Leaves);
    assert_eq!(shop.view("menu").await?.next, Some(leaves), "at once");
    let tapped = shop.taps(tap(), ("menu", &shown), "delete").await?;
    refused(&tapped, "it is not merged");
    assert_eq!(shop.says("menu").await?, leaves);
    // What was said of the first merge says nothing about another one.
    shop.owner_says_merged(true).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    let tapped = shop.taps(tap(), ("menu", &old), "is live").await?;
    refused(&tapped, "that page is about the merge before");
    done(shop.tapped("menu", "is live").await?);

    // The work goes on, so somebody missed something. Until that is merged it stands still.
    shop.desk.take_back(&shop.task).await?;
    assert_eq!(shop.says("menu").await?, leaves);
    // Another result is another change.
    shop.desk.accept_all(&shop.task).await?;
    assert_eq!(shop.says("menu").await?, leaves);
    shop.owner_says_merged(true).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    let is_out = shop.view("menu").await?.runs_everywhere;
    assert!(!is_out, "nobody knows whether that one runs");
    assert_eq!(shop.tries().await?, 0);
    Ok(())
}

/// A page about the first result shows nothing of the second one, also if both look the same.
#[tokio::test]
async fn it_runs_everywhere_counts_only_for_the_result_on_screen() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(14 * DAY).await?;
    done(shop.tapped("menu", "take out").await?);
    shop.merges_unseen().await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    let first = shop.view("menu").await?.shown;
    shop.desk.take_back(&shop.task).await?;
    shop.desk.accept_all(&shop.task).await?;
    shop.owner_says_merged(true).await?;
    let tapped = shop.taps(tap(), ("menu", &first), "is live").await?;
    refused(&tapped, "it was about the first one");
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    Ok(())
}

/// The owner says no and yes again, and nobody asked about the end in between.
#[tokio::test]
async fn a_merge_that_was_none_for_a_moment_has_to_be_live_again() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(14 * DAY).await?;
    done(shop.tapped("menu", "take out").await?);
    shop.merges_unseen().await?;
    shop.ticks().await?;
    let runs = shop.view("menu").await?.shown;
    done(shop.taps(tap(), ("menu", &runs), "is live").await?);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    let deletes = shop.view("menu").await?.shown;
    for is_merged in [false, true] {
        shop.owner_says_merged(is_merged).await?;
    }
    let asks = Some(Next::Asks(Ask::IsLive));
    assert_eq!(shop.view("menu").await?.next, asks);
    for (shown, does) in [(&runs, "is live"), (&deletes, "delete")] {
        let tapped = shop.taps(tap(), ("menu", shown), does).await?;
        refused(&tapped, does);
        assert_eq!(shop.view("menu").await?.next, asks, "after {does}");
    }
    // Also between the tap and the program.
    done(shop.tapped("menu", "is live").await?);
    let begun = shop.begins("menu").await?;
    for is_merged in [false, true] {
        shop.owner_says_merged(is_merged).await?;
    }
    assert!(!shop.may_delete(&begun).await?);
    Ok(())
}

/// The first change missed a place in the code, and the owner opens the work again. What says yes to the first
/// commit knows nothing of the second one.
#[tokio::test]
async fn a_second_change_has_to_run_everywhere_as_well() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let first = shop.another_task().await?;
    shop.merges().await?;
    shop.everyone_has_it_already().await?;
    let one = shop.is_taken_out("menu").await?;
    shop.runs("production", &one, Contains::Yes).await?;
    let there = Next::Asks(Ask::DeleteThere);
    assert_eq!(shop.says("menu").await?, there);

    let waits = Next::Stands(Why::OtherTask(0));
    let other_says = async |shop: &mut Shop| {
        let this = shop.turns_to(first.clone());
        let says = shop.view("menu").await?.next.unwrap();
        shop.turns_to(this);
        Ok::<_, sqlx::Error>(says)
    };
    assert_eq!(other_says(&mut shop).await?, Next::Asks(Ask::Delete));
    let leaves = Next::Stands(Why::Leaves);
    shop.desk.take_back(&shop.task).await?;
    assert_eq!(other_says(&mut shop).await?, waits, "it is open again");
    assert_eq!(shop.says("menu").await?, leaves);
    let two = shop.merges().await?;
    assert_ne!(one, two);
    assert_eq!(other_says(&mut shop).await?, waits, "nobody asked");
    let unknown = Next::Stands(Why::CannotTellLive(0));
    assert_eq!(shop.says("menu").await?, unknown);
    shop.runs("production", &two, Contains::No).await?;
    // Nobody took anything back there. This one never ran.
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::NotLive(0)));
    assert_eq!(other_says(&mut shop).await?, waits, "the first one runs");
    shop.runs("production", &two, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, there);
    assert_eq!(other_says(&mut shop).await?, Next::Asks(Ask::Delete));
    Ok(())
}

/// The owner went on without the last steps, and a new approval brings them back after the merge. A look in
/// between must not make the task forget which result was merged. An earlier Orchard could store it so.
#[tokio::test]
async fn steps_that_come_back_after_the_merge_hold_it() -> Result<()> {
    for between in ["nothing", "a look", "a result that was forgotten"] {
        let mut shop = Shop::everyone_has(MENU).await?;
        let built = shop.is_ready_without_the_rest().await?;
        let shown = shop.view("menu").await?.shown;
        let begun = shop.begins("menu").await?;
        shop.ended(&begun.action, ActionState::DidNot).await?;

        let leaves = Next::Stands(Why::Leaves);
        shop.approve(1, 1, &[], DAYS).await?;
        assert_eq!(shop.view("menu").await?.next, Some(leaves), "at once");
        refused(&shop.taps(tap(), ("menu", &shown), "delete").await?, "old");
        assert!(!shop.may_delete(&begun).await?);
        // Without them it is the same change again.
        shop.leaves_out_the_rest().await?;
        assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
        shop.approve(1, 2, &[], DAYS).await?;
        if between != "nothing" {
            assert_eq!(shop.says("menu").await?, leaves);
        }
        if between == "a result that was forgotten" {
            let forgets = sqlx::query("UPDATE flag_ends SET result=NULL");
            forgets.execute(&shop.desk.raw).await?;
        }

        // The first change missed something. The place still says yes to it, and that is true.
        shop.opens_again(&built, 3).await?;
        assert_eq!(shop.view("menu").await?.next, Some(leaves), "{between}");
        assert_eq!(shop.says("menu").await?, leaves, "{between}");
        refused(&shop.tapped("menu", "delete").await?, "it is open again");
        assert_eq!(shop.tries().await?, 1);

        let newer = shop.desk.accept_for(&shop.task, 0, 3).await?;
        shop.leaves_out_the_rest().await?;
        let says = shop.says("menu").await?;
        assert_eq!(says, leaves, "{between}: nobody merged it");
        let newer = shop.sent(&newer).await?;
        let unknown = Next::Stands(Why::CannotTellLive(0));
        assert_eq!(shop.says("menu").await?, unknown);
        shop.runs("production", &newer, Contains::Yes).await?;
        assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    }
    Ok(())
}

/// Another task has the same flag, and its owner could delete it.
#[tokio::test]
async fn steps_that_come_back_hold_the_flag_for_another_task_as_well() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let first = shop.another_task().await?;
    shop.merges().await?;
    shop.everyone_has_it_already().await?;
    let built = shop.is_taken_out_without_the_rest().await?;
    let other_says = async |shop: &mut Shop| {
        let this = shop.turns_to(first.clone());
        let says = shop.view("menu").await?.next.unwrap();
        shop.turns_to(this);
        Ok::<_, sqlx::Error>(says)
    };
    assert_eq!(other_says(&mut shop).await?, Next::Asks(Ask::Delete));
    let waits = Next::Stands(Why::OtherTask(0));
    shop.approve(1, 1, &[], DAYS).await?;
    assert_eq!(other_says(&mut shop).await?, waits, "they are back");
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Leaves));
    shop.opens_again(&built, 2).await?;
    assert_eq!(other_says(&mut shop).await?, waits, "it is open again");
    Ok(())
}

/// The steps that came back are done and bring a result of their own. The owner says that it is merged, and
/// the commit of the first one says nothing about it.
#[tokio::test]
async fn the_result_of_steps_that_came_back_has_to_be_merged_and_live_too() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let built = shop.is_ready_without_the_rest().await?;
    shop.approve(1, 1, &[], DAYS).await?;
    shop.desk.accept_for(&shop.task, 1, 2).await?;
    let newer = shop.desk.accept_for(&shop.task, 2, 2).await?;
    assert_ne!(newer, built);
    let leaves = Next::Stands(Why::Leaves);
    assert_eq!(shop.says("menu").await?, leaves);
    shop.owner_says_merged(true).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    refused(&shop.tapped("menu", "delete").await?, "nobody said it");
    done(shop.tapped("menu", "is live").await?);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    shop.owner_says_merged(false).await?;
    assert_eq!(shop.says("menu").await?, leaves);
    shop.owner_says_merged(true).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    // Its source knows the commit of this result now, so that one counts.
    let commit = shop.records(&newer).await?;
    let unknown = Next::Stands(Why::CannotTellLive(0));
    assert_eq!(shop.says("menu").await?, unknown);
    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    Ok(())
}

#[tokio::test]
async fn an_agent_at_work_comes_first() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.later(14 * DAY).await?;
    shop.desk.take_back(&shop.task).await?;
    let handed = done(shop.desk.start(&shop.task, 2).await?);
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Busy));
    refused(&shop.tapped("menu", "take out").await?, "somebody works");
    let result = shop.desk.finish(&handed).await?;
    shop.sent(&result).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::TakeOut));
    Ok(())
}

/// The owner went on without a phase whose agent waited for news. Taking the flag out goes back to earlier work
/// and brings that phase back, and its agent does not go on by itself once that work is accepted.
#[tokio::test]
async fn taking_a_flag_out_starts_no_agent_that_waited() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let balanced = shop.desk.store.set_balanced(tap(), "codex", true, false);
    done(balanced.await?);
    shop.desk.take_back(&shop.task).await?;
    sqlx::query("UPDATE phases SET read_only=1 WHERE task=? AND position>1")
        .bind(&shop.task)
        .execute(&shop.desk.raw)
        .await?;
    let store = &shop.desk.store;
    let run = done(shop.desk.start(&shop.task, 2).await?);
    let phase = &run.worker.phase;
    let letter = outside::followed(store, "home", phase, &Letter::default()).await?;
    let letter = letter.artifact;
    let on = [WaitsFor {
        artifact: letter.clone(),
        reading: 1,
        events: vec!["signed".into()],
    }];
    let saving = Saving {
        after: run.after,
        files: "base",
        note: "",
        handled: &[],
    };
    let began = store.wait_for(&run.worker, saving, &on, 7, 1).await?;
    assert_eq!(began, Waiting::Began);
    store.confirm_stopped(&run.worker).await?;
    let rest = store
        .task("home", &shop.task)
        .await?
        .unwrap()
        .change(None)
        .unwrap()
        .line
        .rest
        .unwrap();
    done(store.leave_out(tap(), &shop.task, &rest).await?);
    shop.records(&rest.result).await?;
    store
        .report(repository(&shop.task, &rest.result, true))
        .await?;
    shop.later(14 * DAY).await?;
    done(shop.tapped("menu", "take out").await?);

    let store = &shop.desk.store;
    shop.desk.accept(&shop.task, 0).await?;
    shop.desk.accept(&shop.task, 1).await?;
    let signed = Letter {
        signed: true,
        ..Letter::default()
    };
    assert_eq!(outside::see(store, "home", &letter, 2, &signed).await?, 1);
    let kinds = BTreeSet::from(["letter".to_owned()]);
    store.end_waits("home", &kinds, &|| 60_000).await?;
    assert_eq!(store.to_continue("home").await?, []);
    let went = store.continue_awaited(&run.worker, order(), None).await?;
    assert_eq!(went.unwrap_err(), Refusal::Outdated);
    let wait = store.news_waits("home", Some(&shop.task)).await?.remove(0);
    assert_eq!(
        wait.why.as_deref(),
        Some("You went on without this phase meanwhile.")
    );
    // It is there for whoever the owner starts.
    let next = done(shop.desk.start(&shop.task, 2).await?).worker;
    let batch = store.lease(&next, order().policy).await?.unwrap();
    let mut events = batch.news.iter().map(|one| &*one.news.event);
    assert!(events.any(|event| event == "signed"));
    Ok(())
}

const EVERY_TAP: [&str; 4] = ["take out", "keep It is used", "is live", "delete"];

/// An archived project stands still, also where the flag could go at once or stay.
#[tokio::test]
async fn an_archived_project_takes_no_tap_at_its_flags() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    shop.archive().await?;
    for does in EVERY_TAP {
        let tapped = shop.taps(tap(), ("menu", &shown), does).await?;
        let refused = matches!(tapped, Tapped::Refused(Refusal::ProjectArchived));
        assert!(refused, "{does}: {tapped:?}");
    }
    Ok(())
}

/// Nobody deletes anything for a task that was dropped, and taking it up brings the question back.
#[tokio::test]
async fn a_dropped_task_deletes_nothing() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    shop.desk.drop(&shop.task).await?;
    for does in EVERY_TAP {
        let tapped = shop.taps(tap(), ("menu", &shown), does).await?;
        let refused = matches!(tapped, Tapped::Refused(Refusal::Dropped));
        assert!(refused, "{does}: {tapped:?}");
    }
    let store = &shop.desk.store;
    assert_eq!(store.open_flag_ends("home").await?, []);
    shop.desk.take_up(&shop.task).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    // It can also happen after the tap and before the program writes.
    let begun = shop.begins("menu").await?;
    shop.desk.drop(&shop.task).await?;
    assert!(!shop.may_delete(&begun).await?);
    Ok(())
}

/// Between the tap and the program Orchard asks for a token and reads files, and the world goes on.
#[tokio::test]
async fn what_changes_after_the_tap_still_holds_the_program_back() -> Result<()> {
    let changes = [
        "nothing",
        "the project is archived",
        "the project was archived and is back",
        "the task was dropped and is back",
        "it does not run there any more",
        "nobody can tell any more whether it runs",
        "its place is not linked any more",
        "the flag is not linked any more",
        "a place more",
        "its artifact type has other settings",
        "the owner took back the yes to its artifact type",
        "the code names it again",
        "another task has it",
    ];
    for change in changes {
        let mut shop = Shop::everyone_has(MENU).await?;
        let commit = shop.is_ready("menu").await?;
        let begun = shop.begins("menu").await?;
        let ends_link = async |shop: &Shop, id: &str| -> Result<()> {
            let ended = "UPDATE artifact_links SET ended=1 WHERE artifact=?";
            let ended = sqlx::query(ended).bind(id).execute(&shop.desk.raw).await?;
            assert_eq!(ended.rows_affected(), 1);
            Ok(())
        };
        match change {
            "nothing" => {}
            "the project is archived" => shop.archive().await?,
            // Whatever comes back waits for a tap of its own.
            "the project was archived and is back" => {
                shop.archive().await?;
                let (store, project) = (&shop.desk.store, &shop.desk.project);
                let pause = store.archived_projects("home").await?[0].pause;
                done(store.bring_project_back(tap(), project, pause).await?);
            }
            "the task was dropped and is back" => {
                shop.desk.drop(&shop.task).await?;
                shop.desk.take_up(&shop.task).await?;
            }
            "it does not run there any more" => {
                shop.runs("production", &commit, Contains::No).await?;
            }
            "nobody can tell any more whether it runs" => {
                let there = shop.runs("production", &commit, Contains::CannotTell);
                there.await?;
            }
            "its place is not linked any more" => {
                ends_link(&shop, &shop.places["production"].0).await?;
            }
            "the flag is not linked any more" => ends_link(&shop, &shop.flags["menu"].id).await?,
            "a place more" => {
                let id = in_task(&shop.desk, "staging", &shop.task).await?;
                shop.places.insert("staging", (id, BTreeMap::new()));
            }
            "its artifact type has other settings" => shop.deletes = Some("another place"),
            "the owner took back the yes to its artifact type" => shop.deletes = None,
            "the code names it again" => shop.names = vec!["src/again.rs".into()],
            "another task has it" => {
                shop.another_task().await?;
            }
            other => panic!("{other}"),
        }
        assert_eq!(
            shop.may_delete(&begun).await?,
            change == "nothing",
            "{change}"
        );
    }
    Ok(())
}

/// Two tasks have one flag. Neither takes it away from the code of the other one.
#[tokio::test]
async fn a_flag_that_another_task_uses_is_not_deleted() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    let first = shop.another_task().await?;
    let second = shop.turns_to(first);
    let tapped = shop.taps(tap(), ("menu", &shown), "delete").await?;
    refused(&tapped, "the other one opens it");
    let waits = Next::Stands(Why::OtherTask(0));
    assert_eq!(shop.says("menu").await?, waits);
    assert_eq!(shop.view("menu").await?.others, ["A new menu"]);

    // Everyone has it there as well, and its code still asks for it.
    let first = shop.turns_to(second);
    shop.merges().await?;
    shop.everyone_has_it_already().await?;
    let second = shop.turns_to(first);
    assert_eq!(shop.says("menu").await?, waits, "its days go by");
    let first = shop.turns_to(second);
    let commit = shop.is_taken_out("menu").await?;
    let second = shop.turns_to(first);
    assert_eq!(shop.says("menu").await?, waits, "merged is not live");
    refused(&shop.tapped("menu", "delete").await?, "the old code runs");
    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));

    // Both could now, and one tap counts for both.
    let begun = shop.begins("menu").await?;
    let first = shop.turns_to(second);
    let deleting = Next::Stands(Why::Deleting);
    assert_eq!(shop.says("menu").await?, deleting, "for the other one");
    shop.ended(&begun.action, ActionState::Unsure).await?;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Shows));
    refused(&shop.tapped("menu", "delete").await?, "it may be gone");
    assert_eq!(shop.tries().await?, 1);
    shop.flags.get_mut("menu").unwrap().is_there = false;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    shop.turns_to(first);
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    Ok(())
}

/// Nothing takes it out of the code there, so only the owner can say how it goes on.
#[tokio::test]
async fn a_flag_that_is_kept_for_another_task_is_not_deleted_here() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let first = shop.another_task().await?;
    shop.merges().await?;
    shop.everyone_has_it_already().await?;
    done(shop.tapped("menu", "keep Support needs it").await?);
    shop.turns_to(first);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::OtherTask(0)));
    refused(&shop.tapped("menu", "delete").await?, "it stays there");
    assert_eq!(shop.tries().await?, 0);
    done(shop.tapped("menu", "keep The other task has it").await?);
    assert!(shop.is_done().await?);
    Ok(())
}

/// The owner kept it for a task whose code does not ask for it any more.
#[tokio::test]
async fn a_flag_that_was_kept_after_its_code_was_gone_holds_nobody_back() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let first = shop.another_task().await?;
    shop.merges().await?;
    shop.everyone_has_it_already().await?;
    let commit = shop.is_taken_out("menu").await?;
    shop.runs("production", &commit, Contains::Yes).await?;
    // Everyone had it already, so Orchard never opened it for this task.
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::DeleteThere));
    done(shop.tapped("menu", "keep Somebody else has it").await?);
    let second = shop.turns_to(first);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    shop.runs("production", &commit, Contains::No).await?;
    let stays = Next::Asks(Ask::OtherTask(0));
    assert_eq!(shop.says("menu").await?, stays, "somebody took it back");
    shop.runs("production", &commit, Contains::Yes).await?;

    // Its places are asked also after it lost its link to the flag, or a tap could never delete it.
    shop.unlinks(&second.0).await?;
    let both = [shop.task.clone(), second.0];
    assert_eq!(shop.asked().await?, both);
    let begun = shop.begins("menu").await?;
    shop.deletes("menu", &begun).await?;
    shop.ended(&begun.action, ActionState::Did).await?;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    // What is over there is asked no more.
    assert_eq!(shop.asked().await?, both[1..]);
    Ok(())
}

/// The other change was merged without a commit that anybody saw, and the owner said that it runs. Then its
/// source names the commit, and a place says no.
#[tokio::test]
async fn what_is_known_of_another_task_counts_before_anybody_asks_about_that_one() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let first = shop.another_task().await?;
    shop.merges().await?;
    shop.everyone_has_it_already().await?;
    shop.later(14 * DAY).await?;
    done(shop.tapped("menu", "take out").await?);
    let sent = shop.merges_unseen().await?;
    done(shop.tapped("menu", "is live").await?);
    shop.ticks().await?;
    let second = shop.turns_to(first);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    let begun = shop.begins("menu").await?;

    let commit = "d".repeat(40);
    shop.seen_as(&sent, &commit).await?;
    let waits = Next::Stands(Why::OtherTask(0));
    assert!(!shop.may_delete(&begun).await?, "nobody asked that place");
    shop.runs("production", &commit, Contains::No).await?;
    assert!(!shop.may_delete(&begun).await?, "the old code runs there");
    shop.ended(&begun.action, ActionState::Refused).await?;
    assert_eq!(shop.says("menu").await?, waits);
    refused(&shop.tapped("menu", "delete").await?, "the old code runs");
    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));

    // If only an agent said that this is a place of the other one, its yes is none either.
    let by_agent = "UPDATE rollouts SET place=NULL WHERE id=?1;
        UPDATE flag_ends SET is_live=0 WHERE rollout=?1";
    for part in by_agent.split(';') {
        let part = sqlx::query(part).bind(&second.1);
        part.execute(&shop.desk.raw).await?;
    }
    shop.agent_links("production", &second.0).await?;
    assert_eq!(shop.says("menu").await?, waits);
    Ok(())
}

/// What an agent linked holds it like every other link, because the old code can run there. It never says yes
/// in place of the owner.
#[tokio::test]
async fn a_link_that_nobody_confirmed_holds_it_and_opens_nothing() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    let staging = shop.agent_links("staging", &shop.task).await?;
    let told = [(commit.clone(), Contains::No)].into();
    shop.places.insert("staging", (staging.clone(), told));
    let tapped = shop.taps(tap(), ("menu", &shown), "delete").await?;
    refused(&tapped, "it does not run there");
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::NotLive(1)));
    shop.runs("staging", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));

    // An agent links the flag to another task.
    let other = new_task(&shop.desk, "# The next menu").await?;
    shop.agent_links("menu", &other).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::LinkedTask(0)));
    refused(&shop.tapped("menu", "delete").await?, "it may need it");
    shop.unlinks(&other).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));

    // Without a place that the owner confirmed only the owner says that it runs.
    let only = "UPDATE rollouts SET place=NULL WHERE id=?";
    let only = sqlx::query(only).bind(&shop.flags["menu"].rollout);
    only.execute(&shop.desk.raw).await?;
    shop.takes_from(&shop.task, &shop.places["production"].0)
        .await?;
    shop.places.remove("production");
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::IsLive));
    refused(&shop.tapped("menu", "delete").await?, "an agent said it");
    done(shop.tapped("menu", "is live").await?);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    shop.runs("staging", &commit, Contains::No).await?;
    let back = Next::Stands(Why::TakenBack(0));
    assert_eq!(shop.says("menu").await?, back, "a no counts all the same");
    assert_eq!(shop.tries().await?, 0);
    Ok(())
}

/// No design that was approved says a word about the flag there, and its code can still ask for it.
#[tokio::test]
async fn a_flag_that_is_only_linked_to_another_task_is_not_deleted() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let shown = shop.view("menu").await?.shown;
    let other = new_task(&shop.desk, "# The next menu").await?;
    in_task(&shop.desk, "menu", &other).await?;
    let tapped = shop.taps(tap(), ("menu", &shown), "delete").await?;
    refused(&tapped, "another task has it now");
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::LinkedTask(0)));
    refused(&shop.tapped("menu", "delete").await?, "it may need it");
    assert_eq!(shop.tries().await?, 0);
    shop.unlinks(&other).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    Ok(())
}

/// The other task gave up its right to the flag when it was dropped. What it merged before can still ask for
/// the flag, and an earlier design of it says nothing about that.
#[tokio::test]
async fn a_flag_of_a_task_that_was_dropped_is_not_deleted() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    // Nobody can drop a task while somebody has its flag.
    shop.flags.get_mut("menu").unwrap().share = 0.0;
    shop.ticks().await?;
    let first = shop.another_task().await?;
    let design = format!("# The next menu, again\n\n{}", block("menu", DAYS));
    let store = &shop.desk.store;
    done(store.revise(tap(), &shop.task, &design, 1).await?);
    shop.approve(2, 1, MENU, DAYS).await?;
    let other = shop.task.clone();
    shop.turns_to(first);
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::OtherTask(0)));
    let linked = Next::Asks(Ask::LinkedTask(0));
    shop.desk.drop(&other).await?;
    assert_eq!(shop.says("menu").await?, linked, "while it is dropped");
    refused(&shop.tapped("menu", "delete").await?, "its code is there");
    shop.desk.take_up(&other).await?;
    assert_eq!(shop.says("menu").await?, linked, "after that");
    assert_eq!(shop.tries().await?, 0);
    shop.unlinks(&other).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    Ok(())
}

#[tokio::test]
async fn another_design_for_the_same_flag_begins_its_end_anew() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let first = shop.flags["menu"].rollout.clone();
    let design = format!(
        "# Another menu\n\n{}",
        block("menu", "2 days after everyone has it")
    );
    done(
        shop.desk
            .store
            .revise(tap(), &shop.task, &design, 1)
            .await?,
    );
    let newer = shop.says("menu").await?;
    assert!(matches!(newer, Next::Stands(Why::Waits(_))), "{newer:?}");
    shop.approve(2, 1, MENU, "2 days after everyone has it")
        .await?;
    assert_ne!(shop.flags["menu"].rollout, first);
    let over: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT rollout, over FROM flag_ends ORDER BY rowid")
            .fetch_all(&shop.desk.raw)
            .await?;
    let expected = [
        (first, Some("replaced".to_owned())),
        (shop.flags["menu"].rollout.clone(), None),
    ];
    assert_eq!(over, expected);
    Ok(())
}

/// The data of an Orchard that knew no end of a flag.
#[tokio::test]
async fn what_was_done_before_stays_done() -> Result<()> {
    let forget = "DROP TRIGGER flag_ends_update; DROP TRIGGER only_the_owner_deletes;
        DROP TABLE flag_deletes; DROP TABLE flag_ends; PRAGMA user_version = 72;";
    let ends = async |shop: &Shop| -> Result<BTreeSet<String>> {
        let all = "SELECT rollout FROM flag_ends WHERE over IS NULL";
        let all: Vec<String> = sqlx::query_scalar(all).fetch_all(&shop.desk.raw).await?;
        Ok(all.into_iter().collect())
    };
    // Its task was over once everyone had the flag, because nobody knew more.
    let mut old = Shop::everyone_has(MENU).await?;
    done(old.tapped("menu", "keep It was so").await?);
    assert!(old.is_done().await?);
    sqlx::raw_sql(forget).execute(&old.desk.raw).await?;
    old.desk.restart().await?;
    assert!(old.is_done().await?, "it does not wake up");
    assert!(ends(&old).await?.is_empty());

    // Somebody still works on this one, so it gets what its design says.
    let mut open = Shop::everyone_has(MENU).await?;
    sqlx::raw_sql(forget).execute(&open.desk.raw).await?;
    open.desk.restart().await?;
    let rollout = open.flags["menu"].rollout.clone();
    assert_eq!(ends(&open).await?, [rollout].into());
    let said = open.says("menu").await?;
    assert!(matches!(said, Next::Stands(Why::Waits(_))), "{said:?}");
    // The step from before says since when everyone has it.
    open.later(14 * DAY).await?;
    assert_eq!(open.says("menu").await?, Next::Asks(Ask::TakeOut));

    // The data of an earlier build that knew the end, and not all that is kept of it.
    let build =
        "ALTER TABLE flag_ends DROP COLUMN readings; ALTER TABLE flag_ends DROP COLUMN noes;
        ALTER TABLE rollouts DROP COLUMN as_agreed;";
    sqlx::raw_sql(build).execute(&open.desk.raw).await?;
    open.desk.restart().await?;
    open.reads = Some(3.0);
    assert_eq!(open.says("menu").await?, Next::Asks(Ask::TakeOut));

    // Another design came for one of two flags. Each has the end that its own newest design says, as it has
    // today.
    let mut two = Shop::everyone_has(&["menu", "prices"]).await?;
    let design = format!("# Other prices\n\n{}", block("prices", DAYS));
    let store = &two.desk.store;
    done(store.revise(tap(), &two.task, &design, 1).await?);
    two.approve(2, 1, &["prices"], DAYS).await?;
    let today = ends(&two).await?;
    let both = two.flags.values().map(|flag| flag.rollout.clone());
    assert_eq!(today, both.collect());
    sqlx::raw_sql(forget).execute(&two.desk.raw).await?;
    two.desk.restart().await?;
    assert_eq!(ends(&two).await?, today);

    // Nobody expects anything of a dropped one.
    let mut dropped = Shop::everyone_has(MENU).await?;
    dropped.desk.drop(&dropped.task).await?;
    sqlx::raw_sql(forget).execute(&dropped.desk.raw).await?;
    dropped.desk.restart().await?;
    assert!(ends(&dropped).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_deployed_commit_cannot_override_the_owners_no() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_ready("menu").await?;
    let view = shop.view("menu").await?;
    let old = view.shown;
    let result: String = sqlx::query_scalar("SELECT result FROM sendings WHERE merged_as=?")
        .bind(&commit)
        .fetch_one(&shop.desk.raw)
        .await?;
    shop.owner_says_merged(false).await?;
    shop.desk
        .store
        .report(repository(&shop.task, &result, true))
        .await?;
    shop.runs("production", &commit, Contains::Yes).await?;
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Leaves));
    refused(
        &shop.taps(tap(), ("menu", &old), "delete").await?,
        "old yes",
    );
    refused(
        &shop.tapped("menu", "delete").await?,
        "a deployment is not a merge",
    );
    shop.owner_says_merged(true).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    let begun = shop.begins("menu").await?;
    shop.owner_says_merged(false).await?;
    assert!(!shop.may_delete(&begun).await?);
    shop.ended(&begun.action, ActionState::Refused).await?;
    for merged in [false, true] {
        shop.desk
            .store
            .report(repository(&shop.task, &result, merged))
            .await?;
    }
    assert_eq!(shop.says("menu").await?, Next::Stands(Why::Leaves));
    shop.owner_says_merged(true).await?;
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    Ok(())
}

#[tokio::test]
async fn an_unknown_answer_is_not_a_fresh_report_that_the_flag_is_gone() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    shop.flags.get_mut("menu").unwrap().is_there = false;
    shop.look_at_flag("menu").await?;
    shop.flags.get_mut("menu").unwrap().answers = false;
    shop.ticks().await?;
    let flag = shop
        .desk
        .store
        .artifact("home", &shop.flags["menu"].id)
        .await?
        .unwrap()
        .artifact;
    assert!(!flag.gone);
    assert_eq!(flag.why.as_deref(), Some("Nobody answers."));
    assert_eq!(shop.over("menu").await?, None);
    assert!(!shop.is_done().await?);
    shop.flags.get_mut("menu").unwrap().answers = true;
    shop.ticks().await?;
    assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone));
    Ok(())
}

#[tokio::test]
async fn only_absence_seen_after_the_yes_counts_even_on_upgrade() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.flags.get_mut("menu").unwrap().is_there = false;
    done(shop.tapped("menu", "take out").await?);
    assert!(
        !shop.view("menu").await?.is_gone,
        "that look was before the yes"
    );
    shop.look_at_flag("menu").await?;
    assert!(shop.view("menu").await?.is_gone);
    sqlx::raw_sql(
        "ALTER TABLE flag_ends DROP COLUMN gone_look;
        ALTER TABLE flag_ends DROP COLUMN after_look;",
    )
    .execute(&shop.desk.raw)
    .await?;
    shop.desk.restart().await?;
    assert!(!shop.view("menu").await?.is_gone, "old data has no proof");
    shop.look_at_flag("menu").await?;
    assert!(shop.view("menu").await?.is_gone);
    Ok(())
}

#[tokio::test]
async fn seventeen_changes_can_leave_one_flag_at_one_place() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let mut commits = vec![shop.is_ready("menu").await?];
    let opened_here = (shop.task.clone(), shop.flags["menu"].rollout.clone());
    for _ in 1..17 {
        shop.another_task().await?;
        shop.merges().await?;
        shop.everyone_has_it_already().await?;
        let next = shop.is_taken_out("menu").await?;
        shop.runs("production", &next, Contains::Yes).await?;
        commits.push(next);
    }
    let store = &shop.desk.store;
    let place = &shop.places["production"].0;
    let flag = &shop.flags["menu"].id;
    let mut asked = store.changes_at_end("home", place, Some(flag)).await?;
    assert_eq!(store.changes_at_end("home", place, None).await?, asked);
    assert!(
        store
            .changes_at_end("home", place, Some("other"))
            .await?
            .is_empty()
    );
    asked.sort();
    commits.sort();
    assert_eq!(asked, commits);
    shop.turns_to(opened_here);
    assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    shop.runs("production", &commits[16], Contains::No).await?;
    refused(
        &shop.tapped("menu", "delete").await?,
        "one still needs the flag",
    );
    Ok(())
}

#[tokio::test]
async fn a_change_of_deployment_calls_for_one_new_look_at_the_flag() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_ready("menu").await?;
    let id = shop.flags["menu"].id.clone();
    let next = async |shop: &Shop| {
        shop.desk
            .store
            .to_look("home", shop.now)
            .await
            .unwrap()
            .into_iter()
            .find(|one| one.id == id)
            .unwrap()
    };
    assert!(!next(&shop).await.needs_look);
    shop.runs("production", &commit, Contains::No).await?;
    assert!(next(&shop).await.needs_look);
    shop.look_at_flag("menu").await?;
    shop.runs("production", &commit, Contains::No).await?;
    assert!(!next(&shop).await.needs_look);
    shop.runs("production", &commit, Contains::Yes).await?;
    assert!(next(&shop).await.needs_look);
    let until = shop.now + 30_000;
    shop.keep(&id, &flags(), Seen::Unknown("Later.", Some(until)))
        .await?;
    assert!(!next(&shop).await.needs_look);
    shop.runs("production", &commit, Contains::No).await?;
    let waiting = next(&shop).await;
    assert!(waiting.needs_look);
    assert_eq!(waiting.not_before, Some(until));
    assert_eq!(
        shop.desk.store.begin_look("home", &id, shop.now).await?,
        None
    );
    Ok(())
}

#[tokio::test]
async fn a_flag_look_must_begin_after_the_last_change() -> Result<()> {
    for (when, order) in [
        ("owner correction", &["live", "gone", "no", "yes"][..]),
        ("before deployment", &["gone", "live"]),
        ("during deployment", &["begin", "live", "finish"]),
        ("before restore", &["live", "gone", "archive", "restore"]),
        ("before resume", &["live", "gone", "drop", "resume"]),
        (
            "during resume",
            &["live", "drop", "begin", "resume", "finish"],
        ),
        ("shared place", &["gone", "drop", "live", "resume"]),
        ("rolled back", &["live", "gone", "back", "live"]),
    ] {
        let mut shop = Shop::everyone_has(MENU).await?;
        let commit = shop.is_taken_out("menu").await?;
        shop.runs("production", &commit, Contains::No).await?;
        let id = shop.flags["menu"].id.clone();
        let mut look = None;
        for event in order {
            let store = &shop.desk.store;
            match *event {
                "gone" => {
                    shop.flags.get_mut("menu").unwrap().is_there = false;
                    shop.look_at_flag("menu").await?;
                    shop.flags.get_mut("menu").unwrap().is_there = true;
                }
                "begin" => look = store.begin_look("home", &id, shop.now).await?,
                "finish" => {
                    store
                        .keep_look(
                            "home",
                            &id,
                            look.unwrap(),
                            &flags(),
                            Seen::Gone("Absent."),
                            shop.now,
                        )
                        .await?;
                }
                "no" => shop.owner_says_merged(false).await?,
                "yes" => shop.owner_says_merged(true).await?,
                "archive" => shop.archive().await?,
                "restore" => {
                    let pause = store.archived_projects("home").await?[0].pause;
                    done(
                        store
                            .bring_project_back(tap(), &shop.desk.project, pause)
                            .await?,
                    );
                }
                "drop" => {
                    shop.desk.drop(&shop.task).await?;
                }
                "resume" => {
                    shop.desk.take_up(&shop.task).await?;
                }
                "live" => shop.runs("production", &commit, Contains::Yes).await?,
                "back" => shop.runs("production", &commit, Contains::No).await?,
                _ => unreachable!(),
            }
        }
        let rollout = &shop.flags["menu"].rollout;
        shop.with_looked(None, async |looked| {
            shop.desk
                .store
                .watch_flag_end("home", rollout, looked, shop.now)
                .await
        })
        .await?;
        assert_eq!(shop.over("menu").await?, None, "{when}");
        assert!(!shop.is_done().await?, "{when}");
        assert_eq!(
            shop.view("menu").await?.next,
            Some(Next::Stands(Why::FlagUnknown)),
            "{when}"
        );
        assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete), "{when}");
        shop.flags.get_mut("menu").unwrap().is_there = false;
        shop.ticks().await?;
        assert_eq!(shop.over("menu").await?, Some(FlagOver::Gone), "{when}");
    }
    Ok(())
}

#[tokio::test]
async fn a_flag_look_before_the_answer_cannot_offer_another_delete() -> Result<()> {
    for answer in [ActionState::Did, ActionState::Unsure] {
        let mut shop = Shop::everyone_has(MENU).await?;
        shop.is_ready("menu").await?;
        let begun = shop.begins("menu").await?;
        shop.look_at_flag("menu").await?;
        shop.ended(&begun.action, answer).await?;
        assert!(
            !shop.view("menu").await?.may_keep,
            "still waiting for the first look"
        );
        shop.now += 10 * 60_000;
        let view = shop.view("menu").await?;
        assert_eq!(view.next, Some(Next::Stands(Why::FlagUnknown)));
        assert_eq!(view.share, None);
        let flag = shop
            .desk
            .store
            .artifact("home", &shop.flags["menu"].id)
            .await?
            .unwrap()
            .artifact;
        assert!(!flag.gone && flag.why.is_some());
        assert_eq!(shop.says("menu").await?, Next::Asks(Ask::Delete));
    }
    Ok(())
}

#[tokio::test]
async fn a_flag_that_is_missing_cannot_free_waiting_work() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let other = shop.desk.task("Next menu").await?;
    done(
        shop.desk
            .set(&other, None, &[until(&shop.task, Point::FlagEveryone)])
            .await?
            .unwrap(),
    );
    for (there, answers, goes) in [
        (true, true, true),
        (false, true, false),
        (false, false, false),
        (true, true, true),
    ] {
        let flag = shop.flags.get_mut("menu").unwrap();
        (flag.is_there, flag.answers) = (there, answers);
        shop.look_at_flag("menu").await?;
        let store = &shop.desk.store;
        let rollout = &shop.flags["menu"].rollout;
        let reached = |reads| reads == orchard_core::point::Reading::Reached;
        if !goes {
            assert!(!reached(shop.desk.plan(&other).await?.waits[0].reads));
        }
        store.report_flags("home", rollout).await?;
        shop.ticks().await?;
        assert_eq!(reached(shop.desk.plan(&other).await?.waits[0].reads), goes);
        assert_eq!(
            store.rollout("home", rollout).await?.unwrap().seen,
            goes.then_some(EVERYONE)
        );
        assert_eq!(shop.view("menu").await?.share, goes.then_some(EVERYONE));
    }
    Ok(())
}

/// New ways to treat a stored reading as current must go through observation().
#[test]
fn every_reader_of_a_flag_uses_the_same_evidence() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut readers = BTreeMap::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap();
        let mut function = "";
        for line in text.lines() {
            if let Some((_, rest)) = line.split_once("fn ") {
                function = rest.split('(').next().unwrap();
            }
            for field in [
                "gone",
                "was_gone",
                "after_restart",
                "flag_read",
                "absence",
                "last_change",
            ] {
                if line.contains(&format!("(\"{field}\")")) && line.contains("try_get") {
                    *readers
                        .entry(format!("{name}::{function} {field}"))
                        .or_insert(0) += 1;
                }
            }
        }
    }
    let expected = [
        "artifact_access::permissions gone",
        "artifact_links::why_over gone",
        "artifacts::keep_look gone",
        "flag_ends::places gone",
        "flag_ends::deployment gone",
        "flag_ends::last_answer was_gone",
        "flag_ends::observation after_restart",
        "flag_ends::last_answer flag_read",
        "flag_ends::observation absence",
        "flag_ends::observation last_change",
        "rollouts::live gone",
    ];
    assert_eq!(readers, expected.map(|name| (name.to_owned(), 1)).into());
}

#[tokio::test]
async fn a_refused_retry_does_not_break_the_chain_of_attempts() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let first = shop.begins("menu").await?;
    shop.ended(&first.action, ActionState::Unsure).await?;
    shop.later(10 * 60_000).await?;
    let second = shop.begins("menu").await?;
    shop.ended(&second.action, ActionState::Refused).await?;
    let last = shop.begins("menu").await?;
    shop.deletes("menu", &last).await?;
    shop.ended(&last.action, ActionState::Did).await?;
    shop.ticks().await?;
    let chain: Vec<Option<String>> =
        sqlx::query_scalar("SELECT again_of FROM artifact_actions WHERE id IN (?,?)")
            .bind(&second.action)
            .bind(&last.action)
            .fetch_all(&shop.desk.raw)
            .await?;
    assert_eq!(chain, vec![Some(first.action); 2]);
    assert!(shop.is_done().await?);
    Ok(())
}

#[tokio::test]
async fn one_flag_reading_for_the_poller_card_wait_report_and_handout() -> Result<()> {
    use orchard_core::point::Reading::Reached;
    for event in [
        "resume",
        "last step",
        "finished",
        "rollback",
        "restart",
        "live on restart",
    ] {
        for reading in ["none", "late", "unknown", "some", "all", "gone"] {
            let case = format!("{event}, {reading}");
            let mut shop = Shop::designed(MENU, DAYS).await?;
            let Some(FlagMove::Now { id: action, .. }) = shop.steps("menu").await? else {
                panic!("the last step should begin");
            };
            let flag = shop.flags.get_mut("menu").unwrap();
            flag.share = EVERYONE;
            flag.version += 1;
            let (id, rollout) = (flag.id.clone(), flag.rollout.clone());
            shop.ended(&action, ActionState::Did).await?;
            shop.steps("menu").await?;
            if event != "last step" {
                shop.now += HOUR;
                shop.opens("menu").await?;
            }
            let live = event == "live on restart";
            let commit = if live || event == "rollback" {
                shop.is_ready("menu").await?
            } else {
                String::new()
            };
            let other = shop.desk.ready("Next menu").await?;
            done(
                shop.desk
                    .set(&other, None, &[until(&shop.task, Point::FlagEveryone)])
                    .await?
                    .unwrap(),
            );
            done(shop.desk.by_itself(&other, &[0]).await?);
            shop.desk.store.report_flags("home", &rollout).await?;
            assert_eq!(
                shop.desk.plan(&other).await?.waits[0].reads,
                Reached,
                "before {case}"
            );
            let candidate = shop.desk.store.to_start("home").await?.remove(0);
            if live {
                shop.flags.get_mut("menu").unwrap().is_there = false;
                shop.look_at_flag("menu").await?;
                shop.flags.get_mut("menu").unwrap().is_there = true;
            }
            let late = shop
                .desk
                .store
                .begin_look("home", &id, shop.now)
                .await?
                .unwrap();
            match event {
                "resume" => {
                    shop.desk.drop(&shop.task).await?;
                    shop.desk.take_up(&shop.task).await?;
                }
                "rollback" => shop.runs("production", &commit, Contains::No).await?,
                "last step" | "finished" if !matches!(reading, "none" | "late") => (),
                _ => {
                    shop.desk.restart().await?;
                    shop.desk.merged(&shop.task, true).await?;
                    shop.look_at_place("production").await?;
                }
            }
            let flag = shop.flags.get_mut("menu").unwrap();
            match reading {
                "none" => (),
                "late" => {
                    shop.desk
                        .store
                        .keep_look(
                            "home",
                            &id,
                            late,
                            &flags(),
                            Seen::Gone("Gone before."),
                            shop.now,
                        )
                        .await?;
                }
                _ => {
                    flag.answers = reading != "unknown";
                    flag.is_there = reading != "gone";
                    if reading == "some" {
                        flag.share = 10.0;
                    }
                    shop.look_at_flag("menu").await?;
                }
            }
            let store = &shop.desk.store;
            let due = store
                .to_look("home", shop.now)
                .await?
                .into_iter()
                .find(|one| one.id == id)
                .unwrap();
            assert_eq!(
                due.needs_look,
                matches!(reading, "none" | "late"),
                "poller {case}"
            );
            let share = match reading {
                "some" => Some(10.0),
                "all" => Some(EVERYONE),
                _ => None,
            };
            let card = store.rollout("home", &rollout).await?.unwrap();
            assert_eq!(card.seen, share, "card {case}");
            let end = shop.view("menu").await?;
            if event != "last step" {
                assert_eq!(
                    end.awaiting_look,
                    matches!(reading, "none" | "late"),
                    "waiting {case}"
                );
                assert_eq!(
                    end.runs_everywhere,
                    live && reading != "unknown",
                    "deployed {case}"
                );
                assert_eq!(end.share, share, "end {case}");
                assert_eq!(end.is_gone, reading == "gone", "end {case}");
            }
            let goes = reading == "all" || live && matches!(reading, "some" | "gone");
            let reads = async || Ok::<_, sqlx::Error>(shop.desk.plan(&other).await?.waits[0].reads);
            assert_eq!(reads().await? == Reached, goes, "wait {case}");
            if !goes {
                let order = orchard_store::Order {
                    account: &candidate.account,
                    plan: shop.desk.plan(&other).await?.version,
                    ..order()
                };
                assert!(
                    store
                        .start_approved("home", &candidate.phase, "base", order, Some("drew"))
                        .await?
                        .is_err(),
                    "old permission {case}"
                );
            }
            assert_eq!(
                shop.desk.start_approved().await?.len(),
                usize::from(goes),
                "handout {case}"
            );
            store.report_flags("home", &rollout).await?;
            assert_eq!(reads().await? == Reached, goes, "report {case}");
            shop.with_looked(None, async |looked| {
                store
                    .watch_flag_end("home", &rollout, looked, shop.now)
                    .await
            })
            .await?;
            assert_eq!(
                shop.is_done().await?,
                live && reading == "gone",
                "done {case}"
            );
            if goes {
                shop.flags.get_mut("menu").unwrap().answers = false;
                shop.look_at_flag("menu").await?;
                assert_eq!(
                    shop.desk.phases(&other).await?[0].1,
                    orchard_core::phase::Status::Working,
                    "already handed out {case}"
                );
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_linked_flag_without_a_schedule_can_be_unreadable_after_being_gone() -> Result<()> {
    let shop = Shop::everyone_has(MENU).await?;
    let id = in_task(&shop.desk, "other", &shop.task).await?;
    shop.keep(&id, &flags(), Seen::Gone("Gone.")).await?;
    shop.keep(&id, &flags(), Seen::Unknown("Nobody answers.", None))
        .await?;
    let store = &shop.desk.store;
    let page = store.artifact("home", &id).await?.unwrap().artifact;
    assert!(!page.gone);
    assert_eq!(page.why.as_deref(), Some("Nobody answers."));
    Ok(())
}

#[tokio::test]
async fn an_owner_confirmation_is_named_even_after_the_program_stopped() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let begun = shop.begins("menu").await?;
    shop.ended(&begun.action, ActionState::Unsure).await?;
    assert!(
        shop.view("menu")
            .await?
            .tried
            .unwrap()
            .confirmed_by
            .is_none()
    );
    done(
        shop.desk
            .store
            .settle_action(tap(), &begun.action, true, shop.now)
            .await?,
    );
    assert_eq!(
        shop.view("menu")
            .await?
            .tried
            .unwrap()
            .confirmed_by
            .as_deref(),
        Some(tap().owner)
    );
    Ok(())
}

#[tokio::test]
async fn a_rollback_during_the_check_is_visible_before_the_next_flag_look() -> Result<()> {
    for answer in [ActionState::Did, ActionState::Unsure] {
        let mut shop = Shop::everyone_has(MENU).await?;
        let commit = shop.is_ready("menu").await?;
        let begun = shop.begins("menu").await?;
        shop.ended(&begun.action, answer).await?;
        shop.runs("production", &commit, Contains::No).await?;
        let end = shop.view("menu").await?;
        assert!(end.awaiting_look);
        assert!(!end.runs_everywhere);
        assert_eq!(end.places[0].runs, Runs::No { before: true });
        assert_eq!(end.next, Some(Next::Stands(Why::Shows)));
        assert!(!shop.is_done().await?);
    }
    Ok(())
}

#[tokio::test]
async fn a_finished_task_is_looked_at_after_restart_while_another_waits() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.is_ready("menu").await?;
    let other = shop.desk.ready("Next menu").await?;
    done(
        shop.desk
            .set(&other, None, &[until(&shop.task, Point::FlagEveryone)])
            .await?
            .unwrap(),
    );
    done(shop.desk.by_itself(&other, &[0]).await?);
    shop.flags.get_mut("menu").unwrap().is_there = false;
    shop.ticks().await?;
    assert!(shop.is_done().await?);
    shop.desk.restart().await?;
    shop.desk.merged(&shop.task, true).await?;
    assert!(shop.desk.start_approved().await?.is_empty());
    let due = shop.desk.store.to_look("home", shop.now).await?;
    for id in [&shop.flags["menu"].id, &shop.places["production"].0] {
        assert!(
            due.iter().any(|one| &one.id == id && one.needs_look),
            "a new answer can still come from {id}"
        );
    }
    shop.look_at_flag("menu").await?;
    assert!(shop.desk.start_approved().await?.is_empty());
    shop.look_at_place("production").await?;
    assert_eq!(shop.desk.start_approved().await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn absence_and_deployment_must_belong_to_one_unbroken_stretch() -> Result<()> {
    for gap in [
        "resume",
        "restart",
        "unknown",
        "failed",
        "flag unreadable",
        "rollback",
    ] {
        let mut shop = Shop::everyone_has(MENU).await?;
        let commit = shop.is_ready("menu").await?;
        let wait = shop.desk.ready("Next menu").await?;
        done(
            shop.desk
                .set(&wait, None, &[until(&shop.task, Point::FlagEveryone)])
                .await?
                .unwrap(),
        );
        done(shop.desk.by_itself(&wait, &[0]).await?);
        match gap {
            "resume" => {
                shop.desk.drop(&shop.task).await?;
                shop.desk.take_up(&shop.task).await?;
            }
            "restart" => {
                shop.desk.restart().await?;
                shop.desk.merged(&shop.task, true).await?;
            }
            "unknown" => {
                shop.runs("production", &commit, Contains::CannotTell)
                    .await?
            }
            "failed" => {
                shop.keep(
                    &shop.places["production"].0,
                    &OfKind::default(),
                    Seen::Unknown("Offline", None),
                )
                .await?;
            }
            "flag unreadable" => {
                shop.keep(
                    &shop.flags["menu"].id,
                    &flags(),
                    Seen::Unknown("Offline", None),
                )
                .await?;
            }
            _ => shop.runs("production", &commit, Contains::No).await?,
        }
        shop.flags.get_mut("menu").unwrap().is_there = false;
        shop.look_at_flag("menu").await?;
        assert!(!shop.view("menu").await?.runs_everywhere, "{gap}");
        assert!(shop.desk.start_approved().await?.is_empty(), "{gap}");
        shop.runs("production", &commit, Contains::Yes).await?;
        let watch = async || {
            shop.with_looked(None, async |looked| {
                shop.desk
                    .store
                    .watch_flag_end("home", &shop.flags["menu"].rollout, looked, shop.now)
                    .await
            })
            .await
        };
        watch().await?;
        assert!(!shop.is_done().await?, "{gap}");
        assert!(
            shop.desk.start_approved().await?.is_empty(),
            "late yes, {gap}"
        );
        shop.look_at_flag("menu").await?;
        watch().await?;
        assert!(shop.is_done().await?, "after both, {gap}");
        assert_eq!(
            shop.desk.start_approved().await?.len(),
            1,
            "after both, {gap}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_finished_schedule_keeps_its_variant_after_upgrade() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    done(shop.tapped("menu", "keep Keep it").await?);
    let wait = shop.desk.ready("Next menu").await?;
    done(
        shop.desk
            .set(&wait, None, &[until(&shop.task, Point::FlagEveryone)])
            .await?
            .unwrap(),
    );
    sqlx::raw_sql(
        "DROP TRIGGER flag_ends_update; DROP TRIGGER only_the_owner_deletes;
        DROP TABLE flag_deletes; DROP TABLE flag_ends; DROP TABLE flag_sources;
        ALTER TABLE rollouts DROP COLUMN as_agreed; ALTER TABLE rollouts DROP COLUMN seen_look;
        ALTER TABLE rollouts DROP COLUMN expects; PRAGMA user_version=72;",
    )
    .execute(&shop.desk.raw)
    .await?;
    shop.desk.restart().await?;
    shop.desk.merged(&shop.task, true).await?;
    for variant in ["new", "other", "new"] {
        shop.flags.get_mut("menu").unwrap().variant = variant;
        shop.look_at_flag("menu").await?;
        assert!(
            shop.is_done().await?,
            "a fresh reading cannot reopen a finished task"
        );
        let matched: bool = sqlx::query_scalar(
            "SELECT expects IS NOT NULL AND seen_look IS NOT NULL FROM rollouts WHERE id=?",
        )
        .bind(&shop.flags["menu"].rollout)
        .fetch_one(&shop.desk.raw)
        .await?;
        assert!(matched, "the first reading bound the approved variant");
        assert_eq!(
            shop.desk.plan(&wait).await?.waits[0].reads == orchard_core::point::Reading::Reached,
            variant == "new"
        );
        assert!(shop.desk.store.open_flag_ends("home").await?.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn a_rollback_immediately_after_a_live_reading_is_still_a_rollback() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_taken_out("menu").await?;
    shop.runs("production", &commit, Contains::Yes).await?;
    assert!(shop.view("menu").await?.runs_everywhere);
    shop.runs("production", &commit, Contains::No).await?;
    assert_eq!(
        shop.view("menu").await?.places[0].runs,
        Runs::No { before: true }
    );
    Ok(())
}

#[tokio::test]
async fn a_linked_deployment_counts_even_before_its_first_answer() -> Result<()> {
    use orchard_core::point::Reading::{Reached, Unknown};
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_ready("menu").await?;
    let wait = shop.desk.ready("Next menu").await?;
    done(
        shop.desk
            .set(&wait, None, &[until(&shop.task, Point::FlagEveryone)])
            .await?
            .unwrap(),
    );
    done(shop.desk.by_itself(&wait, &[0]).await?);
    shop.desk
        .store
        .deployment_kinds("home", &["deploy".into()])
        .await?;
    let stage = in_kind(&shop.desk, "staging", &shop.task, "deploy").await?;
    shop.places
        .insert("staging", (stage.clone(), BTreeMap::new()));
    shop.flags.get_mut("menu").unwrap().share = 0.0;
    for failed in [false, true] {
        if failed {
            shop.keep(&stage, &OfKind::default(), Seen::Unknown("Offline", None))
                .await?;
        }
        shop.look_at_place("production").await?;
        shop.look_at_flag("menu").await?;
        assert_eq!(
            shop.view("menu").await?.next,
            Some(Next::Stands(Why::CannotTellLive(1)))
        );
        assert_eq!(shop.desk.plan(&wait).await?.waits[0].reads, Unknown);
        assert!(shop.desk.start_approved().await?.is_empty());
    }
    shop.runs("staging", &commit, Contains::Yes).await?;
    shop.look_at_flag("menu").await?;
    assert_eq!(shop.desk.plan(&wait).await?.waits[0].reads, Reached);
    assert_eq!(shop.desk.start_approved().await?.len(), 1);
    Ok(())
}

/// A linked place that never answered cannot be silently dropped to make a yes.
#[tokio::test]
async fn a_changed_list_of_places_starts_the_evidence_again() -> Result<()> {
    for late in [false, true] {
        let mut shop = Shop::everyone_has(MENU).await?;
        let commit = shop.is_ready("menu").await?;
        shop.desk
            .store
            .deployment_kinds("home", &["deploy".into()])
            .await?;
        let stage = in_kind(&shop.desk, "staging", &shop.task, "deploy").await?;
        shop.places
            .insert("staging", (stage.clone(), BTreeMap::new()));
        assert!(!shop.view("menu").await?.runs_everywhere);
        shop.look_at_place("production").await?;
        shop.look_at_flag("menu").await?;
        let prod = &shop.places["production"].0;
        let pending = shop
            .desk
            .store
            .begin_look("home", prod, shop.now)
            .await?
            .unwrap();
        shop.takes_from(&shop.task, &stage).await?;
        shop.now -= DAY;
        if late {
            let answer = Contained {
                is: Contains::Yes,
                asked: true,
                ..Contained::cannot_tell(&commit, "Running.")
            };
            let reply = look("production", "7".into(), vec![], Some(vec![answer]));
            let kept = shop
                .desk
                .store
                .keep_look(
                    "home",
                    prod,
                    pending,
                    &OfKind::default(),
                    Seen::Reading(&reply),
                    shop.now,
                )
                .await?;
            assert!(matches!(kept, Kept::Kept { .. }));
        }
        let view = shop.view("menu").await?;
        assert!(
            !view.runs_everywhere && view.next != Some(Next::Asks(Ask::Delete)),
            "unlink, late={late}"
        );
        shop.look_at_place("production").await?;
        shop.look_at_flag("menu").await?;
        assert_eq!(shop.view("menu").await?.next, Some(Next::Asks(Ask::Delete)));
        shop.now += 40 * DAY;
        let same = in_kind(&shop.desk, "staging", &shop.task, "deploy").await?;
        assert_eq!(stage, same);
        shop.runs("staging", &commit, Contains::Yes).await?;
        assert!(
            !shop.view("menu").await?.runs_everywhere,
            "relink needs a new production look"
        );
        shop.look_at_place("production").await?;
        shop.look_at_flag("menu").await?;
        assert_eq!(shop.view("menu").await?.next, Some(Next::Asks(Ask::Delete)));
    }
    Ok(())
}

/// No store state or production rule in the oracle. Read the history backwards
/// until the last break. A yes has to precede an absence in that suffix.
#[tokio::test]
async fn every_order_of_the_two_answers_and_the_gaps() -> Result<()> {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Event {
        Live,
        Gone,
        Unclear,
        Restart,
        Resumed,
        Relinked,
        Rollback,
    }
    use Event::*;
    let alphabet = [Live, Gone, Unclear, Restart, Resumed, Relinked, Rollback];
    let mut shop = Shop::everyone_has(MENU).await?;
    shop.desk
        .store
        .deployment_kinds("home", &["deploy".into()])
        .await?;
    let stage = in_kind(&shop.desk, "staging", &shop.task, "deploy").await?;
    shop.places
        .insert("staging", (stage.clone(), BTreeMap::new()));
    let commit = shop.is_taken_out("menu").await?;
    let wait = shop.desk.ready("Next menu").await?;
    done(
        shop.desk
            .set(&wait, None, &[until(&shop.task, Point::FlagEveryone)])
            .await?
            .unwrap(),
    );
    shop.flags.get_mut("menu").unwrap().is_there = false;
    let mut checked = 0;
    for len in 0..=4 {
        for mut n in 0..alphabet.len().pow(len) {
            let mut history = Vec::new();
            // As at startup, no answer from a previous history is usable.
            shop.desk.store.forget_reads().await?;
            shop.desk.merged(&shop.task, true).await?;
            for step in 0..len {
                let event = alphabet[n % alphabet.len()];
                n /= alphabet.len();
                history.push(event);
                shop.now = BEGIN + if step % 2 == 0 { 40 * DAY } else { DAY };
                match event {
                    Live => {
                        shop.runs("production", &commit, Contains::Yes).await?;
                        shop.runs("staging", &commit, Contains::Yes).await?;
                    }
                    Gone => {
                        shop.look_at_flag("menu").await?;
                    }
                    Unclear => shop.runs("staging", &commit, Contains::CannotTell).await?,
                    Restart => {
                        shop.desk.store.forget_reads().await?;
                        shop.desk.merged(&shop.task, true).await?;
                    }
                    Resumed => {
                        shop.desk.drop(&shop.task).await?;
                        shop.desk.take_up(&shop.task).await?;
                    }
                    Relinked => {
                        shop.takes_from(&shop.task, &stage).await?;
                        in_kind(&shop.desk, "staging", &shop.task, "deploy").await?;
                    }
                    Rollback => shop.runs("production", &commit, Contains::No).await?,
                }
            }
            let mut suffix = history
                .iter()
                .rev()
                .take_while(|e| matches!(e, Live | Gone));
            let may = suffix.any(|e| *e == Gone) && suffix.any(|e| *e == Live);
            let view = shop.view("menu").await?;
            let released = shop.desk.plan(&wait).await?.waits[0].reads
                == orchard_core::point::Reading::Reached;
            assert_eq!(view.next == Some(Next::Over), may, "end {history:?}");
            assert_eq!(released, may, "release {history:?}");
            checked += 1;
        }
    }
    assert_eq!(checked, 2801);
    Ok(())
}

#[tokio::test]
async fn a_silent_place_only_calls_for_a_new_absence_when_it_answers() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_ready("menu").await?;
    let id = shop.flags["menu"].id.clone();
    let due = async |shop: &Shop| {
        shop.desk
            .store
            .to_look("home", shop.now)
            .await
            .unwrap()
            .into_iter()
            .find(|one| one.id == id)
            .unwrap()
    };
    shop.flags.get_mut("menu").unwrap().is_there = false;
    shop.look_at_flag("menu").await?;
    assert_eq!(shop.view("menu").await?.next, Some(Next::Over));
    for _ in 0..2 {
        shop.keep(
            &shop.places["production"].0,
            &OfKind::default(),
            Seen::Unknown("Offline", None),
        )
        .await?;
        assert!(!due(&shop).await.needs_look);
        assert_ne!(shop.view("menu").await?.next, Some(Next::Over));
    }
    shop.runs("production", &commit, Contains::Yes).await?;
    assert!(due(&shop).await.needs_look);
    assert_ne!(shop.view("menu").await?.next, Some(Next::Over));
    shop.look_at_flag("menu").await?;
    assert_eq!(shop.view("menu").await?.next, Some(Next::Over));
    assert!(!due(&shop).await.needs_look);
    shop.now += DAY;
    shop.keep(&id, &flags(), Seen::Unknown("Offline", None))
        .await?;
    assert_eq!(due(&shop).await.failed_since, Some(shop.now));
    Ok(())
}

#[tokio::test]
async fn changing_deployments_never_hurry_another_source() -> Result<()> {
    use Contains::{CannotTell, No, Yes};
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_taken_out("menu").await?;
    shop.desk
        .store
        .deployment_kinds("home", &["deploy".into()])
        .await?;
    let stage = in_kind(&shop.desk, "staging", &shop.task, "deploy").await?;
    shop.places.insert("staging", (stage, BTreeMap::new()));
    shop.flags.get_mut("menu").unwrap().is_there = false;
    for answers in [
        [Yes, Yes],
        [CannotTell, CannotTell],
        [No, No],
        [No, CannotTell],
        [Yes, No],
        [Yes, CannotTell],
    ] {
        for round in 0..4 {
            shop.now += 60_000;
            let is = answers[round % 2];
            for place in ["production", "staging"] {
                shop.runs(place, &commit, is).await?;
            }
            shop.look_at_flag("menu").await?;
            // Simulate one more poll of production. Neither the other
            // deployment nor the flag can be called back ahead of time.
            let next = answers[(round + 1) % 2];
            shop.runs("production", &commit, next).await?;
            let due = shop.desk.store.to_look("home", shop.now).await?;
            for id in [
                &shop.places["production"].0,
                &shop.places["staging"].0,
                &shop.flags["menu"].id,
            ] {
                let one = due.iter().find(|one| one.id == *id).unwrap();
                assert!(
                    !one.due(60_000, shop.now + 59_999, None),
                    "{answers:?}: {one:?}"
                );
                assert!(one.due(60_000, shop.now + 60_000, None));
            }
            if next != Yes {
                let view = shop.view("menu").await?;
                assert!(!view.runs_everywhere);
                assert_ne!(view.next, Some(Next::Over));
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn keeping_a_flag_rests_on_the_flag_and_its_uses_not_the_deployment_answers() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let commit = shop.is_ready("menu").await?;
    let before = shop.view("menu").await?;
    let keep = &before.keep_shown;
    refused(
        &shop
            .taps(tap(), ("menu", &before.shown), "keep It stays")
            .await?,
        "keep needs its own question",
    );
    let flag = &shop.flags["menu"].id;
    for id in [flag, &shop.places["production"].0] {
        shop.desk
            .store
            .begin_look("home", id, shop.now)
            .await?
            .unwrap();
        assert_eq!(&shop.view("menu").await?.keep_shown, keep);
    }
    shop.ticks().await?;
    refused(
        &shop.taps(tap(), ("menu", keep), "delete").await?,
        "a reason cannot delete",
    );
    for is in [
        Contains::No,
        Contains::CannotTell,
        Contains::Yes,
        Contains::No,
    ] {
        shop.runs("production", &commit, is).await?;
        let view = shop.view("menu").await?;
        assert_eq!(&view.keep_shown, keep, "{is:?}");
        shop.look_at_flag("menu").await?;
        assert_eq!(&shop.view("menu").await?.keep_shown, keep);
    }
    refused(
        &shop.taps(tap(), ("menu", &before.shown), "delete").await?,
        "a new answer stops a delete",
    );
    done(
        shop.taps(tap(), ("menu", keep), "keep Support needs it")
            .await?,
    );
    assert_eq!(
        shop.view("menu").await?.why.as_deref(),
        Some("Support needs it")
    );
    Ok(())
}

#[tokio::test]
async fn keeping_a_changed_flag_needs_another_tap() -> Result<()> {
    let mut shop = Shop::everyone_has(MENU).await?;
    let why = "keep Support needs it";
    for change in ["flag", "files", "place"] {
        let before = shop.view("menu").await?.keep_shown;
        match change {
            "flag" => shop.flags.get_mut("menu").unwrap().share = 50.0,
            "files" => shop.names.push("src/again.rs".into()),
            _ => {
                let id = in_task(&shop.desk, "staging", &shop.task).await?;
                shop.places.insert("staging", (id, BTreeMap::new()));
            }
        }
        refused(&shop.taps(tap(), ("menu", &before), why).await?, change);
        assert_ne!(shop.view("menu").await?.keep_shown, before);
    }
    let now = shop.view("menu").await?.keep_shown;
    done(shop.taps(tap(), ("menu", &now), why).await?);
    Ok(())
}
