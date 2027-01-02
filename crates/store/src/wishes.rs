//! What somebody besides the owner wants to open for the work of a task, and the right that the owner gave
//! for that. A wish is about what one run hands in. Whether it still fits is read from the work each time,
//! so nobody has to remember to end it. See decision 014.

use std::collections::BTreeSet;

use orchard_core::{
    RunFor,
    artifact::{Choice, Limit, Value, Values, Who},
    may_create::{Bound, Right, Then},
    needs_person::Action,
};
use serde::{Deserialize, Serialize};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store, Worker,
    action_rules::{choice, name, stored, who_of},
    artifacts::{values, values_json},
    board::tick,
    came_back::{ByItself, CameBack, asked_there, came_back, still_asks, still_asks_to_try},
    commands::{Refusal, Tap, Tapped, Touches},
    draft_rights,
    leads::may_act,
    lines,
    needs_person::{About, NeedsPerson, held},
    values::{PhaseFacts, from_json, json, new_id},
};

/// The action of a rule that is about opening something new.
const CREATE: &str = "create";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WishBy {
    Agent,
    Lead,
    /// Nobody asked. A rule of the owner lets it happen by itself, and something spoke against it.
    Rule,
}

impl WishBy {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Agent, "agent"),
        (Self::Lead, "lead"),
        (Self::Rule, "rule"),
    ];

    fn name(self) -> &'static str {
        let mut all = Self::ALL.iter();
        all.find(|(one, _)| *one == self)
            .map_or("rule", |(_, name)| name)
    }

    /// Whether the right of `who` covers this one.
    pub fn may(self, who: Who) -> bool {
        match who {
            Who::Owner => false,
            Who::Lead => self == Self::Lead,
            Who::Worker => self == Self::Agent,
            Who::ByItself => true,
        }
    }
}

/// Why nobody can send it any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Old {
    Dropped,
    /// The design does not have the change any more.
    LeftOut,
    /// Its result was sent back, taken back or left out.
    NotAccepted,
    /// Another run works on it or did since.
    OtherRun,
    /// What was accepted in the end has another commit.
    OtherCommit,
    /// Another one took its place.
    Replaced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WishState {
    /// Until all of the task is accepted.
    Waits,
    /// Everything is accepted, so the owner can send it.
    Asks,
    Old(Old),
    /// Something was sent for this work, with it or without.
    Sent,
    Declined,
    /// It was out of date, and the owner took it off the page.
    PutAway,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WishView {
    pub id: String,
    pub task: String,
    /// The change of the task whose work it is about.
    pub line: String,
    pub by: WishBy,
    pub input: Values,
    pub why: String,
    /// Stands for the place, who opens it there, and how.
    pub how: String,
    /// Why it waits for the owner although a rule of theirs covers it, or empty.
    pub problem: String,
    /// It stays with the owner after they let their rules act again, also before anybody can send it.
    pub is_left: bool,
    /// What its worker handed in, once it did.
    pub files: Option<String>,
    pub state: WishState,
    pub at: i64,
    /// When it came, on the one clock.
    turn: i64,
}

/// The owner said no to one of a change, so no right opens anything for that any more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoView {
    /// The wish that they said it to.
    pub id: String,
    pub by: String,
    pub at: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct NewWish<'a> {
    /// The same call again is the same wish, whatever is there by then.
    pub call: &'a str,
    pub task: &'a str,
    /// The name of the change that a Lead asks for. A worker asks for the one that it builds.
    pub change: Option<&'a str>,
    pub input: &'a Values,
    pub why: &'a str,
    pub how: &'a str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Wished {
    /// The new one, or the same one from before with how it stands now.
    There(Box<WishView>),
    /// The run is over.
    Fenced,
    /// This task is none of its business.
    NotTheirs,
    /// Nobody handed in any work for it yet.
    NoResult,
    /// The task has several changes, with these names, and the Lead did not say which.
    WhichChange(Vec<String>),
    /// This work was sent already.
    IsSent,
    Refused(Refusal),
}

/// Whose number it is. The owner gives one for a whole project, or with the approval of a design for a
/// draft of that one task, see [`crate::DraftRight`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gives {
    Project(i64),
    Design(i64),
}

impl Gives {
    pub(crate) fn of(number: i64, is_design: bool) -> Self {
        match is_design {
            true => Self::Design(number),
            false => Self::Project(number),
        }
    }

    pub fn is_design(self) -> bool {
        matches!(self, Self::Design(_))
    }

    pub fn number(self) -> i64 {
        let (Self::Project(number) | Self::Design(number)) = self;
        number
    }
}

/// The right that the owner gave for a project, or for the draft of one task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateRule {
    pub number: i64,
    pub kind: String,
    pub right: Right,
    pub says: String,
    /// Stands for how this artifact type opened one there on screen.
    pub digest: String,
    pub by: String,
    pub at: i64,
}

/// One that a right covers now. Whoever acts by it gives it back as it is, and the store looks whether
/// it is still the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToCreate {
    pub kind: String,
    pub project: String,
    pub task: String,
    /// The change of the task that the result is of.
    pub line: String,
    pub result: String,
    /// The number of the right. One that takes its place has another one, also with the same words.
    pub rule: Gives,
    /// What somebody asked for, if it is about the work of now.
    pub wish: Option<String>,
    /// Only when the right depends on the request. The Host checks this against today's way of opening.
    pub required_how: Option<String>,
    /// The owner accepted the result after they gave the right. If not, only the wish is newer, and
    /// nothing goes without that. A right for a draft is only for results that came after it.
    pub is_new: bool,
    /// The task came back, so nothing leaves by the right. It can only ask the owner.
    pub came_back: Option<CameBack>,
    /// The owner keeps pushing or opening for a person here. Then nothing leaves by the right.
    pub needs: Option<NeedsPerson>,
}

impl ToCreate {
    pub fn needs_owner(&self) -> bool {
        self.needs.is_some() || self.came_back.is_some()
    }

    /// A hidden way of opening stops every right. Only a right that needs a request
    /// also needs that request to describe the current way.
    pub fn opens_with(&self, how: Option<&str>) -> bool {
        how.is_some_and(|how| {
            self.required_how
                .as_deref()
                .is_none_or(|required| required == how)
        })
    }

    pub fn needs_wish(who: Who, is_new: bool) -> bool {
        who != Who::ByItself || !is_new
    }
}

/// Why a right does not go on with what it began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stops {
    Place(&'static str),
    Declined,
    /// The owner took it back, or gave another one.
    RuleEnded,
    Paused,
    /// The owner keeps pushing or opening for a person since.
    NeedsPerson,
    Dropped,
    /// The task came back since, and the owner has not let their rules act for it again.
    CameBack(CameBack),
    /// The project's work goes to another place, or somebody else opens it there.
    Elsewhere,
    /// The work is not the same any more, or somebody else is at it.
    Changed,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct StoredBound {
    host: String,
    repository: String,
    base: String,
    public: bool,
    internal: bool,
    author: String,
    account: String,
    signed_in: String,
    // Version 45 kept only titles in by_itself. None of them proves which action the owner saw.
    #[serde(default)]
    actions: Vec<(String, String, String)>,
}

impl From<StoredBound> for Bound {
    fn from(stored: StoredBound) -> Self {
        let then = |(action, shown, title)| Then {
            action,
            shown,
            title,
        };
        Self {
            host: stored.host,
            repository: stored.repository,
            base: stored.base,
            public: stored.public,
            internal: stored.internal,
            author: stored.author,
            account: stored.account,
            signed_in: stored.signed_in,
            by_itself: stored.actions.into_iter().map(then).collect(),
        }
    }
}

impl From<&Bound> for StoredBound {
    fn from(bound: &Bound) -> Self {
        let actions = bound.by_itself.iter();
        let actions = actions.map(|one| (one.action.clone(), one.shown.clone(), one.title.clone()));
        Self {
            host: bound.host.clone(),
            repository: bound.repository.clone(),
            base: bound.base.clone(),
            public: bound.public,
            internal: bound.internal,
            author: bound.author.clone(),
            account: bound.account.clone(),
            signed_in: bound.signed_in.clone(),
            actions: actions.collect(),
        }
    }
}

/// The one of a change that is open, or the newest of all of them.
const NEWEST: &str = "SELECT * FROM create_wishes WHERE space=?1 AND line=?2
    ORDER BY state='open' DESC, rowid DESC LIMIT 1";

async fn view(tx: &mut SqliteConnection, space: &str, row: &SqliteRow) -> Result<WishView> {
    view_on_acceptance(tx, space, row, None).await
}

async fn view_on_acceptance(
    tx: &mut SqliteConnection,
    space: &str,
    row: &SqliteRow,
    accepting: Option<&str>,
) -> Result<WishView> {
    let by: String = row.try_get("by")?;
    let mut all = WishBy::ALL.iter();
    let (task, line): (String, String) = (row.try_get("task")?, row.try_get("line")?);
    let state = match row.try_get("state")? {
        "sent" => WishState::Sent,
        "declined" => WishState::Declined,
        "replaced" => WishState::Old(Old::Replaced),
        "put_away" => WishState::PutAway,
        _ => {
            let (phase, generation) = (row.try_get("phase")?, row.try_get("generation")?);
            stands(tx, space, (&task, &line), (phase, generation), accepting).await?
        }
    };
    let own: Option<String> =
        sqlx::query_scalar("SELECT files FROM results WHERE space=? AND phase=? AND generation=?")
            .bind(space)
            .bind(row.try_get::<&str, _>("phase")?)
            .bind(row.try_get::<i64, _>("generation")?)
            .fetch_optional(&mut *tx)
            .await?;
    let id: String = row.try_get("id")?;
    let problem = match &own {
        Some(own) => kept_for_owner(tx, space, (&task, &line, own), Some(&id)).await?,
        None => None,
    };
    let problem = problem.unwrap_or_default();
    let is_left = problem == LEFT
        || state == WishState::Waits && will_be_left(tx, space, &task, &line).await?;
    Ok(WishView {
        id,
        by: all
            .find(|(_, name)| *name == by)
            .map_or(WishBy::Rule, |(by, _)| *by),
        input: values(row.try_get("input")?)?,
        why: row.try_get("why")?,
        how: row.try_get("how")?,
        problem,
        is_left,
        files: own,
        at: row.try_get("at")?,
        turn: row.try_get("turn")?,
        task,
        line,
        state,
    })
}

/// Why these files wait for the owner, if something spoke against sending them by a right before. That
/// stays so for the same files, whoever hands them in and whoever asks for them. But that the task came back is only the
/// question of the wish `own`, and what is [`LEFT`] is only left while the run whose agent asked still stands and the owner
/// did not put it away. It does not matter what somebody asked for since: if that is not about these files, see
/// [`Store::ask_what_is_left`]. Once another run handed the same in, nobody asks either any more, and the next look has to.
pub(crate) async fn kept_for_owner(
    tx: &mut SqliteConnection,
    space: &str,
    (task, line, files): (&str, &str, &str),
    own: Option<&str>,
) -> Result<Option<String>> {
    let why: Option<String> = sqlx::query_scalar(
        "SELECT w.problem FROM create_wishes w JOIN results o
            ON o.space=w.space AND o.phase=w.phase AND o.generation=w.generation
        WHERE w.space=? AND w.line=? AND o.files=? AND w.problem NOT IN ('',?)
            AND (w.id=? OR w.problem NOT IN (SELECT value FROM json_each(?))) ORDER BY w.turn DESC LIMIT 1",
    )
    .bind(space)
    .bind(line)
    .bind(files)
    .bind(LEFT)
    .bind(own)
    .bind(json(&CameBack::ALL.map(CameBack::says)))
    .fetch_optional(&mut *tx)
    .await?;
    if why.is_some() {
        return Ok(why);
    }
    let left = left(tx, space, task, line, files).await?;
    Ok(left.map(|_| LEFT.to_owned()))
}

/// The newest wish for these files that is [`LEFT`] with the owner, while the run whose agent asked stands.
async fn left(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    line: &str,
    files: &str,
) -> Result<Option<String>> {
    let all: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT w.id, w.phase, w.generation FROM create_wishes w JOIN results o
            ON o.space=w.space AND o.phase=w.phase AND o.generation=w.generation
        WHERE w.space=? AND w.line=? AND o.files=? AND w.problem=? ORDER BY w.turn DESC",
    )
    .bind(space)
    .bind(line)
    .bind(files)
    .bind(LEFT)
    .fetch_all(&mut *tx)
    .await?;
    for (id, phase, generation) in all {
        if stands(tx, space, (task, line), (&phase, generation), None).await? == WishState::Asks {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Whether something [`LEFT`] waits for the owner once the task is accepted, as far as anybody knows now: a run that is
/// still at work can hand in what its agent asked for.
async fn will_be_left(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    line: &str,
) -> Result<bool> {
    let last = last_work(tx, space, task, Some(line), None).await?;
    let (phase, generation) = last.unzip();
    let all: Vec<(String, i64)> = sqlx::query_as(
        "SELECT w.phase, w.generation FROM create_wishes w
        LEFT JOIN results o ON o.space=w.space AND o.phase=w.phase AND o.generation=w.generation
        WHERE w.space=?1 AND w.line=?2 AND w.problem=?3 AND w.state IN ('open','replaced') AND (o.id IS NULL
                AND EXISTS (SELECT 1 FROM workers k WHERE k.space=w.space AND k.phase=w.phase
                    AND k.generation=w.generation AND k.state='active')
            OR o.files=(SELECT files FROM results WHERE space=?1 AND phase=?4 AND generation=?5))",
    )
    .bind(space)
    .bind(line)
    .bind(LEFT)
    .bind(phase)
    .bind(generation)
    .fetch_all(&mut *tx)
    .await?;
    for (phase, generation) in all {
        if stands(tx, space, (task, line), (&phase, generation), None).await? == WishState::Waits {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The run whose result is the newest work of the task, whether the owner accepted it or not.
async fn last_work(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    line: Option<&str>,
    name: Option<&str>,
) -> Result<Option<(String, i64)>> {
    sqlx::query_as(
        "SELECT r.phase, r.generation FROM results r
        JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN lines l ON l.space=p.space AND l.id=p.line
        LEFT JOIN task_results t ON t.space=p.space AND t.line=p.line
        WHERE r.space=?1 AND p.task=?2 AND (?3 IS NULL OR l.id=?3)
        AND (?3 IS NOT NULL OR l.out_by IS NULL) AND (?4 IS NULL OR l.name=?4)
        AND r.superseded=0 AND r.decision IS NOT 'sent_back' AND (t.result IS NULL OR r.id=t.result)
        ORDER BY l.number DESC, p.position DESC, r.rowid DESC LIMIT 1",
    )
    .bind(space)
    .bind(task)
    .bind(line)
    .bind(name)
    .fetch_optional(tx)
    .await
}

/// How an open one stands that is about what this run hands in.
async fn stands(
    tx: &mut SqliteConnection,
    space: &str,
    (task, line): (&str, &str),
    (phase, generation): (&str, i64),
    accepting: Option<&str>,
) -> Result<WishState> {
    type Facts = (bool, bool, bool, bool, Option<String>, Option<String>, bool);
    let (dropped, newer, undone, declined, own, whole, is_out): Facts = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM drops WHERE space=?1 AND task=?2 AND taken_up IS NULL),
            EXISTS (SELECT 1 FROM workers WHERE space=?1 AND phase=?3 AND generation>?4),
            EXISTS (SELECT 1 FROM results WHERE space=?1 AND phase=?3 AND generation=?4
                AND (superseded=1 OR decision='sent_back')),
            EXISTS (SELECT 1 FROM results r JOIN create_wishes n ON n.space=r.space
                AND n.line=?5 AND n.state='declined' AND n.back IS NULL
                JOIN results o ON o.space=n.space AND o.phase=n.phase AND o.generation=n.generation
                WHERE r.space=?1 AND r.phase=?3 AND r.generation=?4
                AND o.superseded=0 AND o.files=r.files),
            (SELECT files FROM results WHERE space=?1 AND phase=?3 AND generation=?4
                AND superseded=0 AND (decision='accepted' OR id=?6)),
            CASE WHEN ?6 IS NULL THEN (SELECT files FROM task_results WHERE space=?1 AND task=?2 AND line=?5 AND is_out=0)
                 ELSE (SELECT files FROM results WHERE space=?1 AND id=?6) END,
            EXISTS (SELECT 1 FROM lines WHERE space=?1 AND id=?5 AND out_by IS NOT NULL)",
    )
    .bind(space)
    .bind(task)
    .bind(phase)
    .bind(generation)
    .bind(line)
    .bind(accepting)
    .fetch_one(tx)
    .await?;
    Ok(match (own, whole) {
        _ if dropped => WishState::Old(Old::Dropped),
        _ if is_out && accepting.is_none() => WishState::Old(Old::LeftOut),
        _ if undone => WishState::Old(Old::NotAccepted),
        _ if newer => WishState::Old(Old::OtherRun),
        // The owner's no came first, and this run asked before it handed in the same files.
        _ if declined => WishState::Declined,
        (_, None) => WishState::Waits,
        (None, Some(_)) => WishState::Old(Old::NotAccepted),
        (Some(own), Some(whole)) if own != whole => WishState::Old(Old::OtherCommit),
        _ => WishState::Asks,
    })
}

/// The one of this change that is open, or its newest.
pub(crate) async fn wish(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
) -> Result<Option<WishView>> {
    wish_on_acceptance(tx, space, line, None).await
}

async fn wish_on_acceptance(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    accepting: Option<&str>,
) -> Result<Option<WishView>> {
    let row = sqlx::query(NEWEST)
        .bind(space)
        .bind(line)
        .fetch_optional(&mut *tx)
        .await?;
    match row {
        Some(row) => view_on_acceptance(tx, space, &row, accepting)
            .await
            .map(Some),
        None => Ok(None),
    }
}

/// Whether the owner can send this one now, asked in the step that sends.
pub(crate) async fn asks(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    id: &str,
) -> Result<bool> {
    let there = wish(tx, space, line).await?;
    Ok(there.is_some_and(|one| one.id == id && one.state == WishState::Asks))
}

/// Something of this change is sent, so nobody has to ask for it any more, and a no is over.
pub(crate) async fn is_sent(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    by: &str,
) -> Result<()> {
    end(tx, space, line, "sent", by).await?;
    take_back(tx, space, line, by).await
}

/// The no of the owner that holds for the change. The newest one, if there are more.
async fn no(tx: &mut SqliteConnection, space: &str, line: &str) -> Result<Option<NoView>> {
    let there: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT id, ended_by, ended_at FROM create_wishes
        WHERE space=? AND line=? AND state='declined' AND back IS NULL ORDER BY turn DESC LIMIT 1",
    )
    .bind(space)
    .bind(line)
    .fetch_optional(tx)
    .await?;
    Ok(there.map(|(id, by, at)| NoView { id, by, at }))
}

pub(crate) async fn take_back(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    by: &str,
) -> Result<()> {
    let now = tick(tx).await?;
    let noes: Vec<String> = sqlx::query_scalar(
        "UPDATE create_wishes SET back=?, back_by=? WHERE space=? AND line=? AND state='declined'
        AND back IS NULL RETURNING id",
    )
    .bind(now)
    .bind(by)
    .bind(space)
    .bind(line)
    .fetch_all(&mut *tx)
    .await?;
    for id in noes {
        answered(tx, space, &id).await?;
    }
    Ok(())
}

async fn end(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    state: &str,
    by: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE create_wishes SET state=?, ended_by=?,
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
        WHERE space=? AND line=? AND state='open'",
    )
    .bind(state)
    .bind(by)
    .bind(space)
    .bind(line)
    .execute(tx)
    .await?;
    Ok(())
}

pub(crate) async fn end_create_rule(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    project: &str,
    now: Option<i64>,
) -> Result<()> {
    sqlx::query(
        "UPDATE action_rules SET ended_by=?, ended_at=coalesce(?,CAST(unixepoch('subsec')*1000 AS INTEGER))
        WHERE space=? AND project=? AND binds IS NOT NULL AND ended_at IS NULL",
    )
    .bind(tap.owner)
    .bind(now)
    .bind(tap.space)
    .bind(project)
    .execute(tx)
    .await?;
    Ok(())
}

async fn rule(tx: &mut SqliteConnection, space: &str, project: &str) -> Result<Option<CreateRule>> {
    let row = sqlx::query(
        "SELECT * FROM action_rules WHERE space=? AND project=? AND binds IS NOT NULL AND ended_at IS NULL",
    )
    .bind(space)
    .bind(project)
    .fetch_optional(tx)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let choice = choice(row.try_get("who")?, row.try_get("choice")?)?;
    let bound: StoredBound = from_json(row.try_get("binds")?)?;
    Ok(Some(CreateRule {
        number: row.try_get("number")?,
        kind: row.try_get("kind")?,
        right: Right {
            who: choice.who,
            draft: choice.input.get("draft") != Some(&Limit::Is(Value::YesNo(false))),
            words: choice.input.get("text") == Some(&Limit::Open),
            bound: bound.into(),
        },
        says: row.try_get("says")?,
        digest: crate::overrides::grant_digest(&row)?,
        by: row.try_get("set_by")?,
        at: row.try_get("set_at")?,
    }))
}

/// Each change whose accepted result a right can cover, whatever became of it so far: the right counts, the
/// owner said no to nothing of the change, and nothing of it rests. `since` is when the right was given, or
/// later when the owner let it count again after a no, ended that this needs a person, or moved the task
/// away from where it does. `accepted` is
/// when they accepted that result. Both are of the one clock. Every step that a right takes asks this and
/// [`needs`], and nothing else.
const RIGHTS: &str = "SELECT * FROM (
    SELECT t.space, t.project, t.task, t.line, t.result, t.files, t.turn, a.number, a.kind, a.who,
        max(coalesce(a.turn,0), coalesce((SELECT max(n.back) FROM create_wishes n
            WHERE n.space=t.space AND n.line=t.line),0),
            coalesce((SELECT max(e.ended_at) FROM needs_person e WHERE e.space=t.space
                AND e.action IN ('push','open') AND (e.project IS NULL
                    OR e.initiative IS NULL AND e.project=t.project
                    OR e.initiative IN (SELECT m.initiative FROM members m
                        WHERE m.space=t.space AND m.task=t.task))),0),
            coalesce((SELECT k.until FROM opening_needed_person k WHERE k.space=t.space
                AND k.task=t.task),0)) AS since,
        coalesce(d.turn,0) AS accepted
    FROM task_results t
    JOIN action_rules a ON a.space=t.space AND a.project=t.project AND a.binds IS NOT NULL
        AND a.ended_at IS NULL
    LEFT JOIN result_decisions d ON d.space=t.space AND d.result=t.result
    WHERE t.is_out=0 AND coalesce(d.only_accept,0)=0 AND d.pending_send IS NULL
    AND NOT EXISTS (SELECT 1 FROM create_wishes n WHERE n.space=t.space AND n.line=t.line
        AND n.state='declined' AND n.back IS NULL)
    AND NOT EXISTS (SELECT 1 FROM pauses p WHERE p.space=t.space AND p.project=t.project
        AND p.ended_at IS NULL)
    AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=t.space AND d.task=t.task
        AND d.taken_up IS NULL)) t";

fn may(row: &SqliteRow, wish: Option<&WishView>, accepting: bool) -> Result<Option<ToCreate>> {
    let (since, accepted): (i64, i64) = (row.try_get("since")?, row.try_get("accepted")?);
    let who = who_of(row.try_get("who")?)?;
    let is_new = accepting || accepted > since;
    let may = who == Who::ByItself || wish.is_some_and(|one| one.by.may(who));
    if !may || !is_new && wish.is_none_or(|one| one.turn <= since) {
        return Ok(None);
    }
    Ok(Some(ToCreate {
        kind: row.try_get("kind")?,
        project: row.try_get("project")?,
        task: row.try_get("task")?,
        line: row.try_get("line")?,
        result: row.try_get("result")?,
        rule: Gives::Project(row.try_get("number")?),
        wish: wish.map(|one| one.id.clone()),
        required_how: wish
            .filter(|_| ToCreate::needs_wish(who, is_new))
            .map(|one| one.how.clone()),
        is_new,
        came_back: None,
        needs: None,
    }))
}

/// Opening something new pushes a commit first, so either of the two is enough.
pub(crate) async fn needs(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Option<NeedsPerson>> {
    let push = held(tx, space, Action::Push, About::Task(task)).await?;
    Ok(match push {
        Some(push) => Some(push),
        None => held(tx, space, Action::Open, About::Task(task)).await?,
    })
}

pub(crate) async fn whole(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT t.result FROM task_results t JOIN lines l ON l.space=t.space AND l.id=t.line
        WHERE t.space=? AND t.task=? AND NOT t.is_out ORDER BY l.number",
    )
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await
}

/// Turning off optional steps can finish several changes with one approval.
pub(crate) async fn endings(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    before: Vec<String>,
) -> Result<Vec<(String, Option<ToCreate>)>> {
    let mut endings = vec![];
    for id in whole(tx, space, task).await? {
        if !before.contains(&id) {
            let opening = due(tx, space, Some(task), Some(&id)).await?.pop();
            endings.push((id, opening));
        }
    }
    Ok(endings)
}

/// Those for which a right can open something now, or the one of this task. What waits for the owner
/// already stays so.
pub(crate) async fn due(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    accepting: Option<&str>,
) -> Result<Vec<ToCreate>> {
    // Going on without the remaining steps keeps the original acceptance time.
    // A right given after that acceptance cannot open old work.
    let new_decision = match accepting {
        Some(id) => sqlx::query_scalar::<_, bool>(
            "SELECT decision IS NULL FROM results WHERE space=? AND id=?",
        )
        .bind(space)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or(false),
        None => false,
    };
    let mut all = Vec::new();
    // A draft comes first. Once one is there, a right for the whole project opens nothing beside it.
    let line = match accepting {
        Some(result) => Some(lines::of_result(tx, space, result).await?),
        None => None,
    };
    for (mut one, files) in draft_rights::due(tx, space, task, accepting.is_some()).await? {
        if line
            .as_ref()
            .is_some_and(|line| line.as_ref() != Some(&one.line))
        {
            continue;
        }
        if kept_for_owner(tx, space, (&one.task, &one.line, &files), None)
            .await?
            .is_none()
        {
            one.needs = needs(tx, space, &one.task).await?;
            all.push(one);
        }
    }
    // For the preview only, supply the proposed final result in place of the view of
    // accepted work and look past the current pause. A pause delays dispatch without
    // cancelling it. The result can come from a change the proposed design restores.
    // Only the preview includes that change before approval.
    let preview = if accepting.is_some() {
        "WITH task_results AS (
            SELECT p.space, p.project, p.task, p.line, r.id AS result, r.files, r.rowid AS turn, 0 AS is_out
            FROM phases p JOIN results r ON r.space=p.space AND r.phase=p.id
            WHERE r.space=?1 AND p.task=?2 AND r.id=?3 AND p.designs=0
            AND r.superseded=0 AND (r.decision IS NULL OR r.decision='accepted')),
         pauses AS (SELECT * FROM main.pauses WHERE ended_at IS NOT NULL)"
    } else {
        ""
    };
    let sql = format!(
        "{preview} {RIGHTS} WHERE t.space=?1 AND (?2 IS NULL OR t.task=?2)
        AND NOT EXISTS (SELECT 1 FROM sendings s WHERE s.space=t.space AND s.line=t.line)
        ORDER BY t.turn"
    );
    let mut query = sqlx::query(&sql).bind(space).bind(task);
    if let Some(result) = accepting {
        query = query.bind(result);
    }
    let rows = query.fetch_all(&mut *tx).await?;
    for row in &rows {
        let (task, line): (&str, &str) = (row.try_get("task")?, row.try_get("line")?);
        if all.iter().any(|one: &ToCreate| one.line == line) {
            continue;
        }
        let files = row.try_get("files")?;
        let there = wish_on_acceptance(tx, space, line, accepting).await?;
        let there = there.filter(|one| one.state == WishState::Asks);
        let own = there.as_ref().map(|one| &*one.id);
        if kept_for_owner(tx, space, (task, line, files), own)
            .await?
            .is_none()
            && let Some(mut one) = may(row, there.as_ref(), new_decision)?
        {
            one.needs = needs(tx, space, task).await?;
            one.came_back = match who_of(row.try_get("who")?)? {
                Who::ByItself => {
                    let opens = (
                        ByItself::Open {
                            line: &one.line,
                            result: &one.result,
                        },
                        one.rule.number(),
                    );
                    still_asks(tx, space, task, opens).await?
                }
                _ => came_back(tx, space, task).await?,
            };
            all.push(one);
        }
    }
    Ok(all)
}

/// The changes for which only something [`LEFT`] holds a right back while no question says so, each with that wish.
async fn unasked(tx: &mut SqliteConnection, space: &str) -> Result<Vec<(String, String)>> {
    let rows = sqlx::query(&format!(
        "{RIGHTS} WHERE t.space=?1
        AND NOT EXISTS (SELECT 1 FROM sendings s WHERE s.space=t.space AND s.line=t.line)
        AND EXISTS (SELECT 1 FROM create_wishes w WHERE w.space=t.space AND w.line=t.line AND w.problem=?2)"
    ))
    .bind(space)
    .bind(LEFT)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for row in &rows {
        let there = wish(tx, space, row.try_get("line")?).await?;
        if there.is_some_and(|one| one.state == WishState::Asks) {
            continue;
        }
        let Some(of) = may(row, None, false)? else {
            continue;
        };
        if let Some(id) = left(tx, space, &of.task, &of.line, row.try_get("files")?).await? {
            all.push((of.line, id));
        }
    }
    Ok(all)
}

/// Asked in the step that writes down what a right does, so nothing that happened since it was selected
/// is missed. One with [`ToCreate::came_back`] or [`ToCreate::needs`] can only be given to the owner.
pub(crate) async fn is_due(tx: &mut SqliteConnection, space: &str, of: &ToCreate) -> Result<bool> {
    Ok(due(tx, space, Some(&of.task), None).await?.contains(of))
}

/// Why the right `rule` does not go on with what it began for this result and this wish, or `None` if it
/// does. What a right for a draft began goes to its end, also if a check sent that result back meanwhile:
/// the next one goes on top of it.
pub(crate) async fn stops(
    tx: &mut SqliteConnection,
    space: &str,
    (task, result, sending): (&str, &str, &str),
    (rule, wish): (Gives, &str),
) -> Result<Option<Stops>> {
    let Some(line) = lines::of_result(tx, space, result).await? else {
        return Ok(Some(Stops::Changed));
    };
    let said_no = no(tx, space, &line).await?.is_some();
    let number = match rule {
        Gives::Project(number) => number,
        // The no also ended the right.
        Gives::Design(_) if said_no => {
            return Ok(Some(Stops::Declined));
        }
        Gives::Design(number) => {
            if needs(tx, space, task).await?.is_some() {
                return Ok(Some(Stops::NeedsPerson));
            }
            return draft_rights::rests(tx, space, task, number, result).await;
        }
    };
    let row = sqlx::query(&format!(
        "{RIGHTS} WHERE t.space=? AND t.task=? AND t.result=? AND t.number=?"
    ))
    .bind(space)
    .bind(task)
    .bind(result)
    .bind(number)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(row) = row {
        let with =
            sqlx::query("SELECT * FROM create_wishes WHERE space=? AND id=? AND state='sent'")
                .bind(space)
                .bind(wish)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(with) = with
            && may(&row, Some(&view(tx, space, &with).await?), false)?.is_some()
        {
            if needs(tx, space, task).await?.is_some() {
                return Ok(Some(Stops::NeedsPerson));
            }
            let rests = still_asks_to_try(tx, space, task, sending).await?;
            return Ok(rests.map(Stops::CameBack));
        }
        return Ok(Some(Stops::Changed));
    }
    if said_no {
        return Ok(Some(Stops::Declined));
    }
    let (counts, paused): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM action_rules a WHERE a.space=t.space AND a.project=t.project
                AND a.number=?3 AND a.ended_at IS NULL),
            EXISTS (SELECT 1 FROM pauses p WHERE p.space=t.space AND p.project=t.project
                AND p.ended_at IS NULL)
        FROM tasks t WHERE t.space=?1 AND t.id=?2",
    )
    .bind(space)
    .bind(task)
    .bind(number)
    .fetch_one(tx)
    .await?;
    Ok(Some(match (counts, paused) {
        (false, _) => Stops::RuleEnded,
        (_, true) => Stops::Paused,
        _ => Stops::Changed,
    }))
}

/// The right with this number. One for a project only if the owner accepted every result of the change, and
/// of those who designed, themselves.
pub(crate) async fn right_for(
    tx: &mut SqliteConnection,
    space: &str,
    of: &ToCreate,
) -> Result<Option<CreateRule>> {
    if let Gives::Design(number) = of.rule {
        return draft_rights::rule(tx, space, &of.task, number, Some(&of.line)).await;
    }
    let by_owner: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            JOIN result_decisions d ON d.space=r.space AND d.result=r.id AND d.role<>'owner'
            WHERE r.space=? AND p.task=? AND (p.line=? OR p.line IS NULL) AND r.superseded=0
            AND r.decision='accepted')",
    )
    .bind(space)
    .bind(&of.task)
    .bind(&of.line)
    .fetch_one(&mut *tx)
    .await?;
    let rule = rule(tx, space, &of.project).await?;
    Ok(rule.filter(|rule| by_owner && Gives::Project(rule.number) == of.rule))
}

/// The wish that a right acts on. If nobody asked, it gets one of its own, so that the owner can say no
/// to it as to every other one.
pub(crate) async fn wish_of_rule(
    tx: &mut SqliteConnection,
    space: &str,
    of: &ToCreate,
    (wish, how): (Option<&str>, &str),
    now: i64,
) -> Result<String> {
    match wish {
        Some(id) => Ok(id.to_owned()),
        None => by_rule(tx, space, of, (how, ""), now).await,
    }
}

/// The questions that only wait because the task came back, one per change.
pub(crate) async fn asks_for_rest(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<WishView>> {
    let rows = sqlx::query(
        "SELECT * FROM create_wishes WHERE space=? AND task=? AND state='open'
        AND problem IN (SELECT value FROM json_each(?)) ORDER BY rowid",
    )
    .bind(space)
    .bind(task)
    .bind(json(&CameBack::ALL.map(CameBack::says)))
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for row in &rows {
        let one = view(tx, space, row).await?;
        if one.state == WishState::Asks {
            all.push(one);
        }
    }
    Ok(all)
}

/// Why the wish of an agent stays with the owner after their rules act again. They have it on the page already.
const LEFT: &str = "An agent asked for this while your rules rested, so it waits for you.";

/// The owner decided on this wish, so nothing about the same work is [`LEFT`] with them any more: of the same run, or for the
/// same files. What somebody asked for after it has no answer yet. While their rules rest, what it replaced goes with it, or
/// the next [`rests_no_more`] would find it again.
pub(crate) async fn answered(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<()> {
    sqlx::query(
        "UPDATE create_wishes AS x SET problem=iif(problem=?3,'',problem), state=iif(state='replaced'
            AND EXISTS (SELECT 1 FROM resting_rules s WHERE s.space=x.space AND s.task=x.task), 'put_away', state)
        WHERE space=?1 AND state<>'open' AND id IN (
            SELECT w.id FROM create_wishes n JOIN create_wishes w ON w.space=n.space AND w.line=n.line
            LEFT JOIN results o ON o.space=w.space AND o.phase=w.phase AND o.generation=w.generation
            LEFT JOIN results r ON r.space=n.space AND r.phase=n.phase AND r.generation=n.generation
            WHERE n.space=?1 AND n.id=?2 AND w.rowid<=n.rowid
                AND ((w.phase,w.generation)=(n.phase,n.generation) OR o.files=r.files))",
    )
    .bind(space)
    .bind(id)
    .bind(LEFT)
    .execute(tx)
    .await?;
    Ok(())
}

/// The owner let their rules act for the task again. What else spoke against sending its work stays with them. `since` is
/// when all its rules began to rest, if they did until now.
pub(crate) async fn rests_no_more(
    tx: &mut SqliteConnection,
    space: &str,
    (task, since): (&str, Option<i64>),
) -> Result<()> {
    let sentences = json(&CameBack::ALL.map(CameBack::says));
    // If all of them rested, also while the work is open again, or was never accepted so far, so that nobody asked about it
    // yet. The triggers in `schema.sql` do the same for what was asked. And if something else took its place meanwhile,
    // which says nothing about it, see [`kept_for_owner`].
    sqlx::query(
        "UPDATE create_wishes AS w SET problem=? WHERE space=? AND task=? AND by<>'rule'
            AND (problem='' AND ? OR problem IN (SELECT value FROM json_each(?)))
            AND (state='open' OR state='replaced' AND NOT EXISTS (SELECT 1 FROM create_wishes n
                WHERE n.space=w.space AND n.line=w.line AND n.rowid>w.rowid AND n.turn<?))",
    )
    .bind(LEFT)
    .bind(space)
    .bind(task)
    .bind(since.is_some())
    .bind(&sentences)
    .bind(since.unwrap_or(i64::MAX))
    .execute(&mut *tx)
    .await?;
    for sql in [
        // Nobody asked for it but the right, and that does not have to ask now.
        "UPDATE create_wishes SET state='replaced', ended_by='rule',
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
        WHERE space=?1 AND task=?2 AND state='open' AND by='rule'
            AND problem IN (SELECT value FROM json_each(?3))",
        "UPDATE create_wishes SET problem='' WHERE space=?1 AND task=?2
            AND problem IN (SELECT value FROM json_each(?3))",
    ] {
        sqlx::query(sql)
            .bind(space)
            .bind(task)
            .bind(&sentences)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

async fn by_rule(
    tx: &mut SqliteConnection,
    space: &str,
    of: &ToCreate,
    (how, problem): (&str, &str),
    now: i64,
) -> Result<String> {
    let (phase, generation): (String, i64) =
        sqlx::query_as("SELECT phase, generation FROM results WHERE space=? AND id=?")
            .bind(space)
            .bind(&of.result)
            .fetch_one(&mut *tx)
            .await?;
    end(tx, space, &of.line, "replaced", WishBy::Rule.name()).await?;
    let about = ((&*of.task, &*of.line), &*phase, generation);
    let words = ("{}", "", how, problem);
    let row = insert(tx, space, about, (WishBy::Rule, None), words, now).await?;
    row.try_get("id")
}

impl Store {
    /// Keeps what an agent wants to open. It opens nothing.
    pub async fn wish_to_create(
        &self,
        worker: &Worker,
        new: NewWish<'_>,
        now: i64,
    ) -> Result<Wished> {
        let space = &*worker.space;
        let mut tx = self.write().await?;
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(Wished::Fenced);
        }
        // An answer can have got lost, and by now this call would be about something else.
        let call = json(&(&worker.phase, worker.generation, new.call));
        let same = sqlx::query("SELECT * FROM create_wishes WHERE space=? AND asked_by=?")
            .bind(space)
            .bind(&call)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(row) = same {
            let there = view(&mut tx, space, &row).await?;
            return Ok(Wished::There(Box::new(there)));
        }
        let facts = PhaseFacts::read(&mut tx, space, &worker.phase).await?;
        let (by, about) = match facts.map(|facts| facts.is_for) {
            Some(RunFor::Task { task, .. }) if task == new.task => {
                let own = (worker.phase.clone(), worker.generation);
                (WishBy::Agent, Some(own))
            }
            Some(RunFor::Lead { project }) => {
                let own: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM tasks WHERE space=? AND project=? AND id=?)",
                )
                .bind(space)
                .bind(project)
                .bind(new.task)
                .fetch_one(&mut *tx)
                .await?;
                if !own {
                    return Ok(Wished::NotTheirs);
                }
                let names: Vec<String> = sqlx::query_scalar(
                    "SELECT name FROM lines WHERE space=? AND task=? AND out_by IS NULL
                    AND name IS NOT NULL ORDER BY number",
                )
                .bind(space)
                .bind(new.task)
                .fetch_all(&mut *tx)
                .await?;
                let is_named = |name: &str| names.iter().any(|one| one == name);
                if new.change.map_or(names.len() > 1, |name| !is_named(name)) {
                    return Ok(Wished::WhichChange(names));
                }
                // A Lead asks for the work that is there, and not for what somebody may do later.
                let about = last_work(&mut tx, space, new.task, None, new.change).await?;
                (WishBy::Lead, about)
            }
            _ => return Ok(Wished::NotTheirs),
        };
        let Some((phase, generation)) = about else {
            return Ok(Wished::NoResult);
        };
        if let Some(why) = Touches::Task(new.task).refused(&mut tx, space).await? {
            return Ok(Wished::Refused(why));
        }
        let line: Option<String> =
            sqlx::query_scalar("SELECT line FROM phases WHERE space=? AND id=?")
                .bind(space)
                .bind(&phase)
                .fetch_one(&mut *tx)
                .await?;
        // Whoever designs hands in nothing that could be opened.
        let Some(line) = line else {
            return Ok(Wished::NoResult);
        };
        let input = values_json(new.input);
        // A no is about the work here, whoever asks for it again. An agent that did not get the answer
        // can also call anew, after another one took the place of its own.
        let earlier = sqlx::query(
            "SELECT w.* FROM create_wishes w LEFT JOIN results o
                ON o.space=w.space AND o.phase=w.phase AND o.generation=w.generation
            LEFT JOIN results r ON r.space=?1 AND r.phase=?2 AND r.generation=?3
            WHERE w.space=?1 AND w.line=?8 AND w.back IS NULL AND (w.state='declined'
                AND ((w.phase,w.generation)=(?2,?3) OR o.superseded=0 AND o.files=r.files)
                OR w.state<>'put_away' AND (w.phase,w.generation)=(?2,?3)
                    AND w.by=?4 AND w.input=?5 AND w.why=?6 AND w.how=?7)
            ORDER BY w.state='declined' DESC, w.state='open' DESC, w.rowid DESC LIMIT 1",
        )
        .bind(space)
        .bind(&phase)
        .bind(generation)
        .bind(by.name())
        .bind(&input)
        .bind(new.why)
        .bind(new.how)
        .bind(&line)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(row) = earlier {
            let there = view(&mut tx, space, &row).await?;
            return Ok(Wished::There(Box::new(there)));
        }
        let sent: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM sendings s
            LEFT JOIN task_results a ON {}
            LEFT JOIN results o ON o.space=s.space AND o.phase=?3 AND o.generation=?4
            WHERE s.space=?1 AND s.line=?2 AND s.state<>'set_aside' AND s.later IS NULL
            AND s.stood IS NOT 'closed'
            AND (a.result IS NOT NULL OR s.by_design IS NOT NULL AND s.files=o.files))",
            crate::words::SENT_FOR
        ))
        .bind(space)
        .bind(&line)
        .bind(&phase)
        .bind(generation)
        .fetch_one(&mut *tx)
        .await?;
        if sent {
            return Ok(Wished::IsSent);
        }
        end(&mut tx, space, &line, "replaced", by.name()).await?;
        let about = ((new.task, &*line), &*phase, generation);
        let words = (&*input, new.why, new.how, "");
        let row = insert(&mut tx, space, about, (by, Some(&call)), words, now).await?;
        let there = view(&mut tx, space, &row).await?;
        tx.commit().await?;
        Ok(Wished::There(Box::new(there)))
    }

    /// The newest one of this change.
    pub async fn wish(&self, space: &str, line: &str) -> Result<Option<WishView>> {
        wish(&mut *self.0.begin().await?, space, line).await
    }

    /// The active project and wish for each decision, oldest first. Archiving leaves the wish open.
    pub async fn wishes_that_ask(&self, space: &str) -> Result<Vec<(String, WishView)>> {
        let mut tx = self.0.begin().await?;
        let rows = sqlx::query(
            "SELECT w.*, t.project FROM create_wishes w
             JOIN tasks t ON t.space=w.space AND t.id=w.task
             WHERE w.space=? AND w.state='open' AND NOT EXISTS (
                 SELECT 1 FROM archived_projects a WHERE a.space=t.space AND a.project=t.project
             ) ORDER BY w.rowid",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let mut all = Vec::new();
        for row in &rows {
            let one = view(&mut tx, space, row).await?;
            if one.state == WishState::Asks {
                all.push((row.try_get("project")?, one));
            }
        }
        Ok(all)
    }

    /// The owner says no. The same work is not asked for again, and no right opens anything for the change
    /// until they let it. That also stops one that a right is just sending, before Orchard asks for the
    /// pull request.
    pub async fn decline_wish(&self, tap: Tap<'_>, task: &str, id: &str) -> Result<Tapped<()>> {
        let what = json(&("decline wish", task, id));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Around(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = crate::tasks::project_of(&mut tx, tap.space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let done = sqlx::query(
            "UPDATE create_wishes SET state='declined', ended_by=?1,
                ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
            WHERE space=?2 AND task=?3 AND id=?4 AND line IN (SELECT l.id FROM lines l WHERE l.space=?2
                AND l.task=?3 AND l.out_by IS NULL) AND (state='open' OR state='sent' AND EXISTS (
                SELECT 1 FROM sendings s WHERE s.space=?2 AND s.task=?3 AND s.wish=?4
                AND coalesce(s.allowed_by, s.by_design) IS NOT NULL AND s.rule_ended=0 AND s.let_be=0
                AND s.later IS NULL AND (s.state='half' OR s.state='sending' AND s.asked=0)))",
        )
        .bind(tap.owner)
        .bind(tap.space)
        .bind(task)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(Refusal::Outdated.into());
        }
        // Of several changes only this one opens nothing more, because the wish says no for it alone.
        // The right is for whatever this approval names, so one that is out does not count.
        if lines::of_task(&mut tx, tap.space, task).await?.len() < 2 {
            draft_rights::end(&mut tx, (tap.space, task), tap.owner).await?;
        }
        tap.record(&mut tx, &what, id, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The owner takes one off the page that nobody can send any more. It decides nothing. `how` is how
    /// something is opened there now, or `None` if nobody can say it.
    pub async fn put_wish_away(
        &self,
        tap: Tap<'_>,
        task: &str,
        id: &str,
        how: Option<&str>,
    ) -> Result<Tapped<()>> {
        let what = json(&("put wish away", task, id));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Around(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = crate::tasks::project_of(&mut tx, tap.space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let Some(line) = lines::of_wish(&mut tx, tap.space, (task, id)).await? else {
            return Ok(Refusal::Outdated.into());
        };
        let there = wish(&mut tx, tap.space, &line).await?;
        let is_old = |one: &WishView| match one.state {
            WishState::Old(_) => true,
            WishState::Asks | WishState::Waits => how != Some(&*one.how),
            _ => false,
        };
        if !there.is_some_and(|one| one.id == id && is_old(&one)) {
            return Ok(Refusal::Outdated.into());
        }
        end(&mut tx, tap.space, &line, "put_away", tap.owner).await?;
        answered(&mut tx, tap.space, id).await?;
        tap.record(&mut tx, &what, id, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The no of the owner that holds for this change.
    pub async fn no_to_wish(&self, space: &str, line: &str) -> Result<Option<NoView>> {
        no(&mut *self.0.begin().await?, space, line).await
    }

    /// The changes of all such noes, in one question.
    pub async fn noes_to_wishes(&self, space: &str) -> Result<BTreeSet<String>> {
        let all: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT line FROM create_wishes
            WHERE space=? AND state='declined' AND back IS NULL",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        Ok(all.into_iter().collect())
    }

    /// The owner lets their right count for this task again, after a no. `id` is that no, and `rule` the
    /// number of the right on screen. As with a new one, it is for what comes from now on.
    pub async fn let_rule_count(
        &self,
        tap: Tap<'_>,
        task: &str,
        (id, number): (&str, i64),
    ) -> Result<Tapped<()>> {
        let what = json(&("let rule count", task, id, number));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Around(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = crate::tasks::project_of(&mut tx, tap.space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let Some(line) = lines::of_wish(&mut tx, tap.space, (task, id)).await? else {
            return Ok(Refusal::Outdated.into());
        };
        let there = no(&mut tx, tap.space, &line).await?;
        let right = rule(&mut tx, tap.space, &project).await?;
        if there.is_none_or(|one| one.id != id) || right.is_none_or(|one| one.number != number) {
            return Ok(Refusal::Outdated.into());
        }
        take_back(&mut tx, tap.space, &line, tap.owner).await?;
        tap.record(&mut tx, &what, id, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The right of the owner that counts for the draft of a task now, whatever became of it.
    pub async fn draft_rule(&self, space: &str, task: &str) -> Result<Option<CreateRule>> {
        let mut tx = self.0.begin().await?;
        match draft_rights::view(&mut tx, space, task).await? {
            Some(there) => draft_rights::rule(&mut tx, space, task, there.number, None).await,
            None => Ok(None),
        }
    }

    pub async fn create_rule(&self, space: &str, project: &str) -> Result<Option<CreateRule>> {
        rule(&mut *self.0.begin().await?, space, project).await
    }

    /// The owner says who may open something new in a project. Only for its one place, so there is no
    /// exception for a task. `new` is the right, its sentence, the artifact type and its digest, and `None` leaves
    /// it to the owner's tap. `was` is the number on screen, and 0 if there was none.
    pub async fn set_create_rule(
        &self,
        tap: Tap<'_>,
        project: &str,
        new: Option<(&Right, &str, &str, &str)>,
        was: i64,
        now: i64,
    ) -> Result<Tapped<()>> {
        // Only what the owner said, so that a repeated tap needs nothing that the Host has to look up.
        let what = json(&(
            ("set create rule", project, was),
            new.map(|(right, says, ..)| (name(right.who), right.draft, right.words, says)),
        ));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(project))
            .await?
        {
            return Ok(earlier.into());
        }
        let lead: Option<Option<String>> =
            sqlx::query_scalar("SELECT lead_account FROM projects WHERE space=? AND id=?")
                .bind(tap.space)
                .bind(project)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(lead) = lead else {
            return Ok(Refusal::Missing.into());
        };
        let there = rule(&mut tx, tap.space, project).await?;
        if there.as_ref().map_or(0, |one| one.number) != was {
            return Ok(Refusal::Outdated.into());
        }
        let for_lead = new.is_some_and(|(right, ..)| right.who == Who::Lead);
        if for_lead && lead.is_none() {
            return Ok(Refusal::NoLead.into());
        }
        let new = new.filter(|new| new.0.who != Who::Owner);
        if new.is_some()
            && crate::read::upstream(&mut tx, tap.space, project)
                .await?
                .is_none()
        {
            return Ok(Refusal::Outdated.into());
        }
        end_create_rule(&mut tx, tap, project, Some(now)).await?;
        if let Some((right, says, kind, digest)) = new {
            let bound = &right.bound;
            let mut input: std::collections::BTreeMap<String, Limit> =
                [("draft".to_owned(), Limit::Is(Value::YesNo(right.draft)))].into();
            if right.words {
                input.extend(["title", "text"].map(|name| (name.to_owned(), Limit::Open)));
            }
            let choice = Choice {
                who: right.who,
                conditions: vec![],
                input,
                every_hours: None,
                ready: None,
                again: None,
            };
            let binds = StoredBound::from(bound);
            let turn = tick(&mut tx).await?;
            sqlx::query(
                "INSERT INTO action_rules(space,project,number,kind,action,who,choice,says,digest,
                    lead_account,set_by,set_at,binds,turn)
                SELECT ?1,?2,coalesce(max(number),0)+1,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13
                FROM action_rules WHERE space=?1 AND project=?2",
            )
            .bind(tap.space)
            .bind(project)
            .bind(kind)
            .bind(CREATE)
            .bind(name(right.who))
            .bind(stored(&choice))
            .bind(says)
            .bind(digest)
            .bind(lead.filter(|_| for_lead))
            .bind(tap.owner)
            .bind(now)
            .bind(json(&binds))
            .bind(turn)
            .execute(&mut *tx)
            .await?;
        }
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The tasks for which a right can open something now. Nothing of them was ever sent, and either the
    /// result was accepted after the owner gave the right, or somebody asked for it since. So a new right
    /// opens nothing for old work. What the owner declined, or what waits for them already, stays so.
    pub async fn to_create(&self, space: &str) -> Result<Vec<ToCreate>> {
        due(&mut *self.0.begin().await?, space, None, None).await
    }

    /// The same selection as `to_create`, if the owner accepts the final result now.
    pub async fn on_acceptance(
        &self,
        space: &str,
        task: &str,
        result: &str,
    ) -> Result<Option<ToCreate>> {
        let mut tx = self.0.begin().await?;
        Ok(due(&mut tx, space, Some(task), Some(result)).await?.pop())
    }

    /// Asks the owner again for what is [`LEFT`] with them and holds a right back, if what somebody asked for since is not
    /// about that work, so that nothing is held back in secret. Whether it asked for anything.
    pub async fn ask_what_is_left(&self, space: &str) -> Result<bool> {
        let mut tx = self.0.begin().await?;
        if unasked(&mut tx, space).await?.is_empty() {
            return Ok(false);
        }
        drop(tx);
        let mut tx = self.write().await?;
        let all = unasked(&mut tx, space).await?;
        for (line, left) in &all {
            end(&mut tx, space, line, "replaced", WishBy::Rule.name()).await?;
            let (id, turn) = (new_id(&mut tx, "c").await?, tick(&mut tx).await?);
            sqlx::query(
                "INSERT INTO create_wishes(space,id,task,phase,generation,by,input,why,how,problem,at,turn,line)
                SELECT space,?,task,phase,generation,by,input,why,how,problem,at,?,line FROM create_wishes
                WHERE space=? AND id=?",
            )
            .bind(id)
            .bind(turn)
            .bind(space)
            .bind(left)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(!all.is_empty())
    }

    /// Something speaks against what a rule would open, so it waits for the owner from now on, with the
    /// reason. `wish` is the one that asked for it, if one did. `false` if anything is different since
    /// `of` was selected, such as a newer wish, a no or another right.
    pub async fn wait_for_owner(
        &self,
        space: &str,
        of: &ToCreate,
        wish: Option<&str>,
        (how, problem): (&str, &str),
        now: i64,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let touches = Touches::Accepted(&of.result);
        if touches.refused(&mut tx, space).await?.is_some() || !is_due(&mut tx, space, of).await? {
            return Ok(false);
        }
        match wish {
            Some(id) => {
                let sql = "UPDATE create_wishes SET problem=? WHERE space=? AND id=? AND line=?";
                let kept = sqlx::query(sql)
                    .bind(problem)
                    .bind(space)
                    .bind(id)
                    .bind(&of.line)
                    .execute(&mut *tx)
                    .await?;
                if kept.rows_affected() == 0 {
                    return Ok(false);
                }
            }
            None => drop(by_rule(&mut tx, space, of, (how, problem), now).await?),
        }
        if of.came_back.is_some() {
            asked_there(
                &mut tx,
                space,
                &of.task,
                ByItself::Open {
                    line: &of.line,
                    result: &of.result,
                },
            )
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }
}

async fn insert(
    tx: &mut SqliteConnection,
    space: &str,
    ((task, line), phase, generation): ((&str, &str), &str, i64),
    (by, call): (WishBy, Option<&str>),
    (input, why, how, problem): (&str, &str, &str, &str),
    now: i64,
) -> Result<SqliteRow> {
    let (id, turn) = (new_id(tx, "c").await?, tick(tx).await?);
    sqlx::query(
        "INSERT INTO create_wishes(space,id,task,phase,generation,by,input,why,how,problem,at,turn,
            asked_by,line)
        VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?) RETURNING *",
    )
    .bind(space)
    .bind(id)
    .bind(task)
    .bind(phase)
    .bind(generation)
    .bind(by.name())
    .bind(input)
    .bind(why)
    .bind(how)
    .bind(problem)
    .bind(now)
    .bind(turn)
    .bind(call)
    .bind(line)
    .fetch_one(tx)
    .await
}
