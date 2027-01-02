// Guards rights, data: one place per running task and one reading per run
// Runs with: rights
// In Orchard: yes

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;

use desk::{Desk, done, tap};
use orchard_store::{
    Ending,
    ProjectLimit::{self, Review, Tasks, Tokens},
    ProjectUsage, Refusal, Tapped, Worker,
};
use sqlx::Result;

fn wait(error: sqlx::Error) -> orchard_core::project_limits::Wait {
    let sqlx::Error::Configuration(reason) = error else {
        panic!("{error}")
    };
    *reason.downcast().expect("a project limit")
}

async fn set(desk: &Desk, field: ProjectLimit, value: i64, was: Option<i64>) -> Result<()> {
    done(
        desk.store
            .set_project_limit(tap(), &desk.project, field, value, was)
            .await?,
    );
    Ok(())
}

async fn usage(desk: &Desk) -> Result<ProjectUsage> {
    Ok(desk.store.projects("home").await?.remove(0).usage)
}

async fn end(desk: &Desk, worker: &Worker) -> Result<()> {
    desk.store
        .end_run(worker, Ending::Finished, "", None)
        .await?;
    assert!(desk.store.confirm_stopped(worker).await?);
    Ok(())
}

#[tokio::test]
async fn two_tasks_claim_the_last_place_in_one_write_each() -> Result<()> {
    let desk = Desk::open().await?;
    let (a, b) = (desk.ready("One").await?, desk.ready("Two").await?);
    set(&desk, Tasks, 1, None).await?;
    let (a_run, b_run) = tokio::join!(desk.start(&a, 0), desk.start(&b, 0));
    let (winner, other, error) = match (a_run, b_run) {
        (Ok(run), Err(error)) => (done(run), b, error),
        (Err(error), Ok(run)) => (done(run), a, error),
        runs => panic!("{runs:?}"),
    };
    assert_eq!(wait(error).to_string(), "1 task running");
    assert_eq!(usage(&desk).await?.limits.running.len(), 1);
    desk.store
        .end_run(&winner.worker, Ending::Finished, "", None)
        .await?;
    assert!(desk.start(&other, 0).await.is_err());
    desk.store.confirm_stopped(&winner.worker).await?;
    done(desk.start(&other, 0).await?);
    Ok(())
}

#[tokio::test]
async fn lowering_the_limit_never_stops_work_or_spends_a_waiting_approval() -> Result<()> {
    let mut desk = Desk::open().await?;
    let a = done(desk.start(&desk.ready("One").await?, 0).await?);
    let b = done(desk.start(&desk.ready("Two").await?, 0).await?);
    let c = desk.ready("Three").await?;
    done(desk.by_itself(&c, &[0]).await?);
    set(&desk, Tasks, 1, None).await?;
    assert_eq!(
        wait(desk.start_approved().await.unwrap_err()).to_string(),
        "2 tasks running"
    );
    desk.restart().await?;
    assert_eq!(usage(&desk).await?.limits.running.len(), 2);
    end(&desk, &a.worker).await?;
    assert_eq!(
        wait(desk.start_approved().await.unwrap_err()).to_string(),
        "1 task running"
    );
    end(&desk, &b.worker).await?;
    assert_eq!(desk.start_approved().await?.len(), 1);
    assert!(desk.start_approved().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn an_unknown_run_stays_unknown_after_review_and_a_new_one_waits_again() -> Result<()> {
    let mut desk = Desk::open().await?;
    let first = done(desk.start(&desk.ready("First").await?, 0).await?);
    end(&desk, &first.worker).await?;
    set(&desk, Tokens, 100, None).await?;
    let next = desk.ready("Next").await?;
    done(desk.by_itself(&next, &[0]).await?);
    assert_eq!(
        wait(desk.start_approved().await.unwrap_err()).to_string(),
        "Token total unknown"
    );
    let manual = done(desk.start(&desk.ready("Manual").await?, 0).await?);
    end(&desk, &manual.worker).await?;
    let old = desk
        .store
        .set_project_limit(tap(), &desk.project, Review, 1, Some(100))
        .await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    set(&desk, Review, 2, Some(100)).await?;
    desk.restart().await?;
    let read = usage(&desk).await?;
    assert_eq!((read.ended, read.readings.len()), (2, 2));
    let run = desk.start_approved().await?.remove(0).1.worker;
    end(&desk, &run).await?;
    desk.store.report_usage(&run, Some(0), None).await?;
    let later = desk.ready("Later").await?;
    done(desk.by_itself(&later, &[0]).await?);
    assert_eq!(
        wait(desk.start_approved().await.unwrap_err()).to_string(),
        "Token total unknown"
    );
    set(&desk, Tokens, 0, Some(100)).await?;
    assert_eq!(desk.start_approved().await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_overshoot_counts_once_and_only_a_tap_can_go_on() -> Result<()> {
    let desk = Desk::open().await?;
    set(&desk, Tokens, 100, None).await?;
    let first = done(desk.start(&desk.ready("First").await?, 0).await?);
    let worker = first.worker;
    desk.store
        .report_usage(&worker, Some(125), Some(9900))
        .await?;
    desk.store
        .report_usage(&worker, Some(1), Some(2000))
        .await?;
    assert_eq!(usage(&desk).await?.limits.used, 0);
    end(&desk, &worker).await?;
    let read = usage(&desk).await?;
    assert_eq!((read.limits.used, read.charge_micros), (125, None));
    let next = desk.ready("Next").await?;
    done(desk.by_itself(&next, &[0]).await?);
    assert_eq!(
        wait(desk.start_approved().await.unwrap_err()).to_string(),
        "Token limit reached"
    );
    let manual = done(desk.start(&next, 0).await?);
    desk.store
        .report_usage(&manual.worker, Some(10), None)
        .await?;
    end(&desk, &manual.worker).await?;
    assert_eq!(usage(&desk).await?.limits.used, 135);
    Ok(())
}

#[tokio::test]
async fn limits_survive_archive_and_the_project_returns_paused() -> Result<()> {
    let desk = Desk::open().await?;
    set(&desk, Tasks, 2, None).await?;
    set(&desk, Tokens, 0, None).await?;
    desk.goes_to_the_archive().await?;
    assert_eq!(
        desk.store
            .set_project_limit(tap(), &desk.project, Tasks, 3, Some(2))
            .await?,
        Tapped::Refused(Refusal::ProjectArchived)
    );
    desk.comes_back().await?;
    let project = desk.store.projects("home").await?.remove(0);
    assert!(project.pause.now.is_some());
    assert_eq!(project.usage.limits.tasks, Some(2));
    assert_eq!(project.usage.limits.tokens, Some(0));
    Ok(())
}

#[tokio::test]
async fn the_lead_uses_tokens_but_takes_no_task_place() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    done(
        store
            .set_lead(tap(), &desk.project, Some("codex"), true, None, None)
            .await?,
    );
    desk.ask(&desk.ready("Question").await?).await?;
    set(&desk, Tasks, 1, None).await?;
    let _running = done(desk.start(&desk.ready("Other").await?, 0).await?);
    let order = desk::order();
    set(&desk, Tokens, 50, None).await?;
    let wake = || store.start_lead("home", &desk.project, "base", order.policy, order.reach);
    let Err(error) = wake().await else {
        panic!("missing reading")
    };
    assert_eq!(wait(error).to_string(), "Token total unknown");
    set(&desk, Review, 1, Some(50)).await?;
    let orchard_store::LeadStarted::New(lead) = wake().await? else {
        panic!("no Lead")
    };
    assert_eq!(usage(&desk).await?.limits.running.len(), 1);
    store.report_usage(&lead.worker, Some(50), None).await?;
    end(&desk, &lead.worker).await?;
    let read = usage(&desk).await?;
    assert_eq!(read.limits.used, 50);
    assert_eq!(read.readings.len(), 2);
    assert_eq!(read.readings[0].tokens, None);
    assert_eq!(read.readings[1].tokens, Some(50));
    assert_eq!(read.limits.running.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_charge_goes_by_how_the_run_was_paid_when_it_started() -> Result<()> {
    let desk = Desk::open().await?;
    sqlx::query("UPDATE accounts SET by_use='paid' WHERE id='codex'")
        .execute(&desk.raw)
        .await?;
    let paid = done(desk.start(&desk.ready("Paid").await?, 0).await?);
    sqlx::query("UPDATE accounts SET by_use=NULL WHERE id='codex'")
        .execute(&desk.raw)
        .await?;
    desk.store
        .report_usage(&paid.worker, Some(3), Some(12300))
        .await?;
    end(&desk, &paid.worker).await?;
    assert_eq!(usage(&desk).await?.charge_micros, Some(12300));
    Ok(())
}

#[tokio::test]
async fn removing_a_limit_cannot_end_a_pause() -> Result<()> {
    let desk = Desk::open().await?;
    let first = done(desk.start(&desk.ready("First").await?, 0).await?);
    let next = desk.ready("Next").await?;
    done(desk.by_itself(&next, &[0]).await?);
    set(&desk, Tasks, 1, None).await?;
    assert!(desk.start_approved().await.is_err());
    done(
        desk.store
            .pause(tap(), &desk.project, 0, orchard_store::Running::MayFinish)
            .await?,
    );
    set(&desk, Tasks, 0, Some(1)).await?;
    end(&desk, &first.worker).await?;
    assert!(desk.start_approved().await?.is_empty());
    assert_eq!(
        desk.store
            .starts_when_it_goes_on("home", &desk.project)
            .await?
            .len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn the_backup_keeps_the_choices_and_readings_as_they_were() -> Result<()> {
    let desk = Desk::open().await?;
    set(&desk, Tokens, 100, None).await?;
    let run = done(desk.start(&desk.ready("First").await?, 0).await?);
    desk.store.report_usage(&run.worker, Some(83), None).await?;
    end(&desk, &run.worker).await?;
    let missing = done(desk.start(&desk.ready("Next").await?, 0).await?);
    end(&desk, &missing.worker).await?;
    set(&desk, Review, 1, Some(100)).await?;
    let original = usage(&desk).await?;
    let path = desk.file.with_file_name("backup.db");
    orchard_store::copy_data(&desk.file, &path).await?;
    set(&desk, Tokens, 0, Some(100)).await?;
    let backup = orchard_store::Store::open(&path).await?;
    assert_eq!(backup.projects("home").await?.remove(0).usage, original);
    assert_eq!(original.limits.warning(), None);
    assert_eq!(original.limits.used, 83);
    Ok(())
}

#[tokio::test]
async fn a_replacement_before_launch_releases_the_place() -> Result<()> {
    let mut desk = Desk::open().await?;
    let task = desk.ready("One").await?;
    set(&desk, Tasks, 1, None).await?;
    let first = done(desk.start(&task, 0).await?).worker;
    done(
        desk.store
            .stop(tap(), &first.phase, first.generation)
            .await?,
    );
    let next = done(desk.start(&task, 0).await?).worker;
    end(&desk, &next).await?;
    assert!(usage(&desk).await?.limits.running.is_empty());
    for restart in [false, true] {
        if restart {
            desk.restart().await?;
        }
        let stopped: bool =
            sqlx::query_scalar("SELECT stopped FROM workers WHERE state='replaced'")
                .fetch_one(&desk.raw)
                .await?;
        assert!(!stopped);
        desk.store.report_usage(&first, Some(100), None).await?;
        let read = usage(&desk).await?;
        assert_eq!(read.limits.used, 0);
        assert_eq!(read.ended, 2);
        assert!(read.limits.running.is_empty());
    }
    done(desk.start(&desk.ready("Other").await?, 0).await?);
    Ok(())
}

#[tokio::test]
async fn a_warning_stays_with_the_tap_and_keeps_its_start_history() -> Result<()> {
    let desk = Desk::open().await?;
    set(&desk, Tokens, 1, None).await?;
    let first = done(desk.start(&desk.ready("First").await?, 0).await?);
    end(&desk, &first.worker).await?;
    let task = desk.ready("Next").await?;
    let phase = &desk.phases(&task).await?[0].0;
    let warning = Some("Token total unknown".to_string());
    let tap = tap().starting(&warning);
    let plan = desk.plan(&task).await?.version;
    let asks = orchard_store::Asks {
        model: Some("another".into()),
        effort: None,
    };
    let start = |tap| {
        desk.store.start(
            tap,
            phase,
            "base",
            &[],
            &[],
            orchard_store::Order {
                asks: &asks,
                plan,
                ..desk::order()
            },
        )
    };
    done(start(tap).await?);
    set(&desk, Tokens, 0, Some(1)).await?;
    assert!(matches!(start(tap).await?, Tapped::Repeat(_)));
    assert!(matches!(
        start(tap.starting(&None)).await?,
        Tapped::Refused(Refusal::Conflict)
    ));
    assert_eq!(desk.store.start_taps("home", &task).await?.len(), 1);
    Ok(())
}
