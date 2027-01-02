//! The end of a flag that everyone has, see decision 020 and [`orchard_core::flag_end`]. What the owner
//! saw, what was read and what follows are compared and saved in one transaction. **Only
//! [`Store::tap_flag_end`] deletes a flag, and it takes nothing but a tap.**

use std::collections::BTreeMap;

use orchard_core::{
    artifact::{Contains, Value, Values},
    flag_end::{self as rule, Ask, Can, Code, Flag, Next, Now, Other, Reads, Runs, Tried, Why},
    point::{CleanUp as Owes, Point, Reading, Task},
    rollout::{CleanUp, Ended, Schedule},
};
use sqlx::{Error, Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    artifact_actions::ActionWords,
    artifacts::{OfKind, values, values_json},
    board::{Board, Ends, New, settle},
    commands::{Refusal, Tap, Tapped, Touches},
    contained,
    left_out::{back_to_earlier, left_out},
    results::{Later, Proposal, later, open_later},
    rollouts::{Merged, Way, are_linked, merged_on, report_flags},
    tasks::project_of,
    values::{from_json, json, new_id},
};

/// How often its source says that a flag is still read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadsIn<'a> {
    /// Its artifact type never says it.
    Nowhere,
    /// This field does.
    Field(&'a str),
}

/// What the Host knows of the artifact types, and what it read for this. The rest is in the store.
#[derive(Clone, Copy)]
pub struct EndLooked<'a> {
    /// How its artifact type says who has the flag. `None` if that artifact type cannot be used now.
    pub way: Option<Way<'a>>,
    /// `None` if its artifact type has no way to delete one, or cannot be used now. Otherwise this stands for all
    /// that it says about that, with its files.
    pub deletes: Option<&'a str>,
    pub reads: ReadsIn<'a>,
    /// The artifacts whose artifact types can say whether they contain a change, also those of another task that has
    /// this flag.
    pub places: &'a [String],
    /// The files of the newest base branch that still have the name of the flag. `None` if nobody looked
    /// now, and `Some(None)` if nobody could.
    pub names: Option<Option<&'a [String]>>,
    /// The looks that were made for this one, by the artifact, as [`Store::artifact`] numbers them. What is
    /// not here counts as unknown, and a later look is as good. Without it the last look of each counts.
    pub fresh: Option<&'a BTreeMap<String, i64>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagOver {
    Gone,
    /// The owner keeps it, with the reason.
    Kept,
    /// Another design was approved for the same flag.
    Replaced,
}

const OVER: [(FlagOver, &str); 3] = [
    (FlagOver::Gone, "gone"),
    (FlagOver::Kept, "kept"),
    (FlagOver::Replaced, "replaced"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct EndView {
    pub over: Option<(FlagOver, i64, Option<String>)>,
    /// Why the owner keeps it.
    pub why: Option<String>,
    /// `None` as long as the flag still opens, or once it is over.
    pub next: Option<Next>,
    pub begun: Option<i64>,
    /// The commit that takes it out of the code. Empty if nobody saw which.
    pub merged: Option<String>,
    pub places: Vec<EndPlace>,
    pub reads: Reads,
    /// The titles of the other tasks that have this flag and whose code can still ask for it.
    pub others: Vec<String>,
    /// It is gone at its source.
    pub is_gone: bool,
    pub runs_everywhere: bool,
    pub missing_place: bool,
    pub awaiting_look: bool,
    /// The files that still have its name. `None` if nobody could look.
    pub names: Option<Vec<String>>,
    /// Orchard gave this flag to somebody, so it may offer to delete it.
    pub opened_here: bool,
    /// Its share now, if the flag is there and can be read.
    pub share: Option<f64>,
    pub tried: Option<TriedToDelete>,
    pub may_keep: bool,
    /// Only the flag and its uses, for a reason to keep it.
    pub keep_shown: String,
    /// All other taps have to bring back exactly this.
    pub shown: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndPlace {
    pub id: String,
    pub title: String,
    pub runs: Runs,
    /// What its source says, or why nobody knows it.
    pub says: String,
    /// By the owner, and not only an agent, it is a place of the task.
    pub confirmed: bool,
    pub linked: bool,
    pub unasked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriedToDelete {
    pub confirmed_by: Option<String>,
    pub action: String,
    pub ended: Ended,
    pub says: Option<String>,
    pub at: i64,
}

/// What the owner wants with one tap.
#[derive(Clone, Copy)]
pub enum EndTap<'a> {
    /// An agent takes it out of the code. This is what that agent is told.
    TakeOut(&'a str),
    /// The reason of the owner.
    Keep(&'a str),
    /// The change runs where people use it.
    IsLive,
    Delete(NewDelete<'a>),
}

#[derive(Clone, Copy)]
pub struct NewDelete<'a> {
    pub kind: &'a OfKind,
    pub words: &'a ActionWords,
    /// Its source can recognize a second try of the same one by this.
    pub operation: &'a str,
}

/// It is saved as running, and its program may start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteNow {
    pub action: String,
    pub theirs: String,
    pub version: String,
    /// What the tap rests on, for [`Store::may_still_delete`].
    pub rests: String,
}

/// The rollout, how its end stands, and everything that it rests on.
struct State {
    task: String,
    flag: String,
    theirs: String,
    version: String,
    next: Next,
    /// Everything that a tap rests on, but for the tries before.
    rests: String,
    view: EndView,
    out: Out,
    now: Flag,
    /// What was read before this counts in [`State::since`].
    is_read: bool,
    since: Option<i64>,
    expects: Option<String>,
}

/// What an approval owes for this flag. An end that an earlier design of the task had for the same flag
/// is over with it.
pub(crate) async fn begin(
    tx: &mut SqliteConnection,
    space: &str,
    (task, flag): (&str, &str),
    rollout: &str,
    clean_up: &CleanUp,
) -> Result<()> {
    sqlx::query(
        "UPDATE flag_ends SET over='replaced', over_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
        WHERE space=?1 AND over IS NULL AND rollout IN (SELECT id FROM rollouts
            WHERE space=?1 AND task=?2 AND artifact=?3 AND id<>?4)",
    )
    .bind(space)
    .bind(task)
    .bind(flag)
    .bind(rollout)
    .execute(&mut *tx)
    .await?;
    if matches!(clean_up, CleanUp::After(_)) {
        sqlx::query("INSERT INTO flag_ends(space,rollout) VALUES (?,?)")
            .bind(space)
            .bind(rollout)
            .execute(tx)
            .await?;
    }
    Ok(())
}

/// The Host asked for the next step of the schedule and saw the flag like this. `over` is when the last step
/// began, if that is over now.
pub(crate) async fn was_seen(
    tx: &mut SqliteConnection,
    (space, rollout): (&str, &str),
    (way, flag): (Option<Way<'_>>, Flag),
    over: Option<i64>,
    now: i64,
) -> Result<()> {
    let known =
        "SELECT since, readings FROM flag_ends WHERE space=? AND rollout=? AND over IS NULL";
    let known: Option<SqliteRow> = sqlx::query(known)
        .bind(space)
        .bind(rollout)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(known) = known else {
        return Ok(());
    };
    let since = since(&known, way, flag, now)?;
    let since = match over {
        None => since,
        // Somebody can have turned it back during that step.
        Some(began) => Some(since.map_or(now, |since| since.max(began))),
    };
    sqlx::query(
        "UPDATE flag_ends SET since=?3, readings=iif(?4,'[]',readings) WHERE space=?1 AND rollout=?2",
    )
    .bind(space)
    .bind(rollout)
    .bind(since)
    .bind(way.is_some())
    .execute(tx)
    .await?;
    Ok(())
}

const REQUIRE_LOOK: &str =
    "UPDATE flag_ends SET after_look=(SELECT a.looks FROM rollouts r JOIN artifacts a
            ON a.space=r.space AND a.id=r.artifact WHERE r.space=?1 AND r.id=flag_ends.rollout)
        WHERE space=?1 AND over IS NULL AND ";

/// A merge alone cannot remove a flag. It can complete an end on an earlier
/// absence, including one still on its way. A present flag still needs the owner's
/// tap and a new reading, and the owner can be asked where the new code runs.
pub(crate) async fn merge_changed(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<()> {
    interrupt(
        tx,
        space,
        Some(task),
        None,
        rule::Evidence::MergeChanged,
        None,
    )
    .await
}

// Taking a task up or changing its places by hand asks for its flags
// again, even before the first schedule. Keep any date the source set.
const ASK_FOR_FLAGS: &str = "UPDATE artifacts SET asked_at=NULL WHERE space=?1 AND id IN (
    SELECT l.artifact FROM artifact_links l JOIN flag_sources f ON f.space=l.space AND f.artifact=l.artifact
    WHERE l.space=?1 AND l.task=?2 AND l.ended IS NULL AND f.is_flag AND f.after_look>=artifacts.kept)";

pub(crate) async fn changed(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    project: Option<&str>,
) -> Result<()> {
    interrupt(tx, space, task, project, rule::Evidence::Resumed, None).await?;
    if let Some(task) = task {
        sqlx::query(ASK_FOR_FLAGS)
            .bind(space)
            .bind(task)
            .execute(tx)
            .await?;
    }
    Ok(())
}

/// Advance through looks already begun, including any answers still in flight.
/// Keep the failing source's own explanation. Its answer is already unknown.
async fn interrupt(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    project: Option<&str>,
    event: rule::Evidence,
    source: Option<&str>,
) -> Result<()> {
    // The caller skips continuing yes answers.
    let again = event.again();
    if again.places {
        sqlx::query(
            "UPDATE artifact_links AS l SET deploy_after=a.looks FROM artifacts a, tasks t
            WHERE a.space=?1 AND l.space=a.space AND l.artifact=a.id AND l.ended IS NULL
            AND t.space=l.space AND t.id=l.task AND (?2 IS NULL OR t.id=?2) AND (?3 IS NULL OR t.project=?3)
            AND a.id IS NOT ?4 AND l.deploy_after<a.looks AND (a.contains IS NOT NULL
            OR a.kind IN (SELECT kind FROM deployment_kinds WHERE space=?1)
            OR EXISTS (SELECT 1 FROM rollouts r WHERE r.space=a.space AND r.task=t.id AND r.place=a.id))"
        ).bind(space).bind(task).bind(project).bind(source).execute(&mut *tx).await?;
    }
    if matches!(
        event,
        rule::Evidence::Resumed | rule::Evidence::PlacesChanged
    ) {
        sqlx::query(
            "INSERT INTO flag_sources(space,artifact,is_flag,after_look)
            SELECT a.space,a.id,1,a.looks FROM artifacts a JOIN artifact_links l ON l.space=a.space AND l.artifact=a.id
            JOIN tasks t ON t.space=l.space AND t.id=l.task
            WHERE a.space=?1 AND l.ended IS NULL AND (?2 IS NULL OR t.id=?2) AND (?3 IS NULL OR t.project=?3)
            AND (EXISTS (SELECT 1 FROM flag_sources f WHERE f.space=a.space AND f.artifact=a.id AND f.is_flag)
            OR EXISTS (SELECT 1 FROM rollouts r WHERE r.space=a.space AND r.artifact=a.id))
            ON CONFLICT(space,artifact) DO UPDATE SET after_look=excluded.after_look"
        ).bind(space).bind(task).bind(project).execute(&mut *tx).await?;
    }
    // All of these changes require a new absence, even if a known
    // percentage would stand on its own.
    sqlx::query(&format!(
            "{REQUIRE_LOOK}rollout IN (SELECT r.id FROM rollouts r
                JOIN tasks t ON t.space=r.space AND t.id=r.task JOIN artifacts a ON a.space=r.space AND a.id=r.artifact
                WHERE r.space=?1 AND (?2 IS NULL OR t.id=?2) AND (?3 IS NULL OR t.project=?3)
                AND a.id IS NOT ?4 AND (?5 OR a.gone OR a.looks>a.kept))",
        )).bind(space).bind(task).bind(project).bind(source)
            .bind(again.flag)
            .execute(tx).await?;
    Ok(())
}

/// Include actions interrupted by a restart. In that case this runs while they still say running.
pub(crate) async fn attempted(
    tx: &mut SqliteConnection,
    space: &str,
    action: Option<&str>,
) -> Result<()> {
    sqlx::query(&format!(
        "{REQUIRE_LOOK}rollout IN (SELECT d.rollout FROM flag_deletes d
            JOIN artifact_actions x ON x.space=d.space AND x.id=d.action WHERE d.space=?1
            AND (d.action=?2 OR (?2 IS NULL AND x.state='running')))",
    ))
    .bind(space)
    .bind(action)
    .execute(tx)
    .await?;
    Ok(())
}

/// The same sources that interrupt the task must also hold back urgent
/// looks while they are unavailable. Absence answers the flag question.
macro_rules! interrupts {
    ($gone:literal) => {
        concat!(
            "((NOT ",
            $gone,
            " AND r.artifact=a.id) OR r.place=a.id OR a.contains IS NOT NULL
         OR a.kind IN (SELECT kind FROM deployment_kinds WHERE space=a.space))"
        )
    };
}
pub(crate) use interrupts;

/// An unavailable source interrupts each task that needs it, including
/// deployments for which no successful reading has ever been kept.
pub(crate) async fn unread(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    gone: bool,
) -> Result<()> {
    let tasks=sqlx::query_scalar::<_,String>(concat!(
        "SELECT DISTINCT l.task FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
         JOIN rollouts r ON r.space=l.space AND r.task=l.task
         WHERE l.space=?1 AND l.artifact=?2 AND l.ended IS NULL AND ", interrupts!("?3")
    )).bind(space).bind(id).bind(gone).fetch_all(&mut *tx).await?;
    for task in tasks {
        interrupt(
            tx,
            space,
            Some(&task),
            None,
            rule::Evidence::Unclear,
            Some(id),
        )
        .await?;
    }
    Ok(())
}

/// Only a continuous yes can keep an absence. The last *clear* answer
/// survives a failed look for news, but cannot supply that continuity.
pub(crate) async fn deployment(
    tx: &mut SqliteConnection,
    space: &str,
    place: &str,
    before: &SqliteRow,
    now: &[orchard_core::artifact::Contained],
) -> Result<()> {
    use rule::Evidence;
    let earlier = contained::of(before)?.unwrap_or_default();
    let old=before.try_get::<bool,_>("gone")? || before.try_get::<Option<&str>,_>("why")?.is_some()
        || sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM flag_sources WHERE space=? AND artifact=? AND after_look>=?)")
        .bind(space).bind(place).bind(before.try_get::<i64,_>("kept")?).fetch_one(&mut *tx).await?;
    let ends=sqlx::query(
        "SELECT DISTINCT r.task,e.rollout,e.merged,e.ran,l.deploy_after FROM rollouts r
        JOIN artifact_links l ON l.space=r.space AND l.task=r.task
        LEFT JOIN flag_ends e ON e.space=r.space AND e.rollout=r.id AND e.begun IS NOT NULL
        WHERE r.space=?1 AND l.artifact=?2 AND l.ended IS NULL AND (r.ended IS NULL OR e.rollout IS NOT NULL)"
    ).bind(space).bind(place).fetch_all(&mut *tx).await?;
    for end in ends {
        let task = end.try_get::<&str, _>("task")?;
        let commit = end.try_get::<Option<&str>, _>("merged")?;
        let old =
            old || end.try_get::<i64, _>("deploy_after")? >= before.try_get::<i64, _>("kept")?;
        let applies = |version: &str| commit.is_none_or(|m| m == version);
        let mut event = None;
        for answer in now.iter().filter(|a| applies(&a.version)) {
            let last = earlier.iter().find(|one| one.version == answer.version);
            let was = last.map(|one| one.is);
            if answer.is == Contains::Yes && commit.is_some() {
                let mut ran: Vec<String> = from_json(end.try_get("ran")?)?;
                if !ran.iter().any(|id| id == place) {
                    ran.push(place.to_owned());
                    sqlx::query("UPDATE flag_ends SET ran=? WHERE space=? AND rollout=?")
                        .bind(json(&ran))
                        .bind(space)
                        .bind(end.try_get::<&str, _>("rollout")?)
                        .execute(&mut *tx)
                        .await?;
                }
            }
            match answer.is {
                // A commit that has never been asked about has no earlier answer to lose.
                Contains::CannotTell
                    if (answer.asked || last.is_some()) && was != Some(Contains::CannotTell) =>
                {
                    event = Some(Evidence::Unclear);
                    break;
                }
                Contains::No if was != Some(Contains::No) => {
                    event = Some(Evidence::RolledBack);
                    break;
                }
                Contains::Yes if last.is_some_and(|last| last.last == Some(false)) => {
                    event = Some(Evidence::Deployed)
                }
                Contains::Yes if old || was != Some(Contains::Yes) => event = Some(Evidence::Live),
                _ => (),
            }
        }
        if earlier.iter().any(|a| {
            applies(&a.version)
                && a.is == Contains::Yes
                && !now.iter().any(|b| a.version == b.version)
        }) {
            event = Some(Evidence::Unclear);
        }
        if let Some(event) = event {
            interrupt(tx, space, Some(task), None, event, Some(place)).await?;
        }
    }
    Ok(())
}

pub(crate) async fn link_changed(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    id: &str,
    by_owner: bool,
) -> Result<()> {
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM artifacts a WHERE a.space=?1 AND a.id=?2
        AND (a.contains IS NOT NULL OR a.kind IN (SELECT kind FROM deployment_kinds WHERE space=?1)
        OR EXISTS(SELECT 1 FROM rollouts WHERE space=?1 AND task=?3 AND place=?2)))",
    )
    .bind(space)
    .bind(id)
    .bind(task)
    .fetch_one(&mut *tx)
    .await?
    {
        interrupt(
            tx,
            space,
            Some(task),
            None,
            rule::Evidence::PlacesChanged,
            None,
        )
        .await?;
        if by_owner {
            sqlx::query(ASK_FOR_FLAGS)
                .bind(space)
                .bind(task)
                .execute(tx)
                .await?;
        }
    }
    Ok(())
}

const MOST_READINGS: i64 = 100;

/// This is new in the flag. Whoever asks next about its end needs all that was there since the last time, or
/// a flag that was turned back and on again would look as if everyone had it all the time.
pub(crate) async fn was_read(
    tx: &mut SqliteConnection,
    (space, flag): (&str, &str),
    fields: &str,
) -> Result<()> {
    // Of too many nobody knows what they were, so the days begin again.
    sqlx::query(
        "UPDATE flag_ends SET since=iif(json_array_length(readings)<?4,since,NULL),
            readings=iif(json_array_length(readings)<?4,json_insert(readings,'$[#]',?3),'[]')
        WHERE space=?1 AND over IS NULL AND begun IS NULL AND since IS NOT NULL
        AND rollout IN (SELECT id FROM rollouts WHERE space=?1 AND artifact=?2)
        AND NOT EXISTS (SELECT 1 FROM json_each(readings) o WHERE o.value=?3)",
    )
    .bind(space)
    .bind(flag)
    .bind(fields)
    .bind(MOST_READINGS)
    .execute(tx)
    .await?;
    Ok(())
}

/// Its source does not have the flag any more. If it comes back, its days begin again.
pub(crate) async fn was_gone(
    tx: &mut SqliteConnection,
    (space, flag): (&str, &str),
    look: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE flag_ends SET since=NULL, readings='[]', gone_look=?3
        WHERE space=?1 AND over IS NULL
        AND rollout IN (SELECT id FROM rollouts WHERE space=?1 AND artifact=?2)",
    )
    .bind(space)
    .bind(flag)
    .bind(look)
    .execute(tx)
    .await?;
    Ok(())
}

/// For data from before there were ends. **A task that is done stays done,** and so does a dropped one:
/// nobody expects anything of it any more. Every other flag gets what its own newest design says, also if a
/// later one was only about other flags.
pub(crate) async fn from_before(tx: &mut SqliteConnection) -> Result<()> {
    let all: Vec<(String, String, String, Option<i64>)> = sqlx::query_as(
        "SELECT r.space, r.id, r.schedule, iif(r.ended='done' OR r.share>=100,r.since,NULL) FROM rollouts r
        JOIN plans p ON p.space=r.space AND p.task=r.task
        WHERE p.done IS NULL AND (r.ended IS NULL OR r.ended='done')
        AND r.publication=(SELECT max(n.publication) FROM rollouts n
            WHERE n.space=r.space AND n.task=r.task AND n.artifact=r.artifact)
        AND NOT EXISTS (SELECT 1 FROM drops d
            WHERE d.space=r.space AND d.task=r.task AND d.taken_up IS NULL)",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (space, rollout, schedule, since) in all {
        // Whoever cannot read it any more says nothing about its end.
        let wants = Schedule::read(&schedule)
            .is_ok_and(|schedule| matches!(schedule.clean_up, CleanUp::After(_)));
        if wants {
            sqlx::query("INSERT INTO flag_ends(space,rollout,since) VALUES (?,?,?)")
                .bind(space)
                .bind(rollout)
                .bind(since)
                .execute(&mut *tx)
                .await?;
        }
    }
    Ok(())
}

/// How far each task is with its flags, for the board.
pub(crate) async fn of_tasks(
    tx: &mut SqliteConnection,
    space: &str,
) -> Result<Vec<(String, Ends)>> {
    type Line = (String, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Line> = sqlx::query_as(
        "SELECT r.task, e.over, e.was, e.result FROM flag_ends e
        JOIN rollouts r ON r.space=e.space AND r.id=e.rollout
        WHERE e.space=? AND (r.ended IS NULL OR r.ended='done') AND e.over IS NOT 'replaced'
        ORDER BY r.task, e.begun, r.rowid",
    )
    .bind(space)
    .fetch_all(tx)
    .await?;
    let mut all: Vec<(String, Ends)> = vec![];
    for (task, over, was, result) in rows {
        if all.last().is_none_or(|(last, _)| *last != task) {
            let ends = Ends {
                clean_up: Owes::Over,
                was: None,
            };
            all.push((task, ends));
        }
        let (_, ends) = all.last_mut().expect("there is one now");
        if over.is_none() {
            ends.clean_up = Owes::Owed;
        }
        // The newest one that was begun comes last.
        ends.was = was.map(|was| (was, result)).or(ends.was.take());
    }
    Ok(all)
}

/// The source is the artifact (artifact type and external ID), shared by every task that uses it.
/// Compare look numbers, never the clock. A reply already on its way when the code
/// went live, the task came back or an attempt ended proves nothing about what followed.
macro_rules! evidence {
    () => {
        "a.kept AS flag_look, a.gone AS was_gone,
        (SELECT s.after_look FROM flag_sources s WHERE s.space=a.space AND s.artifact=a.id) AS after_restart,
        (SELECT s.share FROM flag_sources s WHERE s.space=a.space AND s.artifact=a.id AND s.look=a.kept) AS flag_share, a.why AS unread, a.read_at AS flag_read,
        (SELECT max(f.after_look) FROM rollouts o JOIN flag_ends f ON f.space=o.space AND f.rollout=o.id
            WHERE o.space=a.space AND o.artifact=a.id AND f.over IS NULL) AS last_change,
        (SELECT max(f.gone_look) FROM rollouts o JOIN flag_ends f ON f.space=o.space AND f.rollout=o.id
            WHERE o.space=a.space AND o.artifact=a.id AND f.over IS NULL) AS absence"
    };
}
pub(crate) use evidence;

#[derive(PartialEq)]
pub(crate) enum Observation<'a> {
    Present,
    Gone,
    AwaitingLook,
    Unknown(Option<&'a str>),
}

// This is what the source said, even if it is too old for a decision
// about the code or a rollout. Only a reason to keep the flag rests on it.
fn last_answer(row: &SqliteRow) -> Result<Observation<'_>> {
    let why: Option<&str> = row.try_get("unread")?;
    Ok(if row.try_get("was_gone")? {
        Observation::Gone
    } else if why.is_some() || row.try_get::<Option<i64>, _>("flag_read")?.is_none() {
        Observation::Unknown(why)
    } else {
        Observation::Present
    })
}

pub(crate) fn observation(row: &SqliteRow) -> Result<Observation<'_>> {
    let look: i64 = row.try_get("flag_look")?;
    let after: Option<i64> = row.try_get("last_change")?;
    let restart: Option<i64> = row.try_get("after_restart")?;
    let absent: Option<i64> = row.try_get("absence")?;
    let answer = last_answer(row)?;
    let gone = answer == Observation::Gone;
    if restart.is_some_and(|start| look <= start)
        || after.is_some_and(|change| look <= change || gone && absent != Some(look))
    {
        return Ok(Observation::AwaitingLook);
    }
    Ok(answer)
}

const COLUMNS: &str = concat!(
    "SELECT e.*, r.task, r.artifact, r.place, r.schedule, r.ended, r.newest,
        r.publication, a.theirs, a.version, a.fields, a.digest AS kind_digest, a.looks>a.kept AS pending, ",
    evidence!(),
    ",
        EXISTS (SELECT 1 FROM rollout_moves m JOIN rollouts o ON o.space=m.space AND o.id=m.rollout
            JOIN artifact_actions x ON x.space=m.space AND x.id=m.action
            WHERE o.space=r.space AND o.task=r.task AND o.artifact=r.artifact AND m.becomes>0
            AND m.seen_at IS NOT NULL AND x.state='did') AS opened_here
    FROM flag_ends e JOIN rollouts r ON r.space=e.space AND r.id=e.rollout
    JOIN artifacts a ON a.space=r.space AND a.id=r.artifact"
);

async fn row(tx: &mut SqliteConnection, space: &str, rollout: &str) -> Result<Option<SqliteRow>> {
    sqlx::query(&format!("{COLUMNS} WHERE e.space=? AND e.rollout=?"))
        .bind(space)
        .bind(rollout)
        .fetch_optional(tx)
        .await
}

impl EndLooked<'_> {
    /// Whether what is stored of this artifact is what the Host just read, if it had to read.
    fn is_fresh(&self, artifact: &str, kept: i64) -> bool {
        self.fresh
            .is_none_or(|looks| looks.get(artifact).is_some_and(|look| *look <= kept))
    }
}

fn flag_of(row: &SqliteRow, looked: &EndLooked<'_>) -> Result<Flag> {
    let fresh = looked.is_fresh(row.try_get("artifact")?, row.try_get("flag_look")?);
    let Some(way) = looked.way.filter(|_| fresh) else {
        return Ok(Flag::Unknown);
    };
    match observation(row)? {
        Observation::Gone => Ok(Flag::Gone),
        Observation::AwaitingLook | Observation::Unknown(_) => Ok(Flag::Unknown),
        Observation::Present => there(way, row.try_get("fields")?),
    }
}

fn there(way: Way<'_>, fields: &str) -> Result<Flag> {
    let fields = values(fields)?;
    let share = way.share.now(&fields);
    Ok(Flag::There {
        share,
        as_agreed: share.is_some() && way.is_as_agreed(&fields),
    })
}

/// Since when everyone has it, by everything that was read since somebody last asked.
fn since(row: &SqliteRow, way: Option<Way<'_>>, flag: Flag, now: i64) -> Result<Option<i64>> {
    let mut since: Option<i64> = row.try_get("since")?;
    if let Some(way) = way {
        let readings: Vec<String> = from_json(row.try_get("readings")?)?;
        for fields in &readings {
            // When exactly it was right again nobody needs to know, so that is now.
            since = since.filter(|_| there(way, fields).is_ok_and(Flag::everyone));
        }
    }
    Ok(rule::since(since, flag, now))
}

/// The change that takes a flag out of the code.
struct Out {
    /// Its commit once it is merged. Empty if nobody saw which.
    commit: Option<String>,
    /// Its accepted result.
    result: Option<String>,
    /// How often somebody said that this result is not merged.
    noes: i64,
    /// What the owner and the looks said until now is about this one.
    is_same: bool,
    /// The task has no accepted result now, or another one that is not merged. So somebody may have missed
    /// something, and nobody knows whether the code still asks for the flag.
    goes_on: bool,
}

impl Out {
    async fn read(tx: &mut SqliteConnection, row: &SqliteRow, board: &Board) -> Result<Self> {
        let (space, task): (&str, &str) = (row.try_get("space")?, row.try_get("task")?);
        let begun: Option<i64> = row.try_get("begun")?;
        let before = Self {
            commit: row.try_get("merged")?,
            result: row.try_get("result")?,
            noes: row.try_get("noes")?,
            is_same: true,
            goes_on: false,
        };
        if begun.is_none() {
            return Ok(before);
        }
        let known = board.find(task).ok_or(Error::RowNotFound)?;
        let words = (known.words(), known.also());
        let work = known.task(&words);
        let line = crate::lines::of_task(tx, space, task)
            .await?
            .pop()
            .ok_or(Error::RowNotFound)?;
        let merged = match (
            merged_on(tx, space, task, board, &line).await?.confirmed(),
            work.result,
        ) {
            // Steps that came back brought another result, and somebody said that this one is merged too.
            (Some(Merged::As(_, sent)), Some(now)) if now != sent && work.is_merged(now) => {
                Some(Merged::Elsewhere(now.to_owned()))
            }
            (merged, _) => merged,
        };
        let (commit, result) = match merged {
            Some(Merged::As(commit, sent)) => (Some(commit), Some(sent)),
            Some(Merged::Elsewhere(result)) if before.result.as_ref() != Some(&result) => {
                (Some(String::new()), Some(result))
            }
            // What was merged once stays so, also if the work goes on. But without a commit all of it rests on a
            // word, and whoever gave that can take it back.
            None if before.commit.as_deref() == Some("")
                && (before.result.as_ref()).is_some_and(|result| !work.is_merged(result)) =>
            {
                (None, None)
            }
            _ => (before.commit.clone(), before.result.clone()),
        };
        // A deployment cannot overrule the owner's no, even when the repository changes its mind.
        let commit = commit.filter(|_| {
            let then = Task {
                result: result.as_deref(),
                ..work
            };
            then.said(Point::Merged) != Reading::NotYet
        });
        let was = before.commit.as_deref().filter(|was| !was.is_empty());
        let is_same_commit = was.is_none_or(|was| commit.as_deref() == Some(was));
        let noes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM words WHERE space=? AND result=? AND point='merged' AND reached=0",
        )
        .bind(space)
        .bind(&result)
        .fetch_one(tx)
        .await?;
        Ok(Self {
            is_same: is_same_commit && before.result == result && before.noes == noes,
            goes_on: commit.is_some()
                && work.result.is_none_or(|now| result.as_deref() != Some(now)),
            commit,
            result,
            noes,
        })
    }

    fn said(&self, row: &SqliteRow) -> Result<bool> {
        Ok(self.is_same && row.try_get("is_live")?)
    }

    /// The places where this one ran at some time.
    fn ran(&self, row: &SqliteRow) -> Result<Vec<String>> {
        match self.is_same {
            true => from_json(row.try_get("ran")?),
            false => Ok(vec![]),
        }
    }
}

/// The change runs at each of these. If the owner confirmed none, `said` is whether they said so.
fn runs_at_all(places: &[EndPlace], said: bool) -> bool {
    places.iter().all(|place| place.runs == Runs::Yes)
        && (said || places.iter().any(|place| place.confirmed))
}

/// Where the change has to run: what the design names, and everything else of the task that can say
/// whether it contains one. **A place that the task got since counts as well,** also if only an agent said that
/// it is one, because the old code can run there.
async fn places(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    looked: &EndLooked<'_>,
    commit: Option<&str>,
    ran: &[String],
) -> Result<Vec<EndPlace>> {
    let (space, task): (&str, &str) = (row.try_get("space")?, row.try_get("task")?);
    let named: Option<&str> = row.try_get("place")?;
    let all = sqlx::query(
        "SELECT a.id, a.title, a.contains, a.gone, a.why, a.kept,
            EXISTS(SELECT 1 FROM flag_sources s WHERE s.space=a.space AND s.artifact=a.id
                AND s.after_look>=a.kept) OR l.deploy_after>=a.kept AS old, l.linked, l.confirmed FROM artifacts a JOIN (
            SELECT artifact, max(linked) AS linked, max(confirmed) AS confirmed, min(at) AS at,max(deploy_after) AS deploy_after FROM (
                SELECT artifact, 1 AS linked, confirmed, at,deploy_after FROM artifact_links
                    WHERE space=?1 AND task=?2 AND ended IS NULL AND artifact<>?3
                UNION ALL SELECT ?4, 0, 0, -1, 0 WHERE ?4 IS NOT NULL) GROUP BY artifact
        ) l ON l.artifact=a.id WHERE a.space=?1 AND (a.id=?4 OR a.contains IS NOT NULL OR a.kind IN (SELECT kind FROM deployment_kinds WHERE space=a.space)
            OR a.id IN (SELECT value FROM json_each(?5))) ORDER BY l.at, a.id",
    )
    .bind(space)
    .bind(task)
    .bind(row.try_get::<&str, _>("artifact")?)
    .bind(named)
    .bind(json(&looked.places))
    .fetch_all(tx)
    .await?;
    let read = |one: &SqliteRow| {
        let id: String = one.try_get("id")?;
        let unread = one.try_get("gone")? || one.try_get::<Option<&str>, _>("why")?.is_some();
        let answers = contained::of(one)?.unwrap_or_default().into_iter();
        let answer = answers.filter(|answer| Some(&*answer.version) == commit);
        let answer = answer
            .map(|answer| match unread {
                true => answer.unread(),
                false => answer,
            })
            .next();
        let linked: bool = one.try_get("linked")?;
        let unasked = linked
            && one.try_get::<Option<&str>, _>("contains")?.is_some()
            && !unread
            && !one.try_get::<bool, _>("old")?
            && answer.as_ref().is_none_or(|a| !a.asked && a.last.is_none());
        let unknown = |why: &str| (Runs::CannotTell, why.to_owned());
        let (runs, says) = match answer {
            _ if !linked => unknown("It is not linked to this task any more."),
            _ if one.try_get("old")? || !looked.is_fresh(&id, one.try_get("kept")?) => {
                unknown("Nobody could look there now.")
            }
            None => unknown("Orchard has not asked about it yet."),
            Some(answer) => match answer.is {
                Contains::Yes => (Runs::Yes, answer.says),
                Contains::No => {
                    let before = ran.contains(&id);
                    (Runs::No { before }, answer.says)
                }
                Contains::CannotTell => (Runs::CannotTell, answer.says),
            },
        };
        Ok(EndPlace {
            title: one.try_get("title")?,
            id,
            runs,
            says,
            confirmed: one.try_get("confirmed")?,
            linked,
            unasked,
        })
    };
    all.iter().map(read).collect()
}

/// Another task that has the same flag, by its newest right to it.
struct OtherTask {
    /// Or the link, if that is all there is.
    rollout: String,
    title: String,
    is: Other,
}

/// The newest right of each task to a flag that is not over there.
const WITH_FLAG: &str = "FROM rollouts r JOIN tasks t ON t.space=r.space AND t.id=r.task
    LEFT JOIN flag_ends e ON e.space=r.space AND e.rollout=r.id
    WHERE r.space=?1 AND (?2 IS NULL OR r.artifact=?2) AND r.ended IS NOT 'over' AND e.over IS NOT 'gone'
        AND r.rowid=(SELECT max(n.rowid) FROM rollouts n
            WHERE n.space=r.space AND n.artifact=r.artifact AND n.task=r.task)";

async fn others(
    tx: &mut SqliteConnection,
    space: &str,
    (task, flag): (&str, &str),
    looked: &EndLooked<'_>,
) -> Result<Vec<OtherTask>> {
    let rows = sqlx::query(&format!(
        "SELECT r.id, t.title, r.ended IS NULL AS opens, e.over IS NOT NULL AS kept,
            e.rollout IS NOT NULL AND coalesce(r.ended,'done')='done' AS has_end,
            EXISTS (SELECT 1 FROM drops d WHERE d.space=r.space AND d.task=r.task
                AND d.taken_up IS NULL) OR EXISTS (SELECT 1 FROM archived_projects j
                WHERE j.space=t.space AND j.project=t.project) AS is_away
        {WITH_FLAG} AND r.task<>?3 ORDER BY r.rowid"
    ))
    .bind(space)
    .bind(flag)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = vec![];
    for one in rows {
        let rollout: String = one.try_get("id")?;
        let has_end: bool = one.try_get("has_end")?;
        // Also where the owner kept the flag after its code was gone.
        if has_end && is_out(tx, space, &rollout, looked).await? {
            continue;
        }
        let goes = one.try_get("opens")? || has_end && !one.try_get::<bool, _>("kept")?;
        all.push(OtherTask {
            rollout,
            title: one.try_get("title")?,
            is: match goes && !one.try_get::<bool, _>("is_away")? {
                true => Other::Goes,
                false => Other::Stays,
            },
        });
    }
    // Its design can still ask for a schedule, or its code asks for the flag without one. The word of an agent
    // is enough, because this only holds the flag. Also one that was dropped: its right is over then, and what
    // was merged before is still there.
    let linked: Vec<(String, String)> = sqlx::query_as(
        "SELECT l.id, t.title FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
        WHERE l.space=?1 AND l.artifact=?2 AND l.task<>?3 AND l.ended IS NULL
        AND NOT EXISTS (SELECT 1 FROM rollouts r WHERE r.space=l.space AND r.artifact=l.artifact
            AND r.task=l.task AND r.ended IS NOT 'over' AND r.rowid=(SELECT max(n.rowid) FROM rollouts n
                WHERE n.space=r.space AND n.artifact=r.artifact AND n.task=r.task))
        ORDER BY l.at, l.id",
    )
    .bind(space)
    .bind(flag)
    .bind(task)
    .fetch_all(tx)
    .await?;
    all.extend(linked.into_iter().map(|(rollout, title)| OtherTask {
        rollout,
        title,
        is: Other::Linked,
    }));
    Ok(all)
}

/// The change that takes the flag out of the code of this one runs everywhere, **by what is known now.** Nobody
/// can have asked about its end since.
async fn is_out(
    tx: &mut SqliteConnection,
    space: &str,
    rollout: &str,
    looked: &EndLooked<'_>,
) -> Result<bool> {
    let board = Board::read(tx, space).await?;
    Ok(running(tx, space, rollout, &board, looked).await? == Some(true))
}

/// A missing place or an unreadable answer is neither a rollback nor proof that it runs.
pub(crate) async fn deployment_now(
    tx: &mut SqliteConnection,
    space: &str,
    rollout: &str,
    board: &Board,
) -> Result<Option<bool>> {
    running(
        tx,
        space,
        rollout,
        board,
        &EndLooked {
            way: None,
            deletes: None,
            reads: ReadsIn::Nowhere,
            places: &[],
            names: None,
            fresh: None,
        },
    )
    .await
}

async fn running(
    tx: &mut SqliteConnection,
    space: &str,
    rollout: &str,
    board: &Board,
    looked: &EndLooked<'_>,
) -> Result<Option<bool>> {
    let Some(row) = row(tx, space, rollout).await? else {
        return Ok(Some(false));
    };
    let out = Out::read(tx, &row, board).await?;
    let places = match out.commit.as_deref() {
        _ if out.goes_on => return Ok(Some(false)),
        None => return Ok(Some(false)),
        Some("") => vec![],
        commit => places(tx, &row, looked, commit, &out.ran(&row)?).await?,
    };
    Ok(if runs_at_all(&places, out.said(&row)?) {
        Some(true)
    } else if places
        .iter()
        .any(|place| matches!(place.runs, Runs::No { .. }) || place.unasked)
    {
        Some(false)
    } else {
        None
    })
}

/// The last try to delete this flag and the rollout that it was for, but for the one that is just being
/// asked about.
async fn tried(
    tx: &mut SqliteConnection,
    space: &str,
    flag: &str,
    but: Option<&str>,
) -> Result<Option<(String, TriedToDelete)>> {
    // How long its program took comes from the clock of the actions, which a demo does not turn.
    type Line = (String, String, String, Option<String>, i64);
    let last: Option<Line> = sqlx::query_as(
        "SELECT d.rollout, x.id, x.state, x.says, d.at+max(0,coalesce(x.ended_at-x.decided_at,0))
        FROM flag_deletes d JOIN artifact_actions x ON x.space=d.space AND x.id=d.action
        WHERE d.space=? AND x.artifact=? AND x.id IS NOT ? ORDER BY d.rowid DESC LIMIT 1",
    )
    .bind(space)
    .bind(flag)
    .bind(but)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((rollout, action, state, says, at)) = last else {
        return Ok(None);
    };
    let confirmed_by =
        sqlx::query_scalar("SELECT owner FROM commands WHERE space=? AND about=? AND what=?")
            .bind(space)
            .bind(&action)
            .bind(json(&("settle action", &action, true)))
            .fetch_optional(tx)
            .await?;
    {
        let ended = match &*state {
            "running" => Ended::Running,
            "did" => Ended::Did,
            "unsure" => Ended::Unsure,
            _ => Ended::Refused,
        };
        let tried = TriedToDelete {
            confirmed_by,
            action,
            ended,
            says,
            at,
        };
        Ok(Some((rollout, tried)))
    }
}

fn word(next: Next) -> &'static str {
    match next {
        Next::Over => "over",
        Next::Stands(why) => match why {
            Why::Waits(_) => "waits",
            Why::Busy => "busy",
            Why::NewerDesign => "newer_design",
            Why::Leaves => "leaves",
            Why::NotLive(_) => "not_live",
            Why::TakenBack(_) => "taken_back",
            Why::CannotTellLive(_) => "cannot_tell_live",
            Why::OtherTask(_) => "waits_for_task",
            Why::StillRead(_) => "still_read",
            Why::ReadsUnknown => "reads_unknown",
            Why::FlagUnknown => "flag_unknown",
            Why::LinkEnded => "link_ended",
            Why::Deleting => "deleting",
            Why::Shows => "shows",
        },
        Next::Asks(ask) => match ask {
            Ask::TakeOut => "take_out",
            Ask::TakeOutGone => "take_out_gone",
            Ask::TurnedBack(_) => "turned_back",
            Ask::IsLive => "is_live",
            Ask::OtherTask(_) => "other_task",
            Ask::LinkedTask(_) => "linked_task",
            Ask::Delete => "delete",
            Ask::DeleteThere => "delete_there",
        },
    }
}

/// The phase that builds, with what goes back to it: its accepted result, and everything after it. An
/// agent at work there or a question that is open holds that up.
struct Work {
    found: Proposal,
    later: Vec<Later>,
    result: String,
    shown: String,
    is_free: bool,
}

async fn work(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<Option<Work>> {
    let result: Option<String> = sqlx::query_scalar(
        "SELECT r.id FROM phases p JOIN results r ON r.space=p.space AND r.phase=p.id
            AND r.decision='accepted' AND r.superseded=0
        WHERE p.space=? AND p.task=? AND p.read_only=0 AND p.review=0
            AND p.line=(SELECT id FROM lines WHERE space=p.space AND task=p.task AND out_by IS NULL
                ORDER BY number DESC LIMIT 1)
            AND NOT EXISTS (SELECT 1 FROM steps_off o WHERE o.space=p.space AND o.phase=p.id)
        ORDER BY p.position LIMIT 1",
    )
    .bind(space)
    .bind(task)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(result) = result else {
        return Ok(None);
    };
    let Some(found) = Proposal::read(tx, space, &result).await? else {
        return Ok(None);
    };
    let later = later(tx, space, &found.phase).await?;
    let open = open_later(tx, space, &found.phase).await?;
    let is_free = later.iter().all(|(_, active, ..)| !active);
    let shown = json(&(&result, found.facts.publication, &later, &open));
    Ok(Some(Work {
        found,
        later,
        result,
        shown,
        is_free,
    }))
}

/// How it stands now. It changes nothing but what a look can say, see [`keep`]. `but` is a try that is
/// left out, because it asks for itself.
async fn state(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    looked: &EndLooked<'_>,
    but: Option<&str>,
    now: i64,
) -> Result<State> {
    let (space, rollout): (&str, &str) = (row.try_get("space")?, row.try_get("rollout")?);
    let (task, flag_id): (String, String) = (row.try_get("task")?, row.try_get("artifact")?);
    let schedule: &str = row.try_get("schedule")?;
    let schedule = Schedule::read(schedule)
        .map_err(|why| Error::Decode(format!("a schedule cannot be read: {why}").into()))?;
    let CleanUp::After(days) = schedule.clean_up else {
        return Err(Error::Decode("a flag that stays has no end".into()));
    };
    let flag = flag_of(row, looked)?;
    let since = since(row, looked.way, flag, now)?;
    let begun: Option<i64> = row.try_get("begun")?;
    let board = Board::read(tx, space).await?;
    let known = board.find(&task).ok_or(Error::RowNotFound)?;
    let words = (known.words(), known.also());
    let work_now = known.task(&words);
    let out = Out::read(tx, row, &board).await?;
    let code = match (begun, &out.commit) {
        (None, _) => {
            // Another flag that still opens waits for the change that is merged now.
            let opens: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM rollouts
                    WHERE space=? AND task=? AND ended IS NULL)",
            )
            .bind(space)
            .bind(&task)
            .fetch_one(&mut *tx)
            .await?;
            match !opens && work_now.stands(Point::Merged) {
                true => Code::Names,
                false => Code::Busy,
            }
        }
        (Some(_), Some(_)) if !out.goes_on => Code::Merged,
        (Some(_), _) => Code::Leaves,
    };
    let work = match code {
        Code::Names => work(tx, space, &task).await?,
        _ => None,
    };
    let code = match code {
        Code::Names if work.as_ref().is_none_or(|work| !work.is_free) => Code::Busy,
        code => code,
    };
    let ran = out.ran(row)?;
    // Of a merge that nobody saw no place can be asked.
    let places = match out.commit.as_deref() {
        Some("") => vec![],
        commit => places(tx, row, looked, commit, &ran).await?,
    };
    let fields = values(row.try_get("fields")?)?;
    let reads = match looked.reads {
        ReadsIn::Nowhere => Reads::NobodyCounts,
        ReadsIn::Field(field) => match fields.get(field) {
            Some(Value::Number(times)) if matches!(flag, Flag::There { .. }) => {
                Reads::Times(*times)
            }
            _ => Reads::Unknown,
        },
    };
    let opened_here: bool = row.try_get("opened_here")?;
    let tried = tried(tx, space, &flag_id, but).await?;
    let others = others(tx, space, (&task, &flag_id), looked).await?;
    let newer_design: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM revisions v WHERE v.space=?1 AND v.task=?2 AND v.number>(
            SELECT max(p.revision) FROM publications p WHERE p.space=?1 AND p.task=?2))",
    )
    .bind(space)
    .bind(&task)
    .fetch_one(&mut *tx)
    .await?;
    let runs: Vec<_> = places.iter().map(|place| place.runs).collect();
    let said = out.said(row)?;
    let runs_everywhere = code == Code::Merged && runs_at_all(&places, said);
    let missing_place = code==Code::Merged && !runs_everywhere && places.iter().all(|p|!p.linked)
        && (!places.is_empty() || !ran.is_empty() || sqlx::query_scalar::<_,bool>(
            "SELECT EXISTS(SELECT 1 FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
              WHERE l.space=? AND l.task=? AND l.ended IS NOT NULL AND (a.contains IS NOT NULL OR a.kind IN (SELECT kind FROM deployment_kinds WHERE space=a.space)))"
        ).bind(space).bind(&task).fetch_one(&mut *tx).await?);
    let uses: Vec<_> = others.iter().map(|other| other.is).collect();
    // The place that the design names counts only while the task has it. Nothing else can stand in.
    let mut linked = vec![&*flag_id];
    let named: Option<&str> = row.try_get("place")?;
    linked.extend(named.filter(|_| code == Code::Merged));
    let next = rule::next(&Now {
        now,
        flag,
        since,
        days,
        link_ended: !are_linked(tx, space, &task, &linked).await?,
        newer_design,
        code,
        places: &runs,
        confirmed: places.iter().any(|place| place.confirmed),
        said,
        reads,
        others: &uses,
        can: match (opened_here, looked.deletes) {
            (false, _) => Can::NotOpenedHere,
            (true, None) => Can::NoWay,
            (true, Some(_)) => Can::Delete,
        },
        tried: tried.as_ref().map(|(_, tried)| Tried {
            ended: tried.ended,
            at: tried.at,
        }),
    });
    // What was away and came back waits for a new tap, also if all else is as it was.
    let away: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM drops WHERE space=t.space AND task=t.id),
            (SELECT count(*) FROM archives r JOIN pauses p ON p.number=r.pause
                WHERE p.space=t.space AND p.project=t.project)
        FROM tasks t WHERE t.space=? AND t.id=?",
    )
    .bind(space)
    .bind(&task)
    .fetch_one(&mut *tx)
    .await?;
    let names = match looked.names {
        Some(names) => names.map(<[String]>::to_vec),
        None => row
            .try_get::<Option<&str>, _>("names")?
            .map(from_json)
            .transpose()?,
    };
    let version: String = row.try_get("version")?;
    let share = match flag {
        Flag::There { share, .. } => share,
        Flag::Unknown | Flag::Gone => None,
    };
    let answered = match (last_answer(row)?, looked.way) {
        (Observation::Gone, _) => Flag::Gone,
        (Observation::Present, Some(way)) => there(way, row.try_get("fields")?)?,
        _ => Flag::Unknown,
    };
    let links: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM artifact_links WHERE space=? AND artifact=? AND ended IS NULL ORDER BY id",
    )
    .bind(space)
    .bind(&flag_id)
    .fetch_all(&mut *tx)
    .await?;
    let sites: Vec<_> = places.iter().filter(|p| p.linked).map(|p| &p.id).collect();
    let keep_shown = json(&(
        "keep",
        rollout,
        &flag_id,
        row.try_get::<&str, _>("theirs")?,
        &version,
        format!("{answered:?}"),
        away,
        links,
        sites,
        &names,
    ));
    // Everything that a tap rests on. A time that only goes by is none of it.
    let uses = others.iter();
    let uses = uses.map(|one| (&one.rollout, &one.title, format!("{:?}", one.is)));
    let rests = json(&(
        (rollout, word(next), &version, format!("{flag:?}"), away),
        (&out.commit, &out.result, out.noes),
        (places_shown(&places), format!("{reads:?}")),
        (&names, looked.deletes, opened_here),
        uses.collect::<Vec<_>>(),
        work.as_ref().map(|work| &work.shown),
    ));
    let tries = tried.as_ref();
    let tries = tries.map(|(_, tried)| (&tried.action, format!("{:?}", tried.ended)));
    let shown = json(&(&rests, tries));
    // What came of another task's try long ago says nothing here.
    let waits = matches!(next, Next::Stands(Why::Deleting | Why::Shows));
    let tried = tried.filter(|(of, _)| waits || of == rollout);
    let digest = row.try_get("kind_digest")?;
    Ok(State {
        task,
        flag: flag_id,
        theirs: row.try_get("theirs")?,
        version,
        next,
        rests,
        view: EndView {
            over: None,
            why: None,
            next: Some(next),
            begun,
            merged: out.commit.clone().filter(|_| !out.goes_on),
            places,
            reads,
            others: others.into_iter().map(|other| other.title).collect(),
            is_gone: flag == Flag::Gone,
            runs_everywhere,
            missing_place,
            awaiting_look: observation(row)? == Observation::AwaitingLook,
            names,
            opened_here,
            share,
            tried: tried.map(|(_, tried)| tried),
            may_keep: next.may_keep(code),
            keep_shown,
            shown,
        },
        expects: looked.way.map(|way| way.expects(digest)),
        out,
        now: flag,
        is_read: looked.way.is_some(),
        since,
    })
}

fn places_shown(places: &[EndPlace]) -> Vec<(&str, String, bool)> {
    let all = places.iter();
    all.map(|place| (&*place.id, format!("{:?}", place.runs), place.confirmed))
        .collect()
}

/// Keeps what this look says. Says whether anything of it is new.
async fn keep(tx: &mut SqliteConnection, row: &SqliteRow, state: &State, now: i64) -> Result<bool> {
    let (space, rollout): (&str, &str) = (row.try_get("space")?, row.try_get("rollout")?);
    let mut ran = state.out.ran(row)?;
    for place in state.view.places.iter().filter(|one| one.runs == Runs::Yes) {
        if !ran.contains(&place.id) {
            ran.push(place.id.clone());
        }
    }
    let over = (state.next == Next::Over).then_some("gone");
    let kept = sqlx::query(
        "UPDATE flag_ends SET since=?3, merged=?4, result=?5, ran=?6, names=?7, shown=?8, over=?9,
            over_at=iif(?9 IS NULL,NULL,?10), is_live=iif(?11,is_live,0),
            readings=iif(?12,'[]',readings), noes=?13
        WHERE space=?1 AND rollout=?2 AND (since IS NOT ?3 OR merged IS NOT ?4 OR result IS NOT ?5
            OR ran<>?6 OR names IS NOT ?7 OR shown<>?8 OR over IS NOT ?9
            OR ?12 AND readings<>'[]' OR noes<>?13)",
    )
    .bind(space)
    .bind(rollout)
    .bind(state.since)
    .bind(&state.out.commit)
    .bind(&state.out.result)
    .bind(json(&ran))
    .bind(state.view.names.as_ref().map(json))
    .bind(&state.view.shown)
    .bind(over)
    .bind(now)
    .bind(state.out.is_same)
    .bind(state.is_read)
    .bind(state.out.noes)
    .execute(&mut *tx)
    .await?;
    // The flag of an ended rollout is still read for whoever waits for everyone to have it.
    let mut is_new = kept.rows_affected() > 0;
    if let Flag::There { share, as_agreed } = state.now {
        let seen = sqlx::query(
            "UPDATE rollouts SET seen=?3, as_agreed=?4, seen_look=?5, expects=?6 WHERE space=?1 AND id=?2
                AND (seen IS NOT ?3 OR as_agreed<>?4 OR seen_look IS NOT ?5 OR expects IS NOT ?6)",
        )
        .bind(space)
        .bind(rollout)
        .bind(share)
        .bind(as_agreed)
        .bind(row.try_get::<i64,_>("flag_look")?)
        .bind(&state.expects)
        .execute(&mut *tx)
        .await?;
        is_new |= seen.rows_affected() > 0;
    }
    if is_new {
        // In the same step, because nobody looks at one that is over again.
        report_flags(tx, space, rollout).await?;
    }
    if over.is_some() {
        settle(tx, space, &[&state.task], New::default()).await?;
    }
    Ok(is_new)
}

impl Store {
    /// The Host supplies the artifact types once for both the watcher and handout. A missing
    /// artifact type cannot prove that the old code stopped running there.
    pub async fn deployment_kinds(&self, space: &str, kinds: &[String]) -> Result<()> {
        if kinds.is_empty() {
            return Ok(());
        }
        let kinds = json(&kinds);
        let new = "SELECT value FROM json_each(?2) EXCEPT SELECT kind FROM deployment_kinds WHERE space=?1";
        if !sqlx::query_scalar::<_, bool>(&format!("SELECT EXISTS({new})"))
            .bind(space)
            .bind(&kinds)
            .fetch_one(&self.0)
            .await?
        {
            return Ok(());
        }
        let mut tx = self.write().await?;
        let tasks=sqlx::query_scalar::<_,String>(&format!(
            "SELECT DISTINCT l.task FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
             WHERE l.space=?1 AND l.ended IS NULL AND a.kind IN ({new}) AND a.contains IS NULL"
        )).bind(space).bind(&kinds).fetch_all(&mut *tx).await?;
        sqlx::query(
            "INSERT OR IGNORE INTO deployment_kinds(space,kind) SELECT ?1,value FROM json_each(?2)",
        )
        .bind(space)
        .bind(kinds)
        .execute(&mut *tx)
        .await?;
        for task in tasks {
            interrupt(
                &mut tx,
                space,
                Some(&task),
                None,
                rule::Evidence::PlacesChanged,
                None,
            )
            .await?;
        }
        tx.commit().await
    }

    /// How the end of this flag stands by the last looks. `None` if its design wants none.
    pub async fn flag_end(
        &self,
        space: &str,
        rollout: &str,
        looked: EndLooked<'_>,
        now: i64,
    ) -> Result<Option<EndView>> {
        let mut tx = self.0.begin().await?;
        let Some(row) = row(&mut tx, space, rollout).await? else {
            return Ok(None);
        };
        let over: Option<&str> = row.try_get("over")?;
        let is_there = row.try_get::<Option<&str>, _>("ended")? == Some("done");
        if over.is_none() && is_there {
            return Ok(Some(state(&mut tx, &row, &looked, None, now).await?.view));
        }
        let over = match over {
            None => None,
            Some(name) => {
                let known = OVER.iter().find(|(_, its)| *its == name);
                let other = || Error::Decode(format!("no flag ends as {name}").into());
                let (over, _) = known.ok_or_else(other)?;
                Some((*over, row.try_get("over_at")?, row.try_get("over_by")?))
            }
        };
        let names: Option<&str> = row.try_get("names")?;
        Ok(Some(EndView {
            over: over.clone(),
            why: row.try_get("why")?,
            next: None,
            begun: row.try_get("begun")?,
            merged: row.try_get("merged")?,
            places: vec![],
            reads: Reads::Unknown,
            others: vec![],
            is_gone: false,
            runs_everywhere: matches!(over, Some((FlagOver::Gone, ..))),
            missing_place: false,
            awaiting_look: observation(&row)? == Observation::AwaitingLook,
            names: names.map(from_json).transpose()?,
            opened_here: row.try_get("opened_here")?,
            share: None,
            tried: tried(&mut tx, space, row.try_get("artifact")?, None)
                .await?
                .filter(|(of, _)| of == rollout)
                .map(|(_, tried)| tried),
            may_keep: false,
            keep_shown: String::new(),
            shown: String::new(),
        }))
    }

    /// The tasks that take this flag out of their code or did so, if anybody still has to know whether
    /// that runs. The Host looks at the places of these, also of one that lost its link to the flag.
    pub async fn who_takes_out(&self, space: &str, flag: &str) -> Result<Vec<String>> {
        sqlx::query_scalar(&format!(
            "SELECT r.task {WITH_FLAG} AND e.rollout IS NOT NULL ORDER BY r.rowid"
        ))
        .bind(space)
        .bind(flag)
        .fetch_all(&self.0)
        .await
    }

    /// The commits needed at this place by the end of this flag, including other tasks
    /// sharing it. A regular look serves every flag that is still waiting.
    pub async fn changes_at_end(
        &self,
        space: &str,
        place: &str,
        flag: Option<&str>,
    ) -> Result<Vec<String>> {
        let mut tx = self.0.begin().await?;
        let ids: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT r.id {WITH_FLAG} AND e.begun IS NOT NULL AND r.ended='done'
                AND EXISTS (SELECT 1 FROM artifact_links l WHERE l.space=r.space AND l.task=r.task
                    AND l.artifact=?3 AND l.ended IS NULL)
                AND EXISTS (SELECT 1 FROM rollouts w JOIN flag_ends f ON w.space=f.space AND w.id=f.rollout
                    WHERE w.space=r.space AND w.artifact=r.artifact AND w.ended='done' AND f.over IS NULL)
                ORDER BY r.rowid"
        ))
        .bind(space)
        .bind(flag)
        .bind(place)
        .fetch_all(&mut *tx)
        .await?;
        let mut commits = vec![];
        if !ids.is_empty() {
            let board = Board::read(&mut tx, space).await?;
            for id in ids {
                let row = row(&mut tx, space, &id).await?.ok_or(Error::RowNotFound)?;
                let out = Out::read(&mut tx, &row, &board).await?;
                if !out.goes_on
                    && let Some(commit) = out.commit
                    && !commit.is_empty()
                    && !commits.contains(&commit)
                {
                    commits.push(commit);
                }
            }
        }
        Ok(commits)
    }

    /// The rollouts whose flags still have to go, the oldest first, with the project of each.
    pub async fn open_flag_ends(&self, space: &str) -> Result<Vec<(String, String)>> {
        sqlx::query_as(
            "SELECT r.id, t.project FROM flag_ends e JOIN rollouts r ON r.space=e.space AND r.id=e.rollout
            JOIN tasks t ON t.space=r.space AND t.id=r.task
            WHERE e.space=? AND e.over IS NULL AND r.ended='done'
            AND NOT EXISTS (SELECT 1 FROM drops d
                WHERE d.space=r.space AND d.task=r.task AND d.taken_up IS NULL)
            AND NOT EXISTS (SELECT 1 FROM archived_projects j
                WHERE j.space=t.space AND j.project=t.project)
            ORDER BY r.rowid",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await
    }

    /// Keeps what the last looks say about it, such as that the change is merged or that the flag is gone.
    /// Says whether anything is new. **It sends nothing.**
    pub async fn watch_flag_end(
        &self,
        space: &str,
        rollout: &str,
        looked: EndLooked<'_>,
        now: i64,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let Some(row) = open(&mut tx, space, rollout).await? else {
            return Ok(false);
        };
        let state = state(&mut tx, &row, &looked, None, now).await?;
        let is_new = keep(&mut tx, &row, &state, now).await?;
        tx.commit().await?;
        Ok(is_new)
    }

    /// The owner taps at exactly what the page showed. `looked` was read for this tap, and whatever is
    /// another now than on screen refuses it. [`EndTap::Delete`] is saved as running, and only then its
    /// program may start.
    pub async fn tap_flag_end(
        &self,
        tap: Tap<'_>,
        (rollout, shown): (&str, &str),
        wants: EndTap<'_>,
        looked: EndLooked<'_>,
        now: i64,
    ) -> Result<Tapped<Option<DeleteNow>>> {
        let space = tap.space;
        let (does, why) = match wants {
            EndTap::TakeOut(_) => ("take out", ""),
            EndTap::Keep(why) => ("keep", why.trim()),
            EndTap::IsLive => ("is live", ""),
            EndTap::Delete(_) => ("delete", ""),
        };
        let what = json(&("flag end", rollout, does, why, shown));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let Some(row) = open(&mut tx, space, rollout).await? else {
            return Ok(Refusal::Outdated.into());
        };
        let task: &str = row.try_get("task")?;
        let touches = match wants {
            EndTap::TakeOut(_) => Touches::Task(task),
            // It is no work of the task, so a complete initiative does not hold it up.
            _ => Touches::Around(task),
        };
        if let Some(refusal) = touches.refused(&mut tx, space).await? {
            return Ok(refusal.into());
        }
        let is_dropped: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM drops WHERE space=? AND task=? AND taken_up IS NULL)",
        )
        .bind(space)
        .bind(task)
        .fetch_one(&mut *tx)
        .await?;
        if is_dropped {
            return Ok(Refusal::Dropped.into());
        }
        let state = state(&mut tx, &row, &looked, None, now).await?;
        keep(&mut tx, &row, &state, now).await?;
        let may = match wants {
            EndTap::TakeOut(_) => matches!(state.next, Next::Asks(Ask::TakeOut | Ask::TakeOutGone)),
            EndTap::Keep(_) => state.view.may_keep,
            EndTap::IsLive => state.next == Next::Asks(Ask::IsLive),
            EndTap::Delete(_) => state.next == Next::Asks(Ask::Delete),
        };
        let expected = match wants {
            EndTap::Keep(_) => &state.view.keep_shown,
            _ => &state.view.shown,
        };
        if !may || expected != shown {
            // What this look found stays, so the page shows it.
            tx.commit().await?;
            return Ok(Refusal::Outdated.into());
        }
        let mut deletes = None;
        match wants {
            EndTap::TakeOut(note) => {
                let Some(work) = work(&mut tx, space, task).await? else {
                    return Ok(Refusal::Outdated.into());
                };
                let was: Option<String> = {
                    let board = Board::read(&mut tx, space).await?;
                    let known = board.find(task).ok_or(Error::RowNotFound)?;
                    known.counted().map(str::to_owned)
                };
                // What the owner had left out comes back with this, and as with [`Store::reopen`] nobody of it
                // goes on by itself.
                let Some(line) = crate::lines::of_result(&mut tx, space, &work.result).await?
                else {
                    return Ok(Refusal::Outdated.into());
                };
                let left = left_out(&mut tx, space, &line).await?.map(|left| left.id);
                back_to_earlier(&mut tx, space, task, &work.result, left.as_deref()).await?;
                // First, so that the points of the task go on reading what they read before.
                sqlx::query(
                    "UPDATE flag_ends SET begun=?, begun_by=?, was=? WHERE space=? AND rollout=?",
                )
                .bind(now)
                .bind(tap.owner)
                .bind(was.as_ref().unwrap_or(&work.result))
                .bind(space)
                .bind(rollout)
                .execute(&mut *tx)
                .await?;
                work.found
                    .take_back(&mut tx, tap, &work.later, (note, &work.result))
                    .await?;
            }
            EndTap::Keep(_) => {
                if why.is_empty() {
                    return Ok(Refusal::NoteNeeded.into());
                }
                sqlx::query(
                    "UPDATE flag_ends SET over='kept', over_at=?, over_by=?, why=?
                    WHERE space=? AND rollout=?",
                )
                .bind(now)
                .bind(tap.owner)
                .bind(why)
                .bind(space)
                .bind(rollout)
                .execute(&mut *tx)
                .await?;
                settle(&mut tx, space, &[task], New::default()).await?;
            }
            EndTap::IsLive => {
                sqlx::query("UPDATE flag_ends SET is_live=1 WHERE space=? AND rollout=?")
                    .bind(space)
                    .bind(rollout)
                    .execute(&mut *tx)
                    .await?;
            }
            EndTap::Delete(new) => match delete(&mut tx, tap, rollout, &state, new, now).await? {
                Ok(started) => deletes = Some(started),
                Err(refusal) => return Ok(refusal.into()),
            },
        }
        // Taking the code out changes no flag. Only an old absence could end the task without another tap.
        if matches!(wants, EndTap::IsLive)
            || matches!(wants, EndTap::TakeOut(_))
                && (state.now == Flag::Gone || row.try_get::<bool, _>("pending")?)
        {
            sqlx::query(
                "UPDATE flag_ends SET after_look=(SELECT looks FROM artifacts
                WHERE space=?1 AND id=?3) WHERE space=?1 AND rollout=?2",
            )
            .bind(space)
            .bind(rollout)
            .bind(&state.flag)
            .execute(&mut *tx)
            .await?;
        }
        let project = project_of(&mut tx, space, task).await?;
        let about = deletes.as_ref().map_or(rollout, |one| &*one.action);
        tap.record(&mut tx, &what, about, project.as_deref())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(deletes))
    }
}

impl Store {
    /// Whether this tap can still delete the flag, for the moment before its program sends anything. Until
    /// here the Host asked for a token and read files, and meanwhile a look, a rule or another tap can have
    /// changed what the owner read. **So everything it rests on is compared once more,** by the last looks.
    /// The Host has the turn of the flag since the tap, so nothing else looked or acted there. `acts_at` is
    /// from the clock of the actions.
    pub async fn may_still_delete(
        &self,
        space: &str,
        started: &DeleteNow,
        looked: EndLooked<'_>,
        (now, acts_at): (i64, i64),
    ) -> Result<bool> {
        self.before_request(async |tx| {
            let rollout: Option<String> = sqlx::query_scalar(
                "SELECT d.rollout FROM flag_deletes d
                JOIN artifact_actions x ON x.space=d.space AND x.id=d.action
                JOIN rollouts r ON r.space=d.space AND r.id=d.rollout
                JOIN tasks t ON t.space=r.space AND t.id=r.task
                WHERE d.space=? AND d.action=? AND x.state='running'
                AND NOT EXISTS (SELECT 1 FROM drops o
                    WHERE o.space=r.space AND o.task=r.task AND o.taken_up IS NULL)
                AND NOT EXISTS (SELECT 1 FROM archived_projects j
                    WHERE j.space=t.space AND j.project=t.project)",
            )
            .bind(space)
            .bind(&started.action)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(rollout) = rollout else {
                return Ok(false);
            };
            let Some(row) = open(tx, space, &rollout).await? else {
                return Ok(false);
            };
            let state = state(tx, &row, &looked, Some(&started.action), now).await?;
            if state.next != Next::Asks(Ask::Delete) || state.rests != started.rests {
                return Ok(false);
            }
            sqlx::query("UPDATE artifact_actions SET decided_at=? WHERE space=? AND id=?")
                .bind(acts_at)
                .bind(space)
                .bind(&started.action)
                .execute(tx)
                .await?;
            Ok(true)
        })
        .await
    }
}

/// `None` if there is nothing to do for this flag now, or not any more.
async fn open(tx: &mut SqliteConnection, space: &str, rollout: &str) -> Result<Option<SqliteRow>> {
    let Some(row) = row(tx, space, rollout).await? else {
        return Ok(None);
    };
    let is_open = row.try_get::<Option<&str>, _>("over")?.is_none()
        && row.try_get::<Option<&str>, _>("ended")? == Some("done");
    Ok(is_open.then_some(row))
}

/// The caller compared everything with what the owner saw.
async fn delete(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    rollout: &str,
    state: &State,
    new: NewDelete<'_>,
    now: i64,
) -> Result<std::result::Result<DeleteNow, Refusal>> {
    let space = tap.space;
    let runs: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artifact_actions WHERE space=? AND artifact=? AND state='running')",
    )
    .bind(space)
    .bind(&state.flag)
    .fetch_one(&mut *tx)
    .await?;
    if runs {
        return Ok(Err(Refusal::StillUnsure));
    }
    // A refusal or a known non-action leaves the earlier question open.
    // A receipt closes it without rewriting the first attempt.
    let again: Option<String> = sqlx::query_scalar::<_, Option<String>>(
        "SELECT iif(x.state='unsure', x.id, NULL) FROM flag_deletes d
        JOIN artifact_actions x ON x.space=d.space AND x.id=d.action
        WHERE x.space=? AND x.artifact=? AND x.state IN ('did','unsure')
        ORDER BY d.rowid DESC LIMIT 1",
    )
    .bind(space)
    .bind(&state.flag)
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    let id = new_id(tx, "x").await?;
    sqlx::query(
        "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,operation,
            state,by,task,at,decided_by,decided_at,runs,settings,again_of)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'running','owner',?10,?11,?12,?11,?4,?13,?14)",
    )
    .bind(space)
    .bind(&id)
    .bind(&state.flag)
    .bind(DELETES)
    .bind(values_json(&Values::new()))
    .bind(&state.version)
    .bind(&new.kind.digest)
    .bind(json(new.words))
    .bind(new.operation)
    .bind(&state.task)
    .bind(now)
    .bind(tap.owner)
    .bind(values_json(&new.kind.settings))
    .bind(again)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO flag_deletes(space,rollout,number,action,at)
        SELECT ?1,?2,coalesce(max(number),0)+1,?3,?4 FROM flag_deletes WHERE space=?1 AND rollout=?2",
    )
    .bind(space)
    .bind(rollout)
    .bind(&id)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(Ok(DeleteNow {
        action: id,
        theirs: state.theirs.clone(),
        version: state.version.clone(),
        rests: state.rests.clone(),
    }))
}

/// What the artifact types call it, see `END` in `orchard-packs`. No action of such an artifact type can have this name.
const DELETES: &str = "end";
