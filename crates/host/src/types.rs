//! The contract with the page. Every type here, with its explanations, is also written to
//! `web/src/api/generated.ts`, which is all the page knows about them. See `types/page.rs`.
//! `web/src/api/types.ts` lists the routes.

use serde::{Deserialize, Serialize};

/// Made by the Host. Times are ISO 8601 in UTC.
pub type Id = String;

/// How long the title of a new task can be, counted like the `length` of a string in the page.
pub const LONGEST_TITLE: usize = 200;

/// The same for a design. An older one that is longer can still be corrected, but not grow.
pub const LONGEST_DESIGN: usize = 100_000;

/// The same for a message to the Lead.
pub const LONGEST_MESSAGE: usize = 4_000;

/// How Orchard begins when an agent wants to end before it read what came for it. The page finds
/// these in the log and says for the owner, in calm words, that the agent goes on.
pub const NOT_READ: &str = "A message came for you that you have not read.";

/// The same for a Lead or an agent of a thread that did not answer the owner.
pub const NOT_ANSWERED: &str = "The owner wrote to you and waits for an answer.";

/// What the Host sends. Absent values are left out, because the contract has no `null`.
macro_rules! sent {
    ($($(#[$note:meta])* struct $name:ident {
        $($(#[$field_note:meta])* $field:ident: $type:ty,)*
        $(; $($(#[$maybe_note:meta])* $maybe:ident: $maybe_type:ty,)*)?
    })*) => {$(
        $(#[$note])*
        #[derive(Clone, Debug, PartialEq, Eq, Serialize)]
        #[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $($(#[$field_note])* pub $field: $type,)*
            $($(
                $(#[$maybe_note])*
                #[serde(skip_serializing_if = "Option::is_none")]
                pub $maybe: Option<$maybe_type>,
            )*)?
        }
    )*

    #[cfg(test)]
    fn sent(cfg: &ts_rs::Config) -> Vec<page::Declared> {
        vec![$(page::declared::<$name>(cfg),)*]
    }};
}

/// What a client sends. A field the contract does not have is refused.
macro_rules! received {
    ($($(#[$note:meta])* struct $name:ident {
        $($(#[$field_note:meta])* $field:ident: $type:ty,)*
    })*) => {$(
        $(#[$note])*
        #[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
        #[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub struct $name { $($(#[$field_note])* pub $field: $type,)* }
    )*

    #[cfg(test)]
    fn received(cfg: &ts_rs::Config) -> Vec<page::Declared> {
        vec![$(page::declared::<$name>(cfg),)*]
    }};
}

macro_rules! words {
    ($($(#[$note:meta])* enum $name:ident { $($word:ident,)* })*) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[cfg_attr(test, derive(ts_rs::TS))]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($word,)* }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$word,)*];
        }
    )*

    #[cfg(test)]
    fn words(cfg: &ts_rs::Config) -> Vec<page::Declared> {
        vec![$(page::declared::<$name>(cfg),)*]
    }};
}

#[path = "types/artifacts.rs"]
mod artifacts;
#[cfg(test)]
#[path = "types/page.rs"]
pub(crate) mod page;
#[path = "types/rollouts.rs"]
mod rollouts;

pub use artifacts::*;
pub use rollouts::*;

words! {
    /// What Orchard can do without a tap. `answer` is any words on a pull request, `flag` is more people for
    /// a flag, and `outside` is whatever else a rule does there.
    enum KeptAction {
        Start,
        Accept,
        Push,
        Open,
        Answer,
        Merge,
        Flag,
        Outside,
    }

    enum KeptAt {
        Workflow,
        Task,
        Space,
        Project,
        Initiative,
    }

    /// Shown in the Inbox and beside every phase. Worked out by the Host from facts.
    ///
    /// - `blocked`: its design is not approved, an earlier phase is not done, or it waits for
    ///   another task. See `blockedBy`.
    /// - `ready`: can be started.
    /// - `asks`: an open question. See `Task.requests`.
    /// - `stopped`: the worker ended without a result or a question.
    /// - `continue`: an answer, a note or a new design waits for the next worker.
    /// - `result`: a result waits for the owner.
    /// - `left_out`: the owner went on without it. See `Task.leftOut`.
    /// - `waits`: its agent ended its run to wait for news of an artifact. See `Phase.waitsFor`.
    enum PhaseStatus {
        Blocked, Ready, Working, Asks, Stopped, Continue, Result, Done, LeftOut, Waits,
    }
    /// Whose words a pack is made of. `folder` is one that the owner gave with `--packs`.
    enum PackFrom { Orchard, Bundle, Folder, }
    enum FolderKind { Bundle, Pack, Kind, }
    /// Where a whole task stands. Only `done` and `dropped` are finished.
    ///
    /// - `open`: a phase is neither accepted nor left out.
    /// - `on_its_way`: accepted, but nobody said that it is merged, or on for everyone if it has a
    ///   flag.
    enum TaskStage { Open, OnItsWay, Done, Dropped, }
    /// Where one of several changes of a task stands.
    ///
    /// - `waits`: for the change that it stands on, or for its turn.
    /// - `working`: the agent of the task works on this one now.
    /// - `yours`: one of its steps waits for the owner.
    /// - `accepted`: all of its steps are, and nobody said that it is merged.
    /// - `out`: the design does not have it any more, so nobody works on it. What is open stays open.
    enum ChangeState { Waits, Working, Yours, Accepted, Merged, Out, }
    /// What of a task waits. `merging` can wait only in words, because the owner merges.
    enum StepKind { Designing, Phase, Merging, }
    /// What a workflow can leave to the owner: all steps of one of its phases, or one step.
    enum OptionalPart { Phase, Step, }
    /// In the order in which a task reaches them.
    enum Point { DesignApproved, Accepted, Merged, FlagSome, FlagEveryone, Done, }
    /// - `unknown`: nobody who can be read says so. A step waits for it all the same.
    /// - `dropped`: it will not happen, because that task was dropped.
    /// - `no_flag`: that task has no flag, so it never has this point.
    enum PointRead { Reached, NotYet, Unknown, Dropped, NoFlag, }
    enum SaidBy { Repository, Connector, Owner, }
    /// - `empty`: no task, or all of them were dropped.
    /// - `asks`: nothing in it is open. The owner is asked whether it is complete.
    /// - `open_again`: the owner opened it again and nothing got done since, so it does not ask.
    /// - `completing`: confirmed, and a worker in `running` has not stopped yet.
    enum InitiativeState { Empty, UnderWay, Asks, OpenAgain, Completing, Completed, }
    enum PartKind { Extension, Kind, Connector, }
    /// `open` waits for the owner. A newer list of the Lead takes its place.
    enum ProposalState { Open, Accepted, Declined, }
    enum LimitField { Tasks, Tokens, Review, }
    enum LeadStatus { Idle, Working, Stopped, }
    /// The pictures that Orchard draws for a project. None of them says anything about a state.
    enum ProjectIcon {
        Box, Rocket, Globe, Bolt, Shield, Mountain, Card, Flask, Leaf, Book, Wrench, Chart, Star, Compass,
        Terminal, Heart, Camera, Music, Home, Folder,
    }
    /// Whose turn it is in a thread, and its place in a list.
    ///
    /// - `yours`: the agent answered, asks something or failed, and the owner put it away neither for a
    ///   while nor for good.
    /// - `working`: an agent is at work.
    /// - `snoozed`: away until `Thread.until`.
    /// - `settled`: away until the owner takes it back.
    enum ThreadPlace { Yours, Working, Snoozed, Settled, }
    enum Ending { Finished, Asked, Stopped, Failed, Lost, }
    /// What evidence shows. `data` is JSON and `table` a CSV.
    enum EvidenceSort { Picture, Video, Text, Table, Data, Page, }
    enum ChartKind { Line, Bar, }
    enum CheckState { Waiting, Running, Pass, Fail, Cancelled, Skipped, Unknown, }
    /// - `starting`: there is no link yet, or Orchard has to look again whose program answers.
    /// - `open`: `address` leads to the page.
    /// - `stopping`: Orchard ends its programs and removes its copy.
    /// - `ended`: nothing of it runs any more, unless `why` says so.
    enum PreviewState { Starting, Open, Stopping, Ended, }
    /// What something on the disk is for. They come in this order.
    ///
    /// - `projects`: Orchard's own copies of the projects with every save, the Lead's notes and the edits
    ///   of threads. It can be the only copy.
    /// - `working`: the folders of agents and checks, what a tool keeps so that the same agent can go on,
    ///   and what tools wrote about bad ends. All of it goes by itself.
    /// - `record`: tasks, conversations, logs and evidence.
    /// - `kept`: folders with something that no save can hold. The owner decides about them.
    /// - `downloads`: what the owner prepared for checks.
    /// - `copies`: Orchard's copies of folders that threads read.
    /// - `before`: the way back from an update, and what going back left.
    /// - `other`: everything else in Orchard's folder, also what the owner put there.
    enum StorageOf { Projects, Working, Record, Kept, Downloads, Copies, Before, Other, }
    /// What a tap can clear, because it can be made again. The owner's command brings `downloads` back, and
    /// Orchard a `copy` by itself.
    enum Clears { Downloads, Copy, }
    enum ResultVerdict { Accepted, SentBack, }
    /// - `clear`: nothing has to be repaired before going on.
    /// - `findings`: something has to be, or could not be checked. `gaps` and `findings` name each one.
    enum ReviewWord { Clear, Findings, }
    /// Whether a change stayed inside the design that the owner approved.
    ///
    /// - `unknown`: the reviewer did not say, or it was before they were asked. That is no yes.
    enum ReviewScope { Inside, Outside, Unknown, }
    /// - `yes`: somebody did.
    /// - `unknown`: Orchard cannot tell.
    enum SteeredWord { Yes, Unknown, }
    /// - `blocks`: it must not be taken like this.
    /// - `matters`: it should be repaired.
    /// - `small`: it can stay, also beside the word `clear`.
    enum Weight { Blocks, Matters, Small, }
    /// What the agent whose work was reviewed says. Nobody checked it.
    ///
    /// - `repaired`: what it handed in next has it.
    /// - `not_followed`: it decided against it, and said why.
    /// - `answered`: only in a change. It answered what the owner asked, and the finding is still open.
    enum FindingBecame { Repaired, NotFollowed, Answered, }
    /// What the owner wants of the agent that made the change. `ask` needs words.
    enum FindingChoice { Follow, SetAside, Ask, }
    /// `lead_when_sure` is the Lead, and the owner if something hints at a doubt.
    enum SuggestedWho { LeadWhenSure, Lead, }
    enum PaceIs { Under, On, Over, }
    enum AcceptNeed { ChecksPassed, IndependentReview, }
    /// `lead_when_sure` is the Lead, and the owner as soon as something speaks against it.
    enum AcceptWho { Owner, LeadWhenSure, }
    /// Whether the workflow is still what the owner saw when they set who accepts.
    ///
    /// - `changed`: new tasks ask the owner for everything. Tasks from before keep the setting.
    /// - `gone`: no pack has it any more. Tasks from before keep the setting.
    enum SinceSet { Same, Changed, Gone, }
    /// Why no question and no result ever reaches a Lead by itself, until the owner changes that.
    ///
    /// - `plan`: the terms of its Claude plan. Only another account helps.
    /// - `spent`: the account's budget is used up.
    /// - `no_budget`: the owner set none for the account.
    /// - `account_asks`: work on the account never starts by itself, as the owner chose.
    /// - `lead_asks`: this Lead never starts by itself, as the owner chose.
    /// - `check_sign_in`: check the sign-in in the Lead setting.
    enum OnlyByTap { Plan, Spent, NoBudget, AccountAsks, LeadAsks, CheckSignIn, }
    /// `artifact` is news of a linked artifact, in the words of its artifact type and of others.
    enum MessageKind { Decision, Interpretation, Note, Check, Design, Question, Artifact, }
    enum HelpKind { Clarification, Decision, Permission, Dependency, Environment, Failure, }
    enum HelpState { Open, Answered, Closed, }
    enum With { Lead, Owner, }
    enum AnswerKind { Decision, Interpretation, }
    /// `waits` is for the Lead's next look or its next run, so a Lead at work did not read it yet.
    /// `with_lead` means that the run that goes on got it. One that the owner took back is `answered`.
    enum TalkState { Waits, WithLead, Answered, }
    /// What became of the owner's words to an agent, as far as anybody can say.
    ///
    /// - `waits`: no agent got them.
    /// - `got`: the agent at work asked for its messages and got them. It did not say more yet.
    /// - `read`: an agent answered them, or marked them as handled.
    /// - `unsure`: an agent got them and said nothing about them. They wait for whoever works next.
    /// - `may_work`: the same, but nobody has confirmed yet that this agent has ended.
    /// - `unknown`: they are from before Orchard wrote down what an agent got. They wait like `unsure`.
    /// - `taken_back`: the owner took them back before any agent got them. Their text is empty.
    enum FateState { Waits, Got, Read, Unsure, MayWork, Unknown, TakenBack, }
    /// What the owner had before them when they wrote to a Lead.
    enum AboutKind { Task, Question, Result, Artifact, }
    /// - `refreshed`: the Lead begins anew. No later run gets what stands above, except what still has
    ///   no answer.
    /// - `changed`: the owner chose another Lead, or none.
    enum MarkKind { Refreshed, Changed, }
    /// Who wrote in a thread.
    enum Speaker { Owner, Agent, }
    /// `paused` would need the owner, but its project is paused. So it waits there and asks nobody.
    enum Section { NeedsYou, Working, Waiting, Settled, Paused, }
    /// `pull_request` is one that did not get to the end. It waits for Finish or for another one.
    /// `to_open` is accepted work whose pull request nobody but the owner opens, or adds to. `detail` says
    /// which of the two.
    /// `to_merge` is an accepted pull request ready for the owner to merge.
    /// `to_settle` is accepted work that GitHub calls merged and that Orchard does not find. Only the
    /// owner can say whether it is in.
    /// `wish` is a pull request that somebody else wants to open for accepted work, see `Task.wish`.
    /// `action` is one of an artifact that waits for the owner's yes, or of which nobody knows whether
    /// it happened. `news` is what somebody wrote there, which goes to no agent before the owner sends
    /// it. `rollout` is a flag that stands still until the owner answered, see `Task.rollouts`.
    enum InboxKind {
        Question, Result, Stopped, Continue, AcceptBrief, ApproveDesign, Start, Working, Waiting, LeadAnswered,
        Done, Branch, PullRequest, Action, News, Wish, ToOpen, Rollout, ToSettle, ToMerge,
    }
    /// `changed`: somebody reviewed a version before it, and the owner can approve this one all the same.
    /// `never`: no review of a design for this brief is complete, see `Designing.needsReview`.
    enum Unreviewed { Changed, Never, }
    /// - `later`: its checks still run. If one fails, the work goes back.
    /// - `again`: it goes back as soon as it can.
    /// - `interrupted`: the run of a try ended for another reason. Continue goes on within the same try.
    /// - `owner`: a try could answer it, and Orchard does not try again.
    enum TryStep { Later, Again, Interrupted, Owner, }
    enum DeliveryState { Waiting, Delivered, Failed, }
    enum AccountKind { StandIn, Codex, Antigravity, Claude, }
    enum Budget { NotSet, NoLimit, Left, Spent, }
    /// Who pays for a run, as far as the Host knows it now.
    ///
    /// - `plan`: the owner's own plan at the maker of the tool, as the tool said last.
    /// - `by_use`: each run costs money.
    /// - `nobody`: a script, which asks no model.
    /// - `unknown`: nothing says it, such as before the first answer, of a tool that is signed out, or of an
    ///   account that a plugin used to run.
    enum Billed { Plan, ByUse, Nobody, Unknown, }
    /// The two amounts an owner can choose in the MVP.
    enum BudgetChoice { NotSet, NoLimit, }
    enum Starts { Ask, Balanced, }
    /// What follows when a run on a task ended at the limit of its account.
    ///
    /// - `reset`: the same agent goes on when the limit starts again.
    /// - `lighter`: it goes on at once with another model of the same account.
    /// - `backup`: it goes on at once on another account. A new agent begins there, with the brief and
    ///   what was saved.
    enum LimitStep { Reset, Lighter, Backup, }
    /// - `goes_on`: by itself, as soon as nothing is in the way of it.
    /// - `taps`: the owner starts it at the account that they chose for this.
    /// - `asks`: the owner decides, whatever they chose. `says` has the reason.
    enum NextAtLimit { GoesOn, Taps, Asks, }
    /// `half` did not get to the end. It goes on only with Finish. Of one that was `opened`,
    /// `stands` says how it is now.
    enum SendingState { Sending, Half, Opened, }
    enum AcceptanceKind { Action, Start, Finish, Exposure, Open, Draft, Add, Merge, Queued, AutoMerge, Uncertain, Merged, Send, SendDraft, }
    enum Stands { Open, Closed, Merged, }
    /// Who wants to open a pull request. `rule` means that nobody asked: a right of the owner lets it
    /// happen by itself, and something spoke against it.
    enum WishBy { Agent, Lead, Rule, }
    /// - `waits`: not all of the task is accepted yet.
    /// - `asks`: the owner can send it now, or decline it.
    /// - `old`: the work or the way it is opened is another one since. Nobody can send it.
    enum WishState { Waits, Asks, Old, }
    /// `program` can be run, and `ordinary` cannot be run any more.
    enum FileKind { Program, Ordinary, Link, }
    /// Whose repository the branch of a pull request is in. In the project's `place` only people
    /// with the right to do so can push. An `own_copy` belongs to the same owner, and anybody can
    /// have an `others_copy`.
    enum Whose { Place, OwnCopy, OthersCopy, }
    enum FileWas { Added, Changed, Removed, }
    /// A `submodule` is only the name of a commit elsewhere. Orchard brings nothing of that.
    enum FileHolds { Ordinary, Program, Link, Submodule, }
    /// `room` is what the program in the closed room of a run printed. It is no agent. Most of it only
    /// helps to find a fault, so it is no problem by itself.
    enum LogKind { Said, Ran, Edited, Orchard, Room, Problem, }
    /// - `call`: a tool of an MCP server, also Orchard's own.
    /// - `helper`: another agent that this one started.
    /// - `thought`: what it wrote down for itself.
    /// - `other`: Orchard does not know this tool. `given` and `got` are all there is.
    enum AgentDoes { Command, Read, Edit, Search, Call, Plan, Helper, Thought, Other, }
    enum AgentStepState { Running, Done, Failed, }
    enum Priority { Low, Normal, High, Urgent, }
    /// Who says what a priority is. `nobody` means that it is the normal one.
    enum PriorityFrom { Own, Initiative, Project, Nobody, }
    /// What the owner sees first.
    ///
    /// - `blocking`: what holds up more tasks, then the priority, then the oldest.
    /// - `priority`: the priority, then what holds up more tasks, then the oldest.
    enum Sorted { Blocking, Priority, Oldest, }
    /// What a line of the inbox is about, and whose ID it has. `list` and `lead` have the project's,
    /// and `draft` the number of the draft.
    enum LineOf { Item, Initiative, List, Lead, Thread, Draft, }
    /// `outdated` means that what was on screen is no longer current.
    /// `busy` means that the same can work in a moment.
    enum Problem { SignedOut, Forbidden, NotFound, Invalid, Outdated, Blocked, Busy, Failed, }
    enum Verdict { Accept, OnlyAccept, SendBack, }
}

sent! {
    struct Session {
        signed_in: bool,
        ;
        owner: String,
        /// Only in the answer to signing in. Keep it and send it as `X-Orchard-Page-Key` with every
        /// request. The cookie alone opens nothing.
        page_key: String,
        /// Only stand-ins work here, and everything is gone when Orchard stops.
        demo: bool,
        /// Higher than for every session that began before this one, unless the computer's clock was
        /// set back and Orchard started again between the two. A browser cannot order them itself,
        /// because what it remembers can be thrown away.
        began: i64,
        /// The owner signed out of the session whose cookie and key came with this. Any other end
        /// is not said. This one is forgotten when the session would have run out, after several
        /// newer ones, and when Orchard stops.
        left: bool,
    }

    /// A task has its initiative's, and that has its project's, unless it says its own.
    struct Ranked { level: Priority, from: PriorityFrom, }

    struct Project {
        id: Id,
        name: String,
        identity: ProjectIdentity,
        /// The keys that it had before. They still find its tasks.
        earlier_keys: Vec<String>,
        priority: Ranked,
        /// Absolute path of a local git repository.
        repo: String,
        /// The repository that folder belonged to when the owner connected it. Orchard uses no
        /// other one, even if the folder leads to another one later.
        git: String,
        /// Branch that new work starts from.
        base: String,
        checks: Vec<CheckCommand>,
        open_tasks: i64,
        /// Changes with the base branch and with the branch outside. Only to be sent back with a tap that
        /// lets work start later.
        starts_from: String,
        ;
        limits: ProjectLimits,
        /// Where its work goes outside of this computer. Absent means nowhere.
        upstream: Upstream,
        /// Absent if the owner did not say how.
        how_to_try: HowToTry,
        /// Only if the owner did not say how, and a worker did.
        proposed_to_try: ProposedToTry,
        /// Absolute path of the folder whose downloads every check gets. It may not be there yet.
        prepared: String,
        /// Absent means every question goes to the owner.
        lead: Lead,
        /// What new work in the project runs on unless its task or its phase had another one. It is
        /// only a proposal: each tap still names its own. Absent if the owner chose none yet.
        agent: Agent,
        /// Tasks under way that keep the checks from their first approval, because the
        /// project's changed since. Absent if there are none.
        older_checks: Vec<OlderChecks>,
        /// Absent if it is not paused.
        paused: Paused,
        /// The names of the checks that never passed or failed, neither for a task nor when the
        /// owner tried them. Orchard forgets what was tried when it stops. Absent if there are none.
        unseen_checks: Vec<String>,
        /// The one check that runs in the project now. Those of its other tasks wait for it. Absent
        /// if none runs.
        running_check: RunningCheck,
    }

    struct ProjectLimits {
        running: Vec<Id>,
        ended: i64,
        /// Known tokens from ended runs, as a decimal integer.
        used: String,
        /// All ended runs while any total is missing, with unknown readings first.
        readings: Vec<RunReading>,
        ;
        /// Zero means No limit. Absent until chosen.
        tasks: i64,
        tokens: i64,
        /// Applies to tasks other than those already running.
        full: String,
        /// For every start, including the Lead.
        warning: String,
        /// Number of missing readings the owner can acknowledge together.
        review: i64,
        /// Only amounts reported for runs paid by key, in US dollars.
        charge: String,
    }

    struct RunReading {
        phase_id: Id,
        name: String,
        generation: i64,
        ;
        title: String,
        tokens: String,
    }

    /// A worker's words about trying its result. Nothing runs it until the owner takes it over.
    struct ProposedToTry {
        how_to_try: HowToTry,
        task_id: Id,
        title: String,
    }

    /// Only the owner's own taps start anything in a paused project. Everything that would ask them
    /// waits there, see `Inbox.paused`.
    struct Paused {
        /// A tap that starts work, chooses a task or ends the pause names it.
        number: i64,
        at: String,
        by: String,
        /// The tasks that the owner chose or started since. For them nothing is paused.
        goes_on: Vec<Id>,
    }

    /// What a tap that pauses or that ends the pause would be about now.
    struct Pausing {
        /// The newest pause, also one that ended, or 0.
        newest: i64,
        /// Every worker in the project, the Lead last. Also one that Orchard still prepares.
        running: Vec<RunsNow>,
        /// What starts right after the project goes on, because it was approved to start by itself
        /// and got ready meanwhile. Empty if the project is not paused.
        starts: Vec<StartsThen>,
        /// What goes on right after that without an approval, because the news came that its agent waited
        /// for, and work may start by itself on its account. Empty if the project is not paused.
        goes_on: Vec<GoesOnThen>,
        ;
        /// Interrupted sendings that Orchard will try again. Absent when none qualify.
        sendings: Vec<SendingThen>,
        /// Other work that can go ahead without another tap.
        actions: Vec<WouldGoOn>,
        /// These still need the owner after Resume. They never count as starts.
        stopped_repairs: Vec<StoppedRepair>,
    }

    struct StoppedRepair {
        task_id: Id,
        title: String,
        why: String,
    }

    struct SendingThen {
        shown: SendingShown,
        task_id: Id,
        title: String,
        repository: String,
        branch: String,
        ;
        /// An update of this pull request. Absent for a new one.
        onto: i64,
    }

    /// One thing that Orchard can do without a tap, at the space, a project or an initiative.
    struct NeedsPerson {
        action: KeptAction,
        /// Such as "Merge a pull request".
        title: String,
        ;
        /// The owner said at this very place that it always needs a person.
        here: KeptHere,
        /// A wider place says so already, and this one cannot give it back.
        above: KeptForPerson,
    }

    struct KeptHere {
        /// Send it back to end it. Another one if the owner said it anew.
        number: i64,
        by: String,
        at: String,
    }

    /// Why something waits for a tap although a rule, a Lead or an approval would let it go on.
    struct KeptForPerson {
        action: KeptAction,
        /// One sentence.
        says: String,
        level: KeptAt,
        ;
        /// The project or the initiative. Absent for the space.
        id: Id,
    }

    /// Something that waits only because a person has to do it. Without that it would go on by itself.
    struct WouldGoOn {
        /// These two go back as `ThenShown`.
        id: Id,
        about: String,
        task_id: Id,
        /// Of the task.
        title: String,
        says: String,
        ;
        asks_again: bool,
    }

    /// What allowing an account without a limit would let start now. Empty if its budget holds nothing.
    struct Allowing {
        /// Approved before to start by itself.
        starts: Vec<StartsThen>,
        /// Without an approval, because the news came that its agent waited for, and work may start by
        /// itself on this account.
        goes_on: Vec<GoesOnThen>,
        /// Whether an agent there whose news comes only after that tap goes on by itself too.
        later: bool,
    }

    /// What archiving the project would be about now. All of it goes back with the tap.
    struct Archiving {
        /// The newest pause, also one that ended, or 0.
        newest: i64,
        /// Every worker in the project, the Lead last. The tap stops them.
        running: Vec<RunsNow>,
        open_tasks: i64,
        /// The pull requests that stay open where they are.
        pull_requests: Vec<OpenRequest>,
        /// The tasks of other projects that wait for one in this project.
        waited_for_by: Vec<TaskTitle>,
        /// The tasks with a pull request that did not get to its end. The project cannot be archived
        /// before the owner finishes or leaves each of them.
        half_sent: Vec<UnfinishedRequest>,
        /// All live rollouts that may still expose somebody to the flag.
        flags: Vec<WatchedFlag>,
    }

    struct ArchiveBlocked {
        half_sent: Vec<UnfinishedRequest>,
        flags: Vec<WatchedFlag>,
    }

    struct UnfinishedRequest {
        task_id: Id,
        title: String,
        shown: SendingShown,
        state: SendingState,
    }

    struct WatchedFlag {
        task_id: Id,
        title: String,
        /// The rollout ID. Its artifact can be used by another rollout later.
        id: Id,
        artifact_id: Id,
        flag: String,
        /// The rollout counter. A fresh observation can change the share without advancing it. Use shown for handover.
        revision: i64,
        /// As on Rollout. An action still needs the rights on that task.
        shown: String,
        ;
        /// Who had it at the last look. Missing when that is unknown.
        share: String,
    }

    struct OpenRequest { task_id: Id, title: String, number: i64, url: String, }

    struct TaskTitle { task_id: Id, title: String, }

    /// It is in no list any more, and nothing of it was deleted.
    struct ArchivedProject {
        id: Id,
        name: String,
        identity: ProjectIdentity,
        /// See `Project.earlierKeys`.
        earlier_keys: Vec<String>,
        repo: String,
        base: String,
        open_tasks: i64,
        /// All of its tasks. Deleting the project takes them along.
        tasks: i64,
        /// Tasks with work Orchard could not confirm on a local branch. Deleting may lose it.
        only_here: i64,
        /// The pause that began with it. It goes on when the project is back.
        pause: i64,
        at: String,
        by: String,
    }

    struct RunsNow {
        phase_id: Id,
        generation: i64,
        /// Of the phase, or `Lead` or `Thread`.
        name: String,
        ;
        /// Absent in a thread, which belongs to none.
        project_id: Id,
        /// Absent for the Lead, and in a thread.
        task_id: Id,
        /// Only in a thread.
        thread_id: Id,
        /// Of the task, or the first line of the thread.
        title: String,
        /// Only in `Pausing`, and true: it waits for room on the disk and did not begin, so the pause
        /// ends it.
        waits: bool,
    }

    struct StartsThen {
        task_id: Id,
        title: String,
        phase_id: Id,
        name: String,
        account_id: Id,
        /// Which approval says so, and when the owner gave it.
        approval: i64,
        at: String,
        ;
        /// Why it does not start at once.
        detail: String,
    }

    struct GoesOnThen {
        task_id: Id,
        title: String,
        phase_id: Id,
        name: String,
        /// The run whose agent goes on. A newer one of the same phase is another agent.
        generation: i64,
        account_id: Id,
        ;
        /// True for one that ended at a limit. The others waited for news of something outside.
        after_limit: bool,
        /// Why it does not go on at once.
        detail: String,
    }

    /// Two tasks can have the same commit. Then it counts for both, and this names the first.
    struct RunningCheck {
        name: String,
        task_id: Id,
        title: String,
        started_at: String,
    }

    struct OlderChecks {
        task_id: Id,
        title: String,
        /// These count for the task, and not `Project.checks`.
        checks: Vec<CheckCommand>,
    }

    /// A command that the owner tried before making it a check. Orchard forgets it when it stops.
    struct Trial {
        id: Id,
        check: CheckCommand,
        /// The branch it ran on, and below its newest commit once that is known.
        base: String,
        state: CheckState,
        ;
        commit: String,
        output: String,
    }

    /// What takes room on the disk of this computer.
    struct Storage {
        /// Where all of it lies.
        folder: String,
        /// The next answer says something newer.
        is_measuring: bool,
        is_clearing: bool,
        /// It could not be read the last time. Orchard tries again when somebody looks some minutes later.
        could_not_measure: bool,
        ;
        /// Absent if the system does not say.
        disk: DiskNow,
        /// Absent until all of it was read, and once that failed or a tap found that it is not true any more.
        measured: Measured,
        /// What the last tap cleared since Orchard started.
        cleared: Cleared,
    }

    /// In bytes, as everything about storage.
    struct DiskNow {
        free: i64,
        whole: i64,
        /// Nothing starts if less than this would stay free.
        reserve: i64,
    }

    struct Measured {
        at: String,
        /// One for each use, also with nothing.
        uses: Vec<StorageUse>,
        /// Something could not be read, so it is more than this.
        is_short: bool,
        /// The largest first.
        clearable: Vec<Clearable>,
    }

    struct StorageUse { is: StorageOf, bytes: i64, }

    struct Clearable {
        is: Clears,
        id: Id,
        /// The project, or the path of the folder that threads read. Not Orchard's words, so inert text.
        of: String,
        /// What the disk has again without it, at most: a copy can share its blocks with another file.
        bytes: i64,
        /// Another one once something in it changed.
        version: i64,
    }

    struct Cleared {
        /// The time of the tap.
        at: String,
        /// How many went.
        gone: i64,
        /// At most, as `Clearable.bytes`.
        bytes: i64,
        /// How many are cleared and still take room, because the system did not remove them. Orchard
        /// tries that again by itself.
        later: i64,
        /// How many stayed, because somebody uses them, they changed or they may be the only copy.
        stayed: i64,
    }

    /// What the owner runs so that checks find their downloads. Orchard never does.
    struct Downloads {
        /// One for each lock file that Orchard knows, those at the top of the repository first.
        preparing: Vec<Preparing>,
        /// How many more there are.
        more: i64,
    }

    struct Preparing {
        /// The path of the lock file. A name from the repository, so inert text.
        file: String,
        tool: String,
        /// For a terminal of the owner, in their own copy.
        command: String,
        /// An example of a check that uses those downloads: a program and its arguments.
        check: Vec<String>,
    }

    /// An open pull request at the project's place. All texts and names in it are
    /// theirs, so show them as inert text. The first four fields say what was looked at, as a
    /// connector will.
    struct Incoming {
        /// This very look. Only the last one of a project can start a review, and only one.
        look: Id,
        /// Such as `github.com`.
        host: String,
        id: VersionOf,
        /// The commit. Everything here is about exactly this one.
        version: String,
        read_at: String,
        link: String,
        title: String,
        text: String,
        /// The text goes on at GitHub.
        text_cut: bool,
        /// The branch it is for.
        onto: String,
        /// The commit where it left that branch. `files` are what changed since.
        base: String,
        whose: Whose,
        /// Those that a coding tool would follow come first.
        files: Vec<TheirFile>,
        /// How many more there are.
        more: i64,
        /// How many of all a coding tool would follow.
        steering: i64,
        /// What a tap on Start approves, in full.
        design: String,
        /// The names of the project's checks that can run its code, if the owner wants that.
        checks: Vec<String>,
        /// Those that never do, because they open this computer's own network.
        kept_out: Vec<String>,
        ;
        /// The newest review of the same pull request, of whatever commit.
        earlier: EarlierReview,
        /// Absent if that account was removed.
        author: String,
        /// The repository with the branch, if that is not the place. Absent if it was removed too.
        copy: String,
    }

    struct EarlierReview {
        task_id: Id,
        title: String,
        /// The commit that it was about.
        version: String,
    }

    /// The pull request that a task reviews, as it was when the owner started it.
    struct Review {
        host: String,
        id: VersionOf,
        /// The commit. The whole task is about exactly this one.
        version: String,
        base: String,
        link: String,
        read_at: String,
        whose: Whose,
        /// The names of the checks that run its code.
        checks: Vec<String>,
        ;
        author: String,
        copy: String,
        /// The task that reviewed it before.
        follows: Id,
    }

    struct TheirFile {
        path: String,
        was: FileWas,
        /// What it is now, or was before it was removed.
        holds: FileHolds,
        /// A coding tool would follow what it says, such as `AGENTS.md`.
        steers: bool,
    }

    /// A result that the owner tries in their browser. It proves nothing, and Orchard forgets it when
    /// it stops.
    struct Preview {
        id: Id,
        project_id: Id,
        /// The name of the project.
        project: String,
        task_id: Id,
        /// Of the task.
        title: String,
        phase_id: Id,
        result_id: Id,
        commit: String,
        how_to_try: HowToTry,
        state: PreviewState,
        ;
        /// Only while it is open. Open it in a tab of its own, without `opener`.
        address: String,
        /// Why it ended, in plain words.
        why: String,
        /// The end of what it printed so far, at most a few seconds old while it runs.
        output: String,
    }

    /// A branch on GitHub, or on a GitHub of a company. Orchard reads it with the owner's own
    /// sign-in. If it is newer than `base`, new work starts from it.
    struct Upstream {
        /// Such as `github.com`.
        host: String,
        /// Such as `tide/timer`.
        repository: String,
        branch: String,
        ;
        /// What the owner chose, see `UpstreamAt.opens`.
        opens: String,
        /// When it was last read. Absent if it was not since Orchard started.
        read_at: String,
        /// Why it cannot be used now, in plain words. While it cannot be read, what was read last
        /// counts. Without `problem_since` it was read, but does not fit to `base`, and nothing new
        /// starts.
        problem: String,
        /// Since when it cannot be read. Absent if it can.
        problem_since: String,
    }

    /// Where a folder's branches really are. A `.git` file or link can name any repository.
    struct Repository {
        /// Absolute real path.
        git: String,
        /// If not, the owner has to confirm `git` before the folder is connected.
        inside: bool,
        /// The checks that fit to what stands at the top of the folder. Orchard only read that, so
        /// they count from when the owner takes them.
        checks: Vec<CheckCommand>,
        /// The names of its branches to choose from, without Orchard's own. At most 1000, and none if
        /// they cannot be told. So one that is missing here can exist all the same.
        branches: Vec<String>,
        ;
        /// How a result can be tried there, found the same way.
        how_to_try: HowToTry,
        /// The branch the folder stands on. Absent if it stands on none, or if that cannot be told.
        branch: String,
        /// The newest commit of that branch. Absent if it has none yet, or if that cannot be told.
        commit: String,
    }

    /// What the owner can choose a repository from.
    struct Folders {
        /// The real path of the folder that holds them.
        at: String,
        /// Repositories first, and at most 200.
        folders: Vec<OneFolder>,
        /// How many more there are.
        more: i64,
        ;
        /// The folder around it.
        up: String,
    }

    /// A path where nothing is, for a new project. It is made only by the tap that sends it.
    struct NewFolder { path: String, }

    /// The project that the tap made or gave a Lead.
    struct Begun {
        project_id: Id,
        ;
        /// The initiative that it made with the message.
        initiative_id: Id,
    }

    struct OneFolder {
        name: String,
        path: String,
        is_repository: bool,
    }

    /// Questions go to the project's Lead first. It cannot decide a design or give permission.
    struct Lead {
        account_id: Id,
        /// A worker's question may start it. Always false on a Claude plan.
        starts_itself: bool,
        status: LeadStatus,
        /// Orchard still cleans up after the last run, so no other one can start yet. True from the
        /// moment it is stopped, before `run` has an end. If it takes long, the log says why.
        is_ending: bool,
        /// Questions and results that it got since the owner last did something in the project.
        had: i64,
        /// Questions it has not settled yet. Its next run gets them.
        waiting: Vec<Message>,
        ;
        /// Check the sign-in before allowing questions to start it again.
        sign_in_notice: String,
        /// What its next run asks its tool for. Absent if the owner chose nothing.
        asks: Asks,
        run: Run,
        /// Why a question would skip the Lead now, in plain words.
        detail: String,
    }

    struct PhaseLine {
        id: Id,
        name: String,
        status: PhaseStatus,
        ;
        /// `TaskChange.id` of the one that it builds, if its task has several.
        change_id: Id,
        /// Why its worker has not begun yet: the disk has too little room. One sentence of Orchard's,
        /// with the numbers. It begins by itself, and Stop ends the wait.
        no_room: String,
    }

    struct TaskSummary {
        id: Id,
        /// The key of its project and its number there, such as `RGW-14`. The number never changes. An
        /// earlier key of the project finds the task too.
        short_name: String,
        project_id: Id,
        title: String,
        workflow: String,
        updated_at: String,
        phases: Vec<PhaseLine>,
        stage: TaskStage,
        /// What still holds it back or will, one line for each point that is not reached.
        waits: Vec<WaitLine>,
        /// The tasks that it waited for and waits for no more.
        followed: Vec<Id>,
        /// The tasks that wait for this one and are not finished.
        waited_for_by: Vec<Id>,
        /// It reviews what somebody else wrote. Nothing of it is ever merged, so accepted is its end.
        only_reads: bool,
        priority: Ranked,
        ;
        /// If it has several changes, how many of them are merged.
        changes_merged: ChangesMerged,
        initiative_id: Id,
        /// The account of the agent that worked on it last. Absent if none ever did.
        agent: Id,
    }

    struct ChangesMerged { merged: usize, of: usize, }

    /// The whole sentence is Orchard's. `on` is the other task, for a link.
    struct WaitLine { on: Id, until: Point, says: String, }

    /// Which task a short name is about.
    struct FoundTask { task_id: Id, }

    /// The target and timing are part of the decision. Progress towards it changes only the sentence.
    struct AcceptanceEffect {
        fact: AcceptanceFact,
        says: String,
        ;
        /// A condition has no field title. These are the owner's rules in full.
        rules: Vec<String>,
    }

    /// What each possible tap on the final result means now. No right is granted here.
    struct AfterAcceptance {
        accept: Vec<AcceptanceEffect>,
        only_accept: Vec<AcceptanceEffect>,
        send: Vec<AcceptanceEffect>,
        send_draft: Vec<AcceptanceEffect>,
        nothing: String,
        /// This exact work is in a draft or on its way there already.
        has_work: bool,
        ;
        /// The result that finishes this change by accepting it or leaving the remaining steps out.
        ends_with: Id,
    }

    struct Behind {
        says: Vec<String>,
        ;
        shown: String,
    }

    struct Task {
        #[serde(flatten)]
        summary: TaskSummary,
        /// Of its only change. If it has `changes`, each of those has its own.
        #[serde(flatten)]
        change: ChangeFacts,
        outcome: String,
        /// If an agent designs in this task, its revisions are briefs and designs, and `designing` says
        /// which ones are designs.
        design: Design,
        phase_details: Vec<Phase>,
        requests: Vec<HelpRequest>,
        artifacts: Vec<TaskArtifact>,
        /// The flags of the newest approval that has some, and those of older ones that still have to go.
        rollouts: Vec<Rollout>,
        /// What the work of now takes back for good, a sentence for each flag. The owner reads it before
        /// they accept or send that.
        takes_out: Vec<String>,
        plan: TaskPlan,
        /// What always needs a person here.
        kept: Vec<KeptForPerson>,
        /// Goes up whenever the owner lets the task go on in a paused project or holds it again,
        /// and whenever what they approved to start by itself is saved or ends.
        pace: i64,
        ;
        limits: ActionComparison,
        workflow_version: String,
        /// The Lead may accept these steps if started by hand, including those already underway.
        lead_by_hand: Vec<String>,
        /// The checks may accept these steps if this approval starts both the step and its successor.
        checks_together: Vec<String>,
        /// Only the initial choice beside “Use the new checks”. Absent where it cannot apply.
        checks_choice: bool,
        /// The steps of the existing approval to which this choice applies.
        /// Like lead_by_hand, step IDs for several changes and workflow names for one.
        checks_under: Vec<String>,
        /// What the owner approved to start by itself. Absent once all of it has started.
        starts_itself: StartsItself,
        /// The newest such approval, also once all of it has started. Send it back as `before` when
        /// the owner approves another one. Absent if there never was one.
        starts_before: StartsShown,
        /// Its changes, if it has more than one or ever had: each with steps and a pull request of its own,
        /// in the order in which one agent builds them. Those that the design left out come last.
        changes: Vec<TaskChange>,
        /// What approving the newest version of the design makes of its changes, also if it is approved
        /// already. Absent if that names none.
        names_changes: NamedChanges,
        behind: Behind,
        /// Outcomes kept after the owner took a confirmed change off this task.
        merge_history: Vec<String>,
        /// The connected tool that wrote its first text, by the owner's name for it.
        drafted_by: String,
        /// The thread that the owner made it of.
        came_from: CameFrom,
        /// Set if the task reviews what somebody else wrote.
        review: Review,
        /// The task came back, and a rule of the owner would do something for it now. Absent while none would.
        rules_rest: RulesRest,
        /// Set if an agent designs in it before anything is built.
        designing: Designing,
        /// What its workflow leaves to the owner. Absent if that is nothing. `phases` has only what is on.
        optional: Vec<Optional>,
        /// The steps that are off because of that. Absent if there are none.
        off_steps: Vec<OffStep>,
        suggested_models: Vec<SuggestedModel>,
        /// What the newest version of the design says about flags, as long as Orchard has no right for it.
        rollout_plans: RolloutPlans,
        /// The newest review of the change by each step that is one, also after the work went on. Absent
        /// if nobody reviewed it yet.
        change_reviews: Vec<ChangeReview>,
        /// The owner allowed it with the design, and it counts now.
        drafts: AllowsDrafts,
        /// Accepted work taken up again for a review. Newest first.
        review_repairs: Vec<ReviewRepair>,
    }

    struct EarlierRepairResult {
        result_id: Id,
        generation: i64,
        save: i64,
    }

    struct ReviewRepair {
        accepted_at: String,
        owner: bool,
        head: String,
        attempt: i64,
        writer: String,
        request: String,
        state: String,
        ;
        why: String,
        earlier: EarlierRepairResult,
        draft: String,
    }

    /// What was sent of one change of a task, and what the owner said about its end.
    #[derive(Default)]
    struct ChangeFacts {
        ;
        /// The result that finished this change, including the last reviewer accepted.
        accepted_result: Id,
        pull_request: SentPullRequest,
        after_acceptance: Box<AfterAcceptance>,
        after_ending: Box<AfterAcceptance>,
        /// When a new design would make the earlier result final, its own exposure applies.
        after_approval: Box<AfterAcceptance>,
        merging: String,
        /// What the owner went on without.
        left_out: LeftOut,
        /// What the owner can go on without now.
        rest: Rest,
        /// What somebody else wants to open for this work. Absent once it was sent, declined or put away.
        wish: Wish,
        /// Absent once the owner sent something themselves, or let their right count here again.
        said_no: SaidNo,
    }

    struct NamedChanges {
        /// In the order of the design.
        changes: Vec<NamedChange>,
        /// Those that are there and that this version does not have.
        out: Vec<ChangeOut>,
        ;
        /// What else starts if the owner gives permission with this approval.
        if_starts: String,
        /// Why Orchard cannot read the list. The design cannot be approved like this.
        wrong: String,
    }

    struct NamedChange {
        name: String,
        title: String,
        /// What becomes of it, in a word or two of Orchard's.
        says: String,
        ;
        /// The change that is there already. Absent for a new one.
        id: Id,
        /// The title of the one that has to be merged before it.
        stands_on: String,
        /// Somebody works on it anew: it is new or comes back. A yes to start counts for its steps too.
        anew: bool,
        /// Steps already accepted on a change that comes back. Its other steps can start again.
        accepted_steps: Vec<String>,
        /// It was merged already, so nothing more is built for it.
        merged: bool,
    }

    struct ChangeOut {
        id: Id,
        title: String,
        /// What becomes of it and of its pull request. Orchard closes nothing by itself.
        says: String,
        ;
        /// The number of the one that is open, and stays so.
        pull_request: i64,
        /// Sending it has not finished, so nobody knows what of it is there.
        unfinished: bool,
    }

    struct TaskChange {
        id: Id,
        title: String,
        state: ChangeState,
        /// The stage of this change on its own.
        stage: TaskStage,
        /// What it waits for or how it stands. One sentence of Orchard's.
        says: String,
        /// Its steps, of those in `Task.phases`. None if the design left it out.
        phase_ids: Vec<Id>,
        #[serde(flatten)]
        facts: ChangeFacts,
        ;
        /// The `id` of the change that has to be merged before it.
        stands_on: Id,
        /// The design left it out, whatever became of it since. It can be merged all the same.
        out: bool,
    }

    /// Orchard opens a draft of the work by itself, and puts later work of the task onto it. It ends with
    /// another version of the design, with a pause, and with a no.
    struct AllowsDrafts {
        /// Send it back to end it.
        number: i64,
        /// What the owner said yes to.
        says: String,
        by: String,
        at: String,
        ;
        reviews: HandleReviews,
    }

    /// The owner took this task up again, or opened its initiative again. So what their rules would do outside now is
    /// asked first.
    struct RulesRest {
        task_id: Id,
        title: String,
        /// Send it back with the tap that lets them act again.
        since: i64,
        because: String,
        then: Vec<RuleWould>,
    }

    struct RuleWould {
        id: Id,
        title: String,
        ;
        /// What is different after it, in the words of its artifact type.
        changes: String,
        artifact_id: Id,
        /// The title of that.
        on: String,
        /// An agent proposed it, so it still waits for the owner's yes after that tap.
        still_asks: bool,
    }

    /// What somebody who did not write a change found in exactly one commit of it. It approves nothing,
    /// and says nothing about any other commit.
    struct ChangeReview {
        phase_id: Id,
        result_id: Id,
        commit: String,
        account_id: Id,
        /// The run of that phase which said it.
        generation: i64,
        at: String,
        word: ReviewWord,
        scope: ReviewScope,
        /// Each part of the change that is outside the approved design, in the reviewer's words. Only a
        /// claim of theirs.
        outside: Vec<String>,
        summary: String,
        /// What it should have looked at and could not.
        gaps: Vec<String>,
        /// The heaviest first. Everybody counts them from 1 in this order.
        findings: Vec<ChangeFinding>,
        ;
        /// The phase whose agent made the change. Only that one can repair something. Absent if there is
        /// none.
        made_by: Id,
        /// All steps of the group, including any without a word.
        reviewer_ids: Vec<Id>,
        complete: bool,
        /// An approval with at least one shared try left.
        round: i64,
    }

    struct ChangeFinding {
        found: Finding,
        ;
        /// What the owner sent last.
        chosen: FindingChosen,
        /// What came back since then.
        answer: ChangeAnswer,
    }

    /// Words of the agent that made the change. Nobody checked them.
    struct ChangeAnswer {
        became: FindingBecame,
        why: String,
        /// What it handed in with this.
        commit: String,
    }

    #[derive(Deserialize)]
    struct FindingChosen {
        /// Counted from 1 in the order of the review.
        finding: i64,
        choice: FindingChoice,
        /// In the owner's own words. Empty if they wrote none.
        words: String,
    }

    /// How far a task is in which an agent designs with the owner. See decision 022.
    struct Designing {
        /// The newest brief.
        brief: DesignRevision,
        /// The designs, oldest first. The owner counts them as v1, v2.
        versions: Vec<DesignVersion>,
        /// The steps that are done for the accepted brief. Another brief does them again.
        undoes: Vec<Id>,
        /// Markdown that a new design starts from.
        template: String,
        ;
        /// The owner's newest yes to a brief. It lets agents design and approves nothing.
        accepted: Publication,
        /// The newest of `versions`, with its text.
        design: DesignRevision,
        /// The step of a review that is open only because the design changed after one. The owner can
        /// approve the newest version without it, or start it.
        review_again: Id,
        /// The step of the workflow that reviews the design, while none is complete for the brief of the
        /// newest version. An approval waits for it, or says that the owner wants none.
        needs_review: Id,
    }

    /// A design that an agent or the owner wrote. Nobody approved it by that.
    struct DesignVersion {
        revision: i64,
        /// The owner, or the account whose agent wrote it.
        by: String,
        at: String,
        /// The number of the yes to the brief that it was written for.
        accepted: i64,
        /// That is the brief that is accepted now.
        for_brief: bool,
        /// The runs that got exactly this version to review, oldest first. Whether one ended with a word
        /// says the result of that phase.
        reviews: Vec<RunOfTask>,
        ;
        /// Absent if the owner wrote it.
        wrote: RunOfTask,
        /// The newest one that is over.
        review: DesignReview,
    }

    /// What somebody who did not write a design found in exactly one version of it. It approves nothing.
    struct DesignReview {
        result_id: Id,
        account_id: Id,
        at: String,
        word: ReviewWord,
        summary: String,
        /// What it should have looked at and could not.
        gaps: Vec<String>,
        /// The heaviest first. Everybody counts them from 1 in this order.
        findings: Vec<DesignFinding>,
    }

    struct DesignFinding {
        found: Finding,
        ;
        /// Absent as long as it is open.
        answer: FindingAnswer,
    }

    /// Words of the agent that designs. Nobody checked them.
    struct FindingAnswer {
        became: FindingBecame,
        why: String,
        /// The version that it wrote with this.
        revision: i64,
    }

    /// A phase or a step of the workflow that is off until the owner switches it on in an approval. No
    /// agent gets it while it is off, and nothing waits for it.
    struct Optional {
        part: OptionalPart,
        name: String,
        /// When it is worth having, in the words of the workflow.
        worth: String,
        /// What it lets an agent do. Orchard works this out from its steps.
        may: String,
        /// What the newest approval chose. False if there is none.
        on: bool,
        ;
        /// One of the reviews of this phase. At least one stays on.
        review_group: String,
        /// What the design recommends. Absent if nobody said anything. It switches nothing on.
        advice: OptionalAdvice,
        /// Why the next approval cannot choose otherwise.
        fixed: String,
    }

    struct OptionalAdvice { on: bool, why: String, }

    struct OffStep {
        id: Id,
        name: String,
        /// How many of `Task.phases` come before it.
        after: usize,
        /// The newest worker that it had while it was on, or 0.
        generation: i64,
        read_only: bool,
        ;
        shares_agent: bool,
        part_of: String,
        /// Only if the task has several changes, see `TaskChange.id`.
        change_id: Id,
    }

    /// The owner declined a wish of this task, so no right of theirs opens anything for it. An agent can
    /// ask again once something new was accepted, and that waits for the owner's tap.
    struct SaidNo {
        /// Send it back to let the right count here again.
        id: Id,
        by: String,
        at: String,
        ;
        /// The number of the right that the project has now. Send it back too.
        rule: i64,
        /// Its words.
        says: String,
    }

    /// Nothing of it happens before the owner sends it, or a right of theirs covers it.
    struct Wish {
        /// Send it back to decline it.
        id: Id,
        by: WishBy,
        state: WishState,
        at: String,
        ;
        /// The words of the agent.
        why: String,
        /// Why nobody can send it any more, or why it waits for the owner although they gave a right
        /// for it.
        problem: String,
        /// It happens without a tap as soon as everything is accepted, unless something speaks against it.
        allowed: bool,
    }

    /// The last phases of a change, if each of them only reads and nobody works on one or waits for an
    /// answer about it. Send it back as it is to go on without them.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Rest {
        /// The approval it is for.
        publication: i64,
        /// The accepted result that is then the one of the whole change.
        result_id: Id,
        phase_ids: Vec<Id>,
        ;
        /// The newest `LeftOut.id` of the change, also if the owner took it back.
        last: Id,
    }

    /// These phases have no result, and nobody reviewed the work in them. The change counts as accepted
    /// all the same. It ends if that result is reopened or a design is approved again.
    struct LeftOut {
        /// Send it back to bring them back.
        id: Id,
        phase_ids: Vec<Id>,
        by: String,
        at: String,
        /// The work was sent without them, or can have been. So they cannot be brought back.
        sent: bool,
    }

    /// What the owner sent of the task.
    struct SentPullRequest {
        /// Send it back with Finish, or with one that comes after it.
        shown: SendingShown,
        state: SendingState,
        /// The result it was sent for.
        result_id: Id,
        /// It holds the current accepted result, even after a second review of the same work.
        holds_accepted: bool,
        host: String,
        repository: String,
        base: String,
        branch: String,
        /// The one that was sent. It has the files of the accepted one, and another ID.
        commit: String,
        title: String,
        sent_at: String,
        /// The owner left it as it is, so it does not wait for them any more.
        let_be: bool,
        /// Branches of earlier ones that this one took the place of. They can still be there, and
        /// Orchard removes none.
        left: Vec<LeftBranch>,
        /// It was opened, and somebody put something else into it since. Then only a merge commit
        /// shows that the work is in.
        changed: bool,
        /// It went onto a pull request that was open already, or should. Then `title` is only that
        /// of the commit.
        onto: bool,
        /// It was opened as a draft, or should be.
        draft: bool,
        /// The approved design let Orchard send it, and this change has no accepted result yet.
        /// `result_id` can then be one that waits for its checks, or that was sent back.
        before_yes: bool,
        /// The save whose files it has, as in `PhaseResult.commit`.
        work: String,
        /// It is open, and an artifact type that the owner allowed did not find it yet. Orchard tries again.
        not_linked: bool,
        ;
        /// The right of the owner that sent it without a tap, in the words that they said yes to.
        allowed_by: String,
        /// Only while a no still stops it. `DeclineWish` takes it.
        wish: Id,
        /// What it became, also if the owner took that off the task since.
        artifact_id: Id,
        /// Whose choices of the owner count once it got to the end. Only present if it did not yet.
        becomes: Becomes,
        /// Present if it was opened, or if it goes onto one that is open.
        number: i64,
        /// Where to read it.
        address: String,
        /// How it was when Orchard asked last. Present if it was opened. Whether the work is in the
        /// base branch is another question, which `TaskPlan.merged` answers.
        stands: Stands,
        /// How far it came and why not further, or what else is in it, or why nobody knows how it
        /// stands now, in sentences.
        problem: String,
    }

    struct LeftBranch { host: String, repository: String, branch: String, }

    /// The name of a workflow step and the suggested model. Only the Lead can suggest an account.
    struct SuggestedModel {
        step: String,
        model: String,
        ;
        account_id: Id,
    }

    /// What a design approval can start with these switches. Each count is indexed
    /// by the number of retries. A new change borrows the IDs of its templates.
    struct ApprovalPlan {
        available: Vec<Id>,
        open: Vec<Id>,
        copies: Vec<ApprovalCopy>,
        runs: Vec<i64>,
        reviewers: i64,
        review_runs: Vec<i64>,
        changes: usize,
        ;
        /// Removed changes that this approval brings back with no more steps.
        returning: Vec<Id>,
        effects: Vec<AcceptanceEffect>,
        busy: bool,
    }

    struct ApprovalCopy {
        title: String,
        steps: Vec<Id>,
    }

    /// The Host resolves a proposed step before showing it and again at approval.
    struct StepPlan {
        phase_id: Id,
        source: String,
        account_id: Id,
        may_spend: bool,
        ;
        asks: Asks,
        missing: bool,
        needs_full_name: bool,
        blocked: String,
    }

    struct PlannedAgent {
        phase_id: Id,
        account_id: Id,
        ;
        same: bool,
        asks: Asks,
    }

    /// Phases that start without another tap, once each. It ends if the design, the flag, the
    /// waits or the account change, or if the task is dropped.
    struct StartsItself {
        /// Send it back with Ask me first.
        number: i64,
        account_id: Id,
        /// Those that got no worker since.
        phase_ids: Vec<Id>,
        by: String,
        at: String,
        /// False once it ended. `says` then has the reason.
        holds: bool,
        /// How often Orchard may send each change back by itself, across its phases.
        /// The count used is for the next change with a try left, or the first pending one if none has any.
        tries: i64,
        tries_used: i64,
        /// When the next of them starts and what comes after a no, in sentences.
        says: String,
        ;
        upcoming: Vec<StepPlan>,
        agents: Vec<PlannedAgent>,
        /// What each of them asks its tool for. Absent if the owner chose nothing.
        asks: Asks,
        /// It should have started and could not, in a sentence. Orchard tries again.
        stuck: String,
    }

    /// The owner answered with Answer and continue, and the phase did not go on yet. Any other start of
    /// it uses this up.
    struct GoesOn {
        /// Send it back with Ask me first.
        number: i64,
        account_id: Id,
        /// False once it ended. `says` then has the reason, and the owner can still continue it.
        holds: bool,
        /// A sentence.
        says: String,
        ;
        /// As in `StartsItself`.
        stuck: String,
    }

    /// The newest run of a phase ended at a limit for which the owner had chosen what follows.
    struct AfterLimit {
        /// Of that run. `AskAtLimit` sends it back.
        generation: i64,
        next: NextAtLimit,
        step: LimitStep,
        /// Where it goes on.
        account_id: Id,
        /// Nobody said when a limit resets that it waits for, so `at` is only the earliest moment.
        guessed: bool,
        ;
        /// What the next run asks for. Absent if that is nothing.
        asks: Asks,
        /// Not before this moment, only for `goes_on`. Absent if it waits for no time.
        at: String,
        /// Only for `asks`, a sentence. For `taps` it is there if a setting in `Task.kept` is the reason.
        says: String,
        /// As in `StartsItself`.
        stuck: String,
    }

    /// What the plan says beside the design, and what is known about the task's own points.
    struct TaskPlan {
        /// Goes up with every new flag or list of waits. 0 before the first one.
        version: i64,
        /// The Lead cannot rename or take away a flag that is the owner's.
        flag_by_owner: bool,
        waits: Vec<Wait>,
        /// Oldest first, also those about an earlier result or flag, which count for nothing.
        words: Vec<Word>,
        /// The results that count as merged, also an earlier one, by the rule that `Merged` reads
        /// by. So a no of the owner holds, whatever the base branch says after it.
        merged: Vec<Id>,
        ;
        /// The feature flag that the change ships behind.
        flag: String,
        /// What the step that the task is at waits for, all in one.
        says: String,
        /// Since when it is done.
        done_at: String,
        dropped: DroppedTask,
    }

    struct Wait {
        on: Id,
        step: StepKind,
        until: Point,
        reads: PointRead,
        /// Why, in the words of whoever set it. Empty if the owner gave no reason.
        why: String,
        /// It counts as the owner's, so the Lead cannot loosen it. That is also true for a
        /// stricter one that the Lead put in place of one of the owner's.
        by_owner: bool,
        /// Somebody said that the other task is merged, such as the owner after a squash, and
        /// Orchard does not see its commit in the base branch. A worker that starts now may not get
        /// that code, so say it beside Start.
        not_in_base: bool,
        ;
        /// The name of the phase, if `step` is one.
        phase: String,
        /// Absent once the point is reached or the task is finished.
        says: String,
    }

    /// What somebody said about a point outside Orchard.
    struct Word {
        /// The highest one on screen goes back with what the owner says.
        number: i64,
        by: SaidBy,
        point: Point,
        reached: bool,
        /// The accepted result it is about.
        result_id: Id,
        /// When this answer was given first, and when it was last read.
        at: String,
        read_at: String,
        /// Its source can still be read. A yes counts only then, and always if it is the owner's.
        fresh: bool,
        /// What it was read from, or the owner's note.
        proof: String,
        ;
        /// The connector or the owner.
        name: String,
        flag: String,
        /// How far the flag is on, in the connector's words.
        on_for: String,
    }

    /// Nothing of it can start until the owner takes it up again. Its work is kept.
    struct DroppedTask {
        at: String,
        by: String,
        ;
        note: String,
    }

    struct InitiativeSummary {
        id: Id,
        project_id: Id,
        priority: Ranked,
        name: String,
        /// Empty if the owner did not say it, and so is the next one.
        goal: String,
        /// How anybody can see that the goal is reached.
        reached_when: String,
        /// Goes up with every change of the lines above, and when it is completed or opened again.
        version: i64,
        state: InitiativeState,
        /// Its tasks, oldest first.
        tasks: Vec<Id>,
        /// Its workers that are not confirmed stopped.
        running: Vec<RunningWorker>,
        ;
        /// A day such as 2027-01-30.
        wanted_by: String,
        /// When the owner said that it is complete, and who that was.
        confirmed_at: String,
        confirmed_by: String,
    }

    struct RunningWorker { phase_id: Id, generation: i64, }

    struct Initiative {
        #[serde(flatten)]
        summary: InitiativeSummary,
        warning: CompletionWarning,
        rules_rest: Vec<RulesRest>,
    }

    /// What completing it now would mean. All of it goes back with the tap.
    struct CompletionWarning {
        /// The accepted result of each task that has one and is not dropped.
        results: Vec<Id>,
        /// These would be dropped and their workers stopped.
        open: Vec<WarnedTask>,
        /// These are done and cannot be checked now. They would stay as they are.
        unchecked: Vec<WarnedTask>,
        /// The tasks elsewhere that wait for one of the open ones.
        waited_for_by: Vec<Id>,
    }

    struct WarnedTask {
        task_id: Id,
        /// Stands for everything that was known about the task. Only send it back.
        state: String,
        /// What stays as it is, or when it was last checked.
        says: String,
    }

    /// What became free, waits again or will never come. Told once.
    struct NewsLine {
        n: i64,
        at: String,
        text: String,
        /// The tasks that it names.
        tasks: Vec<Id>,
    }

    /// What the owner and the project's Lead wrote to each other. A Lead's message is a word and
    /// decides nothing.
    struct LeadMessage {
        n: i64,
        from: With,
        /// The owner's name, or the ID of the account that the Lead ran on.
        by: String,
        at: String,
        text: String,
        /// The lines across the conversation right below this message, oldest first.
        marks: Vec<LeadMark>,
        ;
        /// The request that sent these words, on the owner's page. Absent for older messages.
        receipt: String,
        /// Only for the owner's. It starts nothing by itself. If the Lead is not at work, what
        /// `waits` needs a tap.
        state: TalkState,
        /// Only for the owner's.
        fate: Fate,
        /// Only for the owner's: the thread that they handed over with it.
        thread: WithThread,
        /// Only for the owner's.
        about: About,
        /// Only for the owner's: where they want what they ask for.
        initiative: WishedIn,
        /// Only for the owner's: what a connected tool wrote, which they gave the Lead to read.
        draft: WithDraft,
        /// Only for the Lead's: which model it was.
        ran: Ran,
    }

    /// Which model a run had. Both are absent if nobody knows.
    struct Ran {
        ;
        /// What it was asked for.
        asks: Asks,
        /// As in `Run`.
        models: Vec<Model>,
    }

    /// `GET /api/drafts/{number}` has all of it.
    struct WithDraft { number: i64, title: String, tool: String, }

    struct Fate {
        state: FateState,
        /// `ChangeWords` or `ChangeNote` can give them another wording. Nobody got them yet, and they are not the reason
        /// of a decision.
        may_change: bool,
        /// The same call can take them back. Not the first ones of a thread.
        may_take_back: bool,
        ;
        /// When an agent got them last. Absent if none did, or if that was before Orchard wrote it down.
        at: String,
    }

    /// Something that the owner did to the Lead between two messages.
    struct LeadMark {
        /// Goes up with every line. A tap for the Lead sends back the last one below the last message.
        n: i64,
        at: String,
        what: MarkKind,
        ;
        /// Only for `changed`. Absent if the project had no Lead before, or has none after it.
        was: Agent,
        now: Agent,
        /// The generation of the run that this stopped.
        ended: i64,
    }

    struct WishedIn { initiative_id: Id, name: String, }

    /// The owner handed the thread over up to its message `newest`, for the Lead to read and not as an
    /// instruction.
    struct WithThread {
        thread_id: Id,
        /// `Thread.begins`.
        begins: String,
        newest: i64,
    }

    struct Design {
        id: Id,
        title: String,
        /// Newest last. Text is fetched per revision.
        revisions: Vec<RevisionLine>,
        latest: DesignRevision,
        ;
        /// The newest approval, if any. Its number goes up with every approval.
        publication: Publication,
        /// Present when `latest` is newer than the approved revision.
        edit: DesignEdit,
        /// What nobody has written yet in `latest`. Absent if there is nothing like that.
        untouched: Untouched,
    }

    /// Sections of a design that still say exactly what the template says. The template is the one of
    /// the workflow as it was when the task or the list was made. It refuses nothing.
    struct Untouched {
        /// Their headings, in the order of the text.
        sections: Vec<String>,
        /// Nothing else stands there: the design is still the template.
        all: bool,
    }

    struct RevisionLine { number: i64, author: String, at: String, }

    struct Publication { number: i64, revision: i64, by: String, at: String, }

    struct DesignRevision {
        number: i64,
        /// Markdown. Show it as inert text: no HTML, images or remote content.
        text: String,
    }

    struct DesignEdit {
        /// Headings of protected sections that changed, such as "Acceptance".
        protected_sections: Vec<String>,
        other_sections: Vec<String>,
        /// Open questions that approving `latest` closes. Send them back with the approval.
        closes: Vec<Id>,
    }

    /// How a phase stands with the runs that Orchard starts by itself after a no.
    struct Tries {
        /// Oldest first, also those under an earlier approval.
        all: Vec<Try>,
        ;
        /// `Try.generation` of the one that the newest run belongs to. Absent if that belongs to none.
        now: i64,
        next: NextTry,
    }

    /// It ends with the next result, or when the owner opens earlier work again.
    struct Try {
        /// Which one of how many. All phases of one approval share them.
        n: i64,
        of: i64,
        /// The run that Orchard started for it, see `Run`.
        generation: i64,
        at: String,
        /// Such as "Unit tests failed".
        because: String,
        /// The checks that failed before it, as they were then.
        failed: Vec<FailedCheck>,
        /// The commit that it began from. `GET /api/phases/{id}/changes` takes it as `since`.
        from: String,
        ;
        /// The last commit saved within it.
        to: String,
        /// The agent's own words about its result. Absent if it has none, or none yet.
        summary: String,
    }

    struct FailedCheck { name: String, attempt: i64, output: String, }

    struct NextTry {
        is: TryStep,
        /// In a sentence. For `owner` it says why Orchard does not try again.
        says: String,
    }

    struct Phase {
        id: Id,
        task_id: Id,
        name: String,
        /// What this phase must do, from the workflow.
        purpose: String,
        /// What must be shown before it counts as finished, from the workflow.
        proof: String,
        /// True for a phase that reports findings and must not change files.
        read_only: bool,
        /// The number of the owner's yes that a worker of it works from now, or 0: of
        /// `Designing.accepted` if it `designs`, and else of `Design.publication`. Every tap about the
        /// phase sends it as `publication`.
        yes: i64,
        status: PhaseStatus,
        /// The project's base branch has newer commits than `baseCommit`.
        base_moved: bool,
        /// It began, and now it waits for something in another task. It goes on, and
        /// `Task.plan.says` names what is missing.
        went_ahead: bool,
        /// Earlier runs, newest first.
        history: Vec<Run>,
        /// Required checks on the current save. A check with no result yet has none.
        checks: Vec<Check>,
        evidence: Vec<Evidence>,
        /// The accepted results of earlier phases that its next worker is told about, as its
        /// workflow says.
        earlier: Vec<Id>,
        /// Messages the next or current worker has not handled yet. A check that passed is left out,
        /// because nobody has to do anything about it. The worker still hears of it. What somebody
        /// said comes before the results of checks.
        waiting: Vec<Message>,
        /// What the owner or the Lead said since the last accepted result and a worker marked as
        /// handled, oldest first. The brief has it, so the next worker can still read it. What is
        /// from before an accepted result does not come back if that is reopened.
        taken_up: Vec<Message>,
        ;
        /// What the owner chose last for a phase of this name in the project, for each account where
        /// they chose anything.
        chosen_before: Vec<ChosenBefore>,
        blocked_by: String,
        /// Present if the project's Lead may accept its result, as the owner set it and as the Lead
        /// can start now. These have to hold first. Every other result is only the owner's.
        lead_accepts_if: Vec<AcceptNeed>,
        /// Set if the next worker would start without a merge that this phase waited for, or if
        /// nobody can tell. Say it beside Start and Continue.
        starts_without: WithoutMerge,
        /// The branch that Orchard adds this phase's accepted work to the owner's repository as.
        branch: String,
        /// The exact commit the work started from or would start from.
        base_commit: String,
        /// Why nobody knows what it would start from, and what to do.
        base_problem: String,
        /// The newest commit of the base branch, if Continue can bring it into the work first. Never
        /// do that without asking. Absent for a phase that builds on another one, that only reads or
        /// that cannot be continued now.
        newer_base: String,
        /// Absent if no answer lets it go on by itself, and once it did.
        goes_on: GoesOn,
        /// Absent as well once another run began, or if the phase waits for something else.
        after_limit: AfterLimit,
        /// When the limit resets that its last run ended at. Until then Orchard does not ask the owner
        /// to go on, but they can.
        asks_at: String,
        /// Present if the limit no longer holds this step and only the owner lets it go on.
        limit_is_over: bool,
        /// Absent if Orchard never sent it back and does not consider that now.
        tries: Tries,
        run: Run,
        /// Present if it is the independent review of what earlier phases changed.
        review: bool,
        save: Save,
        result: PhaseResult,
        /// Whether the owner's repository has `branch` with the accepted result. Absent before one
        /// is.
        delivery: Delivery,
        /// Set while a new worker cannot start, in plain words.
        handoff_blocked: String,
        waits_for: PhaseWait,
        /// See [`WorkflowPhase`]. Steps that follow each other with one name are one phase of the task.
        part_of: String,
        shares_agent: bool,
        designs: bool,
        /// The run whose agent goes on here, with the model that it had, unless the owner chooses another
        /// account or model. Its tool can still refuse, and then a new one takes over. Also there while the
        /// step has to wait for the one before. Absent once it is done, and if it is known that a new one begins.
        /// Some reasons show only at the start, such as a conversation that is too long, or another person
        /// signed in since.
        same_agent: RunOfTask,
    }

    /// A run of any step of the same task.
    struct RunOfTask {
        phase_id: Id,
        generation: i64,
        ;
        /// The model that this agent keeps, also if another one stepped in. Absent if nobody knows it.
        model: String,
    }

    struct Run {
        /// Goes up with every worker of the phase. Send it back with Start, Continue and Stop.
        generation: i64,
        account_id: Id,
        started_at: String,
        /// It could reach outside with logins of its own, so Orchard cannot know all that it did.
        own_logins: bool,
        /// The design approval it worked from, and the revision that approved.
        publication: i64,
        revision: i64,
        ;
        /// `Account.signedIn` when it started. Absent if its tool said nothing then, or if the run is
        /// from before Orchard kept that.
        signed_in: String,
        /// One sentence: the same agent goes on from the run before, or a new one took over and why.
        /// Absent at the first one of a phase, and for a run from before Orchard decided that.
        agent: String,
        /// Absent if the owner chose nothing.
        asks: Asks,
        /// When the tool last wrote anything, while a phase's worker runs. That can be more than the
        /// log shows. Absent before the first time, for a Lead and in a thread. An open page hears of
        /// it once a minute at least. A long command gives no sign, and a tool that tries again
        /// after an error of its provider gives one. So minutes of silence are no proof that it
        /// hangs, and a sign is none that it gets on.
        last_sign: String,
        ended_at: String,
        ending: Ending,
        /// True for one that failed only because its account was at its usage limit.
        at_limit: bool,
        /// One line, such as "The usage limit is reached until 23:08."
        detail: String,
        /// Edits it left after its last save, kept apart. Read them with `changes?of=<ref>`.
        set_aside: SetAside,
        /// A folder on this computer with everything it left, because no save could take all of it.
        kept: String,
        /// True while Orchard still cleans up after an ended one: something of it may still run, or its
        /// edits are not kept yet. Until then its log can still grow, so nobody has read all of it,
        /// and no other one can follow.
        closing: bool,
        /// Present if the owner interrupted it and nothing goes on because of that yet.
        interrupted: Interrupted,
        /// Only of a run at work that Orchard looks after itself. Without it nobody can steer the agent.
        hears: Hears,
        /// Those that the tool or a plugin named, in that order. None if a plugin named none. Absent
        /// if Orchard looked after the run itself, and the tool named none.
        models: Vec<Model>,
    }

    /// The owner steers an agent: their words are kept like all others, and Orchard tells the agent that
    /// something waits. It then takes all that waits.
    struct Hears {
        ;
        /// One sentence: why this run cannot be told while it works. Absent if it can.
        why_not: String,
        /// When it was told last, as far as nobody refused that. Whatever of the owner's was written before
        /// that and waits is on its way.
        told_at: String,
        /// One sentence: why the newest try did not reach it. What the owner wrote after `toldAt` and before
        /// `notToldAt` waits as with Queue.
        not_told: String,
        /// When that try was.
        not_told_at: String,
    }

    /// The owner's words stand among the others in any case, and the next run gets them.
    struct Interrupted {
        /// The same agent goes on with them by itself, as soon as the end of this run is certain.
        goes_on: bool,
        ;
        /// The project limit setting explains this wait.
        project_limit: bool,
        /// What still holds it up, or why it did not go on.
        why: String,
    }

    struct Model {
        name: String,
        /// It worked. Otherwise the tool was only asked for it.
        answered: bool,
    }

    struct ChosenBefore { account_id: Id, asks: Asks, }

    struct SetAside {
        #[serde(rename = "ref")]
        reference: String,
        files: i64,
        ;
        /// True while its agent is about to go on after an interrupt, and with these edits.
        goes_along: bool,
        /// The worker that began with these edits, because its agent went on after the owner interrupted
        /// this one. Without this and `goesAlong` no other worker gets them.
        taken_by: i64,
    }

    struct WithoutMerge {
        says: String,
        /// The phase does not start by itself like this. `false` if the owner started an earlier
        /// phase that it builds on with the same thing on screen. It holds back no tap.
        asks_first: bool,
    }

    struct Save { number: i64, commit: String, note: String, at: String, }

    struct Check {
        name: String,
        state: CheckState,
        commit: String,
        /// Goes up every time it runs on this commit.
        attempt: i64,
        ;
        /// Since when it runs. Absent for one that waits or has ended.
        started_at: String,
        /// The end of its output, bounded. Inert text from the worker's own code. While it waits for room
        /// on the disk, Orchard's own sentence about that.
        output: String,
    }

    /// What a worker says about its own work. Everything here is its claim, also what a file shows.
    struct Evidence {
        claim: String,
        /// Empty if it only shows a file, and so can `observed` be.
        method: String,
        observed: String,
        commit: String,
        /// False if it is for an older commit, or for a result that was sent back, reopened or
        /// overtaken.
        current: bool,
        ;
        /// The result that it was made for. Absent until one is proposed.
        result_id: Id,
        /// The acceptance case that it is about, in the words of the design it was made for.
        point: String,
        file: EvidenceFile,
        /// The same thing before the change. Both are pictures then.
        before: EvidenceFile,
        /// How to draw its table.
        chart: Chart,
    }

    /// A file as it was when the worker attached it. `GET /api/evidence/{id}` has its bytes, but not
    /// those of a page.
    struct EvidenceFile {
        id: i64,
        /// Where it was in the worker's folder.
        name: String,
        sort: EvidenceSort,
        /// In bytes.
        size: i64,
        ;
        /// In pixels, only of a picture.
        width: i64,
        height: i64,
        /// Only of a page: where its closed frame is, as long as this Host runs.
        address: String,
    }

    struct PhaseResult {
        id: Id,
        commit: String,
        /// The approval it was made for. It can be accepted only while that is the current one.
        publication: i64,
        revision: i64,
        summary: String,
        gaps: Vec<String>,
        at: String,
        ;
        decision: Decided,
        /// Present if the owner lets the Lead accept such results and Orchard looked at this one.
        offer: LeadOffer,
        /// Present if the owner lets the checks accept such results and Orchard looks at this one before
        /// the owner has to. They may decide it in any case.
        checks_first: bool,
        /// Why the owner has it although they let the checks accept such results.
        checks_left: String,
        /// Changed tests recognized by name on a step the checks left to the owner.
        tests_touched: Vec<String>,
        /// Other changed files the checks may use.
        checks_touched: Vec<String>,
        /// What the checks of the pull request come to, if the owner's yes counts them. Once the checks
        /// accepted it, only which of those did not run.
        request_checks: RequestChecks,
        /// Orchard could only name part of what the checks might use.
        files_incomplete: bool,
        /// Orchard could read the change, but not tell which files a check uses.
        check_uncertain: bool,
        /// Absent once it is decided, and if its phase changed no files.
        test_it: TestIt,
        /// Present if its phase is the independent review.
        review: Reviewed,
        /// What reviews of exactly this commit say is outside the approved design, oldest first. One that
        /// went back or was replaced still counts. Absent if none says so.
        outside: Vec<OutsideClaim>,
        /// What a review found, the heaviest first. Absent if it has no such list.
        findings: Vec<Finding>,
        /// Whether somebody wrote to its agents outside of Orchard. Absent if nobody did, and if
        /// Orchard ran them itself. It blocks nothing.
        steered: Steered,
    }

    struct Steered {
        word: SteeredWord,
        /// The names of the products that this is about.
        products: Vec<String>,
        /// The plugins that this is about.
        plugins: Vec<Id>,
    }

    /// Words of a reviewer who read what somebody else wrote. The place was in the reviewed commit.
    #[derive(Deserialize)]
    struct Finding {
        weight: Weight,
        /// What is wrong and who it hurts.
        text: String,
        /// How the reviewer knows.
        evidence: String,
        ;
        place: FoundAt,
    }

    #[derive(Deserialize)]
    struct FoundAt {
        file: String,
        ;
        /// Of the whole file, from 1.
        line: u64,
    }

    /// Who has a result that the owner lets the Lead accept. The owner may decide it in any case.
    struct LeadOffer {
        with: With,
        ;
        /// Why the owner has it. Absent if they took the setting back.
        because: String,
        /// What the Lead wrote when it left it to the owner.
        note: String,
        /// What the Lead would ask the worker to change. The worker gets only what the owner sends.
        repair: String,
    }

    struct RequestChecks {
        says: String,
        ;
        /// Present if nothing about them has to be read before a yes.
        passed: bool,
    }

    struct ByChecks {
        /// Changed tests, fixtures and snapshots recognized by name.
        tests: Vec<String>,
    }

    /// What one worker says, and never a check that passed. So show who said it.
    struct Reviewed {
        word: ReviewWord,
        /// Its run in the phase.
        generation: i64,
        ;
        /// Absent if nobody asked it, because it reviews a design or somebody else's pull request.
        scope: ReviewScope,
    }

    /// What one reviewer says, and nothing that Orchard checked.
    struct OutsideClaim {
        result_id: Id,
        phase_id: Id,
        /// The run of that phase which said it.
        generation: i64,
        /// At least one, in the reviewer's words.
        parts: Vec<String>,
    }

    /// How the owner gets exactly this commit into a folder of its own, to test it before they
    /// decide. Orchard only shows these commands and runs neither.
    struct TestIt {
        folder: String,
        take: String,
        /// For afterwards. Orchard never removes the folder.
        remove: String,
    }

    struct Decided {
        kind: ResultVerdict,
        /// The account of the Lead if there is `leadSaid`.
        by: String,
        at: String,
        ;
        note: String,
        /// The request that sent the owner's note back with this result.
        receipt: String,
        /// Present if the Lead accepted it by the owner's setting. This is its own reason.
        lead_said: String,
        /// Present if nobody decided it: every check had passed, and the owner allows that with
        /// “Approve and start”.
        by_checks: ByChecks,
        /// Every required check as it was at that moment, by name. One can run again later. Absent
        /// for a decision from before Orchard kept this.
        checks: Vec<CheckThen>,
        /// The number of the project's setting that counted for the phase, also if the owner decided.
        setting: i64,
        /// What the reviews of exactly this commit had said by then, oldest first. Absent as `checks`.
        reviews: Vec<ReviewThen>,
    }

    struct CheckThen { name: String, state: CheckState, attempt: i64, }

    struct ReviewThen { result_id: Id, word: ReviewWord, }

    struct Message {
        id: Id,
        /// A decision is the owner's. An interpretation is the Lead's and never overrides the
        /// design.
        kind: MessageKind,
        text: String,
        at: String,
        ;
        /// The request that sent these words, on the owner's page. Absent for older messages.
        receipt: String,
        /// How a check ended that a phase still has to hear of. Only the owner's page gets it, which
        /// names no commit. `text` is for agents and does.
        check: CheckNews,
        /// Only for a note, and only on the owner's page.
        fate: Fate,
        /// The ID that a note had before the owner gave it other words. Only on the owner's page.
        first: Id,
        /// A note from before the current approval, or before earlier work was reopened. Where it differs,
        /// the approved design counts. Only on the owner's page. For an agent, `text` says it.
        outdated: bool,
        /// The agent at work has it, so it is not on its way any more. Only on the owner's page.
        has_it: bool,
    }

    /// `output` is the end of what it printed, and empty once a later run on that commit replaced it.
    struct CheckNews { name: String, state: CheckState, commit: String, output: String, }

    /// Everything a question needs as plain text, so a terminal can show the same.
    struct HelpRequest {
        id: Id,
        task_id: Id,
        phase_id: Id,
        /// `Run.generation` of the one that asked. Only that one can go on with an answer.
        generation: i64,
        kind: HelpKind,
        state: HelpState,
        /// Who is expected to answer now. The owner can take it over from the Lead.
        with: With,
        /// Goes up when anything about the question changes: its wording, its recommendation or who
        /// it is with. Send it back with every action on the question.
        version: i64,
        /// Counts from 1, which is the worker's own.
        wordings: i64,
        goal: String,
        situation: String,
        ask: String,
        blocking: bool,
        safe_default: String,
        attempts: Vec<String>,
        options: Vec<HelpOption>,
        /// The design approval this question is about. Older than the current one means outdated.
        publication: i64,
        revision: i64,
        account: String,
        asked_at: String,
        ;
        /// The Lead's words when it passed the question up.
        lead_note: String,
        /// Orchard's own reason why the owner has the question and not the Lead. Nobody else said
        /// it.
        owner_because: String,
        /// What a permission question asks for. The Lead can never answer one that has this.
        requested_scope: String,
        /// The worker's own words, if the Lead put others in their place. Without it all words are
        /// the worker's.
        original: Original,
        recommendation: String,
        /// An interpretation is the Lead's. It settles a routine question and decides nothing.
        answer: Answered,
        /// The Lead's interpretation that the owner replaced.
        corrected: Corrected,
        /// Why it closed without an answer.
        closed_because: String,
    }

    struct Original {
        goal: String,
        situation: String,
        ask: String,
        safe_default: String,
        attempts: Vec<String>,
        options: Vec<HelpOption>,
        ; recommendation: String,
    }

    struct HelpOption { response_id: Id, label: String, consequence: String, }

    struct Answered {
        kind: AnswerKind,
        /// The chosen option, or without one the words themselves.
        label: String,
        /// Which of the wordings it answers.
        wording: i64,
        by: String,
        at: String,
        ;
        /// Absent if none of the options was chosen, or there were none.
        response_id: Id,
        /// What the chosen option said would follow.
        consequence: String,
        /// What was said beside a chosen option.
        note: String,
        /// What the Lead based it on.
        basis: String,
    }

    struct Corrected { label: String, at: String, ; note: String, }

    struct InboxItem {
        id: Id,
        section: Section,
        kind: InboxKind,
        title: String,
        detail: String,
        task_id: Id,
        project: String,
        at: String,
        ; phase_id: Id, request_id: Id, artifact_id: Id, action_id: Id,
        /// The change that it is about, if its task has several.
        change_id: Id,
        /// How many open questions of one run this stands for, if there is more than one. `requestId`
        /// is the first of them. Those that the Lead has are not counted while others wait for the owner.
        questions: i64,
        /// Of `approve_design`, if nobody reviewed the newest version.
        unreviewed: Unreviewed,
        /// Why somebody proposed the action, in the words of an agent or an artifact type. Show it as a quote.
        why: String,
        /// What the worker said or did last, while it is at work.
        step: LatestStep,
        /// The yes is to a design, and not to the brief of a task where nobody designs. Only with
        /// `approve_design`.
        is_design: bool,
    }

    /// The first line of it, cut if it is long. `kind` is `said`, `ran` or `edited`.
    struct LatestStep { kind: LogKind, text: String, at: String, }

    /// One line of what needs the owner.
    struct InboxLine {
        of: LineOf,
        id: Id,
        priority: Priority,
        /// How many tasks stand still behind it, also those that wait for one of these.
        holds_up: i64,
        ;
        /// Of a `list`, see `ListWaits`.
        message: i64,
        /// Since when it waits, if anybody knows.
        since: String,
    }

    struct Inbox {
        /// In the order that the owner chose. An answer of the Lead is among them until they looked at it.
        items: Vec<InboxItem>,
        sorted: Sorted,
        /// The items under `needs_you`, and `asks`, `leads`, `proposals`, `threads` and `drafts`, all in one
        /// order. Every view keeps it.
        lines: Vec<InboxLine>,
        /// The initiatives that ask whether they are complete. They need the owner like the items
        /// under `needs_you`, but belong to no task. One in a paused project is not among them.
        asks: Vec<Id>,
        /// How many runs wait until the owner looked for an agent that a plugin started.
        /// `GET /api/left-runs` has them.
        left_runs: i64,
        /// The artifact types whose files changed since the owner agreed, while something of them is
        /// linked. `GET /api/kinds` has them.
        kinds: Vec<Id>,
        /// The projects in which a message to the Lead waits for a tap of the owner, because
        /// nothing starts it by itself. `POST /api/projects/:id/lead/messages` without a text does.
        leads: Vec<Id>,
        /// The Leads' lists of new tasks that wait for the owner, each once.
        /// `GET /api/projects/:id/proposals` has them.
        proposals: Vec<ListWaits>,
        /// The threads in which a message waits for a tap of the owner. See `Thread.waits`.
        threads: Vec<Id>,
        /// The numbers of the drafts of connected tools that wait for the owner. `GET /api/drafts`
        /// has them.
        drafts: Vec<i64>,
        /// The paused projects in which something waits that would ask otherwise. None of it is in
        /// the numbers and lists above.
        paused: Vec<WaitsThere>,
        ;
        /// One question about automatic actions on open pull requests published before the update.
        earlier: Vec<EarlierPublication>,
    }

    struct WaitsThere {
        project_id: Id,
        /// The questions of workers.
        questions: i64,
        /// Everything else.
        others: i64,
    }

    /// A connected tool: any tool that the owner lets read what needs them and how every project
    /// stands. It can change nothing, and leaves drafts only if the owner allows that too. Whoever can
    /// read the file that `command` names can do the same.
    struct Reader {
        id: Id,
        name: String,
        allowed_at: String,
        /// What its tool starts: a program and its arguments, for no shell.
        command: Vec<String>,
        /// Its file has no credential that counts, because Orchard could not write it at its last
        /// start or somebody changed it. It reads nothing until the owner connects it again.
        cut_off: bool,
        /// The owner lets it leave drafts of new tasks.
        may_draft: bool,
        /// Goes up with each tap about that. Send it back with the next one.
        choice: i64,
        /// How many of its drafts wait for the owner. Taking the tool back throws them away.
        drafts: i64,
        ;
        /// Absent if it did not read since Orchard started. Nobody writes that down.
        last_used_at: String,
    }

    /// The owner writes, an agent answers, and it goes on. It belongs to no project, and its agent
    /// sees none. Only the owner's tap starts a run in it, and each run reads the talk anew.
    struct Thread {
        id: Id,
        /// The first line of its first message, which is what the page calls it.
        begins: String,
        /// The number of its last message, and when that was written.
        newest: i64,
        at: String,
        /// `stopped` says that the last run did not end normally, also if the owner stopped it.
        status: LeadStatus,
        place: ThreadPlace,
        /// Orchard still cleans up after the last run, so no other one can start yet. That takes a
        /// moment. If it takes long, the log says why.
        is_ending: bool,
        /// An agent wrote something that the owner did not have on screen yet, on any device. Never
        /// for the owner's own words.
        unread: bool,
        /// The newest one.
        run: Run,
        /// The tasks that came from it, oldest first. The owner wrote them beside it, or accepted them
        /// in the list of a Lead that had it to read.
        became: Vec<Became>,
        /// The projects whose Leads the owner handed it to, each with the time that reached furthest.
        handed_to: Vec<HandedTo>,
        ;
        /// A message of the owner has no answer, no agent is at work and nothing of the last run is
        /// left, so it needs a tap. `POST /api/threads/:id/messages` without a text starts an agent
        /// for it. This is when the owner wrote the oldest of them. Absent while it is
        /// snoozed or settled.
        waits: String,
        /// When it comes back by itself, only while it is snoozed. The next message in it brings it back
        /// before that.
        until: String,
        /// The time until which it was snoozed, once that came. Absent again as soon as a page showed it,
        /// see `POST /api/threads/:id/seen`.
        back: String,
        /// The folder that it reads for good. Absent if it reads none.
        reads: FolderRead,
    }

    struct Became {
        task_id: Id,
        title: String,
    }

    /// The owner handed the thread to the Lead of this project, up to its message `newest` and with
    /// nothing that came after it. Whether the Lead read it is not known.
    struct HandedTo {
        project_id: Id,
        newest: i64,
        at: String,
    }

    struct CameFrom {
        thread_id: Id,
        /// `Thread.begins`.
        begins: String,
    }

    /// A folder of the owner's, and the commit of it that the newest run got a copy of.
    struct FolderRead {
        /// Absolute real path.
        folder: String,
        at: ReadAt,
    }

    struct ReadAt {
        /// The one that the folder stood on when the run started.
        branch: String,
        commit: String,
    }

    struct ThreadMessage {
        n: i64,
        from: Speaker,
        /// The owner's name, or the ID of the account that the agent ran on.
        by: String,
        at: String,
        text: String,
        ;
        /// The request that sent these words, on the owner's page. Absent for older messages.
        receipt: String,
        /// Only for the owner's. `with_lead` means that the agent at work got it.
        state: TalkState,
        /// Only for the owner's.
        fate: Fate,
        /// Only for an agent's, in a thread that reads a folder: what it had of it.
        read: ReadAt,
    }

    /// A new task that a connected tool wrote down. It is only a text until the owner gives it to a
    /// project's Lead, and then it is a text that this Lead reads. The tool also reads what workers wrote, so any of this can be their idea.
    struct Draft {
        number: i64,
        reader_id: Id,
        /// The owner's name for the tool.
        tool: String,
        /// What the tool named. The project can be paused by now, or not be there any more.
        project_id: Id,
        title: String,
        outcome: String,
        at: String,
        mentions: Mentions,
        ;
        /// It is thrown away then, if the owner does not open it before. Absent once they gave it to a
        /// Lead.
        goes_at: String,
        /// The project to whose Lead the owner gave it.
        given_to: Id,
        /// Absent if the tool wrote none.
        design: String,
    }

    /// What an outcome and a design say about Money, Permissions, Personal data and Release. It is
    /// shown and decides nothing.
    struct Mentions {
        /// Something stands under these headings.
        under: Vec<String>,
        /// These words stand somewhere, in a text whose headings nobody can tell for certain.
        somewhere: Vec<String>,
        /// Nobody can tell the headings for certain, so one can say something that is in neither
        /// list. Also without this, two empty lists do not mean that it says nothing.
        unclear: bool,
    }

    /// A list of new tasks that waits for the owner. A project has one for each message of theirs.
    struct ListWaits {
        project_id: Id,
        ;
        /// See `Proposal.message`, by its number.
        message: i64,
    }

    /// New tasks that the Lead proposes. The owner accepts them with one tap, without those that they leave
    /// out, or declines all.
    struct Proposal {
        number: i64,
        project_id: Id,
        /// The account that the Lead ran on.
        account_id: Id,
        at: String,
        state: ProposalState,
        why: String,
        tasks: Vec<ProposalLine>,
        /// They will test each line with `approves`, so accepting the list approves them too.
        checks: Vec<CheckCommand>,
        /// The project's base branch and the flags that lines wait for, both as they are now.
        base: String,
        flags: Vec<AwaitedFlag>,
        /// What the owner gave the Lead and the list can be made of. A line whose `design` is another one
        /// was perhaps worded anew by the Lead.
        drafts: Vec<ProposalDraft>,
        ;
        /// The owner's message that it is for. Only a newer list for the same one takes its place.
        message: ListFor,
        decision: ProposalDecision,
    }

    struct ProposalDraft {
        number: i64,
        tool: String,
        title: String,
        outcome: String,
        /// It came with another message than the one that the list is for.
        earlier: bool,
        ;
        /// Absent if the tool wrote none.
        design: String,
    }

    struct ListFor { n: i64, text: String, }

    /// Who decided about a list, and what allowed them to.
    struct ProposalDecision {
        /// The person.
        by: String,
        /// Their role, `owner`.
        role: String,
        /// `own_tap`.
        permission: String,
        at: String,
    }

    struct ActionComparison {
        rows: Vec<ActionRow>,
        ;
        shown: String,
        changed: String,
    }

    struct ActionRow {
        step: String,
        action: String,
        title: String,
        workflow: String,
        task: String,
        ;
        source: String,
    }

    struct ProposalLine {
        /// Its name inside the list.
        key: String,
        title: String,
        outcome: String,
        workflow: ProposalWorkflow,
        /// Markdown.
        design: String,
        /// Accepting the list approves this design too, or accepts this brief. Otherwise it becomes a draft.
        approves: bool,
        waits: Vec<ProposalWait>,
        ;
        limits: ActionComparison,
        /// Present if `design` is a brief. Then the tap lets only an agent design, and `starts` has only
        /// steps for that.
        is_brief: bool,
        initiative_id: Id,
        flag: String,
        /// Absent if it takes that of its initiative or project.
        priority: Priority,
        /// While the list is open, what the tap can let start, and absent if it does not approve the
        /// design. Once the list is accepted, what the owner let start, and absent for a line that asks
        /// them first.
        starts: ProposalStarts,
        /// The task that it became. Absent in an accepted list if the owner left it out.
        task_id: Id,
        /// The thread that the Lead made it of. The Host lets it name only one that it was given.
        came_from: CameFrom,
        /// See `Design.untouched`.
        untouched: Untouched,
        /// The number of the draft of a connected tool that `design` is, word for word. The Host says so,
        /// not the Lead.
        draft: i64,
        /// What the workflow leaves to the owner, with what the design recommends. Absent if that is
        /// nothing.
        optional: Vec<Optional>,
    }

    struct ProposalWait {
        /// The whole sentence is Orchard's. It also says so if this is reached.
        says: String,
        why: String,
        /// It holds nothing back any more, or the tap that accepts the list ends it. So a phase that waits
        /// for nothing else can start right after the tap.
        reached: bool,
        /// What the other task has to reach.
        until: Point,
        ;
        /// The other task if it exists already.
        on: Id,
        /// The other line of the list.
        on_new: String,
    }

    /// Two packs can each have a workflow with the same name, so the name alone says too little.
    struct ProposalWorkflow {
        id: Id,
        /// The name that a person reads.
        name: String,
        pack: String,
        /// As they were when the Lead sent the list. The tap is refused if they are others now.
        phases: Vec<WorkflowPhase>,
        ;
        version: String,
        stale: String,
        /// The Lead may accept these steps if started by hand, including those already underway.
        lead_by_hand: Vec<String>,
        /// The checks may accept these steps if this approval starts both the step and its successor.
        checks_together: Vec<String>,
        /// Absent if the pack is not there any more.
        pack_from: PackFrom,
    }

    /// The owner chooses the account, or that the line asks them first.
    struct ProposalStarts {
        /// By name: those that the Lead named, or else all of them, as far as the design wants them on. The
        /// Host decides that, and a tap says nothing about it. One that the owner leaves off never starts.
        phases: Vec<String>,
        ;
        suggested_models: Vec<SuggestedModel>,
        /// Once accepted, the owner's exceptions. Here phaseId is the step name, as in the tap.
        agents: Vec<PlannedAgent>,
        /// The one that the Lead suggests. Absent if it suggests none, so it is the usual one of the
        /// project. Once the list is accepted, the one that the owner took.
        account_id: Id,
    }

    struct Account {
        id: Id,
        name: String,
        kind: AccountKind,
        /// False with `why` when the tool is missing, signed out or at its usage limit. The
        /// Host still takes a start at a limit if the owner taps it. Nothing starts by itself then.
        available: bool,
        /// Access and billing details for the account settings.
        reach: String,
        pays: String,
        /// The page takes who pays from this and never from something that is missing. `pays` has the details, and is
        /// empty where the Host does not have them.
        billed: Billed,
        /// Amounts come later. The owner can only choose "not_set" or "no_limit" in the MVP.
        budget: Budget,
        /// "ask" means that only what the owner approved beforehand starts by itself on this account.
        /// No Lead does. The owner can change it only if `by_use` is there.
        starts: Starts,
        cannot: Cannot,
        ;
        /// What goes beyond the usual restrictions, to show before starting work.
        extra_access: String,
        /// Only a tap on Start or Continue can try this account despite the command warning.
        command_warning: String,
        why: String,
        /// True while the tool has not said anything definite yet. Until then nothing is known about it.
        asking: bool,
        /// Present if the tool was slow or failed when Orchard asked it again. `available` is then
        /// from an older answer, and a start asks the tool once more.
        kept: KeptAnswer,
        /// Present if only its usage limit is in the way, so the owner may try anyway.
        limit: UsageLimit,
        /// Work held by this account's limits, including holds on individual models.
        waiting_at_limit: Vec<LimitWait>,
        /// A stand-in can supply the same readings as a tool.
        reports_limits: bool,
        /// Absent for one that this Orchard was started without.
        at_limit: LimitChoice,
        /// Absent as `at_limit` is.
        keeps: KeepsRest,
        /// The plugin that started its agents. Nothing starts on it any more, and only earlier work names
        /// it. `kind` is then that of the plan that paid, and not the tool that worked.
        plugin: Id,
        /// True if asking the tool again cannot help before Orchard was started again. `why` says
        /// what to do.
        needs_restart: bool,
        /// Only on an account that is paid by use. `SetStarts` sends it back.
        by_use: PaidByUse,
        /// A mark of who is signed in, if the tool says so. It is another one for another person. The page
        /// sends it back with every tap that starts something, now or later. It never shows it.
        signed_in: String,
        /// Present if the tool does not say who is signed in. The owner has to read it before
        /// anything starts on it, by a tap or by itself.
        runs_as: String,
    }

    /// How much of the account's limit the owner keeps for themselves. Below it nothing new starts by itself,
    /// also not what they approved beforehand. What runs goes on, and their own taps still start something.
    struct KeepsRest {
        ;
        /// Absent if they keep nothing. `SetKeeps` sends it back.
        percent: u8,
        /// Why they can keep nothing here, in a sentence.
        locked: String,
    }

    /// What the owner chose for the moment when a run on a task ends at the limit of this account. Without
    /// a choice that holds nothing follows, and they are asked.
    struct LimitChoice {
        /// Of the newest one, or 0. `SetAtLimit` sends it back with `holds`.
        number: i64,
        /// It ends if one of its accounts, who is signed in there or the named model changes, and it never
        /// comes back.
        holds: bool,
        /// Every other account. None if `locked`.
        backups: Vec<LimitBackup>,
        ;
        /// Why the owner can choose nothing here, in a sentence.
        locked: String,
        step: LimitStep,
        /// Where it goes on: the account itself, or the backup.
        account_id: Id,
        /// The model that they named for it.
        asks: Asks,
        at: String,
        /// Why it counts no more, in a sentence. Absent if they took it back.
        ended: String,
    }

    struct LimitBackup {
        account_id: Id,
        /// Nothing goes on by itself there. The owner taps.
        taps: bool,
        ;
        /// Why it cannot be one, in a sentence.
        why_not: String,
    }

    /// Why the owner cannot do these with their words while an agent on this account works. The words can
    /// always wait until it has finished what it does then, and the owner can always stop it.
    struct Cannot {
        ;
        /// The agent reads them at its next step and goes on with its work. Absent if a run can do that. Then
        /// `Run.hears` says whether the one at work does.
        steer: String,
        /// It ends what it does and goes on with them, in the same conversation. Absent if that can be
        /// done, although the Host can still refuse it for one agent.
        interrupt: String,
    }

    /// A run whose agent a plugin started, before Orchard started agents only by itself. Nothing else starts
    /// beside it until the owner looked for that agent. `Looked` says that they did.
    struct LeftRun {
        phase_id: Id,
        generation: i64,
        /// What it was for, and where to look.
        says: String,
        /// When its agent started.
        since: String,
        /// Where it works, if it still does. An absolute path.
        folder: String,
        /// The name of the account that it ran on.
        account: String,
        ;
        /// The folder that the plugin was attached from. It can be gone.
        plugin: String,
        /// The folder with what the plugin wrote down about this run, if it is still there. It can name the
        /// conversation. No Orchard deletes it before the project.
        notes: String,
    }

    /// What came of asking a tool now.
    struct ToolAnswer {
        account: Account,
        at: String,
        /// If not, the tool is still thinking. Orchard goes on waiting, and `account` is from before.
        answered: bool,
    }

    /// What an account's tool says about its models. Orchard keeps no list of its own.
    struct Models {
        /// In the tool's order. Empty if nobody knows, and then `why` says so.
        models: Vec<OfferedModel>,
        ;
        why: String,
    }

    struct OfferedModel {
        /// What a run asks for.
        name: String,
        ;
        /// What people call it.
        title: String,
        /// The full name that `name` stands for at the moment.
        stands_for: String,
        /// How hard it can think, from little to much, in the tool's words. Absent if nobody knows,
        /// and empty if there is nothing to choose.
        efforts: Vec<String>,
        /// The tool takes this one if nobody asks for one. Absent if nobody knows.
        is_default: bool,
    }

    /// A model that the owner marked. It stands first wherever they choose one, and permits nothing.
    struct Favorite {
        account_id: Id,
        /// As the tool lists it, or did. It can be gone by now.
        model: String,
    }

    /// What an account's tool says about its limits. Orchard keeps it in memory only.
    struct WhatIsLeft {
        /// In the tool's order. Empty if nobody knows. Then `why` says so, or it is being read.
        limits: Vec<LeftOf>,
        /// The tool said something else that can matter, and Orchard does not know what it means.
        more: bool,
        /// Orchard asks the tool right now, and nobody waits for that. Pages hear when it is done, like
        /// of any change. What stands here meanwhile is from the last time.
        reading: bool,
        ;
        /// When Orchard asked, also without an answer that it understands. Absent if it did not,
        /// because the account is not ready or its tool does not say this.
        read_at: String,
        why: String,
    }

    struct LimitWait {
        task_id: Id,
        phase_id: Id,
        title: String,
        step: String,
        ;
        model: String,
        why: String,
        until: String,
    }

    struct LeftOf {
        ;
        /// Stable within the account. A source may have two rows with the same name.
        key: String,
        name: String,
        /// Decimal text preserves large integer counts.
        used: String,
        total: String,
        unit: String,
        /// Only for a percentage window understood by the tool adapter. Rounded down.
        left: u8,
        /// A fraction of a percent can be left even at zero above.
        used_up: bool,
        /// The models that share this limit, in the tool's words. Absent if it makes no groups.
        of: String,
        /// When it starts again. Absent if the tool does not say.
        resets: String,
        /// Absent wherever it would be a guess, such as without a time to start again.
        pace: Pace,
    }

    /// How a limit is used, compared with its time, when it was read. It holds up nothing.
    struct Pace {
        is: PaceIs,
        /// What would be left with even use until it starts again. In whole percent, rounded down.
        even: u8,
        ;
        /// When nothing is left at the speed so far, only for `over`. It can have passed since then.
        runs_out: String,
    }

    struct KeptAnswer {
        /// When the tool said last that it can be used.
        at: String,
        /// What went wrong since then.
        why: String,
    }

    struct UsageLimit {
        /// When it probably resets.
        until: String,
        /// The tool named no time, so this is an hour after the run that hit it.
        guessed: bool,
    }

    struct Pack {
        from: PackFrom,
        /// Absolute real path.
        folder: String,
        name: String,
        version: String,
        description: String,
        skills: Vec<Skill>,
        workflows: Vec<Workflow>,
    }

    struct Skill { name: String, description: String, }

    /// Apart from `Pack`, which every new task reads. The texts of a large pack are megabytes.
    struct SkillText {
        /// The whole `SKILL.md`, as an agent gets it.
        text: String,
    }

    struct Bundles {
        /// These come first, because something is to be done about them.
        refused: Vec<Refused>,
        attached: Vec<Bundle>,
    }

    /// A folder that the owner gave, of which nothing counts.
    struct Refused {
        what: FolderKind,
        folder: String,
        /// One sentence or two that say what to do.
        why: String,
    }

    /// A private folder that the owner attached when they started Orchard.
    struct Bundle {
        /// Absolute real path.
        folder: String,
        /// By name. `Pack` has the rest.
        packs: Vec<String>,
        /// Listed, but Orchard does nothing with them yet. Say so, or somebody waits for them.
        later: Vec<BundlePart>,
        name: String,
        version: String,
        description: String,
    }

    struct BundlePart { part: PartKind, name: String, description: String, }

    struct WorkflowCopy {
        scope: String,
        revision: i64,
        source: String,
        flow: Workflow,
        step_ids: Vec<String>,
        removable: Vec<String>,
        changes: Vec<WorkflowChange>,
        ;
        target: String,
        blocked: String,
    }

    struct Workflow {
        id: Id,
        name: String,
        version: String,
        description: String,
        /// Names exactly these phases and skills. Another one means that the pack was edited.
        fingerprint: String,
        /// Markdown a new design starts from.
        design_template: String,
        phases: Vec<WorkflowPhase>,
        ;
        /// Markdown a new brief starts from. Present exactly if an agent designs in this workflow. Then the
        /// owner writes only this.
        brief_template: String,
        /// What it leaves to the owner of each task, all of it off. Absent if that is nothing.
        optional: Vec<Optional>,
    }

    struct WorkflowPhase {
        name: String,
        purpose: String,
        proof: String,
        read_only: bool,
        skills: Vec<String>,
        ;
        actions: Vec<ActionRow>,
        /// The name of the phase that it belongs to. What is called a phase here is a step of it. Absent if
        /// the workflow is a flat list.
        part_of: String,
        /// Present if the agent of that phase does it, in one conversation with the other steps there that
        /// have this. Any other step has an agent of its own.
        shares_agent: bool,
        /// Reviews the same commit as the other steps of its phase.
        parallel: bool,
        /// Present if it comes before the approval: it designs, or reviews a design.
        designs: bool,
        /// Present if it is the independent review, which ends with a word.
        review: bool,
        /// Present if it or its phase is off until the owner switches it on for a task.
        optional: bool,
        /// Whom the workflow suggests to accept its result. Absent if that is the owner. It
        /// counts only once the owner chose it for a project.
        accept: SuggestedAccept,
    }

    /// How many tasks that are not over use a workflow. One that no such task uses is left out.
    struct WorkflowUse {
        workflow: Id,
        tasks: i64,
        /// So many of them keep another text of it than a new task gets, because it changed since they
        /// were made. A task never changes its own.
        earlier: i64,
    }

    struct SuggestedAccept {
        by: SuggestedWho,
        /// What has to hold for exactly the commit of the result.
        needs: Vec<AcceptNeed>,
    }

    /// Who accepts the results of each workflow in a project, as the owner set it. Without a setting
    /// the owner does.
    struct WhoAccepts {
        /// The newest one of each workflow, also one that was taken back.
        settings: Vec<AcceptSetting>,
        /// The Lead may do something else without a tap, such as an action of an artifact or opening a
        /// pull request. Another Lead or none ends that, like what this one may accept.
        lead_acts: bool,
        ;
        /// Absent also if the project has no Lead. As long as it is there, every result comes to the
        /// owner, whatever they set.
        only_by_tap: OnlyByTap,
    }

    struct AcceptSetting {
        number: i64,
        /// Its ID.
        workflow: Id,
        phases: Vec<AcceptBy>,
        at: String,
        since: SinceSet,
        /// What differs if `since` is `changed`.
        changes: Vec<WorkflowChange>,
        ;
        /// The account that the Lead has to work on. Absent if it accepts nothing.
        lead_account_id: Id,
        /// Since then it counts for nothing: the owner took it back, gave the project another Lead
        /// or none, or the Lead's account is gone or has other settings, or they took back their yes to it.
        ended_at: String,
        /// `Workflow.fingerprint` of the text that `changes` leads to. A tap that gives the same
        /// again sends it. Absent if the workflow is gone.
        fingerprint: String,
    }

    /// One text, or one list of names, of a workflow or of a skill that it names.
    struct WorkflowChange {
        /// Where it is, such as `workflow`, `phases`, `Implement`, `purpose`.
        place: Vec<String>,
        ;
        /// Absent if it is new.
        was: String,
        /// Absent if it is gone.
        now: String,
    }

    /// What a worker or the Lead reported about its tools, its skills or Orchard itself.
    struct Feedback {
        id: Id,
        expected: String,
        observed: String,
        /// What it cost.
        impact: String,
        account: String,
        at: String,
        ;
        reproduction: String,
        hypothesis: String,
        /// Where it came from. Absent if the Lead said it.
        task_id: Id,
        task_title: String,
        phase_id: Id,
        phase_name: String,
    }

    /// Orchard adds the branch itself, after the owner accepted. The worker has no part in it.
    struct Delivery {
        state: DeliveryState,
        /// The name that Orchard added it as, or tries. The same as the phase's `branch`. After the
        /// owner chose `otherName`, it is that one, also for later results. Whether the owner
        /// renamed or deleted it since is not known.
        branch: String,
        ;
        /// Why it failed, in plain words.
        why: String,
        /// Set when it failed. A name of its own for this result, or the usual one if that is what
        /// failed.
        other_name: String,
    }

    struct LogLine {
        n: i64,
        /// The number of the run that it belongs to.
        run: i64,
        at: String,
        kind: LogKind,
        text: String,
        ;
        /// It goes on where the line of kind `said` before it ended, with nothing between them.
        goes_on: bool,
        step: AgentStep,
    }

    /// What an agent's tool did, in the same words for every tool. Several lines of a run can be about
    /// one step. The last one says how it stands, and what it leaves out holds as an earlier one said
    /// it.
    struct AgentStep {
        id: String,
        does: AgentDoes,
        state: AgentStepState,
        ;
        /// The step of the helper that did it.
        within: String,
        /// The agent goes on meanwhile.
        background: bool,
        /// What a command ended with.
        code: i32,
        /// All that the tool was given, as it came.
        given: String,
        /// All that came back, as it came.
        got: String,
        edits: Vec<AgentEdit>,
        plan: Vec<AgentTodo>,
        /// Some of it was too much to keep.
        cut: bool,
        /// Some of it is too long for a list. The line's own address has it.
        more: bool,
    }

    /// Without `was` and `now` the tool only named the file.
    struct AgentEdit { path: String, ; was: String, now: String, }

    /// Without a `state` it has not begun.
    struct AgentTodo { text: String, ; state: AgentStepState, }

    /// Says itself what it compares, so files can never be shown under another commit's name.
    struct Changes {
        /// The commit or set-aside ref that was asked for, exactly as asked.
        of: String,
        from: String,
        /// The commit that `of` names.
        to: String,
        files: Vec<FileChange>,
        /// All others that changed, without what changed in them.
        more: Vec<ChangedName>,
    }

    /// What one more wait of the task would be about now.
    struct CouldWait {
        /// The step that the task is at. It and every step after it would wait.
        step: StepKind,
        /// The tasks that it cannot wait for from there until they are merged, or accepted if they
        /// only read.
        not: Vec<CannotWait>,
        ;
        /// The name of the phase, if `step` is one.
        phase: String,
    }

    /// `why` is Orchard's sentence, such as that both would wait for ever.
    struct CannotWait { task_id: Id, why: String, }

    /// What Continue would bring into the work with one `newerBase`. It is refused if nobody can tell.
    struct WouldBring {
        /// The branch as the owner knows it.
        branch: String,
        /// How many commits the work does not have yet. With 0 there is nothing to bring in.
        commits: i64,
        /// The files that would not fit. The next worker would get both sides and solve that.
        conflicts: Vec<String>,
        /// Files with work of this task that was merged there and taken out again. The work would
        /// lose it too.
        taken_back: Vec<String>,
    }

    /// The same as in a `FileChange`.
    struct ChangedName {
        path: String,
        added: i64,
        removed: i64,
        ;
        becomes: FileKind,
    }

    struct FileChange {
        path: String,
        added: i64,
        removed: i64,
        ;
        /// Unified diff. Absent when the file is binary or too large.
        patch: String,
        /// What kind of file it is from now on, if that is news.
        becomes: FileKind,
    }

    /// All that a pull request for a finished task would send, before anything is sent. If
    /// something speaks against it, the answer is a refusal that says what.
    struct PullRequest {
        /// Send it back as it is. If anything of it changed, the tap is refused.
        sends: Sends,
        /// The newest commit of the branch that it is for. A newer one refuses nothing, because the
        /// same would be sent.
        base_commit: String,
        /// When Orchard read that commit.
        base_read_at: String,
        changes: Changes,
        /// What the owner can change before it is sent. In a text of its own Orchard broke words apart
        /// that would do something on GitHub, and in one of the owner it breaks none.
        title: String,
        text: String,
        /// Branches that can still be there from earlier ones, once this one takes their place.
        /// Orchard removes none.
        leaves: Vec<LeftBranch>,
        ;
        /// What one reads now at the pull request that it goes onto. This tap does not change it, so
        /// say that the owner should look if it still fits.
        stays: StaysThere,
        /// How the artifact type in `sends.becomes` opens it, with everything that the owner changed about that
        /// for this place. What is `fixed` there is so in `title`, `text` and `draft`, and nobody can
        /// change it. Absent if GitHub's program `gh` opens it, or if it is open already.
        create: KindAction,
        /// Begin with "As a draft".
        draft: bool,
        /// Why this title cannot be sent as it is.
        title_problem: String,
        /// What words in this text would do on GitHub, such as call somebody.
        text_does: String,
        /// What somebody else wants to open for this work. `title`, `text` and `draft` are theirs then, as
        /// far as they said something, and no word of them does anything on GitHub.
        wish: WishToSend,
        /// The one that was sent before: one that did not get to the end and that this one would
        /// replace, or one that was opened and that this one comes after. Send it back too.
        instead: SendingShown,
        /// GitHub takes the files in `programs` only from some sign-ins, and did not say whether
        /// from this one. If not, sending fails.
        programs_unsure: bool,
        /// Something of this task was merged before, and others changed the same lines since. So
        /// nobody can tell whether all of it is still there. Say it before the tap.
        merged_unsure: bool,
        /// The files in which this does not fit together with `base_commit`, so that somebody has to
        /// decide what becomes of them before a merge. It refuses nothing. Absent if git could not
        /// tell, or not in time: then nobody knows.
        conflicts: Vec<String>,
    }

    struct WishToSend {
        /// Send it back.
        id: Id,
        by: WishBy,
        /// Which of `title`, `text` and `draft` are theirs. The owner sees them marked as such.
        gave: Vec<String>,
        /// What Orchard proposes without it.
        own_title: String,
        own_text: String,
        own_draft: bool,
        ;
        why: String,
        /// Why it waits for the owner although they gave a right for it.
        problem: String,
    }

    /// Who may open a pull request of a project. The start is only the owner.
    struct MayCreate {
        /// `MayCreateNow.number`, and 0 if it is only the owner. Send it back.
        number: i64,
        /// Each choice of `who`, `draft` and `words` with the whole sentence for it. Empty if nobody else
        /// can have the right, and `why` says why.
        choices: Vec<CreateChoice>,
        ;
        now: MayCreateNow,
        why: String,
    }

    /// What the owner can allow with the approval of a design. Empty if no pull request comes of it.
    #[derive(Default)]
    struct MayDraft {
        ;
        kept: KeptForPerson,
        /// What Orchard would do. Send it and `shown` back to allow it.
        says: String,
        shown: String,
        /// Why nobody can allow it here.
        why: String,
        /// Orchard opens one by itself in this project anyway, once the owner accepted the work.
        after_yes: bool,
    }

    struct CreateChoice {
        /// The account, the artifact type and exactly what the actions in the sentence do.
        shown: String,
        who: WhoMay,
        draft: bool,
        /// Title and text can be words of an agent that the owner did not read.
        words: bool,
        says: String,
    }

    struct MayCreateNow {
        /// The mark kept with this right, for comparison with CreateChoice.shown.
        shown: String,
        number: i64,
        who: WhoMay,
        draft: bool,
        words: bool,
        says: String,
        by: String,
        at: String,
        ;
        /// Why it does nothing now.
        rests: String,
        kept: KeptForPerson,
    }

    /// What the owner can copy from an accepted review to its pull request. Orchard sends none of it.
    /// Each part is Markdown in which no word of the reviewer does anything on GitHub.
    struct ReviewText {
        /// Which commit it is about, and what the review says.
        start: String,
        /// The summary, each finding with the heaviest first, and what could not be checked. If
        /// `Review.whose` is `others_copy`, the owner chooses each one.
        parts: Vec<ReviewPart>,
        /// That a model wrote it.
        end: String,
    }

    /// The same words twice. Orchard's own link to the line stands only in `text`.
    struct ReviewPart {
        /// For the owner to read before they choose it.
        read: String,
        /// What goes into the text.
        text: String,
    }

    /// The words of a pull request at GitHub. Somebody else can have written them.
    struct StaysThere { title: String, text: String, }

    /// Any refusal. Nothing changed, unless `message` says that something did. Show it, then load the
    /// state again.
    struct Refusal {
        error: Problem,
        message: String,
        ;
        /// A project limit currently holds the start.
        project_limit: bool,
        /// It is in the way that the owner archived this project. It can be brought back.
        archived_project: Id,
        /// From the transaction that refused an archive, even when its preflight was clear.
        archive_blocked: ArchiveBlocked,
    }

    #[derive(Default)]
    struct Changed {
        /// Load these again. If all four are empty, load everything again.
        tasks: Vec<Id>,
        projects: Vec<Id>,
        threads: Vec<Id>,
        artifacts: Vec<Id>,
    }
}

/// What the tap rests on. Progress words (for example which checks have passed) can change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AcceptanceFact {
    pub kind: AcceptanceKind,
    pub target: String,
    pub later: bool,
    pub then: Vec<AcceptanceAction>,
}

/// The follow-up action and its conditions, without display text or current readings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AcceptanceAction {
    pub action: Id,
    pub shown: String,
    pub conditions: Vec<Condition>,
}

/// All that would leave this computer, besides the files, the title and the text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sends {
    /// The accepted result that it is about. The commit has exactly its files.
    pub result_id: Id,
    pub host: String,
    pub repository: String,
    /// Everybody can read it.
    pub public: bool,
    /// Everybody in the company that owns it can read it, and nobody else.
    pub internal: bool,
    /// The branch it is for.
    pub base: String,
    pub branch: String,
    /// The one commit starts from this one.
    pub parent: String,
    /// Name and address, as the owner's own git says. The commit names them as its author and as
    /// its committer.
    pub author: String,
    /// The last line of the commit. The rest is the title.
    pub credit: String,
    /// The changed files that GitHub itself can run, without those that are gone. Sending may also start programs that the task
    /// does not change, with the repository's secrets and before anybody merges.
    pub programs: Vec<String>,
    /// Checks that had not passed when it was accepted.
    pub not_passed: Vec<NotPassed>,
    /// The number of the open pull request that this goes onto, as another commit on top of what was
    /// sent before. Its title and text stay as they are at GitHub, so `text` is empty and only the
    /// commit gets the title. Absent if this opens a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onto: Option<i64>,
    /// The commit of the base branch that came into the work after `parent`. It becomes the second
    /// parent, so the commit is a merge, and `changes` compares with this one instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined: Option<String>,
    /// The commit that was sent of the change that this one stands on, as long as this one shows its work
    /// too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stands_on: Option<String>,
    /// The artifact type whose artifact it becomes. Absent if none that the owner allowed can follow it, and if
    /// this opens nothing new.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub becomes: Option<Becomes>,
}

/// Once it is open, the task has it as an artifact of this artifact type, and whatever the owner chose for that
/// artifact type counts for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Becomes {
    pub kind_id: Id,
    pub title: String,
    /// The program of the artifact type opens it. Otherwise GitHub's program `gh` does, or it is open already.
    pub opens: bool,
    /// Stands for how that artifact type opens it there, so a yes is one to exactly that. Only with `opens`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// What a rule of the owner lets happen there without another tap.
    pub by_itself: Vec<ActsThen>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NotPassed {
    pub name: String,
    pub state: CheckState,
}

/// One that was sent, as it was on screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SendingShown {
    pub id: Id,
    pub tries: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct CheckCommand {
    pub name: String,
    /// Program and arguments. Never a shell string.
    pub command: Vec<String>,
    /// It may use this computer's own network. Then it can reach every program that listens
    /// there. If it listens on all addresses itself, other computers can reach it on a Mac. On Linux
    /// it changes nothing: a check reaches only servers that it starts itself, and a result that is
    /// no pass says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loopback: Option<bool>,
}

/// Who accepts the result of one phase.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AcceptBy {
    pub phase: String,
    pub who: AcceptWho,
    /// What has to hold for exactly the commit of the result before the Lead can accept it. Always
    /// empty for the owner.
    pub needs: Vec<AcceptNeed>,
}

/// How a project looks and what its tasks are called. It says nothing about the state of anything.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct ProjectIdentity {
    pub icon: ProjectIcon,
    /// Exactly one, shown in the place of the icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// `#rrggbb`. It may be hard to see on some theme, so a page adapts it.
    pub color: String,
    /// 2 to 4 of A to Z and 0 to 9, starting with a letter. Its tasks are called by it, such as `RGW-14`.
    pub key: String,
}

/// How the owner tries a result of the project themselves, in a browser. It is no check and proves
/// nothing. The program has to listen on the port that `PORT` names, and stay in the foreground.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct HowToTry {
    /// Program and arguments. Never a shell string.
    pub command: Vec<String>,
    /// The address to open there, from its first slash, such as `/needs`.
    pub opens: String,
    /// The owner's line beside the link, such as what it does not show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// How to draw a table. Each of these is the name of a column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct Chart {
    pub kind: ChartKind,
    pub x: String,
    /// All in the same unit.
    pub y: Vec<String>,
    /// The one of `y` that shows how it was before the change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

/// What the owner chose for a run, in the tool's own words. It takes its own default for what is
/// absent. This is what it was asked for, and not what answered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct Asks {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How hard it thinks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// What a message to a Lead is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct About {
    pub kind: AboutKind,
    pub task_id: Id,
    /// Of the question, the result or the artifact. Absent for the task itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    /// The words on screen. The Lead gets the same ones. If they are other ones now, the tap is
    /// outdated.
    pub says: String,
}

/// An account, and what the owner asks its tool for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Agent {
    pub account_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asks: Option<Asks>,
}

/// Which thing at the host, in a part of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct VersionOf {
    /// Such as `tide/timer`.
    pub scope: String,
    /// Such as `12`.
    pub name: String,
}

/// The flag of a task that exists and that a line of a Lead's list waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AwaitedFlag {
    pub task_id: Id,
    /// Absent if it has none any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
}

/// What an account that is paid by use goes by, for a tap that lets it start by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PaidByUse {
    /// Of all settings of the account. If one of them changes, it is another mark, and `starts` is
    /// "ask" again. The page never shows it.
    pub mark: String,
    /// Goes up with each change of `starts` or `mark`, so a tap that comes late changes nothing.
    pub number: i64,
}

/// The newest approval of a task to start by itself: its number, and whether it still held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StartsShown {
    pub number: i64,
    pub holds: bool,
}

/// Made by the client for one tap, or by the bridge for one tool call.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct RequestId(String);

impl RequestId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// For the second thing that one tap asks for, so that a repeat of it finds both.
    pub fn second(&self) -> Self {
        Self(format!("{}.2", self.0))
    }
}

impl TryFrom<String> for RequestId {
    type Error = &'static str;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
        if (1..=128).contains(&id.len()) && id.bytes().all(allowed) {
            Ok(Self(id))
        } else {
            Err("requestId must be 1 to 128 letters, digits, dots, hyphens or underscores")
        }
    }
}

received! {
    /// Not a tap, so it has no `requestId`.
    struct SignIn { code: String, }

    struct NewProject {
        request_id: RequestId,
        name: String,
        repo: String,
        /// `Repository.git` as it was on screen. Refused as outdated if the folder leads elsewhere
        /// now.
        git: String,
        base: String,
        checks: Vec<CheckCommand>,
        how_to_try: Option<HowToTry>,
    }

    /// Changes just the name, independently of executable settings.
    struct RenameProject {
        request_id: RequestId,
        name: String,
        was: String,
    }

    struct ChangeProject {
        request_id: RequestId,
        name: String,
        base: String,
        /// Tasks whose design was approved before keep the checks they have.
        checks: Vec<CheckCommand>,
        /// The settings on screen before the change.
        was: SettingsShown,
    }

    /// A key that another project has or had is refused. The earlier ones of this one still find its tasks.
    struct SetIdentity {
        request_id: RequestId,
        identity: ProjectIdentity,
        /// `Project.identity` as it was on screen.
        was: ProjectIdentity,
    }

    /// Reads the branch before anything is changed, so a wrong name is refused.
    struct SetUpstream {
        request_id: RequestId,
        /// Absent takes it away.
        upstream: Option<UpstreamAt>,
        /// What was on screen. Absent if there was none.
        was: Option<UpstreamAt>,
    }

    /// Starts nothing.
    struct SetHowToTry {
        request_id: RequestId,
        /// Absent takes it away.
        how_to_try: Option<HowToTry>,
        /// `Project.howToTry` as it was on screen.
        was: Option<HowToTry>,
    }

    struct SaveWorkflow {
        request_id: RequestId,
        base: String,
        restore: Option<String>,
        compared: String,
        steps: Option<Vec<EditedStep>>,
    }

    /// Starts nothing. It is only for results that come after it, of tasks that keep exactly this
    /// text of the workflow. Without a Lead nobody can choose it.
    struct SetAccepts {
        request_id: RequestId,
        workflow: Id,
        /// `Workflow.fingerprint` as it was on screen.
        fingerprint: String,
        /// Every phase of the workflow, in order.
        phases: Vec<AcceptBy>,
        /// The account of the project's Lead on screen, if the Lead accepts anything.
        lead_account_id: Option<Id>,
        /// The workflow's newest setting on screen, also if it had ended.
        was: Option<SeenSetting>,
    }

    /// Ending a setting keeps its number, so both go back. `ended` says whether `endedAt` was there.
    struct SeenSetting { number: i64, ended: bool, }

    /// The owner accepts everything again. What the Lead accepted before stays.
    struct TakeBackAccepts {
        request_id: RequestId,
        /// `AcceptSetting.number` of each.
        numbers: Vec<i64>,
    }

    /// The owner decides a result themselves that is with the Lead.
    struct TakeResult { request_id: RequestId, result_id: Id, }

    /// The answer comes before anything is sent. Then the task says how far it is.
    struct SendPullRequest {
        request_id: RequestId,
        /// Both as they were on screen.
        sends: Sends,
        instead: Option<SendingShown>,
        title: String,
        text: String,
        /// Only for one that this opens. Say it as it was on screen, also if it was fixed.
        draft: Option<bool>,
        /// `PullRequest.wish.id`, if there was one on screen.
        wish: Option<Id>,
    }

    /// Nobody asks again for the same work, and no right opens anything for the task any more.
    struct DeclineWish { request_id: RequestId, wish: Id, }

    /// Takes one off the page that is out of date. It decides nothing.
    struct PutWishAway { request_id: RequestId, wish: Id, }

    /// The owner's right counts for this task again, for what they accept or somebody asks for from now on.
    struct LetRuleCount {
        request_id: RequestId,
        /// `SaidNo.id`
        no: Id,
        /// `SaidNo.rule`
        rule: i64,
    }

    /// `who`, `draft`, `words` and `says` are one of `MayCreate.choices`. Without them only the owner
    /// opens one again.
    struct SetMayCreate {
        shown: Option<String>,
        request_id: RequestId,
        number: i64,
        who: Option<WhoMay>,
        draft: Option<bool>,
        words: Option<bool>,
        says: Option<String>,
    }

    struct FinishPullRequest {
        request_id: RequestId,
        shown: SendingShown,
        /// `SentPullRequest.becomes.byItself` as on screen. The Host refuses if more can happen by itself now.
        by_itself: Option<Vec<ActsThen>>,
    }

    /// Leaves one as it is that did not get to the end. It changes nothing at GitHub, and the owner
    /// can still finish it.
    struct LeavePullRequest {
        request_id: RequestId,
        shown: SendingShown,
        /// How far it came, as it was on screen.
        problem: String,
    }

    /// Goes on without the phases of `Task.rest`.
    struct LeaveOut { request_id: RequestId, rest: Rest, effects: Option<Vec<AcceptanceFact>>, }

    struct BringBack {
        request_id: RequestId,
        access: Option<Vec<LinkChoice>>,
        /// `Task.leftOut.id` as on screen.
        left_out: Id,
    }

    struct UpstreamAt {
        host: String,
        repository: String,
        branch: String,
        /// Who opens its pull requests: the ID of an artifact type that can, or `gh`. Absent lets Orchard take
        /// the only artifact type that can, and otherwise `gh`.
        opens: Option<String>,
    }

    struct SettingsShown { name: String, base: String, checks: Vec<CheckCommand>, }

    /// Lets the project's present checks count for a task that keeps older ones.
    struct RenewChecks {
        request_id: RequestId,
        /// `Project.checks` as on screen.
        checks: Vec<CheckCommand>,
        /// The number of the continuing approval if the owner ticked the choice again.
        accept_under: Option<i64>,
        /// `OlderChecks.checks` as on screen.
        was: Vec<CheckCommand>,
    }

    /// Not a change, so a repeat after a restart of Orchard runs it again.
    struct TryCheck {
        request_id: RequestId,
        check: CheckCommand,
        /// The branch to try it on, which can be one that is not saved yet.
        base: String,
        /// The newest trial on screen. Absent if there is none.
        newest: Option<Id>,
    }

    /// Starts the project's program from this result, on this computer only. Not a change, so a
    /// repeat after a restart of Orchard starts it again.
    struct StartPreview {
        request_id: RequestId,
        result_id: Id,
        commit: String,
        /// `Project.howToTry` as it was on screen.
        how_to_try: HowToTry,
        /// The one that `GET /api/previews` showed. Absent if there was none.
        newest: Option<Id>,
    }

    struct StopPreview { request_id: RequestId, preview_id: Id, }

    struct StopTrial { request_id: RequestId, trial_id: Id, }

    struct SetLead {
        request_id: RequestId,
        /// Absent turns the Lead off.
        account_id: Option<Id>,
        starts_itself: bool,
        /// The setting on screen before the change, or absent if there was no Lead.
        was: Option<LeadShown>,
        /// The generation of the Lead's run if one was going on.
        working: Option<i64>,
        /// What it asks its tool for, from its next run on.
        asks: Option<Asks>,
    }

    struct SetProjectLimit {
        request_id: RequestId,
        field: LimitField,
        /// A positive whole number or zero for No limit. For review, the count on screen.
        value: i64,
        /// The previous choice. For review, the token limit on screen.
        was: Option<i64>,
    }

    struct SetAgent {
        request_id: RequestId,
        /// Absent takes it away. The page then asks at each start.
        agent: Option<Agent>,
        /// `Project.agent` on screen.
        was: Option<Agent>,
    }

    struct LeadShown { account_id: Id, starts_itself: bool, asks: Option<Asks>, }

    /// One tap for a review: the task, its design as shown, and its first worker. Everything is
    /// `Incoming` as it was on screen.
    struct StartReview {
        warning: Option<String>,
        request_id: RequestId,
        look: Id,
        id: VersionOf,
        version: String,
        design: String,
        /// `Incoming.checks`, or empty if none of them should run its code.
        checks: Vec<String>,
        account_id: Id,
        /// `Account.signedIn` on screen.
        signed_in: Option<String>,
        /// `Paused.number` on screen. This task then goes on, and the others stay paused. Absent if
        /// the project is not paused.
        pause: Option<i64>,
        asks: Option<Asks>,
    }

    struct NewTask {
        request_id: RequestId,
        title: String,
        outcome: String,
        workflow: Id,
        /// `Workflow.fingerprint` as it was on screen.
        fingerprint: String,
        design: String,
        /// The draft of a connected tool that it was made of. It ends with this.
        draft: Option<i64>,
        /// The thread that they had beside it. It stays, and the task says that it came from there.
        /// Not together with a draft.
        thread: Option<Id>,
        /// An open one of the project, to which it then belongs.
        initiative: Option<Id>,
    }

    struct NewRevision {
        request_id: RequestId,
        text: String,
        /// The revision on screen when editing started.
        after: i64,
        /// Present for a design in a task that has [`Designing`]. Otherwise this is a brief.
        is_design: Option<bool>,
        /// With `isDesign`: `Designing.accepted.number` when the owner began to write.
        accepted: Option<i64>,
    }

    /// The owner lets agents design from a brief. It approves nothing.
    struct AcceptBrief {
        limits: Option<String>,
        request_id: RequestId,
        /// `Designing.brief.number` on screen.
        revision: i64,
        /// What the owner wrote in its place. It is saved with this tap, and the agents get it.
        text: Option<String>,
        /// The newest revision on screen.
        newest: i64,
        /// `Designing.accepted.number` on screen, or 0.
        accepted: i64,
        /// `Task.plan.version` on screen.
        plan: i64,
        /// Every open question.
        closes: Vec<SeenRequest>,
        /// The workers this stops, and `Designing.undoes`.
        stops: Vec<SeenWorker>,
        undoes: Vec<Id>,
        /// With the same tap: these steps start by themselves. Only steps that design.
        starts_itself: Option<ByItself>,
    }

    /// A separate permission for this builder to read reviews on the draft approved with it.
    #[derive(Serialize)]
    struct HandleReviews {
        phase_id: Id,
        account_id: Id,
        /// Individually chosen writers. Never everyone.
        reviewers: Vec<Id>,
        /// Across all conversations on this draft, from 1 to 10.
        starts: i64,
        /// Answered rounds per conversation, from 1 to 3.
        rounds: i64,
        /// May reopen accepted work for small requests inside the approved design, using the task’s tries.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repair: Option<bool>,
        /// May post the builder’s answers to this draft.
        answer: bool,
    }

    struct Approval {
        reviews: Option<HandleReviews>,
        limits: Option<String>,
        request_id: RequestId,
        access: Option<Vec<LinkChoice>>,
        effects: Option<Vec<AcceptanceFact>>,
        revision: i64,
        /// The newest revision on screen. Approving an older one is possible, but never by
        /// accident.
        newest: i64,
        /// The publication number on screen, or 0.
        publication: i64,
        /// `Designing.accepted.number` on screen. Absent where nobody designs.
        accepted: Option<i64>,
        /// `Task.plan.version` on screen. The flag and the waits are approved with the design.
        plan: i64,
        closes: Vec<SeenRequest>,
        /// The workers this stops, and the undecided results it makes outdated.
        stops: Vec<SeenWorker>,
        outdates: Vec<Id>,
        /// `Task.leftOut.id`, which this ends.
        left_out: Option<Id>,
        /// `review.resultId` of this version in `Task.designing`, or of the newest one before it that has one for
        /// the same `accepted`. Then this one changed since, and the owner approves it all the same.
        review: Option<Id>,
        /// The owner wants no review. Only with `Designing.needsReview` on screen, and without this it is
        /// refused then.
        without_review: Option<bool>,
        /// With the same tap: these phases start by themselves from now on.
        starts_itself: Option<ByItself>,
        /// One for each of `Task.optional`. The approval holds for exactly these.
        optional: Option<Vec<ChosenOptional>>,
        /// Each flag of the design, in that order. With it Orchard moves these flags from now on.
        /// Absent approves the design without that. If this version counts already, it has to be absent: what the
        /// owner agreed to for its flags stays.
        rollouts: Option<Vec<ReadPlan>>,
        /// With the same tap: Orchard may open the work of this task as a draft.
        drafts: Option<YesToDrafts>,
        /// `Task.namesChanges` as it was on screen, or what the owner went on without in a task that has
        /// several changes.
        changes: Option<ReadChanges>,
        behind: Option<String>,
    }

    struct ReadChanges {
        named: Vec<ReadChange>,
        out: Vec<ReadChangeOut>,
        /// The `leftOut.id` of each of `Task.changes` that this design names and that is not merged. This ends
        /// them.
        left_out: Vec<Id>,
    }

    struct ReadChange { name: String, id: Option<Id>, merged: Option<bool>, }

    struct ReadChangeOut { id: Id, pull_request: Option<i64>, unfinished: Option<bool>, }

    /// Both from `MayDraft`, as they were on screen. If one is another one now, the tap is outdated.
    struct YesToDrafts { says: String, shown: String, }

    /// Put the earlier result back on the task for a fresh decision.
    struct LeaveRepair {
        request_id: RequestId,
        result_id: Id,
        generation: i64,
        save: i64,
    }

    /// Nothing more of the task goes to its place without a tap.
    struct EndDrafts {
        request_id: RequestId,
        /// `AllowsDrafts.number` on screen.
        number: i64,
        /// Withdraw only review starts and replies, keeping draft publication independent.
        reviews_only: Option<bool>,
    }

    struct ChosenOptional { part: OptionalPart, name: String, on: bool, }

    /// The choice the Host resolved, before a short model name became a full one.
    struct StepChoice {
        phase_id: Id,
        step_name: Option<String>,
        project_id: Option<Id>,
        source: String,
        account_id: Id,
        model: Option<String>,
        effort: Option<String>,
    }

    /// The complete choice on screen for a step that differs from the task.
    struct StepAgent {
        phase_id: Id,
        account_id: Id,
        signed_in: Option<String>,
        asks: Option<Asks>,
    }

    /// The phases that start by themselves, and the account for that. One that had a worker goes on
    /// from its save.
    struct ByItself {
        choices: Option<Vec<StepChoice>>,
        agents: Option<Vec<StepAgent>>,
        account_id: Id,
        /// Each with `Phase.run.generation` on screen, or 0.
        phases: Vec<SeenWorker>,
        /// `Account.signedIn` on screen.
        signed_in: Option<String>,
        /// `Task.startsBefore`, or 0 and false if it is absent.
        before: StartsShown,
        /// Both as in `Start`.
        pause: Option<i64>,
        pace: Option<i64>,
        asks: Option<Asks>,
        /// It becomes `Project.agent`, unless there is one by then.
        keep: Option<bool>,
        /// `Project.startsFrom` on screen.
        starts_from: String,
        /// `StartsItself.tries` that the owner chose, at most 3. Absent is 0.
        tries: Option<i64>,
        /// Orchard may accept a step by itself if every check passes on it, but never a review or the
        /// last step. Absent is false, and then the owner accepts each one.
        checks_accept: Option<bool>,
        /// The page said that the checks of the pull request count too. Absent is false.
        request_checks: Option<bool>,
        /// The exact commands beside the tap. Required when checks may accept.
        checks_shown: Option<Vec<CheckCommand>>,
    }

    /// The same for a design that is approved already, and only for phases without a worker so far.
    /// It takes the place of an earlier one.
    struct StartByItself {
        keep: Option<bool>,
        choices: Option<Vec<StepChoice>>,
        agents: Option<Vec<StepAgent>>,
        request_id: RequestId,
        account_id: Id,
        /// Each with 0, because none had a worker on screen.
        phases: Vec<SeenWorker>,
        /// `Account.signedIn` on screen.
        signed_in: Option<String>,
        /// `Task.startsBefore`, or 0 and false if it is absent.
        before: StartsShown,
        /// Both as in `Start`.
        pause: Option<i64>,
        pace: Option<i64>,
        publication: i64,
        /// The newest revision on screen.
        newest: i64,
        /// `Task.plan.version` on screen.
        plan: i64,
        asks: Option<Asks>,
        /// These as in `ByItself`.
        starts_from: String,
        tries: Option<i64>,
        checks_accept: Option<bool>,
        request_checks: Option<bool>,
        /// The exact commands beside the tap. Required when checks may accept.
        checks_shown: Option<Vec<CheckCommand>>,
    }

    /// Nothing of this starts by itself any more.
    struct AskFirst {
        request_id: RequestId,
        /// `StartsItself.number` or `GoesOn.number` on screen.
        number: i64,
    }

    /// The owner is asked after this run, whatever they chose for the limit of its account.
    struct AskAtLimit {
        request_id: RequestId,
        /// `AfterLimit.generation` on screen.
        generation: i64,
    }

    /// A question exactly as it was on screen.
    struct SeenRequest { id: Id, version: i64, }

    /// A worker exactly as it was on screen.
    struct SeenWorker { phase_id: Id, generation: i64, }

    /// From here on nothing in the project starts by itself.
    struct PauseProject {
        request_id: RequestId,
        /// `Pausing.newest` on screen.
        newest: i64,
        /// The workers on screen, to stop all of them now. Absent lets them finish.
        stops: Option<Vec<SeenWorker>>,
        /// Workers shown waiting for disk space. Absent when none were shown.
        waits: Option<Vec<SeenWorker>>,
    }

    /// From here on this always needs a person there, whatever a rule, a Lead or an approval says.
    struct AlwaysNeedsPerson { request_id: RequestId, action: KeptAction, }

    /// Ends it. What waits only for that goes on only if it is in `lets`, and the rest needs its own tap.
    struct NeedsNoPerson {
        request_id: RequestId,
        /// `KeptHere.number`
        number: i64,
        /// Each `WouldGoOn` on screen.
        shown: Vec<ThenShown>,
        /// Those of them that the owner lets go on.
        lets: Vec<ThenShown>,
    }

    struct ThenShown {
        id: Id,
        about: String,
    }

    /// Archives the project, with all of `Archiving` as it was on screen. Its workers
    /// stop, and it is paused when it comes back.
    struct ArchiveProject {
        request_id: RequestId,
        newest: i64,
        stops: Vec<SeenWorker>,
        open_tasks: i64,
        pull_requests: Vec<SeenPullRequest>,
        waited_for_by: Vec<Id>,
    }

    struct SeenPullRequest { task_id: Id, number: i64, }

    struct BringProjectBack {
        request_id: RequestId,
        /// `ArchivedProject.pause` on screen.
        pause: i64,
    }

    /// Everything that Orchard has of an archived project goes for good. The owner's repository stays.
    struct DeleteProject {
        request_id: RequestId,
        /// `ArchivedProject.pause` on screen.
        pause: i64,
        /// The name of the project, as the owner typed it.
        name: String,
        /// `ArchivedProject.onlyHere` on screen.
        only_here: i64,
    }

    /// The project goes on, and with it what starts by itself.
    struct GoOn {
        request_id: RequestId,
        /// `Paused.number` on screen.
        pause: i64,
        /// `Pausing.starts` on screen.
        starts: Vec<SeenStart>,
    }

    struct SeenStart { phase_id: Id, approval: i64, }

    /// One task goes on while its project stays paused, or is held again.
    struct InPause {
        request_id: RequestId,
        /// `Paused.number` on screen.
        pause: i64,
        /// `Task.pace` on screen.
        pace: i64,
        /// Workers shown waiting for disk space. Absent when none were shown.
        waits: Option<Vec<SeenWorker>>,
    }

    /// A phase's newest save as it was on screen.
    struct SeenSave { phase_id: Id, number: i64, }

    struct Start {
        /// The project token warning on screen, if any.
        warning: Option<String>,
        request_id: RequestId,
        /// The command warning shown beside Try anyway, for this run alone.
        command_warning: Option<String>,
        account_id: Id,
        /// `Account.signedIn` on screen.
        signed_in: Option<String>,
        publication: i64,
        /// `Task.plan.version` on screen.
        plan: i64,
        /// The newest generation on screen, or 0.
        generation: i64,
        /// The commit it would start from, as shown.
        base_commit: String,
        /// What the next worker gets, as shown.
        earlier: Vec<Id>,
        waiting: Vec<Id>,
        /// `Paused.number` on screen. This task then goes on, and the others stay paused. Absent if
        /// the project is not paused.
        pause: Option<i64>,
        /// `Task.pace` on screen, with `pause`.
        pace: Option<i64>,
        asks: Option<Asks>,
        /// As in `ByItself`.
        keep: Option<bool>,
        /// `revision` of the newest version in `Task.designing`, which this worker would read. Only for a step
        /// that reviews the design.
        design: Option<i64>,
    }

    struct Continue {
        /// The project token warning on screen, if any.
        warning: Option<String>,
        request_id: RequestId,
        /// The command warning shown beside Try anyway, for this run alone.
        command_warning: Option<String>,
        account_id: Id,
        /// `Account.signedIn` on screen.
        signed_in: Option<String>,
        publication: i64,
        /// `Task.plan.version` on screen.
        plan: i64,
        /// The newest generation on screen, or 0.
        generation: i64,
        /// The commit it would start from, as shown.
        base_commit: String,
        /// What the next worker gets, as shown.
        earlier: Vec<Id>,
        waiting: Vec<Id>,
        /// The newest save and set-aside edits on screen.
        save: i64,
        set_aside: Option<String>,
        /// Both as in `Start`.
        pause: Option<i64>,
        pace: Option<i64>,
        asks: Option<Asks>,
        /// `Phase.newerBase` on screen, if the owner wants it in the work before the worker starts.
        /// Orchard merges it. Where files conflict, the worker gets both sides and solves that. Then
        /// `baseCommit` is this one.
        newer_base: Option<String>,
        /// As in `Start`.
        design: Option<i64>,
    }

    struct Stop { request_id: RequestId, generation: i64, }

    /// Goes to who is shown. Refused if someone else would get the owner's words now.
    struct Note {
        warning: Option<String>,
        request_id: RequestId,
        text: String,
        publication: i64,
        /// The phase's newest worker, or 0, and whether it was at work.
        generation: i64,
        working: bool,
        outdates: Option<Id>,
        /// True if the worker at work ends now and goes on with this first. Refused if it cannot, and then it
        /// works on and nothing is written down.
        interrupt: Option<bool>,
        /// True if the worker at work is told that this waits, and goes on. Refused if it cannot be told, and
        /// then nothing is written down. Not together with `interrupt`.
        steer: Option<bool>,
    }

    /// The owner changes what they wrote to an agent, or takes it back. It starts nothing. Refused from
    /// the moment on that an agent got it.
    struct ChangeWords {
        request_id: RequestId,
        /// `n` of a message to a Lead or in a thread, as text.
        message: String,
        /// Its text on screen.
        was: String,
        /// Left out, it is taken back.
        text: Option<String>,
    }

    /// The same for a note to a phase. The new words count under the approval on screen.
    struct ChangeNote {
        request_id: RequestId,
        message: Id,
        was: String,
        text: Option<String>,
        publication: i64,
    }

    /// The agent at work ends now and goes on with this message of the owner first, which waits already.
    /// Refused if it got the message, if another agent is at work, or if it cannot go on. Then it works on.
    struct InterruptWith {
        warning: Option<String>,
        request_id: RequestId,
        /// As in `ChangeWords`.
        message: String,
        /// Its text on screen.
        was: String,
        /// Of the run at work on screen.
        generation: i64,
    }

    /// The same with a note to a phase.
    struct InterruptWithNote {
        warning: Option<String>,
        request_id: RequestId,
        message: Id,
        was: String,
        generation: i64,
        publication: i64,
    }

    struct ResultDecision {
        request_id: RequestId,
        result_id: Id,
        commit: String,
        publication: i64,
        /// Every required check and its state as shown. "outdated" if any of them differs now.
        checks: Vec<SeenCheck>,
        /// Whether this tap finishes the change, even when it sends nothing.
        finishes: Option<bool>,
        /// The effects of this choice on the final result. Absent means none.
        effects: Option<Vec<AcceptanceFact>>,
        /// Needed to accept while a check failed, is missing or is still running.
        despite_checks: Option<bool>,
        decision: Verdict,
        /// If it goes back: what the owner chose for the findings of its newest review.
        findings: Option<SendFindings>,
        /// What should change, if it goes back. If it is accepted, what the owner tested themselves.
        note: Option<String>,
        /// With the same tap that sends it back: the phase goes on once, as soon as it can. Absent
        /// only records the note.
        continues: Option<Continues>,
        /// With the same tap that accepts it: a pull request. Refused, and nothing is accepted, if
        /// it would not be exactly what `GET /api/tasks/:id/pull-request?result=` said before.
        sends: Option<SendsThen>,
    }

    /// Refused if this is not the newest review of what the phase made any more.
    struct SendFindings {
        /// `ChangeReview.resultId`.
        review_id: Id,
        chosen: Vec<FindingChosen>,
        others: Option<Vec<OtherReview>>,
        round: Option<i64>,
    }

    struct OtherReview {
        review_id: Id,
        chosen: Vec<FindingChosen>,
    }

    /// As `SendPullRequest`. Once it is accepted it stays so, whatever becomes of this. How far that
    /// came stands in `Task.pullRequest`.
    #[derive(Serialize)]
    struct SendsThen {
        sends: Sends,
        instead: Option<SendingShown>,
        title: String,
        text: String,
        draft: Option<bool>,
        wish: Option<Id>,
    }

    /// A check of the project as it was on screen. One that did not run yet waits, with attempt 0.
    struct SeenCheck { name: String, state: CheckState, attempt: i64, }

    struct Reopen {
        request_id: RequestId,
        /// The accepted result being reopened.
        result_id: Id,
        /// The approval on screen, for which the next worker redoes the phase.
        publication: i64,
        /// Accepted results of later phases that this undoes, as shown.
        undoes: Vec<Id>,
        /// Open questions and newest saves of later phases that this discards, as shown.
        closes: Vec<SeenRequest>,
        saves: Vec<SeenSave>,
        /// The completed initiative that this opens again. Absent if its initiative is open or it
        /// has none.
        opens: Option<SeenInitiative>,
        /// `Task.leftOut.id`, which this ends.
        left_out: Option<Id>,
        /// The newest design on screen. Only for a step that designs.
        design: Option<SeenDesign>,
        note: String,
        /// What the owner chose for the findings of the newest review of this phase's change.
        findings: Option<SendFindings>,
        /// With the same tap: the phase goes on once, as soon as it can. Absent only opens it.
        continues: Option<Continues>,
    }

    /// `review` is as in `Approval`.
    struct SeenDesign { revision: i64, review: Option<Id>, }

    /// An initiative exactly as it was on screen.
    struct SeenInitiative { id: Id, version: i64, }

    struct NewInitiative {
        request_id: RequestId,
        name: String,
        goal: String,
        reached_when: String,
        /// A day such as 2027-01-30.
        wanted_by: Option<String>,
    }

    /// All of it replaces what was there.
    struct ChangeInitiative {
        request_id: RequestId,
        version: i64,
        name: String,
        goal: String,
        reached_when: String,
        wanted_by: Option<String>,
    }

    /// The owner says that it is complete. This drops the tasks in `open` and stops their workers.
    /// Everything comes from `Initiative.warning` as it was on screen.
    struct Complete {
        request_id: RequestId,
        version: i64,
        results: Vec<Id>,
        open: Vec<SeenTask>,
        unchecked: Vec<SeenTask>,
        waited_for_by: Vec<Id>,
    }

    /// `WarnedTask.taskId` and its `state`.
    struct SeenTask { task_id: Id, state: String, }

    struct OpenInitiative { request_id: RequestId, version: i64, }

    /// Of a project, an initiative or a task. It starts nothing.
    struct SetPriority {
        request_id: RequestId,
        /// What it said itself on screen. Absent if that came from above.
        was: Option<Priority>,
        /// Absent to take what stands above it.
        priority: Option<Priority>,
    }

    struct SortInbox { request_id: RequestId, sorted: Sorted, }

    /// The owner looked at what the Lead answered to these questions. It decides nothing.
    struct LookedAt { request_id: RequestId, questions: Vec<Id>, }

    /// Tasks go only into an open initiative, and only out of an open one.
    struct MoveTask {
        request_id: RequestId,
        /// The initiative on screen. Absent if the task had none.
        was: Option<Id>,
        /// Absent for none.
        initiative_id: Option<Id>,
    }

    /// The whole plan beside the design. It replaces what was there.
    struct SetPlan {
        request_id: RequestId,
        /// `Task.plan.version` on screen.
        version: i64,
        /// Absent if the change ships behind no flag.
        flag: Option<String>,
        waits: Vec<NewWait>,
    }

    struct NewWait {
        on: Id,
        step: StepKind,
        /// The name of the phase, if `step` is one.
        phase: Option<String>,
        until: Point,
        why: Option<String>,
    }

    /// The owner says by hand that a point of a task is reached, or not any more.
    struct SayPoint {
        request_id: RequestId,
        /// The accepted result of the task's last phase.
        result_id: Id,
        flag: Option<String>,
        /// The highest `Word.number` on screen, or 0.
        newest: i64,
        point: Point,
        reached: bool,
        note: Option<String>,
    }

    /// Nothing of the task can start until it is taken up again. Its work is kept.
    struct DropTask {
        request_id: RequestId,
        /// The publication number on screen, or 0.
        publication: i64,
        /// The accepted result of the whole task: of its last phase that was not left out.
        result_id: Option<Id>,
        /// The workers this stops.
        stops: Vec<SeenWorker>,
        waited_for_by: Vec<Id>,
        note: Option<String>,
    }

    struct TakeUpTask {
        request_id: RequestId,
        publication: i64,
        result_id: Option<Id>,
        /// The completed initiative that this opens again, if its initiative is one.
        opens: Option<SeenInitiative>,
    }

    /// From now on the owner's rules act for these tasks again, as they were on screen.
    struct LetRulesAct { request_id: RequestId, tasks: Vec<RestShown>, }

    /// `RulesRest` with the IDs of its `then`.
    struct RestShown { task_id: Id, since: i64, then: Vec<Id>, }

    /// Adds one accepted result to the owner's repository.
    struct AddBranch {
        request_id: RequestId,
        result_id: Id,
        /// The name on the button: `branch` or `otherName` of the `Delivery` on screen.
        branch: String,
    }

    struct RunChecks {
        request_id: RequestId,
        /// The newest save, and what every required check said about it.
        commit: String,
        checks: Vec<SeenCheck>,
    }

    /// Stops this one check. The project's others go on. The owner can run it again later.
    struct StopCheck {
        request_id: RequestId,
        /// The save it runs on.
        commit: String,
        name: String,
        attempt: i64,
    }

    /// Goes to who is shown. Refused if someone else would get the owner's words now.
    struct Answer {
        request_id: RequestId,
        version: i64,
        publication: i64,
        /// 1 answers what the worker asked in its own words. Absent for the newest wording.
        wording: Option<i64>,
        /// Absent for "none of these", which needs a note.
        response_id: Option<Id>,
        note: Option<String>,
        /// The phase's newest worker, or 0, and whether it was at work.
        generation: i64,
        working: bool,
        outdates: Option<Id>,
        /// With the same tap: the phase goes on once, as soon as it can. Absent only records the
        /// answer. Refused if a question of the phase would still be open after it.
        continues: Option<Continues>,
        /// The answers to other questions of the same run. All are recorded, or none.
        more: Option<Vec<MoreAnswer>>,
    }

    /// Its fields are as in `Answer`.
    struct MoreAnswer {
        question_id: Id,
        version: i64,
        publication: i64,
        wording: Option<i64>,
        response_id: Option<Id>,
        note: Option<String>,
    }

    /// `Phase.run` on screen, which goes on with the same account, model and effort. Refused if it was
    /// at work, if another run than this one asked or made the result, or if anything of this is another
    /// one by now.
    struct Continues {
        /// The project token warning on screen, if any.
        warning: Option<String>,
        account_id: Id,
        asks: Option<Asks>,
        /// `Account.signedIn` on screen.
        signed_in: Option<String>,
        /// `Task.plan.version` on screen.
        plan: i64,
        /// The newest revision on screen.
        newest: i64,
        /// `Phase.startsWithout.says` on screen. Without it, or if it says something else by then,
        /// nothing goes on that would start without a merge.
        without: Option<String>,
        /// Both as in `Start`.
        pause: Option<i64>,
        pace: Option<i64>,
        /// As in `ByItself`.
        starts_from: String,
    }

    struct Take { request_id: RequestId, version: i64, }

    /// Changes nothing, so there is nothing to compare.
    struct AskTool { request_id: RequestId, }

    struct AskLead {
        warning: Option<String>,
        request_id: RequestId,
        version: i64,
        account_id: Id,
        /// `Account.signedIn` on screen. Not compared if the Lead was at work, because nothing starts.
        signed_in: Option<String>,
        /// The Lead's newest generation on screen, or 0.
        generation: i64,
        /// That run was still going on, so the question goes to it and nothing starts.
        working: bool,
        waiting: Vec<Id>,
        /// `Paused.number` on screen. Not compared if the Lead was at work. Absent if the project is
        /// not paused.
        pause: Option<i64>,
    }

    /// Another Lead begins fresh. The messages stay for the owner. Nothing starts, and
    /// what has no answer waits for the next run.
    struct RefreshLead {
        request_id: RequestId,
        /// As in `WriteToLead`. If it is at work, this stops it.
        generation: i64,
        working: bool,
        newest: i64,
        mark: Option<i64>,
    }

    /// Starts the Lead with the same tap, unless it is at work. Then the message waits for it.
    struct WriteToLead {
        warning: Option<String>,
        request_id: RequestId,
        /// Left out, the tap only starts the Lead for the messages that have no answer.
        text: Option<String>,
        /// Hands over a thread with the text, which it then needs. The text is the wish.
        thread: Option<UpTo>,
        /// Goes with the text, as it stood on screen.
        about: Option<About>,
        /// With a text: the open initiative of the project in which the owner wants it.
        initiative: Option<Id>,
        /// With a text: one that the same tap makes for it, or nothing happens. Not together with
        /// `initiative`.
        new_initiative: Option<NewAim>,
        /// The Lead gets this draft of a connected tool to read, and it waits for the owner no more.
        /// Without a text the message says to make a task of it.
        draft: Option<i64>,
        /// The Lead's account, which this may start.
        account_id: Id,
        /// `Account.signedIn` on screen. Not compared if the Lead was at work, because nothing starts.
        signed_in: Option<String>,
        /// The Lead's newest generation on screen, or 0, and whether it was at work.
        generation: i64,
        working: bool,
        /// The last message on screen, or 0.
        newest: i64,
        /// The last `LeadMark.n` below that message. Absent if there is none. It says what the Lead
        /// still gets.
        mark: Option<i64>,
        /// As in `AskLead`.
        pause: Option<i64>,
        /// Both as in `Note`. Only with a text or a draft, and to a Lead at work.
        interrupt: Option<bool>,
        steer: Option<bool>,
    }

    /// The first words to the Lead of a project that had none on screen, or that the same tap makes.
    /// It chooses the Lead, keeps the words and starts it, or does nothing of this.
    struct BeginWithLead {
        warning: Option<String>,
        request_id: RequestId,
        /// Either this or `project`.
        project_id: Option<Id>,
        project: Option<FreshProject>,
        /// The rest as in `WriteToLead`. It can be left out only with a draft.
        text: Option<String>,
        thread: Option<UpTo>,
        draft: Option<i64>,
        /// Not in a new project.
        initiative: Option<Id>,
        /// One that the same tap makes. Not together with `initiative`.
        new_initiative: Option<NewAim>,
        /// Leads the project from now on, and starts with this. No question of a worker starts it before
        /// the owner allows that in the settings.
        account_id: Id,
        signed_in: Option<String>,
        asks: Option<Asks>,
        pause: Option<i64>,
    }

    struct FreshProject {
        name: String,
        /// The whole path on screen. It must be unused unless a checkout is named.
        folder: String,
        checkout: Option<Checkout>,
    }

    /// An existing repository, with the same settings as NewProject.
    struct Checkout {
        git: String,
        base: String,
        checks: Vec<CheckCommand>,
        how_to_try: Option<HowToTry>,
    }

    /// Make an empty project without choosing or starting a Lead.
    struct CreateFolder {
        request_id: RequestId,
        name: String,
        folder: String,
    }

    struct NewAim { name: String, goal: String, reached_when: String, wanted_by: Option<String>, }

    /// A thread as far as the page showed it.
    struct UpTo { thread_id: Id, newest: i64, }

    /// All tasks of the list on screen but those that the owner leaves out, or nothing.
    struct AcceptProposal {
        limits: Option<Vec<String>>,
        request_id: RequestId,
        proposal: i64,
        /// The `ProposalLine.key` of each line that becomes no task. Refused if another line waits for one,
        /// or if none is left. Absent if the owner takes all of them.
        leaves: Option<Vec<String>>,
        /// Both from `Proposal`. If one is another one now, the tap is outdated.
        base: String,
        flags: Vec<AwaitedFlag>,
        /// `Project.startsFrom` on screen.
        starts_from: String,
        /// Each line that starts by itself as soon as nothing is in its way. The others ask the owner
        /// first.
        starts: Vec<LineStart>,
        /// Present if one of them starts with the usual agent of the project, which neither the Lead
        /// nor the owner named. If the project has another one now, the tap is outdated.
        usual: Option<UsualAgent>,
        /// `Paused.number` on screen, with `starts`. What starts then waits until the project goes on.
        /// Absent if the project is not paused. If that is different now, the tap is outdated.
        pause: Option<i64>,
        /// As in `ByItself`, for each task of `starts`. Absent without one.
        tries: Option<i64>,
        /// Only the tasks and steps named at the tick, in list and workflow order.
        checks_accept: Option<Vec<CheckedStep>>,
        request_checks: Option<bool>,
        /// With the same tap: Orchard may open the work of each task as a draft whose design this
        /// approves.
        drafts: Option<YesToDrafts>,
        /// Each line whose design this approves and that has `optional`.
        optional: Option<Vec<LineOptional>>,
    }

    /// One choice for each of `ProposalLine.optional`.
    struct LineOptional { key: String, chosen: Vec<ChosenOptional>, }

    struct CheckedStep { key: String, step: String, }

    struct UsualAgent {
        /// `Project.agent` on screen.
        agent: Option<Agent>,
    }

    struct LineStart {
        /// Here phaseId is the step name.
        choices: Option<Vec<StepChoice>>,
        agents: Option<Vec<StepAgent>>,
        key: String,
        account_id: Id,
        /// `Account.kind` and `Account.signedIn` on screen.
        kind: AccountKind,
        signed_in: Option<String>,
        asks: Option<Asks>,
    }

    struct DeclineProposal { request_id: RequestId, proposal: i64, }

    /// Begins a thread and starts its agent with the same tap.
    struct StartThread {
        request_id: RequestId,
        text: String,
        account_id: Id,
        /// `Account.signedIn` on screen.
        signed_in: Option<String>,
        asks: Option<Asks>,
        /// The full path of a git repository that every run in this thread reads. It gets a copy of the
        /// last commit there, and nothing changes the folder. With it, `git` and `commit` are needed.
        folder: Option<String>,
        /// `Repository.git` of it as it was on screen. Refused as outdated if the folder leads
        /// elsewhere now.
        git: Option<String>,
        /// `Repository.commit` of it as it was on screen. Refused as outdated if there is a newer one.
        commit: Option<String>,
    }

    /// Starts the agent with the same tap, unless one is at work. Then the message waits for it.
    struct WriteInThread {
        request_id: RequestId,
        /// Left out, the tap only starts an agent for the messages that have no answer.
        text: Option<String>,
        /// The account that this may start, which can be another one than before.
        account_id: Id,
        /// `Account.signedIn` on screen. Not compared if an agent was at work, because nothing
        /// starts. The same goes for `asks`.
        signed_in: Option<String>,
        asks: Option<Asks>,
        /// `Thread.run` on screen, and whether it was at work.
        generation: i64,
        working: bool,
        /// `Thread.newest` on screen.
        newest: i64,
        /// Both as in `Note`. Only with a text and to an agent at work.
        interrupt: Option<bool>,
        steer: Option<bool>,
    }

    /// The page showed the thread. It starts nothing and approves nothing.
    struct SeeThread {
        request_id: RequestId,
        /// The last message that was on screen. What came after it stays unread.
        newest: i64,
        /// `Thread.back` on screen. The end of any other snooze stays unseen.
        back: Option<String>,
    }

    /// The owner settles a thread, snoozes it or takes it back. It starts, stops and deletes nothing, and
    /// nothing starts once the time is over.
    struct PutAway {
        request_id: RequestId,
        away: bool,
        /// Only with `away`: it comes back then, in milliseconds since 1970. That is at most a year from
        /// now. Without it the thread is settled.
        until: Option<i64>,
        /// What was on screen: `Thread.newest`, the generation of its newest run, and whether that was at
        /// work. A run can end without a message, so the last message alone does not say it. A later
        /// message brings a thread back by itself.
        newest: i64,
        generation: i64,
        working: bool,
    }

    struct AllowReader {
        request_id: RequestId,
        /// The owner's own words for it. One line of at most 100 characters.
        name: String,
    }

    struct TakeBackReader { request_id: RequestId, }

    struct ClearStorage {
        request_id: RequestId,
        /// `Measured.clearable` as it was on screen. If any of it changed since, nothing goes.
        of: Vec<ClearThis>,
    }

    struct ClearThis { is: Clears, id: Id, version: i64, }

    /// Whether a connected tool may leave drafts from now on. Those that it left stay.
    struct LetDraft {
        request_id: RequestId,
        allow: bool,
        /// `Reader.choice` as it was on screen.
        choice: i64,
    }

    /// The owner has the draft before them, so its 30 days begin again.
    struct OpenedDraft { request_id: RequestId, }

    struct ThrowAwayDraft { request_id: RequestId, }

    /// The owner looked for the agent of this run, and it does not work any more.
    struct Looked {
        request_id: RequestId,
        /// `LeftRun.generation` on screen.
        generation: i64,
    }

    /// Whether an account that is paid by use may start by itself. A Lead also needs
    /// `SetLead.starts_itself`, and both need a budget.
    struct SetStarts {
        request_id: RequestId,
        starts: Starts,
        /// `Account.by_use` on screen, so a yes never counts for other settings.
        by_use: PaidByUse,
    }

    /// What follows at the limit of an account. It counts for runs that end after this tap.
    struct SetAtLimit {
        request_id: RequestId,
        /// `LimitChoice.number` and `holds` on screen.
        number: i64,
        holds: bool,
        /// Absent if the owner wants to be asked.
        then: Option<ThenAtLimit>,
    }

    struct SetKeeps {
        request_id: RequestId,
        /// From 1 to 99. Absent if the owner keeps nothing.
        percent: Option<u8>,
        /// `KeepsRest.percent` on screen before the change.
        was: Option<u8>,
    }

    struct ThenAtLimit {
        step: LimitStep,
        /// Where it goes on: the account itself, or the backup.
        account_id: Id,
        /// The full name of the model. A lighter one has to be named.
        asks: Option<Asks>,
        /// `Account.signed_in` on screen, of the account that has the limit.
        signed_in: Option<String>,
        /// The same of `account_id`.
        theirs: Option<String>,
    }

    struct SetFavorite {
        request_id: RequestId,
        /// `OfferedModel.name`.
        model: String,
        is_favorite: bool,
    }

    struct SetBudget {
        request_id: RequestId,
        budget: BudgetChoice,
        /// The setting on screen before the change.
        was: Budget,
        /// `Allowing.starts` on screen. Absent, nothing may start with it.
        starts: Option<Vec<SeenStart>>,
        /// `Allowing.goesOn` on screen. Absent, nothing may go on with it.
        goes_on: Option<Vec<SeenWorker>>,
        /// `Allowing.later` on screen. Refused if it is true by now and was not there.
        later: Option<bool>,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct EditedStep {
    #[cfg_attr(test, ts(optional, rename = "askMe"))]
    pub ask_me: Option<Vec<String>>,
    #[cfg_attr(test, ts(optional))]
    pub id: Option<String>,
    pub name: String,
    pub lane: String,
    pub purpose: String,
    pub proof: String,
}

// Keep the step name in refusals for fields (such as roles) that the owner cannot edit.
impl<'de> Deserialize<'de> for EditedStep {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Fields {
            #[serde(rename = "askMe")]
            ask_me: Option<Vec<String>>,
            id: Option<String>,
            name: String,
            lane: String,
            purpose: String,
            proof: String,
            #[serde(flatten)]
            other: std::collections::BTreeMap<String, serde::de::IgnoredAny>,
        }
        let Fields {
            ask_me,
            id,
            name,
            lane,
            purpose,
            proof,
            other,
        } = Fields::deserialize(d)?;
        if let Some(field) = other.keys().next() {
            return Err(serde::de::Error::custom(format!(
                "{name} cannot change {field}"
            )));
        }
        Ok(Self {
            ask_me,
            id,
            name,
            lane,
            purpose,
            proof,
        })
    }
}
