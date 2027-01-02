//! One value of everything the owner's side sends and takes. The contract check and the journeys
//! use the same ones.
#![allow(dead_code)]

use std::collections::BTreeMap;

use orchard_host::types::*;
use serde_json::{Value, json};

#[path = "samples/approval.rs"]
mod approval;
#[path = "samples/review_permissions.rs"]
mod review_permissions;

pub use approval::{acceptance_effect, approval_plan};
pub use review_permissions::review_conversation;

pub fn s(text: &str) -> String {
    text.into()
}

pub const AT: &str = "2026-12-21T22:20:00Z";

pub fn run() -> Run {
    Run {
        generation: 2,
        account_id: s("codex"),
        signed_in: Some(s("m1")),
        agent: Some(s("The same agent goes on.")),
        started_at: s(AT),
        own_logins: true,
        publication: 3,
        revision: 1,
        asks: Some(asks()),
        last_sign: Some(s(AT)),
        ended_at: None,
        ending: None,
        at_limit: None,
        detail: None,
        set_aside: None,
        kept: None,
        closing: None,
        interrupted: None,
        hears: Some(Hears {
            why_not: None,
            told_at: Some(s(AT)),
            not_told: Some(s("The agent takes no more messages in this run.")),
            not_told_at: Some(s(AT)),
        }),
        models: None,
    }
}

pub fn asks() -> Asks {
    Asks {
        model: Some(s("big")),
        effort: Some(s("high")),
    }
}

pub fn chosen_before() -> ChosenBefore {
    ChosenBefore {
        account_id: s("codex"),
        asks: asks(),
    }
}

pub fn ended(ending: Ending) -> Run {
    Run {
        signed_in: None,
        agent: None,
        asks: None,
        last_sign: None,
        ended_at: Some(s(AT)),
        ending: Some(ending),
        at_limit: Some(true),
        detail: Some(s("Usage limit reached until 23:08")),
        kept: Some(s("/Users/drew/Orchard/kept/p-1")),
        closing: Some(true),
        interrupted: Some(Interrupted {
            project_limit: None,
            goes_on: false,
            why: Some(s("You stopped it.")),
        }),
        hears: None,
        models: Some(vec![Model {
            name: s("gpt-6.3-astra"),
            answered: false,
        }]),
        set_aside: Some(SetAside {
            reference: s("refs/orchard/aside/p/1"),
            files: 2,
            goes_along: None,
            taken_by: Some(2),
        }),
        ..run()
    }
}

pub fn request() -> HelpRequest {
    HelpRequest {
        id: s("q-1"),
        task_id: s("t-1"),
        phase_id: s("p-1"),
        generation: 2,
        kind: HelpKind::Decision,
        state: HelpState::Open,
        with: With::Lead,
        version: 1,
        wordings: 1,
        goal: s("Quiet hours"),
        situation: s("The design does not say."),
        ask: s("Wake a snoozed task?"),
        blocking: true,
        safe_default: s("Keep it snoozed."),
        attempts: vec![s("Read the design.")],
        options: vec![HelpOption {
            response_id: s("a"),
            label: s("Keep"),
            consequence: s("Fewer interruptions."),
        }],
        publication: 3,
        revision: 1,
        account: s("Codex"),
        asked_at: s(AT),
        lead_note: None,
        owner_because: Some(s("The Lead's last run did not end normally.")),
        requested_scope: None,
        original: None,
        recommendation: None,
        answer: None,
        corrected: None,
        closed_because: None,
    }
}

pub fn answered(kind: AnswerKind) -> HelpRequest {
    HelpRequest {
        lead_note: Some(s("I recommend the first.")),
        owner_because: None,
        requested_scope: Some(s("Read the fixture")),
        wordings: 2,
        original: Some(Original {
            goal: s("Quiet hours"),
            situation: s("The design does not say."),
            ask: s("Wake it?"),
            safe_default: s("Keep it snoozed."),
            attempts: vec![s("Read the design.")],
            options: request().options,
            recommendation: Some(s("Keep")),
        }),
        recommendation: Some(s("Keep")),
        answer: Some(Answered {
            kind,
            label: s("Keep"),
            wording: 1,
            by: s("Drew"),
            at: s(AT),
            response_id: Some(s("a")),
            note: Some(s("For now.")),
            consequence: Some(s("Fewer interruptions.")),
            basis: Some(s("Publication 3, Scope")),
        }),
        corrected: Some(Corrected {
            label: s("Wake"),
            at: s(AT),
            note: Some(s("Wrong section.")),
        }),
        closed_because: Some(s("A newer approval.")),
        ..request()
    }
}

pub fn phase() -> Phase {
    Phase {
        waits_for: None,
        id: s("p-1"),
        task_id: s("t-1"),
        name: s("Build"),
        purpose: s("Make it work"),
        proof: s("The cases"),
        read_only: false,
        lead_accepts_if: None,
        yes: 3,
        status: PhaseStatus::Ready,
        base_moved: false,
        went_ahead: false,
        history: vec![],
        checks: vec![],
        evidence: vec![],
        earlier: vec![],
        waiting: vec![],
        chosen_before: None,
        taken_up: vec![],
        blocked_by: None,
        starts_without: None,
        branch: None,
        base_commit: None,
        base_problem: None,
        newer_base: None,
        goes_on: None,
        after_limit: None,
        asks_at: None,
        limit_is_over: None,
        tries: None,
        run: None,
        review: None,
        save: None,
        result: None,
        delivery: None,
        handoff_blocked: None,
        part_of: None,
        shares_agent: None,
        designs: None,
        same_agent: None,
    }
}

pub fn result(decision: Option<ResultVerdict>) -> PhaseResult {
    PhaseResult {
        id: s("r-1"),
        commit: s("c1"),
        publication: 3,
        revision: 1,
        summary: s("Done."),
        gaps: vec![s("Windows")],
        at: s(AT),
        decision: decision.map(|kind| Decided {
            receipt: (kind == ResultVerdict::SentBack).then(|| s("left-note")),
            kind,
            by: s("Drew"),
            at: s(AT),
            note: Some(s("Again, please.")),
            lead_said: (kind == ResultVerdict::Accepted)
                .then(|| s("It does what Scope says. I read all six files.")),
            by_checks: None,
            checks: Some(vec![CheckThen {
                name: s("test"),
                state: CheckState::Pass,
                attempt: 1,
            }]),
            setting: Some(2),
            reviews: Some(vec![ReviewThen {
                result_id: s("r-0"),
                word: ReviewWord::Clear,
            }]),
        }),
        offer: match decision {
            None => Some(LeadOffer {
                with: With::Lead,
                because: None,
                note: None,
                repair: None,
            }),
            Some(ResultVerdict::SentBack) => Some(LeadOffer {
                with: With::Owner,
                because: Some(s("The Lead leaves it to you.")),
                note: Some(s("The words on the button are a matter of taste.")),
                repair: Some(s("Test the alarm at 23:00.")),
            }),
            Some(ResultVerdict::Accepted) => None,
        },
        checks_first: None,
        check_uncertain: (decision == Some(ResultVerdict::SentBack)).then_some(true),
        files_incomplete: (decision == Some(ResultVerdict::SentBack)).then_some(true),
        checks_touched: (decision == Some(ResultVerdict::SentBack)).then(|| vec![s("check.sh")]),
        tests_touched: (decision == Some(ResultVerdict::SentBack))
            .then(|| vec![s("tests/ring.rs")]),
        checks_left: (decision == Some(ResultVerdict::SentBack))
            .then(|| s("The result names a gap.")),
        request_checks: (decision != Some(ResultVerdict::Accepted)).then(|| RequestChecks {
            says: s("The checks of the pull request passed."),
            passed: decision.is_none().then_some(true),
        }),
        test_it: decision.is_none().then(|| TestIt {
            folder: s("/tide-try-c1"),
            take: s("git …"),
            remove: s("git …"),
        }),
        review: decision.map(|kind| Reviewed {
            word: match kind {
                ResultVerdict::Accepted => ReviewWord::Clear,
                ResultVerdict::SentBack => ReviewWord::Findings,
            },
            generation: 1,
            scope: (kind == ResultVerdict::SentBack).then_some(ReviewScope::Outside),
        }),
        outside: (decision == Some(ResultVerdict::SentBack)).then(|| {
            vec![OutsideClaim {
                result_id: s("r-1"),
                phase_id: s("p-1"),
                generation: 1,
                parts: vec![s("A dark mode, which nobody asked for.")],
            }]
        }),
        steered: match decision {
            None => Some(SteeredWord::Unknown),
            Some(ResultVerdict::Accepted) => None,
            Some(ResultVerdict::SentBack) => Some(SteeredWord::Yes),
        }
        .map(|word| Steered {
            word,
            products: vec![s("T3 Code"), s("Omnigent")],
            plugins: vec![s("t3-code"), s("omnigent")],
        }),
        findings: (decision == Some(ResultVerdict::SentBack)).then(|| {
            let found = |weight, place| Finding {
                weight,
                text: s("It rings late."),
                evidence: s("Ran it."),
                place,
            };
            let (file, line) = (s("ring.txt"), Some(3));
            vec![
                found(Weight::Blocks, Some(FoundAt { file, line })),
                found(Weight::Matters, None),
                found(Weight::Small, None),
            ]
        }),
    }
}

pub fn full_phase() -> Phase {
    Phase {
        review: Some(true),
        lead_accepts_if: Some(AcceptNeed::ALL.to_vec()),
        history: vec![ended(Ending::Stopped)],
        checks: checks(),
        evidence: vec![Evidence {
            claim: s("It works."),
            method: s("cargo test"),
            observed: s("12 passed"),
            commit: s("c1"),
            current: true,
            result_id: Some(s("r-1")),
            point: Some(s("At night nothing rings.")),
            file: Some(evidence_file(EvidenceSort::Picture)),
            before: Some(evidence_file(EvidenceSort::Page)),
            chart: Some(chart()),
        }],
        waiting: all(MessageKind::ALL, |kind| Message {
            receipt: (kind == MessageKind::Note).then(|| s("left-note")),
            id: s("m-1"),
            kind,
            text: s("Keep it."),
            at: s(AT),
            check: (kind == MessageKind::Check).then(|| CheckNews {
                name: s("Unit"),
                state: CheckState::Fail,
                commit: s("abc123"),
                output: s("1 failed"),
            }),
            fate: (kind == MessageKind::Note).then(|| fate(FateState::Waits)),
            first: (kind == MessageKind::Note).then(|| s("m-2")),
            outdated: (kind == MessageKind::Note).then_some(true),
            has_it: (kind == MessageKind::Note).then_some(true),
        }),
        part_of: Some(s("Build")),
        shares_agent: Some(true),
        designs: Some(true),
        same_agent: Some(RunOfTask {
            phase_id: s("p-0"),
            generation: 2,
            model: Some(s("claude-opus-5-6")),
        }),
        taken_up: vec![Message {
            receipt: None,
            id: s("m-0"),
            kind: MessageKind::Note,
            text: s("Keep the old name too."),
            at: s(AT),
            check: None,
            fate: Some(fate(FateState::Read)),
            first: None,
            outdated: Some(true),
            has_it: None,
        }],
        blocked_by: Some(s("Its brief is not approved.")),
        starts_without: Some(WithoutMerge {
            says: s(
                "“Alarms” is merged, but Verify starts from the work of Implement, which does not \
                 have it yet.",
            ),
            asks_first: true,
        }),
        branch: Some(s("orchard/task-build")),
        base_commit: Some(s("c0")),
        base_problem: Some(s("Each has commits that the other has not.")),
        newer_base: Some(s("c9")),
        goes_on: Some(GoesOn {
            number: 4,
            account_id: s("codex"),
            holds: true,
            says: s("Build goes on with your answer on Codex."),
            stuck: Some(s("This account’s budget is used up.")),
        }),
        after_limit: Some(after_limit(NextAtLimit::GoesOn)),
        asks_at: Some(s(AT)),
        limit_is_over: Some(true),
        tries: Some(Tries {
            all: vec![Try {
                n: 1,
                of: 3,
                generation: 2,
                at: s(AT),
                because: s("Unit failed"),
                failed: vec![FailedCheck {
                    name: s("Unit"),
                    attempt: 1,
                    output: s("1 failed"),
                }],
                from: s("c1"),
                to: Some(s("c2")),
                summary: Some(s("Repaired it.")),
            }],
            now: Some(2),
            next: Some(NextTry {
                is: TryStep::Owner,
                says: s("Unit failed, and all 3 tries are used up."),
            }),
        }),
        run: Some(run()),
        save: Some(Save {
            number: 1,
            commit: s("c1"),
            note: s("Half."),
            at: s(AT),
        }),
        result: Some(result(None)),
        delivery: Some(Delivery {
            state: DeliveryState::Failed,
            branch: s("orchard/task-build"),
            why: Some(s("The folder is not there.")),
            other_name: Some(s("orchard-task-build-r1")),
        }),
        handoff_blocked: Some(s("The last worker may still run.")),
        chosen_before: Some(vec![chosen_before()]),
        waits_for: Some(phase_wait()),
        ..phase()
    }
}

pub fn checks() -> Vec<Check> {
    all(CheckState::ALL, |state| Check {
        name: s("test"),
        state,
        commit: s("c1"),
        attempt: 2,
        started_at: (state == CheckState::Running).then(|| s("2026-07-14T09:00:00Z")),
        output: (state != CheckState::Waiting).then(|| s("ok")),
    })
}

pub fn design() -> Design {
    Design {
        id: s("d-1"),
        title: s("Inbox"),
        revisions: vec![RevisionLine {
            number: 1,
            author: s("Drew"),
            at: s(AT),
        }],
        latest: revision(),
        publication: None,
        edit: None,
        untouched: None,
    }
}

pub fn untouched() -> Untouched {
    Untouched {
        sections: vec![s("Scope")],
        all: false,
    }
}

pub fn revision() -> DesignRevision {
    DesignRevision {
        number: 1,
        text: s("# Inbox"),
    }
}

pub fn full_design() -> Design {
    Design {
        publication: Some(Publication {
            number: 3,
            revision: 1,
            by: s("Drew"),
            at: s(AT),
        }),
        edit: Some(DesignEdit {
            protected_sections: vec![s("Acceptance")],
            other_sections: vec![s("Notes")],
            closes: vec![s("q-1")],
        }),
        untouched: Some(untouched()),
        ..design()
    }
}

pub fn summary() -> TaskSummary {
    TaskSummary {
        id: s("t-1"),
        short_name: s("RGW-14"),
        project_id: s("pr-1"),
        title: s("Quiet hours"),
        workflow: s("Build a change"),
        updated_at: s(AT),
        phases: all(PhaseStatus::ALL, |status| {
            PhaseLine {
            id: s("p-1"),
            name: s("Build"),
            status,
            no_room: (status == PhaseStatus::Working).then(|| {
                s("The disk has 3.1 GB free, and this needs 10.4 GB, so it starts by itself once there \
                   is room.")
            }),
            change_id: (status == PhaseStatus::Working).then(|| s("t-1-2")),
        }
        }),
        stage: TaskStage::Open,
        waits: vec![WaitLine {
            on: s("t-2"),
            until: Point::Merged,
            says: s("Build waits until “Alarms” is merged."),
        }],
        followed: vec![s("t-4")],
        waited_for_by: vec![s("t-3")],
        only_reads: false,
        priority: ranked(PriorityFrom::Initiative),
        initiative_id: None,
        agent: None,
        changes_merged: None,
    }
}

pub fn ranked(from: PriorityFrom) -> Ranked {
    Ranked {
        level: Priority::High,
        from,
    }
}

/// One for each stage, each in an initiative.
pub fn summaries() -> Vec<TaskSummary> {
    all(TaskStage::ALL, |stage| TaskSummary {
        stage,
        initiative_id: Some(s("i-1")),
        agent: Some(s("codex")),
        changes_merged: Some(ChangesMerged { merged: 1, of: 3 }),
        ..summary()
    })
}

pub fn wait(reads: PointRead) -> Wait {
    Wait {
        on: s("t-2"),
        step: StepKind::Merging,
        until: Point::Merged,
        reads,
        why: s("It uses the same clock."),
        by_owner: true,
        not_in_base: false,
        phase: None,
        says: None,
    }
}

pub fn waits() -> Vec<Wait> {
    let mut waits = all(PointRead::ALL, wait);
    waits.extend(all(Point::ALL, |until| Wait {
        until,
        ..wait(PointRead::NotYet)
    }));
    waits.extend(all(StepKind::ALL, |step| Wait {
        step,
        phase: Some(s("Build")),
        says: Some(s("Build waits until “Alarms” is merged.")),
        ..wait(PointRead::NotYet)
    }));
    waits
}

pub fn words() -> Vec<Word> {
    all(SaidBy::ALL, |by| {
        let connector = by == SaidBy::Connector;
        Word {
            number: 1_766_400_000_000,
            by,
            point: if connector {
                Point::FlagSome
            } else {
                Point::Merged
            },
            reached: true,
            result_id: s("r-1"),
            at: s(AT),
            read_at: s(AT),
            fresh: true,
            proof: s("main at c2 has c1"),
            name: (by != SaidBy::Repository).then(|| s("Drew")),
            flag: connector.then(|| s("quiet-hours")),
            on_for: connector.then(|| s("10%")),
        }
    })
}

pub fn plan() -> TaskPlan {
    TaskPlan {
        version: 0,
        flag_by_owner: false,
        waits: vec![],
        words: vec![],
        merged: vec![],
        flag: None,
        says: None,
        done_at: None,
        dropped: None,
    }
}

pub fn full_plan() -> TaskPlan {
    TaskPlan {
        version: 2,
        flag_by_owner: true,
        waits: waits(),
        words: words(),
        merged: vec![s("r1")],
        flag: Some(s("quiet-hours")),
        says: Some(s("Build waits until “Alarms” is merged.")),
        done_at: Some(s(AT)),
        dropped: Some(dropped(Some(s("Not worth it.")))),
    }
}

pub fn dropped(note: Option<String>) -> DroppedTask {
    DroppedTask {
        at: s(AT),
        by: s("Drew"),
        note,
    }
}

pub fn initiative_line(state: InitiativeState) -> InitiativeSummary {
    let confirmed = matches!(
        state,
        InitiativeState::Completing | InitiativeState::Completed
    );
    InitiativeSummary {
        id: s("i-1"),
        project_id: s("pr-1"),
        priority: ranked(PriorityFrom::Project),
        name: s("Quiet nights"),
        goal: s("Nobody is woken."),
        reached_when: s("A week without an alert at night."),
        version: 1,
        state,
        tasks: vec![s("t-1")],
        running: vec![RunningWorker {
            phase_id: s("p-1"),
            generation: 2,
        }],
        wanted_by: confirmed.then(|| s("2027-01-30")),
        confirmed_at: confirmed.then(|| s(AT)),
        confirmed_by: confirmed.then(|| s("Drew")),
    }
}

pub fn an_initiative() -> InitiativeSummary {
    initiative_line(InitiativeState::Asks)
}

pub fn initiative() -> Initiative {
    let warned = |says: &str| WarnedTask {
        task_id: s("t-1"),
        state: s("[3]"),
        says: s(says),
    };
    Initiative {
        summary: initiative_line(InitiativeState::UnderWay),
        warning: CompletionWarning {
            results: vec![s("r-1")],
            open: vec![warned("“Quiet hours” is dropped. Its work so far is kept.")],
            unchecked: vec![warned("“Alarms” was done when Orchard last looked.")],
            waited_for_by: vec![s("t-3")],
        },
        rules_rest: vec![rules_rest()],
    }
}

pub fn rules_rest() -> RulesRest {
    RulesRest {
        task_id: s("t-1"),
        title: s("Quiet hours"),
        since: 7,
        because: s("You took this task up again, so your rules ask you first."),
        then: vec![RuleWould {
            id: s("x-1"),
            title: s("Merge"),
            changes: Some(s("The pull request is merged.")),
            artifact_id: Some(s("a-1")),
            on: Some(s("Quiet hours")),
            still_asks: Some(true),
        }],
    }
}

/// What became of the owner's words in this state.
pub fn fate(state: FateState) -> Fate {
    let waits = state == FateState::Waits;
    Fate {
        state,
        may_change: waits,
        may_take_back: waits,
        at: (!waits && state != FateState::TakenBack).then(|| s(AT)),
    }
}

fn fate_at(state: TalkState) -> FateState {
    match state {
        TalkState::Waits => FateState::Waits,
        TalkState::WithLead => FateState::Got,
        TalkState::Answered => FateState::Read,
    }
}

/// One of the owner in this state, or one of the Lead.
pub fn lead_message(state: Option<TalkState>) -> LeadMessage {
    LeadMessage {
        receipt: state.map(|_| s("sent-message")),
        n: 2,
        from: if state.is_some() {
            With::Owner
        } else {
            With::Lead
        },
        by: s(if state.is_some() { "Drew" } else { "codex" }),
        at: s(AT),
        text: s("What is left?"),
        thread: state.is_some().then(|| WithThread {
            thread_id: s("h1"),
            begins: s("Why is the export slow?"),
            newest: 4,
        }),
        fate: state.map(|state| fate(fate_at(state))),
        about: state.is_some().then(|| about(AboutKind::Question)),
        marks: MarkKind::ALL.iter().map(|what| lead_mark(*what)).collect(),
        initiative: state.is_some().then(|| WishedIn {
            initiative_id: s("i-1"),
            name: s("Quiet nights"),
        }),
        draft: state.is_some().then(|| WithDraft {
            number: 7,
            title: s("Quiet hours"),
            tool: s("Claude Code"),
        }),
        ran: state.is_none().then(|| Ran {
            asks: Some(asks()),
            models: run().models,
        }),
        state,
    }
}

pub fn about(kind: AboutKind) -> About {
    About {
        kind,
        task_id: s("t-1"),
        id: (kind != AboutKind::Task).then(|| s("q-1")),
        says: s("Question: Ring louder?"),
    }
}

pub fn lead_mark(what: MarkKind) -> LeadMark {
    let changed = what == MarkKind::Changed;
    LeadMark {
        n: 3,
        at: s(AT),
        what,
        was: changed.then(|| Agent {
            account_id: s("codex"),
            asks: None,
        }),
        now: changed.then(|| Agent {
            account_id: s("codex"),
            asks: Some(asks()),
        }),
        ended: changed.then_some(2),
    }
}

pub fn kept_for_person(level: KeptAt) -> KeptForPerson {
    KeptForPerson {
        action: KeptAction::Merge,
        says: s("Merging a pull request always needs a person in “Shop”."),
        level,
        id: (level != KeptAt::Space).then(|| s("pr-1")),
    }
}

pub fn needs_person(action: KeptAction) -> NeedsPerson {
    NeedsPerson {
        action,
        title: s("Merge a pull request"),
        here: Some(KeptHere {
            number: 3,
            by: s("Owner"),
            at: s(AT),
        }),
        above: Some(kept_for_person(KeptAt::Space)),
    }
}

pub fn would_go_on() -> WouldGoOn {
    WouldGoOn {
        asks_again: None,
        id: s("p-2"),
        about: s("yes 4"),
        task_id: s("t-1"),
        title: s("Quiet hours"),
        says: s("“Build” starts, as you approved it."),
    }
}

pub fn news() -> NewsLine {
    NewsLine {
        n: 4,
        at: s(AT),
        text: s("“Alarms” is merged. That frees Build of “Quiet hours”."),
        tasks: vec![s("t-2"), s("t-1")],
    }
}

pub fn task(design: Design, phase_details: Vec<Phase>, requests: Vec<HelpRequest>) -> Task {
    Task {
        limits: None,
        workflow_version: None,
        checks_choice: None,
        checks_under: None,
        checks_together: None,
        lead_by_hand: None,
        summary: summary(),
        outcome: s("People sleep."),
        design,
        phase_details,
        requests,
        artifacts: vec![],
        kept: all(KeptAt::ALL, kept_for_person),
        plan: plan(),
        pace: 2,
        starts_itself: None,
        starts_before: None,
        change: ChangeFacts::default(),
        changes: None,
        names_changes: None,
        behind: None,
        merge_history: None,
        review_repairs: None,
        rules_rest: None,
        drafts: None,
        drafted_by: None,
        came_from: None,
        review: None,
        designing: None,
        optional: None,
        off_steps: None,
        suggested_models: None,
        rollouts: vec![],
        rollout_plans: None,
        takes_out: vec![],
        change_reviews: None,
    }
}

pub fn designing() -> Designing {
    let run = |phase: &str| RunOfTask {
        phase_id: s(phase),
        generation: 1,
        model: None,
    };
    let text = |number| DesignRevision {
        number,
        text: s("# Quiet hours"),
    };
    let version = |revision, wrote: Option<RunOfTask>| DesignVersion {
        revision,
        by: s("Drew"),
        at: s(AT),
        accepted: 1,
        for_brief: wrote.is_some(),
        reviews: vec![run("p-0")],
        wrote,
        review: Some(design_review()),
    };
    Designing {
        brief: text(1),
        versions: vec![version(2, None), version(3, Some(run("p-1")))],
        undoes: vec![s("p-1")],
        template: s("# Outcome"),
        accepted: Some(Publication {
            number: 1,
            revision: 1,
            by: s("Drew"),
            at: s(AT),
        }),
        design: Some(text(3)),
        review_again: Some(s("p-0")),
        needs_review: Some(s("p-0")),
    }
}

pub fn design_review() -> DesignReview {
    let answer = |became| FindingAnswer {
        became,
        why: s("Under Acceptance."),
        revision: 3,
    };
    let found = |answer| DesignFinding {
        found: Finding {
            weight: Weight::Matters,
            text: s("No case says how anybody sees that it is quiet."),
            evidence: s("Acceptance has one case, about the switch."),
            place: None,
        },
        answer,
    };
    DesignReview {
        result_id: s("r-2"),
        account_id: s("a-1"),
        at: s(AT),
        word: ReviewWord::Findings,
        summary: s("It can be built, but not tried."),
        gaps: vec![s("Nobody can tell what a holiday is.")],
        findings: vec![
            found(None),
            found(Some(answer(FindingBecame::Repaired))),
            found(Some(answer(FindingBecame::NotFollowed))),
        ],
    }
}

pub fn change_review() -> ChangeReview {
    let chose = |finding, choice| FindingChosen {
        finding,
        choice,
        words: s("Does the switch wait too?"),
    };
    let said = |became| ChangeAnswer {
        became,
        why: s("The switch waits now."),
        commit: s("c2"),
    };
    let found = |chosen, answer| ChangeFinding {
        found: Finding {
            weight: Weight::Matters,
            text: s("It rings while the switch still saves."),
            evidence: s("Read it."),
            place: Some(FoundAt {
                file: s("src/quiet.rs"),
                line: Some(4),
            }),
        },
        chosen,
        answer,
    };
    let follow = |finding| Some(chose(finding, FindingChoice::Follow));
    ChangeReview {
        reviewer_ids: Some(vec![s("p-3"), s("p-4")]),
        complete: Some(true),
        round: Some(1),
        phase_id: s("p-3"),
        result_id: s("r-3"),
        commit: s("c1"),
        account_id: s("a-1"),
        generation: 1,
        at: s(AT),
        word: ReviewWord::Findings,
        scope: ReviewScope::Outside,
        outside: vec![s("A dark mode, which nobody asked for.")],
        summary: s("It does what the design says, but for one moment."),
        gaps: vec![s("No phone was at hand.")],
        findings: vec![
            found(follow(1), Some(said(FindingBecame::Repaired))),
            found(follow(2), Some(said(FindingBecame::NotFollowed))),
            found(
                Some(chose(3, FindingChoice::Ask)),
                Some(said(FindingBecame::Answered)),
            ),
            found(Some(chose(4, FindingChoice::SetAside)), None),
            found(None, None),
        ],
        made_by: Some(s("p-1")),
    }
}

pub fn optional() -> Optional {
    Optional {
        review_group: None,
        part: OptionalPart::Phase,
        name: s("Rollout"),
        worth: s("When members get the change behind a feature flag."),
        may: s("An agent only reads here and changes no files."),
        on: false,
        advice: Some(optional_advice()),
        fixed: Some(s("The task was sent without it. Make a new task for it.")),
    }
}

pub fn optional_advice() -> OptionalAdvice {
    OptionalAdvice {
        on: true,
        why: s("Members see it at once."),
    }
}

pub fn off_step() -> OffStep {
    OffStep {
        shares_agent: Some(true),
        id: s("p-3"),
        name: s("Watch"),
        after: 2,
        generation: 0,
        read_only: true,
        part_of: Some(s("Rollout")),
        change_id: Some(s("t-1-2")),
    }
}

pub fn project(lead: Option<Lead>) -> Project {
    Project {
        limits: lead.as_ref().map(|_| ProjectLimits {
            running: vec![s("task-1")],
            ended: 2,
            used: s("120"),
            tasks: Some(1),
            tokens: Some(150),
            full: Some(s("1 task running")),
            warning: Some(s("Token total unknown")),
            review: Some(1),
            charge: Some(s("0.02")),
            readings: vec![
                RunReading {
                    tokens: None,
                    phase_id: s("p-1"),
                    name: s("Build"),
                    generation: 1,
                    title: Some(s("A clock")),
                },
                RunReading {
                    tokens: Some(s("120")),
                    phase_id: s("p-2"),
                    name: s("Review"),
                    generation: 1,
                    title: Some(s("A clock")),
                },
            ],
        }),
        id: s("pr-1"),
        starts_from: r#"["main",["github.com","tide/timer","main"]]"#.into(),
        name: s("Orchard"),
        identity: identity(ProjectIcon::Leaf),
        earlier_keys: vec![s("OLD")],
        priority: ranked(PriorityFrom::Own),
        repo: s("/code/orchard"),
        git: s("/code/orchard/.git"),
        base: s("main"),
        checks: vec![check_command()],
        open_tasks: 1,
        older_checks: lead.as_ref().map(|_| vec![older_checks()]),
        paused: lead.as_ref().map(|_| paused()),
        unseen_checks: lead.as_ref().map(|_| vec![s("test")]),
        running_check: lead.as_ref().map(|_| running_check()),
        upstream: lead.as_ref().map(|_| upstream()),
        how_to_try: lead.as_ref().map(|_| how_to_try()),
        proposed_to_try: lead.as_ref().map(|_| proposed_to_try()),
        prepared: lead.as_ref().map(|_| s("/data/orchard/prepared/pr-1")),
        agent: lead.as_ref().map(|_| Agent {
            account_id: s("codex"),
            asks: Some(asks()),
        }),
        lead,
    }
}

pub fn identity(icon: ProjectIcon) -> ProjectIdentity {
    ProjectIdentity {
        icon,
        emoji: (icon == ProjectIcon::Leaf).then(|| s("🌱")),
        color: s("#4338ca"),
        key: s("RGW"),
    }
}

pub fn paused() -> Paused {
    Paused {
        number: 2,
        at: s(AT),
        by: s("Drew"),
        goes_on: vec![s("t-1")],
    }
}

pub fn waits_there() -> WaitsThere {
    WaitsThere {
        project_id: s("pr-2"),
        questions: 1,
        others: 2,
    }
}

pub fn runs_now(task: Option<&str>) -> RunsNow {
    RunsNow {
        phase_id: s("p-1"),
        generation: 3,
        name: s(task.map_or("Lead", |_| "Build")),
        project_id: Some(s("pr-1")),
        task_id: task.map(s),
        thread_id: None,
        title: task.map(|_| s("Quiet hours")),
        waits: None,
    }
}

pub fn thread_runs_now() -> RunsNow {
    RunsNow {
        phase_id: s("p-2"),
        generation: 1,
        name: s("Thread"),
        project_id: None,
        task_id: None,
        thread_id: Some(s("h-1")),
        title: Some(s("Why is the export slow?")),
        waits: None,
    }
}

pub fn pausing() -> Pausing {
    let start = |detail: Option<&str>| StartsThen {
        task_id: s("t-1"),
        title: s("Quiet hours"),
        phase_id: s("p-1"),
        name: s("Build"),
        account_id: s("codex"),
        approval: 4,
        at: s(AT),
        detail: detail.map(s),
    };
    let goes_on = |detail: Option<&str>| GoesOnThen {
        task_id: s("t-2"),
        title: s("Alarms on the watch"),
        phase_id: s("p-2"),
        name: s("Build"),
        generation: 3,
        account_id: s("codex"),
        after_limit: detail.map(|_| true),
        detail: detail.map(s),
    };
    Pausing {
        newest: 2,
        running: vec![
            runs_now(Some("t-1")),
            RunsNow {
                waits: Some(true),
                ..runs_now(None)
            },
        ],
        starts: vec![
            start(None),
            start(Some("Codex has reached its limit for now.")),
        ],
        goes_on: vec![goes_on(None), goes_on(Some("Codex did not answer."))],
        sendings: None,
        actions: None,
        stopped_repairs: Some(vec![StoppedRepair {
            task_id: s("t-1"),
            title: s("Quiet hours"),
            why: s("Pausing the project ended the repair permission."),
        }]),
    }
}

pub fn allowing() -> Allowing {
    let Pausing {
        starts, goes_on, ..
    } = pausing();
    Allowing {
        starts,
        goes_on,
        later: true,
    }
}

pub fn archiving() -> Archiving {
    let other = |id: &str, title: &str| TaskTitle {
        task_id: s(id),
        title: s(title),
    };
    Archiving {
        newest: 2,
        running: pausing().running,
        open_tasks: 3,
        pull_requests: vec![OpenRequest {
            task_id: s("t-1"),
            title: s("Quiet hours"),
            number: 12,
            url: s("https://github.com/tide/timer/pull/12"),
        }],
        waited_for_by: vec![other("t-7", "Alarms on the watch")],
        half_sent: vec![UnfinishedRequest {
            task_id: s("t-2"),
            title: s("Bells"),
            shown: SendingShown {
                id: s("s1"),
                tries: 2,
            },
            state: SendingState::Half,
        }],
        flags: vec![WatchedFlag {
            task_id: s("t-3"),
            title: s("Ringing"),
            id: s("r1"),
            artifact_id: s("a1"),
            flag: s("loud"),
            revision: 4,
            shown: s("shown"),
            share: Some(s("20%")),
        }],
    }
}

pub fn archived_project() -> ArchivedProject {
    ArchivedProject {
        id: s("tide"),
        name: s("Tide"),
        identity: identity(ProjectIcon::Box),
        earlier_keys: vec![],
        repo: s("/code/tide"),
        base: s("main"),
        open_tasks: 3,
        tasks: 5,
        only_here: 2,
        pause: 4,
        at: s(AT),
        by: s("Drew"),
    }
}

pub fn clearable(is: Clears) -> Clearable {
    Clearable {
        is,
        id: s("p1"),
        of: s("Tide"),
        bytes: 1_200_000_000,
        version: 1_797_000_000_000,
    }
}

pub fn storage() -> Storage {
    let uses = StorageOf::ALL.iter();
    Storage {
        folder: s("/home/owner/.local/share/orchard"),
        is_measuring: false,
        is_clearing: false,
        could_not_measure: false,
        disk: Some(DiskNow {
            free: 210_000_000_000,
            whole: 500_000_000_000,
            reserve: 10_000_000_000,
        }),
        measured: Some(Measured {
            at: s(AT),
            uses: uses
                .map(|is| StorageUse {
                    is: *is,
                    bytes: 1_000_000,
                })
                .collect(),
            is_short: false,
            clearable: vec![clearable(Clears::Downloads), clearable(Clears::Copy)],
        }),
        cleared: Some(Cleared {
            at: s(AT),
            gone: 2,
            bytes: 1_200_000_000,
            later: 1,
            stayed: 1,
        }),
    }
}

pub fn accept_by(who: AcceptWho) -> AcceptBy {
    AcceptBy {
        phase: s("Review"),
        who,
        needs: match who {
            AcceptWho::Owner => vec![],
            AcceptWho::LeadWhenSure => AcceptNeed::ALL.into(),
        },
    }
}

pub fn accept_setting(since: SinceSet) -> AcceptSetting {
    let counts = since == SinceSet::Same;
    AcceptSetting {
        number: 2,
        workflow: s("engineering/build-a-change"),
        phases: all(AcceptWho::ALL, accept_by),
        at: s(AT),
        since,
        changes: match since {
            SinceSet::Changed => vec![
                WorkflowChange {
                    place: ["workflow", "phases", "Review", "purpose"].map(s).into(),
                    was: Some(s("Look for mistakes.")),
                    now: Some(s("Look for mistakes and for what is missing.")),
                },
                WorkflowChange {
                    place: ["skills", "review", "text"].map(s).into(),
                    was: None,
                    now: Some(s("# Review")),
                },
                WorkflowChange {
                    place: ["workflow", "design"].map(s).into(),
                    was: Some(s("owner")),
                    now: None,
                },
            ],
            SinceSet::Same | SinceSet::Gone => vec![],
        },
        lead_account_id: counts.then(|| s("codex")),
        ended_at: (!counts).then(|| s(AT)),
        fingerprint: (since != SinceSet::Gone).then(|| s("f1")),
    }
}

pub fn who_accepts(why: OnlyByTap) -> WhoAccepts {
    WhoAccepts {
        lead_acts: true,
        settings: all(SinceSet::ALL, accept_setting),
        only_by_tap: Some(why),
    }
}

pub fn evidence_file(sort: EvidenceSort) -> EvidenceFile {
    let is = |other| (sort == other).then_some(());
    EvidenceFile {
        id: 1,
        name: s(".orchard-proof/night.png"),
        sort,
        size: 2048,
        width: is(EvidenceSort::Picture).map(|()| 1440),
        height: is(EvidenceSort::Picture).map(|()| 900),
        address: is(EvidenceSort::Page).map(|()| s("/panels/a1b2")),
    }
}

pub fn chart() -> Chart {
    Chart {
        kind: ChartKind::Bar,
        x: s("run"),
        y: vec![s("before"), s("now")],
        before: Some(s("before")),
    }
}

pub fn proposed_to_try() -> ProposedToTry {
    ProposedToTry {
        how_to_try: how_to_try(),
        task_id: s("t-1"),
        title: s("Quiet hours"),
    }
}

fn check_command() -> CheckCommand {
    CheckCommand {
        name: s("test"),
        command: vec![s("cargo"), s("test")],
        loopback: None,
    }
}

pub fn how_to_try() -> HowToTry {
    HowToTry {
        command: ["pnpm", "exec", "vite"].map(s).into(),
        opens: s("/needs"),
        note: Some(s("This shows sample data.")),
    }
}

pub fn upstream() -> Upstream {
    Upstream {
        host: s("github.com"),
        repository: s("tide/timer"),
        branch: s("main"),
        opens: Some(s("gh")),
        read_at: Some(s(AT)),
        problem: Some(s("The branch could not be read.")),
        problem_since: Some(s(AT)),
    }
}

pub fn running_check() -> RunningCheck {
    RunningCheck {
        name: s("test"),
        task_id: s("t-1"),
        title: s("Bells"),
        started_at: s(AT),
    }
}

pub fn older_checks() -> OlderChecks {
    OlderChecks {
        task_id: s("t-1"),
        title: s("Quiet hours"),
        checks: vec![with_loopback()],
    }
}

pub fn with_loopback() -> CheckCommand {
    CheckCommand {
        name: s("test"),
        command: vec![s("npm"), s("test")],
        loopback: Some(true),
    }
}

pub fn downloads() -> Downloads {
    Downloads {
        preparing: vec![Preparing {
            file: s("web/bun.lock"),
            tool: s("Bun"),
            command: s("(cd /code/orchard/web && bun install)"),
            check: ["sh", "-c", "cd web && bun test"].map(s).into(),
        }],
        more: 1,
    }
}

pub fn review() -> Review {
    let Incoming {
        host,
        id,
        version,
        base,
        link,
        read_at,
        whose,
        checks,
        author,
        copy,
        ..
    } = incoming();
    Review {
        host,
        id,
        version,
        base,
        link,
        read_at,
        whose,
        checks,
        author,
        copy,
        follows: Some(s("t1")),
    }
}

pub fn incoming() -> Incoming {
    let file = |path, was, holds, steers| TheirFile {
        path: s(path),
        was,
        holds,
        steers,
    };
    Incoming {
        look: s("look-1"),
        host: s("github.com"),
        id: VersionOf {
            scope: s("tide/timer"),
            name: s("12"),
        },
        version: "a1".repeat(20),
        read_at: s("2026-12-24T10:00:00.000Z"),
        link: s("https://github.com/tide/timer/pull/12"),
        title: s("Ring later on Sundays"),
        text: s("Nobody wants to wake up then."),
        text_cut: false,
        onto: s("next"),
        base: "b2".repeat(20),
        whose: Whose::OthersCopy,
        files: vec![
            file("AGENTS.md", FileWas::Changed, FileHolds::Ordinary, true),
            file("ring.sh", FileWas::Added, FileHolds::Program, false),
            file("old", FileWas::Removed, FileHolds::Link, false),
            file("sounds", FileWas::Added, FileHolds::Submodule, false),
        ],
        more: 0,
        steering: 1,
        design: s("What is wrong with it?"),
        checks: vec![s("Tests")],
        kept_out: vec![s("Browser")],
        earlier: Some(EarlierReview {
            task_id: s("t1"),
            title: s("Review #12: Ring later"),
            version: "c3".repeat(20),
        }),
        author: Some(s("sam")),
        copy: Some(s("sam/timer")),
    }
}

pub fn trial(state: CheckState) -> Trial {
    let ended = state != CheckState::Running;
    Trial {
        id: s("1"),
        check: with_loopback(),
        base: s("main"),
        state,
        commit: ended.then(|| s("c1")),
        output: ended.then(|| s("Done.")),
    }
}

pub fn preview(state: PreviewState) -> Preview {
    let ended = state == PreviewState::Ended;
    let open = state == PreviewState::Open;
    Preview {
        id: s("1"),
        project_id: s("orchard"),
        project: s("Orchard"),
        task_id: s("task-1"),
        title: s("Quiet hours"),
        phase_id: s("phase-1"),
        result_id: s("r1"),
        commit: s("c1"),
        how_to_try: how_to_try(),
        state,
        address: open.then(|| s("http://try-1.localhost:21800/needs")),
        why: ended.then(|| s("You stopped it.")),
        output: ended.then(|| s("Ready.")),
    }
}

pub fn repository(branch: Option<&str>) -> Repository {
    Repository {
        git: s("/code/orchard/.git"),
        inside: true,
        branch: branch.map(s),
        commit: branch.map(|_| read_at().commit),
        checks: vec![check_command()],
        how_to_try: branch.map(|_| how_to_try()),
        branches: vec![s("main"), s("next")],
    }
}

pub fn folders(up: Option<&str>) -> Folders {
    Folders {
        at: s("/code"),
        up: up.map(s),
        folders: vec![OneFolder {
            name: s("orchard"),
            path: s("/code/orchard"),
            is_repository: true,
        }],
        more: 0,
    }
}

pub fn lead(status: LeadStatus) -> Lead {
    let working = status == LeadStatus::Working;
    Lead {
        sign_in_notice: (status == LeadStatus::Stopped).then(|| "The sign-in changed.".into()),
        account_id: s("codex"),
        starts_itself: status != LeadStatus::Stopped,
        asks: working.then(asks),
        status,
        had: 9,
        is_ending: false,
        waiting: vec![Message {
            receipt: None,
            id: s("m-3"),
            kind: MessageKind::Question,
            text: s("Where do tests live?"),
            at: s(AT),
            check: None,
            fate: None,
            first: None,
            outdated: None,
            has_it: None,
        }],
        run: working.then(run),
        detail: working.then(|| s("It is busy.")),
    }
}

pub fn inbox_item(section: Section, kind: InboxKind, full: bool) -> InboxItem {
    InboxItem {
        id: s("i-1"),
        section,
        kind,
        title: s("Wake a snoozed task?"),
        detail: s("Build"),
        task_id: s("t-1"),
        project: s("Orchard"),
        at: s(AT),
        phase_id: full.then(|| s("p-1")),
        request_id: full.then(|| s("q-1")),
        artifact_id: full.then(|| s("artifact-1")),
        action_id: full.then(|| s("action-1")),
        questions: full.then_some(3),
        change_id: full.then(|| s("t-1-2")),
        unreviewed: full.then_some(Unreviewed::Changed),
        why: full.then(|| s("The test passed.")),
        step: full.then(|| latest_step(LogKind::Ran)),
        is_design: full.then_some(true),
    }
}

pub fn empty_inbox() -> Inbox {
    Inbox {
        items: vec![],
        sorted: Sorted::Blocking,
        lines: vec![],
        asks: vec![],
        left_runs: 0,
        kinds: vec![],
        leads: vec![],
        proposals: vec![],
        threads: vec![],
        drafts: vec![],
        paused: vec![],
        earlier: None,
    }
}

pub fn latest_step(kind: LogKind) -> LatestStep {
    LatestStep {
        kind,
        text: s("cargo test alarm"),
        at: s(AT),
    }
}

pub fn inbox_line(of: LineOf, full: bool) -> InboxLine {
    InboxLine {
        of,
        id: s("i-1"),
        priority: Priority::Normal,
        holds_up: 2,
        message: full.then_some(7),
        since: full.then(|| s(AT)),
    }
}

pub fn kept_answer() -> KeptAnswer {
    KeptAnswer {
        at: s(AT),
        why: s("It is too slow."),
    }
}

/// At a limit, with everything that the page can hear of it.
pub fn after_limit(next: NextAtLimit) -> AfterLimit {
    let goes_on = next == NextAtLimit::GoesOn;
    AfterLimit {
        generation: 2,
        next,
        step: LimitStep::Reset,
        account_id: s("codex"),
        guessed: goes_on,
        asks: Some(asks()),
        at: goes_on.then(|| s("2026-12-27T14:00:00Z")),
        says: (next == NextAtLimit::Asks).then(|| {
            s("Orchard asks you, because the agent went on after two resets and saved nothing.")
        }),
        stuck: goes_on.then(|| s("Codex did not answer.")),
    }
}

/// None that was ever made, one that holds, or one that ended.
pub fn limit_choice(step: Option<LimitStep>, holds: bool) -> LimitChoice {
    let made = step.is_some();
    LimitChoice {
        number: if made { 2 } else { 0 },
        holds,
        backups: match made {
            true => vec![
                LimitBackup {
                    account_id: s("claude"),
                    taps: true,
                    why_not: None,
                },
                LimitBackup {
                    account_id: s("second"),
                    taps: false,
                    why_not: Some(s("It is a plan of the same company.")),
                },
            ],
            false => vec![],
        },
        locked: (!made).then(|| s("That is fixed for a Claude plan.")),
        step,
        account_id: made.then(|| s("claude")),
        asks: made.then(asks),
        at: made.then(|| s(AT)),
        ended: (made && !holds).then(|| {
            s("What you chose for this limit ended, because another person is signed in.")
        }),
    }
}

pub fn keeps_rest(can: bool) -> KeepsRest {
    KeepsRest {
        percent: can.then_some(20),
        locked: (!can).then(|| s("Its tool does not tell Orchard what is left. So what you approved beforehand starts \
                 there however little that is.")),
    }
}

pub fn account(kind: AccountKind, budget: Budget, starts: Starts, available: bool) -> Account {
    Account {
        id: s("codex"),
        name: s("Codex"),
        kind,
        available,
        asking: None,
        reach: s("Its worktree"),
        command_warning: None,
        extra_access: (kind == AccountKind::Antigravity)
            .then(|| s("Commands can use the shared temporary folder.")),
        pays: s("Your plan"),
        billed: Billed::Plan,
        budget,
        starts,
        at_limit: (available || starts == Starts::Balanced)
            .then(|| limit_choice(available.then_some(LimitStep::Backup), available)),
        keeps: (available || starts == Starts::Balanced).then(|| keeps_rest(available)),
        cannot: Cannot {
            steer: Some(s("It takes no words while it works.")),
            interrupt: (!available).then(|| s("Orchard cannot let this tool go on yet.")),
        },
        why: (!available).then(|| s("Usage limit reached until 09:30.")),
        reports_limits: (kind == AccountKind::StandIn).then_some(true),
        waiting_at_limit: None,
        limit: (!available).then(|| UsageLimit {
            until: s("2026-12-27T09:30:00Z"),
            guessed: false,
        }),
        plugin: available.then(|| s("t3-code")),
        kept: available.then(kept_answer),
        needs_restart: None,
        by_use: available.then(|| PaidByUse {
            mark: s("m2"),
            number: 3,
        }),
        signed_in: available.then(|| s("m1")),
        runs_as: (kind == AccountKind::Codex).then(|| s("It runs as whoever is signed in then.")),
    }
}

pub fn left_run() -> LeftRun {
    LeftRun {
        phase_id: s("p1"),
        generation: 2,
        says: s("Orchard started the agent of Build of \"Quiet hours\" through T3 Code."),
        since: s(AT),
        folder: s("/Users/drew/.orchard/work/p1-2"),
        account: s("Codex in T3 Code"),
        plugin: Some(s("/Users/drew/orchard/runners/t3-code")),
        notes: Some(s("/Users/drew/.orchard/private/plugin-notes/p1-2")),
    }
}

pub fn step_plan() -> StepPlan {
    StepPlan {
        phase_id: s("p"),
        source: s("owner"),
        account_id: s("a"),
        asks: Some(asks()),
        may_spend: false,
        missing: Some(true),
        needs_full_name: Some(true),
        blocked: Some(s("Choose an account.")),
    }
}

pub fn models() -> Models {
    Models {
        models: vec![model(), only_a_name()],
        why: None,
    }
}

pub fn model() -> OfferedModel {
    OfferedModel {
        name: s("big"),
        title: Some(s("Big")),
        stands_for: Some(s("maker-big-2")),
        efforts: Some(vec![s("low"), s("high"), s("max")]),
        is_default: Some(true),
    }
}

pub fn favorite() -> Favorite {
    Favorite {
        account_id: s("codex"),
        model: s("big"),
    }
}

pub fn limit_wait() -> LimitWait {
    LimitWait {
        task_id: s("task"),
        phase_id: s("build"),
        title: s("Add receipts"),
        step: s("Build"),
        model: Some(s("large")),
        why: None,
        until: Some(s("2026-12-27T09:30:00Z")),
    }
}

pub fn what_is_left() -> WhatIsLeft {
    let limit = |name: &str, left, resets: Option<&str>| LeftOf {
        key: Some(s(name)),
        name: Some(s(name)),
        left: Some(left),
        used_up: Some(left == 0),
        used: Some((100u8 - left).to_string()),
        total: Some(s("100")),
        unit: Some(s("%")),
        of: Some(s("Gemini Models")),
        resets: resets.map(s),
        pace: resets.map(|_| Pace {
            is: PaceIs::Over,
            even: 99,
            runs_out: Some(s("2026-12-21T22:25:00Z")),
        }),
    };
    WhatIsLeft {
        limits: vec![
            limit("Weekly", 11, Some("2026-12-29T01:42:22Z")),
            limit("Five hours", 81, None),
        ],
        more: true,
        reading: false,
        read_at: Some(s(AT)),
        why: None,
    }
}

pub fn only_a_name() -> OfferedModel {
    OfferedModel {
        name: s("gateway-model"),
        title: None,
        stands_for: None,
        efforts: None,
        is_default: None,
    }
}

pub fn tool_answer() -> ToolAnswer {
    ToolAnswer {
        account: an_account(),
        at: s("2026-12-23T10:18:00Z"),
        answered: true,
    }
}

pub fn bundle() -> Bundle {
    Bundle {
        folder: s("/Users/drew/example-tools"),
        packs: vec![s("example-tools-incidents")],
        later: vec![BundlePart {
            part: PartKind::Connector,
            name: s("incident-desk"),
            description: s("Reads incidents from the incident desk."),
        }],
        name: s("example-tools"),
        version: s("1.0.0"),
        description: s("A fictional bundle."),
    }
}

pub fn refused(what: FolderKind) -> Refused {
    Refused {
        what,
        folder: s("/Users/drew/unfinished"),
        why: s("bundle.json is missing. Give the folder that holds it."),
    }
}

pub fn workflow_copy() -> WorkflowCopy {
    WorkflowCopy {
        scope: s("all"),
        revision: 1,
        source: s("f"),
        flow: pack().workflows.remove(0),
        step_ids: vec!["pack/f/0".into()],
        target: None,
        removable: vec![],
        changes: vec![],
        blocked: Some(s("Restore the pack.")),
    }
}

pub fn workflow_use() -> WorkflowUse {
    WorkflowUse {
        workflow: "engineering/build-a-change".into(),
        tasks: 3,
        earlier: 1,
    }
}

pub fn bundles() -> Bundles {
    Bundles {
        refused: all(FolderKind::ALL, refused),
        attached: vec![bundle()],
    }
}

pub fn thread(status: LeadStatus) -> Thread {
    let stopped = status == LeadStatus::Stopped;
    Thread {
        id: s("h1"),
        begins: s("Why is the export slow?"),
        newest: 4,
        at: s(AT),
        status,
        waits: stopped.then(|| s(AT)),
        place: match status {
            LeadStatus::Idle => ThreadPlace::Snoozed,
            LeadStatus::Working => ThreadPlace::Working,
            LeadStatus::Stopped => ThreadPlace::Yours,
        },
        until: (status == LeadStatus::Idle).then(|| s(AT)),
        back: stopped.then(|| s(AT)),
        is_ending: false,
        unread: !stopped,
        run: run(),
        became: match stopped {
            true => vec![],
            false => vec![Became {
                task_id: s("t-1"),
                title: s("Cache the export"),
            }],
        },
        handed_to: match stopped {
            true => vec![],
            false => vec![HandedTo {
                project_id: s("project-1"),
                newest: 2,
                at: s(AT),
            }],
        },
        // One that stopped reads none.
        reads: (!stopped).then(|| FolderRead {
            folder: s("/Users/drew/bells"),
            at: read_at(),
        }),
    }
}

fn read_at() -> ReadAt {
    ReadAt {
        branch: s("main"),
        commit: s("a41f09c2be70a41f09c2be70a41f09c2be70a41f"),
    }
}

/// One of the owner in this state, or one of the agent.
pub fn thread_message(state: Option<TalkState>) -> ThreadMessage {
    let (from, by) = match state {
        Some(_) => (Speaker::Owner, "Drew"),
        None => (Speaker::Agent, "codex"),
    };
    ThreadMessage {
        receipt: state.map(|_| s("sent-message")),
        n: 2,
        from,
        by: s(by),
        at: s(AT),
        text: s("Why is the export slow?"),
        state,
        fate: state.map(|state| fate(fate_at(state))),
        read: state.is_none().then(read_at),
    }
}

pub fn reader() -> Reader {
    Reader {
        id: s("e1"),
        name: s("Claude Code"),
        allowed_at: s("2026-07-28T10:00:00.000Z"),
        command: vec![
            s("/usr/local/bin/orchard"),
            s("mcp"),
            s("--reader"),
            s("/Users/drew/.orchard/private/readers/e1"),
        ],
        cut_off: false,
        may_draft: true,
        choice: 1,
        drafts: 1,
        last_used_at: Some(s("2026-07-28T10:00:00.000Z")),
    }
}

pub fn draft() -> Draft {
    Draft {
        number: 7,
        reader_id: s("e1"),
        tool: s("Claude Code"),
        project_id: s("project-1"),
        title: s("Quiet hours"),
        outcome: s("Nothing rings at night."),
        at: s("2026-07-28T10:00:00.000Z"),
        goes_at: Some(s("2026-08-27T10:00:00.000Z")),
        given_to: None,
        mentions: Mentions {
            under: vec![s("Money")],
            somewhere: vec![s("Release")],
            unclear: true,
        },
        design: Some(s("## Outcome\n\nNothing rings at night.")),
    }
}

pub fn pack() -> Pack {
    Pack {
        from: PackFrom::Orchard,
        folder: s("/Users/drew/orchard/packs/engineering"),
        name: s("engineering"),
        version: s("0.1.0"),
        description: s("Skills"),
        skills: vec![Skill {
            name: s("review"),
            description: s("Use when reviewing."),
        }],
        workflows: vec![Workflow {
            id: s("engineering/build"),
            name: s("Build a change"),
            version: s("0.1.0"),
            description: s("From design to review"),
            fingerprint: s("f1"),
            design_template: s("# Outcome"),
            brief_template: Some(s("# What you want")),
            phases: vec![WorkflowPhase {
                actions: None,
                name: s("Build"),
                purpose: s("Make it work"),
                proof: s("The cases"),
                read_only: false,
                skills: vec![s("review")],
                part_of: Some(s("Check")),
                parallel: None,
                shares_agent: None,
                designs: Some(true),
                review: Some(true),
                optional: Some(true),
                accept: Some(SuggestedAccept {
                    by: SuggestedWho::LeadWhenSure,
                    needs: vec![AcceptNeed::ChecksPassed, AcceptNeed::IndependentReview],
                }),
            }],
            optional: Some(vec![optional()]),
        }],
    }
}

pub fn skill_text() -> SkillText {
    SkillText {
        text: s("# Review"),
    }
}

pub fn all<T: Copy, U>(words: &[T], make: impl Fn(T) -> U) -> Vec<U> {
    words.iter().map(|word| make(*word)).collect()
}

/// One example of every body, with all of its fields.
fn new_wait() -> Value {
    json!({"on": "t2", "step": "phase", "phase": "Build", "until": "merged", "why": "w"})
}

const OVERRIDE: &str = "{\"format\": 1, \"artifactType\": \"example/switch-file\"}";

pub fn bodies() -> BTreeMap<&'static str, Value> {
    BTreeMap::from([
        (
            "BringKind",
            json!({"requestId": "1", "folder": "/Users/drew/code/switch-file"}),
        ),
        (
            "TakeOutKind",
            json!({"requestId": "1", "shown": "f1", "uses": ["a-1"]}),
        ),
        (
            "AgreeToKind",
            json!({"requestId": "1", "shown": "f1", "override": 2}),
        ),
        (
            "LookAtRule",
            json!({"requestId":"1","taskId":"t","action":"comment","shown":"v","scope":"one","who":"worker",
                "conditions":[],"input":[],"everyHours":1,"when":"ready","again":{"tries":2,"minutes":5}}),
        ),
        (
            "LookAtOverride",
            json!({"requestId": "1", "text": OVERRIDE}),
        ),
        (
            "SetOverride",
            json!({"requestId": "1", "text": OVERRIDE, "after": 1, "files": "f1"}),
        ),
        (
            "RemoveOverride",
            json!({"requestId": "1", "after": 2, "files": "f1"}),
        ),
        (
            "ConfirmPlace",
            json!({"requestId": "1", "place": "shop/new", "byItself": [acts_then()]}),
        ),
        (
            "YesAfterDraft",
            json!({"requestId": "1", "version": "9c1d", "reading": 3, "again": 1, "byItself": [acts_then()]}),
        ),
        (
            "DecideChanges",
            json!({"requestId":"1","shown":"this","picks":[{"line":"l","artifact":"a","head":"h","review":"this","merge":true,"withoutChecks":false}]}),
        ),
        ("ConfirmMerge", json!({"requestId":"1","shown":"this"})),
        (
            "WithdrawMerge",
            json!({"requestId":"1","taskId":"t1","number":1}),
        ),
        ("HoldMerge", json!({"requestId": "1"})),
        (
            "EndHold",
            json!({"requestId": "1", "number": 7, "afterHold":"Without the hold it merges by itself once checks and reviews are good."}),
        ),
        ("TakeBackKind", json!({"requestId": "1", "at": AT})),
        (
            "ChoosePerson",
            json!({"requestId": "1", "person": "kim", "name": "Kim", "choose": true}),
        ),
        (
            "LinkArtifact",
            json!({"requestId": "1", "kindId": "example/switch-file", "theirs": "/home/kim/shop/new-menu.switch.json", "place": "shop/menu",
            "taskId": "t-1", "role": "The switch of the new menu", "wants": [{"event": "test_failed", "how": "wake"}], "phaseId": "p-1",
            "endsYes": true, "byItself": [{"action": "set_percent", "title": "Change the switch", "shown": "3f9a"}],
            "lead": [{"action": "merge", "title": "Merge", "shown": "c04d"}],
            "worker": [{"action": "set_percent", "title": "Change the switch", "shown": "3f9a"}]}),
        ),
        (
            "SetTaskAccess",
            json!({"requestId":"1","number":1,"shown":"link-1","action":"comment","allow":true}),
        ),
        (
            "AllowEarlier",
            json!({"requestId":"1","links":[{"linkId":"link-1","shown":"old","allow":true}]}),
        ),
        (
            "ChangeLink",
            json!({"requestId": "1", "number": 1, "lead": [acts_then()], "worker": [acts_then()], "role": "The switch of the new menu",
            "wants": [{"event": "test_failed", "how": "batch"}], "phaseId": "p-1",
            "endsYes": true, "byItself": [{"action": "set_percent", "title": "Change the switch", "shown": "3f9a"}]}),
        ),
        (
            "ActOnArtifact",
            json!({"requestId": "1", "action": "set_percent", "input": [{"name": "percent", "value": 25}],
            "version": "9c1d", "reading": 3, "shown": "f1", "proposal": "action-1", "againOf": "action-0", "retryOf": "action-2",
            "byItself": [acts_then()]}),
        ),
        (
            "SetRule",
            json!({"requestId": "1", "kindId": "example/switch-file", "action": "set_percent", "taskId": "t-1",
            "artifactId": "artifact-1", "who": "by_itself", "conditions": [{"field": "test", "is": "passed"}],
            "input": [{"name": "percent", "from": "percent", "step": 10, "atMost": 50}], "everyHours": 24,
            "when": "when_tested", "again": {"tries": 3, "minutes": 5}, "shown": "f1", "number": 0}),
        ),
        ("EndRules", json!({"requestId": "1"})),
        (
            "SetMayCreate",
            json!({"requestId": "1", "number": 0, "who": "worker", "draft": true, "words": false, "says": "s", "shown": "mark"}),
        ),
        (
            "EndDrafts",
            json!({"requestId": "1", "number": 1, "reviewsOnly":true}),
        ),
        ("DeclineWish", json!({"requestId": "1", "wish": "w"})),
        (
            "LeaveRepair",
            json!({"requestId":"1", "resultId":"r1","generation":2,"save":1}),
        ),
        ("PutWishAway", json!({"requestId": "1", "wish": "w"})),
        (
            "LetRuleCount",
            json!({"requestId": "1", "no": "w", "rule": 1}),
        ),
        ("DeclineAction", json!({"requestId": "1"})),
        ("SettleAction", json!({"requestId": "1", "happened": true})),
        (
            "Unlink",
            json!({"requestId": "1", "number": 1, "endsYes": true}),
        ),
        ("LookAgain", json!({"requestId": "1"})),
        ("SeeNews", json!({"requestId": "1", "newest": 7})),
        (
            "HandleNews",
            json!({"requestId": "1", "news": [7], "send": true}),
        ),
        ("Looked", json!({"requestId": "1", "generation": 2})),
        (
            "StartThread",
            json!({"requestId": "1", "text": "Why is the export slow?", "accountId": "codex", "signedIn": "m1", "asks": asks(),
            "folder": "/Users/drew/bells", "git": "/Users/drew/bells/.git", "commit": read_at().commit}),
        ),
        (
            "WriteInThread",
            json!({"requestId": "1", "text": "And the import?", "accountId": "codex", "signedIn": "m1", "asks": asks(),
            "generation": 2, "working": false, "newest": 4, "interrupt": true, "steer": true}),
        ),
        (
            "SeeThread",
            json!({"requestId": "1", "newest": 4, "back": AT}),
        ),
        (
            "PutAway",
            json!({"requestId": "1", "away": true, "until": 1798560000000_i64,
                "newest": 4, "generation": 2, "working": false}),
        ),
        (
            "AllowReader",
            json!({"requestId": "1", "name": "Claude Code"}),
        ),
        ("TakeBackReader", json!({"requestId": "1"})),
        (
            "ClearStorage",
            json!({"requestId": "1", "of": [{"is": "downloads", "id": "p1", "version": 7}]}),
        ),
        (
            "LetDraft",
            json!({"requestId": "1", "allow": true, "choice": 0}),
        ),
        ("OpenedDraft", json!({"requestId": "1"})),
        ("ThrowAwayDraft", json!({"requestId": "1"})),
        ("AskTool", json!({"requestId": "1"})),
        (
            "SetStarts",
            json!({"requestId": "1", "starts": "balanced", "byUse": {"mark": "m2", "number": 3}}),
        ),
        (
            "SetFavorite",
            json!({"requestId": "1", "model": "big", "isFavorite": true}),
        ),
        (
            "SetBudget",
            json!({"requestId": "1", "budget": "no_limit", "was": "left",
            "starts": [{"phaseId": "p", "approval": 4}], "goesOn": [{"phaseId": "p2", "generation": 3}], "later": true}),
        ),
        (
            "SetAtLimit",
            json!({"requestId": "1", "number": 2, "holds": true,
            "then": {"step": "backup", "accountId": "acc-2", "asks": {"model": "big"},
                "signedIn": "somebody-1", "theirs": "somebody-2"}}),
        ),
        (
            "SetKeeps",
            json!({"requestId": "1", "percent": 20, "was": 10}),
        ),
        (
            "NewProject",
            json!({"requestId": "1", "name": "n", "repo": "/r", "git": "/r/.git", "base": "main",
            "checks": [{"name": "test", "command": ["true"]}],
            "howToTry": {"command": ["serve"], "opens": "/"}}),
        ),
        (
            "RenameProject",
            json!({"requestId": "1", "name": "n", "was": "m"}),
        ),
        (
            "ChangeProject",
            json!({"requestId": "1", "name": "n", "base": "next",
            "checks": [{"name": "test", "command": ["true"], "loopback": true}],
            "was": {"name": "m", "base": "main", "checks": []}}),
        ),
        (
            "SetIdentity",
            json!({"requestId": "1",
            "identity": {"icon": "leaf", "emoji": "🌱", "color": "#4338ca", "key": "RGW"},
            "was": {"icon": "box", "color": "#4338ca", "key": "OLD"}}),
        ),
        (
            "SetUpstream",
            json!({"requestId": "1",
            "upstream": {"host": "github.com", "repository": "tide/timer", "branch": "next",
                "opens": "gh"},
            "was": {"host": "github.com", "repository": "tide/timer", "branch": "main",
                "opens": "orchard/pull-request"}}),
        ),
        (
            "SetHowToTry",
            json!({"requestId": "1", "howToTry": {"command": ["vite"], "opens": "/", "note": "n"},
            "was": {"command": ["vite"], "opens": "/needs"}}),
        ),
        (
            "StartPreview",
            json!({"requestId": "1", "resultId": "r1", "commit": "c1",
            "howToTry": {"command": ["vite"], "opens": "/needs"}, "newest": "0"}),
        ),
        (
            "RenewChecks",
            json!({"requestId": "1", "checks": [{"name": "test", "command": ["true"]}], "was": [], "acceptUnder": 3}),
        ),
        (
            "TryCheck",
            json!({"requestId": "1", "check": {"name": "test", "command": ["true"]}, "base": "main",
            "newest": "1"}),
        ),
        (
            "SetLead",
            json!({"requestId": "1", "accountId": "a", "startsItself": true,
            "was": {"accountId": "codex", "startsItself": true, "asks": asks()}, "working": 2,
            "asks": asks()}),
        ),
        (
            "SetProjectLimit",
            json!({"requestId":"1","field":"tasks","value":2,"was":1}),
        ),
        (
            "SetAgent",
            json!({"requestId": "1", "agent": {"accountId": "a", "asks": asks()}, "was": {"accountId": "codex"}}),
        ),
        (
            "SaveWorkflow",
            json!({"requestId":"1","base":"f","compared":"p","restore":"p","steps":[{"id":"pack/f/0","name":"Implement","purpose":"Change it","proof":"Show it","lane":"Build"}]}),
        ),
        (
            "SetAccepts",
            json!({"requestId": "1", "workflow": "w", "fingerprint": "f",
            "phases": [{"phase": "Review", "who": "lead_when_sure", "needs": ["checks_passed"]}],
            "leadAccountId": "codex", "was": {"number": 2, "ended": true}}),
        ),
        ("TakeBackAccepts", json!({"requestId": "1", "numbers": [2]})),
        ("TakeResult", json!({"requestId": "1", "resultId": "r-1"})),
        (
            "NewTask",
            json!({"requestId": "1", "title": "t", "outcome": "o", "workflow": "w", "fingerprint": "f",
            "design": "# d", "draft": 7, "thread": "h-1", "initiative": "i-1"}),
        ),
        (
            "StartReview",
            json!({"warning": "Token limit reached", "requestId": "1", "look": "l", "id": {"scope": "tide/timer", "name": "12"}, "version": "a",
            "design": "# d", "checks": ["c"], "accountId": "a", "signedIn": "m1", "pause": 1,
            "asks": asks()}),
        ),
        (
            "NewRevision",
            json!({"requestId": "1", "text": "# d", "after": 1, "isDesign": true, "accepted": 1}),
        ),
        (
            "AcceptBrief",
            json!({"limits":"shown","requestId": "1", "revision": 1, "text": "# d", "newest": 2, "accepted": 0, "plan": 1, "closes": [{"id": "q", "version": 2}],
            "stops": [{"phaseId": "p", "generation": 3}], "undoes": ["p"],
            "startsItself": {"accountId": "a", "phases": [{"phaseId": "p", "generation": 3}], "pause": 2, "pace": 1, "signedIn": "m1", "before": {"number": 1, "holds": false},
            "asks": asks(), "startsFrom": "main", "tries": 0, "checksAccept": false, "requestChecks": false}}),
        ),
        ("Approval", approval::body()),
        (
            "ChosenOptional",
            json!({"part": "step", "name": "Log check", "on": false}),
        ),
        (
            "LineOptional",
            json!({"key": "format", "chosen": [{"part": "phase", "name": "Rollout", "on": true}]}),
        ),
        (
            "ReadPlan",
            json!({"says": "Orchard moves “menu” by itself.", "shown": "k1 k2", "before": "[\"o1\",\"left\",\"[4,2,0.0,true]\",2]",
            "reader": {"accountId": "a", "asks": asks()}}),
        ),
        (
            "LetLogsGo",
            json!({"requestId": "1", "artifactId": "x", "accountId": "a", "yes": true}),
        ),
        (
            "LetMove",
            json!({"requestId": "1", "publication": 1, "revision": 2, "rollouts": [{"says": "Orchard moves “menu” by itself.", "shown": "k1 k2"}]}),
        ),
        (
            "MoveRollout",
            json!({"requestId": "1", "does": "yes", "asks": "again 10% 1800000000000", "shown": "[4,2,0.0,true]"}),
        ),
        (
            "EndFlag",
            json!({"requestId": "1", "does": "keep", "shown": "keep-4", "why": "Support needs it"}),
        ),
        ("YesToDrafts", json!({"says": "s", "shown": "mark"})),
        ("HandleReviews", review_permissions::handle_reviews()),
        ("SeenInitiative", json!({"id": "i", "version": 2})),
        ("SeenSetting", json!({"number": 2, "ended": true})),
        ("SeenTask", json!({"taskId": "t", "state": "[3]"})),
        (
            "BeginWithLead",
            json!({"warning": "Token limit reached", "requestId": "1", "projectId": "p1", "project": {"name": "Bells", "folder": "/code/bells"},
            "text": "Ring only by day", "thread": {"threadId": "h1", "newest": 2}, "draft": 7, "initiative": "i-1",
            "newInitiative": {"name": "n", "goal": "g", "reachedWhen": "r", "wantedBy": "2027-01-30"},
            "accountId": "codex", "signedIn": "m1", "asks": asks(), "pause": 1}),
        ),
        (
            "FreshProject",
            json!({"name": "Bells", "folder": "/code/bells", "checkout": {"git": "/code/bells/.git", "base": "main", "checks": []}}),
        ),
        (
            "CreateFolder",
            json!({"requestId": "1", "name": "Bells", "folder": "/code/bells"}),
        ),
        (
            "Checkout",
            json!({"git": "/r/.git", "base": "main", "checks": [{"name": "test", "command": ["true"]}],
            "howToTry": {"command": ["serve"], "opens": "/"}}),
        ),
        (
            "NewAim",
            json!({"name": "n", "goal": "g", "reachedWhen": "r", "wantedBy": "2027-01-30"}),
        ),
        (
            "NewInitiative",
            json!({"requestId": "1", "name": "n", "goal": "g", "reachedWhen": "r",
            "wantedBy": "2027-01-30"}),
        ),
        (
            "ChangeInitiative",
            json!({"requestId": "1", "version": 1, "name": "n", "goal": "g", "reachedWhen": "r",
            "wantedBy": "2027-01-30"}),
        ),
        (
            "Complete",
            json!({"requestId": "1", "version": 1, "results": ["r"],
            "open": [{"taskId": "t", "state": "[3]"}],
            "unchecked": [{"taskId": "t2", "state": "7"}], "waitedForBy": ["t3"]}),
        ),
        ("OpenInitiative", json!({"requestId": "1", "version": 2})),
        ("SortInbox", json!({"requestId": "1", "sorted": "oldest"})),
        (
            "LookedAt",
            json!({"requestId": "1", "questions": ["r1", "r2"]}),
        ),
        (
            "SetPriority",
            json!({"requestId": "1", "was": "low", "priority": "urgent"}),
        ),
        (
            "MoveTask",
            json!({"requestId": "1", "was": "i1", "initiativeId": "i2"}),
        ),
        (
            "SetPlan",
            json!({"requestId": "1", "version": 0, "flag": "quiet-hours", "waits": [new_wait()]}),
        ),
        ("NewWait", new_wait()),
        (
            "SayPoint",
            json!({"requestId": "1", "resultId": "r", "flag": "quiet-hours", "newest": 7,
            "point": "merged", "reached": true, "note": "n"}),
        ),
        (
            "DropTask",
            json!({"requestId": "1", "publication": 1, "resultId": "r",
            "stops": [{"phaseId": "p", "generation": 3}], "waitedForBy": ["t3"], "note": "n"}),
        ),
        (
            "SendPullRequest",
            json!({"requestId": "1", "sends": pull_request().sends, "instead": {"id": "s", "tries": 1},
            "title": "t", "text": "x", "draft": true, "wish": "w"}),
        ),
        (
            "FinishPullRequest",
            json!({"requestId": "1", "shown": {"id": "s", "tries": 1},
            "byItself": [{"action": "merge", "title": "Merge", "shown": "c04d"}]}),
        ),
        (
            "LeavePullRequest",
            json!({"requestId": "1", "shown": {"id": "s", "tries": 1}, "problem": "n"}),
        ),
        (
            "LetRulesAct",
            json!({"requestId": "1", "tasks": [{"taskId": "t", "since": 7, "then": ["x"]}]}),
        ),
        (
            "RestShown",
            json!({"taskId": "t", "since": 7, "then": ["x"]}),
        ),
        (
            "TakeUpTask",
            json!({"requestId": "1", "publication": 1, "resultId": "r",
            "opens": {"id": "i", "version": 2}}),
        ),
        (
            "Rest",
            json!({"publication": 1, "resultId": "r", "phaseIds": ["p"], "last": "l"}),
        ),
        (
            "LeaveOut",
            json!({"requestId": "1", "effects":[acceptance_effect().fact], "rest": {"publication": 1, "resultId": "r", "phaseIds": ["p"]}}),
        ),
        (
            "BringBack",
            json!({"requestId": "1", "leftOut": "l", "access": [{"linkId": "a", "shown": "was", "comment": true}]}),
        ),
        (
            "StepChoice",
            json!({"phaseId":"p","stepName":"Build","projectId":"prj","source":"owner","accountId":"a","model":"m","effort":"high"}),
        ),
        (
            "StepAgent",
            json!({"phaseId":"p","accountId":"a","signedIn":"m1","asks":asks()}),
        ),
        (
            "ByItself",
            json!({"choices":[{"phaseId":"p","source":"owner","accountId":"a"}],"agents":[{"phaseId":"p","accountId":"a"}],"accountId": "a", "phases": [{"phaseId": "p", "generation": 0}], "pause": 2, "pace": 1, "signedIn": "m1", "before": {"number": 0, "holds": false},
            "asks": asks(), "keep": true, "startsFrom": "main", "tries": 0, "checksAccept": true, "requestChecks": true, "checksShown": [{"name": "Build", "command": ["make"]}]}),
        ),
        (
            "AwaitedFlag",
            json!({"taskId": "t-1", "flag": "new-export"}),
        ),
        ("StartsShown", json!({"number": 1, "holds": true})),
        ("PaidByUse", json!({"mark": "m2", "number": 3})),
        (
            "StartByItself",
            json!({"keep": true, "choices":[{"phaseId":"p","source":"owner","accountId":"a"}],"agents":[{"phaseId":"p","accountId":"a"}],"requestId": "1", "accountId": "a", "phases": [{"phaseId": "p", "generation": 0}], "pause": 2, "pace": 1, "signedIn": "m1", "before": {"number": 1, "holds": true},
            "publication": 1, "newest": 1, "plan": 1, "asks": asks(), "startsFrom": "main", "tries": 3, "checksAccept": true, "requestChecks": true, "checksShown": [{"name": "Build", "command": ["make"]}]}),
        ),
        ("AskFirst", json!({"requestId": "1", "number": 1})),
        ("SeenRequest", json!({"id": "q", "version": 2})),
        ("SeenWorker", json!({"phaseId": "p", "generation": 3})),
        ("SeenSave", json!({"phaseId": "p", "number": 3})),
        ("SeenDesign", json!({"revision": 3, "review": "r2"})),
        (
            "PauseProject",
            json!({"requestId": "1", "newest": 0, "stops": [{"phaseId": "p", "generation": 3}],
            "waits": [{"phaseId": "p", "generation": 3}]}),
        ),
        (
            "ArchiveProject",
            json!({"requestId": "1", "newest": 0, "stops": [{"phaseId": "p", "generation": 3}], "openTasks": 2,
            "pullRequests": [{"taskId": "t", "number": 12}], "waitedForBy": ["t-7"]}),
        ),
        ("SeenPullRequest", json!({"taskId": "t", "number": 12})),
        ("BringProjectBack", json!({"requestId": "1", "pause": 1})),
        (
            "DeleteProject",
            json!({"requestId": "1", "pause": 1, "name": "Tide", "onlyHere": 2}),
        ),
        (
            "GoOn",
            json!({"requestId": "1", "pause": 1, "starts": [{"phaseId": "p", "approval": 4}]}),
        ),
        ("SeenStart", json!({"phaseId": "p", "approval": 4})),
        (
            "InPause",
            json!({"requestId": "1", "pause": 1, "pace": 2, "waits": [{"phaseId": "p", "generation": 3}]}),
        ),
        (
            "AlwaysNeedsPerson",
            json!({"requestId": "1", "action": "merge"}),
        ),
        (
            "NeedsNoPerson",
            json!({"requestId": "1", "number": 3, "shown": [{"id": "p", "about": "yes 4"}], "lets": []}),
        ),
        ("ThenShown", json!({"id": "p", "about": "yes 4"})),
        (
            "Start",
            json!({"warning": "Token limit reached", "requestId": "1", "accountId": "a", "signedIn": "m1", "commandWarning": "this version", "publication": 1, "plan": 1, "generation": 0,
            "baseCommit": "c0", "earlier": ["r0"], "waiting": ["m1"], "pause": 1, "pace": 2,
            "asks": {"model": "big", "effort": "high"}, "keep": true, "design": 3}),
        ),
        (
            "Continue",
            json!({"warning": "Token limit reached", "requestId": "1", "accountId": "a", "signedIn": "m1", "commandWarning": "this version", "publication": 1, "plan": 1,
            "generation": 1, "baseCommit": "c0", "earlier": ["r0"], "waiting": ["m1"], "save": 1, "setAside": "refs/x", "newerBase": "c9", "design": 3,
            "pause": 1, "pace": 2, "asks": {"model": "big", "effort": "high"}}),
        ),
        (
            "Reopen",
            json!({"requestId": "1", "resultId": "r", "publication": 1, "undoes": ["r2"],
            "closes": [{"id": "q", "version": 2}], "saves": [{"phaseId": "p", "number": 3}],
            "opens": {"id": "i", "version": 2}, "leftOut": "l",
            "design": {"revision": 3, "review": "r2"}, "note": "n",
            "findings": {"reviewId": "r3", "chosen": [{"finding": 1, "choice": "follow", "words": ""}]},
            "continues": {"accountId": "a", "asks": asks(), "signedIn": "m1", "plan": 1, "newest": 2,
            "without": "w", "pause": 2, "pace": 1, "startsFrom": "main"}}),
        ),
        ("OtherReview", json!({"reviewId":"r4", "chosen":[]})),
        (
            "SendFindings",
            json!({"others":[{"reviewId":"r4","chosen":[]}],"round":1,"reviewId": "r3", "chosen": [{"finding": 1, "choice": "ask", "words": "Why?"}]}),
        ),
        (
            "ResultDecision",
            json!({"requestId": "1", "resultId": "r", "commit": "c",
            "publication": 1, "checks": [{"name": "test", "state": "fail", "attempt": 2}], "effects": [acceptance_effect().fact], "finishes": true, "despiteChecks": true, "decision": "send_back", "note": "n",
            "findings": {"reviewId": "r3", "chosen": [{"finding": 2, "choice": "set_aside", "words": ""}]},
            "continues": {"accountId": "a", "asks": {"model": "m"}, "signedIn": "m1", "plan": 1,
                "newest": 2, "without": "w", "pause": 2, "pace": 1, "startsFrom": "main"},
            "sends": {"sends": pull_request().sends, "instead": {"id": "s", "tries": 1}, "title": "t",
                "text": "x", "draft": true, "wish": "w1"}}),
        ),
        (
            "SendsThen",
            json!({"sends": pull_request().sends, "instead": {"id": "s", "tries": 1}, "title": "t",
            "text": "x", "draft": true, "wish": "w1"}),
        ),
        (
            "Answer",
            json!({"requestId": "1", "version": 1, "publication": 1, "wording": 1, "responseId": "a",
            "note": "n", "generation": 1, "working": false, "outdates": "r",
            "continues": {"accountId": "a", "asks": asks(), "signedIn": "m1", "plan": 1, "newest": 2,
            "without": "“Alarms” is merged, but not here.", "pause": 2, "pace": 1, "startsFrom": "main"},
            "more": [{"questionId": "q", "version": 1, "publication": 1, "note": "n"}]}),
        ),
        (
            "MoreAnswer",
            json!({"questionId": "q", "version": 1, "publication": 1, "wording": 1, "responseId": "a", "note": "n"}),
        ),
        (
            "Continues",
            json!({"warning": "Token limit reached", "accountId": "a", "asks": asks(), "signedIn": "m1", "plan": 1, "newest": 2, "without": "It is merged, but not here.",
            "pause": 2, "pace": 1, "startsFrom": "main"}),
        ),
        (
            "Note",
            json!({"warning": "Token limit reached", "requestId": "1", "text": "n", "publication": 1, "generation": 1,
            "working": true, "outdates": "r", "interrupt": true, "steer": true}),
        ),
        (
            "ChangeWords",
            json!({"requestId": "1", "message": "1", "was": "n", "text": "m"}),
        ),
        (
            "ChangeNote",
            json!({"requestId": "1", "message": "m1", "was": "n", "text": "m", "publication": 1}),
        ),
        (
            "InterruptWith",
            json!({"warning": "Token limit reached", "requestId": "1", "message": "1", "was": "n", "generation": 1}),
        ),
        (
            "InterruptWithNote",
            json!({"warning": "Token limit reached", "requestId": "1", "message": "m1", "was": "n", "generation": 1, "publication": 1}),
        ),
        (
            "AddBranch",
            json!({"requestId": "1", "resultId": "r", "branch": "orchard/t-build"}),
        ),
        (
            "RunChecks",
            json!({"requestId": "1", "commit": "c", "checks": [{"name": "test", "state": "fail", "attempt": 2}]}),
        ),
        (
            "StopCheck",
            json!({"requestId": "1", "commit": "c", "name": "test", "attempt": 2}),
        ),
        (
            "SeenCheck",
            json!({"name": "test", "state": "fail", "attempt": 2}),
        ),
        (
            "WriteToLead",
            json!({"warning": "Token limit reached", "requestId": "1", "text": "What is left?", "accountId": "codex", "signedIn": "m1",
            "thread": {"threadId": "h1", "newest": 2}, "initiative": "i-1", "draft": 7,
            "newInitiative": {"name": "n", "goal": "g", "reachedWhen": "r", "wantedBy": "2027-01-30"},
            "about": {"kind": "result", "taskId": "t-1", "id": "r-1", "says": "Result of Build: Alarms"},
            "generation": 2, "working": false, "newest": 4, "mark": 3, "pause": 1, "interrupt": true, "steer": true}),
        ),
        (
            "RefreshLead",
            json!({"requestId": "1", "generation": 2, "working": true, "newest": 4, "mark": 3}),
        ),
        (
            "AcceptProposal",
            json!({"requestId": "1", "limits":["shown"], "proposal": 4, "leaves": ["button"], "base": "main", "flags": [{"taskId": "t-1", "flag": "new-export"}],
            "startsFrom": "main", "starts": [{"key": "format", "accountId": "a", "kind": "codex", "signedIn": "m1", "asks": asks()}],
            "usual": {"agent": {"accountId": "a", "asks": asks()}}, "pause": 1, "tries": 3, "checksAccept": [{"key": "format", "step": "Build"}], "requestChecks": true,
            "optional": [{"key": "format", "chosen": [{"part": "phase", "name": "Rollout", "on": true}]}],
            "drafts": {"says": "s", "shown": "mark"}}),
        ),
        (
            "UsualAgent",
            json!({"agent": {"accountId": "a", "asks": asks()}}),
        ),
        ("CheckedStep", json!({"key":"format","step":"Build"})),
        (
            "LineStart",
            json!({"choices":[{"phaseId":"Review","source":"owner","accountId":"a"}],"agents":[{"phaseId":"Review","accountId":"a"}],"key": "format", "accountId": "a", "kind": "codex", "signedIn": "m1", "asks": asks()}),
        ),
        ("DeclineProposal", json!({"requestId": "1", "proposal": 4})),
        (
            "AskLead",
            json!({"warning": "Token limit reached", "requestId": "1", "version": 1, "accountId": "codex", "signedIn": "m1", "generation": 2,
            "working": false, "waiting": ["m1"], "pause": 1}),
        ),
    ])
}

pub fn proposal_wait(on: Option<Id>, on_new: Option<String>) -> ProposalWait {
    ProposalWait {
        says: s("Implement waits until “Write a month as CSV” is merged."),
        why: s("It calls that code."),
        reached: false,
        until: Point::Merged,
        on,
        on_new,
    }
}

pub fn action_comparison() -> ActionComparison {
    ActionComparison {
        shown: Some(s("shown")),
        changed: None,
        rows: vec![ActionRow {
            step: s("Build"),
            action: s("answer"),
            title: s("Reply"),
            workflow: s("No limit"),
            task: s("Ask me"),
            source: Some(s("This task")),
        }],
    }
}

pub fn proposal_line(full: bool) -> ProposalLine {
    ProposalLine {
        limits: full.then(action_comparison),
        key: s("button"),
        title: s("Export button"),
        outcome: s("Somebody can export a month."),
        workflow: ProposalWorkflow {
            stale: full.then(|| s("Ask the Lead for a new list.")),
            version: full.then(|| s("All projects · Version 1")),
            checks_together: full.then(|| vec![s("Verify")]),
            lead_by_hand: full.then(|| vec![s("Build")]),
            id: s("engineering/build-a-change"),
            name: s("Build a change"),
            pack: s("engineering"),
            phases: pack().workflows.remove(0).phases,
            pack_from: full.then_some(PackFrom::Orchard),
        },
        design: s("## Outcome"),
        approves: full,
        is_brief: full.then_some(true),
        waits: vec![proposal_wait(None, Some(s("format")))],
        initiative_id: full.then(|| s("i-1")),
        flag: full.then(|| s("new-export")),
        priority: full.then_some(Priority::Urgent),
        starts: full.then(|| ProposalStarts {
            agents: Some(vec![PlannedAgent {
                same: None,
                phase_id: s("Implement"),
                account_id: s("codex"),
                asks: None,
            }]),
            suggested_models: Some(vec![suggested_model()]),
            phases: vec![s("Implement")],
            account_id: Some(s("claude")),
        }),
        task_id: full.then(|| s("t-1")),
        came_from: full.then(|| CameFrom {
            thread_id: s("h1"),
            begins: s("Why is the export slow?"),
        }),
        untouched: full.then(untouched),
        draft: full.then_some(7),
        optional: full.then(|| vec![optional()]),
    }
}

pub fn proposal_draft() -> ProposalDraft {
    ProposalDraft {
        number: 7,
        tool: s("Claude Code"),
        title: s("Quiet hours"),
        outcome: s("Nothing rings at night."),
        earlier: false,
        design: Some(s("## Outcome")),
    }
}

pub fn proposal(state: ProposalState) -> Proposal {
    let decided = state != ProposalState::Open;
    Proposal {
        number: 4,
        project_id: s("project-1"),
        account_id: s("claude"),
        at: s(AT),
        state,
        why: s("Times can leave Tide."),
        tasks: vec![proposal_line(state == ProposalState::Accepted)],
        checks: project(None).checks,
        base: s("main"),
        flags: vec![AwaitedFlag {
            task_id: s("t-2"),
            flag: Some(s("new-export")),
        }],
        message: (!decided).then(|| ListFor {
            n: 7,
            text: s("I want to export a month."),
        }),
        drafts: if decided {
            vec![]
        } else {
            vec![proposal_draft()]
        },
        decision: decided.then(|| ProposalDecision {
            by: s("Drew"),
            role: s("owner"),
            permission: s("own_tap"),
            at: s(AT),
        }),
    }
}

pub fn feedback() -> Feedback {
    Feedback {
        id: s("f-1"),
        expected: s("One save is enough."),
        observed: s("It needed two."),
        impact: s("One more turn."),
        account: s("Codex"),
        at: s(AT),
        reproduction: Some(s("Save twice.")),
        hypothesis: Some(s("The skill is old.")),
        task_id: Some(s("t-1")),
        task_title: Some(s("Quiet hours")),
        phase_id: Some(s("p-1")),
        phase_name: Some(s("Build")),
    }
}

pub fn lead_feedback() -> Feedback {
    Feedback {
        reproduction: None,
        hypothesis: None,
        task_id: None,
        task_title: None,
        phase_id: None,
        phase_name: None,
        ..feedback()
    }
}

pub fn log_line(kind: LogKind) -> LogLine {
    let ran = kind == LogKind::Ran;
    LogLine {
        n: 1,
        run: 1,
        at: s(AT),
        kind,
        text: s("cargo test"),
        goes_on: (kind == LogKind::Said).then_some(true),
        step: ran.then(a_step),
    }
}

pub fn a_step() -> AgentStep {
    agent_step(AgentDoes::Command, AgentStepState::Done)
}

pub fn agent_step(does: AgentDoes, state: AgentStepState) -> AgentStep {
    let of = |known: AgentDoes| (does == known).then_some(());
    AgentStep {
        id: s("tool-1"),
        does,
        state,
        within: of(AgentDoes::Read).map(|()| s("tool-0")),
        background: of(AgentDoes::Helper).map(|()| true),
        code: of(AgentDoes::Command).map(|()| 0),
        given: of(AgentDoes::Command).map(|()| s("cargo test")),
        got: of(AgentDoes::Command).map(|()| s("test result: ok")),
        edits: of(AgentDoes::Edit).map(|()| {
            vec![
                AgentEdit {
                    path: s("src/lib.rs"),
                    was: Some(s("one")),
                    now: Some(s("two")),
                },
                AgentEdit {
                    path: s("src/new.rs"),
                    was: None,
                    now: None,
                },
            ]
        }),
        plan: of(AgentDoes::Plan).map(|()| {
            vec![
                AgentTodo {
                    text: s("Read the code"),
                    state: Some(state),
                },
                AgentTodo {
                    text: s("Change it"),
                    state: None,
                },
            ]
        }),
        cut: of(AgentDoes::Other).map(|()| true),
        more: of(AgentDoes::Call).map(|()| true),
    }
}

pub fn file(patch: Option<String>) -> FileChange {
    FileChange {
        path: s("src/lib.rs"),
        added: 1,
        removed: 0,
        becomes: patch.is_none().then_some(FileKind::Program),
        patch,
    }
}

pub fn changes() -> Changes {
    Changes {
        of: s("c1"),
        from: s("c0"),
        to: s("c1"),
        files: vec![file(None), file(Some(s("+x")))],
        more: vec![ChangedName {
            path: s("tools/run"),
            added: 1,
            removed: 0,
            becomes: Some(FileKind::Program),
        }],
    }
}

pub fn would_bring() -> WouldBring {
    WouldBring {
        branch: s("next"),
        commits: 3,
        conflicts: vec![s("src/lib.rs")],
        taken_back: vec![s("src/bell.rs")],
    }
}

pub fn could_wait() -> CouldWait {
    let circle = CannotWait {
        task_id: s("T2"),
        why: s("It waits for this task, so both would wait for ever."),
    };
    CouldWait {
        step: StepKind::Phase,
        phase: Some(s("Build")),
        not: vec![circle],
    }
}

pub fn change_decisions() -> ChangeDecisions {
    ChangeDecisions {
        rows: vec![
            ChangeDecision {
                line: s("l"),
                head: s("h"),
                effects: vec![s("Done")],
                confirmation: Some(1),
                refused: None,
            },
            ChangeDecision {
                line: s("other"),
                head: s("two"),
                effects: vec![],
                confirmation: None,
                refused: Some(s("Moved")),
            },
        ],
        shown: None,
    }
}

pub fn merge_review() -> MergeReview {
    MergeReview {
        number: 4,
        task_id: s("t1"),
        result_id: s("r1"),
        design: 1,
        summary: s("Done"),
        repository: s("a/b"),
        account: s("owner"),
        head: s("head"),
        base: s("main"),
        tip: s("tip"),
        method: s("squash"),
        changes: changes(),
        evidence: vec![],
        gaps: vec![],
        accepted: false,
        without_checks: false,
        acceptance: s("Accepts this result."),
        checks: s("Passed"),
        reviews: s("Clear"),
        conditions: s("Waits for the checks."),
        hold: Some(s("On hold.")),
        shown: Some(s("this")),
    }
}

pub fn review_text() -> ReviewText {
    ReviewText {
        start: s("**Review of commit c1.**"),
        parts: vec![ReviewPart {
            read: s("**Small** `ring.sh`"),
            text: s("**Small** [`ring.sh`](https://github.com/tide/timer/blob/c1/ring.sh)"),
        }],
        end: s("A model wrote it."),
    }
}

pub fn pull_request() -> PullRequest {
    PullRequest {
        sends: Sends {
            result_id: s("r1"),
            host: s("github.com"),
            repository: s("tide/timer"),
            public: false,
            internal: true,
            base: s("next"),
            branch: s("orchard/t1-alarms"),
            parent: s("c0"),
            author: s("Kim <kim@example.com>"),
            credit: s("Made with Orchard by Codex"),
            programs: vec![s(".github/workflows/test.yml")],
            not_passed: vec![NotPassed {
                name: s("Test"),
                state: CheckState::Fail,
            }],
            onto: None,
            joined: None,
            stands_on: Some(s("c0")),
            becomes: Some(Becomes {
                kind_id: s("orchard/pull-request"),
                title: s("Pull request"),
                opens: true,
                shown: Some(s("k1")),
                by_itself: vec![merges()],
            }),
        },
        base_commit: s("c0"),
        base_read_at: s(AT),
        conflicts: Some(vec![s("src/lib.rs")]),
        changes: changes(),
        title: s("Alarms, fixes #12"),
        text: s("Alarms ring."),
        stays: Some(StaysThere {
            title: s("Alarms"),
            text: s("They ring at eight."),
        }),
        title_problem: Some(s("The title says \"fixes #12\".")),
        text_does: Some(s("On GitHub, “@kim” would call them.")),
        programs_unsure: Some(true),
        merged_unsure: Some(true),
        wish: Some(WishToSend {
            id: s("w1"),
            by: WishBy::Agent,
            gave: vec![s("title")],
            own_title: s("Alarms"),
            own_text: s("Alarms ring."),
            own_draft: false,
            why: Some(s("The team reads it there.")),
            problem: Some(s("No check ran on it.")),
        }),
        instead: Some(sending_shown()),
        leaves: vec![left_branch()],
        create: Some(kind_action()),
        draft: Some(true),
    }
}

fn left_branch() -> LeftBranch {
    LeftBranch {
        host: s("github.com"),
        repository: s("tide/timer"),
        branch: s("orchard/t1-alarms-old"),
    }
}

fn sending_shown() -> SendingShown {
    SendingShown {
        id: s("s1"),
        tries: 1,
    }
}

pub fn sent(state: SendingState) -> SentPullRequest {
    let open = state == SendingState::Opened;
    SentPullRequest {
        shown: sending_shown(),
        state,
        result_id: s("r1"),
        stands: open.then_some(Stands::Open),
        host: s("github.com"),
        repository: s("tide/timer"),
        base: s("next"),
        branch: s("orchard/t1-alarms"),
        commit: s("c2"),
        title: s("Alarms"),
        sent_at: s(AT),
        let_be: state == SendingState::Half,
        left: vec![left_branch()],
        changed: false,
        onto: false,
        draft: open,
        before_yes: open,
        holds_accepted: !open,
        work: s("c1"),
        not_linked: false,
        allowed_by: open.then(|| s("Orchard opens a pull request by itself.")),
        wish: open.then(|| s("w1")),
        artifact_id: open.then(|| s("a1")),
        number: open.then_some(7),
        address: open.then(|| s("https://github.com/tide/timer/pull/7")),
        becomes: (state == SendingState::Half).then(|| Becomes {
            kind_id: s("orchard/pull-request"),
            title: s("Pull request"),
            opens: false,
            shown: None,
            by_itself: vec![merges()],
        }),
        problem: (state == SendingState::Half).then(|| s("Nobody knows.")),
    }
}

pub fn an_account() -> Account {
    account(AccountKind::Codex, Budget::Left, Starts::Ask, true)
}

pub fn change_facts() -> ChangeFacts {
    ChangeFacts {
        after_approval: None,
        accepted_result: Some(s("r")),
        after_ending: Some(Box::new(AfterAcceptance {
            ends_with: Some(s("r")),
            accept: vec![acceptance_effect()],
            only_accept: vec![],
            send: vec![],
            send_draft: vec![],
            nothing: s("Accepting sends nothing."),
            has_work: false,
        })),
        after_acceptance: Some(Box::new(AfterAcceptance {
            ends_with: None,
            accept: vec![acceptance_effect()],
            only_accept: vec![],
            send: vec![],
            send_draft: vec![],
            nothing: s("Accepting sends nothing."),
            has_work: false,
        })),
        merging: Some(s("The merge is in progress.")),
        pull_request: Some(sent(SendingState::Half)),
        wish: Some(Wish {
            id: s("w1"),
            by: WishBy::Lead,
            state: WishState::Asks,
            at: s(AT),
            why: Some(s("The team reads it there.")),
            problem: Some(s("No check ran on it.")),
            allowed: Some(true),
        }),
        said_no: Some(SaidNo {
            id: s("w0"),
            by: s("Drew"),
            at: s(AT),
            rule: Some(1),
            says: Some(s("Orchard opens a pull request by itself.")),
        }),
        left_out: Some(LeftOut {
            id: s("l-1"),
            phase_ids: vec![s("p-2")],
            by: s("Drew"),
            at: s(AT),
            sent: true,
        }),
        rest: Some(Rest {
            publication: 1,
            result_id: s("r-1"),
            phase_ids: vec![s("p-2")],
            last: Some(s("l-1")),
        }),
    }
}

/// A second change of a task, on top of the first one.
pub fn task_change(state: ChangeState) -> TaskChange {
    TaskChange {
        id: s("t-1-2"),
        title: s("Quiet hours on the phone"),
        stage: TaskStage::Open,
        state,
        says: s("Its result waits for you"),
        phase_ids: vec![s("p-4"), s("p-5")],
        facts: change_facts(),
        stands_on: Some(s("t-1-1")),
        out: Some(true),
    }
}

pub fn named_changes() -> NamedChanges {
    NamedChanges {
        changes: vec![named_change()],
        out: vec![ChangeOut {
            id: s("t-1-3"),
            title: s("Quiet hours on the watch"),
            says: s("Its pull request stays open, and nobody works on it."),
            pull_request: Some(8),
            unfinished: Some(true),
        }],
        if_starts: Some(s(
            "What you let start by itself counts for the new change too.",
        )),
        wrong: Some(s("Two changes are called “phone”.")),
    }
}

pub fn named_change() -> NamedChange {
    NamedChange {
        name: s("phone"),
        title: s("Quiet hours on the phone"),
        says: s("goes on"),
        id: Some(s("t-1-2")),
        stands_on: Some(s("Quiet hours in the settings")),
        anew: Some(true),
        accepted_steps: Some(vec![s("Build")]),
        merged: Some(true),
    }
}

pub fn full_task() -> Task {
    let task = task(full_design(), vec![phase(), full_phase()], vec![request()]);
    Task {
        merge_history: Some(vec![s("Pull request #4 merged.")]),
        checks_together: Some(vec![s("Verify")]),
        lead_by_hand: Some(vec![s("Build")]),
        checks_choice: Some(false),
        checks_under: Some(vec![s("Build")]),
        artifacts: vec![task_artifact()],
        starts_itself: Some(StartsItself {
            upcoming: Some(vec![step_plan()]),
            agents: Some(vec![PlannedAgent {
                same: Some(true),
                phase_id: s("p-1"),
                account_id: s("codex"),
                asks: Some(asks()),
            }]),
            number: 3,
            account_id: s("codex"),
            phase_ids: vec![s("p-1")],
            asks: Some(asks()),
            by: s("Drew"),
            at: s(AT),
            holds: true,
            tries: 3,
            tries_used: 1,
            says: s("Build starts by itself with Codex once “Alarms” is merged."),
            stuck: Some(s("Codex has reached its limit for now.")),
        }),
        starts_before: Some(StartsShown {
            number: 3,
            holds: true,
        }),
        change: change_facts(),
        changes: Some(vec![task_change(ChangeState::Yours)]),
        names_changes: Some(named_changes()),
        rules_rest: Some(rules_rest()),
        review_repairs: Some(vec![review_permissions::repair()]),
        drafts: Some(AllowsDrafts {
            reviews: Some(review_permissions::permission()),
            number: 1,
            says: s("As soon as the work of this task is handed in, Orchard opens it."),
            by: s("Drew"),
            at: s(AT),
        }),
        drafted_by: Some(s("Claude Code")),
        designing: Some(designing()),
        optional: Some(vec![optional()]),
        off_steps: Some(vec![off_step()]),
        suggested_models: Some(vec![suggested_model()]),
        came_from: Some(CameFrom {
            thread_id: s("h-1"),
            begins: s("Why is the export slow?"),
        }),
        review: Some(review()),
        rollouts: vec![rollout(RolloutState::Asks)],
        rollout_plans: Some(rollout_plans()),
        takes_out: vec![s(
            "This takes the flag “menu” out of the code. From then on the flag turns nothing off any more, and going back takes a new change.",
        )],
        change_reviews: Some(vec![change_review()]),
        ..task
    }
}

pub fn rollout_step(is: Option<StepIs>) -> RolloutStep {
    RolloutStep {
        share: s("10%"),
        lasts: s("1 day"),
        is,
    }
}

pub fn rollout_plan() -> RolloutPlan {
    RolloutPlan {
        flag: s("menu"),
        steps: vec![rollout_step(None)],
        says: s("Orchard moves “menu” by itself: 10% for 1 day."),
        missing: vec![s(
            "Link the number to this task. The schedule calls it /home/kim/errors.jsonl.",
        )],
        clean_up: s("14 days after everyone has it"),
        shown: Some(s("k1 k2")),
        before: Some(s("[\"o1\",\"left\",\"[4,2,0.0,true]\",2]")),
        not_enough: Some(s("orders that were made have to be sent again")),
        again: Some(s("o-1")),
        logs: Some(plan_logs()),
    }
}

pub fn plan_logs() -> PlanLogs {
    PlanLogs {
        artifact_id: s("a-4"),
        title: s("shop.log"),
        agents: vec![log_agent()],
    }
}

pub fn log_agent() -> LogAgent {
    LogAgent {
        account_id: s("claude"),
        gets_them: false,
        why_not: Some(s("It never starts without your tap.")),
    }
}

pub fn log_reading(says: LogsWere) -> LogReading {
    LogReading {
        share: s("10%"),
        says,
        at: s(AT),
        words: Some(s("Many orders have no address.")),
    }
}

pub fn rollout_logs() -> RolloutLogs {
    RolloutLogs {
        sign_in_notice: None,
        artifact_id: s("a-4"),
        title: s("shop.log"),
        account_id: s("codex"),
        used: 2,
        most: 6,
        gets_them: true,
        readings: vec![log_reading(LogsWere::Found)],
        asks: Some(asks()),
    }
}

pub fn rollout_plans() -> RolloutPlans {
    RolloutPlans {
        plans: vec![rollout_plan()],
        wrong: Some(s("The schedule of “menu” does not say “steps”.")),
    }
}

pub fn rollout_number(is: NumberIs) -> RolloutNumber {
    RolloutNumber {
        artifact_id: s("a-3"),
        title: s("errors.jsonl"),
        limits: s("good up to 0.1, off from 0.2, with 500 measured at least"),
        is: Some(is),
        value: Some(s("0.4 at worst, 900 measured")),
    }
}

pub fn rollout_move() -> RolloutMove {
    RolloutMove {
        action_id: s("x-1"),
        says: s("10% → off"),
        at: s(AT),
        seen: true,
        why: Some(s("errors.jsonl was 0.4")),
    }
}

pub fn rollout_asks() -> RolloutAsks {
    RolloutAsks {
        id: s("again 10%"),
        yes: Some(s("Begin again with 10%")),
    }
}

pub fn rollout(state: RolloutState) -> Rollout {
    Rollout {
        id: s("o-1"),
        artifact_id: s("a-2"),
        flag: s("menu"),
        state,
        share: Some(s("0%")),
        was: Some(s("10%")),
        steps: vec![rollout_step(Some(StepIs::Next))],
        now: s("It is off for everyone. Shall it begin again with 10%?"),
        numbers: vec![rollout_number(NumberIs::Crossed)],
        moves: vec![rollout_move()],
        clean_up: s("14 days after everyone has it"),
        says: s("Orchard moves “menu” by itself: 10% for 1 day."),
        by: s("Drew"),
        at: s(AT),
        paused: false,
        shown: s("[4,2,0.0,true]"),
        can: RolloutDoes::ALL.to_vec(),
        place_warning: Some(s("Orchard could not read “Production”.")),
        place_read_at: Some(s(AT)),
        since: Some(s(AT)),
        next_at: Some(s(AT)),
        asks: Some(rollout_asks()),
        not_enough: Some(s("orders that were made have to be sent again")),
        kept: Some(kept_for_person(KeptAt::Project)),
        logs: Some(rollout_logs()),
        end: Some(flag_end(StepIs::Next, PlaceIs::TakenBack)),
    }
}

pub fn flag_end(out_of_code: StepIs, is: PlaceIs) -> FlagEnd {
    FlagEnd {
        out_of_code,
        deleted: StepIs::Next,
        now: s("No code that runs asks for the flag any more. Delete it?"),
        asks: true,
        wrong: false,
        kept: false,
        over: false,
        can: EndDoes::ALL.to_vec(),
        shown: s("[4,2]"),
        keep_shown: s("keep-4"),
        places: vec![EndPlace {
            artifact_id: s("a-4"),
            title: s("production"),
            is,
            says: s("It runs release 7."),
        }],
        until: Some(s(AT)),
        at: Some(s(AT)),
        tells: Some(s("Take the flag “menu” out of the code.")),
        reads: Some(s("No, says its source.")),
        names: Some(vec![s("src/menu.rs")]),
        delete: Some(DeleteFlag {
            title: s("Delete the flag"),
            changes: s("The flag is no longer in the file."),
            protects: s("Other flags stay."),
            risk: Some(s("An edit of another program may be lost.")),
        }),
    }
}

pub fn log() -> Vec<LogLine> {
    vec![log_line(LogKind::Said)]
}

pub fn percent() -> KindInput {
    KindInput {
        name: s("percent"),
        title: s("Percent"),
        of: FieldType::Number,
        values: vec![],
        value_titles: BTreeMap::new(),
        entries: vec![],
        optional: false,
        starts_with: Some(s("percent")),
        values_from: None,
        at_least: Some(Scalar::Number(0.into())),
        at_most: Some(Scalar::Number(100.into())),
    }
}

pub fn passed() -> Condition {
    Condition {
        field: s("test"),
        is: Some(Scalar::Text(s("passed"))),
        at_least: None,
        at_most: None,
    }
}

pub fn kind() -> Kind {
    let field = |name: &str, title: &str, of, values: &[&str]| KindField {
        name: s(name),
        title: s(title),
        of,
        closed: of != FieldType::Text,
        values: values.iter().map(|value| s(value)).collect(),
        value_titles: values
            .iter()
            .map(|one| (s(one), one.replace('_', " ")))
            .collect(),
    };
    Kind {
        id: s("example/switch-file"),
        version: s("1.0.0"),
        title: s("Switch in a file"),
        description: s("One switch of a program that stands in a JSON file on this computer."),
        folder: s("/Users/you/artifact-types/switch-file"),
        own: false,
        command: s("node ./main.mjs"),
        reaches: vec![s(
            "Reads and writes the files that you name, and nothing else.",
        )],
        rename: None,
        shown: s("f1"),
        finds: vec![KindFinds {
            says: s("The full path of its file"),
            example: s("/home/kim/shop/new-menu.switch.json"),
            starts: vec![s("/")],
        }],
        fields: vec![
            field("percent", "People who get it", FieldType::Number, &[]),
            field("test", "Test", FieldType::Choice, &["passed", "failed"]),
        ],
        entries: vec![KindEntry {
            name: s("remark"),
            title: s("Remark"),
        }],
        events: vec![KindEvent {
            name: s("test_failed"),
            says: s("The test failed"),
            suggests: How::Wake,
        }],
        actions: vec![kind_action()],
        moments: vec![s("result_accepted")],
        creates: false,
        has_panel: true,
        contains: true,
        changed: vec![s("main.mjs")],
        people: vec![ChosenPerson {
            id: s("kim"),
            name: s("Kim"),
        }],
        everyone: false,
        icon: Some(s("switch")),
        token: Some(s("switch-login token")),
        agreed_at: Some(s(AT)),
        yes_at: Some(s(AT)),
        why: Some(s("It got no token.")),
        uses: vec![KindUse {
            id: s("a-1"),
            says: s("new-menu"),
            artifact_id: Some(s("a-1")),
        }],
        copied_from: Some(s("/Users/drew/code/switch-file")),
        newer: None,
        settings: vec![KindSetting {
            name: s("column"),
            title: s("Column for a review"),
            value: Scalar::Text(s("Review")),
            from: Some(FromYou::Everywhere),
        }],
        over: Some(KindOverride {
            number: 2,
            text: s(OVERRIDE),
            changes: vec![s("“Change how many people get it” is called “Turn it up”.")],
            rests: vec![override_problem()],
            unused_places: vec![s("shop/old")],
            by: s("Drew"),
            at: s(AT),
        }),
        parts: Some(KindParts {
            title: s("Check"),
            outcomes: [(s("timed_out"), s("ran out of time"))].into(),
        }),
        place: Some(KindPlace {
            title: s("Folder"),
            example: s("shop/menu"),
        }),
    }
}

pub fn override_problem() -> OverrideProblem {
    OverrideProblem {
        at: s("Line 4, defaults, actions, set_percent"),
        why: s("The artifact type has no action `set_percent`"),
    }
}

pub fn rule_look() -> RuleLook {
    RuleLook {
        decision: "Only you.".into(),
        rule: "Your choice.".into(),
    }
}

pub fn override_look() -> OverrideLook {
    OverrideLook {
        problems: vec![override_problem()],
        changes: vec![s("“Change how many people get it” is called “Turn it up”.")],
        at_once: vec![TaskAtOnce {
            task_id: s("t-1"),
            title: s("New menu"),
        }],
    }
}

pub fn kind_action() -> KindAction {
    KindAction {
        name: s("set_percent"),
        title: s("Change how many people get it"),
        says: s("Writes the new number into the file."),
        input: vec![percent()],
        changes: s("{percent} % of the people get it."),
        protects: s("The switch still says what it said when you looked."),
        suggests: vec![passed()],
        always: vec![passed()],
        possible_if: vec![passed()],
        seen_by_others: true,
        can_be_undone: true,
        choices: vec![KindChoice {
            name: s("when_tested"),
            title: s("When it is tested"),
            says: s("Once the test passed."),
            conditions: vec![passed()],
        }],
        shown: s("f1"),
        fixed: vec![FixedInput {
            name: s("why"),
            title: s("Why"),
            value: Scalar::Text(s("For {version}")),
            value_title: Some(s("for {version}")),
        }],
        starts: vec![InputValue {
            name: s("percent"),
            value: Scalar::Number(20.into()),
        }],
        from: [
            (s("title"), FromYou::Everywhere),
            (s("who"), FromYou::Place),
        ]
        .into(),
        can_ask: true,
        stands_in_for: Some(s("Turn it off")),
        unsure: Some(s("Nobody knows for sure where this is.")),
        unprotected: Some(s(
            "“Turn it up” then happens with whatever is there when it runs.",
        )),
        rests: Some(s("The artifact type has no action `set_percent`.")),
        only_you: Some(true),
        risk: Some(s("If another program writes the file, one change is lost.")),
        later: Some(KindLater {
            minutes: 60,
            part: Some(s("roll-out")),
        }),
    }
}

pub fn kinds() -> Kinds {
    Kinds {
        refused: vec![refused(FolderKind::Kind)],
        missing: vec![s("example/letter")],
        attached: vec![Kind {
            newer: Some(Box::new(kind())),
            ..kind()
        }],
        folder: s("/Users/you/orchard/artifact-types"),
    }
}

pub fn found() -> Found {
    Found {
        found: vec![found_artifact()],
        problems: vec![s(
            "Switch in a file could not find it. There is no such file.",
        )],
        hints: vec![s("Switch in a file: The path has to name a file.")],
    }
}

pub fn found_artifact() -> FoundArtifact {
    FoundArtifact {
        kind_id: s("example/switch-file"),
        theirs: s("/home/kim/shop/new-menu.switch.json"),
        title: s("New menu"),
        link: Some(s("https://shop.test/new-menu")),
        place: Some(s("shop/menu")),
        artifact_id: Some(s("artifact-1")),
    }
}

pub fn artifact_summary(state: ArtifactState) -> ArtifactSummary {
    ArtifactSummary {
        id: s("artifact-1"),
        kind_id: s("example/switch-file"),
        theirs: s("/home/kim/shop/new-menu.switch.json"),
        kind: s("Switch in a file"),
        title: s("New menu"),
        state,
        reading: 3,
        fields: vec![artifact_field()],
        steps: vec![artifact_step()],
        links: vec![artifact_link()],
        asks: 1,
        unseen: 2,
        icon: Some(s("switch")),
        link: Some(s("https://shop.test/new-menu")),
        place: Some(s("shop/new")),
        version: Some(s("9c1d")),
        acts_as: Some(s("kim")),
        read_at: Some(s(AT)),
        why: Some(s("The file cannot be read as JSON.")),
        why_since: Some(s(AT)),
    }
}

pub fn artifact_field() -> ArtifactField {
    ArtifactField {
        name: s("test"),
        title: s("Test"),
        of: FieldType::Choice,
        value: Some(Scalar::Text(s("passed"))),
        value_title: Some(s("went well")),
        tone: Some(Tone::Good),
    }
}

pub fn artifact_step() -> ArtifactStep {
    ArtifactStep {
        title: s("Tested"),
        reached: true,
        shows: Some(s("test")),
    }
}

pub fn artifact_link() -> ArtifactLink {
    ArtifactLink {
        lead: Some(vec![acts_then()]),
        worker: Some(vec![acts_then()]),
        confirm_ends_yes: None,
        unlink_ends_yes: None,
        id: s("link-1"),
        task_id: s("t-1"),
        role: s("The switch of the new menu"),
        wants: vec![Wanted {
            event: s("test_failed"),
            how: How::Wake,
        }],
        by: ActionBy::Agent,
        confirmed: false,
        number: 1,
        phase_id: Some(s("p-1")),
        by_itself: Some(vec![acts_then()]),
        made_by: Some(made_by()),
        access: None,
    }
}

pub fn made_by() -> MadeBy {
    MadeBy {
        artifact_id: s("artifact-2"),
        artifact: s("Old menu"),
        action: s("Try it again"),
    }
}

pub fn would_act() -> WouldAct {
    WouldAct {
        ends_yes: None,
        by_itself: vec![acts_then()],
        lead: vec![merges()],
        worker: vec![acts_then()],
    }
}

fn merges() -> ActsThen {
    ActsThen {
        decision: None,
        task_id: None,
        asks_to_merge: None,
        waits_for_link: None,
        asks: None,
        action: s("merge"),
        title: s("Merge"),
        shown: s("c04d"),
        who: None,
        permission: None,
    }
}

pub fn acts_then() -> ActsThen {
    ActsThen {
        decision: None,
        task_id: None,
        asks_to_merge: None,
        waits_for_link: None,
        asks: None,
        action: s("set_percent"),
        title: s("Change the switch"),
        shown: s("3f9a"),
        who: None,
        permission: None,
    }
}

pub fn artifact_entry() -> ArtifactEntry {
    ArtifactEntry {
        id: s("r1"),
        sort: s("Remark"),
        text: s("Why so slow?"),
        edited: false,
        ours: false,
        by: Some(s("Kim")),
        by_id: Some(s("kim")),
        at: Some(s(AT)),
        link: Some(s("https://shop.test/new-menu#r1")),
        older_version: Some(s("8b0c")),
        place: Some(s("src/menu.ts:12")),
        reply_to: Some(s("r0")),
    }
}

pub fn artifact_news() -> ArtifactNews {
    ArtifactNews {
        id: 7,
        event: s("test_failed"),
        says: s("The test failed"),
        at: s(AT),
        reading: 3,
        version: Some(s("9c1d")),
        was: Some(Scalar::Text(s("went well"))),
        is: Some(Scalar::Text(s("failed"))),
        entry: Some(artifact_entry()),
        action_id: Some(s("x-1")),
        request: Some(AskedNews {
            action_id: s("action-1"),
            title: s("Change how many people get it"),
            state: AskedState::Failed,
            also: vec![s("smoke")],
            why: Some(s("last_try")),
            part: Some(s("roll-out")),
            outcome: Some(s("timed_out")),
            link: Some(s("https://shop.test/jobs/2")),
            asked_for: Some(s("8b0c")),
        }),
    }
}

pub fn artifact() -> Artifact {
    Artifact {
        summary: artifact_summary(ArtifactState::Known),
        entries: vec![artifact_entry()],
        more: true,
        news: vec![artifact_news()],
        can: kind().actions,
        actions: vec![artifact_action(ActionState::Did)],
        rules: vec![RuleHere {
            decision: Some(s("Only you.")),
            missing: None,
            project_id: s("pr-1"),
            task_id: s("t-1"),
            number: 1,
            action: s("set_percent"),
            who: WhoMay::ByItself,
            says: s(
                "Orchard does “Change how many people get it” by itself, as soon as “Test” is “passed”. It does it for exactly the version that it checked, and once for each version.",
            ),
            conditions: vec![ConditionHere {
                says: s("“Test” is “passed”"),
                holds: Some(true),
            }],
            waits_for: vec![NeededHere {
                title: s("Test"),
                needs: s("“passed”"),
                is: Some(s("failed")),
            }],
            from: Some(FromYou::Place),
            rests: Some(s("The project is paused.")),
            kept: Some(kept_for_person(KeptAt::Initiative)),
        }],
        kept: vec![kept_for_person(KeptAt::Space)],
        kind_fields: kind().fields,
        contains: vec![ChangeThere {
            task_id: s("t-1"),
            version: s("a1b2c3d4e5f60718293a4b5c6d7e8f9001122334"),
            is: ContainsIt::Yes,
            says: s("Deployment 7 has it."),
            link: Some(s("https://shop.test/deployments/7")),
        }],
        data: s(r#"{"history":[5,10],"file":"https://shop.test/changes"}"#),
        data_links: Some(vec![s("https://shop.test/changes")]),
        rules_rest: vec![rules_rest()],
        panel: Some(PanelAt {
            address: s("p1"),
            version: s("f1"),
        }),
        began_again_at: Some(s(AT)),
        place_before: Some(s("shop/old")),
        by_itself: Some(vec![acts_then()]),
        after_draft: Some(AfterDraft {
            still: true,
            before_update: None,
            again: 1,
            by_itself: vec![
                acts_then(),
                ActsThen {
                    who: Some(WhoMay::Lead),
                    ..merges()
                },
            ],
        }),
        merge_offer: Some(MergeOffer {
            reviews: None,
            number: 4,
            task_id: s("t1"),
            waiting: Some(s("Waiting for checks.")),
            notice: None,
            withdraw: Some(1),
        }),
        hold: Some(MergeHold {
            taken_back: None,
            by_itself: Some(true),
            after_hold: Some(s(
                "Without the hold it merges by itself once checks and reviews are good.",
            )),
            stop_at: Some(s("https://example.org/changes/7")),
            unknown: false,
            under_way: true,
            own: Some(OwnHold {
                number: 7,
                by: s("Kim"),
                at: s(AT),
                on: Some(s("The card")),
            }),
            there: Some(s("the label “hold”, set by lee")),
        }),
    }
}

pub fn artifact_action(state: ActionState) -> ArtifactAction {
    ArtifactAction {
        id: s("action-1"),
        artifact_id: s("artifact-1"),
        artifact: s("New menu"),
        action: s("set_percent"),
        title: s("Change how many people get it"),
        input: vec![InputValue {
            name: s("percent"),
            value: Scalar::Number(25.into()),
        }],
        changes: s("25 % of the people get it."),
        protects: s("The switch still says what it said when you looked."),
        version: s("9c1d"),
        state,
        by: ActionBy::Agent,
        at: s(AT),
        seen_by_others: true,
        can_be_undone: true,
        acts_as: Some(s("kim")),
        risk: Some(s("If another program writes the file, one change is lost.")),
        task_id: Some(s("t-1")),
        why: Some(s("The test passed.")),
        decided_by: Some(s("Drew")),
        rule: Some(s(
            "Orchard does “Change how many people get it” by itself, as soon as “Test” is “passed”. It does it for exactly the version that it checked, and once for each version.",
        )),
        decided_at: Some(s(AT)),
        ended_at: Some(s(AT)),
        says: Some(s("25 % of the people get it now.")),
        made: Some(s("artifact-2")),
        again_of: Some(s("action-0")),
        tried_again: matches!(state, ActionState::Unsure).then_some(true),
        merge_stopped: matches!(state, ActionState::Outdated).then_some(true),
        request: Some(asked_outside(AskedState::Failed)),
        same_as: Some(s("Give it to everybody")),
    }
}

pub fn asked_outside(state: AskedState) -> AskedOutside {
    AskedOutside {
        state,
        also: vec![s("smoke")],
        tries: vec![AskedOnce {
            action_id: s("action-1"),
            at: s(AT),
            state,
            why: Some(AskedWhy::Flaky),
            outcome: Some(s("timed_out")),
            link: Some(s("https://shop.test/jobs/1")),
        }],
        why: Some(AskedWhy::Flaky),
        part: Some(s("roll-out")),
        outcome: Some(s("timed_out")),
        link: Some(s("https://shop.test/jobs/1")),
        since: Some(s(AT)),
        until: Some(s(AT)),
        next_at: Some(s(AT)),
        retry_waits: None,
        stopped: Some(AskedStop::LastTry),
        happened_to: Some(s("9c1e")),
    }
}

pub fn action_rule() -> ActionRule {
    ActionRule {
        save_again: None,
        kind_id: s("example/switch-file"),
        action: s("set_percent"),
        title: s("Change how many people get it"),
        who: WhoMay::ByItself,
        conditions: vec![passed()],
        input: vec![InputLimit {
            name: s("percent"),
            is: None,
            from: Some(s("percent")),
            step: Some(Scalar::Number(10.into())),
            at_least: None,
            at_most: Some(Scalar::Number(50.into())),
        }],
        says: s(
            "Orchard does “Change how many people get it” by itself, as soon as “Test” is “passed”. It does it for exactly the version that it checked, and once for each version.",
        ),
        by: s("Drew"),
        at: s(AT),
        number: 1,
        task_id: Some(s("t-1")),
        artifact_id: Some(s("artifact-1")),
        every_hours: Some(24),
        when: Some(s("when_tested")),
        again: Some(Again {
            tries: 3,
            minutes: 5,
        }),
        rests: Some(s("The files of its artifact type have changed.")),
        kept: Some(kept_for_person(KeptAt::Space)),
    }
}

pub fn may_create() -> MayCreate {
    MayCreate {
        number: 2,
        choices: vec![CreateChoice {
            shown: s("mark"),
            who: WhoMay::Worker,
            draft: true,
            words: false,
            says: s("If the worker of a task asks for it, Orchard opens its pull request."),
        }],
        now: Some(MayCreateNow {
            shown: s("mark"),
            number: 2,
            who: WhoMay::Worker,
            draft: true,
            words: false,
            says: s("If the worker of a task asks for it, Orchard opens its pull request."),
            by: s("Kim"),
            at: s(AT),
            rests: Some(s("This project is paused.")),
            kept: Some(kept_for_person(KeptAt::Project)),
        }),
        why: Some(s("Nobody opens anything there.")),
    }
}

pub fn may_draft() -> MayDraft {
    MayDraft {
        says: Some(s(
            "As soon as the work of this task is handed in, Orchard opens it.",
        )),
        shown: Some(s("mark")),
        why: Some(s("GitHub does not answer.")),
        after_yes: Some(true),
        kept: Some(KeptForPerson {
            action: KeptAction::Push,
            says: s("Pushing a commit always needs a person in “Shop”."),
            ..kept_for_person(KeptAt::Project)
        }),
    }
}

pub fn rules() -> Rules {
    Rules {
        rules: vec![action_rule()],
        everywhere: vec![RuleEverywhere {
            kind_id: s("example/switch-file"),
            action: s("set_percent"),
            title: s("Turn it up"),
            who: WhoMay::Worker,
            says: s(
                "The worker of a linked task may do “Turn it up” everywhere without asking you.",
            ),
            place: Some(s("shop/menu")),
        }],
    }
}

pub fn task_artifact() -> TaskArtifact {
    TaskArtifact {
        conversations: Some(vec![review_conversation()]),
        conversation_count: Some(1),
        conversations_unread: Some(false),
        proposal: Some(TaskAccess {
            shown: s("as-shown"),
            comment: Some(false),
            change: Some(true),
        }),
        link_id: s("link-1"),
        artifact: artifact_summary(ArtifactState::Known),
        held: vec![artifact_news()],
        waiting: vec![artifact_news()],
        asks_again: true,
    }
}

pub fn phase_wait() -> PhaseWait {
    PhaseWait {
        on: vec![WaitsOn {
            artifact_id: s("artifact-1"),
            title: s("New menu"),
            events: vec![s("test_failed")],
        }],
        since: s(AT),
        until: s(AT),
        ends_at: Some(s(AT)),
        ended: Some(s("New menu is gone.")),
        needs_tap: Some(s("Codex starts nothing by itself.")),
    }
}

pub fn suggested_model() -> SuggestedModel {
    SuggestedModel {
        step: s("Review"),
        model: s("small"),
        account_id: None,
    }
}
