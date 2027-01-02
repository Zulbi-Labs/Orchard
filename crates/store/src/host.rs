//! What only the Host needs: receipts of tool calls, where a worker stands, which checks to run
//! next and which accepted commits the owner's repository does not have yet.

use orchard_core::{
    AccountKind, RunFor,
    delivery::{QUESTION, RESULT},
};
use sqlx::{Result, Row as _, SqliteConnection};

use crate::{
    Store,
    checks::may_start,
    commands::Tap,
    leads::may_act,
    projects::kind_name,
    read::{JoinedView, SaveView},
    sessions::{Admitted, Role, admitted},
    threads::FolderRead,
    values::{PhaseFacts, is_for, json, new_id},
    who_accepts::{OTHER_SETTINGS, end_with_account},
    workers::{Asks, Worker},
};

/// One tool call of a run. The bridge makes the ID and sends it again if it lost the reply.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    pub id: &'a str,
    pub tool: &'a str,
}

/// What a call made. Read the rest from the things it names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub tool: String,
    /// What the Host added to the answer, as JSON.
    pub extra: String,
    /// The save's number and commit.
    pub save: Option<(i64, String)>,
    pub result: Option<String>,
    pub request: Option<String>,
    /// The question is with the project's Lead now.
    pub with_lead: bool,
    pub feedback: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Begun {
    New,
    /// This call did its work before. Nothing may happen again.
    Before(Made),
    Fenced,
}

/// One worker whose work is in a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worked {
    pub generation: i64,
    pub account: String,
    /// What it said of its result. `None` if it ended without one and another went on.
    pub summary: Option<String>,
}

/// Where a worker stands. The next save builds on this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub is_for: RunFor,
    pub account: String,
    pub read_only: bool,
    /// The number of the owner's yes that it works from: to a brief if it [`Self::designs`], and else to
    /// a design.
    pub publication: i64,
    pub designs: bool,
    /// It is the independent review.
    pub review: bool,
    /// The phase's newest save, or 0.
    pub after: i64,
    /// The commit this worker's folder started from, or its own last save.
    pub files: String,
    /// This worker saved something itself.
    pub has_saved: bool,
    /// Orchard started it by itself, see [`crate::RunView::automatic`].
    pub automatic: bool,
    pub asks: Asks,
    /// Set if the task reviews a pull request: where that left its branch. The folder has the files
    /// that steer a tool from there, so it is not exactly `files`.
    pub before: Option<String>,
    /// What it reads, if it runs in a thread with a folder.
    pub reads: Option<FolderRead>,
    /// The owner interrupted the run before, so only the same agent may go on in this one.
    pub interrupts: bool,
}

/// Something a worker was handed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handling {
    pub delivery: i64,
    /// Set if it is a question or a result for a Lead, with its ID.
    pub question: Option<String>,
    pub done: bool,
}

/// A check that waits for its turn, with a phase whose current save it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextCheck {
    pub phase: String,
    pub commit: String,
    pub name: String,
}

/// What a worker or a Lead reported about its own work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedbackView {
    pub id: String,
    /// As JSON, in the form of the contract.
    pub content: String,
    pub at: String,
    pub account: String,
    pub phase: String,
    pub phase_name: String,
    /// Absent for a Lead, which works for the whole project.
    pub task: Option<String>,
    pub task_title: Option<String>,
}

/// An accepted commit that the owner's repository does not have yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owed {
    pub project: String,
    pub task: String,
    pub phase: String,
    pub generation: i64,
    pub result: String,
    pub commit: String,
    /// The phase's last accepted commit that got there, if any.
    pub before: Option<String>,
    /// The branch that has that one.
    pub branch: Option<String>,
    /// The branch that this one is going to be, once a try or a tap of the owner named it.
    pub chosen: Option<String>,
    /// Why the last try failed. Empty if there was none.
    pub problem: String,
    /// Its task is dropped, so it waits.
    pub rests: bool,
}

/// What came of adding an accepted commit to the owner's repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given<'a> {
    There,
    Failed(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reported {
    /// Kept, with this ID.
    Kept(String),
    /// This run has reported as much as it may.
    TooMany,
    /// It belongs to no project, and feedback is shown with one.
    WrongRole,
    Fenced,
}

/// The most feedback from one run.
pub const MOST_FEEDBACK: i64 = 20;

const MADE: &str = "SELECT c.tool, c.extra, c.save, s.files, c.result, c.request,
    coalesce(q.with_lead,0) AS with_lead, c.feedback
    FROM calls c LEFT JOIN saves s ON s.space=c.space AND s.phase=c.phase AND s.number=c.save
    LEFT JOIN requests q ON q.space=c.space AND q.id=c.request
    WHERE c.space=? AND c.phase=? AND c.generation=? AND c.call=?
    AND coalesce(c.save,c.request,c.feedback) IS NOT NULL";

type MadeRow = (
    String,
    String,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
);

async fn made(tx: &mut SqliteConnection, worker: &Worker, call: &str) -> Result<Option<Made>> {
    let row: Option<MadeRow> = sqlx::query_as(MADE)
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .bind(call)
        .fetch_optional(tx)
        .await?;
    Ok(row.map(
        |(tool, extra, save, files, result, request, with_lead, feedback)| Made {
            tool,
            extra,
            save: save.zip(files),
            result,
            request,
            with_lead,
            feedback,
        },
    ))
}

impl Store {
    /// Make a tool known. `balanced` holds only for a new one, because later the owner decides.
    /// `by_use` is a mark of all settings of an account that is paid by use, and `None` for every
    /// other. With another mark the account asks the owner first again, and a Lead on it accepts nothing
    /// until they allow it again.
    pub async fn know_account(
        &self,
        space: &str,
        id: &str,
        name: &str,
        kind: AccountKind,
        balanced: bool,
        by_use: Option<&str>,
    ) -> Result<()> {
        let mut tx = self.write().await?;
        let is_another: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM accounts WHERE space=? AND id=? AND by_use IS NOT ?)",
        )
        .bind(space)
        .bind(id)
        .bind(by_use)
        .fetch_one(&mut *tx)
        .await?;
        if is_another {
            end_with_account(&mut tx, space, id, OTHER_SETTINGS).await?;
            crate::beforehand::lost_account(&mut tx, space, id).await?;
        }
        sqlx::query(
            "INSERT INTO accounts(space,id,name,kind,balanced,by_use) VALUES (?,?,?,?,?,?)
            ON CONFLICT(space,id) DO UPDATE SET name=excluded.name, kind=excluded.kind,
                balanced=balanced AND by_use IS excluded.by_use, by_use=excluded.by_use,
                choice=choice+(by_use IS NOT excluded.by_use)
            WHERE name<>excluded.name OR kind<>excluded.kind OR by_use IS NOT excluded.by_use",
        )
        .bind(space)
        .bind(id)
        .bind(name)
        .bind(kind_name(kind))
        .bind(balanced)
        .bind(by_use)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// The accounts that are paid by use are `known` now. The owner took away every other, so what
    /// they allowed there ends, also if the same one comes back. One that went before there were
    /// marks has none, and only its ID tells, which begins with `prefix`.
    pub async fn forget_by_use(&self, space: &str, prefix: &str, known: &[&str]) -> Result<()> {
        let known = json(&known);
        let mut tx = self.write().await?;
        let gone: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM accounts WHERE space=?1
            AND (by_use IS NOT NULL OR substr(id,1,length(?2))=?2)
            AND id NOT IN (SELECT value FROM json_each(?3))",
        )
        .bind(space)
        .bind(prefix)
        .bind(&known)
        .fetch_all(&mut *tx)
        .await?;
        for account in &gone {
            end_with_account(&mut tx, space, account, OTHER_SETTINGS).await?;
            crate::beforehand::lost_account(&mut tx, space, account).await?;
        }
        sqlx::query(
            "UPDATE accounts SET balanced=0, by_use=NULL, budget='not_set', choice=choice+1
            WHERE space=?1 AND (by_use IS NOT NULL OR substr(id,1,length(?2))=?2)
                AND id NOT IN (SELECT value FROM json_each(?3))
                AND (by_use IS NOT NULL OR balanced OR budget<>'not_set')",
        )
        .bind(space)
        .bind(prefix)
        .bind(&known)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// Whether this tap already made its change. The Host asks before it compares anything
    /// itself, because the change makes what was on screen outdated.
    pub async fn was_made(&self, tap: Tap<'_>) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM commands WHERE space=? AND request=? AND owner=?)",
        )
        .bind(tap.space)
        .bind(tap.request)
        .bind(tap.owner)
        .fetch_one(&self.0)
        .await
    }

    /// A moment in Unix seconds as the owner's clock shows it, with the date if it is not today.
    pub async fn clock(&self, at: i64) -> Result<String> {
        sqlx::query_scalar(
            "SELECT strftime(iif(date(?1,'unixepoch','localtime')=date('now','localtime'),
            '%H:%M','%Y-%m-%d %H:%M'),?1,'unixepoch','localtime')",
        )
        .bind(at)
        .fetch_one(&self.0)
        .await
    }

    /// A moment in seconds since 1970, as everything here writes it down. None if no calendar has it.
    pub async fn moment(&self, at: i64) -> Result<Option<String>> {
        sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ',?,'unixepoch')")
            .bind(at)
            .fetch_one(&self.0)
            .await
    }

    /// This moment, as everything here writes it down.
    pub async fn now(&self) -> Result<String> {
        sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')")
            .fetch_one(&self.0)
            .await
    }

    /// Name a call before doing its work. Whatever the run then makes is written down as made by
    /// this call, in the same transaction. A call that failed can be made again.
    pub async fn begin_call(&self, worker: &Worker, call: Call<'_>, extra: &str) -> Result<Begun> {
        let mut tx = self.write().await?;
        if let Some(made) = made(&mut tx, worker, call.id).await? {
            return Ok(Begun::Before(made));
        }
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(Begun::Fenced);
        }
        // An earlier call that made nothing can no longer make anything.
        sqlx::query(
            "DELETE FROM calls WHERE space=? AND phase=? AND generation=?
            AND coalesce(save,request,feedback) IS NULL",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO calls(space,phase,generation,call,tool,extra) VALUES (?,?,?,?,?,?)",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .bind(call.id)
        .bind(call.tool)
        .bind(extra)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Begun::New)
    }

    /// What a call made, also after its run ended.
    pub async fn made(&self, worker: &Worker, call: &str) -> Result<Option<Made>> {
        made(&mut *self.0.acquire().await?, worker, call).await
    }

    /// The worker a token was given to, also after it ended. Only for reading what it did.
    pub async fn once_admitted(&self, hash: &str) -> Result<Option<(Worker, Role)>> {
        let found: Option<Admitted> = sqlx::query_as(
            "SELECT s.space, s.phase, s.generation, p.project, p.task, p.designs, p.review, p.rollout, p.review_task
            FROM worker_sessions s
            JOIN phases p ON p.space=s.space AND p.id=s.phase WHERE s.hash=?",
        )
        .bind(hash)
        .fetch_optional(&self.0)
        .await?;
        Ok(found.map(admitted))
    }

    /// A call that asked for what was already there gets the same answer as the first one.
    pub async fn repeat_save(&self, worker: &Worker, call: &str, save: i64) -> Result<()> {
        self.change(
            sqlx::query(
                "UPDATE calls SET save=? WHERE space=? AND phase=? AND generation=? AND call=?
            AND save IS NULL",
            )
            .bind(save)
            .bind(&worker.space)
            .bind(&worker.phase)
            .bind(worker.generation)
            .bind(call),
        )
        .await?;
        Ok(())
    }

    pub async fn standing(&self, worker: &Worker) -> Result<Option<Standing>> {
        let row = sqlx::query(
            "SELECT p.project, p.task, p.rollout, p.review_task, r.account, p.read_only, p.designs, p.review,
            r.publication,
            (SELECT coalesce(max(number),0) FROM saves a WHERE a.space=p.space AND a.phase=p.id) AS last_save,
            r.base, s.files, w.automatic, r.asked_model, r.asked_effort,
            (SELECT v.base FROM reviews v WHERE v.space=p.space AND v.task=p.task) AS review_base,
            EXISTS (SELECT 1 FROM interrupts i WHERE i.space=r.space AND i.phase=r.phase
                AND i.started=r.generation) AS interrupts
            FROM runs r JOIN phases p ON p.space=r.space AND p.id=r.phase
            JOIN workers w ON w.space=r.space AND w.phase=r.phase AND w.generation=r.generation
            LEFT JOIN saves s ON s.space=r.space AND s.phase=r.phase AND s.number=
                (SELECT max(number) FROM saves o WHERE o.space=r.space AND o.phase=r.phase
                    AND o.generation=r.generation)
            WHERE r.space=? AND r.phase=? AND r.generation=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_optional(&self.0)
        .await?;
        let reads = sqlx::query(
            "SELECT f.folder, f.git, a.branch, a.version FROM thread_reads a
            JOIN thread_folders f USING(space,phase) WHERE space=? AND phase=? AND generation=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_optional(&self.0)
        .await?;
        let reads = reads.as_ref().map(FolderRead::from).transpose()?.flatten();
        row.map(|row| {
            let files: Option<String> = row.try_get("files")?;
            Ok(Standing {
                is_for: is_for((
                    row.try_get("project")?,
                    row.try_get("task")?,
                    row.try_get("rollout")?,
                    row.try_get("review_task")?,
                )),
                account: row.try_get("account")?,
                read_only: row.try_get("read_only")?,
                designs: row.try_get("designs")?,
                review: row.try_get("review")?,
                publication: row.try_get("publication")?,
                after: row.try_get("last_save")?,
                has_saved: files.is_some(),
                automatic: row.try_get("automatic")?,
                files: files.unwrap_or(row.try_get("base")?),
                asks: Asks {
                    model: row.try_get("asked_model")?,
                    effort: row.try_get("asked_effort")?,
                },
                before: row.try_get("review_base")?,
                reads,
                interrupts: row.try_get("interrupts")?,
            })
        })
        .transpose()
    }

    /// The newest save of a phase or a Lead.
    pub async fn save_view(&self, space: &str, phase: &str) -> Result<Option<SaveView>> {
        let row: Option<(i64, String, String, String)> = sqlx::query_as(
            "SELECT number,files,note,at FROM saves WHERE space=? AND phase=?
            ORDER BY number DESC LIMIT 1",
        )
        .bind(space)
        .bind(phase)
        .fetch_optional(&self.0)
        .await?;
        Ok(row.map(|(number, commit, note, at)| SaveView {
            number,
            commit,
            note,
            at,
        }))
    }

    /// Everything this worker was handed, oldest first.
    pub async fn handling(&self, worker: &Worker) -> Result<Vec<Handling>> {
        let rows: Vec<(i64, Option<String>, bool)> = sqlx::query_as(
            "SELECT d.id, iif(e.kind IN (?,?) AND e.connection IS NULL, e.artifact, NULL),
                d.state='done'
            FROM deliveries d JOIN events e USING(space,seq) WHERE d.space=? AND d.phase=?
            AND d.generation=? AND d.state IN ('leased','done') ORDER BY d.id",
        )
        .bind(QUESTION)
        .bind(RESULT)
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_all(&self.0)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(|(delivery, question, done)| Handling {
                delivery,
                question,
                done,
            })
            .collect())
    }

    /// Remember processes of a worker that are still there, each with its start time.
    pub async fn keep_left_running(&self, worker: &Worker, left: &[(i64, String)]) -> Result<()> {
        let mut tx = self.write().await?;
        for (process, started) in left {
            sqlx::query(
                "INSERT INTO left_running(space,phase,generation,process,started)
                VALUES (?,?,?,?,?) ON CONFLICT DO NOTHING",
            )
            .bind(&worker.space)
            .bind(&worker.phase)
            .bind(worker.generation)
            .bind(process)
            .bind(started)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }

    pub async fn left_running(&self, worker: &Worker) -> Result<Vec<(i64, String)>> {
        sqlx::query_as(
            "SELECT process, started FROM left_running WHERE space=? AND phase=? AND generation=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_all(&self.0)
        .await
    }

    /// Whether this worker may still do anything.
    pub async fn is_active(&self, worker: &Worker) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM workers WHERE space=? AND phase=? AND generation=?
                AND state='active')",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&self.0)
        .await
    }

    /// Record a tool call even when Orchard refuses it.
    pub async fn reach(&self, worker: &Worker) -> Result<()> {
        self.change(
            sqlx::query(
                "INSERT INTO reached(space,phase,generation) VALUES (?,?,?) ON CONFLICT DO NOTHING",
            )
            .bind(&worker.space)
            .bind(&worker.phase)
            .bind(worker.generation),
        )
        .await?;
        Ok(())
    }

    pub async fn has_reached(&self, worker: &Worker) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM reached WHERE space=? AND phase=? AND generation=?)",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&self.0)
        .await
    }

    /// Whether the run ended with a result or a question.
    pub async fn ended_well(&self, worker: &Worker) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM runs WHERE space=? AND phase=? AND generation=?
                AND ending IN ('finished','asked'))",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&self.0)
        .await
    }

    /// Keep feedback, as JSON, under the call that was begun for it.
    pub async fn keep_feedback(
        &self,
        worker: &Worker,
        call: &str,
        content: &str,
    ) -> Result<Reported> {
        let mut tx = self.write().await?;
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(Reported::Fenced);
        }
        let facts = PhaseFacts::read(&mut tx, &worker.space, &worker.phase).await?;
        if facts.is_some_and(|facts| {
            matches!(
                facts.is_for,
                RunFor::Thread | RunFor::Logs { .. } | RunFor::ReviewRequest { .. }
            )
        }) {
            return Ok(Reported::WrongRole);
        }
        let earlier: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM feedback WHERE space=? AND phase=? AND generation=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&mut *tx)
        .await?;
        if earlier >= MOST_FEEDBACK {
            return Ok(Reported::TooMany);
        }
        let id = new_id(&mut tx, "f").await?;
        sqlx::query("INSERT INTO feedback(space,id,phase,generation,content) VALUES (?,?,?,?,?)")
            .bind(&worker.space)
            .bind(&id)
            .bind(&worker.phase)
            .bind(worker.generation)
            .bind(content)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE calls SET feedback=? WHERE space=? AND phase=? AND generation=? AND call=?",
        )
        .bind(&id)
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .bind(call)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Reported::Kept(id))
    }

    /// Everything that was reported in a project, newest first.
    pub async fn feedback(&self, space: &str, project: &str) -> Result<Vec<FeedbackView>> {
        let rows = sqlx::query(
            "SELECT f.id, f.content, f.at, w.account, p.id AS phase, p.name AS phase_name, p.task,
                t.title AS task_title
            FROM feedback f JOIN phases p ON p.space=f.space AND p.id=f.phase
            JOIN runs w ON w.space=f.space AND w.phase=f.phase AND w.generation=f.generation
            LEFT JOIN tasks t ON t.space=p.space AND t.id=p.task
            WHERE f.space=? AND p.project=? ORDER BY f.at DESC, f.rowid DESC",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&self.0)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(FeedbackView {
                    id: row.try_get("id")?,
                    content: row.try_get("content")?,
                    at: row.try_get("at")?,
                    account: row.try_get("account")?,
                    phase: row.try_get("phase")?,
                    phase_name: row.try_get("phase_name")?,
                    task: row.try_get("task")?,
                    task_title: row.try_get("task_title")?,
                })
            })
            .collect()
    }

    /// The oldest check of a project that waits, with a phase that it counts for and whose current save it
    /// is on. One of a dropped task or an archived project goes on waiting. One that was running when the Host died waits again.
    /// Checks on older commits, and those that count for no task any more, are cancelled.
    pub async fn next_check(&self, space: &str, project: &str) -> Result<Option<NextCheck>> {
        let mut tx = self.write().await?;
        sqlx::query(
            "UPDATE checks SET state='cancelled', output='' WHERE space=?1 AND project=?2
            AND state IN ('waiting','running') AND (files,name) NOT IN
                (SELECT files,name FROM check_states WHERE space=?1 AND project=?2 AND counts)",
        )
        .bind(space)
        .bind(project)
        .execute(&mut *tx)
        .await?;
        let next: Option<(String, String, String)> = sqlx::query_as(concat!(
            "SELECT s.phase, c.files, c.name FROM checks c
            JOIN check_states s USING(space,project,files,name)
            JOIN phases p ON p.space=s.space AND p.id=s.phase
            WHERE c.space=? AND c.project=? AND c.state IN ('waiting','running') AND ",
            may_start!(),
            " ORDER BY c.rowid, p.position LIMIT 1"
        ))
        .bind(space)
        .bind(project)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(next.map(|(phase, commit, name)| NextCheck {
            phase,
            commit,
            name,
        }))
    }

    /// Whether this attempt still says something: nobody asked for a newer one, and the commit
    /// is still the current save of some phase that needs this check. Also in an archived project,
    /// where it waits.
    pub async fn check_is_wanted(&self, check: crate::CheckOn<'_>, attempt: i64) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM checks c JOIN check_states s USING(space,project,files,name)
            WHERE c.space=? AND c.project=? AND c.files=? AND c.name=? AND c.attempt=?
            AND c.state='running' AND s.counts)",
        )
        .bind(check.space)
        .bind(check.project)
        .bind(check.commit)
        .bind(check.name)
        .bind(attempt)
        .fetch_one(&self.0)
        .await
    }

    /// Accepted commits that still have to go to the owner's repository, oldest first. A
    /// read-only phase has none.
    pub async fn owed(&self, space: &str) -> Result<Vec<Owed>> {
        type Row = (
            String,
            String,
            String,
            i64,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            String,
            bool,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT p.project, p.task, r.phase, r.generation, r.id, r.files, l.files, l.branch,
            g.branch, coalesce(g.problem,''), EXISTS (SELECT 1 FROM drops d
                WHERE d.space=p.space AND d.task=p.task AND d.taken_up IS NULL)
                OR EXISTS (SELECT 1 FROM archived_projects j
                    WHERE j.space=p.space AND j.project=p.project)
                OR EXISTS (SELECT 1 FROM lines o
                    WHERE o.space=p.space AND o.id=p.line AND o.out_by IS NOT NULL)
            FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            LEFT JOIN last_given l ON l.space=r.space AND l.phase=r.phase
            LEFT JOIN given g ON g.space=r.space AND g.result=r.id
            WHERE r.space=? AND r.decision='accepted' AND r.superseded=0 AND p.read_only=0
            AND g.at IS NULL ORDER BY r.decided_at, r.rowid",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(
                |(
                    project,
                    task,
                    phase,
                    generation,
                    result,
                    commit,
                    before,
                    branch,
                    chosen,
                    problem,
                    rests,
                )| {
                    Owed {
                        project,
                        task,
                        phase,
                        generation,
                        result,
                        commit,
                        before,
                        branch,
                        chosen,
                        problem,
                        rests,
                    }
                },
            )
            .collect())
    }

    /// The branch that has the last accepted work of each phase, by phase.
    pub async fn given_branches(&self, space: &str) -> Result<Vec<(String, String)>> {
        sqlx::query_as("SELECT phase, branch FROM last_given WHERE space=?")
            .bind(space)
            .fetch_all(&self.0)
            .await
    }

    /// Whether the owner's repository has an accepted commit now, as this branch. True if that is
    /// news.
    pub async fn record_given(
        &self,
        space: &str,
        result: &str,
        branch: &str,
        given: Given<'_>,
    ) -> Result<bool> {
        let problem = match given {
            Given::Failed(why) => why,
            Given::There => "",
        };
        let recorded = self
            .change(
                sqlx::query(
                    "INSERT INTO given(space,result,at,problem,branch)
            VALUES (?1,?2,iif(?3='',strftime('%Y-%m-%dT%H:%M:%fZ','now'),NULL),?3,?4)
            ON CONFLICT(space,result) DO UPDATE SET at=excluded.at, problem=excluded.problem,
                branch=excluded.branch
            WHERE at IS NULL AND (excluded.at IS NOT NULL OR problem<>excluded.problem)",
                )
                .bind(space)
                .bind(result)
                .bind(problem)
                .bind(branch),
            )
            .await?;
        Ok(recorded.rows_affected() == 1)
    }

    /// A folder of this run was moved aside as it was. True if that is news.
    pub async fn record_kept(&self, worker: &Worker) -> Result<bool> {
        let recorded = self.change(sqlx::query(
            "INSERT INTO kept(space,phase,generation) VALUES (?,?,?) ON CONFLICT DO NOTHING",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation))
.await?;
        Ok(recorded.rows_affected() == 1)
    }

    /// Every run whose folder was moved aside, as its phase and generation.
    pub async fn kept(&self, space: &str) -> Result<Vec<(String, i64)>> {
        sqlx::query_as("SELECT phase, generation FROM kept WHERE space=?")
            .bind(space)
            .fetch_all(&self.0)
            .await
    }

    /// The last `limit` lines of a phase's log before one of them, or of all, oldest first.
    pub async fn log_before(
        &self,
        space: &str,
        phase: &str,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<crate::LogLine>> {
        let last: i64 = sqlx::query_scalar(
            "SELECT coalesce(max(n),0) FROM (SELECT n FROM log_lines
            WHERE space=?1 AND phase=?2 AND n<?3 ORDER BY n DESC LIMIT -1 OFFSET ?4)",
        )
        .bind(space)
        .bind(phase)
        .bind(before.unwrap_or(i64::MAX))
        .bind(limit.max(0))
        .fetch_one(&self.0)
        .await?;
        let mut lines = self.log_after(space, phase, last, limit).await?;
        lines.retain(|line| before.is_none_or(|before| line.n < before));
        Ok(lines)
    }

    /// Whether a review of what this task made looked at this commit, also one that counts no more.
    pub async fn was_reviewed(&self, space: &str, task: &str, commit: &str) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE r.space=? AND p.task=? AND p.review=1 AND p.designs=0 AND r.files=?)",
        )
        .bind(space)
        .bind(task)
        .bind(commit)
        .fetch_one(&self.0)
        .await
    }

    /// What a commit or a set of unfinished edits of a phase should be compared with: where the
    /// work on it began. `None` if the phase has no such commit or reference.
    pub async fn compared_with(
        &self,
        space: &str,
        phase: &str,
        of: &str,
    ) -> Result<Option<String>> {
        let mut tx = self.0.begin().await?;
        let aside: Option<String> = sqlx::query_scalar(
            "SELECT coalesce((SELECT s.files FROM saves s WHERE s.space=r.space AND s.phase=r.phase
                AND s.generation=r.generation ORDER BY s.number DESC LIMIT 1), r.base)
            FROM runs r WHERE r.space=? AND r.phase=? AND r.aside_ref=?",
        )
        .bind(space)
        .bind(phase)
        .bind(of)
        .fetch_optional(&mut *tx)
        .await?;
        if aside.is_some() {
            return Ok(aside);
        }
        let way = way_to(&mut tx, space, phase, of).await?;
        // Each worker starts from the last save before it. The first one of them started the work.
        let Some((_, first, _)) = way.into_iter().next() else {
            return Ok(None);
        };
        // An earlier save keeps the start that it had. This has to agree with `phase_facts`.
        let moved: Option<String> = sqlx::query_scalar(
            "SELECT j.start FROM joined j JOIN saves s USING(space,phase)
            WHERE s.space=? AND s.phase=? AND s.files=? AND j.save<=s.number
            ORDER BY s.number, j.save DESC LIMIT 1",
        )
        .bind(space)
        .bind(phase)
        .bind(of)
        .fetch_optional(&mut *tx)
        .await?;
        Ok(Some(moved.unwrap_or(first)))
    }

    /// What did not fit when the base branch came into the work on a phase.
    pub async fn joined_apart(&self, space: &str, phase: &str) -> Result<Vec<JoinedView>> {
        let all = sqlx::query(
            "SELECT j.*, EXISTS (SELECT 1 FROM results r WHERE r.space=j.space AND r.phase=j.phase
                AND r.save>=j.save) AS settled
            FROM joined j WHERE j.space=? AND j.phase=? AND j.conflicts<>'[]' ORDER BY j.save",
        )
        .bind(space)
        .bind(phase)
        .fetch_all(&self.0)
        .await?;
        all.iter().map(JoinedView::from).collect()
    }

    /// Everybody whose work is in a commit of a phase, oldest first. `since` is an earlier commit of
    /// the phase whose own work does not count. If the way does not lead over it, all of it counts.
    pub async fn made_by(
        &self,
        space: &str,
        phase: &str,
        commit: &str,
        since: Option<&str>,
    ) -> Result<Vec<Worked>> {
        let mut tx = self.0.begin().await?;
        let mut way = way_to(&mut tx, space, phase, commit).await?;
        if let Some(there) = way.iter().rposition(|(_, _, to)| Some(&**to) == since) {
            way.drain(..=there);
        }
        let mut all = Vec::new();
        for (generation, _, to) in way.iter().filter(|(_, base, to)| base != to) {
            // Orchard made the first save of a run that brought the base branch in.
            let by_orchard = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM joined j JOIN saves s
                    ON s.space=j.space AND s.phase=j.phase AND s.number=j.save
                    WHERE j.space=? AND j.phase=? AND s.generation=? AND s.files=?)",
            )
            .bind(space)
            .bind(phase)
            .bind(generation)
            .bind(to);
            if by_orchard.fetch_one(&mut *tx).await? {
                continue;
            }
            let (account, summary) = sqlx::query_as(
                "SELECT r.account, (SELECT o.summary FROM results o WHERE o.space=r.space
                    AND o.phase=r.phase AND o.generation=r.generation)
                FROM runs r WHERE r.space=? AND r.phase=? AND r.generation=?",
            )
            .bind(space)
            .bind(phase)
            .bind(generation)
            .fetch_one(&mut *tx)
            .await?;
            all.push(Worked {
                generation: *generation,
                account,
                summary,
            });
        }
        Ok(all)
    }
}

/// Every worker on the way to a commit of a phase, oldest first: its generation, what it started
/// from, and its save that the way leads over.
async fn way_to(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    commit: &str,
) -> Result<Vec<(i64, String, String)>> {
    let mut way = Vec::new();
    let (mut to, mut before) = (commit.to_owned(), None);
    while let Some((generation, base)) = started_from(tx, space, phase, &to, before).await? {
        way.push((generation, base.clone(), to));
        (to, before) = (base, Some(generation));
    }
    way.reverse();
    Ok(way)
}

/// The first worker, before generation `before`, that saved exactly this commit, and what it
/// started from.
async fn started_from(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    commit: &str,
    before: Option<i64>,
) -> Result<Option<(i64, String)>> {
    sqlx::query_as(
        "SELECT s.generation, r.base FROM saves s JOIN runs r USING(space,phase,generation)
        WHERE s.space=? AND s.phase=? AND s.files=? AND s.generation<?
        ORDER BY s.number LIMIT 1",
    )
    .bind(space)
    .bind(phase)
    .bind(commit)
    .bind(before.unwrap_or(i64::MAX))
    .fetch_optional(tx)
    .await
}
