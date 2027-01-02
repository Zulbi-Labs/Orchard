//! What an initiative is and how it ends. The rules are in [`orchard_core::initiative`] and the
//! contract in `contracts/initiative`.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    initiative::{Facts, Standing, Task, Warning, complete, could_not_check, standing, what_stays},
    point::{self, Point, Reading, Stage},
    priority::Ranked,
};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    AskingInitiative, Store, TaskSummary, Worker,
    board::{Board, Dropped, Known, New, settle, tick},
    came_back::{ask_no_more, rest_all},
    commands::{Refusal, Tap, Tapped, Touches},
    drops::cancel,
    home::Priorities,
    interrupts,
    needs_person::{keep_resting, resting},
    rollouts::{RolloutsOf, watched},
    tasks::project_of,
    values::{PhaseFacts, json, new_id},
};

/// What the owner decides about an initiative.
#[derive(Clone, Copy, Debug)]
pub struct Aim<'a> {
    pub name: &'a str,
    pub goal: &'a str,
    /// How anybody can see that the goal is reached.
    pub reached_when: &'a str,
    /// A day such as 2027-01-30. The caller makes sure that it exists.
    pub wanted_by: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitiativeView {
    pub id: String,
    pub project: String,
    pub name: String,
    pub goal: String,
    pub reached_when: String,
    pub wanted_by: Option<String>,
    /// Goes up with every change of the lines above and when it is completed or opened again.
    pub version: i64,
    pub standing: Standing,
    /// When the owner confirmed that it is complete, in Unix milliseconds, and who that was.
    pub confirmed: Option<(i64, String)>,
    /// Its tasks, oldest first.
    pub tasks: Vec<String>,
    /// Those that are not confirmed stopped.
    pub running: Vec<Worker>,
    /// What completing it now would mean. Only [`Store::initiative`] works it out.
    pub warning: Option<WarningView>,
    pub ranked: Ranked,
}

/// What the owner sees before completing. [`Completing`] sends all of it back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WarningView {
    /// The accepted result of each task that has one and is not dropped.
    pub results: Vec<String>,
    /// Each open task. It would be dropped.
    pub open: BTreeMap<String, Told>,
    /// Each task that is done and cannot be read now. It would stay as it is.
    pub unchecked: BTreeMap<String, Told>,
    /// The tasks elsewhere that wait for one of the open ones.
    pub waited_for_by: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// Everything that the task's state consists of, as text that is only compared.
    pub state: String,
    /// What cancelling keeps, or when it was last read.
    pub says: String,
}

/// The owner says that an initiative is complete, with what was on screen.
#[derive(Clone, Copy, Debug)]
pub struct Completing<'a> {
    pub version: i64,
    /// In any order, and so is the last one.
    pub results: &'a [String],
    /// Each task with its [`Told::state`].
    pub open: &'a BTreeMap<String, String>,
    pub unchecked: &'a BTreeMap<String, String>,
    pub waited_for_by: &'a [String],
}

impl Store {
    pub async fn create_initiative(
        &self,
        tap: Tap<'_>,
        project: &str,
        aim: Aim<'_>,
    ) -> Result<Tapped<String>> {
        let what = json(&("initiative", project, aim.fields()));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(project))
            .await?
        {
            return Ok(earlier.into());
        }
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM projects WHERE space=? AND id=?)")
                .bind(tap.space)
                .bind(project)
                .fetch_one(&mut *tx)
                .await?;
        if !exists {
            return Ok(Refusal::Missing.into());
        }
        let id = create(&mut tx, tap.space, project, aim).await?;
        tap.record(&mut tx, &what, &id, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(id))
    }

    /// Gives the new version.
    pub async fn change_initiative(
        &self,
        tap: Tap<'_>,
        id: &str,
        version: i64,
        aim: Aim<'_>,
    ) -> Result<Tapped<i64>> {
        let what = json(&("aim", id, version, aim.fields()));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Initiative(id)).await? {
            return Ok(earlier.into());
        }
        let Some(found) = Found::read(&mut tx, tap.space, id).await? else {
            return Ok(Refusal::Missing.into());
        };
        if found.confirmed {
            return Ok(Refusal::InitiativeComplete(found.name).into());
        }
        if found.version != version {
            return Ok(Refusal::Outdated.into());
        }
        sqlx::query(
            "UPDATE initiatives SET version=version+1, name=?, goal=?, reached_when=?, wanted_by=?
            WHERE space=? AND id=?",
        )
        .bind(aim.name)
        .bind(aim.goal)
        .bind(aim.reached_when)
        .bind(aim.wanted_by)
        .bind(tap.space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let project = Some(&*found.project);
        tap.record(&mut tx, &what, id, project).await?;
        tx.commit().await?;
        Ok(Tapped::Done(version + 1))
    }

    /// Put a task into an initiative of its project, or into none. `was` is what was on screen.
    /// Tasks go only into an open one, and only out of an open one. What rested only because the old one
    /// keeps it for a person waits for its own tap from now on, so nothing starts by the move.
    pub async fn move_task(
        &self,
        tap: Tap<'_>,
        task: &str,
        was: Option<&str>,
        to: Option<&str>,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let what = json(&("move", task, was, to));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let now: Option<String> =
            sqlx::query_scalar("SELECT initiative FROM members WHERE space=? AND task=?")
                .bind(space)
                .bind(task)
                .fetch_optional(&mut *tx)
                .await?;
        if now.as_deref() != was {
            return Ok(Refusal::Outdated.into());
        }
        for id in [was, to].into_iter().flatten() {
            if let Some(not) = takes_no_more(&mut tx, space, &project, id).await? {
                return Ok(not.into());
            }
        }
        let rests = resting(&mut tx, space, task).await?;
        sqlx::query("DELETE FROM members WHERE space=? AND task=?")
            .bind(space)
            .bind(task)
            .execute(&mut *tx)
            .await?;
        if let Some(to) = to {
            sqlx::query("INSERT INTO members(space,task,project,initiative) VALUES (?,?,?,?)")
                .bind(space)
                .bind(task)
                .bind(&project)
                .bind(to)
                .execute(&mut *tx)
                .await?;
        }
        if was != to {
            sqlx::query("UPDATE task_limits SET changed='The initiative changed.', revision=lower(hex(randomblob(16))) WHERE space=? AND task=?")
                .bind(space).bind(task).execute(&mut *tx).await?;
        }
        interrupts::need_person(&mut tx, space).await?;
        keep_resting(&mut tx, space, task, rests).await?;
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The owner confirms that it is complete. This drops exactly the open tasks that were shown
    /// and cuts their workers off, which the Host then has to stop. It is being completed until
    /// all of them are confirmed stopped, see [`Store::confirm_stopped`]. A restarted Host finds
    /// those that are left with [`Store::repair`].
    pub async fn complete(
        &self,
        tap: Tap<'_>,
        id: &str,
        shown: Completing<'_>,
    ) -> Result<Tapped<Vec<Worker>>> {
        let space = tap.space;
        let results: BTreeSet<_> = shown.results.iter().collect();
        let waited: BTreeSet<_> = shown.waited_for_by.iter().collect();
        let what = json(&(
            ("complete", id, shown.version),
            (&results, shown.open, shown.unchecked, &waited),
        ));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Initiative(id)).await? {
            return Ok(earlier.into());
        }
        let Some(found) = Found::read(&mut tx, space, id).await? else {
            return Ok(Refusal::Missing.into());
        };
        let board = Board::read(&mut tx, space).await?;
        let members = members(&mut tx, space).await?;
        let states = states(&mut tx, space, &board, Some(id)).await?;
        let now = warning(&mut tx, &board, &members, &states, id).await?;
        let states = |told: &BTreeMap<String, Told>| -> BTreeMap<String, String> {
            let told = told.iter();
            told.map(|(task, told)| (task.clone(), told.state.clone()))
                .collect()
        };
        let is = Warning {
            open: states(&now.open),
            unchecked: states(&now.unchecked),
        };
        let named = Warning {
            open: shown.open.clone(),
            unchecked: shown.unchecked.clone(),
        };
        let current = found.version == shown.version
            && now.results.iter().collect::<BTreeSet<_>>() == results
            && now.waited_for_by.iter().collect::<BTreeSet<_>>() == waited;
        let drops = match complete(found.confirmed, &is, &named) {
            Ok(drops) if current => drops,
            _ => return Ok(Refusal::Outdated.into()),
        };
        if let Some(title) = watched(&mut tx, space, RolloutsOf::Initiative(id)).await? {
            return Ok(Refusal::FlagIsOpen(title).into());
        }
        // The oldest first, so the news come in that order too.
        let oldest = board.tasks.iter().map(|known| &known.id);
        let drops: Vec<_> = oldest.filter(|id| drops.contains(id)).collect();
        let at = tick(&mut tx).await?;
        let mut cut_off = Vec::new();
        // All of them first, so the news about one never say that another one waits again.
        for task in &drops {
            cut_off.extend(cancel(&mut tx, tap, task, at, "", Some(id)).await?);
        }
        let dropped: Vec<_> = drops.iter().map(|task| &***task).collect();
        settle(&mut tx, space, &dropped, New::DROPPED).await?;
        let of_it = members.iter().filter(|(_, initiative)| *initiative == id);
        for (task, _) in of_it {
            crate::draft_rights::end(&mut tx, (space, task), tap.owner).await?;
            ask_no_more(&mut tx, space, task, "Its initiative is complete.").await?;
        }
        sqlx::query(
            "UPDATE initiatives SET version=version+1, confirmed=?, confirmed_by=?
            WHERE space=? AND id=?",
        )
        .bind(at)
        .bind(tap.owner)
        .bind(space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        crate::requests_outside::reconsider(&mut tx, space, &found.project, at).await?;
        let project = Some(&*found.project);
        tap.record(&mut tx, &what, id, project).await?;
        tx.commit().await?;
        Ok(Tapped::Done(cut_off))
    }

    /// Open it again, also while it is being completed. What was dropped stays dropped, and a
    /// worker that was cut off still has to stop. Gives the new version.
    pub async fn open_initiative(
        &self,
        tap: Tap<'_>,
        id: &str,
        version: i64,
    ) -> Result<Tapped<i64>> {
        let what = json(&("open", id, version));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Initiative(id)).await? {
            return Ok(earlier.into());
        }
        let Some(found) = Found::read(&mut tx, tap.space, id).await? else {
            return Ok(Refusal::Missing.into());
        };
        if !found.confirmed || found.version != version {
            return Ok(Refusal::Outdated.into());
        }
        open(&mut tx, tap.space, id).await?;
        let project = Some(&*found.project);
        tap.record(&mut tx, &what, id, project).await?;
        tx.commit().await?;
        Ok(Tapped::Done(version + 1))
    }

    /// Every initiative of the space, oldest first.
    /// Without those of an archived project.
    pub async fn initiatives(&self, space: &str) -> Result<Vec<InitiativeView>> {
        self.views(space, None).await
    }

    /// One of them, with what completing it now would mean.
    pub async fn initiative(&self, space: &str, id: &str) -> Result<Option<InitiativeView>> {
        Ok(self.views(space, Some(id)).await?.pop())
    }

    async fn views(&self, space: &str, one: Option<&str>) -> Result<Vec<InitiativeView>> {
        let mut tx = self.0.begin().await?;
        let rows = sqlx::query(
            "SELECT * FROM initiatives WHERE space=?1 AND (id=?2 OR ?2 IS NULL AND project NOT IN
                (SELECT project FROM archived_projects WHERE space=?1)) ORDER BY rowid",
        )
        .bind(space)
        .bind(one)
        .fetch_all(&mut *tx)
        .await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let board = Board::read(&mut tx, space).await?;
        let words = board.words();
        let look = board.look(&words);
        let members = members(&mut tx, space).await?;
        let priorities = Priorities::read(&mut tx, space).await?;
        let mut views = Vec::new();
        for row in &rows {
            let id: String = row.try_get("id")?;
            let confirmed: Option<i64> = row.try_get("confirmed")?;
            let by: Option<String> = row.try_get("confirmed_by")?;
            let running = running(&mut tx, space, &id).await?;
            let tasks: Vec<_> = of(&board, &members, &id).collect();
            let known = tasks
                .iter()
                .map(|known| ends(look.stage(known), known.done(), known.dropped.as_ref()));
            let standing = standing(Facts {
                confirmed: confirmed.is_some(),
                running: running.len(),
                opened_again: row.try_get("opened_again")?,
                tasks: &known.collect::<Vec<_>>(),
            });
            let warning = match one {
                None => None,
                // Nobody can complete it twice.
                Some(_) if confirmed.is_some() => Some(WarningView::default()),
                Some(_) => {
                    let states = states(&mut tx, space, &board, one).await?;
                    Some(warning(&mut tx, &board, &members, &states, &id).await?)
                }
            };
            let project: String = row.try_get("project")?;
            views.push(InitiativeView {
                ranked: priorities.of_initiative(&id, &project),
                project,
                name: row.try_get("name")?,
                goal: row.try_get("goal")?,
                reached_when: row.try_get("reached_when")?,
                wanted_by: row.try_get("wanted_by")?,
                version: row.try_get("version")?,
                standing,
                confirmed: confirmed.zip(by),
                tasks: tasks.iter().map(|known| known.id.clone()).collect(),
                running,
                warning,
                id,
            });
        }
        Ok(views)
    }
}

impl Aim<'_> {
    pub(crate) fn fields(&self) -> [Option<&str>; 4] {
        let Self {
            name,
            goal,
            reached_when,
            wanted_by,
        } = *self;
        [Some(name), Some(goal), Some(reached_when), wanted_by]
    }
}

/// A task as the rules for an initiative see it.
fn ends(stage: Stage, done: Option<i64>, dropped: Option<&Dropped>) -> Task {
    match stage {
        Stage::Open | Stage::OnItsWay => Task::Open,
        Stage::Done => Task::Done {
            at: done.expect("a done task has a time"),
        },
        Stage::Dropped => Task::Dropped {
            at: dropped.expect("a dropped task has a time").at,
        },
    }
}

/// The initiatives that ask whether they are complete, each with its project. `tasks` are all of
/// the space, and say all that this needs.
pub(crate) async fn asking(
    tx: &mut SqliteConnection,
    space: &str,
    tasks: &[TaskSummary],
) -> Result<Vec<AskingInitiative>> {
    let priorities = Priorities::read(tx, space).await?;
    let mut open: Vec<(String, String, Option<i64>)> = sqlx::query_as(
        "SELECT id, project, opened_again FROM initiatives
        WHERE space=?1 AND confirmed IS NULL
        AND project NOT IN (SELECT project FROM archived_projects WHERE space=?1) ORDER BY rowid",
    )
    .bind(space)
    .fetch_all(tx)
    .await?;
    let mut known: BTreeMap<&str, Vec<Task>> = BTreeMap::new();
    for task in tasks {
        if let Some(initiative) = &task.initiative {
            let plan = &task.plan;
            let ends = ends(plan.stage, plan.done, plan.dropped.as_ref());
            known.entry(initiative).or_default().push(ends);
        }
    }
    open.retain(|(id, _, opened_again)| {
        let facts = Facts {
            opened_again: *opened_again,
            tasks: known.get(&**id).map_or(&[], |tasks| tasks),
            ..Facts::default()
        };
        standing(facts) == Standing::Asks
    });
    let ended = |task: &Task| match task {
        Task::Open => None,
        Task::Done { at } | Task::Dropped { at } => Some(*at),
    };
    let asks = open.into_iter().map(|(id, project, _)| AskingInitiative {
        ranked: priorities.of_initiative(&id, &project),
        since: known
            .get(&*id)
            .and_then(|all| all.iter().filter_map(ended).max()),
        id,
        project,
    });
    Ok(asks.collect())
}

pub(crate) struct Found {
    pub name: String,
    pub project: String,
    version: i64,
    /// The owner said that it is complete.
    pub confirmed: bool,
}

impl Found {
    pub async fn read(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<Option<Self>> {
        let row: Option<(String, String, i64, bool)> = sqlx::query_as(
            "SELECT name, project, version, confirmed IS NOT NULL FROM initiatives
            WHERE space=? AND id=?",
        )
        .bind(space)
        .bind(id)
        .fetch_optional(tx)
        .await?;
        Ok(row.map(|(name, project, version, confirmed)| Self {
            name,
            project,
            version,
            confirmed,
        }))
    }
}

/// Gives its ID.
pub(crate) async fn create(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    aim: Aim<'_>,
) -> Result<String> {
    let id = new_id(&mut *tx, "i").await?;
    sqlx::query(
        "INSERT INTO initiatives(space,id,project,name,goal,reached_when,wanted_by)
        VALUES (?,?,?,?,?,?,?)",
    )
    .bind(space)
    .bind(&id)
    .bind(project)
    .bind(aim.name)
    .bind(aim.goal)
    .bind(aim.reached_when)
    .bind(aim.wanted_by)
    .execute(tx)
    .await?;
    Ok(id)
}

/// Why this project's work cannot go into the initiative: it has no such one, or that is complete.
pub(crate) async fn takes_no_more(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    id: &str,
) -> Result<Option<Refusal>> {
    let found = Found::read(tx, space, id).await?;
    Ok(match found.filter(|found| found.project == project) {
        None => Some(Refusal::Missing),
        Some(found) if found.confirmed => Some(Refusal::InitiativeComplete(found.name)),
        Some(_) => None,
    })
}

async fn open(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<()> {
    let now = tick(tx).await?;
    sqlx::query(
        "UPDATE initiatives SET version=version+1, confirmed=NULL, confirmed_by=NULL,
        opened_again=? WHERE space=? AND id=?",
    )
    .bind(now)
    .bind(space)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    // Its finished tasks live again, and the rules of the project could act for them in this moment.
    rest_all(tx, space, id, now).await?;
    let project: String =
        sqlx::query_scalar("SELECT project FROM initiatives WHERE space=? AND id=?")
            .bind(space)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    crate::requests_outside::reconsider(tx, space, &project, now).await
}

/// Before work on a task goes on that was finished. If its initiative is complete, the same tap
/// has to open that again, and `opens` names it with its version. False if the tap names something
/// else than what has to be opened, and then nothing changed.
pub(crate) async fn open_for(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    opens: Option<(&str, i64)>,
) -> Result<bool> {
    let complete: Option<(String, i64)> = sqlx::query_as(
        "SELECT i.id, i.version FROM members m JOIN initiatives i
            ON i.space=m.space AND i.id=m.initiative
        WHERE m.space=? AND m.task=? AND i.confirmed IS NOT NULL",
    )
    .bind(space)
    .bind(task)
    .fetch_optional(&mut *tx)
    .await?;
    if complete.as_ref().map(|(id, version)| (&**id, *version)) != opens {
        return Ok(false);
    }
    if let Some((id, _)) = complete {
        open(tx, space, &id).await?;
    }
    Ok(true)
}

/// The initiative of each task that has one.
pub(crate) async fn members(
    tx: &mut SqliteConnection,
    space: &str,
) -> Result<BTreeMap<String, String>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT task, initiative FROM members WHERE space=?")
            .bind(space)
            .fetch_all(tx)
            .await?;
    Ok(rows.into_iter().collect())
}

fn of<'a>(
    board: &'a Board,
    members: &'a BTreeMap<String, String>,
    id: &'a str,
) -> impl Iterator<Item = &'a Known> {
    let tasks = board.tasks.iter();
    tasks.filter(move |known| members.get(&known.id).is_some_and(|its| its == id))
}

/// The workers of an initiative that may still run. One that was cut off counts until it is
/// confirmed stopped.
async fn running(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<Vec<Worker>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT w.phase, w.generation FROM workers w
        JOIN phase_owners p ON p.space=w.space AND p.phase=w.phase
        JOIN members m ON m.space=p.space AND m.task=p.task
        WHERE w.space=? AND m.initiative=? AND w.state<>'replaced' AND w.stopped=0
        ORDER BY w.rowid",
    )
    .bind(space)
    .bind(id)
    .fetch_all(tx)
    .await?;
    let workers = rows.into_iter().map(|(phase, generation)| Worker {
        space: space.into(),
        phase,
        generation,
    });
    Ok(workers.collect())
}

/// What the phases of each task are doing.
type States = BTreeMap<String, Vec<(String, String, i64)>>;

async fn states(
    tx: &mut SqliteConnection,
    space: &str,
    board: &Board,
    initiative: Option<&str>,
) -> Result<States> {
    let rows = sqlx::query(
        "SELECT * FROM phase_facts WHERE space=?1 AND task IN (SELECT task FROM members
            WHERE space=?1 AND (?2 IS NULL OR initiative=?2)) ORDER BY position",
    )
    .bind(space)
    .bind(initiative)
    .fetch_all(tx)
    .await?;
    let words = board.words();
    let look = board.look(&words);
    let mut states = States::new();
    for row in &rows {
        let facts = PhaseFacts::from(row, Some(&look))?;
        let state = (
            row.try_get("phase")?,
            format!("{:?}", facts.status),
            facts.generation,
        );
        let task = facts.is_for.task().expect("it is asked for by its task");
        states.entry(task.to_owned()).or_default().push(state);
    }
    Ok(states)
}

async fn warning(
    tx: &mut SqliteConnection,
    board: &Board,
    members: &BTreeMap<String, String>,
    states: &States,
    id: &str,
) -> Result<WarningView> {
    let words = board.words();
    let look = board.look(&words);
    let mut warning = WarningView::default();
    let mut waiters = BTreeSet::new();
    for known in of(board, members, id) {
        let task = look.find(&known.id).expect("it is on this board");
        let stage = look.stage(known);
        if stage != Stage::Dropped {
            warning.results.extend(known.results().map(str::to_owned));
        }
        match stage {
            Stage::Open | Stage::OnItsWay => {
                let on_for = on_for(known, &task);
                let seen = [Point::Merged, Point::FlagSome, Point::FlagEveryone];
                let seen = seen.map(|point| format!("{:?}", task.reads(point)));
                let says = what_stays(&known.title, &task, on_for);
                // The sentence too, so the owner confirms what they read.
                let results: Vec<_> = known.results().collect();
                let state = json(&(
                    (known.publication, results, states.get(&known.id)),
                    (seen, known.flag.as_deref(), &says),
                ));
                warning.open.insert(known.id.clone(), Told { state, says });
                let outside = look.waiters(&known.id);
                let outside =
                    outside.filter(|other| members.get(&other.id).is_none_or(|i| i != id));
                waiters.extend(outside.map(|other| other.id.clone()));
            }
            Stage::Done if task.reads(Point::Done) != Reading::Reached => {
                let at = last_read(known);
                let date = sqlx::query_scalar(
                    "SELECT strftime('%Y-%m-%d %H:%M', ?/1000, 'unixepoch', 'localtime')",
                );
                let date: String = date.bind(at).fetch_one(&mut *tx).await?;
                let told = Told {
                    state: at.to_string(),
                    says: could_not_check(&known.title, &date),
                };
                warning.unchecked.insert(known.id.clone(), told);
            }
            Stage::Done | Stage::Dropped => {}
        }
    }
    warning.waited_for_by = waiters.into_iter().collect();
    Ok(warning)
}

/// How far the flag of now is on, if a connector that can be read says so. Nothing if it is off or
/// on for everyone, because the points say that.
fn on_for<'a>(known: &'a Known, task: &point::Task<'_>) -> Option<&'a str> {
    let some = task.said(Point::FlagSome) == Reading::Reached;
    if !some || task.said(Point::FlagEveryone) == Reading::Reached {
        return None;
    }
    let words = known.heard.iter().map(|heard| &heard.view).filter(|word| {
        word.point == Point::FlagSome
            && word.flag == known.flag
            && Some(&*word.result) == known.counted()
    });
    // Only the newest word of each counts, and of those the one that was read last.
    let newest = words.clone().filter(|word| {
        let mut others = words.clone().filter(|other| other.by == word.by);
        others.all(|other| other.at <= word.at)
    });
    let on = newest.filter(|word| word.reached && word.fresh && word.on_for.is_some());
    on.max_by_key(|word| word.read_at)?.on_for.as_deref()
}

/// When everything was last read that a done task rests on and that cannot be read now.
fn last_read(known: &Known) -> i64 {
    let points = [Point::Merged, Point::FlagSome, Point::FlagEveryone];
    let unread = points.into_iter().filter_map(|point| {
        let words = known.heard.iter().map(|heard| &heard.view);
        let yes = words.filter(|word| {
            let is_its = match point {
                Point::Merged => known.counted_results().any(|result| result == word.result),
                _ => known.counted() == Some(&word.result),
            };
            word.point == point
                && word.reached
                && is_its
                && (point == Point::Merged || word.flag == known.flag)
        });
        let yes: Vec<_> = yes.collect();
        let unread = yes.iter().all(|word| !word.fresh);
        let last = yes.iter().map(|word| word.read_at).max();
        last.filter(|_| unread)
    });
    unread.min().or(known.done()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use orchard_core::RunFor;
    use sqlx::{ConnectOptions, Result, sqlite::SqliteConnectOptions};

    use super::running;
    use crate::{
        runs::{Of, at_work, cut_off},
        values::{Whose, is_for},
    };

    #[tokio::test]
    async fn every_kind_of_run_counts_until_it_is_stopped() -> Result<()> {
        let mut db = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(false)
            .connect()
            .await?;
        sqlx::raw_sql(include_str!("schema.sql"))
            .execute(&mut db)
            .await?;
        sqlx::raw_sql(include_str!("host.sql"))
            .execute(&mut db)
            .await?;
        sqlx::raw_sql(
            "INSERT INTO tasks(space,id,project,title,outcome,workflow,snapshot) VALUES ('s','t','p','','','','{}');
            INSERT INTO lines(space,id,task,number) VALUES ('s','l','t',1);
            INSERT INTO members VALUES ('s','t','p','i');
            INSERT INTO rollouts(space,id,task,publication,newest,artifact,numbers,schedule,says,digest,
                set_by,set_at,share,since,read_to,asked_at) VALUES ('s','r','t',1,1,'a','[]','','','','',1,0,0,0,0);
            INSERT INTO phases(space,id,project,task,rollout,review_task,position,name,purpose,proof,read_only,skills,line)
            VALUES ('s','step','p','t',NULL,NULL,1,'Step','','',0,'[]','l'),
                   ('s','lead','p',NULL,NULL,NULL,0,'Lead','','',1,'[]',NULL),
                   ('s','thread',NULL,NULL,NULL,NULL,0,'Thread','','',1,'[]',NULL),
                   ('s','logs',NULL,NULL,'r',NULL,0,'Logs','','',1,'[]',NULL),
                   ('s','reader',NULL,NULL,NULL,'t',0,'Reader','','',1,'[]',NULL);
            INSERT INTO threads(space,id,phase) VALUES ('s','p','thread');
            INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
                SELECT space,id,1,'active',1,0 FROM phases;
            INSERT INTO runs(space,phase,generation,account,publication,base)
                SELECT space,id,1,'a',0,'' FROM phases;"
        ).execute(&mut db).await?;
        let project = at_work(&mut db, "s", Of::Project("p")).await?;
        let task = at_work(&mut db, "s", Of::Task("t")).await?;
        crate::pauses::mark_pause(&mut db, "s", "p", None).await?;
        let paused: Vec<String> =
            sqlx::query_scalar("SELECT phase FROM workers WHERE paused_since_start")
                .fetch_all(&mut db)
                .await?;
        let stopped = cut_off(&mut db, "s", Of::Project("p")).await?;
        let waiting = running(&mut db, "s", "i").await?;
        for id in ["step", "lead", "thread", "logs", "reader"] {
            let whose: Whose =
                sqlx::query_as("SELECT project,task,rollout,review_task FROM phases WHERE id=?")
                    .bind(id)
                    .fetch_one(&mut db)
                    .await?;
            let (in_project, in_task) = match is_for(whose) {
                RunFor::Thread => (false, false),
                RunFor::Lead { .. } => (true, false),
                RunFor::Task { .. } | RunFor::Logs { .. } | RunFor::ReviewRequest { .. } => {
                    (true, true)
                }
            };
            assert_eq!(project.iter().any(|w| w.phase == id), in_project, "{id}");
            assert_eq!(task.iter().any(|w| w.phase == id), in_task, "{id}");
            assert_eq!(paused.iter().any(|phase| phase == id), in_project, "{id}");
            assert_eq!(stopped.iter().any(|w| w.phase == id), in_project, "{id}");
            assert_eq!(waiting.iter().any(|w| w.phase == id), in_task, "{id}");
        }
        sqlx::query("UPDATE workers SET stopped=1 WHERE state='fenced'")
            .execute(&mut db)
            .await?;
        assert!(running(&mut db, "s", "i").await?.is_empty());
        Ok(())
    }
}
