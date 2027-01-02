// Decides: rights, start, data
//! A variation only subtracts. The original workflow and the proposal remain immutable.
use crate::{
    NeedsPerson, Store,
    values::{from_json, json},
};
use orchard_core::needs_person::{Action, Level, restriction};
use sha2::{Digest, Sha256};
use sqlx::{Result, SqliteConnection};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskLimits {
    pub workflow: Vec<String>,
    pub asks: Vec<String>,
    pub changed: Option<String>,
    pub shown: Option<String>,
    pub(crate) above: Vec<(String, Level)>,
}

impl TaskLimits {
    pub fn at(&self, step: &str, action: Action) -> Option<Level> {
        let above = self
            .above
            .iter()
            .filter(|(name, _)| name == action.name())
            .map(|(_, l)| *l)
            .min();
        restriction(
            action,
            Some(step),
            &self.workflow,
            &self.asks,
            self.changed.is_some(),
            above,
        )
    }
}

fn defaults(root: &serde_json::Value) -> Result<Vec<String>> {
    let mut limits = vec![];
    for step in root["workflow"]["phases"].as_array().into_iter().flatten() {
        if let Some(asks) = step.get("askMe") {
            let names: Vec<String> = from_json(&asks.to_string())?;
            let name = step["name"].as_str().unwrap_or_default();
            for action in names {
                limits.push(format!("{action}:{name}"));
            }
        }
    }
    Ok(limits)
}

/// A project copy can predate a stricter shared copy. Keep the two independent
/// snapshots, but do not let an old project default override the wider limit.
pub(crate) async fn workflow_limits(
    tx: &mut SqliteConnection,
    space: &str,
    snapshot: &str,
) -> Result<Vec<String>> {
    let root: serde_json::Value = from_json(snapshot)?;
    let mut all = defaults(&root)?;
    if root["workflowCopy"]["scope"]
        .as_str()
        .is_some_and(|s| s != "all")
    {
        let shared: Option<String> = sqlx::query_scalar(
            "SELECT snapshot FROM workflow_versions WHERE space=? AND workflow=? AND scope=''
            ORDER BY revision DESC LIMIT 1",
        )
        .bind(space)
        .bind(root["workflow"]["id"].as_str())
        .fetch_optional(tx)
        .await?;
        if let Some(shared) = shared {
            for rule in defaults(&from_json(&shared)?)? {
                if !all.contains(&rule) {
                    all.push(rule);
                }
            }
        }
    }
    Ok(all)
}

pub(crate) async fn comparison(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    initiative: Option<&str>,
    identity: &str,
    mut limits: TaskLimits,
) -> Result<TaskLimits> {
    let rows: Vec<(i64, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT number,action,CASE WHEN initiative IS NOT NULL THEN 2
             WHEN project IS NOT NULL THEN 1 ELSE 0 END,ended_at
         FROM needs_person WHERE space=? AND artifact IS NULL AND
            (project IS NULL OR project=? AND (initiative IS NULL OR initiative=?))
         ORDER BY number",
    )
    .bind(space)
    .bind(project)
    .bind(initiative)
    .fetch_all(&mut *tx)
    .await?;
    if !limits.workflow.is_empty() || !limits.asks.is_empty() || limits.changed.is_some() {
        // The owner can select any offered account before sending this page.
        // Its choice number also changes when its original settings return.
        let accounts: Vec<(String, String, i64, bool)> = sqlx::query_as(
            "SELECT id,kind,choice,budget='not_set' FROM accounts WHERE space=? ORDER BY id",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        limits.shown = Some(format!(
            "{:x}",
            Sha256::digest(json(&(
                space,
                project,
                initiative,
                identity,
                &accounts,
                &rows,
                &limits.workflow,
                &limits.asks
            )))
        ));
    }
    limits.above = rows
        .into_iter()
        .filter(|row| row.3.is_none())
        .map(|(_, name, n, _)| {
            (
                name,
                match n {
                    0 => Level::Space,
                    1 => Level::Project,
                    _ => Level::Initiative,
                },
            )
        })
        .collect();
    Ok(limits)
}

type StoredLimits = (
    String,
    Option<String>,
    String,
    String,
    String,
    Option<String>,
    String,
);
type HeldLimits = (String, String, String, Option<String>, Option<String>, i64);

fn combined(workflow: &str, current: &str) -> Result<Vec<String>> {
    let mut all: Vec<String> = from_json(workflow)?;
    all.extend(from_json::<Vec<String>>(current)?);
    Ok(all)
}

pub(crate) async fn read(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<TaskLimits> {
    let (project, initiative, workflow, current, asks, changed, revision): StoredLimits = sqlx::query_as(
        "SELECT t.project,m.initiative,coalesce(l.workflow,'[]'),coalesce(l.current_limits,'[]'),coalesce(l.asks,'[]'),l.changed,coalesce(l.revision,'')
        FROM tasks t LEFT JOIN task_limits l ON l.space=t.space AND l.task=t.id
        LEFT JOIN members m ON m.space=t.space AND m.task=t.id WHERE t.space=? AND t.id=?")
        .bind(space).bind(task).fetch_one(&mut *tx).await?;
    comparison(
        tx,
        space,
        &project,
        initiative.as_deref(),
        &json(&(task, revision)),
        TaskLimits {
            workflow: combined(&workflow, &current)?,
            asks: from_json(&asks)?,
            changed,
            ..Default::default()
        },
    )
    .await
}

pub(crate) async fn confirm(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    shown: Option<&str>,
) -> Result<bool> {
    if read(tx, space, task).await?.shown.as_deref() != shown {
        return Ok(false);
    }
    if shown.is_some() {
        sqlx::query("UPDATE task_limits SET changed=NULL,revision=lower(hex(randomblob(16))) WHERE space=? AND task=?")
            .bind(space).bind(task).execute(tx).await?;
    }
    Ok(true)
}

impl Store {
    pub async fn task_limits(&self, space: &str, task: &str) -> Result<TaskLimits> {
        read(&mut *self.0.begin().await?, space, task).await
    }
}

pub(crate) async fn holders(
    tx: &mut SqliteConnection,
    space: &str,
    action: Action,
    tasks: &str,
    id: &str,
    also: &str,
    phase: bool,
) -> Result<Vec<NeedsPerson>> {
    let sql = format!("SELECT l.workflow,l.current_limits,l.asks,l.changed,(SELECT name FROM phases WHERE space=?1 AND id=?3 AND task=l.task),l.changed_at
        FROM task_limits l WHERE l.space=?1 AND l.task IN ({tasks}) AND ?2 IS NOT NULL AND ?4 IS NOT NULL");
    let rows: Vec<HeldLimits> = sqlx::query_as(&sql)
        .bind(space)
        .bind(action.name())
        .bind(id)
        .bind(also)
        .fetch_all(tx)
        .await?;
    let mut found = vec![];
    for (workflow, current, asks, changed, name, at) in rows {
        let step = if phase { name.as_deref() } else { None };
        if let Some(level) = restriction(
            action,
            step,
            &combined(&workflow, &current)?,
            &from_json::<Vec<String>>(&asks)?,
            changed.is_some(),
            None,
        ) {
            found.push(NeedsPerson {
                action,
                level,
                id: None,
                name: changed.unwrap_or_default(),
                number: 0,
                at,
                by: String::new(),
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::needs_person::{About, held};
    use sqlx::{Connection, Executor, sqlite::SqliteConnectOptions};

    #[tokio::test]
    async fn every_row_agrees_with_the_dispatch_guard_at_every_level() -> Result<()> {
        let mut db =
            SqliteConnection::connect_with(&SqliteConnectOptions::new().foreign_keys(false))
                .await?;
        db.execute(sqlx::raw_sql(include_str!("schema.sql")))
            .await?;
        db.execute(sqlx::raw_sql(r#"
INSERT INTO tasks(space,id,project,title,outcome,workflow,snapshot) VALUES ('s','t','p','Task','','w','{}');
INSERT INTO members(space,task,project,initiative) VALUES ('s','t','p','i');
INSERT INTO lines(space,id,task,number) VALUES ('s','l','t',1);
INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,line)
VALUES ('s','b','p','t',1,'Build','','',0,'[]','l');
INSERT INTO task_limits(space,task,workflow,asks) VALUES ('s','t','[]','[]');
"#)).await?;
        for action in Action::TASK {
            let mut cases = vec![
                None,
                Some(Level::Workflow),
                Some(Level::Task),
                Some(Level::Changed),
            ];
            if Action::ALL.contains(&action) {
                cases.extend([
                    Some(Level::Space),
                    Some(Level::Project),
                    Some(Level::Initiative),
                ]);
            }
            for level in cases {
                db.execute("SAVEPOINT one_case").await?;
                match level {
                    None => {}
                    Some(Level::Changed) => {
                        db.execute("UPDATE task_limits SET changed='A limit changed.'")
                            .await?;
                    }
                    Some(Level::Task | Level::Workflow) => {
                        let column = if level == Some(Level::Task) {
                            "asks"
                        } else {
                            "workflow"
                        };
                        sqlx::query(&format!("UPDATE task_limits SET {column}=json_array(?)"))
                            .bind(format!("{}:Build", action.name()))
                            .execute(&mut db)
                            .await?;
                    }
                    Some(at) => {
                        sqlx::query("INSERT INTO needs_person(space,project,initiative,action,at,by) VALUES('s',?,?,?,1,'owner')")
                            .bind((at != Level::Space).then_some("p"))
                            .bind((at == Level::Initiative).then_some("i"))
                            .bind(action.name()).execute(&mut db).await?;
                    }
                }
                let row = read(&mut db, "s", "t").await?.at("Build", action);
                let about = match action {
                    Action::Start | Action::Accept => About::Phase("b"),
                    _ => About::Task("t"),
                };
                let guard = held(&mut db, "s", action, about)
                    .await?
                    .map(|one| one.level);
                assert_eq!(row, guard, "{action:?} {level:?}");
                assert_eq!(
                    row,
                    if action == Action::Ready {
                        Some(Level::Workflow)
                    } else {
                        level
                    }
                );
                db.execute("ROLLBACK TO one_case").await?;
                db.execute("RELEASE one_case").await?;
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn task_limits_stay_with_one_line() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("task.db");
        let options = SqliteConnectOptions::new()
            .filename(&file)
            .create_if_missing(true)
            .foreign_keys(false);
        let mut db = SqliteConnection::connect_with(&options).await?;
        db.execute(sqlx::raw_sql(include_str!("schema.sql")))
            .await?;
        db.execute(sqlx::raw_sql(r#"
INSERT INTO tasks(space,id,project,title,outcome,workflow,snapshot)
VALUES ('s','t','p','Task','','w','{"workflow":{"id":"w"}}'),('s','sibling','p','Other','','w','{"workflow":{"id":"w"}}');
INSERT INTO lines(space,id,task,number) VALUES ('s','l','t',1);
INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,line)
VALUES ('s','b','p','t',1,'Build','','',0,'[]','l'),('s','r','p','t',2,'Review','','',1,'[]','l');
INSERT INTO task_limits(space,task,workflow,asks) VALUES ('s','t','["merge:Build"]','["start:Build","answer:Review"]');
"#)).await?;
        let rules = read(&mut db, "s", "t").await?;
        assert!(rules.shown.is_some());
        for (id, step, action, expected) in [
            ("b", "Build", Action::Start, Some(Level::Task)),
            ("r", "Review", Action::Start, None),
            ("b", "Build", Action::Answer, Some(Level::Task)),
            ("r", "Review", Action::Merge, Some(Level::Workflow)),
            ("r", "Review", Action::Open, None),
        ] {
            assert_eq!(rules.at(step, action), expected);
            assert_eq!(
                held(&mut db, "s", action, About::Phase(id))
                    .await?
                    .map(|one| one.level),
                expected
            );
        }
        assert!(
            held(&mut db, "s", Action::Merge, About::Task("sibling"))
                .await?
                .is_none()
        );
        db.execute("INSERT INTO accounts(space,id,name,kind) VALUES ('s','one','One','stand_in')")
            .await?;
        let seen = read(&mut db, "s", "t").await?;
        for _ in 0..2 {
            db.execute("UPDATE accounts SET balanced=NOT balanced, choice=choice+1")
                .await?;
        }
        assert!(!confirm(&mut db, "s", "t", seen.shown.as_deref()).await?);
        let rules = read(&mut db, "s", "t").await?;
        db.execute(
            "INSERT INTO needs_person(space,project,action,at,by) VALUES('s','p','open',1,'owner')",
        )
        .await?;
        assert_eq!(
            held(&mut db, "s", Action::Open, About::Task("t"))
                .await?
                .unwrap()
                .level,
            Level::Project
        );
        db.execute("UPDATE needs_person SET ended_at=2,ended_by='owner'")
            .await?;
        db.close().await?;
        let mut db = SqliteConnection::connect_with(&options).await?;
        let newer = read(&mut db, "s", "t").await?;
        assert_ne!(rules.shown, newer.shown);
        assert_eq!(newer.at("Build", Action::Open), Some(Level::Changed));
        assert!(!confirm(&mut db, "s", "t", None).await?);
        assert!(!confirm(&mut db, "s", "t", rules.shown.as_deref()).await?);
        assert!(confirm(&mut db, "s", "t", newer.shown.as_deref()).await?);
        assert!(!confirm(&mut db, "s", "t", newer.shown.as_deref()).await?);
        assert_eq!(
            read(&mut db, "s", "t").await?.at("Build", Action::Open),
            None
        );
        db.execute(sqlx::raw_sql(r#"
INSERT INTO tasks(space,id,project,title,outcome,workflow,snapshot)
VALUES ('s','approved','p','Approved','','w','{"workflow":{"id":"w"}}'),
       ('s','brief','p','Brief','','w','{"workflow":{"id":"w"}}');
INSERT INTO task_limits(space,task,workflow,asks) VALUES ('s','approved','[]','["answer:Build"]');
INSERT INTO publications(space,task,number,revision,by) VALUES ('s','approved',1,1,'owner');
INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,designs,part_of)
VALUES ('s','d','p','brief',1,'Design','','',1,'[]',1,'Design');
INSERT INTO brief_yes(space,task,number,revision,by) VALUES ('s','brief',1,1,'owner');
"#)).await?;
        let approved = read(&mut db, "s", "approved").await?;
        let brief = read(&mut db, "s", "brief").await?;
        let mut prior = None;
        for (revision, source) in [(1, "A"), (2, "B"), (3, "A")] {
            let snapshot = if source == "B" {
                r#"{"workflow":{"phases":[{"name":"Review","askMe":["start"]}]}}"#
            } else {
                "{}"
            };
            sqlx::query("INSERT INTO workflow_versions VALUES ('s','w','',?,?,?)")
                .bind(revision)
                .bind(source)
                .bind(snapshot)
                .execute(&mut db)
                .await?;
            assert_eq!(read(&mut db, "s", "approved").await?, approved);
            assert_eq!(read(&mut db, "s", "brief").await?, brief);
            let draft = read(&mut db, "s", "sibling").await?;
            assert!(draft.changed.is_some());
            assert!(!confirm(&mut db, "s", "sibling", prior.as_deref()).await?);
            prior = draft.shown;
            let now = read(&mut db, "s", "t").await?;
            assert_ne!(newer.shown, now.shown);
            let reason = if source == "B" {
                Level::Workflow
            } else {
                Level::Changed
            };
            assert_eq!(now.at("Review", Action::Start), Some(reason));
            assert_eq!(
                held(&mut db, "s", Action::Start, About::Phase("r"))
                    .await?
                    .unwrap()
                    .level,
                reason
            );
        }
        Ok(())
    }
}
