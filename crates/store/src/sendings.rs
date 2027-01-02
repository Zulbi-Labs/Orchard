//! What the owner sent to the place of a project, one pull request for each tap. See decision 014.

use std::collections::BTreeMap;

use orchard_core::point::{self, Point, Reading};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    artifact_links::{About, Linked, LinkedBy, NewLink, link, stands_at},
    board::{Board, tick},
    came_back::linked_late,
    commands::{Refusal, Tap, Tapped, Touches},
    drafted::{GIVEN, is_ending},
    lines,
    read::upstream,
    requests_outside::holds,
    tasks::project_of,
    values::{json, new_id},
    wishes::{self, Gives, Stops, ToCreate},
    words::SENT_FOR,
};

/// What each change has accepted and what its task sent, read together for Home.
pub struct Sendings {
    /// What a rule can still open, as in [`Store::to_create`].
    pub due: Vec<ToCreate>,
    pub accepted: BTreeMap<String, String>,
    pub by_task: BTreeMap<String, Vec<SendingView>>,
}

/// Everything that is sent, as the owner saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSending {
    /// The accepted result of the whole change.
    pub result: String,
    pub host: String,
    pub repository: String,
    /// Everybody could read it when the owner agreed.
    pub public: bool,
    /// Everybody in the company that owns the repository could, and nobody else.
    pub internal: bool,
    pub base: String,
    pub branch: String,
    pub parent: String,
    /// The accepted save. The commit has its files.
    pub files: String,
    pub author: String,
    /// The first line of the commit, and of the pull request too if `request_title` says no other one.
    pub title: String,
    /// Words of an agent that the owner did not read never get into the commit.
    pub request_title: Option<String>,
    pub text: String,
    pub credit: String,
    /// Seconds since 1970, for the author and the committer.
    pub at: i64,
    pub commit: String,
    /// The number of the open pull request that gets this on top of `parent`. Without one, this
    /// opens a pull request of its own.
    pub onto: Option<i64>,
    /// The commit of the base branch that came into the work after `parent`. The commit names it
    /// as its second parent.
    pub joined: Option<String>,
    /// The head of the change below that went into this work, directly or through the base branch.
    pub stands_on: Option<String>,
    pub draft: bool,
    /// Who opens pull requests of this project, as the owner had chosen it in the settings then.
    pub chose: Option<String>,
    /// The artifact type that opens it. Without one, `gh` does.
    pub opens: Option<String>,
    /// Stands for how that artifact type opened a new one there when the owner agreed. It does nothing else.
    pub shown: Option<String>,
    /// The artifact type that the owner saw it become an artifact of. Their yes confirms that link, if the
    /// pull request is what they agreed to. A later commit has it from the one before.
    pub confirms: Option<String>,
    /// What that artifact type can recognize a second try by.
    pub operation: String,
}

/// What became of a link that Orchard makes for what it opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkedSending {
    Linked,
    /// There is nothing to link any more, or the owner took it off the task.
    Over,
    /// The ID belongs to an artifact with another address, so nobody knows which one the artifact type means.
    Another,
}

/// An opened one that no artifact type follows yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unlinked {
    pub id: String,
    pub host: String,
    pub repository: String,
    pub number: i64,
    pub confirms: Option<String>,
}

/// What an artifact type says that an opened one is.
#[derive(Clone, Copy, Debug)]
pub struct FoundSending<'a> {
    pub kind: &'a str,
    pub theirs: &'a str,
    /// The place whose rules the owner read when they sent it.
    pub place: Option<&'a str>,
    pub title: &'a str,
    pub link: Option<&'a str>,
}

/// One of a task that was opened before the one that counts now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Before {
    pub id: String,
    pub number: i64,
    /// How it was when Orchard asked last.
    pub stood: Stood,
    pub what: NewSending,
    pub accepted: Option<String>,
    /// As in [`SendingView`].
    pub named: Option<String>,
    pub artifact: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendingState {
    /// Orchard is at it.
    Sending,
    /// It did not get to the end. Only the owner lets it go on.
    Half {
        why: String,
        /// What a later look found that somebody else did with it, or why it could not look, or
        /// empty.
        seen: String,
    },
    /// It was opened. Orchard asks how it stands until it was merged.
    Opened {
        number: i64,
        /// `false` if it has something else too, because somebody went on with the branch.
        as_sent: bool,
        /// How it was when Orchard first saw it.
        draft: bool,
        /// How it was when Orchard asked last.
        stood: Stood,
        /// The commit that has the work since the merge, as the place says. `None` if it was not
        /// merged, or something else than what was sent was.
        merged_as: Option<String>,
        /// `false` if somebody else may have opened it, as far as Orchard could tell when it first
        /// saw it.
        by_us: bool,
        /// The create operation itself answered with this number.
        created: bool,
    },
}

impl SendingState {
    /// What is there if nobody goes on with it now.
    pub fn stays(&self) -> Option<crate::Stays> {
        match self {
            Self::Sending | Self::Half { .. } => Some(None),
            Self::Opened { .. } => self.open_number().map(Some),
        }
    }

    /// The number of a pull request that is open now.
    pub fn open_number(&self) -> Option<i64> {
        match self {
            Self::Opened {
                number,
                stood: Stood::Open,
                ..
            } => Some(*number),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stood {
    Open,
    Closed,
    Merged,
}

impl Stood {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Open, "open"),
        (Self::Closed, "closed"),
        (Self::Merged, "merged"),
    ];
}

/// Whether something arrived at the place. `None` if nobody knows, for example after a lost answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct There {
    /// The commit, on its branch. Once it did, that stays so, also if somebody removed it.
    pub branch: Option<bool>,
    pub request: Option<bool>,
}

impl There {
    pub fn is_unsure(&self) -> bool {
        self.branch.is_none() || self.request.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendingView {
    pub id: String,
    pub task: String,
    /// The change of the task whose work it is.
    pub line: String,
    pub what: NewSending,
    /// The current accepted result of this change, if this sending holds it.
    pub accepted: Option<String>,
    /// The artifact type that the owner's yes names, as long as the pull request is what they agreed to.
    pub named: Option<String>,
    pub state: SendingState,
    pub there: There,
    /// Since when something of `there` is not known, in milliseconds. What was sent can still
    /// arrive for a while.
    pub unsure_since: Option<i64>,
    /// How often the owner tapped to send it.
    pub tries: i64,
    /// The owner left it as it is. It waits for nobody then, and can still go on.
    pub let_be: bool,
    /// Branches of earlier ones that this one took the place of. They can still be there.
    pub left: Vec<LeftBranch>,
    pub before: Option<Before>,
    /// What it became for the task. It stays here if the owner takes that off the task.
    pub artifact: Option<String>,
    /// The right of the owner that sent it without a tap.
    pub allowed: Option<AllowedBy>,
    /// A draft of work that nobody has to have accepted yet, or a commit for one, also after the owner
    /// let it go on themselves. See [`crate::DraftRight`].
    pub of_design: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllowedBy {
    pub says: String,
    /// The right still counts, and Orchard did not try again yet. So it goes on once by itself.
    pub goes_on: bool,
    /// What the owner can still say no to, until Orchard asks for the pull request.
    pub wish: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftBranch {
    pub host: String,
    pub repository: String,
    pub branch: String,
}

impl SendingView {
    /// What the one that takes its place leaves there, if that one has the branch `new`.
    pub fn leaves(&self, new: (&str, &str, &str)) -> Vec<LeftBranch> {
        // What was merged is in the project anyway.
        let merged = matches!(
            self.state,
            SendingState::Opened {
                stood: Stood::Merged,
                ..
            }
        );
        let may_stay = self.there.branch != Some(false) && !merged;
        let own = may_stay.then(|| LeftBranch {
            host: self.what.host.clone(),
            repository: self.what.repository.clone(),
            branch: self.what.branch.clone(),
        });
        let all = self.left.iter().cloned().chain(own);
        all.filter(|one| (&*one.host, &*one.repository, &*one.branch) != new)
            .collect()
    }
}

fn known(word: &str) -> Option<bool> {
    match word {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn word(known: Option<bool>) -> &'static str {
    match known {
        Some(true) => "yes",
        Some(false) => "no",
        None => "maybe",
    }
}

fn what(row: &SqliteRow) -> Result<NewSending> {
    Ok(NewSending {
        result: row.try_get("result")?,
        host: row.try_get("host")?,
        repository: row.try_get("repository")?,
        public: row.try_get("public")?,
        internal: row.try_get("internal")?,
        base: row.try_get("base")?,
        branch: row.try_get("branch")?,
        parent: row.try_get("parent")?,
        files: row.try_get("files")?,
        author: row.try_get("author")?,
        title: row.try_get("title")?,
        request_title: row.try_get("request_title")?,
        text: row.try_get("text")?,
        credit: row.try_get("credit")?,
        at: row.try_get("at")?,
        commit: row.try_get("commit_id")?,
        onto: row.try_get("onto")?,
        joined: row.try_get("joined")?,
        stands_on: row.try_get("stands_on")?,
        draft: row.try_get("draft")?,
        chose: row.try_get("chose")?,
        shown: row.try_get("shown")?,
        opens: row.try_get("opens")?,
        confirms: row.try_get("confirms")?,
        operation: row.try_get("operation")?,
    })
}

fn stood(row: &SqliteRow) -> Result<Stood> {
    let word: String = row.try_get("stood")?;
    let known = Stood::ALL.iter().find(|(_, name)| *name == word);
    Ok(known.map_or(Stood::Open, |(stood, _)| *stood))
}

/// One that was opened, or that went onto one that was open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrived {
    pub what: NewSending,
    /// The commit that the place made of it.
    pub merged_as: Option<String>,
}

/// The artifact type that the owner's yes still names.
fn named(row: &SqliteRow) -> Result<Option<String>> {
    let (state, verified): (String, bool) = (row.try_get("state")?, row.try_get("verified")?);
    let confirms: Option<String> = row.try_get("confirms")?;
    Ok(confirms.filter(|_| verified || state != "opened"))
}

fn with_accepted() -> String {
    format!(
        "SELECT s.*, (SELECT a.result FROM task_results a WHERE {SENT_FOR}) AS accepted FROM sendings s"
    )
}

fn opened_before(row: &SqliteRow) -> Result<Before> {
    Ok(Before {
        accepted: row.try_get("accepted")?,
        named: named(row)?,
        artifact: row.try_get("artifact")?,
        id: row.try_get("id")?,
        stood: stood(row)?,
        number: row.try_get("number")?,
        what: what(row)?,
    })
}

/// What it is for its task, in the words of a link.
const ROLE: &str = "The pull request of this work";
const STOPPED: &str = "Orchard was stopped while it sent this.";

/// The one that counts for this change of a task.
pub(crate) async fn sending(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
) -> Result<Option<SendingView>> {
    let select = with_accepted();
    let row = sqlx::query(&format!(
        "{select} WHERE space=? AND line=? AND state<>'set_aside' AND later IS NULL"
    ))
    .bind(space)
    .bind(line)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let task: String = row.try_get("task")?;
    let before = sqlx::query(&format!(
        "{select} WHERE space=? AND line=? AND later IS NOT NULL ORDER BY rowid DESC LIMIT 1"
    ))
    .bind(space)
    .bind(line)
    .fetch_optional(&mut *tx)
    .await?;
    let before = before.as_ref().map(opened_before);
    let left = sqlx::query(
        "SELECT DISTINCT o.host, o.repository, o.branch FROM sendings o
        JOIN sendings n ON n.space=o.space AND n.line=o.line AND n.state<>'set_aside'
            AND n.later IS NULL
        WHERE o.space=? AND o.line=? AND (o.state='set_aside' OR o.later IS NOT NULL)
            AND o.branch_there<>'no'
            AND NOT EXISTS (SELECT 1 FROM sendings m WHERE m.space=o.space AND m.task=o.task
                AND (m.host,m.repository,m.number)=(o.host,o.repository,o.number)
                AND m.stood='merged')
            AND (o.host,o.repository,o.branch)<>(n.host,n.repository,n.branch)
        ORDER BY o.host, o.repository, o.branch",
    )
    .bind(space)
    .bind(line)
    .fetch_all(&mut *tx)
    .await?;
    let left = left.iter().map(|row| {
        Ok(LeftBranch {
            host: row.try_get("host")?,
            repository: row.try_get("repository")?,
            branch: row.try_get("branch")?,
        })
    });
    let state: String = row.try_get("state")?;
    let number: Option<i64> = row.try_get("number")?;
    let of_design = row.try_get::<Option<i64>, _>("by_design")?.is_some();
    let allowed: Option<(String, i64, Option<String>, bool)> = sqlx::query_as(
        "SELECT a.says, a.number, s.wish, s.rule_ended=0 AND s.let_be=0 FROM sendings s JOIN tasks t ON t.space=s.space AND t.id=s.task
        JOIN action_rules a ON a.space=t.space AND a.project=t.project AND a.number=s.allowed_by
        WHERE s.space=?1 AND s.id=?2
        UNION ALL SELECT a.says, a.number, s.wish, s.rule_ended=0 AND s.let_be=0 FROM sendings s
        JOIN draft_rights a ON a.space=s.space AND a.task=s.task AND a.number=s.by_design
        WHERE s.space=?1 AND s.id=?2",
    )
    .bind(space)
    .bind(row.try_get::<String, _>("id")?)
    .fetch_optional(&mut *tx)
    .await?;
    let allowed = match allowed {
        None => None,
        Some((says, rule, wish, by_rule)) => {
            let of = (&*task, row.try_get("result")?, row.try_get("id")?);
            let by = (Gives::of(rule, of_design), &*wish.unwrap_or_default());
            let counts = by_rule && wishes::stops(tx, space, of, by).await?.is_none();
            let tries = row.try_get::<i64, _>("tries")? - row.try_get::<i64, _>("stopped")?;
            let goes_on = counts && tries <= 1;
            // A no still stops it before it asks for the pull request, and before it goes on.
            let wish = match state.as_str() {
                "sending" => counts && !row.try_get::<bool, _>("asked")?,
                _ => goes_on,
            };
            Some(AllowedBy {
                says,
                goes_on,
                wish: wish.then(|| by.1.to_owned()),
            })
        }
    };
    Ok(Some(SendingView {
        accepted: row.try_get("accepted")?,
        allowed,
        of_design,
        id: row.try_get("id")?,
        task,
        line: line.into(),
        named: named(&row)?,
        what: what(&row)?,
        state: match (number, &*state) {
            (Some(number), _) => SendingState::Opened {
                number,
                as_sent: row.try_get("as_sent")?,
                draft: row.try_get("is_draft")?,
                stood: stood(&row)?,
                merged_as: row.try_get("merged_as")?,
                by_us: row.try_get("by_us")?,
                created: row.try_get("created")?,
            },
            (None, "sending") => SendingState::Sending,
            _ => SendingState::Half {
                why: row.try_get("problem")?,
                seen: row.try_get("seen")?,
            },
        },
        there: There {
            branch: known(row.try_get("branch_there")?),
            request: known(row.try_get("request_there")?),
        },
        unsure_since: row.try_get("unsure_since")?,
        tries: row.try_get("tries")?,
        let_be: row.try_get("let_be")?,
        left: left.collect::<Result<_>>()?,
        before: before.transpose()?,
        artifact: row.try_get("artifact")?,
    }))
}

/// An opened one `s` that no artifact stands for yet, if it is what the task has at its place now. Also
/// while a later commit for it did not get there, because what is open has to be followed all the same.
const NOT_LINKED: &str = "s.state='opened' AND s.artifact IS NULL AND (s.later IS NULL
    OR EXISTS (SELECT 1 FROM sendings n WHERE n.space=s.space AND n.task=s.task AND n.state='half'
        AND n.later IS NULL AND (n.host,n.repository,n.onto)=(s.host,s.repository,s.number))
    AND NOT EXISTS (SELECT 1 FROM sendings n WHERE n.space=s.space AND n.task=s.task
        AND n.state='opened' AND n.rowid>s.rowid
        AND (n.host,n.repository,n.number)=(s.host,s.repository,s.number)))";

/// The one that counts for the change that this one is of: this one, or one that came after it.
async fn this_or_newer(
    tx: &mut SqliteConnection,
    space: &str,
    of: (&str, &str),
) -> Result<Option<SendingView>> {
    match lines::of_sending(tx, space, of).await? {
        Some(line) => sending(tx, space, &line).await,
        None => Ok(None),
    }
}

/// Whether this is about the accepted result of a whole change of the task, or `of_design` a draft before that, goes
/// where the project's work goes, and is opened by whom the owner chose. Asked in the transaction of
/// every tap that sends.
async fn still_so(
    tx: &mut SqliteConnection,
    space: &str,
    (project, task): (&str, &str),
    (what, of_design): (&NewSending, bool),
) -> Result<bool> {
    Ok(same_place(tx, space, project, what).await?
        && (of_design || still_accepted(tx, space, task, what).await?))
}

async fn still_accepted(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    what: &NewSending,
) -> Result<bool> {
    let accepted: Option<String> = sqlx::query_scalar(
        "SELECT files FROM task_results WHERE space=? AND task=? AND result=? AND is_out=0",
    )
    .bind(space)
    .bind(task)
    .bind(&what.result)
    .fetch_optional(tx)
    .await?;
    Ok(accepted.as_ref() == Some(&what.files))
}

async fn same_place(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    what: &NewSending,
) -> Result<bool> {
    let place = upstream(tx, space, project).await?;
    Ok(place.is_some_and(|place| {
        (&place.host, &place.repository, &place.branch)
            == (&what.host, &what.repository, &what.base)
            // A later commit opens nothing.
            && (what.onto.is_some() || place.opens == what.chose)
    }))
}

/// Whether `new` can come after `old` without a second open pull request for the task. One that did
/// not get to the end is replaced, if there is certainly no pull request with it. An open one gets
/// `new` on top of what was sent to it, as long as nobody changed it. One that was closed or merged
/// gets nothing more.
fn may_follow(old: &SendingView, new: &NewSending) -> bool {
    let onto = |number, before: &NewSending| {
        new.onto == Some(number)
            && new.parent == before.commit
            && (&new.host, &new.repository, &new.branch)
                == (&before.host, &before.repository, &before.branch)
    };
    match &old.state {
        SendingState::Sending => false,
        SendingState::Half { .. } => {
            let fits = |before: &Before| match (before.stood, new.onto) {
                (Stood::Open, _) => onto(before.number, &before.what),
                (_, onto) => onto.is_none(),
            };
            let fits = old.before.as_ref().map_or(new.onto.is_none(), fits);
            old.there.request == Some(false) && fits
        }
        SendingState::Opened {
            number,
            as_sent,
            stood,
            ..
        } => match new.onto {
            Some(_) => *stood == Stood::Open && *as_sent && onto(*number, &old.what),
            None => *stood != Stood::Open,
        },
    }
}

/// `by` is the owner, or whose right counted, with its number and the wish that it acts on.
async fn insert(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    ((task, line), artifact): ((&str, &str), Option<&str>),
    new: &NewSending,
    (by, allowed): (&str, Option<(Gives, &str)>),
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,internal,base,branch,parent,
            files,author,title,request_title,text,credit,at,sent_by,commit_id,onto,joined,draft,opens,
            confirms,operation,artifact,chose,shown,allowed_by,by_design,wish,line,stands_on,state)
        VALUES (?,?,?,?,'github',?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,'sending')",
    )
    .bind(space)
    .bind(id)
    .bind(task)
    .bind(&new.result)
    .bind(&new.host)
    .bind(&new.repository)
    .bind(new.public)
    .bind(new.internal)
    .bind(&new.base)
    .bind(&new.branch)
    .bind(&new.parent)
    .bind(&new.files)
    .bind(&new.author)
    .bind(&new.title)
    .bind(&new.request_title)
    .bind(&new.text)
    .bind(&new.credit)
    .bind(new.at)
    .bind(by)
    .bind(&new.commit)
    .bind(new.onto)
    .bind(&new.joined)
    .bind(new.draft)
    .bind(&new.opens)
    .bind(&new.confirms)
    .bind(&new.operation)
    .bind(artifact)
    .bind(&new.chose)
    .bind(&new.shown)
    .bind(allowed.and_then(|(rule, _)| (!rule.is_design()).then_some(rule.number())))
    .bind(allowed.and_then(|(rule, _)| rule.is_design().then_some(rule.number())))
    .bind(allowed.map(|(_, wish)| wish))
    .bind(line)
    .bind(&new.stands_on)
    .execute(tx)
    .await?;
    Ok(())
}

/// One that is written down, and nothing of it has left.
fn begun(
    id: &str,
    (task, line): (&str, &str),
    what: NewSending,
    named: Option<String>,
    of_design: bool,
) -> SendingView {
    SendingView {
        accepted: (!of_design).then(|| what.result.clone()),
        id: id.into(),
        task: task.into(),
        line: line.into(),
        what,
        named,
        state: SendingState::Sending,
        there: There {
            branch: Some(false),
            request: Some(false),
        },
        unsure_since: None,
        tries: 1,
        let_be: false,
        left: vec![],
        before: None,
        artifact: None,
        allowed: None,
        of_design,
    }
}

/// What the new one has from those before it.
struct Follows {
    /// With the confirmation that still counts.
    new: NewSending,
    artifact: Option<String>,
    left: Vec<LeftBranch>,
    before: Option<Before>,
}

/// The one `id` takes the place of `earlier`.
async fn follow(
    tx: &mut SqliteConnection,
    space: &str,
    (line, id): (&str, &str),
    new: &NewSending,
    earlier: Option<SendingView>,
) -> Result<Follows> {
    let left = earlier.as_ref().map(|old| {
        let new = (&*new.host, &*new.repository, &*new.branch);
        old.leaves(new)
    });
    if let Some(old) = &earlier {
        sqlx::query(
            "UPDATE sendings SET later=iif(state='opened',?1,NULL),
                state=iif(state='opened','opened','set_aside') WHERE space=?2 AND id=?3",
        )
        .bind(id)
        .bind(space)
        .bind(&old.id)
        .execute(&mut *tx)
        .await?;
    }
    // It is linked, or was taken off the task, as the pull request that this goes onto. One that
    // no artifact type has found yet keeps the yes that opened it.
    let (artifact, confirms): (Option<String>, Option<String>) = match new.onto {
        None => (None, new.confirms.clone()),
        Some(number) => {
            sqlx::query_as(
                "SELECT artifact, iif(verified, confirms, NULL) FROM sendings
                WHERE space=? AND line=? AND host=? AND repository=? AND number=?
                ORDER BY rowid DESC LIMIT 1",
            )
            .bind(space)
            .bind(line)
            .bind(&new.host)
            .bind(&new.repository)
            .bind(number)
            .fetch_one(tx)
            .await?
        }
    };
    let before = earlier.and_then(|old| match old.state {
        SendingState::Opened { number, stood, .. } => Some(Before {
            id: old.id,
            accepted: old.accepted,
            stood,
            number,
            what: old.what,
            named: old.named,
            artifact: old.artifact,
        }),
        _ => old.before,
    });
    Ok(Follows {
        new: NewSending {
            confirms,
            ..new.clone()
        },
        artifact,
        left: left.unwrap_or_default(),
        before,
    })
}

async fn try_again(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<()> {
    sqlx::query(
        "UPDATE sendings SET state='sending', tries=tries+1, problem='', seen='', let_be=0, asked=0
        WHERE space=? AND id=?",
    )
    .bind(space)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    // A look that found it before says nothing about this time, and still tells of the ones before it.
    sqlx::query(
        "UPDATE artifacts SET newest_sent=(SELECT o.id FROM sendings n JOIN sendings o ON o.space=n.space
            AND o.task=n.task AND o.rowid<n.rowid WHERE n.space=?1 AND n.id=?2 ORDER BY o.rowid DESC LIMIT 1)
        WHERE space=?1 AND newest_sent=?2",
    )
    .bind(space)
    .bind(id)
    .execute(tx)
    .await?;
    Ok(())
}

/// How the owner's tap on "Finish" is written down. `shown` is the try before it.
fn goes_on_with(task: &str, shown: (&str, i64)) -> String {
    json(&("send on", task, shown))
}

fn tried_again(old: SendingView) -> SendingView {
    SendingView {
        state: SendingState::Sending,
        tries: old.tries + 1,
        let_be: false,
        ..old
    }
}

/// Why the one that Orchard is at goes no further, if anything stops it. The owner's own tap counts as
/// long as it is about the same: a task that is not dropped, with this result, and the same place.
async fn what_stops(
    tx: &mut SqliteConnection,
    space: &str,
    (id, tries): (&str, i64),
) -> Result<Option<Stops>> {
    type By = (String, String, String, Option<i64>, Option<String>, bool);
    let by: Option<By> = sqlx::query_as(
        "SELECT task, line, result, iif(rule_ended, NULL, coalesce(allowed_by, by_design)), wish,
            by_design IS NOT NULL FROM sendings
        WHERE space=? AND id=? AND tries=? AND state='sending'",
    )
    .bind(space)
    .bind(id)
    .bind(tries)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((task, line, result, rule, wish, of_design)) = by else {
        return Ok(Some(Stops::Changed));
    };
    if let Some(why) = Touches::Accepted(&result).stops_request(tx, space).await? {
        return Ok(Some(why));
    }
    if let Some(rule) = rule {
        let by = (Gives::of(rule, of_design), &*wish.unwrap_or_default());
        if let Some(why) = wishes::stops(tx, space, (&task, &result, id), by).await? {
            return Ok(Some(why));
        }
    }
    let one = sending(tx, space, &line).await?;
    let project = project_of(tx, space, &task).await?;
    let (Some(one), Some(project)) = (one.filter(|one| one.id == id), project) else {
        return Ok(Some(Stops::Changed));
    };
    if rule.is_some()
        && let Some(id) = &one.artifact
        && let Some(why) = crate::artifacts::place_rest_in(tx, space, id).await?
    {
        return Ok(Some(Stops::Place(why)));
    }
    if !of_design && !still_accepted(tx, space, &task, &one.what).await? {
        return Ok(Some(Stops::Changed));
    }
    let same_place = same_place(tx, space, &project, &one.what).await?;
    Ok((!same_place).then_some(Stops::Elsewhere))
}

/// Which sendings a right would resume now if the task had not come back: each was cut short, or a try of it is under
/// way since before that and stops before anything leaves. Once Orchard asks for the pull request nothing holds it back.
pub(crate) async fn rests(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<String>> {
    let rows: Vec<(String, String, i64, String)> = sqlx::query_as(
        "SELECT id, result, allowed_by, coalesce(wish,'') FROM sendings
        WHERE space=? AND task=? AND later IS NULL AND allowed_by IS NOT NULL AND rule_ended=0
            AND (state='sending' AND asked=0 OR state='half' AND let_be=0 AND tries-stopped<=1) ORDER BY rowid",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for (id, result, rule, wish) in rows {
        let stops = wishes::stops(
            tx,
            space,
            (task, &result, &id),
            (Gives::Project(rule), &wish),
        )
        .await?;
        if matches!(stops, Some(Stops::CameBack(_))) {
            all.push(id);
        }
    }
    Ok(all)
}

/// A try that is stopped here is not the one that a right has, so it goes on once nothing stops it.
async fn still_goes(
    tx: &mut SqliteConnection,
    space: &str,
    shown: (&str, i64),
) -> Result<std::result::Result<(), Stops>> {
    let Some(why) = what_stops(tx, space, shown).await? else {
        return Ok(Ok(()));
    };
    sqlx::query(
        "UPDATE sendings SET stopped=stopped+1 WHERE space=? AND id=? AND tries=? AND state='sending'",
    )
    .bind(space)
    .bind(shown.0)
    .bind(shown.1)
    .execute(tx)
    .await?;
    Ok(Err(why))
}

// A tap to finish can send the work of a phase before the accepted one.
const OWNER_SENT: &str = "UPDATE result_decisions SET pending_send=NULL
    WHERE space=?1 AND pending_send IS NOT NULL
    AND result IN (SELECT result FROM task_results WHERE space=?1 AND line=?2)";

pub(crate) enum Retry {
    Ready(Box<SendingView>),
    Checking(Box<SendingView>),
    Ended,
    Owner,
}

impl Store {
    /// Writes down what the owner sends, before anything is sent. `instead` is the one on screen,
    /// see [`may_follow`], and `wish` what an agent asked for, if that was on screen. Gives what has to
    /// be sent.
    pub async fn send(
        &self,
        tap: Tap<'_>,
        task: &str,
        new: &NewSending,
        (instead, wish): (Option<(&str, i64)>, Option<&str>),
    ) -> Result<Tapped<SendingView>> {
        let space = tap.space;
        // Without the time and what follows from it, because a repeated tap has a later one.
        let all = (
            ("send", task, &new.result, instead),
            (
                &new.host,
                &new.repository,
                (new.public, new.internal),
                &new.base,
                &new.branch,
            ),
            (&new.parent, &new.author, &new.credit),
            (&new.title, &new.text),
        );
        let what = match (new.onto, &new.joined) {
            _ if new.draft || new.confirms.is_some() => json(&(
                &all,
                (new.onto, &new.joined),
                (new.draft, &new.opens, &new.confirms),
            )),
            (None, None) => json(&all),
            (Some(onto), None) => json(&(&all, onto)),
            (onto, Some(joined)) => json(&(&all, onto, joined)),
        };
        let what = match wish {
            Some(wish) => json(&(what, wish)),
            None => what,
        };
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Accepted(&new.result))
            .await?
        {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let Some(line) = lines::of_result(&mut tx, space, &new.result).await? else {
            return Ok(Refusal::Outdated.into());
        };
        let earlier = sending(&mut tx, space, &line).await?;
        let follows = match (&earlier, instead) {
            (None, None) => new.onto.is_none(),
            (Some(old), Some(shown)) => (&*old.id, old.tries) == shown && may_follow(old, new),
            _ => false,
        };
        if !follows || !still_so(&mut tx, space, (&project, task), (new, false)).await? {
            return Ok(Refusal::Outdated.into());
        }
        if let Some(wish) = wish
            && !wishes::asks(&mut tx, space, &line, wish).await?
        {
            return Ok(Refusal::Outdated.into());
        }
        if let Some(onto) = new.onto
            && holds(&mut tx, space, (&new.host, &new.repository, onto)).await?
        {
            return Ok(Refusal::AskedFor.into());
        }
        // One tap, one of these.
        let id = tap.request;
        let Follows {
            new,
            artifact,
            left,
            before,
        } = follow(&mut tx, space, (&line, id), new, earlier).await?;
        let of = ((task, &*line), artifact.as_deref());
        insert(&mut tx, space, id, of, &new, (tap.owner, None)).await?;
        sqlx::query(OWNER_SENT)
            .bind(space)
            .bind(&line)
            .execute(&mut *tx)
            .await?;
        wishes::is_sent(&mut tx, space, &line, tap.owner).await?;
        tap.record(&mut tx, &what, id, Some(&project)).await?;
        tx.commit().await?;
        let named = new.confirms.clone();
        Ok(Tapped::Done(SendingView {
            left,
            before,
            artifact,
            ..begun(id, (task, &line), new, named, false)
        }))
    }

    /// The same without a tap, by a right that the owner gave. Only for a change of which nothing was sent
    /// before, or onto the draft that the same design opened. `of` is what was selected, `wish` whose words
    /// `new` has, and `how` as in [`crate::NewWish`]. All of that is compared in this step, so a crash
    /// cannot make it act twice, and whatever changed a moment ago sends nothing. Gives nothing then.
    pub async fn send_by_rule(
        &self,
        space: &str,
        of: &ToCreate,
        new: &NewSending,
        (wish, how): (Option<&str>, &str),
        now: i64,
    ) -> Result<Option<SendingView>> {
        let (task, line) = (&*of.task, &*of.line);
        let of_design = of.rule.is_design();
        let mut tx = self.write().await?;
        let touches = Touches::Accepted(&new.result);
        if touches.refused(&mut tx, space).await?.is_some() {
            return Ok(None);
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(None);
        };
        // Nobody accepted this yet, so it is always a draft, and no rule may act there.
        let fits = !of_design || new.draft && new.confirms.is_none();
        let same = fits
            && of.result == new.result
            && if wish.is_some() {
                of.wish.as_deref() == wish
            } else {
                of.is_new
            }
            && of.came_back.is_none()
            && of.needs.is_none()
            && wishes::is_due(&mut tx, space, of).await?
            && still_so(&mut tx, space, (&project, task), (new, of_design)).await?;
        if !same {
            return Ok(None);
        }
        // Only a draft can be there already, or nothing would be due.
        let earlier = sending(&mut tx, space, line).await?;
        let follows = earlier
            .as_ref()
            .map_or(new.onto.is_none(), |old| may_follow(old, new));
        if !follows {
            return Ok(None);
        }
        if let Some(onto) = new.onto {
            let place = (&*new.host, &*new.repository, onto);
            let artifact = earlier.as_ref().and_then(|old| old.artifact.as_deref());
            if holds(&mut tx, space, place).await?
                || is_ending(&mut tx, space, place, (artifact, &new.parent)).await?
            {
                return Ok(None);
            }
        }
        let Some(rule) = wishes::right_for(&mut tx, space, of).await? else {
            return Ok(None);
        };
        let wish = wishes::wish_of_rule(&mut tx, space, of, (wish, how), now).await?;
        let id = new_id(&mut tx, "w").await?;
        let Follows {
            new,
            artifact,
            left,
            before,
        } = follow(&mut tx, space, (line, &id), new, earlier).await?;
        let by = (&*rule.by, Some((of.rule, &*wish)));
        let whose = ((task, line), artifact.as_deref());
        insert(&mut tx, space, &id, whose, &new, by).await?;
        wishes::is_sent(&mut tx, space, line, &rule.by).await?;
        tx.commit().await?;
        let allowed = Some(AllowedBy {
            says: rule.says,
            goes_on: true,
            wish: Some(wish),
        });
        let named = new.confirms.clone();
        Ok(Some(SendingView {
            allowed,
            left,
            before,
            artifact,
            ..begun(&id, (task, line), new, named, of_design)
        }))
    }

    /// One that a rule sent and that did not get to the end goes on once without the owner, as long as
    /// that right is there. Gives nothing if it is not, or if somebody else was faster.
    pub async fn send_on_by_rule(
        &self,
        space: &str,
        task: &str,
        shown: (&str, i64),
    ) -> Result<Option<SendingView>> {
        let mut tx = self.write().await?;
        let Some(old) = Self::resume_in(&mut tx, space, task, shown).await? else {
            return Ok(None);
        };
        try_again(&mut tx, space, &old.id).await?;
        tx.commit().await?;
        Ok(Some(tried_again(old)))
    }

    pub(crate) async fn resume_in(
        tx: &mut SqliteConnection,
        space: &str,
        task: &str,
        shown: (&str, i64),
    ) -> Result<Option<SendingView>> {
        Ok(match Self::retry(tx, space, task, shown).await? {
            Retry::Ready(old) => Some(*old),
            Retry::Checking(_) | Retry::Ended | Retry::Owner => None,
        })
    }

    pub(crate) async fn retry(
        tx: &mut SqliteConnection,
        space: &str,
        task: &str,
        shown: (&str, i64),
    ) -> Result<Retry> {
        let Some(old) = this_or_newer(tx, space, (task, shown.0)).await? else {
            return Ok(Retry::Ended);
        };
        if (&*old.id, old.tries) != shown {
            return Ok(Retry::Ended);
        }
        if let Some(id) = &old.artifact
            && crate::artifacts::place_rest_in(tx, space, id)
                .await?
                .is_some()
        {
            return Ok(Retry::Owner);
        }
        match old.state {
            SendingState::Opened { .. } => return Ok(Retry::Ended),
            // A pause can still give this try back. Only a half-finished
            // sending has a final count of the tries it spent.
            SendingState::Sending => {
                return Ok(if old.allowed.is_some() {
                    Retry::Checking(Box::new(old))
                } else {
                    Retry::Owner
                });
            }
            SendingState::Half { .. } => {}
        }
        if !old.allowed.as_ref().is_some_and(|one| one.goes_on) {
            return Ok(Retry::Owner);
        }
        let Some(project) = project_of(tx, space, task).await? else {
            return Ok(Retry::Ended);
        };
        let touches = Touches::Accepted(&old.what.result);
        if touches.refused(tx, space).await?.is_some()
            || !still_so(tx, space, (&project, task), (&old.what, old.of_design)).await?
        {
            return Ok(Retry::Owner);
        }
        if let Some(onto) = old.what.onto {
            let place = (&*old.what.host, &*old.what.repository, onto);
            let there = (old.artifact.as_deref(), &*old.what.parent);
            if is_ending(tx, space, place, there).await? {
                return Ok(Retry::Checking(Box::new(old)));
            }
        }
        Ok(Retry::Ready(Box::new(old)))
    }

    /// The last question before the commit leaves, after looks at the place that can have taken minutes.
    /// Nothing is there yet, so a no of the owner still counts until [`Store::may_ask`]. A later commit is
    /// in the pull request as soon as it arrives, so for that one this comes last.
    pub async fn may_push(
        &self,
        space: &str,
        shown: (&str, i64),
    ) -> Result<std::result::Result<(), Stops>> {
        self.before_request(async |tx| {
            let may = still_goes(tx, space, shown).await?;
            if may.is_ok() {
                let later =
                    "UPDATE sendings SET asked=1 WHERE space=? AND id=? AND onto IS NOT NULL";
                let later = sqlx::query(later).bind(space).bind(shown.0);
                later.execute(&mut *tx).await?;
            }
            Ok(may)
        })
        .await
    }

    /// The same before Orchard asks for the pull request, after a push that can have taken minutes. From
    /// here on a no of the owner comes too late.
    pub async fn may_ask(
        &self,
        space: &str,
        shown: (&str, i64),
    ) -> Result<std::result::Result<(), Stops>> {
        self.before_request(async |tx| {
            let may = still_goes(tx, space, shown).await?;
            if may.is_ok() {
                sqlx::query("UPDATE sendings SET asked=1 WHERE space=? AND id=?")
                    .bind(space)
                    .bind(shown.0)
                    .execute(&mut *tx)
                    .await?;
            }
            Ok(may)
        })
        .await
    }

    /// Something speaks against going on with this one by the rule that sent it, so the owner decides.
    pub async fn rule_ended(&self, space: &str, (id, tries): (&str, i64), why: &str) -> Result<()> {
        let mut tx = self.write().await?;
        sqlx::query(
            "UPDATE sendings SET rule_ended=1, seen=? WHERE space=? AND id=? AND tries=?
            AND state IN ('half','sending')",
        )
        .bind(why)
        .bind(space)
        .bind(id)
        .bind(tries)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// The owner lets one go on that did not get to the end, with what was on screen. Gives what
    /// has to be sent.
    pub async fn send_on(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: (&str, i64),
    ) -> Result<Tapped<SendingView>> {
        let space = tap.space;
        let what = goes_on_with(task, shown);
        let mut tx = self.write().await?;
        // Of a complete initiative too, like the first tap.
        let old = this_or_newer(&mut tx, space, (task, shown.0)).await?;
        let touches = old.as_ref().map_or(Touches::Task(task), |old| {
            Touches::Accepted(&old.what.result)
        });
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let on_screen = |old: &SendingView| {
            let half = matches!(old.state, SendingState::Half { .. });
            half && (&*old.id, old.tries) == shown
        };
        let Some(old) = old.filter(on_screen) else {
            return Ok(Refusal::Outdated.into());
        };
        if !still_so(&mut tx, space, (&project, task), (&old.what, old.of_design)).await? {
            return Ok(Refusal::Outdated.into());
        }
        if let Some(onto) = old.what.onto
            && holds(&mut tx, space, (&old.what.host, &old.what.repository, onto)).await?
        {
            return Ok(Refusal::AskedFor.into());
        }
        try_again(&mut tx, space, &old.id).await?;
        sqlx::query(OWNER_SENT)
            .bind(space)
            .bind(&old.line)
            .execute(&mut *tx)
            .await?;
        // From now on it is the owner's own, and what they said no to before counts no more.
        wishes::take_back(&mut tx, space, &old.line, tap.owner).await?;
        sqlx::query("UPDATE sendings SET rule_ended=1 WHERE space=? AND id=?")
            .bind(space)
            .bind(&old.id)
            .execute(&mut *tx)
            .await?;
        tap.record(&mut tx, &what, &old.id, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(SendingView {
            allowed: None,
            ..tried_again(old)
        }))
    }

    /// Whether a tap of the owner began this try, and not a right of theirs. One that a right sent first
    /// can go on with a tap.
    pub async fn is_by_tap(&self, space: &str, task: &str, now: (&str, i64)) -> Result<bool> {
        let (id, tries) = now;
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM commands
                WHERE space=?1 AND (request=?2 OR about=?2 AND what=?3))",
        )
        .bind(space)
        .bind(id)
        .bind(goes_on_with(task, (id, tries - 1)))
        .fetch_one(&self.0)
        .await
    }

    /// The owner leaves one as it is that did not get to the end. `was` is what is known of it, and
    /// `shown` the try on screen. It changes nothing at the place.
    pub async fn leave_sending(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: (&str, i64),
        was: Option<&SendingView>,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let what = json(&("leave sending", task, shown));
        let mut tx = self.write().await?;
        let old = this_or_newer(&mut tx, space, (task, shown.0)).await?;
        let touches = old.as_ref().map_or(Touches::Task(task), |old| {
            Touches::Accepted(&old.what.result)
        });
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let on_screen = |old: &SendingView| {
            let half = matches!(old.state, SendingState::Half { .. });
            half && (&*old.id, old.tries) == shown && was == Some(old)
        };
        let Some(old) = old.filter(on_screen) else {
            return Ok(Refusal::Outdated.into());
        };
        sqlx::query("UPDATE sendings SET let_be=1 WHERE space=? AND id=?")
            .bind(space)
            .bind(&old.id)
            .execute(&mut *tx)
            .await?;
        tap.record(&mut tx, &what, &old.id, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// How far the owner's try number `tries` came, or what a look found after it. A late answer
    /// about an earlier try changes nothing, and one that was opened stays so. While Orchard is
    /// still at it, only what arrived is written down.
    pub async fn sent(
        &self,
        space: &str,
        (id, tries): (&str, i64),
        state: &SendingState,
        there: There,
    ) -> Result<()> {
        let (name, number, as_sent, stood, problem, seen) = match state {
            SendingState::Sending => ("sending", None, true, None, "", ""),
            SendingState::Half { why, seen } => ("half", None, true, None, &**why, &**seen),
            SendingState::Opened {
                number,
                as_sent,
                stood,
                ..
            } => ("opened", Some(*number), *as_sent, Some(*stood), "", ""),
        };
        let (merged_as, draft, by_us) = match state {
            SendingState::Opened {
                merged_as,
                draft,
                by_us,
                ..
            } => (merged_as.as_deref(), *draft, *by_us),
            _ => (None, false, true),
        };
        let stood = Stood::ALL.iter().find(|(one, _)| Some(*one) == stood);
        let mut tx = self.write().await?;
        let now = tick(&mut tx).await?;
        let changed = sqlx::query(
            // A look does not start the time again.
            "UPDATE sendings SET state=?1, number=?2, as_sent=?3, stood=?4,
                unsure_since=iif('maybe' IN (iif(branch_there='yes','yes',?5), ?6),
                    iif(state='half', coalesce(unsure_since,?7), ?7), NULL),
                branch_there=iif(branch_there='yes','yes',?5), request_there=?6, problem=?8, seen=?9,
                merge=iif(merged_as IS ?13, merge,
                    (SELECT coalesce(max(merge),0)+1 FROM sendings)),
                merged_as=?13, is_draft=?14, by_us=?15, created=?16,
                verified=(?1='opened' AND ?3 AND ?15 AND ?4 IS 'open'
                    AND (onto IS NOT NULL OR draft=?14))
            WHERE space=?10 AND id=?11 AND tries=?12 AND state IN ('sending','half')",
        )
        .bind(name)
        .bind(number)
        .bind(as_sent)
        .bind(stood.map(|(_, name)| *name))
        .bind(word(there.branch))
        .bind(word(there.request))
        .bind(now)
        .bind(problem)
        .bind(seen)
        .bind(space)
        .bind(id)
        .bind(tries)
        .bind(merged_as)
        .bind(draft)
        .bind(by_us)
        .bind(matches!(state, SendingState::Opened { created: true, .. }));
        changed.execute(&mut *tx).await?;
        tx.commit().await
    }

    /// The opened ones of a project that can still change, or whose merge nobody can find yet, each
    /// with its task. What became of a dropped task or of one that counts as merged changes nothing, unless a
    /// flag waits for the commit.
    pub async fn open_sendings(
        &self,
        space: &str,
        project: &str,
    ) -> Result<Vec<(String, SendingView)>> {
        let mut tx = self.0.begin().await?;
        let lines: Vec<(String, String)> = sqlx::query_as(
            "SELECT s.task, s.line FROM sendings s JOIN tasks t ON t.space=s.space AND t.id=s.task
            WHERE s.space=? AND t.project=? AND s.state='opened' AND s.later IS NULL
                AND (s.stood<>'merged' OR s.as_sent=1 AND s.merged_as IS NULL)
            ORDER BY s.rowid",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&mut *tx)
        .await?;
        let mut all = Vec::new();
        if lines.is_empty() {
            return Ok(all);
        }
        let board = Board::read(&mut tx, space).await?;
        let words = board.words();
        // Git showed the merge of what takes a flag out, and no place can be asked before its commit is
        // known.
        let without_commit: Vec<String> = sqlx::query_scalar(
            "SELECT r.task FROM flag_ends e JOIN rollouts r ON r.space=e.space AND r.id=e.rollout
            WHERE e.space=? AND e.merged='' AND e.over IS NULL",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let look = board.look(&words);
        for (task, line) in lines {
            // The task can be merged while the design left this one out. If it comes back, its own merge counts.
            let out = board.find(&task).and_then(|known| known.left_out(&line));
            let over = |known: point::Task<'_>| {
                known.dropped
                    || match out {
                        Some(result) => result.is_some_and(|result| known.is_merged(result)),
                        None => {
                            known.reads(Point::Merged) == Reading::Reached
                                && !without_commit.contains(&task)
                        }
                    }
            };
            if !look.find(&task).is_some_and(over) {
                let one = sending(&mut tx, space, &line).await?;
                all.extend(one.map(|one| (task, one)));
            }
        }
        Ok(all)
    }

    /// Each task for which Orchard sent what this artifact is, with its project.
    pub async fn sent_as(&self, space: &str, artifact: &str) -> Result<Vec<(String, String)>> {
        sqlx::query_as(
            "SELECT t.project, t.id FROM sendings s JOIN tasks t ON t.space=s.space AND t.id=s.task
            WHERE s.space=? AND s.artifact=? AND s.state='opened' AND s.later IS NULL",
        )
        .bind(space)
        .bind(artifact)
        .fetch_all(&self.0)
        .await
    }

    /// How an opened one stands now. The same again changes nothing, so nobody hears of it.
    pub async fn stands(&self, space: &str, id: &str, state: &SendingState) -> Result<()> {
        let SendingState::Opened {
            number,
            as_sent,
            stood,
            merged_as,
            ..
        } = state
        else {
            return Ok(());
        };
        let word = Stood::ALL.iter().find(|(one, _)| one == stood);
        let changed = sqlx::query(
            "UPDATE sendings SET as_sent=?1, stood=?2, merged_as=?3,
                merge=iif(merged_as IS ?3, merge,
                    (SELECT coalesce(max(merge),0)+1 FROM sendings))
            WHERE space=?4 AND id=?5 AND state='opened' AND number=?6
                AND (as_sent, stood, merged_as) IS NOT (?1, ?2, ?3)",
        )
        .bind(as_sent)
        .bind(word.map(|(_, name)| *name))
        .bind(merged_as)
        .bind(space)
        .bind(id)
        .bind(number);
        self.change(changed).await?;
        Ok(())
    }

    /// What a look found of the half one `was`, or why it could not look. Another look can have
    /// ended meanwhile, and then this one knows nothing newer.
    pub async fn looked(
        &self,
        space: &str,
        was: &SendingView,
        there: There,
        seen: &str,
    ) -> Result<bool> {
        let SendingState::Half { seen: before, .. } = &was.state else {
            return Ok(false);
        };
        let changed = sqlx::query(
            "UPDATE sendings SET branch_there=?1, request_there=?2, seen=?3,
                unsure_since=iif('maybe' IN (?1,?2), unsure_since, NULL)
            WHERE space=?4 AND id=?5 AND tries=?6 AND state='half' AND seen=?7
                AND (branch_there, request_there, unsure_since) IS (?8, ?9, ?10)",
        )
        .bind(word(there.branch))
        .bind(word(there.request))
        .bind(seen)
        .bind(space)
        .bind(&was.id)
        .bind(was.tries)
        .bind(before)
        .bind(word(was.there.branch))
        .bind(word(was.there.request))
        .bind(was.unsure_since);
        Ok(self.change(changed).await?.rows_affected() > 0)
    }

    /// The ones that did not get to the end and that the owner did not leave, each with its task. For a
    /// change that the design left out nothing is to do.
    pub async fn half_sendings(&self, space: &str) -> Result<Vec<(String, SendingView)>> {
        let mut tx = self.0.begin().await?;
        Self::half_in(&mut tx, space).await
    }

    pub(crate) async fn half_in(
        tx: &mut SqliteConnection,
        space: &str,
    ) -> Result<Vec<(String, SendingView)>> {
        let lines: Vec<(String, String)> = sqlx::query_as(
            "SELECT s.task, s.line FROM sendings s JOIN lines l ON l.space=s.space AND l.id=s.line
            WHERE s.space=? AND s.state='half' AND s.let_be=0 AND l.out_by IS NULL",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let mut all = Vec::new();
        for (task, line) in lines {
            let one = sending(tx, space, &line).await?;
            all.extend(one.map(|one| (task, one)));
        }
        Ok(all)
    }

    /// Every accepted result by change, including work with no sending yet. The sendings of each
    /// task are in the order in which its changes are built, including drafts before acceptance.
    pub async fn sendings_of(&self, space: &str, tasks: &[&str]) -> Result<Sendings> {
        let mut tx = self.0.begin().await?;
        let lines: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT l.task, l.id, (SELECT a.result FROM task_results a
                WHERE a.space=l.space AND a.task=l.task AND a.line=l.id)
            FROM lines l WHERE l.space=? AND l.task IN (SELECT value FROM json_each(?))
            AND l.out_by IS NULL ORDER BY l.task, l.number",
        )
        .bind(space)
        .bind(json(tasks))
        .fetch_all(&mut *tx)
        .await?;
        let mut accepted = BTreeMap::new();
        let mut by_task: BTreeMap<String, Vec<_>> = BTreeMap::new();
        for (task, line, result) in lines {
            if let Some(one) = sending(&mut tx, space, &line).await? {
                by_task.entry(task).or_default().push(one);
            }
            if let Some(result) = result {
                accepted.insert(line, result);
            }
        }
        Ok(Sendings {
            due: wishes::due(&mut tx, space, None, None).await?,
            accepted,
            by_task,
        })
    }

    /// All that was opened for one change or went onto one that was open, the newest first.
    pub async fn opened_so_far(&self, space: &str, line: &str) -> Result<Vec<Arrived>> {
        let all = sqlx::query(
            "SELECT * FROM sendings WHERE space=? AND line=? AND state='opened'
            ORDER BY rowid DESC",
        )
        .bind(space)
        .bind(line)
        .fetch_all(&self.0)
        .await?;
        let arrived = |row: &SqliteRow| {
            Ok(Arrived {
                what: what(row)?,
                merged_as: row.try_get("merged_as")?,
            })
        };
        all.iter().map(arrived).collect()
    }

    /// The other pull requests of the change of `id`, each as it was sent last, besides those that were
    /// merged. Somebody can open every one of them again.
    pub async fn others_opened(&self, space: &str, id: &str) -> Result<Vec<Before>> {
        let all = sqlx::query(&format!(
            "{} JOIN sendings n ON n.space=s.space AND n.line=s.line
            WHERE s.space=? AND n.id=? AND s.id<>n.id AND s.state='opened' AND s.stood<>'merged'
                AND NOT EXISTS (SELECT 1 FROM sendings m WHERE m.space=s.space AND m.task=s.task
                    AND (m.host,m.repository,m.number)=(s.host,s.repository,s.number)
                    AND m.rowid>s.rowid)
            ORDER BY s.rowid DESC",
            with_accepted()
        ))
        .bind(space)
        .bind(id)
        .fetch_all(&self.0)
        .await?;
        all.iter().map(opened_before).collect()
    }

    /// The tasks with one that is half there, and of which something is not known.
    pub async fn unsure_sendings(&self, space: &str) -> Result<Vec<String>> {
        sqlx::query_scalar(
            "SELECT s.task FROM sendings s JOIN tasks t ON t.space=s.space AND t.id=s.task
            WHERE s.space=?1 AND s.state='half' AND 'maybe' IN (s.branch_there, s.request_there)
            AND t.project NOT IN (SELECT project FROM archived_projects WHERE space=?1)
            ORDER BY s.rowid",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await
    }

    /// Those of tasks that somebody still works with. One from before artifact types could open any counts as
    /// long as it is open.
    pub async fn unlinked_sendings(&self, space: &str) -> Result<Vec<Unlinked>> {
        let all = sqlx::query(&format!(
            "SELECT s.* FROM sendings s WHERE s.space=? AND {NOT_LINKED}
                AND (s.confirms IS NOT NULL OR s.stood='open')
                AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=s.space AND d.task=s.task
                    AND d.taken_up IS NULL)
                AND NOT EXISTS (SELECT 1 FROM tasks t JOIN archived_projects j ON j.space=t.space
                    AND j.project=t.project WHERE t.space=s.space AND t.id=s.task)
            ORDER BY s.rowid"
        ))
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let one = |row: &SqliteRow| {
            Ok(Unlinked {
                id: row.try_get("id")?,
                host: row.try_get("host")?,
                repository: row.try_get("repository")?,
                number: row.try_get("number")?,
                confirms: row.try_get("confirms")?,
            })
        };
        all.iter().map(one).collect()
    }

    /// Links what an artifact type found for the opened one `id` to its task, once. If the owner's yes did not name
    /// this artifact type, or Orchard saw something else there than they agreed to, or knew it at another place,
    /// they have to confirm the link, so that no rule acts.
    pub async fn link_sending(
        &self,
        space: &str,
        id: &str,
        found: FoundSending<'_>,
        now: i64,
    ) -> Result<LinkedSending> {
        let FoundSending {
            kind,
            theirs,
            place,
            title,
            link: address,
        } = found;
        let mut tx = self.write().await?;
        let one: Option<(String, String, Option<String>, String, bool, bool)> =
            sqlx::query_as(&format!(
            "SELECT s.task, s.result, iif(s.verified AND s.as_sent, s.confirms, NULL), s.sent_by,
                    s.draft, s.by_design IS NOT NULL AND s.verified AND s.as_sent
                FROM sendings s WHERE s.space=? AND s.id=? AND {NOT_LINKED}"
        ))
            .bind(space)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some((task, result, confirms, who, draft, of_design)) = one else {
            return Ok(LinkedSending::Over);
        };
        let touches = Touches::Accepted(&result);
        if touches.refused(&mut tx, space).await?.is_some() {
            return Ok(LinkedSending::Over);
        }
        let is_another: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM artifacts WHERE space=?1 AND kind=?2 AND theirs=?3
                AND lower(link) IS NOT lower(?4))",
        )
        .bind(space)
        .bind(kind)
        .bind(theirs)
        .bind(address)
        .fetch_one(&mut *tx)
        .await?;
        if is_another {
            return Ok(LinkedSending::Another);
        }
        let taken_off: Option<String> = sqlx::query_scalar(
            "SELECT a.id FROM artifacts a WHERE a.space=? AND a.kind=? AND a.theirs=?
                AND EXISTS (SELECT 1 FROM artifact_links l WHERE l.space=a.space AND l.artifact=a.id
                    AND l.task=?4)
                AND NOT EXISTS (SELECT 1 FROM artifact_links l WHERE l.space=a.space
                    AND l.artifact=a.id AND l.task=?4 AND l.ended IS NULL)",
        )
        .bind(space)
        .bind(kind)
        .bind(theirs)
        .bind(&task)
        .fetch_optional(&mut *tx)
        .await?;
        let (artifact, linked) = match taken_off {
            Some(artifact) => (artifact, LinkedSending::Over),
            None => {
                let new = NewLink {
                    kind,
                    theirs,
                    place,
                    title,
                    link: address,
                    task: &task,
                    about: About {
                        role: ROLE,
                        wants: &[],
                        phase: None,
                    },
                };
                let is_there = stands_at(&mut tx, space, &new).await?;
                // Nobody named a rule for a draft, because the yes after it does that. So it must still come.
                let given: bool = sqlx::query_scalar(&format!(
                    "SELECT EXISTS (SELECT 1 FROM artifacts a
                        WHERE a.space=? AND a.kind=? AND a.theirs=? AND {GIVEN})"
                ))
                .bind(space)
                .bind(kind)
                .bind(theirs)
                .fetch_one(&mut *tx)
                .await?;
                let agreed = of_design || confirms.as_deref() == Some(kind);
                let named = is_there && agreed && !(draft && given);
                let by = (LinkedBy::Owner, &*who, named);
                let (Linked::New(ids) | Linked::Already(ids)) =
                    link(&mut tx, space, new, by, now).await?
                else {
                    return Ok(LinkedSending::Over);
                };
                // What the owner confirmed already stays so.
                sqlx::query(
                    "UPDATE artifact_links SET confirmed=1 WHERE ?1 AND space=?2 AND id=?3
                        AND confirmed=0",
                )
                .bind(named)
                .bind(space)
                .bind(&ids.link)
                .execute(&mut *tx)
                .await?;
                linked_late(&mut tx, space, (&task, id), &ids.artifact).await?;
                (ids.artifact, LinkedSending::Linked)
            }
        };
        // With the later commit that did not get there.
        sqlx::query(
            "UPDATE sendings AS n SET artifact=?1 WHERE n.space=?2 AND (n.id=?3 OR n.artifact IS NULL
                AND n.state='half' AND n.later IS NULL AND EXISTS (SELECT 1 FROM sendings s
                    WHERE s.space=?2 AND s.id=?3 AND s.task=n.task
                    AND (s.host,s.repository,s.number)=(n.host,n.repository,n.onto)))",
        )
        .bind(&artifact)
        .bind(space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(linked)
    }

    /// Nobody is at them any more. Only for a Host that starts and has the data for itself.
    pub async fn stopped_sending(&self) -> Result<()> {
        let mut tx = self.write().await?;
        let now = tick(&mut tx).await?;
        sqlx::query(
            // Nobody asks for a pull request before it is written down that the branch arrived. One
            // that is open gets a later commit without being asked.
            "UPDATE sendings SET state='half', problem=?, unsure_since=?,
            request_there=iif(branch_there='yes' OR onto IS NOT NULL,'maybe',request_there),
            branch_there=iif(branch_there='yes','yes','maybe') WHERE state='sending'",
        )
        .bind(STOPPED)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Host looks before a tap, but only this counts when something arrives in between.
    #[test]
    fn a_half_one_is_replaced_only_if_it_certainly_has_no_pull_request() {
        let new = NewSending {
            result: "result".into(),
            host: "github.com".into(),
            repository: "tide/timer".into(),
            public: false,
            internal: false,
            base: "main".into(),
            branch: "orchard/t1-alarms".into(),
            parent: "parent".into(),
            files: "files".into(),
            author: "Kim <kim@example.com>".into(),
            title: "Alarms".into(),
            request_title: None,
            text: String::new(),
            credit: String::new(),
            at: 1_700_000_000,
            commit: "commit".into(),
            onto: None,
            joined: None,
            stands_on: None,
            draft: false,
            chose: None,
            shown: None,
            opens: None,
            confirms: None,
            operation: String::new(),
        };
        for (request, may) in [(Some(false), true), (None, false), (Some(true), false)] {
            let old = SendingView {
                task: String::new(),
                line: String::new(),
                id: "sending".into(),
                accepted: None,
                what: new.clone(),
                named: None,
                state: SendingState::Half {
                    why: "No answer".into(),
                    seen: String::new(),
                },
                there: There {
                    branch: Some(true),
                    request,
                },
                unsure_since: None,
                tries: 1,
                let_be: false,
                left: Vec::new(),
                before: None,
                artifact: None,
                allowed: None,
                of_design: false,
            };
            assert_eq!(may_follow(&old, &new), may, "{request:?}");
        }
    }
}
