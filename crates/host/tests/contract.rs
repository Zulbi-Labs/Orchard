// Guards tap: the page shows what the Host really sent, and the Host reads what a tap says
// Runs with: rights
// In Orchard: yes
//! The types written for the page describe the JSON that the Host really sends and reads.
//!
//! `web/src/api/fixtures/host` has one file of samples for each type the Host sends, and the
//! page's type check reads them. This makes sure that they are what the Host sends now, and
//! compares the field names. After a change of the contract, write the samples with
//! `ORCHARD_WRITE_SAMPLES=1 cargo test -p orchard-host --test contract`.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::PathBuf,
    process::Command,
};

use orchard_host::types::*;
use samples::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

#[path = "../../../journeys/host/samples.rs"]
mod samples;

/// Samples of every type the Host sends, each with and without its optional fields.
fn samples() -> BTreeMap<&'static str, Vec<Value>> {
    let mut samples = BTreeMap::new();
    let mut add = |name, values: Vec<Value>| assert!(samples.insert(name, values).is_none());
    add(
        "AccessResult",
        vec![json(&AccessResult {
            skipped: vec!["link-1".into()],
        })],
    );
    add(
        "Session",
        vec![
            json(&Session {
                signed_in: false,
                owner: None,
                page_key: None,
                demo: None,
                began: None,
                left: None,
            }),
            json(&Session {
                signed_in: false,
                owner: None,
                page_key: None,
                demo: Some(true),
                began: Some(1_798_502_400_000),
                left: Some(true),
            }),
            json(&Session {
                signed_in: true,
                owner: Some(s("Drew")),
                page_key: Some(s("c")),
                demo: Some(true),
                began: Some(1_798_502_400_001),
                left: None,
            }),
        ],
    );
    let leads = all(LeadStatus::ALL, |status| project(Some(lead(status))));
    add(
        "Folders",
        vec![
            json(&samples::folders(None)),
            json(&samples::folders(Some("/"))),
        ],
    );
    let free = NewFolder {
        path: s("/code/bells"),
    };
    add("NewFolder", vec![json(&free)]);
    let begun = [None, Some(s("i-1"))].map(|initiative_id| Begun {
        project_id: s("project-1"),
        initiative_id,
    });
    add("Begun", begun.iter().map(json).collect());
    add(
        "Repository",
        [None, Some("next")]
            .map(|branch| json(&samples::repository(branch)))
            .into(),
    );
    add(
        "Project",
        [vec![project(None)], leads]
            .concat()
            .iter()
            .map(json)
            .collect(),
    );
    add("Lead", all(LeadStatus::ALL, |status| json(&lead(status))));
    add(
        "CheckCommand",
        vec![json(&project(None).checks[0]), json(&with_loopback())],
    );
    let silent = HowToTry {
        note: None,
        ..how_to_try()
    };
    add("HowToTry", vec![json(&how_to_try()), json(&silent)]);
    let looks = all(ProjectIcon::ALL, |icon| json(&samples::identity(icon)));
    add("ProjectIdentity", looks);
    let nothing_set = WhoAccepts {
        settings: vec![],
        lead_acts: false,
        only_by_tap: None,
    };
    let reasons = all(OnlyByTap::ALL, |why| json(&who_accepts(why)));
    add("WhoAccepts", [vec![json(&nothing_set)], reasons].concat());
    let settings = SinceSet::ALL.iter();
    let settings = settings.map(|since| json(&accept_setting(*since)));
    add("AcceptSetting", settings.collect());
    let previews = all(PreviewState::ALL, |state| json(&preview(state)));
    add("Preview", previews);
    add("OlderChecks", vec![json(&older_checks())]);
    add("RunningCheck", vec![json(&running_check())]);
    let unread = Upstream {
        opens: None,
        read_at: None,
        problem: None,
        problem_since: None,
        ..upstream()
    };
    add("Upstream", vec![json(&upstream()), json(&unread)]);
    add("Downloads", vec![json(&downloads())]);
    let unknown = Incoming {
        author: None,
        copy: None,
        earlier: None,
        ..incoming()
    };
    let alone = Review {
        author: None,
        copy: None,
        follows: None,
        ..review()
    };
    add("EarlierReview", vec![json(&incoming().earlier)]);
    add("Review", vec![json(&review()), json(&alone)]);
    add("Incoming", vec![json(&incoming()), json(&unknown)]);
    add("Trial", all(CheckState::ALL, |state| json(&trial(state))));
    let mut lines = vec![summary()];
    lines.extend(summaries());
    add("TaskSummary", lines.iter().map(json).collect());
    let behind = Behind {
        says: vec!["Quiet hours uses the menu flag.".into()],
        shown: Some("flag-1".into()),
    };
    add(
        "Behind",
        vec![
            json(&behind),
            json(&Behind {
                shown: None,
                ..behind.clone()
            }),
        ],
    );
    let mut full = Task {
        behind: Some(behind),
        limits: Some(action_comparison()),
        workflow_version: Some("All projects · Version 1".into()),
        summary: summaries().remove(0),
        plan: full_plan(),
        ..full_task()
    };
    full.change.after_approval = full.change.after_ending.clone();
    add(
        "Task",
        vec![json(&task(design(), vec![], vec![])), json(&full)],
    );
    add(
        "AcceptanceAction",
        vec![json(&acceptance_effect().fact.then[0])],
    );
    add("AcceptanceFact", vec![json(&acceptance_effect().fact)]);
    add(
        "AcceptanceEffect",
        vec![
            json(&acceptance_effect()),
            json(&AcceptanceEffect {
                rules: None,
                ..acceptance_effect()
            }),
        ],
    );
    add(
        "AfterAcceptance",
        vec![
            json(&full.change.after_acceptance),
            json(&full.change.after_ending),
        ],
    );
    add("LeftOut", vec![json(&full.change.left_out)]);
    let first = TaskChange {
        facts: ChangeFacts {
            after_approval: full.change.after_approval.clone(),
            ..ChangeFacts::default()
        },
        stands_on: None,
        out: None,
        ..task_change(ChangeState::Waits)
    };
    let others = all(ChangeState::ALL, |state| json(&task_change(state)));
    add("TaskChange", [vec![json(&first)], others].concat());
    let readable = NamedChanges {
        if_starts: None,
        wrong: None,
        ..named_changes()
    };
    add(
        "NamedChanges",
        vec![json(&named_changes()), json(&readable)],
    );
    let new = NamedChange {
        id: None,
        stands_on: None,
        anew: None,
        accepted_steps: None,
        merged: None,
        ..named_change()
    };
    add("NamedChange", vec![json(&named_change()), json(&new)]);
    let free = NeedsPerson {
        here: None,
        above: None,
        ..needs_person(KeptAction::Start)
    };
    let mut kept = vec![json(&free)];
    kept.extend(all(KeptAction::ALL, |one| json(&needs_person(one))));
    add("NeedsPerson", kept);
    add(
        "KeptForPerson",
        all(KeptAt::ALL, |level| json(&kept_for_person(level))),
    );
    let again = WouldGoOn {
        id: "t-1".into(),
        about: "review".into(),
        asks_again: Some(true),
        says: "Needs your approval again.".into(),
        ..would_go_on()
    };
    add("WouldGoOn", vec![json(&would_go_on()), json(&again)]);
    let parts = all(OptionalPart::ALL, |part| {
        json(&Optional {
            review_group: (part == OptionalPart::Step).then(|| "Review".into()),
            part,
            advice: None,
            fixed: None,
            ..optional()
        })
    });
    add("Optional", [vec![json(&optional())], parts].concat());
    add("OptionalAdvice", vec![json(&optional_advice())]);
    let begun = Designing {
        accepted: None,
        design: None,
        versions: vec![],
        review_again: None,
        needs_review: None,
        ..designing()
    };
    add("Designing", vec![json(&designing()), json(&begun)]);
    let mut versions = designing().versions;
    versions[0].review = None;
    add("DesignVersion", versions.iter().map(json).collect());
    let review = design_review();
    add("DesignReview", vec![json(&review)]);
    add("DesignFinding", review.findings.iter().map(json).collect());
    let answers = review.findings.iter().filter_map(|one| one.answer.as_ref());
    add("FindingAnswer", answers.map(json).collect());
    let looked = change_review();
    let nobody = ChangeReview {
        reviewer_ids: None,
        complete: None,
        round: None,
        made_by: None,
        ..change_review()
    };
    add("ChangeReview", vec![json(&looked), json(&nobody)]);
    add("ChangeFinding", looked.findings.iter().map(json).collect());
    let answers = looked.findings.iter().filter_map(|one| one.answer.as_ref());
    add("ChangeAnswer", answers.map(json).collect());
    let chosen = looked.findings.iter().filter_map(|one| one.chosen.as_ref());
    add("FindingChosen", chosen.map(json).collect());
    let alone = OffStep {
        shares_agent: None,
        part_of: None,
        change_id: None,
        ..off_step()
    };
    add("OffStep", vec![json(&off_step()), json(&alone)]);
    let quiet = Rollout {
        place_warning: None,
        place_read_at: None,
        share: None,
        was: None,
        since: None,
        next_at: None,
        asks: None,
        not_enough: None,
        end: None,
        kept: None,
        logs: None,
        ..rollout(RolloutState::Waits)
    };
    let states = all(RolloutState::ALL, |state| json(&rollout(state)));
    add("Rollout", [vec![json(&quiet)], states].concat());
    let enough = RolloutPlan {
        shown: None,
        before: None,
        not_enough: None,
        again: None,
        logs: None,
        ..rollout_plan()
    };
    add("RolloutPlan", vec![json(&rollout_plan()), json(&enough)]);
    let readable = RolloutPlans {
        wrong: None,
        ..rollout_plans()
    };
    add(
        "RolloutPlans",
        vec![json(&rollout_plans()), json(&readable)],
    );
    let mut steps = vec![json(&rollout_step(None))];
    steps.extend(all(StepIs::ALL, |is| json(&rollout_step(Some(is)))));
    add("RolloutStep", steps);
    let not_measured = RolloutNumber {
        is: None,
        value: None,
        ..rollout_number(NumberIs::Unknown)
    };
    let numbers = all(NumberIs::ALL, |is| json(&rollout_number(is)));
    add(
        "RolloutNumber",
        [vec![json(&not_measured)], numbers].concat(),
    );
    let plain = RolloutMove {
        why: None,
        ..rollout_move()
    };
    add("RolloutMove", vec![json(&rollout_move()), json(&plain)]);
    let only_there = RolloutAsks {
        yes: None,
        ..rollout_asks()
    };
    add(
        "RolloutAsks",
        vec![json(&rollout_asks()), json(&only_there)],
    );
    let end_waits = FlagEnd {
        until: None,
        at: None,
        tells: None,
        reads: None,
        names: None,
        delete: None,
        ..flag_end(StepIs::Now, PlaceIs::Unknown)
    };
    let end_steps = all(StepIs::ALL, |is| json(&flag_end(is, PlaceIs::Runs)));
    add("FlagEnd", [vec![json(&end_waits)], end_steps].concat());
    let end_places = all(PlaceIs::ALL, |is| {
        json(&flag_end(StepIs::Now, is).places.remove(0))
    });
    add("EndPlace", end_places);
    let deletes = flag_end(StepIs::Now, PlaceIs::Runs).delete.unwrap();
    let harmless = DeleteFlag {
        risk: None,
        ..flag_end(StepIs::Now, PlaceIs::Runs).delete.unwrap()
    };
    add("DeleteFlag", vec![json(&deletes), json(&harmless)]);
    add("PlanLogs", vec![json(&plan_logs())]);
    let can = LogAgent {
        why_not: None,
        ..log_agent()
    };
    add("LogAgent", vec![json(&log_agent()), json(&can)]);
    let as_usual = RolloutLogs {
        sign_in_notice: Some("The sign-in changed.".into()),
        asks: None,
        ..rollout_logs()
    };
    add("RolloutLogs", vec![json(&rollout_logs()), json(&as_usual)]);
    let wordless = LogReading {
        words: None,
        ..log_reading(LogsWere::Reads)
    };
    let said = all(LogsWere::ALL, |says| json(&log_reading(says)));
    add("LogReading", [vec![json(&wordless)], said].concat());
    let starts = full.starts_itself.unwrap();
    let planned = starts.agents.as_ref().unwrap()[0].clone();
    add(
        "PlannedAgent",
        vec![
            json(&planned),
            json(&PlannedAgent {
                same: None,
                asks: None,
                ..planned
            }),
        ],
    );
    let over = StartsItself {
        upcoming: None,
        agents: None,
        holds: false,
        says: s("It does not start by itself any more, because its brief changed."),
        stuck: None,
        asks: None,
        ..full_task().starts_itself.unwrap()
    };
    add("StartsItself", vec![json(&over), json(&starts)]);
    let on = full_phase().goes_on.unwrap();
    let on_time = GoesOn {
        stuck: None,
        ..full_phase().goes_on.unwrap()
    };
    add("GoesOn", vec![json(&on), json(&on_time)]);
    let tried = full_phase().tries.unwrap();
    let first = Tries {
        now: None,
        next: None,
        ..full_phase().tries.unwrap()
    };
    let at_work = Try {
        to: None,
        summary: None,
        ..tried.all[0].clone()
    };
    let bare = AfterLimit {
        asks: None,
        ..samples::after_limit(NextAtLimit::Taps)
    };
    let mut after = all(NextAtLimit::ALL, |next| json(&samples::after_limit(next)));
    after.push(json(&bare));
    add("AfterLimit", after);
    let mut choices = all(LimitStep::ALL, |step| {
        json(&samples::limit_choice(Some(step), true))
    });
    let over = LimitChoice {
        asks: None,
        ..samples::limit_choice(Some(LimitStep::Reset), false)
    };
    choices.extend([json(&over), json(&samples::limit_choice(None, false))]);
    add("LimitChoice", choices);
    let keeps = [true, false].map(|can| json(&samples::keeps_rest(can)));
    add("KeepsRest", keeps.into());
    add("Tries", vec![json(&tried), json(&first)]);
    add("Try", vec![json(&tried.all[0]), json(&at_work)]);
    add("FailedCheck", vec![json(&tried.all[0].failed[0])]);
    let next = all(TryStep::ALL, |is| {
        json(&NextTry {
            is,
            ..tried.next.clone().unwrap()
        })
    });
    add("NextTry", next);
    let agent = |asks| Agent {
        account_id: s("codex"),
        asks,
    };
    add(
        "Agent",
        vec![json(&agent(None)), json(&agent(Some(asks())))],
    );
    add("TaskPlan", vec![json(&plan()), json(&full_plan())]);
    add("Wait", waits().iter().map(json).collect());
    let could = could_wait();
    add("CannotWait", vec![json(&could.not[0])]);
    let merging = CouldWait {
        step: StepKind::Merging,
        phase: None,
        not: vec![],
    };
    add("CouldWait", vec![json(&could), json(&merging)]);
    add("Word", words().iter().map(json).collect());
    add(
        "DroppedTask",
        vec![json(&dropped(None)), json(&dropped(Some(s("No."))))],
    );
    add(
        "InitiativeSummary",
        all(InitiativeState::ALL, |state| json(&initiative_line(state))),
    );
    let confirmed = Initiative {
        summary: initiative_line(InitiativeState::Completed),
        ..initiative()
    };
    add("Initiative", vec![json(&initiative()), json(&confirmed)]);
    add("NewsLine", vec![json(&news())]);
    let talk = all(TalkState::ALL, |state| json(&lead_message(Some(state))));
    let said = all(TalkState::ALL, |state| json(&thread_message(Some(state))));
    add(
        "LeadMark",
        all(MarkKind::ALL, |what| json(&lead_mark(what))),
    );
    add("About", all(AboutKind::ALL, |kind| json(&about(kind))));
    add(
        "ThreadMessage",
        [vec![json(&thread_message(None))], said].concat(),
    );
    add(
        "Thread",
        all(LeadStatus::ALL, |status| json(&thread(status))),
    );
    add(
        "LeadMessage",
        [vec![json(&lead_message(None))], talk].concat(),
    );
    add("Design", vec![json(&design()), json(&full_design())]);
    add("Publication", vec![json(&full_design().publication)]);
    add("DesignRevision", vec![json(&revision())]);
    add("DesignEdit", vec![json(&full_design().edit)]);
    add("Phase", vec![json(&phase()), json(&full_phase())]);
    let runs = all(Ending::ALL, |ending| json(&ended(ending)));
    add("Run", [vec![json(&run())], runs].concat());
    let plain = json(&Asks::default());
    add("Asks", vec![json(&asks()), plain]);
    add("ChosenBefore", vec![json(&chosen_before())]);
    add("Save", vec![json(&full_phase().save)]);
    add("WithoutMerge", vec![json(&full_phase().starts_without)]);
    add("Check", checks().iter().map(json).collect());
    let shown = &full_phase().evidence[0];
    let said = Evidence {
        result_id: None,
        point: None,
        file: None,
        before: None,
        chart: None,
        ..shown.clone()
    };
    add("Evidence", vec![json(shown), json(&said)]);
    let files = all(EvidenceSort::ALL, |sort| json(&evidence_file(sort)));
    add("EvidenceFile", files);
    let mut charts = all(ChartKind::ALL, |kind| json(&Chart { kind, ..chart() }));
    charts.push(json(&Chart {
        before: None,
        ..chart()
    }));
    add("Chart", charts);
    add("ProposedToTry", vec![json(&proposed_to_try())]);
    let decided = all(ResultVerdict::ALL, |kind| json(&result(Some(kind))));
    let mut checking = result(None);
    checking.offer = None;
    checking.checks_first = Some(true);
    checking.gaps.clear();
    let mut accepted = result(Some(ResultVerdict::Accepted));
    accepted.gaps.clear();
    let decision = accepted.decision.as_mut().unwrap();
    decision.by = "orchard".into();
    decision.lead_said = None;
    decision.note = None;
    decision.setting = None;
    decision.by_checks = Some(ByChecks {
        tests: vec!["tests/ring.rs".into()],
    });
    add(
        "PhaseResult",
        [
            vec![json(&result(None)), json(&checking), json(&accepted)],
            decided,
        ]
        .concat(),
    );
    let deliveries = |state| {
        let why = (state == DeliveryState::Failed).then(|| "The folder is not there.".into());
        let failed = why.is_some();
        json(&Delivery {
            state,
            branch: "orchard/task-build".into(),
            why,
            other_name: failed.then(|| "orchard-task-build-r1".into()),
        })
    };
    add("Delivery", all(DeliveryState::ALL, deliveries));
    add("Message", full_phase().waiting.iter().map(json).collect());
    let mut requests = all(AnswerKind::ALL, answered);
    requests.push(request());
    requests.extend(all(HelpKind::ALL, |kind| HelpRequest { kind, ..request() }));
    requests.extend(all(HelpState::ALL, |state| HelpRequest {
        state,
        ..request()
    }));
    requests.extend(all(With::ALL, |with| HelpRequest { with, ..request() }));
    add("HelpRequest", requests.iter().map(json).collect());
    let mut items = all(Section::ALL, |section| {
        inbox_item(section, InboxKind::Start, false)
    });
    items.extend(all(InboxKind::ALL, |kind| {
        inbox_item(Section::NeedsYou, kind, true)
    }));
    add("InboxItem", items.iter().map(json).collect());
    let lists: Vec<_> = [None, Some(7)]
        .map(|message| ListWaits {
            project_id: s("project-1"),
            message,
        })
        .into();
    add("ListWaits", lists.iter().map(json).collect());
    let steps = [LogKind::Said, LogKind::Ran, LogKind::Edited].map(latest_step);
    add("LatestStep", steps.iter().map(json).collect());
    let mut waiting = all(LineOf::ALL, |of| inbox_line(of, false));
    waiting.push(inbox_line(LineOf::List, true));
    add("InboxLine", waiting.iter().map(json).collect());
    let by = all(PriorityFrom::ALL, ranked);
    add("Ranked", by.iter().map(json).collect());
    add(
        "Inbox",
        vec![
            json(&empty_inbox()),
            json(&Inbox {
                sorted: Sorted::Priority,
                lines: waiting,
                items,
                asks: vec!["i-1".into()],
                left_runs: 1,
                kinds: vec!["example/switch-file".into()],
                leads: vec!["project-1".into()],
                proposals: lists.clone(),
                threads: vec!["h1".into()],
                drafts: vec![7],
                paused: vec![waits_there()],
                earlier: Some(vec![EarlierPublication {
                    link_id: "link-1".into(),
                    artifact_id: "a-1".into(),
                    task_id: "t-1".into(),
                    task: "New menu".into(),
                    title: "Menu changes".into(),
                    comment: true,
                    change: false,
                    shown: "old".into(),
                }]),
            }),
        ],
    );
    let sending = |onto| SendingThen {
        shown: SendingShown {
            id: "s-1".into(),
            tries: 1,
        },
        task_id: "t-1".into(),
        title: "New menu".into(),
        branch: "menu".into(),
        repository: "cafe/shop".into(),
        onto,
    };
    let mut resumes = pausing();
    add(
        "StoppedRepair",
        resumes
            .stopped_repairs
            .take()
            .unwrap()
            .iter()
            .map(json)
            .collect(),
    );
    resumes.sendings = Some(vec![sending(None)]);
    resumes.actions = Some(vec![WouldGoOn {
        asks_again: None,
        id: "line-1".into(),
        about: "result-1".into(),
        task_id: "t-1".into(),
        title: "New menu".into(),
        says: "Orchard can open a pull request from menu in cafe/shop.".into(),
    }]);
    add(
        "SendingThen",
        vec![json(&sending(None)), json(&sending(Some(3)))],
    );
    add("Pausing", vec![json(&pausing()), json(&resumes)]);
    add("Allowing", vec![json(&allowing())]);
    add("Archiving", vec![json(&archiving())]);
    add("OpenRequest", vec![json(&archiving().pull_requests[0])]);
    add("TaskTitle", vec![json(&archiving().waited_for_by[0])]);
    add("UnfinishedRequest", vec![json(&archiving().half_sent[0])]);
    let mut unknown = archiving().flags.remove(0);
    unknown.share = None;
    add(
        "WatchedFlag",
        vec![json(&archiving().flags[0]), json(&unknown)],
    );
    let blocked = ArchiveBlocked {
        half_sent: archiving().half_sent,
        flags: archiving().flags,
    };
    add("ArchiveBlocked", vec![json(&blocked)]);
    add("ArchivedProject", vec![json(&archived_project())]);
    let asked = Storage {
        is_measuring: true,
        disk: None,
        measured: None,
        cleared: None,
        ..storage()
    };
    let failed = Storage {
        is_measuring: false,
        could_not_measure: true,
        ..asked.clone()
    };
    let one = |is| json(&clearable(is));
    let now = storage();
    add("DiskNow", vec![json(&now.disk)]);
    add("Measured", vec![json(&now.measured)]);
    add(
        "StorageUse",
        all(StorageOf::ALL, |is| json(&StorageUse { is, bytes: 0 })),
    );
    add("Clearable", all(Clears::ALL, one));
    add("Cleared", vec![json(&now.cleared)]);
    add("Storage", vec![json(&asked), json(&failed), json(&now)]);
    add("Paused", vec![json(&paused())]);
    add("WaitsThere", vec![json(&waits_there())]);
    let mut running = pausing().running;
    running.push(thread_runs_now());
    add("RunsNow", running.iter().map(json).collect());
    add("StartsThen", pausing().starts.iter().map(json).collect());
    add("GoesOnThen", pausing().goes_on.iter().map(json).collect());
    add(
        "Proposal",
        all(ProposalState::ALL, |state| json(&proposal(state))),
    );
    add(
        "ListFor",
        vec![json(&proposal(ProposalState::Open).message)],
    );
    let lines = [proposal_line(false), proposal_line(true)];
    add("ProposalLine", lines.iter().map(json).collect());
    let waits = [
        proposal_wait(Some(s("t-1")), None),
        proposal_wait(None, Some(s("format"))),
    ];
    add("ProposalWait", waits.iter().map(json).collect());
    let short = ProposalDraft {
        design: None,
        earlier: true,
        ..proposal_draft()
    };
    add("ProposalDraft", vec![json(&proposal_draft()), json(&short)]);
    let suggested = proposal_line(true).starts.unwrap();
    add(
        "SuggestedModel",
        vec![
            json(&suggested_model()),
            json(&SuggestedModel {
                account_id: Some("a".into()),
                ..suggested_model()
            }),
        ],
    );
    let usual = ProposalStarts {
        agents: None,
        suggested_models: None,
        phases: suggested.phases.clone(),
        account_id: None,
    };
    add("ProposalStarts", vec![json(&suggested), json(&usual)]);
    let workflows = [true, false].map(|full| json(&proposal_line(full).workflow));
    add("ProposalWorkflow", workflows.into());
    let decision = proposal(ProposalState::Accepted).decision;
    add("ProposalDecision", vec![json(&decision)]);
    let mut accounts = all(AccountKind::ALL, |k| {
        account(k, Budget::Left, Starts::Ask, true)
    });
    let codex = AccountKind::Codex;
    accounts.extend(all(Budget::ALL, |b| {
        account(codex, b, Starts::Balanced, false)
    }));
    accounts.extend(all(Billed::ALL, |billed| Account {
        billed,
        ..account(codex, Budget::Left, Starts::Ask, false)
    }));
    accounts.push(Account {
        asking: Some(true),
        limit: None,
        why: Some("Orchard is still asking this tool whether it is ready.".into()),
        ..account(codex, Budget::Left, Starts::Ask, false)
    });
    accounts.push(Account {
        needs_restart: Some(true),
        limit: None,
        why: Some("Codex was not found.".into()),
        ..account(codex, Budget::Left, Starts::Ask, false)
    });
    accounts.push(Account {
        id: s("claude"),
        name: s("Claude Code"),
        command_warning: Some(s("this version")),
        limit: None,
        why: Some(s(
            "Claude Code can't run commands on this computer. Choose another tool.",
        )),
        ..account(AccountKind::Claude, Budget::Left, Starts::Ask, false)
    });
    accounts[0].waiting_at_limit = Some(vec![limit_wait()]);
    add("Account", accounts.iter().map(json).collect());
    add("ToolAnswer", vec![json(&tool_answer())]);
    let unknown = Models {
        models: vec![],
        why: Some("Codex does not say which models it has.".into()),
    };
    add("Models", vec![json(&models()), json(&unknown)]);
    add(
        "StepPlan",
        vec![
            json(&step_plan()),
            json(&StepPlan {
                asks: None,
                missing: None,
                needs_full_name: None,
                blocked: None,
                ..step_plan()
            }),
        ],
    );
    let returning = ApprovalPlan {
        returning: Some(vec!["t-1-2".into()]),
        effects: Some(vec![acceptance_effect()]),
        ..approval_plan()
    };
    add(
        "ApprovalPlan",
        vec![
            json(&approval_plan()),
            json(&returning),
            json(&ApprovalPlan {
                busy: Some(true),
                ..approval_plan()
            }),
        ],
    );
    add("ApprovalCopy", vec![json(&approval_plan().copies[0])]);
    add("OfferedModel", vec![json(&model()), json(&only_a_name())]);
    add("Favorite", vec![json(&favorite())]);
    let unread = WhatIsLeft {
        limits: vec![],
        more: false,
        why: Some("Orchard could not read from Codex what is left.".into()),
        ..what_is_left()
    };
    let not_asked = WhatIsLeft {
        read_at: None,
        ..unread.clone()
    };
    let being_read = WhatIsLeft {
        reading: true,
        why: None,
        ..not_asked.clone()
    };
    let read = [what_is_left(), unread, not_asked, being_read];
    add("WhatIsLeft", read.iter().map(json).collect());
    let alone = LeftOf {
        of: None,
        pace: Some(Pace {
            is: PaceIs::Under,
            even: 5,
            runs_out: None,
        }),
        ..what_is_left().limits[0].clone()
    };
    let resets = what_is_left().limits[1].clone();
    let unknown = LeftOf {
        key: None,
        of: None,
        name: None,
        used: None,
        total: None,
        unit: None,
        left: None,
        used_up: None,
        resets: None,
        pace: None,
    };
    add("LeftOf", vec![json(&alone), json(&resets), json(&unknown)]);
    let reserve = LimitWait {
        model: None,
        until: None,
        why: Some("5% left, you keep 10%".into()),
        ..limit_wait()
    };
    add("LimitWait", vec![json(&limit_wait()), json(&reserve)]);
    let over = what_is_left().limits[0].pace.clone();
    add("Pace", vec![json(&alone.pace), json(&over)]);
    add("KeptAnswer", vec![json(&kept_answer())]);
    let bare = LeftRun {
        plugin: None,
        notes: None,
        ..left_run()
    };
    add("LeftRun", vec![json(&left_run()), json(&bare)]);
    add(
        "Pack",
        all(PackFrom::ALL, |from| json(&Pack { from, ..pack() })),
    );
    let mut plain = pack().workflows.remove(0);
    (plain.optional, plain.brief_template) = (None, None);
    add("Workflow", vec![json(&pack().workflows[0]), json(&plain)]);
    add("SkillText", vec![json(&skill_text())]);
    add("Bundles", vec![json(&bundles())]);
    add(
        "WorkflowCopy",
        vec![
            json(&workflow_copy()),
            json(&WorkflowCopy {
                target: Some("p".into()),
                blocked: None,
                ..workflow_copy()
            }),
        ],
    );
    add("WorkflowUse", vec![json(&workflow_use())]);
    add("Refused", bundles().refused.iter().map(json).collect());
    let unused = Reader {
        last_used_at: None,
        cut_off: true,
        ..reader()
    };
    add("Reader", vec![json(&reader()), json(&unused)]);
    let short = Draft {
        design: None,
        ..draft()
    };
    let given = Draft {
        goes_at: None,
        given_to: Some(s("project-1")),
        ..draft()
    };
    add("Draft", vec![json(&draft()), json(&short), json(&given)]);
    add("Mentions", vec![json(&draft().mentions)]);
    add("Bundle", vec![json(&bundle())]);
    add(
        "BundlePart",
        all(PartKind::ALL, |part| {
            json(&BundlePart {
                part,
                ..bundle().later[0].clone()
            })
        }),
    );
    add("Feedback", vec![json(&feedback()), json(&lead_feedback())]);
    add("LogLine", all(LogKind::ALL, |kind| json(&log_line(kind))));
    let does = all(AgentDoes::ALL, |does| {
        agent_step(does, AgentStepState::Done)
    });
    let states = all(AgentStepState::ALL, |state| {
        agent_step(AgentDoes::Plan, state)
    });
    let steps = [does, states].concat();
    add("AgentStep", steps.iter().map(json).collect());
    let parts = |of: fn(&AgentStep) -> Vec<Value>| steps.iter().flat_map(of).collect();
    let edits =
        |step: &AgentStep| -> Vec<Value> { step.edits.iter().flatten().map(json).collect() };
    add("AgentEdit", parts(edits));
    let todos = |step: &AgentStep| -> Vec<Value> { step.plan.iter().flatten().map(json).collect() };
    add("AgentTodo", parts(todos));
    add(
        "FileChange",
        vec![json(&file(None)), json(&file(Some(s("+x"))))],
    );
    let all_listed = Changes {
        more: vec![],
        ..changes()
    };
    let name = |becomes| ChangedName {
        becomes,
        ..changes().more.remove(0)
    };
    add(
        "ChangedName",
        vec![json(&name(None)), json(&name(Some(FileKind::Link)))],
    );
    add("Changes", vec![json(&changes()), json(&all_listed)]);
    add("WouldBring", vec![json(&would_bring())]);
    let fine = PullRequest {
        title_problem: None,
        text_does: None,
        programs_unsure: None,
        merged_unsure: None,
        conflicts: None,
        instead: None,
        stays: None,
        create: None,
        draft: None,
        wish: None,
        ..pull_request()
    };
    add(
        "SentPullRequest",
        all(SendingState::ALL, |state| json(&sent(state))),
    );
    add("ReviewText", vec![json(&review_text())]);
    add("ReviewPart", vec![json(&review_text().parts[0])]);
    add("PullRequest", vec![json(&pull_request()), json(&fine)]);
    add(
        "Refusal",
        [
            all(Problem::ALL, |error| json(&Refusal::new(error, "No."))),
            vec![json(&Refusal {
                archived_project: Some(s("tide")),
                archive_blocked: Some(blocked),
                ..Refusal::new(Problem::Blocked, "No.")
            })],
        ]
        .concat(),
    );
    for (name, values) in things_outside() {
        add(name, values);
    }
    add(
        "Changed",
        vec![json(&Changed {
            tasks: vec![s("t-1")],
            ..Changed::default()
        })],
    );
    samples
}

/// Artifact types and everything around them.
fn things_outside() -> Vec<(&'static str, Vec<Value>)> {
    let new_kind = Kind {
        service: Some(s("Example")),
        supports: Some(support()),
        rename: Some("Rename kind.json to artifact-type.json.".into()),
        icon: None,
        token: None,
        agreed_at: None,
        yes_at: None,
        why: None,
        copied_from: None,
        over: None,
        place: None,
        parts: None,
        ..kind()
    };
    let updated = kinds().attached.remove(0);
    let new_one = ArtifactSummary {
        access_denied: Some(false),
        review_files: Some(s("files")),
        review_counts: Some(ReviewCounts {
            failed: Some(1),
            passed: Some(12),
            ..ReviewCounts::default()
        }),
        icon: None,
        link: None,
        place: None,
        version: None,
        acts_as: None,
        read_at: None,
        why: None,
        why_since: None,
        ..artifact_summary(ArtifactState::New)
    };
    let summaries = all(ArtifactState::ALL, |state| json(&artifact_summary(state)));
    let bare = Artifact {
        review_entries: Some(vec![]),
        details: Some(s(r#"{"parts":{"votes":{"status":"unknown"}}}"#)),
        summary: new_one.clone(),
        data_links: None,
        panel: None,
        began_again_at: None,
        place_before: None,
        by_itself: None,
        after_draft: None,
        merge_offer: None,
        hold: None,
        ..artifact()
    };
    let field = ArtifactField {
        value: None,
        value_title: None,
        tone: None,
        ..artifact_field()
    };
    let step = ArtifactStep {
        shows: None,
        ..artifact_step()
    };
    let entry = ArtifactEntry {
        review_requested: Some(true),
        recipient: Some(s(r#"{"type":"team","id":"catalog"}"#)),
        about: Some(s("v1")),
        by: None,
        by_id: None,
        at: None,
        link: None,
        older_version: None,
        place: None,
        reply_to: None,
        ..artifact_entry()
    };
    let news = ArtifactNews {
        version: None,
        was: None,
        is: None,
        entry: None,
        action_id: None,
        request: None,
        ..artifact_news()
    };
    let link = ArtifactLink {
        access: Some(TaskAccess {
            shown: "link-1".into(),
            comment: Some(false),
            change: Some(true),
        }),
        lead: None,
        worker: None,
        confirm_ends_yes: Some(true),
        unlink_ends_yes: Some(true),
        phase_id: None,
        by_itself: None,
        made_by: None,
        ..artifact_link()
    };
    let wait = PhaseWait {
        ends_at: None,
        ended: None,
        needs_tap: None,
        ..phase_wait()
    };
    let action = ArtifactAction {
        acts_as: None,
        risk: None,
        task_id: None,
        why: None,
        decided_by: None,
        rule: None,
        decided_at: None,
        ended_at: None,
        says: None,
        made: None,
        again_of: None,
        request: None,
        same_as: None,
        ..artifact_action(ActionState::Asks)
    };
    let actions = all(ActionState::ALL, |state| json(&artifact_action(state)));
    let found_new = FoundArtifact {
        link: None,
        place: None,
        artifact_id: None,
        ..found_artifact()
    };
    let rule = ActionRule {
        save_again: Some(true),
        task_id: None,
        artifact_id: None,
        every_hours: None,
        when: None,
        again: None,
        rests: None,
        kept: None,
        ..action_rule()
    };
    let nobody_yet = MayCreate {
        now: None,
        why: None,
        ..may_create()
    };
    vec![
        ("Kinds", vec![json(&kinds())]),
        ("ArtifactDiff", vec![json(&artifact_diff())]),
        (
            "ReviewCounts",
            vec![
                json(&new_one.review_counts),
                json(&ReviewCounts {
                    stopped: Some(1),
                    waiting: Some(2),
                    running: Some(1),
                    opposed: Some(1),
                    approved: Some(2),
                    ..ReviewCounts::default()
                }),
            ],
        ),
        (
            "ArtifactSupport",
            vec![
                json(&support()),
                json(&ArtifactSupport {
                    form: None,
                    state: None,
                    again: None,
                    basis: None,
                    ..support()
                }),
            ],
        ),
        ("Kind", vec![json(&updated), json(&new_kind)]),
        ("OverrideLook", vec![json(&override_look())]),
        ("Found", vec![json(&found())]),
        ("RuleLook", vec![json(&rule_look())]),
        (
            "WouldAct",
            vec![
                json(&would_act()),
                json(&WouldAct {
                    ends_yes: Some(true),
                    ..would_act()
                }),
            ],
        ),
        (
            "FoundArtifact",
            vec![json(&found_artifact()), json(&found_new)],
        ),
        (
            "ArtifactSummary",
            [summaries, vec![json(&new_one)]].concat(),
        ),
        ("Artifact", vec![json(&artifact()), json(&bare)]),
        (
            "ChangeDecisions",
            vec![
                json(&change_decisions()),
                json(&ChangeDecisions {
                    shown: Some(s("this")),
                    ..change_decisions()
                }),
            ],
        ),
        (
            "ChangeDecision",
            change_decisions().rows.iter().map(json).collect(),
        ),
        (
            "MergeReview",
            vec![
                json(&merge_review()),
                json(&MergeReview {
                    hold: None,
                    shown: None,
                    ..merge_review()
                }),
            ],
        ),
        ("ArtifactField", vec![json(&artifact_field()), json(&field)]),
        ("ArtifactStep", vec![json(&artifact_step()), json(&step)]),
        ("ArtifactEntry", vec![json(&artifact_entry()), json(&entry)]),
        ("ArtifactNews", vec![json(&artifact_news()), json(&news)]),
        ("MadeBy", vec![json(&made_by())]),
        ("ArtifactLink", vec![json(&artifact_link()), json(&link)]),
        (
            "ReviewConversation",
            vec![
                json(&review_conversation()),
                json(&ReviewConversation {
                    answered: None,
                    assessment: None,
                    needs_owner: None,
                    place: None,
                    ..review_conversation()
                }),
            ],
        ),
        (
            "TaskArtifact",
            vec![
                json(&task_artifact()),
                json(&TaskArtifact {
                    conversations: None,
                    conversation_count: None,
                    conversations_unread: None,
                    proposal: None,
                    ..task_artifact()
                }),
            ],
        ),
        ("PhaseWait", vec![json(&phase_wait()), json(&wait)]),
        ("ArtifactAction", [actions, vec![json(&action)]].concat()),
        ("Rules", vec![json(&rules())]),
        ("MayCreate", vec![json(&may_create()), json(&nobody_yet)]),
        (
            "MayDraft",
            vec![json(&may_draft()), json(&MayDraft::default())],
        ),
        ("ActionRule", vec![json(&action_rule()), json(&rule)]),
    ]
}

fn json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap()
}

/// The Host has to take the body with all fields and with only the required ones.
fn reads<T: DeserializeOwned>(name: &str, full: &Value, required: &BTreeSet<String>) {
    let mut least = full.clone();
    least
        .as_object_mut()
        .unwrap()
        .retain(|key, _| required.contains(key));
    for body in [full, &least] {
        let read = serde_json::from_value::<T>(body.clone());
        read.unwrap_or_else(|error| panic!("{name} {body}: {error}"));
    }
    for key in required {
        let mut short = full.clone();
        short.as_object_mut().unwrap().remove(key);
        assert!(
            serde_json::from_value::<T>(short).is_err(),
            "{name} works without {key}"
        );
    }
}

/// The names of an interface's fields: all, and the required ones.
type Fields = (BTreeSet<String>, BTreeSet<String>);

#[path = "../src/types.rs"]
pub mod declarations;

#[test]
#[cfg_attr(
    on_a_mac_too,
    doc = "The generator takes its checkout lock with lockf on a Mac."
)]
fn the_page_uses_the_contract_of_the_host() {
    let web = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web");
    let generated = Command::new("node")
        .arg(web.join("scripts/contract.ts"))
        .status()
        .unwrap();
    assert!(generated.success(), "could not generate the page contract");
    let used = fs::read_to_string(web.join("src/api/generated.ts")).unwrap();
    assert!(
        used == declarations::page::typescript(),
        "web/src/api/generated.ts differs from the Host contract"
    );
}

/// Reads the types with fields in `generated.ts`, which has one field on each line.
fn interfaces() -> BTreeMap<String, Fields> {
    let text = declarations::page::typescript();
    assert!(text.contains(&format!(
        "export const LONGEST_FOR_LEAD = {};",
        orchard_store::LONGEST_FOR_LEAD
    )));
    let mut found: BTreeMap<String, Fields> = BTreeMap::new();
    let mut name = "";
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("export type ") {
            name = rest.strip_suffix(" = {").unwrap_or_default();
        } else if let Some((field, _)) = line.strip_prefix("  ").and_then(|l| l.split_once(':'))
            && field.starts_with(|c: char| c.is_ascii_lowercase())
        {
            let (all, required) = found.entry(name.into()).or_default();
            let optional = field.strip_suffix('?');
            all.insert(optional.unwrap_or(field).into());
            if optional.is_none() {
                required.insert(field.into());
            }
        }
    }
    found
}

/// Types without samples of their own. They occur inside the others, or are a body of one field.
const PARTS: &[&str] = &[
    "AcceptBy",
    "ActsThen",
    "AfterDraft",
    "Again",
    "Answered",
    "AskedNews",
    "AskedOnce",
    "AskedOutside",
    "ChangeFacts",
    "ChangeOut",
    "ChangePick",
    "ChangeThere",
    "ChangesMerged",
    "ChosenPerson",
    "Condition",
    "ConditionHere",
    "CreateChoice",
    "FixedInput",
    "InputLimit",
    "InputValue",
    "KeptHere",
    "KindAction",
    "KindChoice",
    "KindEntry",
    "KindEvent",
    "KindField",
    "KindFinds",
    "KindInput",
    "KindLater",
    "KindOverride",
    "KindParts",
    "KindPlace",
    "KindSetting",
    "KindUse",
    "AllowsDrafts",
    "ReviewRepair",
    "EarlierRepairResult",
    "MayCreateNow",
    "MergeHold",
    "MergeOffer",
    "MergeReviewStep",
    "NeededHere",
    "OverrideProblem",
    "OwnHold",
    "PanelAt",
    "RuleEverywhere",
    "EarlierPublication",
    "EarlierLink",
    "LinkChoice",
    "TaskAccess",
    "RuleHere",
    "TaskAtOnce",
    "WaitsOn",
    "Wanted",
    "Became",
    "CameFrom",
    "ByChecks",
    "RequestChecks",
    "CheckThen",
    "ClearThis",
    "CheckNews",
    "Fate",
    "Cannot",
    "Interrupted",
    "ReviewThen",
    "Preparing",
    "TheirFile",
    "Untouched",
    "VersionOf",
    "CompletionWarning",
    "Corrected",
    "Decided",
    "Finding",
    "FolderRead",
    "FoundTask",
    "FoundAt",
    "HandedTo",
    "HelpOption",
    "LeadOffer",
    "LeadShown",
    "Becomes",
    "NotPassed",
    "ReadAt",
    "Ran",
    "Reviewed",
    "Sends",
    "SendingShown",
    "StaysThere",
    "LeftBranch",
    "Model",
    "Original",
    "OneFolder",
    "OutsideClaim",
    "PhaseLine",
    "ReadChange",
    "ReadChangeOut",
    "ReadChanges",
    "RevisionLine",
    "RunningWorker",
    "TestIt",
    "SetAside",
    "SettingsShown",
    "Skill",
    "Hears",
    "Steered",
    "SuggestedAccept",
    "EditedStep",
    "WorkflowChange",
    "WorkflowPhase",
    "ActionRow",
    "ActionComparison",
    "RunOfTask",
    "SignIn",
    "Stop",
    "StopPreview",
    "StopTrial",
    "Take",
    "UpTo",
    "UpstreamAt",
    "UsageLimit",
    "LimitBackup",
    "AskAtLimit",
    "ThenAtLimit",
    "WaitLine",
    "WarnedTask",
    "Wish",
    "SaidNo",
    "RulesRest",
    "RuleWould",
    "WishToSend",
    "WithThread",
    "WishedIn",
    "WithDraft",
];

fn keys(value: &Value) -> BTreeSet<String> {
    value.as_object().unwrap().keys().cloned().collect()
}

#[test]
fn the_host_sends_what_the_client_expects() {
    let place = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/src/api/fixtures/host");
    let writes = env::var_os("ORCHARD_WRITE_SAMPLES").is_some();
    let mut files = BTreeSet::new();
    let interfaces = interfaces();
    let mut covered: BTreeSet<&str> = bodies().into_keys().collect();
    for (name, values) in samples() {
        let (all, required) = &interfaces[name];
        let seen: Vec<_> = values.iter().map(keys).collect();
        let always = seen.iter().skip(1).fold(seen[0].clone(), |a, b| &a & b);
        let ever: BTreeSet<_> = seen.iter().flatten().cloned().collect();
        assert_eq!(&ever, all, "{name}: all fields");
        assert_eq!(&always, required, "{name}: fields that are always there");
        assert!(
            !Value::from(values.clone()).to_string().contains("null"),
            "{name}"
        );
        let text = serde_json::to_string_pretty(&values).unwrap() + "\n";
        let file = format!("{name}.json");
        if writes {
            fs::write(place.join(&file), &text).unwrap();
        }
        let known = fs::read_to_string(place.join(&file)).unwrap_or_default();
        assert!(
            known == text,
            "{file} is not what the Host sends. See the top of this test."
        );
        files.insert(file);
        covered.insert(name);
    }
    let there = fs::read_dir(&place).unwrap();
    let there = there.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    assert_eq!(there.collect::<BTreeSet<_>>(), files);
    let missing: Vec<_> = interfaces
        .keys()
        .filter(|n| !covered.contains(n.as_str()) && !PARTS.contains(&n.as_str()))
        .collect();
    assert!(missing.is_empty(), "Add samples for these: {missing:?}");
}

#[test]
fn the_host_reads_what_the_client_sends() {
    let interfaces = interfaces();
    for (name, body) in bodies() {
        let (all, required) = &interfaces[name];
        assert_eq!(&keys(&body), all, "{name}");
        match name {
            "NewProject" => reads::<NewProject>(name, &body, required),
            "RenameProject" => reads::<RenameProject>(name, &body, required),
            "ChangeProject" => reads::<ChangeProject>(name, &body, required),
            "SetIdentity" => reads::<SetIdentity>(name, &body, required),
            "SetUpstream" => reads::<SetUpstream>(name, &body, required),
            "SetHowToTry" => reads::<SetHowToTry>(name, &body, required),
            "SaveWorkflow" => reads::<SaveWorkflow>(name, &body, required),
            "SetAccepts" => reads::<SetAccepts>(name, &body, required),
            "TakeBackAccepts" => reads::<TakeBackAccepts>(name, &body, required),
            "TakeResult" => reads::<TakeResult>(name, &body, required),
            "StartPreview" => reads::<StartPreview>(name, &body, required),
            "RenewChecks" => reads::<RenewChecks>(name, &body, required),
            "TryCheck" => reads::<TryCheck>(name, &body, required),
            "ClearStorage" => reads::<ClearStorage>(name, &body, required),
            "SetLead" => reads::<SetLead>(name, &body, required),
            "SetAgent" => reads::<SetAgent>(name, &body, required),
            "NewTask" => reads::<NewTask>(name, &body, required),
            "StartReview" => reads::<StartReview>(name, &body, required),
            "NewRevision" => reads::<NewRevision>(name, &body, required),
            "Approval" => reads::<Approval>(name, &body, required),
            "ChosenOptional" => reads::<ChosenOptional>(name, &body, required),
            "LineOptional" => reads::<LineOptional>(name, &body, required),
            "LetMove" => reads::<LetMove>(name, &body, required),
            "ReadPlan" => reads::<ReadPlan>(name, &body, required),
            "LetLogsGo" => reads::<LetLogsGo>(name, &body, required),
            "MoveRollout" => reads::<MoveRollout>(name, &body, required),
            "EndFlag" => reads::<EndFlag>(name, &body, required),
            "SeenRequest" => reads::<SeenRequest>(name, &body, required),
            "SeenWorker" => reads::<SeenWorker>(name, &body, required),
            "SeenSave" => reads::<SeenSave>(name, &body, required),
            "SeenDesign" => reads::<SeenDesign>(name, &body, required),
            "PauseProject" => reads::<PauseProject>(name, &body, required),
            "ArchiveProject" => reads::<ArchiveProject>(name, &body, required),
            "SeenPullRequest" => reads::<SeenPullRequest>(name, &body, required),
            "BringProjectBack" => reads::<BringProjectBack>(name, &body, required),
            "DeleteProject" => reads::<DeleteProject>(name, &body, required),
            "GoOn" => reads::<GoOn>(name, &body, required),
            "SeenStart" => reads::<SeenStart>(name, &body, required),
            "InPause" => reads::<InPause>(name, &body, required),
            "AlwaysNeedsPerson" => reads::<AlwaysNeedsPerson>(name, &body, required),
            "NeedsNoPerson" => reads::<NeedsNoPerson>(name, &body, required),
            "ThenShown" => reads::<ThenShown>(name, &body, required),
            "Start" => reads::<Start>(name, &body, required),
            "Continue" => reads::<Continue>(name, &body, required),
            "Reopen" => reads::<Reopen>(name, &body, required),
            "ResultDecision" => reads::<ResultDecision>(name, &body, required),
            "SendsThen" => reads::<SendsThen>(name, &body, required),
            "Answer" => reads::<Answer>(name, &body, required),
            "MoreAnswer" => reads::<MoreAnswer>(name, &body, required),
            "Continues" => reads::<Continues>(name, &body, required),
            "Note" => reads::<Note>(name, &body, required),
            "AddBranch" => reads::<AddBranch>(name, &body, required),
            "RunChecks" => reads::<RunChecks>(name, &body, required),
            "StopCheck" => reads::<StopCheck>(name, &body, required),
            "SeenCheck" => reads::<SeenCheck>(name, &body, required),
            "RefreshLead" => reads::<RefreshLead>(name, &body, required),
            "WriteToLead" => reads::<WriteToLead>(name, &body, required),
            "InterruptWith" => reads::<InterruptWith>(name, &body, required),
            "InterruptWithNote" => reads::<InterruptWithNote>(name, &body, required),
            "ChangeWords" => reads::<ChangeWords>(name, &body, required),
            "ChangeNote" => reads::<ChangeNote>(name, &body, required),
            "AcceptProposal" => reads::<AcceptProposal>(name, &body, required),
            "UsualAgent" => reads::<UsualAgent>(name, &body, required),
            "CheckedStep" => reads::<CheckedStep>(name, &body, required),
            "LineStart" => reads::<LineStart>(name, &body, required),
            "DeclineProposal" => reads::<DeclineProposal>(name, &body, required),
            "AskLead" => reads::<AskLead>(name, &body, required),
            "Looked" => reads::<Looked>(name, &body, required),
            "StartThread" => reads::<StartThread>(name, &body, required),
            "WriteInThread" => reads::<WriteInThread>(name, &body, required),
            "SeeThread" => reads::<SeeThread>(name, &body, required),
            "PutAway" => reads::<PutAway>(name, &body, required),
            "AllowReader" => reads::<AllowReader>(name, &body, required),
            "TakeBackReader" => reads::<TakeBackReader>(name, &body, required),
            "LetDraft" => reads::<LetDraft>(name, &body, required),
            "OpenedDraft" => reads::<OpenedDraft>(name, &body, required),
            "ThrowAwayDraft" => reads::<ThrowAwayDraft>(name, &body, required),
            "SetAtLimit" => reads::<SetAtLimit>(name, &body, required),
            "SetKeeps" => reads::<SetKeeps>(name, &body, required),
            "SetStarts" => reads::<SetStarts>(name, &body, required),
            "SetFavorite" => reads::<SetFavorite>(name, &body, required),
            "SetBudget" => reads::<SetBudget>(name, &body, required),
            "AskTool" => reads::<AskTool>(name, &body, required),
            "SeenInitiative" => reads::<SeenInitiative>(name, &body, required),
            "SeenSetting" => reads::<SeenSetting>(name, &body, required),
            "SeenTask" => reads::<SeenTask>(name, &body, required),
            "BeginWithLead" => reads::<BeginWithLead>(name, &body, required),
            "CreateFolder" => reads::<CreateFolder>(name, &body, required),
            "Checkout" => reads::<Checkout>(name, &body, required),
            "FreshProject" => reads::<FreshProject>(name, &body, required),
            "NewAim" => reads::<NewAim>(name, &body, required),
            "NewInitiative" => reads::<NewInitiative>(name, &body, required),
            "ChangeInitiative" => reads::<ChangeInitiative>(name, &body, required),
            "Complete" => reads::<Complete>(name, &body, required),
            "OpenInitiative" => reads::<OpenInitiative>(name, &body, required),
            "SortInbox" => reads::<SortInbox>(name, &body, required),
            "LookedAt" => reads::<LookedAt>(name, &body, required),
            "SetPriority" => reads::<SetPriority>(name, &body, required),
            "MoveTask" => reads::<MoveTask>(name, &body, required),
            "SetPlan" => reads::<SetPlan>(name, &body, required),
            "NewWait" => reads::<NewWait>(name, &body, required),
            "SayPoint" => reads::<SayPoint>(name, &body, required),
            "DropTask" => reads::<DropTask>(name, &body, required),
            "StepChoice" => reads::<StepChoice>(name, &body, required),
            "StepAgent" => reads::<StepAgent>(name, &body, required),
            "ByItself" => reads::<ByItself>(name, &body, required),
            "AwaitedFlag" => reads::<AwaitedFlag>(name, &body, required),
            "PaidByUse" => reads::<PaidByUse>(name, &body, required),
            "StartsShown" => reads::<StartsShown>(name, &body, required),
            "StartByItself" => reads::<StartByItself>(name, &body, required),
            "AskFirst" => reads::<AskFirst>(name, &body, required),
            "LetRulesAct" => reads::<LetRulesAct>(name, &body, required),
            "RestShown" => reads::<RestShown>(name, &body, required),
            "TakeUpTask" => reads::<TakeUpTask>(name, &body, required),
            "Rest" => reads::<Rest>(name, &body, required),
            "LeaveOut" => reads::<LeaveOut>(name, &body, required),
            "BringBack" => reads::<BringBack>(name, &body, required),
            "SendPullRequest" => reads::<SendPullRequest>(name, &body, required),
            "FinishPullRequest" => reads::<FinishPullRequest>(name, &body, required),
            "LeavePullRequest" => reads::<LeavePullRequest>(name, &body, required),
            "BringKind" => reads::<BringKind>(name, &body, required),
            "OtherReview" => reads::<OtherReview>(name, &body, required),
            "SendFindings" => reads::<SendFindings>(name, &body, required),
            "AcceptBrief" => reads::<AcceptBrief>(name, &body, required),
            "TakeOutKind" => reads::<TakeOutKind>(name, &body, required),
            "AgreeToKind" => reads::<AgreeToKind>(name, &body, required),
            "LookAtRule" => reads::<LookAtRule>(name, &body, required),
            "LookAtOverride" => reads::<LookAtOverride>(name, &body, required),
            "SetOverride" => reads::<SetOverride>(name, &body, required),
            "RemoveOverride" => reads::<RemoveOverride>(name, &body, required),
            "ConfirmPlace" => reads::<ConfirmPlace>(name, &body, required),
            "YesAfterDraft" => reads::<YesAfterDraft>(name, &body, required),
            "DecideChanges" => reads::<DecideChanges>(name, &body, required),
            "ConfirmMerge" => reads::<ConfirmMerge>(name, &body, required),
            "WithdrawMerge" => reads::<WithdrawMerge>(name, &body, required),
            "HoldMerge" => reads::<HoldMerge>(name, &body, required),
            "EndHold" => reads::<EndHold>(name, &body, required),
            "TakeBackKind" => reads::<TakeBackKind>(name, &body, required),
            "ChoosePerson" => reads::<ChoosePerson>(name, &body, required),
            "LinkArtifact" => reads::<LinkArtifact>(name, &body, required),
            "AllowEarlier" => reads::<AllowEarlier>(name, &body, required),
            "SetTaskAccess" => reads::<SetTaskAccess>(name, &body, required),
            "ChangeLink" => reads::<ChangeLink>(name, &body, required),
            "ActOnArtifact" => reads::<ActOnArtifact>(name, &body, required),
            "DeclineAction" => reads::<DeclineAction>(name, &body, required),
            "SettleAction" => reads::<SettleAction>(name, &body, required),
            "Unlink" => reads::<Unlink>(name, &body, required),
            "LookAgain" => reads::<LookAgain>(name, &body, required),
            "SeeNews" => reads::<SeeNews>(name, &body, required),
            "HandleNews" => reads::<HandleNews>(name, &body, required),
            "SetRule" => reads::<SetRule>(name, &body, required),
            "SetMayCreate" => reads::<SetMayCreate>(name, &body, required),
            "EndDrafts" => reads::<EndDrafts>(name, &body, required),
            "LeaveRepair" => reads::<LeaveRepair>(name, &body, required),
            "YesToDrafts" => reads::<YesToDrafts>(name, &body, required),
            "HandleReviews" => reads::<HandleReviews>(name, &body, required),
            "DeclineWish" => reads::<DeclineWish>(name, &body, required),
            "PutWishAway" => reads::<PutWishAway>(name, &body, required),
            "LetRuleCount" => reads::<LetRuleCount>(name, &body, required),
            "EndRules" => reads::<EndRules>(name, &body, required),
            other => panic!("{other} is not read"),
        }
    }
}
