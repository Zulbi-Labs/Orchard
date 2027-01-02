// Guards rights, tap, data: after a limit it goes on once, and only as the owner chose
// Runs with: start
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! A plan is used up in the middle of the work. The owner chose beforehand what follows, for each
//! account, or they are asked. Here the whole Host does it, with agents that are played. What may follow
//! is in `at-a-limit`.

mod program;

use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use program::*;
use serde_json::{Value, json};

/// The limit starts again an hour after it. Whoever goes on after that ends the work.
const LIMITED: &str = "== run 1\ncall get_brief {}\ncall take_messages {}\nwrite notes.md One\n\
    call save_progress {\"note\": \"The first half\", \"handled\": \"$ids\"}\nremember the first half\n\
    limit 3600\n\
    == run 2\ncall get_brief {}\ncall take_messages {}\nrecall\nappend notes.md Two\n\
    call finish_phase {\"summary\": \"Done\", \"gaps\": [], \"handled\": \"$ids\"}\nfinish\n";

fn new_task(orchard: &Orchard, project: &str, title: &str) -> String {
    orchard.add_task(project, title)
}

/// Its first run ended at the limit.
fn limited(orchard: &Orchard, project: &str, title: &str) -> String {
    let task = new_task(orchard, project, title);
    orchard.start_phase(&task, "Implement");
    until_settled(orchard, &task, 1);
    task
}

fn until_settled(orchard: &Orchard, task: &str, run: i64) -> Value {
    orchard.until(task, "Implement", |phase| {
        phase["run"]["generation"] == run
            && phase["status"] == "stopped"
            && phase.get("handoffBlocked").is_none()
    })
}

fn implement(orchard: &Orchard, task: &str) -> Value {
    phase(&orchard.task(task), "Implement").clone()
}

fn after(orchard: &Orchard, task: &str) -> Value {
    implement(orchard, task)["afterLimit"].clone()
}

fn ran(orchard: &Orchard, task: &str) -> i64 {
    let run = &implement(orchard, task)["run"]["generation"];
    run.as_i64().unwrap_or(0)
}

/// Orchard looks at every change for what may start. One of these would do it.
fn stays_with(orchard: &Orchard, project: &str, task: &str, runs: i64) {
    for _ in 0..2 {
        new_task(orchard, project, "Wakes it");
        thread::sleep(Duration::from_millis(300));
        assert_eq!(ran(orchard, task), runs);
    }
}

fn account(orchard: &Orchard, id: &str) -> Value {
    let all = orchard.get("/api/accounts");
    let found = all.as_array().unwrap().iter().find(|one| one["id"] == id);
    found.unwrap().clone()
}

/// The tap on what follows at the limit of the stand-in, as the page sends it.
fn choice(orchard: &Orchard, step: &str, onto: &str, asks: Option<&str>) -> Value {
    let now = account(orchard, STAND_IN)["atLimit"].clone();
    let mut then = json!({ "step": step, "accountId": onto });
    for (name, account) in [("signedIn", STAND_IN), ("theirs", onto)] {
        let who = orchard.signed_in(account);
        if !who.is_null() {
            then[name] = who;
        }
    }
    if let Some(model) = asks {
        then["asks"] = json!({ "model": model });
    }
    json!({ "requestId": new_id(), "number": now["number"], "holds": now["holds"], "then": then })
}

const AT_LIMIT: &str = "/api/accounts/stand-in/at-limit";

fn choose(orchard: &Orchard, step: &str, onto: &str, asks: Option<&str>) -> Value {
    let shown = orchard.tap(AT_LIMIT, &choice(orchard, step, onto, asks));
    assert_eq!(shown["atLimit"]["holds"], true, "{shown}");
    assert_eq!(shown["atLimit"]["step"], step);
    shown["atLimit"].clone()
}

/// So much time went by.
fn two_hours_later(place: &Place) {
    place.sql(
        "UPDATE runs SET limited_until=iif(limited_until>0, limited_until-7200, limited_until),
        ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours') WHERE limited_until IS NOT NULL",
    );
}

fn row(orchard: &Orchard, task: &str) -> Value {
    let inbox = orchard.get("/api/inbox")["items"].clone();
    let all = inbox.as_array().unwrap().iter();
    let mut mine = all.filter(|item| item["taskId"] == task);
    let row = mine.next().cloned().unwrap_or_default();
    assert_eq!(mine.next(), None, "one row for one task");
    row
}

fn world() -> (Place, Orchard, String) {
    let place = Place::lasting();
    let orchard = Orchard::start(&place);
    let project = settle_in(&place, &orchard);
    (place, orchard, project)
}

fn settle_in(place: &Place, orchard: &Orchard) -> String {
    place.script("implement", LIMITED);
    orchard.allow_spending();
    orchard.add_project_with(place, &json!([]))
}

/// The stand-in names nobody by itself, but does so if it is asked.
fn signs_in(place: &Place, name: &str) {
    std::fs::write(place.scripts().join("signed-in"), name).unwrap();
}

#[test]
fn waiting_names_just_the_steps_the_limit_holds_across_a_restart() {
    for choice in [None, Some("reset")] {
        let (place, orchard, project) = world();
        if let Some(step) = choice {
            choose(&orchard, step, STAND_IN, None);
        }
        let waits = |orchard: &Orchard| account(orchard, STAND_IN)["waitingAtLimit"].clone();
        assert!(waits(&orchard).is_null());
        let task = limited(&orchard, &project, "Alarms");
        let phase = implement(&orchard, &task);
        let until = if choice.is_some() {
            &phase["afterLimit"]["at"]
        } else {
            &phase["asksAt"]
        };
        assert!(until.is_string());
        let expected = json!([{"taskId":task,"phaseId":phase["id"],"title":"Alarms","step":"Implement","until":until}]);
        assert_eq!(waits(&orchard), expected);
        assert!(orchard.stop().success());
        let orchard = Orchard::start(&place);
        assert_eq!(waits(&orchard), expected);
        assert_eq!(row(&orchard, &task)["section"], "waiting");
        assert!(orchard.stop().success());
        two_hours_later(&place);
        let orchard = Orchard::start(&place);
        assert!(waits(&orchard).is_null());
        if choice.is_some() {
            orchard.until_status(&task, "Implement", "result");
        }
        assert_eq!(ran(&orchard, &task), if choice.is_some() { 2 } else { 1 });
        orchard.stop();
    }
}

#[test]
fn a_success_on_the_model_asks_the_owner_before_the_old_reset() {
    let (place, orchard, project) = world();
    let task = limited(&orchard, &project, "Alarms");
    let waits = || account(&orchard, STAND_IN)["waitingAtLimit"].clone();
    let until = implement(&orchard, &task)["asksAt"].clone();
    assert!(until.is_string());
    assert_eq!(waits()[0]["until"], until);
    assert_eq!(row(&orchard, &task)["section"], "waiting");

    place.script(
        "implement",
        "call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n",
    );
    let other = new_task(&orchard, &project, "Chimes");
    orchard.start_phase(&other, "Implement");
    orchard.until_status(&other, "Implement", "result");
    let phase = implement(&orchard, &task);
    assert!(waits().is_null());
    assert_eq!(phase.get("asksAt"), None);
    assert_eq!(phase["limitIsOver"], true);
    let item = row(&orchard, &task);
    assert_eq!(item["section"], "needs_you");
    assert_eq!(
        item["detail"],
        "The limit of Stand-in no longer applies. Continue when you want."
    );
    assert_eq!(ran(&orchard, &task), 1);
    orchard.stop();
}

/// Also for every account from before the owner could choose.
#[test]
fn without_a_choice_the_owner_is_asked() {
    let (place, orchard, project) = world();
    let first = account(&orchard, STAND_IN)["atLimit"].clone();
    assert_eq!(
        (&first["number"], &first["holds"]),
        (&json!(0), &json!(false))
    );
    let task = limited(&orchard, &project, "Alarms");
    assert_eq!(after(&orchard, &task), Value::Null);
    assert_eq!(
        implement(&orchard, &task)["run"]["atLimit"],
        true,
        "no failure"
    );
    // Nobody asks before the reset, but the page says when somebody will.
    let waits = row(&orchard, &task);
    assert_eq!(waits["section"], "waiting", "{waits}");
    let says = "Stand-in is at its limit. Orchard asks you after the reset.";
    assert_eq!(waits["detail"], says);
    assert!(implement(&orchard, &task)["asksAt"].is_string());
    assert_eq!(implement(&orchard, &task).get("limitIsOver"), None);
    // What the owner leaves there for the next worker changes nothing about the limit.
    let (path, words) = note(&orchard.task(&task), "Implement", "Mind the bells");
    orchard.tap(&path, &words);
    let noted = implement(&orchard, &task);
    assert_eq!(noted["status"], "continue");
    assert!(noted["asksAt"].is_string());
    assert_eq!(row(&orchard, &task)["detail"], says);
    two_hours_later(&place);
    stays_with(&orchard, &project, &task, 1);
    assert_eq!(row(&orchard, &task)["section"], "needs_you");
    assert_eq!(implement(&orchard, &task).get("asksAt"), None);
    assert_eq!(implement(&orchard, &task)["limitIsOver"], true);
    // A time that had passed before the run ended says nothing about the limit that it reached.
    place.sql("UPDATE runs SET limited_until=limited_until-86400 WHERE limited_until>0");
    assert_eq!(implement(&orchard, &task).get("limitIsOver"), None);
    // What they choose now is for the next time.
    choose(&orchard, "reset", STAND_IN, None);
    stays_with(&orchard, &project, &task, 1);
    orchard.stop();
}

/// Nothing changes at the moment of the reset, and an open page still has to hear that somebody is asked.
#[test]
fn an_open_page_hears_when_it_is_asked() {
    let (place, orchard, project) = world();
    place.script("implement", "limit 10\n");
    let task = limited(&orchard, &project, "Alarms");
    assert_eq!(row(&orchard, &task)["section"], "waiting");
    let events = orchard.events();
    let resets = place.number("SELECT max(limited_until) FROM runs").unwrap();
    let is_over = || {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        now.unwrap().as_secs() >= u64::try_from(resets).unwrap()
    };
    let named = format!("\"{task}\"");
    // Nothing else changes, and otherwise Orchard looks only once a minute. What came before says nothing.
    let hears = |line: String| line.contains(&named) && is_over();
    // Signs of life come without an end, so each wait only takes what is left of one time for all.
    let until = Instant::now() + Duration::from_secs(40);
    let left = || until.saturating_duration_since(Instant::now());
    let mut lines = std::iter::from_fn(|| events.recv_timeout(left()).ok());
    assert!(lines.any(hears), "nobody said that {task} changed");
    let asks = row(&orchard, &task);
    assert_eq!(asks["section"], "needs_you");
    let says = "The limit of Stand-in no longer applies. Continue when you want.";
    assert_eq!(asks["detail"], says);
    assert_eq!(implement(&orchard, &task).get("asksAt"), None);
    orchard.stop();
}

/// Nothing can go on there before the longer one is over, whatever the run of this task heard.
#[test]
fn a_longer_limit_of_the_account_is_waited_for_too() {
    let (place, orchard, project) = world();
    let first = limited(&orchard, &project, "Alarms");
    two_hours_later(&place);
    let over = implement(&orchard, &first);
    assert_eq!(over["limitIsOver"], true, "{over}");
    // Nobody named a time for this one, so it moves no promise, and the owner is still asked.
    place.script("implement", "limit\n");
    limited(&orchard, &project, "Chimes");
    let asks = implement(&orchard, &first);
    assert_eq!(
        (asks.get("limitIsOver"), asks.get("asksAt")),
        (None, None),
        "{asks}"
    );
    assert_eq!(row(&orchard, &first)["section"], "needs_you");
    place.script("implement", LIMITED);
    let second = limited(&orchard, &project, "Bells");
    let longer = implement(&orchard, &second)["asksAt"].clone();
    assert!(longer.is_string());
    let waits = implement(&orchard, &first);
    assert_eq!(waits.get("limitIsOver"), None, "{waits}");
    assert_eq!(waits["asksAt"], longer);
    assert_eq!(row(&orchard, &first)["section"], "waiting");
    orchard.stop();
}

/// The agent has ended, and Orchard still writes down its last words. What the owner chooses now is for the
/// next one.
#[test]
fn a_choice_after_the_end_does_not_count_for_it() {
    let place = Place::lasting();
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "end heard");
    let project = settle_in(&place, &orchard);
    let task = new_task(&orchard, &project, "Alarms");
    hold.on();
    orchard.start_phase(&task, "Implement");
    hold.until_there();
    choose(&orchard, "lighter", STAND_IN, Some("gpt-6-luna"));
    hold.go_on();
    until_settled(&orchard, &task, 1);
    assert_eq!(after(&orchard, &task), Value::Null);
    stays_with(&orchard, &project, &task, 1);
    orchard.stop();
}

#[test]
fn the_same_agent_goes_on_once_after_the_reset_also_with_another_host() {
    let (place, orchard, project) = world();
    choose(&orchard, "reset", STAND_IN, None);
    let tasks = ["Alarms", "Bells"].map(|title| limited(&orchard, &project, title));
    for task in &tasks {
        let next = after(&orchard, task);
        assert_eq!(next["next"], "goes_on", "{next}");
        assert_eq!(next["accountId"], STAND_IN);
        let until = account(&orchard, STAND_IN)["limit"]["until"].clone();
        // The tool can have rounded it down.
        assert!(text(&next["at"]) > text(&until), "{next} {until}");
        let row = row(&orchard, task);
        assert_eq!(
            row["section"], "waiting",
            "nobody has to do anything: {row}"
        );
        assert!(text(&row["detail"]).contains("when the limit of"), "{row}");
        stays_with(&orchard, &project, task, 1);
    }
    assert!(orchard.stop().success());
    let orchard = Orchard::start(&place);
    for task in &tasks {
        stays_with(&orchard, &project, task, 1);
    }
    assert!(orchard.stop().success());

    two_hours_later(&place);
    let orchard = Orchard::start(&place);
    for task in &tasks {
        let done = orchard.until_status(task, "Implement", "result");
        let phase = phase(&done, "Implement");
        assert_eq!(phase["run"]["generation"], 2);
        assert_eq!(phase.get("afterLimit"), None);
        assert!(
            orchard.log_text(phase).contains("the first half"),
            "the same conversation"
        );
    }
    let waiting = "SELECT count(*) FROM after_limits WHERE next IS NULL";
    assert_eq!(place.number(waiting), Some(0));
    for task in &tasks {
        stays_with(&orchard, &project, task, 2);
    }
    orchard.stop();
}

/// Killed at any point of it, the phase has at most this one more run, and never two.
#[test]
fn a_host_that_dies_beside_it_starts_nothing_twice() {
    let (place, orchard, project) = world();
    choose(&orchard, "reset", STAND_IN, None);
    let tasks = ["Alarms", "Bells", "Chimes"].map(|title| limited(&orchard, &project, title));
    let waits = account(&orchard, STAND_IN)["waitingAtLimit"].clone();
    assert_eq!(waits.as_array().unwrap().len(), tasks.len());
    orchard.stop();
    two_hours_later(&place);
    for point in ["limit is over", "went on after a limit", "start recorded"] {
        Orchard::dies_at(&place, point);
        let twice =
            "SELECT count(*) FROM after_limits a WHERE next IS NOT NULL AND next<>generation+1";
        assert_eq!(place.number(twice), Some(0));
    }
    let orchard = Orchard::start(&place);
    assert!(account(&orchard, STAND_IN)["waitingAtLimit"].is_null());
    for task in &tasks {
        let ended = |phase: &Value| {
            phase["run"]["generation"] == 2
                && ["result", "stopped"].contains(&text(&phase["status"]))
        };
        orchard.until(task, "Implement", ended);
    }
    for task in &tasks {
        stays_with(&orchard, &project, task, 2);
    }
    orchard.stop();
}

#[test]
fn ask_me_instead_holds_for_this_run() {
    let (place, orchard, project) = world();
    choose(&orchard, "reset", STAND_IN, None);
    let task = limited(&orchard, &project, "Alarms");
    let other = limited(&orchard, &project, "Bells");
    let path = format!(
        "/api/phases/{}/ask-at-limit",
        text(&implement(&orchard, &task)["id"])
    );
    let (status, why) = orchard.refused(&path, &json!({ "generation": 7 }));
    assert_eq!(status, 409, "{why}");
    orchard.tap(&path, &json!({ "generation": 1 }));
    let next = after(&orchard, &task);
    assert_eq!(next["next"], "asks");
    assert_eq!(next["says"], "Orchard asks you, because you wanted that.");
    let waits = account(&orchard, STAND_IN)["waitingAtLimit"].clone();
    assert_eq!(waits.as_array().unwrap().len(), 1);
    assert_eq!(waits[0]["taskId"], other);
    assert_eq!(row(&orchard, &task)["section"], "needs_you");
    two_hours_later(&place);
    orchard.until_status(&other, "Implement", "result");
    stays_with(&orchard, &project, &task, 1);
    orchard.resume(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    orchard.stop();
}

/// The tool says more about that if somebody asks it, and only then can a start be for the same person.
#[test]
fn it_goes_on_only_for_whoever_was_signed_in() {
    let place = Place::lasting();
    let orchard = Orchard::start_with_old_answers(&place);
    let project = settle_in(&place, &orchard);
    let signed_in = |name: &str| signs_in(&place, name);
    signed_in("");
    let (status, why) = orchard.refused(AT_LIMIT, &choice(&orchard, "reset", STAND_IN, None));
    assert_eq!(status, 422, "{why}");
    assert!(why.contains("does not say who is signed in"), "{why}");
    signed_in("anna");
    choose(&orchard, "reset", STAND_IN, None);
    let task = limited(&orchard, &project, "Alarms");
    let other = limited(&orchard, &project, "Bells");
    // As long as nobody knows, it waits and says so.
    signed_in("");
    two_hours_later(&place);
    new_task(&orchard, &project, "Wakes it");
    let stuck = orchard.until(&task, "Implement", |phase| {
        phase["afterLimit"]["stuck"].is_string()
    });
    let why = phase(&stuck, "Implement")["afterLimit"]["stuck"].clone();
    assert!(
        text(&why).contains("does not say who is signed in"),
        "{why}"
    );
    assert_eq!(row(&orchard, &task)["section"], "needs_you");
    signed_in("ben");
    new_task(&orchard, &project, "Wakes it");
    for task in [&task, &other] {
        orchard.until(task, "Implement", |phase| {
            phase["afterLimit"]["next"] == "asks"
        });
        let says = "What you chose for this limit ended, because another person is signed in.";
        assert_eq!(after(&orchard, task)["says"], says);
    }
    signed_in("anna");
    stays_with(&orchard, &project, &task, 1);
    orchard.stop();
}

/// Copying the project can take minutes, and a run can even wait for hours until the disk has room. Another
/// person can sign in then, and the owner can take it back.
#[test]
fn nothing_begins_if_the_yes_ended_while_it_got_ready() {
    let taken_back = "What you chose for this limit ended, because you took that back.";
    let kept = "Starting an agent always needs a person in “";
    for (who, why) in [
        (
            "ben",
            "What you chose for this limit ended, because another person is signed in.",
        ),
        (
            "",
            "Stand-in does not say who is signed in there at the moment.",
        ),
        ("anna", taken_back),
        ("anna", kept),
    ] {
        let place = Place::lasting();
        let (orchard, hold) = Orchard::start_and_hold_at(&place, "copied");
        let project = settle_in(&place, &orchard);
        signs_in(&place, "anna");
        choose(&orchard, "reset", STAND_IN, None);
        let task = limited(&orchard, &project, "Alarms");
        hold.on();
        two_hours_later(&place);
        new_task(&orchard, &project, "Wakes it");
        hold.until_there();
        signs_in(&place, who);
        if why == taken_back {
            let shown = &account(&orchard, STAND_IN)["atLimit"];
            let (number, holds) = (&shown["number"], &shown["holds"]);
            let back = json!({ "requestId": new_id(), "number": number, "holds": holds });
            orchard.tap(AT_LIMIT, &back);
        }
        if why == kept {
            needs_person(&orchard, &project);
        }
        hold.go_on();
        let ended = until_settled(&orchard, &task, 2);
        let run = phase(&ended, "Implement")["run"].clone();
        assert!(text(&run["detail"]).contains(why), "{run}");
        assert!(text(&run["detail"]).contains("The next try needs your tap."));
        let log = orchard.log_text(phase(&ended, "Implement"));
        // The log goes on from the run that ended at the limit.
        let began = log.matches("Connected. Tools:").count();
        assert_eq!(began, 1, "no second agent began: {log}");
        let holds = account(&orchard, STAND_IN)["atLimit"]["holds"].clone();
        assert_eq!(holds, who.is_empty() || why == kept);
        stays_with(&orchard, &project, &task, 2);
        orchard.stop();
    }
}

/// The owner keeps every start in this project for a person. Gives the number of that.
fn needs_person(orchard: &Orchard, project: &str) -> i64 {
    let here = format!("/api/projects/{project}/needs-person");
    let kept = orchard.tap(&here, &json!({ "action": "start" }));
    kept[0]["here"]["number"].as_i64().unwrap()
}

/// The choice for the limit rests then, and the page says why. Once that ends it goes on only if they let it.
#[test]
fn where_a_start_needs_a_person_it_waits_for_a_tap() {
    for lets in [false, true] {
        let (place, orchard, project) = world();
        choose(&orchard, "reset", STAND_IN, None);
        let task = limited(&orchard, &project, "Alarms");
        let number = needs_person(&orchard, &project);
        let next = after(&orchard, &task);
        assert_eq!(next["next"], "taps", "{next}");
        assert_eq!(next.get("at"), None);
        let says = orchard.task(&task)["kept"][0]["says"].clone();
        assert_eq!(next["says"], says, "the way to the setting is found by it");
        // Before the reset nothing can go on there, so nobody is asked yet either.
        assert_eq!(row(&orchard, &task)["section"], "waiting");
        two_hours_later(&place);
        stays_with(&orchard, &project, &task, 1);
        let asks = row(&orchard, &task);
        assert_eq!(asks["section"], "needs_you", "{asks}");
        assert!(text(&asks["detail"]).contains(text(&says)), "{asks}");

        let then = orchard.get(&format!("/api/needs-person/{number}/goes-on"));
        assert_eq!(then.as_array().unwrap().len(), 1, "{then}");
        let words = text(&then[0]["says"]);
        assert!(
            words.contains("as you chose it for the limit of"),
            "{words}"
        );
        let one = json!([{ "id": then[0]["id"], "about": then[0]["about"] }]);
        let chosen = if lets { one.clone() } else { json!([]) };
        let end = json!({ "number": number, "shown": one, "lets": chosen });
        orchard.tap(&format!("/api/projects/{project}/needs-person/end"), &end);
        if lets {
            orchard.until_status(&task, "Implement", "result");
            assert_eq!(ran(&orchard, &task), 2);
        } else {
            stays_with(&orchard, &project, &task, 1);
            assert_eq!(after(&orchard, &task)["next"], "asks");
        }
        orchard.stop();
    }
}

/// The first model is what new work gets after the reset, because the choice changes nothing else.
#[test]
fn a_lighter_model_goes_on_at_once() {
    let (place, orchard, project) = world();
    let (status, why) = orchard.refused(AT_LIMIT, &choice(&orchard, "lighter", STAND_IN, None));
    assert_eq!(status, 422, "it has to be named: {why}");
    choose(&orchard, "lighter", STAND_IN, Some("gpt-6-luna"));
    let task = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&task, "Implement");
    let done = orchard.until_status(&task, "Implement", "result");
    let run = &phase(&done, "Implement")["run"];
    assert_eq!(
        (&run["generation"], &run["asks"]["model"]),
        (&json!(2), &json!("gpt-6-luna"))
    );
    assert!(
        account(&orchard, STAND_IN)["limit"].is_object(),
        "the first one still waits"
    );
    two_hours_later(&place);
    let other = new_task(&orchard, &project, "Bells");
    orchard.start_phase(&other, "Implement");
    orchard.until(&other, "Implement", |phase| phase["run"]["generation"] == 2);
    let first = implement(&orchard, &other)["history"][0].clone();
    assert_eq!(first.get("asks"), None);
    orchard.stop();
}

/// The account is at its limit all the time, and the model is not.
#[test]
fn the_owner_can_interrupt_an_agent_on_the_lighter_model() {
    let place = Place::lasting();
    signs_in(&place, "kim");
    let orchard = Orchard::start(&place);
    let project = settle_in(&place, &orchard);
    let works = "call get_brief {}\ncall take_messages {}\nsay I am in the middle of it.\nhang\n";
    let (first, last) = LIMITED.split_once("== run 2\n").unwrap();
    let script = format!("{first}== run 2\n{works}== run 3\n{last}");
    place.script("implement", &script);
    choose(&orchard, "lighter", STAND_IN, Some("gpt-6-luna"));
    let task = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&task, "Implement");
    let shown = orchard.until(&task, "Implement", |phase| {
        phase["run"]["generation"] == 2 && orchard.log_text(phase).contains("in the middle of it")
    });
    assert!(account(&orchard, STAND_IN)["limit"].is_object());
    let (path, mut words) = note(&shown, "Implement", "Leave the bells alone.");
    words["interrupt"] = true.into();
    orchard.tap(&path, &words);
    let done = orchard.until_status(&task, "Implement", "result");
    let part = phase(&done, "Implement");
    assert_eq!(
        (&part["run"]["generation"], &part["run"]["asks"]["model"]),
        (&json!(3), &json!("gpt-6-luna"))
    );
    assert!(orchard.log_text(part).contains("Leave the bells alone."));
    assert!(account(&orchard, STAND_IN)["limit"].is_object());
    orchard.stop();
}

/// How a made-up Codex answers what Orchard asks its app server, from files beside it.
const APP_SERVER: &str = "app-server) read -r one; echo '{\"id\":1,\"result\":{}}'; read -r two; \
    read -r ask; case $ask in *rateLimits*) cat \"$(dirname \"$0\")/meters\";; \
    *account/read*) echo asked >> \"$(dirname \"$0\")/asked\"; cat \"$(dirname \"$0\")/who\";; esac; cat;;";

fn answers(place: &Place, name: &str, result: &Value) {
    let line = json!({ "id": 2, "result": result });
    std::fs::write(place.path("tools").join(name), format!("{line}\n")).unwrap();
}

/// Codex says it only there.
fn is_there(place: &Place, who: &str) {
    let plan = json!({ "chatgptAccountId": "plan" });
    let who = json!({ "userId": who, "workspaceRouting": plan });
    answers(place, "who", &who);
}

/// Everything about a backup is agreed on beforehand, also who is signed in there. Nobody goes on where
/// the model that the owner named is gone.
#[test]
fn a_backup_goes_on_and_ends_with_its_model() {
    let place = Place::lasting();
    place.script("implement", LIMITED);
    let says = made_up_codex(&place);
    says(&format!(
        "case $1 in debug) cat \"$(dirname \"$0\")/models\";; {APP_SERVER} *) echo Logged in using ChatGPT;; esac"
    ));
    is_there(&place, "anna");
    let offers = |name: &str| {
        let list = json!({ "models": [{ "slug": name, "visibility": "list" }] });
        std::fs::write(place.path("tools/models"), list.to_string()).unwrap();
    };
    offers("six");
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let ask = || orchard.tap("/api/accounts/codex/ask", &json!({}));
    ask();
    let backup = || {
        let choice = account(&orchard, STAND_IN)["atLimit"].clone();
        let mut all = choice["backups"].as_array().unwrap().clone();
        all.retain(|one| one["accountId"] == "codex");
        all.remove(0)
    };
    assert_eq!(backup()["whyNot"], "Allow it without a limit first.");
    let (status, why) = orchard.refused(AT_LIMIT, &choice(&orchard, "backup", "codex", None));
    assert_eq!(status, 422, "{why}");
    let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
    orchard.tap("/api/accounts/codex/budget", &budget);
    assert_eq!(backup().get("whyNot"), None);
    let (status, why) = orchard.refused(
        AT_LIMIT,
        &choice(&orchard, "backup", "codex", Some("seven")),
    );
    assert_eq!(status, 422);
    assert!(why.contains("does not list the model seven"), "{why}");

    choose(&orchard, "backup", "codex", Some("six"));
    let task = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until(&task, "Implement", |phase| phase["run"]["generation"] == 2);
    let run = implement(&orchard, &task)["run"].clone();
    assert_eq!(
        (&run["accountId"], &run["asks"]["model"]),
        (&json!("codex"), &json!("six"))
    );

    // The yes is about both accounts, and the page names the one that is in the way.
    let budget = |now: &str| {
        place.sql(&format!(
            "UPDATE accounts SET budget='{now}' WHERE id='stand-in'"
        ))
    };
    place.script(
        "implement",
        &LIMITED.replacen("== run 1\n", "== run 1\nwait 2\n", 1),
    );
    let waits = new_task(&orchard, &project, "Chimes");
    orchard.start_phase(&waits, "Implement");
    budget("spent");
    let shown = orchard.until(&waits, "Implement", |phase| {
        phase["afterLimit"]["stuck"].is_string()
    });
    let why = text(&phase(&shown, "Implement")["afterLimit"]["stuck"]).to_owned();
    assert!(
        why.starts_with("Stand-in has used up what you allowed."),
        "{why}"
    );
    place.script("implement", LIMITED);
    budget("no_limit");
    new_task(&orchard, &project, "Wakes it");
    orchard.until(&waits, "Implement", |phase| phase["run"]["generation"] == 2);

    // By now the backup has reached its own limit, and the end of a pause names the one that is waited for.
    place.script(
        "implement",
        &LIMITED.replacen("== run 1\n", "== run 1\nwait 2\n", 1),
    );
    let held = new_task(&orchard, &project, "Dials");
    orchard.start_phase(&held, "Implement");
    let path = format!("/api/projects/{project}");
    let paused = orchard.tap(&format!("{path}/pause"), &json!({ "newest": 0 }));
    orchard.until(&held, "Implement", |phase| phase["afterLimit"].is_object());
    place.sql("UPDATE runs SET limited_until=unixepoch()+7200 WHERE account='codex'");
    let then = orchard.get(&format!("{path}/pause"))["goesOn"].clone();
    let detail = text(&then[0]["detail"]);
    assert!(
        detail.starts_with("The limit of Codex has to reset first, so not before "),
        "{then}"
    );
    place.sql("UPDATE runs SET limited_until=NULL WHERE account='codex'");
    place.script("implement", LIMITED);
    orchard.tap(
        &format!("{path}/go-on"),
        &json!({ "pause": paused["paused"]["number"], "starts": [] }),
    );
    orchard.until(&held, "Implement", |phase| phase["run"]["generation"] == 2);

    std::fs::write(place.path("tools/models"), "try later").unwrap();
    ask();
    let waiting = limited_soon(&orchard, &project, "The list is unavailable");
    orchard.until(&waiting, "Implement", |phase| {
        phase["afterLimit"]["stuck"]
            .as_str()
            .is_some_and(|s| s.contains("cannot read the models of Codex"))
    });
    assert_eq!(after(&orchard, &waiting)["next"], "goes_on");
    offers("six");
    ask();
    orchard.until(&waiting, "Implement", |phase| {
        phase["run"]["generation"] == 2
    });

    offers("five");
    ask();
    let task = limited_soon(&orchard, &project, "Bells");
    orchard.until(&task, "Implement", |phase| {
        phase["afterLimit"]["next"] == "asks"
    });
    let why = "What you chose for this limit ended, because the model that you chose is not listed any more.";
    assert_eq!(after(&orchard, &task)["says"], why);
    let ended = account(&orchard, STAND_IN)["atLimit"].clone();
    assert_eq!(
        (&ended["holds"], &ended["ended"]),
        (&json!(false), &json!(why))
    );
    // It is the first choice again.
    assert_eq!(row(&orchard, &task)["section"], "waiting");
    assert!(implement(&orchard, &task)["asksAt"].is_string());
    offers("six");
    ask();
    stays_with(&orchard, &project, &task, 1);
    orchard.stop();
}

/// The same without waiting for what follows.
fn limited_soon(orchard: &Orchard, project: &str, title: &str) -> String {
    let task = new_task(orchard, project, title);
    orchard.start_phase(&task, "Implement");
    orchard.until(&task, "Implement", |phase| phase["afterLimit"].is_object());
    task
}

/// The Host decides that, whatever a page sends.
#[test]
fn a_claude_plan_never_goes_on_by_itself() {
    let (place, orchard, project) = world();
    let _says = made_up(&place, "claude");
    let plan = account(&orchard, "claude")["atLimit"].clone();
    assert!(
        text(&plan["locked"])
            .starts_with("Waits until the reset, then asks you. That is fixed for a Claude plan.")
    );
    assert_eq!(plan["backups"], json!([]));
    let mut wants = choice(&orchard, "reset", "claude", None);
    wants["then"].as_object_mut().unwrap().remove("signedIn");
    wants["then"].as_object_mut().unwrap().remove("theirs");
    let (status, why) = orchard.refused("/api/accounts/claude/at-limit", &wants);
    assert_eq!(status, 422, "{why}");
    assert_eq!(place.number("SELECT count(*) FROM limit_choices"), Some(0));
    let _ = project;
    orchard.stop();
}

/// One tap counts for what was on screen.
#[test]
fn a_choice_is_for_what_the_owner_saw() {
    let (_place, orchard, _) = world();
    let old = choice(&orchard, "reset", STAND_IN, None);
    let made = choose(&orchard, "reset", STAND_IN, None);
    let again = orchard.refused(AT_LIMIT, &old);
    assert_eq!(again.0, 409, "{}", again.1);
    let mut other = choice(&orchard, "lighter", STAND_IN, Some("gpt-6-luna"));
    other["then"]["signedIn"] = "somebody else".into();
    let (status, why) = orchard.refused(AT_LIMIT, &other);
    assert_eq!(
        (status, why.contains("Another person")),
        (409, true),
        "{why}"
    );
    let back = json!({ "requestId": new_id(), "number": made["number"], "holds": true });
    let shown = orchard.tap(AT_LIMIT, &back);
    assert_eq!(shown["atLimit"]["holds"], false);
    assert_eq!(
        shown["atLimit"].get("ended"),
        None,
        "they know that themselves"
    );
    // The same tap again, after its answer was lost.
    assert_eq!(orchard.tap(AT_LIMIT, &back)["atLimit"], shown["atLimit"]);
    // Taking back what the account may spend ends it for good.
    choose(&orchard, "reset", STAND_IN, None);
    let budget = |now: &str, was: &str| {
        let set = json!({ "budget": now, "was": was, "later": true });
        orchard.tap("/api/accounts/stand-in/budget", &set)["atLimit"].clone()
    };
    let ended = budget("not_set", "no_limit");
    assert_eq!(ended["holds"], false);
    assert!(
        text(&ended["ended"]).contains("turned off automatic starts"),
        "{ended}"
    );
    assert_eq!(budget("no_limit", "not_set")["holds"], false);
    orchard.stop();
}

/// Codex says at a limit only "at 3:00 PM", which can be any day. What it shows of its limits right after that
/// has the time, and it also says there who is signed in.
#[test]
fn codex_goes_on_at_the_time_that_its_meters_show() {
    let place = Place::lasting();
    let says = made_up_codex(&place);
    let limit = "{\"type\":\"turn.failed\",\"error\":{\"message\":\"You have hit your usage limit. \
        Try again at 3:00 PM.\"}}";
    says(&format!(
        "case $1 in exec) echo '{limit}'; exit 1;; {APP_SERVER} *) echo Logged in using ChatGPT;; esac"
    ));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let soon = now.unwrap().as_secs() + 3600;
    let shows = |used: u32| {
        let window = json!({ "usedPercent": used, "windowDurationMins": 300, "resetsAt": soon });
        let meters = json!({ "rateLimits": { "primary": window } });
        answers(&place, "meters", &meters);
    };
    let is_there = |who: &str| is_there(&place, who);
    is_there("anna");
    shows(100);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    orchard.tap("/api/accounts/codex/ask", &json!({}));
    let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
    orchard.tap("/api/accounts/codex/budget", &budget);
    let reset = || {
        let now = account(&orchard, "codex")["atLimit"].clone();
        let then = json!({ "step": "reset", "accountId": "codex" });
        json!({ "requestId": new_id(), "number": now["number"], "holds": now["holds"], "then": then })
    };
    orchard.tap("/api/accounts/codex/at-limit", &reset());
    let ends = |title: &str| {
        let task = new_task(&orchard, &project, title);
        let (path, mut body) = start(&orchard.task(&task), "Implement");
        orchard.choose(&mut body, "codex");
        orchard.tap(&path, &body);
        until_settled(&orchard, &task, 1);
        task
    };
    let task = ends("Alarms");
    let next = after(&orchard, &task);
    assert_eq!(next["next"], "goes_on", "{next}");
    let at = place.number("SELECT max(limited_until) FROM runs");
    assert_eq!(at, i64::try_from(soon).ok());
    // Nothing is used up there, so nobody knows which limit it was.
    shows(40);
    let other = ends("Bells");
    let says = "Orchard asks you, because it cannot tell for certain when the limit resets.";
    assert_eq!(after(&orchard, &other)["says"], says);
    assert_eq!(row(&orchard, &other)["section"], "needs_you");

    // It does not say who is there. That is no reason to ask it after every change.
    answers(&place, "who", &json!({}));
    two_hours_later(&place);
    new_task(&orchard, &project, "Wakes it");
    orchard.until(&task, "Implement", |phase| {
        phase["afterLimit"]["stuck"].is_string()
    });
    let asked = || std::fs::read_to_string(place.path("tools/asked")).unwrap();
    let before = asked();
    stays_with(&orchard, &project, &task, 1);
    assert_eq!(asked(), before);
    assert!(after(&orchard, &task)["stuck"].is_string());
    assert!(orchard.stop().success());

    // Codex itself looks the same, and yet somebody else is there now.
    is_there("ben");
    let orchard = Orchard::start(&place);
    orchard.until(&task, "Implement", |phase| {
        phase["afterLimit"]["next"] == "asks"
    });
    let says = "What you chose for this limit ended, because another person is signed in.";
    assert_eq!(after(&orchard, &task)["says"], says);
    assert_eq!(ran(&orchard, &task), 1);
    orchard.stop();
}

const KEEPS: &str = "/api/accounts/stand-in/keeps";

/// Weekly, and it starts again in an hour.
fn has_left(place: &Place, percent: u8) {
    std::fs::write(place.scripts().join("left"), format!("{percent} 3600")).unwrap();
}

fn until(what: &str, is: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !is() {
        assert!(Instant::now() < deadline, "never: {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn stuck(orchard: &Orchard, task: &str) -> String {
    let says = |shown: &Value| shown["startsItself"]["stuck"].as_str().map(str::to_owned);
    until("it says why it waits", || {
        says(&orchard.task(task)).is_some()
    });
    says(&orchard.task(task)).unwrap()
}

#[test]
fn nothing_new_starts_by_itself_below_what_the_owner_keeps() {
    let (place, orchard, project) = world();
    place.script(
        "implement",
        "call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n",
    );
    assert_eq!(
        account(&orchard, STAND_IN)["keeps"],
        json!({}),
        "off at first"
    );
    for percent in [0, 100] {
        let (status, why) = orchard.refused(KEEPS, &json!({ "percent": percent }));
        assert_eq!(status, 400, "{why}");
    }
    has_left(&place, 19);
    let shown = orchard.tap(KEEPS, &json!({ "percent": 20 }));
    assert_eq!(shown["keeps"], json!({ "percent": 20 }));
    let old = json!({ "percent": 50 });
    assert_eq!(orchard.refused(KEEPS, &old).0, 409, "it knows of no 20");

    let approved = |title: &str| {
        let task = new_task(&orchard, &project, title);
        let (path, body) = by_itself(&orchard, &orchard.task(&task), STAND_IN, &["Implement"]);
        orchard.tap(&path, &body);
        task
    };
    let task = approved("Alarms");
    let why = stuck(&orchard, &task);
    let says = "Stand-in has 19% of its limit \u{201c}Weekly\u{201d} left, and you keep 20%. It resets at ";
    assert!(why.starts_with(says), "{why}");
    assert!(why.ends_with("You can still start it yourself."), "{why}");
    let waiting = account(&orchard, STAND_IN)["waitingAtLimit"].clone();
    assert_eq!(waiting[0]["taskId"], task);
    assert_eq!(waiting[0]["why"], "19% left, you keep 20%");
    let item = row(&orchard, &task);
    assert_eq!(item["section"], "needs_you", "{item}");
    assert_eq!(item["detail"], why);
    assert!(waiting[0]["until"].is_string());
    stays_with(&orchard, &project, &task, 0);
    // The owner's own tap asks nobody.
    let other = new_task(&orchard, &project, "Bells");
    orchard.start_phase(&other, "Implement");
    orchard.until_status(&other, "Implement", "result");

    // The list before the end of a pause promises only what can start.
    let pause = format!("/api/projects/{project}/pause");
    orchard.tap(&pause, &json!({ "newest": 0 }));
    let first = orchard.get(&pause)["starts"][0].clone();
    assert!(text(&first["detail"]).starts_with(says), "{first}");
    let starts = json!([{ "phaseId": first["phaseId"], "approval": 1 }]);
    let on = format!("/api/projects/{project}/go-on");
    orchard.tap(&on, &json!({ "pause": 1, "starts": starts }));

    // So does the one before the end of a setting that needs a person for each start.
    let number = needs_person(&orchard, &project);
    let then = orchard.get(&format!("/api/needs-person/{number}/goes-on"));
    let words = text(&then[0]["says"]);
    assert_eq!(words, first["detail"], "{then}");
    let all = json!([{ "id": then[0]["id"], "about": then[0]["about"] }]);
    let end = json!({ "number": number, "shown": all, "lets": all });
    orchard.tap(&format!("/api/projects/{project}/needs-person/end"), &end);

    // So does the list beside the tap that allows the account.
    place.sql("UPDATE accounts SET budget='spent'");
    let shown = orchard.get("/api/accounts/stand-in/budget")["starts"].clone();
    assert_eq!(shown[0]["phaseId"], first["phaseId"], "{shown}");
    assert!(text(&shown[0]["detail"]).starts_with(says), "{shown}");
    place.sql("UPDATE accounts SET budget='no_limit'");

    // Nobody knows it, and that is no yes.
    std::fs::remove_file(place.scripts().join("left")).unwrap();
    new_task(&orchard, &project, "Wakes it");
    until("nobody knows", || {
        stuck(&orchard, &task).starts_with("Orchard cannot tell how much")
    });
    let waiting = account(&orchard, STAND_IN)["waitingAtLimit"].clone();
    assert_eq!(waiting[0]["why"], "Amount left unknown, you keep 20%");
    assert!(waiting[0]["until"].is_null());
    stays_with(&orchard, &project, &task, 0);

    has_left(&place, 20);
    new_task(&orchard, &project, "Wakes it");
    orchard.until_status(&task, "Implement", "result");
    // As soon as the owner keeps nothing, it goes on without anything else that wakes it.
    has_left(&place, 0);
    let last = approved("Chimes");
    stuck(&orchard, &last);
    let off = orchard.tap(KEEPS, &json!({ "was": 20 }));
    assert_eq!(off["keeps"], json!({}));
    orchard.until_status(&last, "Implement", "result");
    orchard.stop();
}

/// Beside the reset, a limit with little left can be another one of the same account.
#[test]
fn after_a_reset_it_waits_for_the_rest_but_a_lighter_model_does_not() {
    let (place, orchard, project) = world();
    has_left(&place, 5);
    orchard.tap(KEEPS, &json!({ "percent": 10 }));
    choose(&orchard, "reset", STAND_IN, None);
    let task = limited(&orchard, &project, "Alarms");
    two_hours_later(&place);
    new_task(&orchard, &project, "Wakes it");
    let shown = orchard.until(&task, "Implement", |phase| {
        phase["afterLimit"]["stuck"].is_string()
    });
    let why = text(&phase(&shown, "Implement")["afterLimit"]["stuck"]).to_owned();
    assert!(why.starts_with("Stand-in has 5% of its limit"), "{why}");
    let waiting = account(&orchard, STAND_IN)["waitingAtLimit"].clone();
    assert_eq!(waiting[0]["taskId"], task);
    assert_eq!(waiting[0]["why"], "5% left, you keep 10%");
    assert!(waiting[0]["until"].is_string());
    stays_with(&orchard, &project, &task, 1);
    has_left(&place, 100);
    new_task(&orchard, &project, "Wakes it");
    orchard.until_status(&task, "Implement", "result");

    has_left(&place, 0);
    choose(&orchard, "lighter", STAND_IN, Some("gpt-6-luna"));
    // The lighter one follows at once, so nobody sees for sure that the first one stopped.
    let other = new_task(&orchard, &project, "Bells");
    orchard.start_phase(&other, "Implement");
    orchard.until(&other, "Implement", |phase| phase["run"]["generation"] == 2);
    orchard.stop();
}

const NO_RESULT_AT_FIRST: &str = "call get_brief {}\nwait 3\nsay Bye.\nfinish\n== run 2\n\
    call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n";

/// A try is a start by itself. An answer that lets a phase go on is the owner's own tap.
#[test]
fn what_follows_a_run_waits_for_the_rest_but_an_answer_does_not() {
    let (place, orchard, project) = world();
    place.script("implement", NO_RESULT_AT_FIRST);
    let task = new_task(&orchard, &project, "Alarms");
    let (path, mut body) = by_itself(&orchard, &orchard.task(&task), STAND_IN, &["Implement"]);
    body["tries"] = json!(1);
    orchard.tap(&path, &body);
    until("it runs", || ran(&orchard, &task) == 1);
    // What runs goes on, and the try after it is new.
    has_left(&place, 5);
    orchard.tap(KEEPS, &json!({ "percent": 10 }));
    until_settled(&orchard, &task, 1);
    let why = stuck(&orchard, &task);
    assert!(why.starts_with("Stand-in has 5% of its limit"), "{why}");
    stays_with(&orchard, &project, &task, 1);

    place.script("implement", ASKS);
    let other = new_task(&orchard, &project, "Bells");
    orchard.start_phase(&other, "Implement");
    let asks = orchard.until_status(&other, "Implement", "asks");
    place.script("implement", LIMITED);
    let (path, body) = answer_and_go_on(&orchard, &asks);
    orchard.tap(&path, &body);
    orchard.until_status(&other, "Implement", "result");

    assert_eq!(ran(&orchard, &task), 1);
    has_left(&place, 10);
    new_task(&orchard, &project, "Wakes it");
    orchard.until_status(&task, "Implement", "result");
    orchard.stop();
}

/// The same agent goes on because the owner tapped, however little is left.
#[test]
fn an_interrupt_never_waits_for_the_rest() {
    let place = Place::lasting();
    signs_in(&place, "kim");
    let orchard = Orchard::start(&place);
    let project = settle_in(&place, &orchard);
    let quick = "call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n";
    let works = "call get_brief {}\nsay I am in the middle of it.\nhang\n== run 2\n";
    place.script("implement", &format!("{works}{quick}"));
    let task = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until(&task, "Implement", |phase| {
        phase["status"] == "working" && orchard.log_text(phase).contains("in the middle of it")
    });
    has_left(&place, 5);
    orchard.tap(KEEPS, &json!({ "percent": 10 }));
    let (path, mut body) = note(&orchard.task(&task), "Implement", "Leave the bell alone.");
    body["interrupt"] = true.into();
    orchard.tap(&path, &body);
    until("the same agent goes on", || ran(&orchard, &task) == 2);
    // What nobody taps does wait.
    let next = new_task(&orchard, &project, "Bells");
    let (path, body) = by_itself(&orchard, &orchard.task(&next), STAND_IN, &["Implement"]);
    orchard.tap(&path, &body);
    assert!(stuck(&orchard, &next).starts_with("Stand-in has 5% of its limit"));
    assert_eq!(ran(&orchard, &next), 0);
    orchard.stop();
}

/// The owner sets it while a start is between its look at the rest and its worker.
#[test]
fn what_the_owner_keeps_counts_also_for_a_start_that_is_under_way() {
    let place = Place::lasting();
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "looked at the rest");
    let project = settle_in(&place, &orchard);
    has_left(&place, 5);
    let keeps_while_held = || {
        hold.until_there();
        orchard.tap(KEEPS, &json!({ "percent": 10 }));
        hold.go_on();
    };
    let nothing_is_kept = || orchard.tap(KEEPS, &json!({ "was": 10 }));

    place.script("implement", NO_RESULT_AT_FIRST);
    let first = new_task(&orchard, &project, "Alarms");
    let (path, mut body) = by_itself(&orchard, &orchard.task(&first), STAND_IN, &["Implement"]);
    body["tries"] = json!(1);
    hold.on();
    orchard.tap(&path, &body);
    keeps_while_held();
    assert!(stuck(&orchard, &first).starts_with("Stand-in has 5% of its limit"));
    assert_eq!(ran(&orchard, &first), 0);
    nothing_is_kept();
    until("it runs", || ran(&orchard, &first) == 1);

    // The try that follows it.
    hold.on();
    keeps_while_held();
    assert!(stuck(&orchard, &first).starts_with("Stand-in has 5% of its limit"));
    assert_eq!(ran(&orchard, &first), 1);
    nothing_is_kept();
    orchard.until_status(&first, "Implement", "result");

    place.script("implement", LIMITED);
    choose(&orchard, "reset", STAND_IN, None);
    let second = limited(&orchard, &project, "Bells");
    hold.on();
    two_hours_later(&place);
    new_task(&orchard, &project, "Wakes it");
    keeps_while_held();
    orchard.until(&second, "Implement", |phase| {
        let why = phase["afterLimit"]["stuck"].as_str();
        why.is_some_and(|why| why.starts_with("Stand-in has 5% of its limit"))
    });
    assert_eq!(ran(&orchard, &second), 1);
    nothing_is_kept();
    orchard.until_status(&second, "Implement", "result");

    // The question waits until Orchard looked at the rest that the owner keeps now.
    let lead = json!({ "accountId": STAND_IN, "startsItself": true });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    let asks_while_held = |title: &str| {
        let now = place.path(title);
        place.script("implement", &asks_once_there(&place, &now));
        hold.on();
        let task = new_task(&orchard, &project, title);
        let lines = || place.number("SELECT count(*) FROM log_lines");
        let before = lines();
        orchard.start_phase(&task, "Implement");
        until("it has its script", || lines() > before);
        // The end of the run before wakes the Lead too. If that one waits here, the question's has to as well,
        // or it starts before the owner keeps anything.
        if !hold.is_wanted() {
            hold.on();
        }
        std::fs::write(&now, "").unwrap();
        orchard.until_status(&task, "Implement", "asks");
        until("the question's wake is held", || !hold.is_wanted());
        task
    };
    let third = asks_while_held("Chimes");
    keeps_while_held();
    the_owner_has_it(&orchard, &third, "Less is left on the Lead's");
    let leads = || leads(&place);
    assert_eq!(leads(), Some(0), "one that started would have handed it on");

    // And also if they keep nothing any more.
    place.script("lead", "call get_brief {}\nhang\n");
    let fourth = asks_while_held("Dials");
    nothing_is_kept();
    hold.go_on();
    until("a Lead runs", || leads() == Some(1));
    assert_eq!(orchard.task(&fourth)["requests"][0]["with"], "lead");
    orchard.stop();
}

/// A slow repository, or a computer that slept in between.
#[test]
fn if_getting_ready_takes_too_long_it_says_so_and_looks_again() {
    let place = Place::lasting();
    let (orchard, old) = Orchard::start_and_fail_at(&place, "the reading is new");
    let project = settle_in(&place, &orchard);
    has_left(&place, 50);
    orchard.tap(KEEPS, &json!({ "percent": 10 }));
    place.script("implement", ASKS_THE_LEAD);
    let slow = || std::fs::write(&old, "").unwrap();
    // Each time, for as long as this takes.
    let while_slow = |then: &dyn Fn()| {
        let done = AtomicBool::new(false);
        let deadline = Instant::now() + Duration::from_secs(120);
        thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) && Instant::now() < deadline {
                    if !old.exists() {
                        slow();
                    }
                    thread::yield_now();
                }
            });
            then();
            done.store(true, Ordering::Relaxed);
        });
        let _ = std::fs::remove_file(&old);
    };

    let first = new_task(&orchard, &project, "Alarms");
    let (path, body) = by_itself(&orchard, &orchard.task(&first), STAND_IN, &["Implement"]);
    while_slow(&|| {
        orchard.tap(&path, &body);
        let why = stuck(&orchard, &first);
        assert!(
            why.contains("was out of date before everything was ready"),
            "{why}"
        );
        assert_eq!(ran(&orchard, &first), 0);
    });
    new_task(&orchard, &project, "Wakes it");
    until("it runs", || ran(&orchard, &first) == 1);
    orchard.until_status(&first, "Implement", "asks");

    // For a Lead each time, so the owner gets the question.
    let lead = json!({ "accountId": STAND_IN, "startsItself": true });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    let asks = |title| {
        let task = new_task(&orchard, &project, title);
        orchard.start_phase(&task, "Implement");
        orchard.until_status(&task, "Implement", "asks");
        task
    };
    while_slow(&|| {
        let second = asks("Bells");
        the_owner_has_it(&orchard, &second, "was out of date twice");
    });
    assert_eq!(leads(&place), Some(0));

    // Only once, so it looked again by itself and started.
    place.script("lead", "call get_brief {}\nhang\n");
    slow();
    let third = asks("Chimes");
    until("a Lead runs", || leads(&place) == Some(1));
    assert!(!old.exists(), "it was too old once");
    assert_eq!(orchard.task(&third)["requests"][0]["with"], "lead");
    orchard.stop();
}

/// A question of one task, and why no Lead has it.
fn the_owner_has_it(orchard: &Orchard, task: &str, why: &str) {
    until("the owner has it", || {
        orchard.task(task)["requests"][0]["with"] == "owner"
    });
    let question = orchard.task(task)["requests"][0].clone();
    assert!(question.to_string().contains(why), "{question:#}");
}

/// Somebody can use the account elsewhere while git gets the notes ready.
#[test]
fn a_lead_starts_on_what_is_left_after_it_got_ready() {
    let place = Place::lasting();
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "the Lead has its notes");
    let project = settle_in(&place, &orchard);
    has_left(&place, 50);
    orchard.tap(KEEPS, &json!({ "percent": 10 }));
    let lead = json!({ "accountId": STAND_IN, "startsItself": true });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    // Whatever woke the Lead before is over by then, and this one has the question.
    place.script("implement", &format!("wait 3\n{ASKS_THE_LEAD}"));
    let task = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&task, "Implement");
    hold.on();
    hold.until_there();
    let question = orchard.task(&task)["requests"][0].clone();
    assert_eq!(question["with"], "lead", "{question:#}");
    has_left(&place, 5);
    hold.go_on();
    the_owner_has_it(&orchard, &task, "Less is left on the Lead's");
    assert_eq!(leads(&place), Some(0));
    orchard.stop();
}

/// The script of an agent that asks the Lead as soon as `now` is there.
fn asks_once_there(place: &Place, now: &Path) -> String {
    let waits = place.path("waits.sh");
    let until_now = "for _ in $(seq 600); do [ -e \"$1\" ] && exit; sleep 0.1; done";
    std::fs::write(&waits, until_now).unwrap();
    let (waits, now) = (waits.display(), now.display());
    format!("call get_brief {{}}\nrun sh {waits} {now}\n{ASKS_THE_LEAD}")
}

/// How many runs a Lead had.
fn leads(place: &Place) -> Option<i64> {
    place.number(
        "SELECT count(*) FROM runs r JOIN phases p ON p.space=r.space AND p.id=r.phase \
        WHERE p.task IS NULL AND p.project IS NOT NULL",
    )
}

/// While a project is paused, Orchard does not ask what is left for a Lead that has nothing to do.
#[test]
fn a_question_right_after_that_look_starts_no_lead_that_nobody_looked_for() {
    let place = Place::lasting();
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "a pause leaves the Lead nothing");
    let project = settle_in(&place, &orchard);
    has_left(&place, 5);
    orchard.tap(KEEPS, &json!({ "percent": 10 }));
    let path = format!("/api/projects/{project}");
    let lead = json!({ "accountId": STAND_IN, "startsItself": true });
    orchard.tap(&format!("{path}/lead"), &lead);
    orchard.tap(&format!("{path}/pause"), &json!({ "newest": 0 }));
    let goes_on = |title| {
        let task = new_task(&orchard, &project, title);
        let choose = json!({ "pause": 1, "pace": orchard.task(&task)["pace"] });
        orchard.tap(&format!("/api/tasks/{task}/go-on"), &choose);
        let shown = orchard.task(&task);
        let (path, mut body) = start(&shown, "Implement");
        orchard.choose(&mut body, STAND_IN);
        body["pause"] = json!(1);
        body["pace"] = shown["pace"].clone();
        orchard.tap(&path, &body);
        task
    };
    let now = place.path("now");
    place.script("implement", &asks_once_there(&place, &now));
    let asks = goes_on("Alarms");
    until("it has its script", || {
        place.number("SELECT count(*) FROM log_lines") > Some(0)
    });

    // The end of another run makes Orchard look.
    hold.on();
    let quick = "call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n";
    place.script("implement", quick);
    goes_on("Bells");
    hold.until_there();
    assert_eq!(orchard.task(&asks)["requests"], json!([]));
    std::fs::write(&now, "").unwrap();
    orchard.until_status(&asks, "Implement", "asks");
    hold.go_on();
    the_owner_has_it(&orchard, &asks, "Less is left on the Lead's");
    assert_eq!(leads(&place), Some(0));
    orchard.stop();

    // They gave it to a Lead that ended before it read it, while its task was dropped, and took the task up again.
    // No other Lead may start for it, so the owner has it at once and not only when its time is up.
    place.rows("UPDATE requests SET with_lead=1, lead_by_owner=1, owner_because=NULL");
    let orchard = Orchard::start(&place);
    the_owner_has_it(&orchard, &asks, "The Lead ended without handling it.");
    assert_eq!(leads(&place), Some(0));
    orchard.stop();
}

/// A signed-in Codex whose meters show this percent of its limit as used, and what it was asked.
struct MadeUpCodex<'a> {
    place: &'a Place,
    says: Box<dyn Fn(&str)>,
}

impl<'a> MadeUpCodex<'a> {
    fn at(place: &'a Place) -> Self {
        let made = Self {
            place,
            says: Box::new(made_up_codex(place)),
        };
        is_there(place, "anna");
        made.is_in();
        made
    }

    fn is(&self, status: &str) {
        let limit = "{\"type\":\"turn.failed\",\"error\":{\"message\":\"You have hit your usage limit. \
            Try again at 3:00 PM.\"}}";
        (self.says)(&format!(
            "echo \"$1\" >> \"$(dirname \"$0\")/calls\"\n\
             case $1 in exec) echo '{limit}'; exit 1;; {APP_SERVER} *) {status};; esac"
        ));
    }

    fn is_in(&self) {
        self.is("echo Logged in using ChatGPT");
    }

    fn uses(&self, percent: u32) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let soon = now.unwrap().as_secs() + 3600;
        let window = json!({ "usedPercent": percent, "windowDurationMins": 300, "resetsAt": soon });
        let meters = json!({ "rateLimits": { "primary": window } });
        answers(self.place, "meters", &meters);
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.place.path("tools/calls")).unwrap()
    }
}

fn may_use_codex(orchard: &Orchard) {
    orchard.tap("/api/accounts/codex/ask", &json!({}));
    let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
    orchard.tap("/api/accounts/codex/budget", &budget);
}

#[test]
fn a_limit_waits_for_the_codex_default_before_taking_a_lighter_model() {
    for default in ["small", "large"] {
        let place = Place::lasting();
        let codex = MadeUpCodex::at(&place);
        codex.uses(100);
        let offered = |name: &str| json!({ "slug": name, "visibility": "list" });
        let other = if default == "large" { "small" } else { "large" };
        let models = json!({ "models": [offered(default), offered(other)] });
        let limit = json!({"type":"turn.failed","error":{"message":"You have hit your usage limit. Try again at 3:00 PM."}});
        (codex.says)(&format!(
            "case $1 in debug) echo '{models}';; exec) echo '{limit}'; touch \"$(dirname \"$0\")/ended\"; exit 1;; {APP_SERVER} *) echo Logged in using ChatGPT;; esac"
        ));
        let (orchard, hold) = Orchard::start_and_hold_at(&place, "looking up the default");
        let project = orchard.add_project_with(&place, &json!([]));
        may_use_codex(&orchard);
        let now = account(&orchard, "codex")["atLimit"].clone();
        let who = orchard.signed_in("codex");
        let then = json!({ "step": "lighter", "accountId": "codex", "signedIn": who,
            "theirs": who, "asks": { "model": "small" } });
        orchard.tap(
            "/api/accounts/codex/at-limit",
            &json!({
                "number": now["number"], "holds": now["holds"], "then": then,
            }),
        );
        let task = new_task(&orchard, &project, "Quiet hours");
        let (path, mut body) = start(&orchard.task(&task), "Implement");
        orchard.choose(&mut body, "codex");
        hold.on();
        orchard.tap(&path, &body);
        hold.until_there();
        let until = Instant::now() + Duration::from_secs(30);
        while !place.path("tools/ended").exists() {
            assert!(Instant::now() < until, "the agent did not end");
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(place.number("SELECT count(*) FROM after_limits"), Some(0));
        hold.go_on();
        if default == "large" {
            let done = until_settled(&orchard, &task, 2);
            assert_eq!(phase(&done, "Implement")["run"]["asks"]["model"], "small");
        } else {
            until_settled(&orchard, &task, 1);
            let asked = after(&orchard, &task);
            assert_eq!(asked["next"], "asks", "{asked}");
            assert!(text(&asked["says"]).contains("lighter model"), "{asked}");
            orchard.stop();
            two_hours_later(&place);
            let orchard = Orchard::start(&place);
            assert_eq!(after(&orchard, &task), asked);
            stays_with(&orchard, &project, &task, 1);
        }
    }
}

const CODEX_KEEPS: &str = "/api/accounts/codex/keeps";

/// Every change makes Orchard look at what waits, and each look would start the tool.
#[test]
fn what_waits_for_the_rest_asks_the_tool_no_more() {
    let place = Place::lasting();
    let codex = MadeUpCodex::at(&place);
    codex.uses(95);
    let orchard = Orchard::start_with_old_answers(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    may_use_codex(&orchard);
    orchard.tap(CODEX_KEEPS, &json!({ "percent": 10 }));
    let pause = format!("/api/projects/{project}/pause");
    orchard.tap(&pause, &json!({ "newest": 0 }));
    let task = new_task(&orchard, &project, "Alarms");
    let (path, mut body) = by_itself(&orchard, &orchard.task(&task), "codex", &["Implement"]);
    body["pause"] = json!(1);
    orchard.tap(&path, &body);
    let first = orchard.get(&pause)["starts"][0].clone();
    let predicted = text(&first["detail"]);
    assert!(
        predicted.starts_with("Codex has 5% of its limit"),
        "{first}"
    );
    let starts = json!([{ "phaseId": first["phaseId"], "approval": 1 }]);
    let on = format!("/api/projects/{project}/go-on");
    orchard.tap(&on, &json!({ "pause": 1, "starts": starts }));
    let why = stuck(&orchard, &task);
    assert_eq!(why, predicted);

    let before = codex.calls();
    assert!(
        before.contains("app-server"),
        "it read the meters: {before}"
    );
    stays_with(&orchard, &project, &task, 0);
    assert_eq!(codex.calls(), before);
    orchard.stop();
}

/// A page can have read a moment ago that much is left. Nobody read it for this start.
#[test]
fn a_mark_that_comes_during_a_start_takes_no_reading_of_a_page() {
    let place = Place::lasting();
    let codex = MadeUpCodex::at(&place);
    codex.uses(50);
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "looked at the rest");
    let project = orchard.add_project_with(&place, &json!([]));
    may_use_codex(&orchard);
    until("a page shows it", || {
        orchard
            .get("/api/accounts/codex/left")
            .to_string()
            .contains("50")
    });
    codex.uses(95);
    let task = new_task(&orchard, &project, "Alarms");
    let (path, body) = by_itself(&orchard, &orchard.task(&task), "codex", &["Implement"]);
    hold.on();
    orchard.tap(&path, &body);
    hold.until_there();
    orchard.tap(CODEX_KEEPS, &json!({ "percent": 20 }));
    hold.go_on();
    let why = stuck(&orchard, &task);
    assert!(why.starts_with("Codex has 5% of its limit"), "{why}");
    assert_eq!(ran(&orchard, &task), 0);
    orchard.stop();
}

/// The old answer of the tool says why it waits, and only a new one can end that.
#[test]
fn after_a_limit_it_waits_for_the_rest_and_for_the_owner_to_sign_in_again() {
    let place = Place::lasting();
    let codex = MadeUpCodex::at(&place);
    codex.uses(100);
    let orchard = Orchard::start_with_old_answers(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    may_use_codex(&orchard);
    let now = account(&orchard, "codex")["atLimit"].clone();
    let then = json!({ "step": "reset", "accountId": "codex" });
    let reset = json!({ "requestId": new_id(), "number": now["number"], "holds": now["holds"], "then": then });
    orchard.tap("/api/accounts/codex/at-limit", &reset);
    let task = new_task(&orchard, &project, "Alarms");
    let (path, mut body) = start(&orchard.task(&task), "Implement");
    orchard.choose(&mut body, "codex");
    orchard.tap(&path, &body);
    until_settled(&orchard, &task, 1);
    assert_eq!(after(&orchard, &task)["next"], "goes_on");

    // What it read when the run ended still says that nothing is left, so it is not asked again.
    orchard.tap(CODEX_KEEPS, &json!({ "percent": 10 }));
    two_hours_later(&place);
    let before = codex.calls();
    stays_with(&orchard, &project, &task, 1);
    let why = || after(&orchard, &task)["stuck"].as_str().map(str::to_owned);
    until("it waits for the rest", || {
        why().is_some_and(|why| why.starts_with("Codex has 0% of its limit"))
    });
    assert_eq!(codex.calls(), before);

    codex.uses(40);
    codex.is("echo Not logged in; exit 1");
    orchard.tap(CODEX_KEEPS, &json!({ "was": 10 }));
    until("nobody is there", || {
        why().is_some_and(|why| !why.starts_with("Codex has 0% of its limit"))
    });
    // It said for certain that nobody is there, so what it had read before counts no more.
    orchard.tap(CODEX_KEEPS, &json!({ "percent": 10 }));
    // A look from before that tap would ask the tool once more in any case.
    stays_with(&orchard, &project, &task, 1);
    codex.is_in();
    new_task(&orchard, &project, "Wakes it");
    until("it goes on", || ran(&orchard, &task) > 1);
    orchard.stop();
}

/// The answer let its run go on without a look at the rest. What the owner approves a moment later needs one.
#[test]
fn an_answer_lends_its_way_to_no_newer_approval() {
    let place = Place::lasting();
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "may go on");
    let project = settle_in(&place, &orchard);
    place.script("implement", ASKS);
    has_left(&place, 5);
    orchard.tap(KEEPS, &json!({ "percent": 10 }));
    let id = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&id, "Implement");
    let asks = orchard.until_status(&id, "Implement", "asks");
    hold.on();
    let (path, body) = answer_and_go_on(&orchard, &asks);
    orchard.tap(&path, &body);
    hold.until_there();
    let new = json!({ "text": format!("{DESIGN}\nAnother design."), "after": 1 });
    let task = orchard.tap(&format!("/api/tasks/{id}/design"), &new);
    let mut body = approval(&task);
    body["requestId"] = new_id().into();
    body["startsItself"] = json!({
        "accountId": STAND_IN, "signedIn": orchard.signed_in(STAND_IN),
        "phases": seen_phases(&task, &["Implement"]), "startsFrom": orchard.starts_from(&task),
        "before": before(&task),
    });
    orchard.tap(&format!("/api/tasks/{id}/approve"), &body);
    hold.go_on();
    let why = stuck(&orchard, &id);
    assert!(why.starts_with("Stand-in has 5% of its limit"), "{why}");
    stays_with(&orchard, &project, &id, 1);
    orchard.stop();
}

/// Nobody could ever say how much is left there, so the owner can keep nothing.
#[test]
fn only_an_account_whose_tool_says_what_is_left_can_keep_some() {
    let (_place, orchard, _) = world();
    let claude = account(&orchard, "claude")["keeps"].clone();
    assert!(
        text(&claude["locked"]).starts_with("Its tool does not tell Orchard"),
        "{claude}"
    );
    let path = "/api/accounts/claude/keeps";
    let (status, why) = orchard.refused(path, &json!({ "percent": 20 }));
    assert_eq!(status, 422, "{why}");
    assert_eq!(account(&orchard, "claude")["keeps"], claude);
    orchard.stop();
}

#[test]
fn a_question_goes_to_the_owner_if_the_lead_has_less_left_than_they_keep() {
    let (place, orchard, project) = world();
    place.script("implement", ASKS_THE_LEAD);
    let lead = json!({ "accountId": STAND_IN, "startsItself": true });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    has_left(&place, 19);
    orchard.tap(KEEPS, &json!({ "percent": 20 }));
    let task = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "asks");
    let with_owner = || orchard.task(&task)["requests"][0]["with"] == "owner";
    until("the owner has it", with_owner);
    let question = orchard.task(&task)["requests"][0].clone();
    let says = "Less is left on the Lead's account than you keep for yourself";
    assert!(question.to_string().contains(says), "{question:#}");
    orchard.stop();
}

/// Its answer decides nothing here, only that a Lead may give it.
const ASKS_THE_LEAD: &str = "call request_help {\"kind\": \"clarification\", \"goal\": \"g\", \
    \"situation\": \"s\", \"ask\": \"Which one?\", \"blocking\": true, \
    \"safeDefault\": \"Wait.\"}\nfinish\n";

#[test]
fn a_start_on_another_account_never_waits_for_the_old_reset() {
    for limited_too in [false, true] {
        let place = Place::lasting();
        let codex = MadeUpCodex::at(&place);
        codex.uses(100);
        let orchard = Orchard::start(&place);
        let project = settle_in(&place, &orchard);
        may_use_codex(&orchard);
        let id = limited(&orchard, &project, "Alarms");
        assert!(implement(&orchard, &id)["asksAt"].is_string());

        if limited_too {
            let other = new_task(&orchard, &project, "Bells");
            let (path, mut body) = start(&orchard.task(&other), "Implement");
            orchard.choose(&mut body, "codex");
            orchard.tap(&path, &body);
            until_settled(&orchard, &other, 1);
        }
        let pause = format!("/api/projects/{project}/pause");
        orchard.tap(&pause, &json!({ "newest": 0 }));
        let new = json!({ "text": format!("{DESIGN}\nAnother design."), "after": 1 });
        let task = orchard.tap(&format!("/api/tasks/{id}/design"), &new);
        let mut body = approval(&task);
        body["requestId"] = new_id().into();
        body["startsItself"] = json!({
            "accountId": "codex", "signedIn": orchard.signed_in("codex"), "pause": 1,
            "phases": seen_phases(&task, &["Implement"]), "startsFrom": orchard.starts_from(&task),
            "before": before(&task),
        });
        orchard.tap(&format!("/api/tasks/{id}/approve"), &body);
        let first = orchard.get(&pause)["starts"][0].clone();
        if !limited_too {
            codex.is("echo Not logged in; exit 1");
        }
        let starts = json!([{ "phaseId": first["phaseId"], "approval": first["approval"] }]);
        orchard.tap(
            &format!("/api/projects/{project}/go-on"),
            &json!({ "pause": 1, "starts": starts }),
        );
        let why = stuck(&orchard, &id);
        let (section, detail) = if limited_too {
            ("waiting", "Codex has reached its limit for now.")
        } else {
            ("needs_you", "Codex is signed out. Run codex login.")
        };
        assert_eq!(why, detail);
        for over in [false, true] {
            if over {
                place.sql("UPDATE runs SET limited_until=limited_until-7200,
                ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours') WHERE account='stand-in'");
            }
            let line = row(&orchard, &id);
            assert_eq!(line["section"], section, "{line}");
            assert_eq!(line["detail"], why);
            let phase = implement(&orchard, &id);
            assert!(phase.get("asksAt").is_none());
            assert!(phase.get("limitIsOver").is_none());
            assert!(account(&orchard, STAND_IN)["waitingAtLimit"].is_null());
            let codex = account(&orchard, "codex");
            let listed = codex["waitingAtLimit"]
                .as_array()
                .is_some_and(|all| all.iter().any(|one| one["taskId"] == id));
            assert_eq!(listed, limited_too);
            assert_eq!(ran(&orchard, &id), 1);
        }
        orchard.stop();
    }
}

#[test]
fn a_pause_keeps_the_time_to_ask_but_only_counts_the_step_once_it_is_due() {
    let (place, orchard, project) = world();
    let task = limited(&orchard, &project, "Alarms");
    let at = implement(&orchard, &task)["asksAt"].clone();
    assert!(at.is_string());
    orchard.tap(
        &format!("/api/projects/{project}/pause"),
        &json!({ "newest": 0 }),
    );
    let phase = implement(&orchard, &task);
    assert_eq!(phase["asksAt"], at);
    assert!(phase.get("limitIsOver").is_none());
    assert_eq!(orchard.get("/api/inbox")["paused"], json!([]));
    assert_eq!(row(&orchard, &task)["section"], "waiting");
    assert!(account(&orchard, STAND_IN)["waitingAtLimit"].is_null());

    two_hours_later(&place);
    let phase = implement(&orchard, &task);
    assert!(phase.get("asksAt").is_none());
    assert_eq!(phase["limitIsOver"], true);
    assert_eq!(row(&orchard, &task)["section"], "paused");
    assert_eq!(
        orchard.get("/api/inbox")["paused"],
        json!([{"projectId": project, "questions": 0, "others": 1}])
    );
    assert!(account(&orchard, STAND_IN)["waitingAtLimit"].is_null());
    assert_eq!(ran(&orchard, &task), 1);
    orchard.stop();
}

#[test]
fn a_lead_held_in_the_final_write_shows_the_current_limit() {
    let place = Place::lasting();
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "the Lead has its notes");
    let project = settle_in(&place, &orchard);
    let path = format!("/api/projects/{project}");
    place.script("implement", "call get_brief {}\nfinish\n");
    let first = new_task(&orchard, &project, "First");
    orchard.start_phase(&first, "Implement");
    until("the first run ended", || {
        orchard.get("/api/projects")[0]["limits"]["ended"] == 1
    });
    let lead = json!({ "accountId": STAND_IN, "startsItself": true });
    orchard.tap(&format!("{path}/lead"), &lead);
    place.script("lead", "call get_brief {}\nhang\n");
    let now = place.path("ask");
    place.script("implement", &asks_once_there(&place, &now));
    let task = new_task(&orchard, &project, "Alarms");
    orchard.start_phase(&task, "Implement");
    hold.on();
    std::fs::write(now, "").unwrap();
    hold.until_there();
    // The first look passed. Only the write can see this limit.
    place.sql("UPDATE projects SET token_limit=10");
    // Let the change reach the dispatcher before it knows to retry this Lead.
    thread::sleep(Duration::from_secs(1));
    hold.go_on();
    until("the Lead waits", || {
        orchard.get("/api/projects")[0]["lead"]["detail"] == "Token total unknown"
    });
    assert_eq!(leads(&place), Some(0));
    let shown = orchard.tap(
        &format!("{path}/limits"),
        &json!({"field":"tokens","was":10,"value":0}),
    );
    assert_eq!(shown["lead"]["detail"], Value::Null);
    until("the Lead starts", || leads(&place) == Some(1));
    orchard.stop();
}
