use orchard_core::{handoff, phase::Blocker, question};
use sqlx::{Result, SqliteConnection};

use crate::requests_outside::Held;

/// One tap of the signed-in owner. The Host makes it from the owner's session and never from
/// anything a worker sent, so a worker cannot do what needs one.
#[derive(Clone, Copy, Debug)]
pub struct Tap<'a> {
    pub space: &'a str,
    pub owner: &'a str,
    /// Made by the client for this tap, and sent again if the tap is repeated.
    pub request: &'a str,
    /// On an owner's start, the warning the page showed (which can be absent).
    pub warning: Option<&'a Option<String>>,
    pub sign_ins: &'a [(String, Option<i64>)],
}

impl crate::Store {
    /// Read before asking any tool or waiting for another tap. A tool can be ready again
    /// after a sign-out without giving a name on either side of it.
    pub async fn sign_ins(
        &self,
        space: &str,
        accounts: &[&str],
    ) -> Result<Vec<(String, Option<i64>)>> {
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        sqlx::query_as(
            "SELECT DISTINCT wanted.value, a.sign_outs FROM json_each(?) wanted
            LEFT JOIN accounts a ON a.space=? AND a.id=wanted.value",
        )
        .bind(crate::values::json(accounts))
        .bind(space)
        .fetch_all(&self.0)
        .await
    }
}

impl<'a> Tap<'a> {
    pub fn starting(mut self, warning: &'a Option<String>) -> Self {
        self.warning = Some(warning);
        self
    }

    pub fn when_starting(self, starts: bool, warning: &'a Option<String>) -> Self {
        if starts || warning.is_some() {
            self.starting(warning)
        } else {
            self
        }
    }

    fn compared<'b>(&self, what: &'b str) -> std::borrow::Cow<'b, str> {
        // Keep the earlier fields in place. Start history also reads taps with a model choice.
        match (what.strip_suffix(']'), self.warning) {
            (Some(open), Some(Some(warning))) => {
                format!("{open},{}]", crate::values::json(&("warning", warning))).into()
            }
            _ => what.into(),
        }
    }

    pub fn new(space: &'a str, owner: &'a str, request: &'a str) -> Self {
        Self {
            space,
            owner,
            request,
            sign_ins: &[],
            warning: None,
        }
    }

    pub fn checking(self, sign_ins: &'a [(String, Option<i64>)]) -> Self {
        Self { sign_ins, ..self }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Tapped<T> {
    Done(T),
    /// This tap already did its work, on this ID. Nothing changed now, so do not act on it again.
    Repeat(String),
    /// Nothing changed.
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// This request ID already made a different change.
    Conflict,
    Missing,
    /// What was on screen is no longer current.
    Outdated,
    EffectsChanged,
    NoteNeeded,
    /// An agent has these words, so they can no longer be changed or taken back.
    AlreadyGiven,
    /// The agent that the owner wants to interrupt could not go on: its account is at its limit.
    AtLimit,
    /// Or somebody else is signed in there than when it started, or nobody knows who.
    SomebodyElse,
    SignedOut,
    /// Or it has nothing yet that it could go on with, see [`orchard_core::same_agent`].
    NothingToGoOn,
    /// A thread is never empty.
    ThreadBegins,
    /// Nobody knows whether the same action happened before. The owner has to say so first, or to try
    /// it again knowing that.
    StillUnsure,
    /// The same action was done here since the reading that was on screen. The owner can look again and
    /// do it once more on purpose.
    DoneMeanwhile,
    /// Somebody else started a run of what it would ask for, with its link. Its outcome would count for
    /// this request.
    AtWork(Option<String>),
    /// It was asked for at this moment, and its outcome is still open.
    AlreadyAsked(i64),
    /// Nobody knows which runs are there already.
    PartsUnknown,
    /// A later commit is on its way to this pull request.
    BeingSent,
    /// Something was asked for at this pull request, and a later commit would come in between.
    AskedFor,
    /// Reopen the phase first. Nobody would read this now.
    PhaseDone,
    PhaseBlocked(Blocker),
    /// This revision is a brief, and an agent of this task designs first.
    NoDesign,
    /// Its workflow has a review, and none of this design is complete. The owner can say that they want none.
    NotReviewed,
    Answer(question::Refused),
    Handoff(handoff::Blocked),
    /// A check failed, is missing or still runs, and the owner did not accept that.
    ChecksNotPassed,
    /// Which checks run on a pull request of somebody else is chosen once, when its review starts.
    ReviewKeepsChecks,
    /// A question from a review of what somebody wrote in their own copy.
    NotForLeads,
    /// Stop the later phase first.
    LaterPhaseRunning,
    NoLead,
    /// The owner dropped the task. It has to be taken up again first.
    Dropped,
    /// This phase started by itself already, so there is nothing left to take back.
    HasStarted(String),
    /// The tool can say who is signed in and did not, so nothing can be approved beforehand on it.
    NobodyNamed,
    /// More than [`orchard_core::tries::MOST`].
    TooManyTries,
    /// The owner went on without this phase.
    PhaseLeftOut,
    /// What was left out cannot be brought back, because the work was sent without it.
    AlreadySent,
    /// Nor if it is merged.
    AlreadyMerged,
    /// Somebody holds the merge of this change, in Orchard or at its source.
    Held,
    /// Nobody can tell whether somebody holds it.
    HoldUnknown,
    /// The change that this one stands on is not merged. This is its title.
    BelowNotMerged(String),
    /// The initiative is complete or being completed. It has to be opened again first.
    /// This is its name.
    InitiativeComplete(String),
    /// The owner archived the project. It has to be brought back first.
    ProjectArchived,
    /// A worker of the project may still be running, so nothing of it is deleted.
    StillRuns,
    /// What a worker of the project left unsaved is not kept yet, so a deletion would lose it.
    EditsNotKept,
    /// A task of another project waits for one in this one. This is its title.
    WaitedFor(String),
    /// The design names a flag, and this is what is wrong with its schedule.
    Schedule(String),
    /// The design names several changes, and this is what is wrong with their list.
    Changes(String),
    /// Some people get this flag, and nobody would watch it any more. This is its title.
    FlagIsOpen(String),
    /// Another project has this key or had it.
    KeyTaken {
        key: String,
        /// Its name. `None` once it is deleted.
        by: Option<String>,
        /// It has it now.
        now: bool,
    },
    /// Everything still in the way at the instant the owner tried to archive.
    ArchiveBlocked {
        half_sent: Vec<crate::UnfinishedRequest>,
        flags: Vec<crate::WatchedFlag>,
    },
}

impl From<Held> for Refusal {
    fn from(held: Held) -> Self {
        match held {
            Held::AtWork(link) => Self::AtWork(link),
            Held::Unknown => Self::PartsUnknown,
            Held::Sending => Self::BeingSent,
        }
    }
}

impl<T> Tapped<T> {
    pub(crate) fn map<U>(self, into: impl FnOnce(T) -> U) -> Tapped<U> {
        match self {
            Self::Done(done) => Tapped::Done(into(done)),
            Self::Repeat(about) => Tapped::Repeat(about),
            Self::Refused(why) => Tapped::Refused(why),
        }
    }
}

impl<T> From<Refusal> for Tapped<T> {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// What an earlier tap with the same request ID means for this one, or why the task that it touches
/// does not take it.
pub(crate) enum Earlier {
    Same(String),
    Other,
    Refused(Refusal),
}

/// What a change touches, by the ID that the change has. Every tap names it, and so does everything
/// that a Lead writes. So one guard keeps a dropped task as it is until it is taken up, and all of a
/// archived project until it is brought back.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Touches<'a> {
    /// Nothing of a project, or stopping a worker, which is possible at any time.
    NoWork,
    Project(&'a str),
    Initiative(&'a str),
    /// A task, but not its work: what was said about points outside, holding it in a pause, and
    /// taking it up again.
    Around(&'a str),
    Task(&'a str),
    Phase(&'a str),
    Result(&'a str),
    Request(&'a str),
    /// What was accepted, also of a complete initiative: its branch, and taking it back.
    Accepted(&'a str),
}

impl Touches<'_> {
    /// Common local holds on an outgoing request. A push of accepted work keeps the
    /// exception for complete initiatives. A rule acting at a pull request does not.
    pub(crate) async fn stops_request(
        self,
        tx: &mut SqliteConnection,
        space: &str,
    ) -> Result<Option<crate::Stops>> {
        Ok(match self.refused(tx, space).await? {
            None => None,
            Some(Refusal::Dropped) => Some(crate::Stops::Dropped),
            Some(_) => Some(crate::Stops::Changed),
        })
    }

    /// Why nobody can change it now. `None` also if there is no such thing.
    pub async fn refused(self, tx: &mut SqliteConnection, space: &str) -> Result<Option<Refusal>> {
        self.checked(tx, space, None).await
    }

    async fn checked(
        self,
        tx: &mut SqliteConnection,
        space: &str,
        warning: Option<&Option<String>>,
    ) -> Result<Option<Refusal>> {
        let of_task = "SELECT project, id FROM tasks WHERE space=?1 AND id=?2";
        let (of, id) = match self {
            Self::NoWork => {
                return Ok(warning
                    .is_some_and(Option::is_some)
                    .then_some(Refusal::Outdated));
            }
            Self::Project(id) => ("SELECT ?2, NULL", id),
            Self::Initiative(id) => (
                "SELECT project, NULL FROM initiatives WHERE space=?1 AND id=?2",
                id,
            ),
            Self::Around(id) | Self::Task(id) => (of_task, id),
            Self::Phase(id) => (
                "SELECT project, task FROM phases WHERE space=?1 AND id=?2",
                id,
            ),
            Self::Request(id) => (
                "SELECT t.project, t.id FROM requests r JOIN tasks t ON t.space=r.space
                    AND t.id=r.task WHERE r.space=?1 AND r.id=?2",
                id,
            ),
            Self::Result(id) | Self::Accepted(id) => (
                "SELECT p.project, p.task FROM results r JOIN phases p ON p.space=r.space
                    AND p.id=r.phase WHERE r.space=?1 AND r.id=?2",
                id,
            ),
        };
        let found: Option<(bool, bool, Option<String>, Option<String>)> = sqlx::query_as(&format!(
            "WITH touched (project, task) AS ({of})
            SELECT EXISTS (SELECT 1 FROM archived_projects j WHERE j.space=?1 AND j.project=o.project),
            EXISTS (SELECT 1 FROM drops WHERE space=?1 AND task=o.task AND taken_up IS NULL),
            (SELECT i.name FROM members m JOIN initiatives i
                ON i.space=m.space AND i.id=m.initiative
                WHERE m.space=?1 AND m.task=o.task AND i.confirmed IS NOT NULL), o.project
            FROM touched o"
        ))
        .bind(space)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let (archived, dropped, complete, project) = found.unwrap_or_default();
        if let (Some(seen), Some(project)) = (warning, project) {
            let current = match crate::project_limits::read(tx, space, &project, false).await {
                Err(sqlx::Error::RowNotFound) => return Ok(Some(Refusal::Missing)),
                other => other?,
            };
            if &current.limits.warning().map(|why| why.to_string()) != seen {
                return Ok(Some(Refusal::Outdated));
            }
        }
        Ok(match self {
            _ if archived => Some(Refusal::ProjectArchived),
            Self::Around(_) => None,
            _ if dropped => Some(Refusal::Dropped),
            Self::Accepted(_) => None,
            _ => complete.map(Refusal::InitiativeComplete),
        })
    }
}

impl<T> From<Earlier> for Tapped<T> {
    fn from(earlier: Earlier) -> Self {
        match earlier {
            Earlier::Same(about) => Self::Repeat(about),
            Earlier::Other => Self::Refused(Refusal::Conflict),
            Earlier::Refused(why) => Self::Refused(why),
        }
    }
}

impl Tap<'_> {
    /// Look for this tap before checking anything else, because its own change makes the
    /// expected values stale. `what` is the operation with everything the client sent. A new tap
    /// is refused here if the task that it touches takes none.
    pub(crate) async fn earlier(
        &self,
        tx: &mut SqliteConnection,
        what: &str,
        touches: Touches<'_>,
    ) -> Result<Option<Earlier>> {
        let found: Option<(bool, String)> = sqlx::query_as(
            "SELECT owner=? AND what=?, about FROM commands WHERE space=? AND request=?",
        )
        .bind(self.owner)
        .bind(self.compared(what))
        .bind(self.space)
        .bind(self.request)
        .fetch_optional(&mut *tx)
        .await?;
        Ok(match found {
            Some((true, about)) => Some(Earlier::Same(about)),
            Some((false, _)) => Some(Earlier::Other),
            None => {
                for (account, count) in self.sign_ins {
                    let now: Option<(i64, bool)> = sqlx::query_as(
                        "SELECT sign_outs, signed_out IS 1 FROM accounts WHERE space=? AND id=?",
                    )
                    .bind(self.space)
                    .bind(account)
                    .fetch_optional(&mut *tx)
                    .await?;
                    let (Some(count), Some((now, out))) = (count, now) else {
                        return Ok(Some(Earlier::Refused(Refusal::Missing)));
                    };
                    if out || now != *count {
                        return Ok(Some(Earlier::Refused(Refusal::SignedOut)));
                    }
                }
                touches
                    .checked(tx, self.space, self.warning)
                    .await?
                    .map(Earlier::Refused)
            }
        })
    }

    /// Save the tap with the change it made. The caller commits both.
    ///
    /// The owner did something in `project`, so what its Lead got is counted anew.
    pub(crate) async fn record(
        &self,
        tx: &mut SqliteConnection,
        what: &str,
        about: &str,
        project: Option<&str>,
    ) -> Result<()> {
        sqlx::query("INSERT INTO commands(space,request,owner,what,about) VALUES (?,?,?,?,?)")
            .bind(self.space)
            .bind(self.request)
            .bind(self.owner)
            .bind(self.compared(what))
            .bind(about)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE projects SET lead_questions=0 WHERE space=? AND id=?")
            .bind(self.space)
            .bind(project)
            .execute(tx)
            .await?;
        Ok(())
    }
}
