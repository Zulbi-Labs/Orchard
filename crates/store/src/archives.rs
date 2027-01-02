//! The owner archives a project and brings it back. Nothing of it is deleted by that. Only an archived
//! one can be deleted, in a second step.
//!
//! An archived project belongs to the pause that the same tap begins, so what may start is asked in one place,
//! see [`crate::pauses`]. Every tap in the project is refused by [`Touches`].

use std::collections::BTreeSet;

use orchard_core::lead::Skip;
use sqlx::{Executor, Result, Row, Sqlite, SqliteConnection};

use crate::{
    Store, Worker,
    board::{Board, tick},
    commands::{Refusal, Tap, Tapped, Touches},
    conversations::{Conversation, left_of},
    drafted::forget_drafts,
    holds,
    identities::{self, Identity},
    leads::{Which, hand_up, hand_up_held},
    needs_person::{keep_resting, resting_outside},
    pauses,
    read::{open_tasks, settled},
    rollouts::{RolloutsOf, WatchedFlag, blocking_flags, watched},
    runs::{AtWork, Of, at_work, cut_off, workers},
    values::{from_json, json},
};

/// What archiving the project would be about now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archiving {
    /// [`crate::PauseView::number`].
    pub newest: i64,
    /// Every worker that runs in it, its Lead last. The tap stops them.
    pub running: Vec<AtWork>,
    pub open_tasks: i64,
    /// Those that are open outside of this computer, and stay so.
    pub pull_requests: Vec<OpenPullRequest>,
    /// The tasks of other projects that something in this one holds back, each with its title.
    pub waited_for_by: Vec<(String, String)>,
    /// The tasks with a pull request of which only a part is outside. As long as there is one, the
    /// project cannot be archived.
    pub half_sent: Vec<UnfinishedRequest>,
    pub flags: Vec<WatchedFlag>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnfinishedRequest {
    pub task: String,
    pub title: String,
    pub id: String,
    pub tries: i64,
    pub sending: bool,
}

/// A project that is gone, and what of it can still be there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deleted {
    pub project: String,
    pub runs: Vec<Worker>,
    pub conversations: Vec<Conversation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenPullRequest {
    pub task: String,
    pub title: String,
    pub host: String,
    pub repository: String,
    pub number: i64,
}

/// [`Archiving`] as it was on screen, in any order.
#[derive(Clone, Copy, Debug, Default)]
pub struct SeenArchiving<'a> {
    pub newest: i64,
    /// Each phase with its generation.
    pub stops: &'a [(String, i64)],
    pub open_tasks: i64,
    /// Each task with the number of its pull request.
    pub pull_requests: &'a [(String, i64)],
    pub waited_for_by: &'a [String],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchivedProject {
    pub id: String,
    pub name: String,
    pub identity: Identity,
    /// The keys that it had before, oldest first.
    pub earlier_keys: Vec<String>,
    pub repo: String,
    pub git: String,
    pub base: String,
    pub open_tasks: i64,
    /// All of them, which is what a deletion takes.
    pub tasks: i64,
    work: Work,
    /// The pause that began with that tap. It goes on when the project is back.
    pub pause: i64,
    /// In Unix milliseconds.
    pub at: i64,
    pub by: String,
}

/// What the Host has just checked while it holds the project's folders for deletion.
#[derive(Default)]
pub struct Deleting<'a> {
    pub on_branches: BTreeSet<String>,
    pub ending: &'a [String],
}

impl ArchivedProject {
    /// The commits whose delivery could cover a phase's last changed save.
    pub fn delivered(&self) -> BTreeSet<&str> {
        self.work
            .0
            .iter()
            .filter_map(|(_, commit)| commit.as_deref())
            .collect()
    }

    /// How many tasks would lose work without another copy on a confirmed local branch.
    pub fn only_here(&self, on_branches: &BTreeSet<String>) -> i64 {
        self.work.only_here(on_branches)
    }
}

/// Each phase with changed saves and the delivery that could cover them. Nothing delivered
/// covers edits set aside or moved away, even by a worker from before that delivery.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Work(Vec<(String, Option<String>)>);

impl Work {
    async fn read(tx: &mut SqliteConnection, space: &str, project: &str) -> Result<Self> {
        let rows = sqlx::query_as(
            "WITH own AS (
                SELECT p.task, p.id, p.read_only FROM phases p JOIN tasks t
                    ON t.space=p.space AND t.id=p.task WHERE p.space=?1 AND t.project=?2
            ), changed AS (
                SELECT p.task, p.id, max(s.number) AS last FROM own p
                JOIN saves s ON s.space=?1 AND s.phase=p.id
                LEFT JOIN runs n ON n.space=s.space AND n.phase=s.phase AND n.generation=s.generation
                WHERE p.read_only=0 AND s.files IS NOT n.base GROUP BY p.task, p.id
            )
            SELECT c.task, (SELECT r.files FROM results r JOIN given g
                ON g.space=r.space AND g.result=r.id AND g.at IS NOT NULL
                WHERE r.space=?1 AND r.phase=c.id AND r.save>=c.last
                ORDER BY r.save DESC LIMIT 1)
            FROM changed c
            UNION ALL
            SELECT p.task, NULL FROM own p
            WHERE EXISTS (SELECT 1 FROM runs n WHERE n.space=?1 AND n.phase=p.id AND n.aside_ref IS NOT NULL)
               OR EXISTS (SELECT 1 FROM kept k WHERE k.space=?1 AND k.phase=p.id)"
        )
        .bind(space)
        .bind(project)
        .fetch_all(tx)
        .await?;
        Ok(Self(rows))
    }

    fn only_here(&self, on_branches: &BTreeSet<String>) -> i64 {
        let lost = self
            .0
            .iter()
            .filter(|(_, commit)| commit.as_ref().is_none_or(|id| !on_branches.contains(id)));
        lost.map(|(task, _)| task).collect::<BTreeSet<_>>().len() as i64
    }
}

impl Store {
    /// The page shows this before the tap.
    pub async fn archiving(&self, space: &str, project: &str) -> Result<Archiving> {
        let running = at_work(&self.0, space, Of::Project(project)).await?;
        read(&mut *self.0.begin().await?, space, project, running).await
    }

    /// Archive a project. Its workers are cut off, nothing in it starts or can be
    /// changed until it is back, and nothing is deleted. The Host must stop the workers this gives.
    pub async fn archive_project(
        &self,
        tap: Tap<'_>,
        project: &str,
        seen: SeenArchiving<'_>,
    ) -> Result<Tapped<Vec<Worker>>> {
        let space = tap.space;
        let stops: BTreeSet<_> = seen.stops.iter().map(|(id, g)| (&**id, *g)).collect();
        let requests = seen.pull_requests.iter();
        let requests: BTreeSet<_> = requests.map(|(id, n)| (&**id, *n)).collect();
        let waited: BTreeSet<_> = seen.waited_for_by.iter().map(String::as_str).collect();
        let what = json(&(
            ("archive", project, seen.newest, seen.open_tasks),
            (&stops, &requests, &waited),
        ));
        let mut tx = self.write().await?;
        let touches = Touches::Project(project);
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches).await? {
            return Ok(earlier.into());
        }
        if !exists(&mut *tx, space, project).await? {
            return Ok(Refusal::Missing.into());
        }
        let now = read(&mut tx, space, project, Vec::new()).await?;
        if !now.half_sent.is_empty() || !now.flags.is_empty() {
            return Ok(Refusal::ArchiveBlocked {
                half_sent: now.half_sent,
                flags: now.flags,
            }
            .into());
        }
        let open = now.pull_requests.iter();
        let open: BTreeSet<_> = open.map(|one| (&*one.task, one.number)).collect();
        let waiters: BTreeSet<_> = now.waited_for_by.iter().map(|(id, _)| &**id).collect();
        if (now.newest, now.open_tasks) != (seen.newest, seen.open_tasks)
            || (open, waiters) != (requests, waited)
        {
            return Ok(Refusal::Outdated.into());
        }

        // A pause of its own, because in the one before the owner may have let tasks go on.
        let at = tick(&mut tx).await?;
        sqlx::query(
            "UPDATE pauses SET ended_at=?, ended_by=?
            WHERE space=? AND project=? AND ended_at IS NULL",
        )
        .bind(at)
        .bind(tap.owner)
        .bind(space)
        .bind(project)
        .execute(&mut *tx)
        .await?;
        let pause: i64 = sqlx::query_scalar(
            "INSERT INTO pauses(space,project,at,by) VALUES (?,?,?,?) RETURNING number",
        )
        .bind(space)
        .bind(project)
        .bind(at)
        .bind(tap.owner)
        .fetch_one(&mut *tx)
        .await?;
        let stopped = cut_off(&mut tx, space, Of::Project(project)).await?;
        let mut all = stopped.iter().map(|one| (&*one.phase, one.generation));
        if !all.all(|one| stops.contains(&one)) {
            return Ok(Refusal::Outdated.into());
        }
        hand_up(&mut tx, space, project, Which::All, Skip::Paused).await?;
        hand_up_held(&mut tx, space, project).await?;
        holds::mark_work(&mut tx, space, ("t.project", project)).await?;
        sqlx::query("INSERT INTO archives(pause) VALUES (?)")
            .bind(pause)
            .execute(&mut *tx)
            .await?;
        crate::requests_outside::reconsider(&mut tx, space, project, at).await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(stopped))
    }

    /// Bring it back as it was. It is paused, so this starts nothing. `pause` is
    /// [`ArchivedProject::pause`] as it was on screen.
    pub async fn bring_project_back(
        &self,
        tap: Tap<'_>,
        project: &str,
        pause: i64,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let what = json(&("bring back", project, pause));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        if !exists(&mut *tx, space, project).await? {
            return Ok(Refusal::Missing.into());
        }
        let at = tick(&mut tx).await?;
        let back = sqlx::query(
            "UPDATE archives SET back_at=?1, back_by=?2 WHERE pause=?3 AND pause IN
                (SELECT pause FROM archived_projects WHERE space=?4 AND project=?5)",
        )
        .bind(at)
        .bind(tap.owner)
        .bind(pause)
        .bind(space)
        .bind(project)
        .execute(&mut *tx)
        .await?;
        if back.rows_affected() == 0 {
            return Ok(Refusal::Outdated.into());
        }
        crate::flag_ends::changed(&mut tx, space, None, Some(project)).await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The ones that the owner can bring back, the newest first.
    pub async fn archived_projects(&self, space: &str) -> Result<Vec<ArchivedProject>> {
        let mut tx = self.0.begin().await?;
        let identities = identities::all(&mut tx, space).await?;
        let rows = sqlx::query(concat!(
            "SELECT j.id, j.name, j.repo, j.git, j.base, r.pause, r.at, r.by, ",
            open_tasks!(),
            " AS open_tasks, (SELECT count(*) FROM tasks t WHERE t.space=j.space
                AND t.project=j.id) AS tasks FROM archived_projects r
            JOIN projects j ON j.space=r.space AND j.id=r.project
            WHERE r.space=? ORDER BY r.pause DESC"
        ))
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let mut archived = Vec::with_capacity(rows.len());
        for row in rows {
            let id: String = row.try_get("id")?;
            let (identity, earlier_keys) = identities::of(&identities, &id)?;
            archived.push(ArchivedProject {
                work: Work::read(&mut tx, space, &id).await?,
                id,
                identity,
                earlier_keys,
                name: row.try_get("name")?,
                repo: row.try_get("repo")?,
                git: row.try_get("git")?,
                base: row.try_get("base")?,
                open_tasks: row.try_get("open_tasks")?,
                tasks: row.try_get("tasks")?,
                pause: row.try_get("pause")?,
                at: row.try_get("at")?,
                by: row.try_get("by")?,
            });
        }
        Ok(archived)
    }

    /// Delete everything that Orchard knows of an archived project. `name` is what the owner typed,
    /// `only_here` is [`ArchivedProject::only_here`] as it was on screen. The Host checks the
    /// branches again before this tap, and the transaction counts the work again here.
    /// Afterwards the Host removes the folders in [`Store::deletions`], also after a crash.
    pub async fn delete_project(
        &self,
        tap: Tap<'_>,
        project: &str,
        pause: i64,
        name: &str,
        only_here: i64,
        deleting: Deleting<'_>,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let what = json(&("delete", project, pause, only_here));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let archived: Option<(i64, String)> = sqlx::query_as(
            "SELECT r.pause, j.name FROM archived_projects r
            JOIN projects j ON j.space=r.space AND j.id=r.project WHERE r.space=? AND r.project=?",
        )
        .bind(space)
        .bind(project)
        .fetch_optional(&mut *tx)
        .await?;
        match archived {
            None if !exists(&mut *tx, space, project).await? => return Ok(Refusal::Missing.into()),
            Some((now, own)) if now == pause && own == name => {}
            _ => return Ok(Refusal::Outdated.into()),
        }
        let work = Work::read(&mut tx, space, project).await?;
        if work.only_here(&deleting.on_branches) != only_here {
            return Ok(Refusal::Outdated.into());
        }
        let ending = deleting.ending;
        // Until a worker is proven to have stopped, its agent can still write. And until its edits are
        // kept, nobody knows whether there are any.
        let runs: Vec<(String, i64, bool, bool)> = sqlx::query_as(concat!(
            "SELECT w.phase, w.generation, w.stopped=0 OR EXISTS (SELECT 1 FROM left_running l
                WHERE l.space=w.space AND l.phase=w.phase AND l.generation=w.generation),
            coalesce(",
            settled!(),
            ",r.phase IS NULL) FROM ",
            workers!(),
            " LEFT JOIN runs r USING (space,phase,generation)
            WHERE w.space=? AND coalesce(p.project,t.project)=?"
        ))
        .bind(space)
        .bind(project)
        .fetch_all(&mut *tx)
        .await?;
        let acts: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM artifact_actions a
                JOIN artifact_links l ON l.space=a.space AND l.artifact=a.artifact
                JOIN tasks t ON t.space=l.space AND t.id=l.task
                WHERE a.space=? AND t.project=? AND a.state='running'
                AND (a.task IS NULL OR a.task=t.id))",
        )
        .bind(space)
        .bind(project)
        .fetch_one(&mut *tx)
        .await?;
        if acts || (runs.iter()).any(|(phase, _, still, _)| *still || ending.contains(phase)) {
            return Ok(Refusal::StillRuns.into());
        }
        if runs.iter().any(|(.., settled)| !settled) {
            return Ok(Refusal::EditsNotKept.into());
        }
        let board = Board::read(&mut tx, space).await?;
        let words = board.words();
        // Without what it waits for, such a task could start.
        if let Some(one) = board.look(&words).waiters_elsewhere(project).next() {
            return Ok(Refusal::WaitedFor(one.title.clone()).into());
        }
        if let Some(title) = watched(&mut tx, space, RolloutsOf::Deleted(project)).await? {
            return Ok(Refusal::FlagIsOpen(title).into());
        }
        let runs: Vec<_> = runs.iter().map(|(id, n, ..)| (id, n)).collect();
        let conversations = left_of(&mut tx, space, project).await?;
        forget(&mut tx, space, project).await?;
        sqlx::query("INSERT INTO deletions(space,project,runs,conversations) VALUES (?,?,?,?)")
            .bind(space)
            .bind(project)
            .bind(json(&runs))
            .bind(json(&conversations))
            .execute(&mut *tx)
            .await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The runs of a project that ended, each with whether it is known what they left unsaved.
    pub async fn ended_runs(&self, space: &str, project: &str) -> Result<Vec<(Worker, bool)>> {
        let runs: Vec<(String, i64, bool)> = sqlx::query_as(concat!(
            "SELECT w.phase, w.generation, coalesce(",
            settled!(),
            ",0) FROM ",
            workers!(),
            " JOIN runs r USING (space,phase,generation)
            WHERE w.space=? AND coalesce(p.project,t.project)=? AND w.stopped=1
            ORDER BY w.phase, w.generation"
        ))
        .bind(space)
        .bind(project)
        .fetch_all(&self.0)
        .await?;
        let run = |(phase, generation, known)| {
            let space = space.into();
            let worker = Worker {
                space,
                phase,
                generation,
            };
            (worker, known)
        };
        Ok(runs.into_iter().map(run).collect())
    }

    /// The deleted projects of which something can still be there.
    pub async fn deletions(&self, space: &str) -> Result<Vec<Deleted>> {
        let all: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT project, runs, conversations FROM deletions WHERE space=? ORDER BY rowid",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let worker = |(phase, generation)| Worker {
            space: space.into(),
            phase,
            generation,
        };
        let conversation = |(phase, began, account, session)| Conversation {
            space: space.into(),
            phase,
            began,
            account,
            session,
            has_brief: false,
            model: None,
        };
        let read = |(project, runs, conversations): (String, String, String)| {
            let runs: Vec<(String, i64)> = from_json(&runs)?;
            let kept: Vec<(String, i64, String, Option<String>)> = from_json(&conversations)?;
            Ok(Deleted {
                project,
                runs: runs.into_iter().map(worker).collect(),
                conversations: kept.into_iter().map(conversation).collect(),
            })
        };
        all.into_iter().map(read).collect()
    }

    /// Its folders are gone.
    pub async fn deleted(&self, space: &str, project: &str) -> Result<()> {
        let done = sqlx::query("DELETE FROM deletions WHERE space=? AND project=?");
        self.change(done.bind(space).bind(project)).await?;
        Ok(())
    }

    /// Whether it is there, archived or not.
    pub async fn has_project(&self, space: &str, project: &str) -> Result<bool> {
        exists(&self.0, space, project).await
    }

    pub async fn is_archived(&self, space: &str, project: &str) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM archived_projects WHERE space=? AND project=?)",
        )
        .bind(space)
        .bind(project)
        .fetch_one(&self.0)
        .await
    }
}

pub(crate) async fn ids(tx: &mut SqliteConnection, space: &str) -> Result<BTreeSet<String>> {
    let all: Vec<String> =
        sqlx::query_scalar("SELECT project FROM archived_projects WHERE space=?")
            .bind(space)
            .fetch_all(tx)
            .await?;
    Ok(all.into_iter().collect())
}

/// Deletes the project and all that belongs to it. The foreign keys say what that is, so a table that
/// comes later is part of it too. What has no such key follows by hand.
async fn forget(tx: &mut SqliteConnection, space: &str, project: &str) -> Result<()> {
    sqlx::query("PRAGMA defer_foreign_keys=ON")
        .execute(&mut *tx)
        .await?;
    let rests = resting_outside(tx, space).await?;
    let ids: String = sqlx::query_scalar(
        "WITH own(id) AS (SELECT id FROM tasks WHERE space=?1 AND project=?2),
        steps(id) AS (SELECT id FROM phases WHERE space=?1 AND (project=?2 OR task IN own OR review_task IN own
            OR rollout IN (SELECT id FROM rollouts WHERE space=?1 AND task IN own)))
        SELECT json_group_array(id) FROM (SELECT ?2 AS id UNION SELECT id FROM own
            UNION SELECT id FROM steps
            UNION SELECT id FROM results WHERE space=?1 AND phase IN steps
            UNION SELECT id FROM requests WHERE space=?1 AND phase IN steps
            UNION SELECT id FROM initiatives WHERE space=?1 AND project=?2
            UNION SELECT id FROM artifact_links WHERE space=?1 AND task IN own)",
    )
    .bind(space)
    .bind(project)
    .fetch_one(&mut *tx)
    .await?;
    crate::limits::keep(tx, space, &ids).await?;
    sqlx::query("DELETE FROM workflow_versions WHERE space=? AND scope=?")
        .bind(space)
        .bind(project)
        .execute(&mut *tx)
        .await?;
    let lists: String = sqlx::query_scalar(
        "SELECT json_group_array(CAST(number AS TEXT)) FROM proposals WHERE space=? AND project=?",
    )
    .bind(space)
    .bind(project)
    .fetch_one(&mut *tx)
    .await?;
    // Other projects keep what they share with this one: an artifact that a task of theirs has too,
    // and a line of the news that says something about both.
    let artifacts: String = sqlx::query_scalar(
        "SELECT json_group_array(DISTINCT artifact) FROM artifact_links
        WHERE space=?1 AND task IN (SELECT value FROM json_each(?2)) AND artifact NOT IN
            (SELECT artifact FROM artifact_links
            WHERE space=?1 AND task NOT IN (SELECT value FROM json_each(?2)))",
    )
    .bind(space)
    .bind(&ids)
    .fetch_one(&mut *tx)
    .await?;
    let events: String = sqlx::query_scalar(
        "SELECT json_group_array(event) FROM artifact_news
        WHERE space=? AND artifact IN (SELECT value FROM json_each(?))",
    )
    .bind(space)
    .bind(&artifacts)
    .fetch_one(&mut *tx)
    .await?;
    let news: String = sqlx::query_scalar(
        "SELECT json_group_array(DISTINCT seq) FROM news_tasks
        WHERE space=?1 AND task IN (SELECT value FROM json_each(?2)) AND seq NOT IN
            (SELECT seq FROM news_tasks
            WHERE space=?1 AND task NOT IN (SELECT value FROM json_each(?2)))",
    )
    .bind(space)
    .bind(&ids)
    .fetch_one(&mut *tx)
    .await?;

    // What the owner's taps were about, besides `ids`. What was done to a shared artifact stays with it.
    let taps: String = sqlx::query_scalar(
        "SELECT json_group_array(id) FROM (
            SELECT id FROM sendings WHERE space=?1 AND task IN (SELECT value FROM json_each(?2))
            UNION SELECT id FROM create_wishes
                WHERE space=?1 AND task IN (SELECT value FROM json_each(?2))
            UNION SELECT id FROM rollouts WHERE space=?1 AND task IN (SELECT value FROM json_each(?2))
            UNION SELECT id FROM artifact_actions WHERE space=?1
                AND (task IN (SELECT value FROM json_each(?2))
                    OR artifact IN (SELECT value FROM json_each(?3)))
            UNION SELECT value FROM json_each(?2) UNION SELECT value FROM json_each(?3))",
    )
    .bind(space)
    .bind(&ids)
    .bind(&artifacts)
    .fetch_one(&mut *tx)
    .await?;

    forget_drafts(tx, space, &ids, &artifacts).await?;

    // What another project has stays there without what it says of this one. A rule would do once more
    // whatever nobody remembers.
    for statement in [
        "UPDATE reviews SET follows=NULL WHERE space=?1 AND follows IN (SELECT value FROM json_each(?2))
            AND task NOT IN (SELECT value FROM json_each(?2))",
        "UPDATE artifact_actions SET task=NULL, task_gone=1, why=NULL,
            state=iif(state='asks','outdated',state) WHERE space=?1
            AND task IN (SELECT value FROM json_each(?2))
            AND artifact NOT IN (SELECT value FROM json_each(?3))",
        "UPDATE artifact_actions SET made=NULL WHERE space=?1
            AND made IN (SELECT value FROM json_each(?3))
            AND artifact NOT IN (SELECT value FROM json_each(?3))",
    ] {
        sqlx::query(statement)
            .bind(space)
            .bind(&ids)
            .bind(&artifacts)
            .execute(&mut *tx)
            .await?;
    }
    holds::forget(tx, space, &artifacts).await?;
    for (statement, which) in [
        ("DELETE FROM drafts WHERE space=? AND project IN ", &ids),
        // Its keys stay taken, or an old name could lead to a task of another project.
        (
            "UPDATE project_keys SET project=NULL WHERE space=? AND project IN ",
            &ids,
        ),
        ("DELETE FROM projects WHERE space=? AND id IN ", &ids),
        ("DELETE FROM phases WHERE space=? AND id IN ", &ids),
        // One that no worker took names none.
        ("DELETE FROM deliveries WHERE space=? AND phase IN ", &ids),
        (
            "DELETE FROM request_checks WHERE space=? AND artifact IN ",
            &artifacts,
        ),
        ("DELETE FROM artifacts WHERE space=? AND id IN ", &artifacts),
    ] {
        sqlx::query(&format!("{statement}(SELECT value FROM json_each(?))"))
            .bind(space)
            .bind(which)
            .execute(&mut *tx)
            .await?;
    }
    let keys: Vec<(String, i64, String, String, String)> = sqlx::query_as(
        "SELECT m.name, f.id, f.\"table\", f.\"from\", f.\"to\"
        FROM sqlite_master m, pragma_foreign_key_list(m.name) f
        WHERE m.type='table' ORDER BY m.name, f.id, f.seq",
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut shrunk = ["projects", "phases", "artifacts", "drafts"]
        .map(str::to_owned)
        .to_vec();
    while let Some(parent) = shrunk.pop() {
        for key in keys.chunk_by(|a, b| (&a.0, a.1) == (&b.0, b.1)) {
            let child = &key[0].0;
            if key[0].2 != parent {
                continue;
            }
            let columns = key.iter();
            let (given, same): (Vec<_>, Vec<_>) = columns
                .map(|(.., from, to)| (format!("c.{from} IS NOT NULL"), format!("p.{to}=c.{from}")))
                .unzip();
            let (given, same) = (given.join(" AND "), same.join(" AND "));
            let gone = format!(
                "DELETE FROM {child} AS c WHERE {given}
                AND NOT EXISTS (SELECT 1 FROM {parent} p WHERE {same})"
            );
            if sqlx::query(&gone).execute(&mut *tx).await?.rows_affected() > 0
                && !shrunk.contains(child)
            {
                shrunk.push(child.clone());
            }
        }
    }

    for (statement, which) in [
        (
            "DELETE FROM events WHERE space=?1 AND seq NOT IN
                (SELECT seq FROM deliveries WHERE space=?1) AND seq IN ",
            &events,
        ),
        // What Orchard itself told a worker or a Lead names its task, phase, question or result here.
        (
            "DELETE FROM events WHERE space=? AND connection IS NULL AND artifact IN ",
            &ids,
        ),
        (
            "DELETE FROM news WHERE space=? AND seq NOT IN (SELECT seq FROM lead_news) AND seq IN ",
            &news,
        ),
        // The Lead of another project was told until here.
        (
            "UPDATE news SET says='This was about a project that you deleted.'
            WHERE space=? AND seq IN ",
            &news,
        ),
        // The ID stays, so that a late tap is no new one.
        (
            "UPDATE commands SET what='' WHERE space=? AND about IN ",
            &taps,
        ),
        // A list has only a number, which can be the ID of something else too.
        (
            r#"UPDATE commands SET what='' WHERE space=? AND (what LIKE '["accept list",%'
                OR what LIKE '["[\"accept list\",%' OR what LIKE '["decline list",%') AND about IN "#,
            &lists,
        ),
    ] {
        sqlx::query(&format!("{statement}(SELECT value FROM json_each(?2))"))
            .bind(space)
            .bind(which)
            .execute(&mut *tx)
            .await?;
    }
    keep_resting(tx, space, "", rests).await
}

async fn exists(
    db: impl Executor<'_, Database = Sqlite>,
    space: &str,
    project: &str,
) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM projects WHERE space=? AND id=?)")
        .bind(space)
        .bind(project)
        .fetch_one(db)
        .await
}

async fn read(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    running: Vec<AtWork>,
) -> Result<Archiving> {
    let open_tasks = sqlx::query_scalar(concat!(
        "SELECT ",
        open_tasks!(),
        " FROM projects j WHERE j.space=? AND j.id=?"
    ))
    .bind(space)
    .bind(project)
    .fetch_optional(&mut *tx)
    .await?;
    let pull_requests: Vec<(String, String, String, String, i64)> = sqlx::query_as(
        "SELECT s.task, t.title, s.host, s.repository, s.number FROM sendings s
        JOIN tasks t ON t.space=s.space AND t.id=s.task
        WHERE s.space=? AND t.project=? AND s.state='opened' AND s.stood='open' AND s.later IS NULL
        ORDER BY s.number, s.rowid",
    )
    .bind(space)
    .bind(project)
    .fetch_all(&mut *tx)
    .await?;
    // One that the owner left as it is asks for nothing any more.
    let half_sent: Vec<(String, String, String, i64, bool)> = sqlx::query_as(
        "SELECT t.id, t.title, s.id, s.tries, s.state='sending' FROM sendings s
        JOIN tasks t ON t.space=s.space AND t.id=s.task
        WHERE s.space=? AND t.project=? AND (s.state='sending' OR s.state='half' AND s.let_be=0)
        ORDER BY s.rowid",
    )
    .bind(space)
    .bind(project)
    .fetch_all(&mut *tx)
    .await?;
    let newest = pauses::read(tx, space, project).await?.number;
    let board = Board::read(tx, space).await?;
    let words = board.words();
    let look = board.look(&words);
    let waiters = look.waiters_elsewhere(project);
    let waiters = waiters.filter(|known| !known.archived);
    Ok(Archiving {
        newest,
        running,
        open_tasks: open_tasks.unwrap_or_default(),
        pull_requests: (pull_requests.into_iter())
            .map(|(task, title, host, repository, number)| OpenPullRequest {
                task,
                title,
                host,
                repository,
                number,
            })
            .collect(),
        waited_for_by: waiters
            .map(|known| (known.id.clone(), known.title.clone()))
            .collect(),
        half_sent: half_sent
            .into_iter()
            .map(|(task, title, id, tries, sending)| UnfinishedRequest {
                task,
                title,
                id,
                tries,
                sending,
            })
            .collect(),
        flags: blocking_flags(tx, space, project).await?,
    })
}
