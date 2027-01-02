use orchard_core::RunFor;
use sqlx::Result;

use crate::{
    Store,
    values::is_for,
    workers::{Worker, is_active},
};

/// What a worker may do. The store refuses the other role's operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// It works on one phase of a task.
    Phase,
    /// It designs with the owner, before anything is approved.
    Design,
    /// It reviews such a design.
    DesignReview,
    /// It answers questions for one project.
    Lead,
    /// It answers the owner in a thread, which belongs to no project.
    Thread,
    /// It reads the logs of a flag before a step, and has one answer to give.
    Logs,
    ReviewRequest,
}

impl Store {
    /// Give a worker its token, once. `hash` is the token's SHA-256 in lowercase hex.
    ///
    /// False means it is no longer active or already has one.
    pub async fn admit(&self, worker: &Worker, hash: &str) -> Result<bool> {
        let mut tx = self.write().await?;
        if !is_active(&mut tx, worker).await? {
            return Ok(false);
        }
        let admitted = sqlx::query(
            "INSERT INTO worker_sessions(hash,space,phase,generation) VALUES (?,?,?,?)
            ON CONFLICT(space,phase,generation) DO NOTHING",
        )
        .bind(hash)
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(admitted.rows_affected() == 1)
    }

    /// The worker behind a token. `None` once that worker is fenced.
    pub async fn admitted(&self, hash: &str) -> Result<Option<(Worker, Role)>> {
        let found: Option<Admitted> = sqlx::query_as(
            "SELECT s.space, s.phase, s.generation, p.project, p.task, p.designs, p.review, p.rollout, p.review_task
            FROM worker_sessions s
            JOIN workers w USING(space,phase,generation)
            JOIN phases p ON p.space=s.space AND p.id=s.phase
            WHERE s.hash=? AND w.state='active'",
        )
        .bind(hash)
        .fetch_optional(&self.0)
        .await?;
        Ok(found.map(admitted))
    }
}

/// A run, and whose it is as [`is_for`] takes it.
pub(crate) type Admitted = (
    String,
    String,
    i64,
    Option<String>,
    Option<String>,
    bool,
    bool,
    Option<String>,
    Option<String>,
);

pub(crate) fn admitted(row: Admitted) -> (Worker, Role) {
    let (space, phase, generation, project, task, designs, review, rollout, review_task) = row;
    let worker = Worker {
        space,
        phase,
        generation,
    };
    let role = match is_for((project, task, rollout, review_task)) {
        RunFor::Task { .. } => match (designs, review) {
            (false, _) => Role::Phase,
            (true, false) => Role::Design,
            (true, true) => Role::DesignReview,
        },
        RunFor::Lead { .. } => Role::Lead,
        RunFor::Thread => Role::Thread,
        RunFor::Logs { .. } => Role::Logs,
        RunFor::ReviewRequest { .. } => Role::ReviewRequest,
    };
    (worker, role)
}
