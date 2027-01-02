//! Actions that only ask for something outside, and what became of each. See
//! [`orchard_core::request`]. What a look says about one, its news and its next try are one step.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    artifact::{FAILED, Followed, HAPPENED, How, Look, NO_ANSWER, OF_REQUESTS},
    delivery::NEWS,
    effective::{Again, Later, PartState},
    request::{
        After, Known, Last, Ran, Request, Seen, State, Unmet, Why, after, after_unread, next_try,
    },
};
use serde::{Deserialize, Serialize};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    action_rules::{RuleView, StoredTest, conditions, linked_rules, tests},
    artifact_actions::{ActionState, ActionWords},
    artifact_links::{hand_on, open_links},
    artifacts::OfKind,
    commands::Touches,
    values::{from_json, json},
};

const MINUTE: i64 = 60_000;

/// How to tell what became of an action, once its program did its part.
#[derive(Clone, Debug, PartialEq)]
pub struct ComesLater {
    pub later: Later,
    /// It changes the whole, such as a merge, so no later commit may come in between.
    pub holds: bool,
}

/// Why Orchard does not ask again by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Another version is there, and what was asked for counts anew.
    NewVersion,
    /// Another try would fail as well.
    Real,
    /// A condition of the rule does not hold any more.
    Condition,
    NoRule,
    LastTry,
    /// What the action does is something else than at the yes.
    Kind,
    /// The artifact is somewhere else than at the yes, or nobody knows for sure where and the action
    /// is another one somewhere.
    Place,
    /// The rule is another one, or is over.
    Rule,
    /// The owner said how it went.
    Settled,
}

impl Stopped {
    const ALL: [Self; 9] = [
        Self::NewVersion,
        Self::Real,
        Self::Condition,
        Self::NoRule,
        Self::LastTry,
        Self::Kind,
        Self::Place,
        Self::Rule,
        Self::Settled,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::NewVersion => "new_version",
            Self::Real => "real",
            Self::Condition => "condition",
            Self::NoRule => "no_rule",
            Self::LastTry => "last_try",
            Self::Kind => "kind",
            Self::Place => "place",
            Self::Rule => "rule",
            Self::Settled => "settled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedView {
    /// `None` until its program said that it asked.
    pub state: Option<State>,
    /// The part that tells how it went.
    pub part: Option<String>,
    /// Other parts of it that failed.
    pub also: Vec<String>,
    pub outcome: Option<String>,
    pub link: Option<String>,
    pub why: Option<Why>,
    pub stopped: Option<Stopped>,
    pub asked_at: Option<i64>,
    pub until: Option<i64>,
    pub ended_at: Option<i64>,
    pub next_at: Option<i64>,
    pub retry_waits: bool,
    /// The owner began to count anew with it.
    pub new_count: bool,
    /// There is a newer one for the same action here.
    pub replaced: bool,
}

/// What a news about a request says. Only its link is from others.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskedNews {
    pub action: String,
    /// Its name, and the title at that time.
    pub name: String,
    pub title: String,
    pub state: String,
    /// `real`, `flaky`, `unknown`, `last_try` or `waits` for one that failed.
    pub why: Option<String>,
    pub part: Option<String>,
    pub also: Vec<String>,
    pub outcome: Option<String>,
    /// The version that it was asked for, if another one is there now.
    pub asked_for: Option<String>,
}

/// What nobody may ask for now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    /// A run that nobody asked for through Orchard, with its link.
    AtWork(Option<String>),
    /// Nobody knows which runs there are, so an old one would count for this request.
    Unknown,
    /// A later commit is on its way there.
    Sending,
}

#[derive(Serialize, Deserialize)]
struct StoredLater {
    part: Option<String>,
    also: Vec<String>,
    happened: Vec<(String, StoredTest)>,
    instead: Vec<(String, StoredTest)>,
    failed: Vec<(String, StoredTest)>,
    minutes: u32,
    flaky: Vec<String>,
    real: Vec<String>,
}

fn stored(later: &Later) -> String {
    json(&StoredLater {
        part: later.part.clone(),
        also: later.also.clone(),
        happened: tests(&later.happened),
        instead: tests(&later.instead),
        failed: tests(&later.failed),
        minutes: later.minutes,
        flaky: later.flaky.clone(),
        real: later.real.clone(),
    })
}

fn later(text: &str) -> Result<Later> {
    let stored: StoredLater = from_json(text)?;
    Ok(Later {
        part: stored.part,
        also: stored.also,
        happened: conditions(stored.happened)?,
        instead: conditions(stored.instead)?,
        failed: conditions(stored.failed)?,
        minutes: stored.minutes,
        flaky: stored.flaky,
        real: stored.real,
    })
}

/// What let a request happen. A next try needs the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Bound {
    /// What the action was here, see [`crate::CanAct::digest`].
    action: Option<String>,
    /// Where the artifact was, if nobody had to doubt it.
    place: Option<String>,
    /// The rule that lets it happen by itself.
    rule: Option<BoundRule>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct BoundRule {
    project: String,
    number: i64,
    /// All of what an override says has the number 0, so its words tell one from another.
    says: String,
    tries: u32,
    minutes: u32,
}

impl Bound {
    pub async fn to(
        tx: &mut SqliteConnection,
        (space, artifact, action): Here<'_>,
        kind: &OfKind,
        rule: Option<&RuleView>,
    ) -> Result<Self> {
        let place = sqlx::query_scalar(
            "SELECT iif(place_before IS NULL,lower(place),NULL) FROM artifacts
            WHERE space=? AND id=?",
        );
        let place = place.bind(space).bind(artifact).fetch_one(tx).await?;
        Ok(Self {
            action: kind.acts.get(action).map(|act| act.digest.clone()),
            place,
            rule: rule.map(BoundRule::from),
        })
    }
}

impl From<&RuleView> for BoundRule {
    fn from(rule: &RuleView) -> Self {
        let Again { tries, minutes } = rule.choice.again.unwrap_or_default();
        Self {
            project: rule.project.clone(),
            number: rule.number,
            says: rule.says.clone(),
            tries,
            minutes,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoredPart {
    name: String,
    version: String,
    run: String,
    state: String,
    outcome: Option<String>,
    link: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct StoredParts {
    asked: Vec<(String, String)>,
    runs: Vec<StoredPart>,
}

pub(crate) fn parts_json(parts: Option<&Followed>) -> Option<String> {
    let Followed { asked, runs } = parts?;
    let runs = runs.iter().cloned().map(|part| StoredPart {
        name: part.name,
        version: part.version,
        run: part.run,
        state: part.state.name().into(),
        outcome: part.outcome,
        link: part.link,
    });
    Some(json(&StoredParts {
        asked: asked.clone(),
        runs: runs.collect(),
    }))
}

/// What the last look said about parts, if nobody has to doubt it.
async fn parts(tx: &mut SqliteConnection, space: &str, artifact: &str) -> Result<StoredParts> {
    let text: Option<String> =
        sqlx::query_scalar("SELECT parts FROM artifacts WHERE space=? AND id=? AND why IS NULL")
            .bind(space)
            .bind(artifact)
            .fetch_optional(tx)
            .await?
            .flatten();
    text.map_or(Ok(StoredParts::default()), |text| from_json(&text))
}

/// The run of one of its parts that did not end, whatever version it is about.
pub(crate) async fn at_work(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    later: &Later,
) -> Result<Option<Option<String>>> {
    let runs = parts(tx, space, artifact).await?.runs.into_iter();
    let mut runs = runs.filter(|run| later.parts().any(|name| *name == run.name));
    let runs = runs.find(|run| run.state == PartState::Running.name());
    Ok(runs.map(|run| run.link))
}

pub(crate) async fn held(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    outcome: &ComesLater,
) -> Result<Option<Held>> {
    let sending: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sendings s JOIN artifacts a ON a.space=s.space
            WHERE a.space=? AND a.id=? AND s.state='sending' AND s.onto IS NOT NULL
            AND lower(a.link)=lower('https://'||s.host||'/'||s.repository||'/pull/'||s.onto))",
    )
    .bind(space)
    .bind(artifact)
    .fetch_one(&mut *tx)
    .await?;
    if sending {
        return Ok(Some(Held::Sending));
    }
    if let Some(link) = at_work(tx, space, artifact, &outcome.later).await? {
        return Ok(Some(Held::AtWork(link)));
    }
    let version: String =
        sqlx::query_scalar("SELECT version FROM artifacts WHERE space=? AND id=?")
            .bind(space)
            .bind(artifact)
            .fetch_one(&mut *tx)
            .await?;
    let asked = parts(tx, space, artifact).await?.asked;
    let mut names = outcome.later.parts();
    let is_known = names.all(|name| asked.contains(&(name.clone(), version.clone())));
    Ok((!is_known).then_some(Held::Unknown))
}

/// Whether a request is open that a later commit to this pull request would come in between of.
pub(crate) async fn holds(
    tx: &mut SqliteConnection,
    space: &str,
    (host, repository, number): (&str, &str, i64),
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM action_requests r
            JOIN artifacts a ON a.space=r.space AND a.id=r.artifact
            WHERE r.space=? AND r.holds=1 AND r.replaced=0
            AND r.state IN ('sending','asked','running','no_answer')
            AND lower(a.link)=lower('https://'||?||'/'||?||'/pull/'||?))",
    )
    .bind(space)
    .bind(host)
    .bind(repository)
    .bind(number)
    .fetch_one(tx)
    .await
}

/// In the step that lets the program of this action start, so that no crash loses which runs were
/// there before.
pub(crate) async fn begin(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    outcome: &ComesLater,
    bound: &Bound,
    by_owner: bool,
) -> Result<()> {
    let (artifact, name, version, previous): (String, String, String, Option<String>) =
        sqlx::query_as(
            "SELECT a.artifact, a.action, a.version,
                (SELECT json_array(r.action,r.next_at) FROM action_requests r
                WHERE r.space=a.space AND r.artifact=a.artifact AND r.name=a.action AND r.replaced=0)
            FROM artifact_actions a WHERE a.space=? AND a.id=?",
        )
        .bind(space)
        .bind(action)
        .fetch_one(&mut *tx)
        .await?;
    let seen = parts(tx, space, &artifact).await?.runs.into_iter();
    let seen: BTreeSet<_> = seen.map(|run| (run.name, run.run)).collect();
    // Orchard would not have gone on by itself, so this tap begins to count.
    let anew: Option<bool> = sqlx::query_scalar(
        "UPDATE action_requests SET replaced=1, next_at=NULL
        WHERE space=? AND artifact=? AND name=? AND replaced=0
        RETURNING version=? AND (stopped IS NOT NULL OR state='no_answer')",
    )
    .bind(space)
    .bind(&artifact)
    .bind(&name)
    .bind(&version)
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO action_requests(space,action,artifact,name,version,later,holds,seen,state,bound,
            new_count,previous_try)
        VALUES (?,?,?,?,?,?,?,?,'sending',?,?,?)",
    )
    .bind(space)
    .bind(action)
    .bind(artifact)
    .bind(name)
    .bind(version)
    .bind(stored(&outcome.later))
    .bind(outcome.holds)
    .bind(json(&seen))
    .bind(json(bound))
    .bind(by_owner && anew == Some(true))
    .bind(previous)
    .execute(tx)
    .await?;
    Ok(())
}

/// The space, the artifact and the name of the action.
type Here<'a> = (&'a str, &'a str, &'a str);

/// All asks for this version since the count began.
async fn tries(tx: &mut SqliteConnection, here: Here<'_>, version: &str) -> Result<u32> {
    let (space, artifact, name) = here;
    sqlx::query_scalar(
        "WITH here AS (SELECT rowid AS n, new_count FROM action_requests
            WHERE space=? AND artifact=? AND name=? AND version=?)
        SELECT count(*) FROM here
        WHERE n>=coalesce((SELECT max(n) FROM here WHERE new_count=1),0)",
    )
    .bind(space)
    .bind(artifact)
    .bind(name)
    .bind(version)
    .fetch_one(tx)
    .await
}

pub(crate) async fn last(
    tx: &mut SqliteConnection,
    here: Here<'_>,
    version: &str,
    bound: &Bound,
    now: i64,
) -> Result<Option<Last>> {
    let (space, artifact, name) = here;
    let row: Option<(String, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT state, version, next_at, bound FROM action_requests
        WHERE space=? AND artifact=? AND name=? AND replaced=0",
    )
    .bind(space)
    .bind(artifact)
    .bind(name)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((state, asked_for, next_at, was)) = row else {
        return Ok(None);
    };
    let next_at = next_at.filter(|_| from_json(&was).is_ok_and(|was: Bound| was == *bound));
    Ok(Some(Last {
        failed: state == State::Failed.name(),
        same_version: asked_for == version,
        tries: tries(tx, here, version).await?,
        next_in: next_at.map(|at| (at - now).max(0)),
    }))
}

/// One request as it is stored.
struct Stored {
    action: String,
    name: String,
    version: String,
    later: Later,
    seen: BTreeSet<(String, String)>,
    state: Option<State>,
    known: Known,
    bound: Bound,
    until: Option<i64>,
    ended_at: Option<i64>,
    next_at: Option<i64>,
}

impl Stored {
    fn request(&self, was: State) -> Request<'_> {
        Request {
            later: &self.later,
            version: &self.version,
            seen: &self.seen,
            until: self.until.unwrap_or(i64::MAX),
            was,
            known: &self.known,
        }
    }
}

fn state(name: &str) -> Option<State> {
    State::ALL.into_iter().find(|one| one.name() == name)
}

fn why(name: &str) -> Option<Why> {
    Why::ALL.into_iter().find(|one| one.name() == name)
}

fn read(row: &SqliteRow) -> Result<Stored> {
    Ok(Stored {
        action: row.try_get("action")?,
        name: row.try_get("name")?,
        version: row.try_get("version")?,
        later: later(row.try_get("later")?)?,
        seen: from_json(row.try_get("seen")?)?,
        state: state(row.try_get("state")?),
        known: Known {
            why: row.try_get::<Option<&str>, _>("why")?.and_then(why),
            run: match row.try_get("run")? {
                Some(run) => Some(Ran {
                    run,
                    outcome: row.try_get("outcome")?,
                    link: row.try_get("link")?,
                }),
                None => None,
            },
            also: from_json(row.try_get("also")?)?,
        },
        bound: from_json(row.try_get("bound")?)?,
        until: row.try_get("until")?,
        ended_at: row.try_get("ended_at")?,
        next_at: row.try_get("next_at")?,
    })
}

/// The newest one of each action, unless the owner said how it went.
async fn newest(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    action: Option<&str>,
) -> Result<Vec<Stored>> {
    let rows = sqlx::query(
        "SELECT * FROM action_requests WHERE space=?1 AND artifact=?2 AND (?3 IS NULL OR action=?3)
        AND replaced=0 AND stopped IS NOT 'settled' ORDER BY rowid",
    )
    .bind(space)
    .bind(artifact)
    .bind(action)
    .fetch_all(tx)
    .await?;
    rows.iter().map(read).collect()
}

/// What a look says about what was asked for here. It is part of the step that keeps the look.
pub(crate) async fn read_on(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    kind: &OfKind,
    look: &Look,
    began: i64,
    now: i64,
) -> Result<()> {
    for mut one in newest(tx, space, artifact, None).await? {
        let (Some(was), here) = (one.state, (space, artifact)) else {
            continue;
        };
        if was == State::Happened {
            continue;
        }
        let request = one.request(was);
        let seen = Seen {
            reading: &look.reading,
            fields: &kind.fields,
            parts: look.parts.as_ref().map(|parts| &*parts.runs),
            began,
        };
        let after = after(&request, &seen);
        let version = &*look.reading.version;
        if was == State::Failed {
            match after.state {
                // Its source refused this one, so somebody else did it.
                State::Happened if one.until.is_none() => {
                    stop(tx, space, &one.action, Stopped::Settled).await?;
                    continue;
                }
                State::Happened => {}
                _ if one.next_at.is_none() => continue,
                _ => {
                    failed(tx, here, &one, Some(kind), version, now).await?;
                    continue;
                }
            }
        }
        let state = after.state;
        if !keep(tx, space, &mut one, after, now).await? {
            continue;
        }
        match state {
            State::Failed => failed(tx, here, &one, Some(kind), version, now).await?,
            State::Happened => {
                // What is different now came of it, so it is no reason to ask again.
                sqlx::query("UPDATE rule_grounds SET settled=0 WHERE space=? AND last=?")
                    .bind(space)
                    .bind(&one.action)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("UPDATE artifact_actions SET after=? WHERE space=? AND id=?")
                    .bind(version)
                    .bind(space)
                    .bind(&one.action)
                    .execute(&mut *tx)
                    .await?;
                tell(tx, here, &one, HAPPENED, None, now).await?;
            }
            _ => tell_no_answer(tx, here, &one, now).await?,
        }
    }
    Ok(())
}

/// After an hour an old answer still cannot say how a request went, even one that failed.
/// Only a pending retry can end here, even if we already said it was waiting.
pub(crate) async fn needs_answer(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    now: i64,
) -> Result<bool> {
    let mut needs = false;
    for one in newest(tx, here.0, here.1, None).await? {
        if one.state == Some(State::Happened) {
            continue;
        }
        needs = true;
        if one.state == Some(State::Failed) {
            stop(tx, here.0, &one.action, Stopped::LastTry).await?;
            if one.next_at.is_some() {
                tell_failed(tx, here, &one, Stopped::LastTry, now).await?;
            }
        }
    }
    Ok(needs)
}

/// The same for a look that could not read the artifact. Then nobody can answer in time.
pub(crate) async fn unread(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    began: i64,
    now: i64,
) -> Result<()> {
    for mut one in newest(tx, here.0, here.1, None).await? {
        let after = one
            .state
            .and_then(|was| after_unread(&one.request(was), began));
        if let Some(after) = after
            && keep(tx, here.0, &mut one, after, now).await?
        {
            tell_no_answer(tx, here, &one, now).await?;
        }
    }
    Ok(())
}

/// Says whether it has an end now that it did not have before.
async fn keep(
    tx: &mut SqliteConnection,
    space: &str,
    one: &mut Stored,
    after: After,
    now: i64,
) -> Result<bool> {
    let After { state, known } = after;
    if Some(state) == one.state && known == one.known {
        return Ok(false);
    }
    let ends = Some(state) != one.state && !matches!(state, State::Asked | State::Running);
    let run = known.run.as_ref();
    sqlx::query(
        "UPDATE action_requests SET state=?, why=?, run=?, outcome=?, link=?, also=?,
        ended_at=iif(?,?,ended_at), next_at=NULL, stopped=NULL WHERE space=? AND action=?",
    )
    .bind(state.name())
    .bind(known.why.map(Why::name))
    .bind(run.map(|run| &run.run))
    .bind(run.and_then(|run| run.outcome.as_ref()))
    .bind(run.and_then(|run| run.link.as_ref()))
    .bind(json(&known.also))
    .bind(ends)
    .bind(now)
    .bind(space)
    .bind(&one.action)
    .execute(tx)
    .await?;
    one.state = Some(state);
    one.known = known;
    if ends {
        one.ended_at = Some(now);
    }
    Ok(ends)
}

pub(crate) async fn cancel(tx: &mut SqliteConnection, space: &str, action: &str) -> Result<()> {
    let removed: Option<(String, String, Option<String>)> = sqlx::query_as(
        "DELETE FROM action_requests WHERE space=? AND action=?
        AND state='sending' AND replaced=0 RETURNING artifact,name,previous_try",
    )
    .bind(space)
    .bind(action)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((artifact, name, Some(previous))) = removed {
        sqlx::query(
            "UPDATE action_requests SET replaced=0,next_at=?2->>1
            WHERE space=?1 AND action=(?2->>0) AND artifact=?3 AND name=?4 AND replaced=1",
        )
        .bind(space)
        .bind(previous)
        .bind(artifact)
        .bind(name)
        .execute(tx)
        .await?;
    }
    Ok(())
}

/// The program of the artifact type answered, or its trace did after a crash. Without a request the action is
/// as it says.
pub(crate) async fn answered(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    end: ActionState,
    now: i64,
) -> Result<()> {
    match end {
        // It did it at once, so there is nothing to follow.
        ActionState::Did => {
            sqlx::query("DELETE FROM action_requests WHERE space=? AND action=?")
                .bind(space)
                .bind(action)
                .execute(tx)
                .await?;
        }
        ActionState::Asked => {
            let row = sqlx::query(
                "SELECT r.later, x.decided_at FROM action_requests r
                JOIN artifact_actions x ON x.space=r.space AND x.id=r.action
                WHERE r.space=? AND r.action=?",
            )
            .bind(space)
            .bind(action)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(row) = row else { return Ok(()) };
            let minutes = later(row.try_get("later")?)?.minutes;
            let at: i64 = row.try_get("decided_at")?;
            sqlx::query(
                "UPDATE action_requests SET state='asked', asked_at=?, until=?
                WHERE space=? AND action=? AND state='sending'",
            )
            .bind(at)
            .bind(at + i64::from(minutes) * MINUTE)
            .bind(space)
            .bind(action)
            .execute(tx)
            .await?;
        }
        ActionState::Refused | ActionState::DidNot => {
            let place: Option<(String, String)> = sqlx::query_as(
                "UPDATE action_requests SET state='failed', why='unknown', ended_at=?1
                WHERE space=?2 AND action=?3 AND state='sending'
                RETURNING artifact, (SELECT a.version FROM artifacts a
                    WHERE a.space=?2 AND a.id=artifact)",
            )
            .bind(now)
            .bind(space)
            .bind(action)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((artifact, version)) = place else {
                return Ok(());
            };
            for one in newest(tx, space, &artifact, Some(action)).await? {
                failed(tx, (space, &artifact), &one, None, &version, now).await?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The owner says how it went, or that it stays as it is.
pub(crate) async fn settle(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    happened: bool,
    now: i64,
) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE action_requests SET state=iif(?1,'happened','failed'), next_at=NULL,
            stopped=iif(?1,NULL,'settled'), why=iif(?1,NULL,coalesce(why,'unknown')),
            asked_at=coalesce(asked_at,?2), until=coalesce(until,?2), ended_at=coalesce(ended_at,?2)
        WHERE space=?3 AND action=?4 AND replaced=0
        AND (state='no_answer' OR state='failed' AND stopped='last_try'
            OR state='sending' AND EXISTS (SELECT 1 FROM artifact_actions x
                WHERE x.space=?3 AND x.id=?4 AND x.state='unsure'))",
    )
    .bind(happened)
    .bind(now)
    .bind(space)
    .bind(action)
    .execute(tx)
    .await?;
    Ok(done.rows_affected() == 1)
}

async fn stop(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    stopped: Stopped,
) -> Result<()> {
    sqlx::query("UPDATE action_requests SET next_at=NULL, stopped=? WHERE space=? AND action=?")
        .bind(stopped.name())
        .bind(space)
        .bind(action)
        .execute(tx)
        .await?;
    Ok(())
}

/// Keeping a retry does not let it act. Only a link with the same rule can carry it.
#[derive(Clone, Copy)]
enum Retry {
    Coming { back: Option<i64> },
    Resting { others: bool },
    Ended,
}

async fn retry(
    tx: &mut SqliteConnection,
    here: Here<'_>,
    bound: &BoundRule,
    kind: Option<&OfKind>,
) -> Result<Retry> {
    let mut rests = false;
    let mut others = false;
    let mut back = None;
    for link in linked_rules(tx, here, kind).await? {
        others |= !link.stopped;
        if !link.confirmed || link.project != bound.project {
            continue;
        }
        let same = match &link.rule {
            Some(rule) => {
                rule.choice.who == orchard_core::artifact::Who::ByItself
                    && BoundRule::from(rule) == *bound
            }
            // Only the artifact type knows the words of an override. The look before acting checks them.
            None => kind.is_none() && bound.number == 0,
        };
        if same {
            if link.stopped {
                rests = true;
            } else if let Some(at) = link.back {
                back = Some(back.map_or(at, |old: i64| old.min(at)));
            } else {
                return Ok(Retry::Coming { back: None });
            }
        }
    }
    Ok(if back.is_some() {
        Retry::Coming { back }
    } else if rests {
        Retry::Resting { others }
    } else {
        Retry::Ended
    })
}

/// A change of tasks or rules can leave another task waiting even if no more looks are due.
pub(crate) async fn reconsider(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    now: i64,
) -> Result<()> {
    let rows = sqlx::query(
        "SELECT r.* FROM action_requests r WHERE r.space=?1 AND r.replaced=0 AND r.next_at IS NOT NULL
        AND (json_extract(r.bound,'$.rule.project')=?2 OR EXISTS (
            SELECT 1 FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
            WHERE l.space=r.space AND l.artifact=r.artifact AND l.ended IS NULL AND t.project=?2))",
    )
    .bind(space)
    .bind(project)
    .fetch_all(&mut *tx)
    .await?;
    for row in rows {
        let one = read(&row)?;
        let here = (space, row.try_get("artifact")?);
        failed(tx, here, &one, None, &one.version, now).await?;
    }
    Ok(())
}

async fn failed(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    one: &Stored,
    kind: Option<&OfKind>,
    version: &str,
    now: i64,
) -> Result<()> {
    let (at, retry) = match next(tx, here, one, kind, version).await? {
        Ok(plan) => plan,
        Err(stopped) => {
            stop(tx, here.0, &one.action, stopped).await?;
            return tell_failed(tx, here, one, stopped, now).await;
        }
    };
    if one.next_at.is_none() {
        sqlx::query("UPDATE action_requests SET next_at=? WHERE space=? AND action=?")
            .bind(at)
            .bind(here.0)
            .bind(&one.action)
            .execute(&mut *tx)
            .await?;
    }
    let waits = match retry {
        Retry::Resting { others } => others,
        Retry::Coming { back } => back == Some(now) && one.next_at.unwrap_or(at) <= now,
        Retry::Ended => false,
    };
    if waits {
        tell_waits_once(tx, here, one, now).await?;
    }
    Ok(())
}

async fn next(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    one: &Stored,
    kind: Option<&OfKind>,
    version: &str,
) -> Result<std::result::Result<(i64, Retry), Stopped>> {
    if version != one.version {
        return Ok(Err(Stopped::NewVersion));
    }
    if one.known.why == Some(Why::Real) {
        return Ok(Err(Stopped::Real));
    }
    let Some(bound) = &one.bound.rule else {
        return Ok(Err(Stopped::NoRule));
    };
    // Without the artifact type the next look finds out whether something else counts now.
    if let Some(kind) = kind {
        let here = (space, artifact, &*one.name);
        let now = Bound::to(tx, here, kind, None).await?;
        let may_differ = kind.acts.get(&one.name).is_some_and(|act| act.may_differ);
        if may_differ || now.place != one.bound.place {
            return Ok(Err(Stopped::Place));
        }
        if now.action != one.bound.action {
            return Ok(Err(Stopped::Kind));
        }
    }
    let retry = retry(tx, (space, artifact, &one.name), bound, kind).await?;
    if matches!(retry, Retry::Ended) {
        return Ok(Err(Stopped::Rule));
    }
    let again = Again {
        tries: bound.tries,
        minutes: bound.minutes,
    };
    let tries = tries(tx, (space, artifact, &one.name), version).await?;
    let ended = one.ended_at.unwrap_or_default();
    Ok(next_try(again, tries, ended)
        .map(|at| (at, retry))
        .ok_or(Stopped::LastTry))
}

/// The failed request whose next try is due.
pub(crate) async fn due(
    tx: &mut SqliteConnection,
    (space, artifact, name): Here<'_>,
    now: i64,
) -> Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT action FROM action_requests
        WHERE space=? AND artifact=? AND name=? AND replaced=0 AND next_at<=?",
    )
    .bind(space)
    .bind(artifact)
    .bind(name)
    .bind(now)
    .fetch_optional(tx)
    .await
}

/// The next try of this request is due, and something is in its way. Whatever passes has one deadline
/// and one news. Says whether anything is different now.
pub(crate) async fn cannot_ask(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    request: &str,
    unmet: Unmet,
    now: i64,
) -> Result<bool> {
    let (space, artifact) = here;
    let all = newest(tx, space, artifact, Some(request)).await?;
    let Some(one) = all.iter().find(|one| one.next_at.is_some()) else {
        return Ok(false);
    };
    let Some(bound) = &one.bound.rule else {
        return Ok(false);
    };
    if !matches!(
        retry(tx, (space, artifact, &one.name), bound, None).await?,
        Retry::Coming { .. }
    ) {
        return Ok(false);
    }
    if unmet == Unmet::Real {
        stop(tx, space, &one.action, Stopped::Condition).await?;
        tell_failed(tx, here, one, Stopped::Condition, now).await?;
        return Ok(true);
    }
    let patience = i64::from(one.later.minutes) * MINUTE;
    if one.next_at.is_none_or(|at| now < at + patience) {
        return Ok(false);
    }
    tell_waits_once(tx, here, one, now).await
}

async fn tell_waits_once(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    one: &Stored,
    now: i64,
) -> Result<bool> {
    let first = sqlx::query(
        "UPDATE action_requests SET told=1 WHERE space=? AND action=? AND told=0 AND replaced=0",
    )
    .bind(here.0)
    .bind(&one.action)
    .execute(&mut *tx)
    .await?;
    let is_first = first.rows_affected() == 1;
    if is_first {
        tell(tx, here, one, FAILED, Some("waits"), now).await?;
    }
    Ok(is_first)
}

async fn tell_failed(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    one: &Stored,
    stopped: Stopped,
    now: i64,
) -> Result<()> {
    let by_rule = one.bound.rule.is_some();
    let why = match stopped {
        // The rule goes on with what is there now.
        Stopped::NewVersion if by_rule => return Ok(()),
        // Whoever asked got this answer at once.
        Stopped::NoRule if one.until.is_none() => return Ok(()),
        Stopped::Settled => return Ok(()),
        Stopped::Real | Stopped::Condition => Some("real"),
        Stopped::LastTry => Some("last_try"),
        _ => one.known.why.map(Why::name),
    };
    // Stopping consumes the retry in this transaction. Only the earlier waiting notice uses told.
    tell(tx, here, one, FAILED, why, now).await
}

async fn tell_no_answer(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    one: &Stored,
    now: i64,
) -> Result<()> {
    tell(tx, here, one, NO_ANSWER, one.known.why.map(Why::name), now).await
}

/// Nothing in it is a word of others but the link, and the news says that apart.
async fn tell(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    one: &Stored,
    event: &str,
    why: Option<&str>,
    now: i64,
) -> Result<()> {
    let mut all = OF_REQUESTS.into_iter();
    let (_, says) = all
        .find(|(name, _)| *name == event)
        .expect("it is one of them");
    let (version, words): (String, String) = sqlx::query_as(
        "SELECT a.version, x.words FROM artifacts a JOIN artifact_actions x
            ON x.space=a.space AND x.artifact=a.id WHERE a.space=? AND a.id=? AND x.id=?",
    )
    .bind(space)
    .bind(artifact)
    .bind(&one.action)
    .fetch_one(&mut *tx)
    .await?;
    let words: ActionWords = from_json(&words)?;
    let run = one.known.run.as_ref();
    let request = json(&AskedNews {
        action: one.action.clone(),
        name: one.name.clone(),
        title: words.title,
        state: one.state.map_or("sending", State::name).into(),
        why: why.map(Into::into),
        part: one.later.part.clone(),
        also: one.known.also.clone(),
        outcome: run.and_then(|run| run.outcome.clone()),
        asked_for: (version != one.version).then(|| one.version.clone()),
    });
    // Waiting and stopping can share a timestamp and the same request.failed event name.
    let delivery = if event == FAILED && why != Some("waits") {
        format!("{} {event} final {now}", one.action)
    } else {
        format!("{} {event} {now}", one.action)
    };
    let seq: i64 = sqlx::query_scalar(
        "INSERT INTO events(space,connection,delivery,artifact,kind,revision,key,value,required,
            author)
        SELECT space, kind, ?1, id, ?2, version, ?3, '', 1, '' FROM artifacts
        WHERE space=?4 AND id=?5 RETURNING seq",
    )
    .bind(delivery)
    .bind(NEWS)
    .bind(event)
    .bind(space)
    .bind(artifact)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO artifact_news(space,seq,artifact,event,says,reading,version,at,closed,edited,
            older,request,link)
        SELECT space, ?, id, ?, ?, reading, version, ?, 1, 0, 0, ?, ? FROM artifacts
        WHERE space=? AND id=?",
    )
    .bind(seq)
    .bind(event)
    .bind(says)
    .bind(now)
    .bind(request)
    .bind(run.and_then(|run| run.link.as_ref()))
    .bind(space)
    .bind(artifact)
    .execute(&mut *tx)
    .await?;
    let suggests = How::of_own(event).unwrap_or(How::Batch);
    for link in open_links(tx, space, artifact).await? {
        // A held retry is news for the other tasks, not a reason to summon the owner of a dropped one.
        if why == Some("waits")
            && Touches::Task(&link.task)
                .stops_request(tx, space)
                .await?
                .is_some()
        {
            continue;
        }
        let how = link.how(event, suggests);
        if how != How::Observe {
            hand_on(tx, space, &link, seq, true, how == How::Wake).await?;
        }
    }
    Ok(())
}

/// Of the row of an action, if it has one. Its columns begin with `r_`.
pub(crate) async fn view(tx: &mut SqliteConnection, row: &SqliteRow) -> Result<Option<AskedView>> {
    let Some(is) = row.try_get::<Option<&str>, _>("r_state")? else {
        return Ok(None);
    };
    let stopped: Option<&str> = row.try_get("r_stopped")?;
    let mut all = Stopped::ALL.into_iter();
    let mut next_at: Option<i64> = row.try_get("r_next_at")?;
    let mut retry_waits = false;
    let mut stopped = all.find(|one| Some(one.name()) == stopped);
    if next_at.is_some() {
        let bound: Bound = from_json(row.try_get("r_bound")?)?;
        if let Some(rule) = bound.rule {
            let here = (
                row.try_get("space")?,
                row.try_get("artifact")?,
                row.try_get("action")?,
            );
            match retry(tx, here, &rule, None).await? {
                Retry::Coming { .. } => {}
                Retry::Resting { .. } => {
                    next_at = None;
                    retry_waits = true;
                }
                Retry::Ended => {
                    next_at = None;
                    stopped = Some(Stopped::Rule);
                }
            }
        }
    }
    Ok(Some(AskedView {
        state: state(is),
        part: later(row.try_get("r_later")?)?.part,
        also: from_json(row.try_get("r_also")?)?,
        outcome: row.try_get("r_outcome")?,
        link: row.try_get("r_link")?,
        why: row.try_get::<Option<&str>, _>("r_why")?.and_then(why),
        stopped,
        asked_at: row.try_get("r_asked_at")?,
        until: row.try_get("r_until")?,
        ended_at: row.try_get("r_ended_at")?,
        next_at,
        retry_waits,
        new_count: row.try_get("r_new_count")?,
        replaced: row.try_get("r_replaced")?,
    }))
}

/// What [`view`] reads.
pub(crate) const COLUMNS: &str = "r.state AS r_state, r.later AS r_later, r.also AS r_also,
    r.outcome AS r_outcome, r.link AS r_link, r.why AS r_why, r.stopped AS r_stopped,
    r.asked_at AS r_asked_at, r.until AS r_until, r.ended_at AS r_ended_at, r.next_at AS r_next_at, r.bound AS r_bound,
    r.new_count AS r_new_count, r.replaced AS r_replaced";

/// The parts that a look has to ask about because of what was asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct ToFollow {
    pub outcome: ComesLater,
    pub version: String,
}

impl Store {
    pub async fn to_follow(&self, space: &str, artifact: &str) -> Result<Vec<ToFollow>> {
        let rows: Vec<(String, String, bool)> = sqlx::query_as(
            "SELECT later, version, holds FROM action_requests WHERE space=? AND artifact=?
            AND replaced=0 AND state<>'happened' AND stopped IS NOT 'settled' ORDER BY rowid",
        )
        .bind(space)
        .bind(artifact)
        .fetch_all(&self.0)
        .await?;
        let one = |(text, version, holds): (String, String, bool)| {
            let later = later(&text)?;
            let outcome = ComesLater { later, holds };
            Ok(ToFollow { outcome, version })
        };
        rows.into_iter().map(one).collect()
    }

    /// The artifacts whose last look is not enough, because a next try is due or a deadline is over,
    /// and the moment of the next one.
    pub async fn next_of_requests(&self, space: &str) -> Result<Vec<(String, i64)>> {
        let mut tx = self.0.begin().await?;
        let rows = sqlx::query(
            "SELECT artifact, name, bound, next_at, until FROM action_requests
            WHERE space=? AND replaced=0 AND (state IN ('asked','running') OR next_at IS NOT NULL)",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let mut times = BTreeMap::new();
        for row in rows {
            let artifact: &str = row.try_get("artifact")?;
            let at = if let Some(at) = row.try_get::<Option<i64>, _>("next_at")? {
                let bound: Bound = from_json(row.try_get("bound")?)?;
                let here = (space, artifact, row.try_get("name")?);
                if let Some(rule) = &bound.rule
                    && matches!(
                        retry(&mut tx, here, rule, None).await?,
                        Retry::Resting { .. }
                    )
                {
                    continue;
                }
                at
            } else {
                row.try_get("until")?
            };
            let first = times.entry(artifact.to_owned()).or_insert(at);
            *first = at.min(*first);
        }
        Ok(times.into_iter().collect())
    }
}
