// Guards rights, data: when the checks may accept a step in place of the owner, also in data of an older version
// Runs with: rights, start, data
// In Orchard: yes
//! The owner lets the checks accept a step with “Approve and start”. Each way around the owner that
//! decision 012 names is tried here in the store. What the Host does beside it stands in
//! `nobody-taps-between.rs`.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;

use desk::{Desk, done, order, tap};
use orchard_core::{
    accept::{CHECKS_ACCEPT, Need, Who},
    needs_person::Action,
    phase::Status,
    question::Kind,
    review::Word,
    touched::Touched,
};
use orchard_store::{
    Accepts, Asked, Asking, ByItself, CheckLook, CheckOn, CheckState, Choice, Decide, Ending,
    Finished, Handed, LeadStarted, NeedsAt, NewPhase, NewProject, NewTask, Order, PhaseSummary,
    Receiver, ResultView, Running, Saving, SeenSetting, SetNow, SetPhase, SetWhoAccepts, Settings,
    StartsByItself, Store, ToAccept, Undoes, Verdict, Wording,
};
use sqlx::{ConnectOptions, Result, sqlite::SqliteConnectOptions};

const DESIGN: &str = "# Louder\n\n## Money\n\n## Release\n";
const PAID: &str = "# Louder\n\n## Money\n\nIt costs more.\n";
const STEPPED_IN: &str =
    "You opened this step or one before it again, asked for changes, or wrote about its result.";
const BUILD: usize = 0;
const VERIFY: usize = 1;
const REVIEW: usize = 2;
const ALL: [usize; 3] = [BUILD, VERIFY, REVIEW];

/// A desk whose project has one check.
struct Trial(Desk);

fn nothing() -> Touched {
    Touched::default()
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
        Ok(Self(desk))
    }

    fn store(&self) -> &Store {
        &self.0.store
    }

    async fn task(&self, design: &str) -> Result<String> {
        self.task_of("{}", design).await
    }

    /// One whose workflow has this text.
    async fn task_of(&self, snapshot: &str, design: &str) -> Result<String> {
        self.approved(snapshot, None, design).await
    }

    async fn approved(&self, snapshot: &str, brief: Option<&str>, design: &str) -> Result<String> {
        let phase = |name, read_only, review| NewPhase {
            name,
            purpose: "",
            proof: "",
            read_only,
            review,
            part_of: None,
            shares_agent: false,
            parallel: false,
            designs: false,
            skills: &[],
        };
        let mut phases = vec![
            phase("Implement", false, false),
            phase("Verify", true, false),
            phase("Review", true, true),
        ];
        if brief.is_some() {
            phases.insert(
                0,
                NewPhase {
                    designs: true,
                    part_of: Some("Design"),
                    ..phase("Design", true, false)
                },
            );
        }
        let task = NewTask {
            project: &self.0.project,
            title: "Louder",
            outcome: "",
            design: brief.unwrap_or(design),
            workflow: "feature",
            snapshot,
            phases: &phases,
            initiative: None,
            optional: &[],
            advice: &[],
        };
        let task = done(self.store().create_task(tap(), task, None).await?);
        if brief.is_some() {
            let plan = self.0.plan(&task).await?.version;
            let yes = orchard_store::AcceptBrief {
                limits: None,
                revision: 1,
                text: None,
                newest: 1,
                accepted: 0,
                plan,
                closes: &[],
                stops: &[],
                undoes: &[],
                starts: None,
            };
            done(self.store().accept_brief(tap(), &task, yes).await?);
            let revision = done(
                self.store()
                    .revise_design(tap(), &task, design, 1, 1)
                    .await?,
            );
            // They approve the earlier design even after accepting another brief.
            let newest = done(
                self.store()
                    .revise(tap(), &task, "Another brief", revision)
                    .await?,
            );
            let later = orchard_store::AcceptBrief {
                revision: newest,
                newest,
                accepted: 1,
                ..yes
            };
            done(self.store().accept_brief(tap(), &task, later).await?);
            let approval = orchard_store::Approve {
                changes: orchard_store::ChangesShown::default(),
                revision,
                newest,
                publication: 0,
                plan,
                accepted: 2,
                closes: &[],
                stops: &[],
                outdates: &[],
                left_out: None,
                review: None,
                starts: None,
                drafts: None,
                optional: &[],
                rollouts: &[],
            };
            done(self.store().approve(tap(), &task, approval).await?);
        } else {
            self.0.approve(&task).await?;
        }
        Ok(task)
    }

    /// The owner's yes to these phases.
    async fn yes(&self, task: &str, phases: &[usize], checks: bool, tries: i64) -> Result<i64> {
        let all = self.0.phases(task).await?;
        let phases: Vec<_> = phases
            .iter()
            .map(|at| (all[*at].0.clone(), all[*at].2))
            .collect();
        let from = self.0.starts_from().await?;
        let plan = self.0.plan(task).await?;
        let current: String = sqlx::query_scalar("SELECT list FROM checks_of WHERE task=?")
            .bind(task)
            .fetch_one(&self.0.raw)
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
                pause: self.0.sees(task).await?,
                keep: false,
                starts_from: &from,
                tries,
                checks_accept: checks.then_some(&shown),
                request_checks: false,
            },
            publication: 1,
            newest: self
                .store()
                .task("home", task)
                .await?
                .unwrap()
                .revisions
                .last()
                .unwrap()
                .number,
            plan: plan.version,
        };
        if checks {
            let other = [("tests".to_string(), vec!["different".to_string()]).into()];
            let stale = StartsByItself {
                starts: ByItself {
                    checks_accept: Some(&other),
                    ..starts.starts
                },
                ..starts
            };
            let result = self.store().start_by_itself(tap(), task, stale).await?;
            assert!(matches!(
                result,
                orchard_store::Tapped::Refused(orchard_store::Refusal::Outdated)
            ));
        }
        Ok(done(
            self.store().start_by_itself(tap(), task, starts).await?,
        ))
    }

    /// The only thing that may start by itself now does, on what the step before left.
    async fn starts(&self) -> Result<(String, Handed)> {
        let mut all = self.store().to_start("home").await?;
        assert_eq!(all.len(), 1, "one starts");
        let one = all.remove(0);
        let (name, base): (String, Option<String>) = sqlx::query_as(
            "SELECT p.name, f.base FROM phases p JOIN phase_facts f ON f.space=p.space AND f.phase=p.id
            WHERE p.id=?",
        )
        .bind(&one.phase)
        .fetch_one(&self.0.raw)
        .await?;
        let order = Order {
            plan: self.0.plan(&one.task).await?.version,
            ..order()
        };
        let base = base.as_deref().unwrap_or("base");
        let handed =
            (self.store()).start_approved("home", &one.phase, base, order, Some(tap().owner));
        let handed = handed.await?.expect("it may start");
        self.store().runs_for(&handed.worker, tap().owner).await?;
        self.store().lease(&handed.worker, order.policy).await?;
        Ok((name, handed))
    }

    async fn hands_in(
        &self,
        handed: &Handed,
        files: &str,
        gaps: &[&str],
        word: Option<Word>,
    ) -> Result<String> {
        let gaps: Vec<_> = gaps.iter().map(|gap| (*gap).to_owned()).collect();
        let after = (self.store().latest_save("home", &handed.worker.phase)).await?;
        let saving = Saving {
            after: after.map_or(0, |(number, _)| number),
            files,
            note: "",
            handled: &[],
        };
        let finished = (self.store()).finish(&handed.worker, saving, "Done", &gaps, word);
        let Finished::Proposed(result) = finished.await? else {
            panic!("no result")
        };
        self.store().confirm_stopped(&handed.worker).await?;
        Ok(result)
    }

    /// Each check that waits ends like this.
    async fn check(&self, state: CheckState) -> Result<()> {
        let store = self.store();
        while let Some(next) = store.next_check("home", &self.0.project).await? {
            let on = CheckOn {
                space: "home",
                project: &self.0.project,
                commit: &next.commit,
                name: &next.name,
            };
            let attempt = store.start_check(on, &next.phase).await?.unwrap();
            store.end_check(on, attempt, state, "").await?;
        }
        Ok(())
    }

    /// Implement of a new task with this yes leaves a result, and its checks have not run.
    async fn built(&self, design: &str, checks: bool) -> Result<(String, String)> {
        let task = self.task(design).await?;
        self.yes(&task, &ALL, checks, 0).await?;
        let (_, handed) = self.starts().await?;
        let result = self.hands_in(&handed, &task, &[], None).await?;
        Ok((task, result))
    }

    async fn found(&self) -> Result<Vec<ToAccept>> {
        self.store().results_for_checks("home").await
    }

    /// The only one that waits for a look.
    async fn one(&self) -> Result<ToAccept> {
        let mut all = self.found().await?;
        assert_eq!(all.len(), 1);
        Ok(all.remove(0))
    }

    async fn look(&self, one: &ToAccept, touched: &Touched) -> Result<bool> {
        let accepted = (self.store()).accept_by_checks("home", one, Some(touched));
        accepted.await
    }

    /// Orchard looks, and gives the result to the owner for this reason. That is over then.
    async fn owner_has(&self, result: &str, touched: &Touched, why: &str) -> Result<()> {
        let one = self.one().await?;
        assert_eq!(one.result, result);
        // Only the latest one of each task is kept.
        let changes = "SELECT max(seq) FROM changes";
        let before: i64 = sqlx::query_scalar(changes).fetch_one(&self.0.raw).await?;
        assert!(!self.look(&one, touched).await?, "{why}");
        let after: i64 = sqlx::query_scalar(changes).fetch_one(&self.0.raw).await?;
        assert!(after > before, "an open page hears of it");
        assert_eq!(self.found().await?, [], "once");
        assert!(!self.look(&one, touched).await?, "not even again");
        let mut phases = self.phases_of(result).await?.into_iter();
        let phase = phases.find(|one| one.result.as_ref().is_some_and(|one| one.id == result));
        assert!(!phase.unwrap().checks_first, "it is the owner's now");
        let looked = self.view(result).await?.looked.expect("it was looked at");
        assert_eq!(looked.because.as_deref(), Some(why));
        assert_eq!(
            looked.tests,
            [touched.checks.clone(), touched.others.clone()].concat()
        );
        self.stays_open(result).await
    }

    async fn stays_open(&self, result: &str) -> Result<()> {
        assert_eq!(self.view(result).await?.decision, None);
        assert!(self.0.start_approved().await?.is_empty(), "nothing goes on");
        Ok(())
    }

    async fn view(&self, result: &str) -> Result<ResultView> {
        let phases = self.phases_of(result).await?.into_iter();
        let mut results = phases.filter_map(|one| one.result);
        Ok(results.find(|one| one.id == result).unwrap())
    }

    /// The steps of the task that this result belongs to.
    async fn phases_of(&self, result: &str) -> Result<Vec<PhaseSummary>> {
        let task: String = sqlx::query_scalar(
            "SELECT p.task FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE r.id=?",
        )
        .bind(result)
        .fetch_one(&self.0.raw)
        .await?;
        Ok(self
            .store()
            .task("home", &task)
            .await?
            .unwrap()
            .summary
            .phases)
    }

    async fn status(&self, task: &str, at: usize) -> Result<Status> {
        Ok(self.0.phases(task).await?[at].1)
    }

    async fn checks_first(&self, task: &str, at: usize) -> Result<bool> {
        let view = self.store().task("home", task).await?.unwrap();
        Ok(view.summary.phases[at].checks_first)
    }

    async fn decide(&self, result: &str, verdict: Verdict) -> Result<()> {
        let commit: String = sqlx::query_scalar("SELECT files FROM results WHERE id=?")
            .bind(result)
            .fetch_one(&self.0.raw)
            .await?;
        let checks = self
            .view(result)
            .await?
            .checks_now(&self.0, &commit)
            .await?;
        let decide = Decide {
            touched: None,
            result,
            commit: &commit,
            publication: 1,
            checks: &checks,
            verdict,
            note: "Because",
        };
        done(self.store().decide(tap(), decide).await?);
        Ok(())
    }

    /// The owner says who accepts Implement, for this workflow.
    async fn sets(&self, who: Who, was: Option<SeenSetting>) -> Result<()> {
        self.sets_for(who, was, false).await
    }

    async fn sets_for(&self, who: Who, was: Option<SeenSetting>, designs: bool) -> Result<()> {
        let phase = |name: &str, is_review, who| SetPhase {
            read_only: name != "Implement",
            is_review,
            designs: false,
            accepts: Accepts {
                phase: name.into(),
                who,
                needs: match who {
                    Who::Owner => vec![],
                    Who::LeadWhenSure => vec![Need::ChecksPassed],
                },
            },
        };
        let mut phases = vec![
            phase("Implement", false, who),
            phase("Verify", false, Who::Owner),
            phase("Review", true, Who::Owner),
        ];
        if designs {
            phases.insert(
                0,
                SetPhase {
                    designs: true,
                    ..phase("Design", false, Who::Owner)
                },
            );
        }
        let set = SetWhoAccepts {
            fingerprint: "shown",
            workflow: "engineering/change",
            snapshot: "{}",
            phases: &phases,
            lead: (who == Who::LeadWhenSure).then_some("codex"),
        };
        let set = (self.store()).set_who_accepts(tap(), &self.0.project, set, was);
        assert!(matches!(done(set.await?), SetNow::Set(_)));
        Ok(())
    }

    async fn pause(&self, on: bool) -> Result<()> {
        let mut projects = self.store().projects("home").await?.into_iter();
        let project = &self.0.project;
        let pause = projects.find(|one| one.id == *project).unwrap().pause;
        if on {
            let now = (self.store()).pause(tap(), project, pause.number, Running::MayFinish);
            done(now.await?);
        } else {
            let starts = self.store().starts_when_it_goes_on("home", project).await?;
            let shown: Vec<_> = starts
                .into_iter()
                .map(|one| (one.phase, one.approval))
                .collect();
            done((self.store().go_on(tap(), project, pause.open(), &shown)).await?);
        }
        Ok(())
    }
}

trait ChecksNow {
    async fn checks_now(&self, desk: &Desk, commit: &str)
    -> Result<Vec<(String, CheckState, i64)>>;
}

impl ChecksNow for ResultView {
    /// As a page shows them beside this result.
    async fn checks_now(
        &self,
        desk: &Desk,
        commit: &str,
    ) -> Result<Vec<(String, CheckState, i64)>> {
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT s.name, s.state, s.attempt FROM check_states s
            JOIN results r ON r.space=s.space AND r.phase=s.phase WHERE r.id=? AND r.files=?",
        )
        .bind(&self.id)
        .bind(commit)
        .fetch_all(&desk.raw)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(name, state, attempt)| (name, CheckState::named(&state), attempt))
            .collect())
    }
}

const ACCEPT: Verdict = Verdict::Accept {
    despite_checks: false,
};

/// The owner says yes once, and has the review as the only thing to decide.
#[tokio::test]
async fn a_step_that_passed_leads_to_the_next_one_and_the_review_to_the_owner() -> Result<()> {
    let trial = Trial::open().await?;
    let task = trial.task(DESIGN).await?;
    let yes = trial.yes(&task, &ALL, true, 0).await?;
    let says = |plan: orchard_store::PlanView| plan.starts.unwrap().says;
    assert!(says(trial.0.plan(&task).await?).contains(CHECKS_ACCEPT));
    let mut seen = 0;
    trial.0.news(&mut seen).await?;

    for (at, name) in [(BUILD, "Implement"), (VERIFY, "Verify")] {
        let (started, handed) = trial.starts().await?;
        assert_eq!(started, name);
        let result = trial.hands_in(&handed, &task, &[], None).await?;
        if at == BUILD {
            // Nobody asks the owner while the check runs, and nothing is accepted before it ended.
            assert_eq!(trial.found().await?, []);
            assert!(trial.checks_first(&task, at).await?);
            trial.check(CheckState::Pass).await?;
        }
        let one = trial.one().await?;
        assert_eq!((&one.result, one.beforehand), (&result, yes));
        let touched = Touched {
            others: vec!["tests/loud.rs".into()],
            ..nothing()
        };
        assert!(trial.look(&one, &touched).await?);
        // The same once more, such as after an answer that nobody got.
        assert!(!trial.look(&one, &touched).await?);
        assert_eq!(trial.status(&task, at).await?, Status::Done);
        let view = trial.view(&result).await?;
        let decision = view.decision.unwrap();
        assert!(decision.accepted && decision.by_checks && !decision.despite_checks);
        assert_eq!((&*decision.by, decision.lead_said), ("orchard", None));
        assert_eq!(decision.rested_on.unwrap().checks.len(), 1);
        let looked = CheckLook {
            incomplete: false,
            uncertain: false,
            because: None,
            tests: vec!["tests/loud.rs".into()],
        };
        assert_eq!(view.looked, Some(looked));
        let news = trial.0.news(&mut seen).await?;
        let says = format!("Every check passed, so Orchard accepted {name} of “Louder”.");
        assert_eq!(
            news.iter().filter(|one| **one == says).count(),
            1,
            "{news:?}"
        );
    }
    let kept: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT role, permission, beforehand FROM result_decisions ORDER BY turn")
            .fetch_all(&trial.0.raw)
            .await?;
    let own = ("checks".to_owned(), "beforehand".to_owned(), yes);
    assert_eq!(kept, [own.clone(), own]);

    // Whatever the reviewer says, its word is not the owner's.
    let (name, handed) = trial.starts().await?;
    assert_eq!(name, "Review");
    let review = trial
        .hands_in(&handed, &task, &[], Some(Word::Clear))
        .await?;
    trial.check(CheckState::Pass).await?;
    assert_eq!(trial.found().await?, []);
    assert!(!trial.checks_first(&task, REVIEW).await?);
    assert_eq!(trial.view(&review).await?.looked, None);
    trial.decide(&review, ACCEPT).await?;
    assert_eq!(trial.status(&task, REVIEW).await?, Status::Done);
    Ok(())
}

#[tokio::test]
async fn the_next_change_never_lets_checks_accept_the_last_step() -> Result<()> {
    for stacked in [false, true] {
        next_change(stacked).await?;
    }
    Ok(())
}

async fn next_change(stacked: bool) -> Result<()> {
    let trial = Trial::open().await?;
    let task = trial.task(DESIGN).await?;
    trial.0.another_change(&task).await?;
    if stacked {
        sqlx::query("UPDATE lines SET stands_on=?1||'-1' WHERE id=?1||'-2'")
            .bind(&task)
            .execute(&trial.0.raw)
            .await?;
    }
    sqlx::query("UPDATE phases SET review=0 WHERE task=?")
        .bind(&task)
        .execute(&trial.0.raw)
        .await?;
    trial.yes(&task, &[0, 1, 2, 3], true, 0).await?;
    let page = trial.store().task("home", &task).await?.unwrap();
    let phases = &page.summary.phases;
    assert_eq!(
        page.checks_under,
        [phases[0].id.clone(), phases[1].id.clone()]
    );
    for at in ALL {
        let (_, handed) = trial.starts().await?;
        let result = trial.hands_in(&handed, &task, &[], None).await?;
        if at == BUILD {
            trial.check(CheckState::Pass).await?;
        }
        if at == REVIEW {
            assert!(trial.found().await?.is_empty());
            assert!(!trial.checks_first(&task, at).await?);
            assert_eq!(trial.view(&result).await?.decision, None);
            if stacked {
                assert!(trial.store().to_start("home").await?.is_empty());
                trial.decide(&result, ACCEPT).await?;
            }
            let ready = trial.store().to_start("home").await?;
            assert_eq!(ready.len(), 1);
            assert_eq!(ready[0].phase, phases[3].id);
        } else {
            assert!(trial.look(&trial.one().await?, &nothing()).await?);
        }
    }
    Ok(())
}

/// A yes that does not say so, such as each one from before, leaves every step to the owner. So does a
/// step after which nothing starts by the same yes, because it is the last one or the next one asks.
#[tokio::test]
async fn without_that_yes_and_at_its_last_step_the_owner_accepts() -> Result<()> {
    let trial = Trial::open().await?;
    for (phases, checks) in [
        (&ALL[..], false),
        (&[BUILD][..], true),
        (&[BUILD, REVIEW][..], true),
    ] {
        let task = trial.task(DESIGN).await?;
        trial.yes(&task, phases, checks, 0).await?;
        let (_, handed) = trial.starts().await?;
        let result = trial.hands_in(&handed, &task, &[], None).await?;
        assert!(!trial.checks_first(&task, BUILD).await?);
        trial.check(CheckState::Pass).await?;
        assert_eq!(trial.found().await?, [], "{phases:?} {checks}");
        assert_eq!(trial.view(&result).await?.looked, None);
        trial.stays_open(&result).await?;
    }
    // The owner started this one with a tap of its own, so the yes is not about it.
    let task = trial.task(DESIGN).await?;
    trial.yes(&task, &[VERIFY, REVIEW], true, 0).await?;
    let handed = done(trial.0.start_from(&task, BUILD, "base").await?);
    trial.store().lease(&handed.worker, order().policy).await?;
    let result = trial.hands_in(&handed, &task, &[], None).await?;
    assert!(!trial.checks_first(&task, BUILD).await?);
    trial.check(CheckState::Pass).await?;
    assert_eq!(trial.found().await?, []);
    trial.stays_open(&result).await
}

/// Each sign alone gives the step to the owner, and says why.
#[tokio::test]
async fn a_doubt_gives_the_step_to_the_owner() -> Result<()> {
    let trial = Trial::open().await?;
    for (touched, why) in [
        (
            nothing().with_modes(vec!["sample.py".into()], vec![], vec![]),
            "This change touches a file that can be run: sample.py.",
        ),
        (
            nothing().with_modes(vec![], vec!["entry".into()], vec![]),
            "This change touches a link to another file: entry.",
        ),
        (
            nothing().with_modes(vec![], vec![], vec!["other".into()]),
            "This change touches a submodule: other.",
        ),
        (
            Touched {
                steering: vec!["AGENTS.md".into()],
                ..nothing()
            },
            "The change touches files that agents follow: AGENTS.md.",
        ),
        (
            Touched {
                checks: vec!["check.sh".into()],
                ..nothing()
            },
            "The change touches what a check runs: check.sh.",
        ),
        (
            Touched {
                others: vec!["tests/loud.rs".into(), "Makefile".into()],
                ..nothing()
            },
            "The change touches files that can say what a check runs: Makefile.",
        ),
    ] {
        let (_, result) = trial.built(DESIGN, true).await?;
        trial.check(CheckState::Pass).await?;
        trial.owner_has(&result, &touched, why).await?;
    }
    for (design, gaps, state, why) in [
        (
            DESIGN,
            &["Not tried"][..],
            CheckState::Pass,
            "The result names a gap.",
        ),
        (DESIGN, &[], CheckState::Fail, "Not every check passed."),
        (DESIGN, &[], CheckState::Skipped, "Not every check passed."),
        (DESIGN, &[], CheckState::Unknown, "Not every check passed."),
        (
            PAID,
            &[],
            CheckState::Pass,
            "The brief says something under Money.",
        ),
    ] {
        let task = trial.task(design).await?;
        trial.yes(&task, &ALL, true, 0).await?;
        let (_, handed) = trial.starts().await?;
        let result = trial.hands_in(&handed, &task, gaps, None).await?;
        trial.check(state).await?;
        trial.owner_has(&result, &nothing(), why).await?;
    }
    // Orchard could not read the change, or nobody knows where it began.
    let (_, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    let unread = trial.store().accept_by_checks("home", &one, None);
    assert!(!unread.await?);
    let looked = trial.view(&result).await?.looked.unwrap();
    assert!(looked.incomplete && looked.tests.is_empty());
    assert!(looked.because.unwrap().contains("could not read"));
    let (_, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = ToAccept {
        base: None,
        ..trial.one().await?
    };
    assert!(!trial.look(&one, &nothing()).await?);
    assert!(trial.view(&result).await?.looked.unwrap().because.is_some());

    // Without any check there is nothing that could accept.
    let trial = Trial::with(&[]).await?;
    let (_, result) = trial.built(DESIGN, true).await?;
    trial
        .owner_has(&result, &nothing(), "The project has no checks.")
        .await
}

/// Where a review of the same commit found something, whichever of several it was, no check outweighs it.
#[tokio::test]
async fn what_any_review_of_the_commit_found_keeps_the_checks_from_accepting() -> Result<()> {
    let trial = Trial::open().await?;
    let (task, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let review = trial.0.phases(&task).await?[REVIEW].0.clone();
    // The newer one of two is clear. Neither has the worker that such a review has.
    let own = SqliteConnectOptions::new().filename(&trial.0.file);
    let mut own = own.foreign_keys(false).connect().await?;
    for (generation, word) in [(1, "findings"), (2, "clear")] {
        sqlx::query(
            "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,
                review,decision,decided_by,decided_at,superseded,outside)
            SELECT space,'review-'||?1,?2,?1,1,files,publication,'','[]',?3,'accepted','owner',at,1,'[]'
            FROM results WHERE id=?4",
        )
        .bind(generation)
        .bind(&review)
        .bind(word)
        .bind(&result)
        .execute(&mut own)
        .await?;
    }
    let why = "A review of this commit found something.";
    trial.owner_has(&result, &nothing(), why).await
}

#[tokio::test]
async fn the_workflow_can_give_the_preceding_step_to_the_lead_even_when_only_verify_is_chosen()
-> Result<()> {
    for (running, chosen) in [(false, true), (false, false), (true, false)] {
        for who in [Who::Owner, Who::LeadWhenSure] {
            let trial = Trial::open().await?;
            let store = trial.store();
            let project = &trial.0.project;
            done(store.set_balanced(tap(), "codex", true, false).await?);
            done(
                store
                    .set_lead(tap(), project, Some("codex"), true, None, None)
                    .await?,
            );
            trial.sets(who, None).await?;
            let task = trial.task(DESIGN).await?;
            let begin = async || {
                let handed = done(trial.0.start_from(&task, BUILD, "base").await?);
                store.lease(&handed.worker, order().policy).await?;
                Ok::<_, sqlx::Error>(handed)
            };
            let underway = if running { Some(begin().await?) } else { None };
            let view = store.task("home", &task).await?.unwrap();
            let shown = view.lead_by_hand().unwrap();
            let phases = if chosen {
                &[BUILD, VERIFY][..]
            } else {
                &[VERIFY][..]
            };
            trial.yes(&task, phases, false, 0).await?;
            let handed = match underway {
                Some(handed) => handed,
                None if chosen => trial.starts().await?.1,
                None => begin().await?,
            };
            trial.hands_in(&handed, &task, &[], None).await?;
            trial.check(CheckState::Pass).await?;
            let offers = store.results_to_offer("home", project).await?;
            let lead = who == Who::LeadWhenSure;
            assert_eq!(
                offers.len(),
                usize::from(lead),
                "{running} {chosen} {who:?}"
            );
            assert_eq!(shown.contains(&"Implement".to_owned()), lead);
            let may_accept = !chosen && shown.contains(&"Implement".to_owned());
            assert_eq!(may_accept, lead && !chosen);
            let now = store.task("home", &task).await?.unwrap();
            assert_eq!(
                now.lead_by_hand()
                    .unwrap()
                    .contains(&"Implement".to_owned()),
                may_accept
            );
            if let Some(offer) = offers.first() {
                let offered = store
                    .offer_result("home", offer, Some(&nothing()), order().policy)
                    .await?;
                assert_eq!(offered, may_accept, "{running} {chosen} {who:?}");
                if !offered {
                    assert_eq!(
                        store
                            .result_offer("home", &offer.result)
                            .await?
                            .unwrap()
                            .because
                            .as_str(),
                        "It comes from a run that you did not start."
                    );
                }
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn resume_may_still_need_a_decision_when_the_comparison_finishes() -> Result<()> {
    let trial = Trial::open().await?;
    let (_, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    trial.pause(true).await?;
    let shown = trial
        .store()
        .starts_when_it_goes_on("home", &trial.0.project)
        .await?;
    assert_eq!(shown.len(), 1);
    assert!(shown[0].after_files);
    trial.pause(false).await?;
    let touched = Touched {
        checks: vec!["check.sh".into()],
        ..nothing()
    };
    trial
        .owner_has(
            &result,
            &touched,
            "The change touches what a check runs: check.sh.",
        )
        .await?;
    assert!(trial.store().to_start("home").await?.is_empty());
    Ok(())
}

/// A project where the owner said who accepts this step is not changed by a yes to one task.
#[tokio::test]
async fn who_accepts_in_the_project_comes_before_the_yes_to_the_checks() -> Result<()> {
    for who in [Who::Owner, Who::LeadWhenSure] {
        let trial = Trial::open().await?;
        let project = &trial.0.project;
        done((trial.store().set_balanced(tap(), "codex", true, false)).await?);
        let lead = (trial.store()).set_lead(tap(), project, Some("codex"), true, None, None);
        done(lead.await?);
        trial.sets(who, None).await?;
        let (task, result) = trial.built(DESIGN, true).await?;
        let shown = trial
            .store()
            .task("home", &task)
            .await?
            .unwrap()
            .lead_may_accept;
        let by_lead = if who == Who::LeadWhenSure {
            vec!["Implement".to_string()]
        } else {
            vec![]
        };
        assert_eq!(shown, Some(by_lead), "{who:?}");
        assert!(!trial.checks_first(&task, BUILD).await?, "{who:?}");
        trial.check(CheckState::Pass).await?;
        assert_eq!(trial.found().await?, [], "{who:?}");
        trial.stays_open(&result).await?;
        // Taking that back is no yes to the checks. The next yes of the owner is.
        done((trial.store().take_back_who_accepts(tap(), project, &[1])).await?);
        assert!(!trial.checks_first(&task, BUILD).await?, "{who:?}");
        assert_eq!(trial.found().await?, [], "{who:?}");
        trial.stays_open(&result).await?;
        let (_, next) = trial.built(DESIGN, true).await?;
        trial.check(CheckState::Pass).await?;
        assert!(trial.look(&trial.one().await?, &nothing()).await?);
        assert!(trial.view(&next).await?.decision.unwrap().by_checks);
    }
    // It was set while Orchard read the change.
    let trial = Trial::open().await?;
    let (_, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    trial.sets(Who::Owner, None).await?;
    assert!(!trial.look(&one, &nothing()).await?);
    trial.stays_open(&result).await?;
    let project = &trial.0.project;
    done((trial.store().take_back_who_accepts(tap(), project, &[1])).await?);
    assert_eq!(trial.found().await?, []);
    trial.stays_open(&result).await
}

/// A setting is about the workflow, also where a task has another text of it. There it lets no Lead accept,
/// so the owner does, and no check in their place. Another workflow keeps what its yes said.
#[tokio::test]
async fn a_setting_keeps_the_checks_out_of_each_text_of_its_workflow() -> Result<()> {
    for set_first in [true, false] {
        let trial = Trial::open().await?;
        if set_first {
            trial.sets(Who::Owner, None).await?;
        }
        let mut all = vec![];
        for (id, checks) in [("engineering/change", false), ("engineering/other", true)] {
            let text = format!(r#"{{"workflow":{{"id":"{id}"}}}}"#);
            let task = trial.task_of(&text, DESIGN).await?;
            trial.yes(&task, &ALL, true, 0).await?;
            let (_, handed) = trial.starts().await?;
            trial.hands_in(&handed, &task, &[], None).await?;
            all.push((id, task, checks));
        }
        if !set_first {
            for (id, task, _) in &all {
                assert!(trial.checks_first(task, BUILD).await?, "{id}");
            }
            trial.sets(Who::Owner, None).await?;
        }
        let project = &trial.0.project;
        for taken_back in [false, true] {
            if taken_back {
                done((trial.store().take_back_who_accepts(tap(), project, &[1])).await?);
            }
            for (id, task, checks) in &all {
                assert_eq!(trial.checks_first(task, BUILD).await?, *checks, "{id}");
            }
        }
    }
    Ok(())
}

/// The owner said that something is wrong with the step, and no check knows what.
#[tokio::test]
async fn once_the_owner_stepped_in_the_next_result_is_theirs() -> Result<()> {
    for way in ["opens it again", "sends it back", "writes about it"] {
        let trial = Trial::open().await?;
        let (task, result) = trial.built(DESIGN, true).await?;
        trial.check(CheckState::Pass).await?;
        if way == "opens it again" {
            assert!(trial.look(&trial.one().await?, &nothing()).await?);
            let undoes = Undoes {
                publication: 1,
                ..Undoes::default()
            };
            let opened = trial
                .store()
                .reopen(tap(), &result, undoes, "This is wrong");
            done(opened.await?);
        } else if way == "writes about it" {
            let phase = trial.0.phases(&task).await?.remove(BUILD).0;
            let receiver = Receiver {
                generation: 1,
                working: false,
                outdates: Some(&result),
            };
            let note = (trial.store()).note(tap(), &phase, "Too loud", 1, receiver);
            done(note.await?);
        } else {
            trial.decide(&result, Verdict::SendBack).await?;
        }
        let handed = done(trial.0.start_from(&task, BUILD, "base").await?);
        trial.store().lease(&handed.worker, order().policy).await?;
        let next = trial.hands_in(&handed, "another", &[], None).await?;
        trial.check(CheckState::Pass).await?;
        trial.owner_has(&next, &nothing(), STEPPED_IN).await?;
    }
    Ok(())
}

/// Opening an earlier step again undoes the ones after it, also one whose result nobody decided yet
/// or that had none.
#[tokio::test]
async fn once_the_owner_opened_an_earlier_step_again_the_later_one_is_theirs_too() -> Result<()> {
    for has_result in [true, false] {
        let trial = Trial::open().await?;
        let (task, built) = trial.built(DESIGN, true).await?;
        trial.check(CheckState::Pass).await?;
        assert!(trial.look(&trial.one().await?, &nothing()).await?);
        let (name, handed) = trial.starts().await?;
        assert_eq!(name, "Verify");
        if has_result {
            trial.hands_in(&handed, &task, &[], None).await?;
        } else {
            let ended = (trial.store()).end_run(&handed.worker, Ending::Failed, "", None);
            assert!(ended.await?);
            trial.store().confirm_stopped(&handed.worker).await?;
        }
        let verify = &handed.worker.phase;
        let save = trial.store().latest_save("home", verify).await?;
        let saves: Vec<_> = (save.into_iter())
            .map(|(number, _)| (verify.clone(), number))
            .collect();
        let undoes = Undoes {
            publication: 1,
            saves: &saves,
            ..Undoes::default()
        };
        let opened = (trial.store()).reopen(tap(), &built, undoes, "This is wrong");
        done(opened.await?);

        for (at, base) in [(BUILD, "base"), (VERIFY, "another")] {
            let handed = done(trial.0.start_from(&task, at, base).await?);
            trial.store().lease(&handed.worker, order().policy).await?;
            let next = trial.hands_in(&handed, "another", &[], None).await?;
            trial.check(CheckState::Pass).await?;
            if at == BUILD {
                // Verify began already, so this yes starts nothing after it any more.
                assert_eq!(trial.found().await?, []);
                trial.stays_open(&next).await?;
            } else {
                trial.owner_has(&next, &nothing(), STEPPED_IN).await?;
            }
            trial.decide(&next, ACCEPT).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn changing_the_commands_takes_another_choice_on_the_same_approval() -> Result<()> {
    for (before, after) in [(true, false), (true, true), (false, true), (false, false)] {
        let trial = Trial::open().await?;
        let (task, result) = trial.built(DESIGN, before).await?;
        let list = |file: &str| vec![("tests".to_owned(), vec!["sh".into(), file.into()]).into()];
        let (was, new) = (list("check.sh"), list("next.sh"));
        let settings = |checks| Settings {
            name: "Radio",
            base: "main",
            checks,
        };
        done(
            trial
                .store()
                .change_project(tap(), &trial.0.project, settings(&new), settings(&was))
                .await?,
        );
        let view = trial.store().task("home", &task).await?.unwrap();
        assert_eq!(view.checks_choice, Some(before));
        assert!(view.checks_under.contains(&"Implement".to_owned()));
        assert_eq!(trial.checks_first(&task, BUILD).await?, before);
        let yes = view.summary.plan.starts.unwrap().number;
        let stale = trial
            .store()
            .renew_checks(tap(), &task, &new, &was, Some(yes + 1))
            .await?;
        assert!(matches!(
            stale,
            orchard_store::Tapped::Refused(orchard_store::Refusal::Outdated)
        ));
        let receipt = tap();
        let renew = |on: bool| {
            trial
                .store()
                .renew_checks(receipt, &task, &new, &was, on.then_some(yes))
        };
        done(renew(after).await?);
        assert_eq!(
            renew(after).await?,
            orchard_store::Tapped::Repeat(task.clone())
        );
        assert_eq!(
            renew(!after).await?,
            orchard_store::Tapped::Refused(orchard_store::Refusal::Conflict)
        );
        trial.check(CheckState::Pass).await?;
        assert_eq!(trial.checks_first(&task, BUILD).await?, after);
        if after {
            assert!(trial.look(&trial.one().await?, &nothing()).await?);
        } else {
            assert!(trial.found().await?.is_empty());
            trial.stays_open(&result).await?;
            done(
                trial
                    .store()
                    .change_project(tap(), &trial.0.project, settings(&was), settings(&new))
                    .await?,
            );
            done(
                trial
                    .store()
                    .renew_checks(tap(), &task, &was, &new, None)
                    .await?,
            );
            trial.check(CheckState::Pass).await?;
            assert!(trial.found().await?.is_empty());
        }
    }
    Ok(())
}

/// Another task ran another command under the name of this check on the same commit. Nothing runs this one
/// again by itself, so the owner hears of it.
#[tokio::test]
async fn a_check_that_nothing_runs_any_more_is_no_reason_to_wait() -> Result<()> {
    let trial = Trial::open().await?;
    let first = trial.task(DESIGN).await?;
    trial.yes(&first, &ALL, true, 0).await?;
    let (_, handed) = trial.starts().await?;
    let result = trial.hands_in(&handed, "same", &[], None).await?;
    let list = |file: &str| vec![("tests".to_owned(), vec!["sh".into(), file.into()]).into()];
    let (was, new) = (list("check.sh"), list("other.sh"));
    let settings = |checks| Settings {
        name: "Radio",
        base: "main",
        checks,
    };
    let changed =
        (trial.store()).change_project(tap(), &trial.0.project, settings(&new), settings(&was));
    done(changed.await?);
    let second = trial.task(DESIGN).await?;
    trial.yes(&second, &ALL, true, 0).await?;
    let (_, handed) = trial.starts().await?;
    trial.hands_in(&handed, "same", &[], None).await?;
    trial
        .owner_has(&result, &nothing(), "Not every check passed.")
        .await
}

/// “Always needs a person” wins over this yes, whether it was there before or came while Orchard looked.
#[tokio::test]
async fn where_accepting_needs_a_person_no_check_accepts() -> Result<()> {
    let trial = Trial::open().await?;
    let (_, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    let here = NeedsAt::Project(&trial.0.project);
    let kept = trial
        .store()
        .always_needs_person(tap(), here, Action::Accept);
    let number = done(kept.await?);
    assert!(!trial.look(&one, &nothing()).await?);
    let says = "Accepting a result always needs a person in “Radio”.";
    let because = |view: ResultView| view.looked.unwrap().because;
    assert_eq!(because(trial.view(&result).await?).as_deref(), Some(says));
    trial.stays_open(&result).await?;

    let (_, second) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    trial.owner_has(&second, &nothing(), says).await?;
    // Nothing of that is made up for later.
    let ended = (trial.store()).needs_no_person(tap(), here, number, (&[], &[]));
    done(ended.await?);
    assert_eq!(trial.found().await?, []);
    trial.stays_open(&result).await?;
    let (_, third) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    assert!(trial.look(&trial.one().await?, &nothing()).await?);
    assert!(trial.view(&third).await?.decision.is_some());
    Ok(())
}

#[tokio::test]
async fn resume_shows_only_what_can_start_after_the_checks() -> Result<()> {
    for (chosen, ticked, state, starts) in [
        (&ALL[..], true, CheckState::Pass, true),
        (&ALL[..], false, CheckState::Pass, false),
        (&[BUILD, REVIEW][..], true, CheckState::Pass, false),
        (&ALL[..], true, CheckState::Fail, false),
    ] {
        let trial = Trial::open().await?;
        let task = trial.task(DESIGN).await?;
        trial.yes(&task, chosen, ticked, 0).await?;
        let (_, handed) = trial.starts().await?;
        trial.hands_in(&handed, &task, &[], None).await?;
        trial.check(state).await?;
        trial.pause(true).await?;
        let shown = trial
            .store()
            .starts_when_it_goes_on("home", &trial.0.project)
            .await?;
        assert_eq!(
            shown.len(),
            usize::from(starts),
            "{chosen:?} {ticked} {state:?}"
        );
        trial.pause(false).await?;
        for one in trial.found().await? {
            assert_eq!(trial.look(&one, &nothing()).await?, starts);
        }
        let actual = trial.store().to_start("home").await?;
        let facts = |one: &orchard_store::ToStart| {
            (
                one.phase.clone(),
                one.account.clone(),
                one.approval,
                one.asks.clone(),
            )
        };
        assert_eq!(
            shown.iter().map(facts).collect::<Vec<_>>(),
            actual.iter().map(facts).collect::<Vec<_>>()
        );
    }
    Ok(())
}

/// A pause holds it, and it goes on with the project.
#[tokio::test]
async fn a_pause_holds_the_acceptance_until_the_project_goes_on() -> Result<()> {
    let trial = Trial::open().await?;
    let (task, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    trial.pause(true).await?;
    assert_eq!(trial.found().await?, []);
    assert!(!trial.look(&one, &nothing()).await?);
    assert!(trial.checks_first(&task, BUILD).await?, "its turn comes");
    assert_eq!(trial.view(&result).await?.looked, None);
    let project = &trial.0.project;
    let starts = trial
        .store()
        .starts_when_it_goes_on("home", project)
        .await?;
    assert_eq!(starts.len(), 1);
    assert!(starts[0].after_files);
    assert_eq!(starts[0].phase, trial.0.phases(&task).await?[VERIFY].0);
    assert_eq!(starts[0].account, "codex");
    let pause = trial
        .store()
        .projects("home")
        .await?
        .into_iter()
        .find(|one| one.id == *project)
        .unwrap()
        .pause;
    let stale = trial
        .store()
        .go_on(tap(), project, pause.open(), &[])
        .await?;
    assert!(matches!(
        stale,
        orchard_store::Tapped::Refused(orchard_store::Refusal::Outdated)
    ));
    trial.pause(false).await?;
    assert!(trial.look(&trial.one().await?, &nothing()).await?);
    assert_eq!(
        trial.store().to_start("home").await?[0].phase,
        starts[0].phase
    );
    assert_eq!(trial.status(&task, BUILD).await?, Status::Done);
    Ok(())
}

/// Whatever ends the yes also ends this, also between Orchard's look and the step that stores it.
#[tokio::test]
async fn the_owner_ends_it_with_whatever_ends_the_yes() -> Result<()> {
    #[derive(Debug)]
    enum Ends {
        AskMeFirst,
        Drop,
        SendBack,
        Accept,
        NewDesign,
        AnotherYes,
    }
    for ends in [
        Ends::AskMeFirst,
        Ends::Drop,
        Ends::SendBack,
        Ends::Accept,
        Ends::NewDesign,
        Ends::AnotherYes,
    ] {
        let trial = Trial::open().await?;
        let (task, result) = trial.built(DESIGN, true).await?;
        trial.check(CheckState::Pass).await?;
        let one = trial.one().await?;
        match ends {
            Ends::AskMeFirst => {
                let ended = (trial.store()).ask_first(tap(), &task, one.beforehand);
                done(ended.await?);
                assert!(!trial.look(&one, &nothing()).await?);
                trial.stays_open(&result).await?;
                assert!(trial.store().to_start("home").await?.is_empty());
                assert_eq!(trial.view(&result).await?.looked, None);
            }
            Ends::Drop => drop(trial.0.drop(&task).await?),
            Ends::SendBack => trial.decide(&result, Verdict::SendBack).await?,
            Ends::Accept => trial.decide(&result, ACCEPT).await?,
            Ends::NewDesign => {
                let again = (1, 1);
                (trial
                    .0
                    .approve_again(&task, again, std::slice::from_ref(&result), None))
                .await?;
            }
            // For the later steps only, and without the checks.
            Ends::AnotherYes => {
                trial.yes(&task, &[VERIFY, REVIEW], false, 0).await?;
            }
        }
        assert_eq!(trial.found().await?, [], "{ends:?}");
        assert!(!trial.look(&one, &nothing()).await?, "{ends:?}");
        let by: Vec<String> = sqlx::query_scalar("SELECT role FROM result_decisions")
            .fetch_all(&trial.0.raw)
            .await?;
        assert!(by.iter().all(|role| role == "owner"), "{ends:?}: {by:?}");
    }
    Ok(())
}

/// Orchard looks at what stands there when it stores the yes, not at what it read before.
#[tokio::test]
async fn a_check_that_ran_again_or_a_new_commit_is_looked_at_anew() -> Result<()> {
    let trial = Trial::open().await?;
    let (task, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    let phase = trial.0.phases(&task).await?[BUILD].0.clone();
    let shown = [("tests".into(), CheckState::Pass, 1)];
    done((trial.store().rerun_checks(tap(), &phase, &task, &shown)).await?);
    assert!(!trial.look(&one, &nothing()).await?, "it runs again");
    assert_eq!(trial.found().await?, []);
    trial.check(CheckState::Fail).await?;
    assert!(!trial.look(&one, &nothing()).await?, "it failed since");
    trial
        .owner_has(&result, &nothing(), "Not every check passed.")
        .await?;
    // Now it is the owner's. Another run of the check takes it from nobody.
    let shown = [("tests".into(), CheckState::Fail, 2)];
    done((trial.store().rerun_checks(tap(), &phase, &task, &shown)).await?);
    trial.check(CheckState::Pass).await?;
    assert_eq!(trial.found().await?, []);
    trial.stays_open(&result).await?;

    let trial = Trial::open().await?;
    trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let mut fresh = trial.one().await?;
    let commit = std::mem::replace(&mut fresh.commit, "another".into());
    assert!(!trial.look(&fresh, &nothing()).await?);
    fresh.commit = commit;
    assert!(trial.look(&fresh, &nothing()).await?);
    Ok(())
}

/// What fails goes back first, as the same yes allows. The repair is another commit, and only its own checks
/// accept it.
#[tokio::test]
async fn a_repair_is_accepted_by_its_own_checks_only() -> Result<()> {
    let trial = Trial::open().await?;
    let task = trial.task(DESIGN).await?;
    trial.yes(&task, &ALL, true, 2).await?;
    let (_, handed) = trial.starts().await?;
    trial.hands_in(&handed, "first", &[], None).await?;
    trial.check(CheckState::Fail).await?;
    assert_eq!(trial.found().await?, [], "it goes back");
    let (name, handed) = trial.starts().await?;
    assert_eq!(name, "Implement");
    let result = trial.hands_in(&handed, "second", &[], None).await?;
    assert_eq!(trial.found().await?, [], "nobody checked it yet");
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    assert_eq!((&one.result, &*one.commit), (&result, "second"));
    assert!(trial.look(&one, &nothing()).await?);
    assert_eq!(trial.starts().await?.0, "Verify");
    Ok(())
}

/// The Lead answers a question of a step, and nobody but the owner could say whether that was right.
#[tokio::test]
async fn an_answer_of_the_lead_leaves_the_step_to_the_owner() -> Result<()> {
    let trial = Trial::open().await?;
    let store = trial.store();
    done((store.set_balanced(tap(), "codex", true, false)).await?);
    let lead = (store).set_lead(tap(), &trial.0.project, Some("codex"), true, None, None);
    done(lead.await?);
    let task = trial.task(DESIGN).await?;
    trial.yes(&task, &ALL, true, 0).await?;
    // The Lead answers only what a run asks that the owner started.
    let handed = done(trial.0.start_from(&task, BUILD, "base").await?);
    store.lease(&handed.worker, order().policy).await?;
    let asking = [Asking {
        kind: Kind::Clarification,
        blocking: true,
        requested_scope: None,
        section: None,
        wording: Wording {
            ask: "Where?".into(),
            options: vec![],
            ..Wording::default()
        },
    }];
    let saving = Saving {
        after: 0,
        files: "base",
        note: "",
        handled: &[],
    };
    let asked = store.ask(&handed.worker, saving, &asking, order().policy);
    let Asked::New(request) = asked.await? else {
        panic!("no question")
    };
    store.confirm_stopped(&handed.worker).await?;
    let Order { policy, reach, .. } = order();
    let start = store.start_lead("home", &trial.0.project, "notes", policy, reach);
    let lead = match start.await? {
        LeadStarted::New(lead) => lead,
        other => panic!("no Lead: {other:?}"),
    };
    store.lease(&lead.worker, policy).await?;
    let choice = Choice {
        request: &request[0],
        version: 1,
        publication: 1,
        wording: 1,
        response: None,
        note: "Here",
    };
    let said = store.interpret(&lead.worker, choice, "The design", policy);
    said.await?;
    // So is the next one. The yes still covers the step.
    let handed = done(trial.0.start_from(&task, BUILD, "base").await?);
    store.lease(&handed.worker, policy).await?;
    let result = trial.hands_in(&handed, &task, &[], None).await?;
    trial.check(CheckState::Pass).await?;
    let why = "The Lead answered a question of this step, and you have not seen that yet.";
    trial.owner_has(&result, &nothing(), why).await
}

/// Whoever wrote the pull request can steer the reviewer, so nothing accepts a step of such a task.
#[tokio::test]
async fn a_review_of_a_pull_request_is_only_the_owners() -> Result<()> {
    let trial = Trial::open().await?;
    let (task, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    sqlx::query(
        "INSERT INTO reviews(space,task,host,scope,name,version,base,read_at,whose)
        VALUES ('home',?1,'github.com','tide/timer','12',?1,'start',0,'others_copy')",
    )
    .bind(&task)
    .execute(&trial.0.raw)
    .await?;
    assert_eq!(trial.found().await?, []);
    assert!(!trial.look(&one, &nothing()).await?);
    trial.stays_open(&result).await
}

/// Data of the version before. Every decision in it stays as it was, no old yes lets the checks accept,
/// and a new one does.
#[tokio::test]
async fn data_from_before_keeps_its_decisions_and_gives_no_check_a_right() -> Result<()> {
    let trial = Trial::open().await?;
    let (accepted, old) = trial.built(DESIGN, false).await?;
    let (_, waits) = trial.built(DESIGN, false).await?;
    trial.check(CheckState::Pass).await?;
    trial
        .decide(
            &old,
            Verdict::OnlyAccept {
                despite_checks: false,
            },
        )
        .await?;
    let kept = "SELECT json_array(space,result,role,permission,setting,generation,reason,checks,
        reviews,turn,only_accept) FROM result_decisions ORDER BY result";
    let was: Vec<String> = sqlx::query_scalar(kept).fetch_all(&trial.0.raw).await?;
    assert_eq!(was.len(), 1);

    // SQLite takes away no column that a view or a trigger reads. The next Orchard makes all of them anew.
    let readers: String = sqlx::query_scalar(
        "SELECT group_concat('DROP '||type||' '||name||';', ' ') FROM sqlite_master
        WHERE type IN ('view','trigger')",
    )
    .fetch_one(&trial.0.raw)
    .await?;
    let before = format!(
        "{readers} DROP TABLE check_looks; ALTER TABLE beforehand DROP COLUMN checks_accept;
        CREATE TABLE older (
            space TEXT NOT NULL,
            result TEXT NOT NULL,
            role TEXT NOT NULL CHECK (role IN ('owner', 'lead', 'checks')),
            permission TEXT NOT NULL CHECK (permission IN ('own_tap', 'setting')),
            setting INTEGER,
            generation INTEGER,
            reason TEXT NOT NULL DEFAULT '',
            checks TEXT NOT NULL CHECK (json_valid(checks)),
            reviews TEXT NOT NULL CHECK (json_valid(reviews)),
            turn INTEGER,
            only_accept INTEGER NOT NULL DEFAULT 0 CHECK (only_accept IN (0, 1)),
            PRIMARY KEY (space, result),
            FOREIGN KEY (space, result) REFERENCES results (space, id),
            CHECK ((role = 'owner') = (permission = 'own_tap')),
            CHECK (role = 'owner' OR setting IS NOT NULL),
            CHECK ((role = 'lead') = (generation IS NOT NULL))
        ) STRICT;
        INSERT INTO older SELECT space,result,role,permission,setting,generation,reason,checks,
            reviews,turn,only_accept FROM result_decisions;
        DROP TABLE result_decisions; ALTER TABLE older RENAME TO result_decisions;
        PRAGMA user_version = {};",
        orchard_store::VERSION - 1
    );
    sqlx::raw_sql(&before).execute(&trial.0.raw).await?;
    let mut trial = trial;
    trial.0.restart().await?;
    let is: Vec<String> = sqlx::query_scalar(kept).fetch_all(&trial.0.raw).await?;
    assert_eq!(is, was);
    assert_eq!(trial.status(&accepted, BUILD).await?, Status::Done);
    assert!(!trial.view(&old).await?.decision.unwrap().by_checks);
    assert_eq!(trial.found().await?, []);
    assert_eq!(trial.view(&waits).await?.looked, None);
    // Verify of the first task starts by its old yes, which goes on as it did.
    assert_eq!(trial.starts().await?.0, "Verify");

    let (_, new) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    assert!(trial.look(&trial.one().await?, &nothing()).await?);
    assert!(trial.view(&new).await?.decision.unwrap().by_checks);
    Ok(())
}

#[tokio::test]
async fn both_the_lead_and_orchard_read_the_approved_design_and_its_own_brief() -> Result<()> {
    for lead in [false, true] {
        for (brief, design, why) in [
            (PAID, DESIGN, "The brief says something under Money."),
            (DESIGN, PAID, "The design says something under Money."),
            (
                "## Permissions\nRead the log.",
                "## Release\nSend it.",
                "The brief says something under Permissions. The design says something under Release.",
            ),
            (
                "## Personal data\nA name.",
                DESIGN,
                "The brief says something under Personal data.",
            ),
            (DESIGN, DESIGN, ""),
        ] {
            let trial = Trial::open().await?;
            let store = trial.store();
            let project = &trial.0.project;
            if lead {
                done(store.set_balanced(tap(), "codex", true, false).await?);
                done(
                    store
                        .set_lead(tap(), project, Some("codex"), true, None, None)
                        .await?,
                );
                trial.sets_for(Who::LeadWhenSure, None, true).await?;
            }
            let task = trial.approved("{}", Some(brief), design).await?;
            let result = if lead {
                let handed = done(trial.0.start(&task, 1).await?);
                store.lease(&handed.worker, order().policy).await?;
                trial.hands_in(&handed, &task, &[], None).await?
            } else {
                trial.yes(&task, &[1, 2, 3], true, 0).await?;
                let (_, handed) = trial.starts().await?;
                trial.hands_in(&handed, &task, &[], None).await?
            };
            trial.check(CheckState::Pass).await?;
            if lead {
                let offers = store.results_to_offer("home", project).await?;
                assert_eq!(offers.len(), 1);
                let offered = store
                    .offer_result("home", &offers[0], Some(&nothing()), order().policy)
                    .await?;
                assert_eq!(offered, why.is_empty(), "{why}");
                let view = store.result_offer("home", &result).await?.unwrap();
                assert_eq!(view.because, why);
            } else if why.is_empty() {
                assert!(trial.look(&trial.one().await?, &nothing()).await?);
            } else {
                trial.owner_has(&result, &nothing(), why).await?;
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_files_must_be_from_this_project_and_the_step_as_it_began() -> Result<()> {
    let trial = Trial::open().await?;
    let (_, result) = trial.built(DESIGN, true).await?;
    trial.check(CheckState::Pass).await?;
    let one = trial.one().await?;
    for stale in [
        ToAccept {
            project: "another project".into(),
            ..one.clone()
        },
        ToAccept {
            base: Some("another commit".into()),
            ..one.clone()
        },
    ] {
        assert!(!trial.look(&stale, &nothing()).await?);
        trial.stays_open(&result).await?;
        assert_eq!(trial.view(&result).await?.looked, None);
    }
    assert!(trial.look(&one, &nothing()).await?);
    Ok(())
}

#[tokio::test]
async fn an_old_lead_decision_stands_but_a_pending_offer_must_pass_both_texts() -> Result<()> {
    let mut trial = Trial::open().await?;
    let store = trial.store();
    let project = &trial.0.project;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    done(
        store
            .set_lead(tap(), project, Some("codex"), true, None, None)
            .await?,
    );
    trial.sets_for(Who::LeadWhenSure, None, true).await?;
    let Order { policy, reach, .. } = order();
    let mut offers = vec![];
    for _ in 0..3 {
        let task = trial.approved("{}", Some(DESIGN), DESIGN).await?;
        let handed = done(trial.0.start(&task, 1).await?);
        store.lease(&handed.worker, policy).await?;
        let result = trial.hands_in(&handed, &task, &[], None).await?;
        trial.check(CheckState::Pass).await?;
        let pending = store.results_to_offer("home", project).await?;
        assert_eq!(pending.len(), 1);
        assert!(
            store
                .offer_result("home", &pending[0], Some(&nothing()), policy)
                .await?
        );
        offers.push((task, result));
    }
    let LeadStarted::New(lead) = store
        .start_lead("home", project, "notes", policy, reach)
        .await?
    else {
        panic!("no Lead")
    };
    store.lease(&lead.worker, policy).await?;
    let accepted = &offers[0].1;
    assert_eq!(
        store
            .accept_as_lead(&lead.worker, accepted, "I read it", policy)
            .await?,
        orchard_store::LeadAnswer::Done
    );
    let decision = trial.view(accepted).await?.decision.unwrap();
    // The old version offered these two even though their briefs said what it cost.
    for (task, _) in &offers[..2] {
        sqlx::query("UPDATE revisions SET text=? WHERE task=? AND number=1")
            .bind(PAID)
            .bind(task)
            .execute(&trial.0.raw)
            .await?;
    }
    let before = format!(
        "ALTER TABLE beforehand DROP COLUMN checks_accept; PRAGMA user_version = {};",
        orchard_store::VERSION - 1
    );
    sqlx::raw_sql(&before).execute(&trial.0.raw).await?;
    trial.0.restart().await?;
    assert_eq!(trial.view(accepted).await?.decision.unwrap(), decision);
    let held = trial
        .store()
        .result_offer("home", &offers[1].1)
        .await?
        .unwrap();
    assert!(!held.with_lead);
    assert_eq!(held.because, "The brief says something under Money.");
    assert!(
        trial
            .store()
            .result_offer("home", &offers[2].1)
            .await?
            .unwrap()
            .with_lead
    );
    Ok(())
}

#[tokio::test]
async fn the_checks_read_even_a_late_word_about_the_scope_of_the_same_commit() -> Result<()> {
    let inside = Some("[]");
    let outside = Some(r#"["Another feature"]"#);
    let unknown =
        "A review of this commit did not say whether the change stayed inside what you approved.";
    let beyond =
        "A review of this commit says that a part of the change is outside what you approved.";
    for (first, next, other, reason) in [
        (None, None, false, unknown),
        (None, inside, false, ""),
        (None, inside, true, unknown),
        (inside, None, false, unknown),
        (outside, inside, false, beyond),
    ] {
        let trial = Trial::open().await?;
        let (task, result) = trial.built(DESIGN, true).await?;
        trial.check(CheckState::Pass).await?;
        let one = trial.one().await?;
        // The Host already read the files. These reviews arrive before the write, and are replaced.
        let review = trial.0.phases(&task).await?[REVIEW].0.clone();
        let own = SqliteConnectOptions::new().filename(&trial.0.file);
        let mut own = own.foreign_keys(false).connect().await?;
        if other {
            sqlx::raw_sql(&format!(
                "CREATE TEMP TABLE other AS SELECT * FROM phases WHERE id='{review}';
                UPDATE other SET id='other',name='Other',position=position+1;
                INSERT INTO phases SELECT * FROM other;"
            ))
            .execute(&mut own)
            .await?;
        }
        for (generation, step, scope) in [
            (1, review.as_str(), first),
            (2, if other { "other" } else { review.as_str() }, next),
        ] {
            let row = sqlx::query(
                "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,
                    review,superseded,outside)
                SELECT space,'review-'||?1,?2,?1,1,files,publication,'','[]','clear',1,?3
                FROM results WHERE id=?4",
            )
            .bind(generation)
            .bind(step)
            .bind(scope)
            .bind(&result)
            .execute(&mut own)
            .await?;
            assert_eq!(row.rows_affected(), 1);
        }
        assert_eq!(trial.look(&one, &nothing()).await?, reason.is_empty());
        let view = trial.view(&result).await?;
        assert_eq!(
            view.looked.unwrap().because.as_deref().unwrap_or(""),
            reason
        );
        assert_eq!(view.decision.is_some(), reason.is_empty());
        if !reason.is_empty() {
            assert!(trial.store().to_start("home").await?.is_empty());
        }
    }
    Ok(())
}

#[tokio::test]
async fn checks_can_accept_earlier_work_but_never_finish_a_flagged_change() -> Result<()> {
    let trial = Trial::open().await?;
    let task = trial.task(DESIGN).await?;
    sqlx::query("UPDATE phases SET review=0 WHERE task=?")
        .bind(&task)
        .execute(&trial.0.raw)
        .await?;
    trial.yes(&task, &ALL, true, 0).await?;
    bind_flag(&trial, &task).await?;
    for at in ALL {
        let (_, handed) = trial.starts().await?;
        let result = trial.hands_in(&handed, &task, &[], None).await?;
        if at == BUILD {
            trial.check(CheckState::Pass).await?;
        }
        if at == REVIEW {
            assert!(trial.found().await?.is_empty());
            assert!(!trial.checks_first(&task, at).await?);
            trial.stays_open(&result).await?;
        } else {
            assert!(trial.look(&trial.one().await?, &nothing()).await?);
            assert!(trial.view(&result).await?.decision.unwrap().by_checks);
        }
    }
    Ok(())
}

async fn bind_flag(trial: &Trial, task: &str) -> Result<()> {
    // Only the existence of the binding matters to the checks.
    sqlx::query(
        "INSERT INTO change_flags(space,task,publication,line,binding)
        SELECT space,task,1,id,'{}' FROM lines WHERE task=?",
    )
    .bind(task)
    .execute(&trial.0.raw)
    .await?;
    Ok(())
}

#[tokio::test]
async fn checks_look_again_if_a_later_step_of_a_flagged_change_already_has_a_yes() -> Result<()> {
    let trial = Trial::open().await?;
    let task = trial.task(DESIGN).await?;
    trial.yes(&task, &ALL, true, 0).await?;
    bind_flag(&trial, &task).await?;
    let (_, build) = trial.starts().await?;
    trial.hands_in(&build, &task, &[], None).await?;
    trial.check(CheckState::Pass).await?;
    assert!(trial.look(&trial.one().await?, &nothing()).await?);
    let (_, verify) = trial.starts().await?;
    let result = trial.hands_in(&verify, &task, &[], None).await?;
    assert_eq!(trial.one().await?.result, result);

    // Simulate an accepted review without a worker. The earlier yes still lists it
    // as following Verify, so only the check at the decision can stop acceptance.
    let review = trial.0.phases(&task).await?[REVIEW].0.clone();
    let own = SqliteConnectOptions::new().filename(&trial.0.file);
    let mut own = own.foreign_keys(false).connect().await?;
    sqlx::query(
        "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,
            review,decision,decided_by,decided_at,outside)
        SELECT space,'reviewed',?,1,1,files,publication,'','[]','clear','accepted','owner',at,'[]'
        FROM results WHERE id=?",
    )
    .bind(review)
    .bind(&result)
    .execute(&mut own)
    .await?;
    trial
        .owner_has(
            &result,
            &nothing(),
            "Check who gets this change when it goes live.",
        )
        .await
}
