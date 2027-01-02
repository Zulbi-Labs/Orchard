//! Flags that open by the schedule of an approved design, see decision 020. The right, what was read
//! and the next move are compared and saved in one transaction, so nothing comes between.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    artifact::{ByShare, Contains, Drafted, FlagWait, Measured, Measurement, Value, Values},
    flag_end,
    needs_person::Action,
    point::{Point, Reading, Source, Task},
    rollout::{
        Ask, At, Crossed, Ended, Hold, Live, Logs, Next, Now, Off, Read, Says, Schedule, Tried,
        Why, is, last_report, may_be_open, named, next, open_at_most, overdue, percent,
    },
};
use serde::{Deserialize, Serialize};
use sqlx::{Error, Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    action_rules::Sent,
    artifact_actions::{ActionBy, ActionState},
    artifacts::{OfKind, values, values_json},
    board::{Board, tick},
    commands::{Refusal, Tap, Tapped, Touches},
    contained,
    drafted::drafted,
    flag_ends,
    holds::merges,
    lines,
    log_readers::{self, LogReader, LogsHere, LogsView, Reader},
    needs_person::{self, About, NeedsPerson},
    tasks::project_of,
    values::{from_json, json, new_id},
    waits::{By, NewWait, Plan, set},
    words::{self, Report},
    workers::Handed,
};

const MOST_MOVES: i64 = 30;
/// Who says how far a flag is on that Orchard moves itself.
pub(crate) const CONNECTOR: &str = "rollout";

/// The owner's yes that Orchard moves one flag by one schedule of the design.
#[derive(Clone, Copy, Debug)]
pub struct MayMove<'a> {
    /// The lines of its block. They have to be those of the design that this approves.
    pub schedule: &'a str,
    /// The artifact of the flag.
    pub flag: &'a str,
    /// Where the change has to run. `None` if the design leaves that to the owner.
    pub place: Option<&'a str>,
    /// One for each number of the schedule, in that order.
    pub numbers: &'a [String],
    /// Set if the schedule names a log, and only then.
    pub logs: Option<LogReader<'a>>,
    /// The sentence that the owner read.
    pub says: &'a str,
    /// Stands for what the actions of the artifact type do, see [`crate::CanAct::digest`]: the one that sets the
    /// share, a space, and the one that turns it off.
    pub digest: &'a str,
    /// What the task calls it from then on, unless somebody gave that flag a name before.
    pub name: Option<&'a str>,
    /// Who gets the flag now, in percent.
    pub share: f64,
    /// [`FlagBefore::shown`] as it was on screen. `None` if there was nothing before.
    pub before: Option<&'a str>,
    pub now: i64,
}

/// The last right for a flag in the same task, and what the next one takes over from it. If only another
/// task had one, it is that one, and nothing is taken over.
#[derive(Clone, Debug, PartialEq)]
pub struct FlagBefore {
    pub flag: String,
    /// Stands for that right, how it ended, and everything that a tap on the flag rests on.
    pub shown: String,
    pub paused: bool,
    /// The owner said off, and not only a number.
    pub off_by_owner: bool,
    /// `None` if the owner took the flag over, or all of its steps were over. Then the next one begins
    /// where the flag is.
    pub at: Option<At>,
    /// The last move, as long as nobody knows what came of it. "Off" twice is off, so of that only one
    /// whose program runs now.
    pub tried: Option<Tried>,
    /// Its next step waited for the owner because a person opens flags there. An approval is no answer to
    /// that.
    pub waited: bool,
    /// What an agent found in the logs, as long as the owner did not answer, and at which share. Ask
    /// [`FlagBefore::unanswered`] whether it still counts.
    pub found: Option<(f64, String)>,
    /// The ID of that right.
    pub rollout: String,
}

impl FlagBefore {
    /// Where the flag is for the next right, if it has this share now.
    pub fn begins(&self, share: f64, now: i64) -> At {
        let at = self.at.map(|at| at.approved_again(now));
        at.unwrap_or_else(|| At {
            // It is being turned off right now, and only the owner lets it go up after that.
            off: self.tried.is_some_and(|tried| tried.to <= 0.0),
            ..At::given(share, now)
        })
    }

    /// What waits for the owner also in the next right, if the flag has this share now. A schedule that
    /// ended there answered nothing.
    pub fn unanswered(&self, share: f64) -> Option<&str> {
        let (at, words) = self.found.as_ref()?;
        (self.at.is_some() || is(*at, share)).then_some(words)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RolloutEnd {
    /// The time of its last step is over.
    Done,
    /// Another design was approved.
    Replaced,
    /// The owner moves the flag from now on.
    Left,
    /// The task was dropped, or an older Orchard came back.
    Over,
}

const ENDS: [(RolloutEnd, &str); 4] = [
    (RolloutEnd::Done, "done"),
    (RolloutEnd::Replaced, "replaced"),
    (RolloutEnd::Left, "left"),
    (RolloutEnd::Over, "over"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct RolloutView {
    pub place_rest: Option<&'static str>,
    pub id: String,
    pub task: String,
    pub project: String,
    pub publication: i64,
    pub flag: String,
    pub flag_title: String,
    pub flag_source: String,
    pub place: Option<String>,
    /// What a look at the deployment could not establish, and when the place last answered.
    pub unread_place: Option<(String, Option<i64>)>,
    pub numbers: Vec<String>,
    pub schedule: Schedule,
    pub says: String,
    pub digest: String,
    pub by: String,
    pub set_at: i64,
    pub ended: Option<(RolloutEnd, Option<String>, i64)>,
    pub turn: i64,
    pub at: At,
    /// Who gets the flag by the last look. `None` if nobody could read it.
    pub seen: Option<f64>,
    /// Whether somebody can have it, whoever opened it. As long as that is so, its right does not end.
    pub may_be_open: bool,
    /// An older Orchard ended its right, somebody can have it, and the owner did not say how it goes on.
    pub unwatched: bool,
    pub paused: bool,
    /// See [`on_screen`].
    pub shown: String,
    /// What it said the last time, and since when.
    pub stands: Option<(Next, i64)>,
    pub measured: Vec<Option<Measured>>,
    pub last_report: BTreeMap<String, i64>,
    /// The newest one first.
    pub moves: Vec<MoveView>,
    /// The owner keeps its steps for a person. Turning it off after a crossed limit needs none.
    pub needs: Option<NeedsPerson>,
    /// Set if the schedule names a log.
    pub logs: Option<LogsView>,
    /// See [`FlagBefore::found`].
    pub found: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MoveView {
    pub action: String,
    pub was: f64,
    pub becomes: f64,
    /// The number that crossed its limit, if that was why.
    pub crossed: Option<Crossed>,
    pub at: i64,
    /// When a reading showed it.
    pub seen_at: Option<i64>,
    pub ended: Ended,
    /// What its program said.
    pub says: Option<String>,
}

/// The look at the place where the change has to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtPlace {
    NotYet,
    Looked(i64),
    /// Nobody could look, so what is known of it counts for nothing now.
    Failed,
}

/// Only the request handling an Off tap can carry it. A background retry
/// never inherits this permission, even when the schedule still wants Off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagPass {
    Schedule,
    OffTap,
}

impl FlagPass {
    fn live_off(self, off: bool) -> bool {
        self == Self::OffTap && off
    }
}

/// Everything that was read outside for one decision.
#[derive(Clone, Copy)]
pub struct Looked<'a> {
    pub rollout: &'a str,
    /// [`RolloutView::turn`] from before the first look.
    pub turn: i64,
    /// The look at the flag that was made for this. `None` if nobody could look.
    pub flag: Option<i64>,
    pub place: AtPlace,
    /// `None` if nobody asked, because as far as Orchard knew nobody has the flag.
    pub measured: Option<&'a [Option<Measurement>]>,
    pub logs: LogsHere<'a>,
    /// `None` if its artifact type cannot do it any more.
    pub way: Option<Way<'a>>,
    pub kind: &'a OfKind,
    /// As [`MayMove::digest`], from now.
    pub digest: &'a str,
    pub operation: &'a str,
    /// All that the program gets for an action with this input and version, and the words of the artifact type.
    pub words: &'a (dyn Fn(&str, &Values, &str) -> Sent + Sync),
}

/// How the artifact type of a flag does what a schedule says.
#[derive(Clone, Copy)]
pub struct Way<'a> {
    pub share: &'a ByShare,
    /// [`Schedule::with`] as the action takes it.
    pub with: &'a Values,
    /// The field in which each of these can be seen.
    pub shows: &'a BTreeMap<String, String>,
}

impl Way<'_> {
    /// Only these fields can distinguish the agreed variant at the next look.
    pub(crate) fn expects(self, digest: &str) -> String {
        json(&(digest, values_json(self.with), self.shows))
    }

    /// Whether people get what the design says. What nobody can see is nobody's no.
    pub fn is_as_agreed(&self, fields: &Values) -> bool {
        agrees(self.with, self.shows, fields)
    }
}

fn agrees(with: &Values, shows: &BTreeMap<String, String>, fields: &Values) -> bool {
    with.iter().all(|(name, value)| {
        shows
            .get(name)
            .is_none_or(|field| fields.get(field) == Some(value))
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum FlagMove {
    /// Nothing is to do outside.
    Stands,
    /// Something else changed since the first look, so all of it is read again.
    Stale,
    /// It would go up, and only a new look at the place says whether the change is still there.
    LookAtPlace,
    /// Somebody can have the flag, and nobody asked for its numbers.
    LookAtNumbers,
    /// The numbers were also about the time before the step, or before a gap. Now they can be asked for
    /// the step alone.
    LookAgain,
    /// It would go up once somebody read the logs since this time.
    LookAtLogs(i64),
    /// It is saved that this agent reads them, and the Host has to launch it.
    Reads(Handed),
    /// It is saved as running, and its program may start.
    Now {
        id: String,
        action: String,
        version: String,
        input: Values,
    },
}

/// What the owner wants with one tap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RolloutTap<'a> {
    Pause,
    /// Go on after a pause. This and what follows have [`RolloutView::shown`] as it was on screen.
    GoOn(&'a str),
    /// Yes to what it asks, by [`asks`].
    Yes {
        asks: &'a str,
        shown: &'a str,
    },
    Off,
    /// The owner moves the flag from now on.
    Leave(&'a str),
}

#[derive(Serialize, Deserialize, Default)]
struct Stands {
    is: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    share: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    watch: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    of: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    says: Option<String>,
}

const HOLDS: [(Hold, &str); 7] = [
    (Hold::Owner, "paused"),
    (Hold::Project, "project_paused"),
    (Hold::NewerDesign, "newer_design"),
    (Hold::TaskIsOver, "task_is_over"),
    (Hold::KindChanged, "kind_changed"),
    (Hold::LinkEnded, "link_ended"),
    (Hold::NeedsPerson, "needs_person"),
];

fn stored(said: &Next) -> Stands {
    let word = |is: &str| Stands {
        is: is.into(),
        ..Stands::default()
    };
    let share = |is, share| Stands {
        share: Some(share),
        ..word(is)
    };
    let number = |is, Crossed { watch, value }| Stands {
        watch: Some(watch),
        ..share(is, value)
    };
    let says = |is, says: &str| Stands {
        says: Some(says.into()),
        ..word(is)
    };
    match said {
        Next::Done => word("done"),
        Next::Up(to) => share("up", *to),
        // Saved only together with the agent that reads them, which says something else.
        Next::Reads(_) => word("logs_are_read"),
        Next::Off(None) => word("off"),
        Next::Off(Some(crossed)) => number("off", *crossed),
        Next::Asks(ask) => match ask {
            Ask::IsLive(change) => says("is_live", change),
            Ask::NextStep(to) => share("next_step", *to),
            Ask::LogsFound(to) => share("logs_found", *to),
            Ask::LogsUnknown(to) => share("logs_unknown", *to),
            Ask::Again(to) => share("again", *to),
            Ask::MovedByHand(to) => share("moved_by_hand", *to),
            Ask::ChangedByHand => word("changed_by_hand"),
            Ask::Unsure => word("unsure"),
            Ask::CannotMove => word("cannot_move"),
            Ask::MayTurnOff(Some(crossed)) => number("may_turn_off", *crossed),
            Ask::MayTurnOff(None) => word("may_turn_off"),
            Ask::CannotTurnOff(Some(crossed)) => number("cannot_turn_off", *crossed),
            Ask::CannotTurnOff(None) => word("cannot_turn_off"),
        },
        Next::Stands(why) => match why {
            Why::Moving => word("moving"),
            Why::TriesAt(at) => Stands {
                at: Some(*at),
                ..word("tries_at")
            },
            Why::FlagUnknown => word("flag_unknown"),
            Why::Hold(hold) => {
                let known = HOLDS.iter().find(|(one, _)| one == hold);
                word(known.map_or("paused", |(_, name)| name))
            }
            Why::NotMerged => word("not_merged"),
            Why::NotLive(why) => says("not_live", why),
            Why::CannotTellLive(why) => says("cannot_tell_live", why),
            Why::Watching { over, of } => Stands {
                at: Some(*over),
                of: Some(*of),
                ..word("watching")
            },
            Why::NotGood(crossed) => number("not_good", *crossed),
            Why::NumberUnknown(watch) => Stands {
                watch: Some(*watch),
                ..word("number_unknown")
            },
            Why::Gap(watch) => Stands {
                watch: Some(*watch),
                ..word("gap")
            },
            Why::TooLittle { watch, has } => number(
                "too_little",
                Crossed {
                    watch: *watch,
                    value: *has,
                },
            ),
            Why::ClockWentBack => word("clock_went_back"),
            Why::LogsAreFetched => word("logs_are_fetched"),
            Why::LogsAreRead => word("logs_are_read"),
            Why::LogsUnknown(at) => Stands {
                at: Some(*at),
                ..word("nobody_read_logs")
            },
        },
    }
}

fn read(text: &str) -> Result<Next> {
    let one: Stands = from_json(text)?;
    let other = || Error::Decode(format!("a rollout never says {}", one.is).into());
    if let Some((hold, _)) = HOLDS.iter().find(|(_, name)| *name == one.is) {
        return Ok(Next::Stands(Why::Hold(*hold)));
    }
    let share = || one.share.ok_or_else(other);
    let watch = || one.watch.ok_or_else(other);
    let number = || {
        Ok::<_, Error>(Crossed {
            watch: watch()?,
            value: share()?,
        })
    };
    let says = || one.says.clone().unwrap_or_default();
    Ok(match &*one.is {
        "done" => Next::Done,
        "up" => Next::Up(share()?),
        "off" => Next::Off(number().ok()),
        "is_live" => Next::Asks(Ask::IsLive(says())),
        "next_step" => Next::Asks(Ask::NextStep(share()?)),
        "logs_found" => Next::Asks(Ask::LogsFound(share()?)),
        "logs_unknown" => Next::Asks(Ask::LogsUnknown(share()?)),
        "again" => Next::Asks(Ask::Again(share()?)),
        "moved_by_hand" => Next::Asks(Ask::MovedByHand(share()?)),
        "changed_by_hand" => Next::Asks(Ask::ChangedByHand),
        "unsure" => Next::Asks(Ask::Unsure),
        "cannot_move" => Next::Asks(Ask::CannotMove),
        "may_turn_off" => Next::Asks(Ask::MayTurnOff(number().ok())),
        "cannot_turn_off" => Next::Asks(Ask::CannotTurnOff(number().ok())),
        "moving" => Next::Stands(Why::Moving),
        "tries_at" => Next::Stands(Why::TriesAt(one.at.ok_or_else(other)?)),
        "flag_unknown" => Next::Stands(Why::FlagUnknown),
        "not_merged" => Next::Stands(Why::NotMerged),
        "not_live" => Next::Stands(Why::NotLive(says())),
        "cannot_tell_live" => Next::Stands(Why::CannotTellLive(says())),
        "watching" => Next::Stands(Why::Watching {
            over: one.at.ok_or_else(other)?,
            of: one.of.ok_or_else(other)?,
        }),
        "not_good" => Next::Stands(Why::NotGood(number()?)),
        "number_unknown" => Next::Stands(Why::NumberUnknown(watch()?)),
        "gap" => Next::Stands(Why::Gap(watch()?)),
        "too_little" => Next::Stands(Why::TooLittle {
            watch: watch()?,
            has: share()?,
        }),
        "clock_went_back" => Next::Stands(Why::ClockWentBack),
        "logs_are_fetched" => Next::Stands(Why::LogsAreFetched),
        "logs_are_read" => Next::Stands(Why::LogsAreRead),
        "nobody_read_logs" => Next::Stands(Why::LogsUnknown(one.at.ok_or_else(other)?)),
        _ => return Err(other()),
    })
}

/// What it asks the owner, as a word that a tap can bring back. Another question has another one, also if
/// it reads the same: something happened in between, and nobody saw that on an old page.
pub fn asks((said, since): &(Next, i64)) -> Option<String> {
    let Next::Asks(_) = said else { return None };
    let one = stored(said);
    let share = one.share.map(percent).unwrap_or_default();
    // A second merge can change the question in the same clock tick.
    if let Next::Asks(Ask::IsLive(proof)) = said
        && proof.starts_with('[')
    {
        return Some(format!("{} {proof} {since}", one.is));
    }
    Some(format!("{} {share} {since}", one.is))
}

/// What a tap rests on that lets it go on or leaves it alone: this pause, the newest step, who has the
/// flag, and whether it has to be off. A yes ends a pause too, and a step can be on its way before a
/// look shows it.
fn on_screen(row: &SqliteRow) -> Result<String> {
    let (paused, moved): (Option<i64>, Option<i64>) =
        (row.try_get("paused")?, row.try_get("moved")?);
    let (seen, is_off): (Option<f64>, bool) = (row.try_get("seen")?, row.try_get("is_off")?);
    Ok(json(&(paused, moved, seen, is_off)))
}

/// Whether both say the same but for the time that passed.
fn is_same(one: &Next, other: &Next) -> bool {
    use Why::{TooLittle, Watching};
    match (one, other) {
        (Next::Stands(Watching { .. }), Next::Stands(Watching { .. })) => true,
        (Next::Stands(TooLittle { watch, .. }), Next::Stands(TooLittle { watch: other, .. })) => {
            watch == other
        }
        _ => one == other,
    }
}

type StoredMeasured = Option<(f64, f64, f64, i64, i64)>;

fn measured_json(all: &[Option<Measured>]) -> String {
    let all = all
        .iter()
        .map(|one| one.map(|one| (one.highest, one.lowest, one.samples, one.from, one.until)));
    json(&all.collect::<Vec<StoredMeasured>>())
}

fn measured_of(text: &str) -> Result<Vec<Option<Measured>>> {
    let all: Vec<StoredMeasured> = from_json(text)?;
    let read = |(highest, lowest, samples, from, until)| Measured {
        highest,
        lowest,
        samples,
        from,
        until,
    };
    Ok(all.into_iter().map(|one| one.map(read)).collect())
}

fn at_of(row: &SqliteRow) -> Result<At> {
    Ok(At {
        share: row.try_get("share")?,
        since: row.try_get("since")?,
        read_to: row.try_get("read_to")?,
        off: row.try_get("is_off")?,
        next: row.try_get("next")?,
        asked_at: row.try_get("asked_at")?,
    })
}

/// Finished schedules no longer have a watcher to remember the approved
/// variant. Rebuild the comparison, never the old reading or permission.
/// A missing field cannot count as a match.
pub(crate) async fn restore_expectations(tx: &mut SqliteConnection) -> Result<()> {
    let rows=sqlx::query("SELECT r.space,r.id,r.schedule,a.digest,a.fields FROM rollouts r
        JOIN artifacts a ON a.space=r.space AND a.id=r.artifact WHERE r.expects IS NULL AND r.ended='done'")
        .fetch_all(&mut *tx).await?;
    for row in rows {
        let Ok(schedule) = Schedule::read(row.try_get("schedule")?) else {
            continue;
        };
        let fields = values(row.try_get("fields")?)?;
        let mut with = Values::new();
        let mut shows = BTreeMap::new();
        for (name, text) in schedule.with {
            let value = match fields.get(&name) {
                Some(Value::YesNo(_)) if text == "yes" || text == "no" => {
                    Value::YesNo(text == "yes")
                }
                Some(Value::Number(_)) => match text.parse::<f64>() {
                    Ok(n) if n.is_finite() => Value::Number(n),
                    _ => Value::Text(text),
                },
                _ => Value::Text(text),
            };
            with.insert(name.clone(), value);
            shows.insert(name.clone(), name);
        }
        let expects = json(&(row.try_get::<&str, _>("digest")?, values_json(&with), shows));
        sqlx::query("UPDATE rollouts SET expects=? WHERE space=? AND id=?")
            .bind(expects)
            .bind(row.try_get::<&str, _>("space")?)
            .bind(row.try_get::<&str, _>("id")?)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// The files of an artifact type can name a different field for an input. On the first
/// fresh reading after upgrade the Host has those files again. Bind that
/// comparison before reporting the flag, in the same write as the reading.
pub(crate) async fn first_comparison(
    tx: &mut SqliteConnection,
    space: &str,
    flag: &str,
    look: i64,
    kind: &OfKind,
    inputs: &[orchard_core::artifact::Input],
) -> Result<()> {
    let Some(share) = kind.share.as_ref() else {
        return Ok(());
    };
    let rows=sqlx::query("SELECT r.id,r.schedule,a.fields FROM rollouts r JOIN artifacts a ON a.space=r.space AND a.id=r.artifact
        WHERE r.space=? AND r.artifact=? AND r.ended='done' AND r.seen_look IS NULL AND r.expects->>0=?")
        .bind(space).bind(flag).bind(&kind.digest).fetch_all(&mut *tx).await?;
    for row in rows {
        let fields = values(row.try_get("fields")?)?;
        let schedule = schedule_of(row.try_get("schedule")?)?;
        let mut with = Values::new();
        let mut shows = BTreeMap::new();
        let valid = schedule.with.iter().all(|(name, value)| {
            let Some(input) = inputs
                .iter()
                .find(|one| one.name == *name && one.name != share.input)
            else {
                return false;
            };
            let Some(value) = input.schedule_value(value) else {
                return false;
            };
            with.insert(name.clone(), value);
            if let Some(field) = &input.starts_with {
                shows.insert(name.clone(), field.clone());
            }
            true
        });
        let way = Way {
            share,
            with: &with,
            shows: &shows,
        };
        sqlx::query(
            "UPDATE rollouts SET expects=?,seen_look=?,seen=?,as_agreed=? WHERE space=? AND id=?",
        )
        .bind(valid.then(|| way.expects(&kind.digest)))
        .bind(look)
        .bind(share.now(&fields))
        .bind(valid && way.is_as_agreed(&fields))
        .bind(space)
        .bind(row.try_get::<&str, _>("id")?)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

fn schedule_of(text: &str) -> Result<Schedule> {
    let read = Schedule::read(text);
    read.map_err(|why| Error::Decode(format!("a schedule cannot be read: {why}").into()))
}

fn ended_as(state: &str) -> Ended {
    match state {
        "running" => Ended::Running,
        "did" => Ended::Did,
        "unsure" | "asked" => Ended::Unsure,
        _ => Ended::Refused,
    }
}

/// For the tap that approves, as it is stored. It has what the owner read and nothing that can change
/// until the same tap comes again. Without one it says what it always said.
pub(crate) fn moves(rollouts: &[MayMove<'_>]) -> String {
    let all = rollouts
        .iter()
        .map(|one| (one.says, one.digest, one.before));
    let readers = rollouts.iter().map(|one| {
        let agent = one.logs.map(|logs| logs.agent)?;
        Some((&agent.account, &agent.asks.model, &agent.asks.effort))
    });
    let readers: Vec<_> = readers.collect();
    match rollouts {
        [] => String::new(),
        _ if readers.iter().all(Option::is_none) => json(&("rollouts", all.collect::<Vec<_>>())),
        _ => json(&("rollouts", all.collect::<Vec<_>>(), readers)),
    }
}

/// The last right for each flag of this task, and for each other flag the last one that another task had.
async fn flags_before(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<FlagBefore>> {
    // An old page knows nothing of them, and the owner can have taken the flag over from one.
    let mut elsewhere: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT artifact, id, ended FROM rollouts r WHERE space=?1 AND task<>?2 AND rowid=(SELECT
            max(n.rowid) FROM rollouts n WHERE n.space=r.space AND n.artifact=r.artifact)",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let sql = format!(
        "{COLUMNS} WHERE r.space=?1 AND r.task=?2 AND r.rowid=(SELECT max(n.rowid) FROM rollouts n
            WHERE n.space=r.space AND n.task=r.task AND n.artifact=r.artifact)"
    );
    let rows = sqlx::query(&sql).bind(space).bind(task);
    let mut all = vec![];
    for row in rows.fetch_all(&mut *tx).await? {
        let id: String = row.try_get("id")?;
        let ended: Option<String> = row.try_get("ended")?;
        let last = last_move(tx, space, &id).await?.map(|(_, tried)| tried);
        // A move keeps its number while its program ends or its answer gets lost.
        let stands = last.map(|tried| tried.ended as u8);
        // Every other end says nothing about what held the flag: an approval without a yes for it, a task
        // that was dropped and taken up again, or an older Orchard.
        let is_over = matches!(ended.as_deref(), Some("left" | "done"));
        let tried = last.filter(|tried| match tried.ended {
            Ended::Running => true,
            _ if tried.to <= 0.0 => false,
            Ended::Refused => !is_over,
            Ended::Did | Ended::Unsure => true,
        });
        let is_paused = row.try_get::<Option<i64>, _>("paused")?.is_some();
        let mut at = at_of(&row)?;
        // Looks after the end change what was seen, and the first one keeps this in `read_to`.
        let nobody_had_it = at.share <= 0.0
            && last.is_none()
            && !row.try_get::<bool, _>("looked_since")?
            && row.try_get::<Option<f64>, _>("seen")? == Some(0.0);
        if ended.is_some() && nobody_had_it {
            // Then what was measured since says nothing about whoever has it now.
            at.read_to = i64::MAX;
        }
        let found: Option<String> = row.try_get("found")?;
        let flag: String = row.try_get("artifact")?;
        let other = elsewhere.iter().position(|(other, ..)| *other == flag);
        let other = other.map(|at| elsewhere.swap_remove(at));
        all.push(FlagBefore {
            flag,
            shown: json(&(&id, &ended, on_screen(&row)?, stands, &found, other)),
            paused: !is_over && is_paused,
            off_by_owner: !is_over && row.try_get("off_by_owner")?,
            at: (!is_over).then_some(at),
            tried,
            waited: !is_over && waited_for(&row)?.is_some(),
            found: found
                .filter(|_| ended.as_deref() != Some("left"))
                .map(|words| (at.share, words)),
            rollout: id,
        });
    }
    all.extend(elsewhere.into_iter().map(|(flag, id, ended)| FlagBefore {
        flag,
        shown: json(&("elsewhere", &id, &ended)),
        paused: false,
        off_by_owner: false,
        at: None,
        tried: None,
        waited: false,
        found: None,
        rollout: id,
    }));
    Ok(all)
}

async fn schedules_of(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    revision: i64,
    approved: bool,
) -> Result<std::result::Result<Vec<Schedule>, Refusal>> {
    let design: String =
        sqlx::query_scalar("SELECT text FROM revisions WHERE space=? AND task=? AND number=?")
            .bind(space)
            .bind(task)
            .bind(revision)
            .fetch_one(tx)
            .await?;
    let schedules = if approved {
        orchard_core::rollout::approved(&design)
    } else {
        named(&design)
    };
    Ok(schedules.map_err(Refusal::Schedule))
}

/// The version of the design that counted already was approved once more, as `publication`. The yes to a
/// flag is for that version, so it stays as it is, with a pause, an "off" and an end. An approval that
/// could give or end it here would undo what the owner said at the flag since.
pub(crate) async fn goes_on(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    (publication, revision): (i64, i64),
    rights: &[MayMove<'_>],
) -> Result<std::result::Result<(), Refusal>> {
    if let Err(why) = schedules_of(tx, space, task, revision, true).await? {
        return Ok(Err(why));
    }
    if !rights.is_empty() {
        return Ok(Err(Refusal::Outdated));
    }
    sqlx::query(
        "UPDATE rollouts SET publication=?3 WHERE space=?1 AND task=?2 AND publication=?3-1",
    )
    .bind(space)
    .bind(task)
    .bind(publication)
    .execute(tx)
    .await?;
    Ok(Ok(()))
}

/// The schedules of this approval whose last right is done, or whose flag the owner moves. A later yes can
/// leave out only these, and with the first yes there are none.
async fn have_their_end(
    tx: &mut SqliteConnection,
    (space, task): (&str, &str),
    publication: i64,
) -> Result<Vec<String>> {
    let sql = format!(
        "{COLUMNS} WHERE r.space=?1 AND r.task=?2 AND r.publication=?3 AND r.ended IN ('done','left')
        AND NOT EXISTS (SELECT 1 FROM rollouts n WHERE n.space=r.space AND n.task=r.task
            AND n.publication=r.publication AND n.schedule=r.schedule AND n.rowid>r.rowid)"
    );
    let rows = sqlx::query(&sql).bind(space).bind(task).bind(publication);
    let rows = rows.fetch_all(tx).await?;
    rows.iter().map(|row| row.try_get("schedule")).collect()
}

pub(crate) async fn left_unwatched(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    rights: &[MayMove<'_>],
) -> Result<Option<String>> {
    let open: Vec<(String, bool, String)> = sqlx::query_as(&format!(
        "SELECT r.artifact, {CAN_BE_OPEN}, a.title FROM rollouts r
        JOIN artifacts a ON a.space=r.space AND a.id=r.artifact
        WHERE r.space=? AND r.task=? AND r.ended IS NULL"
    ))
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await?;
    let nobody_watches = |(flag, can_be_open, _): &(String, bool, String)| {
        *can_be_open && rights.iter().all(|one| one.flag != flag)
    };
    Ok(open
        .into_iter()
        .find(nobody_watches)
        .map(|(_, _, title)| title))
}

/// The first approval of a version of the design. What an earlier one let Orchard do ends with it, but not
/// what holds the flag.
pub(crate) async fn begin(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    task: &str,
    (publication, revision): (i64, i64),
    rights: &[MayMove<'_>],
    approved: bool,
) -> Result<std::result::Result<(), Refusal>> {
    let space = tap.space;
    let mut schedules = match schedules_of(tx, space, task, revision, approved).await? {
        Ok(all) => all,
        Err(why) => return Ok(Err(why)),
    };
    if !rights.is_empty() {
        let over = have_their_end(tx, (space, task), publication).await?;
        schedules.retain(|one| {
            rights.iter().any(|right| right.schedule == one.text) || !over.contains(&one.text)
        });
    }
    let asked = rights.iter().map(|one| one.schedule);
    if !rights.is_empty() && !asked.eq(schedules.iter().map(|one| &*one.text)) {
        return Ok(Err(Refusal::Outdated));
    }
    let before = flags_before(tx, space, task).await?;
    let before_of = |flag: &str| before.iter().find(|one| one.flag == flag);
    let is_as_shown =
        |one: &MayMove<'_>| before_of(one.flag).map(|before| &*before.shown) == one.before;
    if !rights.iter().all(is_as_shown) {
        return Ok(Err(Refusal::Outdated));
    }
    if let Some(title) = left_unwatched(tx, space, task, rights).await? {
        return Ok(Err(Refusal::FlagIsOpen(title)));
    }
    let now = rights.first().map(|one| one.now);
    end(
        tx,
        space,
        RolloutsOf::Task(task),
        RolloutEnd::Replaced,
        Some(tap.owner),
        now,
    )
    .await?;
    for (one, schedule) in rights.iter().zip(&schedules) {
        let fits = one.numbers.len() == schedule.watch.len()
            && one.place.is_some() == schedule.runs_in.is_some()
            && one.logs.is_some() == schedule.logs.is_some();
        let log = one.logs.map(|logs| logs.artifact);
        let parts = [Some(one.flag), one.place, log].into_iter().flatten();
        let parts: Vec<_> = parts.chain(one.numbers.iter().map(|id| &**id)).collect();
        if !fits || !are_linked(tx, space, task, &parts).await? {
            return Ok(Err(Refusal::Outdated));
        }
        if let Some(why) = wait_to_schedule(tx, space, one.flag).await? {
            return Ok(Err(why));
        }
        // A flag has one that moves it, and another task can have it too.
        let taken: Option<String> = sqlx::query_scalar(
            "SELECT t.title FROM rollouts r JOIN tasks t ON t.space=r.space AND t.id=r.task
            WHERE r.space=? AND r.artifact=? AND r.ended IS NULL",
        )
        .bind(space)
        .bind(one.flag)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(title) = taken {
            let why = format!(
                "“{}” opens by the schedule of “{title}” already.",
                schedule.flag
            );
            return Ok(Err(Refusal::Schedule(why)));
        }
        let before = before_of(one.flag);
        // Nobody read the numbers since then, and they can have crossed a limit.
        let at = before.map_or_else(
            || At::given(one.share, one.now),
            |before| before.begins(one.share, one.now),
        );
        let waits = before.is_some_and(|before| before.waited);
        let step = schedule.after(at.share).filter(|_| waits);
        let waits = step.map(|step| step.share);
        let mut clocks = BTreeMap::<String, i64>::new();
        if one.share > 0.0
            && let Some(before) = before.filter(|one| one.at.is_some())
        {
            let saved: String =
                sqlx::query_scalar("SELECT missing_since FROM rollouts WHERE space=? AND id=?")
                    .bind(space)
                    .bind(&before.rollout)
                    .fetch_one(&mut *tx)
                    .await?;
            clocks = from_json(&saved)?;
            clocks.retain(|number, _| one.numbers.contains(number));
        }
        // lines::approve has already applied exactly the design and line identities of this tap.
        let required = if schedule.needs == [orchard_core::rollout::THIS_CHANGE] {
            None
        } else {
            let lines = active_lines(tx, space, task).await?;
            let chosen = schedule
                .needs
                .iter()
                .map(|name| lines.iter().find(|one| &one.name == name));
            let Some(chosen) = chosen.collect::<Option<Vec<_>>>() else {
                return Ok(Err(Refusal::Outdated));
            };
            Some(json(&chosen))
        };
        let id = new_id(tx, "o").await?;
        sqlx::query(
            "INSERT INTO rollouts(space,id,task,publication,newest,artifact,place,numbers,schedule,
                says,digest,set_by,set_at,seen,share,since,read_to,asked_at,is_off,off_by_owner,paused,
                as_agreed,waited_for,found,expects,missing_since,required_lines)
            SELECT ?1,?2,?3,?4,max(number),?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,
                iif(?20,0,NULL),0,?21,?22,
                (SELECT expects FROM rollouts WHERE space=?1 AND task=?3 AND artifact=?5
                    AND id=?23 AND schedule=?8 AND digest=?10),?24,?25
            FROM revisions WHERE space=?1 AND task=?3",
        )
        .bind(space)
        .bind(&id)
        .bind(task)
        .bind(publication)
        .bind(one.flag)
        .bind(one.place)
        .bind(json(one.numbers))
        .bind(one.schedule)
        .bind(one.says)
        .bind(one.digest)
        .bind(tap.owner)
        .bind(one.now)
        .bind(one.share)
        .bind(at.share)
        .bind(at.since)
        .bind(at.read_to)
        .bind(at.asked_at)
        .bind(at.off)
        .bind(before.is_some_and(|before| before.off_by_owner))
        .bind(before.is_some_and(|before| before.paused))
        .bind(waits)
        .bind(before.and_then(|before| before.unanswered(one.share)))
        .bind(before.map(|before| &before.rollout))
        .bind(json(&clocks))
        .bind(required)
        .execute(&mut *tx)
        .await?;
        if let Some(logs) = one.logs {
            let project = project_of(tx, space, task).await?.unwrap_or_default();
            if !log_readers::begin(tx, space, (&project, &id), logs).await? {
                let why = "The agent that you chose may not read these logs by itself.";
                return Ok(Err(Refusal::Schedule(why.into())));
            }
        }
        if let Some(before) = before.filter(|before| before.tried.is_some()) {
            take_over(tx, space, &before.rollout, &id).await?;
        }
        flag_ends::begin(tx, space, (task, one.flag), &id, &schedule.clean_up).await?;
    }
    if let Some(first) = rights.first() {
        name_flag(tx, space, task, first.name).await?;
    }
    Ok(Ok(()))
}

/// Nobody knows yet what came of the last move, whoever approved something since.
async fn take_over(tx: &mut SqliteConnection, space: &str, from: &str, to: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO rollout_moves(space,rollout,number,action,was,becomes,why,tries,at)
        SELECT space,?3,0,action,was,becomes,why,tries,at FROM rollout_moves
        WHERE space=?1 AND rollout=?2 AND closed=0",
    )
    .bind(space)
    .bind(from)
    .bind(to)
    .execute(tx)
    .await?;
    Ok(())
}

/// Others can wait for the flag of this task, and the task is done only once everyone has it. So it gets
/// the name of the flag, unless somebody named one before.
async fn name_flag(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    name: Option<&str>,
) -> Result<()> {
    let board = Board::read(tx, space).await?;
    let known = board.find(task).ok_or(Error::RowNotFound)?;
    if known.flag.is_some() || name.is_none() {
        return Ok(());
    }
    let waits = known.waits.iter().map(|(listed, why)| NewWait {
        step: listed.wait.step,
        on: &listed.wait.on,
        until: listed.wait.until,
        why,
    });
    let plan = Plan {
        version: known.version,
        flag: name,
        waits: &waits.collect::<Vec<_>>(),
    };
    // Where a plan cannot have one, the owner still says these points by hand.
    set(tx, space, task, plan, By::Owner).await?;
    Ok(())
}

pub(crate) async fn are_linked(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    artifacts: &[&str],
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM json_each(?3) w WHERE NOT EXISTS (
            SELECT 1 FROM artifact_links l WHERE l.space=?1 AND l.task=?2 AND l.artifact=w.value
            AND l.ended IS NULL AND l.confirmed=1))",
    )
    .bind(space)
    .bind(task)
    .bind(json(artifacts))
    .fetch_one(tx)
    .await
}

/// Whether somebody can have the flag of `r`, whoever opened it. A move upwards that nobody saw yet can have
/// happened, and what nobody can read can be open. **This is the one place that says so.**
macro_rules! can_be_open {
    () => {
        "(r.share>0 OR coalesce(r.seen,100)>0 OR EXISTS (SELECT 1 FROM rollout_moves m
            JOIN artifact_actions x ON x.space=m.space AND x.id=m.action
            WHERE m.space=r.space AND m.rollout=r.id AND m.closed=0 AND m.becomes>0
            AND x.state<>'refused'))"
    };
}
const CAN_BE_OPEN: &str = can_be_open!();

/// `copy.rs` ends it like this when an older Orchard ran in between.
macro_rules! ended_by_older {
    () => {
        "(r.ended IS 'over' AND r.ended_by IS 'Orchard')"
    };
}

/// Nobody gave or answered anything about this flag since.
macro_rules! left_behind {
    () => {
        concat!(
            "(",
            ended_by_older!(),
            " AND NOT EXISTS (SELECT 1 FROM rollouts n
            WHERE n.space=r.space AND n.artifact=r.artifact AND n.rowid>r.rowid))"
        )
    };
}
const LEFT_BEHIND: &str = left_behind!();

/// Whether Orchard looked at such a flag since. What it saw before says nothing about who has it now.
macro_rules! looked_since {
    () => {
        "(coalesce(r.ended_by,'')='Orchard' AND r.asked_at>r.ended_at)"
    };
}
const LOOKED_SINCE: &str = looked_since!();

#[derive(Clone, Copy)]
pub enum RolloutsOf<'a> {
    Task(&'a str),
    Project(&'a str),
    /// Of a project that is deleted, so also those [left behind](Store::rollouts_left_behind). Nobody could
    /// ask about them any more.
    Deleted(&'a str),
    Initiative(&'a str),
}

impl RolloutsOf<'_> {
    /// The part of a query that picks them. `?2` is the ID.
    fn sql(self) -> (&'static str, &'static str, String) {
        let (sql, id) = match self {
            Self::Task(id) => ("r.task=?2", id),
            Self::Project(id) | Self::Deleted(id) => (
                "r.task IN (SELECT id FROM tasks WHERE space=?1 AND project=?2)",
                id,
            ),
            Self::Initiative(id) => (
                "r.task IN (SELECT task FROM members WHERE space=?1 AND initiative=?2)",
                id,
            ),
        };
        let open = match self {
            Self::Deleted(_) => concat!(
                "r.space=?1 AND (r.ended IS NULL OR ",
                left_behind!(),
                ") AND "
            ),
            _ => "r.space=?1 AND r.ended IS NULL AND ",
        };
        (open, sql, id.to_owned())
    }
}

/// The last observation and the revision used to hand a flag over. An unknown share still blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchedFlag {
    pub task: String,
    pub title: String,
    pub id: String,
    pub artifact: String,
    pub flag: String,
    pub turn: i64,
    pub shown: String,
    pub share: Option<String>,
}

pub(crate) async fn blocking_flags(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<Vec<WatchedFlag>> {
    let (open, which, id) = RolloutsOf::Project(project).sql();
    let sql = format!("{COLUMNS} WHERE {open}{which} AND {CAN_BE_OPEN} ORDER BY r.rowid");
    let rows = sqlx::query(&sql).bind(space).bind(id).fetch_all(tx).await?;
    rows.iter()
        .map(|row| {
            let seen: Option<f64> = row.try_get("seen")?;
            Ok(WatchedFlag {
                task: row.try_get("task")?,
                title: row.try_get("task_title")?,
                id: row.try_get("id")?,
                artifact: row.try_get("artifact")?,
                flag: row.try_get("title")?,
                turn: row.try_get("turn")?,
                shown: on_screen(row)?,
                share: seen.map(percent),
            })
        })
        .collect()
}

/// The title of a flag there that somebody can have, and that Orchard watches or asks about. Whoever ends a
/// task asks this first, because after that nobody would.
pub(crate) async fn watched(
    tx: &mut SqliteConnection,
    space: &str,
    of: RolloutsOf<'_>,
) -> Result<Option<String>> {
    let (open, which, id) = of.sql();
    sqlx::query_scalar(&format!(
        "SELECT a.title FROM rollouts r JOIN artifacts a ON a.space=r.space AND a.id=r.artifact
        WHERE {open}{which} AND iif(r.ended IS NULL, {CAN_BE_OPEN},
            NOT {LOOKED_SINCE} OR coalesce(r.seen,100)>0) ORDER BY r.rowid LIMIT 1"
    ))
    .bind(space)
    .bind(id)
    .fetch_optional(tx)
    .await
}

pub(crate) async fn end(
    tx: &mut SqliteConnection,
    space: &str,
    of: RolloutsOf<'_>,
    how: RolloutEnd,
    by: Option<&str>,
    now: Option<i64>,
) -> Result<()> {
    let (open, which, id) = of.sql();
    let name = ENDS.iter().find(|(one, _)| *one == how);
    let clock = "CAST(unixepoch('subsec')*1000 AS INTEGER)";
    sqlx::query(&format!(
        "UPDATE rollouts AS r SET ended=?3, ended_by=?4, ended_at=coalesce(?5,{clock}), turn=turn+1
        WHERE {open}{which}"
    ))
    .bind(space)
    .bind(id)
    .bind(name.map(|(_, name)| *name))
    .bind(by)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// Whether Orchard moves this one, or waits for its end, so that no rule and no agent changes it.
pub(crate) async fn is_moved(tx: &mut SqliteConnection, space: &str, flag: &str) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM rollouts r WHERE r.space=? AND r.artifact=? AND (r.ended IS NULL
            OR r.ended='done' AND EXISTS (SELECT 1 FROM flag_ends e WHERE e.space=r.space
                AND e.rollout=r.id AND e.over IS NULL)))",
    )
    .bind(space)
    .bind(flag)
    .fetch_one(tx)
    .await
}

/// Only a confirmed yes can start work. Only a confirmed no can undo an earlier yes.
/// Keep the distinction until the caller knows which of those decisions it is making.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Evidence<T = (), R = ()> {
    Yes(T),
    No(R),
    Unknown(R),
}

use Evidence::{No, Unknown, Yes};

impl<T> Evidence<T> {
    pub(crate) fn confirmed(self) -> Option<T> {
        match self {
            Yes(value) => Some(value),
            No(()) | Unknown(()) => None,
        }
    }
}

impl Evidence {
    fn both(self, other: Self) -> Self {
        match (self, other) {
            (No(()), _) | (_, No(())) => No(()),
            (Unknown(()), _) | (_, Unknown(())) => Unknown(()),
            (Yes(()), Yes(())) => Yes(()),
        }
    }

    pub(crate) fn report(self) -> Option<bool> {
        match self {
            Yes(()) => Some(true),
            No(()) => Some(false),
            Unknown(()) => None,
        }
    }
}

fn confirmation(reading: Reading, merged: Merged) -> Evidence<Merged> {
    match reading {
        Reading::Reached => Yes(merged),
        Reading::Unknown => Unknown(()),
        Reading::NotYet | Reading::Dropped | Reading::NoFlag => No(()),
    }
}

/// How the change of a task got into its repository.
pub(crate) enum Merged {
    /// As this commit, with this result. **Ask whether the task still has it,** because steps that only read can
    /// come back after the merge, and the work can go on after those.
    As(String, String),
    /// On a way that Orchard did not see, so nobody can ask a place about its commit. This is its result.
    Elsewhere(String),
}

/// Only a merge of work that is still accepted counts. If the owner reopened it, such as for a design that
/// brings the flag, the change is still to be made.
async fn merged(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    board: &Board,
) -> Result<Evidence<Vec<Merged>>> {
    let mut all = Vec::new();
    let mut missing = false;
    for line in lines::of_task(tx, space, task).await? {
        match merged_on(tx, space, task, board, &line).await? {
            Yes(one) => all.push(one),
            No(()) => return Ok(No(())),
            Unknown(()) => missing = true,
        }
    }
    Ok(if missing {
        Unknown(())
    } else if all.is_empty() {
        No(())
    } else {
        Yes(all)
    })
}

pub(crate) async fn merged_on(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    board: &Board,
    line: &str,
) -> Result<Evidence<Merged>> {
    let sent: Option<(String, String)> = sqlx::query_as(
        "SELECT merged_as, result FROM sendings s WHERE space=? AND task=? AND line=? AND merged_as IS NOT NULL
        AND NOT EXISTS (SELECT 1 FROM results r WHERE r.space=s.space AND r.id=s.result
            AND (r.decision IS NOT 'accepted' OR r.superseded=1))
        ORDER BY merge DESC, rowid DESC",
    )
    .bind(space)
    .bind(task).bind(line)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(known) = board.find(task) else {
        return Ok(No(()));
    };
    // The work that it has now, also if that takes a flag out and its points are about the one before.
    let words = (known.words(), known.also());
    let task = Task {
        result: known.result_of(line),
        also: &[],
        ..known.task(&words)
    };
    if let Some((commit, result)) = sent {
        // A recorded merge names its exact result. The owner's no to that one still holds.
        let sent = Task {
            result: Some(&result),
            ..task
        };
        return Ok(match sent.said(Point::Merged) {
            Reading::NotYet => No(()),
            // The merge commit is independent evidence even during a repository outage.
            Reading::Reached | Reading::Unknown => Yes(Merged::As(commit, result)),
            Reading::Dropped | Reading::NoFlag => No(()),
        });
    }
    let Some(result) = task.result else {
        return Ok(No(()));
    };
    let reading = task.reads(Point::Merged);
    if reading == Reading::Reached
        && let Some(commit) = crate::words::reviewed_merge(tx, space, result).await?
    {
        return Ok(Yes(Merged::As(commit, result.to_owned())));
    }
    Ok(confirmation(reading, Merged::Elsewhere(result.to_owned())))
}

/// Both the approval and a move ask about the accepted work on this line. A review that
/// came back after sending can have a new result for the same commit. In that case the
/// repository or the owner must also have confirmed the merge for the new result.
async fn merged_for_flag(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    board: &Board,
    line: &str,
) -> Result<Evidence<Merged>> {
    let known = board.find(task).ok_or(Error::RowNotFound)?;
    let Some(now) = known.result_of(line) else {
        return Ok(No(()));
    };
    match merged_on(tx, space, task, board, line).await? {
        Yes(Merged::As(commit, sent)) if sent != now => {
            let same: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM results sent JOIN results current
                    ON current.space=sent.space AND current.files=sent.files
                    WHERE sent.space=? AND sent.id=? AND current.id=?)",
            )
            .bind(space)
            .bind(sent)
            .bind(now)
            .fetch_one(tx)
            .await?;
            if !same {
                return Ok(No(()));
            }
            let words = (known.words(), known.also());
            let review = Task {
                result: Some(now),
                also: &[],
                ..known.task(&words)
            };
            Ok(confirmation(
                review.said(Point::Merged),
                Merged::As(commit, now.to_owned()),
            ))
        }
        merged => Ok(merged),
    }
}

#[derive(Serialize, Deserialize, PartialEq)]
struct RequiredLine {
    id: String,
    name: String,
    stands_on: Option<String>,
}

async fn active_lines(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<RequiredLine>> {
    let lines = sqlx::query("SELECT id,name,stands_on FROM lines WHERE space=? AND task=? AND out_by IS NULL ORDER BY number")
        .bind(space).bind(task).fetch_all(tx).await?;
    lines
        .iter()
        .map(|line| {
            Ok(RequiredLine {
                id: line.try_get("id")?,
                name: line
                    .try_get::<Option<String>, _>("name")?
                    .unwrap_or_else(|| orchard_core::rollout::THIS_CHANGE.into()),
                stands_on: line.try_get("stands_on")?,
            })
        })
        .collect()
}

#[derive(Serialize, Deserialize)]
struct Confirmation {
    name: String,
    line: String,
    result: String,
    commit: Option<String>,
}

impl RolloutView {
    /// Names from exactly the question the owner answers.
    pub fn asked_changes(proof: &str) -> Vec<String> {
        let asked: Vec<Confirmation> = from_json(proof).unwrap_or_default();
        asked.into_iter().map(|one| one.name).collect()
    }
}

// Reaching the last share is still an increase. Once there, the schedule cannot end
// (and cleanup cannot begin) until the whole task runs.
fn flag_wait(schedule: &Schedule, share: Option<f64>) -> FlagWait {
    if share.is_some_and(|share| schedule.after(share).is_none()) {
        FlagWait::End
    } else {
        FlagWait::Increase
    }
}

/// A named schedule can narrow the list for an increase only. The same proof is checked again
/// at launch, because a merge, an owner's word or a deployment can change while a move waits.
async fn live_now(tx: &mut SqliteConnection, row: &SqliteRow, wait: FlagWait) -> Result<Live> {
    let board = Board::read(tx, row.try_get("space")?).await?;
    live(tx, row, wait, &board).await
}

async fn live(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    wait: FlagWait,
    board: &Board,
) -> Result<Live> {
    let (space, task): (&str, &str) = (row.try_get("space")?, row.try_get("task")?);
    let whole_task = match wait {
        FlagWait::Increase => false,
        FlagWait::Everyone | FlagWait::End => true,
    };
    let proof: Option<&str> = row.try_get("required_lines")?;
    let place: Option<String> = row.try_get("place")?;
    let mut missing = vec![];
    let mut merges = Yes(());
    let mut lost_confirmation = false;
    let mut commits = vec![];
    let mut for_owner = vec![];
    let asks = if let Some(proof) = proof {
        let required: Vec<RequiredLine> = from_json(proof)?;
        let all = active_lines(tx, space, task).await?;
        if required.is_empty() || required.iter().any(|one| !all.contains(one)) {
            return Ok(Live::CannotTell(
                "The approved changes no longer match this task.".into(),
            ));
        }
        let mut ask = vec![];
        for line in if whole_task { all } else { required } {
            match merged_for_flag(tx, space, task, board, &line.id).await? {
                Yes(Merged::As(commit, sent)) => {
                    if place.is_some() {
                        commits.push((line.name, commit));
                    } else {
                        ask.push(Confirmation {
                            name: line.name,
                            line: line.id,
                            result: sent,
                            commit: Some(commit),
                        });
                    }
                }
                Yes(Merged::Elsewhere(sent)) => {
                    ask.push(Confirmation {
                        name: line.name,
                        line: line.id,
                        result: sent,
                        commit: None,
                    });
                }
                No(()) => {
                    merges = No(());
                    missing.push(format!("{} is not merged", line.name));
                }
                Unknown(()) => {
                    merges = merges.both(Unknown(()));
                    // The repository's first negative reading leaves no word. That is
                    // an ordinary wait unless this very result had a confirmation before.
                    let known = board.find(task).ok_or(Error::RowNotFound)?;
                    let words = (known.words(), known.also());
                    let work = known.task(&words);
                    if known
                        .result_of(&line.id)
                        .is_some_and(|result| work.is_merged(result))
                    {
                        lost_confirmation = true;
                        missing.push(format!("nobody can tell whether {} is merged", line.name));
                    } else {
                        missing.push(format!("{} is not merged", line.name));
                    }
                }
            }
        }
        if ask.is_empty() {
            String::new()
        } else {
            json(&ask)
        }
    } else {
        let merged = match merged(tx, space, task, board).await? {
            Yes(merged) => merged,
            No(()) => return Ok(Live::NotMerged),
            Unknown(()) => {
                return Ok(Live::MergeUnknown {
                    why: "nobody can tell whether this change is merged.".into(),
                    lost_confirmation: false,
                });
            }
        };
        for one in merged {
            match one {
                Merged::As(commit, _) if place.is_some() => commits.push((String::new(), commit)),
                Merged::As(one, _) | Merged::Elsewhere(one) => for_owner.push(one),
            }
        }
        for_owner.join(" ")
    };
    let mut deployed = Yes(());
    if let Some(place) = place.filter(|_| !commits.is_empty()) {
        let there = sqlx::query(
            "SELECT a.contains,a.gone,a.why,EXISTS(SELECT 1 FROM flag_sources s
        WHERE s.space=a.space AND s.artifact=a.id AND s.after_look>=a.kept)
        OR EXISTS(SELECT 1 FROM artifact_links l WHERE l.space=a.space AND l.artifact=a.id
            AND l.task=? AND l.ended IS NULL AND l.deploy_after>=a.kept) AS old
        FROM artifacts a WHERE a.space=? AND a.id=?",
        )
        .bind(task)
        .bind(space)
        .bind(place)
        .fetch_one(tx)
        .await?;
        let unread = there.try_get("old")?
            || there.try_get("gone")?
            || there.try_get::<Option<&str>, _>("why")?.is_some();
        let answers = contained::of(&there)?.unwrap_or_default();
        for (name, commit) in commits {
            let answer = answers.iter().find(|one| one.version == commit).cloned();
            let answer = answer.map(|one| if unread { one.unread() } else { one });
            let says = || {
                answer.as_ref().map_or_else(
                    || "Orchard has not asked about it yet.".into(),
                    |one| one.says.clone(),
                )
            };
            match answer.as_ref().map(|one| one.is) {
                Some(Contains::Yes) => {}
                Some(Contains::No) => {
                    if proof.is_none() {
                        return Ok(Live::Not(says()));
                    }
                    if whole_task || deployed != Unknown(()) {
                        deployed = No(());
                    }
                    missing.push(format!("{name} is not running there"));
                }
                None | Some(Contains::CannotTell) => {
                    if proof.is_none() {
                        return Ok(Live::CannotTell(says()));
                    }
                    // An increase asks again about every unread commit. At the end a
                    // confirmed rollback must still be reported alongside the missing answers.
                    deployed = if whole_task {
                        deployed.both(Unknown(()))
                    } else {
                        Unknown(())
                    };
                    missing.push(format!("nobody can tell whether {name} runs there"));
                }
            }
        }
    }
    let why = || missing.join(", ") + ".";
    match merges.both(deployed) {
        Yes(()) => {}
        No(()) => return Ok(Live::Not(why())),
        Unknown(()) if deployed == Yes(()) => {
            return Ok(Live::MergeUnknown {
                why: why(),
                lost_confirmation,
            });
        }
        Unknown(()) => return Ok(Live::CannotTell(why())),
    }
    let said: Option<String> = row.try_get("is_live")?;
    Ok(match asks.is_empty() || said.as_ref() == Some(&asks) {
        true => Live::Yes,
        false => Live::OwnerSays(asks),
    })
}

/// Everything besides the numbers that lets a flag stand still. **This is the one place that asks.**
async fn held(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    digest: &str,
) -> Result<Evidence<(), Hold>> {
    let (space, task): (&str, &str) = (row.try_get("space")?, row.try_get("task")?);
    // These first: Orchard cannot watch it any more as the owner agreed, and a pause must not hide that.
    let numbers: Vec<String> = from_json(row.try_get("numbers")?)?;
    let parts = [
        Some(row.try_get::<&str, _>("artifact")?),
        row.try_get("place")?,
        row.try_get("log")?,
    ];
    let parts = parts.into_iter().flatten();
    let parts: Vec<_> = parts.chain(numbers.iter().map(|id| &**id)).collect();
    if !are_linked(tx, space, task, &parts).await? {
        return Ok(No(Hold::LinkEnded));
    }
    // With no usable way to read or set the flag the Host has no digest to compare.
    if digest.is_empty() {
        return Ok(Unknown(Hold::KindChanged));
    }
    if row.try_get::<&str, _>("digest")? != digest {
        return Ok(No(Hold::KindChanged));
    }
    let over = Touches::Task(task).refused(tx, space).await?;
    if let Some(why) = over {
        return Ok(No(match why {
            Refusal::ProjectArchived => Hold::Project,
            _ => Hold::TaskIsOver,
        }));
    }
    if row.try_get::<Option<i64>, _>("paused")?.is_some() {
        return Ok(No(Hold::Owner));
    }
    let paused: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM held_tasks WHERE space=? AND task=?)")
            .bind(space)
            .bind(task)
            .fetch_one(&mut *tx)
            .await?;
    if paused {
        return Ok(No(Hold::Project));
    }
    let newer: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM revisions WHERE space=? AND task=? AND number>?)",
    )
    .bind(space)
    .bind(task)
    .bind(row.try_get::<i64, _>("newest")?)
    .fetch_one(&mut *tx)
    .await?;
    if newer {
        return Ok(No(Hold::NewerDesign));
    }
    // This comes last, because it does not stand still for it.
    Ok(match needs(tx, row).await? {
        Some(_) => No(Hold::NeedsPerson),
        None => Yes(()),
    })
}

/// What keeps the next step of this one for a person.
async fn needs(tx: &mut SqliteConnection, row: &SqliteRow) -> Result<Option<NeedsPerson>> {
    needs_since(tx, row, None).await
}

/// The same, without what the owner said before this yes of theirs.
async fn needs_since(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    yes: Option<i64>,
) -> Result<Option<NeedsPerson>> {
    let about = About::Artifact {
        artifact: row.try_get("artifact")?,
        task: row.try_get("task")?,
    };
    needs_person::held_since(tx, row.try_get("space")?, Action::Flag, about, yes).await
}

/// When the owner said yes to the next step, if that was not used yet.
fn yes_of(row: &SqliteRow) -> Result<Option<i64>> {
    let at: Option<i64> = row.try_get("next_turn")?;
    // A yes from before that was written down is older than every setting.
    Ok((row.try_get::<bool, _>("next")?).then_some(at.unwrap_or(0)))
}

/// Whether the owner let the next step come, and no setting is newer than that.
async fn has_yes(tx: &mut SqliteConnection, row: &SqliteRow) -> Result<bool> {
    let Some(yes) = yes_of(row)? else {
        return Ok(false);
    };
    Ok(needs_since(tx, row, Some(yes)).await?.is_none())
}

/// The next step still depends on fresh readings. Only an increase and its
/// log reader wait for Resume. A crossed limit turns the flag off even in a pause.
pub struct FlagAfterPause {
    pub id: String,
    pub shown: String,
    pub task: String,
    pub title: String,
    pub to: f64,
    pub moves: bool,
    pub reads: bool,
    pub may_read_later: bool,
    pub waits: orchard_core::rollout::WaitFor,
    pub reader_limited: bool,
    pub reader_busy: bool,
}

async fn reader_kept(tx: &mut SqliteConnection, row: &SqliteRow, reader: &Reader) -> Result<bool> {
    let task = About::Task(row.try_get("task")?);
    Ok(reader.kept
        || needs_person::held(tx, row.try_get("space")?, Action::Start, task)
            .await?
            .is_some())
}

struct State {
    last: Option<(i64, Tried)>,
    stood: At,
    lost: bool,
    reader: Option<Reader>,
    logs: Logs,
}

async fn state(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    schedule: &Schedule,
    now: i64,
) -> Result<State> {
    let (space, id) = (row.try_get("space")?, row.try_get("id")?);
    let last = last_move(tx, space, id).await?;
    let mut stood = at_of(row)?;
    // A setting that is newer than the yes takes it away.
    let lost = stood.next && !has_yes(tx, row).await?;
    stood.next &= !lost;
    let reader = Reader::read(tx, space, id).await?;
    let mut logs = match (&reader, &schedule.logs) {
        (Some(reader), Some(logs)) => {
            let step = (stood.share, stood.since);
            reader.known(tx, step, logs.most, now).await?
        }
        _ => Logs::default(),
    };
    logs.found = row.try_get::<Option<&str>, _>("found")?.is_some();
    Ok(State {
        last,
        stood,
        lost,
        reader,
        logs,
    })
}

/// What the Host knows without fetching a log or running a program.
pub struct PauseFlag {
    pub id: String,
    pub turn: i64,
    pub digest: String,
    pub now: i64,
    pub reader: Option<orchard_core::RoutePolicy>,
}

pub struct ChangedFlag {
    pub id: String,
    pub task: String,
    pub title: String,
    pub turn: i64,
    pub reads: bool,
}

enum FlagForecast {
    CheckAgain(ChangedFlag),
    Unchecked(ChangedFlag),
    Step(FlagAfterPause),
    Owner,
    Ended,
}

/// Read the work from the store. The Host supplies evidence for describing
/// it, never the list of schedules to describe.
pub(crate) async fn after_pause(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    artifacts: &[crate::PauseArtifact],
    all: &mut crate::AfterPause,
) -> Result<()> {
    let rows = sqlx::query(&format!(
        "{COLUMNS} WHERE r.space=? AND t.project=? AND r.ended IS NULL ORDER BY r.rowid"
    ))
    .bind(space)
    .bind(project)
    .fetch_all(&mut *tx)
    .await?;
    for row in &rows {
        match forecast(tx, space, project, artifacts, row).await? {
            FlagForecast::Step(step) => all.flags.push(step),
            FlagForecast::CheckAgain(one) => all.changed_flags.push(one),
            FlagForecast::Unchecked(one) => all.unchecked_flags.push(one),
            FlagForecast::Owner | FlagForecast::Ended => {}
        }
    }
    Ok(())
}

async fn forecast(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    artifacts: &[crate::PauseArtifact],
    row: &SqliteRow,
) -> Result<FlagForecast> {
    use orchard_core::rollout::PauseStop;
    let id: &str = row.try_get("id")?;
    let target: &str = row.try_get("artifact")?;
    let schedule = schedule_of(row.try_get("schedule")?)?;
    let turn = row.try_get("turn")?;
    let unknown = ChangedFlag {
        id: id.into(),
        task: row.try_get("task")?,
        title: row.try_get("title")?,
        turn,
        reads: schedule.logs.is_some(),
    };
    if row.try_get::<Option<i64>, _>("paused")?.is_some()
        || crate::artifacts::place_rest_in(tx, space, target)
            .await?
            .is_some()
    {
        return Ok(FlagForecast::Owner);
    }
    let Some(artifact) = artifacts.iter().find(|one| one.id == target) else {
        return Ok(FlagForecast::Unchecked(unknown));
    };
    let Some(flag) = artifact.flags.iter().find(|one| one.id == id) else {
        return Ok(FlagForecast::Unchecked(unknown));
    };
    if turn != flag.turn {
        // Even a look that changes no share advances the turn. Never use its old reader policy.
        return Ok(FlagForecast::CheckAgain(unknown));
    }
    let unread = match drafted(tx, space, target, &artifact.kind).await? {
        Drafted::Still | Drafted::Unapproved | Drafted::Untold => return Ok(FlagForecast::Owner),
        Drafted::Unknown => true,
        Drafted::No => false,
    };
    let State {
        last,
        stood,
        reader,
        logs,
        ..
    } = state(tx, row, &schedule, flag.now).await?;
    if schedule.logs.is_some() && reader.is_none() {
        return Ok(FlagForecast::Unchecked(unknown));
    }
    let (share, as_agreed) = match flag_ends::observation(row)? {
        flag_ends::Observation::Present => observed(row)?,
        // As in `there`, an unread flag is not evidence of a manual change.
        flag_ends::Observation::Gone
        | flag_ends::Observation::AwaitingLook
        | flag_ends::Observation::Unknown(_) => (None, true),
    };
    let given = Now {
        now: flag.now,
        at: stood,
        logs,
        share,
        as_agreed,
        live: &live_now(tx, row, flag_wait(&schedule, share)).await?,
        numbers: &measured_of(row.try_get("measured")?)?,
        hold: match held(tx, row, &flag.digest).await? {
            Yes(()) => None,
            No(why) | Unknown(why) => Some(why),
        },
        tried: last.map(|(_, tried)| tried),
        off: may_turn_off(row, &flag.digest)?,
    };
    let live_confirmed = row.try_get::<Option<&str>, _>("is_live")?.is_some();
    let step = match orchard_core::rollout::after_pause(&schedule, &given, live_confirmed) {
        Ok(step) => step,
        Err(PauseStop::Owner) => return Ok(FlagForecast::Owner),
        Err(PauseStop::Ended) => return Ok(FlagForecast::Ended),
        Err(PauseStop::Unchecked) => return Ok(FlagForecast::Unchecked(unknown)),
    };
    let mut reader_limited = false;
    let mut reader_busy = false;
    if step.reads {
        let (Some(reader), Some(policy)) = (reader, flag.reader) else {
            return Ok(FlagForecast::Unchecked(unknown));
        };
        if reader_kept(tx, row, &reader).await? {
            return Ok(FlagForecast::Owner);
        }
        match reader.may_dispatch(tx, project, policy).await? {
            Ok(()) => {}
            Err(log_readers::Stop::Limit) => reader_limited = true,
            Err(log_readers::Stop::Busy) => reader_busy = true,
            Err(log_readers::Stop::Owner(_)) => return Ok(FlagForecast::Owner),
            Err(log_readers::Stop::Blocked(_)) => return Ok(FlagForecast::Unchecked(unknown)),
        }
    }
    Ok(FlagForecast::Step(FlagAfterPause {
        id: flag.id.clone(),
        shown: on_screen(row)?,
        task: row.try_get("task")?,
        title: row.try_get("title")?,
        to: step.to,
        moves: step.moves,
        reads: step.reads,
        may_read_later: schedule.logs.is_some() && given.logs.left > 0,
        waits: if unread {
            orchard_core::rollout::WaitFor::Flag
        } else {
            step.waits
        },
        reader_limited,
        reader_busy,
    }))
}

/// A rollout with a step that waited for the owner only because a person opens flags there, whatever else
/// is in its way now.
#[derive(Clone, Debug, PartialEq)]
pub struct WaitingFlag {
    pub rollout: String,
    pub task: String,
    pub flag: String,
    pub title: String,
    /// How many percent would get it.
    pub to: f64,
    /// When the owner said yes to that step, if they did. Only a newer setting holds it.
    pub yes: Option<i64>,
}

/// The next step, if that is the one that waited.
fn waited_for(row: &SqliteRow) -> Result<Option<f64>> {
    let Some(waited) = row.try_get::<Option<f64>, _>("waited_for")? else {
        return Ok(None);
    };
    // Without a number the design itself asks before each step but the first.
    let schedule = schedule_of(row.try_get("schedule")?)?;
    let share = at_of(row)?.share;
    let goes = !schedule.watch.is_empty() || share <= 0.0;
    let next = schedule.after(share).map(|step| step.share);
    Ok(next.filter(|to| goes && is(*to, waited)))
}

pub(crate) async fn waiting(tx: &mut SqliteConnection, space: &str) -> Result<Vec<WaitingFlag>> {
    let rows = sqlx::query(&format!(
        "{COLUMNS} WHERE r.space=? AND r.ended IS NULL AND r.paused IS NULL AND r.is_off=0
        AND r.waited_for IS NOT NULL ORDER BY r.rowid"
    ))
    .bind(space)
    .fetch_all(tx)
    .await?;
    let mut all = Vec::new();
    for row in &rows {
        if let Some(to) = waited_for(row)? {
            all.push(WaitingFlag {
                rollout: row.try_get("id")?,
                task: row.try_get("task")?,
                flag: row.try_get("artifact")?,
                title: row.try_get("title")?,
                to,
                yes: yes_of(row)?,
            });
        }
    }
    Ok(all)
}

/// The owner did not let these go on, so they stand still until the owner says so at each.
pub(crate) async fn pause_these(
    tx: &mut SqliteConnection,
    space: &str,
    these: &[&str],
) -> Result<()> {
    sqlx::query(
        "UPDATE rollouts SET paused=turn+1, turn=turn+1 WHERE space=? AND ended IS NULL
        AND paused IS NULL AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(space)
    .bind(json(&these))
    .execute(tx)
    .await?;
    Ok(())
}

/// The last move that no reading has shown yet, with its number.
async fn last_move(
    tx: &mut SqliteConnection,
    space: &str,
    rollout: &str,
) -> Result<Option<(i64, Tried)>> {
    // How long its program took comes from the clock of the actions, which a demo does not turn.
    let row = sqlx::query(
        "SELECT m.number, m.was, m.becomes, m.tries, x.state,
            m.at+max(0,coalesce(x.ended_at-x.decided_at,0)) AS at
        FROM rollout_moves m JOIN artifact_actions x ON x.space=m.space AND x.id=m.action
        WHERE m.space=? AND m.rollout=? AND m.closed=0",
    )
    .bind(space)
    .bind(rollout)
    .fetch_optional(tx)
    .await?;
    let read = |row: SqliteRow| {
        let tried = Tried {
            from: row.try_get("was")?,
            to: row.try_get("becomes")?,
            ended: ended_as(row.try_get("state")?),
            tries: row.try_get("tries")?,
            at: row.try_get("at")?,
        };
        Ok((row.try_get("number")?, tried))
    };
    row.map(read).transpose()
}

const COLUMNS: &str = concat!(
    "SELECT r.*, t.project, t.title AS task_title, a.title, a.kind, a.theirs, a.digest AS kind_digest, a.fields, ", flag_ends::evidence!(), ", ",
    can_be_open!(),
    " AS may_be_open, ",
    looked_since!(),
    " AS looked_since, (",
    left_behind!(),
    " AND ",
    looked_since!(),
    " AND coalesce(r.seen,100)>0) AS unwatched,
        (SELECT max(m.number) FROM rollout_moves m WHERE m.space=r.space AND m.rollout=r.id) AS moved,
        (SELECT l.artifact FROM log_readers l WHERE l.space=r.space AND l.rollout=r.id) AS log
    FROM rollouts r
    JOIN tasks t ON t.space=r.space AND t.id=r.task
    JOIN artifacts a ON a.space=r.space AND a.id=r.artifact"
);

async fn row(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<Option<SqliteRow>> {
    let sql = format!("{COLUMNS} WHERE r.space=? AND r.id=?");
    let found = sqlx::query(&sql).bind(space).bind(id);
    found.fetch_optional(tx).await
}

/// A schedule that ended has no next step to explain a missing deployment reading.
/// The page needs the same evidence as a task that still waits for this flag.
async fn unread_place(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    share: Option<f64>,
) -> Result<Option<(String, Option<i64>)>> {
    let Some(place) = row.try_get::<Option<&str>, _>("place")? else {
        return Ok(None);
    };
    if row.try_get::<Option<&str>, _>("required_lines")?.is_none()
        || !matches!(
            row.try_get::<Option<&str>, _>("ended")?,
            None | Some("done")
        )
        || !share.is_some_and(|s| is(s, 100.0))
    {
        return Ok(None);
    }
    let last: Option<(String, Option<i64>, bool)> = sqlx::query_as(
        "SELECT title,read_at,why IS NOT NULL FROM artifacts WHERE space=?1 AND id=?2
        AND NOT EXISTS(SELECT 1 FROM flag_ends WHERE space=?1 AND rollout=?3 AND begun IS NOT NULL)",
    )
    .bind(row.try_get::<&str, _>("space")?)
    .bind(place)
    .bind(row.try_get::<&str, _>("id")?)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((title, read_at, failed)) = last else {
        return Ok(None);
    };
    let why = if failed {
        format!("Orchard could not read “{title}”.")
    } else {
        match live_now(tx, row, FlagWait::Everyone).await? {
            Live::MergeUnknown {
                lost_confirmation: false,
                ..
            } => return Ok(None),
            Live::MergeUnknown {
                why,
                lost_confirmation: true,
            } => {
                return Ok(Some((format!("Orchard waits because {why}"), None)));
            }
            Live::CannotTell(why) => format!("The rollout for “{title}” waits because {why}"),
            Live::Yes | Live::Not(_) | Live::NotMerged | Live::OwnerSays(_) => return Ok(None),
        }
    };
    Ok(Some((why, read_at)))
}

async fn view(tx: &mut SqliteConnection, row: &SqliteRow) -> Result<RolloutView> {
    let (space, id): (&str, String) = (row.try_get("space")?, row.try_get("id")?);
    let moves = sqlx::query(
        "SELECT m.*, x.state, x.says FROM rollout_moves m
        JOIN artifact_actions x ON x.space=m.space AND x.id=m.action
        WHERE m.space=? AND m.rollout=? ORDER BY m.number DESC LIMIT ?",
    )
    .bind(space)
    .bind(&id)
    .bind(MOST_MOVES)
    .fetch_all(&mut *tx)
    .await?;
    let moves = moves.iter().map(|one| {
        let why = read(one.try_get("why")?)?;
        Ok(MoveView {
            action: one.try_get("action")?,
            was: one.try_get("was")?,
            becomes: one.try_get("becomes")?,
            crossed: match why {
                Next::Off(crossed) => crossed,
                _ => None,
            },
            at: one.try_get("at")?,
            seen_at: one.try_get("seen_at")?,
            ended: ended_as(one.try_get("state")?),
            says: one.try_get("says")?,
        })
    });
    let ended = match row.try_get::<Option<&str>, _>("ended")? {
        None => None,
        Some(name) => {
            let known = ENDS.iter().find(|(_, its)| *its == name);
            let other = || Error::Decode(format!("no rollout ends with {name}").into());
            let (how, _) = known.ok_or_else(other)?;
            Some((*how, row.try_get("ended_by")?, row.try_get("ended_at")?))
        }
    };
    let stands: Option<&str> = row.try_get("stands")?;
    let stands = stands.map(|text| Ok::<_, Error>((read(text)?, row.try_get("stands_since")?)));
    let mut needs = needs(tx, row).await?;
    let mut at = at_of(row)?;
    at.next = has_yes(tx, row).await?;
    let logs = match Reader::read(tx, space, &id).await? {
        Some(reader) => {
            if reader.kept && matches!(stands, Some(Ok((Next::Asks(Ask::LogsUnknown(_)), _)))) {
                let task = About::Task(row.try_get("task")?);
                needs = needs_person::held(tx, space, Action::Start, task)
                    .await?
                    .or(needs);
            }
            Some(reader.view(tx).await?)
        }
        None => None,
    };
    let seen = observed(row)?.0;
    Ok(RolloutView {
        place_rest: crate::artifacts::place_rest_in(tx, space, row.try_get("artifact")?).await?,
        unread_place: unread_place(tx, row, seen).await?,
        logs,
        last_report: from_json(row.try_get("missing_since")?)?,
        needs,
        id,
        task: row.try_get("task")?,
        project: row.try_get("project")?,
        publication: row.try_get("publication")?,
        flag: row.try_get("artifact")?,
        flag_title: row.try_get("title")?,
        flag_source: row.try_get("theirs")?,
        place: row.try_get("place")?,
        numbers: from_json(row.try_get("numbers")?)?,
        schedule: schedule_of(row.try_get("schedule")?)?,
        says: row.try_get("says")?,
        digest: row.try_get("digest")?,
        by: row.try_get("set_by")?,
        set_at: row.try_get("set_at")?,
        ended,
        turn: row.try_get("turn")?,
        at,
        seen,
        may_be_open: row.try_get("may_be_open")?,
        unwatched: row.try_get("unwatched")?,
        paused: row.try_get::<Option<i64>, _>("paused")?.is_some(),
        shown: on_screen(row)?,
        stands: stands.transpose()?,
        measured: measured_of(row.try_get("measured")?)?,
        moves: moves.collect::<Result<_>>()?,
        found: row.try_get("found")?,
    })
}

/// How the flag is after the look that was made for this.
struct There {
    version: String,
    share: Option<f64>,
    as_agreed: bool,
}

fn may_turn_off(row: &SqliteRow, digest: &str) -> Result<Off> {
    Ok(
        if row.try_get("off_by_owner")? || off_of(row.try_get("digest")?) == off_of(digest) {
            Off::Agreed
        } else {
            Off::Changed
        },
    )
}

/// The part of [`MayMove::digest`] about turning it off.
fn off_of(digest: &str) -> &str {
    digest.rsplit(' ').next().unwrap_or_default()
}

async fn there(
    tx: &mut SqliteConnection,
    space: &str,
    flag: &str,
    (look, way): (Option<i64>, Option<Way<'_>>),
) -> Result<Option<There>> {
    let now = sqlx::query(concat!(
        "SELECT version, fields, ",
        flag_ends::evidence!(),
        " FROM artifacts a WHERE space=? AND id=?",
    ))
    .bind(space)
    .bind(flag)
    .fetch_one(tx)
    .await?;
    let kept: i64 = now.try_get("flag_look")?;
    let version = now.try_get("version")?;
    let fields: String = now.try_get("fields")?;
    let readable = flag_ends::observation(&now)? == flag_ends::Observation::Present;
    if look.is_some_and(|look| look != kept) {
        return Ok(None);
    }
    let readable = readable && look.is_some();
    let Some(way) = way.filter(|_| readable) else {
        return Ok(Some(There {
            version,
            share: None,
            as_agreed: true,
        }));
    };
    let fields = values(&fields)?;
    let share = way.share.now(&fields);
    Ok(Some(There {
        version,
        share,
        as_agreed: share.is_some() && way.is_as_agreed(&fields),
    }))
}

/// The schedule can have seen an older reading. Only a matching look number can reuse
/// its answer. For a newer look the artifact type supplied the percentage with the reading itself.
fn observed(row: &SqliteRow) -> Result<(Option<f64>, bool)> {
    if flag_ends::observation(row)? != flag_ends::Observation::Present {
        return Ok((None, false));
    }
    let look: i64 = row.try_get("flag_look")?;
    if row.try_get::<Option<i64>, _>("seen_look")? == Some(look) {
        return Ok((row.try_get("seen")?, row.try_get("as_agreed")?));
    }
    let share = row.try_get("flag_share")?;
    let Some(expected) = row.try_get::<Option<&str>, _>("expects")? else {
        return Ok((share, false));
    };
    let (digest, expected, shows): (String, String, BTreeMap<String, String>) =
        from_json(expected)?;
    let fields = values(row.try_get("fields")?)?;
    let agrees = digest == row.try_get::<&str, _>("kind_digest")?
        && agrees(&values(&expected)?, &shows, &fields);
    Ok((share, agrees))
}

/// A flag can reach 100% before every change runs. Keep its actual share for
/// "on for some", but only the whole task can release "on for everyone".
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    pub share: Option<f64>,
    /// An unreadable deployment blocks a start without retracting what was last known.
    pub everyone: Evidence,
}

impl Reach {
    fn observe(&mut self, share: Option<f64>) {
        self.share = self.share.zip(share).map(|(was, now)| was.min(now));
        self.everyone = self.everyone.both(match share {
            Some(value) if is(value, 100.0) => Yes(()),
            Some(_) => No(()),
            None => Unknown(()),
        });
    }
}

/// One transaction supplies both the report and the test of it at handout.
/// For each flag of the latest approval only its latest schedule speaks.
pub(crate) async fn current(
    tx: &mut SqliteConnection,
    space: &str,
    board: &Board,
) -> Result<BTreeMap<String, Reach>> {
    let rows = sqlx::query(concat!(
        "SELECT r.space,r.task,r.id,r.ended,r.seen,r.as_agreed,r.seen_look,r.expects,r.place,r.required_lines,r.is_live,
        a.digest AS kind_digest,a.fields,e.begun,e.over,",
        flag_ends::evidence!(),
        "
        FROM rollouts r JOIN artifacts a ON a.space=r.space AND a.id=r.artifact
        LEFT JOIN flag_ends e ON e.space=r.space AND e.rollout=r.id
        WHERE r.space=?1 AND r.publication=(SELECT max(publication) FROM rollouts
            WHERE space=?1 AND task=r.task)
        AND NOT EXISTS (SELECT 1 FROM rollouts n WHERE n.space=r.space AND n.task=r.task
            AND n.publication=r.publication AND n.artifact=r.artifact AND n.rowid>r.rowid)"
    ))
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = BTreeMap::new();
    for row in &rows {
        let reach = all.entry(row.try_get("task")?).or_insert(Reach {
            share: Some(100.0),
            everyone: Yes(()),
        });
        let (share, agreed) = observed(row)?;
        let known = matches!(
            flag_ends::observation(row)?,
            flag_ends::Observation::Gone | flag_ends::Observation::Present
        );
        let begun = row.try_get::<Option<i64>, _>("begun")?.is_some();
        let watched = matches!(
            row.try_get::<Option<&str>, _>("ended")?,
            None | Some("done")
        );
        let now = if !watched || !known {
            None
        } else if begun {
            let deployed = flag_ends::deployment_now(tx, space, row.try_get("id")?, board).await?;
            let gone = flag_ends::observation(row)? == flag_ends::Observation::Gone;
            let flag = if gone {
                flag_end::Flag::Gone
            } else {
                flag_end::Flag::There {
                    share,
                    as_agreed: agreed,
                }
            };
            let stretch = flag_end::Stretch {
                live: deployed == Some(true),
                gone,
            };
            if stretch.everyone(flag) {
                Some(100.0)
            } else if deployed.is_none() {
                None
            } else {
                share.filter(|s| agreed || *s <= 0.0)
            }
        } else {
            share.filter(|s| agreed || *s <= 0.0)
        };
        reach.observe(now);
        if now.is_some_and(|share| is(share, 100.0))
            && !begun
            && row.try_get::<Option<&str>, _>("required_lines")?.is_some()
        {
            let ready = match live(tx, row, FlagWait::Everyone, board).await? {
                Live::Yes => Yes(()),
                Live::NotMerged | Live::Not(_) => No(()),
                Live::MergeUnknown { .. } | Live::CannotTell(_) | Live::OwnerSays(_) => Unknown(()),
            };
            reach.everyone = reach.everyone.both(ready);
        }
    }
    Ok(all)
}

/// Who gets the flags of the task of this one, for whoever waits for that. It counts as long as
/// Orchard watches them. Who has something else than the design says does not have it, and nobody knows then
/// who does. Of a flag that no code asks for any more everyone has the new way, also if
/// somebody turned it off at its source since.
pub(crate) async fn report_flags(
    tx: &mut SqliteConnection,
    space: &str,
    rollout: &str,
) -> Result<()> {
    let Some(of) = row(tx, space, rollout).await? else {
        return Ok(());
    };
    let (task, project): (String, String) = (of.try_get("task")?, of.try_get("project")?);
    let board = Board::read(tx, space).await?;
    let known = board.find(&task).ok_or(Error::RowNotFound)?;
    let (flag, result) = (known.flag.clone(), known.counted().map(str::to_owned));
    let source = Source::Connector(CONNECTOR);
    let about = (&*project, Some(&*task));
    let Some(reach) = known.rollout else {
        return words::cannot_read(tx, space, source, about, None).await;
    };
    let (Some(flag), Some(result)) = (flag, result) else {
        return Ok(());
    };
    let on_for = reach.share.map(percent);
    let mut points = Vec::new();
    if let Some(share) = reach.share {
        points.push((Point::FlagSome, share > 0.0));
    } else {
        words::cannot_read(tx, space, source, about, Some(Point::FlagSome)).await?;
    }
    if let Some(everyone) = reach.everyone.report() {
        points.push((Point::FlagEveryone, everyone));
    } else {
        words::cannot_read(tx, space, source, about, Some(Point::FlagEveryone)).await?;
    }
    if points.is_empty() {
        return Ok(());
    }
    let says = Report {
        space,
        task: &task,
        source,
        result: &result,
        flag: Some(&flag),
        points: &points,
        on_for: on_for.as_deref(),
        proof: rollout,
        first: false,
    };
    words::report(tx, says).await?;
    Ok(())
}

impl Store {
    /// The changes the owner can count as merged beside the tap for a flag.
    pub async fn merged_for_flags(
        &self,
        space: &str,
        task: &str,
        revision: i64,
    ) -> Result<BTreeSet<String>> {
        let mut tx = self.0.begin().await?;
        let mut merged = BTreeSet::new();
        if let Ok(named) = lines::named(&mut tx, space, (task, revision)).await? {
            let board = Board::read(&mut tx, space).await?;
            for (change, line) in named.changes.into_iter().zip(named.lines) {
                if let Some(id) = line
                    && let Yes(_) = merged_for_flag(&mut tx, space, task, &board, &id).await?
                {
                    merged.insert(change.name);
                }
            }
        }
        Ok(merged)
    }

    /// Whether the change that a flag of this task waits for is merged.
    pub async fn is_merged(&self, space: &str, task: &str) -> Result<bool> {
        let mut tx = self.0.begin().await?;
        let board = Board::read(&mut tx, space).await?;
        Ok(matches!(
            merged(&mut tx, space, task, &board).await?,
            Yes(_)
        ))
    }

    /// Why nobody can let Orchard move a flag of this task now, whatever its design says.
    pub async fn holds_task(&self, space: &str, task: &str) -> Result<Option<Refusal>> {
        let mut tx = self.0.begin().await?;
        Touches::Task(task).refused(&mut tx, space).await
    }

    pub async fn rollout(&self, space: &str, id: &str) -> Result<Option<RolloutView>> {
        let all = self.rollouts_where(space, "r.id=?2", Some(id)).await?;
        Ok(all.into_iter().next())
    }

    /// See the function of the same name.
    pub async fn report_flags(&self, space: &str, rollout: &str) -> Result<()> {
        let mut tx = self.write().await?;
        self::report_flags(&mut tx, space, rollout).await?;
        tx.commit().await
    }

    /// What another yes for a flag of this task rests on.
    pub async fn flags_before(&self, space: &str, task: &str) -> Result<Vec<FlagBefore>> {
        let mut tx = self.0.begin().await?;
        flags_before(&mut tx, space, task).await
    }

    /// Those that Orchard moves now, the oldest first.
    pub async fn rollouts(&self, space: &str) -> Result<Vec<RolloutView>> {
        self.rollouts_where(space, "r.ended IS NULL AND ?2 IS NULL", None)
            .await
    }

    /// Those whose right only an older Orchard ended, also if nobody has the flag. They are looked at, or
    /// nobody would hear that somebody has it.
    pub async fn rollouts_left_behind(&self, space: &str) -> Result<Vec<RolloutView>> {
        self.rollouts_where(space, &format!("{LEFT_BEHIND} AND ?2 IS NULL"), None)
            .await
    }

    /// The same as [`Self::rollouts`], and only those of there.
    pub async fn rollouts_there(
        &self,
        space: &str,
        of: RolloutsOf<'_>,
    ) -> Result<Vec<RolloutView>> {
        let (open, which, id) = of.sql();
        self.rollouts_where(space, &format!("{open}{which}"), Some(&id))
            .await
    }

    /// Who has the flag by a look that moves nothing, for a tap that would end its right, or for one
    /// [left behind](Self::rollouts_left_behind). Says whether that is news. `look` is `None` if nobody
    /// could look.
    pub async fn saw_flag(
        &self,
        space: &str,
        rollout: &str,
        (look, way): (Option<i64>, Option<Way<'_>>),
        now: i64,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let Some(row) = row(&mut tx, space, rollout).await? else {
            return Ok(false);
        };
        let flag: &str = row.try_get("artifact")?;
        let Some(there) = there(&mut tx, space, flag, (look, way)).await? else {
            return Ok(false);
        };
        let is_news = row.try_get::<Option<f64>, _>("seen")? != there.share;
        if row.try_get::<Option<&str>, _>("ended")?.is_none() {
            let digest = row.try_get("kind_digest")?;
            sqlx::query("UPDATE rollouts SET seen=?3, as_agreed=?4, seen_look=?5, expects=?6 WHERE space=?1 AND id=?2")
                .bind(space)
                .bind(rollout)
                .bind(there.share)
                .bind(there.as_agreed)
                .bind(look)
                .bind(way.map(|way|way.expects(digest)))
                .execute(&mut *tx)
                .await?;
            // In the same step, or whoever waits for the flag could still begin.
            report_flags(&mut tx, space, rollout).await?;
            tx.commit().await?;
            return Ok(is_news);
        }
        let is_first = !row.try_get::<bool, _>("looked_since")?;
        let before = flags_before(&mut tx, space, row.try_get("task")?).await?;
        let before = before.iter().find(|one| one.rollout == rollout);
        let read_to = before.and_then(|before| before.at).map(|at| at.read_to);
        // Nobody has it, so as with a flag that Orchard moves, no number until now says anything about it.
        // If somebody can have it, every number from now on does, also after the clock was set back.
        let read_to = match there.share {
            Some(share) if share <= 0.0 => Some(now),
            _ => read_to.map(|read_to| read_to.min(now)),
        };
        // An end in the future is from before the clock was set back.
        let saw = sqlx::query(&format!(
            "UPDATE rollouts AS r SET seen=?3, seen_look=?6, asked_at=?4, ended_at=min(ended_at,?4-1),
            read_to=coalesce(?5,read_to) WHERE space=?1 AND id=?2 AND {LEFT_BEHIND}"
        ))
        .bind(space)
        .bind(rollout)
        .bind(there.share)
        .bind(now)
        .bind(read_to)
        .bind(look)
        .execute(&mut *tx)
        .await?;
        let is_told = saw.rows_affected() > 0 && (is_news || is_first);
        if is_told {
            // An open page asks what changed, and the look itself can be the same as the one before.
            sqlx::query(
                "INSERT INTO changes (space, project) SELECT space, project FROM tasks
                WHERE space=? AND id=?",
            )
            .bind(space)
            .bind(row.try_get::<&str, _>("task")?)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(is_told)
    }

    /// The rights of the newest approval that has any, and flags still left behind. A new right
    /// replaces the warning about an older Orchard, but keeps the owner's earlier decisions in view.
    pub async fn rollouts_of(&self, space: &str, task: &str) -> Result<Vec<RolloutView>> {
        let which = format!(
            "r.task=?2 AND (r.publication=(SELECT max(publication) FROM rollouts
            WHERE space=?1 AND task=?2) OR {LEFT_BEHIND}
            OR r.ended='done' AND EXISTS (SELECT 1 FROM flag_ends e
                WHERE e.space=r.space AND e.rollout=r.id AND e.over IS NULL)) AND NOT ({} AND EXISTS (SELECT 1 FROM rollouts n
            WHERE n.space=r.space AND n.task=r.task AND n.artifact=r.artifact AND n.rowid>r.rowid))",
            ended_by_older!()
        );
        self.rollouts_where(space, &which, Some(task)).await
    }

    async fn rollouts_where(
        &self,
        space: &str,
        which: &str,
        id: Option<&str>,
    ) -> Result<Vec<RolloutView>> {
        let mut tx = self.0.begin().await?;
        let sql = format!("{COLUMNS} WHERE r.space=?1 AND {which} ORDER BY r.rowid");
        let rows = sqlx::query(&sql).bind(space).bind(id);
        let rows = rows.fetch_all(&mut *tx).await?;
        let mut all = Vec::with_capacity(rows.len());
        for row in &rows {
            all.push(view(&mut tx, row).await?);
        }
        Ok(all)
    }

    /// Decides with what was just read, and saves a move as running before its program starts.
    pub async fn move_on(
        &self,
        space: &str,
        looked: Looked<'_>,
        pass: FlagPass,
        now: i64,
    ) -> Result<FlagMove> {
        let mut tx = self.write().await?;
        let Some(row) = row(&mut tx, space, looked.rollout).await? else {
            return Ok(FlagMove::Stale);
        };
        let ended: Option<&str> = row.try_get("ended")?;
        if ended.is_some() || row.try_get::<i64, _>("turn")? != looked.turn {
            return Ok(FlagMove::Stale);
        }
        let flag: &str = row.try_get("artifact")?;
        // Nothing is done to a draft by itself. No artifact type has both, but its files can change.
        let is_draft = drafted(&mut tx, space, flag, looked.kind).await? != Drafted::No;
        let way = looked.way.filter(|_| !is_draft);
        let looked = Looked { way, ..looked };
        let seen = (looked.flag, looked.way);
        let Some(there) = there(&mut tx, space, flag, seen).await? else {
            return Ok(FlagMove::Stale);
        };
        let schedule = schedule_of(row.try_get("schedule")?)?;
        let wait = flag_wait(&schedule, there.share);
        let mut live = live_now(&mut tx, &row, wait).await?;
        if looked.place == AtPlace::Failed && live == Live::Yes {
            live = Live::CannotTell("Nobody could look there now.".into());
        }
        let State {
            last,
            stood,
            lost,
            reader,
            logs,
        } = state(&mut tx, &row, &schedule, now).await?;
        let reports = looked.measured.unwrap_or_default();
        let values: Vec<_> = reports
            .iter()
            .map(|report| match report {
                Some(Measurement::Values(one)) => Some(*one),
                Some(Measurement::EmptyUntil(_)) | None => None,
            })
            .collect();
        let mut given = Now {
            now,
            at: stood,
            logs,
            share: there.share,
            as_agreed: there.as_agreed,
            live: &live,
            numbers: &values,
            hold: match held(&mut tx, &row, looked.digest).await? {
                Yes(()) => None,
                No(why) | Unknown(why) => Some(why),
            },
            tried: last.map(|(_, tried)| tried),
            off: match looked.way {
                None => Off::Impossible,
                Some(_) => may_turn_off(&row, looked.digest)?,
            },
        };
        if looked.measured.is_none()
            && !schedule.watch.is_empty()
            && may_be_open(given.share, &given.at, given.tried.as_ref())
        {
            return Ok(FlagMove::LookAtNumbers);
        }
        let (at, mut said) = next(&schedule, &given);
        // Keep the look, including the share and the clocks for missing numbers.
        // Only the write or the start of a reader has to wait.
        if crate::artifacts::place_rest_in(&mut tx, space, flag)
            .await?
            .is_some()
        {
            // Someone can open a flag before the schedule sees it. A live Off
            // asks its source even when the schedule last recorded zero.
            if pass.live_off(stood.off)
                && given.off == Off::Agreed
                && !given
                    .tried
                    .is_some_and(|tried| tried.ended == Ended::Running)
            {
                if !matches!(said, Next::Off(_)) {
                    said = Next::Off(None);
                }
            } else if matches!(said, Next::Up(_) | Next::Off(_) | Next::Reads(_)) {
                said = Next::Stands(Why::Hold(Hold::NeedsPerson));
            }
        }
        let mut reading = None;
        // A log reader cannot be started by hand. Give the owner the step instead, before
        // fetching the log. Taking the setting away does not answer that question.
        if let (Next::Reads(to), Some(reader)) = (&said, &reader)
            && reader_kept(&mut tx, &row, reader).await?
        {
            if !reader.kept {
                sqlx::query("UPDATE log_readers SET kept=1 WHERE space=? AND rollout=?")
                    .bind(space)
                    .bind(looked.rollout)
                    .execute(&mut *tx)
                    .await?;
            }
            said = Next::Asks(Ask::LogsUnknown(*to));
        }
        if matches!(said, Next::Reads(_))
            && let Some(log) = row.try_get::<Option<&str>, _>("log")?
            && crate::artifacts::place_rest_in(&mut tx, space, log)
                .await?
                .is_some()
        {
            said = Next::Stands(Why::Hold(Hold::NeedsPerson));
        }
        if matches!((&said, looked.logs), (Next::Reads(_), LogsHere::Coming)) {
            said = Next::Stands(Why::LogsAreFetched);
        }
        if let (Next::Reads(_), Some(reader)) = (&said, &reader) {
            let fetched = match looked.logs {
                LogsHere::Here(fetched) if fetched.from == at.since => fetched,
                _ => return Ok(FlagMove::LookAtLogs(at.since)),
            };
            if let Ok((_, place)) = fetched.agent {
                let log = row.try_get("log")?;
                let current = crate::artifacts::place_in(&mut tx, space, log).await?;
                if crate::log_readers::log_rest(place, &current).is_some() {
                    return Ok(FlagMove::LookAtLogs(at.since));
                }
            }
            let project: &str = row.try_get("project")?;
            let agent = reader.may_begin(&mut tx, project, &fetched).await?;
            let failed = given.logs.last.filter(|last| last.says == Says::CannotTell);
            let read = Read {
                says: match agent {
                    Err(_) => Says::CannotTell,
                    Ok(_) => Says::Reads,
                },
                until: fetched.until,
                at: now,
                tries: failed.map_or(0, |last| last.tries) + 1,
            };
            given.logs.last = Some(read);
            said = next(&schedule, &given).1;
            reading = Some((read, agent));
        }
        // A deployment or merge can invalidate an answer between the look
        // and this decision. It is stale, not an unreadable source to wait on.
        if matches!(said, Next::Stands(Why::FlagUnknown))
            && looked.flag.is_some()
            && crate::artifacts::stale_look(&mut tx, space, flag).await?
        {
            return Ok(FlagMove::Stale);
        }
        if matches!(said, Next::Stands(Why::CannotTellLive(_)))
            && matches!(looked.place, AtPlace::Looked(_))
            && let Some(place) = row.try_get::<Option<&str>, _>("place")?
            && crate::artifacts::stale_look(&mut tx, space, place).await?
        {
            return Ok(FlagMove::LookAtPlace);
        }
        // Whoever waits for the change asks for it as well, or it would wait for a look by chance.
        let needs_place = matches!(
            said,
            Next::Up(_) | Next::Stands(Why::NotLive(_) | Why::CannotTellLive(_))
        );
        if needs_place && !place_is_fresh(&mut tx, &row, looked.place).await? {
            return Ok(FlagMove::LookAtPlace);
        }
        // Only a reading says that it happened. Off is that as well.
        if let Some((number, tried)) = last
            && given
                .tried
                .is_some_and(|tried| tried.ended != Ended::Running)
            && there.share.is_some_and(|share| is(share, tried.to))
        {
            close(&mut tx, (space, looked.rollout), number, Some(now)).await?;
        }
        let stands: Option<&str> = row.try_get("stands")?;
        let since = match stands.map(read).transpose()? {
            Some(before) if is_same(&before, &said) => row.try_get("stands_since")?,
            _ => now,
        };
        let done = matches!(said, Next::Done).then_some("done");
        let previous: BTreeMap<String, i64> = from_json(row.try_get("missing_since")?)?;
        let mut clocks = BTreeMap::new();
        if done.is_none() && may_be_open(given.share, &at, given.tried.as_ref()) {
            let numbers: Vec<String> = from_json(row.try_get("numbers")?)?;
            for (index, id) in numbers.into_iter().enumerate() {
                let report = reports.get(index).copied().flatten();
                let heard = last_report(previous.get(&id).copied(), report, now);
                clocks.insert(id, heard);
            }
        }
        let warnings = |clocks: &BTreeMap<String, i64>, time| {
            clocks
                .iter()
                .filter(|(_, since)| overdue(**since, time))
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>()
        };
        if warnings(&previous, stood.asked_at) != warnings(&clocks, now) {
            sqlx::query("INSERT INTO changes (space, project) VALUES (?, ?)")
                .bind(space)
                .bind(row.try_get::<&str, _>("project")?)
                .execute(&mut *tx)
                .await?;
        }
        let waits = match said {
            Next::Asks(Ask::NextStep(to)) if given.hold == Some(Hold::NeedsPerson) => Some(to),
            _ if lost => schedule.after(at.share).map(|step| step.share),
            _ => None,
        };
        let digest = row.try_get("kind_digest")?;
        sqlx::query(
            "UPDATE rollouts SET share=?3, since=?4, read_to=?5, is_off=?6, next=?7, asked_at=?8,
            stands=?9, stands_since=?10, measured=?11, turn=turn+1, ended=?12,
            ended_at=iif(?12 IS NULL,NULL,?8), seen=?13, as_agreed=?14, waited_for=coalesce(?15,waited_for), seen_look=?16, expects=?17, missing_since=?18
            WHERE space=?1 AND id=?2",
        )
        .bind(space)
        .bind(looked.rollout)
        .bind(at.share)
        .bind(at.since)
        .bind(at.read_to)
        .bind(at.off)
        .bind(at.next)
        .bind(now)
        .bind(json(&stored(&said)))
        .bind(since)
        .bind(measured_json(&values))
        .bind(done)
        .bind(there.share)
        .bind(there.as_agreed)
        .bind(waits)
        .bind(looked.flag)
        .bind(looked.way.map(|way| way.expects(digest)))
        .bind(json(&clocks))
        .execute(&mut *tx)
        .await?;
        let seen = match there.share {
            None if there.as_agreed => flag_end::Flag::Unknown,
            share => flag_end::Flag::There {
                share,
                as_agreed: there.as_agreed,
            },
        };
        let over = done.map(|_| at.since);
        let rollout = (space, looked.rollout);
        flag_ends::was_seen(&mut tx, rollout, (looked.way, seen), over, now).await?;
        let mut handed = None;
        if let Some(reader) = &reader {
            let waits_since = reader.waits_since;
            let waits_since = match &said {
                Next::Stands(Why::LogsAreFetched | Why::LogsAreRead | Why::LogsUnknown(_))
                | Next::Asks(Ask::LogsUnknown(_)) => waits_since.or(Some(now)),
                // It can pass, and says nothing about the logs.
                Next::Stands(Why::FlagUnknown | Why::NumberUnknown(_)) => waits_since,
                _ => None,
            };
            reader.waits(&mut tx, waits_since).await?;
            // After what changes the step, because that stops whoever reads.
            if let Some((read, agent)) = &reading {
                let step = (at.share, at.since);
                let agent = agent.as_ref().copied().map_err(|why| &**why);
                let begun = reader.begin(&mut tx, step, *read, agent);
                handed = begun.await?;
            }
        }
        if let Some(handed) = handed {
            tx.commit().await?;
            return Ok(FlagMove::Reads(handed));
        }
        let moved = match &said {
            Next::Up(to) => {
                begin_move(&mut tx, &row, &looked, &there, (at, *to, &said), now).await?
            }
            Next::Off(_) => {
                begin_move(&mut tx, &row, &looked, &there, (at, 0.0, &said), now).await?
            }
            Next::Stands(Why::Watching { .. })
                if last.is_none() && at.read_to > given.at.read_to && at.read_to == at.since =>
            {
                FlagMove::LookAgain
            }
            _ => FlagMove::Stands,
        };
        tx.commit().await?;
        Ok(moved)
    }

    /// Records permission before the program can write. For an artifact type that asks, this is its last
    /// question. Otherwise it is before launch. Turning off needs only that it still counts.
    pub async fn may_still_move(
        &self,
        space: &str,
        action: &str,
        pass: FlagPass,
        now: i64,
    ) -> Result<bool> {
        self.before_request(async |tx| {
            let found = sqlx::query(&format!(
                "{COLUMNS} JOIN rollout_moves m ON m.space=r.space AND m.rollout=r.id
                JOIN artifact_actions x ON x.space=m.space AND x.id=m.action
                WHERE r.space=? AND x.id=? AND x.state='running' AND m.closed=0
                AND r.ended IS NULL AND x.version=a.version AND a.gone=0"
            ))
            .bind(space)
            .bind(action)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(row) = found else {
                return Ok(false);
            };
            let (to, number): (f64, i64) = sqlx::query_as(
                "SELECT becomes, number FROM rollout_moves WHERE space=? AND action=? AND rollout=?",
            )
            .bind(space)
            .bind(action)
            .bind(row.try_get::<&str, _>("id")?)
            .fetch_one(&mut *tx)
            .await?;
            let digest: String = row.try_get("digest")?;
            if !pass.live_off(to <= 0.0) && crate::artifacts::place_rest_in(tx, space, row.try_get("artifact")?).await?.is_some() {
                return Ok(false);
            }
            // A step of the right before is none of this one.
            let goes = to <= 0.0
                || number > 0
                    && !row.try_get::<bool, _>("is_off")?
                    && flag_ends::observation(&row)?==flag_ends::Observation::Present
                    && matches!(live_now(tx,&row,FlagWait::Increase).await?,Live::Yes)
                    && match held(tx, &row, &digest).await? {
                        Yes(()) => true,
                        // The owner tapped for exactly this step.
                        No(Hold::NeedsPerson) if has_yes(tx, &row).await? => true,
                        // No look has seen that yet, and the owner can end it before the next one.
                        No(Hold::NeedsPerson) => {
                            sqlx::query("UPDATE rollouts SET waited_for=? WHERE space=? AND id=?")
                                .bind(to)
                                .bind(space)
                                .bind(row.try_get::<&str, _>("id")?)
                                .execute(&mut *tx)
                                .await?;
                            false
                        }
                        No(_) | Unknown(_) => false,
                    };
            if goes {
                sqlx::query("UPDATE artifact_actions SET decided_at=? WHERE space=? AND id=?")
                    .bind(now)
                    .bind(space)
                    .bind(action)
                    .execute(tx)
                    .await?;
            }
            Ok(goes)
        })
        .await
    }

    /// The right for a design that is approved already.
    pub async fn let_move(
        &self,
        tap: Tap<'_>,
        task: &str,
        (publication, revision): (i64, i64),
        rights: &[MayMove<'_>],
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let what = json(&("let move", task, publication, revision)) + &moves(rights);
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let is_newest: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM publications p WHERE space=?1 AND task=?2 AND number=?3
                AND revision=?4 AND NOT EXISTS (SELECT 1 FROM publications n
                    WHERE n.space=?1 AND n.task=?2 AND n.number>?3)
                AND NOT EXISTS (SELECT 1 FROM approvable r
                    WHERE r.space=?1 AND r.task=?2 AND r.number>?4))",
        )
        .bind(space)
        .bind(task)
        .bind(publication)
        .bind(revision)
        .fetch_one(&mut *tx)
        .await?;
        if !is_newest || rights.is_empty() {
            return Ok(Refusal::Outdated.into());
        }
        if let Err(refusal) =
            begin(&mut tx, tap, task, (publication, revision), rights, true).await?
        {
            return Ok(refusal.into());
        }
        let project = project_of(&mut tx, space, task).await?;
        tap.record(&mut tx, &what, task, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// What the owner wants. Pausing and turning off count whatever changed on screen since. With
    /// anything else more people can get the flag, or nobody watches it any more.
    pub async fn tap_rollout(
        &self,
        tap: Tap<'_>,
        id: &str,
        wants: RolloutTap<'_>,
        now: i64,
    ) -> Result<Tapped<FlagPass>> {
        let space = tap.space;
        let what = json(&match wants {
            RolloutTap::Pause => ("rollout", id, "pause", "", ""),
            RolloutTap::GoOn(shown) => ("rollout", id, "go on", "", shown),
            RolloutTap::Yes { asks, shown } => ("rollout", id, "yes", asks, shown),
            RolloutTap::Off => ("rollout", id, "off", "", ""),
            RolloutTap::Leave(shown) => ("rollout", id, "leave", "", shown),
        });
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let Some(row) = row(&mut tx, space, id).await? else {
            return Ok(Refusal::Missing.into());
        };
        // The owner can say that they move a flag that was left behind. That is no right for anybody.
        let answers = matches!(wants, RolloutTap::Leave(_)) && row.try_get("unwatched")?;
        if !answers && row.try_get::<Option<&str>, _>("ended")?.is_some() {
            return Ok(Refusal::Outdated.into());
        }
        if let RolloutTap::GoOn(shown) | RolloutTap::Yes { shown, .. } | RolloutTap::Leave(shown) =
            wants
            && shown != on_screen(&row)?
        {
            return Ok(Refusal::Outdated.into());
        }
        let mut pass = FlagPass::Schedule;
        let wait = match wants {
            RolloutTap::GoOn(_) | RolloutTap::Yes { .. } => {
                wait_to_schedule(&mut tx, space, row.try_get("artifact")?).await?
            }
            RolloutTap::Off | RolloutTap::Pause | RolloutTap::Leave(_) => None,
        };
        let mut at = at_of(&row)?;
        let mut paused: Option<i64> = row.try_get("paused")?;
        let mut is_live: Option<String> = row.try_get("is_live")?;
        let mut by_owner: bool = row.try_get("off_by_owner")?;
        let mut left = None;
        match wants {
            RolloutTap::Pause => paused = Some(row.try_get::<i64, _>("turn")? + 1),
            RolloutTap::GoOn(_) => {
                if let Some(why) = wait {
                    return Ok(why.into());
                }
                paused = None;
            }
            RolloutTap::Leave(_) => left = Some("left"),
            RolloutTap::Off => {
                pass = FlagPass::OffTap;
                (at.off, by_owner) = (true, true);
                // Somebody else can have opened it, and then it is not what Orchard gave.
                let last = last_move(&mut tx, space, id).await?;
                let most = open_at_most(None, &at, last.as_ref().map(|(_, tried)| tried));
                at.share = most.max(open_now(&row)?);
                close_last(&mut tx, (space, id)).await?;
            }
            RolloutTap::Yes { asks: shown, .. } => {
                let stands: Option<&str> = row.try_get("stands")?;
                let asked = stands.map(read).transpose()?;
                let asked =
                    asked.map(|asked| Ok::<_, Error>((asked, row.try_get("stands_since")?)));
                let asked = asked.transpose()?;
                let asked = asked.filter(|asked| asks(asked).as_deref() == Some(shown));
                let Some((Next::Asks(asked), _)) = asked else {
                    return Ok(Refusal::Outdated.into());
                };
                if let Some(why) = wait {
                    if !matches!(asked, Ask::MayTurnOff(_)) {
                        return Ok(why.into());
                    }
                    pass = FlagPass::OffTap;
                }
                match asked {
                    Ask::IsLive(ref change) => is_live = Some(change.clone()),
                    Ask::NextStep(_) | Ask::LogsFound(_) | Ask::LogsUnknown(_) => at.next = true,
                    Ask::Again(_) => (at.off, by_owner, at.share) = (false, false, 0.0),
                    Ask::MovedByHand(share) => {
                        (at.off, by_owner, at.share) = (false, false, share);
                    }
                    Ask::MayTurnOff(_) => by_owner = true,
                    // Only at the flag itself or at its artifact type can this be done.
                    Ask::ChangedByHand | Ask::CannotTurnOff(_) => {
                        return Ok(Refusal::Outdated.into());
                    }
                    Ask::Unsure | Ask::CannotMove => {}
                }
                let goes_up = matches!(
                    asked,
                    Ask::NextStep(_) | Ask::LogsFound(_) | Ask::LogsUnknown(_)
                );
                if !goes_up {
                    close_last(&mut tx, (space, id)).await?;
                    // What was not read yet can still cross a limit. Beginning again names its first step.
                    (at.since, at.next) = (now, matches!(asked, Ask::Again(_)));
                }
                paused = None;
            }
        }
        let yes = match (at.next, wants) {
            (true, RolloutTap::Yes { .. }) => Some(tick(&mut tx).await?),
            _ => None,
        };
        sqlx::query(
            "UPDATE rollouts SET share=?3, since=?4, read_to=?5, is_off=?6, next=?7, paused=?8,
            is_live=?9, ended=?10, ended_by=iif(?10 IS NULL,NULL,?11),
            ended_at=iif(?10 IS NULL,NULL,?12), off_by_owner=?13, turn=turn+1,
            next_turn=coalesce(?14,next_turn) WHERE space=?1 AND id=?2",
        )
        .bind(space)
        .bind(id)
        .bind(at.share)
        .bind(at.since)
        .bind(at.read_to)
        .bind(at.off)
        .bind(at.next)
        .bind(paused)
        .bind(is_live)
        .bind(left)
        .bind(tap.owner)
        .bind(now)
        .bind(by_owner)
        .bind(yes)
        .execute(&mut *tx)
        .await?;
        let task: String = row.try_get("task")?;
        let project = project_of(&mut tx, space, &task).await?;
        tap.record(&mut tx, &what, id, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(pass))
    }
}

async fn wait_to_schedule(
    tx: &mut SqliteConnection,
    space: &str,
    flag: &str,
) -> Result<Option<Refusal>> {
    let at = crate::artifacts::place_in(tx, space, flag).await?;
    Ok(crate::place_rest(&at).map(|why| {
        let why = match at.place {
            Some(_) => "Open the flag and choose “This is right” to confirm its new place first.",
            None => why,
        };
        Refusal::Schedule(why.into())
    }))
}

/// Who has it by the last look. If that says nothing, everybody: whoever wants it off wants it off for all.
fn open_now(row: &SqliteRow) -> Result<f64> {
    let seen: Option<f64> = row.try_get("seen")?;
    Ok(seen.unwrap_or(100.0))
}

async fn place_is_fresh(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    looked: AtPlace,
) -> Result<bool> {
    let (Some(place), false) = (
        row.try_get::<Option<&str>, _>("place")?,
        looked == AtPlace::Failed,
    ) else {
        return Ok(true);
    };
    let kept: i64 = sqlx::query_scalar("SELECT kept FROM artifacts WHERE space=? AND id=?")
        .bind(row.try_get::<&str, _>("space")?)
        .bind(place)
        .fetch_one(tx)
        .await?;
    Ok(looked == AtPlace::Looked(kept))
}

async fn close(
    tx: &mut SqliteConnection,
    (space, rollout): (&str, &str),
    number: i64,
    seen_at: Option<i64>,
) -> Result<()> {
    sqlx::query(
        "UPDATE rollout_moves SET closed=1, seen_at=? WHERE space=? AND rollout=? AND number=?",
    )
    .bind(seen_at)
    .bind(space)
    .bind(rollout)
    .bind(number)
    .execute(tx)
    .await?;
    Ok(())
}

/// The owner said how it goes on, whatever came of the last one. One whose program runs now stays open,
/// so that nothing else begins beside it.
async fn close_last(tx: &mut SqliteConnection, (space, rollout): (&str, &str)) -> Result<()> {
    if let Some((number, tried)) = last_move(tx, space, rollout).await?
        && tried.ended != Ended::Running
    {
        close(tx, (space, rollout), number, None).await?;
    }
    Ok(())
}

async fn begin_move(
    tx: &mut SqliteConnection,
    row: &SqliteRow,
    looked: &Looked<'_>,
    there: &There,
    (at, to, said): (At, f64, &Next),
    now: i64,
) -> Result<FlagMove> {
    let (space, rollout) = (row.try_get::<&str, _>("space")?, looked.rollout);
    // Nothing of this artifact type can be asked any more, which the page says of the artifact type itself.
    let Some(way) = looked.way else {
        return Ok(FlagMove::Stands);
    };
    let (action, given) = match to > 0.0 {
        true => {
            let mut given = way.with.clone();
            given.insert(way.share.input.clone(), Value::Number(to));
            (&way.share.set, given)
        }
        false => (&way.share.off, way.share.off_input.clone()),
    };
    let tries = match last_move(tx, space, rollout).await? {
        Some((number, tried)) => {
            close(tx, (space, rollout), number, None).await?;
            match is(tried.to, to) {
                true => tried.tries + 1,
                false => 1,
            }
        }
        None => 1,
    };
    let id = new_id(tx, "x").await?;
    let runs = looked.kind.acts.get(action).map(|act| &act.runs);
    // Nobody asks here for a hold, or for checks and reviews. An artifact type cannot have such a step, but what the
    // owner changed about its action can make it one.
    let sent = match merges((row.try_get("kind")?, looked.kind), action, &given) {
        true => Err("This step counts as a merge, and no schedule merges anything.".into()),
        false => (looked.words)(action, &given, &there.version),
    };
    // It counts as a try that went wrong, so it comes again with a pause and does not go on for ever.
    let (input, words, refused) = match sent {
        Ok((input, words)) => (input, Some(words), None),
        Err(why) => (given, None, Some(why)),
    };
    let says: &str = row.try_get("says")?;
    let words = match words {
        Some(words) => json(&words),
        None => json(&crate::ActionWords {
            title: action.clone(),
            changes: String::new(),
            protects: String::new(),
            risk: None,
            acts_as: None,
            seen_by_others: true,
            can_be_undone: false,
        }),
    };
    let state = match refused {
        Some(_) => ActionState::Refused,
        None => ActionState::Running,
    };
    sqlx::query(
        "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,operation,
            state,by,task,at,decided_by,rule,decided_at,runs,settings,says,ended_at)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?16)",
    )
    .bind(space)
    .bind(&id)
    .bind(row.try_get::<&str, _>("artifact")?)
    .bind(action)
    .bind(values_json(&input))
    .bind(&there.version)
    .bind(&looked.kind.digest)
    .bind(words)
    .bind(looked.operation)
    .bind(state.name())
    .bind(ActionBy::Rule.name())
    .bind(row.try_get::<&str, _>("task")?)
    .bind(now)
    .bind(row.try_get::<&str, _>("set_by")?)
    .bind(says)
    .bind(refused.as_ref().map(|_| now))
    .bind(runs)
    .bind(values_json(&looked.kind.settings))
    .bind(&refused)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO rollout_moves(space,rollout,number,action,was,becomes,why,tries,at)
        SELECT ?1,?2,coalesce(max(number),0)+1,?3,?4,?5,?6,?7,?8 FROM rollout_moves
        WHERE space=?1 AND rollout=?2",
    )
    .bind(space)
    .bind(rollout)
    .bind(&id)
    .bind(there.share.unwrap_or(at.share))
    .bind(to)
    .bind(json(&stored(said)))
    .bind(tries)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(match refused {
        Some(_) => FlagMove::Stands,
        None => FlagMove::Now {
            id,
            action: action.clone(),
            version: there.version.clone(),
            input,
        },
    })
}
