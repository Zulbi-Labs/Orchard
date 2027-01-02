//! What the Host shows. Each read is one moment and a fixed number of queries.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use orchard_core::{
    AccountKind, Budget, Disposition, RoutePolicy, RunFor,
    delivery::NOTE,
    document::{Edit, compare},
    handoff::{Asker, Blocked, Fenced, may_replace},
    lead::{LastRun, Skip},
    phase::{Status, status},
    point::{Point, Stage},
    priority::{Ranked, Sorted},
    question::{Kind, State},
    request_checks::Stands,
    review::{Scope, Word},
    same_agent::Agent as NextAgent,
};
use serde::Deserialize;
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Named, PluginRun, Steered, Store, archives,
    board::{Board, ChangeLine, Look, PlanView},
    briefs,
    checks::{CheckState, ProjectCheck},
    checks_accept::looks_first,
    conversations::{self, SameAgent, could_go_on},
    findings::{self, ChangeReview, FindingAnswer},
    home::{self, Priorities, Step},
    identities::{self, Identity},
    initiatives::{asking, members},
    interrupts::{EditsTo, InterruptView, interrupt},
    lead_accepts,
    leads::Lead,
    left_out::{LeftOut, Rest, left_out, rest},
    limits::{AfterLimitView, LimitChoiceView, choices, view, views},
    optional::{self, OffStep, OptionalView},
    own_words::{DECIDED, Fate, note_fate, place},
    pauses::{self, For, PauseView},
    plugins::steered,
    projects::{Agent, budget_named, kind_named},
    request_checks,
    requests::{Receipt, Wording, kind_of},
    results::{CheckShown, FileShown, Finding},
    reviews::{ReviewView, review},
    runs::{Ending, LogKind, Process, SetAside},
    sendings::{SendingView, sending},
    threads::{CameFrom, came_from},
    tries::{self, TriesView},
    values::{FACTS, PhaseFacts, from_json, is_for, json},
    workers::{Asks, Worker},
};

/// The models of the run `r`, as JSON. NULL if none was named and Orchard looked after it itself.
macro_rules! models {
    () => {
        "(SELECT CASE WHEN count(*) > 0 OR EXISTS (SELECT 1 FROM plugin_runs o
                WHERE o.space=r.space AND o.phase=r.phase AND o.generation=r.generation)
            THEN json_group_array(json_array(model,answered)) END FROM (SELECT * FROM run_models m
            WHERE m.space=r.space AND m.phase=r.phase AND m.generation=r.generation ORDER BY m.rowid))
        AS models"
    };
}
pub(crate) use models;

/// Whether the next one can follow the run `r` of the worker `w`: nothing of it is left, and its
/// edits are kept.
macro_rules! settled {
    () => {
        "w.stopped=1 AND (r.aside_files IS NOT NULL OR (SELECT o.let_go=0 FROM ran_on o
            WHERE o.space=r.space AND o.phase=r.phase AND o.generation=r.generation))"
    };
}
pub(crate) use settled;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
    pub budget: Budget,
    /// The owner lets it start by itself where policy allows that.
    pub balanced: bool,
    /// `None` for every other account.
    pub by_use: Option<PaidByUse>,
    /// The plugin that started its agents. Nothing starts there any more, and `kind` only says whose
    /// rules held for who paid.
    pub plugin: Option<String>,
    pub limit: Option<AtLimit>,
    /// What the owner chose for its limit last. `None` if they never did.
    pub at_limit: Option<LimitChoiceView>,
    /// The percent of its limit that the owner keeps, see [`orchard_core::limit::rest`].
    pub keeps: Option<u8>,
}

/// What the owner is waiting for, in Unix seconds. Recovery can come before the reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskAfterLimit {
    At(i64),
    Over,
}

#[derive(Default)]
pub struct LimitWaits {
    pub by_account: BTreeMap<String, Vec<LimitWait>>,
    /// Phase, task and replacement account that waits for sign-in instead of the old reset.
    pub sign_ins: BTreeMap<String, (String, String)>,
    asks: BTreeMap<String, (i64, AskAfterLimit)>,
    starts: BTreeMap<String, (i64, String)>,
}

impl LimitWaits {
    /// The account whose limit holds this approved start, while it still follows this worker.
    pub fn held_start(&self, phase: &PhaseSummary) -> Option<&str> {
        let (follows, account) = self.starts.get(&phase.id)?;
        (*follows == phase.run.as_ref().map_or(0, |run| run.generation)).then_some(account)
    }

    /// An answer read for an earlier worker never describes its replacement.
    pub fn ask(&self, phase: &PhaseSummary) -> Option<AskAfterLimit> {
        let (generation, ask) = self.asks.get(&phase.id)?;
        (*generation == phase.run.as_ref()?.generation).then_some(*ask)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reserve {
    pub left: Option<u8>,
    pub keeps: u8,
    pub resets: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaitingFor {
    Until(i64),
    Reserve(Reserve),
}

/// A current wait, independent of whether the tool can name its window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitWait {
    pub task: String,
    pub phase: String,
    pub title: String,
    pub step: String,
    pub model: Option<String>,
    pub why: WaitingFor,
}

/// A new hit can move a known reset later. A guess cannot make a promise, and a
/// successful run on this model can release it before the reported reset.
fn ask_after_limit(
    row: &SqliteRow,
    choice: Option<&AfterLimitView>,
    hit: Option<&AtLimit>,
    now: i64,
) -> Result<Option<AskAfterLimit>> {
    let reset: i64 = row.try_get("limited_until")?;
    if !(1..=253_402_300_799).contains(&reset) {
        return Ok(None);
    }
    let default = choice.is_none_or(|one| {
        one.needs.is_some() && one.step == orchard_core::limit::Step::Reset
            || matches!(
                one.next,
                crate::NextAfterLimit::Asks(crate::WhyAsks::Over(_))
            )
    });
    let Some(hit) = hit else {
        let ended: Option<i64> = row.try_get("ended")?;
        return Ok(ended
            .is_some_and(|at| at < reset)
            .then_some(AskAfterLimit::Over));
    };
    let at = if hit.guessed { reset } else { hit.until_at };
    Ok((default && at > now).then_some(AskAfterLimit::At(at)))
}

/// What a tap on such an account rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaidByUse {
    /// Another one as soon as any setting of the account is another.
    pub mark: String,
    /// Goes up whenever the owner's choice or the mark changes.
    pub number: i64,
}

/// A run ended at the account's usage limit, and nothing says that this is over: not the time, and
/// no later run that got anywhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtLimit {
    /// What was said about that run.
    pub said: String,
    /// When the limit resets.
    pub until: String,
    /// The same in Unix seconds.
    pub until_at: i64,
    /// Nobody said when, so it counts for an hour after that run.
    pub guessed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectView {
    pub usage: crate::ProjectUsage,
    pub id: String,
    pub name: String,
    pub identity: Identity,
    /// The keys that it had before, oldest first.
    pub earlier_keys: Vec<String>,
    pub repo: String,
    /// The repository the owner connected. Not used if the folder leads to another one now.
    pub git: String,
    pub base: String,
    /// Where its work goes outside of this computer.
    pub upstream: Option<UpstreamView>,
    pub checks: Vec<ProjectCheck>,
    /// The names of those that never passed or failed for any task, as they are now.
    pub unseen: Vec<String>,
    pub how_to_try: Option<HowToTry>,
    /// From the newest result with one that nobody sent back. Only if the owner did not say how.
    pub proposed_to_try: Option<ProposedToTry>,
    /// Tasks under way that keep the checks from before the owner changed them, oldest first.
    pub older: Vec<OlderChecks>,
    /// Tasks with a phase that is not done, without those that were dropped.
    pub open_tasks: i64,
    pub lead: Option<LeadView>,
    /// See [`Store::choose_agent`].
    pub agent: Option<Agent>,
    pub pause: PauseView,
    pub ranked: Ranked,
}

/// How the owner tries a result of a project themselves. Never a check, and no evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HowToTry {
    /// Program and arguments. Never a shell string.
    pub command: Vec<String>,
    /// The address to open there, from its first slash.
    pub opens: String,
    /// The owner's line beside it, such as what it does not show. Empty if there is none.
    pub note: String,
}

impl HowToTry {
    pub(crate) fn kept(&self) -> String {
        json(&(&self.command, &self.opens, &self.note))
    }

    fn read(kept: &str) -> Result<Self> {
        let (command, opens, note) = from_json(kept)?;
        Ok(Self {
            command,
            opens,
            note,
        })
    }
}

/// What the worker of a result says about trying it. It counts for nothing until the owner takes it over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedToTry {
    pub how: HowToTry,
    pub task: String,
    pub title: String,
}

/// GitHub's own program. No artifact type has this name, because each has a slash in it.
pub const GH: &str = "gh";

/// A branch on GitHub, or on a GitHub of a company.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpstreamView {
    pub host: String,
    /// The owner and the name, such as `tide/timer`.
    pub repository: String,
    pub branch: String,
    /// Who opens its pull requests, if the owner chose that: the name of an artifact type, or [`GH`].
    pub opens: Option<String>,
}

/// The checks that count for a task while the project has others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OlderChecks {
    pub task: String,
    pub title: String,
    pub checks: Vec<ProjectCheck>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeadStatus {
    Idle,
    Working,
    /// Its last run did not end normally. It runs again only when the owner asks it.
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeadView {
    /// Use it for the log and the latest save, which holds its notes.
    pub phase: String,
    pub account: String,
    pub starts_itself: bool,
    pub sign_in_notice: Option<&'static str>,
    pub asks: Asks,
    pub status: LeadStatus,
    /// The last run is over or cut off and not settled, so no other one can start.
    pub is_ending: bool,
    pub run: Option<RunView>,
    /// The questions it has not handled, oldest first. A next run gets those that are left.
    pub waiting: Vec<MessageView>,
    /// Questions and results that it got since the owner last did something in the project.
    pub had: i64,
    /// Why a question would skip it now, as far as the store knows.
    pub skip: Option<Skip>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunView {
    pub generation: i64,
    pub account: String,
    /// As [`crate::ByItself::signed_in`], when the Host launched it.
    pub signed_in: Option<String>,
    /// The approval it worked from and the revision that approved, or 0 for a Lead.
    pub publication: i64,
    pub revision: i64,
    pub base: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub ending: Option<Ending>,
    pub detail: String,
    /// When a usage limit resets, in Unix seconds.
    pub limited_until: Option<i64>,
    pub set_aside: Option<SetAside>,
    /// Nothing of it is left and its edits are kept, so another one can follow.
    pub settled: bool,
    /// Orchard started it by itself, and not the owner: a Lead, or a phase that the owner approved
    /// beforehand.
    pub automatic: bool,
    /// It could reach outside with logins of its own.
    pub own_logins: bool,
    /// What the owner chose for it, and not what answered.
    pub asks: Asks,
    /// What the tool or the plugin named, in that order. Nothing if Orchard looked after the run
    /// itself and the tool named none.
    pub models: Option<Vec<Named>>,
    /// Whether the same agent goes on. `None` if nobody decided that, as for a Lead.
    pub agent: Option<NextAgent>,
    /// The owner interrupted it, and no other run began with that.
    pub interrupt: Option<InterruptView>,
    /// Who gets what it had set aside. `None` if nobody does.
    pub edits_to: Option<EditsTo>,
}

/// The name of a phase, and what was chosen for it on an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenBefore {
    pub phase: String,
    pub account: String,
    pub asks: Asks,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultView {
    pub id: String,
    /// The run that proposed it.
    pub generation: i64,
    pub commit: String,
    pub publication: i64,
    pub revision: i64,
    pub summary: String,
    pub gaps: Vec<String>,
    /// How it ended if it is a review.
    pub review: Option<Word>,
    /// What it says about the approved design if it is the review of a change of this task.
    pub scope: Option<Scope>,
    /// What any review of exactly this commit under this approval says is outside of it, oldest first.
    pub outside: Vec<Outside>,
    /// The heaviest first.
    pub findings: Vec<Finding>,
    pub at: String,
    /// `None` if nobody wrote to its agents beside Orchard, and if no plugin ran any of them.
    pub steered: Option<Steered>,
    /// Present if the owner lets the Lead accept such results and Orchard looked at this one.
    pub offer: Option<Offer>,
    /// Present if the owner lets the checks accept such results and Orchard looked at this one.
    pub looked: Option<CheckLook>,
    pub decision: Option<Decision>,
}

/// What Orchard saw when it looked whether the checks may accept a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckLook {
    pub incomplete: bool,
    pub uncertain: bool,
    /// Why the owner has it, or `None` if it was accepted.
    pub because: Option<String>,
    /// The tests and scripts that the change touches, so a check can say something else by it.
    pub tests: Vec<String>,
}

/// The parts of a change that are outside the approved design, in the words of one review. It holds also
/// after that review went back or another one took its place, because a no is stronger than a later yes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outside {
    pub result: String,
    pub phase: String,
    /// The run of that phase which said it.
    pub generation: i64,
    pub parts: Vec<String>,
}

/// Who has a result that the owner lets the Lead accept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// It waits for the Lead's answer. The owner may still decide it.
    pub with_lead: bool,
    /// Why the owner has it. Empty also if they took the setting back.
    pub because: String,
    /// What the Lead wrote when it handed it up.
    pub note: String,
    /// What it would ask the worker to change. The owner has not sent it.
    pub repair: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub receipt: Option<String>,
    pub accepted: bool,
    pub by: String,
    pub at: String,
    pub note: String,
    /// The Lead's own reason, if it accepted this by the owner's setting. `by` is then the account
    /// that it worked on.
    pub lead_said: Option<String>,
    /// Nobody decided it: every check had passed, and a yes of the owner allows that. `by` is then
    /// `orchard`.
    pub by_checks: bool,
    /// If those of the pull request counted too, the names of those that did not run. Empty if there
    /// were none at all.
    pub not_run: Option<String>,
    /// It was accepted although not every check had passed.
    pub despite_checks: bool,
    /// What it rested on. `None` for one from before Orchard kept that.
    pub rested_on: Option<RestedOn>,
}

/// As it was when somebody decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestedOn {
    /// The number of the setting that counted for the phase, see [`crate::InForce`].
    pub setting: Option<i64>,
    pub checks: Vec<CheckShown>,
    /// What the reviews of the same commit said, by the ID of each result, oldest first.
    pub reviews: Vec<(String, Word)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Publication {
    pub number: i64,
    pub revision: i64,
    pub by: String,
    pub at: String,
}

/// What a list of many tasks shows of each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskLine {
    pub id: String,
    /// Its short name, from the project's key of now, such as `RGW-14`.
    pub short_name: String,
    pub project: String,
    pub title: String,
    pub workflow: String,
    pub updated_at: String,
    /// The steps that are on, and those that are off.
    pub phases: Vec<PhaseLine>,
    pub off: Vec<OffStep>,
    /// See [`crate::PlanView::changes`].
    pub changes: Vec<ChangeLine>,
    pub stage: Stage,
    /// The other task and a sentence for each point that is not reached.
    pub waits: Vec<(String, Point, String)>,
    /// The tasks that it waited for and waits for no more, each once.
    pub followed: Vec<String>,
    pub waited_for_by: Vec<String>,
    /// Behind which its change ships.
    pub flag: Option<String>,
    pub initiative: Option<String>,
    pub ranked: Ranked,
    /// It reviews a commit of somebody else, so accepted is its end.
    pub only_reads: bool,
    /// The account of the newest run of the last phase that anybody worked on.
    pub agent: Option<String>,
    /// The owner archived its project. Nobody can change it now.
    pub archived: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhaseLine {
    pub id: String,
    /// See [`PhaseSummary::number`].
    pub number: u32,
    /// See [`PhaseSummary::line`].
    pub line: Option<String>,
    pub name: String,
    pub status: Status,
}

/// Enough for the Inbox, and a part of each single task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskSummary {
    pub id: String,
    pub missed_replies: BTreeMap<i64, String>,
    /// See [`TaskLine::short_name`].
    pub short_name: String,
    pub project: String,
    pub project_name: String,
    pub title: String,
    pub workflow: String,
    pub updated_at: String,
    /// The newest revision of the design, and when it came.
    pub revision: i64,
    pub revised_at: String,
    pub publication: Option<Publication>,
    /// Set if an agent designs in it before anything is built.
    pub designing: Option<Designing>,
    /// The steps that are on, and those that are off.
    pub phases: Vec<PhaseSummary>,
    pub off: Vec<OffStep>,
    /// Every question of the task, oldest first.
    pub requests: Vec<RequestView>,
    pub plan: PlanView,
    pub initiative: Option<String>,
    pub ranked: Ranked,
}

/// See [`Store::inbox`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxView {
    pub tasks: Vec<TaskSummary>,
    /// Those of archived projects. Nothing in them waits, but somebody can still get a flag there.
    pub put_away: Vec<TaskSummary>,
    /// The initiatives that ask whether they are complete.
    pub asking: Vec<AskingInitiative>,
    /// The projects that are paused now.
    pub paused: Vec<String>,
    /// Every project with its priority.
    pub projects: BTreeMap<String, Ranked>,
    /// What the worker of each phase said or did last.
    pub steps: BTreeMap<String, Step>,
    /// The questions that a Lead answered and the owner looked at.
    pub looked_at: BTreeSet<String>,
    /// What the owner chose to see first.
    pub sorted: Sorted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskingInitiative {
    pub id: String,
    pub project: String,
    pub ranked: Ranked,
    /// When its last task got done or was dropped, in Unix milliseconds.
    pub since: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhaseSummary {
    pub id: String,
    /// Its place among all steps of the workflow, from 1, also among those that are off.
    pub number: u32,
    pub name: String,
    /// It comes before the approval, see [`crate::NewPhase`].
    pub designs: bool,
    /// The change that it builds, see [`LineView::id`]. `None` if an agent designs in it.
    pub line: Option<String>,
    pub status: Status,
    /// When the oldest message came that waits for its next worker.
    pub told_at: Option<String>,
    /// Since when the last of that waits.
    pub told_last: Option<String>,
    /// The newest one.
    pub run: Option<RunView>,
    /// The newest one that a reopened phase did not undo.
    pub result: Option<ResultView>,
    pub tries: TriesView,
    /// Orchard looks at its result before the owner has to, because the checks may accept it.
    pub checks_first: bool,
    /// What the checks of the pull request come to for its result, if the yes of the owner counts them
    /// and nobody decided it.
    pub request_checks: Stands,
    /// A pass on this commit still needs another reading. It grants nothing yet.
    pub confirming_request_checks: bool,
    pub request_place_rest: Option<&'static str>,
    /// What follows after its newest run, if that ended at a limit for which the owner chose something.
    pub after_limit: Option<AfterLimitView>,
    pub repair_stop: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskView {
    pub checks_choice: Option<bool>,
    pub checks_under: Vec<String>,
    pub lead_may_accept: Option<Vec<String>>,
    pub summary: TaskSummary,
    pub outcome: String,
    /// The connected tool whose draft the owner made this task of, by the owner's name for it.
    pub drafted_by: Option<String>,
    /// The thread that the owner made this task of.
    pub came_from: Option<CameFrom>,
    /// The workflow as it was when the task was created.
    pub snapshot: String,
    pub revisions: Vec<Revision>,
    /// The text of the newest revision.
    pub text: String,
    /// The texts of the newest brief and of the newest design, if an agent designs in it.
    pub brief: Option<String>,
    pub design: Option<String>,
    /// The newest review of each version that has one, in the order of the versions.
    pub design_reviews: Vec<DesignReview>,
    /// The newest review of the change by each step that is one.
    pub change_reviews: Vec<ChangeReview>,
    /// What changed since the approved revision, if the newest one is not approved.
    pub edit: Option<Edit>,
    /// The open questions that the next approval closes.
    pub closes: Vec<String>,
    /// In the order of the summary's phases.
    pub phases: Vec<PhaseView>,
    /// Its changes, in the order in which they are built. Those that the design left out come last.
    pub lines: Vec<LineView>,
    /// The pull request of somebody else that it reviews.
    pub review: Option<ReviewView>,
    /// What its workflow leaves to the owner.
    pub optional: Vec<OptionalView>,
}

/// A change left out of the current design has no visible phases. Its accepted
/// result and commit still count if the next approval brings it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishedStep {
    pub id: String,
    pub commit: String,
}

/// One change of a task, with a pull request of its own. See decision 024.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineView {
    pub id: String,
    /// As the design calls it. `None` if no design names changes.
    pub name: Option<String>,
    pub title: Option<String>,
    /// The change whose accepted work it begins on, and that has to be merged before it, by its ID.
    pub stands_on: Option<String>,
    /// The design left it out, so nobody works on it.
    pub is_out: bool,
    pub is_merged: bool,
    /// The merge counts for order. The work itself can be open again.
    pub merge_settled: bool,
    /// The accepted result that would count if the owner leaves out the remaining steps.
    pub ending: Option<FinishedStep>,
    /// Its accepted result. `None` if the design left it out.
    pub result: Option<String>,
    /// What was sent to the place of the project.
    pub sending: Option<SendingView>,
    /// What the owner went on without, and what they could go on without now.
    pub left_out: Option<LeftOut>,
    pub rest: Option<Rest>,
}

impl LineView {
    /// A merge whose commit the Host needs for ancestry alone.
    pub fn foreign_merge(&self) -> Option<(&SendingView, i64)> {
        let one = self.sending.as_ref()?;
        match one.state {
            crate::SendingState::Opened {
                stood: crate::Stood::Merged,
                as_sent: false,
                number,
                ..
            } if self.merge_settled => Some((one, number)),
            _ => None,
        }
    }
}

/// A task as far as it is about one of its changes: only its steps are there, beside those that design.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneChange {
    pub line: LineView,
    /// The one that it stands on.
    pub below: Option<LineView>,
    /// Its accepted commit, also when the owner merged the branch without a pull request.
    pub below_commit: Option<String>,
    /// How many changes the design has.
    pub of: usize,
    view: TaskView,
}

impl std::ops::Deref for OneChange {
    type Target = TaskView;

    fn deref(&self) -> &TaskView {
        &self.view
    }
}

/// How far a task is with its design. See decision 022.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Designing {
    /// The revision of the newest brief.
    pub brief: i64,
    /// The owner's newest yes to a brief.
    pub accepted: Option<AcceptedBrief>,
    /// Oldest first.
    pub versions: Vec<DesignVersion>,
    /// The steps that only review a design.
    pub reviewers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptedBrief {
    pub number: i64,
    pub revision: i64,
    pub by: String,
    pub at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignVersion {
    pub revision: i64,
    pub by: String,
    pub at: String,
    /// The phase and the run whose agent wrote it. `None` if the owner did.
    pub wrote: Option<(String, i64)>,
    /// The yes to a brief that it was written for. The owner's own is for the newest one then.
    pub publication: i64,
    /// Every run that was to review exactly this one, with its phase, in order.
    pub reviews: Vec<(String, i64)>,
    /// One of them said what it found.
    pub reviewed: bool,
}

/// What the review of a design found, and what became of it since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesignReview {
    /// The version that it is about.
    pub revision: i64,
    /// The ID of its result.
    pub result: String,
    /// The account of the reviewer.
    pub by: String,
    pub at: String,
    pub word: Option<Word>,
    pub summary: String,
    /// What it could not check.
    pub gaps: Vec<String>,
    /// The heaviest first, each with what the agent that designs said last, and the version that it
    /// handed in with that. `None` is open.
    pub findings: Vec<(Finding, Option<(FindingAnswer, i64)>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub number: i64,
    pub author: String,
    pub at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhaseView {
    pub id: String,
    pub purpose: String,
    /// What must be shown before it counts as finished.
    pub proof: String,
    pub read_only: bool,
    /// It is the independent review.
    pub review: bool,
    /// See [`crate::NewPhase`].
    pub part_of: Option<String>,
    pub shares_agent: bool,
    pub designs: bool,
    /// Whose agent goes on here, if its tool can and nobody chooses another one. `None` also once the step is
    /// done.
    pub same_agent: Option<SameAgent>,
    pub skills: Vec<String>,
    /// Where the work that counts started. For a phase that did not start, where it will, if
    /// the phase before it decides that.
    pub base: Option<String>,
    /// When the work that counts took this base, in Unix milliseconds.
    pub base_since: Option<i64>,
    /// Why a new worker cannot start yet.
    pub blocked: Option<Blocked>,
    /// Newest first.
    pub runs: Vec<RunView>,
    pub save: Option<SaveView>,
    /// The project's checks on that save.
    pub checks: Vec<CheckView>,
    pub evidence: Vec<EvidenceView>,
    /// Why the owner returned the last result, with the delivery of that decision under this approval.
    pub returned: Option<(Returned, i64)>,
    /// What the current or next worker has not handled. What somebody said comes before the
    /// results of checks, each oldest first.
    pub waiting: Vec<MessageView>,
    /// What the owner or the Lead said since the last accepted result and a worker marked as
    /// handled, oldest first. An answer about an earlier approval is left out: it decides nothing.
    pub taken_up: Vec<MessageView>,
    /// It began, and now it waits for something in another task. It goes on.
    pub went_ahead: bool,
    /// The last newer commit of the base branch that came into the work that counts.
    pub joined: Option<JoinedView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedView {
    pub branch: String,
    pub commit: String,
    /// The work that it came into.
    pub work: String,
    /// The files that did not fit.
    pub conflicts: Vec<String>,
    /// Files whose work was taken out of the base branch again, and so out of this work too.
    pub taken_back: Vec<String>,
    /// A result was handed in since, so nobody has to look at it any more.
    pub settled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveView {
    pub number: i64,
    pub commit: String,
    pub note: String,
    pub at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckView {
    pub name: String,
    pub state: CheckState,
    /// How often it ran on this save.
    pub attempt: i64,
    pub output: String,
    /// It is this one that runs or ran last. False if another task has another command under this
    /// name on the same commit, and for what an accepted result keeps.
    pub counts: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceView {
    pub(crate) id: i64,
    pub claim: String,
    pub method: String,
    pub observed: String,
    /// See [`crate::NewEvidence`].
    pub point: Option<String>,
    pub chart: Option<String>,
    pub file: Option<FileView>,
    pub before: Option<FileView>,
    pub commit: String,
    /// It is about the current save.
    pub current: bool,
    /// The first result that was proposed with its save or a later one, and none from after a
    /// reopening that took this save back.
    pub result: Option<String>,
}

/// A file that evidence shows, by its number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileView {
    pub id: i64,
    pub file: FileShown,
}

impl FileView {
    fn from(row: &SqliteRow) -> Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            file: FileShown {
                name: row.try_get("name")?,
                format: row.try_get("type")?,
                hash: row.try_get("hash")?,
                size: row.try_get("size")?,
                width: row.try_get("width")?,
                height: row.try_get("height")?,
            },
        })
    }
}

/// What the owner did with the newest result of a phase. Their note says why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Returned {
    SentBack,
    /// They had accepted it.
    Reopened,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageView {
    pub receipt: Option<String>,
    /// The delivery's ID.
    pub id: i64,
    /// One of the kinds in `orchard_core::delivery`.
    pub kind: String,
    /// The question it answers, the check's name, the ID of a question for the Lead, or the
    /// result a decision note returns (formerly just "decided").
    pub about: String,
    pub text: String,
    /// What the chosen option means. Empty for anything but an answer with one.
    pub consequence: String,
    /// The commit that a check ran on. Empty for anything but a check's result.
    pub commit: String,
    /// The end of what that run printed, as long as no later run on that commit replaced it.
    pub output: String,
    /// A note from before the current approval, or handled before earlier work was reopened. Or the news of a yes that a newer one followed.
    pub outdated: bool,
    pub author: String,
    pub at: String,
    /// What became of a note of the owner. `None` for everything else.
    pub fate: Option<Fate>,
    /// The ID that it had before the owner gave it other words.
    pub first: Option<i64>,
    /// The agent at work got it.
    pub has_it: bool,
}

/// A question as its worker or the Lead put it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worded {
    /// Counts the wordings from 1. Not the question's version.
    pub number: i64,
    pub by_lead: bool,
    pub wording: Wording,
    /// The response ID of each option, in the same order.
    pub responses: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestView {
    pub id: String,
    pub project: String,
    pub task: String,
    pub phase: String,
    /// The run that asked.
    pub generation: i64,
    pub kind: Kind,
    pub state: State,
    /// Goes up when the wording changes or someone else has the question. Every action on it
    /// names this.
    pub version: i64,
    pub with_lead: bool,
    /// The Lead's words when it passed the question up.
    pub lead_note: Option<String>,
    /// Why the owner has it and not the Lead, in plain words.
    pub owner_because: Option<String>,
    pub blocking: bool,
    pub requested_scope: Option<String>,
    pub section: Option<String>,
    pub publication: i64,
    pub revision: i64,
    /// The worker's.
    pub account: String,
    pub asked_at: String,
    /// The newest wording. Its number is also how many there are.
    pub worded: Worded,
    /// The worker's own words, if the Lead reworded them.
    pub original: Option<Worded>,
    /// The owner's answer. It holds whatever the Lead said.
    pub decision: Option<Receipt>,
    /// The Lead's answer, also after the owner replaced it. It decides nothing.
    pub interpretation: Option<Receipt>,
    /// The approval that closed it. A closed question without one was about work that ended when
    /// an earlier phase was reopened.
    pub closed_by: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub n: i64,
    pub generation: i64,
    pub at: String,
    pub kind: LogKind,
    pub text: String,
    /// See [`crate::NewLine`].
    pub goes_on: bool,
    pub step: Option<String>,
    /// [`Store::whole_step`] has more than `step`.
    pub more: bool,
}

/// What a Host that restarted has to look into before anything else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repair {
    pub workers: Vec<Loose>,
    /// Checks that wait or were running on the current save of a phase, accepted or not.
    pub checks: Vec<LooseCheck>,
    /// The commit each phase's branch has to point at, by phase.
    pub branches: Vec<(String, String)>,
    /// Questions that were with a Lead for too long. See [`Store::hand_up_overdue`].
    pub overdue: Vec<String>,
    /// Projects whose Lead has questions it did not take yet. See [`Store::start_lead`].
    pub leads: Vec<String>,
}

/// A worker that holds its phase and is not accounted for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loose {
    pub worker: Worker,
    pub active: bool,
    pub stopped: bool,
    pub ended: bool,
    /// What Orchard's own guard started.
    pub process: Option<Process>,
    /// The plugin that was to start its agent. Never beside a process.
    pub plugin: Option<PluginRun>,
    /// The Host looked for edits after its last save.
    pub edits_kept: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LooseCheck {
    pub project: String,
    pub commit: String,
    pub name: String,
}

/// What changed since a cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    /// Pass it next time.
    pub cursor: i64,
    /// The cursor was missing or could not be placed, or something in the whole space changed,
    /// such as an account. Load everything.
    pub everything: bool,
    pub tasks: Vec<String>,
    pub projects: Vec<String>,
    pub threads: Vec<String>,
    pub artifacts: Vec<String>,
}

struct Hold {
    account: String,
    person: Option<String>,
    limit: AtLimit,
    shown: bool,
    free: Vec<Option<String>>,
}

pub(crate) struct Limits(Vec<Hold>);

impl Limits {
    // Without a confirmed identity any hold on the account may apply. Keep the query's priority order.
    fn on_plan<'a>(&'a self, id: &'a str, who: Option<&'a str>) -> impl Iterator<Item = &'a Hold> {
        self.0.iter().rev().filter(move |h| {
            h.account == id && (h.person.is_none() || who.is_none() || h.person.as_deref() == who)
        })
    }

    pub(crate) fn for_plan<'a>(&'a self, id: &'a str, who: Option<&'a str>) -> Option<&'a AtLimit> {
        self.on_plan(id, who).find(|h| h.shown).map(|h| &h.limit)
    }

    pub(crate) fn for_model<'a>(
        &'a self,
        id: &'a str,
        who: Option<&'a str>,
        model: Option<&str>,
    ) -> Option<&'a AtLimit> {
        self.on_plan(id, who)
            .find(|h| !h.free.iter().any(|m| m.as_deref() == model))
            .map(|h| &h.limit)
    }

    pub(crate) fn holds(&self, id: &str, who: Option<&str>, model: Option<&str>) -> bool {
        self.for_model(id, who, model).is_some()
    }
}

/// The accounts that are at their usage limit now. A time after the year 9999 has no name in
/// SQLite, so it counts like none. One counts for `more` seconds after its end.
pub(crate) async fn limits(
    from: impl sqlx::SqliteExecutor<'_>,
    space: &str,
    more: i64,
) -> Result<Limits> {
    type Row = (
        String,
        Option<String>,
        String,
        String,
        i64,
        bool,
        bool,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(concat!(
        crate::limits::recoveries!(),
        ", holds AS (SELECT h.*,
            -- A fallback keeps its own model hold even when an ordinary run clears the account display.
            EXISTS (SELECT value FROM json_each(iif(h.own,'[null]',h.hit_models))
                EXCEPT SELECT value FROM json_each(h.free))
            AND NOT (h.lighter AND json_array_length(h.hit_models)=1 AND EXISTS (SELECT 1 FROM worked w
                WHERE w.account=h.account AND w.person IS h.person AND NOT w.lighter
                AND w.started_at>h.ended_at AND (h.person IS NOT NULL OR h.account NOT IN plans))) AS shown
            FROM recovery h),
        timed AS (SELECT h.*,
            -- A new hit cancels earlier proof even when a known reset takes precedence over its guess.
            CASE WHEN guessed THEN (SELECT max(k.until_at) FROM holds k WHERE k.shown AND k.account=h.account
                AND k.person IS h.person AND NOT k.guessed AND k.until_at>unixepoch(h.ended_at)) END AS named
            FROM holds h)
        SELECT account, person, detail, strftime('%Y-%m-%dT%H:%M:%SZ',coalesce(named,until_at),'unixepoch'),
            coalesce(named,until_at), guessed AND named IS NULL,
            shown AND named IS NULL, free
        FROM timed WHERE unixepoch()-?2<min(until_at,coalesce(named,until_at))
        -- The last row counts: what a tool said before a guess, and of those the one that takes longest.
        ORDER BY guessed DESC, until_at, ended_at"
    ))
    .bind(space)
    .bind(more)
    .fetch_all(from)
    .await?;
    Ok(Limits(
        rows.into_iter()
            .map(
                |(account, person, said, until, until_at, guessed, shown, free)| {
                    let free = from_json(&free)?;
                    let limit = AtLimit {
                        said,
                        until,
                        until_at,
                        guessed,
                    };
                    Ok(Hold {
                        account,
                        person,
                        limit,
                        shown,
                        free,
                    })
                },
            )
            .collect::<Result<_>>()?,
    ))
}

pub(crate) async fn upstream(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<Option<UpstreamView>> {
    let row: Option<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT host,repository,branch,opens FROM upstreams WHERE space=? AND project=?",
    )
    .bind(space)
    .bind(project)
    .fetch_optional(tx)
    .await?;
    Ok(row.map(|(host, repository, branch, opens)| UpstreamView {
        host,
        repository,
        branch,
        opens,
    }))
}

pub(crate) async fn how_to_try(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<Option<HowToTry>> {
    let row: Option<(String, String, String)> =
        sqlx::query_as("SELECT command,opens,note FROM how_to_try WHERE space=? AND project=?")
            .bind(space)
            .bind(project)
            .fetch_optional(tx)
            .await?;
    let Some((command, opens, note)) = row else {
        return Ok(None);
    };
    let command = from_json(&command)?;
    Ok(Some(HowToTry {
        command,
        opens,
        note,
    }))
}

async fn proposed_to_try(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<Option<ProposedToTry>> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT r.how_to_try, t.id, t.title FROM results r
        JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN tasks t ON t.space=p.space AND t.id=p.task
        WHERE r.space=? AND p.project=? AND r.how_to_try IS NOT NULL
        AND r.superseded=0 AND r.decision IS NOT 'sent_back' ORDER BY r.rowid DESC LIMIT 1",
    )
    .bind(space)
    .bind(project)
    .fetch_optional(tx)
    .await?;
    row.map(|(how, task, title)| {
        let how = HowToTry::read(&how)?;
        Ok(ProposedToTry { how, task, title })
    })
    .transpose()
}

/// How many tasks of project `j` have a phase that is not done, without those that were dropped.
macro_rules! open_tasks {
    () => {
        "(SELECT count(DISTINCT f.task) FROM phase_facts f WHERE f.space=j.space
                AND f.project=j.id AND f.task IS NOT NULL AND f.accepted=0 AND f.left_out=0
                AND NOT EXISTS (SELECT 1
                    FROM drops d WHERE d.space=f.space AND d.task=f.task AND d.taken_up IS NULL))"
    };
}
pub(crate) use open_tasks;

impl Store {
    /// A file that some evidence shows.
    pub async fn evidence_file(&self, space: &str, file: i64) -> Result<Option<FileView>> {
        let row = sqlx::query("SELECT * FROM evidence_files WHERE space=? AND id=?")
            .bind(space)
            .bind(file)
            .fetch_optional(&self.0)
            .await?;
        row.as_ref().map(FileView::from).transpose()
    }

    /// Whether any evidence shows a file with these bytes.
    pub async fn shows_file(&self, hash: &str) -> Result<bool> {
        let found = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM evidence_files WHERE hash=?)");
        found.bind(hash).fetch_one(&self.0).await
    }

    /// What the owner chose last for the phases of a task: the newest run with a choice of its own,
    /// for each account, among all phases of the project with the same name.
    pub async fn chosen_before(&self, space: &str, task: &str) -> Result<Vec<ChosenBefore>> {
        let rows = sqlx::query(
            "SELECT name, account, asked_model, asked_effort FROM (
                SELECT p.name, r.account, r.asked_model, r.asked_effort, row_number() OVER (
                    PARTITION BY p.name, r.account ORDER BY r.started_at DESC, r.rowid DESC) AS n
                FROM runs r JOIN phases p ON p.space=r.space AND p.id=r.phase
                JOIN tasks t ON t.space=p.space AND t.id=?2
                WHERE p.space=?1 AND p.project=t.project AND p.task IS NOT NULL
                AND coalesce(r.asked_model, r.asked_effort) IS NOT NULL
                AND p.name IN (SELECT name FROM phases o WHERE o.space=?1 AND o.task=?2))
            WHERE n=1 ORDER BY name, account",
        )
        .bind(space)
        .bind(task)
        .fetch_all(&self.0)
        .await?;
        let chosen = rows.iter().map(|row| {
            Ok(ChosenBefore {
                phase: row.try_get("name")?,
                account: row.try_get("account")?,
                asks: Asks::from(row)?,
            })
        });
        chosen.collect()
    }

    pub async fn accounts(&self, space: &str) -> Result<Vec<AccountView>> {
        self.accounts_for(space, |_| None).await
    }

    /// Use the plan the tool reports now, even before its first run.
    pub async fn accounts_for(
        &self,
        space: &str,
        who: impl Fn(&str) -> Option<String>,
    ) -> Result<Vec<AccountView>> {
        let mut tx = self.0.begin().await?;
        let active = limits(&mut *tx, space, 0).await?;
        Self::account_views(&mut tx, space, who, &active).await
    }

    async fn account_views(
        tx: &mut SqliteConnection,
        space: &str,
        mut who: impl FnMut(&str) -> Option<String>,
        limits: &Limits,
    ) -> Result<Vec<AccountView>> {
        type Row = (
            String,
            String,
            String,
            String,
            bool,
            Option<String>,
            i64,
            Option<String>,
            Option<u8>,
        );
        let mut chosen = choices(tx, space).await?;
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id,name,kind,budget,balanced,by_use,choice,plugin,keeps FROM accounts a
            LEFT JOIN plugin_accounts p ON p.space=a.space AND p.account=a.id
            WHERE a.space=? ORDER BY id",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(
                |(id, name, kind, budget, balanced, by_use, number, plugin, keeps)| AccountView {
                    limit: limits.for_plan(&id, who(&id).as_deref()).cloned(),
                    at_limit: chosen.remove(&id),
                    id,
                    name,
                    kind: kind_named(&kind),
                    budget: budget_named(&budget),
                    balanced,
                    by_use: by_use.map(|mark| PaidByUse { mark, number }),
                    plugin,
                    keeps,
                },
            )
            .collect())
    }

    /// One snapshot for the task, its inbox row and the account. Only the Host knows the signed-in
    /// person and the latest reading that still counts for the reserve.
    pub async fn accounts_with_waits(
        &self,
        space: &str,
        who: impl Fn(&str) -> Option<String>,
        kept: impl Fn(&AccountView) -> Option<Reserve>,
    ) -> Result<(Vec<AccountView>, LimitWaits)> {
        let mut tx = self.0.begin().await?;
        let active = limits(&mut *tx, space, 0).await?;
        let mut people = BTreeMap::new();
        let accounts = Self::account_views(
            &mut tx,
            space,
            |id| {
                let person = who(id);
                people.insert(id.to_owned(), person.clone());
                person
            },
            &active,
        )
        .await?;
        let reserves: BTreeMap<_, _> = accounts
            .iter()
            .filter_map(|a| Some((a.id.as_str(), kept(a)?)))
            .collect();
        // An approval, answer or retry replaces the last run's wait, even after its reset
        // and even if the new start needs a person instead.
        let mut starts = BTreeMap::new();
        let mut pending = BTreeMap::new();
        {
            let mut add = |phase: String,
                           account: String,
                           person: Option<String>,
                           asks: Asks,
                           counts: bool| {
                // An approval names its own plan, even if another one is signed in now.
                let held = active.for_model(&account, person.as_deref(), asks.model.as_deref());
                let why = held.map(|h| WaitingFor::Until(h.until_at)).or_else(|| {
                    let reserve = reserves.get(account.as_str())?;
                    counts.then(|| WaitingFor::Reserve(reserve.clone()))
                });
                if let Some(why) = why {
                    pending.insert(phase, (account, asks.model, why));
                }
            };
            for one in crate::beforehand::ready(&mut tx, space, None, Some(&active)).await? {
                starts.insert(one.phase.clone(), one.follows);
                if one.needs.is_none() {
                    add(
                        one.phase,
                        one.account,
                        one.signed_in,
                        one.asks,
                        !one.answers,
                    );
                }
            }
            if !active.0.is_empty() || !reserves.is_empty() {
                for one in crate::artifact_links::news_for_limits(&mut tx, space, &active).await? {
                    if !starts.contains_key(&one.phase) {
                        add(one.phase, one.account, None, one.asks, true);
                    }
                }
            }
        }
        // Only a pending start or a latest run that hit a limit can wait. In particular, the
        // account page needs neither the results nor the history of the other tasks.
        let rows = sqlx::query(
            "WITH candidates AS (
                SELECT value AS phase FROM json_each(?2)
                UNION SELECT phase FROM runs r WHERE space=?1 AND limited_until IS NOT NULL
                    AND ending='failed' AND generation=(SELECT max(w.generation) FROM workers w
                        WHERE w.space=r.space AND w.phase=r.phase))
            SELECT t.id, t.title, p.id AS phase, p.name, r.account, r.asked_model, r.signed_in,
                r.generation, r.limited_until, unixepoch(r.ended_at) AS ended,
                (SELECT coalesce(s.agent, approval.account)
                    FROM beforehand_phases s JOIN beforehand approval USING(number)
                    WHERE approval.space=t.space AND approval.task=t.id
                    AND s.space=r.space AND s.phase=r.phase AND s.follows=r.generation
                    AND approval.ended IS NULL AND s.retired=0 AND s.request_stop IS NULL
                    AND s.unidentified<>0 AND coalesce(s.agent, approval.account)<>r.account
                    ORDER BY s.number DESC LIMIT 1) AS replacement,
                (SELECT h.project FROM held_tasks h WHERE h.space=t.space AND h.task=t.id) AS paused
            FROM candidates c JOIN phases p ON p.space=?1 AND p.id=c.phase
            JOIN tasks t ON t.space=p.space AND t.id=p.task
            JOIN plans b ON b.space=t.space AND b.task=t.id AND b.done IS NULL
            LEFT JOIN runs r ON r.space=p.space AND r.phase=p.id AND r.ending='failed'
                AND r.limited_until IS NOT NULL AND r.generation=(SELECT max(w.generation)
                    FROM workers w WHERE w.space=p.space AND w.phase=p.id)
            WHERE NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=t.space AND d.task=t.id AND d.taken_up IS NULL)
                AND NOT EXISTS (SELECT 1 FROM archived_projects a WHERE a.space=t.space AND a.project=t.project)
            ORDER BY t.rowid, p.position"
        ).bind(space).bind(json(&pending.keys().collect::<Vec<_>>())).fetch_all(&mut *tx).await?;
        // A pause keeps the time to ask, unless another start has already replaced that wait.
        let mut waits = LimitWaits::default();
        let mut paused = BTreeSet::new();
        for row in &rows {
            // A sign-in wait leaves the approval in force but removes it from the dispatch queue.
            if let Some(account) = row.try_get::<Option<String>, _>("replacement")? {
                let phase: String = row.try_get("phase")?;
                starts.insert(phase.clone(), row.try_get("generation")?);
                waits.sign_ins.insert(phase, (row.try_get("id")?, account));
            }
            if let Some(project) = row.try_get::<Option<&str>, _>("paused")? {
                paused.insert(project);
            }
        }
        for project in paused {
            for one in
                crate::beforehand::ready(&mut tx, space, Some(project), Some(&active)).await?
            {
                starts.insert(one.phase, one.follows);
            }
        }
        let mut hits = vec![];
        for row in &rows {
            if row.try_get::<Option<&str>, _>("account")?.is_some()
                && !starts.contains_key(row.try_get::<&str, _>("phase")?)
            {
                hits.push(row.try_get::<&str, _>("id")?);
            }
        }
        let mut after = if hits.is_empty() {
            BTreeMap::new()
        } else {
            views(&mut tx, space, None).await?
        };
        let now: i64 = sqlx::query_scalar("SELECT unixepoch()")
            .fetch_one(&mut *tx)
            .await?;
        let turns = turns(&mut tx, space, &hits, None).await?;
        let status: BTreeMap<_, _> = turns.into_iter().flat_map(|one| one.phases).collect();
        for row in &rows {
            let phase: String = row.try_get("phase")?;
            let waiting = if let Some((account, model, why)) = pending.remove(&phase) {
                if let Some(&follows) = starts.get(&phase)
                    && matches!(why, WaitingFor::Until(_))
                {
                    waits
                        .starts
                        .insert(phase.clone(), (follows, account.clone()));
                }
                Some((account, model, why))
            } else if starts.contains_key(&phase) {
                continue;
            } else if let Some(account) = row.try_get::<Option<String>, _>("account")? {
                if !matches!(status.get(&phase), Some(Status::Continue | Status::Stopped)) {
                    continue;
                }
                let choice = after.remove(&phase);
                if let Some(one) = choice.as_ref()
                    && let crate::NextAfterLimit::GoesOn(at) = one.next
                {
                    let why = if at > now {
                        Some(WaitingFor::Until(at))
                    } else {
                        reserves
                            .get(one.account.as_str())
                            .filter(|_| orchard_core::limit::counts_the_rest(one.step))
                            .cloned()
                            .map(WaitingFor::Reserve)
                    };
                    why.map(|why| (one.account.clone(), one.asks.model.clone(), why))
                } else {
                    let model: Option<String> = row.try_get("asked_model")?;
                    let person: Option<&str> = row.try_get("signed_in")?;
                    let current = people.get(&account).and_then(Option::as_deref);
                    if person.is_some() && current.is_some() && person != current {
                        continue;
                    }
                    let hit = active.for_model(&account, person, model.as_deref());
                    let Some(ask) = ask_after_limit(row, choice.as_ref(), hit, now)? else {
                        continue;
                    };
                    waits
                        .asks
                        .insert(phase.clone(), (row.try_get("generation")?, ask));
                    match ask {
                        AskAfterLimit::At(at) => Some((account, model, WaitingFor::Until(at))),
                        AskAfterLimit::Over => None,
                    }
                }
            } else {
                None
            };
            if let Some((account, model, why)) = waiting
                && row.try_get::<Option<&str>, _>("paused")?.is_none()
            {
                waits
                    .by_account
                    .entry(account)
                    .or_default()
                    .push(LimitWait {
                        task: row.try_get("id")?,
                        phase,
                        title: row.try_get("title")?,
                        step: row.try_get("name")?,
                        model,
                        why,
                    });
            }
        }
        Ok((accounts, waits))
    }

    /// Without the ones that the owner archived, see [`Store::archived_projects`].
    pub async fn projects(&self, space: &str) -> Result<Vec<ProjectView>> {
        let mut tx = self.0.begin().await?;
        let rows = sqlx::query(concat!(
            "SELECT j.*, ",
            open_tasks!(),
            " AS open_tasks FROM projects j WHERE j.space=?1
            AND j.id NOT IN (SELECT project FROM archived_projects WHERE space=?1) ORDER BY j.rowid"
        ))
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let priorities = Priorities::read(&mut tx, space).await?;
        let identities = identities::all(&mut tx, space).await?;
        let mut projects = Vec::new();
        for row in rows {
            let id: String = row.try_get("id")?;
            let lead = match row.try_get("lead_account")? {
                Some(account) => lead(&mut tx, space, &id, account).await?,
                None => None,
            };
            let older = older_checks(&mut tx, space, &id).await?;
            let (identity, earlier_keys) = identities::of(&identities, &id)?;
            let how_to_try = how_to_try(&mut tx, space, &id).await?;
            projects.push(ProjectView {
                usage: crate::project_limits::read(&mut tx, space, &id, true).await?,
                older,
                identity,
                earlier_keys,
                proposed_to_try: match how_to_try {
                    Some(_) => None,
                    None => proposed_to_try(&mut tx, space, &id).await?,
                },
                how_to_try,
                pause: pauses::read(&mut tx, space, &id).await?,
                unseen: unseen_checks(&mut tx, space, &id).await?,
                upstream: upstream(&mut tx, space, &id).await?,
                name: row.try_get("name")?,
                repo: row.try_get("repo")?,
                git: row.try_get("git")?,
                base: row.try_get("base")?,
                checks: from_json(row.try_get("checks")?)?,
                open_tasks: row.try_get("open_tasks")?,
                ranked: priorities.of_project(&id),
                lead,
                agent: Agent::from(&row)?,
                id,
            });
        }
        Ok(projects)
    }

    /// Every task of the space or of one project, newest change first. The page asks for this at each
    /// change, so it reads no run, result, question or design.
    pub async fn task_lines(&self, space: &str, project: Option<&str>) -> Result<Vec<TaskLine>> {
        lines(&mut *self.0.begin().await?, space, project).await
    }

    /// The workflow, as JSON, that each task keeps which is not over, and how many keep exactly this one. The
    /// texts are long, so only the pages of the workflows ask for them.
    pub async fn workflows_in_use(&self, space: &str) -> Result<Vec<(String, String, i64)>> {
        let mut tx = self.0.begin().await?;
        let tasks = lines(&mut tx, space, None).await?;
        let is_over = |task: &TaskLine| matches!(task.stage, Stage::Done | Stage::Dropped);
        let open = tasks.iter().filter(|task| !task.archived && !is_over(task));
        let open: Vec<_> = open.map(|task| &task.id).collect();
        sqlx::query_as(
            "SELECT project, snapshot, count(*) FROM tasks
                WHERE space=?1 AND id IN (SELECT value FROM json_each(?2)) GROUP BY project,snapshot",
        )
        .bind(space)
        .bind(json(&open))
        .fetch_all(&mut *tx)
        .await
    }

    /// Every task of the space, newest change first.
    pub async fn tasks(&self, space: &str) -> Result<Vec<TaskSummary>> {
        let mut tx = self.0.begin().await?;
        let mut tasks = summaries(&mut tx, space, None).await?;
        tasks.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.id.cmp(&a.id)));
        Ok(tasks)
    }

    /// What can wait for the owner, all of it from one moment. Nothing in an archived project does.
    pub async fn inbox(&self, space: &str) -> Result<InboxView> {
        let mut tx = self.0.begin().await?;
        let all = summaries(&mut tx, space, None).await?.into_iter();
        let archived = archives::ids(&mut tx, space).await?;
        let (put_away, tasks): (Vec<_>, Vec<_>) =
            all.partition(|task| archived.contains(&task.project));
        let asking = asking(&mut tx, space, &tasks).await?;
        let mut paused = pauses::paused(&mut tx, space).await?;
        paused.retain(|project| !archived.contains(project));
        let priorities = Priorities::read(&mut tx, space).await?;
        let projects: Vec<String> = sqlx::query_scalar("SELECT id FROM projects WHERE space=?")
            .bind(space)
            .fetch_all(&mut *tx)
            .await?;
        let ranked = projects.into_iter().map(|id| {
            let ranked = priorities.of_project(&id);
            (id, ranked)
        });
        Ok(InboxView {
            tasks,
            put_away,
            asking,
            paused,
            projects: ranked.collect(),
            steps: home::steps(&mut tx, space).await?,
            looked_at: home::looked_at(&mut tx, space).await?,
            sorted: home::sorted(&mut tx, space).await?,
        })
    }

    pub async fn task(&self, space: &str, task: &str) -> Result<Option<TaskView>> {
        let mut tx = self.0.begin().await?;
        let mut found = summaries(&mut tx, space, Some(task)).await?;
        let Some(summary) = found.pop() else {
            return Ok(None);
        };
        let (outcome, snapshot): (String, String) =
            sqlx::query_as("SELECT outcome,snapshot FROM tasks WHERE space=? AND id=?")
                .bind(space)
                .bind(task)
                .fetch_one(&mut *tx)
                .await?;
        let revisions: Vec<(i64, String, String)> = sqlx::query_as(
            "SELECT number,author,at FROM revisions WHERE space=? AND task=? ORDER BY number",
        )
        .bind(space)
        .bind(task)
        .fetch_all(&mut *tx)
        .await?;
        let text = revision(&mut tx, space, task, summary.revision).await?;
        let text = text.unwrap_or_default();
        let (mut brief, mut design, mut design_reviews) = (None, None, vec![]);
        if let Some(now) = &summary.designing {
            design_reviews = briefs::reviews(&mut tx, space, task, now).await?;
            brief = revision(&mut tx, space, task, now.brief).await?;
            if let Some(newest) = now.versions.last() {
                design = revision(&mut tx, space, task, newest.revision).await?;
            }
        }
        let approved = summary.publication.as_ref().map(|p| p.revision);
        // A brief that nobody accepted can be newer than the design, and it is no other design.
        let newest = match &summary.designing {
            Some(now) => (now.versions.last()).map(|newest| (newest.revision, design.as_ref())),
            None => Some((summary.revision, Some(&text))),
        };
        let edit = match approved.zip(newest).filter(|(old, (new, _))| old != new) {
            Some((approved, (_, newest))) => {
                let old = revision(&mut tx, space, task, approved).await?;
                Some(compare(
                    &old.unwrap_or_default(),
                    newest.map_or("", String::as_str),
                    &cited(&summary.requests),
                ))
            }
            None => None,
        };
        let open = summary.requests.iter().filter(|r| r.state == State::Open);
        let closes = open.map(|request| request.id.clone()).collect();
        let phases = phases(&mut tx, space, task).await?;
        let lines = line_views(&mut tx, space, task).await?;
        let drafted_by = sqlx::query_scalar(
            "SELECT r.name FROM drafts d JOIN readers r ON r.space=d.space AND r.id=d.reader
            WHERE d.space=?1 AND (d.task=?2 OR d.number=
                (SELECT draft FROM draft_tasks WHERE space=?1 AND task=?2))",
        )
        .bind(space)
        .bind(task)
        .fetch_optional(&mut *tx)
        .await?;
        let lead_may_accept = lead_accepts::at_approval(&mut tx, space, task, &summary).await?;
        let (checks_choice, checks_under) = match summary
            .plan
            .starts
            .as_ref()
            .filter(|_| lead_may_accept.is_none())
        {
            Some(starts) if starts.ended.is_none() => {
                let current = crate::beforehand::read(&mut tx, space, Some(task)).await?;
                match current.get(task) {
                    Some(one) => {
                        let ids = crate::checks_accept::choice(&mut tx, space, task, one).await?;
                        let names = summary
                            .phases
                            .iter()
                            .filter(|p| ids.contains(&p.id))
                            .map(|p| summary.acceptance_key(p).clone())
                            .collect();
                        ((!ids.is_empty()).then_some(one.checks_accept), names)
                    }
                    None => (None, vec![]),
                }
            }
            _ => (None, vec![]),
        };
        Ok(Some(TaskView {
            checks_choice,
            checks_under,
            lead_may_accept,
            drafted_by,
            came_from: came_from(&mut tx, space, task).await?,
            review: review(&mut tx, space, task).await?,
            optional: optional::read(&mut tx, space, task).await?,
            lines,
            summary,
            outcome,
            snapshot,
            revisions: revisions
                .into_iter()
                .map(|(number, author, at)| Revision { number, author, at })
                .collect(),
            text,
            brief,
            design,
            design_reviews,
            change_reviews: findings::of_change(&mut tx, space, task).await?,
            edit,
            closes,
            phases,
        }))
    }

    /// The text of one revision of a design.
    pub async fn revision(&self, space: &str, task: &str, number: i64) -> Result<Option<String>> {
        let mut tx = self.0.begin().await?;
        revision(&mut tx, space, task, number).await
    }

    /// One question. Check its project before showing it to a Lead.
    pub async fn request(&self, space: &str, request: &str) -> Result<Option<RequestView>> {
        let mut tx = self.0.begin().await?;
        let mut found = requests(&mut tx, space, None, Some(request)).await?;
        Ok(found.pop())
    }

    /// Every wording of a question, oldest first. The first one is the worker's own.
    pub async fn wordings(&self, space: &str, request: &str) -> Result<Vec<Worded>> {
        let mut tx = self.0.begin().await?;
        let mut found = worded(&mut tx, space, None, Some(request)).await?;
        Ok(found.remove(request).unwrap_or_default())
    }

    /// Where a phase belongs.
    pub async fn place(&self, space: &str, phase: &str) -> Result<Option<RunFor>> {
        let found = sqlx::query_as(
            "SELECT project,task,rollout,review_task FROM phases WHERE space=? AND id=?",
        )
        .bind(space)
        .bind(phase)
        .fetch_optional(&self.0)
        .await?;
        Ok(found.map(is_for))
    }

    /// Lines after number `after`, oldest first and at most `limit`.
    pub async fn log_after(
        &self,
        space: &str,
        phase: &str,
        after: i64,
        limit: i64,
    ) -> Result<Vec<LogLine>> {
        type Row = (
            i64,
            i64,
            String,
            String,
            String,
            bool,
            bool,
            Option<String>,
            bool,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT n,generation,at,kind,text,from_room,goes_on,step,whole IS NOT NULL
            FROM log_lines WHERE space=? AND phase=? AND n>? ORDER BY n LIMIT ?",
        )
        .bind(space)
        .bind(phase)
        .bind(after)
        .bind(limit.max(0))
        .fetch_all(&self.0)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(
                |(n, generation, at, kind, text, from_room, goes_on, step, more)| LogLine {
                    n,
                    generation,
                    at,
                    kind: match from_room {
                        true => LogKind::Room,
                        false => LogKind::named(&kind).unwrap_or(LogKind::Problem),
                    },
                    text,
                    goes_on,
                    step,
                    more,
                },
            )
            .collect())
    }

    /// What the agent's tool did in one line of the log, with its long texts.
    pub async fn whole_step(&self, space: &str, phase: &str, n: i64) -> Result<Option<String>> {
        let found: Option<Option<String>> = sqlx::query_scalar(
            "SELECT coalesce(whole,step) FROM log_lines WHERE space=? AND phase=? AND n=?",
        )
        .bind(space)
        .bind(phase)
        .bind(n)
        .fetch_optional(&self.0)
        .await?;
        Ok(found.flatten())
    }

    /// Everything a restarted Host has to settle in this space. It starts no worker by itself.
    pub async fn repair(&self, space: &str) -> Result<Repair> {
        // As in `holder`, wait for a cancelled call whose commit is still running.
        let mut tx = self.write().await?;
        let rows = sqlx::query(
            "SELECT w.*, r.process_group, r.process_started, r.ending IS NOT NULL AS ended,
            r.aside_files IS NOT NULL AS edits_kept, u.plugin, u.go_at
            FROM workers w JOIN runs r USING(space,phase,generation)
            JOIN ran_on o USING(space,phase,generation)
            LEFT JOIN plugin_runs u USING(space,phase,generation)
            WHERE space=? AND state<>'replaced' AND (state='active' OR stopped=0
                OR r.ending IS NULL OR (o.let_go AND r.aside_files IS NULL))
            ORDER BY phase",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let workers = rows.iter().map(|row| {
            let group: Option<i64> = row.try_get("process_group")?;
            let started: Option<String> = row.try_get("process_started")?;
            let plugin: Option<String> = row.try_get("plugin")?;
            let go_at = row.try_get("go_at")?;
            Ok(Loose {
                worker: Worker {
                    space: space.into(),
                    phase: row.try_get("phase")?,
                    generation: row.try_get("generation")?,
                },
                active: row.try_get::<&str, _>("state")? == "active",
                stopped: row.try_get("stopped")?,
                ended: row.try_get("ended")?,
                process: group
                    .zip(started)
                    .map(|(group, started)| Process { group, started }),
                plugin: plugin.map(|plugin| PluginRun { plugin, go_at }),
                edits_kept: row.try_get("edits_kept")?,
            })
        });
        let workers = workers.collect::<Result<_>>()?;
        let checks: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT DISTINCT c.project, c.files, c.name FROM checks c JOIN phase_facts f
            ON f.space=c.space AND f.project=c.project AND f.files=c.files
            WHERE c.space=? AND c.state IN ('waiting','running')
            ORDER BY c.rowid",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let branches = sqlx::query_as(
            "SELECT phase,files FROM phase_facts WHERE space=? AND files IS NOT NULL
            ORDER BY phase",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let overdue = sqlx::query_scalar(
            "SELECT coalesce(request,result) AS id FROM lead_queue
            WHERE space=? AND deadline<=unixepoch() ORDER BY id",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let leads = sqlx::query_scalar(
            "SELECT DISTINCT project FROM lead_queue WHERE space=? AND taken=0 ORDER BY project",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        Ok(Repair {
            workers,
            checks: checks
                .into_iter()
                .map(|(project, commit, name)| LooseCheck {
                    project,
                    commit,
                    name,
                })
                .collect(),
            branches,
            overdue,
            leads,
        })
    }

    /// What to load again, for the event stream. Pass the last cursor the client has.
    pub async fn changes(&self, space: &str, after: Option<i64>) -> Result<Changes> {
        let mut tx = self.0.begin().await?;
        let cursor: i64 = sqlx::query_scalar("SELECT coalesce(max(seq),0) FROM changes")
            .fetch_one(&mut *tx)
            .await?;
        let mut changes = Changes {
            cursor,
            everything: true,
            tasks: Vec::new(),
            projects: Vec::new(),
            threads: Vec::new(),
            artifacts: Vec::new(),
        };
        let Some(after) = after.filter(|after| (0..=cursor).contains(after)) else {
            return Ok(changes);
        };
        let rows: Vec<(String, String, bool, bool)> = sqlx::query_as(
            "SELECT project, task, EXISTS (SELECT 1 FROM threads t
                WHERE t.space=c.space AND t.id=c.project),
            EXISTS (SELECT 1 FROM artifacts a WHERE a.space=c.space AND a.id=c.project)
            FROM changes c WHERE space=? AND seq>? ORDER BY seq",
        )
        .bind(space)
        .bind(after)
        .fetch_all(&mut *tx)
        .await?;
        changes.everything = rows.iter().any(|(p, t, ..)| p.is_empty() && t.is_empty());
        if !changes.everything {
            for (project, task, is_thread, is_artifact) in rows {
                if is_thread {
                    changes.threads.push(project);
                } else if is_artifact {
                    changes.artifacts.push(project);
                } else if task.is_empty() {
                    changes.projects.push(project);
                } else {
                    changes.tasks.push(task);
                }
            }
        }
        Ok(changes)
    }
}

/// Sections of the design that a recorded answer relies on.
fn cited(requests: &[RequestView]) -> Vec<String> {
    let answered = requests
        .iter()
        .filter(|r| r.decision.is_some() || r.interpretation.is_some());
    answered.filter_map(|r| r.section.clone()).collect()
}

async fn revision(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    number: i64,
) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT text FROM revisions WHERE space=? AND task=? AND number=?")
        .bind(space)
        .bind(task)
        .bind(number)
        .fetch_optional(tx)
        .await
}

async fn unseen_checks(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<Vec<String>> {
    // Without a record of the command, the project's checks never changed.
    let names = sqlx::query_scalar(
        "SELECT json_extract(c.value,'$[0]') FROM projects j, json_each(j.checks) c
        WHERE j.space=? AND j.id=? AND NOT EXISTS (
            SELECT 1 FROM checks k LEFT JOIN check_commands m USING(space,project,files,name)
            WHERE k.space=j.space AND k.project=j.id AND k.name=json_extract(c.value,'$[0]')
            AND k.state IN ('pass','fail') AND coalesce(m.item, c.value)=c.value)
        ORDER BY c.key",
    );
    names.bind(space).bind(project).fetch_all(tx).await
}

async fn older_checks(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
) -> Result<Vec<OlderChecks>> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT t.id, t.title, k.checks FROM task_checks k JOIN tasks t
            ON t.space=k.space AND t.id=k.task
        JOIN projects j ON j.space=t.space AND j.id=t.project
        WHERE t.space=? AND t.project=? AND k.checks<>j.checks
        AND NOT EXISTS (SELECT 1 FROM reviews v WHERE v.space=t.space AND v.task=t.id)
        AND EXISTS (SELECT 1 FROM phase_facts f WHERE f.space=t.space AND f.task=t.id
            AND f.accepted=0 AND f.left_out=0)
        AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=t.space AND d.task=t.id
            AND d.taken_up IS NULL)
        ORDER BY t.rowid",
    )
    .bind(space)
    .bind(project)
    .fetch_all(tx)
    .await?;
    let rows = rows.into_iter();
    rows.map(|(task, title, checks)| {
        Ok(OlderChecks {
            task,
            title,
            checks: from_json(&checks)?,
        })
    })
    .collect()
}

pub(crate) struct Turn {
    pub task: String,
    pub phases: BTreeMap<String, Status>,
    pub lines: BTreeMap<String, Option<String>>,
    groups: BTreeMap<String, Option<String>>,
}

impl Turn {
    pub fn peers(&self, a: &str, b: &str) -> bool {
        self.lines.get(a) == self.lines.get(b)
            && self
                .groups
                .get(a)
                .is_some_and(|g| g.is_some() && Some(g) == self.groups.get(b))
    }
}

/// Only the steps a pending approval or a run at its limit can still affect.
/// A dependency may need the full board. Without one the phase facts suffice.
pub(crate) async fn turns(
    tx: &mut SqliteConnection,
    space: &str,
    tasks: &[&str],
    project: Option<&str>,
) -> Result<Vec<Turn>> {
    if tasks.is_empty() {
        return Ok(vec![]);
    }
    let rows = sqlx::query(&format!(
        "SELECT f.phase, {FACTS}, (SELECT p.part_of FROM phases p WHERE p.space=f.space AND p.id=f.phase AND p.parallel=1) AS review_group, EXISTS (SELECT 1 FROM waits w WHERE w.space=f.space AND w.task=f.task) OR f.stands_on IS NOT NULL AS waits
        FROM phase_facts f LEFT JOIN changes c ON c.space=f.space AND c.task=f.task
        WHERE f.space=?1 AND f.task IN (SELECT value FROM json_each(?2))
            AND (?3 IS NULL OR f.project=?3)
        ORDER BY c.at DESC, f.task DESC, f.position"
    ))
    .bind(space)
    .bind(json(&tasks))
    .bind(project)
    .fetch_all(&mut *tx)
    .await?;
    let mut board = None;
    for row in &rows {
        if row.try_get("waits")? {
            board = Some(Board::read(tx, space).await?);
            break;
        }
    }
    let words = board.as_ref().map(Board::words).unwrap_or_default();
    let look = board.as_ref().map(|board| board.look(&words));
    let mut tasks: Vec<Turn> = vec![];
    for row in &rows {
        let task: &str = row.try_get("task")?;
        let state = status(PhaseFacts::rules(row, look.as_ref())?);
        let phase: String = row.try_get("phase")?;
        let line = row.try_get("line")?;
        let group = row.try_get("review_group")?;
        match tasks.last_mut() {
            Some(one) if one.task == task => {
                one.lines.insert(phase.clone(), line);
                one.groups.insert(phase.clone(), group);
                one.phases.insert(phase, state);
            }
            _ => tasks.push(Turn {
                task: task.to_owned(),
                lines: BTreeMap::from([(phase.clone(), line)]),
                groups: BTreeMap::from([(phase.clone(), group)]),
                phases: BTreeMap::from([(phase, state)]),
            }),
        }
    }
    Ok(tasks)
}

/// See [`Store::task_lines`].
pub(crate) async fn lines(
    tx: &mut SqliteConnection,
    space: &str,
    project: Option<&str>,
) -> Result<Vec<TaskLine>> {
    let rows = sqlx::query(&format!(
        "SELECT p.id, p.name, p.project, CASE WHEN p.parallel THEN p.part_of END AS review_group,
                (SELECT r.id FROM results r WHERE r.space=p.space
                AND r.phase=p.id AND r.decision='accepted' AND r.superseded=0) AS result, (SELECT n.account FROM runs n
                WHERE n.space=p.space AND n.phase=p.id ORDER BY n.generation DESC LIMIT 1) AS agent,
                {FACTS}
            FROM phase_facts f JOIN phases p ON p.space=f.space AND p.id=f.phase
            WHERE f.space=? AND f.task IS NOT NULL ORDER BY f.position"
    ))
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    let known = rows.iter().map(|row| {
        let ran: Option<i64> = row.try_get("generation")?;
        Ok((
            row.try_get("task")?,
            row.try_get("place")?,
            row.try_get("name")?,
            row.try_get("result")?,
            row.try_get("left_out")?,
            ran.is_some(),
            row.try_get("review_group")?,
            row.try_get("line")?,
        ))
    });
    let board = Board::with(tx, space, known.collect::<Result<_>>()?).await?;
    let words = board.words();
    let look = board.look(&words);
    let mut members = members(tx, space).await?;
    let mut off = optional::off(tx, space, None).await?;
    let priorities = Priorities::read(tx, space).await?;
    let mut phases: BTreeMap<String, Vec<PhaseLine>> = BTreeMap::new();
    let mut agents: BTreeMap<String, String> = BTreeMap::new();
    for row in &rows {
        let its: &str = row.try_get("project")?;
        if project.is_some_and(|project| project != its) {
            continue;
        }
        let line = PhaseLine {
            id: row.try_get("id")?,
            number: row.try_get("place")?,
            line: row.try_get("line")?,
            name: row.try_get("name")?,
            status: status(PhaseFacts::rules(row, Some(&look))?),
        };
        if let Some(agent) = row.try_get("agent")? {
            agents.insert(row.try_get("task")?, agent);
        }
        phases.entry(row.try_get("task")?).or_default().push(line);
    }
    let rows = sqlx::query(
        "SELECT t.id, t.project, i.key||'-'||t.number AS short_name, t.title, t.workflow, c.at AS updated_at
            FROM tasks t JOIN identities i ON i.space=t.space AND i.project=t.project
            LEFT JOIN changes c ON c.space=t.space AND c.task=t.id
            WHERE t.space=?1 AND (?2 IS NULL OR t.project=?2)
            ORDER BY c.at DESC, t.id DESC",
    )
    .bind(space)
    .bind(project)
    .fetch_all(&mut *tx)
    .await?;
    let lines = rows.iter().map(|row| {
        let id: String = row.try_get("id")?;
        let known = board.find(&id).ok_or(sqlx::Error::RowNotFound)?;
        let initiative = members.remove(&id);
        let project: String = row.try_get("project")?;
        Ok(TaskLine {
            ranked: priorities.of_task(&id, initiative.as_deref(), &project),
            project,
            short_name: row.try_get("short_name")?,
            title: row.try_get("title")?,
            workflow: row.try_get("workflow")?,
            updated_at: row.try_get("updated_at")?,
            phases: phases.remove(&id).unwrap_or_default(),
            off: off.remove(&id).unwrap_or_default(),
            changes: look.changes(known),
            stage: look.stage(known),
            waits: look.missing(known),
            followed: look.followed(known),
            waited_for_by: look.waiters(&id).map(|other| other.id.clone()).collect(),
            flag: known.flag.clone(),
            only_reads: known.only_reads,
            agent: agents.remove(&id),
            archived: known.archived,
            initiative,
            id,
        })
    });
    lines.collect()
}

async fn lead(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    account: String,
) -> Result<Option<LeadView>> {
    let Some(lead) = Lead::read(tx, space, project).await? else {
        return Ok(None);
    };
    // The Host's own policy can still say no, so this leaves that out.
    let open = RoutePolicy {
        route: AccountKind::Codex.route(),
        source_allowed: true,
        provider_allowed: true,
        data_allowed: true,
        grant_active: true,
        budget: Budget::NoLimit,
        balanced: true,
    };
    let skip = lead.may_take(tx, open, For::Lead(project)).await?.err();
    let run = sqlx::query(concat!(
        "SELECT r.*, 0 AS revision, w.automatic, w.own_logins, ",
        settled!(),
        " AS settled, ",
        models!(),
        ", ",
        interrupt!(),
        "
        FROM runs r JOIN workers w USING(space,phase,generation)
        WHERE space=? AND phase=? ORDER BY generation DESC LIMIT 1"
    ))
    .bind(space)
    .bind(&lead.phase)
    .fetch_optional(&mut *tx)
    .await?;
    let waiting = sqlx::query(
        "SELECT d.id, e.kind, e.artifact AS key, e.value, '' AS consequence,
        '' AS ran_on, '' AS output, 0 AS outdated, e.author, e.at, NULL AS fate, d.given, d.first, d.receipt,
        0 AS has_it FROM lead_queue q
        JOIN events e USING(space,seq) JOIN deliveries d USING(space,seq)
        WHERE q.space=? AND q.lead=? AND d.phase=q.lead ORDER BY q.seq",
    )
    .bind(space)
    .bind(&lead.phase)
    .fetch_all(&mut *tx)
    .await?;
    Ok(Some(LeadView {
        waiting: waiting
            .iter()
            .map(MessageView::from)
            .collect::<Result<_>>()?,
        starts_itself: lead.allowed,
        sign_in_notice: lead.sign_in_notice,
        asks: lead.asks,
        status: match lead.last {
            LastRun::Working => LeadStatus::Working,
            LastRun::Never | LastRun::Finished => LeadStatus::Idle,
            LastRun::Limited | LastRun::Failed => LeadStatus::Stopped,
        },
        is_ending: lead.last != LastRun::Working && !lead.settled,
        run: run.as_ref().map(RunView::from).transpose()?,
        had: lead.questions,
        skip,
        phase: lead.phase,
        account,
    }))
}

impl Store {
    /// What the agent of this step's phase heard and what still counts, with the name of each step.
    pub async fn told_before(&self, worker: &Worker) -> Result<Vec<(String, MessageView)>> {
        let rows = sqlx::query(TOLD_BEFORE)
            .bind(&worker.space)
            .bind(&worker.phase)
            .fetch_all(&self.0)
            .await?;
        (rows.iter())
            .map(|row| Ok((row.try_get("name")?, MessageView::from(row)?)))
            .collect()
    }

    /// By the ID of each phase, what its agents heard from the owner and what still counts under the present
    /// approval, oldest first.
    pub async fn told_there(
        &self,
        space: &str,
        task: &str,
    ) -> Result<BTreeMap<String, Vec<ToldThere>>> {
        let mut tx = self.0.begin().await?;
        by_phase(&mut tx, TOLD_THERE, (space, task), |row| {
            Ok(ToldThere {
                publication: row.try_get("publication")?,
                said: MessageView::from(row)?,
            })
        })
        .await
    }
}

/// What the owner said to the agents of a step, and the approval that it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToldThere {
    pub publication: i64,
    pub said: MessageView,
}

impl TaskLine {
    /// The names of all steps of its workflow, in order.
    pub fn steps(&self) -> Vec<&str> {
        let on = self.phases.iter().map(|phase| (phase.number, &*phase.name));
        optional::steps(on, &self.off)
    }
}

impl TaskView {
    /// A workflow may name the Lead, but an automatic worker cannot pass work on to it.
    /// See `Lead::may_take_from`. For an unstarted step this column applies to a manual start.
    pub fn lead_by_hand(&self) -> Option<Vec<String>> {
        let names = self.lead_may_accept.as_ref()?;
        let manual = self.summary.phases.iter().filter(|phase| {
            names.contains(self.summary.acceptance_key(phase))
                && !phase.run.as_ref().is_some_and(|run| run.automatic)
        });
        Some(
            manual
                .map(|phase| self.summary.acceptance_key(phase).clone())
                .collect(),
        )
    }

    /// The number of the owner's yes that a worker of this step works from now, or 0: a yes to the brief
    /// for a step that designs, and else the approval.
    pub fn yes_for(&self, position: usize) -> i64 {
        self.summary.yes(self.phases[position].designs)
    }

    /// Whether nothing comes before it on its side of the approval. Then it starts at the base branch.
    pub fn begins(&self, position: usize) -> bool {
        // Two steps of one change have the same line, and those that design have none.
        let line = |position: usize| &self.summary.phases[position].line;
        position
            .checked_sub(1)
            .is_none_or(|before| line(before) != line(position))
    }

    /// The change with this ID.
    pub fn line(&self, id: &str) -> Option<&LineView> {
        self.lines.iter().find(|line| line.id == id)
    }

    /// The changes that the design has now.
    pub fn named(&self) -> impl Iterator<Item = &LineView> {
        self.lines.iter().filter(|line| !line.is_out)
    }

    /// The change that this result is of. If the task has only one, that one, whatever the result is.
    pub fn change_of_result(&self, result: &str) -> Option<OneChange> {
        self.change_with(|line| {
            let mut its = self.summary.steps_of(&line.id);
            its.any(|phase| phase.result.as_ref().is_some_and(|own| own.id == result))
        })
    }

    /// The same for a pull request that Orchard sent, by its ID there.
    pub fn change_of_sending(&self, id: &str) -> Option<OneChange> {
        self.change_with(|line| line.sending.as_ref().is_some_and(|one| one.id == id))
    }

    /// The change with this ID, or the only one if there is no ID.
    pub fn change(&self, id: Option<&str>) -> Option<OneChange> {
        self.change_with(|line| id == Some(&line.id))
            .filter(|one| id.is_none_or(|id| one.line.id == id))
    }

    fn change_with(&self, is_it: impl Fn(&LineView) -> bool) -> Option<OneChange> {
        let line = match &self.lines[..] {
            [only] => only,
            all => all.iter().find(|line| is_it(line))?,
        };
        let below = line.stands_on.as_deref().and_then(|on| self.line(on));
        let below_commit = below.and_then(|lower| {
            let id = lower.result.as_ref()?;
            self.summary
                .steps_of(&lower.id)
                .filter_map(|step| step.result.as_ref())
                .find(|result| &result.id == id)
                .map(|result| result.commit.clone())
        });
        Some(OneChange {
            line: line.clone(),
            below: below.cloned(),
            below_commit,
            of: self.named().count(),
            view: self.clone().only(&line.id),
        })
    }

    /// The task as if this were its only change.
    fn only(mut self, line: &str) -> Self {
        let its: Vec<_> = (self.summary.phases.iter())
            .map(|phase| phase.line.as_deref().is_none_or(|of| of == line))
            .collect();
        let mut keeps = its.iter();
        self.phases.retain(|_| *keeps.next().unwrap_or(&false));
        let mut keeps = its.iter();
        self.summary
            .phases
            .retain(|_| *keeps.next().unwrap_or(&false));
        let off = &mut self.summary.off;
        off.retain(|step| step.line.as_deref().is_none_or(|of| of == line));
        self.lines.retain(|one| one.id == line);
        self
    }
}

impl Designing {
    /// The newest version if it was written for the accepted brief, with its place among all of them,
    /// from 1.
    pub fn current(&self) -> Option<(usize, &DesignVersion)> {
        let accepted = self.accepted.as_ref()?;
        let newest = self.versions.last()?;
        (newest.publication == accepted.number).then_some((self.versions.len(), newest))
    }
}

impl TaskSummary {
    /// With several changes each step name occurs once per change. The page needs the exact step.
    pub(crate) fn acceptance_key<'a>(&self, phase: &'a PhaseSummary) -> &'a String {
        if self.plan.changes.len() > 1 {
            &phase.id
        } else {
            &phase.name
        }
    }

    /// Somebody reviewed a design for this brief, and the newest version came after that.
    pub fn is_unreviewed(&self) -> bool {
        let Some(now) = &self.designing else {
            return false;
        };
        now.current().is_some_and(|(_, newest)| {
            let was = |one: &DesignVersion| one.reviewed && one.publication == newest.publication;
            !newest.reviewed && now.versions.iter().any(was)
        })
    }

    /// The step that reviews the design, while none is complete for the brief of the newest version. See
    /// [`crate::Reviewed::Without`].
    pub fn needs_review(&self) -> Option<&PhaseSummary> {
        let now = self.designing.as_ref()?;
        let newest = now.versions.last()?;
        let was = |one: &DesignVersion| one.reviewed && one.publication == newest.publication;
        if self.publication.is_some() || now.versions.iter().any(was) {
            return None;
        }
        (self.phases.iter()).find(|phase| now.reviewers.contains(&phase.id))
    }

    /// The review that is open again after one, because the design changed or went back to its agent.
    /// The owner can approve without another one, or ask for it.
    pub fn review_again(&self) -> Option<&PhaseSummary> {
        let now = self.designing.as_ref()?;
        let (_, newest) = now.current()?;
        if !newest.reviewed && !self.is_unreviewed() {
            return None;
        }
        let over = [Status::Done, Status::LeftOut];
        let open = self.phases.iter();
        let mut open = open.filter(|phase| phase.designs && !over.contains(&phase.status));
        let first = open.next()?;
        let reviews = |phase: &PhaseSummary| now.reviewers.contains(&phase.id);
        let is_idle = !matches!(first.status, Status::Working | Status::Asks);
        (is_idle && reviews(first) && open.all(reviews)).then_some(first)
    }

    /// See [`TaskView::yes_for`].
    pub fn yes(&self, designs: bool) -> i64 {
        let accepted = self
            .designing
            .as_ref()
            .and_then(|now| now.accepted.as_ref());
        match designs {
            true => accepted.map_or(0, |yes| yes.number),
            false => self.publication.as_ref().map_or(0, |yes| yes.number),
        }
    }

    /// The names of all steps of its workflow, in order.
    pub fn steps(&self) -> Vec<&str> {
        let on = self.phases.iter().map(|phase| (phase.number, &*phase.name));
        optional::steps(on, &self.off)
    }

    /// The steps that build this change, in order.
    pub fn steps_of(&self, change: &str) -> impl DoubleEndedIterator<Item = &PhaseSummary> {
        let steps = self.phases.iter();
        steps.filter(move |phase| phase.line.as_deref() == Some(change))
    }

    /// The change that this phase builds, if the task has more than that one. With only one, nothing has
    /// to say which.
    pub fn one_of_several(&self, phase: &PhaseSummary) -> Option<&ChangeLine> {
        self.change_of_several(phase.line.as_deref()?)
    }

    pub fn change_of_several(&self, change: &str) -> Option<&ChangeLine> {
        let mut all = self.plan.changes.iter();
        let several = self.plan.changes.len() > 1;
        all.find(|one| several && one.id == change)
    }

    /// The part of it that a list shows, the same as [`Store::task_lines`] gives.
    pub fn line(&self) -> TaskLine {
        let phases = self.phases.iter().map(|phase| PhaseLine {
            id: phase.id.clone(),
            number: phase.number,
            line: phase.line.clone(),
            name: phase.name.clone(),
            status: phase.status,
        });
        let waits = self.plan.waits.iter();
        let waits: Vec<_> = waits
            .filter_map(|one| Some((one.wait.on.clone(), one.wait.until, one.says.clone()?)))
            .collect();
        let over = (self.plan.waits.iter().map(|one| &one.wait.on))
            .filter(|on| !waits.iter().any(|(other, ..)| other == *on));
        let followed: BTreeSet<_> = over.cloned().collect();
        TaskLine {
            id: self.id.clone(),
            short_name: self.short_name.clone(),
            project: self.project.clone(),
            title: self.title.clone(),
            workflow: self.workflow.clone(),
            updated_at: self.updated_at.clone(),
            phases: phases.collect(),
            off: self.off.clone(),
            changes: self.plan.changes.clone(),
            stage: self.plan.stage,
            waits,
            followed: followed.into_iter().collect(),
            waited_for_by: self.plan.waited_for_by.clone(),
            flag: self.plan.flag.clone(),
            initiative: self.initiative.clone(),
            only_reads: self.plan.only_reads,
            agent: (self.phases.iter().rev())
                .find_map(|phase| Some(phase.run.as_ref()?.account.clone())),
            ranked: self.ranked,
            archived: self.plan.archived,
        }
    }
}

impl RunView {
    pub(crate) fn from(row: &SqliteRow) -> Result<Self> {
        let ending: Option<&str> = row.try_get("ending")?;
        let reference: Option<String> = row.try_get("aside_ref")?;
        let files: Option<i64> = row.try_get("aside_files")?;
        let (interrupt, edits_to) = InterruptView::from(row)?;
        Ok(Self {
            generation: row.try_get("generation")?,
            account: row.try_get("account")?,
            signed_in: row.try_get("signed_in")?,
            publication: row.try_get("publication")?,
            revision: row.try_get("revision")?,
            base: row.try_get("base")?,
            started_at: row.try_get("started_at")?,
            ended_at: row.try_get("ended_at")?,
            ending: ending.and_then(Ending::named),
            detail: row.try_get("detail")?,
            limited_until: row.try_get("limited_until")?,
            set_aside: reference
                .zip(files)
                .map(|(reference, files)| SetAside { reference, files }),
            settled: row.try_get("settled")?,
            automatic: row.try_get("automatic")?,
            own_logins: row.try_get("own_logins")?,
            asks: Asks::from(row)?,
            models: named(row.try_get("models")?)?,
            agent: conversations::agent(row)?,
            interrupt,
            edits_to,
        })
    }
}

fn named(models: Option<&str>) -> Result<Option<Vec<Named>>> {
    let Some(models) = models else {
        return Ok(None);
    };
    let models: Vec<(String, u8)> = from_json(models)?;
    let models = models.into_iter().map(|(model, answered)| Named {
        model,
        answered: answered == 1,
    });
    Ok(Some(models.collect()))
}

impl RestedOn {
    fn from(row: &SqliteRow) -> Result<Option<Self>> {
        let Some(checks) = row.try_get::<Option<&str>, _>("rested_checks")? else {
            return Ok(None);
        };
        let checks: Vec<(String, String, i64)> = from_json(checks)?;
        let checks = checks.into_iter();
        let checks = checks.map(|(name, state, run)| (name, CheckState::named(&state), run));
        let reviews: Vec<(String, String)> = from_json(row.try_get("rested_reviews")?)?;
        let reviews = reviews.into_iter();
        Ok(Some(Self {
            setting: row.try_get("rested_setting")?,
            checks: checks.collect(),
            reviews: reviews
                .filter_map(|(id, word)| Some((id, Word::named(&word)?)))
                .collect(),
        }))
    }
}

impl ResultView {
    fn from(row: &SqliteRow) -> Result<Self> {
        let decision = match row.try_get::<Option<&str>, _>("decision")? {
            Some(decision) => Some(Decision {
                receipt: row.try_get("receipt")?,
                accepted: decision == "accepted",
                by: row.try_get("decided_by")?,
                at: row.try_get("decided_at")?,
                note: row.try_get("note")?,
                lead_said: row.try_get("lead_said")?,
                by_checks: row.try_get("by_checks")?,
                not_run: row.try_get("not_run")?,
                despite_checks: row.try_get("despite_checks")?,
                rested_on: RestedOn::from(row)?,
            }),
            None => None,
        };
        let findings = findings::in_order(row.try_get("findings")?)?;
        let said: Vec<(String, String, i64, Vec<String>)> = from_json(row.try_get("all_outside")?)?;
        let said = said.into_iter();
        let said = said.map(|(result, phase, generation, parts)| Outside {
            result,
            phase,
            generation,
            parts,
        });
        Ok(Self {
            id: row.try_get("id")?,
            generation: row.try_get("generation")?,
            commit: row.try_get("files")?,
            publication: row.try_get("publication")?,
            revision: row.try_get("revision")?,
            summary: row.try_get("summary")?,
            gaps: from_json(row.try_get("gaps")?)?,
            review: row
                .try_get::<Option<&str>, _>("review")?
                .and_then(Word::named),
            scope: match row.try_get("asks_scope")? {
                true => Some(Scope::of(findings::outside(row)?.as_deref())),
                false => None,
            },
            outside: said.collect(),
            findings,
            at: row.try_get("at")?,
            steered: None,
            offer: match row.try_get("was_offered")? {
                true => Some(Offer {
                    with_lead: row.try_get("with_lead")?,
                    because: row.try_get("offer_because")?,
                    note: row.try_get("offer_note")?,
                    repair: row.try_get("offer_repair")?,
                }),
                false => None,
            },
            looked: (row.try_get::<Option<&str>, _>("checks_touched")?)
                .map(|touched| {
                    let mut files = lead_accepts::read(touched)?;
                    files.checks.append(&mut files.others);
                    Ok::<_, sqlx::Error>(CheckLook {
                        incomplete: files.incomplete,
                        uncertain: files.uncertain,
                        because: row.try_get("checks_because")?,
                        tests: files.checks,
                    })
                })
                .transpose()?,
            decision,
        })
    }
}

/// The changes of a task, each with what became of it.
async fn line_views(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<Vec<LineView>> {
    let rows = sqlx::query(
        "SELECT l.id, l.name, l.title, l.stands_on, l.out_by IS NOT NULL AS is_out,
            r.id AS ending, r.files AS ending_commit
        FROM lines l LEFT JOIN results r ON r.space=l.space AND r.id=(
            SELECT e.result FROM step_results e WHERE e.space=l.space AND e.line=l.id
            ORDER BY e.position DESC LIMIT 1)
        WHERE l.space=? AND l.task=? ORDER BY l.number",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let board = Board::read(tx, space).await?;
    let words = board.words();
    let look = board.look(&words);
    let known = board.find(task);
    let mut all = Vec::new();
    for row in &rows {
        let id: String = row.try_get("id")?;
        let is_out = row.try_get("is_out")?;
        let result = known.and_then(|one| one.result_of(&id));
        let merge = look.merge(task, &id);
        all.push(LineView {
            name: row.try_get("name")?,
            title: row.try_get("title")?,
            stands_on: row.try_get("stands_on")?,
            is_out,
            is_merged: merge.current(),
            merge_settled: merge.settled(),
            ending: match row.try_get("ending")? {
                Some(id) => Some(FinishedStep {
                    id,
                    commit: row.try_get("ending_commit")?,
                }),
                None => None,
            },
            result: result.filter(|_| !is_out).map(str::to_owned),
            sending: sending(tx, space, &id).await?,
            left_out: left_out(tx, space, &id).await?,
            rest: match is_out {
                true => None,
                false => rest(tx, space, (task, &id)).await?,
            },
            id,
        });
    }
    Ok(all)
}

/// All tasks of a space, or one, with what a list shows of them.
pub(crate) async fn summaries(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<Vec<TaskSummary>> {
    let rows = sqlx::query(
        "SELECT t.id, t.project, i.key||'-'||t.number AS short_name, j.name AS project_name, t.title, t.workflow,
        (SELECT c.at FROM changes c WHERE c.space=t.space AND c.task=t.id) AS updated_at,
        (SELECT max(r.number) FROM revisions r WHERE r.space=t.space AND r.task=t.id) AS latest,
        (SELECT r.at FROM revisions r WHERE r.space=t.space AND r.task=t.id
            ORDER BY r.number DESC LIMIT 1) AS revised_at,
        b.number, b.revision, b.by, b.at
        FROM tasks t JOIN projects j ON j.space=t.space AND j.id=t.project
        JOIN identities i ON i.space=t.space AND i.project=t.project
        LEFT JOIN publications b ON b.space=t.space AND b.task=t.id AND b.number=
            (SELECT max(n.number) FROM publications n WHERE n.space=t.space AND n.task=t.id)
        WHERE t.space=?1 AND (?2 IS NULL OR t.id=?2) ORDER BY t.rowid",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let board = Board::read(tx, space).await?;
    let words = board.words();
    let look = board.look(&words);
    let mut members = members(tx, space).await?;
    let priorities = Priorities::read(tx, space).await?;
    let mut phases = phase_summaries(tx, space, task, &look).await?;
    let mut missed = crate::review_requests::missed_replies(tx, space, task).await?;
    let mut off = optional::off(tx, space, task).await?;
    let mut designing = briefs::read(tx, space, task).await?;
    let mut asked: BTreeMap<String, Vec<RequestView>> = BTreeMap::new();
    for request in requests(tx, space, task, None).await? {
        asked.entry(request.task.clone()).or_default().push(request);
    }
    let tasks = rows.iter().map(|row| {
        let id: String = row.try_get("id")?;
        let publication = match row.try_get("number")? {
            Some(number) => Some(Publication {
                number,
                revision: row.try_get("revision")?,
                by: row.try_get("by")?,
                at: row.try_get("at")?,
            }),
            None => None,
        };
        let initiative = members.remove(&id);
        let project: String = row.try_get("project")?;
        Ok(TaskSummary {
            missed_replies: missed.remove(&id).unwrap_or_default(),
            ranked: priorities.of_task(&id, initiative.as_deref(), &project),
            project,
            short_name: row.try_get("short_name")?,
            project_name: row.try_get("project_name")?,
            title: row.try_get("title")?,
            workflow: row.try_get("workflow")?,
            updated_at: row.try_get("updated_at")?,
            revision: row.try_get("latest")?,
            revised_at: row.try_get("revised_at")?,
            publication,
            designing: designing.remove(&id),
            phases: phases.remove(&id).unwrap_or_default(),
            off: off.remove(&id).unwrap_or_default(),
            requests: asked.remove(&id).unwrap_or_default(),
            plan: look.view(board.find(&id).ok_or(sqlx::Error::RowNotFound)?),
            initiative,
            id,
        })
    });
    tasks.collect()
}

/// The phases of each task, in order.
async fn phase_summaries(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    look: &Look<'_>,
) -> Result<BTreeMap<String, Vec<PhaseSummary>>> {
    let rows = sqlx::query(concat!(
        "SELECT r.*, b.revision, w.automatic, w.own_logins, ",
        settled!(),
        " AS settled, ",
        models!(),
        ", ",
        interrupt!(),
        "
        FROM runs r JOIN workers w USING(space,phase,generation)
        JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN step_yeses b ON b.space=r.space AND b.phase=r.phase AND b.number=r.publication
        WHERE r.space=?1 AND p.task IS NOT NULL AND (?2 IS NULL OR p.task=?2)
        AND r.generation=(SELECT max(n.generation) FROM workers n
            WHERE n.space=r.space AND n.phase=r.phase)"
    ))
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut runs = BTreeMap::new();
    for row in &rows {
        runs.insert(row.try_get::<String, _>("phase")?, RunView::from(row)?);
    }
    let rows = sqlx::query(
        "SELECT r.*, b.revision, d.setting AS rested_setting, d.checks AS rested_checks,
        CASE WHEN r.decision='sent_back' THEN (
            SELECT m.receipt FROM deliveries m JOIN events e USING(space,seq)
            WHERE m.space=r.space AND m.phase=r.phase AND e.kind='note' AND e.connection IS NULL
                AND e.key=r.id LIMIT 1) END AS receipt,
        d.reviews AS rested_reviews, iif(d.role='lead',d.reason,NULL) AS lead_said,
        d.role IS 'checks' AS by_checks, d.not_run, k.owner_because AS checks_because, coalesce(d.owner_files,k.touched,o.touched) AS checks_touched,
        o.result IS NOT NULL AS was_offered, coalesce(o.owner_because,'') AS offer_because,
        coalesce(o.lead_note,'') AS offer_note, coalesce(o.repair,'') AS offer_repair,
        o.result IS NOT NULL AND o.owner_because IS NULL
            AND r.decision IS NULL AND EXISTS (SELECT 1 FROM lead_queue q
                WHERE q.space=r.space AND q.result=r.id) AS with_lead,
        p.review=1 AND p.designs=0 AND NOT EXISTS (SELECT 1 FROM reviews v
            WHERE v.space=p.space AND v.task=p.task) AS asks_scope,
        (SELECT json_group_array(json_array(id,phase,generation,json(outside)))
            FROM (SELECT x.* FROM results x JOIN phases y ON y.space=x.space AND y.id=x.phase
                WHERE x.space=r.space AND y.task=p.task AND y.designs=0 AND p.designs=0
                AND x.files=r.files AND x.publication=r.publication
                AND json_array_length(x.outside)>0 ORDER BY x.rowid)) AS all_outside
        FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN step_yeses b ON b.space=r.space AND b.phase=r.phase AND b.number=r.publication
        LEFT JOIN result_decisions d ON d.space=r.space AND d.result=r.id
        LEFT JOIN result_offers o ON o.space=r.space AND o.result=r.id
        LEFT JOIN check_looks k ON k.space=r.space AND k.result=r.id
        WHERE r.space=?1 AND (?2 IS NULL OR p.task=?2) AND r.superseded=0 ORDER BY r.generation",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut steered = steered(&mut *tx, space, task).await?;
    let mut results = BTreeMap::new();
    for row in &rows {
        let mut result = ResultView::from(row)?;
        result.steered = steered.remove(&result.id);
        results.insert(row.try_get::<String, _>("phase")?, result);
    }
    let rows = sqlx::query(
        "WITH waits_for AS NOT MATERIALIZED (SELECT d.phase, e.at FROM deliveries d
            JOIN events e ON e.space=d.space AND e.seq=d.seq
            WHERE d.space=?1 AND d.state IN ('pending','leased')
            AND e.kind IN ('decision','interpretation','note','design'))
        SELECT f.*, p.name, p.designs,
        (SELECT min(at) FROM waits_for m WHERE m.phase=f.phase) AS told_at,
        (SELECT max(at) FROM waits_for m WHERE m.phase=f.phase) AS told_last
        FROM phase_facts f JOIN phases p ON p.space=f.space AND p.id=f.phase
        WHERE f.space=?1 AND f.task IS NOT NULL AND (?2 IS NULL OR f.task=?2) ORDER BY f.position",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut tried = tries::all(&mut *tx, space, task).await?;
    let mut after = views(&mut *tx, space, task).await?;
    let mut tasks: BTreeMap<String, Vec<PhaseSummary>> = BTreeMap::new();
    for row in &rows {
        let id: String = row.try_get("phase")?;
        let status = PhaseFacts::from(row, Some(look))?.status;
        let yes = look.beforehand(row.try_get("task")?);
        let had = tried.remove(&id).unwrap_or_default();
        let request = match yes.filter(|_| status == Status::Result) {
            Some(yes) => Some(request_checks::of_step(&mut *tx, space, yes, &id).await?),
            None => None,
        };
        let after_limit = view(status, after.remove(&id));
        let repair_stop = if let Some(limit) = &after_limit {
            match limit.next {
                crate::NextAfterLimit::Asks(crate::WhyAsks::Review(why)) => Some(why),
                _ => None,
            }
        } else if matches!(
            status,
            Status::Stopped | Status::Continue | Status::Waits | Status::Asks
        ) {
            Box::pin(crate::review_requests::repair_stop(
                tx,
                space,
                row.try_get("task")?,
                &id,
                row.try_get("generation")?,
                None,
            ))
            .await?
        } else {
            None
        };
        let phase = PhaseSummary {
            repair_stop,
            tries: tries::view(&mut *tx, space, yes, &id, status, had).await?,
            checks_first: looks_first(&mut *tx, space, yes, &id, status).await?,
            confirming_request_checks: request.as_ref().is_some_and(|one| one.confirming),
            request_place_rest: request.as_ref().and_then(|one| one.place_rest),
            request_checks: request.map_or(Stands::NotThere, |one| one.stands),
            number: row.try_get("place")?,
            line: row.try_get("line")?,
            name: row.try_get("name")?,
            designs: row.try_get("designs")?,
            status,
            told_at: row.try_get("told_at")?,
            told_last: row.try_get("told_last")?,
            run: runs.remove(&id),
            after_limit,
            result: results.remove(&id),
            id,
        };
        tasks.entry(row.try_get("task")?).or_default().push(phase);
    }
    Ok(tasks)
}

/// The questions of a space, of one task, or just one, oldest first.
async fn requests(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    request: Option<&str>,
) -> Result<Vec<RequestView>> {
    let mut words = worded(tx, space, task, request).await?;
    let rows = sqlx::query(
        "SELECT a.* FROM answers a JOIN requests r ON r.space=a.space AND r.id=a.request
        WHERE r.space=?1 AND (?2 IS NULL OR r.task=?2) AND (?3 IS NULL OR r.id=?3)",
    )
    .bind(space)
    .bind(task)
    .bind(request)
    .fetch_all(&mut *tx)
    .await?;
    let (mut decisions, mut interpretations) = (BTreeMap::new(), BTreeMap::new());
    for row in &rows {
        let receipt = Receipt::from(row)?;
        let said = if receipt.decision {
            &mut decisions
        } else {
            &mut interpretations
        };
        said.insert(row.try_get::<String, _>("request")?, receipt);
    }
    let rows = sqlx::query(
        "SELECT r.*, b.revision, t.project, n.account FROM requests r
        JOIN step_yeses b ON b.space=r.space AND b.phase=r.phase AND b.number=r.publication
        JOIN tasks t ON t.space=r.space AND t.id=r.task
        JOIN runs n ON n.space=r.space AND n.phase=r.phase AND n.generation=r.generation
        WHERE r.space=?1 AND (?2 IS NULL OR r.task=?2) AND (?3 IS NULL OR r.id=?3)
        ORDER BY r.rowid",
    )
    .bind(space)
    .bind(task)
    .bind(request)
    .fetch_all(tx)
    .await?;
    let requests = rows.iter().map(|row| {
        let id: String = row.try_get("id")?;
        let decision = decisions.remove(&id);
        let mut all = words.remove(&id).unwrap_or_default();
        let newest = all.pop();
        Ok(RequestView {
            project: row.try_get("project")?,
            task: row.try_get("task")?,
            phase: row.try_get("phase")?,
            generation: row.try_get("generation")?,
            kind: kind_of(row)?,
            state: match row.try_get("state")? {
                "open" => State::Open,
                "answered" if decision.is_some() => State::Decided,
                "answered" => State::Interpreted,
                _ => State::Closed,
            },
            version: row.try_get("version")?,
            with_lead: row.try_get("with_lead")?,
            lead_note: row.try_get("lead_note")?,
            owner_because: row.try_get("owner_because")?,
            blocking: row.try_get("blocking")?,
            requested_scope: row.try_get("requested_scope")?,
            section: row.try_get("section")?,
            publication: row.try_get("publication")?,
            revision: row.try_get("revision")?,
            account: row.try_get("account")?,
            asked_at: row.try_get("asked_at")?,
            worded: newest.expect("a question is saved with its wording"),
            original: all.into_iter().next(),
            decision,
            interpretation: interpretations.remove(&id),
            closed_by: row.try_get("closed_by")?,
            id,
        })
    });
    requests.collect()
}

/// Every wording of those questions, oldest first, by question.
async fn worded(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    request: Option<&str>,
) -> Result<BTreeMap<String, Vec<Worded>>> {
    let rows = sqlx::query(
        "SELECT o.* FROM responses o JOIN requests r ON r.space=o.space AND r.id=o.request
        WHERE r.space=?1 AND (?2 IS NULL OR r.task=?2) AND (?3 IS NULL OR r.id=?3)
        ORDER BY o.position",
    )
    .bind(space)
    .bind(task)
    .bind(request)
    .fetch_all(&mut *tx)
    .await?;
    type Offered = (Vec<String>, Vec<(String, String)>);
    let mut offered: BTreeMap<(String, i64), Offered> = BTreeMap::new();
    for row in &rows {
        let wording = (row.try_get("request")?, row.try_get("wording")?);
        let (ids, options) = offered.entry(wording).or_default();
        ids.push(row.try_get("id")?);
        options.push((row.try_get("label")?, row.try_get("consequence")?));
    }
    let rows = sqlx::query(
        "SELECT w.* FROM wordings w JOIN requests r ON r.space=w.space AND r.id=w.request
        WHERE r.space=?1 AND (?2 IS NULL OR r.task=?2) AND (?3 IS NULL OR r.id=?3)
        ORDER BY w.number",
    )
    .bind(space)
    .bind(task)
    .bind(request)
    .fetch_all(tx)
    .await?;
    let mut found: BTreeMap<String, Vec<Worded>> = BTreeMap::new();
    for row in &rows {
        let request: String = row.try_get("request")?;
        let number = row.try_get("number")?;
        let (responses, options) = offered
            .remove(&(request.clone(), number))
            .unwrap_or_default();
        found.entry(request).or_default().push(Worded {
            number,
            by_lead: row.try_get("by_lead")?,
            wording: Wording::from(row, options)?,
            responses,
        });
    }
    Ok(found)
}

/// Rows of one task, grouped by the phase they belong to.
async fn by_phase<T>(
    tx: &mut SqliteConnection,
    sql: &'static str,
    (space, task): (&str, &str),
    read: impl Fn(&SqliteRow) -> Result<T>,
) -> Result<BTreeMap<String, Vec<T>>> {
    let rows = sqlx::query(sql)
        .bind(space)
        .bind(task)
        .fetch_all(tx)
        .await?;
    let mut found: BTreeMap<String, Vec<T>> = BTreeMap::new();
    for row in &rows {
        found
            .entry(row.try_get("phase")?)
            .or_default()
            .push(read(row)?);
    }
    Ok(found)
}

const RUNS: &str = concat!(
    "SELECT r.*, b.revision, w.automatic, w.own_logins, ",
    settled!(),
    " AS settled, ",
    models!(),
    ", ",
    interrupt!(),
    "
    FROM runs r JOIN workers w USING(space,phase,generation)
    JOIN phases p ON p.space=r.space AND p.id=r.phase
    JOIN step_yeses b ON b.space=r.space AND b.phase=r.phase AND b.number=r.publication
    WHERE r.space=?1 AND p.task=?2 ORDER BY r.generation DESC"
);

/// An accepted result keeps its checks when another list takes their place.
const CHECKS: &str = "WITH kept AS (SELECT r.phase, c.key AS place, c.value AS item
        FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN result_checks k ON k.space=r.space AND k.result=r.id, json_each(k.checks) c
        WHERE r.space=?1 AND p.task=?2 AND r.decision='accepted' AND r.superseded=0)
    SELECT phase, place, name, state, attempt, output, counts FROM check_states s
    WHERE space=?1 AND task=?2 AND NOT EXISTS (SELECT 1 FROM results r
        JOIN result_checks k ON k.space=r.space AND k.result=r.id
        WHERE r.space=s.space AND r.phase=s.phase AND r.decision='accepted' AND r.superseded=0)
    UNION ALL SELECT phase, place, json_extract(item,'$[0]'), json_extract(item,'$[1]'),
        json_extract(item,'$[2]'), json_extract(item,'$[3]'), 0 FROM kept
    ORDER BY place";

const EVIDENCE: &str = "SELECT e.*, s.files, f.files IS s.files AND EXISTS (
        SELECT 1 FROM attempt_saves a WHERE a.space=e.space AND a.phase=e.phase
        AND a.number=e.save) AS current,
        (SELECT r.id FROM results r WHERE r.space=e.space AND r.phase=e.phase AND r.save>=e.save
        AND (w.undone_after IS NULL OR r.generation<=w.undone_after)
        ORDER BY r.save, r.generation LIMIT 1) AS result
    FROM evidence e JOIN phase_facts f ON f.space=e.space AND f.phase=e.phase
    JOIN saves s ON s.space=e.space AND s.phase=e.phase AND s.number=e.save
    JOIN workers w ON w.space=s.space AND w.phase=s.phase AND w.generation=s.generation
    WHERE e.space=?1 AND f.task=?2 ORDER BY e.id";

macro_rules! earlier_approval {
    () => {
        "e.revision<>(SELECT coalesce(max(b.number),0)
        FROM step_yeses b WHERE b.space=p.space AND b.phase=p.id)"
    };
}

/// A check's result says nothing once the same check ended again for this phase. What a check
/// printed is left out if another command ran under its name since.
const WAITING: &str = concat!("SELECT d.phase, d.id, e.kind, e.key, e.value, e.author, e.at, ", note_fate!(), ",
    coalesce(o.consequence,'') AS consequence, coalesce(k.output,'') AS output,
    iif(e.kind='check_changed',e.revision,'') AS ran_on,
    e.kind='note' AND ", earlier_approval!(), " OR
    e.kind='design' AND e.value<>(SELECT max(b.number) FROM step_yeses b
        WHERE b.space=p.space AND b.phase=p.id) AS outdated
    FROM deliveries d JOIN events e ON e.space=d.space AND e.seq=d.seq
    LEFT JOIN answers a ON a.space=d.space AND a.request=e.artifact AND a.kind=e.kind
    LEFT JOIN responses o ON o.space=a.space AND o.id=a.response
    JOIN phases p ON p.space=d.space AND p.id=d.phase
    LEFT JOIN checks k ON e.kind='check_changed' AND k.space=d.space AND k.project=p.project
        AND k.files=e.revision AND k.name=e.key AND k.state=e.value
        AND NOT EXISTS (SELECT 1 FROM check_commands m JOIN checks_of o
            ON o.space=m.space AND o.task=p.task WHERE m.space=k.space AND m.project=k.project
            AND m.files=k.files AND m.name=k.name
            AND m.item NOT IN (SELECT value FROM json_each(o.list)))
    WHERE d.space=?1 AND p.task=?2 AND d.state IN ('pending','leased')
    AND NOT (e.kind='check_changed' AND EXISTS (
        SELECT 1 FROM deliveries l JOIN events n ON n.space=l.space AND n.seq=l.seq
        WHERE l.space=d.space AND l.phase=d.phase AND l.seq>d.seq
        AND n.connection IS NULL AND n.kind=e.kind AND n.key=e.key))
    AND e.connection IS NULL AND e.kind IN ('decision','interpretation','note','design','check_changed')
    ORDER BY e.kind='check_changed', ", place!());

const JOINED: &str =
    "SELECT j.*, CAST(round(unixepoch(j.at,'subsec')*1000) AS INTEGER) AS joined_at,
    EXISTS (SELECT 1 FROM results r WHERE r.space=j.space AND r.phase=j.phase
        AND r.save>=j.save) AS settled
    FROM joined j JOIN current_saves s ON s.space=j.space AND s.phase=j.phase AND s.number=j.save
    JOIN phases p ON p.space=j.space AND p.id=j.phase
    WHERE j.space=?1 AND p.task=?2 ORDER BY j.save";

/// What was said to a worker, and whether it still counts.
macro_rules! said {
    () => {
        concat!(
            "SELECT d.phase, p.name, d.id, e.kind, e.key, e.value, e.author, e.at,
    coalesce(q.publication,cast(e.revision AS INTEGER)) AS publication, ",
            note_fate!(),
            ",
    coalesce(o.consequence,'') AS consequence, '' AS output, '' AS ran_on,
    e.kind='note' AND (d.generation<=p.redo_after OR ",
            earlier_approval!(),
            ") AS outdated
    FROM deliveries d JOIN events e ON e.space=d.space AND e.seq=d.seq
    JOIN phases p ON p.space=d.space AND p.id=d.phase
    LEFT JOIN requests q ON q.space=d.space AND q.id=e.artifact
    LEFT JOIN answers a ON a.space=d.space AND a.request=e.artifact AND a.kind=e.kind
    LEFT JOIN responses o ON o.space=a.space AND o.id=a.response
    WHERE d.space=?1 AND e.connection IS NULL
    AND (e.kind='note' OR e.kind IN ('decision','interpretation') AND q.generation>p.redo_after
        AND q.publication=(SELECT max(b.number) FROM step_yeses b
            WHERE b.space=q.space AND b.phase=q.phase))
    AND NOT (e.kind='interpretation' AND EXISTS (SELECT 1 FROM answers n
        WHERE n.space=d.space AND n.request=e.artifact AND n.kind='decision'))
    "
        )
    };
}

/// A worker marks a message as handled by itself, and that is no proof. So what was said stays
/// readable until the owner accepted a result of the worker that took it up, or of a later one. It
/// does not come back if that result is reopened: it was fulfilled once, and the owner says what is
/// wrong now. An answer that decides nothing any more is left out, and an old note is marked.
const TAKEN_UP: &str = concat!(
    said!(),
    "AND p.task=?2 AND d.state='done' AND d.generation > coalesce((SELECT max(r.generation) FROM results r
        WHERE r.space=d.space AND r.phase=d.phase AND r.decision='accepted'),0)
    ORDER BY ",
    place!()
);

/// The same for an agent that takes over the work of another one in the middle of a phase of the
/// workflow: what that one heard in all its steps, also if a result was accepted since. What it heard for
/// work that is undone now is outdated, and what it heard for another change is not about this one. An agent
/// can work by what it got and never name it as handled, and nobody hands it out again once its step is over.
/// This step itself does that. A step with an agent of its own gets nothing of this.
const TOLD_BEFORE: &str = concat!(
    "SELECT * FROM (",
    said!(),
    "AND (d.state='done' OR d.state='leased' AND d.phase<>?2)
    AND (p.shares_agent=1 OR p.id<>?2) AND p.id IN (SELECT step FROM one_agent WHERE space=?1 AND phase=?2)
    AND (p.line IS NULL OR p.line=(SELECT line FROM phases WHERE space=?1 AND id=?2))
    ORDER BY ",
    place!(),
    ") WHERE outdated=0"
);

/// By step, what the owner said there, for whoever works on a later one: it can have changed what is right, and
/// the design does not say so. What the Lead said decides nothing and is left out, or it would steer a review.
const TOLD_THERE: &str = concat!(
    "SELECT * FROM (",
    said!(),
    "AND p.task=?2 AND e.kind<>'interpretation' AND d.state IN ('done','leased') ORDER BY ",
    place!(),
    ") WHERE outdated=0"
);

async fn with_files(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    evidence: impl Iterator<Item = &mut EvidenceView>,
) -> Result<()> {
    let rows = sqlx::query(
        "SELECT f.* FROM evidence_files f JOIN evidence e ON e.id=f.evidence
        JOIN phases p ON p.space=e.space AND p.id=e.phase WHERE e.space=? AND p.task=?",
    )
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await?;
    let mut files = HashMap::new();
    for row in &rows {
        let of: (i64, bool) = (row.try_get("evidence")?, row.try_get("before")?);
        files.insert(of, FileView::from(row)?);
    }
    for one in evidence {
        one.file = files.remove(&(one.id, false));
        one.before = files.remove(&(one.id, true));
    }
    Ok(())
}

async fn phases(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<Vec<PhaseView>> {
    let of = (space, task);
    let mut runs = by_phase(tx, RUNS, of, RunView::from).await?;
    let mut checks = by_phase(tx, CHECKS, of, CheckView::from).await?;
    let mut evidence = by_phase(tx, EVIDENCE, of, EvidenceView::from).await?;
    with_files(tx, space, task, evidence.values_mut().flatten()).await?;
    let mut waiting = by_phase(tx, WAITING, of, MessageView::from).await?;
    let mut joined = by_phase(tx, JOINED, of, |row| {
        Ok((JoinedView::from(row)?, row.try_get::<i64, _>("joined_at")?))
    })
    .await?;
    let mut taken_up = by_phase(tx, TAKEN_UP, of, MessageView::from).await?;
    let rows = sqlx::query(
        "SELECT f.*, p.purpose, p.proof, p.read_only, p.review, p.part_of, p.shares_agent, p.designs,
        p.skills, s.note AS save_note, s.at AS save_at,
        (SELECT CAST(round(unixepoch(first.started_at,'subsec')*1000) AS INTEGER)
            FROM runs first WHERE first.space=f.space AND first.phase=f.phase
            AND first.generation>p.redo_after ORDER BY first.generation LIMIT 1) AS began_at,
        w.state='fenced' AS fenced, w.own_logins, w.stopped, w.automatic,
        (SELECT o.let_go FROM ran_on o WHERE o.space=f.space AND o.phase=f.phase
            AND o.generation=f.generation) AS had_process,
        r.aside_files IS NOT NULL AS edits_kept,
        EXISTS (SELECT 1 FROM unsettled u WHERE u.space=f.space AND u.task=f.task
            AND u.phase<>f.phase) AS other_runs,
        n.id AS last_result, n.note AS decision_note, n.publication AS decided_under,
        iif(n.decision='accepted' AND n.superseded=0,NULL,n.decision) AS returned,
        CASE WHEN n.decision='accepted' AND n.superseded AND NOT EXISTS (
            SELECT 1 FROM events e WHERE e.space=f.space AND e.artifact=f.phase
            AND e.connection IS NULL AND e.kind='note' AND e.key=n.id)
        THEN (SELECT c.what FROM commands c WHERE c.space=f.space AND c.about=n.id
            AND c.what LIKE '[[\"reopen\",%' LIMIT 1) END AS old_reopen
        FROM phase_facts f JOIN phases p ON p.space=f.space AND p.id=f.phase
        LEFT JOIN results n ON n.rowid=(SELECT last.rowid FROM results last
            WHERE last.space=f.space AND last.phase=f.phase AND last.generation>p.redo_after
            ORDER BY last.generation DESC LIMIT 1)
        LEFT JOIN saves s ON s.space=f.space AND s.phase=f.phase AND s.number=f.save
        LEFT JOIN workers w ON w.space=f.space AND w.phase=f.phase AND w.generation=f.generation
        LEFT JOIN runs r ON r.space=f.space AND r.phase=f.phase AND r.generation=f.generation
        WHERE f.space=? AND f.task=? ORDER BY f.position",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let board = Board::if_asked(tx, space, task).await?;
    let words = board.as_ref().map(Board::words).unwrap_or_default();
    let look = board.as_ref().map(|board| board.look(&words));
    let mut can_follow = vec![];
    let phases = rows.iter().map(|row| {
        let facts = PhaseFacts::from(row, look.as_ref())?;
        let id: String = row.try_get("phase")?;
        let old = match row.try_get("fenced")? {
            Some(true) => Some(fenced(row)?),
            _ => None,
        };
        // A result or a question waits for the owner, not for another worker.
        let old = old.filter(|_| {
            matches!(
                facts.status,
                Status::Stopped | Status::Continue | Status::Waits
            )
        });
        let may_start = [
            Status::Ready,
            Status::Stopped,
            Status::Continue,
            Status::Waits,
        ]
        .contains(&facts.status);
        // Also for one that has to wait, because the owner can let it start by itself before.
        if !matches!(facts.status, Status::Done | Status::LeftOut) {
            can_follow.push((id.clone(), row.try_get("publication")?));
        }
        let other_runs = may_start && row.try_get("other_runs")?;
        let waiting = waiting.remove(&id).unwrap_or_default();
        let taken_up = taken_up.remove(&id).unwrap_or_default();
        let returned = returned_note(row, waiting.iter().chain(&taken_up))?;
        let (joined, at) = joined.remove(&id).and_then(|mut all| all.pop()).unzip();
        Ok(PhaseView {
            purpose: row.try_get("purpose")?,
            proof: row.try_get("proof")?,
            read_only: row.try_get("read_only")?,
            review: row.try_get("review")?,
            part_of: row.try_get("part_of")?,
            shares_agent: row.try_get("shares_agent")?,
            designs: row.try_get("designs")?,
            same_agent: None,
            skills: from_json(row.try_get("skills")?)?,
            base: facts.started_from,
            base_since: at.or(row.try_get("began_at")?),
            blocked: (old.and_then(|old| {
                may_replace(old, Disposition::EligibleForDispatch, Asker::Owner).err()
            }))
            .or(other_runs.then_some(Blocked::OtherPhaseRuns)),
            runs: runs.remove(&id).unwrap_or_default(),
            save: match facts.files {
                Some(commit) => Some(SaveView {
                    number: facts.save,
                    commit,
                    note: row.try_get("save_note")?,
                    at: row.try_get("save_at")?,
                }),
                None => None,
            },
            checks: checks.remove(&id).unwrap_or_default(),
            evidence: evidence.remove(&id).unwrap_or_default(),
            returned,
            waiting,
            taken_up,
            went_ahead: facts.went_ahead,
            joined,
            id,
        })
    });
    let mut phases = phases.collect::<Result<Vec<_>>>()?;
    for (id, publication) in can_follow {
        let same_agent = could_go_on(tx, (space, &id), publication).await?;
        let phase = phases.iter_mut().find(|phase| phase.id == id);
        phase.expect("it is one of them").same_agent = same_agent;
    }
    Ok(phases)
}

/// A new reopening can be under a later approval than the result. Only its own note counts.
/// Before notes named the result, the upgrade to data 58 marked every pending note and no handled
/// one. Check those words against the recorded decision instead of trusting that marker.
fn returned_note<'a>(
    row: &SqliteRow,
    notes: impl Iterator<Item = &'a MessageView>,
) -> Result<Option<(Returned, i64)>> {
    let decision = match row.try_get("returned")? {
        Some("sent_back") => Returned::SentBack,
        Some("accepted") => Returned::Reopened,
        _ => return Ok(None),
    };
    let result: &str = row.try_get("last_result")?;
    let publication: i64 = row.try_get("publication")?;
    let current = notes.filter(|m| m.kind == NOTE && !m.outdated);
    let mut earlier = vec![];
    for note in current {
        if note.about == result {
            return Ok(Some((decision, note.id)));
        }
        if note.about.is_empty() || note.about == DECIDED {
            earlier.push(note);
        }
    }
    let reason = match decision {
        Returned::SentBack if row.try_get::<i64, _>("decided_under")? == publication => {
            row.try_get::<String, _>("decision_note")?
        }
        Returned::Reopened => {
            let what = row.try_get::<Option<&str>, _>("old_reopen")?;
            let Some(note) = what.and_then(|s| reopened_with(s, result, publication)) else {
                return Ok(None);
            };
            note
        }
        _ => return Ok(None),
    };
    let mut matches = earlier.into_iter().filter(|m| m.text == reason);
    Ok(match (matches.next(), matches.next()) {
        (Some(note), None) => Some((decision, note.id)),
        _ => None,
    })
}

// The receipt can have a second JSON value for work the owner went on without.
fn reopened_with(what: &str, result: &str, publication: i64) -> Option<String> {
    let mut receipt = serde_json::Deserializer::from_str(what);
    let ((action, id, under), _, note): ((String, String, i64), serde::de::IgnoredAny, String) =
        Deserialize::deserialize(&mut receipt).ok()?;
    (action == "reopen" && id == result && under == publication).then_some(note)
}

fn fenced(row: &SqliteRow) -> Result<Fenced> {
    Ok(Fenced {
        own_logins: row.try_get("own_logins")?,
        stopped: row.try_get("stopped")?,
        automatic: row.try_get("automatic")?,
        had_process: row.try_get("had_process")?,
        edits_kept: row.try_get("edits_kept")?,
    })
}

impl CheckView {
    fn from(row: &SqliteRow) -> Result<Self> {
        Ok(Self {
            name: row.try_get("name")?,
            state: CheckState::named(row.try_get("state")?),
            attempt: row.try_get("attempt")?,
            output: row.try_get("output")?,
            counts: row.try_get("counts")?,
        })
    }
}

impl JoinedView {
    pub(crate) fn from(row: &SqliteRow) -> Result<Self> {
        Ok(Self {
            branch: row.try_get("branch")?,
            commit: row.try_get("start")?,
            work: row.try_get("into_work")?,
            conflicts: from_json(row.try_get("conflicts")?)?,
            taken_back: from_json(row.try_get("taken_back")?)?,
            settled: row.try_get("settled")?,
        })
    }
}

impl EvidenceView {
    fn from(row: &SqliteRow) -> Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            claim: row.try_get("claim")?,
            method: row.try_get("method")?,
            observed: row.try_get("observed")?,
            point: row.try_get("point")?,
            chart: row.try_get("chart")?,
            file: None,
            before: None,
            commit: row.try_get("files")?,
            current: row.try_get("current")?,
            result: row.try_get("result")?,
        })
    }
}

impl MessageView {
    fn from(row: &SqliteRow) -> Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            kind: row.try_get("kind")?,
            about: row.try_get("key")?,
            text: row.try_get("value")?,
            consequence: row.try_get("consequence")?,
            commit: row.try_get("ran_on")?,
            output: row.try_get("output")?,
            outdated: row.try_get("outdated")?,
            author: row.try_get("author")?,
            at: row.try_get("at")?,
            fate: match row.try_get("fate")? {
                Some(fate) => Some(Fate::named(fate, row.try_get("given")?)),
                None => None,
            },
            first: row.try_get("first")?,
            receipt: row.try_get("receipt")?,
            has_it: row.try_get("has_it")?,
        })
    }
}
