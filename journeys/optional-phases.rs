// Guards rights, tap, data: what is off never starts, a tap approves exactly the choice on screen, and no work is lost by it
// Runs with: rights
// In Orchard: yes
//! A workflow leaves a phase or a step to the owner. It is off until an approval switches it on, and what
//! is off is not there for anybody. The Host and the workers are stand-ins.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use std::collections::BTreeSet;

use desk::*;
use orchard_core::{phase::Status, point::Point, question::State, tries::Next, wait::Step};
use orchard_store::{
    Advice, Approve, ByItself, ChangesShown, CheckOn, CheckState, Chosen, Decide, Finished, Fixed,
    Handed, NewPhase, NewProject, NewSending, NewTask, NewWait, Optional, Order, Part, PauseShown,
    Published, Refusal, Saving, Shown, StartsShown, Tapped, Undoes, UpstreamView, Verdict, Waiting,
    WaitsFor,
};
use outside::Letter;
use sqlx::Result;

const ROLLOUT: (Part, &str) = (Part::Phase, "Rollout");
const LOGS: (Part, &str) = (Part::Step, "Check the logs");
/// Each step with its phase. The last one shows what comes after something that was left out.
const STEPS: [(&str, &str); 4] = [
    ("Build", "Build"),
    ("Switch it on", "Rollout"),
    ("Check the logs", "Rollout"),
    ("Report", "Report"),
];

fn chosen(rollout: bool, logs: bool) -> Vec<Chosen> {
    let one = |(part, name): (Part, &str), on| Chosen {
        part,
        name: name.into(),
        on,
    };
    vec![one(ROLLOUT, rollout), one(LOGS, logs)]
}

/// The task's own numbers for the next approval of the same design.
async fn approves(
    desk: &Desk,
    task: &str,
    chosen: &[Chosen],
    starts: Option<&[(String, i64)]>,
) -> Result<Tapped<Published>> {
    approves_with(desk, tap(), task, chosen, starts, &[]).await
}

/// `outdates` are the results that nobody decided yet.
async fn approves_with(
    desk: &Desk,
    tap: orchard_store::Tap<'_>,
    task: &str,
    chosen: &[Chosen],
    starts: Option<&[(String, i64)]>,
    outdates: &[String],
) -> Result<Tapped<Published>> {
    approves_with_tries(desk, tap, task, chosen, starts, outdates, (0, &[])).await
}

async fn approves_with_tries(
    desk: &Desk,
    tap: orchard_store::Tap<'_>,
    task: &str,
    chosen: &[Chosen],
    starts: Option<&[(String, i64)]>,
    outdates: &[String],
    (tries, agents): (i64, &[orchard_store::StepAgent]),
) -> Result<Tapped<Published>> {
    let view = desk.store.task("home", task).await?.unwrap();
    let from = desk.starts_from().await?;
    let shown = Approve {
        revision: 1,
        newest: 1,
        publication: view.summary.publication.map_or(0, |one| one.number),
        plan: desk.plan(task).await?.version,
        accepted: 0,
        closes: &[],
        stops: &[],
        outdates,
        left_out: None,
        review: None,
        starts: starts.map(|phases| ByItself {
            agents,
            account: "codex",
            phases,
            policy: order().policy,
            signed_in: Some("drew"),
            before: StartsShown::default(),
            asks: &orchard_store::Asks::NOTHING,
            pause: PauseShown::default(),
            keep: false,
            starts_from: &from,
            tries,
            checks_accept: None,
            request_checks: false,
        }),
        drafts: None,
        optional: chosen,
        rollouts: &[],
        changes: ChangesShown::default(),
    };
    desk.store.approve(tap, task, shown).await
}

/// The first approval, with nothing that starts by itself.
fn first(chosen: &[Chosen]) -> Approve<'_> {
    Approve {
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
        optional: chosen,
        rollouts: &[],
        changes: ChangesShown::default(),
    }
}

/// Its design recommends the rollout and advises against the step in it.
async fn task(desk: &Desk, title: &str) -> Result<String> {
    let phase = |(name, part_of)| NewPhase {
        name,
        purpose: "",
        proof: "",
        read_only: name == LOGS.1,
        review: false,
        part_of: Some(part_of),
        parallel: false,
        shares_agent: false,
        designs: false,
        skills: &[],
    };
    let parts = [ROLLOUT, LOGS];
    let optional = parts.map(|(part, name)| Optional {
        part,
        name: name.into(),
        worth: "When members get it behind a flag.".into(),
    });
    let advice = parts.map(|(part, name)| Advice {
        part,
        name: name.into(),
        on: part == Part::Phase,
        why: format!("Because of {name}"),
    });
    let new = NewTask {
        project: &desk.project,
        title,
        outcome: "",
        design: "",
        workflow: "feature",
        snapshot: "{}",
        phases: &STEPS.map(phase),
        initiative: None,
        optional: &optional,
        advice: &advice,
    };
    Ok(done(desk.store.create_task(tap(), new, None).await?))
}

/// What a page lists of it, and what is off.
async fn on_and_off(desk: &Desk, task: &str) -> Result<(Vec<String>, Vec<String>)> {
    let view = desk.store.task("home", task).await?.unwrap();
    let on: Vec<_> = (view.summary.phases.iter())
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(view.phases.len(), on.len());
    let lines = desk.store.tasks("home").await?;
    let line = lines.iter().find(|line| line.id == task).unwrap();
    assert!(
        line.phases.iter().map(|p| &p.name).eq(&on),
        "a list shows the same"
    );
    let off = view.summary.off.into_iter().map(|step| step.name);
    Ok((on, off.collect()))
}

async fn fixed(desk: &Desk, task: &str) -> Result<[Option<Fixed>; 2]> {
    let view = desk.store.task("home", task).await?.unwrap();
    let all: Vec<_> = view.optional.iter().map(|one| one.fixed).collect();
    Ok(all.try_into().unwrap())
}

/// The ID of a step, whether it is on or off.
async fn id(desk: &Desk, task: &str, name: &str) -> Result<String> {
    let id = sqlx::query_scalar("SELECT id FROM phases WHERE task=? AND name=?");
    id.bind(task).bind(name).fetch_one(&desk.raw).await
}

/// Runs a step under the newest approval and accepts it.
async fn does(desk: &Desk, task: &str, name: &str) -> Result<String> {
    let view = desk.store.task("home", task).await?.unwrap().summary;
    let publication = view.publication.unwrap().number;
    let order = Order {
        publication,
        plan: desk.plan(task).await?.version,
        ..order()
    };
    let phase = id(desk, task, name).await?;
    let start = (desk.store).start(tap(), &phase, "base", &[], &[], order);
    let handed = done(start.await?);
    desk.store.lease(&handed.worker, order_policy()).await?;
    let result = desk.propose(&handed).await?;
    let decide = Decide {
        touched: None,
        result: &result,
        commit: "base",
        publication,
        checks: &[],
        verdict: Verdict::Accept {
            despite_checks: false,
        },
        note: "",
    };
    done(desk.store.decide(tap(), decide).await?);
    Ok(result)
}

fn order_policy() -> orchard_core::RoutePolicy {
    order().policy
}

async fn is_refused(desk: &Desk, task: &str, name: &str, publication: i64) -> Result<bool> {
    let order = Order {
        publication,
        ..order()
    };
    let phase = id(desk, task, name).await?;
    let start = (desk.store).start(tap(), &phase, "base", &[], &[], order);
    Ok(matches!(start.await?, Tapped::Refused(_)))
}

#[tokio::test]
async fn everything_optional_is_off_until_the_owner_switches_it_on() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    // The design says yes to the rollout, and that switches nothing on.
    let (on, off) = on_and_off(&desk, &task).await?;
    assert_eq!(on, ["Build", "Report"]);
    assert_eq!(off, ["Switch it on", "Check the logs"]);
    let view = desk.store.task("home", &task).await?.unwrap();
    let says: Vec<_> = (view.optional.iter())
        .map(|one| (one.advice.as_ref().unwrap().on, one.on))
        .collect();
    assert_eq!(says, [(true, None), (false, None)]);

    done(approves(&desk, &task, &chosen(false, false), None).await?);
    assert_eq!(on_and_off(&desk, &task).await?.0, ["Build", "Report"]);
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let (on, off) = on_and_off(&desk, &task).await?;
    assert_eq!(on, ["Build", "Switch it on", "Report"]);
    assert_eq!(off, ["Check the logs"]);
    // Each needs its own yes, and a step also that of its phase.
    done(approves(&desk, &task, &chosen(false, true), None).await?);
    assert_eq!(on_and_off(&desk, &task).await?.0, ["Build", "Report"]);
    done(approves(&desk, &task, &chosen(true, true), None).await?);
    assert_eq!(
        on_and_off(&desk, &task).await?.0,
        STEPS.map(|(name, _)| name)
    );
    Ok(())
}

/// The approval holds for one choice for each, so a page that shows others, or none, approves nothing.
#[tokio::test]
async fn a_tap_that_does_not_choose_each_one_approves_nothing() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    let [rollout, logs]: [Chosen; 2] = chosen(true, true).try_into().unwrap();
    let unknown = Chosen {
        name: "Announce".into(),
        ..rollout.clone()
    };
    // The step has this name, and no phase does.
    let other_part = Chosen {
        part: Part::Phase,
        ..logs.clone()
    };
    let twice = Chosen {
        on: false,
        ..rollout.clone()
    };
    let wrong = [
        vec![],
        vec![rollout.clone()],
        vec![rollout.clone(), logs.clone(), unknown],
        vec![rollout.clone(), other_part],
        vec![rollout.clone(), logs.clone(), twice],
    ];
    for wrong in wrong {
        let refused = approves(&desk, &task, &wrong, None).await?;
        assert!(matches!(refused, Tapped::Refused(_)), "{wrong:?}");
    }
    let view = desk.store.task("home", &task).await?.unwrap();
    assert!(view.summary.publication.is_none());

    // One request is for one choice, also if all else that it says is the same.
    let yes = chosen(true, false);
    done((desk.store.approve(named("yes"), &task, first(&yes))).await?);
    let count = "SELECT count(*) FROM optional_choices WHERE is_on=1";
    for _ in 0..2 {
        let other = chosen(true, true);
        let other = desk.store.approve(named("yes"), &task, first(&other));
        let other = other.await?;
        assert!(matches!(other, Tapped::Refused(_)), "{other:?}");
        let on: i64 = sqlx::query_scalar(count).fetch_one(&desk.raw).await?;
        assert_eq!(on, 1);
    }

    // A task without anything optional takes no choice either.
    let plain = desk.task("Plain").await?;
    let refused = approves(&desk, &plain, &chosen(true, true), None).await?;
    assert!(matches!(refused, Tapped::Refused(_)));
    done(approves(&desk, &plain, &[], None).await?);
    Ok(())
}

/// Another choice begins the work anew like another design, so it closes what is open, as the page said.
#[tokio::test]
async fn another_choice_closes_the_open_questions_that_were_on_screen() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    let question = desk.ask(&task).await?;
    let unseen = approves(&desk, &task, &chosen(true, false), None).await?;
    assert!(matches!(unseen, Tapped::Refused(_)), "{unseen:?}");
    assert_eq!(on_and_off(&desk, &task).await?.0, ["Build", "Report"]);

    let view = desk.store.task("home", &task).await?.unwrap();
    assert!(view.edit.is_none(), "it is the same design");
    assert_eq!(view.closes, std::slice::from_ref(&question));
    let choice = chosen(true, false);
    let seen = Approve {
        publication: 1,
        accepted: 0,
        closes: &[(question.clone(), 1)],
        ..first(&choice)
    };
    done(desk.store.approve(tap(), &task, seen).await?);
    let (on, _) = on_and_off(&desk, &task).await?;
    assert_eq!(on, ["Build", "Switch it on", "Report"]);
    let question = desk.store.request("home", &question).await?.unwrap();
    assert_eq!(question.state, State::Closed);
    Ok(())
}

#[tokio::test]
async fn nobody_works_on_what_is_off_whoever_asks_for_it() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    let off = id(&desk, &task, "Switch it on").await?;
    // It cannot be named among what starts by itself, and neither can a step of another task.
    let build = id(&desk, &task, "Build").await?;
    let starts = [(build.clone(), 0), (off.clone(), 0)];
    let refused = approves(&desk, &task, &chosen(false, false), Some(&starts)).await?;
    assert!(matches!(refused, Tapped::Refused(_)), "{refused:?}");
    let other = desk.task("Other").await?;
    let starts = [
        (build.clone(), 0),
        (desk.phases(&other).await?[0].0.clone(), 0),
    ];
    let refused = approves(&desk, &task, &chosen(false, false), Some(&starts)).await?;
    assert!(matches!(refused, Tapped::Refused(_)), "{refused:?}");
    let once_more = [(build.clone(), 1)];
    let refused = approves(&desk, &task, &chosen(false, false), Some(&once_more)).await?;
    assert!(matches!(refused, Tapped::Refused(_)), "it never ran");
    done(approves(&desk, &task, &chosen(false, false), Some(&starts[..1])).await?);
    let handed = (desk.store.to_start("home").await?).into_iter();
    assert_eq!(handed.map(|one| one.phase).collect::<Vec<_>>(), [build]);

    does(&desk, &task, "Build").await?;
    assert!(is_refused(&desk, &task, "Switch it on", 1).await?);
    // The database says so itself, whatever way a worker would come.
    let columns =
        "SELECT group_concat(iif(name='phase','?1',name)) FROM pragma_table_info('workers')";
    let columns: String = sqlx::query_scalar(columns).fetch_one(&desk.raw).await?;
    let copy = format!("INSERT INTO workers SELECT {columns} FROM workers LIMIT 1");
    let copied = sqlx::query(&copy).bind(&off).execute(&desk.raw).await;
    let why = copied.unwrap_err().to_string();
    assert!(why.contains("did not switch on"), "{why}");
    Ok(())
}

/// The next step begins from the last one that is on, and the task ends without the others.
#[tokio::test]
async fn what_is_off_holds_nothing_up() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    let next = desk.ready("Next").await?;
    let waits = [until(&task, Point::Accepted)];
    desk.set(&next, None, &waits).await?.unwrap();
    // What another one waits for at a step that is off holds back whatever comes next here.
    let other = desk.ready("Other").await?;
    let at_what_is_off = [NewWait {
        step: Step::Phase(3),
        ..until(&other, Point::Accepted)
    }];
    desk.set(&task, None, &at_what_is_off).await?.unwrap();
    let says = desk.plan(&task).await?.waits[0].says.clone();
    assert!(says.unwrap().starts_with("Report waits until"));

    does(&desk, &task, "Build").await?;
    let report = || async { Ok::<_, sqlx::Error>(desk.phases(&task).await?[1].1) };
    assert!(matches!(report().await?, Status::Blocked(_)));
    desk.accept_all(&other).await?;
    assert_eq!(report().await?, Status::Ready);
    let result = |task: &str| {
        let task = task.to_owned();
        async {
            sqlx::query_scalar::<_, String>("SELECT result FROM task_results WHERE task=?")
                .bind(task)
                .fetch_optional(&desk.raw)
                .await
        }
    };
    assert_eq!(result(&task).await?, None);
    assert!(matches!(desk.start(&next, 0).await?, Tapped::Refused(_)));
    let last = does(&desk, &task, "Report").await?;
    assert_eq!(result(&task).await?, Some(last));
    done(desk.start(&next, 0).await?);
    Ok(())
}

/// The number of a step stays the same with one before it off, so it can be higher than how many are on.
#[tokio::test]
async fn a_step_after_one_that_is_off_can_wait_for_every_other_task() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    desk.ready("Other").await?;
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    does(&desk, &task, "Build").await?;
    let could = desk.store.could_wait("home", &task).await?.unwrap();
    assert_eq!(could.step, Step::Phase(4));
    assert_eq!(could.not, []);
    Ok(())
}

/// If the last step is off, the one before it ends the task.
#[tokio::test]
async fn a_task_ends_with_its_last_step_that_is_on() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    sqlx::query(
        "UPDATE phases SET name='Check it again', part_of='Rollout' WHERE task=? AND name='Report'",
    )
    .bind(&task)
    .execute(&desk.raw)
    .await?;
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    let result = does(&desk, &task, "Build").await?;
    let ends = sqlx::query_scalar::<_, String>("SELECT result FROM task_results WHERE task=?");
    assert_eq!(ends.bind(&task).fetch_one(&desk.raw).await?, result);
    assert_eq!(on_and_off(&desk, &task).await?.0, ["Build"]);
    Ok(())
}

/// A later change is another approval, and some choices are over.
#[tokio::test]
async fn a_choice_that_work_was_built_on_stays() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    does(&desk, &task, "Build").await?;
    assert_eq!(fixed(&desk, &task).await?, [None, None]);
    // Nothing after it has begun, so it can still come in, and the accepted work before it stays.
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    assert_eq!(desk.phases(&task).await?[0].1, Status::Done);
    let rollout = does(&desk, &task, "Switch it on").await?;
    assert_eq!(fixed(&desk, &task).await?, [Some(Fixed::Done), None]);
    let without = approves(&desk, &task, &chosen(false, false), None).await?;
    assert!(matches!(without, Tapped::Refused(_)));

    does(&desk, &task, "Report").await?;
    assert_eq!(
        fixed(&desk, &task).await?,
        [Some(Fixed::Done), Some(Fixed::Passed)]
    );
    let late = approves(&desk, &task, &chosen(true, true), None).await?;
    assert!(matches!(late, Tapped::Refused(_)));

    // Once its result is open again, both can be chosen anew.
    let phases = desk.phases(&task).await?;
    let results = [phases[2].3.clone().unwrap()];
    let saves = [(phases[2].0.clone(), 1)];
    let undoes = Undoes {
        publication: 2,
        results: &results,
        saves: &saves,
        ..Undoes::default()
    };
    done((desk.store.reopen(tap(), &rollout, undoes, "Again")).await?);
    assert_eq!(fixed(&desk, &task).await?, [None, None]);
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    assert_eq!(on_and_off(&desk, &task).await?.0, ["Build", "Report"]);
    Ok(())
}

/// Starts or continues a step, and gives the commit that it begins from.
async fn begins(desk: &Desk, task: &str, name: &str) -> Result<(Handed, String)> {
    let id = id(desk, task, name).await?;
    let view = desk.store.task("home", task).await?.unwrap();
    let phase = view.phases.iter().find(|phase| phase.id == id).unwrap();
    let order = Order {
        publication: view.summary.publication.unwrap().number,
        plan: desk.plan(task).await?.version,
        ..order()
    };
    let started = match phase.runs.first() {
        None => {
            let base = phase.base.as_deref().unwrap_or("main");
            (desk.store).start(tap(), &phase.id, base, &[], &[], order)
        }
        Some(run) => {
            let waiting: Vec<_> = phase.waiting.iter().map(|message| message.id).collect();
            let shown = Shown {
                generation: run.generation,
                base: phase.base.as_deref().unwrap(),
                save: phase.save.as_ref().map_or(0, |save| save.number),
                set_aside: None,
                earlier: &[],
                waiting: &waiting,
                newer: None,
                joins: None,
                design: None,
            };
            let handed = done(desk.store.resume(tap(), &phase.id, shown, order).await?);
            let from = handed.files.clone();
            desk.store.lease(&handed.worker, order_policy()).await?;
            return Ok((handed, from));
        }
    };
    let handed = done(started.await?);
    let from = handed.files.clone();
    desk.store.lease(&handed.worker, order_policy()).await?;
    Ok((handed, from))
}

/// Ends the work of a step with this commit, and accepts it if `accepts`.
async fn ends(desk: &Desk, handed: &Handed, commit: &str, accepts: bool) -> Result<String> {
    let saving = Saving {
        after: handed.after,
        files: commit,
        note: "",
        handled: &[],
    };
    let finished = (desk.store).finish(&handed.worker, saving, "", &[], None);
    let Finished::Proposed(result) = finished.await? else {
        panic!("no result")
    };
    desk.store.confirm_stopped(&handed.worker).await?;
    if accepts {
        let publication = "SELECT max(number) FROM publications WHERE task=(SELECT task FROM phases
            WHERE id=?)";
        let publication = sqlx::query_scalar(publication).bind(&handed.worker.phase);
        let decide = Decide {
            touched: None,
            result: &result,
            commit,
            publication: publication.fetch_one(&desk.raw).await?,
            checks: &[],
            verdict: Verdict::Accept {
                despite_checks: false,
            },
            note: "",
        };
        done(desk.store.decide(tap(), decide).await?);
    }
    Ok(result)
}

/// A step that comes in between makes what a later one did without it as old as a reopened one does.
#[tokio::test]
async fn work_that_was_built_without_a_step_counts_no_more_once_it_comes_in() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    // Each can be on without the other.
    let apart = "UPDATE phases SET part_of='Report' WHERE task=? AND name='Check the logs'";
    sqlx::query(apart).bind(&task).execute(&desk.raw).await?;
    done(approves(&desk, &task, &chosen(false, true), None).await?);
    let (build, _) = begins(&desk, &task, "Build").await?;
    ends(&desk, &build, "built", true).await?;
    let (logs, from) = begins(&desk, &task, "Check the logs").await?;
    assert_eq!(from, "built");
    let result = ends(&desk, &logs, "without rollout", false).await?;
    done(
        approves_with(
            &desk,
            tap(),
            &task,
            &chosen(false, false),
            None,
            std::slice::from_ref(&result),
        )
        .await?,
    );

    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let (rollout, _) = begins(&desk, &task, "Switch it on").await?;
    ends(&desk, &rollout, "rolled out", true).await?;
    done(approves(&desk, &task, &chosen(true, true), None).await?);
    let (_, from) = begins(&desk, &task, "Check the logs").await?;
    assert_eq!(from, "rolled out");
    Ok(())
}

/// Another change of the task was not built on what came in.
#[tokio::test]
async fn a_step_that_comes_in_undoes_no_work_of_another_change() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    let block = |name| format!("```change\nname: {name}\ntitle: {name}\nstands on: nothing\n```\n");
    let design = format!("{}{}", block("data"), block("page"));
    let writes = sqlx::query("UPDATE revisions SET text=? WHERE task=?");
    let writes = writes.bind(&design).bind(&task);
    writes.execute(&desk.raw).await?;
    let one = format!("{task}-1");
    let named = [("data".into(), Some(one.clone())), ("page".into(), None)];
    let off = chosen(false, false);
    let new = Approve {
        changes: ChangesShown {
            named: &named,
            ..ChangesShown::default()
        },
        ..first(&off)
    };
    done(desk.store.approve(tap(), &task, new).await?);
    let named = "UPDATE phases SET name='Build the other' WHERE line=?||'-2' AND name='Build'";
    sqlx::query(named).bind(&task).execute(&desk.raw).await?;
    let (build, _) = begins(&desk, &task, "Build the other").await?;
    ends(&desk, &build, "built", true).await?;
    let two = Some(format!("{task}-2"));
    let named = [("data".into(), Some(one)), ("page".into(), two)];
    let on = chosen(true, false);
    let again = Approve {
        publication: 1,
        plan: desk.plan(&task).await?.version,
        changes: ChangesShown {
            named: &named,
            ..ChangesShown::default()
        },
        ..first(&on)
    };
    done(desk.store.approve(tap(), &task, again).await?);
    let undone: i64 = sqlx::query_scalar("SELECT redo_after FROM phases WHERE id=?")
        .bind(&build.worker.phase)
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(undone, 0);
    let (_, from) = begins(&desk, &task, "Build").await?;
    assert_eq!(from, "main");
    Ok(())
}

/// Switched off and on again, a step goes on from what it had, if nothing came in between.
#[tokio::test]
async fn a_step_that_is_on_again_goes_on_from_its_own_work() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let (build, _) = begins(&desk, &task, "Build").await?;
    ends(&desk, &build, "built", true).await?;
    let (rollout, _) = begins(&desk, &task, "Switch it on").await?;
    let result = ends(&desk, &rollout, "half of it", false).await?;
    done(
        approves_with(
            &desk,
            tap(),
            &task,
            &chosen(false, false),
            None,
            std::slice::from_ref(&result),
        )
        .await?,
    );
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let (_, from) = begins(&desk, &task, "Switch it on").await?;
    assert_eq!(from, "half of it");
    Ok(())
}

/// Its agent waited for news when the owner switched the step off. Switched on again, it asks them, whenever the
/// news came, and the next agent reads it once. The artifact type says of "longer" that a task only observes it, so without
/// the wait nobody would get it.
#[tokio::test]
async fn a_step_that_is_on_again_starts_no_agent_and_loses_no_news() -> Result<()> {
    for event in ["signed", "longer"] {
        for comes in ["before", "meanwhile", "afterwards"] {
            println!("{event} {comes}");
            let desk = Desk::open().await?;
            let store = &desk.store;
            done(store.set_balanced(tap(), "codex", true, false).await?);
            let task = task(&desk, "Times").await?;
            done(approves(&desk, &task, &chosen(true, false), None).await?);
            let (build, _) = begins(&desk, &task, "Build").await?;
            let step = id(&desk, &task, "Switch it on").await?;
            let letter = outside::followed(store, "home", &step, &Letter::default()).await?;
            ends(&desk, &build, "built", true).await?;
            let (rollout, _) = begins(&desk, &task, "Switch it on").await?;
            let run = rollout.worker;
            let on = [WaitsFor {
                artifact: letter.artifact.clone(),
                reading: 1,
                events: vec![event.into()],
            }];
            let saving = Saving {
                after: rollout.after,
                files: "half of it",
                note: "",
                handled: &[],
            };
            let began = store.wait_for(&run, saving, &on, 7, 1).await?;
            assert_eq!(began, Waiting::Began);
            store.confirm_stopped(&run).await?;
            let news_comes = async || {
                let now = Letter {
                    signed: event == "signed",
                    pages: i64::from(event == "longer"),
                    ..Letter::default()
                };
                let news = outside::see(store, "home", &letter.artifact, 2, &now).await?;
                assert_eq!(news, 1);
                Ok::<_, sqlx::Error>(())
            };
            let kinds = BTreeSet::from(["letter".to_owned()]);
            let host_looks = async || store.end_waits("home", &kinds, &|| 60_000).await;

            if comes == "before" {
                news_comes().await?;
                host_looks().await?;
                assert_eq!(store.to_continue("home").await?.len(), 1, "it would go on");
            }
            done(approves(&desk, &task, &chosen(false, false), None).await?);
            if comes == "meanwhile" {
                news_comes().await?;
                host_looks().await?;
            }
            assert_eq!(store.to_continue("home").await?, []);
            done(approves(&desk, &task, &chosen(true, false), None).await?);
            if comes == "afterwards" {
                news_comes().await?;
            }
            host_looks().await?;
            assert_eq!(store.to_continue("home").await?, []);
            let went = store.continue_awaited(&run, order(), None).await?;
            assert_eq!(went.unwrap_err(), Refusal::Outdated);
            let wait = store.news_waits("home", Some(&task)).await?.remove(0);
            let why = "You approved the brief without this phase meanwhile.";
            assert_eq!(wait.why.as_deref(), Some(why));

            let news = store.news_of_task("home", &task).await?.remove(0);
            let waiting: Vec<_> = news.waiting.iter().map(|one| &*one.event).collect();
            assert_eq!(waiting, [event]);
            let (_, from) = begins(&desk, &task, "Switch it on").await?;
            assert_eq!(from, "half of it");
            let news = store.news_of_task("home", &task).await?.remove(0);
            assert_eq!((news.waiting.len(), news.given.len()), (0, 1));
        }
    }
    Ok(())
}

/// Only a step that was off asks again. One that was on all the time goes on as after every approval.
#[tokio::test]
async fn another_step_that_waits_goes_on_when_one_is_switched_on() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let task = task(&desk, "Times").await?;
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    let (build, _) = begins(&desk, &task, "Build").await?;
    let step = &build.worker.phase;
    let letter = outside::followed(store, "home", step, &Letter::default()).await?;
    let on = [WaitsFor {
        artifact: letter.artifact.clone(),
        reading: 1,
        events: vec!["signed".into()],
    }];
    let saving = Saving {
        after: build.after,
        files: "half of it",
        note: "",
        handled: &[],
    };
    let began = store.wait_for(&build.worker, saving, &on, 7, 1).await?;
    assert_eq!(began, Waiting::Began);
    store.confirm_stopped(&build.worker).await?;
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let signed = Letter {
        signed: true,
        ..Letter::default()
    };
    outside::see(store, "home", &letter.artifact, 2, &signed).await?;
    let kinds = BTreeSet::from(["letter".to_owned()]);
    store.end_waits("home", &kinds, &|| 60_000).await?;
    let ready = store.to_continue("home").await?;
    let ready: Vec<_> = ready.iter().map(|one| &one.phase).collect();
    assert_eq!(ready, [step]);
    Ok(())
}

/// What it had while it was on is as old as everything else that comes after a step that is open again.
#[tokio::test]
async fn a_step_that_was_off_when_an_earlier_one_was_opened_again_begins_anew() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let (build, _) = begins(&desk, &task, "Build").await?;
    let built = ends(&desk, &build, "built", true).await?;
    let (rollout, _) = begins(&desk, &task, "Switch it on").await?;
    let half = [ends(&desk, &rollout, "half of it", false).await?];
    let off = chosen(false, false);
    done(approves_with(&desk, tap(), &task, &off, None, &half).await?);
    let undoes = Undoes {
        publication: 2,
        ..Undoes::default()
    };
    done((desk.store.reopen(tap(), &built, undoes, "Again")).await?);
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let (build, _) = begins(&desk, &task, "Build").await?;
    ends(&desk, &build, "built anew", true).await?;
    let (_, from) = begins(&desk, &task, "Switch it on").await?;
    assert_eq!(from, "built anew");
    Ok(())
}

/// A failed check goes back only to the last step that changes files, and one that is off changes none.
#[tokio::test]
async fn a_failed_check_goes_back_to_the_last_step_that_is_on_and_changes_files() -> Result<()> {
    let mut desk = Desk::open().await?;
    let project = NewProject {
        name: "Checked",
        repo: "/checked",
        git: "/checked/.git",
        base: "main",
        checks: &[("tests".into(), vec!["check.sh".into()]).into()],
        how_to_try: None,
    };
    desk.project = done(desk.store.create_project(tap(), project).await?);
    let task = task(&desk, "Times").await?;
    let reads = "UPDATE phases SET read_only=1 WHERE task=? AND name='Report'";
    sqlx::query(reads).bind(&task).execute(&desk.raw).await?;
    let from = desk.starts_from().await?;
    let build = id(&desk, &task, "Build").await?;
    let off = chosen(false, false);
    let shown = Approve {
        starts: Some(ByItself {
            agents: &[],
            account: "codex",
            phases: &[(build.clone(), 0)],
            policy: order().policy,
            signed_in: Some("drew"),
            before: StartsShown::default(),
            asks: &orchard_store::Asks::NOTHING,
            pause: PauseShown::default(),
            keep: false,
            starts_from: &from,
            tries: 1,
            checks_accept: None,
            request_checks: false,
        }),
        ..first(&off)
    };
    done(desk.store.approve(tap(), &task, shown).await?);
    let says = desk.plan(&task).await?.starts.unwrap().says;
    assert!(says.contains("If a check of Build fails"), "{says}");
    let started = (desk.store).start_approved("home", &build, "main", order(), Some("drew"));
    let handed = started.await?.unwrap();
    desk.store.runs_for(&handed.worker, "drew").await?;
    desk.store.lease(&handed.worker, order_policy()).await?;
    ends(&desk, &handed, "built", false).await?;
    let on = CheckOn {
        space: "home",
        project: &desk.project,
        commit: "built",
        name: "tests",
    };
    let attempt = desk.store.start_check(on, &build).await?.unwrap();
    (desk.store.end_check(on, attempt, CheckState::Fail, "no")).await?;
    // Another change of the task changes files later, and that is no matter of this one.
    desk.another_change(&task).await?;
    let view = desk.store.task("home", &task).await?.unwrap();
    let next = &view.summary.phases[0].tries.next;
    assert!(matches!(next, Next::Again(_)), "{next:?}");
    Ok(())
}

/// The first step can be off too. Nothing of it stays in what comes next.
#[tokio::test]
async fn without_its_first_step_a_task_begins_again_where_it_began() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    let first = "UPDATE phases SET part_of=iif(name='Build','Rollout',name) WHERE task=?";
    sqlx::query(first).bind(&task).execute(&desk.raw).await?;
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let (build, from) = begins(&desk, &task, "Build").await?;
    assert_eq!(from, "main");
    let built = ends(&desk, &build, "built", true).await?;
    let (next, from) = begins(&desk, &task, "Switch it on").await?;
    assert_eq!(from, "built");
    ends(&desk, &next, "more", false).await?;

    let id = &next.worker.phase;
    let save = desk.store.task("home", &task).await?.unwrap();
    let save = save.phases.iter().find(|phase| phase.id == *id).unwrap();
    let saves = [(id.clone(), save.save.as_ref().unwrap().number)];
    let undoes = Undoes {
        publication: 1,
        saves: &saves,
        ..Undoes::default()
    };
    done((desk.store.reopen(tap(), &built, undoes, "No")).await?);
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    let (_, from) = begins(&desk, &task, "Switch it on").await?;
    assert_eq!(from, "main");
    Ok(())
}

/// Puts the steps in this order.
async fn in_order(desk: &Desk, task: &str, names: [&str; 4]) -> Result<()> {
    let away = "UPDATE phases SET position=position+10 WHERE task=?";
    sqlx::query(away).bind(task).execute(&desk.raw).await?;
    for (at, name) in (1_i64..).zip(names) {
        sqlx::query("UPDATE phases SET position=? WHERE task=? AND name=?")
            .bind(at)
            .bind(task)
            .bind(name)
            .execute(&desk.raw)
            .await?;
    }
    Ok(())
}

/// A page that shows such a result can still be open.
#[tokio::test]
async fn nobody_decides_about_a_result_of_what_is_off_now() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    does(&desk, &task, "Build").await?;
    let (rollout, _) = begins(&desk, &task, "Switch it on").await?;
    let result = ends(&desk, &rollout, "rolled out", false).await?;
    let waits = desk.store.waits_for_owner("home", &result, "rolled out");
    assert!(waits.await?);
    let outdates = std::slice::from_ref(&result);
    let off = chosen(false, false);
    done(approves_with(&desk, tap(), &task, &off, None, outdates).await?);
    let waits = desk.store.waits_for_owner("home", &result, "rolled out");
    assert!(!waits.await?);
    let undoes = Undoes::default();
    let opened = desk.store.reopen(tap(), &result, undoes, "Again").await?;
    assert!(matches!(opened, Tapped::Refused(_)), "{opened:?}");
    Ok(())
}

/// Another approval ends that a task goes on without its last step, and it was sent all the same.
#[tokio::test]
async fn what_was_sent_or_merged_gets_no_further_step_after_another_approval() -> Result<()> {
    for merged in [false, true] {
        let desk = Desk::open().await?;
        let task = task(&desk, "Times").await?;
        let reads = "UPDATE phases SET read_only=1 WHERE task=? AND name='Report'";
        sqlx::query(reads).bind(&task).execute(&desk.raw).await?;
        let steps = ["Build", "Report", "Switch it on", "Check the logs"];
        in_order(&desk, &task, steps).await?;
        let off = chosen(false, false);
        done(approves(&desk, &task, &off, None).await?);
        let result = does(&desk, &task, "Build").await?;
        assert_eq!(fixed(&desk, &task).await?, [None, None]);
        let view = desk.store.task("home", &task).await?.unwrap();
        done(
            desk.store
                .leave_out(tap(), &task, view.lines[0].rest.as_ref().unwrap())
                .await?,
        );
        let over = if merged {
            // Not `desk.merged`, because the last step has no result here.
            let merge = repository(&task, &result, true);
            desk.store.report(merge).await?;
            Fixed::Merged
        } else {
            let place = UpstreamView {
                host: "github.com".into(),
                repository: "tide/timer".into(),
                branch: "main".into(),
                opens: None,
            };
            let set = desk
                .store
                .set_upstream(tap(), &desk.project, Some(&place), None);
            done(set.await?);
            let new = sending(&result);
            done(desk.store.send(tap(), &task, &new, (None, None)).await?);
            Fixed::Sent
        };
        assert_eq!(fixed(&desk, &task).await?, [Some(over); 2]);

        let view = desk.store.task("home", &task).await?.unwrap();
        let shown = Approve {
            revision: 1,
            newest: 1,
            publication: 1,
            plan: desk.plan(&task).await?.version,
            accepted: 0,
            closes: &[],
            stops: &[],
            outdates: &[],
            left_out: view.lines[0].left_out.as_ref().map(|one| &*one.id),
            review: None,
            starts: None,
            drafts: None,
            optional: &off,
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        done(desk.store.approve(tap(), &task, shown).await?);
        assert_eq!(fixed(&desk, &task).await?, [Some(over); 2]);
        let late = approves(&desk, &task, &chosen(true, false), None).await?;
        assert!(matches!(late, Tapped::Refused(_)));
    }
    Ok(())
}

fn sending(result: &str) -> NewSending {
    NewSending {
        result: result.into(),
        host: "github.com".into(),
        repository: "tide/timer".into(),
        public: false,
        internal: false,
        base: "main".into(),
        branch: "orchard/times".into(),
        parent: "base".into(),
        files: "base".into(),
        author: "Kim <kim@example.com>".into(),
        title: "Times".into(),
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

/// There is no result before it that one could reopen, so the page must not say so.
#[tokio::test]
async fn a_first_step_that_was_passed_needs_a_new_task() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Times").await?;
    let steps = ["Switch it on", "Build", "Check the logs", "Report"];
    in_order(&desk, &task, steps).await?;
    done(approves(&desk, &task, &chosen(false, false), None).await?);
    does(&desk, &task, "Build").await?;
    assert_eq!(fixed(&desk, &task).await?, [Some(Fixed::PassedFirst), None]);
    does(&desk, &task, "Report").await?;
    let passed = [Some(Fixed::PassedFirst), Some(Fixed::Passed)];
    assert_eq!(fixed(&desk, &task).await?, passed);
    Ok(())
}

/// The number before knew nothing of this. Its tasks stay as they are, and a page of today opens them.
#[tokio::test]
async fn data_from_before_goes_on_as_it_was() -> Result<()> {
    let mut desk = Desk::open().await?;
    let old = desk.ready("Old").await?;
    desk.accept(&old, 0).await?;
    let made = whole(&desk.file).await?;
    // One of them is the beginning of the one of now, and lacks the condition at its end.
    let facts: String =
        sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE name='phase_facts'")
            .fetch_one(&desk.raw)
            .await?;
    let (facts, _) = facts.rsplit_once("\nWHERE NOT EXISTS").unwrap();
    // Nothing but that the old views are others counts here. An earlier build of this very change made
    // such ones, and they already named `steps_off`.
    let before = format!(
        "DROP TRIGGER nobody_works_on_what_is_off; DROP VIEW steps_off;
        DROP TABLE optional_choices; DROP TABLE optional_parts;
        CREATE VIEW steps_off AS SELECT DISTINCT 1 AS space, 1 AS task, 1 AS phase;
        DROP VIEW phase_facts; {facts};
        DROP VIEW task_results; CREATE VIEW task_results AS SELECT 1 AS old;
        DROP VIEW check_states; CREATE VIEW check_states AS SELECT 1 AS old;
        PRAGMA user_version = {};",
        orchard_store::VERSION - 1
    );
    sqlx::raw_sql(&before).execute(&desk.raw).await?;
    desk.restart().await?;
    let now = whole(&desk.file).await?;
    assert_eq!(now.0, made.0);
    assert_eq!(now.2, made.2, "it is made like a new one");
    assert_eq!(now.1["results"], made.1["results"]);
    desk.accept_all(&old).await?;
    let view = desk.store.task("home", &old).await?.unwrap();
    assert!(view.optional.is_empty() && view.summary.off.is_empty());
    let new = task(&desk, "New").await?;
    done(approves(&desk, &new, &chosen(true, false), None).await?);
    does(&desk, &new, "Build").await?;
    does(&desk, &new, "Switch it on").await?;
    Ok(())
}

async fn review_task(desk: &Desk) -> Result<(String, Vec<String>)> {
    review_design(desk, "").await
}

async fn review_design(desk: &Desk, design: &str) -> Result<(String, Vec<String>)> {
    review_with_report(desk, design, Some(false)).await
}

async fn review_with_report(
    desk: &Desk,
    design: &str,
    report: Option<bool>,
) -> Result<(String, Vec<String>)> {
    let reviewers = ["Code", "Tests", "Docs"];
    let steps = ["Build", "Code", "Tests", "Docs", "Report"].map(|name| {
        let parallel = reviewers.contains(&name);
        NewPhase {
            name,
            part_of: Some(if parallel { "Review" } else { name }),
            parallel,
            shares_agent: false,
            designs: false,
            purpose: name,
            proof: "",
            read_only: name != "Build",
            review: parallel,
            skills: &[],
        }
    });
    let optional: Vec<_> = reviewers
        .into_iter()
        .chain((report == Some(true)).then_some("Report"))
        .map(|name| Optional {
            part: Part::Step,
            name: name.into(),
            worth: name.into(),
        })
        .collect();
    let steps = if report.is_none() {
        &steps[..4]
    } else {
        &steps[..]
    };
    let new = NewTask {
        project: &desk.project,
        title: "Three reviews",
        outcome: "",
        design,
        workflow: "feature",
        snapshot: "{}",
        phases: steps,
        initiative: None,
        optional: &optional,
        advice: &[],
    };
    let task = done(desk.store.create_task(tap(), new, None).await?);
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM phases WHERE task=? ORDER BY position")
            .bind(&task)
            .fetch_all(&desk.raw)
            .await?;
    Ok((task, ids))
}

fn selected(on: bool) -> [Chosen; 3] {
    ["Code", "Tests", "Docs"].map(|name| Chosen {
        part: Part::Step,
        name: name.into(),
        on,
    })
}

async fn accept_review(desk: &Desk, handed: &Handed, found: bool) -> Result<String> {
    assert_eq!(handed.files, "built");
    let result = propose_review(desk, handed, found).await?;
    done(desk.decide(&desk.store, tap(), &result).await?);
    Ok(result)
}

async fn propose_review(desk: &Desk, handed: &Handed, found: bool) -> Result<String> {
    let saving = Saving {
        after: handed.after,
        files: &handed.files,
        note: "",
        handled: &[],
    };
    let mut findings = vec![];
    let word = if found {
        findings.push(orchard_store::Finding {
            weight: orchard_store::Weight::Matters,
            place: None,
            text: "One case fails".into(),
            evidence: "Read the test".into(),
        });
        orchard_core::review::Word::Findings
    } else {
        orchard_core::review::Word::Clear
    };
    let finished = desk
        .store
        .finish_review(
            &handed.worker,
            saving,
            "Done",
            &[],
            Some(word),
            Some(&[]),
            &findings,
            None,
            &[],
        )
        .await?;
    let Finished::Proposed(result) = finished else {
        panic!("{finished:?}")
    };
    desk.store.confirm_stopped(&handed.worker).await?;
    Ok(result)
}

#[tokio::test]
async fn two_changes_at_the_same_commit_have_separate_reviewers_and_repairs() -> Result<()> {
    let desk = Desk::open().await?;
    let design = ["data", "page"]
        .map(|name| {
            format!("```change\nname: {name}\ntitle: The {name}\nstands on: nothing\n```\n")
        })
        .join("\n");
    let (task, ids) = review_design(&desk, &design).await?;
    let store = &desk.store;
    let seen = store.changes_named("home", &task, 1).await?.unwrap();
    let named: Vec<_> = seen
        .changes
        .iter()
        .map(|change| change.name.clone())
        .zip(seen.lines)
        .collect();
    assert_eq!(named.len(), 2);
    let starts: Vec<_> = ids.into_iter().map(|id| (id, 0)).collect();
    let from = desk.starts_from().await?;
    let on = selected(true);
    let mut yes = first(&on);
    yes.starts = Some(ByItself {
        agents: &[],
        account: "codex",
        phases: &starts,
        policy: order().policy,
        signed_in: Some("drew"),
        before: StartsShown::default(),
        asks: &orchard_store::Asks::NOTHING,
        pause: PauseShown::default(),
        keep: false,
        starts_from: &from,
        tries: 1,
        checks_accept: None,
        request_checks: false,
    });
    yes.changes.named = &named;
    done(store.approve(tap(), &task, yes).await?);
    let ids: Vec<_> = desk.phases(&task).await?.into_iter().map(|p| p.0).collect();
    assert_eq!(ids.len(), 10);
    let start = async |id: &str| -> Result<Handed> {
        let run = store
            .start_approved("home", id, "built", order(), Some("drew"))
            .await?
            .unwrap();
        store.lease(&run.worker, order_policy()).await?;
        Ok(run)
    };
    let mut results = Vec::new();
    let mut builds = Vec::new();
    for group in ids.chunks_exact(5) {
        let builder = start(&group[0]).await?;
        builds.push(ends(&desk, &builder, "built", true).await?);
        let due = store.to_start("home").await?;
        assert_eq!(
            due.iter().map(|s| s.phase.clone()).collect::<Vec<_>>(),
            group[1..4]
        );
        for id in &group[1..4] {
            let run = start(id).await?;
            results.push(accept_review(&desk, &run, true).await?);
        }
        let rows = store.task("home", &task).await?.unwrap().change_reviews;
        let here: Vec<_> = rows
            .iter()
            .filter(|r| r.of.as_ref() == Some(&group[0]))
            .collect();
        assert_eq!(here.len(), 3);
        for review in here {
            assert!(review.complete);
            assert_eq!(review.reviewers, group[1..4]);
            assert_eq!(review.round, Some(due[0].approval));
        }
        if group[0] == ids[0] {
            let report = start(&group[4]).await?;
            ends(&desk, &report, "built", true).await?;
        }
    }
    let saves: Vec<_> = ids[6..9].iter().map(|id| (id.clone(), 1)).collect();
    let screen = || Undoes {
        publication: 1,
        results: &results[3..],
        saves: &saves,
        ..Default::default()
    };
    let choose = || orchard_store::FindingChosen {
        finding: 1,
        choice: orchard_store::FindingChoice::Follow,
        words: String::new(),
    };
    let round = desk.plan(&task).await?.starts.unwrap().number;
    let send = async |first: usize| {
        let others = [
            (results[4].clone(), vec![choose()]),
            (results[5].clone(), vec![choose()]),
        ];
        store
            .reopen_with(
                tap(),
                &builds[1],
                screen(),
                "Repair",
                orchard_store::Sends {
                    findings: Some((&results[first], &[choose()])),
                    others: &others,
                    round: Some(round),
                    ..Default::default()
                },
            )
            .await
    };
    assert!(matches!(send(0).await?, Tapped::Refused(Refusal::Outdated)));
    done(send(3).await?);
    let reviews = store.task("home", &task).await?.unwrap().change_reviews;
    assert_eq!(reviews.len(), 6);
    for review in reviews {
        let repaired = review.of.as_ref() == Some(&ids[5]);
        assert_eq!(
            review.reviewers,
            if repaired { &ids[6..9] } else { &ids[1..4] }
        );
        assert_eq!(review.complete, !repaired);
        assert_eq!(review.findings[0].chosen.is_some(), repaired);
    }
    Ok(())
}

#[tokio::test]
async fn three_reviews_start_together_and_the_last_word_counts() -> Result<()> {
    let mut desk = Desk::open().await?;
    done(
        desk.store
            .set_project_limit(
                tap(),
                &desk.project,
                orchard_store::ProjectLimit::Tasks,
                1,
                None,
            )
            .await?,
    );
    let (task, ids) = review_task(&desk).await?;
    let starts: Vec<_> = ids.iter().map(|id| (id.clone(), 0)).collect();
    assert!(matches!(
        approves(&desk, &task, &selected(false), None).await?,
        Tapped::Refused(_)
    ));
    done(
        approves_with_tries(
            &desk,
            tap(),
            &task,
            &selected(true),
            Some(&starts),
            &[],
            (1, &[]),
        )
        .await?,
    );
    let built = desk
        .store
        .start_approved("home", &ids[0], "main", order(), Some("drew"))
        .await?
        .unwrap();
    desk.store.lease(&built.worker, order_policy()).await?;
    let after = ends(&desk, &built, "built", true).await?;
    let next = desk.store.to_start("home").await?;
    assert_eq!(
        next.iter().map(|s| s.phase.clone()).collect::<Vec<_>>(),
        ids[1..4]
    );
    let mut runs = Vec::new();
    for i in 1..4 {
        if i == 2 {
            desk.restart().await?;
            assert_eq!(desk.store.to_start("home").await?.len(), 2);
            assert!(
                desk.store
                    .start_approved("home", &ids[1], "built", order(), Some("drew"))
                    .await?
                    .is_err()
            );
        }
        let handed = desk
            .store
            .start_approved("home", &ids[i], "built", order(), Some("drew"))
            .await?
            .unwrap();
        assert_eq!(handed.files, "built");
        desk.store.lease(&handed.worker, order_policy()).await?;
        runs.push(handed);
    }
    let mut results = vec![];
    for handed in runs.into_iter().rev() {
        let usage = desk.store.projects("home").await?.remove(0).usage;
        assert_eq!(usage.limits.running, [task.clone()].into());
        assert!(desk.store.to_start("home").await?.is_empty());
        let result = accept_review(&desk, &handed, handed.worker.phase == ids[2]).await?;
        results.push(result);
    }
    let usage = desk.store.projects("home").await?.remove(0).usage;
    assert!(usage.limits.running.is_empty());
    assert_eq!(usage.ended, 4);
    assert_eq!(desk.store.to_start("home").await?[0].phase, ids[4]);
    let saves = ids[1..4]
        .iter()
        .map(|id| (id.clone(), 1))
        .collect::<Vec<_>>();
    let screen = || Undoes {
        publication: 1,
        results: &results,
        saves: &saves,
        ..Undoes::default()
    };
    let choices = [orchard_store::FindingChosen {
        finding: 1,
        choice: orchard_store::FindingChoice::Follow,
        words: String::new(),
    }];
    let partial = orchard_store::Sends {
        findings: Some((&results[1], &choices)),
        ..Default::default()
    };
    assert!(matches!(
        desk.store
            .reopen_with(tap(), &after, screen(), "Repair", partial)
            .await?,
        Tapped::Refused(Refusal::Outdated)
    ));
    let others = [(results[2].clone(), vec![]), (results[0].clone(), vec![])];
    let number = next[0].approval;
    let all = orchard_store::Sends {
        others: &others,
        round: Some(number),
        ..partial
    };
    done(
        desk.store
            .reopen_with(tap(), &after, screen(), "Repair", all)
            .await?,
    );
    desk.restart().await?;
    assert_eq!(desk.plan(&task).await?.starts.unwrap().used, 1);
    assert!(desk.store.to_start("home").await?.is_empty());
    accept_repair(&desk, &task, 1).await?;
    let next = desk.store.to_start("home").await?;
    assert_eq!(
        next.iter().map(|one| one.phase.clone()).collect::<Vec<_>>(),
        ids[1..4]
    );
    for one in next {
        let review = desk
            .store
            .start_approved("home", &one.phase, "fixed", order(), Some("drew"))
            .await?
            .unwrap();
        assert_eq!(review.worker.generation, 2);
        assert_eq!(review.files, "fixed");
    }
    assert!(desk.store.to_start("home").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_manual_peer_is_no_prerequisite_but_the_next_step_waits_for_every_review() -> Result<()> {
    let desk = Desk::open().await?;
    let (task, ids) = review_task(&desk).await?;
    let starts = [(ids[2].clone(), 0), (ids[4].clone(), 0)];
    done(approves(&desk, &task, &selected(true), Some(&starts)).await?);
    let build = done(desk.start_from(&task, 0, "main").await?);
    desk.store.lease(&build.worker, order_policy()).await?;
    ends(&desk, &build, "built", true).await?;
    let says = desk.plan(&task).await?.starts.unwrap().says;
    assert!(
        says.starts_with("Tests starts by itself with Codex."),
        "{says}"
    );
    assert_eq!(desk.store.to_start("home").await?[0].phase, ids[2]);
    let tests = desk
        .store
        .start_approved("home", &ids[2], "built", order(), Some("drew"))
        .await?
        .unwrap();
    desk.store.lease(&tests.worker, order_policy()).await?;
    accept_review(&desk, &tests, false).await?;
    let docs = done(desk.start_from(&task, 3, "built").await?);
    desk.store.lease(&docs.worker, order_policy()).await?;
    accept_review(&desk, &docs, false).await?;
    assert!(desk.store.to_start("home").await?.is_empty());
    let says = desk.plan(&task).await?.starts.unwrap().says;
    assert!(says.contains("once Review is accepted"), "{says}");
    let code = done(desk.start_from(&task, 1, "built").await?);
    desk.store.lease(&code.worker, order_policy()).await?;
    accept_review(&desk, &code, false).await?;
    assert_eq!(desk.store.to_start("home").await?[0].phase, ids[4]);
    assert_eq!(
        desk.plan(&task).await?.starts.unwrap().says,
        "Report starts by itself with Codex."
    );
    Ok(())
}

#[tokio::test]
async fn a_reviewers_sign_out_survives_acceptance_and_a_restart() -> Result<()> {
    review_again(false).await
}

#[tokio::test]
async fn leaving_out_a_missing_reviewer_keeps_findings_but_no_old_start() -> Result<()> {
    review_again(true).await
}

async fn review_again(remove: bool) -> Result<()> {
    use orchard_core::{AccountKind, Budget};
    use orchard_store::{SignIn, StepAgent};
    let mut desk = Desk::open().await?;
    let (task, ids) = review_task(&desk).await?;
    let store = &desk.store;
    store
        .save_account("home", "reader", "Reader", AccountKind::Antigravity)
        .await?;
    done(
        store
            .set_budget(tap(), "reader", Budget::NoLimit, Budget::NotSet)
            .await?,
    );
    let agent = StepAgent {
        phase: ids[2].clone(),
        account: "reader".into(),
        signed_in: None,
        policy: orchard_core::RoutePolicy {
            route: AccountKind::Antigravity.route(),
            ..order_policy()
        },
        asks: orchard_store::Asks::NOTHING,
        same_model: false,
    };
    let starts: Vec<_> = ids.iter().map(|id| (id.clone(), 0)).collect();
    done(
        approves_with_tries(
            &desk,
            tap(),
            &task,
            &selected(true),
            Some(&starts),
            &[],
            (1, std::slice::from_ref(&agent)),
        )
        .await?,
    );
    let build = store
        .start_approved("home", &ids[0], "main", order(), Some("drew"))
        .await?
        .unwrap();
    store.lease(&build.worker, order_policy()).await?;
    let after = ends(&desk, &build, "built", true).await?;
    let mut results = vec![];
    let mut saves = vec![];
    let number = Some(store.to_start("home").await?[0].approval);
    for (i, id) in ids
        .iter()
        .enumerate()
        .take(if remove { 3 } else { 4 })
        .skip(1)
    {
        let (on, who) = if i == 2 {
            (
                Order {
                    account: "reader",
                    policy: agent.policy,
                    ..order()
                },
                None,
            )
        } else {
            (order(), Some("drew"))
        };
        let worker = store
            .start_approved("home", id, "built", on, who)
            .await?
            .unwrap();
        store.lease(&worker.worker, on.policy).await?;
        results.push(accept_review(&desk, &worker, i == 2).await?);
        saves.push((id.clone(), 1));
    }
    let before = store.task("home", &task).await?.unwrap().change_reviews;
    let publication = if remove {
        assert!(before.iter().all(|r| !r.complete));
        let mut retain = selected(true);
        retain[2].on = false;
        done(approves(&desk, &task, &retain, None).await?);
        2
    } else {
        assert!(before.iter().all(|r| r.round == number && r.complete));
        store.observed_person("home", "reader", SignIn::Out).await?;
        store
            .observed_person("home", "reader", SignIn::In(None))
            .await?;
        1
    };
    desk.restart().await?;
    let view = desk.store.task("home", &task).await?.unwrap();
    assert_eq!(view.change_reviews.len(), results.len());
    for r in &view.change_reviews {
        assert!(r.complete, "{r:?}");
        assert_eq!(r.round, None);
    }
    if !remove {
        assert_eq!(desk.store.to_start("home").await?[0].phase, ids[4]);
    }
    let screen = || Undoes {
        publication,
        results: &results,
        saves: &saves,
        ..Undoes::default()
    };
    let chosen = [orchard_store::FindingChosen {
        finding: 1,
        choice: orchard_store::FindingChoice::Follow,
        words: String::new(),
    }];
    let others: Vec<_> = results
        .iter()
        .filter(|id| **id != results[1])
        .map(|id| (id.clone(), vec![]))
        .collect();
    let sends = orchard_store::Sends {
        findings: Some((&results[1], &chosen)),
        others: &others,
        round: number,
        ..Default::default()
    };
    assert!(matches!(
        desk.store
            .reopen_with(tap(), &after, screen(), "Repair", sends)
            .await?,
        Tapped::Refused(Refusal::Outdated)
    ));
    done(
        desk.store
            .reopen_with(
                tap(),
                &after,
                screen(),
                "Repair",
                orchard_store::Sends {
                    round: None,
                    ..sends
                },
            )
            .await?,
    );
    let sent = desk
        .store
        .task("home", &task)
        .await?
        .unwrap()
        .change_reviews;
    assert_eq!(
        sent[1].findings[0].chosen.as_ref().unwrap().choice,
        orchard_store::FindingChoice::Follow
    );
    assert!(
        sent.iter()
            .all(|review| !review.complete && review.round.is_none())
    );
    accept_repair(&desk, &task, publication).await?;
    assert!(desk.store.to_start("home").await?.is_empty());
    assert!(
        desk.store
            .start_approved(
                "home",
                &ids[2],
                "fixed",
                Order {
                    publication,
                    account: "reader",
                    policy: agent.policy,
                    ..order()
                },
                None
            )
            .await?
            .is_err()
    );
    Ok(())
}

async fn accept_repair(desk: &Desk, task: &str, publication: i64) -> Result<()> {
    let repair = done(desk.start_from(task, 0, "main").await?);
    let handled = desk
        .store
        .lease(&repair.worker, order_policy())
        .await?
        .unwrap()
        .ids;
    let save = Saving {
        after: repair.after,
        files: "fixed",
        note: "",
        handled: &handled,
    };
    let Finished::Proposed(fixed) = desk
        .store
        .finish(&repair.worker, save, "Fixed", &[], None)
        .await?
    else {
        panic!("no repair")
    };
    desk.store.confirm_stopped(&repair.worker).await?;
    done(
        desk.store
            .decide(
                tap(),
                Decide {
                    publication,
                    commit: "fixed",
                    result: &fixed,
                    checks: &[],
                    touched: None,
                    verdict: Verdict::Accept {
                        despite_checks: false,
                    },
                    note: "",
                },
            )
            .await?,
    );
    Ok(())
}

const REVIEWERS: [&str; 2] = ["codex", "reader"];

fn reviewer(i: usize) -> Order<'static> {
    Order {
        account: REVIEWERS[i],
        ..order()
    }
}

async fn two_reviewers() -> Result<(Desk, String, [Handed; 2])> {
    use orchard_core::{AccountKind, Budget};
    use orchard_store::StepAgent;
    let desk = Desk::open().await?;
    let (task, ids) = review_task(&desk).await?;
    let store = &desk.store;
    store
        .save_account("home", "reader", "Reader", AccountKind::Codex)
        .await?;
    done(
        store
            .set_budget(tap(), "reader", Budget::NoLimit, Budget::NotSet)
            .await?,
    );
    let agent = StepAgent {
        phase: ids[2].clone(),
        account: REVIEWERS[1].into(),
        signed_in: Some("drew".into()),
        policy: order_policy(),
        asks: orchard_store::Asks::NOTHING,
        same_model: false,
    };
    let mut chosen = selected(true);
    chosen[2].on = false;
    let starts: Vec<_> = ids[..3]
        .iter()
        .chain(&ids[4..])
        .map(|id| (id.clone(), 0))
        .collect();
    done(
        approves_with_tries(
            &desk,
            tap(),
            &task,
            &chosen,
            Some(&starts),
            &[],
            (1, &[agent]),
        )
        .await?,
    );
    let build = store
        .start_approved("home", &ids[0], "main", order(), Some("drew"))
        .await?
        .unwrap();
    store.lease(&build.worker, order_policy()).await?;
    ends(&desk, &build, "base", true).await?;
    let mut pair = vec![];
    for (i, phase) in ids[1..3].iter().enumerate() {
        let run = store
            .start_approved("home", phase, "base", reviewer(i), Some("drew"))
            .await?
            .unwrap();
        store.lease(&run.worker, order_policy()).await?;
        store.runs_for(&run.worker, "drew").await?;
        pair.push(run);
    }
    Ok((desk, task, pair.try_into().unwrap()))
}

async fn send_on(desk: &Desk, task: &str, run: &Handed, i: usize, question: bool) -> Result<()> {
    use orchard_store::{Choice, GoesOn, Receiver};
    let from = desk.starts_from().await?;
    let on = GoesOn {
        account: REVIEWERS[i],
        asks: &orchard_store::Asks::NOTHING,
        plan: desk.plan(task).await?.version,
        newest: 1,
        pause: desk.sees(task).await?,
        without: None,
        starts_from: &from,
    };
    if question {
        let id = desk.asks(&run.worker).await?;
        let ask = desk.store.request("home", &id).await?.unwrap();
        let choice = Choice {
            request: &id,
            version: ask.version,
            publication: ask.publication,
            wording: ask.worded.number,
            response: Some(&ask.worded.responses[0]),
            note: "",
        };
        let last = Receiver {
            generation: run.worker.generation,
            working: false,
            outdates: None,
        };
        done(
            desk.store
                .answer_and_go_on(tap(), &[choice], last, on)
                .await?,
        );
    } else {
        let result = propose_review(desk, run, false).await?;
        let back = Decide {
            publication: 1,
            commit: &run.files,
            result: &result,
            checks: &[],
            touched: None,
            verdict: Verdict::SendBack,
            note: "Read the other file too",
        };
        done(desk.store.send_back_and_go_on(tap(), back, on).await?);
    }
    Ok(())
}

#[tokio::test]
async fn each_reviewers_answer_survives_the_other_start_and_a_restart() -> Result<()> {
    for question in [false, true] {
        for first in [0, 1] {
            let (mut desk, task, pair) = two_reviewers().await?;
            for (i, run) in pair.iter().enumerate() {
                send_on(&desk, &task, run, i, question).await?;
            }
            let due = desk.store.to_start("home").await?;
            assert_eq!(due.len(), 2, "{due:?}");
            for i in [first, 1 - first] {
                let phase = &pair[i].worker.phase;
                let expected = due.iter().find(|s| &s.phase == phase).unwrap();
                assert!(expected.answers && !expected.again);
                assert_eq!(expected.account, REVIEWERS[i]);
                assert!(
                    desk.store.to_start("home").await?.contains(expected),
                    "{expected:?}"
                );
                let next = continue_review(&desk, &pair[i], i).await?;
                assert!(desk.store.launch_terms(&next.worker).await?.answer);
                assert!(
                    desk.store
                        .start_approved("home", phase, "base", reviewer(i), Some("drew"))
                        .await?
                        .is_err()
                );
                if i == first {
                    desk.restart().await?;
                }
            }
            assert!(desk.store.to_start("home").await?.is_empty());
            assert_eq!(desk.plan(&task).await?.starts.unwrap().used, 0);
        }
    }
    Ok(())
}

async fn continue_review(desk: &Desk, run: &Handed, i: usize) -> Result<Handed> {
    let next = desk
        .store
        .start_approved("home", &run.worker.phase, "base", reviewer(i), Some("drew"))
        .await?
        .unwrap();
    desk.store.runs_for(&next.worker, "drew").await?;
    assert_eq!(next.worker.generation, 2);
    assert_eq!(next.files, "base");
    Ok(next)
}

#[tokio::test]
async fn a_manual_start_can_end_only_its_own_answer_on_a_different_account() -> Result<()> {
    for first in [0, 1] {
        for switch in [false, true] {
            let (mut desk, task, pair) = two_reviewers().await?;
            let other = 1 - first;
            for (i, run) in pair.iter().enumerate() {
                send_on(&desk, &task, run, i, false).await?;
            }
            let phase = &pair[first].worker.phase;
            let due = desk.store.to_start("home").await?;
            let number = due.iter().find(|s| &s.phase == phase).unwrap().approval;
            let account = REVIEWERS[if switch { other } else { first }];
            let tapped = done(
                desk.start_on(&task, first + 1, account, &orchard_store::Asks::NOTHING)
                    .await?,
            );
            assert_eq!(tapped.worker.phase, *phase);
            desk.store.runs_for(&tapped.worker, "drew").await?;
            desk.restart().await?;
            let ended: Option<String> =
                sqlx::query_scalar("SELECT ended FROM beforehand WHERE number=?")
                    .bind(number)
                    .fetch_one(&desk.raw)
                    .await?;
            assert_eq!(ended.as_deref(), switch.then_some("account"));
            let left = desk.store.to_start("home").await?;
            assert_eq!(left.len(), 1, "{left:?}");
            assert_eq!(left[0].phase, pair[other].worker.phase);
            continue_review(&desk, &pair[other], other).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_try_and_an_answer_spend_only_their_own_permission() -> Result<()> {
    use orchard_store::{Ending, Reason};
    for first in [0, 1] {
        let (mut desk, task, pair) = two_reviewers().await?;
        let worker = &pair[0].worker;
        assert!(
            desk.store
                .end_run_for(
                    worker,
                    Ending::Failed,
                    Some(Reason::NoResult),
                    "No result",
                    None
                )
                .await?
        );
        assert!(desk.store.confirm_stopped(worker).await?);
        send_on(&desk, &task, &pair[1], 1, true).await?;
        let mut used = 0;
        for i in [first, 1 - first] {
            let due = desk.store.to_start("home").await?;
            let next = due
                .iter()
                .find(|s| s.phase == pair[i].worker.phase)
                .unwrap_or_else(|| panic!("{due:?}"));
            assert_eq!((next.again, next.answers), (i == 0, i == 1));
            continue_review(&desk, &pair[i], i).await?;
            desk.restart().await?;
            used += i64::from(i == 0);
            assert_eq!(desk.plan(&task).await?.starts.unwrap().used, used);
        }
        assert!(desk.store.to_start("home").await?.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn a_limit_and_an_answer_can_resume_in_either_order() -> Result<()> {
    use orchard_store::{Ending, KnownAs, NewLimitChoice};
    for first in [0, 1] {
        let (mut desk, task, pair) = two_reviewers().await?;
        done(desk.store.set_balanced(tap(), "codex", true, false).await?);
        let known = KnownAs {
            own: Some("drew"),
            onto: Some("drew"),
        };
        let reset = NewLimitChoice {
            step: orchard_core::limit::Step::Reset,
            onto: "codex",
            asks: &orchard_store::Asks::NOTHING,
            person: known.own,
            onto_person: known.onto,
            known,
        };
        done(
            desk.store
                .choose_at_limit(tap(), "codex", StartsShown::default(), Some(reset))
                .await?,
        );
        let worker = &pair[0].worker;
        let named = orchard_store::Named {
            model: "large".into(),
            answered: false,
        };
        assert!(desk.store.name_model(worker, &named).await?);
        let until = sqlx::query_scalar("SELECT unixepoch()+1800")
            .fetch_one(&desk.raw)
            .await?;
        assert!(
            desk.store
                .end_run(worker, Ending::Failed, "Usage limit reached.", Some(until))
                .await?
        );
        assert!(desk.store.confirm_stopped(worker).await?);
        send_on(&desk, &task, &pair[1], 1, false).await?;
        for i in [first, 1 - first] {
            if i == 0 {
                assert!(desk.store.to_go_on("home").await?.is_empty());
                sqlx::query(
                    "UPDATE runs SET limited_until=limited_until-7200,
                    started_at=strftime('%Y-%m-%dT%H:%M:%fZ',started_at,'-2 hours'),
                    ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours') WHERE phase=?",
                )
                .bind(&worker.phase)
                .execute(&desk.raw)
                .await?;
                let due = desk.store.to_go_on("home").await?;
                assert_eq!(due.len(), 1, "{due:?}");
                assert_eq!(due[0].phase, worker.phase);
                let go = desk
                    .store
                    .go_on_after_limit(
                        "home",
                        &due[0],
                        Order {
                            asks: &due[0].asks,
                            ..order()
                        },
                        known,
                    )
                    .await?
                    .unwrap();
                desk.store.runs_for(&go.worker, "drew").await?;
                assert_eq!(go.worker.generation, 2);
            } else {
                continue_review(&desk, &pair[1], 1).await?;
            }
            desk.restart().await?;
        }
        assert!(desk.store.to_go_on("home").await?.is_empty());
        assert!(desk.store.to_start("home").await?.is_empty());
        assert_eq!(desk.plan(&task).await?.starts.unwrap().used, 0);
    }
    Ok(())
}

#[tokio::test]
async fn a_peer_start_cannot_clear_a_sign_out_or_spend_the_waiting_answer() -> Result<()> {
    use orchard_store::SignIn;
    for first in [0, 1] {
        let (mut desk, task, pair) = two_reviewers().await?;
        for (i, run) in pair.iter().enumerate() {
            send_on(&desk, &task, run, i, true).await?;
        }
        let other = 1 - first;
        let account = REVIEWERS[other];
        desk.store
            .observed_person("home", account, SignIn::Out)
            .await?;
        continue_review(&desk, &pair[first], first).await?;
        desk.restart().await?;
        assert!(
            desk.store
                .waiting_for_sign_in("home")
                .await?
                .contains(account)
        );
        assert!(desk.store.to_start("home").await?.is_empty());
        assert!(
            desk.store
                .start_approved(
                    "home",
                    &pair[other].worker.phase,
                    "base",
                    reviewer(other),
                    Some("drew")
                )
                .await?
                .is_err()
        );
        desk.store
            .observed_person("home", account, SignIn::In(Some("drew".into())))
            .await?;
        continue_review(&desk, &pair[other], other).await?;
        assert!(desk.store.to_start("home").await?.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn a_grant_ends_when_the_approval_switches_off_the_last_steps() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Report").await?;
    sqlx::query("UPDATE phases SET part_of='Rollout' WHERE task=? AND name='Report'")
        .bind(&task)
        .execute(&desk.raw)
        .await?;
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let last = does(&desk, &task, "Build").await?;
    let off = chosen(false, false);
    let shown = Approve {
        publication: 1,
        ..first(&off)
    };
    outside::grant_at_the_end(&desk.store, &desk.raw, &task, shown, &last).await
}

#[tokio::test]
async fn switching_off_the_last_steps_compares_effects_before_saving_the_choice() -> Result<()> {
    let desk = Desk::open().await?;
    let task = task(&desk, "Report").await?;
    sqlx::query(
        "UPDATE phases SET name='Check it again', part_of='Rollout' WHERE task=? AND name='Report'",
    )
    .bind(&task)
    .execute(&desk.raw)
    .await?;
    done(approves(&desk, &task, &chosen(true, false), None).await?);
    let result = does(&desk, &task, "Build").await?;
    let off = chosen(false, false);
    let before = on_and_off(&desk, &task).await?;
    let shown = || Approve {
        publication: 1,
        ..first(&off)
    };
    let request = tap();
    let store = &desk.store;
    let stale = store
        .approve_after(
            request,
            &task,
            shown(),
            &Default::default(),
            "[]",
            |ending| {
                assert_eq!(ending.endings, [result.as_str()]);
                assert!(ending.openings.is_empty());
                std::future::ready(false)
            },
        )
        .await?;
    assert!(matches!(
        stale,
        Tapped::Refused(orchard_store::Refusal::EffectsChanged)
    ));
    assert_eq!(on_and_off(&desk, &task).await?, before);
    assert!(!store.was_made(request).await?);
    done(
        store
            .approve_after(
                request,
                &task,
                shown(),
                &Default::default(),
                "[]",
                |ending| {
                    std::future::ready(
                        ending.endings == [result.as_str()] && ending.openings.is_empty(),
                    )
                },
            )
            .await?,
    );
    assert_eq!(on_and_off(&desk, &task).await?.0, ["Build"]);
    let replay = store
        .approve_after(
            request,
            &task,
            shown(),
            &Default::default(),
            "[]",
            |_| -> std::future::Ready<bool> { panic!("already approved") },
        )
        .await?;
    assert!(matches!(replay, Tapped::Repeat(_)));
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Report {
    None,
    Accepted,
    Off,
    SwitchedOff,
    Skipped,
}

#[tokio::test]
async fn the_review_that_finishes_the_group_survives_leaving_out_a_later_step() -> Result<()> {
    for order in [[2, 1], [1, 2]] {
        for report in [
            Report::Skipped,
            Report::None,
            Report::Accepted,
            Report::Off,
            Report::SwitchedOff,
        ] {
            for step in [2, 1, 0] {
                review_reopened(order, report, Some(step)).await?;
            }
            match report {
                Report::Skipped => review_reopened(order, report, None).await?,
                Report::Accepted => review_reopened(order, report, Some(3)).await?,
                _ => {}
            }
        }
    }
    Ok(())
}

async fn review_reopened(
    [first, last]: [usize; 2],
    report: Report,
    reopen: Option<usize>,
) -> Result<()> {
    use orchard_core::{artifact::Who, may_create::Right};

    let desk = Desk::open().await?;
    let store = &desk.store;
    let upstream = UpstreamView {
        host: "github.com".into(),
        repository: "tide/timer".into(),
        branch: "main".into(),
        opens: None,
    };
    done(
        store
            .set_upstream(tap(), &desk.project, Some(&upstream), None)
            .await?,
    );
    let right = Right {
        who: Who::ByItself,
        draft: false,
        words: false,
        bound: Default::default(),
    };
    let rule = (&right, "Open it.", "letter", "digest");
    done(
        store
            .set_create_rule(tap(), &desk.project, Some(rule), 0, 0)
            .await?,
    );
    let (task, ids) =
        review_with_report(&desk, "", (report != Report::None).then_some(true)).await?;
    let mut choices = selected(true).to_vec();
    choices[2].on = false;
    if report != Report::None {
        choices.push(Chosen {
            part: Part::Step,
            name: "Report".into(),
            on: report != Report::Off,
        });
    }
    done(approves(&desk, &task, &choices, None).await?);
    let run = |i| desk.start_from(&task, i, "built");
    let build = done(desk.start_from(&task, 0, "main").await?);
    store.lease(&build.worker, order_policy()).await?;
    ends(&desk, &build, "built", true).await?;
    let mut final_id = String::new();
    for i in [first, last] {
        let review = done(run(i).await?);
        store.lease(&review.worker, order_policy()).await?;
        final_id = accept_review(&desk, &review, false).await?;
    }
    let line = || async {
        store
            .task("home", &task)
            .await
            .map(|view| view.unwrap().lines.remove(0))
    };
    let before = line().await?.rest;
    match report {
        Report::Accepted => {
            let later = done(run(3).await?);
            store.lease(&later.worker, order_policy()).await?;
            final_id = ends(&desk, &later, "built", true).await?;
        }
        Report::SwitchedOff => {
            choices.last_mut().unwrap().on = false;
            done(approves(&desk, &task, &choices, None).await?);
        }
        Report::Skipped => {
            let rest = before.as_ref().unwrap();
            assert_eq!(rest.result, final_id);
            assert_eq!(rest.phases, [ids[4].clone()]);
            done(store.leave_out(tap(), &task, rest).await?);
        }
        Report::Off | Report::None => {}
    }
    let now = line().await?;
    assert_eq!(now.result.as_ref(), Some(&final_id), "{last} {report:?}");
    let case = format!("accepted last {last}, {report:?}, reopen {reopen:?}");
    let left = now.left_out.as_ref();
    if let Some(left) = left {
        assert_eq!(left.rest.phases, [ids[4].clone()]);
    }
    let publication = if report == Report::SwitchedOff { 2 } else { 1 };
    if let Some(at) = reopen {
        let phases = desk.phases(&task).await?;
        let result = phases[at].3.as_ref().unwrap();
        let later = &phases[at + 1..];
        let results: Vec<_> = later.iter().filter_map(|p| p.3.clone()).collect();
        let saves: Vec<_> = later
            .iter()
            .filter(|p| p.2 > 0)
            .map(|p| (p.0.clone(), p.2))
            .collect();
        let undo = Undoes {
            publication,
            results: &results,
            saves: &saves,
            left_out: left.map(|left| left.id.as_str()),
            ..Undoes::default()
        };
        done(store.reopen(tap(), result, undo, "Again").await?);
    } else {
        done(store.bring_back(tap(), &task, &left.unwrap().id).await?);
        assert_eq!(line().await?.rest.unwrap().result, final_id);
    }
    let reopened = line().await?;
    assert!(reopened.left_out.is_none(), "{case}");
    assert!(reopened.result.is_none(), "{case}");
    assert!(store.to_create("home").await?.is_empty(), "{case}");
    if left.is_some() {
        let old = store.leave_out(tap(), &task, &before.unwrap()).await?;
        assert!(
            matches!(old, Tapped::Refused(Refusal::Outdated)),
            "{case}: {old:?}"
        );
    }
    let end = if matches!(report, Report::Skipped | Report::Accepted) {
        3
    } else {
        2
    };
    for step in reopen.unwrap_or(3)..=end {
        let base = if step == 0 { "main" } else { "built" };
        let worker = done(desk.start_from(&task, step, base).await?);
        let handled = store
            .lease(&worker.worker, order_policy())
            .await?
            .unwrap()
            .ids;
        let saving = Saving {
            after: worker.after,
            files: "built",
            note: "",
            handled: &handled,
        };
        let review = matches!(step, 1 | 2).then_some(orchard_core::review::Word::Clear);
        let Finished::Proposed(result) = store
            .finish(&worker.worker, saving, "Done", &[], review)
            .await?
        else {
            panic!("{case}: no result for step {step}")
        };
        store.confirm_stopped(&worker.worker).await?;
        let phases = desk.phases(&task).await?;
        let announced = orchard_core::accept::finishes(
            &worker.worker.phase,
            phases
                .iter()
                .map(|p| (p.0.as_str(), matches!(p.1, Status::Done | Status::LeftOut))),
        );
        assert_eq!(announced, step == end, "{case}: {step}");
        let preview = if announced {
            store.on_acceptance("home", &task, &result).await?
        } else {
            None
        };
        assert_eq!(
            preview.as_ref().map(|one| &one.result),
            announced.then_some(&result),
            "{case}: {step}"
        );
        let decide = Decide {
            result: &result,
            commit: "built",
            publication,
            checks: &[],
            touched: None,
            verdict: Verdict::Accept {
                despite_checks: false,
            },
            note: "",
        };
        let agrees = |due| std::future::ready(!announced || due == preview);
        done(
            store
                .decide_after(tap(), decide, None, "[]", agrees)
                .await?,
        );
        let accepted = line().await?;
        let expected = announced.then_some(&result);
        assert_eq!(accepted.result.as_ref(), expected, "{case}: {step}");
        assert!(accepted.left_out.is_none(), "{case}: {step}");
        let due = store.to_create("home").await?;
        assert_eq!(due, preview.as_slice(), "{case}: {step}");
    }
    Ok(())
}
