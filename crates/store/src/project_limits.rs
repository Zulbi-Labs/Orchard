// Decides: data, rights, start
use orchard_core::{RunFor, project_limits::Limits};
use serde::Serialize;
use sqlx::{Error, Result, SqliteConnection};

use crate::{
    Refusal, Store, Tap, Tapped, Worker,
    commands::Touches,
    values::{is_for, json},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReading {
    pub phase: String,
    pub name: String,
    pub generation: i64,
    pub title: Option<String>,
    pub tokens: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectUsage {
    pub limits: Limits,
    pub ended: i64,
    pub readings: Vec<RunReading>,
    pub charge_micros: Option<i64>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub enum ProjectLimit {
    Tasks,
    Tokens,
    Review,
}

pub(crate) async fn read(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    details: bool,
) -> Result<ProjectUsage> {
    let (tasks, tokens, reviewed) = sqlx::query_as(
        "SELECT task_limit,token_limit,reviewed_missing FROM projects WHERE space=? AND id=?",
    )
    .bind(space)
    .bind(project)
    .fetch_one(&mut *tx)
    .await?;
    let mut usage = ProjectUsage {
        limits: Limits {
            tasks,
            tokens,
            reviewed,
            ..Limits::default()
        },
        ..ProjectUsage::default()
    };
    if !details && ![tasks, tokens].into_iter().flatten().any(|limit| limit > 0) {
        return Ok(usage);
    }
    // A worker can hand in its result before its tool prints the final total.
    let rows = sqlx::query_as::<_, (Option<String>, bool, Option<i64>, Option<i64>)>(
        "SELECT task,ended,reported_tokens,charge_micros FROM project_runs
         WHERE space=? AND project=?",
    )
    .bind(space)
    .bind(project)
    .fetch_all(&mut *tx)
    .await?;
    for (task, ended, reported, charge) in rows {
        if !ended {
            usage.limits.running.extend(task);
            continue;
        }
        usage.ended += 1;
        if let Some(charge) = charge {
            usage.charge_micros = Some(
                usage
                    .charge_micros
                    .unwrap_or_default()
                    .saturating_add(charge),
            );
        }
        if let Some(n) = reported {
            usage.limits.used = usage.limits.used.saturating_add(n);
        } else {
            usage.limits.missing += 1;
        }
    }
    if details && usage.limits.missing > 0 {
        let rows = sqlx::query_as(
            "SELECT r.phase,p.name,r.generation,t.title,r.reported_tokens FROM project_runs r
             JOIN phases p ON p.space=r.space AND p.id=r.phase
             LEFT JOIN tasks t ON t.space=r.space AND t.id=r.task
             WHERE r.space=? AND r.project=? AND r.ended
             ORDER BY r.reported_tokens IS NOT NULL,r.phase,r.generation",
        )
        .bind(space)
        .bind(project)
        .fetch_all(tx)
        .await?;
        usage.readings = rows
            .into_iter()
            .map(|(phase, name, generation, title, tokens)| RunReading {
                phase,
                name,
                generation,
                title,
                tokens,
            })
            .collect();
    }
    Ok(usage)
}

/// Every new run goes through here, inside the write that takes its place.
pub(crate) async fn check(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    automatic: bool,
) -> Result<()> {
    let place = sqlx::query_as(
        "SELECT project,task,rollout,review_task FROM phases WHERE space=? AND id=?",
    )
    .bind(space)
    .bind(phase)
    .fetch_one(&mut *tx)
    .await?;
    let (project, task) = match is_for(place) {
        RunFor::Thread => return Ok(()),
        RunFor::Task { project, task } => (project, Some(task)),
        RunFor::Lead { project } => (project, None),
        RunFor::ReviewRequest { task } => {
            let project = crate::tasks::project_of(tx, space, &task).await?.ok_or(Error::RowNotFound)?;
            (project, Some(task))
        }
        RunFor::Logs { rollout } => sqlx::query_as(
            "SELECT t.project,o.task FROM rollouts o JOIN tasks t ON t.space=o.space AND t.id=o.task
             WHERE o.space=? AND o.id=?",
        )
        .bind(space)
        .bind(rollout)
        .fetch_one(&mut *tx)
        .await?,
    };
    let limits = read(tx, space, &project, false).await?.limits;
    if let Some(wait) = limits.wait(task.as_deref(), automatic) {
        return Err(Error::Configuration(Box::new(wait)));
    }
    Ok(())
}

impl Store {
    pub async fn task_wait(
        &self,
        space: &str,
        task: &str,
        automatic: bool,
    ) -> Result<Option<String>> {
        let mut tx = self.0.begin().await?;
        let Some(project) = crate::tasks::project_of(&mut tx, space, task).await? else {
            return Ok(None);
        };
        let limits = read(&mut tx, space, &project, false).await?.limits;
        Ok(limits
            .wait(Some(task), automatic)
            .map(|why| why.to_string()))
    }

    /// A first look before asking the tool. The write checks again.
    pub async fn project_limits(&self, space: &str, project: &str) -> Result<Limits> {
        let mut tx = self.0.begin().await?;
        Ok(read(&mut tx, space, project, false).await?.limits)
    }

    /// Final output arrives even for a worker already fenced by a result or question. Once its
    /// stop is confirmed, missing readings are immutable too, so their count identifies the set.
    pub async fn report_usage(
        &self,
        worker: &Worker,
        tokens: Option<i64>,
        charge_micros: Option<i64>,
    ) -> Result<()> {
        let report = sqlx::query(
            "UPDATE runs SET reported_tokens=?1, charge_micros=iif(paid_key,?2,NULL)
             WHERE space=?3 AND phase=?4 AND generation=?5 AND reported_tokens IS NULL AND charge_micros IS NULL
             AND EXISTS (SELECT 1 FROM workers WHERE space=?3 AND phase=?4 AND generation=?5 AND stopped=0 AND state<>'replaced')",
        )
        .bind(tokens)
        .bind(charge_micros)
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation);
        self.change(report).await?;
        Ok(())
    }

    pub async fn set_project_limit(
        &self,
        tap: Tap<'_>,
        project: &str,
        field: ProjectLimit,
        value: i64,
        was: Option<i64>,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let what = json(&("project limit", project, field, value, was));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(project))
            .await?
        {
            return Ok(earlier.into());
        }
        if !(0..=9_007_199_254_740_991).contains(&value) {
            return Ok(Refusal::Outdated.into());
        }
        let limits = match read(&mut tx, space, project, false).await {
            Ok(usage) => usage.limits,
            Err(Error::RowNotFound) => return Ok(Refusal::Missing.into()),
            Err(error) => return Err(error),
        };
        let column = match field {
            ProjectLimit::Tasks if was == limits.tasks => "task_limit",
            ProjectLimit::Tokens if was == limits.tokens => "token_limit",
            ProjectLimit::Review
                if was == limits.tokens
                    && limits.warning() == Some(orchard_core::project_limits::Wait::Unknown)
                    && value == limits.missing =>
            {
                "reviewed_missing"
            }
            _ => return Ok(Refusal::Outdated.into()),
        };
        sqlx::query(&format!(
            "UPDATE projects SET {column}=? WHERE space=? AND id=?"
        ))
        .bind(value)
        .bind(space)
        .bind(project)
        .execute(&mut *tx)
        .await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}
