// Guards rights, data: when the checks of a pull request let a step go on, send it back or ask the owner
// Runs with: rights, start, data
// In Orchard: yes
//! The checks of a pull request count beside the project's own ones, on exactly the commit that Orchard
//! sent there. Each way that decision 012 names is tried here in the store. The place and its checks are
//! stand-ins, and so is the time between two looks.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)]
mod outside;

use desk::{Desk, done, order, tap};
use orchard_core::{
    accept::Who,
    artifact::{Look, Value, WhyFailed},
    may_create::Bound,
    needs_person::Action,
    phase::Status,
    request_checks::{ChecksOf, LONGEST, QUIET, REQUEST_CHECKS, SETTLES, Stands},
    review::Word,
    touched::Touched,
};
use orchard_store::{
    Accepts, ByItself, CheckOn, CheckState, Decide, DraftRight, Finished, FoundSending, Handed,
    LeadAnswer, LeadStarted, LinkedSending, NeedsAt, NewPhase, NewProject, NewSending, NewTask,
    OfKind, Order, PhaseSummary, Saving, SendingState, SetPhase, SetWhoAccepts, StartsByItself,
    Stood, Store, There, UpstreamView, Verdict,
};
use sqlx::Result;

const KIND: &str = "letter";
const ADDRESS: &str = "https://github.com/tide/timer/pull/7";
const PLACE: &str = "tide/timer";
const MINUTE: i64 = 60 * 1000;
const NOT_SENT: &str =
    "The pull request does not have this commit, so its checks say nothing about it.";

/// How the checks at the place stand: how many run, then the names of those that failed, stopped and did
/// not run.
type At = (f64, [&'static str; 3]);
const PASSED: At = (0.0, ["", "", ""]);
const RUNNING: At = (1.0, ["", "", ""]);
const FAILED: At = (0.0, ["unit", "", ""]);
const NOT_RUN: At = (0.0, ["", "", "Linux"]);

fn request_at(commit: &str) -> Look {
    let mut look = outside::Letter::default().look();
    look.place = Some(PLACE.into());
    (look.link, look.reading.version) = (Some(ADDRESS.into()), commit.into());
    look
}

fn kind() -> OfKind {
    let [field, none, running, failed, stopped, not_run] =
        ["checks", "none", "running", "failed", "stopped", "not_run"].map(String::from);
    OfKind {
        checks: Some(ChecksOf {
            field,
            none,
            running,
            failed,
            stopped,
            not_run,
        }),
        ..outside::letters("files")
    }
}

/// A project whose work goes to a place, with one check of its own.
struct Trial {
    desk: Desk,
    /// The time of the last look.
    now: i64,
}

impl Trial {
    async fn open() -> Result<Self> {
        Self::with(&["tests"]).await
    }

    async fn with(checks: &[&str]) -> Result<Self> {
        let mut desk = Desk::open().await?;
        let checks: Vec<_> = checks
            .iter()
            .map(|name| ((*name).to_owned(), vec!["sh".into(), "check.sh".into()]).into())
            .collect();
        let project = NewProject {
            name: "Radio",
            repo: "/radio",
            git: "/radio/.git",
            base: "main",
            checks: &checks,
            how_to_try: None,
        };
        desk.project = done(desk.store.create_project(tap(), project).await?);
        let place = UpstreamView {
            host: "github.com".into(),
            repository: "tide/timer".into(),
            branch: "main".into(),
            opens: None,
        };
        let place = (desk.store).set_upstream(tap(), &desk.project, Some(&place), None);
        done(place.await?);
        let now = sqlx::query_scalar("SELECT CAST(unixepoch('subsec')*1000 AS INTEGER)");
        let now = now.fetch_one(&desk.raw).await?;
        Ok(Self { desk, now })
    }

    /// The project has a Lead that may accept the first step.
    async fn lead_accepts(&self) -> Result<()> {
        let (store, project) = (self.store(), &self.desk.project);
        done(store.set_balanced(tap(), "codex", true, false).await?);
        done((store.set_lead(tap(), project, Some("codex"), true, None, None)).await?);
        let phase = |name: &str, who, read_only, is_review| SetPhase {
            read_only,
            is_review,
            designs: false,
            accepts: Accepts {
                phase: name.into(),
                who,
                needs: vec![],
            },
        };
        let phases = [
            phase("Implement", Who::LeadWhenSure, false, false),
            phase("Verify", Who::Owner, true, false),
            phase("Review", Who::Owner, true, true),
        ];
        let set = SetWhoAccepts {
            fingerprint: "shown",
            workflow: "engineering/build-a-change",
            snapshot: "{}",
            phases: &phases,
            lead: Some("codex"),
        };
        done(store.set_who_accepts(tap(), project, set, None).await?);
        Ok(())
    }

    fn store(&self) -> &Store {
        &self.desk.store
    }

    /// Approved, with or without the yes to a draft. The owner lets all steps start and the checks accept.
    async fn task(&self, drafts: bool, counts: bool, tries: i64) -> Result<String> {
        let phase = |name, read_only, review| NewPhase {
            parallel: false,
            name,
            purpose: "",
            proof: "",
            read_only,
            review,
            part_of: None,
            shares_agent: false,
            designs: false,
            skills: &[],
        };
        let task = NewTask {
            project: &self.desk.project,
            title: "Louder",
            outcome: "",
            design: "# Louder\n",
            workflow: "feature",
            snapshot: "{}",
            phases: &[
                phase("Implement", false, false),
                phase("Verify", true, false),
                phase("Review", true, true),
            ],
            initiative: None,
            optional: &[],
            advice: &[],
        };
        let task = done(self.store().create_task(tap(), task, None).await?);
        let bound = Bound::default();
        let right = DraftRight {
            bound: &bound,
            kind: KIND,
            digest: "digest",
            says: "Orchard opens a draft.",
        };
        self.desk
            .approve_with(&task, drafts.then_some(right))
            .await?;
        let all = self.desk.phases(&task).await?;
        let phases: Vec<_> = all.iter().map(|one| (one.0.clone(), one.2)).collect();
        let from = self.desk.starts_from().await?;
        let plan = self.desk.plan(&task).await?;
        let current: String = sqlx::query_scalar("SELECT list FROM checks_of WHERE task=?")
            .bind(&task)
            .fetch_one(&self.desk.raw)
            .await?;
        let shown: Vec<orchard_store::ProjectCheck> = serde_json::from_str(&current).unwrap();
        let starts = StartsByItself {
            starts: ByItself {
                agents: &[],
                account: "codex",
                phases: &phases,
                policy: order().policy,
                signed_in: Some(tap().owner),
                before: plan.starts_shown,
                asks: &orchard_store::Asks::NOTHING,
                pause: self.desk.sees(&task).await?,
                keep: false,
                starts_from: &from,
                tries,
                checks_accept: Some(&shown),
                request_checks: counts,
            },
            publication: 1,
            newest: 1,
            plan: plan.version,
        };
        done(self.store().start_by_itself(tap(), &task, starts).await?);
        Ok(task)
    }

    /// The only thing that may start by itself now does. Gives its step, and whether it is a try.
    async fn starts(&self) -> Result<(String, bool, Handed)> {
        let mut all = self.store().to_start("home").await?;
        assert_eq!(all.len(), 1, "one starts");
        let one = all.remove(0);
        let (name, base): (String, Option<String>) = sqlx::query_as(
            "SELECT p.name, f.base FROM phases p JOIN phase_facts f ON f.space=p.space AND f.phase=p.id
            WHERE p.id=?",
        )
        .bind(&one.phase)
        .fetch_one(&self.desk.raw)
        .await?;
        let order = Order {
            plan: self.desk.plan(&one.task).await?.version,
            ..order()
        };
        let base = base.as_deref().unwrap_or("base");
        let handed =
            (self.store()).start_approved("home", &one.phase, base, order, Some(tap().owner));
        let handed = handed.await?.expect("it may start");
        self.store().runs_for(&handed.worker, tap().owner).await?;
        self.store().lease(&handed.worker, order.policy).await?;
        Ok((name, one.again, handed))
    }

    async fn nothing_starts(&self) -> Result<()> {
        assert!(self.store().to_start("home").await?.is_empty());
        Ok(())
    }

    async fn hands_in(&self, handed: &Handed, files: &str, word: Option<Word>) -> Result<()> {
        let after = (self.store().latest_save("home", &handed.worker.phase)).await?;
        let saving = Saving {
            after: after.map_or(0, |(number, _)| number),
            files,
            note: "",
            handled: &[],
        };
        let finished = (self.store()).finish(&handed.worker, saving, "Done", &[], word);
        assert!(matches!(finished.await?, Finished::Proposed(_)));
        self.store().confirm_stopped(&handed.worker).await?;
        Ok(())
    }

    /// Each check of the project that waits ends like this.
    async fn check(&self, state: CheckState) -> Result<()> {
        let store = self.store();
        while let Some(next) = store.next_check("home", &self.desk.project).await? {
            let on = CheckOn {
                space: "home",
                project: &self.desk.project,
                commit: &next.commit,
                name: &next.name,
            };
            let attempt = store.start_check(on, &next.phase).await?.unwrap();
            store.end_check(on, attempt, state, "").await?;
        }
        Ok(())
    }

    /// The only step that may start hands in these files, and the project's own checks passed on them.
    async fn does(&self, step: &str, files: &str) -> Result<()> {
        let (name, _, handed) = self.starts().await?;
        assert_eq!(name, step);
        let word = (step == "Review").then_some(Word::Clear);
        self.hands_in(&handed, files, word).await?;
        self.check(CheckState::Pass).await
    }

    /// What is due goes to its place now, as the commit `sent <files>`.
    async fn is_sent(&self, task: &str, files: &str) -> Result<()> {
        let id = self.sends(task, files).await?;
        self.arrives(&id).await
    }

    async fn sends(&self, task: &str, files: &str) -> Result<String> {
        let store = self.store();
        let mut due = store.to_create("home").await?.into_iter();
        let of = due.find(|one| one.task == task).expect("it is due");
        let earlier = store
            .task("home", task)
            .await?
            .unwrap()
            .line(&of.line)
            .unwrap()
            .sending
            .clone();
        let onto = earlier.as_ref().map(|_| 7);
        let new = NewSending {
            result: of.result.clone(),
            host: "github.com".into(),
            repository: "tide/timer".into(),
            public: false,
            internal: false,
            base: "main".into(),
            branch: "orchard/x".into(),
            parent: earlier.map_or("base".into(), |one| one.what.commit),
            files: files.into(),
            author: "Kim <kim@example.com>".into(),
            title: "Louder".into(),
            request_title: None,
            text: String::new(),
            credit: "Made with Orchard".into(),
            at: self.now / 1000,
            commit: format!("sent {files}"),
            onto,
            joined: None,
            stands_on: None,
            draft: true,
            chose: None,
            shown: None,
            opens: None,
            confirms: None,
            operation: String::new(),
        };
        let sent = store.send_by_rule("home", &of, &new, (None, "gh"), self.now);
        let id = sent.await?.expect("it goes").id;
        assert_eq!(store.may_push("home", (&id, 1)).await?, Ok(()));
        assert_eq!(store.may_ask("home", (&id, 1)).await?, Ok(()));
        Ok(id)
    }

    async fn arrives(&self, id: &str) -> Result<()> {
        let store = self.store();
        let state = SendingState::Opened {
            number: 7,
            as_sent: true,
            draft: true,
            stood: Stood::Open,
            merged_as: None,
            by_us: true,
            created: false,
        };
        let there = There {
            branch: Some(true),
            request: Some(true),
        };
        store.sent("home", (id, 1), &state, there).await?;
        store.stands("home", id, &state).await?;
        if self.artifact().await.is_err() {
            let found = FoundSending {
                kind: KIND,
                theirs: "7",
                place: Some(PLACE),
                title: "Louder",
                link: Some(ADDRESS),
            };
            let linked = store.link_sending("home", id, found, self.now).await?;
            assert_eq!(linked, LinkedSending::Linked);
        }
        Ok(())
    }

    async fn artifact(&self) -> Result<String> {
        sqlx::query_scalar("SELECT id FROM artifacts WHERE theirs='7'")
            .fetch_one(&self.desk.raw)
            .await
    }

    /// The look `later` milliseconds after the last one finds this commit with these checks.
    async fn sees(&mut self, commit: &str, (running, names): At, later: i64) -> Result<()> {
        self.sees_with(commit, (running, names), later, None, &kind())
            .await
    }

    async fn sees_with(
        &mut self,
        commit: &str,
        (running, [failed, stopped, not_run]): At,
        later: i64,
        why: Option<&str>,
        kind: &OfKind,
    ) -> Result<()> {
        self.now += later;
        let mut look = request_at(commit);
        look.reading.fields.extend(
            [
                ("checks", Value::Text("some".into())),
                ("running", Value::Number(running)),
                ("failed", Value::Text(failed.into())),
                ("stopped", Value::Text(stopped.into())),
                ("not_run", Value::Text(not_run.into())),
            ]
            .map(|(name, value)| (name.to_owned(), value)),
        );
        look.why_failed = why.map(|says| {
            let one = |name: &str| WhyFailed {
                name: name.into(),
                says: says.into(),
            };
            failed.split("; ").map(one).collect()
        });
        let id = self.artifact().await?;
        outside::see_as(self.store(), ("home", &id), self.now, kind, &look).await?;
        Ok(())
    }

    /// Orchard counts how long a result waits. Gives for how many that is over.
    async fn counts(&self) -> Result<usize> {
        let over = self.store().wait_for_request_checks("home", self.now);
        Ok(over.await?.len())
    }

    /// The only result that waits did so for this long.
    async fn waited(&self, long: i64) -> Result<()> {
        assert_eq!(self.counts().await?, 0);
        let set = sqlx::query("UPDATE request_waits SET waited=? WHERE open=1").bind(long);
        assert_eq!(set.execute(&self.desk.raw).await?.rows_affected(), 1);
        Ok(())
    }

    async fn step(&self, task: &str, at: usize) -> Result<PhaseSummary> {
        let mut view = self.store().task("home", task).await?.unwrap();
        Ok(view.summary.phases.remove(at))
    }

    /// Nobody asks the owner yet, and nothing goes on.
    async fn waits(&self, when: &str) -> Result<()> {
        let found = self.store().results_for_checks("home").await?;
        assert_eq!(found, [], "{when}");
        self.nothing_starts().await
    }

    /// Orchard looks at the only result now. Gives why the owner has it, or nothing if it goes on.
    async fn looks(&self, task: &str, at: usize) -> Result<Option<String>> {
        let mut found = self.store().results_for_checks("home").await?;
        assert_eq!(found.len(), 1, "one waits for a look");
        let one = found.remove(0);
        let accepted = (self.store())
            .accept_by_checks("home", &one, Some(&Touched::default()))
            .await?;
        let step = self.step(task, at).await?;
        let result = step.result.unwrap();
        assert_eq!(result.id, one.result);
        assert_eq!(accepted, step.status == Status::Done);
        let because = result.looked.and_then(|looked| looked.because);
        assert_eq!(accepted, because.is_none());
        Ok(because)
    }
}

/// A draft with the commit `sent one`, which the project's own check passed.
async fn sent(tries: i64) -> Result<(Trial, String)> {
    let trial = Trial::open().await?;
    let task = trial.task(true, true, tries).await?;
    trial.does("Implement", "one").await?;
    trial.is_sent(&task, "one").await?;
    Ok((trial, task))
}

#[tokio::test]
async fn a_step_goes_on_only_once_they_passed_on_exactly_its_commit() -> Result<()> {
    let mut trial = Trial::open().await?;
    let task = trial.task(true, true, 0).await?;
    trial.does("Implement", "one").await?;
    trial.waits("its draft is not there").await?;
    let step = trial.step(&task, 0).await?;
    assert!(step.checks_first, "nobody asks the owner");
    trial.is_sent(&task, "one").await?;
    trial.waits("nobody looked").await?;
    trial.sees("another", PASSED, 0).await?;
    trial.sees("another", PASSED, MINUTE).await?;
    trial.waits("they passed on another commit").await?;
    // The pull request can still have a reading of an earlier push by Orchard.
    sqlx::query(
        "INSERT INTO request_checks(space,artifact,version,said,names,since,read_at)
            VALUES ('home',?,'another','passed','',?,?)",
    )
    .bind(trial.artifact().await?)
    .bind(trial.now - SETTLES)
    .bind(trial.now)
    .execute(&trial.desk.raw)
    .await?;
    trial
        .waits("even a recorded pass is for the other commit")
        .await?;
    trial.sees("sent one", RUNNING, 0).await?;
    trial.sees("sent one", RUNNING, QUIET).await?;
    trial.waits("one still runs").await?;
    assert!(!trial.step(&task, 0).await?.confirming_request_checks);
    trial.sees("sent one", PASSED, MINUTE).await?;
    trial.waits("another one can still appear").await?;
    assert!(trial.step(&task, 0).await?.confirming_request_checks);
    trial.sees("sent one", PASSED, SETTLES).await?;
    assert_eq!(trial.looks(&task, 0).await?, None);
    // The next step reads the same files, so they count for it too.
    trial.does("Verify", "one").await?;
    assert_eq!(trial.looks(&task, 1).await?, None);
    trial.does("Review", "one").await?;
    let review = trial.step(&task, 2).await?;
    assert_eq!(
        review.status,
        Status::Result,
        "the last step is the owner's"
    );
    assert_eq!(review.request_checks, Stands::Passed);
    assert!(!review.confirming_request_checks);
    Ok(())
}

/// The page that gave it did not say that they count, or nothing of the task goes to its place.
#[tokio::test]
async fn an_older_yes_and_work_without_a_pull_request_wait_for_none() -> Result<()> {
    for (drafts, counts) in [(true, false), (false, true)] {
        let trial = Trial::open().await?;
        let task = trial.task(drafts, counts, 0).await?;
        let starts = trial.store().task("home", &task).await?.unwrap();
        let says = starts.summary.plan.starts.unwrap().says;
        assert_eq!(says.contains(REQUEST_CHECKS), counts, "{says}");
        trial.does("Implement", "one").await?;
        assert_eq!(trial.step(&task, 0).await?.request_checks, Stands::NotThere);
        assert_eq!(trial.looks(&task, 0).await?, None);
    }
    Ok(())
}

/// A new job can leave the same skipped names. Its arrival starts the ten minutes again,
/// but a new comment on the pull request does not.
#[tokio::test]
async fn only_a_quiet_list_of_checks_can_be_left_to_the_project() -> Result<()> {
    for (stand, names, first, second) in [
        ("some", "Build", "Build", "Build, Linux"),
        ("none", "", "", ""),
    ] {
        let (mut trial, task) = sent(0).await?;
        let id = trial.artifact().await?;
        let mut look = request_at("sent one");
        look.reading.fields.extend(
            [
                ("checks", Value::Text(stand.into())),
                ("running", Value::Number(0.0)),
                ("failed", Value::Text(String::new())),
                ("stopped", Value::Text(String::new())),
                ("not_run", Value::Text(names.into())),
            ]
            .map(|(name, value)| (name.to_owned(), value)),
        );
        let start = trial.now;
        let since = if first == second { 0 } else { QUIET - 1 };
        for (at, jobs, ready) in [
            (0, first, false),
            (QUIET - 1, second, false),
            (QUIET, second, first == second),
            (since + QUIET, second, true),
        ] {
            trial.now = start + at;
            look.data = serde_json::json!({ "checks": [jobs], "comments": at }).to_string();
            outside::see_as(trial.store(), ("home", &id), trial.now, &kind(), &look).await?;
            if ready {
                assert_eq!(trial.looks(&task, 0).await?, None);
                let decision = trial
                    .step(&task, 0)
                    .await?
                    .result
                    .unwrap()
                    .decision
                    .unwrap();
                assert_eq!(decision.not_run.as_deref(), Some(names));
                break;
            }
            trial
                .waits("the last change was less than ten minutes ago")
                .await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn what_did_not_run_is_left_to_the_project_and_named_until_the_end() -> Result<()> {
    let named = "Did not run on GitHub: Linux.";
    let (mut trial, task) = sent(0).await?;
    trial.sees("sent one", NOT_RUN, 0).await?;
    trial.sees("sent one", NOT_RUN, QUIET - 1).await?;
    trial.waits("it can still begin").await?;
    trial.sees("sent one", NOT_RUN, 1).await?;
    assert_eq!(trial.looks(&task, 0).await?, None);
    let accepted = trial.step(&task, 0).await?.result.unwrap().decision;
    assert_eq!(accepted.unwrap().not_run.as_deref(), Some("Linux"));
    trial.does("Verify", "one").await?;
    assert_eq!(trial.looks(&task, 1).await?, None);
    trial.does("Review", "one").await?;
    let says =
        async |trial: &Trial| Ok(trial.step(&task, 2).await?.request_checks.words().unwrap());
    let is: Result<String> = says(&trial).await;
    assert_eq!(is?, named, "again beside the question at the end");
    // It runs after all, and nobody accepted the end yet.
    trial
        .sees("sent one", (0.0, ["Linux", "", ""]), MINUTE)
        .await?;
    let is: Result<String> = says(&trial).await;
    assert_eq!(is?, "Checks of the pull request failed: Linux.");
    Ok(())
}

#[tokio::test]

async fn a_late_failure_between_the_queue_and_the_handoff_asks_once() -> Result<()> {
    for (at, why) in [
        (
            (1.0, ["Build", "", ""]),
            "Build failed after Implement was accepted.",
        ),
        (
            (1.0, ["", "Build", ""]),
            "Build stopped after Implement was accepted.",
        ),
        (
            (0.0, ["Build", "", ""]),
            "Build failed after Implement was accepted.",
        ),
        (
            (0.0, ["", "Build", ""]),
            "Build stopped after Implement was accepted.",
        ),
    ] {
        let (mut trial, task) = sent(3).await?;
        trial.sees("sent one", NOT_RUN, 0).await?;
        trial.sees("sent one", NOT_RUN, QUIET).await?;
        assert_eq!(trial.looks(&task, 0).await?, None);
        let queued = trial.store().to_start("home").await?.remove(0);
        let order = Order {
            plan: trial.desk.plan(&task).await?.version,
            ..order()
        };
        let mut last = 0;
        trial.desk.news(&mut last).await?;
        trial.sees("sent one", RUNNING, MINUTE).await?;
        trial.nothing_starts().await?;
        assert!(
            trial
                .store()
                .start_approved("home", &queued.phase, "one", order, Some(tap().owner))
                .await?
                .is_err()
        );
        trial.sees("sent one", at, MINUTE).await?;
        assert_eq!(trial.desk.plan(&task).await?.starts.unwrap().says, why);
        trial.sees("sent one", at, SETTLES).await?;
        trial.nothing_starts().await?;
        trial.desk.restart().await?;
        trial.sees("sent one", at, SETTLES).await?;
        trial.counts().await?;
        trial.sees("sent one", PASSED, SETTLES).await?;
        trial.sees("sent one", PASSED, SETTLES).await?;
        trial.nothing_starts().await?;
        let messages = trial.desk.news(&mut last).await?;
        assert_eq!(
            messages.iter().filter(|s| s.as_str() == why).count(),
            1,
            "{messages:?}"
        );
        let yes = trial.desk.plan(&task).await?.starts.unwrap();
        assert_eq!(yes.says, why);
        assert_eq!(yes.used, 0);
        assert_eq!(trial.step(&task, 0).await?.status, Status::Done);
        let manual = Order {
            pause: trial.desk.sees(&task).await?,
            plan: trial.desk.plan(&task).await?.version,
            ..order
        };
        done(
            trial
                .store()
                .start(tap(), &queued.phase, "one", &[], &[], manual)
                .await?,
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_late_check_holds_only_the_next_step_of_its_change() -> Result<()> {
    let (mut trial, task) = sent(0).await?;
    trial.desk.another_change(&task).await?;
    sqlx::query("INSERT INTO beforehand_phases(number,space,phase)
        SELECT b.number,p.space,p.id FROM phases p JOIN beforehand b ON b.space=p.space AND b.task=p.task
        WHERE p.task=?1 AND p.line=?1||'-2'")
        .bind(&task).execute(&trial.desk.raw).await?;
    trial.sees("sent one", NOT_RUN, 0).await?;
    trial.sees("sent one", NOT_RUN, QUIET).await?;
    assert_eq!(trial.looks(&task, 0).await?, None);
    let phases = trial.desk.phases(&task).await?;
    assert_eq!(trial.store().to_start("home").await?[0].phase, phases[1].0);
    trial.sees("sent one", RUNNING, MINUTE).await?;
    assert_eq!(trial.store().to_start("home").await?[0].phase, phases[3].0);
    trial
        .sees("sent one", (0., ["Build", "", ""]), MINUTE)
        .await?;
    trial.sees("sent one", PASSED, SETTLES).await?;
    trial.desk.restart().await?;
    let ready = trial.store().to_start("home").await?;
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].phase, phases[3].0);
    Ok(())
}

#[tokio::test]
async fn a_late_check_can_pass_or_settle_again_or_run_too_long() -> Result<()> {
    for (at, duration) in [(PASSED, SETTLES), (NOT_RUN, QUIET), (RUNNING, LONGEST)] {
        let (mut trial, task) = sent(0).await?;
        trial.sees("sent one", NOT_RUN, 0).await?;
        trial.sees("sent one", NOT_RUN, QUIET).await?;
        assert_eq!(trial.looks(&task, 0).await?, None);
        trial.sees("sent one", RUNNING, MINUTE).await?;
        trial.nothing_starts().await?;
        if at == RUNNING {
            trial.waited(duration).await?;
            trial.counts().await?;
            trial.nothing_starts().await?;
            let yes = trial.desk.plan(&task).await?.starts.unwrap();
            assert!(
                yes.ended.is_some() && yes.says.contains("three hours"),
                "{}",
                yes.says
            );
        } else {
            trial.sees("sent one", at, MINUTE).await?;
            trial.sees("sent one", at, duration - 1).await?;
            trial.nothing_starts().await?;
            trial.sees("sent one", at, 1).await?;
            trial.does("Verify", "one").await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_owner_accepted_by_hand_so_a_late_failure_holds_no_start() -> Result<()> {
    let (mut trial, task) = sent(0).await?;
    let result = trial.step(&task, 0).await?.result.unwrap();
    let checks = [("tests".into(), CheckState::Pass, 1)];
    let decide = Decide {
        touched: None,
        result: &result.id,
        commit: "one",
        publication: 1,
        checks: &checks,
        verdict: Verdict::Accept {
            despite_checks: false,
        },
        note: "",
    };
    done(trial.store().decide(tap(), decide).await?);
    trial.sees("sent one", FAILED, MINUTE).await?;
    trial.does("Verify", "one").await?;
    let why = trial.looks(&task, 1).await?;
    assert_eq!(
        why.as_deref(),
        Some("Checks of the pull request failed: unit.")
    );
    Ok(())
}

#[tokio::test]
async fn a_restart_keeps_quiet_time_but_an_unreadable_or_different_commit_breaks_it() -> Result<()>
{
    for interrupted in [None, Some("another"), Some("unreadable")] {
        let (mut trial, task) = sent(0).await?;
        trial.sees("sent one", NOT_RUN, 0).await?;
        trial.sees("sent one", NOT_RUN, QUIET / 2).await?;
        trial.desk.restart().await?;
        match interrupted {
            Some("unreadable") => {
                let id = trial.artifact().await?;
                let look = trial
                    .store()
                    .begin_look("home", &id, trial.now)
                    .await?
                    .unwrap();
                let nobody = orchard_store::Seen::Unknown("Nobody answers.", None);
                trial
                    .store()
                    .keep_look("home", &id, look, &kind(), nobody, trial.now)
                    .await?;
            }
            Some(other) => trial.sees(other, NOT_RUN, MINUTE).await?,
            None => (),
        }
        trial.sees("sent one", NOT_RUN, QUIET / 2 - 1).await?;
        trial.waits("ten quiet minutes have not passed").await?;
        if interrupted.is_some() {
            trial.sees("sent one", NOT_RUN, QUIET - 1).await?;
            trial.waits("the place had to be read anew").await?;
        }
        trial.sees("sent one", NOT_RUN, 1).await?;
        assert_eq!(trial.looks(&task, 0).await?, None);
    }
    Ok(())
}

#[tokio::test]
async fn one_that_runs_later_and_fails_stops_the_next_step() -> Result<()> {
    let (mut trial, task) = sent(3).await?;
    trial.sees("sent one", NOT_RUN, 0).await?;
    trial.sees("sent one", NOT_RUN, QUIET).await?;
    assert_eq!(trial.looks(&task, 0).await?, None);
    let (_, _, handed) = trial.starts().await?;
    trial
        .sees("sent one", (0.0, ["Linux", "", ""]), MINUTE)
        .await?;
    trial.hands_in(&handed, "one", None).await?;
    trial.check(CheckState::Pass).await?;
    let why = trial.looks(&task, 1).await?;
    assert_eq!(
        why.as_deref(),
        Some("Checks of the pull request failed: Linux.")
    );
    trial.nothing_starts().await
}

/// The draft has the work of the last step that changes files, so its checks say nothing about one before.
#[tokio::test]
async fn a_step_before_the_last_change_waits_for_none() -> Result<()> {
    let (mut trial, task) = sent(0).await?;
    trial.sees("sent one", FAILED, MINUTE).await?;
    sqlx::query("UPDATE phases SET read_only=0 WHERE name='Verify'")
        .execute(&trial.desk.raw)
        .await?;
    assert_eq!(trial.looks(&task, 0).await?, None);
    Ok(())
}

/// Without checks of its own the project has nothing that could decide.
#[tokio::test]
async fn nothing_goes_on_without_a_passed_check_of_the_project() -> Result<()> {
    for (checks, ends, why) in [
        (&[][..], CheckState::Pass, "The project has no checks."),
        (&["tests"], CheckState::Fail, "Not every check passed."),
        (&["tests"], CheckState::Skipped, "Not every check passed."),
    ] {
        for at in [NOT_RUN, PASSED] {
            let mut trial = Trial::with(checks).await?;
            let task = trial.task(true, true, 0).await?;
            let (_, _, handed) = trial.starts().await?;
            trial.hands_in(&handed, "one", None).await?;
            trial.check(ends).await?;
            trial.is_sent(&task, "one").await?;
            trial.sees("sent one", at, 0).await?;
            trial.sees("sent one", at, QUIET).await?;
            assert_eq!(trial.looks(&task, 0).await?.as_deref(), Some(why));
            trial.nothing_starts().await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn what_ended_without_a_yes_or_a_no_is_the_owners() -> Result<()> {
    let (mut trial, task) = sent(3).await?;
    // Also beside one that did not run.
    let stopped = (0.0, ["", "e2e", "Linux"]);
    trial.sees("sent one", stopped, 0).await?;
    trial.waits("the look right after it began").await?;
    trial.sees("sent one", stopped, SETTLES).await?;
    let why = trial.looks(&task, 0).await?;
    let expected = "Checks of the pull request ended without a yes or a no: e2e.";
    assert_eq!(why.as_deref(), Some(expected));
    trial.nothing_starts().await
}

#[tokio::test]
async fn what_nobody_can_read_waits_and_then_asks() -> Result<()> {
    let too_long = "The checks of the pull request did not end, and Orchard waited three hours.";
    let unreadable = "Orchard cannot read the checks of the pull request, and waited three hours.";
    for (seen, why) in [
        (Some(RUNNING), too_long),
        (None, unreadable),
        // Whoever cannot see all of them does not say so by a number.
        (Some((f64::NAN, ["", "", ""])), unreadable),
    ] {
        let (mut trial, task) = sent(3).await?;
        trial.sees("sent one", PASSED, 0).await?;
        match seen {
            Some((running, names)) if running.is_nan() => {
                let mut less = kind();
                less.checks.as_mut().unwrap().running = "nobody_knows".into();
                trial
                    .sees_with("sent one", (0.0, names), QUIET, None, &less)
                    .await?;
            }
            Some(at) => trial.sees("sent one", at, QUIET).await?,
            None => {
                trial.now += QUIET;
                let id = trial.artifact().await?;
                let look = trial.store().begin_look("home", &id, trial.now).await?;
                let nobody = orchard_store::Seen::Unknown("Nobody answers.", None);
                (trial.store())
                    .keep_look("home", &id, look.unwrap(), &kind(), nobody, trial.now)
                    .await?;
            }
        }
        trial.waited(LONGEST - 1).await?;
        trial.waits(why).await?;
        trial.now += MINUTE;
        assert_eq!(trial.counts().await?, 0, "it only counts");
        assert_eq!(
            trial.counts().await?,
            1,
            "the page and the Lead hear of it once"
        );
        assert_eq!(trial.counts().await?, 0);
        assert_eq!(trial.looks(&task, 0).await?.as_deref(), Some(why));
        trial.nothing_starts().await?;
    }
    Ok(())
}

/// An artifact type that says nothing about checks, and one that nobody can read at all.
#[tokio::test]
async fn where_nothing_can_tell_the_owner_is_asked() -> Result<()> {
    let why = "Nothing tells Orchard how the checks of the pull request stand.";
    let (mut trial, task) = sent(0).await?;
    let mute = OfKind {
        checks: None,
        ..kind()
    };
    trial.sees_with("sent one", PASSED, 0, None, &mute).await?;
    assert_eq!(trial.looks(&task, 0).await?.as_deref(), Some(why));

    let (trial, task) = sent(0).await?;
    let gone = "UPDATE sendings SET artifact=NULL";
    sqlx::query(gone).execute(&trial.desk.raw).await?;
    trial.waits("the link can still come").await?;
    trial.waited(QUIET).await?;
    assert_eq!(trial.looks(&task, 0).await?.as_deref(), Some(why));

    // The owner takes it off the task before anybody read what the one that failed said.
    let (mut trial, task) = sent(3).await?;
    trial.sees("sent one", FAILED, MINUTE).await?;
    trial.waits("it goes back with its words").await?;
    let link = "SELECT id, number FROM artifact_links WHERE ended IS NULL";
    let (link, number): (String, i64) = sqlx::query_as(link).fetch_one(&trial.desk.raw).await?;
    done(
        (trial.store())
            .unlink(tap(), &link, number, trial.now)
            .await?,
    );
    assert_eq!(trial.looks(&task, 0).await?.as_deref(), Some(why));
    Ok(())
}

/// Such as one whose artifact type may not run any more.
#[tokio::test]
async fn one_that_failed_goes_back_also_if_nobody_ever_reads_its_words() -> Result<()> {
    let (mut trial, task) = sent(3).await?;
    trial.sees("sent one", FAILED, MINUTE).await?;
    trial.waited(LONGEST - 1).await?;
    trial.waits("its words can still come").await?;
    trial.now += MINUTE;
    trial.counts().await?;
    trial.waits("it failed just now").await?;
    trial.now += QUIET;
    trial.counts().await?;
    let (name, again, _) = trial.starts().await?;
    assert_eq!((&*name, again), ("Implement", true));
    let tries = trial.step(&task, 0).await?.tries.all;
    let orchard_core::tries::No::Checks(failed) = &tries[0].no else {
        panic!("{tries:?}");
    };
    assert_eq!(
        (&*failed[0].name, &*failed[0].output),
        ("unit of the pull request", "")
    );
    Ok(())
}

/// The computer slept, or Orchard was closed. What it read before that is no reason to ask.
#[tokio::test]
async fn only_the_time_in_which_orchard_could_look_counts() -> Result<()> {
    let night = 8 * 60 * MINUTE;
    let (mut trial, task) = sent(0).await?;
    // The last look before the night was older than the commit.
    trial.sees("another", PASSED, 0).await?;
    trial.counts().await?;
    trial.now += night;
    trial.counts().await?;
    trial.waits("nobody looked since").await?;
    trial.sees("sent one", RUNNING, 0).await?;
    trial.counts().await?;
    trial.now += night;
    trial.counts().await?;
    trial.waits("one ran in the evening").await?;
    trial.sees("sent one", PASSED, 0).await?;
    trial.waits("the first look finds that it ended").await?;
    trial.sees("sent one", PASSED, SETTLES).await?;
    assert_eq!(trial.looks(&task, 0).await?, None);

    // The next step has its result long after the commit was sent, and one look fails.
    trial.now += night;
    trial.does("Verify", "one").await?;
    let id = trial.artifact().await?;
    let look = trial.store().begin_look("home", &id, trial.now).await?;
    let nobody = orchard_store::Seen::Unknown("Nobody answers.", None);
    (trial.store())
        .keep_look("home", &id, look.unwrap(), &kind(), nobody, trial.now)
        .await?;
    trial.counts().await?;
    trial.waits("the next look can read it").await?;
    trial.sees("sent one", PASSED, MINUTE).await?;
    assert_eq!(trial.looks(&task, 1).await?, None);
    Ok(())
}

/// Nobody knew for a while whether the push arrived. What was read meanwhile is older than it, and the link
/// to a new one comes a moment later.
#[tokio::test]
async fn the_time_counts_from_when_the_commit_is_there() -> Result<()> {
    let made = "UPDATE sendings SET at=at-1200";
    for linked in [true, false] {
        let trial = &mut Trial::open().await?;
        let task = trial.task(true, true, 0).await?;
        trial.does("Implement", "one").await?;
        trial.waited(2 * QUIET).await?;
        trial.is_sent(&task, "one").await?;
        sqlx::query(made).execute(&trial.desk.raw).await?;
        if linked {
            trial.sees("an older one", PASSED, 0).await?;
        } else {
            let gone = "UPDATE sendings SET artifact=NULL";
            sqlx::query(gone).execute(&trial.desk.raw).await?;
        }
        trial.waits("it is there since now").await?;
        trial.counts().await?;
        trial.waits("and nobody looked since").await?;
        if linked {
            trial.sees("sent one", PASSED, MINUTE).await?;
            trial.sees("sent one", PASSED, SETTLES).await?;
            assert_eq!(trial.looks(&task, 0).await?, None);
        }
    }
    Ok(())
}

/// Without a try nobody asks what it said, so there is nothing to wait for. One that runs again after
/// that begins its own time.
#[tokio::test]
async fn one_that_failed_without_a_try_ends_the_wait() -> Result<()> {
    let (mut trial, _) = sent(0).await?;
    trial.sees("sent one", RUNNING, MINUTE).await?;
    trial.waited(LONGEST - MINUTE).await?;
    trial.sees("sent one", FAILED, MINUTE).await?;
    assert_eq!(trial.counts().await?, 1, "the owner has it now");
    let id = trial.artifact().await?;
    assert!(!trial.store().asks_why("home", &id).await?, "for nobody");
    trial.sees("sent one", RUNNING, MINUTE).await?;
    trial.counts().await?;
    trial.now += MINUTE;
    trial.counts().await?;
    trial.waits("it runs for two minutes").await
}

/// The owner has it, for whatever reason, and nobody takes it from them.
#[tokio::test]
async fn what_was_left_to_the_owner_does_not_go_back_by_itself() -> Result<()> {
    // They read it on the page, and the checks did not look yet.
    let (mut trial, _) = sent(3).await?;
    trial.sees("sent one", RUNNING, MINUTE).await?;
    trial.waited(LONGEST).await?;
    assert_eq!(trial.counts().await?, 1);
    let why = Some("no");
    (trial.sees_with("sent one", FAILED, MINUTE, why, &kind())).await?;
    trial.nothing_starts().await?;

    // The checks passed, and it changes what agents follow.
    let (mut trial, task) = sent(3).await?;
    trial.sees("sent one", PASSED, MINUTE).await?;
    trial.sees("sent one", PASSED, SETTLES).await?;
    let one = trial.store().results_for_checks("home").await?.remove(0);
    let touched = Touched {
        steering: vec!["AGENTS.md".into()],
        ..Touched::default()
    };
    let accepts = (trial.store()).accept_by_checks("home", &one, Some(&touched));
    assert!(!accepts.await?);
    trial.sees("sent one", RUNNING, MINUTE).await?;
    let step = trial.step(&task, 0).await?;
    assert_eq!(step.tries.next, orchard_core::tries::Next::Nothing);
    (trial.sees_with("sent one", FAILED, MINUTE, why, &kind())).await?;
    trial.nothing_starts().await?;

    // Without a reason it only waits for a yes, so one that fails late uses a try.
    let (mut trial, _) = sent(3).await?;
    trial.sees("sent one", PASSED, MINUTE).await?;
    trial.sees("sent one", PASSED, SETTLES).await?;
    trial.counts().await?;
    (trial.sees_with("sent one", FAILED, MINUTE, why, &kind())).await?;
    let (name, again, _) = trial.starts().await?;
    assert_eq!((&*name, again), ("Implement", true));

    // As long as a check of the project says no, nobody was asked, and it goes back.
    let trial = Trial::open().await?;
    let task = trial.task(true, true, 3).await?;
    let at = NeedsAt::Project(&trial.desk.project);
    let keeps = trial.store().always_needs_person(tap(), at, Action::Push);
    done(keeps.await?);
    let (_, _, handed) = trial.starts().await?;
    trial.hands_in(&handed, "one", None).await?;
    trial.counts().await?;
    trial.check(CheckState::Fail).await?;
    trial.counts().await?;
    let step = trial.step(&task, 0).await?;
    assert!(matches!(
        step.tries.next,
        orchard_core::tries::Next::Again(_)
    ));
    Ok(())
}

/// A check of the project fails while the first draft is on its way, so the repair waits for that one.
#[tokio::test]
async fn a_repair_waits_for_the_draft_before_it() -> Result<()> {
    // Orchard is at it, goes on with it by itself, or did that already and only looks for it.
    for (is_unsure, tried) in [(false, 1), (true, 1), (true, 2)] {
        let mut trial = Trial::open().await?;
        let task = trial.task(true, true, 3).await?;
        let (_, _, handed) = trial.starts().await?;
        trial.hands_in(&handed, "one", None).await?;
        let id = trial.sends(&task, "one").await?;
        if is_unsure {
            let half = SendingState::Half {
                why: "Nobody answered.".into(),
                seen: String::new(),
            };
            let there = There {
                branch: Some(true),
                request: None,
            };
            trial.store().sent("home", (&id, 1), &half, there).await?;
        }
        let tries = async |trial: &Trial, tries: i64| {
            let set = sqlx::query("UPDATE sendings SET tries=?").bind(tries);
            set.execute(&trial.desk.raw).await
        };
        tries(&trial, tried).await?;
        trial.check(CheckState::Fail).await?;
        trial.does("Implement", "two").await?;
        trial.counts().await?;
        trial.waits("it goes there after the first one").await?;
        tries(&trial, 1).await?;
        trial.arrives(&id).await?;
        trial.waits("it is due now").await?;
        trial.is_sent(&task, "two").await?;
        trial.counts().await?;
        // GitHub still shows the one before.
        trial.sees("sent one", FAILED, 0).await?;
        let of = trial.artifact().await?;
        assert!(!trial.store().asks_why("home", &of).await?, "it is over");
        let why = Some("no");
        (trial.sees_with("sent two", FAILED, MINUTE, why, &kind())).await?;
        let (name, again, _) = trial.starts().await?;
        assert_eq!((&*name, again), ("Implement", true));
    }
    Ok(())
}

/// Nobody waits for a dropped task, and nobody looks at its pull request.
#[tokio::test]
async fn a_dropped_task_counts_no_time() -> Result<()> {
    let (mut trial, task) = sent(0).await?;
    trial.sees("sent one", RUNNING, 0).await?;
    trial.waited(LONGEST - MINUTE).await?;
    trial.desk.drop(&task).await?;
    trial.now += 2 * MINUTE;
    trial.counts().await?;
    let waited = "SELECT waited FROM request_waits";
    let waited: i64 = sqlx::query_scalar(waited)
        .fetch_one(&trial.desk.raw)
        .await?;
    assert_eq!(waited, LONGEST - MINUTE);
    Ok(())
}

/// The project lets its Lead accept the first step, and the yes with the tries counts them all the same.
#[tokio::test]
async fn the_lead_accepts_nothing_past_them() -> Result<()> {
    let failed = "Checks of the pull request failed: unit.";
    let waits = "Orchard still waits for the checks of the pull request.";
    for (first, then, ended, because, after) in [
        (FAILED, FAILED, false, failed, None),
        (PASSED, FAILED, false, failed, None),
        (PASSED, RUNNING, false, waits, None),
        (NOT_RUN, NOT_RUN, false, "", None),
        // A yes that ended waits for nothing, and a no stays one.
        (NOT_RUN, FAILED, true, failed, None),
        (NOT_RUN, NOT_RUN, true, "", None),
        (NOT_RUN, NOT_RUN, false, "", Some(FAILED)),
        (NOT_RUN, NOT_RUN, false, "", Some((0.0, ["", "Linux", ""]))),
        (NOT_RUN, NOT_RUN, false, "", Some(PASSED)),
    ] {
        let mut trial = Trial::open().await?;
        trial.lead_accepts().await?;
        // Each try that is left could take it from the owner again.
        let tries = if then == RUNNING { 3 } else { 0 };
        let task = trial.task(true, true, tries).await?;
        // The Lead gets only what the owner started with a tap of their own.
        let phase = trial.step(&task, 0).await?.id;
        let Order { policy, reach, .. } = order();
        let sees = Order {
            pause: trial.desk.sees(&task).await?,
            plan: trial.desk.plan(&task).await?.version,
            ..order()
        };
        let started = (trial.store()).start(tap(), &phase, "base", &[], &[], sees);
        let handed = done(started.await?);
        trial.store().runs_for(&handed.worker, tap().owner).await?;
        trial.store().lease(&handed.worker, policy).await?;
        trial.hands_in(&handed, "one", None).await?;
        trial.check(CheckState::Pass).await?;
        let new = async |trial: &Trial| {
            let project = &trial.desk.project;
            trial.store().results_to_offer("home", project).await
        };
        assert_eq!(new(&trial).await?, [], "its draft is not there");
        trial.is_sent(&task, "one").await?;
        trial.sees("sent one", RUNNING, 0).await?;
        assert_eq!(new(&trial).await?, [], "one still runs");
        if ended {
            let ends = "UPDATE beforehand SET ended='account'";
            sqlx::query(ends).execute(&trial.desk.raw).await?;
            assert_eq!(new(&trial).await?.len(), 1, "nothing counts how long");
        }
        trial.sees("sent one", first, MINUTE).await?;
        trial.sees("sent one", first, QUIET).await?;
        let one = new(&trial).await?.remove(0);
        let nothing = Touched::default();
        // One ran again between the list and the offer.
        trial.sees("sent one", RUNNING, MINUTE).await?;
        if !ended {
            let early = (trial.store()).offer_result("home", &one, Some(&nothing), policy);
            assert!(!early.await?);
            let offer = trial.store().result_offer("home", &one.result).await?;
            assert!(offer.is_none(), "it still comes");
        }
        trial.sees("sent one", first, MINUTE).await?;
        trial.sees("sent one", first, QUIET).await?;
        let given = trial
            .store()
            .offer_result("home", &one, Some(&nothing), policy);
        assert_eq!(given.await?, first != FAILED);
        if first == FAILED {
            let offer = trial.store().result_offer("home", &one.result).await?;
            assert_eq!(offer.unwrap().because, failed);
            continue;
        }
        let project = &trial.desk.project;
        let lead = trial
            .store()
            .start_lead("home", project, "notes", policy, reach);
        let LeadStarted::New(lead) = lead.await? else {
            panic!("no Lead")
        };
        trial.store().lease(&lead.worker, policy).await?;
        // One can run again while the Lead reads, and fail.
        trial.sees("sent one", then, MINUTE).await?;
        let yes = (trial.store()).accept_as_lead(&lead.worker, &one.result, "Good.", policy);
        let answer = yes.await?;
        if !because.is_empty() {
            assert_eq!(answer, LeadAnswer::OwnerHasIt(because.into()));
            let why = Some("no");
            (trial.sees_with("sent one", FAILED, MINUTE, why, &kind())).await?;
            trial.nothing_starts().await?;
        } else {
            assert_eq!(answer, LeadAnswer::Done);
            let decided = trial.step(&task, 0).await?.result.unwrap().decision;
            assert_eq!(decided.unwrap().not_run.as_deref(), Some("Linux"));
            if let Some(late) = after {
                assert_eq!(trial.store().to_start("home").await?.len(), 1);
                let mut last = 0;
                trial.desk.news(&mut last).await?;
                trial.sees("sent one", RUNNING, MINUTE).await?;
                trial.nothing_starts().await?;
                trial.counts().await?;
                trial.sees("sent one", late, MINUTE).await?;
                trial.sees("sent one", late, SETTLES).await?;
                trial.desk.restart().await?;
                trial.sees("sent one", late, SETTLES).await?;
                trial.counts().await?;
                assert_eq!(trial.step(&task, 0).await?.status, Status::Done);
                if late == PASSED {
                    assert_eq!(trial.store().to_start("home").await?.len(), 1);
                } else {
                    let why = if late == FAILED {
                        "unit failed after Implement was accepted."
                    } else {
                        "Linux stopped after Implement was accepted."
                    };
                    trial.nothing_starts().await?;
                    let messages = trial.desk.news(&mut last).await?;
                    assert_eq!(
                        messages.iter().filter(|s| s.as_str() == why).count(),
                        1,
                        "{messages:?}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_commit_that_is_not_there_asks_the_owner() -> Result<()> {
    // Somebody put another one on top.
    let (mut trial, task) = sent(0).await?;
    trial.counts().await?;
    trial.sees("somebody else's", PASSED, MINUTE).await?;
    trial.waits("the look can be older than the push").await?;
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM request_checks")
        .fetch_one(&trial.desk.raw)
        .await?;
    assert_eq!(kept, 0, "nothing here is about a commit of somebody else");
    trial.sees("somebody else's", PASSED, QUIET).await?;
    assert_eq!(trial.looks(&task, 0).await?.as_deref(), Some(NOT_SENT));

    // Pushing needs a person here.
    let trial = Trial::open().await?;
    let task = trial.task(true, true, 0).await?;
    let at = NeedsAt::Project(&trial.desk.project);
    let keeps = trial.store().always_needs_person(tap(), at, Action::Push);
    done(keeps.await?);
    trial.does("Implement", "one").await?;
    assert_eq!(trial.looks(&task, 0).await?.as_deref(), Some(NOT_SENT));
    Ok(())
}

#[tokio::test]
async fn a_failed_one_goes_back_with_what_it_said_and_uses_a_try() -> Result<()> {
    let (mut trial, task) = sent(3).await?;
    let id = trial.artifact().await?;
    let asks = async |trial: &Trial| trial.store().asks_why("home", &id).await;
    for n in 1..=3 {
        let files = ["", "one", "two", "three"][n];
        let commit = format!("sent {files}");
        // One repair answers all of them.
        trial.sees(&commit, (1.0, ["unit", "", ""]), MINUTE).await?;
        trial.waits("another one still runs").await?;
        assert!(!asks(&trial).await?);
        trial.sees(&commit, FAILED, MINUTE).await?;
        trial.waits("nobody read what it said").await?;
        assert!(asks(&trial).await?);
        let says = format!("Case {}", ["", "night", "noon", "dawn"][n]);
        trial
            .sees_with(&commit, FAILED, MINUTE, Some(&says), &kind())
            .await?;
        assert!(!asks(&trial).await?, "once");
        trial.sees(&commit, FAILED, MINUTE).await?;
        let (name, again, handed) = trial.starts().await?;
        assert_eq!((&*name, again), ("Implement", true));
        let tries = trial.step(&task, 0).await?.tries;
        assert_eq!(tries.used, n as i64);
        let orchard_core::tries::No::Checks(failed) = &tries.all.last().unwrap().no else {
            panic!("{tries:?}");
        };
        let failed: Vec<_> = failed
            .iter()
            .map(|one| (&*one.name, &*one.output))
            .collect();
        assert_eq!(failed, [("unit of the pull request", &*says)]);
        // The project's own check passes each time.
        let next = ["", "two", "three", "four"][n];
        trial.hands_in(&handed, next, None).await?;
        trial.check(CheckState::Pass).await?;
        trial.waits("nothing of it is at its place").await?;
        trial.is_sent(&task, next).await?;
        // What the last commit came to says nothing about this one.
        trial.waits("nobody looked at the repair").await?;
    }
    trial.sees("sent four", FAILED, MINUTE).await?;
    let why = trial.looks(&task, 0).await?;
    assert_eq!(
        why.as_deref(),
        Some("Checks of the pull request failed: unit.")
    );
    trial.nothing_starts().await
}

/// The project's own no goes back at once, whatever the place still does.
#[tokio::test]
async fn a_no_of_the_project_does_not_wait_for_the_place() -> Result<()> {
    let trial = Trial::open().await?;
    trial.task(true, true, 3).await?;
    let (_, _, handed) = trial.starts().await?;
    trial.hands_in(&handed, "one", None).await?;
    trial.check(CheckState::Fail).await?;
    let (name, again, _) = trial.starts().await?;
    assert_eq!((&*name, again), ("Implement", true));
    Ok(())
}

#[tokio::test]
async fn data_from_before_has_a_yes_that_does_not_count_them() -> Result<()> {
    let mut trial = Trial::open().await?;
    let task = trial.task(true, true, 0).await?;
    // SQLite takes away no column that a view or a trigger reads. The next Orchard makes all of them anew.
    let readers: String = sqlx::query_scalar(
        "SELECT group_concat('DROP '||type||' '||name||';', ' ') FROM sqlite_master
        WHERE type IN ('view','trigger')",
    )
    .fetch_one(&trial.desk.raw)
    .await?;
    let before = format!(
        "{readers} DROP TABLE request_checks; ALTER TABLE beforehand DROP COLUMN request_checks; ALTER TABLE beforehand DROP COLUMN request_stop;
        DROP TABLE request_waits; ALTER TABLE result_decisions DROP COLUMN not_run; PRAGMA user_version = {};",
        orchard_store::VERSION - 1
    );
    sqlx::raw_sql(&before).execute(&trial.desk.raw).await?;
    trial.desk.restart().await?;
    trial.does("Implement", "one").await?;
    assert_eq!(trial.looks(&task, 0).await?, None, "as that yes says");
    Ok(())
}

#[tokio::test]
async fn accepting_or_retrying_by_request_checks_waits_for_the_place() -> Result<()> {
    for passed in [true, false] {
        let (mut trial, task) = sent(2).await?;
        let set = |moved: bool| {
            sqlx::query("UPDATE artifacts SET place_before=?").bind(moved.then_some("tide/old"))
        };
        let of = if passed {
            trial.sees("sent one", PASSED, MINUTE).await?;
            trial.sees("sent one", PASSED, SETTLES).await?;
            Some(trial.store().results_for_checks("home").await?.remove(0))
        } else {
            trial
                .sees_with("sent one", FAILED, MINUTE, Some("the test"), &kind())
                .await?;
            None
        };
        set(true).execute(&trial.desk.raw).await?;
        let checks = trial
            .store()
            .checks_after_move("home", &trial.artifact().await?)
            .await?;
        assert_eq!(checks.len(), 1);
        assert!(checks[0].2 && checks[0].3);
        assert_eq!(
            trial.step(&task, 0).await?.request_place_rest,
            Some("Confirm where it is first.")
        );
        if let Some(ref of) = of {
            assert!(
                !trial
                    .store()
                    .accept_by_checks("home", of, Some(&Touched::default()))
                    .await?
            );
        }
        trial.waits("the owner has not confirmed the place").await?;
        set(false).execute(&trial.desk.raw).await?;
        if passed {
            assert_eq!(trial.looks(&task, 0).await?, None);
        } else {
            let (_, again, repair) = trial.starts().await?;
            assert!(again);
            trial.hands_in(&repair, "two", None).await?;
            trial.check(CheckState::Pass).await?;
            set(true).execute(&trial.desk.raw).await?;
            trial.waits("the draft cannot be updated yet").await?;
            assert!(trial.store().to_create("home").await?.is_empty());
            set(false).execute(&trial.desk.raw).await?;
            trial.is_sent(&task, "two").await?;
        }
    }
    Ok(())
}
