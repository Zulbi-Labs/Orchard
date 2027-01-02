// Guards rights, tap, leaves, data: the approval names all the work it releases, and it happens once
use super::*;
use crate::{
    automatic_writes::{BY_ITSELF, ByItself},
    start_paths::{WAYS, Way},
};
use orchard_core::needs_person::Action;
use std::{collections::BTreeSet, thread::sleep, time::Duration};

#[derive(Clone, Copy, Debug, Ord, PartialOrd, Eq, PartialEq)]
enum Case {
    Start,
    Finish,
    Open,
    Resume,
    Comment,
    Change,
    Flag,
    Merge,
    Ready,
    Earlier,
    Lower,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Hold {
    Now,
    Paused,
    Condition,
    Unreadable,
    Failed,
    Label,
    Objection,
    Possible,
    Already,
    OtherPlace,
    UnknownPlace,
}

impl Hold {
    pub(super) fn pause(self, host: &Orchard, project: &str) {
        if self == Self::Paused {
            pause(host, project);
        }
    }

    pub(super) fn rule(self, host: &Orchard, action: &str) -> Value {
        let mut rule = rule_by_itself(host, action);
        if self == Self::Condition {
            rule["conditions"]
                .as_array_mut()
                .unwrap()
                .push(json!({"field":"approvals","atLeast":2}));
        }
        rule
    }

    pub(super) fn release(self, host: &Orchard, project: &str) {
        if self == Self::Paused {
            let page = host.get(&format!("/api/projects/{project}/pause"));
            let starts: Vec<_> = page["starts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|one| json!({"phaseId":one["phaseId"],"approval":one["approval"]}))
                .collect();
            host.tap(
                &format!("/api/projects/{project}/go-on"),
                &json!({"pause":page["newest"],"starts":starts}),
            );
        }
    }

    pub(super) fn before_pull(self, host: &Orchard, desk: &Desk, look: &str) {
        host.tap(look, &json!({}));
        if self == Self::Unreadable {
            fs::rename(desk.github.join("all"), desk.github.join("all.away")).unwrap();
            let _ = host.try_tap(look, &json!({}));
        }
        let fields = match self {
            Self::Failed => json!({"checked":false,"checks":"failed"}),
            Self::Label => json!({"on_hold":true,"held_by":"a label"}),
            Self::Objection => json!({"against":1,"approvals":0}),
            _ => return,
        };
        fs::write(desk.github.join("kind-checks"), json!([fields]).to_string()).unwrap();
        host.tap(look, &json!({}));
    }

    pub(super) fn release_pull(self, host: &Orchard, project: &str, desk: &Desk, look: &str) {
        if self == Self::Condition {
            at_github(desk, |one| one["extra"]["approvals"] = 2.into());
        }
        if self == Self::Unreadable {
            fs::rename(desk.github.join("all.away"), desk.github.join("all")).unwrap();
        }
        if self == Self::Failed {
            fs::write(
                desk.github.join("kind-checks"),
                json!([{"checked":true,"checks":"passed"}]).to_string(),
            )
            .unwrap();
        }
        if matches!(self, Self::Label | Self::Objection) {
            fs::write(desk.github.join("kind-checks"), "[{}]").unwrap();
        }
        self.release(host, project);
        host.tap(look, &json!({}));
    }
}

fn inventory(writes: &[(ByItself, &[&str])]) -> BTreeSet<Case> {
    use Case::*;
    let mut rows = BTreeSet::new();
    for (path, way) in WAYS {
        match way {
            Way::Before => {
                assert!(matches!(
                    *path,
                    "host/orchard/beforehand::hand_to" | "store/beforehand::start_approved"
                ));
                rows.insert(Start);
            }
            Way::ByItself(test) | Way::Same(test) => {
                assert!(!test.is_empty());
                // The trigger for each is independent of publishing a design.
                match *path {
                    "host/orchard/beforehand::continue_one"
                    | "store/artifact_links::continue_awaited"
                    | "host/orchard/limits::go_on_one"
                    | "store/limits::go_on_after_limit"
                    | "host/orchard/log_readers::begin_to_read"
                    | "store/log_readers::may_ever"
                    | "store/log_readers::may_dispatch"
                    | "store/log_readers::begin"
                    | "host/orchard/lead::try_wake_lead"
                    | "store/leads::may_take"
                    | "store/leads::start_lead"
                    | "store/leads::start_or_not"
                    | "host/orchard/interrupts::go_on"
                    | "store/interrupts::begin"
                    | "host/orchard/review_requests::start_reading_reviews"
                    | "host/orchard/review_requests::repair_review"
                    | "store/review_repairs::begin_review_repair"
                    | "store/review_repairs::authorized"
                    | "store/review_requests::approve"
                    | "store/review_requests::may_start"
                    | "store/review_requests::begin_review"
                    | "host/orchard/disk_room::goes_on_waiting" => {}
                    new => panic!("Can an approval release {new}?"),
                }
            }
            Way::Tap | Way::Helps | Way::Demo | Way::Unrelated => {}
        }
    }
    for (right, writers) in writes {
        if let ByItself::No(why) = right {
            assert!(!why.is_empty());
            for writer in *writers {
                match *writer {
                    "begin_confirmed" | "send_confirmed" => {
                        rows.insert(Ready);
                        rows.insert(Earlier);
                    }
                    // The quiet approval must leave all outside receipts and starts unchanged.
                    "prior_reply"
                    | "replace"
                    | "send_tapped"
                    | "start_interrupted"
                    | "may_still_delete"
                    | "next_check"
                    | "start_check"
                    | "end_check"
                    | "record_given"
                    | "advance_design"
                    | "approve_implementation"
                    | "acknowledge"
                    | "ask_no_more"
                    | "limit_choice_is_over"
                    | "runs_known_as"
                    | "rule_ended"
                    | "stopped_sending"
                    | "forget_by_use"
                    | "person_is_unknown"
                    | "end_interrupt"
                    | "observe_merge"
                    | "withhold_comparison"
                    | "ask"
                    | "wait_for"
                    | "end_waits"
                    | "next_try_waits"
                    | "wait_for_request_checks"
                    | "offer_result"
                    | "plan"
                    | "interpret"
                    | "keep_look"
                    | "wake_threads"
                    | "news_for_lead"
                    | "talk_for_lead"
                    | "give_unreadable"
                    | "hand_up_result"
                    | "hand_up_overdue"
                    | "pass_up"
                    | "lead_does_not_start"
                    | "start_no_lead"
                    | "wait_for_owner"
                    | "ask_what_is_left"
                    | "wish_to_create"
                    | "propose"
                    | "write_design"
                    | "propose_action"
                    | "keep_proposals"
                    | "leave_draft"
                    | "reply_to_owner"
                    | "interrupt_is_over"
                    | "begin_look"
                    | "read_again"
                    | "end_first_look"
                    | "deployment_kinds"
                    | "forget_reads"
                    | "renew_reader"
                    | "looked"
                    | "saw_flag"
                    | "watch_flag_end"
                    | "report_flags"
                    | "stands"
                    | "report"
                    | "cannot_read"
                    | "link_sending"
                    | "found_elsewhere"
                    | "begin_moment"
                    | "forget_moments"
                    | "moment_failed"
                    | "moment_was_not_told"
                    | "lease"
                    | "save"
                    | "fence"
                    | "confirm_stopped"
                    | "admit"
                    | "begins_now"
                    | "begin_call"
                    | "repeat_save"
                    | "keep_feedback"
                    | "attach"
                    | "reviews_to_read"
                    | "assess_reviews"
                    | "refer_review"
                    | "finish_review"
                    | "finish_lead"
                    | "link_for_agent"
                    | "decide_agent"
                    | "begin_anew"
                    | "rule_did_not_start"
                    | "merge_interrupted"
                    | "answer_logs"
                    | "end_action"
                    | "cut_off_actions"
                    | "sent"
                    | "see_news"
                    | "see_thread"
                    | "deleted"
                    | "end_old_drafts"
                    | "know_account"
                    | "observed_person"
                    | "observed_name"
                    | "save_account"
                    | "name_conversation"
                    | "conversation_asks_for"
                    | "read_its_brief"
                    | "brief_arrived"
                    | "brief_may_be_gone"
                    | "finished_conversations"
                    | "conversation_gone"
                    | "keep_left_running"
                    | "reach"
                    | "record_kept"
                    | "name_model"
                    | "runs_for"
                    | "record_process"
                    | "end_run_for"
                    | "add_to_end"
                    | "set_aside"
                    | "log_steps" => {
                        rows.insert(Finish);
                    }
                    new => panic!("Which comparison proves {new} leaves no receipt?"),
                }
            }
            continue;
        }
        let ByItself::Asks(actions) = right else {
            unreachable!()
        };
        for action in *actions {
            let row = match action {
                Action::Start => Start,
                Action::Accept => Finish,
                Action::Push => Resume,
                Action::Open => Open,
                Action::Outside => {
                    rows.insert(Change);
                    Comment
                }
                Action::Comment | Action::Answer => Comment,
                Action::Change => Change,
                Action::Ready => Ready,
                Action::Flag => Flag,
                Action::Merge => Merge,
            };
            rows.insert(row);
        }
        for writer in *writers {
            match *writer {
                "send_by_rule" | "send_on_by_rule" | "may_push" | "may_ask" | "begin_by_rule"
                | "prepare_action" | "send_prepared" | "may_still_merge" | "start_approved" => {}
                // Each needs its own trigger: a question, news, a limit, a fresh result or a schedule.
                "start_is_kept"
                | "continue_awaited"
                | "go_on_after_limit"
                | "start_lead"
                | "accept_as_lead"
                | "accept_by_checks"
                | "may_still_move"
                | "move_on"
                | "begin_review"
                | "begin_review_repair"
                | "may_read_reviews"
                | "send_review_answer" => {}
                new => panic!("Which approval can release {new}?"),
            }
        }
    }
    rows.insert(Lower);
    rows
}

#[test]
#[should_panic(expected = "Which comparison proves invented_quiet leaves no receipt?")]
fn a_new_writer_cannot_skip_the_table_by_claiming_it_does_nothing() {
    inventory(&[(ByItself::No("nothing happens by it"), &["invented_quiet"])]);
}

mod approval_effects {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Group {
        Work,
        Actions,
        Requests,
    }

    #[test]
    fn work_now() {
        check(Group::Work, Hold::Now);
    }

    #[test]
    fn actions_now() {
        check(Group::Actions, Hold::Now);
    }

    #[test]
    fn requests_now() {
        check(Group::Requests, Hold::Now);
    }

    #[test]
    fn work_paused() {
        check(Group::Work, Hold::Paused);
    }

    #[test]
    fn actions_paused() {
        check(Group::Actions, Hold::Paused);
    }

    #[test]
    fn requests_paused() {
        check(Group::Requests, Hold::Paused);
    }

    #[test]
    fn work_condition() {
        check(Group::Work, Hold::Condition);
    }

    #[test]
    fn actions_condition() {
        check(Group::Actions, Hold::Condition);
    }

    #[test]
    fn requests_condition() {
        check(Group::Requests, Hold::Condition);
    }

    fn check(group: Group, hold: Hold) {
        use Case::*;
        let mut failures = vec![];
        for row in inventory(BY_ITSELF) {
            // Every new row must join a group that runs under all three holds.
            let belongs = match row {
                Start | Finish | Open | Resume | Lower => Group::Work,
                Comment | Change | Flag => Group::Actions,
                Merge | Ready | Earlier => Group::Requests,
            };
            if group != belongs {
                continue;
            }
            if hold == Hold::Condition
                && !matches!(row, Comment | Change | Flag | Merge | Lower | Ready)
            {
                continue;
            }
            if std::panic::catch_unwind(|| match row {
                Start => waiting(hold),
                Finish => restored_under(false, hold),
                Open => restored_under(true, hold),
                Resume => resumes(hold),
                Flag => linked_flag(true, hold),
                Merge => request_under("rule", hold),
                Ready => request_under("draft", hold),
                Earlier => {
                    request_under("previousYes", hold);
                    request_under("afterDraft", hold);
                }
                Comment => comments(hold),
                Change => linked_action(hold, "label"),
                Lower => removed_dependency(hold),
            })
            .is_err()
            {
                failures.push((row, hold));
            }
        }
        assert!(
            failures.is_empty(),
            "approval rows that failed: {failures:?}"
        );
    }
}

fn receipts(place: &Place) -> Vec<String> {
    place.rows("SELECT action FROM artifact_actions
        UNION ALL SELECT CASE WHEN onto IS NOT NULL THEN 'add' WHEN draft THEN 'draft' ELSE 'open' END
        FROM sendings WHERE state='opened'
        UNION ALL SELECT 'start' FROM workers
        UNION ALL SELECT 'rollout' FROM rollout_moves")
}

pub(super) fn compare(
    place: &Place,
    host: &Orchard,
    task: &str,
    page: &Value,
    expected: &[&str],
    hold: Hold,
    wait: impl FnOnce(),
) -> Value {
    let before = receipts(place);
    let lines = returned::plan(host, task, page);
    let mut names = vec![];
    for line in &lines {
        let fact = &line["fact"];
        let kind = text(&fact["kind"]);
        if !matches!(kind, "action" | "merge" | "finish" | "exposure") {
            names.push(kind);
        }
        for then in fact["then"].as_array().unwrap() {
            names.push(text(&then["action"]));
        }
        assert!(!text(&line["says"]).is_empty());
    }
    names.sort();
    assert_eq!(names, expected, "card: {lines:?}");
    if !names.is_empty() {
        let words = lines
            .iter()
            .map(|line| text(&line["says"]))
            .collect::<Vec<_>>()
            .join(" ");
        if hold == Hold::Paused {
            assert!(words.contains("project goes on"), "{words}");
            assert!(
                lines.iter().any(|line| line["fact"]["later"] == true),
                "{words}"
            );
        } else if hold == Hold::Unreadable {
            assert!(words.contains("can read it again"), "{words}");
        } else if hold == Hold::Failed {
            assert!(words.contains("checks pass"), "{words}");
        } else if hold == Hold::Label {
            assert!(words.contains("nobody holds it at GitHub"), "{words}");
        } else if hold == Hold::Objection {
            assert!(words.contains("objection at GitHub"), "{words}");
        } else if hold == Hold::Already {
            assert!(words.contains("changes again"), "{words}");
        } else if hold == Hold::Possible {
            assert!(
                words.contains("Once ") && !words.contains("“0%”"),
                "{words}"
            );
        } else if hold == Hold::Condition && names != ["switch"] {
            assert!(words.contains("2 people have approved"), "{words}");
        }
    }
    let path = format!("/api/tasks/{task}/approve");
    let mut yes = returned::yes(page);
    let facts: Vec<_> = lines.iter().map(|line| line["fact"].clone()).collect();
    for i in 0..facts.len() {
        let mut missing = facts.clone();
        missing.remove(i);
        yes["effects"] = missing.into();
        assert_eq!(host.refused(&path, &yes).0, 409);
    }
    assert_eq!(receipts(place), before);
    yes["effects"] = facts.into();
    let published = host.tap(&path, &yes);
    if hold != Hold::Now {
        sleep(Duration::from_millis(800));
        assert_eq!(receipts(place), before, "acted before {hold:?} ended");
    }
    if hold == Hold::Paused && !names.is_empty() {
        let project = host.task(task)["projectId"].clone();
        let plan = host.get(&format!("/api/projects/{}/pause", text(&project)));
        for name in &names {
            let mut actions = plan["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|one| one["taskId"] == task && !text(&one["says"]).is_empty());
            let listed = match *name {
                "start" => plan["starts"].as_array().unwrap().iter().any(|start| {
                    let phase = text(&start["phaseId"]);
                    lines.iter().any(|line| {
                        line["fact"]["kind"] == "start"
                            && text(&line["fact"]["target"])
                                .starts_with(&format!("{phase}@{}@", start["approval"]))
                    })
                }),
                "open" => {
                    actions.any(|one| text(&one["says"]).contains("open a pull request"))
                        || plan["sendings"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|one| one["taskId"] == task && one["onto"].is_null())
                }
                action => actions.any(|one| one["about"] == action),
            };
            assert!(listed, "missing {name} before Resume: {plan}");
        }
    }
    wait();
    sleep(Duration::from_millis(1200));
    let mut actual = receipts(place);
    for old in before {
        actual.remove(actual.iter().position(|one| one == &old).unwrap());
    }
    actual.sort();
    assert_eq!(actual, names, "card: {lines:?}");
    published
}

fn resumes(state: Hold) {
    let (desk, host, project, hold) = held_by_right("create opens");
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::finish_data(&host, &task, || hold.on());
    hold.until_there();
    pause(&host, &project);
    hold.go_on();
    until("interrupted", || {
        host.task(&task)["changes"][0]["pullRequest"]["state"] == "half"
    });
    returned::leave_out(&host, &task);
    if state != Hold::Paused {
        go_on(&host, &project);
    }
    let page = returned::back(&host, &task, TWO_CHANGES);
    assert!(desk.asked("create").is_empty());
    let after = &page["changes"][1]["afterApproval"]["accept"];
    assert!(
        text(&after[0]["says"]).contains("resume sending"),
        "{after}"
    );
    compare(&desk.place, &host, &task, &page, &["open"], state, || {
        state.release(&host, &project);
        until("resumed once", || desk.asked("create").len() == 1);
    });
    host.stop();
}

fn comments(state: Hold) {
    linked_action(state, "comment");
}

fn linked_action(state: Hold, action: &str) {
    let (desk, host, project) = if action == "label" {
        with_request_rules()
    } else {
        let (desk, host, project) = begun(None);
        works(&desk, "", None);
        (desk, host, project)
    };
    allow(&host, &project, ("by_itself", false, false));
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::finish_data(&host, &task, || {});
    until("linked", || {
        host.task(&task)["changes"][0]["pullRequest"]["artifactId"].is_string()
    });
    let artifact = text(&host.task(&task)["changes"][0]["pullRequest"]["artifactId"]).to_owned();
    let path = format!("/api/artifacts/{artifact}");
    let look = format!("{path}/look");
    let count = || host.get(&path)["actions"].as_array().unwrap().len();
    let mut rule = state.rule(&host, action);
    if action == "comment" {
        rule["input"] = json!([{"name":"text","is":"Ready to read"}]);
    }
    let add = |rule: &Value| host.tap(&format!("/api/projects/{project}/rules"), rule);
    if state == Hold::Already {
        rule["conditions"] = json!([{"field":"checked","is":true}]);
        add(&rule);
        host.tap(&look, &json!({}));
        until("the first comment", || count() == 1);
        host.tap(&look, &json!({}));
    }
    returned::leave_out(&host, &task);
    if state != Hold::Already {
        add(&rule);
    }
    state.pause(&host, &project);
    state.before_pull(&host, &desk, &look);
    let page = returned::back(&host, &task, TWO_CHANGES);
    let before = usize::from(state == Hold::Already);
    assert_eq!(count(), before);
    assert_eq!(
        page["changes"][1]["afterApproval"]["accept"][0]["fact"]["then"][0]["action"],
        action
    );
    compare(&desk.place, &host, &task, &page, &[action], state, || {
        if state != Hold::Now {
            let name = if action == "label" { "change" } else { action };
            let row = host.action_row(&task, name);
            assert_eq!(row["task"], "By itself", "{state:?} {row}");
        }
        if state == Hold::Already {
            at_github(&desk, |one| {
                one["head"]["sha"] = "0123456789012345678901234567890123456789".into()
            });
        }
        state.release_pull(&host, &project, &desk, &look);
        until(action, || count() == before + 1);
        assert_eq!(host.get(&path)["actions"][0]["action"], action);
    });
    host.stop();
}

#[test]
fn a_flag_linked_only_to_the_step_can_wait_for_a_condition() {
    linked_flag(false, Hold::Now);
    linked_flag(false, Hold::Paused);
    linked_flag(false, Hold::Condition);
}

#[test]
fn a_resting_rule_can_move_the_same_flag_the_design_names() {
    linked_flag(true, Hold::Now);
}

#[test]
fn a_rule_waits_for_the_source_to_be_readable() {
    comments(Hold::Unreadable);
}

#[test]
fn a_merge_waits_for_the_source_to_be_readable() {
    request_under("rule", Hold::Unreadable);
}

#[test]
fn a_failed_look_does_not_hide_an_owners_hold() {
    request_under("held", Hold::Unreadable);
}

#[test]
fn a_rule_waits_for_failed_checks_to_pass() {
    request_under("rule", Hold::Failed);
}

#[test]
fn a_rule_waits_for_its_kind_to_allow_the_action() {
    linked_flag(true, Hold::Possible);
}

#[test]
fn the_source_can_lift_its_hold_but_not_the_owners() {
    request_under("rule", Hold::Label);
    request_under("held", Hold::Label);
}

#[test]
fn a_reviewer_at_github_can_clear_an_objection() {
    request_under("rule", Hold::Objection);
}

#[test]
fn a_rule_can_comment_again_on_the_next_commit() {
    comments(Hold::Already);
}

#[test]
fn a_rule_can_switch_the_flag_again_only_after_its_condition_changes() {
    linked_flag(true, Hold::Already);
}

#[test]
fn unchecked_rules_share_a_line_and_leave_the_flag_audience_unknown() {
    linked_flag(true, Hold::UnknownPlace);
}

#[test]
fn rules_at_another_file_leave_the_known_flag_off() {
    linked_flag(true, Hold::OtherPlace);
}

fn linked_flag(bound: bool, state: Hold) {
    use crate::{
        places::PLACE,
        shop::{self, FLAG, Shop},
    };
    let shop = Shop::new();
    shop.place.script(
        "implement",
        "write bells.txt Loud\ncall finish_phase {\"summary\":\"Built\",\"gaps\":[]}\nfinish\n",
    );
    shop.place.script("verify","call take_messages {}\ncall finish_phase {\"summary\":\"Read\",\"gaps\":[],\"handled\":\"$ids\"}\nfinish\n");
    shop.place.script("review", CLEAR);
    let host = shop.host();
    for kind in [FLAG, PLACE] {
        shop::agree(&host, kind);
    }
    let project = host.add_project_with(&shop.place, &json!([]));
    let task = host.draft_task(&project, "Menu", SMALL_CHANGE, TWO_CHANGES);
    shop.link(&host, PLACE, "shop.json", &task);
    returned::finish_data(&host, &task, || {});
    let step = phase(&of(&host.task(&task), 0), "Review")["id"].clone();
    let mut file = shop.path("flags.json");
    if state == Hold::UnknownPlace {
        // The flag reader omits the place for paths longer than 300 characters.
        let folder = shop.path(&"a".repeat(150)).join("b".repeat(150));
        fs::create_dir_all(&folder).unwrap();
        let long = folder.join("flags.json");
        fs::rename(&file, &long).unwrap();
        file = long;
    }
    let name = format!("{}%23menu", file.display());
    let found = host.get(&format!("/api/artifacts/find?text={name}"));
    host.tap("/api/artifacts", &json!({"kindId":FLAG,"theirs":found["found"][0]["theirs"],"taskId":task,"phaseId":step,"role":"Its flag","wants":[]}));
    let flag = shop
        .place
        .rows("SELECT id FROM artifacts WHERE kind='orchard/flag-file'")
        .remove(0);
    let link = &host.get(&format!("/api/artifacts/{flag}"))["links"][0];
    if link["access"]["change"] != true {
        host.tap(&format!("/api/links/{}/access", text(&link["id"])), &json!({"number":link["number"],"shown":link["access"]["shown"],"action":"change","allow":true}));
    }
    if matches!(state, Hold::OtherPlace | Hold::UnknownPlace) {
        let place = shop.path("other.json");
        let switch = json!({"title":"Enable","says":"Switches the flag on.","does":"switch","with":{"state":"on"},
            "who":{"may":"by_itself","conditions":[{"field":"state","is":"off"}]}});
        let text = json!({"format":1,"kind":FLAG,"places":{place.to_str().unwrap():{
            "actions":{"enable":switch,"enable_again":switch}
        }}});
        let now = kind(&host, FLAG);
        host.tap(
            &format!("/api/kinds/{}/override", FLAG.replace('/', "%2F")),
            &json!({"text":text.to_string(),"after":0,"files":now["shown"]}),
        );
        agree_to(&host, FLAG);
    }
    let kinds = host.get("/api/kinds");
    let kind = kinds["attached"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == FLAG)
        .unwrap();
    let name = if state == Hold::Possible {
        "advance"
    } else {
        "switch"
    };
    let action = kind["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == name)
        .unwrap();
    let mut rule = json!({"kindId":FLAG,"artifactId":flag,"action":"switch","who":"by_itself","input":[{"name":"state","is":"on"}],"conditions":[{"field":"state","is":"off"}],"shown":action["shown"],"number":0});
    if state == Hold::Possible {
        rule["action"] = name.into();
        rule["input"] = json!([{"name":"variant","is":"new"},{"name":"percent","is":50}]);
        rule["conditions"] = json!([{"field":"percent","atMost":10}]);
    }
    if state == Hold::Condition {
        rule["conditions"]
            .as_array_mut()
            .unwrap()
            .push(json!({"field":"percent","atLeast":5}));
    }
    let add = || host.tap(&format!("/api/projects/{project}/rules"), &rule);
    let look = || host.tap(&format!("/api/artifacts/{flag}/look"), &json!({}));
    if state == Hold::Already {
        let was = fs::read(shop.path("flags.json")).unwrap();
        add();
        look();
        until("the first switch", || shop.flag().0);
        fs::write(shop.path("flags.json"), was).unwrap();
        look();
        sleep(Duration::from_secs(2));
    }
    returned::leave_out(&host, &task);
    if !matches!(state, Hold::Already | Hold::OtherPlace | Hold::UnknownPlace) {
        add();
    }
    state.pause(&host, &project);
    look();
    let design = if bound {
        format!(
            "{TWO_CHANGES}\n```behind\nchange: data\nflag: {}#menu\nvariant: new\nruns in: {}\n```",
            file.display(),
            shop.path("shop.json").display()
        )
    } else {
        TWO_CHANGES.into()
    };
    let page = returned::back(&host, &task, &design);
    if bound {
        let lines = returned::plan(&host, &task, &page);
        let exposure = lines
            .iter()
            .find(|line| line["fact"]["kind"] == "exposure")
            .unwrap();
        if state == Hold::OtherPlace {
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(
                text(&exposure["says"]).contains("Off for everyone"),
                "{exposure}"
            );
            let mut yes = returned::yes(&page);
            yes["effects"] = json!([exposure["fact"]]);
            host.tap(&format!("/api/tasks/{task}/approve"), &yes);
            assert_eq!(host.action_row(&task, "flag")["task"], "Ask me");
            assert!(!shop.flag().0);
            host.stop();
            return;
        }
        assert!(
            text(&exposure["says"]).contains("may change who gets it"),
            "{exposure}"
        );
        assert!(!text(&exposure["says"]).contains("Off for everyone"));
    }
    if state == Hold::UnknownPlace {
        let lines = returned::plan(&host, &task, &page);
        assert_eq!(lines.len(), 2, "{lines:?}");
        let rule = lines
            .iter()
            .find(|line| line["fact"]["kind"] == "action")
            .unwrap();
        assert!(
            text(&rule["says"]).contains("enable, enable_again can't be checked now"),
            "{rule}"
        );
        let mut yes = returned::yes(&page);
        let approve = format!("/api/tasks/{task}/approve");
        yes["effects"] = json!([lines
            .iter()
            .find(|line| line["fact"]["kind"] == "exposure")
            .unwrap()["fact"]]);
        assert_eq!(host.refused(&approve, &yes).0, 409);
        yes["effects"] = lines
            .iter()
            .map(|line| line["fact"].clone())
            .collect::<Vec<_>>()
            .into();
        host.tap(&approve, &yes);
        assert_eq!(host.action_row(&task, "flag")["task"], "Can't tell");
        let stored: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        assert_eq!(stored["flags"]["menu"]["state"], "DISABLED");
        host.stop();
        return;
    }
    assert!(!shop.flag().0);
    assert_eq!(
        page["changes"][1]["afterApproval"]["accept"][0]["fact"]["then"][0]["action"],
        name
    );
    compare(&shop.place, &host, &task, &page, &[name], state, || {
        if matches!(state, Hold::Condition | Hold::Already | Hold::Possible) {
            let path = shop.path("flags.json");
            let mut all: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            if state == Hold::Possible {
                all["flags"]["menu"]["state"] = "ENABLED".into();
            } else {
                all["flags"]["menu"]["targeting"]["fractional"] =
                    json!([{"var":"targetingKey"},["new",5],["classic",95]]);
            }
            fs::write(path, all.to_string()).unwrap();
        }
        state.release(&host, &project);
        look();
        if state == Hold::Possible {
            until("advanced", || shop.flag().1 == 50);
        } else {
            if state == Hold::Already {
                // Changing just the share leaves the rule’s grounds alone.
                sleep(Duration::from_millis(1200));
                assert_eq!(shop.flag(), (false, 5));
                let path = shop.path("flags.json");
                let mut all: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                for state in ["ENABLED", "DISABLED"] {
                    all["flags"]["menu"]["state"] = state.into();
                    fs::write(&path, all.to_string()).unwrap();
                    look();
                }
            }
            until("switched", || shop.flag().0);
        }
    });
    if state == Hold::Already {
        assert_eq!(shop.flag(), (true, 5));
    }
    host.stop();
}

fn waiting(state: Hold) {
    let (desk, host, project) = begun(None);
    works(&desk, "", None);
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::leave_data_out(&host, &task, || {});
    let next = host.add_task(&project, "Next");
    let waiting = host.tap(
        &format!("/api/tasks/{next}/waits"),
        &json!({
            "version":host.task(&next)["plan"]["version"],
            "waits":[{"on":task,"step":"phase","phase":"Implement","until":"accepted"}]
        }),
    );
    host.allow_spending();
    let (path, body) = by_itself(&host, &waiting, STAND_IN, &["Implement"]);
    host.tap(&path, &body);
    state.pause(&host, &project);
    if state == Hold::Paused {
        let preview = host.get(&format!("/api/projects/{project}/pause"));
        assert!(
            preview["starts"].as_array().unwrap().is_empty(),
            "{preview}"
        );
        assert!(
            preview["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|line| {
                    line["taskId"] == next && text(&line["says"]).contains("approved start")
                }),
            "{preview}"
        );
    }
    let only = TWO_CHANGES.split("```change\nname: page").next().unwrap();
    let page = returned::back(&host, &task, only);
    assert_eq!(phase(&host.task(&next), "Implement")["status"], "blocked");
    compare(&desk.place, &host, &task, &page, &["start"], state, || {
        state.release(&host, &project);
        host.until_status(&next, "Implement", "result");
    });
    host.stop();
}

fn removed_dependency(state: Hold) {
    let (desk, host, project) = begun(None);
    works(&desk, "", None);
    allow(&host, &project, ("by_itself", false, false));
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::finish_data(&host, &task, || {});
    until("linked", || {
        host.task(&task)["changes"][0]["pullRequest"]["artifactId"].is_string()
    });
    let artifact = text(&host.task(&task)["changes"][0]["pullRequest"]["artifactId"]).to_owned();
    returned::leave_out(&host, &task);
    host.tap(
        &format!("/api/projects/{project}/rules"),
        &state.rule(&host, "merge"),
    );
    let at = format!("/api/artifacts/{artifact}/look");
    host.tap(&at, &json!({}));
    let design = TWO_CHANGES.replace("```change\nname: data", "```change\nname: first\ntitle: A new base\nstands on: nothing\n```\n\n```change\nname: data")
        .replace("in the data\nstands on: nothing", "in the data\nstands on: first");
    let page = returned::back(&host, &task, &design);
    let yes = if state == Hold::Condition {
        let mut yes = returned::yes(&page);
        let lines = returned::plan(&host, &task, &page);
        assert!(text(&lines[0]["says"]).contains("A new base"));
        yes["effects"] = json!([lines[0]["fact"]]);
        yes
    } else {
        returned::checked(&host, &task, &page, "lower")
    };
    host.tap(&format!("/api/tasks/{task}/approve"), &yes);
    state.pause(&host, &project);
    host.tap(&at, &json!({}));
    let page = host.tap(
        &format!("/api/tasks/{task}/design"),
        &json!({"after":3,"text":TWO_CHANGES}),
    );
    assert_eq!(desk.merges(), 0);
    compare(&desk.place, &host, &task, &page, &["merge"], state, || {
        state.release_pull(&host, &project, &desk, &at);
        until("one merge", || desk.merges() == 1);
    });
    host.stop();
}

/// The only automatic later commit is a repair of a draft. Its grant belongs
/// to the old design, so this interrupted push must stay interrupted.
#[test]
fn returning_does_not_resume_a_later_commit_of_an_earlier_design() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (host, hold) = Orchard::start_and_hold_at(&desk.place, "create pushes");
    agree(&host);
    let project = project(&host, &desk, PASSES);
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    let mut yes = returned::yes(&host.task(&task));
    let may = host.get(&format!("/api/tasks/{task}/may-draft"));
    yes["drafts"] = json!({"says":may["says"],"shown":may["shown"]});
    host.tap(&format!("/api/tasks/{task}/approve"), &yes);
    let data = || of(&host.task(&task), 0);
    let (path, body) = start(&data(), "Implement");
    host.tap(&path, &body);
    until("the draft", || {
        let now = data();
        let work = phase(&now, "Implement");
        now["changes"][0]["pullRequest"]["state"] == "opened"
            && checks_ended(work)
            && work.get("handoffBlocked").is_none()
    });
    let first = data()["changes"][0]["pullRequest"].clone();
    let (path, mut body) = decide(&data(), "Implement", "send_back");
    body["note"] = "Quieter.".into();
    host.tap(&path, &body);
    hold.on();
    let (path, body) = resume(&data(), "Implement");
    host.tap(&path, &body);
    hold.until_there();
    pause(&host, &project);
    hold.go_on();
    until("interrupted draft update", || {
        data()["changes"][0]["pullRequest"]["state"] == "half"
    });
    assert_eq!(data()["changes"][0]["pullRequest"]["onto"], true);
    returned::leave_out(&host, &task);
    go_on(&host, &project);
    let page = host.tap(
        &format!("/api/tasks/{task}/design"),
        &json!({"after":2,"text":TWO_CHANGES}),
    );
    compare(&desk.place, &host, &task, &page, &[], Hold::Now, || {});
    assert_eq!(desk.head(text(&first["branch"])), first["commit"]);
    assert_eq!(desk.asked("create").len(), 1);
    host.stop();
}

fn stored_rule(case: &str) {
    let resume = case == "resume with missing type";
    let case = if resume { "type missing" } else { case };
    let (desk, host, project) = begun(None);
    works(&desk, "", None);
    allow(&host, &project, ("by_itself", false, false));
    let at = "github.com/tide/timer";
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::finish_data(&host, &task, || {});
    until("linked", || {
        host.task(&task)["changes"][0]["pullRequest"]["artifactId"].is_string()
    });
    let artifact = text(&host.task(&task)["changes"][0]["pullRequest"]["artifactId"]).to_owned();
    let path = format!("/api/artifacts/{artifact}");
    let look = || {
        let _ = host.try_tap(&format!("{path}/look"), &json!({}));
    };
    returned::leave_out(&host, &task);
    let who = json!({"may":"by_itself","conditions":[{"field":"state","is":"open"}]});
    match case {
        "elsewhere" | "ask here" => {
            let by = json!({"merge":{"who":who}});
            let owner = json!({"merge":{"who":{"may":"owner"}}});
            if case == "elsewhere" {
                differs(
                    &host,
                    json!({}),
                    json!({"github.com/tide/clock":{"actions":by}}),
                );
            } else {
                differs(&host, by, json!({at:{"actions":owner}}));
            }
            agree(&host);
        }
        "place who" | "place moves" => {
            differs(
                &host,
                json!({}),
                json!({at:{"actions":{"merge":{"who":who}}}}),
            );
            agree(&host);
        }
        "place own" => {
            differs(
                &host,
                json!({}),
                json!({at:{"actions":{"greet":{"title":"Greet","says":"Writes it there.","does":"comment","with":{"text":"Hello"},"who":who}}}}),
            );
            agree(&host);
        }
        _ => {
            host.tap(
                &format!("/api/projects/{project}/rules"),
                &rule_by_itself(&host, "merge"),
            );
        }
    }
    look();
    let file = desk.place.data().join("artifact-types/pull/main.mjs");
    let was = fs::read(&file).unwrap();
    let first = kind(&host, KIND);
    let agreed = || {
        let now = kind(&host, KIND);
        now["shown"] == first["shown"] && now["agreed"] == first["agreed"]
    };
    match case {
        "type changed" => {
            let mut new = was.clone();
            new.extend(b"\n// Another line.\n");
            fs::write(&file, new).unwrap();
            until("another type", || !agreed());
        }
        "type missing" => {
            let f = desk.place.data().join("artifact-types/pull");
            fs::rename(&f, desk.place.data().join("pull.away")).unwrap();
        }
        "closed" => at_github(&desk, |one| one["state"] = "closed".into()),
        "merged" => at_github(&desk, |one| {
            one["state"] = "closed".into();
            one["merged_at"] = "2026-01-01T00:00:00Z".into();
            one["merge_commit_sha"] = "2".repeat(40).into();
        }),
        "place who" | "place own" => desk.set("kind-no-place", true),
        "place moves" => desk.set("kind-moves", true),
        _ => {}
    }
    look();
    let acted = || {
        host.get(&path)["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| format!("{} {}", a["action"], a["state"]))
            .collect::<Vec<_>>()
    };
    if resume || case == "merged" {
        pause(&host, &project);
    }
    let page = returned::back(&host, &task, TWO_CHANGES);
    let lines = returned::plan(&host, &task, &page);
    assert_eq!(lines.len(), 1, "{case}: {lines:?}");
    let says = text(&lines[0]["says"]);
    let action = if case == "place own" {
        "greet"
    } else {
        "merge"
    };
    if matches!(case, "elsewhere" | "ask here") {
        assert_eq!(lines[0]["fact"]["kind"], "finish", "{lines:?}");
        let mut yes = returned::yes(&page);
        yes["effects"] = json!([lines[0]["fact"]]);
        host.tap(&format!("/api/tasks/{task}/approve"), &yes);
        assert_eq!(host.action_row(&task, "merge")["task"], "Ask me");
        desk.set("kind-moves", true);
        look();
        look();
        assert!(acted().is_empty());
        assert_eq!(desk.merges(), 0);
        host.stop();
        return;
    }
    if case == "merged" {
        assert!(
            !says.contains("Orchard may merge") && !says.contains("will merge"),
            "{says}"
        );
    } else if case == "closed" {
        assert!(says.contains("reopen"), "{says}");
    } else {
        assert!(
            says.contains("can't be checked now") && says.contains(action),
            "{case}: {says}"
        );
    }
    let approve = format!("/api/tasks/{task}/approve");
    let mut yes = returned::yes(&page);
    assert_eq!(host.refused(&approve, &yes).0, 409);
    yes["effects"] = json!([lines[0]["fact"]]);
    host.tap(&approve, &yes);
    assert!(acted().is_empty(), "{case}");
    if !matches!(case, "merged" | "closed") {
        let row = host.action_row(&task, if action == "greet" { "comment" } else { action });
        if case.starts_with("place") {
            // The next request can still open in the known place.
            assert_eq!(row["task"], "By itself", "{case}: {row}");
            assert!(
                text(&row["source"]).contains("Can't tell for “Quiet hours in the data”"),
                "{case}: {row}"
            );
            assert!(
                !text(&row["source"]).contains("Ask me for “Quiet hours in the data”"),
                "{case}: {row}"
            );
        } else {
            assert_eq!(row["task"], "Can't tell", "{case}: {row}");
        }
    }
    if case.starts_with("place") {
        let back = format!("only if the artifact returns to “{at}”");
        assert!(says.contains(&back), "{case}: {says}");
        pause(&host, &project);
        let plan = host.get(&format!("/api/projects/{project}/pause"));
        assert!(
            plan["actions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| text(&a["says"]).contains(&back)),
            "{case}: {plan}"
        );
        go_on(&host, &project);
        look();
        assert!(acted().is_empty(), "{case}");
    }
    if case == "merged" {
        let plan = host.get(&format!("/api/projects/{project}/pause"));
        assert!(plan["actions"].is_null(), "{plan}");
        go_on(&host, &project);
    }
    if resume {
        let plan = host.get(&format!("/api/projects/{project}/pause"));
        let line = &plan["actions"][0];
        assert_eq!(line["taskId"], task, "{plan}");
        assert!(text(&line["says"]).contains("merge"), "{plan}");
        go_on(&host, &project);
        assert_eq!(desk.merges(), 0);
    }
    match case {
        "closed" => at_github(&desk, |one| one["state"] = "open".into()),
        "type changed" => {
            fs::write(&file, &was).unwrap();
            until("the same type again", agreed);
        }
        "type missing" => fs::rename(
            desk.place.data().join("pull.away"),
            desk.place.data().join("artifact-types/pull"),
        )
        .unwrap(),
        "place who" | "place own" => desk.set("kind-no-place", false),
        "place moves" => desk.set("kind-moves", false),
        _ => {}
    }
    look();
    if case != "merged" {
        until(action, || !acted().is_empty());
        assert_eq!(acted().len(), 1);
        assert_eq!(host.get(&path)["actions"][0]["action"], action);
        if resume {
            until("the existing request merged", || desk.merges() == 1);
        }
    } else {
        assert_eq!(desk.merges(), 0);
    }
    host.stop();
}

#[test]
fn stored_rule_when_files_change() {
    stored_rule("type changed");
}

#[test]
fn stored_rule_when_folder_disappears() {
    stored_rule("type missing");
}

#[test]
fn stored_rule_when_place_is_unknown() {
    stored_rule("place who");
}

#[test]
fn stored_rule_when_action_is_missing() {
    stored_rule("place own");
}

#[test]
fn stored_rule_when_place_changes() {
    stored_rule("place moves");
}

#[test]
fn stored_rule_when_closed_request_reopens() {
    stored_rule("closed");
}

#[test]
fn stored_rule_when_request_has_merged() {
    stored_rule("merged");
}

#[test]
fn stored_rule_when_only_another_repository_allows_it() {
    stored_rule("elsewhere");
    stored_rule("ask here");
}

#[derive(Clone, Copy, PartialEq)]
enum Return {
    Restart,
    Resume,
    ResumeBeforeRestart,
    Interrupted,
}

fn unavailable_opening(named: bool, when: Return, following: Option<&str>) {
    let interrupted = when == Return::Interrupted;
    let paused = when != Return::Restart;
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (host, hold) = Orchard::start_and_hold_at(&desk.place, "create opens");
    agree(&host);
    let project = project(&host, &desk, PASSES);
    if named {
        let was = json!({"host":"github.com","repository":"tide/timer","branch":"main"});
        opens(&host, &project, &was, KIND);
    }
    if let Some(action) = following {
        let mut rule = rule_by_itself(&host, action);
        if action == "comment" {
            rule["input"] = json!([{"name":"text","is":"Ready to read"}]);
        }
        host.tap(&format!("/api/projects/{project}/rules"), &rule);
    }
    allow(&host, &project, ("by_itself", false, false));
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    if interrupted {
        returned::finish_data(&host, &task, || hold.on());
        hold.until_there();
        pause(&host, &project);
        hold.go_on();
        until("interrupted", || {
            host.task(&task)["changes"][0]["pullRequest"]["state"] == "half"
        });
        returned::leave_out(&host, &task);
    } else {
        returned::leave_data_out(&host, &task, || pause(&host, &project));
    }
    if !paused {
        go_on(&host, &project);
    }
    let file = desk.place.data().join("artifact-types/pull/main.mjs");
    let was = fs::read(&file).unwrap();
    let first = kind(&host, KIND);
    let agreed = || {
        let now = kind(&host, KIND);
        now["shown"] == first["shown"] && now["agreed"] == first["agreed"]
    };
    let mut new = was.clone();
    new.extend(b"\n// Another line.\n");
    fs::write(&file, new).unwrap();
    until("another type", || !agreed());
    let page = returned::back(&host, &task, TWO_CHANGES);
    let lines = returned::plan(&host, &task, &page);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let fact = &lines[0]["fact"];
    assert_eq!(fact["kind"], "open", "{lines:?}");
    assert!(
        text(&lines[0]["says"]).contains(if interrupted {
            "resume sending"
        } else {
            "opening a pull request can't be checked now"
        }),
        "{lines:?}"
    );
    assert_eq!(
        &page["changes"][1]["afterApproval"]["accept"][0]["fact"],
        fact
    );
    let path = format!("/api/tasks/{task}/approve");
    let mut yes = returned::yes(&page);
    assert_eq!(host.refused(&path, &yes).0, 409);
    yes["effects"] = json!([{"kind":"finish","target":page["changes"][1]["afterApproval"]["endsWith"],"later":false,"then":[]}]);
    assert_eq!(host.refused(&path, &yes).0, 409);
    if following.is_some() {
        yes["effects"] = json!([fact]);
        yes["effects"][0]["then"] = json!([]);
        assert_eq!(host.refused(&path, &yes).0, 409, "{lines:?}");
        yes["effects"] = json!([fact]);
        yes["effects"][0]["then"][0]["shown"] = json!("another rule");
        assert_eq!(host.refused(&path, &yes).0, 409, "{lines:?}");
    }
    yes["effects"] = json!([fact]);
    host.tap(&path, &yes);
    assert!(desk.asked("create").is_empty());
    for action in ["open", "push"] {
        assert_eq!(host.action_row(&task, action)["task"], "Can't tell");
    }
    if let Some(action) = following {
        assert_eq!(fact["then"][0]["action"], action, "{lines:?}");
        assert!(text(&lines[0]["says"]).contains(action), "{lines:?}");
        assert_eq!(host.action_row(&task, action)["task"], "Can't tell");
    }
    let forecast = |missing: bool| {
        let plan = host.get(&format!("/api/projects/{project}/pause"));
        if interrupted {
            assert_eq!(plan["sendings"][0]["taskId"], task, "{plan}");
        }
        let line = &plan["actions"][0];
        assert_eq!(line["taskId"], task, "{plan}");
        let says = text(&line["says"]);
        if !interrupted {
            assert!(
                says.contains("open") && says.contains("tide/timer"),
                "{plan}"
            );
            if missing {
                assert!(says.contains("can't be checked"), "{plan}");
            }
        }
        if let Some(action) = following {
            let title = if !missing && action == "comment" {
                "Comment"
            } else {
                action
            };
            assert!(says.contains(title), "{plan}");
        }
    };
    if paused {
        forecast(true);
    }
    if when == Return::ResumeBeforeRestart {
        go_on(&host, &project);
        assert!(desk.asked("create").is_empty());
    }
    let host = if when == Return::ResumeBeforeRestart {
        host.stop();
        fs::write(&file, &was).unwrap();
        Orchard::start(&desk.place)
    } else {
        fs::write(&file, &was).unwrap();
        until("the same type again", agreed);
        if when == Return::Restart {
            host.stop();
            Orchard::start(&desk.place)
        } else {
            forecast(false);
            go_on(&host, &project);
            host
        }
    };
    until("the opening", || !desk.asked("create").is_empty());
    if following == Some("merge") {
        until("the new request merged", || desk.merges() == 1);
    } else if following == Some("comment") {
        until("the comment", || desk.comments() == 1);
    }
    assert_eq!(desk.asked("create").len(), 1);
    if following.is_none() {
        assert_eq!(host.action_row(&task, "open")["task"], "By itself");
    }
    host.stop();
}

#[test]
fn unavailable_opening_when_the_project_resumes() {
    unavailable_opening(false, Return::Resume, None);
}

#[test]
fn unavailable_opening_when_the_host_restarts() {
    unavailable_opening(true, Return::Restart, None);
}

#[test]
fn unavailable_opening_when_the_named_type_returns_before_resume() {
    unavailable_opening(true, Return::Resume, None);
}

#[test]
fn unavailable_opening_names_the_merge_after_restart() {
    unavailable_opening(true, Return::Restart, Some("merge"));
}

#[test]
fn unavailable_opening_names_the_merge_after_an_interrupted_send() {
    unavailable_opening(false, Return::Interrupted, Some("merge"));
}

#[test]
fn unavailable_opening_names_other_automatic_actions() {
    unavailable_opening(false, Return::Resume, Some("comment"));
}

#[test]
fn resume_previews_an_existing_request_without_its_type() {
    stored_rule("resume with missing type");
}

#[test]
fn resume_previews_an_opening_before_its_type_returns() {
    unavailable_opening(true, Return::ResumeBeforeRestart, Some("merge"));
}

#[test]
fn resume_previews_a_merge_after_opening_with_the_type_back() {
    unavailable_opening(true, Return::Resume, Some("merge"));
}

/// A new exit needs a reason here and a case in the table. Check the
/// reads as well as the loops that turn their answers into lines.
fn resume_exits(source: &str, names: &[&str], questions: usize, known: &[&str]) {
    let mut code = String::new();
    for name in names {
        let mut found = false;
        for (at, _) in source.match_indices(&format!("fn {name}(")) {
            found = true;
            code.push_str(&resume_body(source, at));
        }
        assert!(found, "where did {name} move?");
    }
    // Count ? outside strings too. In a closure it can silently discard
    // one input, even in a function whose own errors go to the owner.
    let count: usize = code
        .split('"')
        .step_by(2)
        .map(|s| s.matches('?').count())
        .sum();
    assert_eq!(count, questions, "check every ? in {names:?}");
    for exit in known {
        assert!(code.contains(exit), "review the exit {exit} in {names:?}");
        code = code.replacen(exit, "", 1);
    }
    for exit in [
        "continue;",
        "continue,",
        "returnNone",
        "Ok(None)",
        "return}",
        "return;",
        ".filter",
        ".retain(",
        ".then_some(",
        "=>{}",
        "returnOk(vec![])",
        "returnOk((by_rule,vec![]))",
    ] {
        assert!(!code.contains(exit), "new silent exit {exit} in {names:?}");
    }
}

fn resume_body(source: &str, at: usize) -> String {
    let mut code = String::new();
    let prefix = source[..at].rsplit_once('\n').unwrap().1;
    let indent = prefix.len() - prefix.trim_start().len();
    let end = format!("\n{}}}", " ".repeat(indent));
    let body = source[at..].split_once(&end).unwrap().0;
    for line in body.lines() {
        code.extend(line.split("//").next().unwrap().split_whitespace());
    }
    code
}

fn silent_results(source: &str, signature: &str, kind: &str, owner: usize, ended: usize) {
    let at = source
        .find(signature)
        .unwrap_or_else(|| panic!("where did {signature} move?"));
    let code = resume_body(source, at);
    for (result, expected) in [("Owner", owner), ("Ended", ended)] {
        let exit = format!("{kind}::{result}");
        assert_eq!(
            code.matches(&exit).count(),
            expected,
            "review {exit} in {signature}"
        );
    }
}

#[test]
#[should_panic(expected = "new silent exit")]
fn resume_notices_an_unexplained_skip() {
    resume_exits(
        "\nfn forecast() {\n    if missing { continue; }\n}",
        &["forecast"],
        0,
        &[],
    );
}

#[test]
fn resume_accounts_for_each_silent_exit() {
    check_resume_sources(RESUME_HOST, RESUME_FLAGS, RESUME_SENDS, RESUME_CORE);
}

const RESUME_HOST: &str = include_str!("../crates/host/src/orchard/resume.rs");
const RESUME_FLAGS: &str = include_str!("../crates/store/src/rollouts.rs");
const RESUME_SENDS: &str = include_str!("../crates/store/src/sendings.rs");
const RESUME_CORE: &str = include_str!("../crates/core/src/rollout.rs");

#[test]
fn resume_notices_each_new_silent_result_and_a_forgotten_list() {
    let mut missed = vec![];
    let mut check = |what, host: &str, flags: &str, sends: &str, core: &str| {
        if std::panic::catch_unwind(|| check_resume_sources(host, flags, sends, core)).is_ok() {
            missed.push(what);
        }
    };
    let insert = |source: &str, function: &str, extra: &str| {
        let (before, body) = source.split_once(function).unwrap();
        let (signature, tail) = body.split_once('{').unwrap();
        format!("{before}{function}{signature}{{\n{extra}\n{tail}")
    };
    for why in ["FlagForecast::Ended", "FlagForecast::Owner"] {
        let flags = insert(
            RESUME_FLAGS,
            "async fn forecast(",
            &format!("return Ok({why});"),
        );
        check(why, RESUME_HOST, &flags, RESUME_SENDS, RESUME_CORE);
    }
    let sends = insert(RESUME_SENDS, "async fn retry(", "return Ok(Retry::Owner);");
    check(
        "Retry::Owner",
        RESUME_HOST,
        RESUME_FLAGS,
        &sends,
        RESUME_CORE,
    );
    let core = insert(
        RESUME_CORE,
        "pub fn after_pause(",
        "return Err(PauseStop::Ended);",
    );
    check(
        "PauseStop::Ended",
        RESUME_HOST,
        RESUME_FLAGS,
        RESUME_SENDS,
        &core,
    );
    let host = RESUME_HOST.replace(".chain(unchecked_flags)", "");
    assert_ne!(host, RESUME_HOST);
    check(
        "unchecked_flags",
        &host,
        RESUME_FLAGS,
        RESUME_SENDS,
        RESUME_CORE,
    );
    assert!(missed.is_empty(), "missed {missed:?}");
}

fn check_resume_sources(host: &str, flags: &str, sends: &str, core: &str) {
    let readers = include_str!("../crates/store/src/log_readers.rs");
    silent_results(flags, "fn forecast(", "FlagForecast", 5, 1);
    // A moved draft or log waits for the owner to confirm the place.
    silent_results(sends, "fn retry(", "Retry", 4, 4);
    silent_results(readers, "fn may_dispatch(", "Stop", 2, 0);
    silent_results(core, "fn after_pause(&self", "PauseStop", 1, 1);
    silent_results(core, "pub fn after_pause(", "PauseStop", 3, 3);
    silent_results(core, "fn ask_after_pause(", "PauseStop", 1, 0);
    // Unknown type evidence never drops a stored schedule. The other
    // skips are a line already shown or an owner-only action.
    resume_exits(
        host,
        &["read_for_resume", "after_pause"],
        12,
        &[
            "foroneinchanged_flags.into_iter().chain(unchecked_flags){",
            "there.title),);continue;",
            "Forecast::NotAutomatic=>continue,",
            "shown.contains(phase.as_str()){continue;",
        ],
    );
    resume_exits(
        include_str!("../crates/host/src/orchard/owner.rs"),
        &["pausing"],
        12,
        &[
            "(!actions.is_empty()).then_some(actions)",
            "(!stopped.is_empty()).then_some(stopped)",
            "any(is_it).then_some(true)",
        ],
    );
    let open = include_str!("../crates/host/src/orchard/may_create.rs");
    // Withdrawn or finished change, or reserved for the owner.
    resume_exits(
        open,
        &["change_to_send", "opening_after_pause"],
        4,
        &[
            "view.change(Some(&one.line))else{returnOk(None)",
            "Stage::Dropped|Stage::Done){returnOk(None)",
            "may_go_on(&view.summary,&one.line){returnOk(None)",
            "one.needs_owner(){returnOk(None)",
            "change_to_send(one).await?else{returnOk(None)",
        ],
    );
    // These leave the opening on the page as unchecked.
    resume_exits(
        open,
        &["selected_rule", "opening_with"],
        3,
        &[
            "rule.filter(",
            "how.as_str())){returnOk(None)",
            "selected_rule(one).await?else{returnOk(None)",
            "Some(new)))=currentelse{returnOk(None)",
            "opens_by(new,&rule)else{returnOk(None)",
            ".filter(|wish|",
        ],
    );
    // A draft, an update or a foreign place has no automatic follow-up.
    resume_exits(
        open,
        &[
            "openings",
            "following_resume",
            "following_at",
            "after_opening",
        ],
        5,
        &[
            "project.upstream.as_ref()else{returnOk((by_rule,vec![]))",
            "due.filter(|one|!one.needs_owner())",
            "Some(name)=nameelse{returnOk((by_rule,vec![]))",
            "what.draft{returnOk(vec![])",
            "Some(name)=nameelse{returnOk(vec![])",
            "new.filter(|new|new.known.kind.name==name)",
            ".filter_map(|(rule,needs,access)|",
            "RuleAccess::Allowed).then_some(rule)",
        ],
    );
    let store = include_str!("../crates/store/src/pauses.rs");
    // Foreign or ended grant, Ask me, or the owner kept starts here.
    resume_exits(
        store,
        &["starts_for"],
        8,
        &[
            "grant.ended.is_some(){continue;",
            "Decision::AskAgain=>continue,",
            "Decision::Refuse(_)=>{}",
            "grant.answers.then_some(grant.at)",
            "About::Phase(&phase),None).await?.is_some(){continue;",
            "Some(Disposition::Inbox)=>continue,",
        ],
    );
    // A missing type has already accounted for every stored rule.
    resume_exits(
        store,
        &["rules_for", "after_pause"],
        16,
        &[
            "!tasks.contains(&row.task){continue;",
            "OwnerOnly|Impossible=>{}",
            "Some(kind)=kindelse{return}",
            "unchecked.contains(&key){continue;",
            "Retry::Ended|Retry::Owner=>{}",
            "openings.retain(|one|one.project==project)",
            "tasks.contains(&link.task)){continue;",
            "there.read_at.is_some(){continue;",
        ],
    );
    // A step that is off, or no stopped reservation for this generation.
    resume_exits(
        include_str!("../crates/store/src/review_repairs.rs"),
        &["stopped_repairs"],
        5,
        &[
            "PhaseFacts::read(tx,space,&phase).await?else{continue;",
            "repair_stop(tx,space,&task,&phase,step.generation,None).await?else{continue;",
            "self.starts.remove(&phase);",
            "Status::Stopped|Status::Continue|Status::Waits|Status::Asks",
            "Permission::Stopped(why)=standing(tx,space,Scope::Grant(grant)).await?",
        ],
    );
    // Wrong repository, owner-only override, or a rule already counted.
    resume_exits(
        include_str!("../crates/store/src/approval.rs"),
        &["resolve", "unchecked_after_opening", "stored_rules"],
        13,
        &[
            "stored.retain(|row|",
            "name.to_lowercase()!=*here){continue;",
            "automatic.then_some(StoredRule",
            "owner_only:false,}),);}continue;",
            "following.into_values().filter_map(",
        ],
    );
    resume_exits(
        include_str!("../crates/store/src/wishes.rs"),
        &["due"],
        17,
        &[
            "Some(&one.line)){continue;",
            "one.line==line){continue;",
            "there.filter(|one|one.state==WishState::Asks)",
        ],
    );
    resume_exits(
        include_str!("../crates/store/src/draft_rights.rs"),
        &["due", "find"],
        10,
        &["place_rest_in(tx,space,id).await?.is_some(){continue;"],
    );
    resume_exits(sends, &["retry"], 6, &["SendingState::Half{..}=>{}"]);
    let limits = include_str!("../crates/store/src/limits.rs");
    // Keep the dispatch inventory separate. A missing sign-in holds the start,
    // but it must never hide a wait from Resume.
    resume_exits(
        limits,
        &["follows", "may_go_on"],
        5,
        &[
            "one.may_go_on().filter(|_|one.needs.is_some()==needs)else{continue;",
            "self.rule.is_none()).then_some(self.at)",
        ],
    );
    resume_exits(
        limits,
        &["waiting_after_pause", "next"],
        1,
        &[
            "foroneinread(tx,space,None,None).await?{",
            "!tasks.contains(&one.task){continue;",
            "NextAfterLimit::Asks(_)|NextAfterLimit::Taps=>continue,",
        ],
    );
    resume_exits(
        flags,
        &["after_pause", "forecast"],
        26,
        &["FlagForecast::Owner|FlagForecast::Ended=>{}", "Ok(())=>{}"],
    );
    resume_exits(readers, &["may_dispatch"], 5, &[]);
    resume_exits(core, &["after_pause", "ask_after_pause"], 4, &[]);
    resume_exits(
        include_str!("../crates/core/src/resume.rs"),
        &["rule", "confirmed"],
        0,
        &[
            "Next::Wait(Waiting::Running(Step::Merge))=>returnNone",
            "(when!=NotAutomatic).then_some(",
        ],
    );
}
