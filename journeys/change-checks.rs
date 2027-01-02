// Guards rights, tap, data: an old pass never counts for a new command, also in data of an older version
// Runs with: rights
// In Orchard: yes
//! The owner corrects a project's checks while tasks are under way. Nothing changes under a
//! task's feet, an old pass never counts for a new command, and accepted results stay as they were.

use std::sync::atomic::{AtomicU64, Ordering};

use orchard_core::{
    AccountKind, Budget, ExecutionRoute, RoutePolicy,
    review::{Misfit, Word},
};
use orchard_store::*;
use sqlx::{ConnectOptions, Connection, Result, sqlite::SqliteConnectOptions};

const OPEN: RoutePolicy = RoutePolicy {
    route: ExecutionRoute::Managed {
        allow_automatic: true,
    },
    source_allowed: true,
    provider_allowed: true,
    data_allowed: true,
    grant_active: true,
    budget: Budget::NoLimit,
    balanced: true,
};

static TAPS: AtomicU64 = AtomicU64::new(0);

fn tap() -> Tap<'static> {
    let request = format!("tap-{}", TAPS.fetch_add(1, Ordering::Relaxed));
    Tap::new("home", "Drew", request.leak())
}

fn done<T: std::fmt::Debug>(tapped: Tapped<T>) -> T {
    match tapped {
        Tapped::Done(done) => done,
        other => panic!("not done: {other:?}"),
    }
}

fn check(name: &str, program: &str) -> ProjectCheck {
    (name.into(), vec![program.into()]).into()
}

fn settings<'a>(name: &'a str, base: &'a str, checks: &'a [ProjectCheck]) -> Settings<'a> {
    Settings { name, base, checks }
}

struct Desk {
    one: Store,
    raw: sqlx::SqlitePool,
    project: String,
    dir: tempfile::TempDir,
}

impl Desk {
    async fn open(checks: &[ProjectCheck]) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let db = dir.path().join("orchard.db");
        let one = Store::open(&db).await?;
        let raw = sqlx::SqlitePool::connect(&format!("sqlite://{}", db.display())).await?;
        one.save_account("home", "codex", "Codex", AccountKind::Codex)
            .await?;
        let (new, was) = (Budget::NoLimit, Budget::NotSet);
        done(one.set_budget(tap(), "codex", new, was).await?);
        let project = NewProject {
            name: "Radio",
            repo: "/repo",
            git: "/repo/.git",
            base: "main",
            checks,
            how_to_try: None,
        };
        let project = done(one.create_project(tap(), project).await?);
        Ok(Self {
            one,
            raw,
            project,
            dir,
        })
    }

    /// Take the data back to an earlier version, with a connection of its own. One of `raw` can still know the
    /// tables from before an upgrade, and then SQLite says "no such column" to `DROP COLUMN` without looking again.
    async fn make_older(&self, sql: &str) -> Result<()> {
        let file = self.dir.path().join("orchard.db");
        let mut own = SqliteConnectOptions::new().filename(file).connect().await?;
        sqlx::raw_sql(sql).execute(&mut own).await?;
        own.close().await
    }

    async fn draft(&self, title: &str) -> Result<String> {
        let phase = |name, read_only| NewPhase {
            name,
            purpose: "",
            proof: "",
            read_only,
            review: read_only,
            part_of: None,
            parallel: false,
            shares_agent: false,
            designs: false,
            skills: &[],
        };
        let task = NewTask {
            project: &self.project,
            title,
            outcome: "Louder",
            design: "# Volume",
            workflow: "w",
            snapshot: "{}",
            phases: &[phase("build", false), phase("review", true)],
            initiative: None,
            optional: &[],
            advice: &[],
        };
        Ok(done(self.one.create_task(tap(), task, None).await?))
    }

    async fn approve(&self, task: &str) -> Result<()> {
        let shown = Approve {
            revision: 1,
            newest: 1,
            publication: 0,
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
        done(self.one.approve(tap(), task, shown).await?);
        Ok(())
    }

    async fn approved(&self, title: &str) -> Result<String> {
        let task = self.draft(title).await?;
        self.approve(&task).await?;
        Ok(task)
    }

    async fn phase(&self, task: &str, position: usize) -> Result<PhaseView> {
        let task = self.one.task("home", task).await?.unwrap();
        Ok(task.phases.into_iter().nth(position).unwrap())
    }

    /// A worker saves this commit and proposes it. Returns the result.
    async fn propose(
        &self,
        task: &str,
        position: usize,
        base: &str,
        files: &str,
    ) -> Result<String> {
        let phase = self.phase(task, position).await?.id;
        let newest = "SELECT max(number) FROM publications WHERE task=?";
        let newest = sqlx::query_scalar(newest).bind(task);
        let order = Order {
            account: "codex",
            publication: newest.fetch_one(&self.raw).await?,
            plan: 0,
            pause: PauseShown::default(),
            policy: OPEN,
            reach: Reach::HostOnly,
            asks: &orchard_store::Asks::NOTHING,
        };
        // The Host names the results this phase builds on. It is no part of these cases.
        let earlier: Vec<String> = sqlx::query_scalar(
            "SELECT r.id FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE p.task=? AND r.decision='accepted'",
        )
        .bind(task)
        .fetch_all(&self.raw)
        .await?;
        let started = (self.one).start(tap(), &phase, base, &earlier, &[], order);
        let worker = done(started.await?).worker;
        let saving = Saving {
            after: 0,
            files,
            note: "",
            handled: &[],
        };
        let word = (position == 1).then_some(Word::Clear);
        match self.one.finish(&worker, saving, "Done", &[], word).await? {
            Finished::Proposed(result) => Ok(result),
            other => panic!("not proposed: {other:?}"),
        }
    }

    async fn accept(&self, task: &str, position: usize, result: &str, commit: &str) -> Result<()> {
        let decide = Decide {
            touched: None,
            result,
            commit,
            publication: 1,
            checks: &self.shown(task, position).await?,
            verdict: Verdict::Accept {
                despite_checks: true,
            },
            note: "",
        };
        done(self.one.decide(tap(), decide).await?);
        Ok(())
    }

    /// What the decision about the result of this phase rested on.
    async fn rested_on(&self, task: &str, position: usize) -> Result<Option<RestedOn>> {
        let task = self.one.task("home", task).await?.unwrap();
        let result = task.summary.phases[position].result.clone().unwrap();
        Ok(result.decision.unwrap().rested_on)
    }

    fn on<'a>(&'a self, commit: &'a str, name: &'a str) -> CheckOn<'a> {
        CheckOn {
            space: "home",
            project: &self.project,
            commit,
            name,
        }
    }

    /// Runs whatever waits, as the Host does. Each passes and says which program ran.
    async fn run_all(&self) -> Result<Vec<ProjectCheck>> {
        let mut ran = vec![];
        while let Some(next) = self.one.next_check("home", &self.project).await? {
            let on = self.on(&next.commit, &next.name);
            let attempt = self.one.start_check(on, &next.phase).await?.unwrap();
            assert!(self.one.check_is_wanted(on, attempt).await?);
            let runs = self.one.command_of(on, attempt).await?.unwrap();
            let end = (self.one).end_check(on, attempt, CheckState::Pass, &runs.command[0]);
            assert!(end.await?);
            ran.push(runs);
        }
        Ok(ran)
    }

    async fn shown(&self, task: &str, position: usize) -> Result<Vec<CheckShown>> {
        let checks = self.phase(task, position).await?.checks.into_iter();
        Ok(checks.map(|c| (c.name, c.state, c.attempt)).collect())
    }

    /// Each check as its name, state and what it printed.
    async fn seen(&self, task: &str, position: usize) -> Result<Vec<(String, CheckState, String)>> {
        let checks = self.phase(task, position).await?.checks.into_iter();
        Ok(checks.map(|c| (c.name, c.state, c.output)).collect())
    }

    /// What the next worker of the first phase is told about checks.
    async fn heard(&self, task: &str) -> Result<Vec<String>> {
        let waiting = self.phase(task, 0).await?.waiting.into_iter();
        Ok(waiting
            .map(|m| format!("{}: {}", m.text, m.output))
            .collect())
    }

    async fn change(&self, new: &[ProjectCheck], was: &[ProjectCheck]) -> Result<()> {
        let (new, was) = (
            settings("Radio", "main", new),
            settings("Radio", "main", was),
        );
        done(
            (self.one)
                .change_project(tap(), &self.project, new, was)
                .await?,
        );
        Ok(())
    }

    async fn view(&self) -> Result<ProjectView> {
        Ok(self.one.projects("home").await?.remove(0))
    }
}

fn row(name: &str, state: CheckState, output: &str) -> (String, CheckState, String) {
    (name.into(), state, output.into())
}

use CheckState::{Pass, Waiting};

#[tokio::test]
async fn settings_change_only_as_they_were_on_screen() -> Result<()> {
    let first = [check("test", "old")];
    let desk = Desk::open(&first).await?;
    let new = [check("test", "new"), check("lint", "lint")];
    let (was, now) = (
        settings("Radio", "main", &first),
        settings("Wireless", "next", &new),
    );
    let change = async |tap, project: &str, new, was| {
        (desk.one.change_project(tap, project, new, was)).await
    };
    for wrong in [
        settings("Other", "main", &first),
        settings("Radio", "other", &first),
        settings("Radio", "main", &new),
    ] {
        let refused = change(tap(), &desk.project, now, wrong).await?;
        assert_eq!(refused, Tapped::Refused(Refusal::Outdated));
    }
    let missing = change(tap(), "j9", now, was).await?;
    assert_eq!(missing, Tapped::Refused(Refusal::Missing));
    assert_eq!(desk.view().await?.checks, first);

    let tap = tap();
    done(change(tap, &desk.project, now, was).await?);
    let again = change(tap, &desk.project, now, was).await?;
    assert_eq!(again, Tapped::Repeat(desk.project.clone()));
    let view = desk.view().await?;
    assert_eq!((&*view.name, &*view.base), ("Wireless", "next"));
    assert_eq!(view.checks, new);
    assert_eq!(view.repo, "/repo");
    Ok(())
}

#[tokio::test]
async fn a_task_keeps_the_checks_its_design_was_approved_with() -> Result<()> {
    let old = [check("test", "old"), check("gone", "gone")];
    let new = [check("test", "new"), check("lint", "lint")];
    let desk = Desk::open(&old).await?;
    let before = desk.approved("Before").await?;
    let draft = desk.draft("Draft").await?;
    desk.change(&new, &old).await?;

    let older = desk.view().await?.older;
    let expected = OlderChecks {
        task: before.clone(),
        title: "Before".into(),
        checks: old.to_vec(),
    };
    assert_eq!(older, [expected], "a draft has no older checks");
    desk.approve(&draft).await?;
    desk.propose(&before, 0, "base", "c1").await?;
    desk.propose(&draft, 0, "base", "c2").await?;
    assert_eq!(desk.run_all().await?, [old.clone(), new.clone()].concat());

    // Another change does not move it either.
    let third = [check("test", "third")];
    desk.change(&third, &new).await?;
    let old_ones = [row("test", Pass, "old"), row("gone", Pass, "gone")];
    let new_ones = [row("test", Pass, "new"), row("lint", Pass, "lint")];
    assert_eq!(desk.seen(&before, 0).await?, old_ones);
    assert_eq!(desk.seen(&draft, 0).await?, new_ones);
    // Back to where it was, so nothing is older for that task.
    desk.change(&new, &third).await?;
    let older = desk.view().await?.older;
    assert_eq!(older.iter().map(|o| &o.task).collect::<Vec<_>>(), [&before]);
    Ok(())
}

#[tokio::test]
async fn the_owner_brings_a_task_to_the_present_checks() -> Result<()> {
    let old = [check("test", "old"), check("gone", "gone")];
    let new = [check("test", "new"), check("lint", "lint")];
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    let result = desk.propose(&task, 0, "base", "c1").await?;
    desk.run_all().await?;
    let passed = desk.shown(&task, 0).await?;
    desk.change(&new, &old).await?;

    for (now, was) in [(&new, &new), (&old, &old), (&old, &new)] {
        let refused = desk.one.renew_checks(tap(), &task, now, was, None).await?;
        assert_eq!(refused, Tapped::Refused(Refusal::Outdated));
    }
    let missing = desk.one.renew_checks(tap(), "t9", &new, &old, None).await?;
    assert_eq!(missing, Tapped::Refused(Refusal::Missing));

    let tap_it = tap();
    done(
        desk.one
            .renew_checks(tap_it, &task, &new, &old, None)
            .await?,
    );
    let again = desk
        .one
        .renew_checks(tap_it, &task, &new, &old, None)
        .await?;
    assert_eq!(again, Tapped::Repeat(task.clone()));
    assert_eq!(desk.view().await?.older, []);
    // The old pass is about another command.
    let waits = [row("test", Waiting, ""), row("lint", Waiting, "")];
    assert_eq!(desk.seen(&task, 0).await?, waits);
    let decide = Decide {
        touched: None,
        result: &result,
        commit: "c1",
        publication: 1,
        checks: &passed,
        verdict: Verdict::Accept {
            despite_checks: false,
        },
        note: "",
    };
    let late = desk.one.decide(tap(), decide).await?;
    assert_eq!(late, Tapped::Refused(Refusal::Outdated));
    assert_eq!(desk.run_all().await?, new);
    Ok(())
}

/// Its work is kept as it was, also what it was checked with.
#[tokio::test]
async fn a_dropped_task_takes_no_other_checks_until_it_is_taken_up() -> Result<()> {
    let (old, new) = ([check("test", "old")], [check("test", "new")]);
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    desk.propose(&task, 0, "base", "c1").await?;
    desk.change(&new, &old).await?;
    let shown = Dropping {
        publication: 1,
        ..Dropping::default()
    };
    done(desk.one.drop_task(tap(), &task, shown).await?);
    let refused = desk
        .one
        .renew_checks(tap(), &task, &new, &old, None)
        .await?;
    assert_eq!(refused, Tapped::Refused(Refusal::Dropped));
    assert_eq!(desk.view().await?.older, []);
    assert_eq!(desk.run_all().await?, [], "nothing runs for it");

    let shown = TakingUp {
        publication: 1,
        ..TakingUp::default()
    };
    done(desk.one.take_up(tap(), &task, shown).await?);
    assert_eq!(desk.view().await?.older.len(), 1);
    assert_eq!(desk.seen(&task, 0).await?, [row("test", Waiting, "")]);
    done(
        desk.one
            .renew_checks(tap(), &task, &new, &old, None)
            .await?,
    );
    assert_eq!(desk.run_all().await?, new);
    Ok(())
}

/// The review saved nothing of its own, so both phases are on the same commit.
#[tokio::test]
async fn an_accepted_result_keeps_the_checks_it_was_accepted_with() -> Result<()> {
    let old = [check("test", "old")];
    let new = [check("test", "new")];
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    let result = desk.propose(&task, 0, "base", "c1").await?;
    desk.run_all().await?;
    desk.accept(&task, 0, &result, "c1").await?;
    desk.propose(&task, 1, "c1", "c1").await?;
    let shown = desk.shown(&task, 0).await?;
    desk.change(&new, &old).await?;
    done(
        desk.one
            .renew_checks(tap(), &task, &new, &old, None)
            .await?,
    );

    let accepted = [row("test", Pass, "old")];
    assert_eq!(desk.seen(&task, 0).await?, accepted);
    assert_eq!(desk.seen(&task, 1).await?, [row("test", Waiting, "")]);
    assert_eq!(desk.run_all().await?, new);
    assert_eq!(desk.seen(&task, 0).await?, accepted);
    assert_eq!(desk.seen(&task, 1).await?, [row("test", Pass, "new")]);
    let build = desk.phase(&task, 0).await?.id;
    let again = desk.one.rerun_checks(tap(), &build, "c1", &shown).await?;
    assert_eq!(again, Tapped::Refused(Refusal::PhaseDone));
    Ok(())
}

/// The owner did not wait for a check, and then the project got others.
#[tokio::test]
async fn an_accepted_result_keeps_no_check_running_for_good() -> Result<()> {
    let old = [check("test", "old"), check("slow", "slow"), check("z", "z")];
    let new = [check("test", "new")];
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    let result = desk.propose(&task, 0, "base", "c1").await?;
    let build = desk.phase(&task, 0).await?.id;
    let test = desk
        .one
        .start_check(desk.on("c1", "test"), &build)
        .await?
        .unwrap();
    assert!((desk.one.end_check(desk.on("c1", "test"), test, Pass, "old")).await?);
    desk.one
        .start_check(desk.on("c1", "slow"), &build)
        .await?
        .unwrap();
    let decide = Decide {
        touched: None,
        result: &result,
        commit: "c1",
        publication: 1,
        checks: &desk.shown(&task, 0).await?,
        verdict: Verdict::Accept {
            despite_checks: true,
        },
        note: "",
    };
    done(desk.one.decide(tap(), decide).await?);
    desk.change(&new, &old).await?;
    done(
        desk.one
            .renew_checks(tap(), &task, &new, &old, None)
            .await?,
    );
    let kept = [
        row("test", Pass, "old"),
        row("slow", CheckState::Cancelled, ""),
        row("z", CheckState::Cancelled, ""),
    ];
    assert_eq!(desk.seen(&task, 0).await?, kept);
    Ok(())
}

/// The owner did not wait for a check that needs a network, and then took that away from it. The
/// old command must not start as soon as there is room.
#[tokio::test]
async fn a_command_that_nobody_wants_any_more_never_starts() -> Result<()> {
    let old = [check("slow", "slow"), check("net", "old")];
    let new = [check("slow", "slow"), check("net", "new")];
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    let result = desk.propose(&task, 0, "base", "c1").await?;
    let slow = desk.on("c1", "slow");
    let build = desk.phase(&task, 0).await?.id;
    let attempt = desk.one.start_check(slow, &build).await?.unwrap();
    desk.accept(&task, 0, &result, "c1").await?;
    desk.change(&new, &old).await?;
    done(
        desk.one
            .renew_checks(tap(), &task, &new, &old, None)
            .await?,
    );
    desk.one.end_check(slow, attempt, Pass, "slow").await?;
    assert_eq!(desk.run_all().await?, []);
    // The review starts on that commit, and there the new command counts.
    desk.propose(&task, 1, "c1", "c1").await?;
    assert_eq!(desk.run_all().await?, new[1..]);
    Ok(())
}

/// A corrected design brings no other checks with it. The owner takes those with a tap of its own.
#[tokio::test]
async fn a_second_approval_keeps_the_checks_of_the_first() -> Result<()> {
    let (old, new) = ([check("test", "old")], [check("test", "new")]);
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    desk.change(&new, &old).await?;
    done(desk.one.revise(tap(), &task, "# Louder", 1).await?);
    let again = Approve {
        revision: 2,
        newest: 2,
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
    done(desk.one.approve(tap(), &task, again).await?);
    assert_eq!(desk.view().await?.older[0].checks, old);
    desk.propose(&task, 0, "base", "c1").await?;
    assert_eq!(desk.run_all().await?, old);
    Ok(())
}

/// The owner drops the task after the Host looked what comes next, and before that starts. Another task
/// on the same commit needs another command under that name, so it lends neither its place nor its title.
#[tokio::test]
async fn a_check_starts_only_for_a_task_in_use_that_needs_it() -> Result<()> {
    let old = [check("test", "old")];
    let desk = Desk::open(&old).await?;
    let another = desk.approved("Another command").await?;
    desk.propose(&another, 0, "base", "base").await?;
    desk.change(&[check("test", "new")], &old).await?;
    let task = desk.approved("Dropped").await?;
    desk.propose(&task, 0, "base", "base").await?;
    let (other, build) = (
        desk.phase(&another, 0).await?.id,
        desk.phase(&task, 0).await?.id,
    );
    let next = async || desk.one.next_check("home", &desk.project).await;
    assert_eq!(
        next().await?.unwrap().phase,
        build,
        "the only one that it counts for"
    );
    let on = desk.on("base", "test");
    assert_eq!(desk.one.start_check(on, &other).await?, None);

    let dropping = Dropping {
        publication: 1,
        ..Dropping::default()
    };
    done(desk.one.drop_task(tap(), &task, dropping).await?);
    assert_eq!(desk.one.start_check(on, &build).await?, None);
    assert_eq!(next().await?, None);

    let needs = desk.approved("Needs it").await?;
    desk.propose(&needs, 0, "base", "base").await?;
    let next = next().await?.unwrap();
    assert_eq!(next.phase, desk.phase(&needs, 0).await?.id);
    assert_eq!(desk.one.start_check(on, &next.phase).await?, Some(1));

    // One that ran when the project was archived starts over once it is back.
    let shown = desk.one.archiving("home", &desk.project).await?;
    let seen = SeenArchiving {
        newest: shown.newest,
        stops: &[],
        open_tasks: shown.open_tasks,
        pull_requests: &[],
        waited_for_by: &[],
    };
    done(desk.one.archive_project(tap(), &desk.project, seen).await?);
    assert_eq!(desk.one.start_check(on, &next.phase).await?, None);
    assert_eq!(desk.one.next_check("home", &desk.project).await?, None);
    Ok(())
}

/// Two tasks can be on one commit and need different commands under one name.
#[tokio::test]
async fn one_tasks_pass_never_counts_for_another_command() -> Result<()> {
    let old = [check("test", "old")];
    let new = [check("test", "new")];
    let desk = Desk::open(&old).await?;
    let first = desk.approved("First").await?;
    let result = desk.propose(&first, 0, "base", "base").await?;
    desk.run_all().await?;
    desk.accept(&first, 0, &result, "base").await?;
    let kept = desk.approved("Kept").await?;
    desk.propose(&kept, 0, "base", "base").await?;
    assert_eq!(desk.seen(&kept, 0).await?, [row("test", Pass, "old")]);

    desk.change(&new, &old).await?;
    let second = desk.approved("Second").await?;
    desk.propose(&second, 0, "base", "base").await?;
    assert_eq!(desk.seen(&second, 0).await?, [row("test", Waiting, "")]);
    assert_eq!(desk.run_all().await?, new);
    assert_eq!(desk.seen(&second, 0).await?, [row("test", Pass, "new")]);
    // Nobody hears of a pass that belongs to the other command, or what it printed.
    assert_eq!(desk.heard(&second).await?, ["pass: new"]);
    assert_eq!(desk.heard(&kept).await?, [""; 0]);
    assert_eq!(desk.seen(&first, 0).await?, [row("test", Pass, "old")]);
    // Its result is gone, and says so. The owner can run it again.
    assert_eq!(desk.seen(&kept, 0).await?, [row("test", Waiting, "")]);
    let (phase, shown) = (desk.phase(&kept, 0).await?.id, desk.shown(&kept, 0).await?);
    done(desk.one.rerun_checks(tap(), &phase, "base", &shown).await?);
    assert_eq!(desk.run_all().await?, old);
    assert_eq!(desk.seen(&second, 0).await?, [row("test", Waiting, "")]);
    Ok(())
}

#[tokio::test]
async fn a_check_that_nobody_needs_any_more_ends() -> Result<()> {
    let old = [check("test", "old"), check("slow", "slow")];
    let new = [check("test", "new")];
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    desk.propose(&task, 0, "base", "c1").await?;
    let (test, slow) = (desk.on("c1", "test"), desk.on("c1", "slow"));
    let build = desk.phase(&task, 0).await?.id;
    let one = desk.one.start_check(test, &build).await?.unwrap();
    let two = desk.one.start_check(slow, &build).await?.unwrap();
    desk.change(&new, &old).await?;
    assert!(desk.one.check_is_wanted(test, one).await?);
    assert_eq!(
        desk.one.command_of(slow, two).await?,
        Some(check("slow", "slow"))
    );

    done(
        desk.one
            .renew_checks(tap(), &task, &new, &old, None)
            .await?,
    );
    for (on, attempt) in [(test, one), (slow, two)] {
        assert!(!desk.one.check_is_wanted(on, attempt).await?);
    }
    assert_eq!(desk.one.command_of(test, one).await?, None);
    // A late report of the old command says nothing about the new one.
    assert!(!desk.one.end_check(test, one, Pass, "old").await?);
    assert_eq!(desk.run_all().await?, new);
    assert_eq!(desk.seen(&task, 0).await?, [row("test", Pass, "new")]);
    Ok(())
}

/// Takes away everything that this change and later ones added to the database, which leaves a
/// store as the version before made it.
const AS_BEFORE: &str = "DROP VIEW ran_on; DROP TABLE plugin_runs; DROP TABLE plugin_accounts; DROP TABLE plugins; DROP TRIGGER projects_settings; DROP TRIGGER task_checks_insert;
    DROP TRIGGER task_checks_delete; DROP VIEW check_states; DROP VIEW checks_of;
    DROP TABLE result_checks; DROP TABLE check_commands; DROP TABLE task_checks;
    PRAGMA user_version = 2;";

/// The number of the data, and everything that `schema.sql` and `host.sql` make.
const MADE: &str = "SELECT (SELECT user_version FROM pragma_user_version),
    group_concat(sql, char(10) ORDER BY name) FROM sqlite_master";

#[tokio::test]
async fn data_from_before_reads_as_it_did() -> Result<()> {
    let old = [check("test", "old"), check("lint", "lint")];
    let new = [check("test", "new")];
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    let result = desk.propose(&task, 0, "base", "c1").await?;
    desk.run_all().await?;
    desk.accept(&task, 0, &result, "c1").await?;
    desk.propose(&task, 1, "c1", "c2").await?;
    let review = desk.phase(&task, 1).await?.id;
    let open = desk
        .one
        .start_check(desk.on("c2", "test"), &review)
        .await?
        .unwrap();
    let ended = (desk.one).end_check(desk.on("c2", "test"), open, CheckState::Fail, "No.");
    assert!(ended.await?);
    let before = desk.one.task("home", &task).await?;
    let made: (i64, String) = sqlx::query_as(MADE).fetch_one(&desk.raw).await?;
    sqlx::raw_sql(AS_BEFORE).execute(&desk.raw).await?;

    let desk = Desk {
        one: Store::open(&desk.dir.path().join("orchard.db")).await?,
        ..desk
    };
    let now: (i64, String) = sqlx::query_as(MADE).fetch_one(&desk.raw).await?;
    assert_eq!(now, made);
    assert_eq!(desk.one.task("home", &task).await?, before);
    let accepted = [row("test", Pass, "old"), row("lint", Pass, "lint")];
    assert_eq!(desk.seen(&task, 0).await?, accepted);
    let under_way = [
        row("test", CheckState::Fail, "No."),
        row("lint", Waiting, ""),
    ];
    assert_eq!(desk.seen(&task, 1).await?, under_way);

    // The first change writes down what those results were about.
    desk.change(&new, &old).await?;
    assert_eq!(desk.seen(&task, 0).await?, accepted);
    assert_eq!(desk.seen(&task, 1).await?, under_way);
    assert_eq!(desk.run_all().await?, [check("lint", "lint")]);
    done(
        desk.one
            .renew_checks(tap(), &task, &new, &old, None)
            .await?,
    );
    assert_eq!(desk.seen(&task, 0).await?, accepted);
    assert_eq!(desk.seen(&task, 1).await?, [row("test", Waiting, "")]);
    assert_eq!(desk.run_all().await?, new);
    Ok(())
}

#[tokio::test]
async fn a_check_with_a_network_is_another_check() -> Result<()> {
    let old = [check("test", "old")];
    let mut open = check("test", "old");
    open.loopback = true;
    let desk = Desk::open(&old).await?;
    let task = desk.approved("Volume").await?;
    desk.propose(&task, 0, "base", "c1").await?;
    desk.run_all().await?;
    let stored: String = sqlx::query_scalar("SELECT checks FROM projects")
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(stored, r#"[["test",["old"]]]"#, "as it was always stored");
    let passed = [row("test", Pass, "old")];
    assert_eq!(desk.seen(&task, 0).await?, passed);

    let open = [open];
    desk.change(&open, &old).await?;
    assert_eq!(desk.view().await?.checks, open);
    assert_eq!(desk.seen(&task, 0).await?, passed);
    done(
        desk.one
            .renew_checks(tap(), &task, &open, &old, None)
            .await?,
    );
    assert_eq!(desk.seen(&task, 0).await?, [row("test", Waiting, "")]);
    assert_eq!(desk.run_all().await?, open);
    Ok(())
}

#[tokio::test]
async fn data_number_14_gets_a_place_for_how_to_try_a_result() -> Result<()> {
    let desk = Desk::open(&[check("test", "test")]).await?;
    let task = desk.approved("Volume").await?;
    // The page can send this approval once more after the upgrade.
    let stored: String =
        sqlx::query_scalar("SELECT what FROM commands WHERE what LIKE '%approve%'")
            .fetch_one(&desk.raw)
            .await?;
    let always = format!(r#"[["approve","{task}",1,1,0,0],[[],[],[]]]"#);
    assert_eq!(stored, always, "as it was always stored");
    let made: (i64, String) = sqlx::query_as(MADE).fetch_one(&desk.raw).await?;
    // Its view of the phases said nothing of those that were left out.
    let before = "DROP TABLE how_to_try; DROP VIEW task_results; DROP VIEW left_out_now;
        DROP TABLE left_out; DROP VIEW phase_facts; CREATE VIEW phase_facts AS SELECT 'old' AS space;
        PRAGMA user_version = 14;";
    desk.make_older(before).await?;
    let desk = Desk {
        one: Store::open(&desk.dir.path().join("orchard.db")).await?,
        ..desk
    };
    let now: (i64, String) = sqlx::query_as(MADE).fetch_one(&desk.raw).await?;
    assert_eq!(now, made);
    let how = HowToTry {
        command: vec!["vite".into()],
        opens: "/needs".into(),
        note: String::new(),
    };
    let kept = async || -> Result<_> { Ok(desk.one.projects("home").await?.remove(0).how_to_try) };
    assert_eq!(kept().await?, None);
    let set = desk
        .one
        .set_how_to_try(tap(), &desk.project, Some(&how), None);
    done(set.await?);
    assert_eq!(kept().await?.as_ref(), Some(&how));
    // Whose page shows something else changes nothing.
    let blind = desk.one.set_how_to_try(tap(), &desk.project, None, None);
    assert_eq!(blind.await?, Refusal::Outdated.into());
    let nowhere = desk.one.set_how_to_try(tap(), "nowhere", Some(&how), None);
    assert_eq!(nowhere.await?, Refusal::Missing.into());
    assert_eq!(kept().await?.as_ref(), Some(&how));
    Ok(())
}

/// A run from before says nothing about what was asked for, and a tap from before can come again.
#[tokio::test]
async fn data_number_17_gets_a_place_for_what_a_tool_is_asked_for() -> Result<()> {
    let desk = Desk::open(&[check("test", "test")]).await?;
    let task = desk.approved("Volume").await?;
    let phase = desk.phase(&task, 0).await?.id;
    let order = Order {
        account: "codex",
        publication: 1,
        plan: 0,
        pause: PauseShown::default(),
        policy: OPEN,
        reach: Reach::HostOnly,
        asks: &orchard_store::Asks::NOTHING,
    };
    let started = desk.one.start(tap(), &phase, "base", &[], &[], order);
    let worker = done(started.await?).worker;
    let stored: String =
        sqlx::query_scalar("SELECT what FROM commands WHERE what LIKE '%\"start\"%'")
            .fetch_one(&desk.raw)
            .await?;
    let always = format!(r#"[["start","{phase}","base"],["codex",1,0],[[],[]]]"#);
    assert_eq!(stored, always, "as it was always stored");
    let before = "DROP TRIGGER interrupts_lead_changed; DROP TRIGGER limit_choices_end;
        DROP TRIGGER limits_account;
        DROP TRIGGER an_answer_is_about_a_finding; DROP TRIGGER an_answer_is_about_a_change;
        DROP TABLE plan_limits;
        ALTER TABLE runs DROP COLUMN asked_model; ALTER TABLE runs DROP COLUMN asked_effort;
        ALTER TABLE beforehand DROP COLUMN asked_model; ALTER TABLE beforehand DROP COLUMN asked_effort;
        ALTER TABLE projects DROP COLUMN lead_model; ALTER TABLE projects DROP COLUMN lead_effort;
        ALTER TABLE accounts DROP COLUMN by_use; ALTER TABLE accounts DROP COLUMN choice;
        ALTER TABLE results DROP COLUMN findings; ALTER TABLE log_lines DROP COLUMN from_room;
        ALTER TABLE log_lines DROP COLUMN goes_on; ALTER TABLE log_lines DROP COLUMN step;
        ALTER TABLE log_lines DROP COLUMN whole;
        DROP TRIGGER plugin_runs_steered; ALTER TABLE plugin_runs DROP COLUMN steered;";
    let lead = desk
        .one
        .set_lead(tap(), &desk.project, Some("codex"), false, None, None);
    done(lead.await?);
    let stored: String =
        sqlx::query_scalar("SELECT what FROM commands WHERE what LIKE '%\"lead\"%'")
            .fetch_one(&desk.raw)
            .await?;
    let always = format!(r#"["lead","{}","codex",false,null,null]"#, desk.project);
    assert_eq!(stored, always, "as it was always stored");
    // The owner's choices about accounts stay, also about one that is paid by use.
    let (none, no_limit) = (Budget::NotSet, Budget::NoLimit);
    let claude = AccountKind::Claude;
    let known = (desk.one).know_account("home", "work", "Work", claude, false, None);
    known.await?;
    done(desk.one.set_budget(tap(), "work", no_limit, none).await?);
    let choices = desk.one.accounts("home").await?;
    // One of number 0 is from before there were numbers.
    for number in [21, 19, 17, 0] {
        let back = format!("{before} PRAGMA user_version = {number};");
        desk.make_older(&back).await?;
        let store = Store::open(&desk.dir.path().join("orchard.db")).await?;
        let asks = store.standing(&worker).await?.unwrap().asks;
        assert_eq!(asks, orchard_store::Asks::NOTHING);
        // What stood in a log is no line of a closed room afterwards, and a new one can be.
        let last = store.log(&worker, &[(LogKind::Orchard, "Old"), (LogKind::Room, "Up")]);
        let lines = store.log_after("home", &phase, last.await? - 2, 9).await?;
        let kinds: Vec<_> = lines.iter().map(|line| line.kind).collect();
        assert_eq!(kinds, [LogKind::Orchard, LogKind::Room]);
        // The earlier lines have no step, and a new one keeps its long texts apart.
        assert!(
            lines
                .iter()
                .all(|line| line.step.is_none() && !line.goes_on)
        );
        let [short, whole] = [r#"{"id":"a"}"#, r#"{"id":"a","got":"long"}"#];
        let ran = NewLine {
            step: Some(short.into()),
            whole: Some(whole.into()),
            ..NewLine::from((LogKind::Orchard, "New"))
        };
        store.log_steps(&worker, &[ran]).await?;
        let new = store.log_before("home", &phase, None, 1).await?;
        assert_eq!((new[0].step.as_deref(), new[0].more), (Some(short), true));
        let read = store.whole_step("home", &phase, new[0].n).await?;
        assert_eq!(read.as_deref(), Some(whole));
        let lines = store.log_after("home", &phase, 0, 99).await?;
        let of_room = lines.iter().filter(|line| line.kind == LogKind::Room);
        assert_eq!(of_room.count(), 1, "the earlier ones lost the column");
        assert_eq!(store.chosen_before("home", &task).await?, []);
        let columns: Vec<String> = sqlx::query_scalar(
            "SELECT m.name || '.' || c.name FROM sqlite_master m, pragma_table_info(m.name) c
            WHERE m.type='table' AND c.name IN
            ('asked_model','asked_effort','lead_model','lead_effort','by_use','steered')
            ORDER BY m.name, c.name",
        )
        .fetch_all(&desk.raw)
        .await?;
        assert_eq!(
            columns,
            [
                "accounts.by_use",
                "beforehand.asked_effort",
                "beforehand.asked_model",
                "plan_limits.asked_model",
                "plugin_runs.steered",
                "projects.lead_effort",
                "projects.lead_model",
                "runs.asked_effort",
                "runs.asked_model",
            ],
            "upgrading from version {number}"
        );
        assert_eq!(store.accounts("home").await?, choices);
        store.close().await;
    }
    // The first start tells which ones are paid by use. A yes from then on stays at an update.
    let store = Store::open(&desk.dir.path().join("orchard.db")).await?;
    let known = async |store: &Store| -> Result<_> {
        let known = store.know_account("home", "work", "Work", claude, false, Some("a"));
        known.await?;
        let all = store.accounts("home").await?;
        Ok(all.into_iter().find(|one| one.id == "work").unwrap())
    };
    let work = known(&store).await?;
    assert_eq!((work.balanced, work.budget), (false, no_limit));
    let shown = work.by_use.unwrap();
    done((store.set_starts(tap(), "work", true, &shown)).await?);
    store.close().await;
    let before = "ALTER TABLE accounts DROP COLUMN choice; PRAGMA user_version = 21;";
    desk.make_older(before).await?;
    let store = Store::open(&desk.dir.path().join("orchard.db")).await?;
    let work = known(&store).await?;
    assert_eq!((work.balanced, work.budget), (true, no_limit));
    assert_eq!(work.by_use.unwrap().mark, "a");
    Ok(())
}

/// The code of somebody else: one commit, and only the checks that the owner chose for it.
#[tokio::test]
async fn a_review_keeps_its_commit_and_its_checks() -> Result<()> {
    let page = ProjectCheck {
        loopback: true,
        ..check("page", "page")
    };
    let old = [check("test", "test"), page.clone()];
    let new = [check("test", "other")];
    let desk = Desk::open(&old).await?;
    let phase = |read_only| NewPhase {
        name: "Review",
        purpose: "",
        proof: "",
        read_only,
        review: true,
        part_of: None,
        parallel: false,
        shares_agent: false,
        designs: false,
        skills: &[],
    };
    let start = async |tap, read_only, checks: &[ProjectCheck]| {
        let task = NewTask {
            project: &desk.project,
            title: "Review #12",
            outcome: "Safe",
            design: "# Look",
            workflow: "w",
            snapshot: "{}",
            phases: &[phase(read_only)],
            initiative: None,
            optional: &[],
            advice: &[],
        };
        let review = NewReview {
            host: "github.com",
            scope: "tide/timer",
            name: "12",
            version: "theirs",
            base: "base",
            read_at: 1,
            author: None,
            whose: Whose::OthersCopy(None),
            checks,
        };
        let order = Order {
            account: "codex",
            publication: 0,
            plan: 0,
            pause: PauseShown::default(),
            policy: OPEN,
            reach: Reach::HostOnly,
            asks: &orchard_store::Asks::NOTHING,
        };
        (desk
            .one
            .create_review(tap, &desk.project, "sent", Some((task, review)), order))
        .await
    };
    for (read_only, checks, why) in [
        (false, &old[..1], Refusal::Missing),
        (true, &old, Refusal::Outdated),
        (true, &old[1..], Refusal::Outdated),
        // The same name, with another command than the one on screen.
        (true, &new, Refusal::Outdated),
    ] {
        let refused = start(tap(), read_only, checks).await?;
        assert_eq!(refused, Tapped::Refused(why), "{checks:?}");
    }
    assert_eq!(desk.one.task_lines("home", None).await?, []);

    let once = tap();
    let (task, handed) = done(start(once, true, &old[..1]).await?);
    assert_eq!(
        start(once, true, &old[..1]).await?,
        Tapped::Repeat(task.clone())
    );
    assert_eq!(handed.files, "theirs");
    let standing = desk.one.standing(&handed.worker).await?.unwrap();
    assert_eq!(standing.before.as_deref(), Some("base"));
    let saving = |files| Saving {
        after: 0,
        files,
        note: "",
        handled: &[],
    };
    let worker = &handed.worker;
    let other = desk
        .one
        .finish(worker, saving("mine"), "Done", &[], Some(Word::Clear))
        .await;
    assert!(
        other
            .unwrap_err()
            .to_string()
            .contains("a review keeps the commit")
    );
    let finished = desk
        .one
        .finish(worker, saving("theirs"), "Done", &[], Some(Word::Clear))
        .await?;
    assert!(matches!(finished, Finished::Proposed(_)), "{finished:?}");

    desk.change(&new, &old).await?;
    let refused = desk
        .one
        .renew_checks(tap(), &task, &new, &old, None)
        .await?;
    assert_eq!(refused, Tapped::Refused(Refusal::ReviewKeepsChecks));
    assert_eq!(desk.view().await?.older, [], "nothing to bring up to date");
    assert_eq!(desk.run_all().await?, [check("test", "test")]);

    let (task, handed) = done(start(tap(), true, &[]).await?);
    let done = saving("theirs");
    desk.one
        .finish(&handed.worker, done, "Done", &[], Some(Word::Clear))
        .await?;
    assert_eq!(desk.run_all().await?, [], "the owner wanted none");
    let review = desk.one.task("home", &task).await?.unwrap().review.unwrap();
    assert!(review.follows.is_some() && review.checks.is_empty());
    Ok(())
}

/// A task from before keeps its review as it was. One made since then needs the word.
#[tokio::test]
async fn data_from_before_a_review_had_a_word_goes_on_without_one() -> Result<()> {
    let desk = Desk::open(&[]).await?;
    let old = desk.approved("Volume").await?;
    let before = "DROP VIEW one_agent; DROP TRIGGER a_review_is_about_one_design;
        DROP TRIGGER an_answer_is_about_a_change;
        DROP TRIGGER drafts_accepted; DROP TRIGGER drafts_left_out; DROP TRIGGER drafts_insert;
        DROP TRIGGER access_accepted; DROP TRIGGER access_skipped; DROP TRIGGER access_done;
        DROP VIEW accepted_tasks; DROP VIEW link_phases; DROP VIEW check_states; DROP VIEW task_results; DROP VIEW phase_facts;
        DROP VIEW left_out_now; DROP VIEW step_results; DROP VIEW unfinished_reviews; ALTER TABLE phases DROP COLUMN parallel;
        ALTER TABLE phases DROP COLUMN shares_agent;
        ALTER TABLE phases DROP COLUMN review; ALTER TABLE results DROP COLUMN review;
        PRAGMA user_version = 22;";
    desk.make_older(before).await?;
    let desk = Desk {
        one: Store::open(&desk.dir.path().join("orchard.db")).await?,
        ..desk
    };
    let new = desk.approved("Tone").await?;
    for (task, is_review) in [(&old, false), (&new, true)] {
        let built = desk.propose(task, 0, "base", "c1").await?;
        desk.accept(task, 0, &built, "c1").await?;
        let phase = desk.phase(task, 1).await?;
        assert_eq!(phase.review, is_review);
        let order = Order {
            account: "codex",
            publication: 1,
            pause: PauseShown::default(),
            plan: 0,
            policy: OPEN,
            reach: Reach::HostOnly,
            asks: &orchard_store::Asks::NOTHING,
        };
        let earlier = [built];
        let started = (desk.one).start(tap(), &phase.id, "c1", &earlier, &[], order);
        let worker = done(started.await?).worker;
        let finish = async |word| {
            let saving = Saving {
                after: 0,
                files: "c1",
                note: "",
                handled: &[],
            };
            (desk.one)
                .finish(&worker, saving, "Read it", &[], word)
                .await
        };
        let (misfit, wrong, right) = match is_review {
            true => (Misfit::Missing, None, Some(Word::Clear)),
            false => (Misfit::NoReview, Some(Word::Clear), None),
        };
        assert_eq!(finish(wrong).await?, Finished::Misfit(misfit));
        // Only a review has a list of findings.
        let saving = Saving {
            after: 0,
            files: "c1",
            note: "",
            handled: &[],
        };
        let listed = [Finding {
            weight: Weight::Small,
            place: None,
            text: "A word".into(),
            evidence: "Read it".into(),
        }];
        if !is_review {
            let review = (desk.one).finish_review(
                &worker,
                saving,
                "Read it",
                &[],
                right,
                None,
                &listed,
                None,
                &[],
            );
            assert_eq!(review.await?, Finished::NoList);
        }
        assert_eq!(desk.phase(task, 1).await?.save, None, "nothing was saved");
        let Finished::Proposed(result) = finish(right).await? else {
            panic!("not proposed")
        };
        assert_eq!(finish(right).await?, Finished::Already(result));
        let task = desk.one.task("home", task).await?.unwrap();
        let result = task.summary.phases[1].result.as_ref().unwrap();
        assert_eq!(result.review, right);
    }
    Ok(())
}

#[tokio::test]
async fn a_decision_keeps_what_it_rested_on() -> Result<()> {
    let desk = Desk::open(&[check("test", "test")]).await?;
    let task = desk.approved("Louder").await?;
    let built = desk.propose(&task, 0, "base", "c1").await?;
    desk.accept(&task, 0, &built, "c1").await?;
    let waited = RestedOn {
        setting: None,
        checks: vec![("test".into(), Waiting, 0)],
        reviews: vec![],
    };
    assert_eq!(desk.rested_on(&task, 0).await?, Some(waited.clone()));

    desk.run_all().await?;
    let review = desk.propose(&task, 1, "c1", "c1").await?;
    desk.accept(&task, 1, &review, "c1").await?;
    let passed = RestedOn {
        setting: None,
        checks: desk.shown(&task, 1).await?,
        reviews: vec![(review, Word::Clear)],
    };
    assert_eq!(passed.checks[0].1, Pass);
    // The check has passed since, and the first decision is still about one that waited.
    assert_eq!(desk.rested_on(&task, 0).await?, Some(waited));
    assert_eq!(desk.rested_on(&task, 1).await?, Some(passed));

    // As it was before Orchard kept this.
    sqlx::query("DELETE FROM result_decisions")
        .execute(&desk.raw)
        .await?;
    assert_eq!(desk.rested_on(&task, 1).await?, None);
    Ok(())
}
