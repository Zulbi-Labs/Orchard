// Guards data: a proposed sequence must extend the whole history on disk and in review
// Runs with: data
// In Orchard: yes
//! Disposable experiment for #779. The released Store remains the only way to reach the baseline.

use std::path::Path;

use orchard_store::{Store, VERSION, copy_data, data_number};
use sqlx::{ConnectOptions, Connection, Executor, SqliteConnection, sqlite::SqliteConnectOptions};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct File {
    name: &'static str,
    needs: Option<&'static str>,
    sql: &'static str,
}

const LABELS: File = File {
    name: "labels",
    needs: None,
    sql: include_str!("migrations/labels.sql"),
};
const COLORS: File = File {
    name: "colors",
    needs: None,
    sql: include_str!("migrations/colors.sql"),
};
const INDEX: File = File {
    name: "find-label",
    needs: Some("labels"),
    sql: include_str!("migrations/find-label.sql"),
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    number: i64,
    file: File,
}

fn validate(steps: &[Step]) -> Result {
    for (i, step) in steps.iter().enumerate() {
        if step.number != VERSION + 1 + i as i64 {
            return Err("gap or repeated number".into());
        }
        let seen = |name| steps[..i].iter().any(|s| s.file.name == name);
        if seen(step.file.name) {
            return Err("duplicate name".into());
        }
        if let Some(name) = step.file.needs
            && !seen(name)
        {
            return Err(format!("waiting for {name}").into());
        }
    }
    Ok(())
}

fn before_review(accepted: &[Step], file: File) -> Result<Vec<Step>> {
    let mut proposed = accepted.to_vec();
    proposed.push(Step {
        number: VERSION + 1 + accepted.len() as i64,
        file,
    });
    validate(&proposed)?;
    Ok(proposed)
}

fn gate(accepted: &[Step], reviewed: &[Step]) -> Result {
    if reviewed.len() != accepted.len() + 1 || !reviewed.starts_with(accepted) {
        return Err("stale predecessor: assign again, recheck and review".into());
    }
    validate(reviewed)
}

fn sequence(files: &[File]) -> Result<Vec<Step>> {
    let mut accepted = vec![];
    for &file in files {
        let reviewed = before_review(&accepted, file)?;
        gate(&accepted, &reviewed)?;
        accepted = reviewed;
    }
    Ok(accepted)
}

#[test]
fn the_queue_cannot_repair_a_stale_review() -> Result {
    let a = before_review(&[], LABELS)?;
    let b = before_review(&[], COLORS)?;
    assert_eq!(
        before_review(&b, INDEX).unwrap_err().to_string(),
        "waiting for labels"
    );
    for (first, other) in [(&a, &b), (&b, &a)] {
        gate(&[], first)?;
        let stale = gate(first, other).unwrap_err();
        assert_eq!(
            stale.to_string(),
            "stale predecessor: assign again, recheck and review"
        );
        let fresh = before_review(first, other[0].file)?;
        gate(first, &fresh)?;
        assert_eq!(other[0].number, VERSION + 1);
        assert_eq!(fresh[1].number, VERSION + 2);
    }
    let ab = sequence(&[LABELS, COLORS])?;
    let ba = sequence(&[COLORS, LABELS])?;
    let reviewed = before_review(&ab, INDEX)?;
    assert!(gate(&ba, &reviewed).is_err());
    assert!(gate(&a, &reviewed).is_err());
    let mut changed = ab.clone();
    changed[0].file.sql = "SELECT 1";
    assert!(gate(&changed, &reviewed).is_err());
    for wrong in [VERSION + 2, VERSION + 4] {
        let mut gap = reviewed.clone();
        gap[2].number = wrong;
        assert!(gate(&ab, &gap).is_err());
    }
    let mut duplicate = reviewed.clone();
    duplicate[2].file = LABELS;
    assert!(gate(&ab, &duplicate).is_err());
    let mut premature = ba.clone();
    premature[1].file = INDEX;
    assert_eq!(
        gate(&b, &premature).unwrap_err().to_string(),
        "waiting for labels"
    );
    Ok(())
}

async fn connect(path: &Path) -> sqlx::Result<SqliteConnection> {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .connect()
        .await
}

async fn prefix(db: &mut SqliteConnection, steps: &[Step]) -> Result<usize> {
    let number: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut *db)
        .await?;
    if number > VERSION + steps.len() as i64 {
        return Err("newer data".into());
    }
    if number <= VERSION {
        let trial: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name GLOB 'trial_*')",
        )
        .fetch_one(&mut *db)
        .await?;
        if trial {
            return Err("history and number disagree".into());
        }
        return Ok(0);
    }
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='trial_history')")
            .fetch_one(&mut *db)
            .await?;
    if !exists {
        return Err("history and number disagree".into());
    }
    let rows: Vec<(i64, String, Option<String>, String)> =
        sqlx::query_as("SELECT number,name,needs,body FROM trial_history ORDER BY number")
            .fetch_all(&mut *db)
            .await?;
    if number != VERSION + rows.len() as i64 {
        return Err("history and number disagree".into());
    }
    for ((n, name, needs, body), step) in rows.iter().zip(steps) {
        let file = step.file;
        if (*n, name.as_str(), needs.as_deref(), body.as_str())
            != (step.number, file.name, file.needs, file.sql)
        {
            return Err("divergent history".into());
        }
    }
    Ok(rows.len())
}

async fn upgrade(path: &Path, backup: &Path, steps: &[Step]) -> Result {
    validate(steps)?;
    let was = data_number(path).await?;
    if was.is_none_or(|n| n < VERSION) {
        if was.is_some() {
            let mut old = connect(path).await?;
            prefix(&mut old, &[]).await?;
            old.close().await?;
            copy_data(path, backup).await?;
        }
        Store::open(path).await?.close().await;
    }
    let mut db = connect(path).await?;
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let done = prefix(&mut tx, steps).await?;
    if done < steps.len() && was.is_some_and(|n| n >= VERSION) {
        copy_data(path, backup).await?;
    }
    if done == 0 && !steps.is_empty() {
        tx.execute("CREATE TABLE trial_history (number INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, needs TEXT, body TEXT NOT NULL) STRICT").await?;
    }
    for Step { number, file } in &steps[done..] {
        tx.execute(sqlx::raw_sql(file.sql)).await?;
        if file.name == INDEX.name && std::env::var_os(CRASH).is_some() {
            std::process::exit(77);
        }
        sqlx::query("INSERT INTO trial_history VALUES (?,?,?,?)")
            .bind(number)
            .bind(file.name)
            .bind(file.needs)
            .bind(file.sql)
            .execute(&mut *tx)
            .await?;
        tx.execute(format!("PRAGMA user_version = {number}").as_str())
            .await?;
    }
    tx.commit().await?;
    db.close().await?;
    Ok(())
}

async fn check(path: &Path, steps: &[Step]) -> Result {
    assert_eq!(data_number(path).await?, Some(VERSION + steps.len() as i64));
    let mut db = connect(path).await?;
    assert_eq!(prefix(&mut db, steps).await?, steps.len());
    let objects: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_schema WHERE name GLOB 'trial_*' ORDER BY name",
    )
    .fetch_all(&mut db)
    .await?;
    let mut expected = vec![];
    if !steps.is_empty() {
        expected.push("trial_history");
    }
    for step in steps {
        match step.file {
            LABELS => {
                expected.push("trial_labels");
                let labels: Vec<String> = sqlx::query_scalar("SELECT label FROM trial_labels")
                    .fetch_all(&mut db)
                    .await?;
                assert_eq!(labels, ["waiting"]);
            }
            COLORS => {
                expected.push("trial_colors");
                let colors: Vec<String> = sqlx::query_scalar("SELECT color FROM trial_colors")
                    .fetch_all(&mut db)
                    .await?;
                assert_eq!(colors, ["blue"]);
            }
            INDEX => expected.push("trial_find_label"),
            _ => panic!("unknown trial file"),
        }
    }
    expected.sort();
    assert_eq!(objects, expected);
    db.close().await?;
    Ok(())
}

#[tokio::test]
async fn fresh_and_every_prefix_in_both_orders() -> Result {
    for order in [
        [LABELS, COLORS, INDEX],
        [COLORS, LABELS, INDEX],
        [LABELS, INDEX, COLORS],
    ] {
        let all = sequence(&order)?;
        for from in 0..=all.len() {
            for to in from..=all.len() {
                let dir = tempfile::tempdir()?;
                let [db, backup, restored] = ["db", "copy", "restored"].map(|s| dir.path().join(s));
                upgrade(&db, &backup, &all[..from]).await?;
                check(&db, &all[..from]).await?;
                assert!(!backup.exists());
                upgrade(&db, &backup, &all[..to]).await?;
                check(&db, &all[..to]).await?;
                assert_eq!(backup.exists(), from < to);
                if from < to {
                    check(&backup, &all[..from]).await?;
                    std::fs::copy(&backup, &restored)?;
                    upgrade(&restored, &backup, &all[..from]).await?;
                    check(&restored, &all[..from]).await?;
                }
            }
        }
    }
    Ok(())
}

async fn tasks(path: &Path) -> Result<Vec<String>> {
    let mut db = connect(path).await?;
    let ids = sqlx::query_scalar("SELECT id FROM tasks ORDER BY id")
        .fetch_all(&mut db)
        .await?;
    db.close().await?;
    Ok(ids)
}

const CRASH: &str = "ORCHARD_TRIAL_EXIT_AFTER_INDEX";

#[tokio::test]
async fn exit_after_ddl_before_recording_it() -> Result {
    let all = sequence(&[LABELS, COLORS, INDEX])?;
    if let Some(dir) = std::env::var_os(CRASH) {
        let dir = Path::new(&dir);
        return upgrade(&dir.join("db"), &dir.join("copy"), &all).await;
    }
    let dir = tempfile::tempdir()?;
    let [db, backup, retry] = ["db", "copy", "retry"].map(|s| dir.path().join(s));
    upgrade(&db, &backup, &all[..1]).await?;
    let died = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "exit_after_ddl_before_recording_it"])
        .env(CRASH, dir.path())
        .output()?;
    assert_eq!(died.status.code(), Some(77), "{died:?}");
    check(&db, &all[..1]).await?;
    check(&backup, &all[..1]).await?;
    upgrade(&db, &retry, &all).await?;
    check(&db, &all).await
}

#[tokio::test]
async fn lowering_the_number_cannot_reenter_the_legacy_upgrade() -> Result {
    let all = sequence(&[LABELS, COLORS])?;
    for forged in [VERSION, VERSION - 1] {
        let dir = tempfile::tempdir()?;
        let [db, backup] = ["db", "copy"].map(|s| dir.path().join(s));
        upgrade(&db, &backup, &all).await?;
        let mut conn = connect(&db).await?;
        conn.execute(format!("PRAGMA user_version = {forged}").as_str())
            .await?;
        conn.close().await?;
        assert_eq!(
            upgrade(&db, &backup, &all).await.unwrap_err().to_string(),
            "history and number disagree"
        );
        assert_eq!(data_number(&db).await?, Some(forged));
        assert!(!backup.exists());
    }
    Ok(())
}

#[tokio::test]
async fn old_snapshots_are_copied_before_the_released_upgrade() -> Result {
    let all = sequence(&[LABELS, COLORS, INDEX])?;
    for (number, dump) in [
        (41, include_str!("../../../journeys/from-41.sql")),
        (42, include_str!("../../../journeys/from-42.sql")),
        (43, include_str!("../../../journeys/from-43.sql")),
        (44, include_str!("../../../journeys/from-44.sql")),
    ] {
        let dir = tempfile::tempdir()?;
        let [db, backup] = ["db", "copy"].map(|s| dir.path().join(s));
        let mut conn = connect(&db).await?;
        conn.execute(sqlx::raw_sql(dump)).await?;
        conn.close().await?;
        let ids = tasks(&db).await?;
        assert!(!ids.is_empty());
        upgrade(&db, &backup, &all).await?;
        check(&db, &all).await?;
        assert_eq!(tasks(&db).await?, ids);
        assert_eq!(data_number(&backup).await?, Some(number));
        assert_eq!(tasks(&backup).await?, ids);
    }
    Ok(())
}

#[tokio::test]
async fn neither_a_newer_nor_an_equal_length_fork_can_be_opened() -> Result {
    let dir = tempfile::tempdir()?;
    let [db, backup] = ["db", "copy"].map(|s| dir.path().join(s));
    let ab = sequence(&[LABELS, COLORS])?;
    upgrade(&db, &backup, &ab).await?;
    assert!(
        matches!(Store::open(&db).await, Err(sqlx::Error::Configuration(why)) if why.to_string().contains("newer Orchard"))
    );
    let ba = sequence(&[COLORS, LABELS, INDEX])?;
    for (build, reason) in [
        (&ab[..1], "newer data"),
        (&ba[..2], "divergent history"),
        (&ba[..], "divergent history"),
    ] {
        assert_eq!(
            upgrade(&db, &backup, build).await.unwrap_err().to_string(),
            reason
        );
        check(&db, &ab).await?;
        assert!(!backup.exists());
    }
    Ok(())
}

#[tokio::test]
async fn an_error_or_a_missing_copy_leaves_the_predecessor_intact() -> Result {
    let dir = tempfile::tempdir()?;
    let [db, backup] = ["db", "copy"].map(|s| dir.path().join(s));
    let all = sequence(&[LABELS, COLORS, INDEX])?;
    upgrade(&db, &backup, &all[..1]).await?;
    std::fs::write(&backup, "cannot overwrite this")?;
    assert!(upgrade(&db, &backup, &all).await.is_err());
    check(&db, &all[..1]).await?;
    std::fs::remove_file(&backup)?;
    let mut broken = all.clone();
    broken[2].file.sql = "CREATE UNIQUE INDEX trial_find_label ON trial_labels(label);
        INSERT INTO trial_labels VALUES ('waiting')";
    let error = upgrade(&db, &backup, &broken).await.unwrap_err();
    assert!(
        error.to_string().contains("UNIQUE constraint failed"),
        "{error}"
    );
    check(&db, &all[..1]).await?;
    check(&backup, &all[..1]).await?;
    upgrade(&db, &dir.path().join("retry"), &all).await?;
    check(&db, &all).await
}

#[tokio::test]
async fn a_high_last_number_cannot_hide_a_hole_or_an_edit() -> Result {
    let all = sequence(&[LABELS, COLORS, INDEX])?;
    for (sql, reason) in [
        (
            "DELETE FROM trial_history WHERE name='colors'",
            "history and number disagree",
        ),
        ("DROP TABLE trial_history", "history and number disagree"),
        (
            "UPDATE trial_history SET number=1 WHERE name='labels'",
            "divergent history",
        ),
        (
            "UPDATE trial_history SET body='SELECT 1' WHERE name='colors'",
            "divergent history",
        ),
        (
            "UPDATE trial_history SET needs=NULL WHERE name='find-label'",
            "divergent history",
        ),
        (
            "UPDATE trial_history SET name='other' WHERE name='labels'",
            "divergent history",
        ),
    ] {
        let dir = tempfile::tempdir()?;
        let [db, backup] = ["db", "copy"].map(|s| dir.path().join(s));
        upgrade(&db, &backup, &all).await?;
        let mut conn = connect(&db).await?;
        conn.execute(sql).await?;
        conn.close().await?;
        assert_eq!(data_number(&db).await?, Some(VERSION + 3));
        assert_eq!(
            upgrade(&db, &backup, &all).await.unwrap_err().to_string(),
            reason
        );
        assert!(!backup.exists());
    }
    Ok(())
}
