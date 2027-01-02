mod action_rules;
mod approval;
mod archives;
mod artifact_access;
mod artifact_actions;
mod artifact_links;
mod artifact_moments;
mod artifacts;
mod beforehand;
mod begin;
mod behind;
mod board;
mod briefs;
mod came_back;
mod change_list;
mod checks;
mod checks_accept;
mod commands;
mod confirmed_actions;
mod contained;
mod conversations;
mod copy;
mod draft_rights;
mod drafted;
mod drafts;
mod drops;
mod events;
mod favorites;
mod findings;
mod first_lines;
mod flag_ends;
mod holds;
mod home;
mod host;
mod identities;
mod initiatives;
mod interrupts;
mod kinds;
mod lead_accepts;
mod lead_marks;
mod leads;
mod left_out;
mod limits;
mod lines;
mod log_readers;
mod merge_yes;
mod needs_person;
mod optional;
mod overrides;
mod own_words;
mod pauses;
mod plugins;
mod projects;
mod proposals;
mod read;
mod readers;
mod rebuild;
mod request_checks;
mod requests;
mod requests_outside;
mod results;
mod review_requests;
mod reviews;
mod rollouts;
mod runs;
mod sendings;
mod sessions;
mod talk;
mod task_limits;
mod tasks;
mod threads;
mod tries;
mod values;
mod waits;
mod who_accepts;
pub use task_limits::TaskLimits;
mod workflow_versions;
pub use workflow_versions::{NewWorkflowVersion, WorkflowVersion};
mod wishes;
mod without_plugins;
mod words;
mod workers;

pub use action_rules::{
    Allowed, AskedByRule, ByRule, Draft, MergeWhen, NewRule, NotNow, PreparedAction, RuleHere,
    RulePlace, RuleQuestions, RuleView, RulesFor, ToActFor,
};
use approval::ApprovalState;
pub use approval::{
    ApprovalEffects, ApprovalRules, AtApproval, ReviewAction, ReviewRule, RuleOutcome, StoredRule,
};
pub use archives::{
    ArchivedProject, Archiving, Deleted, Deleting, OpenPullRequest, SeenArchiving,
    UnfinishedRequest,
};
pub use artifact_access::{
    AccessAnswer, AccessChange, ApprovalLinks, LinkAccess, LinkChoice, RuleAccess, WaitingForAccess,
};
pub use artifact_actions::{
    ActionBy, ActionEnd, ActionProgress, ActionState, ActionView, ActionWords,
    Made as MadeArtifact, NewAction, SentYes, Wanted, WantedAction,
};
pub use artifact_links::{
    About, Clock, ForOwner, GivenNews, LinkIds, LinkView, Linked, LinkedBy, MadeBy, NewLink,
    NewsWaitView, TaskNews, ToContinue, Waiting, WaitsFor,
};
pub use artifact_moments::{KindProposes, MomentView};
pub use artifacts::{
    ArtifactNewsView, ArtifactView, CanAct, ChosenOver, ComparisonDenial, EntryView, Kept, OLDER,
    OfEvent, OfKind, OwnAction, Seen, ToLook, WholeArtifact, place_rest,
};
pub use beforehand::{
    ByItself, CheckSignIn, GoesOnView, LaunchTerms, SignIn, StartsByItself, StartsShown,
    StartsView, StepAgent, ToStart,
};
pub use begin::{Begin, BegunWithLead, In};
pub use behind::{Binding, Exposure};
pub use board::{ChangeLine, Dropped, NewsView, PlanView, Speaker, WaitView, WordView};
pub use briefs::{AcceptBrief, Designed};
pub use came_back::{CameBack, LetAct, RestView, RestsAt, Would};
pub use change_list::{ChangeList, ListDecision, ListRow, ListRules, Pick, RowDecision};
pub use checks::{CheckOn, CheckState, OUTPUT_BYTES, ProjectCheck};
pub use checks_accept::ToAccept;
pub use commands::{Refusal, Tap, Tapped};
pub use confirmed_actions::{Confirmation, ConfirmedStep};
pub use contained::Change;
pub use conversations::{Conversation, Known, Now, SameAgent, WhoGoesOn};
pub use copy::{
    NotStopped, RunThere, copy_data, data_number, end_what_was_allowed, not_stopped,
    now_on_the_clock, on_the_clock, runs_there,
};
pub use draft_rights::{DraftRight, DraftRightView};
pub use drafted::DraftYes;
pub use drafts::{
    DRAFTS_FOR_LEAD, DraftForLead, DraftView, GivenDraft, Left, MOST_DRAFTS, NewDraft, WithDraft,
};
pub use drops::{Dropping, TakingUp};
pub use favorites::Favorite;
pub use findings::{
    ChangeReview, FindingAnswer, FindingBecame, FindingChoice, FindingChosen, ReviewedFinding,
    Sends,
};
pub use flag_ends::{
    DeleteNow, EndLooked, EndPlace, EndTap, EndView, FlagOver, NewDelete, ReadsIn, TriedToDelete,
};
pub use holds::{HeldElsewhere, HoldView, MergeSource, MergeView, Observation, TakenBack, merges};
pub use home::{Ranks, Step};
pub use host::{
    Begun, Call, FeedbackView, Given, Handling, MOST_FEEDBACK, Made, NextCheck, Owed, Reported,
    Standing, Worked,
};
pub use identities::Identity;
pub use initiatives::{Aim, Completing, InitiativeView, Told, WarningView};
pub use interrupts::{EditsTo, Interrupt, InterruptView, Interrupted, Interrupting, Over, Until};
pub use kinds::{ChosenPerson, KindYes};
pub use lead_accepts::{LeadAnswer, OfferView, Ran, ToOffer};
pub use lead_marks::{Mark, MarkKind, MarkedLead};
pub use leads::{Begins, LeadShown, LeadStarted, Moved, Rewording};
pub use left_out::{LeftOut, Rest};
pub use limits::{
    AfterLimitView, AgreedAtLimit, AtEnd, KnownAs, LimitChoiceView, NewLimitChoice, NextAfterLimit,
    ReachedLimit, ToGoOn, WhyAsks,
};
pub use lines::{ChangeShown, ChangesShown, Named as ChangesNamed, Stays};
pub use log_readers::{Fetched, LogReader, LogsHere, LogsView, MayRead, MayStart, ReadingView};
pub use merge_yes::{MergeBasis, MergeChoice, MergeSubject, MergeTarget, ReviewAt};
pub use needs_person::{GoesOnThen, NeedsAt, NeedsPerson, NeedsView, ThenShown};
pub use optional::{Advice, Choice as Chosen, Fixed, OffStep, Optional, OptionalView, Part, is_on};
pub use overrides::OverrideView;
pub use own_words::{Fate, FateState, NewWords, OwnWords, WaitingWords};
pub use pauses::{
    AfterPause, ENDED_BY_PAUSE, PauseArtifact, PauseShown, PauseView, Paused, Running,
    StartAfterPause, UncheckedRule,
};
pub use plugins::{LeftRun, Named, OfPlugin, PluginRun, Steered, Wrote};
pub use projects::{Agent, Allows, LeadSetting, NewProject, Settings};
pub use proposals::{
    Accept, Decision, Line, LineWait, List, Misfit, NotAccepted, On, OpenList, PackOrigin,
    ProposalView, Proposed, StartsOn, Suggested, Unfit, Workflow, WorkflowPhase,
};
pub use read::{Decision as Decided, *};
pub use readers::ReaderView;
pub use request_checks::WaitOver;
pub use requests::{Answered, Asked, Asking, Choice, GoesOn, Receipt, Wording};
pub use requests_outside::{AskedNews, AskedView, ComesLater, Held, Stopped, ToFollow};
pub use results::{
    Attached, CheckShown, Decide, FileShown, Finding, Finished, MOST_EVIDENCE, MOST_SHOWN,
    NewEvidence, Receiver, Undoes, Verdict, Weight,
};
pub use review_requests::{
    PendingReview, RepairHistory, ReviewAnswer, ReviewNote, ReviewPermission, ReviewReading,
    ReviewToAssess,
};
pub use reviews::{CopyOf, EarlierReview, NewReview, ReviewView, Whose, can_run_on_others};
pub use rollouts::{
    AtPlace, ChangedFlag, FlagAfterPause, FlagBefore, FlagMove, FlagPass, Looked, MayMove,
    MoveView, PauseFlag, RolloutEnd, RolloutTap, RolloutView, RolloutsOf, WaitingFlag, WatchedFlag,
    Way, asks,
};
pub use runs::{AtWork, Ending, LogKind, NO_RESET, NewLine, Process, Reason, SetAside};
pub use sendings::{
    AllowedBy, Arrived, Before, FoundSending, LeftBranch, LinkedSending, NewSending, SendingState,
    SendingView, Sendings, Stood, There, Unlinked,
};
pub use sessions::Role;
pub use sqlx::Error;
pub use talk::{
    AboutKind, MessageAbout, Ran as LeadRan, Said as LeadSaid, TalkForLead, TalkShown, TalkState,
    TalkView, ThreadForLead, UpTo, WishedIn, WithThread, Word,
};
pub use tasks::{ApprovalPreview, Approve, Began, NewPhase, NewTask, Published, Reviewed};
pub use threads::{
    Away, Became, CameFrom, FOR_LEAD as LONGEST_FOR_LEAD, Finds, Folder, FolderRead, FolderUsed,
    HandedTo, NewFolder, Place as ThreadPlace, ReadAt, ThreadView,
};
pub use tries::{TriesView, TryView};
pub use waits::{CouldWait, Impossible, NewWait, Plan, Planned};
pub use who_accepts::{
    Accepts, InForce, SeenSetting, SetNow, SetPhase, SetWhoAccepts, WhoAcceptsView,
};
pub use wishes::{
    CreateRule, Gives, NewWish, NoView, Old, Stops, ToCreate, WishBy, WishState, WishView, Wished,
};
pub use words::{AcceptedCommit, Report, Says, Taken};
pub use workers::{
    Asks, Batch, First, Handed, Joins, Order, Progress, Reach, Replaced, Saving, Shown, StartTap,
    Worker,
};

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

use sqlx::{
    ConnectOptions, Connection, Executor, Result, Sqlite, SqliteConnection, SqlitePool,
    Transaction,
    query::Query,
    sqlite::{
        SqliteArguments, SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions,
        SqliteQueryResult,
    },
};
use tokio::{
    sync::watch,
    time::{Instant, sleep, sleep_until},
};

/// SQLite lets one connection write at a time. The others would ask again and again and give up
/// after a while, and whoever writes without a break could keep them all out. So there is one
/// connection for writing, and whoever wants it waits in line. The connections for reading refuse
/// to write.
pub struct Store(
    /// For reading.
    SqlitePool,
    /// For writing. Use it only through [`Store::write`] or [`Store::change`].
    SqlitePool,
    /// The Host stops. See [`Store::hurry`].
    watch::Sender<bool>,
);

/// How long a change may wait, in line and for another program. Each one before it takes a moment,
/// also on a very busy computer. All changes [`within`] one request share it.
pub const IN_LINE: Duration = Duration::from_secs(45);

/// The same for each change of a request once the Host stops.
const IN_A_HURRY: Duration = Duration::from_secs(1);

tokio::task_local! {
    static UNTIL: Instant;
}

/// All changes of `work` together wait for at most `limit`. A request makes several, and whoever
/// asked gives up at some point. What `work` spawns has its own time.
pub async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> T {
    UNTIL.scope(Instant::now() + limit, work).await
}

/// How long to wait for another program that writes to the same file.
const FOR_OTHERS: Duration = Duration::from_secs(30);

/// Of everything in `schema.sql` and `host.sql`. Raise it with every change there, every new column
/// too, because the Host copies the data only before it goes to another number. What
/// `CREATE … IF NOT EXISTS` cannot do, such as another column, is a step in [`upgrade`]. The name of
/// the change stands behind the number, so that two with the same one conflict in Git. Then whoever
/// is merged second takes the next free number.
pub const VERSION: i64 = 118; // artifact review evidence

/// The version from which on no plugin starts agents any more.
const WITHOUT_PLUGINS: i64 = 76;

/// The version that brought the start of the work that can move.
const JOINED: i64 = 20;

/// The version that lets the Lead have results.
const OFFERED: i64 = 27;

/// The version that brought reviews of pull requests.
const REVIEWS: i64 = 28;

/// The version that says which runs had a closed room.
const ROOMS: i64 = 34;

/// The version that brought artifacts, in the place of a design that no Host ever used.
const ARTIFACTS: i64 = 41;

/// The version whose reviews of a design open again once the design changes. A build that was never
/// merged had the number before it already, and left them done.
const DESIGN_REVIEW: i64 = 81;

/// The version that brought the right to open something new.
const CREATING: i64 = 45;

/// The version that follows an agent through news and answers after a plan limit.
const STEPPED: i64 = 77;

#[derive(Debug, Clone, Copy)]
pub struct Approval<'a> {
    pub space: &'a str,
    pub task: &'a str,
    pub revision: i64,
    pub actor: &'a str,
    pub command: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Created(i64),
    Replay(i64),
    CommandConflict,
    AlreadyApproved,
    StaleOrMissing,
}

impl Store {
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(FOR_OTHERS);
        upgrade(&options).await?;
        // With no limit of age SQLx never looks through its idle connections. Before 0.9.1 that look can
        // go round for ever and take a whole core, https://github.com/transact-rs/sqlx/pull/4289. A file
        // on this computer needs none.
        let pool = || {
            let pool = SqlitePoolOptions::new()
                .idle_timeout(None)
                .max_lifetime(None);
            pool.after_release(|conn, _| Box::pin(holds_no_lock(conn)))
        };
        let writing = pool()
            .max_connections(1)
            .acquire_timeout(IN_LINE)
            .connect_with(options.clone())
            .await?;
        let reading = pool()
            .connect_with(options.pragma("query_only", "ON"))
            .await?;
        Ok(Self(reading, writing, watch::Sender::new(false)))
    }

    /// Nobody has looked since the last Host. What a source said counts again once it says it
    /// again. Only for a Host that starts and has the data for itself, or it would take this away
    /// from the one that runs.
    pub async fn forget_reads(&self) -> Result<()> {
        let mut tx = self.write().await?;
        sqlx::query("UPDATE words SET fresh=0 WHERE fresh=1 AND source<>'owner'")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO flag_sources(space,artifact,is_flag,after_look)
            SELECT a.space,a.id,EXISTS(SELECT 1 FROM rollouts r WHERE r.space=a.space AND r.artifact=a.id),a.looks
            FROM artifacts a WHERE a.contains IS NOT NULL OR a.kind IN (SELECT kind FROM deployment_kinds WHERE space=a.space) OR EXISTS (
                SELECT 1 FROM rollouts r WHERE r.space=a.space AND (r.artifact=a.id OR r.place=a.id))
                OR EXISTS (SELECT 1 FROM flag_sources f WHERE f.space=a.space AND f.artifact=a.id)
            ON CONFLICT(space,artifact) DO UPDATE SET after_look=excluded.after_look"
        ).execute(&mut *tx).await?;
        tx.commit().await
    }

    pub async fn close(self) {
        self.0.close().await;
        self.1.close().await;
    }

    /// The Host stops. Requests that wait to change something soon hear that Orchard is too busy
    /// instead of being cut off. Everything else goes on waiting, so that it can be recorded how the
    /// runs ended.
    pub fn hurry(&self) {
        self.2.send_replace(true);
    }

    /// Serialize the last local check and its receipt with owner decisions. No remote reads here.
    async fn before_request<T>(
        &self,
        check: impl AsyncFnOnce(&mut SqliteConnection) -> Result<T>,
    ) -> Result<T> {
        let mut tx = self.write().await?;
        let answer = check(&mut tx).await?;
        tx.commit().await?;
        Ok(answer)
    }

    /// Every write takes the lock first, so what it checked still holds when it commits. Nothing
    /// has happened if this fails.
    async fn write(&self) -> Result<Transaction<'static, Sqlite>> {
        let latest = Instant::now() + IN_LINE;
        let asked = UNTIL.try_with(|until| *until).ok();
        let mut stops = self.2.subscribe();
        let hurried = async {
            if asked.is_none() || stops.wait_for(|stops| *stops).await.is_err() {
                std::future::pending::<()>().await;
            }
            sleep(IN_A_HURRY).await;
        };
        tokio::select! {
            biased;
            change = self.1.begin_with("BEGIN IMMEDIATE") => change,
            () = sleep_until(asked.map_or(latest, |until| until.min(latest))) => {
                Err(Error::PoolTimedOut)
            }
            () = hurried => Err(Error::PoolTimedOut),
        }
    }

    /// One statement that is a change of its own.
    async fn change<'q>(
        &self,
        statement: Query<'q, Sqlite, SqliteArguments<'q>>,
    ) -> Result<SqliteQueryResult> {
        let mut tx = self.write().await?;
        let changed = statement.execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(changed)
    }

    pub async fn advance_design(&self, space: &str, task: &str, revision: i64) -> Result<bool> {
        let changed = self
            .change(
                sqlx::query(
                    "INSERT INTO designs(space,task,revision) VALUES (?,?,?)
            ON CONFLICT(space,task) DO UPDATE SET revision = excluded.revision
            WHERE excluded.revision > designs.revision",
                )
                .bind(space)
                .bind(task)
                .bind(revision),
            )
            .await?;
        Ok(changed.rows_affected() == 1)
    }

    pub async fn approve_implementation(&self, a: Approval<'_>) -> Result<Outcome> {
        let mut tx = self.write().await?;
        let previous: Option<(i64, String, i64, String)> = sqlx::query_as(
            "SELECT id, task, revision, actor FROM implementation_requests
                WHERE space = ? AND command = ?",
        )
        .bind(a.space)
        .bind(a.command)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((id, task, revision, actor)) = previous {
            tx.commit().await?;
            return Ok(
                if (task.as_str(), revision, actor.as_str()) == (a.task, a.revision, a.actor) {
                    Outcome::Replay(id)
                } else {
                    Outcome::CommandConflict
                },
            );
        }

        let current: Option<i64> =
            sqlx::query_scalar("SELECT revision FROM designs WHERE space=? AND task=?")
                .bind(a.space)
                .bind(a.task)
                .fetch_optional(&mut *tx)
                .await?;
        if current != Some(a.revision) {
            tx.commit().await?;
            return Ok(Outcome::StaleOrMissing);
        }

        let id: Option<i64> = sqlx::query_scalar(
            "INSERT INTO implementation_requests
            (space,task,revision,actor,command) VALUES (?,?,?,?,?)
            ON CONFLICT(space,task,revision) DO NOTHING RETURNING id",
        )
        .bind(a.space)
        .bind(a.task)
        .bind(a.revision)
        .bind(a.actor)
        .bind(a.command)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id.map_or(Outcome::AlreadyApproved, Outcome::Created))
    }

    pub async fn pending(&self, space: &str) -> Result<Vec<i64>> {
        sqlx::query_scalar(
            "SELECT r.id FROM implementation_requests r
           JOIN designs d USING(space,task,revision)
           WHERE r.space=? AND r.acknowledged=0 ORDER BY r.id",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await
    }

    pub async fn acknowledge(&self, space: &str, id: i64) -> Result<bool> {
        let changed = self
            .change(
                sqlx::query(
                    "UPDATE implementation_requests SET acknowledged=1
            WHERE space=? AND id=? AND acknowledged=0",
                )
                .bind(space)
                .bind(id),
            )
            .await?;
        Ok(changed.rows_affected() == 1)
    }
}

/// The number of each merge, from when Orchard heard of it. If nobody told it, from when it was sent.
const MERGES_SO_FAR: &str = "UPDATE sendings SET merge=known.number FROM (
        SELECT s.rowid AS row, row_number() OVER (ORDER BY coalesce(
            (SELECT max(w.at) FROM words w WHERE w.space=s.space AND w.task=s.task
                AND w.point='merged' AND w.reached=1), s.at), s.rowid) AS number
        FROM sendings s WHERE s.merged_as IS NOT NULL) AS known
    WHERE sendings.rowid=known.row";

/// Bring data from an earlier version up to this one, as a whole or not at all. Data of this
/// version stays as it is. The error for a newer one is a [`Error::Configuration`] that says
/// what to do.
///
/// It has a connection of its own, because a transaction cannot turn foreign keys off for itself.
async fn upgrade(options: &SqliteConnectOptions) -> Result<()> {
    let own = options.clone().foreign_keys(false);
    let own = own.pragma("legacy_alter_table", "ON");
    let mut own = own.connect().await?;
    let mut tx = own.begin_with("BEGIN IMMEDIATE").await?;
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut *tx)
        .await?;
    if version > VERSION {
        let why = "A newer Orchard has used this data, and this one could damage it. Nothing \
                   was changed. Start the newer Orchard instead. If you want to stay with this \
                   one, stop the newer one and run its program with `go-back`, and with the same \
                   `--data` if you use that. docs/start-on-linux.md says how, under \"Go back to \
                   the older Orchard\".";
        return Err(Error::Configuration(why.into()));
    }
    if version < OFFERED {
        // The queue has results since then, and both only what the Host itself wrote. A view holds
        // no data.
        tx.execute("DROP VIEW IF EXISTS lead_queue").await?;
        tx.execute("DROP VIEW IF EXISTS resting_questions").await?;
    }
    if version < 4 {
        // It moved a task up whenever its merge was read again.
        tx.execute("DROP TRIGGER IF EXISTS words_update").await?;
    }
    if (13..JOINED).contains(&version) {
        // Older data has no such table yet, and gets it with this. Not every 14 and 15 had all
        // of these, because they came one after the other.
        let there: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('sendings')")
                .fetch_all(&mut *tx)
                .await?;
        let columns = [
            (
                "internal",
                "INTEGER NOT NULL DEFAULT 0 CHECK (internal IN (0, 1))",
            ),
            ("merged_as", "TEXT"),
            (
                "let_be",
                "INTEGER NOT NULL DEFAULT 0 CHECK (let_be IN (0, 1))",
            ),
            ("onto", "INTEGER"),
            ("later", "TEXT"),
            ("joined", "TEXT"),
        ];
        for (name, is) in columns {
            if !there.iter().any(|known| known == name) {
                let add = format!("ALTER TABLE sendings ADD COLUMN {name} {is}");
                tx.execute(&*add).await?;
            }
        }
        // It allowed no later one beside one that was opened.
        tx.execute("DROP INDEX IF EXISTS sent_once").await?;
    }
    let mut never_said_where_undone = false;
    let mut had_no_lines = false;
    let mut never_said_what_was_found = false;
    // What the owner asks a tool for, what a review says, and which accounts are paid by use. These
    // came without a number of their own.
    let mut older_waits = false;
    let mut earlier_sign_ins = false;
    let additions = [
        ("accounts", "checked_name", "TEXT"),
        ("projects", "lead_known_as", "TEXT"),
        ("log_readers", "known_as", "TEXT"),
        ("projects", "lead_person", "TEXT"),
        ("projects", "lead_sign_outs", "INTEGER"),
        ("log_readers", "person", "TEXT"),
        ("log_readers", "sign_outs", "INTEGER"),
        ("accounts", "sign_outs", "INTEGER NOT NULL DEFAULT 0"),
        ("accounts", "signed_out", "INTEGER CHECK (signed_out IN (0, 1))"),
        ("accounts", "observed_person", "TEXT"),
        ("runs", "sign_outs", "INTEGER"),
        ("runs", "allowed_as", "TEXT"),
        ("limit_choices", "sign_in_end", "TEXT"),
        (
            "workers",
            "paused_since_start",
            "INTEGER NOT NULL DEFAULT 0 CHECK (paused_since_start IN (0, 1))",
        ),
        ("after_limits", "continued", "INTEGER CHECK (continued IS NULL OR (next IS NOT NULL AND continued>next))"),
        ("runs", "asked_model", "TEXT"),
        ("runs", "asked_effort", "TEXT"),
        ("runs", "approved_by", "INTEGER"),
        ("beforehand", "asked_model", "TEXT"),
        ("beforehand", "asked_effort", "TEXT"),
        ("beforehand", "answers", "TEXT"),
        ("beforehand", "without", "TEXT"),
        (
            "beforehand",
            "because",
            "TEXT CHECK (because IN ('budget', 'starts_from'))",
        ),
        ("beforehand", "exact_models", "INTEGER NOT NULL DEFAULT 0 CHECK (exact_models IN (0, 1))"),
        ("beforehand", "lost_phase", "TEXT"),
        ("beforehand_phases", "unidentified", "INTEGER NOT NULL DEFAULT 0 CHECK (unidentified IN (0, 1, 2))"),
        ("beforehand_phases", "keep_model", "INTEGER"),
        ("beforehand_phases", "retired", "INTEGER NOT NULL DEFAULT 0 CHECK (retired IN (0, 1))"),
        ("beforehand_phases", "agent", "TEXT"),
        ("beforehand_phases", "person", "TEXT"),
        ("beforehand_phases", "model", "TEXT"),
        ("beforehand_phases", "effort", "TEXT"),
        ("beforehand_phases", "follows", "INTEGER NOT NULL DEFAULT 0"),
        (
            "beforehand",
            "tries",
            "INTEGER NOT NULL DEFAULT 0 CHECK (tries >= 0)",
        ),
        (
            "beforehand",
            "checks_accept",
            "INTEGER NOT NULL DEFAULT 0 CHECK (checks_accept IN (0, 1))",
        ),
        (
            "beforehand",
            "request_checks",
            "INTEGER NOT NULL DEFAULT 0 CHECK (request_checks IN (0, 1))",
        ),
        ("result_decisions", "not_run", "TEXT"),
        ("beforehand", "request_stop", "TEXT"),
        ("beforehand_phases", "request_stop", "TEXT"),
        ("news_waits", "through", "INTEGER"),
        ("runs", "signed_in", "TEXT"),
        ("plan_limits", "signed_in", "TEXT"),
        (
            "runs",
            "reason",
            "TEXT CHECK (reason IN ('no_result', 'not_started', 'not_reached', 'limit', 'refused',
                'not_allowed', 'signed_out', 'connection', 'crashed', 'closed', 'lost'))",
        ),
        ("projects", "agent_account", "TEXT"),
        ("projects", "agent_model", "TEXT"),
        ("projects", "agent_effort", "TEXT"),
        ("projects", "lead_model", "TEXT"),
        ("projects", "lead_effort", "TEXT"),
        (
            "phases",
            "review",
            "INTEGER NOT NULL DEFAULT 0 CHECK (review IN (0, 1))",
        ),
        (
            "results",
            "review",
            "TEXT CHECK (review IN ('clear', 'findings'))",
        ),
        (
            "results",
            "findings",
            "TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(findings))",
        ),
        (
            "accounts",
            "by_use",
            "TEXT CHECK (by_use IS NULL OR kind IN ('codex', 'claude'))",
        ),
        ("accounts", "choice", "INTEGER NOT NULL DEFAULT 0"),
        (
            "accounts",
            "keeps",
            "INTEGER CHECK (keeps BETWEEN 1 AND 99)",
        ),
        (
            "plugin_accounts",
            "holds",
            "INTEGER NOT NULL DEFAULT 1 CHECK (holds IN (0, 1))",
        ),
        (
            "readers",
            "may_draft",
            "INTEGER NOT NULL DEFAULT 0 CHECK (may_draft IN (0, 1))",
        ),
        ("readers", "choice", "INTEGER NOT NULL DEFAULT 0"),
        // Only a build that was never merged has threads without it.
        ("threads", "seen", "INTEGER NOT NULL DEFAULT 0"),
        (
            "result_offers",
            "repair",
            "TEXT NOT NULL DEFAULT '' CHECK (repair = '' OR lead_note <> '')",
        ),
        ("plugin_runs", "room", "TEXT CHECK (room <> '')"),
        (
            "plugin_runs",
            "steered",
            "INTEGER CHECK (steered IN (0, 1))",
        ),
        (
            "log_lines",
            "from_room",
            "INTEGER NOT NULL DEFAULT 0 CHECK (from_room IN (0, 1))",
        ),
        (
            "log_lines",
            "goes_on",
            "INTEGER NOT NULL DEFAULT 0 CHECK (goes_on IN (0, 1))",
        ),
        ("log_lines", "step", "TEXT CHECK (json_valid(step))"),
        ("log_lines", "whole", "TEXT CHECK (json_valid(whole))"),
        ("artifact_news", "action", "TEXT"),
        (
            "artifact_news",
            "request",
            "TEXT CHECK (json_valid(request))",
        ),
        ("artifact_actions", "permission", "INTEGER"),
        ("kind_overrides", "grants_rest", "INTEGER NOT NULL DEFAULT 0 CHECK (grants_rest IN (0, 1))"),
        ("action_rules", "grants_rest", "INTEGER NOT NULL DEFAULT 0 CHECK (grants_rest IN (0, 1))"),
        ("artifacts", "review_entries", "TEXT CHECK (json_valid(review_entries))"),
        ("artifacts", "review_since", "INTEGER NOT NULL DEFAULT 0"),
        ("artifacts", "review_account_since", "INTEGER NOT NULL DEFAULT 0"),
        ("artifacts", "access_denied", "INTEGER NOT NULL DEFAULT 0 CHECK (access_denied IN (0, 1))"),
        ("artifacts", "details", "TEXT CHECK (json_valid(details))"),
        ("artifact_entries", "recipient", "TEXT CHECK (json_valid(recipient))"),
        ("artifact_news", "recipient", "TEXT CHECK (json_valid(recipient))"),
        ("artifacts", "parts", "TEXT CHECK (json_valid(parts))"),
        ("artifacts", "contains", "TEXT CHECK (json_valid(contains))"),
        (
            "artifacts",
            "was_draft",
            "INTEGER NOT NULL DEFAULT 0 CHECK (was_draft IN (0, 1))",
        ),
        (
            "artifacts",
            "hold",
            "TEXT CHECK (hold IN ('none', 'no', 'yes', 'unknown'))",
        ),
        ("artifacts", "look_after_hold", "INTEGER"),
        ("artifacts", "queue_seen", "TEXT CHECK (json_valid(queue_seen))"),
        ("artifacts", "merge_after", "INTEGER NOT NULL DEFAULT 0"),
        (
            "needs_person",
            "artifact",
            "TEXT CHECK (artifact IS NULL OR (project IS NULL AND action = 'merge'))",
        ),
        ("artifacts", "drafted_again", "INTEGER NOT NULL DEFAULT 0"),
        ("artifacts", "newest_sent", "TEXT"),
        (
            "artifacts",
            "addresses",
            "TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(addresses))",
        ),
        ("sendings", "merge", "INTEGER"),
        (
            "artifact_actions",
            "read",
            "INTEGER NOT NULL DEFAULT 0 CHECK (read IN (0, 1))",
        ),
        ("artifact_actions", "created", "INTEGER NOT NULL DEFAULT 0 CHECK (created IN (0,1))"),
        ("artifact_actions", "runs", "TEXT"),
        ("artifact_actions", "settled_by", "TEXT"),
        ("artifact_actions", "rests", "TEXT"),
        (
            "artifact_actions",
            "settings",
            "TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings))",
        ),
        (
            "artifact_actions",
            "task_gone",
            "INTEGER NOT NULL DEFAULT 0 CHECK (task_gone IN (0, 1))",
        ),
        ("artifacts", "place", "TEXT"),
        ("threads_away", "until", "INTEGER"),
        (
            "threads_away",
            "back",
            "INTEGER NOT NULL DEFAULT 0 CHECK (back IN (0, 1))",
        ),
        ("artifacts", "place_before", "TEXT"),
        (
            "sendings",
            "draft",
            "INTEGER NOT NULL DEFAULT 0 CHECK (draft IN (0, 1))",
        ),
        ("sendings", "chose", "TEXT"),
        ("sendings", "shown", "TEXT"),
        ("sendings", "opens", "TEXT"),
        ("sendings", "confirms", "TEXT"),
        ("sendings", "operation", "TEXT NOT NULL DEFAULT ''"),
        ("sendings", "artifact", "TEXT"),
        (
            "sendings",
            "is_draft",
            "INTEGER NOT NULL DEFAULT 0 CHECK (is_draft IN (0, 1))",
        ),
        (
            "sendings",
            "verified",
            "INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1))",
        ),
        (
            "sendings",
            "by_us",
            "INTEGER NOT NULL DEFAULT 1 CHECK (by_us IN (0, 1))",
        ),
        ("upstreams", "opens", "TEXT"),
        ("action_rules", "binds", "TEXT CHECK (json_valid(binds))"),
        ("sendings", "request_title", "TEXT"),
        ("sendings", "allowed_by", "INTEGER"),
        (
            "sendings",
            "rule_ended",
            "INTEGER NOT NULL DEFAULT 0 CHECK (rule_ended IN (0, 1))",
        ),
        ("sendings", "wish", "TEXT"),
        (
            "sendings",
            "asked",
            "INTEGER NOT NULL DEFAULT 0 CHECK (asked IN (0, 1))",
        ),
        ("action_rules", "turn", "INTEGER"),
        ("result_decisions", "turn", "INTEGER"),
        ("result_decisions", "owner_files", "TEXT CHECK (json_valid(owner_files))"),
        ("result_decisions", "pending_send", "TEXT"),
        (
            "result_decisions",
            "only_accept",
            "INTEGER NOT NULL DEFAULT 0 CHECK (only_accept IN (0, 1))",
        ),
        (
            "proposals",
            "message",
            "INTEGER REFERENCES lead_messages (seq)",
        ),
        ("evidence", "point", "TEXT"),
        ("evidence", "chart", "TEXT CHECK (json_valid(chart))"),
        (
            "results",
            "how_to_try",
            "TEXT CHECK (json_valid(how_to_try))",
        ),
        // What a review from before did not say stays unknown.
        (
            "results",
            "outside",
            "TEXT CHECK (json_type(outside) = 'array')",
        ),
        ("sendings", "stopped", "INTEGER NOT NULL DEFAULT 0"),
        ("sendings", "by_design", "INTEGER"),
        ("sendings", "created", "INTEGER NOT NULL DEFAULT 0 CHECK (created IN (0,1))"),
        ("runs", "conversation", "INTEGER"),
        ("runs", "new_agent", "TEXT"),
        ("deliveries", "receipt", "TEXT"),
        ("lead_messages", "receipt", "TEXT"),
        ("thread_messages", "receipt", "TEXT"),
        ("deliveries", "given", "TEXT"),
        ("deliveries", "first", "INTEGER"),
        ("lead_messages", "given", "TEXT"),
        ("thread_messages", "given", "TEXT"),
        (
            "deletions",
            "conversations",
            "TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(conversations))",
        ),
        ("runs", "conversation_in", "TEXT CHECK (conversation_in IS NULL OR (conversation_in <> phase AND conversation IS NOT NULL AND conversation > 0))"),
        (
            "runs",
            "read_step",
            "INTEGER NOT NULL DEFAULT 0 CHECK (read_step IN (0, 1))",
        ),
        // A task from before keeps an agent for each of its steps.
        ("phases", "part_of", "TEXT"),
        (
            "phases",
            "shares_agent",
            "INTEGER NOT NULL DEFAULT 0
                CHECK (shares_agent = 0 OR (shares_agent = 1 AND part_of IS NOT NULL AND review = 0))",
        ),
        // Nobody designed in a task from before, and none of its steps becomes one that does.
        (
            "phases",
            "designs",
            "INTEGER NOT NULL DEFAULT 0
                CHECK (designs = 0 OR (designs = 1 AND read_only = 1 AND part_of IS NOT NULL))",
        ),
        ("phases", "rollout", "TEXT"),
        ("beforehand_phases", "review_rounds", "INTEGER NOT NULL DEFAULT 0 CHECK (review_rounds >= 0)"),
        ("results", "finished_review", "INTEGER NOT NULL DEFAULT 0"),
        ("phases", "parallel", "INTEGER NOT NULL DEFAULT 0
            CHECK (parallel = 0 OR (parallel = 1 AND review = 1 AND read_only = 1 AND designs = 0 AND part_of IS NOT NULL))"),
        ("rollouts", "found", "TEXT"),
        ("tasks", "number", "INTEGER"),
        ("artifacts", "source_at", "INTEGER"),
        ("artifacts", "older_since", "INTEGER"),
        ("artifacts", "older_held", "INTEGER NOT NULL DEFAULT 0"),
        ("still_resting", "uncertain_through", "INTEGER"),
        (
            "artifact_actions",
            "kept",
            "INTEGER NOT NULL DEFAULT 0 CHECK (kept IN (0, 1))",
        ),
        ("artifact_actions", "does", "TEXT CHECK (json_valid(does))"),
        ("artifact_actions","only_link","INTEGER NOT NULL DEFAULT 0 CHECK (only_link IN (0,1))"),
        ("artifact_actions","merge_send","TEXT CHECK (merge_send IN ('waiting','sent','stopped'))"),
        ("artifact_actions","merge_grounds","TEXT CHECK (json_valid(merge_grounds))"),
        ("action_requests","previous_try","TEXT CHECK (json_valid(previous_try))"),
        (
            "beforehand_phases",
            "rested",
            "INTEGER NOT NULL DEFAULT 0 CHECK (rested IN (0, 1))",
        ),
        ("rollouts", "next_turn", "INTEGER"),
        ("rollouts", "waited_for", "REAL"),
        ("rollouts", "missing_since", "TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(missing_since))"),
        ("interrupts", "turn", "INTEGER"),
        (
            "workers",
            "undone_after",
            "INTEGER CHECK (undone_after >= generation)",
        ),
        ("phases", "line", "TEXT"),
        ("sendings", "line", "TEXT"),
        ("create_wishes", "line", "TEXT"),
        // A task from before has one line, which no design named.
        ("phases", "place", "INTEGER CHECK (place > 0)"),
        ("review_referrals", "waiting", "TEXT CHECK (waiting IN ('tries','spent','not_set'))"),
        ("phases", "review_task", "TEXT CHECK (review_task IS NULL OR (project IS NULL AND task IS NULL AND rollout IS NULL AND read_only=1))"),
        ("lines", "name", "TEXT"),
        ("lines", "title", "TEXT"),
        ("lines", "stands_on", "TEXT"),
        ("lines", "out_by", "INTEGER"),
        ("sendings", "stands_on", "TEXT"),
        // Nobody looks at one again that ended, so what counted for it goes on counting.
        (
            "rollouts",
            "as_agreed",
            "INTEGER NOT NULL DEFAULT 1 CHECK (as_agreed IN (0, 1))",
        ),
        (
            "flag_ends",
            "readings",
            "TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(readings))",
        ),
        ("rollouts", "seen_look", "INTEGER"),
        ("rollouts", "expects", "TEXT"),
        ("rollouts", "required_lines", "TEXT CHECK (json_valid(required_lines) OR required_lines IS NULL)"),
        ("artifact_links", "deploy_after", "INTEGER NOT NULL DEFAULT 0"),
        ("flag_ends", "noes", "INTEGER NOT NULL DEFAULT 0"),
        ("flag_ends", "gone_look", "INTEGER"),
        ("flag_ends", "after_look", "INTEGER NOT NULL DEFAULT 0"),
    ];
    // Read each table once under the same write lock as the changes. Even data with today's
    // version can lack individual columns.
    let mut tables: BTreeSet<_> = additions.iter().map(|(table, _, _)| *table).collect();
    tables.extend(["lines", "finding_answers", "requests", "artifact_addresses"]);
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT t.value, c.name FROM json_each(?) t CROSS JOIN pragma_table_info(t.value) c",
    )
    .bind(values::json(&tables))
    .fetch_all(&mut *tx)
    .await?;
    let mut known = BTreeMap::<_, BTreeSet<_>>::new();
    for (table, column) in columns {
        known.entry(table).or_default().insert(column);
    }
    // Builds with drafts and designs already used higher numbers before they tracked a switch.
    let recover_switches = version < STEPPED
        || known
            .get("after_limits")
            .is_some_and(|columns| !columns.contains("continued"));
    let before_access = known
        .get("sendings")
        .is_some_and(|columns| !columns.contains("created"));
    let only_one_text = known
        .get("beforehand")
        .is_some_and(|columns| !columns.contains("checks_accept"));
    let before_scope = known
        .get("results")
        .is_some_and(|columns| !columns.contains("outside"));
    let older_actions = known
        .get("artifact_actions")
        .is_some_and(|columns| !columns.contains("settled_by"));
    for (table, column, is) in additions {
        // A table that is not there yet gets it with the schema.
        if let Some(there) = known.get_mut(table)
            && there.insert(column.to_owned())
        {
            let add = format!("ALTER TABLE {table} ADD COLUMN {column} {is}");
            tx.execute(&*add).await?;
            if (table, column) == ("artifact_actions", "read") {
                // A reading came after these long ago, so the next one says nothing about them.
                tx.execute(
                    "UPDATE artifact_actions SET read=1 WHERE state NOT IN ('asks','running')",
                )
                .await?;
            }
            if (table, column) == ("news_waits", "through") {
                // Earlier Hosts already marked incoming news. Count later arrivals even
                // when a request finishes without changing the reading.
                tx.execute("UPDATE news_waits SET through=(SELECT coalesce(max(seq),0) FROM events) WHERE ended IS NULL").await?;
            }
            if (table, column) == ("needs_person", "artifact") {
                // They take a hold for a setting of the whole space.
                for old in [
                    "DROP INDEX IF EXISTS needs_person_once",
                    "DROP TRIGGER IF EXISTS needs_person_insert",
                    "DROP TRIGGER IF EXISTS needs_person_update",
                ] {
                    tx.execute(old).await?;
                }
            }
            had_no_lines |= column == "line";
            if column == "place" {
                // Its words said nothing about a change that the design left out.
                tx.execute("DROP TRIGGER IF EXISTS nobody_works_on_what_is_off")
                    .await?;
            }
            if column == "given" {
                own_words::given_before(&mut tx, table).await?;
            }
            older_waits |= column == "paused_since_start";
            earlier_sign_ins |= (table, column) == ("runs", "sign_outs");
            never_said_where_undone |= (table, column) == ("workers", "undone_after");
            never_said_what_was_found |= (table, column) == ("artifacts", "newest_sent");
            if (table, column) == ("sendings", "merge") {
                // The repository told about each merge once, and that stayed.
                tx.execute(MERGES_SO_FAR).await?;
            }
            if (table, column) == ("threads_away", "until") {
                // A run that began after that can have failed without a word, and nobody would see it.
                tx.execute(
                    "DELETE FROM threads_away WHERE EXISTS (SELECT 1 FROM threads t
                        JOIN runs r ON r.space=t.space AND r.phase=t.phase
                        WHERE t.space=threads_away.space AND t.id=threads_away.id
                        AND r.started_at>threads_away.at)",
                )
                .await?;
            }
        }
    }
    // All of it at once, because data of another build can have some of this already.
    had_no_lines |= !known.contains_key("lines");
    if had_no_lines {
        first_lines::of_each_task(&mut tx, |table| known.contains_key(table)).await?;
    }
    let one_opening = known
        .get("still_resting")
        .is_some_and(|columns| !columns.contains("line"));
    if one_opening {
        tx.execute("ALTER TABLE still_resting RENAME TO waits_by_task")
            .await?;
    }
    if version < CREATING {
        // An action of an artifact type can have the name of the right to open something.
        tx.execute("DROP INDEX IF EXISTS one_action_rule").await?;
    }
    if version < REVIEWS {
        // Since then the start of the work can move, and a review starts at its own commit.
        tx.execute("DROP VIEW IF EXISTS phase_facts").await?;
    }
    if version < ROOMS {
        tx.execute("DROP VIEW IF EXISTS ran_on").await?;
    }
    if version < ARTIFACTS {
        rebuild::is_empty(&mut tx).await?;
        for old in [
            "DROP VIEW IF EXISTS phase_facts",
            "DROP VIEW IF EXISTS chosen_events",
            "DROP VIEW IF EXISTS new_commits",
            "DROP TABLE IF EXISTS actions",
            "DROP TABLE IF EXISTS grants",
            "DROP TABLE IF EXISTS heads",
            "DROP TABLE IF EXISTS subscriptions",
            "DROP TABLE IF EXISTS automatic_batches",
            "DROP TABLE IF EXISTS chosen_people",
            // It did not know that a wait also saves.
            "DROP TRIGGER IF EXISTS calls_save",
        ] {
            tx.execute(old).await?;
        }
    }
    let (old_actions, old_pictures): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type='table'
            AND name='artifact_actions' AND sql NOT LIKE '%''asked''%'),
            EXISTS (SELECT 1 FROM sqlite_master WHERE type='table'
            AND name='evidence_files' AND sql NOT LIKE '%AUTOINCREMENT%')",
    )
    .fetch_one(&mut *tx)
    .await?;
    let lacks = |table: &str, column: &str| {
        known
            .get(table)
            .is_some_and(|columns| !columns.contains(column))
    };
    rebuild::phases(&mut tx).await?;
    if old_actions {
        rebuild::actions(&mut tx).await?;
    }
    if lacks("requests", "place") {
        rebuild::requests(&mut tx).await?;
    }
    if lacks("beforehand", "designs") {
        rebuild::beforehand(&mut tx).await?;
    }
    if lacks("finding_answers", "result") {
        rebuild::finding_answers(&mut tx).await?;
    }
    if lacks("result_decisions", "beforehand") {
        rebuild::decisions(&mut tx).await?;
    }
    if old_pictures {
        rebuild::evidence_files(&mut tx).await?;
    }
    // It knew only questions about an approval. Now one can be about a brief.
    tx.execute("DROP TRIGGER IF EXISTS a_question_is_about_an_approval")
        .await?;
    // The view says whether it is the old one, because data can have this number from another build.
    let old = "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='phase_owners'
        AND sql NOT LIKE '%threads%')";
    if sqlx::query_scalar(old).fetch_one(&mut *tx).await? {
        tx.execute("DROP VIEW phase_owners").await?;
    }
    let old = "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='open_drafts'
        AND sql NOT LIKE '%given_drafts%')";
    if sqlx::query_scalar(old).fetch_one(&mut *tx).await? {
        tx.execute("DROP VIEW open_drafts").await?;
    }
    // Whatever build made these. One that is as the schema has it stays. An older one can be the beginning
    // of the one of now, so its end has to be the same too.
    let made: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT type, name, substr(sql,length('CREATE '||type)+2)||';' FROM sqlite_master
        WHERE type='view' AND name IN ('check_states','phase_owners','one_agent','parts_off','steps_off','step_yeses','phase_facts',
            'task_results','step_results','unfinished_reviews','accepted_tasks','left_out_now','link_phases','actions_for_owner','open_actions','action_attempts','same_changes',
            'artifacts_of_tasks')
        OR type='trigger' AND name IN ('draft_yes_sent_back','draft_yes_brought_back','access_done','merge_yes_reopened')",
    )
    .fetch_all(&mut *tx)
    .await?;
    for (what, name, made) in made {
        if !include_str!("schema.sql").contains(&made) {
            tx.execute(&*format!("DROP {what} {name}")).await?;
        }
    }
    let old = "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='drafts_insert'
        AND sql NOT LIKE '%sending_results%')";
    if sqlx::query_scalar(old).fetch_one(&mut *tx).await? {
        tx.execute("DROP TRIGGER drafts_insert").await?;
    }
    let no_addresses = !known.contains_key("artifact_addresses");
    // Asked by the table and not by the version, so the number of this change can be any.
    let knows_ends =
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type='table' AND name='flag_ends')";
    let knows_ends: bool = sqlx::query_scalar(knows_ends).fetch_one(&mut *tx).await?;
    // Also for this version. One from before there were numbers can have used the data since.
    tx.execute(sqlx::raw_sql(include_str!("schema.sql")))
        .await?;
    tx.execute(sqlx::raw_sql(include_str!("host.sql"))).await?;
    if before_access {
        artifact_access::upgrade(&mut tx).await?;
    }
    if only_one_text {
        lead_accepts::before_both_texts(&mut tx).await?;
    }
    if !knows_ends {
        flag_ends::from_before(&mut tx).await?;
        rollouts::restore_expectations(&mut tx).await?;
    }
    if older_actions {
        // An older Host allowed a plain tap after a refused retry. Touch only
        // matching questions: even an unchanged row reports a change.
        tx.execute(
            "WITH settled AS MATERIALIZED (
                SELECT x.space, x.id, (SELECT y.id FROM action_attempts y
                    WHERE y.space=x.space AND y.artifact=x.artifact AND y.action=x.action
                        AND y.input=x.input AND y.went_through
                        AND (y.attempted,y.turn) > (x.attempted,x.turn)
                    ORDER BY y.attempted,y.turn LIMIT 1) AS later
                FROM action_attempts x WHERE x.state='unsure')
            UPDATE artifact_actions AS a SET settled_by=s.later FROM settled s
            WHERE s.later IS NOT NULL AND a.space=s.space AND a.id=s.id",
        )
        .await?;
    }
    if no_addresses {
        holds::addresses_so_far(&mut tx).await?;
    }
    // What was opened as a draft before Orchard kept that.
    tx.execute(
        "UPDATE artifacts SET was_draft=1 WHERE was_draft=0 AND (space,id) IN
            (SELECT space, id FROM artifacts_sent_as_drafts)",
    )
    .await?;
    if never_said_what_was_found {
        // One that did not get to the end can have been read before its last try.
        tx.execute(
            "UPDATE artifacts SET newest_sent=(SELECT s.id FROM sendings s WHERE s.space=artifacts.space
                AND s.commit_id=artifacts.version AND s.state='opened' ORDER BY s.rowid DESC LIMIT 1)",
        )
        .await?;
    }
    if recover_switches {
        limits::ask_if_stepped(&mut tx).await?;
    }
    limits::expire(&mut tx).await?;
    identities::fill(&mut tx).await?;
    if had_no_lines {
        rebuild::lines(&mut tx).await?;
    }
    if one_opening {
        tx.execute(
            "INSERT INTO still_resting(space,task,artifact,at,initiative,stands,result,sending,
                opened,rules,uncertain_through,seen,asked,line)
            SELECT space,task,artifact,at,initiative,stands,result,sending,opened,rules,
                uncertain_through,seen,asked,iif(artifact='', task||'-1', '') FROM waits_by_task",
        )
        .await?;
        tx.execute("DROP TABLE waits_by_task").await?;
    }
    if older_waits {
        // Older Hosts refreshed started_at while waiting. No time proves whether the tap preceded
        // a pause, so a surviving wait in a project with a pause needs a fresh tap.
        tx.execute(
            "UPDATE workers SET paused_since_start=1 WHERE state='active' AND EXISTS (
                SELECT 1 FROM phases p JOIN pauses x USING(space,project)
                WHERE p.space=workers.space AND p.id=workers.phase)",
        )
        .await?;
    }
    if version < WITHOUT_PLUGINS {
        tx.execute("DROP VIEW IF EXISTS risks").await?;
        without_plugins::end_every_yes(&mut tx).await?;
    }
    if version < DESIGN_REVIEW {
        briefs::open_older_reviews(&mut tx).await?;
    }
    if before_scope {
        lead_accepts::before_scope(&mut tx).await?;
    }
    if never_said_where_undone {
        // Of several times only the last one is known. The oldest data had no phases before the schema.
        tx.execute(
            "UPDATE workers SET undone_after=p.redo_after FROM phases p
            WHERE p.space=workers.space AND p.id=workers.phase AND p.redo_after>=workers.generation",
        )
        .await?;
    }
    if version < 105 {
        // Apply the same settlement rule to grants from before approvals could end them.
        tx.execute(
            "UPDATE plans SET done=done WHERE (space,task) IN (
                SELECT l.space,l.task FROM artifact_links l JOIN link_access a
                ON a.space=l.space AND a.link=l.id WHERE a.active)",
        )
        .await?;
    }
    if earlier_sign_ins {
        // No earlier record proves continuity for a tool that did not name the person.
        tx.execute(
            "UPDATE beforehand_phases AS s SET unidentified=1 FROM beforehand b
            WHERE b.number=s.number AND b.ended IS NULL AND s.retired=0
            AND iif(s.agent IS NULL,b.signed_in,s.person) IS NULL",
        )
        .await?;
        tx.execute(
            "UPDATE limit_choices SET ended='person',sign_in_end='earlier' WHERE ended IS NULL
            AND (person IS NULL AND known_as IS NULL OR onto_person IS NULL AND onto_known_as IS NULL)",
        )
        .await?;
    }
    let number = format!("PRAGMA user_version = {VERSION}");
    tx.execute(&*number).await?;
    rebuild::step("upgraded");
    tx.commit().await?;
    rebuild::step("committed");
    own.close().await
}

/// Whether the database was only too busy, so the same may work later.
pub fn is_busy(error: &Error) -> bool {
    const BUSY: i32 = 5;
    match error {
        Error::PoolTimedOut => true,
        // The lowest byte says it, and the others say more about it.
        Error::Database(error) => (error.code())
            .and_then(|code| code.parse::<i32>().ok())
            .is_some_and(|code| code & 0xff == BUSY),
        _ => false,
    }
}

/// False closes the connection instead of returning it to the pool.
///
/// In sqlx 0.8.6 a caller cancelled just after `begin_with` takes the write lock leaves the
/// transaction open, and every later write then fails as locked. Remove this once
/// `whoever_goes_away_leaves_the_line_open` passes without it on a newer sqlx. A connection for
/// reading would go on showing that old moment.
async fn holds_no_lock(conn: &mut SqliteConnection) -> Result<bool> {
    // Lets an ordinary rollback that is already queued finish first.
    conn.ping().await?;
    Ok(!conn.is_in_transaction())
}

#[cfg(test)]
mod tests {
    use std::{pin::pin, sync::Mutex};

    use sqlx::ConnectOptions;

    use super::*;

    async fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("orchard.db")).await.unwrap();
        (dir, store)
    }

    #[tokio::test]
    async fn even_at_the_current_version_each_table_gets_its_own_missing_columns() -> Result<()> {
        let (dir, store) = store().await;
        sqlx::raw_sql(
            "ALTER TABLE runs DROP COLUMN asked_model;
             ALTER TABLE runs DROP COLUMN asked_effort;
             ALTER TABLE beforehand DROP COLUMN asked_effort;",
        )
        .execute(&store.1)
        .await?;
        store.close().await;
        let reopened = Store::open(&dir.path().join("orchard.db")).await?;
        for table in ["runs", "beforehand"] {
            let names: Vec<String> = sqlx::query_scalar(
                "SELECT name FROM pragma_table_info(?) WHERE name IN ('asked_model', 'asked_effort')
                 ORDER BY name",
            )
            .bind(table)
            .fetch_all(&reopened.0)
            .await?;
            assert_eq!(names, ["asked_effort", "asked_model"], "{table}");
        }
        Ok(())
    }

    /// Each opening of a store pays for these, and it paid for one per possible column before.
    #[tokio::test]
    async fn an_opening_asks_for_the_columns_of_all_tables_at_once() -> Result<()> {
        static ASKED: Mutex<Vec<String>> = Mutex::new(vec![]);
        struct Ours;
        impl log::Log for Ours {
            fn enabled(&self, of: &log::Metadata<'_>) -> bool {
                of.target() == "sqlx::query"
            }
            /// SQLx says each statement on the thread of its connection. Other tests have others.
            fn log(&self, said: &log::Record<'_>) {
                if self.enabled(said.metadata()) && std::thread::current().name() == Some("counted")
                {
                    ASKED.lock().unwrap().push(said.args().to_string());
                }
            }
            fn flush(&self) {}
        }
        log::set_logger(&Ours).unwrap();
        log::set_max_level(log::LevelFilter::Debug);

        let (dir, store) = store().await;
        store.close().await;
        let file = SqliteConnectOptions::new().filename(dir.path().join("orchard.db"));
        upgrade(&file.thread_name(|_| "counted".into())).await?;
        let asked = ASKED.lock().unwrap();
        // 12 when this was written, and more than 90 with a question for each column.
        assert!(
            (1..20).contains(&asked.len()),
            "{}: {asked:#?}",
            asked.len()
        );
        // Data that this very build made has nothing old in it.
        let again = asked.iter().find(|one| one.contains("DROP VIEW"));
        assert_eq!(again, None);
        Ok(())
    }

    /// Whoever uses the wrong connection for a change hears it at once, and not on a busy day.
    #[tokio::test]
    async fn the_connections_for_reading_refuse_to_write() {
        let (_dir, store) = store().await;
        let change = "INSERT INTO changes(space) VALUES ('here')";
        let refused = sqlx::query(change).execute(&store.0).await.unwrap_err();
        assert!(refused.to_string().contains("readonly"), "{refused}");
        assert!(!is_busy(&refused));
        sqlx::query(change).execute(&store.1).await.unwrap();
    }

    /// Either one starts the look that can take a whole core for ever, see [`Store::open`].
    #[tokio::test]
    async fn no_connection_has_a_limit_of_age() {
        let (_dir, store) = store().await;
        for pool in [&store.0, &store.1] {
            let options = pool.options();
            let limits = (options.get_idle_timeout(), options.get_max_lifetime());
            assert_eq!(limits, (None, None));
        }
    }

    #[tokio::test]
    async fn a_moment_of_somebody_else_is_written_like_all_others() {
        let (_dir, store) = store().await;
        let at = store.moment(1_798_162_942).await.unwrap();
        assert_eq!(at.as_deref(), Some("2026-12-25T01:42:22Z"));
        assert_eq!(store.moment(i64::MAX).await.unwrap(), None);
    }

    /// One writer without a break kept the others out until they gave up, after 5 seconds.
    #[tokio::test]
    async fn changes_are_written_in_the_order_they_came() {
        let (_dir, store) = store().await;
        let slow = store.write().await.unwrap();
        let store = std::sync::Arc::new(store);
        let (say, mut said) = tokio::sync::mpsc::unbounded_channel();
        for n in 0..20 {
            let (theirs, say) = (store.clone(), say.clone());
            let mut change = Box::pin(async move {
                let change = theirs.write().await;
                say.send((n, change.is_ok())).unwrap();
            });
            // From here on it stands in line.
            assert!(poll_once(&mut change).await.is_none());
            tokio::spawn(change);
        }
        tokio::time::sleep(Duration::from_secs(6)).await;
        drop(slow);
        for n in 0..20 {
            assert_eq!(said.recv().await, Some((n, true)));
        }
    }

    async fn poll_once<T>(work: &mut (impl Future<Output = T> + Unpin)) -> Option<T> {
        std::future::poll_fn(|cx| match std::pin::Pin::new(&mut *work).poll(cx) {
            std::task::Poll::Ready(done) => std::task::Poll::Ready(Some(done)),
            std::task::Poll::Pending => std::task::Poll::Ready(None),
        })
        .await
    }

    /// A request makes several changes. If each could wait for long, whoever asked would be gone.
    #[tokio::test]
    async fn the_changes_of_one_request_share_their_time() {
        let (_dir, store) = store().await;
        let (limit, began) = (Duration::from_secs(1), Instant::now());
        let slow = store.write().await.unwrap();
        within(limit, async {
            let first = async {
                sleep(limit * 3 / 5).await;
                drop(slow);
            };
            let (change, ()) = tokio::join!(store.write(), first);
            let _slow_too = change.unwrap();
            assert!(is_busy(&store.write().await.unwrap_err()));
        })
        .await;
        assert!((limit..limit * 3 / 2).contains(&began.elapsed()));
    }

    /// A request that waits when the Host stops hears that. How a run ended is still recorded.
    #[tokio::test]
    async fn only_requests_stop_waiting_once_the_host_stops() {
        let (_dir, store) = store().await;
        let slow = store.write().await.unwrap();
        let mut request = pin!(within(IN_LINE, store.write()));
        let mut own = pin!(store.write());
        assert!(poll_once(&mut request).await.is_none());
        assert!(poll_once(&mut own).await.is_none());
        store.hurry();
        assert!(is_busy(&request.await.unwrap_err()));
        assert!(poll_once(&mut own).await.is_none());
        drop(slow);
        drop(own.await.unwrap());
        // One that finds the line free still gets its turn.
        within(IN_LINE, store.write()).await.unwrap();
    }

    /// Another program that writes to the same file for long.
    #[tokio::test]
    async fn a_busy_database_is_told_from_a_broken_one() {
        let (dir, store) = store().await;
        let mut other = SqliteConnectOptions::new()
            .filename(dir.path().join("orchard.db"))
            .busy_timeout(Duration::ZERO)
            .connect()
            .await
            .unwrap();
        let _mine = store.write().await.unwrap();
        let refused = sqlx::query("BEGIN IMMEDIATE").execute(&mut other).await;
        assert!(is_busy(&refused.unwrap_err()));
        let wrong = sqlx::query("SELECT nothing").execute(&mut other).await;
        assert!(!is_busy(&wrong.unwrap_err()));
    }

    /// A caller can go away while it waits in line, while it writes and while that ends. If the one
    /// connection did not come back, nobody could write any more.
    #[tokio::test(flavor = "multi_thread")]
    async fn whoever_goes_away_leaves_the_line_open() {
        let (_dir, store) = store().await;
        let store = std::sync::Arc::new(store);
        let change = "INSERT INTO changes(space,project) VALUES ('here',hex(randomblob(8)))";
        for round in 0..200_u64 {
            let callers: Vec<_> = (0..4)
                .map(|n| {
                    let store = store.clone();
                    tokio::spawn(async move {
                        drop(store.0.begin().await.unwrap());
                        let mut tx = store.write().await.unwrap();
                        sqlx::query(change).execute(&mut *tx).await.unwrap();
                        if n % 2 == 0 {
                            tx.commit().await.unwrap();
                        } else {
                            tx.rollback().await.unwrap();
                        }
                    })
                })
                .collect();
            for caller in &callers {
                tokio::time::sleep(Duration::from_micros(round * 7)).await;
                caller.abort();
            }
            let next = tokio::time::timeout(Duration::from_secs(30), store.write());
            let mut next = next.await.expect("the line is stuck").unwrap();
            sqlx::query(change).execute(&mut *next).await.unwrap();
            next.commit().await.unwrap();
            // Everybody who reads sees what was just written.
            let count = "SELECT count(*) FROM changes";
            let written: i64 = sqlx::query_scalar(count).fetch_one(&store.1).await.unwrap();
            for _ in 0..3 {
                let seen: i64 = sqlx::query_scalar(count).fetch_one(&store.0).await.unwrap();
                assert_eq!(seen, written);
            }
            for caller in callers {
                if let Err(why) = caller.await {
                    assert!(why.is_cancelled(), "{why}");
                }
            }
        }
    }
}
