use orchard_core::needs_person::Action;

/// What a method of the store that needs no tap does about this.
pub enum ByItself {
    /// It does this, so it asks first, in the same transaction.
    Asks(&'static [Action]),
    /// Why nothing happens by it that a person could want to do themselves.
    No(&'static str),
}

const NO_START: ByItself = ByItself::No("an agent that runs already, and nothing starts by it");
const SAYS: ByItself = ByItself::No("writes down what happened, and nothing happens by it");
const GIVES: ByItself = ByItself::No("gives something to the owner");
const LOOKS: ByItself = ByItself::No("only reads what is outside");
const WAITS: ByItself = ByItself::No("starts nothing. Whoever starts for it asks");

pub const BY_ITSELF: &[(ByItself, &[&str])] = &[
    (
        ByItself::Asks(&[Action::Start]),
        &[
            "start_is_kept",
            "start_approved",
            "begin_review",
            "begin_review_repair",
            "may_read_reviews",
            "continue_awaited",
            "go_on_after_limit",
            "start_lead",
        ],
    ),
    (
        ByItself::Asks(&[Action::Accept]),
        &["accept_as_lead", "accept_by_checks"],
    ),
    (
        ByItself::No("checks for a past reply and fences an overdue run"),
        &["prior_reply"],
    ),
    // Opening one pushes first, so each of these asks both.
    (
        ByItself::Asks(&[Action::Push, Action::Open]),
        &["send_by_rule", "send_on_by_rule", "may_push", "may_ask"],
    ),
    // What it is follows from the artifact type and the action.
    (
        ByItself::Asks(&[Action::Answer, Action::Merge, Action::Flag, Action::Outside]),
        &["begin_by_rule", "prepare_action", "send_prepared"],
    ),
    (
        ByItself::Asks(&[Action::Merge, Action::Outside]),
        &["may_still_merge"],
    ),
    (ByItself::Asks(&[Action::Answer]), &["send_review_answer"]),
    (GIVES, &["refer_review"]),
    (
        ByItself::No("only the assessment, never an action"),
        &["reviews_to_read", "assess_reviews"],
    ),
    (ByItself::Asks(&[Action::Flag]), &["may_still_move"]),
    (ByItself::Asks(&[Action::Flag, Action::Start]), &["move_on"]),
    (
        ByItself::No("always gets a blocker, because Orchard replaces no worker"),
        &["replace"],
    ),
    (
        ByItself::No("the owner confirmed both actions for this one change"),
        &["begin_confirmed", "send_confirmed"],
    ),
    (
        ByItself::No("the owner's own tap, a moment later"),
        &["send_tapped", "start_interrupted", "may_still_delete"],
    ),
    (
        ByItself::No("checks of the project that the owner set up, inside Orchard"),
        &["next_check", "start_check", "end_check"],
    ),
    (
        ByItself::No("the branch in the owner's own repository, for a result that they accepted"),
        &["record_given"],
    ),
    (
        ByItself::No("a table of the first trial, before there were tasks"),
        &["advance_design", "approve_implementation", "acknowledge"],
    ),
    (
        ByItself::No("only takes away"),
        &[
            "ask_no_more",
            "limit_choice_is_over",
            "runs_known_as",
            "rule_ended",
            "stopped_sending",
            "forget_by_use",
            "person_is_unknown",
            "end_interrupt",
            "observe_merge",
            "withhold_comparison",
        ],
    ),
    (
        WAITS,
        &[
            "ask",
            "wait_for",
            "end_waits",
            "next_try_waits",
            "wait_for_request_checks",
            "offer_result",
            "plan",
            "interpret",
            "keep_look",
            "wake_threads",
            "news_for_lead",
            "talk_for_lead",
        ],
    ),
    (
        GIVES,
        &[
            "give_unreadable",
            "hand_up_result",
            "hand_up_overdue",
            "pass_up",
            "lead_does_not_start",
            "start_no_lead",
            "wait_for_owner",
            "ask_what_is_left",
            "wish_to_create",
            "propose",
            "write_design",
            "propose_action",
            "keep_proposals",
            "leave_draft",
            "reply_to_owner",
            "interrupt_is_over",
        ],
    ),
    (
        LOOKS,
        &[
            "begin_look",
            "read_again",
            "end_first_look",
            "deployment_kinds",
            "forget_reads",
            "renew_reader",
            "looked",
            "saw_flag",
            "watch_flag_end",
            "report_flags",
            "stands",
            "report",
            "cannot_read",
            "link_sending",
            "found_elsewhere",
            "begin_moment",
            "forget_moments",
            "moment_failed",
            "moment_was_not_told",
        ],
    ),
    (
        NO_START,
        &[
            "lease",
            "save",
            "fence",
            "confirm_stopped",
            "admit",
            "begins_now",
            "begin_call",
            "repeat_save",
            "keep_feedback",
            "attach",
            "finish_review",
            "finish_lead",
            "link_for_agent",
            "decide_agent",
            "begin_anew",
        ],
    ),
    (
        SAYS,
        &[
            "rule_did_not_start",
            "merge_interrupted",
            "answer_logs",
            "end_action",
            "cut_off_actions",
            "sent",
            "see_news",
            "see_thread",
            "deleted",
            "end_old_drafts",
            "know_account",
            "observed_person",
            "observed_name",
            "save_account",
            "name_conversation",
            "conversation_asks_for",
            "read_its_brief",
            "brief_arrived",
            "brief_may_be_gone",
            "finished_conversations",
            "conversation_gone",
            "keep_left_running",
            "reach",
            "record_kept",
            "name_model",
            "runs_for",
            "record_process",
            "end_run_for",
            "add_to_end",
            "set_aside",
            "log_steps",
        ],
    ),
];
