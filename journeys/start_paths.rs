/// Who said yes to what begins there.
pub enum Way {
    /// The owner taps, and the page names what it starts.
    Tap,
    /// The owner said yes before, to exactly this task.
    Before,
    /// Nobody did. The case here with this name shows that nothing begins on a Claude plan.
    ByItself(&'static str),
    /// It goes on with the run or the agent that has its yes. The case with this name shows that it is
    /// that one.
    Same(&'static str),
    /// It begins nothing. It asks what may start, or does it for those here that call it.
    Helps,
    /// The demo plays the owner. Every agent there is a script, also on its Claude plan.
    Demo,
    /// Something else has the same name, and no agent starts there.
    Unrelated,
}
use Way::*;

const NEWS: Way = ByItself("news_that_an_agent_waited_for_starts_nothing");
const REVIEWS: Way = ByItself("a_yes_to_build_does_not_let_a_review_start_a_claude_plan");
const LOGS: Way = ByItself("allowing_a_provider_to_read_logs_does_not_start_a_claude_plan");
const LIMIT: Way = ByItself("the_end_of_a_limit_starts_nothing");
const LEAD: Way = ByItself("a_question_starts_no_lead");
const INTERRUPT: Way = Same("an_interrupt_lets_the_agent_that_the_owner_named_go_on_once");

/// **Whoever adds a way to start says here who said yes to it.** One without a yes gets a case below.
/// In the Host these begin a run or call what a tap of the owner calls, and in the store they make one or
/// name who asks. The core refuses a Claude plan to everybody but the owner, so nothing else may call in
/// their name.
pub const WAYS: &[(&str, Way)] = &[
    ("host/orchard/begin::begin_with_lead", Tap),
    ("host/owner::routes", Tap),
    ("host/orchard/owner::begin_with_lead", Tap),
    ("host/orchard/owner::start_review", Tap),
    ("host/orchard/owner::start_thread", Tap),
    ("host/orchard/owner::write_in_thread", Tap),
    ("host/orchard/owner::write_to_lead", Tap),
    ("host/orchard/owner::start", Tap),
    ("host/orchard/owner::resume", Tap),
    ("host/orchard/owner::ask_lead", Tap),
    ("host/orchard/owner::add_note", Tap),
    ("host/orchard/reviews::begin_review", Tap),
    ("host/orchard/threads::begin_thread", Tap),
    ("host/orchard/threads::write_there", Tap),
    ("host/orchard/threads::interrupt_there", Tap),
    ("host/orchard/beforehand::hand_to", Before),
    ("host/orchard/beforehand::continue_one", NEWS),
    (
        "host/orchard/review_requests::start_reading_reviews",
        REVIEWS,
    ),
    ("host/orchard/review_requests::repair_review", REVIEWS),
    ("store/review_repairs::begin_review_repair", REVIEWS),
    ("store/review_repairs::leave_repair", Helps),
    ("store/review_repairs::authorized", REVIEWS),
    ("store/review_requests::approve", REVIEWS),
    ("store/review_requests::may_start", REVIEWS),
    ("store/review_requests::begin_review", REVIEWS),
    ("host/orchard/limits::go_on_one", LIMIT),
    ("host/orchard/log_readers::begin_to_read", LOGS),
    ("host/orchard/lead::try_wake_lead", LEAD),
    ("host/orchard/interrupts::go_on", INTERRUPT),
    (
        "host/orchard/disk_room::goes_on_waiting",
        Same("a_start_that_waits_for_room_is_the_one_that_the_owner_tapped"),
    ),
    ("host/orchard/runs::launch", Helps),
    ("host/orchard/beforehand::start_what_is_approved", Helps),
    ("host/orchard/demo/story::ask_lead", Demo),
    ("host/orchard/demo/story::play_phases", Demo),
    ("host/orchard/demo/story::go_on", Demo),
    ("host/orchard/demo/story::start", Demo),
    ("host/orchard/demo/story::talk", Demo),
    ("host/orchard/demo/story::tell", Demo),
    ("host/orchard/previews::hold_preview", Unrelated),
    (
        "host/orchard/runs::a_refused_call_still_reached_orchard",
        Unrelated,
    ),
    ("store/begin::begin_with_lead", Tap),
    ("store/leads::ask_lead", Tap),
    ("store/reviews::create_review", Tap),
    ("store/talk::tell_lead", Tap),
    ("store/threads::may_start", Tap),
    ("store/threads::start_thread", Tap),
    ("store/threads::tell_thread", Tap),
    ("store/workers::resume", Tap),
    ("store/workers::start_first", Tap),
    ("store/beforehand::start_approved", Before),
    ("store/artifact_links::continue_awaited", NEWS),
    ("store/limits::go_on_after_limit", LIMIT),
    ("store/log_readers::may_ever", LOGS),
    ("store/log_readers::may_dispatch", LOGS),
    ("store/log_readers::begin", LOGS),
    ("store/leads::may_take", LEAD),
    ("store/leads::start_lead", LEAD),
    ("store/leads::start_or_not", LEAD),
    ("store/interrupts::give", Tap),
    ("store/interrupts::begin", INTERRUPT),
    ("store/artifact_links::held_by_budget", Helps),
    ("store/artifact_links::on_news", Helps),
    ("store/artifact_links::take_news", Helps),
    ("store/beforehand::add", Helps),
    ("store/leads::next_run", Helps),
    ("store/leads::start", Helps),
    ("store/leads::start_no_lead", Helps),
    ("store/leads::withdraw_refused", Helps),
    ("store/limits::goes_on_after_pause", Helps),
    ("store/needs_person::goes_on_then", Helps),
    ("store/pauses::starts_for", Helps),
    ("store/projects::dispatch", Helps),
    ("store/projects::choose_lead", Helps),
    ("store/read::phases", Helps),
    ("store/workers::first_worker", Helps),
    ("store/workers::follow", Helps),
    ("store/workers::hand_over", Helps),
    ("store/workers::replace", Helps),
    // Asker here names the caller of an artifact action. No agent starts.
    ("store/action_rules::actions_without_owner", Unrelated),
    ("store/action_rules::allowed", Unrelated),
    ("store/action_rules::rules_for_card", Unrelated),
    // There `follow` finds the pull request that a later commit goes onto.
    ("store/sendings::send", Unrelated),
    ("store/sendings::send_by_rule", Unrelated),
    ("store/talk::say", Unrelated),
];
