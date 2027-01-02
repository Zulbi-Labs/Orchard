// Guards rights, tap, data: a flag opens only by its approved schedule, each step once
// Runs with: any
// In Orchard: no, A local port, and to start a sandbox for a project's checks, with Node and Python
//! A flag in a file opens by the schedule of its design, through the whole program. A file is the flag,
//! another one has its number, and a small artifact type says what runs. The test turns the clock.

mod logs_are_read;
mod places;
mod program;
mod returned;
mod shop;

use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use places::PLACE;
use program::*;
use serde_json::{Value, json};
use shop::*;

#[test]
fn resume_names_a_flag_waiting_for_its_release() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.place.merged(&task, "c1");
    shop.passes(HOUR, 0.01);
    until_seen(&host, &task, |one| {
        text(&one["now"]).contains("does not run there yet")
    });
    let project = format!("/api/projects/{}", text(&host.task(&task)["projectId"]));
    let pause = format!("{project}/pause");
    host.tap(&pause, &json!({"newest":0}));
    let page = host.get(&pause);
    assert_eq!(shop.flag().1, 0);
    host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":page["newest"],"starts":[]}),
    );
    shop.runs(&["c1"]);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    assert_eq!(page["actions"][0]["taskId"], task, "{page}");
    assert!(
        text(&page["actions"][0]["says"]).contains("10% once the change is live"),
        "{page}"
    );
    host.stop();
}

#[test]
fn a_look_between_the_two_reads_of_resume_cannot_hide_a_flag() {
    let shop = Shop::new();
    let (at, hold) = Hold::at(&shop.place, "flags for resume");
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.place.merged(&task, "c1");
    shop.passes(HOUR, 0.01);
    until_seen(&host, &task, |one| {
        text(&one["now"]).contains("does not run there yet")
    });
    let project = format!("/api/projects/{}", text(&host.task(&task)["projectId"]));
    let pause = format!("{project}/pause");
    host.tap(&pause, &json!({"newest":0}));
    let turn = || shop.place.number("SELECT turn FROM rollouts").unwrap();
    let between = |looks| {
        std::thread::scope(|scope| {
            hold.on();
            let page = scope.spawn(|| host.get(&pause));
            for n in 1..=looks {
                hold.until_there();
                let before = turn();
                shop.passes(HOUR, 0.01);
                let end = Instant::now() + Duration::from_secs(15);
                while turn() == before && Instant::now() < end {
                    sleep(Duration::from_millis(50));
                }
                if n < looks {
                    hold.on();
                }
                hold.go_on();
                assert!(turn() > before, "the schedule did not advance");
            }
            page.join().unwrap()
        })
    };
    let page = between(1);
    let line = &page["actions"][0];
    assert_eq!(line["taskId"], task, "{page}");
    assert!(
        text(&line["says"]).contains("10% once the change is live"),
        "{page}"
    );
    let page = between(3);
    let line = &page["actions"][0];
    assert_eq!(line["taskId"], task, "{page}");
    assert!(
        text(&line["says"]).contains("can't be checked")
            && text(&line["says"]).contains("may go on"),
        "{page}"
    );
    assert_eq!(shop.flag().1, 0);
    host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":page["newest"],"starts":[]}),
    );
    shop.runs(&["c1"]);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    host.stop();
}

#[test]
fn resume_only_lists_a_flag_that_can_go_ahead() {
    for stop in [
        "newer design",
        "flag paused",
        "withdrawn",
        "not merged",
        "none",
    ] {
        let shop = Shop::new();
        let host = shop.host();
        let task = shop.task(&host);
        shop.link_all(&host, &task);
        approve(&host, &task);
        if stop != "not merged" {
            shop.merged(&task);
            shop.passes(HOUR, 0.01);
            until_share(&shop, &host, &task, 10);
        } else {
            until_state(&host, &task, "waits");
        }
        let project = format!("/api/projects/{}", text(&host.task(&task)["projectId"]));
        let pause = format!("{project}/pause");
        host.tap(&pause, &json!({"newest":0}));
        match stop {
            "newer design" => {
                let new = shop
                    .design()
                    .replace("Navigation only.", "Navigation and search.");
                host.tap(
                    &format!("/api/tasks/{task}/design"),
                    &json!({"after":1,"text":new}),
                );
            }
            "flag paused" => {
                taps(&host, &rollout(&host, &task), "pause");
            }
            "withdrawn" => {
                taps(&host, &rollout(&host, &task), "leave");
            }
            _ => {}
        }
        let page = host.get(&pause);
        let listed = page["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|one| one["taskId"] == task);
        host.tap(
            &format!("{project}/go-on"),
            &json!({"pause":page["newest"],"starts":[]}),
        );
        shop.passes(DAY + HOUR, 0.01);
        match stop {
            "newer design" => {
                until_seen(&host, &task, |one| {
                    text(&one["now"]).contains("newer version")
                });
            }
            "flag paused" => {
                until_seen(&host, &task, |one| one["paused"] == true);
            }
            "withdrawn" => {
                until_state(&host, &task, "left");
            }
            "not merged" => {
                until_state(&host, &task, "waits");
                assert_eq!(shop.flag().1, 0);
                assert!(
                    text(&page["actions"][0]["says"]).contains("10% once the change is merged"),
                    "{page}"
                );
                shop.merged(&task);
                shop.passes(HOUR, 0.01);
                until_share(&shop, &host, &task, 10);
            }
            _ => {
                until_share(&shop, &host, &task, 100);
            }
        }
        assert_eq!(shop.flag().1 == 100, stop == "none", "{stop}");
        assert_eq!(
            listed,
            matches!(stop, "not merged" | "none"),
            "{stop}: {page}"
        );
        host.stop();
    }
}

#[test]
fn a_flag_opens_by_its_schedule_and_goes_off_when_a_number_turns_bad() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    let before = host.task(&task);
    let missing = &before["rolloutPlans"]["plans"][0]["missing"];
    assert_eq!(missing.as_array().unwrap().len(), 3, "{before}");
    shop.link_all(&host, &task);
    approve(&host, &task);
    let waits = until_state(&host, &task, "waits");
    assert_eq!(waits["share"], "0%", "{waits}");
    shop.passes(2 * DAY, 0.01);
    assert_eq!(shop.flag(), (false, 0), "nothing was merged");

    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    let flag = host.action_row(&task, "flag");
    assert_eq!(flag["task"], "By itself", "{flag}");
    assert_eq!(flag["source"], "Flag schedule");
    shop.passes(DAY, 0.01);
    until_share(&shop, &host, &task, 100);
    assert_eq!(waits_for_owner(&host), [""; 0]);

    shop.passes(HOUR, 0.4);
    let asks = until_state(&host, &task, "asks");
    assert!(!shop.flag().0, "it is off");
    assert_eq!(host.action_row(&task, "flag")["task"], "Ask me");
    let now = text(&asks["now"]);
    assert!(now.contains("was 0.4"), "{asks}");
    assert_eq!(waits_for_owner(&host).len(), 1);
    // It stays off however good it is, until the owner says so.
    shop.passes(3 * DAY, 0.0);
    until_seen(&host, &task, |one| one["asks"] == asks["asks"]);
    assert!(!shop.flag().0);
    taps(&host, &asks, "yes");
    until_share(&shop, &host, &task, 10);
    let opens = rollout(&host, &task);

    // Off is there when the page has its answer.
    let off = taps(&host, &opens, "off");
    assert_eq!(off["rollouts"][0]["state"], "asks", "{off}");
    assert!(!shop.flag().0);
    // An old page still shows it open, and that somebody watches it.
    let path = flag_path(&opens);
    assert_eq!(host.refused(&path, &tap_on(&opens, "leave")).0, 409);
    let left = taps(&host, &off["rollouts"][0], "leave");
    assert_eq!(left["rollouts"][0]["state"], "left");
    assert_eq!(
        shop.moves(),
        ["10.0 did", "100.0 did", "0.0 did", "10.0 did", "0.0 did"]
    );
    host.stop();
}

#[test]
fn requests_from_before_the_step_cannot_open_the_flag_further() {
    use orchard_core::moment::moment;

    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    let since = shop.place.rows("SELECT CAST(since AS TEXT) FROM rollouts");
    let start: i64 = since[0].parse().unwrap();
    let mut lines = String::new();
    for minute in 0..=DAY / MINUTE + 1 {
        let time = moment(start - MINUTE / 2 + minute * MINUTE);
        let (value, count) = if minute == 1 {
            ("0.01", 500)
        } else {
            ("null", 0)
        };
        lines.push_str(&format!(
            r#"{{"time":"{time}","value":{value},"count":{count}}}"#
        ));
        lines.push('\n');
    }
    fs::write(shop.path("errors.jsonl"), lines).unwrap();
    shop.waits(DAY + MINUTE);
    let after = until_seen(&host, &task, |one| {
        one["moves"].as_array().unwrap().len() > 1
            || text(&one["now"]).contains("unknown for a part")
    });
    assert_eq!(after["moves"].as_array().unwrap().len(), 1, "{after}");
    assert_eq!(shop.flag(), (true, 10));
    shop.passes(DAY + HOUR, 0.01);
    until_share(&shop, &host, &task, 100);
    host.stop();
}

/// The owner switches on another phase of a design that they approved before. The yes to its flag is for that
/// version of the design, so neither the flag nor what the owner said about it since changes.
#[test]
fn another_choice_of_phases_leaves_the_flag_alone() {
    let shop = Shop::new();
    with_a_rollout(&shop.place);
    let host = shop.host();
    let task = shop.task_of(&host, "own/ship");
    shop.link_all(&host, &task);
    let path = format!("/api/tasks/{task}/approve");
    let chooses = |rollout: bool| {
        let mut body = approval(&host.task(&task));
        body["optional"] = switched(rollout, false);
        body
    };
    let read = read_plans(&host.task(&task));
    let mut first = chooses(false);
    first["rollouts"] = read.clone();
    let first = host.tap(&path, &first)["rollouts"][0].clone();
    let paused = taps(&host, &first, "pause")["rollouts"][0].clone();
    let again = host.tap(&path, &chooses(true));
    assert_eq!(again["rolloutPlans"], Value::Null, "it asks for nothing");
    let still = &again["rollouts"][0];
    assert_eq!(
        [&still["id"], &still["paused"], &still["shown"]],
        [&first["id"], &json!(true), &paused["shown"]],
        "the pause stays, and what was read of it still counts: {still:#}"
    );
    taps(&host, still, "go_on");

    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    host.tap(&path, &chooses(false));
    let open = until_share(&shop, &host, &task, 10);
    assert_eq!(open["id"], first["id"], "it goes on where it was");
    assert_eq!(shop.moves(), ["10.0 did"]);

    // The owner takes the yes back. A page from before cannot bring it again with another choice.
    let left = taps(&host, &open, "leave");
    assert_eq!(left["rollouts"][0]["state"], "left");
    let mut late = chooses(true);
    late["rollouts"] = read_plans(&host.task(&task));
    let (status, why) = host.refused(&path, &late);
    assert_eq!(status, 409, "{why}");
    let after = host.tap(&path, &chooses(true));
    assert_eq!(after["rollouts"][0]["state"], "left");
    let mut yes = json!({ "publication": after["design"]["publication"]["number"], "revision": 1 });
    yes["rollouts"] = read_plans(&after);
    let task = host.tap(&format!("/api/tasks/{task}/rollouts"), &yes);
    let [old, new] = [&task["rollouts"][0], &task["rollouts"][1]];
    assert_eq!([&old["id"], &old["state"]], [&first["id"], &json!("left")]);
    assert_eq!(new["can"][0], "pause", "a right of its own: {new:#}");
    host.stop();
}

/// Wherever Orchard dies, the flag is written once for each step.
#[test]
fn a_stop_at_any_point_writes_a_step_once() {
    for point in ["read for a flag", "a flag moves", "an artifact type did it"] {
        let shop = Shop::new();
        let host = shop.host();
        let task = shop.task(&host);
        shop.link_all(&host, &task);
        approve(&host, &task);
        until_state(&host, &task, "waits");
        host.stop();
        shop.merged(&task);
        shop.passes(HOUR, 0.01);

        Orchard::dies(&shop.place, &[OFTEN, ("ORCHARD_DIE_AT", point)]);
        let wrote = shop.flag() == (true, 10);
        assert_eq!(wrote, point == "an artifact type did it", "{point}");
        // What did not happen is tried again after a pause.
        shop.passes(5 * MINUTE, 0.01);
        let host = shop.host();
        // It is known for sure that nothing was written, or that it was, so it asks nobody.
        until_share(&shop, &host, &task, 10);
        let did = shop.moves();
        let did = did.iter().filter(|one| one.ends_with("did"));
        assert_eq!(did.count(), 1, "{point}: {:?}", shop.moves());
        host.stop();
    }
}

/// It stops right after it opened the flag, and what people meet then is bad.
#[test]
fn a_limit_that_was_crossed_while_orchard_was_away_turns_the_flag_off() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    host.stop();
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    Orchard::dies(
        &shop.place,
        &[OFTEN, ("ORCHARD_DIE_AT", "an artifact type did it")],
    );
    assert_eq!(shop.flag(), (true, 10));

    shop.passes(HOUR, 0.4);
    let host = shop.host();
    let asks = until_state(&host, &task, "asks");
    assert!(text(&asks["now"]).contains("was 0.4"), "{asks}");
    assert!(!shop.flag().0, "it is off");
    host.stop();
}

/// Orchard gave it to nobody yet, and somebody else did. A crossed limit is one all the same.
#[test]
fn a_flag_that_somebody_opened_before_its_first_step_is_watched_too() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    let file = shop.path("flags.json");
    let by_hand = fs::read_to_string(&file).unwrap();
    let by_hand: String = by_hand.split_whitespace().collect();
    let by_hand = by_hand
        .replace("DISABLED", "ENABLED")
        .replace("\"new\",0", "\"new\",20")
        .replace("\"classic\",100", "\"classic\",80");
    fs::write(&file, by_hand).unwrap();
    assert_eq!(shop.flag(), (true, 20));
    shop.passes(HOUR, 0.4);
    let asks = until_state(&host, &task, "asks");
    assert!(text(&asks["now"]).contains("was 0.4"), "{asks}");
    assert!(!shop.flag().0, "it is off");
    assert_eq!(shop.moves(), ["0.0 did"]);
    host.stop();
}

/// The flag is often made only by the change itself. So the yes for it can come after the design.
#[test]
fn the_yes_for_a_flag_can_come_later_and_hands_move_it_too() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    let mut body = approval(&host.task(&task));
    host.tap(&format!("/api/tasks/{task}/approve"), &body);
    shop.link_all(&host, &task);
    shop.merged(&task);

    let shown = host.task(&task);
    body = json!({ "publication": 1, "revision": 1, "rollouts": [{ "says": "Orchard moves something.", "shown": "k1 k2" }] });
    let to = format!("/api/tasks/{task}/rollouts");
    assert_eq!(host.refused(&to, &body).0, 409, "nobody read that");
    body["rollouts"] = read_plans(&shown);
    let says = text(&body["rollouts"][0]["says"]).to_owned();
    assert!(says.contains("is merged already"), "{says}");
    let mut other = body.clone();
    other["rollouts"][0]["shown"] = "what its artifact type did before".into();
    assert_eq!(
        host.refused(&to, &other).0,
        409,
        "its artifact type does something else"
    );
    host.tap(&to, &body);
    until_share(&shop, &host, &task, 10);

    let file = shop.path("flags.json");
    let by_hand = fs::read_to_string(&file).unwrap();
    let by_hand: String = by_hand.split_whitespace().collect();
    let by_hand = by_hand
        .replace("\"new\",10", "\"new\",60")
        .replace("\"classic\",90", "\"classic\",40");
    fs::write(&file, by_hand).unwrap();
    shop.passes(DAY, 0.01);
    let asks = until_state(&host, &task, "asks");
    assert!(text(&asks["now"]).contains("60%"), "{asks}");
    assert_eq!(shop.flag(), (true, 60));
    taps(&host, &asks, "yes");
    until_state(&host, &task, "opens");
    shop.passes(DAY, 0.01);
    until_share(&shop, &host, &task, 100);
    host.stop();
}

/// As in most projects, both flags stand in one file. An open page shows the one that nobody touched.
#[test]
fn a_tap_on_one_flag_counts_after_orchard_moved_the_other_one_in_the_file() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    let banner = shop.link(&host, FLAG, "flags.json#banner", &task);
    let page = |id: &str| host.get(&format!("/api/artifacts/{id}"));
    let looks = |id: &str| host.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
    let shown = host.get("/api/kinds")["attached"].clone();
    let mut shown = shown.as_array().unwrap().iter();
    let shown = &shown.find(|kind| kind["id"] == FLAG).unwrap()["shown"];
    let switch = |page: &Value, to: &str| {
        json!({ "action": "switch", "version": page["version"], "reading": page["reading"],
            "shown": shown, "input": [{ "name": "state", "value": to }] })
    };
    let act = |id: &str| format!("/api/artifacts/{id}/act");
    approve(&host, &task);
    let waits = until_state(&host, &task, "waits");
    let menu = text(&waits["artifactId"]);
    let (old_banner, old_menu) = (page(&banner), page(menu));

    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    looks(&banner);
    let done = host.tap(&act(&banner), &switch(&old_banner, "on"));
    assert_eq!(done["state"], "did", "{done}");
    let file = || fs::read_to_string(shop.path("flags.json")).unwrap();
    let all: Value = serde_json::from_str(&file()).unwrap();
    assert_eq!(all["flags"]["banner"]["state"], "ENABLED", "{all}");
    assert_eq!(shop.flag(), (true, 10));

    // The one that moved is another one now, and so is one that somebody changed by hand.
    assert_eq!(
        host.refused(&act(menu), &switch(&old_menu, "off")).0,
        409,
        "it opened"
    );
    let old_banner = page(&banner);
    fs::write(
        shop.path("flags.json"),
        file().replace(r#""a":1"#, r#""a":2"#),
    )
    .unwrap();
    let done = host.tap(&act(&banner), &switch(&old_banner, "off"));
    assert_eq!(done["state"], "refused", "{done}");
    // The schedule goes on, whatever happens beside it.
    shop.passes(DAY, 0.01);
    until_share(&shop, &host, &task, 100);
    host.stop();
}

/// An approval of the next design answers nothing for the flag, and says so before the tap.
#[test]
fn what_holds_a_flag_holds_it_after_the_next_approval_too() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    let revise = |after: i64, steps: &str| {
        let text = shop.design().replace("100% for 24 hours", steps);
        let new = json!({ "after": after, "text": text });
        host.tap(&format!("/api/tasks/{task}/design"), &new)
    };
    let says = |task: &Value| text(&task["rolloutPlans"]["plans"][0]["says"]).to_owned();

    // The page is open while the owner pauses the flag in another tab.
    let old = revise(1, "50% for 24 hours, 100% for 24 hours");
    assert!(!says(&old).contains("stays"), "{old}");
    taps(&host, &rollout(&host, &task), "pause");
    let mut body = approval(&old);
    body["rollouts"] = read_plans(&old);
    let path = format!("/api/tasks/{task}/approve");
    assert_eq!(host.refused(&path, &body).0, 409);
    let shown = host.task(&task);
    assert_eq!(shown["design"]["publication"]["number"], 1, "{shown}");
    let stays = "This flag stays paused. You let it go on yourself.";
    assert!(says(&shown).contains(stays), "{shown}");
    // The publication would be refused without the schedule that keeps watching this open flag.
    let mut choice = approval(&shown);
    choice["rollouts"] = read_plans(&shown);
    assert!(returned::plan_for(&host, &task, &choice).is_empty());
    assert_eq!(host.task(&task)["design"]["publication"]["number"], 1);
    // Whoever made up a page that only leaves out what was there before gets nothing either.
    let mut body = approval(&shown);
    body["rollouts"] = read_plans(&shown);
    body["rollouts"][0]
        .as_object_mut()
        .unwrap()
        .remove("before");
    assert_eq!(host.refused(&path, &body).0, 409);
    approve(&host, &task);
    shop.passes(3 * DAY, 0.01);
    until_seen(&host, &task, |one| {
        one["state"] == "stands" && text(&one["now"]).starts_with("It is paused.")
    });
    assert_eq!(shop.flag(), (true, 10));
    assert_eq!(waits_for_owner(&host), [""; 0]);
    taps(&host, &rollout(&host, &task), "go_on");
    until_share(&shop, &host, &task, 10);
    shop.passes(DAY, 0.01);
    until_share(&shop, &host, &task, 50);

    // Off is off for the next design as well, and it asks once.
    taps(&host, &rollout(&host, &task), "off");
    let next = revise(2, "100% for 12 hours");
    let stays = "This flag is off and stays off until you let it begin again.";
    assert!(says(&next).contains(stays), "{next}");
    approve(&host, &task);
    let asks = until_state(&host, &task, "asks");
    assert_eq!(asks["asks"]["yes"], "Begin again with 10%", "{asks}");
    shop.passes(3 * DAY, 0.01);
    until_seen(&host, &task, |one| one["asks"] == asks["asks"]);
    assert_eq!(waits_for_owner(&host).len(), 1);
    assert!(!shop.flag().0);
    taps(&host, &asks, "yes");
    until_share(&shop, &host, &task, 10);
    assert_eq!(
        shop.moves(),
        ["10.0 did", "50.0 did", "0.0 did", "10.0 did"]
    );
    host.stop();
}

/// The task comes back, and its flag is as off as the owner left it.
#[test]
fn a_flag_that_is_off_stays_off_when_its_task_is_taken_up_again() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    taps(&host, &rollout(&host, &task), "off");
    let shown = host.task(&task);
    let drop = dropping(&shown);
    host.tap(&format!("/api/tasks/{task}/drop"), &drop);
    let mut body = json!({ "publication": 1 });
    if let Some(id) = drop.get("resultId") {
        body["resultId"] = id.clone();
    }
    host.tap(&format!("/api/tasks/{task}/take-up"), &body);

    // Taking the task up invalidates the previous reading. Until the new
    // one arrives the owner cannot approve the schedule at all.
    let end = Instant::now() + Duration::from_secs(60);
    let shown = loop {
        let shown = host.task(&task);
        let plan = &shown["rolloutPlans"]["plans"][0];
        if plan["missing"] == json!([]) {
            break shown;
        }
        assert!(plan.get("shown").is_none(), "{plan}");
        assert!(
            text(&plan["missing"][0]).contains("Nobody knows who gets it now"),
            "{plan}"
        );
        assert!(Instant::now() < end, "no new flag reading: {plan}");
    };
    let says = text(&shown["rolloutPlans"]["plans"][0]["says"]);
    assert!(says.contains("This flag is off and stays off"), "{says}");
    let body = json!({ "publication": 1, "revision": 1, "rollouts": read_plans(&shown) });
    let given = host.tap(&format!("/api/tasks/{task}/rollouts"), &body);
    let all = given["rollouts"].as_array().unwrap();
    let id = all.last().unwrap()["id"].clone();
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let shown = host.task(&task);
        let mut all = shown["rollouts"].as_array().unwrap().iter();
        let one = all.find(|one| one["id"] == id).unwrap();
        if one["asks"]["yes"] == "Begin again with 10%" {
            break;
        }
        assert!(Instant::now() < end, "it stays so: {one}");
        sleep(Duration::from_millis(50));
    }
    assert_eq!(waits_for_owner(&host).len(), 1);
    assert_eq!(shop.moves(), ["10.0 did", "0.0 did"]);
    assert!(!shop.flag().0);
    host.stop();
}

/// Somebody else opens it for 20%, and nobody told Orchard.
fn opens_by_hand(shop: &Shop) {
    let file = shop.path("flags.json");
    let mut all: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let menu = &mut all["flags"]["menu"];
    menu["state"] = "ENABLED".into();
    menu["targeting"]["fractional"][1][1] = 20.into();
    menu["targeting"]["fractional"][2][1] = 80.into();
    fs::write(file, all.to_string()).unwrap();
    assert_eq!(shop.flag(), (true, 20));
}

/// The page says "waits" already before it. That look would find what happens to the flag right after.
fn first_look_is_over(shop: &Shop) {
    let end = Instant::now() + Duration::from_secs(60);
    while shop
        .place
        .rows("SELECT id FROM rollouts WHERE ended IS NULL AND stands IS NULL")
        != [""; 0]
    {
        assert!(Instant::now() < end, "it does not look");
        sleep(Duration::from_millis(50));
    }
}

// Linking a deployment place invalidates the flag reading made when it was linked.
fn read_menu_before_approval(host: &Orchard, task: &str) {
    let shown = host.task(task);
    let flag = shown["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| &link["artifact"])
        .find(|one| one["kindId"] == FLAG)
        .unwrap();
    let id = text(&flag["id"]);
    let read = host.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
    assert!(
        read.get("why").is_none() && read["reading"].as_i64().is_some_and(|n| n > 0),
        "before: {flag}, after: {read}"
    );
}

/// Orchard looks at such a flag only now and then, so right before nobody watches it any more it looks again.
#[test]
fn nothing_ends_the_right_for_a_flag_that_was_opened_since_the_last_look() {
    for way in ["drop", "archive", "complete", "approve"] {
        let shop = Shop::new();
        // Approval starts a look. A timer can queue another before the first finishes
        // and see the hand edit before the tap that must discover it.
        let seldom = ("ORCHARD_LIMITS", "look around=600000");
        let host = Orchard::start_as(&shop.place, Some(seldom));
        let task = shop.task(&host);
        shop.link_all(&host, &task);
        let project = text(&host.task(&task)["projectId"]).to_owned();
        let new = json!({ "name": "Lunch", "goal": "Lunch.", "reachedWhen": "Somebody eats." });
        let made = host.tap(&format!("/api/projects/{project}/initiatives"), &new);
        let to = json!({ "initiativeId": made["id"] });
        host.tap(&format!("/api/tasks/{task}/initiative"), &to);
        read_menu_before_approval(&host, &task);
        approve(&host, &task);
        until_state(&host, &task, "waits");
        first_look_is_over(&shop);
        if way == "approve" {
            let text = shop
                .design()
                .replace("100% for 24 hours", "100% for 48 hours");
            let new = json!({ "after": 1, "text": text });
            host.tap(&format!("/api/tasks/{task}/design"), &new);
        }
        let tapped = || {
            let shown = host.task(&task);
            let (path, body) = match way {
                "drop" => (format!("/api/tasks/{task}/drop"), dropping(&shown)),
                "approve" => (format!("/api/tasks/{task}/approve"), approval(&shown)),
                "complete" => {
                    let it = format!("/api/initiatives/{}", text(&made["id"]));
                    (format!("{it}/complete"), completing(&host.get(&it)))
                }
                _ => {
                    let path = format!("/api/projects/{project}/archive");
                    let card = host.get(&path);
                    let seen = json!({ "newest": card["newest"], "openTasks": card["openTasks"],
                        "stops": [], "pullRequests": [], "waitedForBy": [] });
                    (path, seen)
                }
            };
            host.try_tap(&path, &body).unwrap()
        };
        opens_by_hand(&shop);
        assert_eq!(
            rollout(&host, &task)["share"],
            "0%",
            "{way}: it does not know"
        );
        let (status, says) = tapped();
        assert_eq!(status, 422, "{way}: {says}");
        assert!(
            text(&says["message"]).contains("somebody can have it"),
            "{way}: {says}"
        );
        // The tap itself must tell the page and the Inbox without waiting for the timer.
        let refused = Instant::now();
        until_state(&host, &task, "asks");
        assert!(
            refused.elapsed() < Duration::from_secs(30),
            "{way}: at once"
        );
        assert_eq!(rollout(&host, &task)["share"], "20%");
        assert_eq!(waits_for_owner(&host).len(), 1, "{way}");
        assert_eq!(shop.flag(), (true, 20));
        if way == "archive" {
            let fresh = host.get(&format!("/api/projects/{project}/archive"));
            let blocked = &says["archiveBlocked"];
            let mut current = fresh["flags"].clone();
            // The watcher can record why it stopped between the refusal and this read.
            let turn = &blocked["flags"][0]["revision"];
            assert!(current[0]["revision"].as_i64().unwrap() >= turn.as_i64().unwrap());
            current[0]["revision"] = turn.clone();
            assert_eq!(blocked["flags"], current);
            assert_eq!(blocked["halfSent"], json!([]));
            let flag = &blocked["flags"][0];
            assert_eq!(flag["taskId"], task);
            let actual = rollout(&host, &task);
            for key in ["id", "artifactId", "flag", "shown", "share"] {
                assert_eq!(flag[key], actual[key], "{key}");
            }
            assert!(flag["revision"].is_number());
        }
        taps(&host, &rollout(&host, &task), "leave");
        let (status, says) = tapped();
        assert_eq!(status, 200, "{way}: {says}");
        host.stop();
        assert_eq!(shop.flag(), (true, 20), "{way}");
        assert!(shop.moves().is_empty(), "{way}");
    }
}

/// Orchard asked about a flag that somebody else opened, and then its artifact type must not run any more. The owner
/// takes the yes back while Orchard is about to look, so the look fails with the artifact types that it read before.
#[test]
fn an_open_flag_whose_kind_lost_its_yes_stays_in_the_inbox() {
    let shop = Shop::new();
    let (at, hold) = Hold::at(&shop.place, "read for a flag");
    let program = own(env!("CARGO_BIN_EXE_orchard"));
    let host = Orchard::start_with(&program, &shop.place, &[OFTEN, ("ORCHARD_HOLD_AT", &at)]);
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    opens_by_hand(&shop);
    shop.passes(HOUR, 0.01);
    until_state(&host, &task, "asks");
    let kinds = host.get("/api/kinds");
    let mut kinds = kinds["attached"].as_array().unwrap().iter();
    let kind = kinds.find(|one| one["id"] == FLAG).unwrap();
    let to = format!("/api/kinds/{}/take-back", FLAG.replace('/', "%2F"));
    hold.on();
    shop.passes(HOUR, 0.4);
    hold.until_there();
    host.tap(&to, &json!({ "at": kind["yesAt"] }));
    hold.go_on();
    until_seen(&host, &task, |one| one.get("share").is_none());
    let told = waits_for_owner(&host);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        told[0],
        "The artifact type changed or is no longer available. Agree to it, approve another \
         version, or move the flag yourself."
    );

    // "Off" is there, and says that only the owner can do it now.
    let off = taps(&host, &rollout(&host, &task), "off");
    let now = text(&off["rollouts"][0]["now"]);
    assert!(now.contains("Turn it off there yourself"), "{now}");
    assert_eq!(waits_for_owner(&host).len(), 1);
    assert_eq!(shop.flag(), (true, 20));
    host.stop();
}

fn archives(host: &Orchard, project: &str) -> Value {
    let path = format!("/api/projects/{project}/archive");
    let card = host.get(&path);
    let seen = json!({ "newest": card["newest"], "openTasks": card["openTasks"],
        "stops": [], "pullRequests": [], "waitedForBy": [] });
    host.tap(&path, &seen)[0].clone()
}

fn deletes(host: &Orchard, project: &str, archived: &Value) -> (u16, Value) {
    let body = json!({ "pause": archived["pause"], "name": archived["name"],
        "onlyHere": archived["onlyHere"] });
    let path = format!("/api/projects/{project}/delete");
    host.try_tap(&path, &body).unwrap()
}

/// It was off when its project was archived, and somebody opens it after that.
#[test]
fn an_open_flag_of_an_archived_project_is_told_and_holds_its_deletion() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    let one = until_state(&host, &task, "waits");
    let project = text(&host.task(&task)["projectId"]).to_owned();
    let archives = || archives(&host, &project);
    let delete = |archived: &Value| deletes(&host, &project, archived);
    let archived = archives();
    assert_eq!(waits_for_owner(&host), [""; 0], "nobody has it");
    opens_by_hand(&shop);
    let (status, says) = delete(&archived);
    assert_eq!(status, 422, "{says}");
    assert!(
        text(&says["message"]).contains("Bring the project back"),
        "{says}"
    );
    let end = Instant::now() + Duration::from_secs(60);
    while waits_for_owner(&host).is_empty() {
        assert!(Instant::now() < end, "the Inbox says nothing");
        sleep(Duration::from_millis(50));
    }
    let told = waits_for_owner(&host);
    let which = "Its task “A new menu” is in the archived project “";
    assert!(told[0].contains(which), "{told:?}");
    assert!(told[0].contains("Bring that back first."), "{told:?}");
    let items = host.get("/api/inbox")["items"].clone();
    assert_eq!(
        items.as_array().unwrap().len(),
        1,
        "and nothing else of it: {items}"
    );

    let back = json!({ "pause": archived["pause"] });
    host.tap(&format!("/api/projects/{project}/bring-back"), &back);
    taps(&host, &one, "off");
    assert!(!shop.flag().0);
    assert_eq!(waits_for_owner(&host).len(), 1, "whether it begins again");
    let archived = archives();
    assert_eq!(waits_for_owner(&host), [""; 0], "that can wait");
    let (status, says) = delete(&archived);
    assert_eq!(status, 200, "{says}");
    host.stop();
}

/// Orchard is brought up to date, and the owner goes back with the real command. The older one is this one
/// with another number.
fn goes_back(shop: &Shop) {
    let place = &shop.place;
    let number = place.rows("SELECT CAST(user_version AS TEXT) FROM pragma_user_version");
    let older = number[0].parse::<i64>().unwrap() - 1;
    place.rows(&format!("PRAGMA user_version = {older}"));
    shop.host().stop();
    let mut asked = Command::new(own(env!("CARGO_BIN_EXE_orchard")))
        .args(["go-back", "--data"])
        .arg(place.data())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let typed = format!("{older}\n");
    let _ = asked.stdin.take().unwrap().write_all(typed.as_bytes());
    assert!(asked.wait().unwrap().success());
}

fn until_told(host: &Orchard, questions: usize) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let told = waits_for_owner(host);
        if told.len() == questions {
            return told;
        }
        assert!(Instant::now() < end, "it stays so: {told:?}");
        sleep(Duration::from_millis(50));
    }
}

/// Going back ended the yes to each artifact type as well, so before this nobody can read the flag.
fn agrees_to_kinds_again(shop: &Shop, host: &Orchard) {
    let told = until_told(host, 1);
    assert!(told[0].contains("Nobody can say who has it"), "{told:?}");
    assert!(told[0].contains("an older Orchard ran in between"));
    for kind in [FLAG, NUMBER, PLACE] {
        agree(host, kind);
    }
    shop.passes(HOUR, 0.01);
}

/// Nobody watches it then, and the owner does not have to know that.
#[test]
fn a_flag_that_an_older_orchard_left_behind_waits_for_the_owner() {
    for allows in [true, false] {
        let shop = Shop::new();
        let host = shop.host();
        let task = shop.task(&host);
        shop.link_all(&host, &task);
        approve(&host, &task);
        shop.merged(&task);
        shop.passes(HOUR, 0.01);
        until_share(&shop, &host, &task, 10);
        host.stop();
        goes_back(&shop);

        let host = shop.host();
        agrees_to_kinds_again(&shop, &host);
        until_seen(&host, &task, |one| {
            text(&one["now"]).contains("10% have it.")
        });
        let told = until_told(&host, 1);
        shop.passes(2 * DAY, 0.01);
        assert_eq!(until_told(&host, 1), told, "one question, and it stays");
        assert_eq!(shop.flag(), (true, 10), "nothing moves it before the yes");
        let left = rollout(&host, &task);
        assert_eq!(
            [&left["state"], &left["can"]],
            [&json!("over"), &json!(["leave"])]
        );
        assert_eq!(left["now"], told[0]);
        assert_eq!(
            host.refused(&flag_path(&left), &tap_on(&left, "off")).0,
            409
        );
        if allows {
            let shown = host.task(&task);
            let yes = json!({ "publication": 1, "revision": 1, "rollouts": read_plans(&shown) });
            host.tap(&format!("/api/tasks/{task}/rollouts"), &yes);
            assert_eq!(waits_for_owner(&host), [""; 0]);
        } else {
            let left = taps(&host, &left, "leave");
            assert_eq!(left["rollouts"][0]["state"], "left");
            assert_eq!(waits_for_owner(&host), [""; 0]);
        }
        // It does not come back, also not after the next start.
        host.stop();
        let host = shop.host();
        shop.passes(DAY + HOUR, 0.01);
        if allows {
            let end = Instant::now() + Duration::from_secs(60);
            while shop.flag() != (true, 100) {
                assert!(Instant::now() < end, "{}", host.task(&task)["rollouts"]);
                sleep(Duration::from_millis(50));
            }
        }
        assert_eq!(waits_for_owner(&host), [""; 0]);
        assert_eq!(shop.moves().len(), if allows { 2 } else { 1 });
        host.stop();
    }
}

/// It was off, so nothing is asked, until somebody opens it. Then its task or its project can be put away.
#[test]
fn a_flag_left_behind_is_told_once_it_is_open_and_also_after_its_task_was_dropped() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    first_look_is_over(&shop);
    host.stop();
    goes_back(&shop);
    let (at, hold) = Hold::at(&shop.place, "read a flag left behind");
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
    agrees_to_kinds_again(&shop, &host);
    assert_eq!(until_told(&host, 0), [""; 0], "nobody has it");

    // Another look saw it off. Somebody opens it before Orchard saves that answer.
    hold.on();
    shop.waits(HOUR);
    hold.until_there();
    let before = shop.now();
    opens_by_hand(&shop);
    shop.passes(HOUR, 0.4);
    hold.go_on();
    let told = until_told(&host, 1);
    assert!(told[0].contains("20% have it."), "{told:?}");
    assert!(!told[0].contains("dropped"), "{told:?}");
    let read_to = shop.place.number("SELECT read_to FROM rollouts").unwrap();
    assert!(
        read_to <= before,
        "measurements since it opened still count"
    );

    let shown = host.task(&task);
    host.tap(&format!("/api/tasks/{task}/drop"), &dropping(&shown));
    let told = until_told(&host, 1);
    assert!(told[0].contains("Its task was dropped."), "{told:?}");
    // The page offers no yes that would be refused.
    let dropped = host.task(&task);
    let plan = &dropped["rolloutPlans"]["plans"][0];
    assert_eq!(plan["again"], dropped["rollouts"][0]["id"], "{plan}");
    assert_eq!(plan["missing"].as_array().unwrap().len(), 1, "{plan}");
    assert_eq!([&plan["shown"], &plan["before"]], [&Value::Null; 2]);
    let project = text(&shown["projectId"]).to_owned();
    let archived = archives(&host, &project);
    let told = until_told(&host, 1);
    assert!(told[0].contains("Bring that back first."), "{told:?}");
    assert!(told[0].contains("Its task was dropped."), "{told:?}");
    let back = json!({ "pause": archived["pause"] });
    host.tap(&format!("/api/projects/{project}/bring-back"), &back);

    let left = taps(&host, &rollout(&host, &task), "leave");
    assert_eq!(left["rollouts"][0]["state"], "left", "{left}");
    assert_eq!(waits_for_owner(&host), [""; 0]);
    assert_eq!(shop.flag(), (true, 20));
    assert_eq!(shop.moves(), [""; 0]);
    host.stop();
}

/// Somebody opens it after the last look, and nobody could ask about it once its project is deleted.
#[test]
fn a_project_with_an_open_flag_left_behind_is_not_deleted() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    first_look_is_over(&shop);
    host.stop();
    goes_back(&shop);
    let host = shop.host();
    agrees_to_kinds_again(&shop, &host);
    until_told(&host, 0);
    let project = text(&host.task(&task)["projectId"]).to_owned();
    let archived = archives(&host, &project);
    opens_by_hand(&shop);
    let (status, says) = deletes(&host, &project, &archived);
    assert_eq!(status, 422, "{says}");
    let says = text(&says["message"]);
    assert!(says.contains("Bring the project back"), "{says}");
    let told = until_told(&host, 1);
    assert!(told[0].contains("Bring that back first."), "{told:?}");

    let back = json!({ "pause": archived["pause"] });
    host.tap(&format!("/api/projects/{project}/bring-back"), &back);
    taps(&host, &rollout(&host, &task), "leave");
    let archived = archives(&host, &project);
    let (status, says) = deletes(&host, &project, &archived);
    assert_eq!(status, 200, "{says}");
    assert!(shop.flag().0, "the owner moves it now");
    host.stop();
}

/// One of two flags of a brief is done, so only the other one can be allowed again.
#[test]
fn a_flag_left_behind_is_allowed_again_alone() {
    let shop = Shop::new();
    let flags = shop.path("flags.json");
    let mut all: Value = serde_json::from_slice(&fs::read(&flags).unwrap()).unwrap();
    all["flags"]["strip"] = all["flags"]["menu"].clone();
    fs::write(&flags, all.to_string()).unwrap();
    let host = shop.host();
    for kind in [FLAG, NUMBER, PLACE] {
        agree(&host, kind);
    }
    let project = host.add_project(&shop.place);
    let one = shop.design();
    let other = one.split("```rollout").nth(1).unwrap();
    let steps = "steps: 10% for 24 hours, 100% for 24 hours";
    assert!(other.contains(steps));
    let other = other.replace(steps, "steps: 100% for 1 hour");
    let design = format!("{one}\n```rollout{}", other.replace("#menu", "#strip"));
    let task = json!({ "title": "A new menu", "outcome": "People see it.", "workflow": SMALL_CHANGE,
        "fingerprint": host.fingerprint(SMALL_CHANGE), "design": design });
    let task = host.tap(&format!("/api/projects/{project}/tasks"), &task);
    let task = text(&task["id"]).to_owned();
    shop.link_all(&host, &task);
    shop.link(&host, FLAG, "flags.json#strip", &task);
    approve(&host, &task);
    shop.merged(&task);
    let states = |host: &Orchard| {
        let shown = host.task(&task);
        let all = shown["rollouts"].as_array().unwrap().iter();
        all.map(|one| text(&one["state"]).to_owned())
            .collect::<Vec<_>>()
    };
    let end = Instant::now() + Duration::from_secs(120);
    while states(&host) != ["opens", "done"] {
        assert!(Instant::now() < end, "{:?}", states(&host));
        shop.passes(HOUR / 2, 0.01);
        sleep(Duration::from_secs(1));
    }
    host.stop();
    goes_back(&shop);

    let host = shop.host();
    agrees_to_kinds_again(&shop, &host);
    let left = until_seen(&host, &task, |one| {
        text(&one["now"]).contains("10% have it.")
    });
    assert_eq!(states(&host), ["over", "done"]);
    let shown = host.task(&task);
    let plans = shown["rolloutPlans"]["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 1, "{plans:?}");
    assert_eq!(plans[0]["again"], left["id"]);
    let yes = json!({ "publication": 1, "revision": 1, "rollouts": read_plans(&shown) });
    let after = host.tap(&format!("/api/tasks/{task}/rollouts"), &yes);
    assert_eq!(after["rolloutPlans"], Value::Null);
    let all = after["rollouts"].as_array().unwrap();
    assert_eq!(all.len(), 2, "only the newest one of each flag: {all:?}");
    assert_eq!(all[1]["artifactId"], left["artifactId"]);
    assert_ne!(all[1]["id"], left["id"]);
    assert_eq!(waits_for_owner(&host), [""; 0]);
    host.stop();
}

fn links_a_flag_that_can_hang(shop: &Shop, host: &Orchard, task: &str) -> &'static str {
    let kind = agrees_to_a_flag_that_can_hang(shop, host);
    // Two artifact types know such a file, so this names the one.
    let link = json!({ "kindId": kind, "theirs": shop.path("flags.json#menu").display().to_string(),
        "taskId": task, "role": "What it needs", "wants": [] });
    host.tap("/api/artifacts", &link);
    shop.link(host, places::PLACE, "shop.json", task);
    shop.link(host, NUMBER, "errors.jsonl", task);
    kind
}

/// Nobody waits for this look, so what a tap waits for is no limit here.
#[test]
fn a_flag_left_behind_is_read_also_from_a_slow_source() {
    let shop = Shop::new();
    let soon = ("ORCHARD_LIMITS", "look around=200|look before a tap=300");
    let host = Orchard::start_as(&shop.place, Some(soon));
    let task = shop.task(&host);
    let kind = links_a_flag_that_can_hang(&shop, &host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    host.stop();
    goes_back(&shop);
    fs::write(shop.path("slow"), "").unwrap();
    let host = Orchard::start_as(&shop.place, Some(soon));
    until_told(&host, 1);
    agree(&host, kind);
    shop.passes(HOUR, 0.01);
    until_seen(&host, &task, |one| {
        text(&one["now"]).contains("10% have it.")
    });
    host.stop();
}

/// Its program answers only once the file `hangs` is gone, and a second later if there is `slow`.
fn agrees_to_a_flag_that_can_hang(shop: &Shop, host: &Orchard) -> &'static str {
    const KIND: &str = "cafe/slow-flag";
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifact-types/flag-file");
    let folder = shop.place.data().join("artifact-types/slow-flag");
    fs::create_dir_all(&folder).unwrap();
    for name in ["main.py", "file.py", "panel.html"] {
        fs::copy(from.join(name), folder.join(name)).unwrap();
    }
    let kind = fs::read(from.join("artifact-type.json")).unwrap();
    let mut kind: Value = serde_json::from_slice(&kind).unwrap();
    kind["name"] = KIND.into();
    kind["command"] = json!(["python3", "-B", "./slow.py"]);
    fs::write(folder.join("artifact-type.json"), kind.to_string()).unwrap();
    let program = format!(
        "import os, runpy, sys, time\nwhile os.path.exists({:?}):\n    time.sleep(0.05)\n\
         time.sleep(os.path.exists({:?}))\nsys.path.insert(0, '.')\nrunpy.run_path('./main.py', run_name='__main__')\n",
        shop.path("hangs").display().to_string(),
        shop.path("slow").display().to_string()
    );
    fs::write(folder.join("slow.py"), program).unwrap();
    agree(host, KIND);
    KIND
}

/// A number or log whose source changed at the time of its last line, or when the file `changed` says.
fn add_dated_source(shop: &Shop, source: &str, kind_id: &str) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifact-types")
        .join(source);
    let folder = shop.place.data().join("artifact-types/dated");
    fs::create_dir_all(&folder).unwrap();
    fs::copy(from.join("main.mjs"), folder.join("main.mjs")).unwrap();
    let kind = fs::read(from.join("artifact-type.json")).unwrap();
    let mut kind: Value = serde_json::from_slice(&kind).unwrap();
    kind["name"] = kind_id.into();
    kind["command"] = json!(["node", "./dated.mjs"]);
    fs::write(folder.join("artifact-type.json"), kind.to_string()).unwrap();
    let program = r#"
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
const input = readFileSync(0, "utf8");
const instead = existsSync(CHANGED) && readFileSync(CHANGED, "utf8");
const said = execFileSync("node", ["./main.mjs"], { input, encoding: "utf8" }).trim().split("\n").map(JSON.parse);
for (const line of said) {
  const changedAt = instead || (line.reading?.fields.at ?? "2026-01-02T08:00:00Z");
  console.log(JSON.stringify(line.reading ? { ...line, reading: { ...line.reading, changedAt } } : line));
}
"#;
    let changed = json!(shop.path("changed").display().to_string()).to_string();
    fs::write(
        folder.join("dated.mjs"),
        program.replace("CHANGED", &changed),
    )
    .unwrap();
}

/// A slow copy of the source answers with an older state, and its number is a good one.
#[test]
fn a_number_from_an_older_answer_opens_no_flag_further() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    let kind = "cafe/dated-number";
    add_dated_source(&shop, "number-file", kind);
    agree(&host, kind);
    let number = shop.path("errors.jsonl").display().to_string();
    let link = json!({ "kindId": kind, "theirs": number, "taskId": task, "role": "What it needs", "wants": [] });
    shop.link(&host, FLAG, "flags.json#menu", &task);
    shop.link(&host, places::PLACE, "shop.json", &task);
    host.tap("/api/artifacts", &link);
    read_menu_before_approval(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);

    // It says unknown as well until the first answer about this step.
    let number = |is: &str| until_seen(&host, &task, |one| one["numbers"][0]["is"] == is);
    shop.passes(HOUR, 0.01);
    number("good");

    fs::write(shop.path("changed"), "2026-01-01T08:00:00Z").unwrap();
    shop.passes(DAY, 0.01);
    number("unknown");
    assert_eq!(shop.flag(), (true, 10), "{}", rollout(&host, &task));

    fs::remove_file(shop.path("changed")).unwrap();
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 100);
    host.stop();
}

/// The owner puts things away while the source of a flag gives no answer. The test itself waits for 30
/// seconds, and the program of an artifact type has 60.
#[test]
fn a_source_that_hangs_holds_up_no_tap_and_the_owner_hears_the_way_out() {
    let shop = Shop::new();
    let soon = ("ORCHARD_LIMITS", "look around=200|look before a tap=1500");
    let host = Orchard::start_as(&shop.place, Some(soon));
    let task = shop.task(&host);
    links_a_flag_that_can_hang(&shop, &host, &task);
    approve(&host, &task);
    let has = |share: Option<&str>| {
        until_seen(&host, &task, |one| {
            one.get("share").and_then(Value::as_str) == share
        })
    };
    has(Some("0%"));
    let project = text(&host.task(&task)["projectId"]).to_owned();
    let archive = format!("/api/projects/{project}/archive");
    let drop = format!("/api/tasks/{task}/drop");

    fs::write(shop.path("hangs"), "").unwrap();
    let card = host.get(&archive);
    let seen = json!({ "newest": card["newest"], "openTasks": card["openTasks"],
        "stops": [], "pullRequests": [], "waitedForBy": [] });
    for (path, body) in [(&drop, dropping(&host.task(&task))), (&archive, seen)] {
        let (status, says) = host.refused(path, &body);
        assert_eq!(status, 422, "{says}");
        assert!(says.contains("move it yourself first"), "{says}");
    }
    has(None);
    // What it says in the end still counts.
    fs::remove_file(shop.path("hangs")).unwrap();
    has(Some("0%"));

    fs::write(shop.path("hangs"), "").unwrap();
    host.refused(&drop, &dropping(&host.task(&task)));
    let one = has(None);
    taps(&host, &one, "leave");
    host.tap(&drop, &dropping(&host.task(&task)));
    fs::remove_file(shop.path("hangs")).unwrap();
    host.stop();
}

const EVERY_DAY: i64 = 14 * DAY;

/// A worker changes the menu and the owner accepts the result. The pull
/// request reports the merge before the local repository sees it.
fn builds_and_sends(shop: &Shop, host: &Orchard, task: &str, menu: &str) -> String {
    let done = r#"call finish_phase {"summary": "Done", "gaps": [], "handled": "$ids"}"#;
    let ends = format!("{done}\nfinish\n");
    shop.place
        .script("default", &format!("call take_messages {{}}\n{ends}"));
    shop.place.script(
        "implement",
        &format!("call take_messages {{}}\nwrite menu.txt {menu}\n{ends}"),
    );
    let phases = host.task(task)["phases"].clone();
    for one in phases.as_array().unwrap() {
        let name = text(&one["name"]);
        // It waits for the one before, and only after that one it goes on.
        let now = host.task(task);
        if phase(&now, name)["status"] == "continue" {
            host.resume(task, name);
        } else {
            host.start_phase(task, name);
        }
        host.until_status(task, name, "result");
        host.accept(task, name, true);
    }
    let shown = host.until(task, "Implement", |phase| {
        phase["delivery"]["state"] == "delivered"
    });
    let branch = text(&phase(&shown, "Implement")["branch"]);
    let commit = shop.place.git(&["rev-parse", branch]).trim().to_owned();
    // As if a pull request had been merged, so that a place can be asked about its commit. The second one
    // follows the first, as it does when a change is sent after a merge.
    let before = format!("SELECT id FROM sendings WHERE task='{task}' AND later IS NULL");
    for id in shop.place.rows(&before) {
        shop.place.sql(&format!(
            "UPDATE sendings SET later='{commit}' WHERE id='{id}'"
        ));
    }
    shop.place.merged(task, &commit);
    shop.place.sql(&format!(
        "UPDATE sendings SET commit_id='{commit}', merge=(SELECT count(*) FROM sendings WHERE task='{task}'),
            result=(SELECT r.id FROM results r JOIN phases p ON p.space=r.space
            AND p.id=r.phase WHERE p.task='{task}' AND r.decision='accepted' AND r.superseded=0
            ORDER BY p.position DESC LIMIT 1) WHERE id='{commit}'"
    ));
    commit
}

fn repository_sees_merge(shop: &Shop, commit: &str) {
    shop.place.git(&["update-ref", "refs/heads/main", commit]);
    let seen = format!(
        "SELECT EXISTS(SELECT 1 FROM words w JOIN sendings s
         ON w.space=s.space AND w.task=s.task AND w.result=s.result
         WHERE s.id='{commit}' AND w.source='repository' AND w.point='merged' AND w.reached AND w.fresh)"
    );
    let end = Instant::now() + Duration::from_secs(60);
    while shop.place.number(&seen) != Some(1) {
        assert!(Instant::now() < end, "no repository report for {commit}");
        sleep(Duration::from_millis(50));
    }
}

/// The same as [`OFTEN`], and it also reads the repository each second. Only that says that a change is merged.
const REPOSITORY_TOO: (&str, &str) = ("ORCHARD_LIMITS", "look around=200|sweep=1000");

/// This runs in the shop now, and the owner lets Orchard look there. By itself it looks once a minute.
fn runs_now(shop: &Shop, host: &Orchard, task: &str, has: &[&str]) {
    shop.runs(has);
    let merged = until_seen(host, task, |one| one["end"]["places"][0].is_object());
    let place = text(&merged["end"]["places"][0]["artifactId"]);
    host.tap(&format!("/api/artifacts/{place}/look"), &json!({}));
}

fn end_tap(shown: &Value, does: &str) -> (String, Value) {
    let body = json!({ "does": does, "shown": shown["end"]["shown"] });
    (format!("{}/end", flag_path(shown)), body)
}

fn until_end(host: &Orchard, task: &str, says: &str) -> Value {
    // A new deployment answer does not hurry the flag's next look.
    let flag = text(&rollout(host, task)["artifactId"]).to_owned();
    host.tap(&format!("/api/artifacts/{flag}/look"), &json!({}));
    until_seen(host, task, |one| text(&one["end"]["now"]).contains(says))
}

/// The flag has gone to everyone, its days are over, and an agent took it out of the code. That is merged
/// and does not run yet. Gives the commit.
fn is_out_of_the_code(shop: &Shop, host: &Orchard, task: &str) -> String {
    let commit = builds_and_sends(shop, host, task, "if on(menu)");
    repository_sees_merge(shop, &commit);
    shop.runs(&[&commit]);
    shop.passes(HOUR, 0.01);
    // The time of a step begins with the look that saw it, and not with the file.
    let seen = |share: &str| {
        until_seen(host, task, |one| {
            one["share"] == share && one["moves"][0]["seen"] == true
        })
    };
    seen("10%");
    shop.passes(DAY, 0.01);
    seen("100%");
    shop.passes(DAY, 0.01);
    // The card is made of two reads, and the last step can end between them.
    until_seen(host, task, |one| {
        let says = text(&one["end"]["now"]);
        one["state"] == "done" && says.contains("The schedule leaves it there for 14 days.")
    });
    assert_ne!(host.task(task)["stage"], "done", "its flag is still there");
    assert_eq!(waits_for_owner(host), [""; 0]);
    shop.waits(EVERY_DAY);
    // The files that name the flag belong to the question, and the Host searches them a moment later.
    let asks = until_seen(host, task, |one| {
        let says = text(&one["end"]["now"]);
        says.contains("Shall an agent take the flag out of the code?")
            && one["end"]["names"].is_array()
    });
    assert_eq!(waits_for_owner(host).len(), 1);
    let (path, body) = end_tap(&asks, "take_out");
    let after = host.tap(&path, &body);
    let says = text(&after["takesOut"][0]);
    assert!(says.contains("going back takes a new change"), "{after}");
    let commit = builds_and_sends(shop, host, task, "always");
    repository_sees_merge(shop, &commit);
    commit
}

#[test]
fn a_merge_report_before_the_first_increase_refuses_it_once_then_retries() {
    let shop = Shop::new();
    let (at, hold) = Hold::at(&shop.place, "a flag moves");
    let program = own(env!("CARGO_BIN_EXE_orchard"));
    let host = Orchard::start_with(
        &program,
        &shop.place,
        &[REPOSITORY_TOO, ("ORCHARD_HOLD_AT", &at)],
    );
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    let commit = builds_and_sends(&shop, &host, &task, "if on(menu)");
    hold.on();
    shop.runs(&[&commit]);
    shop.passes(HOUR, 0.01);
    hold.until_there();
    // Keep the poller from refreshing the deployment between the new merge
    // report and the last check. Its successful answer is still on file.
    let place = format!("WHERE kind='{PLACE}'");
    shop.place.sql(&format!(
        "UPDATE artifacts SET not_before={} {place}",
        shop.now() + HOUR
    ));
    repository_sees_merge(&shop, &commit);
    hold.go_on();
    let card = until_seen(&host, &task, |one| one["nextAt"].is_string());
    assert!(
        text(&card["now"]).contains("Something changed before it could be sent."),
        "{card}"
    );
    assert!(
        text(&card["now"]).contains("Orchard tries again."),
        "{card}"
    );
    assert_eq!(shop.flag(), (false, 0));
    assert_eq!(shop.moves(), ["10.0 refused"]);
    shop.place
        .sql(&format!("UPDATE artifacts SET not_before=NULL {place}"));
    shop.passes(2 * MINUTE, 0.01);
    until_share(&shop, &host, &task, 10);
    assert_eq!(shop.moves(), ["10.0 refused", "10.0 did"]);
    host.stop();
}

/// The question for the delete, with what the Host found in the code that is there now. It stands there a
/// moment earlier with the files from before, and refuses a tap at that.
fn until_delete(host: &Orchard, task: &str) -> Value {
    look_at_both(host, task);
    until_seen(host, task, |one| {
        text(&one["end"]["now"]).contains("Delete it?") && one["end"]["names"] == json!([])
    })
}

// The owner asks both sources instead of waiting a minute after a restart.
// Neither answer may hurry the other one.
fn look_at_both(host: &Orchard, task: &str) {
    let card = until_seen(host, task, |one| one["end"]["places"][0].is_object());
    for id in [&card["end"]["places"][0]["artifactId"], &card["artifactId"]] {
        host.tap(&format!("/api/artifacts/{}/look", text(id)), &json!({}));
    }
}

fn until_done(host: &Orchard, task: &str) {
    let end = Instant::now() + Duration::from_secs(60);
    while host.task(task)["stage"] != "done" {
        assert!(Instant::now() < end, "{}", rollout(host, task));
        sleep(Duration::from_millis(50));
    }
}

fn has_flag(shop: &Shop) -> bool {
    let all = fs::read_to_string(shop.path("flags.json")).unwrap();
    let all: Value = serde_json::from_str(&all).unwrap();
    // The other flag of the file is none of its business.
    assert_eq!(all["flags"]["banner"]["state"], "DISABLED", "{all}");
    all["flags"].get("menu").is_some()
}

fn ends(shop: &Shop) -> Vec<String> {
    shop.place.rows(
        "SELECT x.runs||' '||x.state||' '||x.by FROM flag_deletes d
        JOIN artifact_actions x ON x.space=d.space AND x.id=d.action ORDER BY d.rowid",
    )
}

/// From a flag that everyone has to none, with the real artifact type and a shop that gets each change later.
#[test]
fn a_flag_that_everyone_has_goes_out_of_the_code_and_the_owner_deletes_it() {
    let shop = Shop::new();
    let host = Orchard::start_as(&shop.place, Some(REPOSITORY_TOO));
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    let commit = is_out_of_the_code(&shop, &host, &task);
    runs_now(&shop, &host, &task, &[]);
    let merged = until_end(&host, &task, "does not run at “The shop” yet");
    assert_eq!(merged["end"]["places"][0]["is"], "not_yet", "{merged}");
    let (path, body) = end_tap(&merged, "delete");
    assert_eq!(host.refused(&path, &body).0, 409, "merged is not live");

    runs_now(&shop, &host, &task, &[&commit]);
    let asks = until_delete(&host, &task);
    // A file never says who reads its flags.
    let reads = text(&asks["end"]["reads"]);
    assert!(reads.starts_with("Unknown."), "{asks}");
    let artifact = text(&asks["artifactId"]);
    let page = host.get(&format!("/api/artifacts/{artifact}"));
    // An ordinary button cannot name it, whatever somebody sends.
    let act = json!({ "action": "end", "version": page["version"], "reading": page["reading"],
        "shown": "k", "input": [] });
    let (status, says) = host.refused(&format!("/api/artifacts/{artifact}/act"), &act);
    assert!((400..500).contains(&status), "{status} {says}");

    assert_ne!(
        shop.place.rows("SELECT ran FROM flag_ends WHERE ran<>'[]'"),
        [""; 0]
    );
    // The shop takes its release back while the page is open. Nobody told Orchard.
    shop.runs(&[]);
    let (path, body) = end_tap(&asks, "delete");
    assert_eq!(host.refused(&path, &body).0, 409, "it does not run now");
    assert!(has_flag(&shop));
    let back = until_end(&host, &task, "somebody took it back there");
    assert_eq!(back["end"]["wrong"], true, "{back}");
    // Nobody can look at the place at all.
    let there = fs::read_to_string(shop.path("shop.json")).unwrap();
    fs::write(shop.path("shop.json"), "?").unwrap();
    assert!((400..500).contains(&host.refused(&path, &body).0));
    fs::write(shop.path("shop.json"), there).unwrap();
    assert_eq!(ends(&shop), [""; 0]);

    runs_now(&shop, &host, &task, &[&commit]);
    let asks = until_delete(&host, &task);
    // Somebody turns it down in the file, and the page is a moment old.
    let file = fs::read_to_string(shop.path("flags.json")).unwrap();
    let other = file.replace("ENABLED", "DISABLED");
    assert_ne!(other, file);
    fs::write(shop.path("flags.json"), &other).unwrap();
    let (path, body) = end_tap(&asks, "delete");
    assert_eq!(host.refused(&path, &body).0, 409, "it is another flag now");
    assert!(has_flag(&shop));

    let asks = until_seen(&host, &task, |one| {
        one["end"]["shown"] != body["shown"] && !one["end"]["delete"].is_null()
    });
    let (path, body) = end_tap(&asks, "delete");
    let gone = host.tap(&path, &body);
    assert!(!has_flag(&shop), "{gone}");
    assert_eq!(gone["rollouts"][0]["end"]["over"], true, "{gone}");
    until_done(&host, &task);
    assert_eq!(ends(&shop), ["end did owner"]);
    assert_eq!(waits_for_owner(&host), [""; 0]);
    host.stop();
}

/// What happens between the tap of the owner and the end of the program, one after the other: the release is
/// taken back right before it would run, and Orchard dies before it and after it. One tap deletes the flag
/// once or not at all, and nobody has to guess which.
#[test]
fn what_comes_between_a_tap_and_its_program_deletes_a_flag_once_or_not_at_all() {
    let shop = Shop::new();
    let host = Orchard::start_as(&shop.place, Some(REPOSITORY_TOO));
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    let commit = is_out_of_the_code(&shop, &host, &task);
    runs_now(&shop, &host, &task, &[&commit]);
    until_delete(&host, &task);
    host.stop();
    let program = own(env!("CARGO_BIN_EXE_orchard"));

    let (at, hold) = Hold::at(&shop.place, "a flag is deleted");
    let held = Orchard::start_with(
        &program,
        &shop.place,
        &[REPOSITORY_TOO, ("ORCHARD_HOLD_AT", &at)],
    );
    let (path, body) = end_tap(&until_delete(&held, &task), "delete");
    hold.on();
    std::thread::scope(|scope| {
        let taps = scope.spawn(|| held.try_tap(&path, &body));
        hold.until_there();
        runs_now(&shop, &held, &task, &[]);
        until_seen(&held, &task, |one| {
            one["end"]["places"][0]["is"] == "taken_back"
        });
        hold.go_on();
        taps.join().unwrap();
    });
    until_end(&held, &task, "somebody took it back there");
    assert!(has_flag(&shop), "its program did not run");
    assert_eq!(ends(&shop), ["end refused owner"]);
    runs_now(&shop, &held, &task, &[&commit]);
    until_delete(&held, &task);
    held.stop();

    let dies = |point| {
        let dying = Orchard::start_with(
            &program,
            &shop.place,
            &[REPOSITORY_TOO, ("ORCHARD_DIE_AT", point)],
        );
        let (path, body) = end_tap(&until_delete(&dying, &task), "delete");
        assert!(dying.try_tap(&path, &body).is_none(), "{point}: it died");
        dying.died();
    };
    dies("a flag is deleted");
    assert!(has_flag(&shop));
    let host = Orchard::start_as(&shop.place, Some(REPOSITORY_TOO));
    // It looks first, and asks again once a source would show it.
    shop.passes(10 * MINUTE, 0.01);
    until_delete(&host, &task);
    assert!(has_flag(&shop));
    assert_eq!(ends(&shop).len(), 2, "nothing was tried again");
    assert_eq!(waits_for_owner(&host).len(), 1);
    host.stop();

    dies("an artifact type did it");
    assert!(!has_flag(&shop));
    let host = Orchard::start_as(&shop.place, Some(REPOSITORY_TOO));
    look_at_both(&host, &task);
    until_done(&host, &task);
    // The flag is gone, but neither interrupted attempt left a receipt.
    assert_eq!(
        ends(&shop),
        ["end refused owner", "end unsure owner", "end unsure owner"]
    );
    host.stop();
}

#[test]
fn a_restored_flag_waits_for_the_owner_after_an_interrupted_increase() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    host.stop();
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    let file = shop.path("flags.json");
    let original = fs::read(&file).unwrap();
    Orchard::dies(
        &shop.place,
        &[OFTEN, ("ORCHARD_DIE_AT", "an artifact type did it")],
    );
    assert_eq!(shop.flag(), (true, 10));
    fs::write(file, original).unwrap();

    shop.passes(5 * MINUTE, 0.01);
    let host = shop.host();
    let now = until_seen(&host, &task, |one| one["state"] == "asks" || shop.flag().0);
    assert_eq!(shop.flag(), (false, 0), "{:?}", shop.moves());
    assert_eq!(shop.moves(), ["10.0 unsure"]);
    assert_eq!(now["state"], "asks");
    assert!(text(&now["now"]).contains("Nobody knows whether"), "{now}");
    assert_eq!(waits_for_owner(&host).len(), 1);
    host.stop();
}

#[test]
fn an_interrupted_turn_off_is_retried_if_the_flag_is_on_again() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    host.stop();
    let file = shop.path("flags.json");
    let open = fs::read(&file).unwrap();
    shop.passes(HOUR, 0.4);
    Orchard::dies(
        &shop.place,
        &[OFTEN, ("ORCHARD_DIE_AT", "an artifact type did it")],
    );
    assert!(!shop.flag().0);
    fs::write(file, open).unwrap();
    shop.passes(5 * MINUTE, 0.01);
    let host = shop.host();
    until_state(&host, &task, "asks");
    assert!(!shop.flag().0);
    assert_eq!(shop.moves(), ["10.0 did", "0.0 unsure", "0.0 did"]);
    host.stop();
}

#[test]
fn a_schedule_in_the_brief_waits_for_a_design_and_its_own_yes() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task_of(&host, BUILD_A_CHANGE);
    let before = host.task(&task);
    assert!(before["rolloutPlans"].is_null());
    let (path, body) = accepting(&before);
    let accepted = host.tap(&path, &body);
    assert!(accepted["rolloutPlans"].is_null());
    assert_eq!(accepted["rollouts"], json!([]));

    let mine = json!({ "after": 1, "text": shop.design(), "isDesign": true, "accepted": 1 });
    host.tap(&format!("/api/tasks/{task}/design"), &mine);
    shop.link_all(&host, &task);
    let shown = host.task(&task);
    let mut yes = without_review(&shown);
    yes["rollouts"] = read_plans(&shown);
    assert_eq!(yes["rollouts"].as_array().unwrap().len(), 1);
    let now = host.tap(&format!("/api/tasks/{task}/approve"), &yes);
    assert!(now["rolloutPlans"].is_null());
    assert_eq!(now["rollouts"].as_array().unwrap().len(), 1);
}

#[test]
fn a_pause_keeps_its_warning_when_a_number_is_lost_across_a_restart() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    let first = until_share(&shop, &host, &task, 10);
    shop.passes(HOUR, 0.01);
    until_seen(&host, &task, |one| one["numbers"][0]["is"] == "good");
    taps(&host, &first, "pause");
    until_seen(&host, &task, |one| {
        one["paused"] == true && text(&one["now"]).starts_with("It is paused.")
    });
    let withdraw = |host: &Orchard| {
        let kinds = host.get("/api/kinds");
        let kind = kinds["attached"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["id"] == NUMBER)
            .unwrap();
        let to = format!("/api/kinds/{}/take-back", NUMBER.replace('/', "%2F"));
        host.tap(&to, &json!({ "at": kind["yesAt"] }));
        shop.waits(MINUTE);
        until_seen(host, &task, |one| {
            one["numbers"][0]["is"] == "unknown" && !text(&one["now"]).contains("unavailable")
        });
    };
    let before = shop.now();
    withdraw(&host);
    host.stop();
    // The allowance runs from the last line, even when a tap causes an extra look.
    let since = shop
        .place
        .rows("SELECT CAST(value AS TEXT) FROM rollouts, json_each(missing_since)");
    let since: i64 = since[0].parse().unwrap();
    assert!((before - MINUTE..=shop.now()).contains(&since));
    shop.waits(since + 14 * MINUTE - shop.now());
    let after = shop.now();
    let host = shop.host();
    until_seen(&host, &task, |one| {
        one["paused"] == true
            && one["numbers"][0]["is"] == "unknown"
            && !shop
                .place
                .rows(&format!(
                    "SELECT id FROM rollouts WHERE asked_at >= {after}"
                ))
                .is_empty()
    });
    assert_eq!(waits_for_owner(&host), [""; 0]);
    shop.waits(2 * MINUTE);
    let warned = until_seen(&host, &task, |one| {
        waits_for_owner(&host).len() == 1 && text(&one["now"]).contains("unavailable")
    });
    assert_eq!(warned["paused"], true);
    let told = waits_for_owner(&host);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].contains("errors.jsonl") && told[0].contains("paused"),
        "{told:?}"
    );
    agree(&host, NUMBER);
    shop.passes(HOUR, 0.01);
    until_seen(&host, &task, |one| one["numbers"][0]["is"] == "good");
    assert!(waits_for_owner(&host).is_empty());
    assert_eq!(shop.flag(), (true, 10));
    taps(&host, &rollout(&host, &task), "go_on");
    shop.passes(2 * DAY, 0.01);
    until_share(&shop, &host, &task, 100);
    withdraw(&host);
    shop.waits(16 * MINUTE);
    until_seen(&host, &task, |_| waits_for_owner(&host).len() == 1);
    assert_eq!(waits_for_owner(&host).len(), 1);
    agree(&host, NUMBER);
    shop.passes(HOUR, 0.4);
    until_state(&host, &task, "asks");
    assert!(!shop.flag().0);
    host.stop();
}

#[test]
fn a_new_step_has_time_for_its_first_number_on_the_page_too() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    let after = shop.now();
    shop.waits(2 * MINUTE);
    let early = seen_after(&shop, &host, &task, after + MINUTE);
    assert!(!text(&early["now"]).contains("unavailable"), "{early}");
    assert_eq!(waits_for_owner(&host), [""; 0]);
    shop.passes(5 * MINUTE, 0.01);
    until_seen(&host, &task, |one| one["numbers"][0]["is"] == "good");
    host.stop();
}

fn seen_after(shop: &Shop, host: &Orchard, task: &str, after: i64) -> Value {
    let query = format!("SELECT id FROM rollouts WHERE asked_at > {after}");
    until_seen(host, task, |one| {
        !shop.place.rows(&query).is_empty() && &rollout(host, task) == one
    })
}

#[test]
fn a_quiet_file_keeps_a_paused_flag_watched_until_the_lines_stop() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    let first = until_share(&shop, &host, &task, 10);
    taps(&host, &first, "pause");
    until_seen(&host, &task, |one| {
        text(&one["now"]).starts_with("It is paused.")
    });
    let after = shop.now();
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(shop.path("errors.jsonl"))
        .unwrap();
    for minute in 1..=17 {
        let time = orchard_core::moment::moment(after + minute * MINUTE);
        writeln!(file, r#"{{"time":"{time}","value":null,"count":0}}"#).unwrap();
    }
    shop.waits(17 * MINUTE);
    let quiet = seen_after(&shop, &host, &task, after + 16 * MINUTE);
    assert_eq!(waits_for_owner(&host), [""; 0]);
    assert!(!text(&quiet["now"]).contains("unavailable"), "{quiet}");
    assert_eq!(quiet["paused"], true);
    assert_eq!(shop.flag(), (true, 10));
    shop.waits(14 * MINUTE);
    let before = seen_after(&shop, &host, &task, after + 30 * MINUTE);
    assert!(!text(&before["now"]).contains("unavailable"), "{before}");
    assert_eq!(waits_for_owner(&host), [""; 0]);
    shop.waits(2 * MINUTE);
    let lost = seen_after(&shop, &host, &task, after + 32 * MINUTE);
    assert!(text(&lost["now"]).contains("unavailable"), "{lost}");
    assert_eq!(waits_for_owner(&host).len(), 1);
    host.stop();
}

#[test]
fn two_silent_sources_never_call_each_other_back() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    let id = |name: &str| {
        shop.place.rows(&format!(
            "SELECT id FROM artifacts WHERE theirs LIKE '%{name}%'"
        ))[0]
            .clone()
    };
    let (flag, place) = (id("flags.json"), id("shop.json"));
    let look = |id: &str| host.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
    let looks = || {
        shop.place.rows(&format!(
            "SELECT id||' '||looks FROM artifacts WHERE id IN ('{flag}','{place}') ORDER BY id"
        ))
    };
    let saved = fs::read(shop.path("shop.json")).unwrap();
    let flags = fs::read(shop.path("flags.json")).unwrap();
    fs::write(shop.path("shop.json"), "?").unwrap();
    look(&place);
    fs::write(shop.path("flags.json"), "?").unwrap();
    look(&flag);
    // The Host looks around every 200 ms. Neither artifact type is due for a minute.
    sleep(Duration::from_secs(1));
    let silent = looks();
    sleep(Duration::from_secs(3));
    assert_eq!(
        looks(),
        silent,
        "each failure must wait for its own interval"
    );
    fs::write(shop.path("shop.json"), saved).unwrap();
    look(&place);
    let recovered = looks();
    assert_ne!(recovered, silent);
    sleep(Duration::from_secs(1));
    assert_eq!(
        looks(),
        recovered,
        "one healthy source cannot hurry the silent one"
    );
    fs::write(shop.path("flags.json"), flags).unwrap();
    look(&flag);
    let known = shop.place.rows(&format!(
        "SELECT id FROM artifacts WHERE id IN ('{flag}','{place}') AND why IS NULL AND kept=looks"
    ));
    assert_eq!(known.len(), 2, "one good look at each is enough");
    host.stop();
}

#[test]
fn sources_that_are_back_after_hours_are_asked_at_their_usual_interval() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    host.stop();
    for since in [120, 10_800] {
        let changed = shop.place.rows(&format!(
            "UPDATE artifacts SET why='Offline', gone=0, not_before=NULL,
             why_since=unixepoch()*1000-{since}*1000, asked_at=unixepoch()*1000-120000 RETURNING id"
        ));
        assert_eq!(changed.len(), 3);
        let host = shop.host();
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let waiting = shop
                .place
                .rows("SELECT kind FROM artifacts WHERE why IS NOT NULL");
            if waiting.is_empty() {
                break;
            }
            assert!(Instant::now() < end, "after {since} seconds: {waiting:?}");
            sleep(Duration::from_millis(50));
        }
        host.stop();
    }
}

#[test]
fn a_retry_date_in_the_past_never_calls_a_source_back_at_once() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    fs::write(shop.path("shop.json"), "?").unwrap();
    let id = shop
        .place
        .rows(&format!("SELECT id FROM artifacts WHERE kind='{PLACE}'"))[0]
        .clone();
    let looks = || {
        shop.place
            .number(&format!("SELECT looks FROM artifacts WHERE id='{id}'"))
            .unwrap()
    };
    for wait in [None, Some("-30"), Some("3600")] {
        if let Some(seconds) = wait {
            fs::write(shop.path("shop.json.until"), seconds).unwrap();
        }
        host.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
        let before = looks();
        let date = shop
            .place
            .number(&format!("SELECT not_before FROM artifacts WHERE id='{id}'"));
        match wait {
            None => assert!(date.is_none()),
            Some("-30") => assert!(date.unwrap() < shop.now()),
            _ => assert!(date.unwrap() > shop.now()),
        }
        // The Host has several rounds in two seconds. The place's own interval is a minute.
        sleep(Duration::from_secs(2));
        assert_eq!(looks(), before, "retry date {wait:?}");
    }
    host.stop();
}

#[test]
fn a_second_change_reaches_the_open_quarter_but_acceptance_never_moves_the_flag() {
    let shop = Shop::new();
    shop.place.script("implement", "call get_brief {}\ncall take_messages {}\nappend notes.md More.\ncall finish_phase {\"summary\":\"Done\",\"gaps\":[],\"handled\":\"$ids\"}\nfinish\n");
    shop.place.script("verify","call take_messages {}\ncall finish_phase {\"summary\":\"Read\",\"gaps\":[],\"handled\":\"$ids\"}\nfinish\n");
    shop.place.script("review", CLEAR);
    let host = shop.host();
    for kind in [FLAG, PLACE] {
        agree(&host, kind);
    }
    let project = host.add_project_with(&shop.place, &json!([]));
    let file = shop.path("flags.json");
    let design = format!(
        "{TWO_CHANGES}\n```behind\nchange: page\nflag: {}#menu\nvariant: new\nruns in: {}\n```",
        file.display(),
        shop.path("shop.json").display()
    );
    let task = host.draft_task(&project, "Menu", SMALL_CHANGE, &design);
    let approve = format!("/api/tasks/{task}/approve");
    assert!(host.task(&task)["behind"]["shown"].is_null());
    let flag = shop.link(&host, FLAG, "flags.json#menu", &task);
    shop.link(&host, PLACE, "shop.json", &task);
    let view = host.task(&task);
    let mut seen = approval(&view);
    seen["changes"] = read_changes(&view);
    assert_eq!(host.refused(&approve, &seen).0, 409);
    seen["behind"] = view["behind"]["shown"].clone();
    assert!(seen["behind"].is_string(), "{}", view["behind"]);
    host.tap(&approve, &seen);
    let page = |change| of(&host.task(&task), change);
    for change in 0..2 {
        for name in ["Implement", "Verify", "Review"] {
            let (path, body) = start(&page(change), name);
            host.tap(&path, &body);
            let began = Instant::now();
            while phase(&page(change), name)["status"] != "result" {
                assert!(
                    began.elapsed() < Duration::from_secs(30),
                    "{}",
                    phase(&page(change), name)
                );
                sleep(Duration::from_millis(50));
            }
            if change == 1 && name == "Review" {
                break;
            }
            let (path, mut body) = decide(&page(change), name, "accept");
            assert_eq!(body["effects"], json!([]));
            body["despiteChecks"] = true.into();
            host.tap(&path, &body);
        }
    }
    let effect = || page(1)["afterAcceptance"]["accept"][0].clone();
    assert!(
        text(&effect()["says"]).contains("Off for everyone."),
        "{}",
        effect()
    );
    let look = format!("/api/artifacts/{flag}/look");
    let mut flags: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let mut change = |key: &str| {
        let menu = &mut flags["flags"]["menu"];
        menu["state"] = "ENABLED".into();
        menu["targeting"]["fractional"] = json!([{"var":key},["new",25],["classic",75]]);
        fs::write(&file, flags.to_string()).unwrap();
    };
    let (path, mut off) = decide(&page(1), "Review", "accept");
    off["despiteChecks"] = true.into();
    change("targetingKey");
    assert_eq!(host.refused(&path, &off).0, 409);
    let now = effect();
    assert_eq!(now["fact"]["kind"], "exposure", "{now}");
    assert!(text(&now["says"]).contains("“25%”"), "{now}");
    assert!(text(&now["says"]).contains("Deployment unknown."));
    let (path, mut old) = decide(&page(1), "Review", "accept");
    old["despiteChecks"] = true.into();
    let mut blind = old.clone();
    blind["effects"] = json!([]);
    assert_eq!(host.refused(&path, &blind).0, 409);
    change("account");
    assert_eq!(host.refused(&path, &old).0, 409);
    assert_eq!(effect()["says"], now["says"]);
    assert_ne!(effect()["fact"], now["fact"]);
    assert_eq!(phase(&page(1), "Review")["status"], "result");
    fs::write(&file, "not a flag file").unwrap();
    host.tap(&look, &json!({}));
    assert!(
        text(&effect()["says"]).contains("Cannot tell who"),
        "{}",
        effect()
    );
    let (_, mut yes) = decide(&page(1), "Review", "accept");
    yes["despiteChecks"] = true.into();
    host.tap(&path, &yes);
    assert_eq!(phase(&page(1), "Review")["status"], "done");
    assert_eq!(fs::read_to_string(&file).unwrap(), "not a flag file");
    assert!(shop.moves().is_empty());
    assert_eq!(host.task(&task)["rollouts"], json!([]));
    host.stop();
}

#[test]
fn only_the_review_that_finishes_the_change_shows_the_artifact_types_own_words() {
    const PREVIEW: &str = "cafe/preview";
    let shop = Shop::new();
    let folder = shop.place.data().join("artifact-types/preview");
    fs::create_dir_all(&folder).unwrap();
    let kind = json!({
        "format":1,"name":PREVIEW,"version":"1.0.0","title":"Preview",
        "description":"Who has the menu.","command":["node","./preview.mjs"],
        "finds":[{"says":"Name","example":"preview/menu","starts":["preview/"]}],
        "fields":[{"name":"audience","title":"Who","type":"text"},
            {"name":"off_for_everyone","title":"Off for everyone","type":"yes_no"}],
        "reaches":["Only a test."]
    });
    fs::write(folder.join("artifact-type.json"), kind.to_string()).unwrap();
    fs::write(
        folder.join("preview.mjs"),
        r#"
import {readFileSync} from "node:fs";
const asked = JSON.parse(readFileSync(0,"utf8"));
const say = (line) => console.log(JSON.stringify(line));
if (asked.question === "find") say({found:{id:asked.text,title:"Preview"}});
for (const {id} of asked.artifacts ?? []) say({id,reading:{title:"Preview",version:"v1",
    fields:{audience:"Staff, and 5% in Europe",off_for_everyone:false},entries:[]}});
say({done:true});
"#,
    )
    .unwrap();
    let pack = shop.place.path("packs/together");
    let flow = pack.join("workflows/change");
    fs::create_dir_all(&flow).unwrap();
    fs::write(
        pack.join("pack.json"),
        json!({"format":1,"name":"together","version":"1.0.0",
        "description":"Review together.","skills":[],"workflows":["change"]})
        .to_string(),
    )
    .unwrap();
    let names = ["Code", "Tests"];
    let reviews = names.map(|name| {
        json!({"name":name,"purpose":format!("Check {name}."),"proof":"A word.",
        "skills":[],"readOnly":true,"review":true})
    });
    fs::write(flow.join("workflow.json"), json!({"version":"1.0.0","name":"Change","description":"One change.",
        "phases":[{"name":"Build","steps":[{"name":"Implement","purpose":"Build it.","proof":"A file.","skills":[],"readOnly":false}]},
        {"name":"Review","parallel":true,"steps":reviews}]}).to_string()).unwrap();
    fs::write(flow.join("design.md"), DESIGN).unwrap();
    shop.place.script(
        "implement",
        "write bells.txt Loud\ncall finish_phase {\"summary\":\"Built\",\"gaps\":[]}\nfinish\n",
    );
    for name in names {
        shop.place.script(&name.to_lowercase(), CLEAR);
    }
    let host = shop.host();
    for kind in [PREVIEW, PLACE] {
        agree(&host, kind);
    }
    let project = host.add_project_with(&shop.place, &json!([]));
    let design = format!(
        "{DESIGN}\n```behind\nflag: preview/menu\nruns in: {}\n```",
        shop.path("shop.json").display()
    );
    let task = host.draft_task(&project, "Menu", "together/change", &design);
    let flag=host.tap("/api/artifacts",&json!({"kindId":PREVIEW,"theirs":"preview/menu","taskId":task,"role":"Preview","wants":[]}));
    shop.link(&host, PLACE, "shop.json", &task);
    let view = host.task(&task);
    let mut yes = approval(&view);
    yes["optional"] = json!(names.map(|name| json!({"part":"step","name":name,"on":true})));
    yes["behind"] = view["behind"]["shown"].clone();
    host.tap(&format!("/api/tasks/{task}/approve"), &yes);
    host.start_phase(&task, "Implement");
    host.until_status(&task, "Implement", "result");
    host.accept(&task, "Implement", true);
    for name in names {
        host.start_phase(&task, name);
        host.until_status(&task, name, "result");
    }
    let (path, old) = decide(&host.task(&task), "Code", "only_accept");
    assert_eq!(old["effects"], json!([]));
    host.accept(&task, "Tests", true);
    host.tap(
        &format!("/api/artifacts/{}/look", text(&flag["id"])),
        &json!({}),
    );
    assert_eq!(host.refused(&path, &old).0, 409);
    let view = host.task(&task);
    let effect = &view["afterAcceptance"]["onlyAccept"][0];
    assert!(
        text(&effect["says"]).contains("“Staff, and 5% in Europe”"),
        "{effect}"
    );
    assert!(text(&effect["says"]).contains("may reach people"));
    let (_, mut now) = decide(&view, "Code", "only_accept");
    now["despiteChecks"] = true.into();
    host.tap(&path, &now);
    assert_eq!(phase(&host.task(&task), "Code")["status"], "done");
    assert!(shop.moves().is_empty());
    host.stop();
}

fn before_last_step(optional: bool, flag: Option<&str>) -> (Shop, Orchard, String) {
    let shop = Shop::new();
    if optional {
        with_a_rollout(&shop.place);
        let file = shop.place.path("packs/own/workflows/ship/workflow.json");
        let mut pack: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        pack["phases"].as_array_mut().unwrap().pop();
        fs::write(file, pack.to_string()).unwrap();
    }
    shop.place.script(
        "implement",
        "write bells.txt Loud\ncall finish_phase {\"summary\":\"Built\",\"gaps\":[]}\nfinish\n",
    );
    let host = shop.host();
    for kind in [FLAG, PLACE] {
        agree(&host, kind);
    }
    let project = host.add_project_with(&shop.place, &json!([]));
    let design = flag.map_or_else(
        || DESIGN.to_owned(),
        |variant| behind_menu(&shop, "flags.json", variant),
    );
    let task = host.draft_task(
        &project,
        "Menu",
        if optional { "own/ship" } else { SMALL_CHANGE },
        &design,
    );
    shop.link(&host, PLACE, "shop.json", &task);
    shop.link(&host, FLAG, "flags.json#menu", &task);
    let view = host.task(&task);
    let mut yes = approval(&view);
    if optional {
        yes["optional"] = switched(true, false);
    }
    if flag.is_some() {
        yes["behind"] = view["behind"]["shown"].clone();
    }
    host.tap(&format!("/api/tasks/{task}/approve"), &yes);
    host.start_phase(&task, "Implement");
    host.until_status(&task, "Implement", "result");
    host.accept(&task, "Implement", true);
    (shop, host, task)
}

fn behind_menu(shop: &Shop, file: &str, variant: &str) -> String {
    format!(
        "{DESIGN}\n```behind\nflag: {}#menu\n{variant}runs in: {}\n```",
        shop.path(file).display(),
        shop.path("shop.json").display()
    )
}

fn open_menu(shop: &Shop, file: &str) {
    let mut flags: Value =
        serde_json::from_slice(&fs::read(shop.path("flags.json")).unwrap()).unwrap();
    let menu = &mut flags["flags"]["menu"];
    menu["state"] = "ENABLED".into();
    menu["targeting"]["fractional"] = json!([{"var":"targetingKey"},["classic",0],["new",100]]);
    fs::write(shop.path(file), flags.to_string()).unwrap();
}

#[test]
fn leaving_out_the_rest_reads_the_flag_again() {
    finish_with_old_flag(false);
}

#[test]
fn switching_off_the_rest_reads_the_flag_again() {
    finish_with_old_flag(true);
}

fn finish_with_old_flag(optional: bool) {
    let (shop, host, task) = before_last_step(optional, Some("variant: new\n"));
    let page = host.task(&task);
    let tap = |page: &Value| {
        if optional {
            let mut yes = approval(page);
            yes["optional"] = switched(false, false);
            yes
        } else {
            json!({"rest":page["rest"]})
        }
    };
    let mut body = tap(&page);
    let path = format!(
        "/api/tasks/{task}/{}",
        if optional { "approve" } else { "leave-out" }
    );
    let before = &page["afterEnding"]["accept"][0];
    assert!(
        text(&before["says"]).contains("Off for everyone"),
        "{before}"
    );
    body["effects"] = json!([before["fact"]]);
    open_menu(&shop, "flags.json");
    assert_eq!(host.refused(&path, &body).0, 409);
    let now = host.task(&task);
    let after = &now["afterEnding"]["accept"][0];
    assert!(text(&after["says"]).contains("“100%”"), "{after}");
    // The fresh reading also changes the access shown beside the approval.
    let mut fresh = tap(&now);
    fresh["effects"] = body["effects"].clone();
    assert_eq!(host.refused(&path, &fresh).0, 409);
    fresh["effects"] = json!([after["fact"]]);
    let done = host.tap(&path, &fresh);
    assert_eq!(accepted(&done), page["afterEnding"]["endsWith"].as_str());
    host.stop();
}

#[test]
fn switching_off_the_rest_uses_the_flag_of_the_new_design() {
    for old in [None, Some("variant: new\n")] {
        let (shop, host, task) = before_last_step(true, old);
        open_menu(&shop, "other.json");
        shop.link(&host, FLAG, "other.json#menu", &task);
        let design = behind_menu(&shop, "other.json", "variant: new\n");
        let page = host.tap(
            &format!("/api/tasks/{task}/design"),
            &json!({"after":1,"text":design}),
        );
        let path = format!("/api/tasks/{task}/approve");
        let mut yes = approval(&page);
        yes["behind"] = page["behind"]["shown"].clone();
        yes["optional"] = switched(false, false);
        let previous = &page["afterEnding"]["accept"];
        if old.is_some() {
            yes["effects"] = json!([previous[0]["fact"]]);
        }
        assert_eq!(host.refused(&path, &yes).0, 409);
        let now = &page["afterApproval"]["accept"][0];
        assert!(text(&now["says"]).contains("“100%”"), "{now}");
        let card = returned::plan_for(&host, &task, &yes);
        assert_eq!(card.len(), 1);
        assert_eq!(card[0]["fact"], now["fact"]);
        assert!(text(&card[0]["says"]).contains("“100%”"), "{card:?}");
        yes["effects"] = json!([now["fact"]]);
        let done = host.tap(&path, &yes);
        assert_eq!(accepted(&done), page["afterApproval"]["endsWith"].as_str());
        host.stop();
    }
}

#[test]
fn a_missing_variant_never_takes_the_first_percentage() {
    let (shop, host, task) = before_last_step(true, Some(""));
    open_menu(&shop, "flags.json");
    let id = shop
        .place
        .rows("SELECT id FROM artifacts WHERE kind='orchard/flag-file'")
        .remove(0);
    host.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
    let page = host.task(&task);
    let words = text(&page["afterEnding"]["accept"][0]["says"]);
    assert!(
        words.contains("Orchard can't tell who gets this. The design does not name the variant."),
        "{words}"
    );
    assert!(!words.contains("0%"));
    host.stop();
}

fn default_menu(shop: &Shop, weight: u32) {
    let file = shop.path("flags.json");
    let mut flags: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let menu = &mut flags["flags"]["menu"];
    menu["state"] = "ENABLED".into();
    menu["defaultVariant"] = "new".into();
    menu["targeting"]["fractional"] =
        json!([{"var":"email"},["new",weight],["classic",100-weight]]);
    fs::write(file, flags.to_string()).unwrap();
}

#[test]
fn the_default_can_reach_people_even_at_zero() {
    default_audience(0);
}

#[test]
fn the_default_also_reaches_people_without_an_answer_from_the_rule() {
    default_audience(1);
}

fn default_audience(weight: u32) {
    let (shop, host, task) = before_last_step(true, Some("variant: new\n"));
    default_menu(&shop, weight);
    let id = shop
        .place
        .rows("SELECT id FROM artifacts WHERE kind='orchard/flag-file'")
        .remove(0);
    host.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
    let page = host.task(&task);
    let words = text(&page["afterEnding"]["accept"][0]["says"]);
    assert!(
        words.contains("may reach people") && !words.contains('%'),
        "{words}"
    );
    host.stop();
}

#[test]
fn the_default_at_zero_still_needs_somebody_to_watch_the_rollout() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    default_menu(&shop, 0);
    let (status, why) = host
        .try_tap(
            &format!("/api/tasks/{task}/drop"),
            &dropping(&host.task(&task)),
        )
        .unwrap();
    assert_eq!(status, 422, "{why}");
    assert!(rollout(&host, &task).get("share").is_none());
    assert!(shop.moves().is_empty());
    host.stop();
}

fn data_out(flagged: bool) -> (Shop, Orchard, String, String) {
    let shop = Shop::new();
    shop.place.script(
        "implement",
        "write bells.txt Loud\ncall finish_phase {\"summary\":\"Built\",\"gaps\":[]}\nfinish\n",
    );
    shop.place.script("verify","call take_messages {}\ncall finish_phase {\"summary\":\"Read\",\"gaps\":[],\"handled\":\"$ids\"}\nfinish\n");
    shop.place.script("review", CLEAR);
    let host = shop.host();
    for kind in [FLAG, PLACE] {
        agree(&host, kind);
    }
    let project = host.add_project_with(&shop.place, &json!([]));
    let design = format!(
        "{TWO_CHANGES}\n```behind\nchange: data\nflag: {}#menu\nvariant: new\nruns in: {}\n```",
        shop.path("flags.json").display(),
        shop.path("shop.json").display()
    );
    let design = if flagged {
        design
    } else {
        TWO_CHANGES.to_owned()
    };
    let task = host.draft_task(&project, "Menu", SMALL_CHANGE, &design);
    shop.link(&host, FLAG, "flags.json#menu", &task);
    shop.link(&host, PLACE, "shop.json", &task);
    returned::leave_data_out(&host, &task, || {});
    (shop, host, task, design)
}

#[test]
fn bringing_back_a_finished_change_shows_who_gets_it_now() {
    let (shop, host, task, design) = data_out(true);
    open_menu(&shop, "flags.json");
    let page = returned::back(&host, &task, &design);
    let path = format!("/api/tasks/{task}/approve");
    let mut yes = returned::yes(&page);
    assert_eq!(host.refused(&path, &yes).0, 409);
    let old = &page["changes"][1]["afterApproval"]["accept"][0];
    assert!(text(&old["says"]).contains("Off for everyone"), "{old}");
    yes["effects"] = json!([old["fact"]]);
    assert_eq!(host.refused(&path, &yes).0, 409);
    let now = host.task(&task);
    let fresh = &now["changes"][1]["afterApproval"]["accept"][0];
    assert!(text(&fresh["says"]).contains("“100%”"), "{fresh}");
    let yes = returned::checked(&host, &task, &now, "flag");
    assert_eq!(yes["effects"], json!([fresh["fact"]]));
    let done = host.tap(&path, &yes);
    assert_ne!(done["changes"][0]["out"], true);
    assert!(shop.moves().is_empty());
    host.stop();
}

#[test]
fn returning_after_a_merge_while_out_keeps_the_ending_without_starting_work() {
    for (flagged, case) in [(false, "merged"), (true, "mergedFlag")] {
        let (shop, host, task, design) = data_out(flagged);
        host.stop();
        let commit = shop
            .place
            .rows("SELECT files FROM task_results WHERE is_out")
            .remove(0);
        shop.place.git(&["update-ref", "refs/heads/main", &commit]);
        let host = shop.host();
        host.tap(
            &format!("/api/tasks/{task}/design"),
            &json!({"after":2,"text":design}),
        );
        let began = Instant::now();
        loop {
            let page = host.task(&task);
            if page["namesChanges"]["changes"][0]["merged"] == true {
                break;
            }
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "{}",
                page["namesChanges"]
            );
            sleep(Duration::from_millis(50));
        }
        if flagged {
            for id in shop.place.rows("SELECT id FROM artifacts") {
                host.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
            }
        }
        let page = host.task(&task);
        let plan = host.get(&format!("/api/tasks/{task}/approval-plan"));
        assert_eq!(plan["returning"], json!([page["changes"][1]["id"]]));
        assert!(plan["copies"].as_array().unwrap().is_empty());
        let yes = returned::checked(&host, &task, &page, case);
        let done = host.tap(&format!("/api/tasks/{task}/approve"), &yes);
        assert_eq!(done["changes"][0]["state"], "merged");
        assert_ne!(done["changes"][0]["out"], true);
        assert!(shop.moves().is_empty());
        host.stop();
    }
}

fn menu_changes(mut design: String) -> String {
    for (name, below) in [("data", "nothing"), ("page", "data"), ("help", "nothing")] {
        design.push_str(&format!(
            "\n```change\nname: {name}\ntitle: Menu\nstands on: {below}\n```\n"
        ));
    }
    design
}

#[test]
fn the_flag_approval_names_its_prerequisites_and_rejects_a_different_list() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    let design = menu_changes(shop.design());
    let to = format!("/api/tasks/{task}/approve");
    for (after, needs) in [(1, "this change"), (2, "unknown"), (3, "page")] {
        let text = design.replace("needs: this change", &format!("needs: {needs}"));
        host.tap(
            &format!("/api/tasks/{task}/design"),
            &json!({"after": after, "text": text}),
        );
        let shown = host.task(&task);
        let mut body = approval(&shown);
        body["changes"] = read_changes(&shown);
        if needs != "page" {
            let why = &shown["rolloutPlans"]["wrong"];
            assert!(
                why.as_str()
                    .is_some_and(|why| why.contains("data, page, help")),
                "{why}"
            );
            let (_, refusal) = host.refused(&to, &body);
            assert!(
                refusal.to_string().contains("data, page, help"),
                "{refusal}"
            );
            continue;
        }
        body["rollouts"] = read_plans(&shown);
        let says = body["rollouts"][0]["says"].as_str().unwrap();
        assert!(
            says.contains("data, page") && !says.contains("help"),
            "{says}"
        );
        assert!(says.contains("once they are merged"), "{says}");
        assert!(
            says.contains("every change is merged and running"),
            "{says}"
        );
        let mut stale = body.clone();
        stale["rollouts"][0]["says"] = says.replace("data, page", "page").into();
        assert_eq!(host.refused(&to, &stale).0, 409);
        host.tap(&to, &body);
        let now = until_seen(&host, &task, |one| {
            one["now"]
                .as_str()
                .is_some_and(|s| s.contains("data is not merged"))
        });
        let waiting = &now["now"];
        assert!(
            waiting
                .as_str()
                .is_some_and(|why| why.contains("data is not merged")
                    && why.contains("page is not merged")
                    && !why.contains("help")),
            "{now}"
        );
    }
}

#[test]
fn a_copied_workflow_waits_for_the_approved_changes_of_its_flag() {
    let shop = Shop::new();
    let host = shop.host();
    for kind in [FLAG, NUMBER, PLACE] {
        agree(&host, kind);
    }
    let project = host.add_project(&shop.place);
    let base = host.fingerprint(BUILD_A_CHANGE);
    let copies = host.tap(
        "/api/workflow-copies/all",
        &json!({"base":base, "compared":base, "restore":base}),
    );
    let fingerprint = &copies[0]["flow"]["fingerprint"];
    assert_ne!(fingerprint, &base);
    let task = host.tap(
        &format!("/api/projects/{project}/tasks"),
        &json!({
            "title":"A copied menu", "outcome":"People see it.", "workflow":BUILD_A_CHANGE,
            "fingerprint":fingerprint, "design":shop.design()
        }),
    );
    let id = text(&task["id"]);
    let (path, body) = accepting(&host.task(id));
    let brief = host.tap(&path, &body);
    assert!(brief["rolloutPlans"].is_null());
    assert_eq!(brief["rollouts"], json!([]));
    let design = menu_changes(shop.design()).replace("needs: this change", "needs: page");
    host.tap(
        &format!("/api/tasks/{id}/design"),
        &json!({"after":1,"text":design,"isDesign":true,"accepted":1}),
    );
    shop.link_all(&host, id);
    let shown = host.task(id);
    let mut yes = without_review(&shown);
    yes["changes"] = read_changes(&shown);
    yes["rollouts"] = read_plans(&shown);
    let says = text(&yes["rollouts"][0]["says"]);
    assert!(
        says.contains("data, page") && !says.contains("help"),
        "{says}"
    );
    host.tap(&format!("/api/tasks/{id}/approve"), &yes);
    let waiting = until_seen(&host, id, |one| {
        one["now"]
            .as_str()
            .is_some_and(|why| why.contains("data is not merged"))
    });
    let why = text(&waiting["now"]);
    assert!(
        why.contains("data is not merged")
            && why.contains("page is not merged")
            && !why.contains("help"),
        "{why}"
    );
    assert_eq!(shop.flag(), (false, 0));
    let row = host.action_row(id, "flag");
    assert_eq!(row["task"], "By itself", "{row}");
    assert_eq!(row["source"], "Flag schedule · Waiting for changes");
    host.tap(
        &format!("/api/projects/{project}/needs-person"),
        &json!({"action":"flag"}),
    );
    let held = host.action_row(id, "flag");
    assert_eq!(held["task"], "Ask me", "{held}");
    assert_eq!(held["source"], "Project");
    assert_eq!(shop.flag(), (false, 0));
    host.stop();
}

#[test]
fn resume_names_the_schedule_while_the_flag_type_is_away() {
    for loss in ["changed files", "restart", "approval taken back"] {
        let shop = Shop::new();
        let mut host = shop.host();
        let task = shop.task(&host);
        let kind = links_a_flag_that_can_hang(&shop, &host, &task);
        approve(&host, &task);
        shop.merged(&task);
        shop.passes(HOUR, 0.01);
        until_share(&shop, &host, &task, 10);
        let project = format!("/api/projects/{}", text(&host.task(&task)["projectId"]));
        let pause = format!("{project}/pause");
        host.tap(&pause, &json!({"newest":0}));
        let main = shop.place.data().join("artifact-types/slow-flag/main.py");
        let original = fs::read_to_string(&main).unwrap();
        let attached = || {
            host.get("/api/kinds")["attached"]
                .as_array()
                .unwrap()
                .iter()
                .find(|one| one["id"] == kind)
                .unwrap()
                .clone()
        };
        let first = attached();
        if loss == "approval taken back" {
            host.tap(
                &format!("/api/kinds/{}/take-back", kind.replace('/', "%2F")),
                &json!({"at":first["yesAt"]}),
            );
        } else {
            fs::write(&main, format!("{original}\n# changed\n")).unwrap();
            let end = Instant::now() + Duration::from_secs(20);
            while attached()["shown"] == first["shown"] {
                assert!(Instant::now() < end, "the type did not change");
                sleep(Duration::from_millis(50));
            }
        }
        let page = host.get(&pause);
        assert_eq!(shop.flag().1, 10);
        host.tap(
            &format!("{project}/go-on"),
            &json!({"pause":page["newest"],"starts":[]}),
        );
        if loss == "approval taken back" {
            agree(&host, kind);
        } else {
            fs::write(&main, original).unwrap();
        }
        if loss == "restart" {
            host.stop();
            host = shop.host();
        }
        shop.passes(DAY + HOUR, 0.01);
        until_share(&shop, &host, &task, 100);
        let line = &page["actions"][0];
        assert_eq!(line["taskId"], task, "{loss}: {page}");
        assert!(
            text(&line["says"]).contains("can't be checked now. It may go on after Resume."),
            "{loss}: {page}"
        );
        host.stop();
    }
}

#[test]
fn a_flag_step_waits_for_the_place() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    let flag = shop.link(&host, FLAG, "flags.json#menu", &task);
    shop.link(&host, PLACE, "shop.json", &task);
    shop.link(&host, NUMBER, "errors.jsonl", &task);
    approve(&host, &task);
    until_state(&host, &task, "waits");
    host.stop();
    shop.place.sql(&format!(
        "UPDATE artifacts SET place_before='old.json' WHERE id='{flag}'"
    ));
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    let turn = || shop.place.number("SELECT turn FROM rollouts").unwrap();
    let before = turn();
    let host = shop.host();
    until_seen(&host, &task, |_| turn() > before);
    let path = format!("/api/artifacts/{flag}");
    let moved = host.tap(&format!("{path}/look"), &json!({}));
    assert_eq!(moved["placeBefore"], "old.json");
    assert_eq!(moved["byItself"][0]["action"], "flag");
    assert_eq!(rollout(&host, &task)["now"], "Confirm where it is first.");
    assert_eq!(
        host.refused(&format!("{path}/place"), &json!({"place":moved["place"]}))
            .0,
        409
    );
    assert!(shop.moves().is_empty());
    assert_eq!(shop.flag(), (false, 0));
    host.tap(
        &format!("{path}/place"),
        &json!({"place":moved["place"],"byItself":moved["byItself"]}),
    );
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    assert_eq!(shop.moves().len(), 1);
    host.stop();
}

#[test]
fn only_a_live_off_tap_writes_at_a_moved_flag() {
    let shop = Shop::new();
    let host = shop.host_with(&[("ORCHARD_DIE_AT", "a flag was tapped")]);
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    let opened = until_share(&shop, &host, &task, 10);
    let flag = text(&opened["artifactId"]);
    shop.place.sql(&format!(
        "UPDATE artifacts SET place_before='old.json' WHERE id='{flag}'"
    ));
    assert!(
        host.try_tap(&flag_path(&opened), &tap_on(&opened, "off"))
            .is_none()
    );
    host.ended();
    let due = shop.now() + HOUR;
    shop.passes(HOUR, 0.4);
    let host = shop.host();
    let waiting = after_flag_turn(&shop, &host, &task, due);
    assert_eq!(shop.moves(), ["10.0 did"]);
    assert_eq!(shop.flag(), (true, 10));
    assert_eq!(waiting["share"], "10%");
    assert!(
        text(&waiting["now"]).contains("Confirm where it is first."),
        "{waiting}"
    );
    assert!(!text(&waiting["now"]).contains("off for everyone"));
    assert!(waiting["can"].as_array().unwrap().contains(&json!("off")));
    taps(&host, &waiting, "off");
    until_seen(&host, &task, |one| one["share"] == "0%");
    assert!(!shop.flag().0);
    host.stop();
    assert_eq!(shop.moves(), ["10.0 did", "0.0 did"]);
}

fn after_flag_turn(shop: &Shop, host: &Orchard, task: &str, due: i64) -> Value {
    let end = Instant::now() + Duration::from_secs(60);
    while shop.place.number("SELECT asked_at FROM rollouts").unwrap() < due {
        assert!(Instant::now() < end, "the schedule did not advance");
        sleep(Duration::from_millis(50));
    }
    rollout(host, task)
}

#[test]
fn a_flag_opened_by_hand_still_offers_off_after_a_move() {
    for moved in [false, true] {
        let shop = Shop::new();
        let host = shop.host();
        let task = shop.task(&host);
        shop.link_all(&host, &task);
        approve(&host, &task);
        first_look_is_over(&shop);
        assert_eq!(rollout(&host, &task)["share"], "0%");
        if moved {
            shop.place.sql("UPDATE artifacts SET place_before='old.json' WHERE id IN (SELECT artifact FROM rollouts)");
        }
        opens_by_hand(&shop);
        let due = shop.now() + HOUR;
        shop.passes(HOUR, 0.01);
        let shown = after_flag_turn(&shop, &host, &task, due);
        assert_eq!(shown["share"], "20%");
        assert!(shop.moves().is_empty());
        assert!(
            shown["can"].as_array().unwrap().contains(&json!("off")),
            "moved={moved} {shown}"
        );
        taps(&host, &shown, "off");
        until_seen(&host, &task, |one| one["share"] == "0%");
        assert!(!shop.flag().0);
        host.stop();
        assert_eq!(shop.moves(), ["0.0 did"]);
    }
}

#[test]
fn waiting_for_the_place_keeps_the_latest_measurement() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    host.stop();
    shop.place.sql(
        "UPDATE artifacts SET place_before='old.json' WHERE id IN (SELECT artifact FROM rollouts)",
    );
    let due = shop.now() + HOUR;
    shop.passes(HOUR, 0.4);
    let host = shop.host();
    let waiting = after_flag_turn(&shop, &host, &task, due);
    let inbox = waits_for_owner(&host);
    assert_eq!(
        waiting["numbers"][0]["is"], "crossed",
        "{waiting} {inbox:?}"
    );
    assert!(
        inbox.iter().all(|line| !line.contains("unavailable")),
        "{inbox:?}"
    );
    assert_eq!(shop.flag(), (true, 10));
    host.stop();
    assert_eq!(shop.moves(), ["10.0 did"]);
}

#[test]
fn every_tap_at_a_moved_flag_finishes_now_or_changes_nothing() {
    let routes = include_str!("../crates/host/src/types/rollouts.rs");
    let variants = routes
        .split_once("enum RolloutDoes {")
        .unwrap()
        .1
        .split_once('}')
        .unwrap()
        .0;
    let taps = [
        ("Pause", "pause"),
        ("GoOn", "go_on"),
        ("Off", "off"),
        ("Yes", "yes"),
        ("Leave", "leave"),
    ];
    let mut known = taps.map(|(name, _)| name);
    known.sort();
    let mut all = variants
        .split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>();
    all.sort();
    assert_eq!(all, known);
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    let first = until_share(&shop, &host, &task, 10);
    let path = flag_path(&first);
    shop.place.sql(
        "UPDATE artifacts SET place_before='old.json' WHERE id IN (SELECT artifact FROM rollouts)",
    );
    let saved = || {
        shop.place.rows("SELECT json_array(paused, is_off, next, since, next_turn, ended, off_by_owner, (SELECT count(*) FROM commands)) FROM rollouts")
    };
    for (_, does) in taps {
        let one = rollout(&host, &task);
        let tap = tap_on(&one, does);
        match does {
            "pause" => {
                assert_eq!(host.tap(&path, &tap)["rollouts"][0]["paused"], true);
                // Pause starts a look that resets the step's clock. Compare the next tap after it.
                until_seen(&host, &task, |one| {
                    one["paused"] == true
                        && shop.place.number("SELECT turn > paused FROM rollouts") == Some(1)
                });
            }
            "go_on" | "yes" => {
                if does == "yes" {
                    assert!(text(&one["asks"]["yes"]).contains("Begin again"));
                }
                let before = saved();
                let (status, reason) = host.refused(&path, &tap);
                assert_eq!(status, 400);
                assert!(reason.contains("This is right"), "{reason}");
                assert_eq!(saved(), before);
            }
            "off" => {
                let off = host.tap(&path, &tap);
                assert_eq!(off["rollouts"][0]["share"], "0%");
                assert!(!shop.flag().0);
            }
            "leave" => assert_eq!(host.tap(&path, &tap)["rollouts"][0]["state"], "left"),
            _ => unreachable!(),
        }
    }
    host.stop();
    assert_eq!(shop.moves(), ["10.0 did", "0.0 did"]);
}

#[test]
fn a_fresh_yes_to_turning_off_is_a_live_off_tap() {
    for (moved, interrupted) in [(false, false), (true, false), (true, true)] {
        let shop = Shop::new();
        let host = if interrupted {
            shop.host_with(&[("ORCHARD_DIE_AT", "a flag was tapped")])
        } else {
            shop.host()
        };
        let task = shop.task(&host);
        shop.link_all(&host, &task);
        approve(&host, &task);
        shop.merged(&task);
        shop.passes(HOUR, 0.01);
        until_share(&shop, &host, &task, 10);
        if moved {
            shop.place.sql("UPDATE artifacts SET place_before='old.json' WHERE id IN (SELECT artifact FROM rollouts)");
        }
        shop.place.sql("UPDATE rollouts SET digest='another off'");
        shop.passes(HOUR, 0.4);
        let question = until_seen(&host, &task, |one| {
            one["asks"]["yes"] == "Turn off for everyone"
        });
        let path = flag_path(&question);
        let mut answer = tap_on(&question, "yes");
        let mut stale = answer.clone();
        stale["asks"] = json!("an older question");
        assert_eq!(host.refused(&path, &stale).0, 409);
        assert_eq!(shop.moves(), ["10.0 did"]);
        answer["requestId"] = json!(new_id());
        let host = if interrupted {
            assert!(host.try_tap(&path, &answer).is_none());
            host.ended();
            let due = shop.now() + HOUR;
            shop.passes(HOUR, 0.4);
            let host = shop.host();
            let waiting = after_flag_turn(&shop, &host, &task, due);
            host.tap(&path, &answer);
            assert_eq!(shop.moves(), ["10.0 did"]);
            assert_eq!(shop.flag(), (true, 10));
            taps(&host, &waiting, "off");
            host
        } else {
            let answered = host.tap(&path, &answer);
            if moved {
                assert_eq!(answered["rollouts"][0]["share"], "0%");
            }
            host
        };
        until_seen(&host, &task, |one| one["share"] == "0%");
        assert!(!shop.flag().0);
        host.tap(&path, &answer);
        host.stop();
        assert_eq!(shop.moves(), ["10.0 did", "0.0 did"]);
    }
}

#[test]
fn a_live_off_does_not_wait_for_the_schedule_to_see_an_open_flag() {
    for refreshed in [true, false] {
        let shop = Shop::new();
        let host = shop.host();
        let task = shop.task(&host);
        shop.link_all(&host, &task);
        approve(&host, &task);
        first_look_is_over(&shop);
        let first = rollout(&host, &task);
        assert_eq!(first["share"], "0%");
        let flag = text(&first["artifactId"]);
        shop.place.sql(&format!(
            "UPDATE artifacts SET place_before='old.json' WHERE id='{flag}'"
        ));
        opens_by_hand(&shop);
        if refreshed {
            host.tap(&format!("/api/artifacts/{flag}/look"), &json!({}));
            let now = rollout(&host, &task);
            assert_eq!(now["share"], "20%");
            assert!(
                now["can"].as_array().unwrap().contains(&json!("off")),
                "{now}"
            );
        }
        assert_eq!(shop.place.number("SELECT seen = 0 FROM rollouts"), Some(1));
        assert!(shop.moves().is_empty());
        let off = taps(&host, &first, "off");
        assert_eq!(off["rollouts"][0]["share"], "0%");
        assert!(!shop.flag().0);
        host.stop();
        assert_eq!(shop.moves(), ["0.0 did"]);
    }
}

#[test]
fn a_live_off_that_cannot_write_does_not_say_it_succeeded() {
    let shop = Shop::new();
    let host = shop.host();
    let task = shop.task(&host);
    shop.link_all(&host, &task);
    approve(&host, &task);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    let opened = until_share(&shop, &host, &task, 10);
    let flag = text(&opened["artifactId"]);
    shop.place.sql(&format!(
        "UPDATE artifacts SET place_before='old.json' WHERE id='{flag}'"
    ));
    let file = shop.path("flags.json");
    let saved = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    let (_, why) = host.refused(&flag_path(&opened), &tap_on(&opened, "off"));
    assert!(why.contains("off"), "{why}");
    fs::write(file, saved).unwrap();
    let due = shop.now() + HOUR;
    shop.passes(HOUR, 0.01);
    let waiting = after_flag_turn(&shop, &host, &task, due);
    assert_eq!(waiting["share"], "10%");
    assert!(waiting["can"].as_array().unwrap().contains(&json!("off")));
    assert_eq!(shop.flag(), (true, 10));
    taps(&host, &waiting, "off");
    assert!(!shop.flag().0);
    host.stop();
}
