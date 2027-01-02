use orchard_core::{
    RunFor,
    phase::{Below, Facts, Outcome, Status, Worker, status, went_ahead},
    point::Point,
    wait::Step,
};
use serde::{Serialize, de::DeserializeOwned};
use sqlx::{Error, Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::board::{Board, Look, Merge, Work};

const POINTS: [(Point, &str); 6] = [
    (Point::DesignApproved, "design_approved"),
    (Point::Accepted, "accepted"),
    (Point::Merged, "merged"),
    (Point::FlagSome, "flag_some"),
    (Point::FlagEveryone, "flag_everyone"),
    (Point::Done, "done"),
];

/// As in `contracts/waits`.
pub(crate) fn point_name(point: Point) -> &'static str {
    let found = POINTS.iter().find(|(known, _)| *known == point);
    found.expect("every point has a name").1
}

pub(crate) fn point_named(name: &str) -> Result<Point> {
    let found = POINTS.iter().find(|(_, known)| *known == name);
    let found = found.ok_or_else(|| Error::Decode(format!("no point {name}").into()))?;
    Ok(found.0)
}

pub(crate) fn step_name(step: Step) -> String {
    match step {
        Step::Designing => "designing".into(),
        Step::Phase(position) => format!("phase {position}"),
        Step::Merging => "merging".into(),
    }
}

pub(crate) fn step_named(name: &str) -> Result<Step> {
    let position = || name.strip_prefix("phase ")?.parse().ok();
    match name {
        "designing" => Ok(Step::Designing),
        "merging" => Ok(Step::Merging),
        _ => position()
            .map(Step::Phase)
            .ok_or_else(|| Error::Decode(format!("no step {name}").into())),
    }
}

/// A new ID. The letter says what it names, so an ID used in the wrong place finds nothing.
pub(crate) async fn new_id(tx: &mut SqliteConnection, letter: &str) -> Result<String> {
    let number: i64 = sqlx::query_scalar(
        "INSERT INTO ids(only,last) VALUES (1,1)
        ON CONFLICT(only) DO UPDATE SET last=last+1 RETURNING last",
    )
    .fetch_one(tx)
    .await?;
    Ok(format!("{letter}{number}"))
}

/// Lists and commands are stored as JSON text.
pub(crate) fn json<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("strings, numbers and lists always have a JSON form")
}

pub(crate) fn from_json<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|error| Error::Decode(error.into()))
}

/// The first line of a text, short enough for a list.
pub(crate) fn one_line(text: &str) -> &str {
    first(text.trim().lines().next().unwrap_or_default(), 300)
}

/// At most this many bytes from the start, without splitting a character.
pub(crate) fn first(text: &str, bytes: usize) -> &str {
    &text[..text.floor_char_boundary(bytes)]
}

/// At most this many bytes from the end.
pub(crate) fn last(text: &str, bytes: usize) -> &str {
    &text[text.ceil_char_boundary(text.len().saturating_sub(bytes))..]
}

/// The columns `project`, `task` and `rollout` of `phases`, which say it.
pub(crate) type Whose = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

pub(crate) fn is_for((project, task, rollout, review_task): Whose) -> RunFor {
    if let Some(task) = review_task {
        return RunFor::ReviewRequest { task };
    }
    match (project, task, rollout) {
        (Some(project), Some(task), _) => RunFor::Task { project, task },
        (Some(project), None, _) => RunFor::Lead { project },
        (None, None, Some(rollout)) => RunFor::Logs { rollout },
        (None, task, _) => {
            assert!(task.is_none(), "the table allows no task without a project");
            RunFor::Thread
        }
    }
}

/// A row of the `phase_facts` view. A step that is off has none.
pub(crate) struct PhaseFacts {
    pub is_for: RunFor,
    pub publication: i64,
    /// The commit the previous phase was accepted at, or the one that a review is about, or the work of
    /// the change that this one stands on. `None` for any other first phase.
    pub base: Option<String>,
    /// Where the work on the task began, if this one is the first step now and what it was built on was
    /// undone. That can be the work of a step that is off since.
    pub begins_again: Option<String>,
    /// The newest worker's, or 0.
    pub generation: i64,
    /// The latest save that counts, or 0.
    pub save: i64,
    pub files: Option<String>,
    /// Where the work that counts started, or will if the previous phase decides that. This is
    /// what the owner sees beside Start and Continue.
    pub started_from: Option<String>,
    pub status: Status,
    pub went_ahead: bool,
}

/// The columns of the `phase_facts` view, as `f`, that decide what a phase is doing.
pub(crate) const FACTS: &str =
    "f.task, f.line, f.place, f.stands_on, f.below, f.began_here, f.elsewhere, f.is_first, f.publication, f.base, f.generation,
    f.redo_after, f.active, f.open_question, f.has_message, f.news_wait, f.accepted, f.left_out,
    f.proposed";

/// A reported merge and an accepted but unmerged result are two different starting points.
fn below(row: &SqliteRow, look: Option<&Look<'_>>, first: bool) -> Result<Below> {
    let Some(line) = row.try_get::<Option<&str>, _>("stands_on")? else {
        return Ok(Below::Usual);
    };
    let task: &str = row.try_get("task")?;
    if row.try_get("began_here")? {
        return Ok(Below::Usual);
    }
    let Some(look) = look else {
        return Ok(Below::WaitForBranch);
    };
    let merge = look.merge(task, line);
    if merge == Merge::Otherwise(Work::Unconfirmed) {
        // The Host checks the actual merge against the chosen base before starting.
        return Ok(Below::Usual);
    }
    if merge.current() {
        return Ok(if look.has_the_code_of(task, line) {
            Below::Usual
        } else {
            Below::WaitForBranch
        });
    }
    Ok(if row.try_get::<Option<&str>, _>("below")?.is_some() {
        // Later steps still build on the work already accepted on their own change.
        if first { Below::Accepted } else { Below::Usual }
    } else {
        Below::WaitForWork
    })
}

impl PhaseFacts {
    pub async fn read(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<Option<Self>> {
        let row = sqlx::query("SELECT * FROM phase_facts WHERE space=? AND phase=?")
            .bind(space)
            .bind(phase)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(row) = row else { return Ok(None) };
        let task: Option<&str> = row.try_get("task")?;
        let board = match task {
            Some(task) => Board::if_asked(tx, space, task).await?,
            None => None,
        };
        let words = board.as_ref().map(Board::words).unwrap_or_default();
        let look = board.as_ref().map(|board| board.look(&words));
        Self::from(&row, look.as_ref()).map(Some)
    }

    /// What the rules ask about a phase. Needs only the columns that [`FACTS`] names. `look` has the
    /// task, unless that waits for nothing.
    pub fn rules(row: &SqliteRow, look: Option<&Look<'_>>) -> Result<Facts> {
        let task: Option<&str> = row.try_get("task")?;
        let place: i64 = row.try_get("place")?;
        let holds = |look: &Look<'_>| task.is_some_and(|task| look.holds(task, place));
        let is_first: bool = row.try_get("is_first")?;
        let generation = row.try_get::<Option<i64>, _>("generation")?.unwrap_or(0);
        // Earlier work was reopened and accepted again since the last worker here.
        let news_wait: Option<&str> = row.try_get("news_wait")?;
        let new_base = generation > 0 && generation == row.try_get::<i64, _>("redo_after")?;
        Ok(Facts {
            approved: row.try_get::<i64, _>("publication")? > 0,
            previous_done: is_first || row.try_get::<Option<&str>, _>("base")?.is_some(),
            held: look.is_some_and(holds),
            // Nothing stores yet which other design one was written against.
            read_again: false,
            below: below(row, look, is_first)?,
            elsewhere: row.try_get("elsewhere")?,
            worker: if generation == 0 {
                Worker::Never
            } else if row.try_get("active")? {
                Worker::Active
            } else {
                Worker::Ended
            },
            open_question: row.try_get("open_question")?,
            news: new_base || row.try_get("has_message")? || news_wait == Some("over"),
            waits: news_wait == Some("goes_on"),
            outcome: if row.try_get("accepted")? {
                Outcome::Accepted
            } else if row.try_get("left_out")? {
                Outcome::LeftOut
            } else if row.try_get("proposed")? {
                Outcome::Proposed
            } else {
                Outcome::Nothing
            },
        })
    }

    pub fn from(row: &SqliteRow, look: Option<&Look<'_>>) -> Result<Self> {
        let facts = Self::rules(row, look)?;
        let generation = row.try_get::<Option<i64>, _>("generation")?.unwrap_or(0);
        let base: Option<String> = row.try_get(if facts.below == Below::Accepted {
            "below"
        } else {
            "base"
        })?;
        let is_anew = generation > 0 && generation == row.try_get::<i64, _>("redo_after")?;
        let begins_again = match is_anew && row.try_get("is_first")? {
            true => row.try_get("task_began")?,
            false => None,
        };
        Ok(Self {
            is_for: is_for((
                row.try_get("project")?,
                row.try_get("task")?,
                row.try_get("rollout")?,
                row.try_get("review_task")?,
            )),
            publication: row.try_get("publication")?,
            started_from: row
                .try_get::<Option<_>, _>("started_from")?
                .or(base.clone())
                .or_else(|| begins_again.clone()),
            base,
            begins_again,
            generation,
            save: row.try_get::<Option<i64>, _>("save")?.unwrap_or(0),
            files: row.try_get("files")?,
            status: status(facts),
            went_ahead: went_ahead(facts),
        })
    }
}
