//! A Host on a free port with a stand-in for everything behind it, and a raw HTTP client that
//! can send what no browser would.
#![allow(dead_code)] // Each journey uses its own part of this.

pub mod samples;

use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use orchard_host::{
    Door, Feed, Files, Host, HostKey, Limits, RunFile, Settings, Tool, by_use::Token, desk::*,
    hash, own_name, types::*,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::oneshot,
    time::timeout,
};

pub const WORKER: &str = "worker-token";
pub const LEAD: &str = "lead-token";
pub const READER: &str = "reader-token";
/// Where the only panel is.
pub const PANEL: &str = "a.b.c";
pub const A_PANEL: &str = "<p>10 %</p><script>one</script>";

/// What the only file of evidence holds.
pub const PICTURE: &str = "a picture";

/// Remembers what reached it, and keeps what a real one keeps in its database.
#[derive(Default)]
pub struct Desk {
    pub done: Mutex<Vec<String>>,
    pub ended: Mutex<Vec<Role>>,
    /// The ID of every attempt at a change.
    pub calls: Mutex<Vec<String>>,
    /// While set, a change waits this long before it happens.
    pub slow: Mutex<Duration>,
    /// Set by `hold_the_next`.
    held: Mutex<Option<oneshot::Receiver<()>>>,
    /// While set, a change that happened waits this long before it answers.
    pub slow_reply: Mutex<Duration>,
    /// So many calls find the Host too busy before one is taken.
    pub busy: Mutex<u32>,
    /// Counts the edits in the worker's folder.
    pub edits: Mutex<u32>,
    pub kept: Mutex<Kept>,
    pub budget: Mutex<Option<Budget>>,
    pub lead: Mutex<Option<Lead>>,
    /// What a real Host keeps in its folder, so it survives a restart as this desk does.
    pub key: HostKey,
    pub demo: bool,
}

#[derive(Default)]
pub struct Kept {
    pub receipts: HashMap<(Role, String), Receipt>,
    /// The files and the handled messages of each save.
    saves: Vec<(u32, BTreeSet<String>)>,
    evidence: Vec<(usize, AttachEvidence)>,
}

impl Desk {
    fn note(&self, what: String) {
        self.done.lock().unwrap().push(what);
    }

    pub fn done(&self) -> Vec<String> {
        self.done.lock().unwrap().clone()
    }

    /// The next change that arrives happens only once the answer of this is used or dropped, and the
    /// ones after it do not wait for that. So no test has to be quicker than a fixed time.
    pub fn hold_the_next(&self) -> oneshot::Sender<()> {
        let (go, held) = oneshot::channel();
        *self.held.lock().unwrap() = Some(held);
        go
    }

    async fn arrived(&self, call: &str) {
        let slow = *self.slow.lock().unwrap();
        let held = self.held.lock().unwrap().take();
        self.calls.lock().unwrap().push(call.into());
        if let Some(held) = held {
            let _ = held.await;
        }
        tokio::time::sleep(slow).await;
    }

    /// A change of a run, its answer and the end of the run, all at once.
    async fn change<T: Serialize + DeserializeOwned>(
        &self,
        worker: &Worker,
        call: &str,
        tool: Tool,
        work: impl FnOnce(&mut Kept) -> Reply<T>,
    ) -> Reply<T> {
        self.arrived(call).await;
        let answer = self.at_once(worker, call, tool, work)?;
        let slow = *self.slow_reply.lock().unwrap();
        tokio::time::sleep(slow).await;
        Ok(answer)
    }

    fn at_once<T: Serialize + DeserializeOwned>(
        &self,
        worker: &Worker,
        call: &str,
        tool: Tool,
        work: impl FnOnce(&mut Kept) -> Reply<T>,
    ) -> Reply<T> {
        let mut kept = self.kept.lock().unwrap();
        let place = (worker.role, call.to_string());
        if let Some(earlier) = kept.receipts.get(&place) {
            return Ok(serde_json::from_value(earlier.answer.clone()).unwrap());
        }
        let mut ended = self.ended.lock().unwrap();
        if ended.contains(&worker.role) {
            return Err(Refusal::new(Problem::SignedOut, "This run has ended."));
        }
        let answer = work(&mut kept)?;
        let receipt = Receipt {
            role: worker.role,
            tool: tool.name().into(),
            answer: serde_json::to_value(&answer).unwrap(),
        };
        kept.receipts.insert(place, receipt);
        if tool.ends_the_run() {
            ended.push(worker.role);
        }
        Ok(answer)
    }

    fn save(&self, kept: &mut Kept, note: &str, handled: &[String]) -> Saved {
        let save = (
            *self.edits.lock().unwrap(),
            handled.iter().cloned().collect(),
        );
        if kept.saves.last() != Some(&save) {
            kept.saves.push(save);
            self.note(format!("save {note}"));
        }
        Saved {
            save: kept.saves.len() as i64,
            commit: format!("c{}", kept.saves.len()),
            left_out: vec![],
        }
    }
}

/// Operations that note what they were asked and answer with a sample.
macro_rules! samples {
    ($(show $show:ident() -> $all:ty = $everything:expr;)*
     $(read $read:ident($($arg:ident: $type:ty),*) -> $out:ty = $sample:expr;)*
     $(tap $tap:ident($body:ty) -> $done:ty = $after:expr;)*) => {
        $(async fn $show(&self) -> Reply<$all> {
            Ok($everything)
        })*
        $(async fn $read(&self, $($arg: $type),*) -> Reply<$out> {
            let asked = [stringify!($read).to_string(), $($arg.to_string()),*];
            self.note(asked.join(" "));
            Ok($sample)
        })*
        $(async fn $tap(&self, owner: &str, id: &str, body: $body) -> Reply<$done> {
            let tap = body.request_id.as_str();
            self.note(format!("{owner} {} {id} {tap}", stringify!($tap)));
            Ok($after)
        })*
    };
}

impl OwnerDesk for Desk {
    async fn evidence_file(&self, file: i64) -> Reply<ShownFile> {
        match file {
            1 => Ok(ShownFile {
                media_type: "image/png",
                bytes: PICTURE.into(),
            }),
            _ => Err(Refusal::new(Problem::NotFound, "Orchard has no such file.")),
        }
    }

    async fn pull_request(
        &self,
        task: &str,
        accepting: Option<&str>,
        change: Option<&str>,
    ) -> Reply<PullRequest> {
        let of = change.map(|change| format!(" of {change}"));
        self.note(format!(
            "pull_request {task} {}{}",
            accepting.unwrap_or("accepted"),
            of.unwrap_or_default()
        ));
        Ok(samples::pull_request())
    }

    async fn approval_plan(
        &self,
        task: &str,
        _off: &str,
        _choices: Option<&str>,
    ) -> Reply<ApprovalPlan> {
        self.note(format!("approval_plan {task}"));
        Ok(samples::approval_plan())
    }

    async fn step_plan(&self, choice: StepChoice) -> Reply<StepPlan> {
        self.note(format!("step_plan {}", choice.phase_id));
        Ok(samples::step_plan())
    }

    async fn changes(&self, phase: &str, of: &str, since: Option<&str>) -> Reply<Changes> {
        let from = since.map(|since| format!(" since {since}"));
        self.note(format!("changes {phase} {of}{}", from.unwrap_or_default()));
        Ok(samples::changes())
    }

    async fn panel(&self, address: &str) -> Reply<String> {
        match address {
            PANEL => Ok(A_PANEL.into()),
            _ => Err(Refusal::new(
                Problem::NotFound,
                "This panel is not there any more.",
            )),
        }
    }

    async fn bring_kind(&self, owner: &str, new: BringKind) -> Reply<Kinds> {
        self.note(format!("{owner} bring_kind {}", new.request_id.as_str()));
        Ok(samples::kinds())
    }

    async fn begin_with_lead(&self, owner: &str, new: BeginWithLead) -> Reply<Begun> {
        self.note(format!(
            "{owner} begin_with_lead {}",
            new.request_id.as_str()
        ));
        let project_id = "p-1".into();
        Ok(Begun {
            project_id,
            initiative_id: None,
        })
    }

    async fn link_artifact(&self, owner: &str, new: LinkArtifact) -> Reply<Artifact> {
        self.note(format!("{owner} link_artifact {}", new.request_id.as_str()));
        Ok(samples::artifact())
    }

    async fn phase_log(&self, phase: &str, part: LogPart) -> Reply<Vec<LogLine>> {
        self.note(format!("phase_log {phase} {part:?}"));
        Ok(samples::log())
    }

    async fn lead_log(&self, project: &str, part: LogPart) -> Reply<Vec<LogLine>> {
        self.note(format!("lead_log {project} {part:?}"));
        Ok(samples::log())
    }

    async fn lead_talk(&self, project: &str, part: LogPart) -> Reply<Vec<LeadMessage>> {
        self.note(format!("lead_talk {project} {part:?}"));
        Ok(vec![samples::lead_message(None)])
    }

    async fn thread_log(&self, thread: &str, part: LogPart) -> Reply<Vec<LogLine>> {
        self.note(format!("thread_log {thread} {part:?}"));
        Ok(samples::log())
    }

    async fn thread_talk(&self, thread: &str, part: LogPart) -> Reply<Vec<ThreadMessage>> {
        self.note(format!("thread_talk {thread} {part:?}"));
        Ok(vec![samples::thread_message(None)])
    }

    async fn folders(&self, at: Option<String>) -> Reply<Folders> {
        self.note(format!("folders {at:?}"));
        Ok(samples::folders(None))
    }

    async fn news(&self, part: LogPart) -> Reply<Vec<NewsLine>> {
        self.note(format!("news {part:?}"));
        Ok(vec![samples::news()])
    }

    samples! {
        show projects() -> Vec<Project> = vec![samples::project(None)];
        show inbox() -> Inbox = samples::empty_inbox();
        show tasks() -> Vec<TaskSummary> = vec![samples::summary()];
        show initiatives() -> Vec<InitiativeSummary> =
            vec![samples::an_initiative()];
        show accounts() -> Vec<Account> = vec![samples::an_account()];
        show favorites() -> Vec<Favorite> = vec![samples::favorite()];
        show packs() -> Vec<Pack> = vec![samples::pack()];
        show bundles() -> Bundles = samples::bundles();
        show left_runs() -> Vec<LeftRun> = vec![samples::left_run()];
        show workflow_copies() -> Vec<WorkflowCopy> = vec![samples::workflow_copy()];
        show workflow_uses() -> Vec<WorkflowUse> = vec![samples::workflow_use()];
        show needs_person_in_space() -> Vec<NeedsPerson> = vec![samples::needs_person(KeptAction::Start)];
        show threads() -> Vec<Thread> = vec![samples::thread(LeadStatus::Idle)];
        show readers() -> Vec<Reader> = vec![samples::reader()];
        show drafts() -> Vec<Draft> = vec![samples::draft()];
        show kinds() -> Kinds = samples::kinds();
        show artifacts() -> Vec<ArtifactSummary> = vec![samples::artifact_summary(ArtifactState::Known)];
        show archived_projects() -> Vec<ArchivedProject> = vec![samples::archived_project()];
        show previews() -> Vec<Preview> = vec![samples::preview(PreviewState::Open)];
        show storage() -> Storage = samples::storage();

        read needs_person_in_project(project: &str) -> Vec<NeedsPerson> = vec![samples::needs_person(KeptAction::Start)];
        read needs_person_in_initiative(initiative: &str) -> Vec<NeedsPerson> = vec![samples::needs_person(KeptAction::Start)];
        read would_go_on(number: &str) -> Vec<WouldGoOn> = vec![samples::would_go_on()];
        read repository(folder: &str) -> Repository = samples::repository(Some("main"));
        read new_folder(name: &str) -> NewFolder = NewFolder { path: "/home/owner/garden".into() };
        read draft(draft: &str) -> Draft = samples::draft();
        read find_artifact(text: &str) -> Found = samples::found();
        read would_act(task: &str, kind: &str, theirs: &str, place: &str) -> WouldAct = samples::would_act();
        read artifact_diff(artifact: &str, link: &str, reading: i64) -> ArtifactDiff = samples::artifact_diff();
        read artifact(artifact: &str) -> Artifact = samples::artifact();
        read merge_review(artifact: &str) -> MergeReview = samples::merge_review();
        read models(account: &str) -> Models = samples::models();
        read what_is_left(account: &str) -> WhatIsLeft = samples::what_is_left();
        read skill_text(pack: &str, skill: &str) -> SkillText = samples::skill_text();
        read project_tasks(project: &str) -> Vec<TaskSummary> = vec![samples::summary()];
        read task(task: &str) -> Task = samples::full_task();
        read task_named(name: &str) -> FoundTask = FoundTask { task_id: "t1".into() };
        read initiative(initiative: &str) -> Initiative = samples::initiative();
        read design_revision(task: &str, revision: i64) -> DesignRevision = samples::revision();
        read phase_step(phase: &str, n: i64) -> AgentStep = samples::a_step();
        read lead_step(project: &str, n: i64) -> AgentStep = samples::a_step();
        read thread_step(thread: &str, n: i64) -> AgentStep = samples::a_step();
        read newer_base(phase: &str, of: &str, save: i64) -> WouldBring = samples::would_bring();
        read could_wait(task: &str) -> CouldWait = samples::could_wait();
        read review_text(task: &str) -> ReviewText = samples::review_text();
        read thread(thread: &str) -> Thread = samples::thread(LeadStatus::Idle);
        read lead_notes(project: &str) -> Changes = samples::changes();
        read trials(project: &str) -> Vec<Trial> = vec![samples::trial(CheckState::Pass)];
        read downloads(project: &str) -> Downloads = samples::downloads();
        read who_accepts(project: &str) -> WhoAccepts = samples::who_accepts(OnlyByTap::Plan);
        read rules(project: &str) -> Rules = samples::rules();
        read may_create(project: &str) -> MayCreate = samples::may_create();
        read may_draft(task: &str) -> MayDraft = samples::may_draft();
        read may_draft_list(project: &str) -> MayDraft = samples::may_draft();
        read incoming(project: &str, link: &str) -> Incoming = samples::incoming();
        read proposals(project: &str) -> Vec<Proposal> = vec![samples::proposal(ProposalState::Open)];
        read feedback(project: &str) -> Vec<Feedback> = vec![samples::feedback()];
        read pausing(project: &str) -> Pausing = samples::pausing();
        read allowing(account: &str) -> Allowing = samples::allowing();
        read archiving(project: &str) -> Archiving = samples::archiving();

        tap take_out_kind(TakeOutKind) -> Kinds = samples::kinds();
        tap agree_to_kind(AgreeToKind) -> Kinds = samples::kinds();
        tap take_back_kind(TakeBackKind) -> Kinds = samples::kinds();
        tap look_at_rule(LookAtRule) -> RuleLook = samples::rule_look();
        tap look_at_override(LookAtOverride) -> OverrideLook = samples::override_look();
        tap set_override(SetOverride) -> Kinds = samples::kinds();
        tap remove_override(RemoveOverride) -> Kinds = samples::kinds();
        tap confirm_place(ConfirmPlace) -> Artifact = samples::artifact();
        tap yes_after_draft(YesAfterDraft) -> Artifact = samples::artifact();
        tap decide_changes(DecideChanges) -> ChangeDecisions = samples::change_decisions();
        tap confirm_merge(ConfirmMerge) -> Artifact = samples::artifact();
        tap withdraw_merge(WithdrawMerge) -> Artifact = samples::artifact();
        tap hold_merge(HoldMerge) -> Artifact = samples::artifact();
        tap end_hold(EndHold) -> Artifact = samples::artifact();
        tap choose_person(ChoosePerson) -> Kinds = samples::kinds();
        tap see_news(SeeNews) -> Artifact = samples::artifact();
        tap look_again(LookAgain) -> Artifact = samples::artifact();
        tap act(ActOnArtifact) -> ArtifactAction = samples::artifact_action(ActionState::Did);
        tap decline_action(DeclineAction) -> ArtifactAction = samples::artifact_action(ActionState::Did);
        tap settle_action(SettleAction) -> ArtifactAction = samples::artifact_action(ActionState::Did);
        tap set_task_access(SetTaskAccess) -> Artifact = samples::artifact();
        tap change_link(ChangeLink) -> Artifact = samples::artifact();
        tap unlink(Unlink) -> Artifact = samples::artifact();
        tap handle_news(HandleNews) -> Artifact = samples::artifact();
        tap set_starts(SetStarts) -> Account = samples::an_account();
        tap set_at_limit(SetAtLimit) -> Account = samples::an_account();
        tap set_keeps(SetKeeps) -> Account = samples::an_account();
        tap set_favorite(SetFavorite) -> Vec<Favorite> = vec![samples::favorite()];
        tap looked(Looked) -> Vec<LeftRun> = vec![samples::left_run()];
        tap take_back_reader(TakeBackReader) -> Vec<Reader> = vec![samples::reader()];
        tap let_draft(LetDraft) -> Vec<Reader> = vec![samples::reader()];
        tap opened_draft(OpenedDraft) -> Vec<Draft> = vec![samples::draft()];
        tap throw_away_draft(ThrowAwayDraft) -> Vec<Draft> = vec![samples::draft()];
        tap write_in_thread(WriteInThread) -> Thread = samples::thread(LeadStatus::Idle);
        tap change_words_in_thread(ChangeWords) -> Thread = samples::thread(LeadStatus::Idle);
        tap interrupt_thread(InterruptWith) -> Thread = samples::thread(LeadStatus::Idle);
        tap stop_thread(Stop) -> Thread = samples::thread(LeadStatus::Idle);
        tap see_thread(SeeThread) -> Thread = samples::thread(LeadStatus::Idle);
        tap put_away(PutAway) -> Thread = samples::thread(LeadStatus::Idle);
        tap stop_lead(Stop) -> Project = samples::project(None);
        tap refresh_lead(RefreshLead) -> Vec<LeadMessage> = vec![samples::lead_message(None)];
        tap write_to_lead(WriteToLead) -> Vec<LeadMessage> = vec![samples::lead_message(None)];
        tap change_words_to_lead(ChangeWords) -> Vec<LeadMessage> = vec![samples::lead_message(None)];
        tap interrupt_lead(InterruptWith) -> Vec<LeadMessage> = vec![samples::lead_message(None)];
        tap accept_proposal(AcceptProposal) -> Vec<Proposal> = vec![samples::proposal(ProposalState::Open)];
        tap decline_proposal(DeclineProposal) -> Vec<Proposal> = vec![samples::proposal(ProposalState::Open)];
        tap rename_project(RenameProject) -> Project = samples::project(None);
        tap change_project(ChangeProject) -> Project = samples::project(None);
        tap let_move(LetMove) -> Task = samples::full_task();
        tap let_logs_go(LetLogsGo) -> Task = samples::full_task();
        tap move_rollout(MoveRollout) -> Task = samples::full_task();
        tap end_flag(EndFlag) -> Task = samples::full_task();
        tap set_agent(SetAgent) -> Project = samples::project(None);
        tap set_upstream(SetUpstream) -> Project = samples::project(None);
        tap set_identity(SetIdentity) -> Project = samples::project(None);
        tap set_how_to_try(SetHowToTry) -> Project = samples::project(None);
        tap save_workflow(SaveWorkflow) -> Vec<WorkflowCopy> = vec![samples::workflow_copy()];
        tap set_accepts(SetAccepts) -> WhoAccepts = samples::who_accepts(OnlyByTap::Plan);
        tap take_back_accepts(TakeBackAccepts) -> WhoAccepts = samples::who_accepts(OnlyByTap::Plan);
        tap set_rule(SetRule) -> Rules = samples::rules();
        tap end_rules(EndRules) -> Rules = samples::rules();
        tap set_may_create(SetMayCreate) -> MayCreate = samples::may_create();
        tap take_result(TakeResult) -> Task = samples::full_task();
        tap keep_in_project(AlwaysNeedsPerson) -> Vec<NeedsPerson> = vec![samples::needs_person(KeptAction::Start)];
        tap keep_in_initiative(AlwaysNeedsPerson) -> Vec<NeedsPerson> = vec![samples::needs_person(KeptAction::Start)];
        tap end_keep_in_project(NeedsNoPerson) -> Vec<NeedsPerson> = vec![samples::needs_person(KeptAction::Start)];
        tap end_keep_in_initiative(NeedsNoPerson) -> Vec<NeedsPerson> = vec![samples::needs_person(KeptAction::Start)];
        tap pause(PauseProject) -> Project = samples::project(None);
        tap go_on(GoOn) -> Project = samples::project(None);
        tap archive_project(ArchiveProject) -> Vec<ArchivedProject> = vec![samples::archived_project()];
        tap bring_project_back(BringProjectBack) -> Project = samples::project(None);
        tap delete_project(DeleteProject) -> Vec<ArchivedProject> = vec![samples::archived_project()];
        tap choose_task(InPause) -> Task = samples::full_task();
        tap hold_task(InPause) -> Task = samples::full_task();
        tap renew_checks(RenewChecks) -> Task = samples::full_task();
        tap try_check(TryCheck) -> Vec<Trial> = vec![samples::trial(CheckState::Pass)];
        tap stop_trial(StopTrial) -> Vec<Trial> = vec![samples::trial(CheckState::Pass)];
        tap start_preview(StartPreview) -> Vec<Preview> =
            vec![samples::preview(PreviewState::Open)];
        tap add_task(NewTask) -> Task = samples::full_task();
        tap start_review(StartReview) -> Task = samples::full_task();
        tap edit_design(NewRevision) -> Task = samples::full_task();
        tap accept_brief(AcceptBrief) -> Task = samples::full_task();
        tap approve(Approval) -> Task = samples::full_task();
        tap start(Start) -> Task = samples::full_task();
        tap resume(Continue) -> Task = samples::full_task();
        tap start_by_itself(StartByItself) -> Task = samples::full_task();
        tap ask_first(AskFirst) -> Task = samples::full_task();
        tap end_drafts(EndDrafts) -> Task = samples::full_task();
        tap leave_repair(LeaveRepair) -> Task = samples::full_task();
        tap ask_at_limit(AskAtLimit) -> Task = samples::full_task();
        tap stop(Stop) -> Task = samples::full_task();
        tap add_note(Note) -> Task = samples::full_task();
        tap change_note(ChangeNote) -> Task = samples::full_task();
        tap interrupt_phase(InterruptWithNote) -> Task = samples::full_task();
        tap decide_result(ResultDecision) -> Task = samples::full_task();
        tap reopen(Reopen) -> Task = samples::full_task();
        tap add_branch(AddBranch) -> Task = samples::full_task();
        tap run_checks(RunChecks) -> Task = samples::full_task();
        tap stop_check(StopCheck) -> Task = samples::full_task();
        tap answer(orchard_host::types::Answer) -> Task = samples::full_task();
        tap take(Take) -> Task = samples::full_task();
        tap ask_lead(AskLead) -> Task = samples::full_task();
        tap add_initiative(NewInitiative) -> Initiative = samples::initiative();
        tap change_initiative(ChangeInitiative) -> Initiative = samples::initiative();
        tap complete(Complete) -> Initiative = samples::initiative();
        tap open_initiative(OpenInitiative) -> Initiative = samples::initiative();
        tap let_rules_act_for_all(LetRulesAct) -> Initiative = samples::initiative();
        tap move_task(MoveTask) -> Task = samples::full_task();
        tap set_project_priority(SetPriority) -> Project = samples::project(None);
        tap set_initiative_priority(SetPriority) -> Initiative = samples::initiative();
        tap set_task_priority(SetPriority) -> Task = samples::full_task();
        tap set_plan(SetPlan) -> Task = samples::full_task();
        tap say_point(SayPoint) -> Task = samples::full_task();
        tap drop_task(DropTask) -> Task = samples::full_task();
        tap take_up(TakeUpTask) -> Task = samples::full_task();
        tap let_rules_act(LetRulesAct) -> Task = samples::full_task();
        tap leave_out(LeaveOut) -> Task = samples::full_task();
        tap bring_back(BringBack) -> Task = samples::full_task();
        tap send_pull_request(SendPullRequest) -> Task = samples::full_task();
        tap finish_pull_request(FinishPullRequest) -> Task = samples::full_task();
        tap leave_pull_request(LeavePullRequest) -> Task = samples::full_task();
        tap decline_wish(DeclineWish) -> Task = samples::full_task();
        tap put_wish_away(PutWishAway) -> Task = samples::full_task();
        tap let_rule_count(LetRuleCount) -> Task = samples::full_task();
    }

    async fn keep_in_space(&self, owner: &str, keep: AlwaysNeedsPerson) -> Reply<Vec<NeedsPerson>> {
        self.note(format!(
            "{owner} keep_in_space {}",
            keep.request_id.as_str()
        ));
        Ok(vec![samples::needs_person(KeptAction::Start)])
    }

    async fn end_keep_in_space(&self, owner: &str, no: NeedsNoPerson) -> Reply<Vec<NeedsPerson>> {
        self.note(format!(
            "{owner} end_keep_in_space {}",
            no.request_id.as_str()
        ));
        Ok(vec![samples::needs_person(KeptAction::Start)])
    }

    async fn allow_earlier(&self, owner: &str, new: AllowEarlier) -> Reply<AccessResult> {
        self.note(format!("{owner} allow_earlier {}", new.request_id.as_str()));
        Ok(AccessResult { skipped: vec![] })
    }

    async fn sort_inbox(&self, owner: &str, sort: SortInbox) -> Reply<Inbox> {
        let tap = sort.request_id.as_str();
        self.note(format!("{owner} sort_inbox {:?} {tap}", sort.sorted));
        Ok(samples::empty_inbox())
    }

    async fn look_at_answers(&self, owner: &str, looked: LookedAt) -> Reply<Inbox> {
        let (tap, all) = (looked.request_id.as_str(), looked.questions.join(" "));
        self.note(format!("{owner} look_at_answers {all} {tap}"));
        Ok(samples::empty_inbox())
    }

    async fn create_folder(&self, owner: &str, new: CreateFolder) -> Reply<Project> {
        self.note(format!("{owner} create_folder {}", new.request_id.as_str()));
        Ok(samples::project(None))
    }

    async fn add_project(&self, owner: &str, new: NewProject) -> Reply<Project> {
        self.note(format!("{owner} add_project {}", new.request_id.as_str()));
        Ok(samples::project(None))
    }

    async fn allow_reader(&self, owner: &str, allow: AllowReader) -> Reply<Vec<Reader>> {
        self.note(format!(
            "{owner} allow_reader {}",
            allow.request_id.as_str()
        ));
        Ok(vec![samples::reader()])
    }

    async fn start_thread(&self, owner: &str, start: StartThread) -> Reply<Thread> {
        self.note(format!(
            "{owner} start_thread {}",
            start.request_id.as_str()
        ));
        Ok(samples::thread(LeadStatus::Idle))
    }

    async fn clear_storage(&self, owner: &str, clear: ClearStorage) -> Reply<Storage> {
        let (tap, all) = (clear.request_id.as_str(), clear.of.iter());
        let all: Vec<_> = all.map(|one| format!("{:?} {}", one.is, one.id)).collect();
        self.note(format!("{owner} clear_storage {} {tap}", all.join(" ")));
        Ok(samples::storage())
    }

    async fn stop_preview(&self, owner: &str, stop: StopPreview) -> Reply<Vec<Preview>> {
        let (id, tap) = (&stop.preview_id, stop.request_id.as_str());
        self.note(format!("{owner} stop_preview {id} {tap}"));
        Ok(vec![samples::preview(PreviewState::Open)])
    }

    async fn set_lead(&self, owner: &str, project: &str, set: SetLead) -> Reply<Project> {
        let mut lead = self.lead.lock().unwrap();
        let now = lead
            .as_ref()
            .map(|lead| (&lead.account_id, lead.starts_itself));
        let was = set.was.as_ref();
        still_holds(was.map(|shown| (&shown.account_id, shown.starts_itself)) == now)?;
        self.note(format!(
            "{owner} set_lead {project} {}",
            set.request_id.as_str()
        ));
        *lead = set.account_id.map(|account_id| Lead {
            account_id,
            starts_itself: set.starts_itself,
            ..samples::lead(LeadStatus::Idle)
        });
        Ok(samples::project(lead.clone()))
    }

    async fn ask_tool(&self, owner: &str, account: &str, ask: AskTool) -> Reply<ToolAnswer> {
        self.note(format!(
            "{owner} ask_tool {account} {}",
            ask.request_id.as_str()
        ));
        Ok(samples::tool_answer())
    }

    async fn set_budget(&self, owner: &str, account: &str, set: SetBudget) -> Reply<Account> {
        self.arrived(set.request_id.as_str()).await;
        let mut budget = self.budget.lock().unwrap();
        still_holds(set.was == budget.unwrap_or(Budget::Left))?;
        self.note(format!(
            "{owner} set_budget {account} {}",
            set.request_id.as_str()
        ));
        let now = match set.budget {
            BudgetChoice::NotSet => Budget::NotSet,
            BudgetChoice::NoLimit => Budget::NoLimit,
        };
        *budget = Some(now);
        Ok(Account {
            budget: now,
            ..samples::an_account()
        })
    }
}

impl ReaderDesk for Desk {
    async fn may_read(&self, token_hash: &str) -> Reply<bool> {
        Ok(hash(READER) == token_hash)
    }

    async fn what_needs_me(&self) -> Reply<NeedsMe> {
        self.note("what_needs_me".into());
        Ok(NeedsMe {
            needs_you: vec![],
            left_out: 0,
            projects: vec![],
            projects_left_out: 0,
            drafts: 0,
        })
    }

    async fn plan_to_read(&self, project: &str) -> Reply<PlanToRead> {
        self.note(format!("plan_to_read {project}"));
        Err(Refusal::new(Problem::NotFound, "There is no such project."))
    }
}

impl DraftDesk for Desk {
    async fn leave_draft(&self, _: &str, call: &str, draft: DraftTask) -> Reply<DraftLeft> {
        self.note(format!("leave_draft {} {call}", draft.project));
        Ok(DraftLeft {
            draft: 7,
            page: "http://orchard.localhost/#/projects/x/new?draft=7".into(),
        })
    }
}

impl WorkerDesk for Desk {
    async fn admitted(&self, token_hash: &str) -> Reply<Option<Worker>> {
        let role = role_of(token_hash).filter(|r| !self.ended.lock().unwrap().contains(r));
        Ok(role.map(|role| Worker {
            space: "home".into(),
            phase: "phase-1".into(),
            generation: 1,
            role,
        }))
    }

    async fn receipt(&self, token_hash: &str, call: &str) -> Reply<Option<Receipt>> {
        let place = role_of(token_hash).map(|role| (role, call.to_string()));
        Ok(place.and_then(|place| self.kept.lock().unwrap().receipts.get(&place).cloned()))
    }

    async fn list_tools(&self, _worker: &Worker) -> Reply<()> {
        Ok(())
    }

    async fn reach(&self, _worker: &Worker) -> Reply<()> {
        let mut busy = self.busy.lock().unwrap();
        if *busy > 0 {
            *busy -= 1;
            return Err(Refusal::new(Problem::Busy, "Too busy. Try again."));
        }
        Ok(())
    }

    async fn before_result(&self, _worker: &Worker) -> Reply<()> {
        Ok(())
    }

    async fn fresh_token(&self, _worker: &Worker) -> Reply<Token> {
        Err(Refusal::new(Problem::NotFound, "There is none."))
    }

    async fn part_of(
        &self,
        _: &Worker,
        _: Tool,
        text: Option<&str>,
        part: usize,
    ) -> Reply<AnswerPart> {
        let text = text.unwrap_or_default().into();
        Ok(AnswerPart { text, part, of: 1 })
    }

    async fn brief(&self, worker: &Worker, _: usize) -> Reply<Brief> {
        self.note(format!("brief {:?}", worker.role));
        Ok(Brief {
            returned: None,
            goes_on: None,
            project: Some("Orchard".into()),
            task: None,
            change: None,
            phase: "Build".into(),
            purpose: "Make it work".into(),
            proof: "The parser's cases".into(),
            can_be_tried: false,
            read_only: false,
            review: None,
            design: None,
            designing: None,
            last_save: None,
            base_commit: None,
            findings: vec![],
            earlier_review: None,
            repair: None,
            newer_base: None,
            earlier: vec![],
            taken_up: vec![],
            told_before: vec![],
            commands: None,
            project_files: None,
            skills: vec![],
            artifacts: vec![],
            logs: None,
            accepted_change: None,
            accepted_summary: None,
            review_requests: vec![],
        })
    }

    async fn take_messages(&self, _: &Worker) -> Reply<Digest> {
        Ok(Digest {
            messages: (samples::full_phase().waiting.into_iter())
                .map(|message| Handed {
                    message,
                    chosen: None,
                })
                .collect(),
            questions: vec![],
            artifacts: vec![],
            results: vec![],
            news: vec![],
            news_left_out: 0,
            conversation: vec![],
            conversation_left_out: 0,
            conversation_more: 0,
            threads: vec![],
            drafts: vec![],
        })
    }

    async fn save_progress(&self, by: &Worker, call: &str, save: SaveProgress) -> Reply<Saved> {
        self.change(by, call, Tool::SaveProgress, |kept| {
            Ok(self.save(kept, &save.note, &save.handled))
        })
        .await
    }

    async fn submit_feedback(
        &self,
        by: &Worker,
        call: &str,
        feedback: SubmitFeedback,
    ) -> Reply<FeedbackKept> {
        self.change(by, call, Tool::SubmitFeedback, |_| {
            self.note(format!("feedback {}", feedback.expected));
            let feedback_id = "f-1".into();
            Ok(FeedbackKept { feedback_id })
        })
        .await
    }

    async fn attach_evidence(
        &self,
        by: &Worker,
        call: &str,
        evidence: AttachEvidence,
    ) -> Reply<Attached> {
        self.change(by, call, Tool::AttachEvidence, |kept| {
            let of_this_save = (kept.saves.len(), evidence);
            if !kept.evidence.contains(&of_this_save) {
                self.note(format!("evidence {}", of_this_save.1.claim));
                kept.evidence.push(of_this_save);
            }
            Ok(Attached {
                commit: format!("c{}", kept.saves.len()),
            })
        })
        .await
    }

    async fn request_help(&self, by: &Worker, call: &str, help: RequestHelp) -> Reply<Asked> {
        self.change(by, call, Tool::RequestHelp, |_| {
            self.note(format!("ask {}", help.ask));
            Ok(Asked {
                request_id: "q-1".into(),
                with: With::Lead,
                left_out: vec![],
            })
        })
        .await
    }

    async fn finish_phase(&self, by: &Worker, call: &str, finish: FinishPhase) -> Reply<Proposed> {
        self.change(by, call, Tool::FinishPhase, |_| {
            self.note(format!("result {}", finish.summary));
            Ok(Proposed {
                result_id: "r-1".into(),
                commit: "c1".into(),
                left_out: vec![],
            })
        })
        .await
    }

    async fn read_plan(&self, _: &Worker) -> Reply<ProjectPlan> {
        Ok(ProjectPlan {
            tasks: vec![],
            tasks_left_out: 0,
            finished: vec![],
            finished_left_out: 0,
            initiatives: vec![],
            workflows: vec![],
            lists: vec![],
            accounts: vec![OfferedAccount {
                id: "stand-in".into(),
                name: "Stand-in".into(),
            }],
        })
    }

    async fn propose_tasks(
        &self,
        by: &Worker,
        call: &str,
        list: ProposeTasks,
    ) -> Reply<ListProposed> {
        self.change(by, call, Tool::ProposeTasks, |_| {
            self.note(format!("propose {}", list.tasks.len()));
            Ok(ListProposed { proposal: 1 })
        })
        .await
    }

    async fn answer_question(
        &self,
        by: &Worker,
        call: &str,
        answer: AnswerQuestion,
    ) -> Reply<Settled> {
        self.change(by, call, Tool::AnswerQuestion, |_| {
            if answer.request_id == "a-decision" {
                let message = "Only the owner decides this. Use pass_up.";
                return Err(Refusal::new(Problem::Forbidden, message));
            }
            self.note(format!("answer {}", answer.request_id));
            Ok(Settled {
                request_id: answer.request_id,
                state: HelpState::Answered,
                with: With::Lead,
            })
        })
        .await
    }

    async fn pass_up(&self, by: &Worker, call: &str, pass: PassUp) -> Reply<Settled> {
        self.change(by, call, Tool::PassUp, |_| {
            self.note(format!("pass up {}", pass.request_id));
            Ok(Settled {
                request_id: pass.request_id,
                state: HelpState::Open,
                with: With::Owner,
            })
        })
        .await
    }

    async fn read_result(&self, _: &Worker, read: ReadResult) -> Reply<ResultPart> {
        self.note(format!("read result {} {}", read.result_id, read.part));
        Ok(ResultPart {
            result_id: read.result_id,
            part: read.part,
            of: 1,
            pieces: vec![],
        })
    }

    async fn answer_result(
        &self,
        by: &Worker,
        call: &str,
        answer: AnswerResult,
    ) -> Reply<ResultAnswered> {
        self.change(by, call, Tool::AnswerResult, |_| {
            self.note(format!("answer result {}", answer.result_id));
            Ok(ResultAnswered {
                result_id: answer.result_id,
                accepted: answer.answer == LeadWord::Accept,
                with: With::Lead,
                because: None,
            })
        })
        .await
    }

    async fn reply_to_owner(&self, by: &Worker, call: &str, reply: ReplyToOwner) -> Reply<Replied> {
        self.change(by, call, Tool::ReplyToOwner, |_| {
            self.note(format!("reply {} {}", reply.answers, reply.text));
            Ok(Replied { message: 1 })
        })
        .await
    }

    async fn read_artifact(&self, _: &Worker, read: ReadArtifact) -> Reply<ArtifactToRead> {
        self.note(format!("read_artifact {} {:?}", read.artifact, read.look));
        Ok(outside())
    }

    async fn link_outside(&self, _: &Worker, link: LinkOutside) -> Reply<ArtifactToRead> {
        self.note(format!("link_outside {} {}", link.names, link.role));
        Ok(outside())
    }

    async fn propose_action(
        &self,
        by: &Worker,
        call: &str,
        _: ProposeAction,
    ) -> Reply<ActionProposed> {
        let one = samples::artifact_action(ActionState::Asks);
        let made = ActionProposed {
            id: one.id,
            action: one.action,
            changes: one.changes,
            state: one.state,
            at: one.at,
            request: None,
            program_said: None,
        };
        self.change(by, call, Tool::ProposeAction, |_| Ok(made))
            .await
    }

    async fn write_design(&self, _: &Worker, design: WriteDesign) -> Reply<DesignKept> {
        self.note(format!("write_design {}", design.after));
        Ok(DesignKept {
            revision: design.after + 1,
            newest: design.after + 1,
        })
    }

    async fn create_artifact(
        &self,
        _: &Worker,
        _: &str,
        wanted: CreateArtifact,
    ) -> Reply<CreateAnswer> {
        self.note(format!("create_artifact {}", wanted.why));
        Ok(CreateAnswer {
            task: "t-1".into(),
            state: "waits".into(),
            why: None,
            artifact: None,
            link: None,
        })
    }

    async fn wait_for(&self, by: &Worker, call: &str, wait: WaitFor) -> Reply<Waits> {
        let work = |kept: &mut Kept| {
            let Saved {
                commit, left_out, ..
            } = self.save(kept, &wait.note, &wait.handled);
            Ok(Waits { commit, left_out })
        };
        self.change(by, call, Tool::WaitFor, work).await
    }

    async fn assess_review(&self, _: &Worker, answer: AssessReview) -> Reply<ReviewAssessed> {
        let count = answer.assessments.len() as i64;
        self.note(format!("assess_review {count}"));
        Ok(ReviewAssessed { count })
    }

    async fn answer_logs(&self, _: &Worker, answer: AnswerLogs) -> Reply<LogsAnswered> {
        self.note(format!("answer_logs {}", answer.words));
        Ok(LogsAnswered { says: answer.says })
    }

    async fn finish(&self, by: &Worker, call: &str, finish: Finish) -> Reply<Saved> {
        self.change(by, call, Tool::Finish, |kept| {
            Ok(self.save(kept, &finish.note, &finish.handled))
        })
        .await
    }
}

fn role_of(token_hash: &str) -> Option<Role> {
    let roles = [(WORKER, Role::Worker), (LEAD, Role::Lead)];
    let mut roles = roles.into_iter();
    roles.find_map(|(token, role)| (hash(token) == token_hash).then_some(role))
}

/// A running Host. It stops when this is dropped, with every connection it had.
fn outside() -> ArtifactToRead {
    let one = samples::artifact_summary(ArtifactState::Known);
    ArtifactToRead {
        artifact: one.id,
        kind: one.kind,
        reading: one.reading,
        state: one.state,
        read_at: one.read_at,
        facts: vec![],
        contains: vec![],
        linked: vec![],
        events: vec![],
        actions: vec![],
        earlier: vec![],
        said_by_others: SaidByOthers {
            title: one.title,
            link: one.link,
            version: "9c1d".into(),
            why: None,
            fields: vec![],
            entries: vec![],
            entries_left_out: 0,
            older_were_not_read: false,
        },
    }
}

pub struct Running {
    pub port: u16,
    pub desk: Arc<Desk>,
    pub door: Arc<Door>,
    pub feed: Arc<Feed>,
    stop: Option<oneshot::Sender<()>>,
    stopped: mpsc::Receiver<bool>,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Running {
    pub fn start(limits: Limits) -> Self {
        Self::start_at(0, limits, Path::new("/nowhere"), Arc::default())
    }

    /// In a runtime of its own, so that stopping it is as sudden as a crash.
    pub fn start_at(port: u16, limits: Limits, web: &Path, desk: Arc<Desk>) -> Self {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let web = web.to_path_buf();
        let (tell, started) = mpsc::channel();
        let (stop, stopping) = oneshot::channel::<()>();
        let (done, stopped) = mpsc::channel();
        let behind = desk.clone();
        runtime.spawn(async move {
            let settings = || Settings {
                port,
                owner: "Drew".into(),
                files: Files::read(&web).unwrap(),
                limits: limits.clone(),
                key: behind.key.clone(),
                demo: behind.demo,
            };
            // A Host that was just stopped may hold its port a moment longer.
            let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
            let host = loop {
                match Host::bind(settings(), behind.clone()).await {
                    Ok(host) => break host,
                    Err(error) => assert!(tokio::time::Instant::now() < deadline, "{error}"),
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            };
            tell.send((host.port(), host.door(), host.feed())).unwrap();
            let told = async {
                if stopping.await.is_err() {
                    std::future::pending().await
                }
            };
            let _ = done.send(host.run(told).await);
        });
        let (port, door, feed) = started.recv().unwrap();
        Self {
            port,
            desk,
            door,
            feed,
            stop: Some(stop),
            stopped,
            runtime: Some(runtime),
        }
    }

    /// Asks it to stop as Ctrl-C does.
    pub fn tell_to_stop(&mut self) {
        self.stop.take().unwrap().send(()).unwrap();
    }

    /// Whether everything in progress was finished when it stopped.
    pub fn stopped(&self) -> bool {
        self.stopped.recv_timeout(Duration::from_secs(20)).unwrap()
    }

    pub fn run_file(&self, token: &str) -> RunFile {
        RunFile::new(self.port, token.into(), &self.desk.key)
    }

    /// What a browser on Orchard's own page sends with a change.
    pub fn page(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Host", own_name(self.port)),
            ("Origin", format!("http://{}", own_name(self.port))),
            ("Sec-Fetch-Site", "same-origin".into()),
            ("Content-Type", "application/json".into()),
            (PAGE_KEY, String::new()),
        ]
    }

    /// Where a worker's bridge finds it.
    pub fn address(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    pub async fn ask(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, String)],
        body: &str,
    ) -> Answer {
        let request = written(method, path, headers, body);
        let mut stream = self.connect().await;
        // The Host may refuse and close before it read everything.
        let _ = stream.write_all(request.as_bytes()).await;
        read_answer(&mut stream).await
    }

    pub async fn connect(&self) -> TcpStream {
        TcpStream::connect(("127.0.0.1", self.port)).await.unwrap()
    }

    /// Sign in as a browser would.
    pub async fn sign_in(&self) -> Owner {
        let code = self.door.new_code();
        let answer = self.try_code(&code).await;
        assert_eq!(answer.status, 200, "{}", answer.body);
        Owner::of(&answer)
    }

    pub async fn try_code(&self, code: &str) -> Answer {
        let body = format!("{{\"code\":\"{code}\"}}");
        self.ask("POST", "/api/session", &self.page(), &body).await
    }

    /// The page's headers with the owner's session.
    pub fn signed(&self, owner: &Owner) -> Vec<(&'static str, String)> {
        let mut headers = self.page();
        headers.push(("Cookie", owner.cookie.clone()));
        with(&headers, PAGE_KEY, &owner.page_key)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// A whole request, as it goes over the connection.
pub fn written(method: &str, path: &str, headers: &[(&str, String)], body: &str) -> String {
    let mut request = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        request += &format!("{name}: {value}\r\n");
    }
    request + &format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// What the page keeps, beside the cookie. Empty while nobody is signed in.
pub const PAGE_KEY: &str = "X-Orchard-Page-Key";

/// The two halves of a session.
pub struct Owner {
    pub cookie: String,
    pub page_key: String,
}

impl Owner {
    /// Whom the answer to a code let in.
    pub fn of(answer: &Answer) -> Self {
        let cookie = answer.header("set-cookie").unwrap();
        Self {
            cookie: cookie.split(';').next().unwrap().into(),
            page_key: answer.json()["pageKey"].as_str().unwrap().into(),
        }
    }
}

/// The same headers with one replaced, or left out if the value is empty.
pub fn with(
    headers: &[(&'static str, String)],
    name: &'static str,
    value: &str,
) -> Vec<(&'static str, String)> {
    let mut headers = headers.to_vec();
    headers.retain(|(other, _)| *other != name);
    if !value.is_empty() {
        headers.push((name, value.into()));
    }
    headers
}

#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub head: String,
    pub body: String,
}

impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut lines = self.head.lines().filter_map(|line| line.split_once(": "));
        lines
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }

    /// The word of a refusal in the contract's shape.
    pub fn refusal(&self) -> String {
        let body = self.json();
        assert!(
            body["message"].as_str().is_some_and(|m| !m.is_empty()),
            "{body}"
        );
        assert_eq!(body.as_object().unwrap().len(), 2, "{body}");
        body["error"].as_str().unwrap().into()
    }
}

/// Reads until the Host closes the connection.
pub async fn read_answer(stream: &mut TcpStream) -> Answer {
    let mut bytes = vec![];
    let read = timeout(Duration::from_secs(20), stream.read_to_end(&mut bytes)).await;
    let _ = read.expect("the Host neither answered nor closed");
    let text = String::from_utf8(bytes).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok());
    Answer {
        status: status.unwrap_or(0),
        head: head.into(),
        body: body.into(),
    }
}

/// What the store does in one transaction.
fn still_holds(same: bool) -> Reply<()> {
    if same {
        return Ok(());
    }
    Err(Refusal::new(Problem::Outdated, "This has changed."))
}
