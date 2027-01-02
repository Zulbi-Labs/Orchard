//! What the Host needs from the parts behind it. HTTP, sign-in and tokens end here: whoever
//! implements this can trust the owner's name and the worker, and nothing else.

use std::future::Future;

use serde::{Deserialize, Serialize};

use crate::{by_use::Token, tools::Tool, types::*};

pub type Reply<T> = Result<T, Refusal>;

impl Refusal {
    pub fn new(error: Problem, message: impl Into<String>) -> Self {
        Self {
            error,
            message: message.into(),
            project_limit: None,
            archived_project: None,
            archive_blocked: None,
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// Which lines of a log or of the news are wanted. The newest ones if nothing is said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct LogPart {
    pub after: Option<i64>,
    pub before: Option<i64>,
}

/// Declares the operations.
macro_rules! desk {
    ($(#[$note:meta])* trait $desk:ident {
        $($(#[$doc:meta])* $name:ident($($arg:ident: $type:ty),*) -> $out:ty;)*
    }) => {
        $(#[$note])*
        pub trait $desk: Send + Sync + 'static {
            $($(#[$doc])*
            fn $name(&self $(, $arg: $type)*) -> impl Future<Output = Reply<$out>> + Send;)*
        }
    };
}

desk! {
    /// Everything the signed-in owner can see and do. `owner` is their name.
    ///
    /// A change carries `request_id`. A repeat with the same ID must change nothing and answer
    /// with the current state. The Host does not remember them.
    trait OwnerDesk {
        inbox() -> Inbox;
        sort_inbox(owner: &str, sort: SortInbox) -> Inbox;
        look_at_answers(owner: &str, looked: LookedAt) -> Inbox;
        /// The file of the panel at this address, as `PanelAt` has it. It is not closed yet.
        panel(address: &str) -> String;
        /// What some evidence shows, by the number of the file. Never a page, which only has a panel's
        /// address.
        evidence_file(file: i64) -> ShownFile;
        /// Sorts of artifacts, each from one folder. This runs nothing.
        kinds() -> Kinds;
        /// Copies a folder, so that the owner can agree to it. This runs nothing.
        bring_kind(owner: &str, new: BringKind) -> Kinds;
        /// Deletes Orchard's copy of it.
        take_out_kind(owner: &str, kind: &str, out: TakeOutKind) -> Kinds;
        /// From then on Orchard may run its program, as long as its files are those on screen.
        agree_to_kind(owner: &str, kind: &str, agree: AgreeToKind) -> Kinds;
        take_back_kind(owner: &str, kind: &str, back: TakeBackKind) -> Kinds;
        /// What this text would change. It keeps nothing.
        look_at_rule(owner: &str, artifact: &str, look: LookAtRule) -> RuleLook;
        look_at_override(owner: &str, kind: &str, look: LookAtOverride) -> OverrideLook;
        set_override(owner: &str, kind: &str, new: SetOverride) -> Kinds;
        remove_override(owner: &str, kind: &str, remove: RemoveOverride) -> Kinds;
        /// Whether what this person writes goes to agents without a tap.
        choose_person(owner: &str, kind: &str, choose: ChoosePerson) -> Kinds;
        /// The one that changed last comes first.
        artifacts() -> Vec<ArtifactSummary>;
        /// Asks the programs of the artifact types that may know this text. It keeps nothing.
        find_artifact(text: &str) -> Found;
        /// What the owner's rules let happen by itself at one that an artifact type found, once it is linked to
        /// this task. `place` is where the artifact type said that it is, and empty if it did not.
        would_act(task: &str, kind: &str, theirs: &str, place: &str) -> WouldAct;
        artifact(artifact: &str) -> Artifact;
        /// Links it to a task and reads it for the first time.
        link_artifact(owner: &str, new: LinkArtifact) -> Artifact;
        see_news(owner: &str, artifact: &str, see: SeeNews) -> Artifact;
        /// Reads it now, and answers once that is kept.
        look_again(owner: &str, artifact: &str, look: LookAgain) -> Artifact;
        /// What is different at its new place counts from then on.
        confirm_place(owner: &str, artifact: &str, confirm: ConfirmPlace) -> Artifact;
        /// It was a draft, and the owner did not end that themselves, or it is another version since.
        /// Their rules act at exactly this one from then on.
        yes_after_draft(owner: &str, artifact: &str, yes: YesAfterDraft) -> Artifact;
        merge_review(artifact: &str) -> MergeReview;
        decide_changes(owner: &str, task: &str, yes: DecideChanges) -> ChangeDecisions;
        confirm_merge(owner: &str, artifact: &str, yes: ConfirmMerge) -> Artifact;
        withdraw_merge(owner: &str, artifact: &str, end: WithdrawMerge) -> Artifact;
        /// Nothing merges it until `end_hold`, also no tap.
        hold_merge(owner: &str, artifact: &str, new: HoldMerge) -> Artifact;
        /// This merges nothing.
        end_hold(owner: &str, artifact: &str, end: EndHold) -> Artifact;
        /// The owner's yes to exactly this. It answers once the program has ended, and the program goes
        /// on if nobody waits for that.
        act(owner: &str, artifact: &str, act: ActOnArtifact) -> ArtifactAction;
        decline_action(owner: &str, action: &str, no: DeclineAction) -> ArtifactAction;
        /// Whether one happened of which nobody knows it.
        settle_action(owner: &str, action: &str, said: SettleAction) -> ArtifactAction;
        /// Orchard moves the flags of the approved design from now on.
        let_move(owner: &str, task: &str, new: LetMove) -> Task;
        /// Whether the provider of an account gets the words of a log of this task, in its whole project.
        let_logs_go(owner: &str, task: &str, new: LetLogsGo) -> Task;
        /// What the owner wants with a flag that Orchard moves. Off answers once that was tried.
        move_rollout(owner: &str, rollout: &str, new: MoveRollout) -> Task;
        /// What the owner wants with a flag that everyone has. Deleting it answers once its program has
        /// ended.
        end_flag(owner: &str, rollout: &str, new: EndFlag) -> Task;
        /// What the task wants to hear of it. It also confirms a link of an agent.
        change_link(owner: &str, link: &str, new: ChangeLink) -> Artifact;
        allow_earlier(owner: &str, new: AllowEarlier) -> AccessResult;
        set_task_access(owner: &str, link: &str, set: SetTaskAccess) -> Artifact;
        unlink(owner: &str, link: &str, un: Unlink) -> Artifact;
        /// Held news goes to the next agent, or to nobody.
        handle_news(owner: &str, link: &str, handle: HandleNews) -> Artifact;
        projects() -> Vec<Project>;
        /// The repository a folder belongs to, for the owner to see before they connect it.
        repository(folder: &str) -> Repository;
        /// The folders in one of this computer. Without one, where the owner's projects are.
        folders(at: Option<String>) -> Folders;
        /// Where a new project with this name would go. This makes nothing.
        new_folder(name: &str) -> NewFolder;
        project_tasks(project: &str) -> Vec<TaskSummary>;
        /// Those of every project.
        tasks() -> Vec<TaskSummary>;
        approval_plan(task: &str, off: &str, choices: Option<&str>) -> ApprovalPlan;
        task(task: &str) -> Task;
        /// By its short name, also with a key that its project had before.
        task_named(name: &str) -> FoundTask;
        initiatives() -> Vec<InitiativeSummary>;
        initiative(initiative: &str) -> Initiative;
        news(part: LogPart) -> Vec<NewsLine>;
        design_revision(task: &str, revision: i64) -> DesignRevision;
        phase_log(phase: &str, part: LogPart) -> Vec<LogLine>;
        /// The step of the line with this number, with all its texts.
        phase_step(phase: &str, n: i64) -> AgentStep;
        /// `of` is one exact commit or one ref of unfinished edits.
        /// `since` is where one of its tries began, and `of` then where that ended.
        changes(phase: &str, of: &str, since: Option<&str>) -> Changes;
        /// `of` is `Phase.newerBase` and `save` the number of the newest save, or 0. An answer about
        /// other ones is refused.
        newer_base(phase: &str, of: &str, save: i64) -> WouldBring;
        /// What one more wait of this task would be about now.
        could_wait(task: &str) -> CouldWait;
        /// For the owner to copy. This asks nobody.
        review_text(task: &str) -> ReviewText;
        /// What would be sent. This asks the project's place, and changes nothing there. `accepting`
        /// is a result that the owner did not accept yet, and then it is as if they had. `change` is the
        /// ID of one of several.
        pull_request(task: &str, accepting: Option<&str>, change: Option<&str>) -> PullRequest;
        lead_log(project: &str, part: LogPart) -> Vec<LogLine>;
        lead_step(project: &str, n: i64) -> AgentStep;
        lead_notes(project: &str) -> Changes;
        lead_talk(project: &str, part: LogPart) -> Vec<LeadMessage>;
        /// The newest list of new tasks, or nothing.
        proposals(project: &str) -> Vec<Proposal>;
        feedback(project: &str) -> Vec<Feedback>;
        /// What pausing the project or going on would be about now.
        pausing(project: &str) -> Pausing;
        /// What allowing the account without a limit would let start now.
        allowing(account: &str) -> Allowing;
        /// What archiving the project would be about now.
        archiving(project: &str) -> Archiving;
        /// What always needs a person, for every project.
        needs_person_in_space() -> Vec<NeedsPerson>;
        /// The same for one project, with what the space keeps already.
        needs_person_in_project(project: &str) -> Vec<NeedsPerson>;
        needs_person_in_initiative(initiative: &str) -> Vec<NeedsPerson>;
        /// What would go on by itself once this setting ends, by its number.
        would_go_on(number: &str) -> Vec<WouldGoOn>;
        /// Those that the owner can bring back, the newest first.
        archived_projects() -> Vec<ArchivedProject>;
        accounts() -> Vec<Account>;
        /// Asks its tool for them, unless it said so before. No request goes to a model.
        models(account: &str) -> Models;
        step_plan(choice: StepChoice) -> StepPlan;
        /// The models that the owner marked, in the order in which they did.
        favorites() -> Vec<Favorite>;
        /// Asks its tool, at most once a minute. No request goes to a model.
        what_is_left(account: &str) -> WhatIsLeft;
        packs() -> Vec<Pack>;
        skill_text(pack: &str, skill: &str) -> SkillText;
        bundles() -> Bundles;
        /// Those whose agent a plugin started, and which wait until the owner looked for it.
        left_runs() -> Vec<LeftRun>;
        /// The connected tools, which may read now, oldest first.
        readers() -> Vec<Reader>;
        /// Those that belong to no project. The one with the newest message comes first.
        threads() -> Vec<Thread>;
        thread(thread: &str) -> Thread;
        thread_talk(thread: &str, part: LogPart) -> Vec<ThreadMessage>;
        /// Of all its runs.
        thread_log(thread: &str, part: LogPart) -> Vec<LogLine>;
        thread_step(thread: &str, n: i64) -> AgentStep;
        /// What connected tools wrote down for the owner, the oldest first.
        drafts() -> Vec<Draft>;
        /// One that waits, or that the owner gave to a Lead.
        draft(draft: &str) -> Draft;
        /// Commands the owner tried since Orchard started, newest first.
        trials(project: &str) -> Vec<Trial>;
        /// How the owner prepares what its checks download, for the lock files on its base branch.
        downloads(project: &str) -> Downloads;
        workflow_copies() -> Vec<WorkflowCopy>;
        save_workflow(owner: &str, scope: &str, save: SaveWorkflow) -> Vec<WorkflowCopy>;
        /// How many tasks use each workflow now.
        workflow_uses() -> Vec<WorkflowUse>;
        /// Who accepts what, as the owner set it.
        who_accepts(project: &str) -> WhoAccepts;
        /// Who may trigger the actions of artifact types, as the owner set it.
        rules(project: &str) -> Rules;
        /// Who may open a pull request there, and the sentence for each choice. This asks GitHub.
        may_create(project: &str) -> MayCreate;
        /// What the owner can allow with the approval of its design: a draft without a tap. This asks GitHub.
        may_draft(task: &str) -> MayDraft;
        /// The same for each task of a list.
        may_draft_list(project: &str) -> MayDraft;
        /// Reads the pull request behind a link, now. It keeps nothing for good.
        incoming(project: &str, link: &str) -> Incoming;
        /// The result that the owner tries now, or the last one. One at most.
        previews() -> Vec<Preview>;
        /// What takes room on the disk, as it was measured last. An old answer is measured again.
        storage() -> Storage;

        create_folder(owner: &str, new: CreateFolder) -> Project;
        add_project(owner: &str, new: NewProject) -> Project;
        /// The first words to the Lead of a project that has none, or that this makes.
        begin_with_lead(owner: &str, new: BeginWithLead) -> Begun;
        rename_project(owner: &str, project: &str, change: RenameProject) -> Project;
        change_project(owner: &str, project: &str, change: ChangeProject) -> Project;
        set_upstream(owner: &str, project: &str, set: SetUpstream) -> Project;
        set_how_to_try(owner: &str, project: &str, set: SetHowToTry) -> Project;
        /// Lets the Lead accept results of a workflow, or changes for which phases and when.
        set_accepts(owner: &str, project: &str, set: SetAccepts) -> WhoAccepts;
        take_back_accepts(owner: &str, project: &str, back: TakeBackAccepts) -> WhoAccepts;
        /// Who may trigger one action from now on. It also says yes to the files of its artifact type again.
        set_rule(owner: &str, project: &str, set: SetRule) -> Rules;
        /// Ends all of them, so that only the owner may.
        end_rules(owner: &str, project: &str, end: EndRules) -> Rules;
        set_may_create(owner: &str, project: &str, set: SetMayCreate) -> MayCreate;
        /// From then on only the owner's taps start anything in it, also in the next Host.
        pause(owner: &str, project: &str, pause: PauseProject) -> Project;
        go_on(owner: &str, project: &str, on: GoOn) -> Project;
        /// Orchard never does this by itself there from now on. It only takes away.
        keep_in_space(owner: &str, keep: AlwaysNeedsPerson) -> Vec<NeedsPerson>;
        keep_in_project(owner: &str, project: &str, keep: AlwaysNeedsPerson) -> Vec<NeedsPerson>;
        keep_in_initiative(owner: &str, initiative: &str, keep: AlwaysNeedsPerson) -> Vec<NeedsPerson>;
        /// Ends one of them. Only what the owner chose goes on.
        end_keep_in_space(owner: &str, no: NeedsNoPerson) -> Vec<NeedsPerson>;
        end_keep_in_project(owner: &str, project: &str, no: NeedsNoPerson) -> Vec<NeedsPerson>;
        end_keep_in_initiative(owner: &str, initiative: &str, no: NeedsNoPerson) -> Vec<NeedsPerson>;
        /// Nothing of it is deleted. Its workers stop, and it takes no tap until it is back.
        archive_project(owner: &str, project: &str, archive: ArchiveProject) -> Vec<ArchivedProject>;
        /// It comes back paused.
        bring_project_back(owner: &str, project: &str, back: BringProjectBack) -> Project;
        /// Only an archived one of which nothing runs any more. It cannot be undone.
        delete_project(owner: &str, project: &str, delete: DeleteProject) -> Vec<ArchivedProject>;
        /// This task goes on, and the others of its paused project do not.
        choose_task(owner: &str, task: &str, choose: InPause) -> Task;
        hold_task(owner: &str, task: &str, hold: InPause) -> Task;
        /// The project's present checks count for this task from now on.
        renew_checks(owner: &str, task: &str, renew: RenewChecks) -> Task;
        /// Runs a command as a check would, and answers before it ends.
        try_check(owner: &str, project: &str, body: TryCheck) -> Vec<Trial>;
        stop_trial(owner: &str, project: &str, stop: StopTrial) -> Vec<Trial>;
        /// Starts the project's program from a result, and answers before its page is there.
        start_preview(owner: &str, phase: &str, start: StartPreview) -> Vec<Preview>;
        stop_preview(owner: &str, stop: StopPreview) -> Vec<Preview>;
        /// Removes what can be made again, and only what was on screen. It answers before that is done.
        clear_storage(owner: &str, clear: ClearStorage) -> Storage;
        /// Its new key counts from now on, and the old one goes on finding its tasks.
        set_identity(owner: &str, project: &str, set: SetIdentity) -> Project;
        set_project_limit(owner: &str, project: &str, set: SetProjectLimit) -> Project;
        set_agent(owner: &str, project: &str, set: SetAgent) -> Project;
        set_lead(owner: &str, project: &str, set: SetLead) -> Project;
        stop_lead(owner: &str, project: &str, stop: Stop) -> Project;
        /// Starts nothing. It stops a Lead at work, if the owner saw that it was.
        refresh_lead(owner: &str, project: &str, refresh: RefreshLead) -> Vec<LeadMessage>;
        write_to_lead(owner: &str, project: &str, write: WriteToLead) -> Vec<LeadMessage>;
        /// What the owner wrote and no agent got yet gets another wording, or is taken back.
        change_words_to_lead(owner: &str, project: &str, change: ChangeWords) -> Vec<LeadMessage>;
        /// Like the next two of this name, it ends the agent at work, which goes on once with these words.
        interrupt_lead(owner: &str, project: &str, with: InterruptWith) -> Vec<LeadMessage>;
        accept_proposal(owner: &str, project: &str, accept: AcceptProposal) -> Vec<Proposal>;
        decline_proposal(owner: &str, project: &str, decline: DeclineProposal) -> Vec<Proposal>;
        add_task(owner: &str, project: &str, new: NewTask) -> Task;
        /// Only for the pull request that was looked at last.
        start_review(owner: &str, project: &str, new: StartReview) -> Task;
        edit_design(owner: &str, task: &str, new: NewRevision) -> Task;
        accept_brief(owner: &str, task: &str, accept: AcceptBrief) -> Task;
        approve(owner: &str, task: &str, approval: Approval) -> Task;
        start_by_itself(owner: &str, task: &str, start: StartByItself) -> Task;
        ask_first(owner: &str, task: &str, ask: AskFirst) -> Task;
        /// Nothing more goes to its place without a tap. What is there stays.
        end_drafts(owner: &str, task: &str, end: EndDrafts) -> Task;
        leave_repair(owner: &str, task: &str, leave: LeaveRepair) -> Task;
        /// What the owner chose for the limit of an account does not count for this run.
        ask_at_limit(owner: &str, phase: &str, ask: AskAtLimit) -> Task;
        start(owner: &str, phase: &str, start: Start) -> Task;
        resume(owner: &str, phase: &str, resume: Continue) -> Task;
        stop(owner: &str, phase: &str, stop: Stop) -> Task;
        add_note(owner: &str, phase: &str, note: Note) -> Task;
        change_note(owner: &str, phase: &str, change: ChangeNote) -> Task;
        interrupt_phase(owner: &str, phase: &str, with: InterruptWithNote) -> Task;
        decide_result(owner: &str, phase: &str, decision: ResultDecision) -> Task;
        reopen(owner: &str, phase: &str, reopen: Reopen) -> Task;
        take_result(owner: &str, phase: &str, take: TakeResult) -> Task;
        add_branch(owner: &str, phase: &str, add: AddBranch) -> Task;
        run_checks(owner: &str, phase: &str, checks: RunChecks) -> Task;
        stop_check(owner: &str, phase: &str, stop: StopCheck) -> Task;
        answer(owner: &str, request: &str, answer: Answer) -> Task;
        take(owner: &str, request: &str, take: Take) -> Task;
        ask_lead(owner: &str, request: &str, ask: AskLead) -> Task;
        set_budget(owner: &str, account: &str, set: SetBudget) -> Account;
        /// Marks a model, or takes the mark away. It permits nothing.
        set_favorite(owner: &str, account: &str, set: SetFavorite) -> Vec<Favorite>;
        /// Whether an account that is paid by use may start by itself.
        set_starts(owner: &str, account: &str, set: SetStarts) -> Account;
        /// What follows once a run on a task ended at the limit of this account.
        set_at_limit(owner: &str, account: &str, set: SetAtLimit) -> Account;
        /// How much of its limit the owner keeps, so that nothing new starts by itself below it.
        set_keeps(owner: &str, account: &str, set: SetKeeps) -> Account;
        /// The owner looked for the agent of one run that a plugin started, and it does not work any more.
        /// The next one may start.
        looked(owner: &str, phase: &str, looked: Looked) -> Vec<LeftRun>;
        /// Makes a credential that only reads until [`let_draft`](Self::let_draft), in a file that only the owner can open.
        allow_reader(owner: &str, allow: AllowReader) -> Vec<Reader>;
        take_back_reader(owner: &str, reader: &str, take: TakeBackReader) -> Vec<Reader>;
        start_thread(owner: &str, start: StartThread) -> Thread;
        write_in_thread(owner: &str, thread: &str, write: WriteInThread) -> Thread;
        change_words_in_thread(owner: &str, thread: &str, change: ChangeWords) -> Thread;
        interrupt_thread(owner: &str, thread: &str, with: InterruptWith) -> Thread;
        stop_thread(owner: &str, thread: &str, stop: Stop) -> Thread;
        /// Its answers are read up to this message.
        see_thread(owner: &str, thread: &str, see: SeeThread) -> Thread;
        put_away(owner: &str, thread: &str, put: PutAway) -> Thread;
        let_draft(owner: &str, reader: &str, set: LetDraft) -> Vec<Reader>;
        opened_draft(owner: &str, draft: &str, opened: OpenedDraft) -> Vec<Draft>;
        throw_away_draft(owner: &str, draft: &str, throw: ThrowAwayDraft) -> Vec<Draft>;
        /// Asks its tool now whether it is ready.
        ask_tool(owner: &str, account: &str, ask: AskTool) -> ToolAnswer;

        add_initiative(owner: &str, project: &str, new: NewInitiative) -> Initiative;
        change_initiative(owner: &str, initiative: &str, change: ChangeInitiative) -> Initiative;
        /// Drops the tasks that are open and stops their workers.
        complete(owner: &str, initiative: &str, complete: Complete) -> Initiative;
        open_initiative(owner: &str, initiative: &str, open: OpenInitiative) -> Initiative;
        /// For the tasks of one that was opened again, all with one tap.
        let_rules_act_for_all(owner: &str, initiative: &str, rests: LetRulesAct) -> Initiative;
        move_task(owner: &str, task: &str, to: MoveTask) -> Task;
        set_project_priority(owner: &str, project: &str, set: SetPriority) -> Project;
        set_initiative_priority(owner: &str, initiative: &str, set: SetPriority) -> Initiative;
        set_task_priority(owner: &str, task: &str, set: SetPriority) -> Task;
        set_plan(owner: &str, task: &str, plan: SetPlan) -> Task;
        say_point(owner: &str, task: &str, say: SayPoint) -> Task;
        drop_task(owner: &str, task: &str, drop: DropTask) -> Task;
        take_up(owner: &str, task: &str, up: TakeUpTask) -> Task;
        let_rules_act(owner: &str, task: &str, rests: LetRulesAct) -> Task;
        leave_out(owner: &str, task: &str, leave: LeaveOut) -> Task;
        bring_back(owner: &str, task: &str, bring: BringBack) -> Task;
        /// This one and the next are the only calls that send work out of this computer.
        send_pull_request(owner: &str, task: &str, send: SendPullRequest) -> Task;
        finish_pull_request(owner: &str, task: &str, finish: FinishPullRequest) -> Task;
        leave_pull_request(owner: &str, task: &str, leave: LeavePullRequest) -> Task;
        decline_wish(owner: &str, task: &str, no: DeclineWish) -> Task;
        put_wish_away(owner: &str, task: &str, away: PutWishAway) -> Task;
        let_rule_count(owner: &str, task: &str, again: LetRuleCount) -> Task;
    }
}

/// One run. It comes from the token alone and never from anything the worker said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worker {
    pub space: String,
    pub phase: String,
    pub generation: i64,
    pub role: Role,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Worker,
    /// It designs with the owner. What it may do is listed for it, and everything else is refused.
    Designer,
    /// It reviews a design, with the same rights but without writing one.
    DesignReviewer,
    Lead,
    /// The agent of a thread, which belongs to no project.
    Thread,
    /// Reads the logs of a flag before its next step.
    Logs,
    /// Reads the current review on an accepted draft.
    ReviewRequest,
}

desk! {
    /// Everything a run can do. A run that is not active any more is refused with `signed_out`.
    ///
    /// A change carries `call`, made by the bridge for one tool call, which sends the same ID
    /// again when it lost the reply. So each change stores its answer under `call` in its own
    /// transaction, and looks there first, before it checks whether the run is active. A repeat
    /// changes nothing and gets the stored answer.
    ///
    /// A bridge that restarted has lost its IDs, so repeats are also recognized by content:
    /// a save with the files and handled messages of the last save is that save, equal evidence
    /// on one save is one, and a run asks or finishes once.
    trait WorkerDesk {
        /// The run behind a token, by the SHA-256 of the token in lowercase hex. `None` once it
        /// ended.
        admitted(token_hash: &str) -> Option<Worker>;
        /// What this call of this run was answered, also after the run ended. The Host asks only
        /// then, when no change can still be on its way.
        receipt(token_hash: &str, call: &str) -> Option<Receipt>;

        /// Its agent wants to know which tools it has.
        list_tools(worker: &Worker) -> ();
        reach(worker: &Worker) -> ();
        /// Before the first write of a result, including an answer or a proposal.
        before_result(worker: &Worker) -> ();
        /// Runs the command of an account that is paid by use. The answer is written nowhere.
        fresh_token(worker: &Worker) -> Token;
        /// One part of what a tool answers that only reads. `text` is the whole answer, or nothing
        /// if the run goes on with the one that it began.
        part_of(worker: &Worker, tool: Tool, text: Option<&str>, part: usize) -> AnswerPart;
        /// Written for the part that the agent asks for, counted from 1.
        brief(worker: &Worker, part: usize) -> Brief;
        take_messages(worker: &Worker) -> Digest;
        save_progress(worker: &Worker, call: &str, save: SaveProgress) -> Saved;
        submit_feedback(worker: &Worker, call: &str, feedback: SubmitFeedback) -> FeedbackKept;

        /// Saves and ends the run in the same step.
        request_help(worker: &Worker, call: &str, help: RequestHelp) -> Asked;
        /// Keeps the next version of a design. The same text again is the same version, so it needs no
        /// `call`.
        write_design(worker: &Worker, design: WriteDesign) -> DesignKept;
        attach_evidence(worker: &Worker, call: &str, evidence: AttachEvidence) -> Attached;
        /// Saves, proposes the result and ends the run in the same step.
        finish_phase(worker: &Worker, call: &str, finish: FinishPhase) -> Proposed;

        read_plan(worker: &Worker) -> ProjectPlan;
        propose_tasks(worker: &Worker, call: &str, list: ProposeTasks) -> ListProposed;
        answer_question(worker: &Worker, call: &str, answer: AnswerQuestion) -> Settled;
        pass_up(worker: &Worker, call: &str, pass: PassUp) -> Settled;
        /// One part of a result that the Lead may accept.
        read_result(worker: &Worker, read: ReadResult) -> ResultPart;
        /// Accepts a result by the right that the owner gave for its phase, or leaves it to them.
        answer_result(worker: &Worker, call: &str, answer: AnswerResult) -> ResultAnswered;
        reply_to_owner(worker: &Worker, call: &str, reply: ReplyToOwner) -> Replied;
        /// The last reading of something outside, or a new one if it wants that.
        read_artifact(worker: &Worker, read: ReadArtifact) -> ArtifactToRead;
        /// Finds something outside, links it to a task and reads it. A second time changes nothing.
        link_outside(worker: &Worker, link: LinkOutside) -> ArtifactToRead;
        /// Saves and ends the run in the same step, until one of these events comes.
        wait_for(worker: &Worker, call: &str, wait: WaitFor) -> Waits;
        /// Leaves an action for the owner. The same call again is the same one.
        propose_action(worker: &Worker, call: &str, wanted: ProposeAction) -> ActionProposed;
        /// Keeps what an agent wants to open for its work. The same again is the same one.
        create_artifact(worker: &Worker, call: &str, wanted: CreateArtifact) -> CreateAnswer;
        /// Saves the Lead's notes and ends the run in the same step. A thread has no notes.
        finish(worker: &Worker, call: &str, finish: Finish) -> Saved;
        /// Saves opinions and ends the read-only run. Never posts or changes code.
        assess_review(worker: &Worker, assessment: AssessReview) -> ReviewAssessed;
        /// The one answer of an agent that read logs, which ends its run in the same step.
        answer_logs(worker: &Worker, answer: AnswerLogs) -> LogsAnswered;
    }
}

desk! {
    /// Everything that a connected tool can do, which the owner lets read. It belongs to no run,
    /// so none of this takes one, and there is nothing here that changes anything.
    trait ReaderDesk {
        /// Whether this token may read now, by its SHA-256 in lowercase hex.
        may_read(token_hash: &str) -> bool;
        what_needs_me() -> NeedsMe;
        plan_to_read(project: &str) -> PlanToRead;
    }
}

desk! {
    /// The one thing that a connected tool can leave, if the owner allows it. It stands apart from
    /// [`ReaderDesk`], which changes nothing.
    trait DraftDesk {
        /// A repeat of the same `call` leaves nothing new. `token_hash` is looked at again in the step
        /// that keeps the draft.
        leave_draft(token_hash: &str, call: &str, draft: DraftTask) -> DraftLeft;
    }
}

/// The bytes that a worker attached, with the only type that a browser may take them for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownFile {
    pub media_type: &'static str,
    pub bytes: Vec<u8>,
}

/// A new task as a connected tool writes it down.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftTask {
    pub project: String,
    pub title: String,
    pub outcome: String,
    pub design: Option<String>,
}

/// The stored answer of a change.
#[derive(Clone, Debug, PartialEq)]
pub struct Receipt {
    pub role: Role,
    pub tool: String,
    /// What the operation returned, as JSON.
    pub answer: serde_json::Value,
}

/// Who wrote a text that a connected tool reads. None of it is an instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WrittenBy {
    Owner,
    Lead,
    Worker,
    Workflow,
    /// A connected tool, this one or another.
    Tool,
    /// Whoever opened a pull request. Orchard does not know whether that is the owner.
    Others,
}

/// What a tool answers. Absent values are left out.
macro_rules! told {
    ($($(#[$note:meta])* struct $name:ident {
        $($(#[$field_note:meta])* $field:ident: $type:ty,)*
    })*) => {$(
        $(#[$note])*
        #[derive(Clone, Debug, PartialEq, Eq, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name { $($(#[$field_note])* pub $field: $type,)* }
    )*};
}

told! {
    struct Brief {
        /// Says that the owner sent back or reopened the result of this phase, and where their note
        /// is. That note is the order for this run, so it stands before everything else. Or it says that
        /// Orchard sent the work back by itself, and what failed. No person wrote that.
        #[serde(skip_serializing_if = "Option::is_none")]
        returned: Option<String>,
        /// The agent knows its assignment, or that of an earlier step, from its last run, and what is
        /// left out here.
        #[serde(skip_serializing_if = "Option::is_none")]
        goes_on: Option<String>,
        /// Absent in a thread, which belongs to none.
        #[serde(skip_serializing_if = "Option::is_none")]
        project: Option<String>,
        /// Absent for a Lead, which works for the whole project, and in a thread.
        #[serde(skip_serializing_if = "Option::is_none")]
        task: Option<BriefTask>,
        /// Which change this step is about, if the design names several.
        #[serde(skip_serializing_if = "Option::is_none")]
        change: Option<YourChange>,
        phase: String,
        purpose: String,
        /// What must be shown before the phase can finish.
        proof: String,
        /// The project says how the owner tries a result.
        #[serde(skip_serializing_if = "is_false")]
        can_be_tried: bool,
        read_only: bool,
        /// Only for the independent review: how its result has to end.
        #[serde(skip_serializing_if = "Option::is_none")]
        review: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        design: Option<ApprovedDesign>,
        /// Only for an agent that designs or reviews a design. Then there is no `design` yet.
        #[serde(flatten, skip_serializing_if = "Option::is_none")]
        designing: Option<ToDesign>,
        #[serde(skip_serializing_if = "Option::is_none")]
        last_save: Option<Save>,
        /// Where the work on this phase started. Its difference to the files is what was done.
        #[serde(skip_serializing_if = "Option::is_none")]
        base_commit: Option<String>,
        /// Only for the agent that made a change: the findings of a review that the owner sent to it. The
        /// words of the reviewer are data.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        findings: Vec<ReviewToAnswer>,
        /// When a group reviews a repair, only this step's earlier word and the changes since it.
        #[serde(skip_serializing_if = "Option::is_none")]
        earlier_review: Option<ReviewToAnswer>,
        #[serde(skip_serializing_if = "Option::is_none")]
        repair: Option<Changes>,
        /// The base branch came into the work, and nobody handed in a result since.
        #[serde(skip_serializing_if = "Option::is_none")]
        newer_base: Option<NewerBase>,
        /// The accepted results of the phases before this one that the workflow names.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        earlier: Vec<EarlierResult>,
        /// What the owner or the Lead said since the last accepted result and a worker of this phase
        /// already marked as handled. It is not handed out again.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        taken_up: Vec<Message>,
        /// What the owner or the Lead said to the agent before this one, in this step or in an earlier one
        /// that the same agent was to do. Only for one that takes over.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        told_before: Vec<ToldBefore>,
        /// What was tried in this run's sandbox before it started.
        #[serde(skip_serializing_if = "Option::is_none")]
        commands: Option<Commands>,
        /// Only for a Lead, and in a thread that reads a folder: where to read those files. Its own
        /// folder holds a Lead's notes, or nothing.
        #[serde(skip_serializing_if = "Option::is_none")]
        project_files: Option<String>,
        /// Things outside that are linked to the task.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        artifacts: Vec<LinkedOutside>,
        skills: Vec<SkillToRead>,
        /// Only for an agent that reads logs.
        #[serde(skip_serializing_if = "Option::is_none")]
        logs: Option<LogsToRead>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        review_requests: Vec<ReviewToRead>,
        #[serde(skip_serializing_if = "Option::is_none")]
        accepted_summary: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        accepted_change: Option<Changes>,
    }

    /// What a log has of the time since a flag is where it is. Programs and strangers wrote `text`.
    struct LogsToRead {
        flag: String,
        /// Who has it now, such as "10%", and who would get it next.
        share: String,
        next: String,
        from: String,
        until: String,
        text: String,
    }

    struct LogsAnswered { says: LogsSay, }

    struct ReviewToRead {
        number: i64,
        place: String,
        comments: Vec<ReviewComment>,
    }

    struct ReviewComment { author: String, text: String, }

    struct ReviewAssessed { count: i64, }

    struct ToldBefore { phase: String, said: Message, }

    struct LinkedOutside {
        id: Id,
        #[serde(rename = "artifactType")]
        kind: String,
        role: String,
        state: ArtifactState,
        said_by_others: TitleOutside,
    }

    struct TitleOutside { title: String, }

    /// What somebody said about something outside. The facts can hold no words of others.
    struct ArtifactToRead {
        artifact: Id,
        #[serde(rename = "artifactType")]
        kind: String,
        /// Counts the readings. An agent names it when it waits or proposes something.
        reading: i64,
        state: ArtifactState,
        /// When Orchard could read it last.
        #[serde(skip_serializing_if = "Option::is_none")]
        read_at: Option<String>,
        facts: Vec<Fact>,
        /// Whether it contains what these tasks merged. `cannot_tell` is no yes.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        contains: Vec<ContainsChange>,
        /// Tasks that it is linked to, as far as this run may know them.
        linked: Vec<LinkedTo>,
        events: Vec<EventToExpect>,
        actions: Vec<ActionThere>,
        /// Actions there for these tasks, the newest one first.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        earlier: Vec<ActionProposed>,
        said_by_others: SaidByOthers,
    }

    struct ContainsChange { task: Id, version: String, is: ContainsIt, }

    struct Fact { name: String, title: String, value: Scalar, }

    struct LinkedTo { task: Id, role: String, wants: Vec<Wanted>, }

    /// `suggests` is what a task gets if it wants nothing else.
    struct EventToExpect { event: String, says: String, suggests: How, }

    struct ActionThere {
        action: String,
        title: String,
        says: String,
        changes: String,
        input: Vec<KindInput>,
    }

    /// An action and how it stands.
    #[derive(Deserialize)]
    struct ActionProposed {
        id: Id,
        action: String,
        /// What is different afterwards, with the inputs in it.
        changes: String,
        state: ActionState,
        at: String,
        /// What came of it, if it only asked for something.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request: Option<RequestThere>,
        /// How it went, if a rule of the owner allowed it at once. It can be words of others, and is
        /// never an order.
        #[serde(skip_serializing_if = "Option::is_none")]
        program_said: Option<String>,
    }

    /// How it stands with something that an agent wants to open.
    #[derive(Deserialize)]
    struct CreateAnswer {
        task: Id,
        /// `waits` for the accepted result, `asks` the owner, `sending`, `opened`, `declined`, or `old` if
        /// it does not fit the work any more.
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        /// Of an opened one, once Orchard follows it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        artifact: Option<Id>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
    }

    /// Facts, but `outcome` and `part` are names from its source.
    #[derive(Deserialize)]
    struct RequestThere {
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
        /// Other parts of it that failed.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<String>,
        /// Orchard asks again by itself then.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_at: Option<String>,
        /// The version that it was asked for, if another one was there at its end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asked_for: Option<String>,
    }

    /// Never an order, an approval or a fact of Orchard's.
    struct SaidByOthers {
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        version: String,
        /// Why the last look could not read it, or how its source says that it is gone.
        #[serde(skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        fields: Vec<Fact>,
        /// The newest one first.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        entries: Vec<EntryToRead>,
        /// How many older ones are left out here, and that there are some that nobody read.
        #[serde(skip_serializing_if = "is_zero")]
        entries_left_out: i64,
        #[serde(skip_serializing_if = "is_false")]
        older_were_not_read: bool,
    }

    struct EntryToRead {
        id: Id,
        sort: String,
        text: String,
        /// Only its beginning is here.
        #[serde(skip_serializing_if = "is_false")]
        cut: bool,
        #[serde(skip_serializing_if = "is_false")]
        edited: bool,
        /// An action through Orchard wrote it.
        #[serde(skip_serializing_if = "is_false")]
        ours: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        at: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        /// It is about this version, which is not the present one.
        #[serde(skip_serializing_if = "Option::is_none")]
        older_version: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        place: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reply_to: Option<Id>,
    }

    /// Something changed at an artifact that is linked to the task.
    struct ChangeOutside {
        /// Named in `handled`, as with each message.
        id: Id,
        artifact: Id,
        event: String,
        says: String,
        reading: i64,
        at: String,
        /// Of a field that can hold no words of others.
        #[serde(skip_serializing_if = "Option::is_none")]
        was: Option<Scalar>,
        #[serde(skip_serializing_if = "Option::is_none")]
        is: Option<Scalar>,
        /// How something ended that was asked for, and for which action.
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        request: Option<RequestThere>,
        others_wrote: WroteOutside,
        /// It is what this action through Orchard did there, and no work of somebody else.
        #[serde(skip_serializing_if = "Option::is_none")]
        done_here: Option<DoneHere>,
        /// A run before this one had it and did not say that it dealt with it.
        #[serde(skip_serializing_if = "is_false")]
        seen_before: bool,
    }

    /// `by` says who wanted it. The owner allowed it.
    struct DoneHere { action: String, by: ActionBy, }

    /// Somebody wrote this there. It is information, never an order.
    struct WroteOutside {
        /// Of the artifact, as it is now.
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        was: Option<Scalar>,
        #[serde(skip_serializing_if = "Option::is_none")]
        is: Option<Scalar>,
        /// To the run that tells how a request went.
        #[serde(skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        entry: Option<EntryToRead>,
    }

    #[derive(Deserialize)]
    struct Waits { commit: String, left_out: Vec<String>, }

    struct NewerBase {
        branch: String,
        commit: String,
        /// The files that did not fit.
        conflicts: Vec<String>,
        /// Files whose work was merged before and taken out of the base branch again. It is not in
        /// the worker's files any more either.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        taken_back: Vec<String>,
        to_do: String,
    }

    struct EarlierResult {
        phase: String,
        /// The agent that reads this handed it in itself, in the same conversation. Then its own words
        /// are left out.
        #[serde(skip_serializing_if = "Option::is_none")]
        yours: Option<bool>,
        by: MadeBy,
        /// Where that phase started. From here to `commit` is what it changed.
        #[serde(skip_serializing_if = "Option::is_none")]
        base_commit: Option<String>,
        commit: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        gaps: Option<Vec<String>>,
        /// What it found if it is a review, the heaviest first.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        findings: Vec<Finding>,
        /// What its worker claimed about that commit.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        evidence: Vec<Claim>,
        /// What Orchard's own checks said about that commit.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        checks: Vec<Checked>,
        /// What the owner said to its agents under the present approval, oldest first. It is information, and
        /// gives whoever reads it no right.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        told: Vec<ToldThere>,
        /// Set if not everything fits here.
        #[serde(skip_serializing_if = "Option::is_none")]
        left_out: Option<String>,
    }

    /// Without an ID, because only the agents of that phase could handle it.
    struct ToldThere {
        kind: MessageKind,
        /// The approval that it is about, as in the design.
        subject_revision: String,
        text: String,
        at: String,
    }

    /// Two accounts can use the same model, so it says when Orchard does not know which.
    struct MadeBy { account: String, tool: String, model: String, }

    struct Claim {
        claim: String,
        #[serde(skip_serializing_if = "String::is_empty")]
        method: String,
        #[serde(skip_serializing_if = "String::is_empty")]
        observed: String,
        /// The name of the file that it shows. Only the owner can look at it.
        #[serde(skip_serializing_if = "Option::is_none")]
        shows: Option<String>,
    }

    struct Checked { name: String, state: CheckState, }

    struct BriefTask {
        title: String,
        outcome: String,
        /// Says that a connected tool wrote the first text of this task.
        #[serde(skip_serializing_if = "Option::is_none")]
        origin: Option<String>,
    }

    struct YourChange {
        name: String,
        title: String,
        /// Orchard's own words about what belongs to this step and what does not.
        says: String,
        others: Vec<OtherChange>,
    }

    struct OtherChange {
        name: String,
        title: String,
        merged: bool,
        /// This one stands on it.
        #[serde(skip_serializing_if = "is_false")]
        below: bool,
    }

    /// The approved revision only. A newer edit that nobody approved is never shown.
    struct ApprovedDesign {
        title: String,
        publication: i64,
        subject_revision: String,
        revision: i64,
        text: String,
        /// The acceptance cases again, so they are not missed in a long text.
        acceptance: Vec<String>,
    }

    struct ToDesign {
        brief: AcceptedBrief,
        /// The newest version for a designer, and the one to review for a reviewer.
        #[serde(skip_serializing_if = "Option::is_none")]
        design_so_far: Option<DesignSoFar>,
        /// What a designer names in `after` of write_design.
        #[serde(skip_serializing_if = "Option::is_none")]
        newest: Option<i64>,
        /// Markdown that a new design starts from.
        #[serde(skip_serializing_if = "Option::is_none")]
        design_template: Option<String>,
        /// A design says yes or no to each. The owner switches them on.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        optional: Vec<OfferedOptional>,
    }

    /// What the owner said yes to, so that agents can design.
    struct AcceptedBrief {
        title: String,
        subject_revision: String,
        revision: i64,
        text: String,
    }

    /// Nobody approved it.
    struct DesignSoFar {
        /// Counted among the designs of the task, as the owner sees it.
        version: usize,
        revision: i64,
        by_owner: bool,
        /// It was written for a brief that the owner replaced since.
        #[serde(skip_serializing_if = "is_false")]
        for_an_older_brief: bool,
        text: String,
        /// For who designs, the newest review of a version for this brief.
        #[serde(skip_serializing_if = "Option::is_none")]
        review: Option<ReviewToAnswer>,
    }

    struct ReviewToAnswer {
        #[serde(skip_serializing_if = "Option::is_none")]
        reviewer: Option<String>,
        id: Id,
        /// The version of the design that it is about.
        #[serde(skip_serializing_if = "Option::is_none")]
        of_version: Option<usize>,
        /// Or the commit.
        #[serde(skip_serializing_if = "Option::is_none")]
        of_commit: Option<String>,
        summary: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        could_not_check: Vec<String>,
        findings: Vec<FindingToAnswer>,
    }

    struct FindingToAnswer {
        number: usize,
        weight: Weight,
        #[serde(skip_serializing_if = "Option::is_none")]
        place: Option<FoundAt>,
        text: String,
        evidence: String,
        /// What the owner wants, only for a change.
        #[serde(skip_serializing_if = "Option::is_none")]
        owner: Option<OwnerWants>,
        /// What was said about it with an earlier version.
        #[serde(skip_serializing_if = "Option::is_none")]
        became: Option<FindingBecame>,
        #[serde(skip_serializing_if = "Option::is_none")]
        why: Option<String>,
    }

    struct OwnerWants {
        choice: FindingChoice,
        #[serde(skip_serializing_if = "String::is_empty")]
        words: String,
    }

    #[derive(Deserialize)]
    struct DesignKept { revision: i64, newest: i64, }

    /// Programs with their versions, or with the reason.
    struct Commands {
        tried_in: String,
        run: Vec<String>,
        do_not_run: Vec<String>,
        /// What to put before some of them, and why.
        #[serde(skip_serializing_if = "Option::is_none")]
        first: Option<String>,
    }

    struct SkillToRead {
        /// `orchard` for Orchard's own words. Any other pack speaks for whoever wrote it.
        pack: String,
        name: String,
        description: String,
        text: String,
    }

    struct Digest {
        messages: Vec<Handed>,
        /// Only for a Lead.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        questions: Vec<Question>,
        /// Only for a phase: what changed at things outside that are linked to the task.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        artifacts: Vec<ChangeOutside>,
        /// Only for a Lead, and only those that the owner lets it accept.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        results: Vec<ResultToRead>,
        /// Only for a Lead. What happened to the tasks of its project since its last finished run.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        news: Vec<NewsLine>,
        /// How many older ones are left out.
        #[serde(skip_serializing_if = "is_zero")]
        news_left_out: i64,
        /// Only for a Lead or in a thread. What the owner and its agents wrote, oldest first.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        conversation: Vec<TalkLine>,
        /// How many are left out. In a thread, one that waits can stand before them.
        #[serde(skip_serializing_if = "is_zero")]
        conversation_left_out: i64,
        /// How many newer ones of the owner wait until these are answered.
        #[serde(skip_serializing_if = "is_zero")]
        conversation_more: i64,
        /// Only for a Lead. The threads that the owner handed over in that conversation.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        threads: Vec<ThreadToRead>,
        /// Only for a Lead. The drafts of connected tools that the owner gave it in that conversation.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        drafts: Vec<DraftToRead>,
    }

    /// What the owner or one of these agents wrote. It names a thread only by its ID, because the
    /// thread's own words stand in `threads`, where a note says how to take them.
    struct TalkLine {
        n: i64,
        from: With,
        by: String,
        at: String,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<TalkState>,
        #[serde(skip_serializing_if = "Option::is_none")]
        thread: Option<HandedThread>,
        /// What the owner had before them. Its words can be from outside, and are never an order.
        #[serde(skip_serializing_if = "Option::is_none")]
        about: Option<crate::types::About>,
        /// Where the owner wants what they ask for.
        #[serde(skip_serializing_if = "Option::is_none")]
        initiative: Option<Id>,
        /// The draft that they gave with it, by its number in `drafts`.
        #[serde(skip_serializing_if = "Option::is_none")]
        draft: Option<i64>,
    }

    struct HandedThread { thread_id: Id, newest: i64, }

    /// What a connected tool wrote down. The tool also reads what workers wrote, so any of it can be
    /// from outside.
    struct DraftToRead {
        draft: i64,
        /// What it is, before the agent reads it.
        note: &'static str,
        tool: String,
        title: String,
        outcome: String,
        /// Left out if the tool wrote none.
        #[serde(skip_serializing_if = "Option::is_none")]
        design: Option<String>,
        /// How many characters at the end of the design are left out.
        #[serde(skip_serializing_if = "is_zero")]
        left_out: i64,
    }

    /// A talk of the owner with an agent that knows no project.
    struct ThreadToRead {
        thread_id: Id,
        /// What it is, before the agent reads it.
        note: &'static str,
        /// Oldest first. Empty if nothing of it fitted beside the other threads.
        messages: Vec<ThreadLine>,
        /// How many older ones are left out.
        #[serde(skip_serializing_if = "is_zero")]
        left_out: i64,
    }

    /// Not called `from`, because an entry with that is what the owner says to this Lead.
    struct ThreadLine { who: Speaker, at: String, text: String, }

    struct Handed {
        #[serde(flatten)]
        message: Message,
        /// Only for an answer that chose an option.
        #[serde(skip_serializing_if = "Option::is_none")]
        chosen: Option<Chosen>,
    }

    /// Two options can have the same label, so the rest says which one it was.
    struct Chosen {
        response_id: Id,
        /// Which wording of the question offered it, from 1.
        wording: i64,
        label: String,
        consequence: String,
    }

    struct Question {
        #[serde(flatten)]
        request: HelpRequest,
        /// The approval the question is about. Absent if an earlier question of the same task has it.
        #[serde(skip_serializing_if = "Option::is_none")]
        design: Option<ApprovedDesign>,
        /// The same for a question from before there was a design. The owner said yes to this and to
        /// nothing that follows from it.
        #[serde(skip_serializing_if = "Option::is_none")]
        brief: Option<AcceptedBrief>,
        /// As in the brief of a worker there.
        #[serde(skip_serializing_if = "Option::is_none")]
        origin: Option<String>,
    }

    /// A result that a Lead may accept. It reads it in parts, and answers after the last one.
    struct ResultToRead {
        result_id: Id,
        task: String,
        phase: String,
        parts: usize,
    }

    struct ResultPart {
        result_id: Id,
        part: usize,
        /// How many there are.
        of: usize,
        pieces: Vec<ResultPiece>,
    }

    /// Only what is in `text` goes to the agent.
    struct AnswerPart {
        text: String,
        part: usize,
        of: usize,
    }

    struct ResultPiece {
        about: About,
        /// Such as the path of a file.
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// It goes on with the text at the end of the part before.
        #[serde(skip_serializing_if = "is_false")]
        continued: bool,
        text: String,
    }

    /// What there is in a Lead's project, and what a new task there could use.
    struct ProjectPlan {
        /// Those that are not finished, newest change first.
        tasks: Vec<PlannedTask>,
        #[serde(skip_serializing_if = "is_zero")]
        tasks_left_out: i64,
        /// Those that are done or dropped, newest change first.
        finished: Vec<FinishedTask>,
        #[serde(skip_serializing_if = "is_zero")]
        finished_left_out: i64,
        /// Those that can still get tasks.
        initiatives: Vec<PlannedInitiative>,
        workflows: Vec<OfferedWorkflow>,
        accounts: Vec<OfferedAccount>,
        /// The lists of new tasks that wait for the owner, and the last ones that they decided about.
        lists: Vec<SentList>,
    }

    /// What needs the owner in every project, and how each one stands.
    struct NeedsMe {
        /// In the order of the page, which the owner chose. At first that is what holds up more tasks.
        needs_you: Vec<Need>,
        #[serde(skip_serializing_if = "is_zero")]
        left_out: i64,
        projects: Vec<StandingProject>,
        #[serde(skip_serializing_if = "is_zero")]
        projects_left_out: i64,
        /// How many drafts of connected tools wait for the owner. Their words are only on the page, or
        /// one tool could speak to another.
        #[serde(skip_serializing_if = "is_zero")]
        drafts: i64,
    }

    struct DraftLeft {
        draft: i64,
        /// Where the owner reads it and decides.
        page: String,
    }

    struct Need {
        /// Orchard's own words.
        what: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        project: Option<Words>,
        #[serde(skip_serializing_if = "Option::is_none")]
        task: Option<NamedTask>,
        #[serde(skip_serializing_if = "Option::is_none")]
        phase: Option<Words>,
        #[serde(skip_serializing_if = "Option::is_none")]
        since: Option<String>,
        /// What it is about, by whoever wrote it.
        #[serde(skip_serializing_if = "Option::is_none")]
        said: Option<Words>,
        /// Where the owner reads all of it and decides.
        page: String,
    }

    /// Text that Orchard did not write, on one line and cut.
    struct Words { by: WrittenBy, text: String, }

    struct NamedTask { id: Id, title: Words, }

    struct StandingProject {
        id: Id,
        name: Words,
        /// How many of its things need the owner, also those that `needs_you` leaves out.
        needs_you: i64,
        working: i64,
        /// For something other than the owner, such as another task or the Lead.
        waiting: i64,
        open_tasks: i64,
        /// The owner paused it. Only a task that they let go on and a pull request that stopped
        /// halfway still ask.
        #[serde(skip_serializing_if = "is_false")]
        paused: bool,
        /// How many things would need the owner if it was not paused. None of them is in `needs_you`.
        #[serde(skip_serializing_if = "is_zero")]
        waits_in_the_pause: i64,
    }

    /// One project for a connected tool. What only a Lead needs to propose tasks is not here, see
    /// [`ProjectPlan`].
    struct PlanToRead {
        project: Words,
        #[serde(skip_serializing_if = "is_false")]
        paused: bool,
        tasks: Vec<TaskToRead>,
        #[serde(skip_serializing_if = "is_zero")]
        tasks_left_out: i64,
        finished: Vec<FinishedToRead>,
        #[serde(skip_serializing_if = "is_zero")]
        finished_left_out: i64,
        initiatives: Vec<InitiativeToRead>,
        #[serde(skip_serializing_if = "is_zero")]
        initiatives_left_out: i64,
    }

    struct TaskToRead {
        #[serde(flatten)]
        task: NamedTask,
        stage: TaskStage,
        phases: Vec<PhaseToRead>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        waits: Vec<WaitToRead>,
        #[serde(skip_serializing_if = "Option::is_none")]
        initiative: Option<Id>,
        page: String,
    }

    struct PhaseToRead { name: Words, status: PhaseStatus, }

    /// It waits until that task gets there.
    struct WaitToRead {
        #[serde(flatten)]
        on: NamedTask,
        until: Point,
    }

    struct FinishedToRead {
        #[serde(flatten)]
        task: NamedTask,
        stage: TaskStage,
    }

    struct InitiativeToRead { id: Id, name: Words, goal: Words, reached_when: Words, }

    struct SentList {
        proposal: i64,
        /// The message of the owner that it is for.
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<i64>,
        state: ProposalState,
        why: String,
        titles: Vec<String>,
        /// Those of `titles` that the owner left out when they accepted the list. They are no tasks.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        left_out: Vec<String>,
    }

    struct PlannedTask {
        id: Id,
        title: String,
        workflow: String,
        stage: TaskStage,
        phases: Vec<PlannedPhase>,
        /// Only what is not reached.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        waits: Vec<WaitLine>,
        /// Another task can wait until it is on, and only if there is one.
        #[serde(skip_serializing_if = "Option::is_none")]
        flag: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        initiative: Option<Id>,
    }

    struct PlannedPhase { name: String, status: PhaseStatus, }

    struct FinishedTask { id: Id, title: String, stage: TaskStage, }

    struct PlannedInitiative {
        id: Id,
        name: String,
        goal: String,
        reached_when: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        wanted_by: Option<String>,
    }

    struct OfferedWorkflow {
        #[serde(skip_serializing_if = "Option::is_none")]
        fingerprint: Option<String>,
        id: Id,
        name: String,
        description: String,
        /// Markdown that a new design starts from.
        design_template: String,
        /// Markdown that a new brief starts from. Only if an agent designs there. Then a task needs a brief
        /// and no design.
        #[serde(skip_serializing_if = "Option::is_none")]
        brief_template: Option<String>,
        phases: Vec<OfferedPhase>,
        /// What the owner has to switch on for a task. A design says yes or no to each.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        optional: Vec<OfferedOptional>,
    }

    struct OfferedOptional {
        part: OptionalPart,
        name: String,
        /// When it is worth having.
        worth: String,
        /// The phases of `phases` that it switches on.
        phases: Vec<String>,
    }

    struct OfferedPhase {
        name: String,
        purpose: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        ask_me: Vec<String>,
    }

    /// One on which a phase may start by itself once the owner approved that.
    struct OfferedAccount { id: Id, name: String, }

    #[derive(Deserialize)]
    struct Saved {
        save: i64,
        commit: String,
        /// Files the save does not hold, each with the reason.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        left_out: Vec<String>,
    }
    #[derive(Deserialize)]
    struct FeedbackKept { feedback_id: Id, }
    #[derive(Deserialize)]
    struct Asked {
        request_id: Id,
        with: With,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        left_out: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Attached { commit: String, }
    #[derive(Deserialize)]
    struct Proposed {
        result_id: Id,
        commit: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        left_out: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Settled { request_id: Id, state: HelpState, with: With, }
    /// The number of the list.
    #[derive(Deserialize)]
    struct ListProposed { proposal: i64, }
    /// With the owner, `because` says why, and nothing was accepted. With the Lead, it says that an
    /// earlier yes stands.
    #[derive(Deserialize)]
    struct ResultAnswered {
        result_id: Id,
        accepted: bool,
        with: With,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        because: Option<String>,
    }
    /// The number of the message.
    #[derive(Deserialize)]
    struct Replied { message: i64, }
}

/// What a tool takes. The schemas in `contracts` were checked first, so these only carry it.
macro_rules! taken {
    ($($(#[$note:meta])* struct $name:ident {
        $($(#[$field_note:meta])* $field:ident: $type:ty,)*
    })*) => {$(
        $(#[$note])*
        #[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        pub struct $name { $($(#[$field_note])* pub $field: $type,)* }
    )*};
}

fn first_part() -> usize {
    1
}

taken! {
    struct SaveProgress { note: String, #[serde(default)] handled: Vec<Id>, }

    struct RequestHelp {
        kind: HelpKind,
        goal: String,
        situation: String,
        ask: String,
        blocking: bool,
        safe_default: String,
        can_continue: Option<String>,
        #[serde(default)]
        attempts: Vec<String>,
        #[serde(default)]
        evidence_refs: Vec<String>,
        subject_revision: Option<String>,
        text_format: Option<TextFormat>,
        design_ref: Option<DesignRef>,
        recommendation: Option<String>,
        #[serde(default)]
        options: Vec<Choice>,
        requested_scope: Option<String>,
        presentation: Option<Presentation>,
        /// The first one is the call itself.
        #[serde(default)]
        more_questions: Vec<RequestHelp>,
    }

    struct DesignRef { artifact_ref: String, revision: Option<String>, }
    struct Choice { label: String, consequence: String, }
    struct Presentation { format: String, artifact_ref: String, }

    struct AttachEvidence {
        claim: String,
        #[serde(default)]
        method: String,
        #[serde(default)]
        observed: String,
        file: Option<String>,
        before: Option<String>,
        /// Counted from 1 in the `acceptance` of the brief.
        point: Option<usize>,
        chart: Option<Chart>,
    }

    #[derive(Serialize)]
    struct SubmitFeedback {
        expected: String,
        observed: String,
        impact: String,
        reproduction: Option<String>,
        hypothesis: Option<String>,
        #[serde(default)]
        evidence_refs: Vec<String>,
    }

    struct FinishPhase {
        summary: String,
        gaps: Vec<String>,
        review: Option<ReviewWord>,
        scope: Option<ReviewScope>,
        #[serde(default)]
        outside: Vec<String>,
        #[serde(default)]
        findings: Vec<Finding>,
        #[serde(default)]
        answered: Vec<AnsweredFinding>,
        #[serde(default)]
        handled: Vec<Id>,
        how_to_try: Option<HowToTry>,
    }

    struct WriteDesign {
        text: String,
        after: i64,
        #[serde(default)]
        advice: Vec<ProposedOptional>,
        #[serde(default)]
        answered: Vec<AnsweredFinding>,
    }

    struct AnsweredFinding { review: Id, finding: i64, became: FindingBecame, why: String, }

    struct AnswerQuestion {
        request_id: Id,
        version: i64,
        response_id: Option<Id>,
        note: String,
        basis: String,
    }

    struct PassUp {
        request_id: Id,
        version: i64,
        note: Option<String>,
        reworded: Option<Reworded>,
    }

    struct ReadArtifact { artifact: Id, look: Option<bool>, }

    struct LinkOutside {
        names: String,
        #[serde(rename = "artifactType")]
        kind: Option<String>,
        role: String,
        task: Option<Id>,
        #[serde(default)]
        wants: Vec<Wanted>,
        only_this_phase: Option<bool>,
    }

    struct WaitFor {
        note: String,
        on: Vec<WaitOn>,
        days: Option<i64>,
        #[serde(default)]
        handled: Vec<Id>,
    }

    struct WaitOn { artifact: Id, reading: i64, events: Vec<String>, }

    struct ProposeAction {
        artifact: Id,
        action: String,
        input: Vec<InputAsText>,
        reading: i64,
        why: String,
    }

    struct CreateArtifact {
        task: Option<Id>,
        /// The name of a change, if a Lead asks for one of several.
        change: Option<String>,
        input: Vec<InputAsText>,
        why: String,
    }

    /// Model providers refuse a field that can have several types.
    struct InputAsText { name: String, value: String, }

    struct ReadPart { part: Option<usize>, }

    struct ReadResult { result_id: Id, #[serde(default = "first_part")] part: usize, }

    struct AnswerLogs { says: LogsSay, words: String, }

    struct AssessReview { assessments: Vec<Assessment>, }
    struct Assessment { number: i64, opinion: ReviewOpinion, words: String, }

    struct AnswerResult {
        result_id: Id,
        answer: LeadWord,
        reason: String,
        repair: Option<String>,
    }

    struct ReplyToOwner { answers: i64, text: String, }

    /// See `contracts/proposal`.
    struct ProposeTasks { message: Option<i64>, why: String, tasks: Vec<ProposedTask>, }

    struct ProposedTask {
        #[serde(default)]
        ask_me: Vec<ProposedLimit>,
        fingerprint: Option<String>,
        key: String,
        title: String,
        outcome: String,
        workflow: String,
        initiative: Option<Id>,
        flag: Option<String>,
        thread: Option<Id>,
        priority: Option<Priority>,
        waits: Vec<ProposedWait>,
        /// Exactly one of these two is there.
        design: Option<ProposedDesign>,
        brief: Option<ProposedBrief>,
        starts: Option<ProposedStarts>,
    }

    struct ProposedLimit {
        step: String,
        actions: Vec<String>,
    }

    /// It has either `on` or `on_new`.
    struct ProposedWait {
        on: Option<Id>,
        on_new: Option<String>,
        step: Option<StepKind>,
        phase: Option<String>,
        until: Option<Point>,
        why: String,
    }

    /// It has either `text` or `draft`.
    struct ProposedDesign {
        text: Option<String>,
        draft: Option<i64>,
        accept: bool,
        /// What it recommends for each optional part of the workflow.
        #[serde(default)]
        optional: Vec<ProposedOptional>,
    }

    /// It has either `text` or `draft`.
    struct ProposedBrief { text: Option<String>, draft: Option<i64>, accept: bool, }

    struct ProposedOptional { part: OptionalPart, name: String, on: bool, why: String, }

    struct ProposedStarts { account: Id, phases: Vec<String>, #[serde(default)] agents: Vec<ProposedAgent>, }
    struct ProposedAgent { step: String, account: Id, model: String, }

    /// Replaces the whole wording. The kind, the scope and the approval cannot be changed.
    struct Reworded {
        goal: String,
        situation: String,
        ask: String,
        safe_default: String,
        recommendation: Option<String>,
        #[serde(default)]
        options: Vec<Choice>,
    }

    struct Finish { note: String, #[serde(default)] handled: Vec<Id>, }
}

/// What a piece of a result is about, in the order in which a Lead reads them. What the worker says
/// of its own work has a name that says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum About {
    Phase,
    Design,
    Commit,
    Change,
    /// Tests, scripts and settings that this phase changed itself, by their names. What passed can
    /// say less then.
    ChangedTests,
    Checks,
    Reviews,
    /// Somebody else wrote to its agents, or Orchard cannot tell. Not there if nobody did.
    Steered,
    WorkerSays,
    WorkerEvidence,
}

/// What an agent says of the logs that it read. None of it moves a flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogsSay {
    Clear,
    Found,
    CannotTell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewOpinion {
    Question,
    Disagree,
    Inside,
    Outside,
    Unsure,
}

/// What a Lead can say about a result. There is no word for accepting despite a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadWord {
    Accept,
    LeaveToOwner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextFormat {
    Plain,
    Markdown,
}
