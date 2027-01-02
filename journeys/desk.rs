//! One SQLite file with a project, and the taps, workers and sources that a journey needs. Each task
//! has the same three phases. Everything around the store is a stand-in.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use orchard_core::{
    AccountKind, Budget, RoutePolicy,
    phase::Status,
    point::{NotTheirs, Point, Source},
    question::Kind,
    wait::Step,
};
use orchard_store::{
    Aim, Approve, Asked, Asking, Began, ByItself, ChangesShown, Completing, Decide, DraftRight,
    Dropping, Finished, First, Handed, Impossible, LetAct, NewPhase, NewProject, NewTask, NewWait,
    Order, PauseShown, Plan, PlanView, ProjectView, Reach, Report, RestView, RestsAt, Saving, Says,
    SeenArchiving, Shown, StartsByItself, StartsShown, Store, Taken, TakingUp, Tap, Tapped,
    TaskView, Told, Undoes, Verdict, Wording, Worker,
};
use sqlx::{ConnectOptions, Connection, Result, sqlite::SqliteConnectOptions};

pub const PHASES: [&str; 3] = ["Implement", "Verify", "Review"];
pub const FLAGS: Source<'static> = Source::Connector("flags");

static TAPS: AtomicU64 = AtomicU64::new(0);

pub async fn only_line(store: &Store, task: &str) -> Result<orchard_store::LineView> {
    let mut lines = store.task("home", task).await?.unwrap().lines;
    assert_eq!(lines.len(), 1, "a task with a single change");
    Ok(lines.remove(0))
}

pub fn tap() -> Tap<'static> {
    named(TAPS.fetch_add(1, Ordering::Relaxed).to_string().leak())
}

/// The version of the design that this step would read, if it reviews one.
pub fn reads(view: &TaskView, phase: &str) -> Option<i64> {
    let now = view.summary.designing.as_ref()?;
    let reviews = now.reviewers.iter().any(|one| one == phase);
    now.versions
        .last()
        .filter(|_| reviews)
        .map(|one| one.revision)
}

pub fn named(request: &str) -> Tap<'_> {
    Tap::new("home", "drew", request)
}

#[track_caller]
pub fn done<T: std::fmt::Debug>(tapped: Tapped<T>) -> T {
    match tapped {
        Tapped::Done(done) => done,
        other => panic!("{other:?}"),
    }
}

pub fn order() -> Order<'static> {
    Order {
        account: "codex",
        publication: 1,
        plan: 0,
        pause: PauseShown::default(),
        policy: RoutePolicy {
            route: AccountKind::Codex.route(),
            source_allowed: true,
            provider_allowed: true,
            data_allowed: true,
            grant_active: true,
            budget: Budget::NoLimit,
            balanced: true,
        },
        reach: Reach::HostOnly,
        asks: &orchard_store::Asks::NOTHING,
    }
}

pub fn on(other: &str) -> NewWait<'_> {
    until(other, Point::Merged)
}

pub fn until(other: &str, until: Point) -> NewWait<'_> {
    NewWait {
        step: Step::Phase(1),
        on: other,
        until,
        why: "It builds on that",
    }
}

pub fn plan<'a>(version: i64, waits: &'a [NewWait<'a>]) -> Plan<'a> {
    Plan {
        version,
        flag: None,
        waits,
    }
}

pub struct Desk {
    pub store: Store,
    pub raw: sqlx::SqlitePool,
    pub project: String,
    pub file: PathBuf,
    _dir: tempfile::TempDir,
}

impl Desk {
    pub async fn open() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("orchard.db");
        let store = Store::open(&file).await?;
        let codex = AccountKind::Codex;
        store.save_account("home", "codex", "Codex", codex).await?;
        let budget = store.set_budget(tap(), "codex", Budget::NoLimit, Budget::NotSet);
        done(budget.await?);
        let project = new_project(&store).await?;
        Ok(Self {
            raw: sqlx::SqlitePool::connect(&format!("sqlite://{}", file.display())).await?,
            store,
            project,
            file,
            _dir: dir,
        })
    }

    /// Copy a prepared database after its last write has been checkpointed.
    pub async fn copy(&self) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("orchard.db");
        std::fs::copy(&self.file, &file)?;
        Ok(Self {
            store: Store::open(&file).await?,
            raw: sqlx::SqlitePool::connect(&format!("sqlite://{}", file.display())).await?,
            project: self.project.clone(),
            file,
            _dir: dir,
        })
    }

    /// The Host ends and another one starts.
    pub async fn restart(&mut self) -> Result<()> {
        let next = Store::open(&self.file).await?;
        next.forget_reads().await?;
        std::mem::replace(&mut self.store, next).close().await;
        Ok(())
    }

    /// The branches of the project as a page has them now. Empty for an archived one.
    pub async fn starts_from(&self) -> Result<String> {
        let projects = self.store.projects("home").await?;
        let project = projects.iter().find(|one| one.id == self.project);
        Ok(project.map_or_else(String::new, ProjectView::starts_from))
    }

    pub async fn task(&self, title: &str) -> Result<String> {
        Ok(done(self.new_task(title, None).await?))
    }

    pub async fn new_task(&self, title: &str, began: Option<Began<'_>>) -> Result<Tapped<String>> {
        self.new_task_in(tap(), &self.project, title, began).await
    }

    pub async fn new_task_in(
        &self,
        by: Tap<'_>,
        project: &str,
        title: &str,
        began: Option<Began<'_>>,
    ) -> Result<Tapped<String>> {
        let phase = |name| NewPhase {
            name,
            purpose: "",
            proof: "",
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
            title,
            outcome: "",
            design: "",
            workflow: "feature",
            snapshot: "{}",
            phases: &PHASES.map(phase),
            initiative: None,
            optional: &[],
            advice: &[],
        };
        self.store.create_task(by, task, began).await
    }

    pub async fn approve(&self, task: &str) -> Result<()> {
        self.approve_with(task, None).await
    }

    /// The same with the right to open a draft of its work.
    pub async fn approve_with(&self, task: &str, drafts: Option<DraftRight<'_>>) -> Result<()> {
        self.approve_again(task, (1, 0), &[], drafts).await
    }

    /// This version of the design, on top of the approval that is there and of results that nobody
    /// decided.
    pub async fn approve_again(
        &self,
        task: &str,
        (revision, publication): (i64, i64),
        outdates: &[String],
        drafts: Option<DraftRight<'_>>,
    ) -> Result<()> {
        let shown = Approve {
            revision,
            newest: revision,
            publication,
            plan: self.plan(task).await?.version,
            accepted: 0,
            closes: &[],
            stops: &[],
            outdates,
            left_out: None,
            review: None,
            starts: None,
            drafts,
            optional: &[],
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        done(self.store.approve(tap(), task, shown).await?);
        Ok(())
    }

    /// The owner approves that these phases of an approved task start by themselves.
    pub async fn by_itself(&self, task: &str, phases: &[usize]) -> Result<Tapped<i64>> {
        let before = self.plan(task).await?.starts_shown;
        self.by_itself_after(task, phases, before).await
    }

    /// The same from a page that showed `before`.
    pub async fn by_itself_after(
        &self,
        task: &str,
        phases: &[usize],
        before: StartsShown,
    ) -> Result<Tapped<i64>> {
        let who = Some("drew");
        self.approve_start(task, phases, before, who).await
    }

    /// The same as [`Self::by_itself`] while the tool says that `who` is signed in.
    pub async fn by_itself_as(
        &self,
        task: &str,
        phases: &[usize],
        who: Option<&str>,
    ) -> Result<Tapped<i64>> {
        let before = self.plan(task).await?.starts_shown;
        self.approve_start(task, phases, before, who).await
    }

    async fn approve_start(
        &self,
        task: &str,
        phases: &[usize],
        before: StartsShown,
        signed_in: Option<&str>,
    ) -> Result<Tapped<i64>> {
        let all = self.phases(task).await?;
        let phases: Vec<_> = phases.iter().map(|at| (all[*at].0.clone(), 0)).collect();
        let from = self.starts_from().await?;
        let starts = StartsByItself {
            starts: ByItself {
                agents: &[],
                account: "codex",
                phases: &phases,
                policy: order().policy,
                signed_in,
                before,
                asks: &orchard_store::Asks::NOTHING,
                pause: self.sees(task).await?,
                keep: false,
                starts_from: &from,
                tries: 0,
                checks_accept: None,
                request_checks: false,
            },
            publication: 1,
            newest: 1,
            plan: self.plan(task).await?.version,
        };
        self.store.start_by_itself(tap(), task, starts).await
    }

    /// What the Host does all the time: starts what may start now. Gives the names of the phases.
    pub async fn start_approved(&self) -> Result<Vec<(String, Handed)>> {
        let mut started = Vec::new();
        for one in self.store.to_start("home").await? {
            let order = Order {
                account: &one.account,
                plan: self.plan(&one.task).await?.version,
                ..order()
            };
            let who = Some("drew");
            let handed = (self.store).start_approved("home", &one.phase, "base", order, who);
            let handed = handed.await?.expect("it may start");
            let phases = self.phases(&one.task).await?;
            let at = phases
                .iter()
                .position(|phase| phase.0 == one.phase)
                .unwrap();
            started.push((PHASES[at].to_owned(), handed));
        }
        Ok(started)
    }

    /// A task with an approved design.
    pub async fn ready(&self, title: &str) -> Result<String> {
        let task = self.task(title).await?;
        self.approve(&task).await?;
        Ok(task)
    }

    /// Its phases in order, each with its status, how many workers it had and its accepted result.
    pub async fn phases(&self, task: &str) -> Result<Vec<(String, Status, i64, Option<String>)>> {
        let view = self.store.task("home", task).await?.unwrap();
        let phases = view.summary.phases.into_iter().map(|phase| {
            let result = phase.result.filter(|_| phase.status == Status::Done);
            let ran = phase.run.map_or(0, |run| run.generation);
            (phase.id, phase.status, ran, result.map(|r| r.id))
        });
        Ok(phases.collect())
    }

    pub async fn start(&self, task: &str, position: usize) -> Result<Tapped<Handed>> {
        self.start_from(task, position, "base").await
    }

    /// The same with a later approval of the design.
    pub async fn start_with(
        &self,
        task: &str,
        position: usize,
        publication: i64,
    ) -> Result<Tapped<Handed>> {
        self.start_ordered(
            task,
            position,
            "base",
            Order {
                publication,
                ..order()
            },
        )
        .await
    }

    pub async fn start_on(
        &self,
        task: &str,
        position: usize,
        account: &str,
        asks: &orchard_store::Asks,
    ) -> Result<Tapped<Handed>> {
        self.start_ordered(
            task,
            position,
            "base",
            Order {
                account,
                asks,
                ..order()
            },
        )
        .await
    }

    pub async fn start_from(
        &self,
        task: &str,
        position: usize,
        base: &str,
    ) -> Result<Tapped<Handed>> {
        let view = self.store.task("home", task).await?.unwrap();
        let publication = view.yes_for(position);
        self.start_ordered(
            task,
            position,
            base,
            Order {
                publication,
                ..order()
            },
        )
        .await
    }

    async fn start_ordered(
        &self,
        task: &str,
        position: usize,
        base: &str,
        ordered: Order<'_>,
    ) -> Result<Tapped<Handed>> {
        let phases = self.phases(task).await?;
        let view = self.store.task("home", task).await?.unwrap();
        let order = Order {
            pause: self.sees(task).await?,
            plan: self.plan(task).await?.version,
            ..ordered
        };
        let (phase, _, ran, _) = &phases[position];
        let design = reads(&view, phase);
        if *ran == 0 {
            let first = First {
                base,
                earlier: &[],
                waiting: &[],
                keep: false,
                design,
            };
            return self.store.start_first(tap(), phase, first, order).await;
        }
        let view = &view.phases[position];
        let waiting: Vec<_> = view.waiting.iter().map(|message| message.id).collect();
        let shown = Shown {
            generation: *ran,
            base,
            save: view.save.as_ref().map_or(0, |save| save.number),
            set_aside: None,
            earlier: &[],
            waiting: &waiting,
            newer: None,
            joins: None,
            design,
        };
        self.store.resume(tap(), phase, shown, order).await
    }

    /// The phase's worker asks. The question goes to the Lead.
    pub async fn ask(&self, task: &str) -> Result<String> {
        self.ask_in(task, 0).await
    }

    pub async fn ask_in(&self, task: &str, position: usize) -> Result<String> {
        let worker = done(self.start(task, position).await?).worker;
        self.asks(&worker).await
    }

    pub async fn asks(&self, worker: &Worker) -> Result<String> {
        let asking = Asking {
            kind: Kind::Clarification,
            blocking: true,
            requested_scope: None,
            section: None,
            wording: Wording {
                ask: "Where?".into(),
                options: vec![("Here".into(), "One file".into())],
                ..Wording::default()
            },
        };
        let saving = Saving {
            after: 0,
            files: "base",
            note: "",
            handled: &[],
        };
        let asking = [asking];
        let asked = self.store.ask(worker, saving, &asking, order().policy);
        let Asked::New(mut asked) = asked.await? else {
            panic!("no question")
        };
        let question = asked.remove(0);
        self.store.confirm_stopped(worker).await?;
        Ok(question)
    }

    /// Run the phase and accept what it leaves. Gives the result.
    pub async fn accept(&self, task: &str, position: usize) -> Result<String> {
        let handed = done(self.start(task, position).await?);
        self.finish(&handed).await
    }

    /// The same for a later approval.
    pub async fn accept_for(
        &self,
        task: &str,
        position: usize,
        publication: i64,
    ) -> Result<String> {
        let handed = done(self.start_with(task, position, publication).await?);
        self.finish_for(&handed, publication).await
    }

    pub async fn finish(&self, handed: &Handed) -> Result<String> {
        self.finish_for(handed, 1).await
    }

    async fn finish_for(&self, handed: &Handed, publication: i64) -> Result<String> {
        self.store.lease(&handed.worker, order().policy).await?;
        let result = self.propose(handed).await?;
        let decided = Self::decide_at(&self.store, tap(), &result, "base", publication);
        done(decided.await?);
        Ok(result)
    }

    pub async fn propose(&self, handed: &Handed) -> Result<String> {
        self.propose_files(handed, "base").await
    }

    pub async fn propose_files(&self, handed: &Handed, files: &str) -> Result<String> {
        let saving = Saving {
            after: handed.after,
            files,
            note: "",
            handled: &[],
        };
        let finished = self
            .store
            .finish(&handed.worker, saving, "", &[], None)
            .await?;
        let Finished::Proposed(result) = finished else {
            panic!("{finished:?}")
        };
        self.store.confirm_stopped(&handed.worker).await?;
        Ok(result)
    }

    pub async fn decide(&self, store: &Store, tap: Tap<'_>, result: &str) -> Result<Tapped<()>> {
        let commit = sqlx::query_scalar("SELECT files FROM results WHERE id=?");
        let commit: String = commit.bind(result).fetch_one(&self.raw).await?;
        Self::decide_at(store, tap, result, &commit, 1).await
    }

    pub async fn decide_files(
        &self,
        tap: Tap<'_>,
        result: &str,
        files: &str,
    ) -> Result<Tapped<()>> {
        Self::decide_at(&self.store, tap, result, files, 1).await
    }

    async fn decide_at(
        store: &Store,
        tap: Tap<'_>,
        result: &str,
        commit: &str,
        publication: i64,
    ) -> Result<Tapped<()>> {
        let decide = Decide {
            touched: None,
            result,
            commit,
            publication,
            checks: &[],
            verdict: Verdict::Accept {
                despite_checks: false,
            },
            note: "",
        };
        store.decide(tap, decide).await
    }

    /// Accept every phase that is left. Gives the result of the last one.
    pub async fn accept_all(&self, task: &str) -> Result<String> {
        for (position, phase) in self.phases(task).await?.iter().enumerate() {
            if phase.1 != Status::Done {
                self.accept(task, position).await?;
            }
        }
        Ok(self.result(task).await?.unwrap())
    }

    pub async fn result(&self, task: &str) -> Result<Option<String>> {
        Ok(self.phases(task).await?.pop().unwrap().3)
    }

    /// A second change of this task, built by the same steps after those of the first one. No design can
    /// name one yet.
    pub async fn another_change(&self, task: &str) -> Result<()> {
        for sql in [
            "INSERT INTO lines(space,id,task,number) VALUES ('home',?1||'-2',?1,2)",
            "INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,
                review,part_of,line)
            SELECT space,id||'-2',project,task,position+(SELECT count(*) FROM phases WHERE task=?1),name,
                purpose,proof,read_only,skills,review,part_of,?1||'-2' FROM phases WHERE task=?1",
        ] {
            sqlx::query(sql).bind(task).execute(&self.raw).await?;
        }
        Ok(())
    }

    /// Take back the result of the last phase.
    pub async fn take_back(&self, task: &str) -> Result<()> {
        let undoes = Undoes {
            publication: 1,
            ..Undoes::default()
        };
        let result = self.result(task).await?.unwrap();
        let reopened = self.store.reopen(tap(), &result, undoes, "Again");
        done(reopened.await?);
        Ok(())
    }

    /// What the page of this task shows about a pause now.
    pub async fn sees(&self, task: &str) -> Result<PauseShown> {
        let mut projects = self.store.projects("home").await?.into_iter();
        let project = projects.find(|one| one.id == self.project);
        Ok(PauseShown {
            number: project.map_or(0, |one| one.pause.open()),
            pace: self.plan(task).await?.pace,
        })
    }

    pub async fn plan(&self, task: &str) -> Result<PlanView> {
        Ok(self.store.plans("home").await?.remove(task).unwrap())
    }

    /// The owner sets the whole plan on top of the one that is there.
    pub async fn set(
        &self,
        task: &str,
        flag: Option<&str>,
        waits: &[NewWait<'_>],
    ) -> Result<std::result::Result<Tapped<i64>, Impossible>> {
        let version = self.plan(task).await?.version;
        let plan = Plan {
            version,
            flag,
            waits,
        };
        self.store.set_plan(tap(), task, plan).await
    }

    pub async fn merged(&self, task: &str, reached: bool) -> Result<Taken> {
        let result = self.result(task).await?.unwrap();
        self.store.report(repository(task, &result, reached)).await
    }

    pub async fn unreadable(&self, source: Source<'_>, task: Option<&str>) -> Result<()> {
        let project = &self.project;
        let result = match task {
            Some(task) => self.result(task).await?,
            None => None,
        };
        let about = task.map(|task| (task, result.as_deref()));
        self.store.cannot_read("home", source, project, about).await
    }

    pub async fn say(
        &self,
        task: &str,
        point: Point,
        reached: bool,
    ) -> Result<std::result::Result<Tapped<()>, NotTheirs>> {
        let plan = self.plan(task).await?;
        let result = self.result(task).await?;
        let says = Says {
            result: result.as_deref(),
            flag: plan.flag.as_deref(),
            newest: plan.words.iter().map(|word| word.at).max().unwrap_or(0),
            point,
            reached,
            note: "I looked",
        };
        self.store.say(tap(), task, says).await
    }

    /// Drop the task as it is now.
    pub async fn drop(&self, task: &str) -> Result<Vec<Worker>> {
        let result = self.result(task).await?;
        let view = self.store.task("home", task).await?.unwrap().summary;
        let working = view.phases.iter().filter(|p| p.status == Status::Working);
        let stops = working.map(|p| (p.id.clone(), p.run.as_ref().unwrap().generation));
        let shown = Dropping {
            publication: view.publication.map_or(0, |p| p.number),
            result: result.as_deref(),
            stops: &stops.collect::<Vec<_>>(),
            waited_for_by: &self.plan(task).await?.waited_for_by,
            note: "Not worth it",
        };
        Ok(done(self.store.drop_task(tap(), task, shown).await?))
    }

    pub async fn goes_to_the_archive(&self) -> Result<()> {
        let shown = self.store.archiving("home", &self.project).await?;
        let seen = SeenArchiving {
            newest: shown.newest,
            open_tasks: shown.open_tasks,
            ..SeenArchiving::default()
        };
        let archived = self.store.archive_project(tap(), &self.project, seen);
        done(archived.await?);
        Ok(())
    }

    /// The project comes back, and is paused.
    pub async fn comes_back(&self) -> Result<()> {
        let archived = self.store.archived_projects("home").await?;
        let one = archived.iter().find(|one| one.id == self.project).unwrap();
        let back = (self.store).bring_project_back(tap(), &one.id, one.pause);
        done(back.await?);
        Ok(())
    }

    pub async fn take_up(&self, task: &str) -> Result<()> {
        let result = self.result(task).await?;
        let view = self.store.task("home", task).await?.unwrap().summary;
        let shown = TakingUp {
            publication: view.publication.map_or(0, |p| p.number),
            result: result.as_deref(),
            opens: None,
        };
        done(self.store.take_up(tap(), task, shown).await?);
        Ok(())
    }

    /// The task is in an initiative of its own, and the owner completes that. Gives its version after that.
    pub async fn completes(&self, task: &str) -> Result<(String, i64)> {
        let store = &self.store;
        let aim = Aim {
            name: "Alarms",
            goal: "",
            reached_when: "",
            wanted_by: None,
        };
        let it = done(store.create_initiative(tap(), &self.project, aim).await?);
        done(store.move_task(tap(), task, None, Some(&it)).await?);
        let shown = store.initiative("home", &it).await?.unwrap();
        let warning = shown.warning.unwrap();
        let states = |told: BTreeMap<String, Told>| -> BTreeMap<String, String> {
            let told = told.into_iter();
            told.map(|(task, told)| (task, told.state)).collect()
        };
        let complete = Completing {
            version: shown.version,
            results: &warning.results,
            open: &states(warning.open),
            unchecked: &states(warning.unchecked),
            waited_for_by: &warning.waited_for_by,
        };
        done(store.complete(tap(), &it, complete).await?);
        Ok((it, shown.version + 1))
    }

    /// The owner lets their rules act for this task again, as it is on screen now. A right to open asked before, as the Host
    /// lets it do.
    pub async fn lets_rules_act(&self, task: &str) -> Result<()> {
        for of in self.store.to_create("home").await? {
            if let (Some(because), true) = (of.came_back, of.task == task) {
                let asks = ("gh", because.says());
                let asked = (self.store).wait_for_owner("home", &of, of.wish.as_deref(), asks, 5);
                assert!(asked.await?);
            }
        }
        self.lets_rules_act_as_listed(task).await
    }

    /// The same, whatever was not asked so far.
    pub async fn lets_rules_act_as_listed(&self, task: &str) -> Result<()> {
        let at = RestsAt::Task(task);
        let shown = self.store.resting_rules("home", at).await?;
        let shown: Vec<_> = shown.into_iter().map(as_shown).collect();
        done(self.store.let_rules_act(tap(), at, &shown).await?);
        Ok(())
    }

    /// What was said since the last time that this was asked.
    pub async fn news(&self, after: &mut i64) -> Result<Vec<String>> {
        let news = self.store.news_after("home", *after, 1000).await?;
        *after = news.last().map_or(*after, |last| last.seq);
        Ok(news.into_iter().map(|news| news.says).collect())
    }
}

pub fn as_shown(rest: RestView) -> LetAct {
    LetAct {
        task: rest.task,
        since: rest.since,
        then: rest.then.into_iter().map(|(id, _)| id).collect(),
    }
}

pub async fn new_project(store: &Store) -> Result<String> {
    new_project_in(store, tap()).await
}

pub async fn new_project_in(store: &Store, by: Tap<'_>) -> Result<String> {
    let project = NewProject {
        name: "Orchard",
        repo: "/repo",
        git: "/repo/.git",
        base: "main",
        checks: &[],
        how_to_try: None,
    };
    Ok(done(store.create_project(by, project).await?))
}

pub fn repository<'a>(task: &'a str, result: &'a str, reached: bool) -> Report<'a> {
    Report {
        space: "home",
        task,
        source: Source::Repository,
        result,
        flag: None,
        points: if reached {
            &[(Point::Merged, true)]
        } else {
            &[(Point::Merged, false)]
        },
        on_for: None,
        proof: "main at c2 has c1",
        first: false,
    }
}

/// Everything in a database: the number of its data, what is in it and what makes it.
pub type Whole = (i64, BTreeMap<String, Vec<String>>, BTreeMap<String, String>);

pub async fn whole(file: &Path) -> Result<Whole> {
    let mut one = SqliteConnectOptions::new().filename(file).connect().await?;
    let number = sqlx::query_scalar("PRAGMA user_version").fetch_one(&mut one);
    let number = number.await?;
    let made = "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL";
    let made: Vec<(String, String)> = sqlx::query_as(made).fetch_all(&mut one).await?;
    let mut rows = BTreeMap::new();
    for (table, _) in made
        .iter()
        .filter(|(_, sql)| sql.starts_with("CREATE TABLE"))
    {
        // An upgrade can append a column that fresh data has in the middle.
        let columns = r#"SELECT group_concat(printf('%Q,"%w"', name, name) ORDER BY name)
            FROM pragma_table_info(?)"#;
        let columns: String = sqlx::query_scalar(columns)
            .bind(table)
            .fetch_one(&mut one)
            .await?;
        let all = format!("SELECT json_object({columns}) FROM \"{table}\" ORDER BY rowid");
        rows.insert(
            table.clone(),
            sqlx::query_scalar(&all).fetch_all(&mut one).await?,
        );
    }
    let sound: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut one)
        .await?;
    assert_eq!(sound, "ok");
    let broken = sqlx::query("PRAGMA foreign_key_check").fetch_all(&mut one);
    assert_eq!(broken.await?.len(), 0);
    one.close().await?;
    Ok((number, rows, made.into_iter().collect()))
}
