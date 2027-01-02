// Guards rights, tap, data: nothing starts without a proven end, and no crash doubles or loses a tap
// Runs with: start
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! The owner interrupts an agent at work and gives it their words first. The real `orchard` program with
//! real processes and a stand-in for the agent. The rules themselves are in [`interrupt-an-agent.rs`].
//!
//! [`interrupt-an-agent.rs`]: interrupt-an-agent.rs

mod program;

use std::{
    fs,
    thread::sleep,
    time::{Duration, Instant},
};

use program::*;
use serde_json::{Value, json};

const PART: &str = "Implement";
const SAME: &str = "The same agent goes on.";
const WORDS: &str = "Leave the alarm alone.";

/// It is in the middle of something when the owner comes, and has not saved it.
const WORKS: &str = r#"
call get_brief {}
call take_messages {}
remember the bells
write half.md Half of it.
say I am in the middle of it.
hang
== run 2
recall
run grep -q Half half.md
call get_brief {}
call take_messages {}
write more.md The rest.
call finish_phase {"summary": "Done", "gaps": [], "handled": "$ids"}
finish
== run 3
recall
call take_messages {}
call finish_phase {"summary": "Done by the third", "gaps": [], "handled": "$ids"}
finish
"#;

/// The same for a Lead and in a thread.
const TALKS: &str = r#"
call get_brief {}
call take_messages {}
remember the bells
say I am in the middle of it.
hang
== run 2
recall
call get_brief {}
call take_messages {}
call reply_to_owner {"text": "I leave it alone.", "answers": "$last:n"}
call finish {"note": "Said it."}
finish
"#;

struct Story {
    place: Place,
    project: String,
    task: String,
}

impl Story {
    fn new(start: impl Fn(&Place) -> Orchard) -> (Self, Orchard) {
        let place = Place::new();
        place.script("implement", WORKS);
        fs::write(place.scripts().join("signed-in"), "kim").unwrap();
        let orchard = start(&place);
        orchard.allow_spending();
        let project = orchard.add_project_with(&place, &json!([]));
        let task = orchard.add_task(&project, "Quiet hours");
        let story = Self {
            place,
            project,
            task,
        };
        (story, orchard)
    }

    /// Its agent is in the middle of its work.
    fn at_work(start: impl Fn(&Place) -> Orchard) -> (Self, Orchard) {
        let (story, orchard) = Self::new(start);
        orchard.start_phase(&story.task, PART);
        orchard.until(&story.task, PART, |part| {
            part["status"] == "working" && orchard.log_text(part).contains("in the middle of it")
        });
        (story, orchard)
    }

    fn part(&self, orchard: &Orchard) -> Value {
        phase(&orchard.task(&self.task), PART).clone()
    }

    /// The tap that the page sends, with an ID so that it can come again.
    fn tap(&self, orchard: &Orchard) -> (String, Value) {
        let (path, mut body) = note(&orchard.task(&self.task), PART, WORDS);
        body["interrupt"] = true.into();
        body["requestId"] = new_id().into();
        (path, body)
    }

    fn runs(&self) -> i64 {
        self.place.number("SELECT count(*) FROM runs").unwrap()
    }

    /// Whatever went wrong would come within a few looks. The words are there once, for whoever works next.
    fn nothing_starts(&self, orchard: &Orchard, runs: i64) {
        for _ in 0..15 {
            assert_eq!(self.runs(), runs, "{:#}", self.part(orchard));
            sleep(Duration::from_millis(100));
        }
        self.words_wait(orchard);
    }

    fn words_wait(&self, orchard: &Orchard) {
        let part = self.part(orchard);
        let waits = part["waiting"].as_array().unwrap().iter();
        let theirs = waits.filter(|one| one["text"] == WORDS).count();
        assert_eq!(theirs, 1, "{part:#}");
    }

    /// Why nothing went on, as the page says it.
    fn until_over(&self, orchard: &Orchard) -> String {
        let over = |part: &Value| part["run"]["interrupted"]["goesOn"] == false;
        let task = orchard.until(&self.task, PART, over);
        text(&phase(&task, PART)["run"]["interrupted"]["why"]).into()
    }

    /// The same agent went on once, with the words and with what it had not saved.
    fn went_on(&self, orchard: &Orchard) {
        let task = orchard.until_status(&self.task, PART, "result");
        let part = phase(&task, PART);
        let log = orchard.log_text(part);
        assert_eq!(part["run"]["generation"], 2, "{part:#}");
        assert_eq!(part["run"]["agent"], SAME);
        let aside = &part["history"][0]["setAside"];
        assert_eq!(
            aside["takenBy"], 2,
            "nobody is told that they are lost: {part:#}"
        );
        let second = log.split_once("I remember").expect(&log).1;
        for has in [
            "the bells",
            "grep -q Half half.md\nEnded with code 0",
            WORDS,
        ] {
            assert!(second.contains(has), "{has}: {second}");
        }
        assert_eq!(waiting(part).len(), 0, "{part:#}");
        assert_eq!(part["result"]["summary"], "Done");
        for _ in 0..8 {
            assert_eq!(self.runs(), 2);
            sleep(Duration::from_millis(100));
        }
        let mut copies = fs::read_dir(self.place.data().join("private/projects")).unwrap();
        let copy = copies.next().unwrap().unwrap().path();
        let files = git(
            &copy,
            &["ls-tree", "--name-only", text(&part["save"]["commit"])],
        );
        for has in ["half.md", "more.md"] {
            assert!(files.contains(has), "{files}");
        }
    }
}

fn until(what: &str, is: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !is() {
        assert!(Instant::now() < deadline, "never: {what}");
        sleep(Duration::from_millis(40));
    }
}

#[test]
fn one_tap_ends_a_run_and_the_same_agent_goes_on_once_with_the_words() {
    let (story, orchard) = Story::at_work(Orchard::start);
    let (path, body) = story.tap(&orchard);
    let task = orchard.tap(&path, &body);
    // The page has the end and what comes at once, and asks the owner for nothing.
    let run = &phase(&task, PART)["run"];
    assert!(
        run["generation"] == 2 || run["interrupted"]["goesOn"] == true,
        "{run:#}"
    );
    // The answer was lost, and the page sends the same tap again.
    orchard.tap(&path, &body);
    story.went_on(&orchard);
    orchard.tap(&path, &body);
    story.went_on(&orchard);
    let log = orchard.log_text(&story.part(&orchard));
    assert!(log.contains("You interrupted it."), "{log}");
    assert!(
        log.contains("Only the agent that this interrupt starts gets them"),
        "{log}"
    );
    assert!(!log.contains("the next worker does not get them"), "{log}");
    orchard.stop();
}

/// Killed at each moment between the tap and the work of the agent. Before its right is used, the next Host
/// goes on. After that nobody knows how far it came, so nothing starts again, and the words wait.
#[test]
fn a_host_that_dies_on_the_way_neither_doubles_nor_loses_it() {
    let points = [
        ("interrupt recorded", true),
        ("aside kept", true),
        ("aside recorded", true),
        ("interrupt is due", true),
        ("interrupt used", false),
        ("start recorded:2", false),
        ("agent decided:2", false),
        ("process recorded:2", false),
        ("agent runs:2", false),
    ];
    for (point, goes_on) in points {
        eprintln!("{point}");
        let (story, orchard) =
            Story::at_work(|place| Orchard::start_and_die_at(place, Some(point)));
        let (path, body) = story.tap(&orchard);
        orchard.try_tap(&path, &body);
        orchard.died();
        let used = "SELECT count(*) FROM interrupts WHERE started IS NOT NULL";
        assert_eq!(
            story.place.number(used),
            Some(i64::from(!goes_on)),
            "{point}"
        );
        let next = Orchard::start(&story.place);
        if goes_on {
            story.went_on(&next);
        } else {
            next.until_status(&story.task, PART, "continue");
            story.nothing_starts(&next, 2);
            // The tap of the page that never heard of it starts nothing either.
            next.tap(&path, &body);
            story.nothing_starts(&next, 2);
        }
        next.stop();
    }
}

/// Closing Orchard is no reason to forget it. Nothing starts while it closes, and the next one goes on.
#[test]
fn an_orchard_that_closes_in_between_leaves_it_to_the_next_one() {
    let hold = std::cell::RefCell::new(None);
    let (story, orchard) = Story::at_work(|place| {
        let (orchard, one) = Orchard::start_and_hold_at(place, "interrupt is due");
        hold.replace(Some(one));
        orchard
    });
    let hold = hold.take().unwrap();
    hold.on();
    let (path, body) = story.tap(&orchard);
    orchard.tap(&path, &body);
    hold.until_there();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            sleep(Duration::from_millis(500));
            hold.go_on();
        });
        assert!(orchard.stop_with("-TERM").success());
    });
    assert_eq!(story.runs(), 1);
    let orchard = Orchard::start(&story.place);
    story.went_on(&orchard);
    orchard.stop();
}

/// Something of the last run may still be at work until its end is proven.
#[test]
fn without_a_proven_end_nothing_starts_and_the_page_says_so() {
    let hold = std::cell::RefCell::new(None);
    let limits = format!("{LIMITS}|interrupt=8000");
    let (story, orchard) = Story::at_work(|place| {
        let (at, one) = Hold::at(place, "aside kept");
        hold.replace(Some(one));
        let program = own(env!("CARGO_BIN_EXE_orchard"));
        Orchard::start_with(
            &program,
            place,
            &[("ORCHARD_HOLD_AT", &at), ("ORCHARD_LIMITS", &limits)],
        )
    });
    let hold = hold.take().unwrap();
    hold.on();
    let (path, body) = story.tap(&orchard);
    let task = orchard.tap(&path, &body);
    assert_eq!(
        phase(&task, PART)["run"]["interrupted"],
        json!({ "goesOn": true })
    );
    hold.until_there();
    // Meanwhile the owner is asked for nothing.
    let mine = |orchard: &Orchard| {
        let inbox = orchard.get("/api/inbox");
        let items = inbox["items"].as_array().unwrap().clone();
        let id = &story.part(orchard)["id"];
        items.into_iter().find(|one| one["phaseId"] == *id).unwrap()
    };
    assert_eq!(mine(&orchard)["section"], "working", "{:#}", mine(&orchard));
    assert_eq!(
        story.until_over(&orchard),
        "It is not confirmed that it ended."
    );
    let says = "You interrupted it, and it did not go on. It is not confirmed that it ended.";
    assert_eq!(mine(&orchard)["detail"], says);
    assert_eq!(mine(&orchard)["section"], "needs_you");
    // It is over later, and that starts nothing any more.
    hold.go_on();
    until("it is over", || {
        story.part(&orchard)["run"]["closing"].is_null()
    });
    story.nothing_starts(&orchard, 1);
    orchard.stop();
    let orchard = Orchard::start(&story.place);
    story.nothing_starts(&orchard, 1);
    orchard.stop();
}

/// What the owner does.
type Does = fn(&Story, &Orchard);

/// Whatever the owner does between their tap and the end counts, and not the tap.
#[test]
fn whatever_the_owner_does_meanwhile_holds() {
    let does: [(&str, Does); 3] = [
        ("You stopped it.", |story, orchard| {
            let part = story.part(orchard);
            let stop = json!({ "generation": part["run"]["generation"] });
            orchard.tap(&format!("/api/phases/{}/stop", text(&part["id"])), &stop);
        }),
        ("The project was paused.", |story, orchard| {
            let path = format!("/api/projects/{}/pause", story.project);
            orchard.tap(&path, &json!({ "newest": 0 }));
        }),
        ("The task was dropped.", |story, orchard| {
            let task = orchard.task(&story.task);
            orchard.tap(&format!("/api/tasks/{}/drop", story.task), &dropping(&task));
        }),
    ];
    for (why, does) in does {
        eprintln!("{why}");
        let hold = std::cell::RefCell::new(None);
        let (story, orchard) = Story::at_work(|place| {
            let (orchard, one) = Orchard::start_and_hold_at(place, "interrupt is due");
            hold.replace(Some(one));
            orchard
        });
        let hold = hold.take().unwrap();
        hold.on();
        let (path, body) = story.tap(&orchard);
        orchard.tap(&path, &body);
        hold.until_there();
        does(&story, &orchard);
        hold.go_on();
        assert_eq!(story.until_over(&orchard), why);
        story.nothing_starts(&orchard, 1);
        orchard.stop();
    }
}

/// There is no room for the folder of the next run. It waits like any other one, and a stop ends that.
#[test]
fn a_full_disk_holds_it_back_without_losing_or_doubling_it() {
    for stops in [false, true] {
        let disk = std::cell::RefCell::new(None);
        let limits = format!("{LIMITS}|look for room=100");
        let (story, orchard) = Story::at_work(|place| {
            let file = place.path("disk");
            fs::write(&file, "200000 500000").unwrap();
            let program = own(env!("CARGO_BIN_EXE_orchard"));
            let set = [
                ("ORCHARD_DISK", file.to_str().unwrap()),
                ("ORCHARD_LIMITS", &*limits),
            ];
            let orchard = Orchard::start_with(&program, place, &set);
            disk.replace(Some(file));
            orchard
        });
        let disk = disk.take().unwrap();
        let free = |millions: u64| {
            let new = disk.with_extension("new");
            fs::write(&new, format!("{millions} 500000")).unwrap();
            fs::rename(new, &disk).unwrap();
        };
        free(5_000);
        let (path, body) = story.tap(&orchard);
        orchard.tap(&path, &body);
        orchard.until(&story.task, PART, |_| {
            let phases = &orchard.task(&story.task)["phases"];
            let mut phases = phases.as_array().unwrap().iter();
            phases.any(|one| one["noRoom"].is_string())
        });
        // Read after that: what the wait returns can be older.
        let part = story.part(&orchard);
        assert_eq!(part["run"]["generation"], 2);
        if stops {
            let stop = json!({ "generation": 2 });
            orchard.tap(&format!("/api/phases/{}/stop", text(&part["id"])), &stop);
            free(200_000);
            story.nothing_starts(&orchard, 2);
        } else {
            free(200_000);
            story.went_on(&orchard);
        }
        orchard.stop();
    }
}

/// The agent of a phase of the workflow is interrupted in its second step and still knows the first one.
#[test]
fn an_agent_with_several_steps_goes_on_in_the_one_it_was_at() {
    let place = Place::new();
    let first = WORKS.split_once("== run 2").unwrap().0;
    let first = first.replace(
        "hang",
        "call finish_phase {\"summary\": \"Seen\", \"gaps\": [], \"handled\": \"$ids\"}\nfinish",
    );
    place.script("reproduce", &first);
    place.script("fix", &WORKS.replacen("the bells", "the repair", 1));
    fs::write(place.scripts().join("signed-in"), "kim").unwrap();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task_with(&project, "Quiet hours", "engineering/fix-a-bug");
    orchard.start_phase(&task, "Reproduce");
    orchard.until_status(&task, "Reproduce", "result");
    orchard.accept(&task, "Reproduce", true);
    orchard.start_phase(&task, "Fix");
    orchard.until(&task, "Fix", |part| {
        part["status"] == "working" && orchard.log_text(part).contains("in the middle of it")
    });
    let (path, mut body) = note(&orchard.task(&task), "Fix", WORDS);
    body["interrupt"] = true.into();
    orchard.tap(&path, &body);
    let task = orchard.until_status(&task, "Fix", "result");
    let fix = phase(&task, "Fix");
    assert_eq!(
        (&fix["run"]["generation"], &fix["run"]["agent"]),
        (&json!(2), &json!(SAME))
    );
    let log = orchard.log_text(fix);
    let second = log.split_once("I remember").unwrap().1;
    for has in ["the bells", "the repair", WORDS] {
        assert!(second.contains(has), "{has}: {second}");
    }
    assert_eq!(place.number("SELECT count(*) FROM runs"), Some(3));
    orchard.stop();
}

/// Each run of these begins anew, unless the owner interrupted the one before.
#[test]
fn a_lead_and_a_thread_go_on_in_their_conversation_too() {
    let place = Place::new();
    place.script("lead", TALKS);
    place.script("thread", TALKS);
    fs::write(place.scripts().join("signed-in"), "kim").unwrap();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    orchard.add_lead(&project);
    let signed_in = orchard.signed_in(STAND_IN);
    let lead = format!("/api/projects/{project}/lead");
    let write = |text: &str, working: bool, newest: &Value| {
        json!({
            "text": text, "accountId": STAND_IN, "signedIn": signed_in,
            "generation": i64::from(working), "working": working, "newest": newest,
        })
    };
    orchard.tap(
        &format!("{lead}/messages"),
        &write("Make it quiet.", false, &json!(0)),
    );
    let begin = json!({ "text": "Why?", "accountId": STAND_IN, "signedIn": signed_in });
    let thread = orchard.tap("/api/threads", &begin);
    let thread = format!("/api/threads/{}", text(&thread["id"]));

    let mut heard = write(WORDS, true, &json!(1));
    heard["interrupt"] = true.into();
    let mut there = heard.clone();
    let log = |path: &str| orchard.get(&format!("{path}/log")).to_string();
    for path in [&lead, &thread] {
        until("it works", || log(path).contains("in the middle of it"));
    }
    there["newest"] = orchard.get(&thread)["newest"].clone();
    // Without words there is nothing to go on for.
    for (path, body) in [(&lead, &heard), (&thread, &there)] {
        let mut none = body.clone();
        none.as_object_mut().unwrap().remove("text");
        let (status, why) = orchard.refused(&format!("{path}/messages"), &none);
        assert_eq!(status, 400, "{why}");
        orchard.tap(&format!("{path}/messages"), body);
        let said = |one: &str| one.contains("The owner can read it now.");
        let deadline = Instant::now() + Duration::from_secs(20);
        while !said(&log(path)) {
            assert!(Instant::now() < deadline, "{}", log(path));
            sleep(Duration::from_millis(40));
        }
        let log = log(path);
        assert!(log.contains("I remember: run 1"), "{log}");
        assert!(log.contains("the bells"), "{log}");
        assert!(log.contains(WORDS), "{log}");
        assert!(log.contains("You interrupted it."), "{log}");
    }
    assert_eq!(place.number("SELECT count(*) FROM runs"), Some(4));
    // Nobody goes on with them now, so nothing of them is kept.
    let kept = place.data().join("private/conversations");
    until("the conversations are gone", || {
        fs::read_dir(&kept).into_iter().flatten().count() == 0
    });
    orchard.stop();
}

/// The page never heard that the tap arrived, and sends it once more. A refusal would tell it that nothing
/// happened, and then the same words would make a second initiative.
#[test]
fn a_tap_that_arrived_keeps_its_answer_although_the_lead_is_gone() {
    arrived_before_the_lead_was_gone(|_, _, mut write| {
        write["interrupt"] = true.into();
        write["newInitiative"] =
            json!({ "name": "Quiet nights", "goal": "Nobody wakes up.", "reachedWhen": "" });
        (String::new(), write)
    });
}

/// The same with words that waited already.
#[test]
fn words_that_waited_keep_their_answer_too_although_the_lead_is_gone() {
    arrived_before_the_lead_was_gone(|orchard, messages, write| {
        let waits = orchard.tap(messages, &write);
        let waits = waits.as_array().unwrap().last().unwrap();
        assert_eq!(waits["text"], WORDS);
        let with = json!({ "requestId": new_id(), "message": waits["n"].to_string(), "was": WORDS,
            "generation": 1 });
        ("/interrupt".into(), with)
    });
}

/// `tap` gets words to a Lead at work, and gives where they are sent to and what.
fn arrived_before_the_lead_was_gone(tap: impl FnOnce(&Orchard, &str, Value) -> (String, Value)) {
    let place = Place::new();
    place.script("lead", TALKS);
    fs::write(place.scripts().join("signed-in"), "kim").unwrap();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    orchard.add_lead(&project);
    let lead = format!("/api/projects/{project}/lead");
    let messages = format!("{lead}/messages");
    let mut write = json!({
        "text": "Make it quiet.", "accountId": STAND_IN, "signedIn": orchard.signed_in(STAND_IN),
        "generation": 0, "working": false, "newest": 0,
    });
    orchard.tap(&messages, &write);
    let log = || orchard.get(&format!("{lead}/log")).to_string();
    until("it works", || log().contains("in the middle of it"));
    for (field, value) in [
        ("requestId", new_id().into()),
        ("text", WORDS.into()),
        ("generation", 1.into()),
        ("working", true.into()),
        ("newest", 1.into()),
    ] {
        write[field] = value;
    }
    let (route, mut write) = tap(&orchard, &messages, write);
    let route = format!("{messages}{route}");
    let initiatives = i64::from(write["newInitiative"].is_object());
    orchard.tap(&route, &write);
    until("it said its answer", || {
        log().contains("The owner can read it now.")
            && place.number("SELECT count(*) FROM workers WHERE state='active'") == Some(0)
    });
    let was = json!({ "accountId": STAND_IN, "startsItself": true });
    orchard.tap(&lead, &json!({ "startsItself": false, "was": was }));

    let all = || {
        let tables = [
            "initiatives",
            "lead_messages",
            "interrupts",
            "runs",
            "commands",
        ];
        tables.map(|what| place.number(&format!("SELECT count(*) FROM {what}")))
    };
    let before = all();
    assert_eq!(before[0], Some(initiatives));
    assert_eq!(
        orchard.tap(&route, &write),
        orchard.get(&messages),
        "it arrived, and nothing about it changed"
    );
    assert_eq!(all(), before);
    // One that never arrived is told so, and does nothing.
    write["requestId"] = new_id().into();
    let (status, why) = orchard.refused(&route, &write);
    assert_eq!(status, 404, "{why}");
    assert_eq!(all(), before);
    orchard.stop();
}

/// It ends only when it is forced to. Until then nobody else is there.
#[test]
fn an_agent_that_does_not_listen_is_ended_first() {
    let (story, orchard) = Story::new(Orchard::start);
    story.place.script(
        "implement",
        &WORKS.replacen("say I am", "ignore-signals\nsay I am", 1),
    );
    orchard.start_phase(&story.task, PART);
    orchard.until(&story.task, PART, |part| {
        orchard.log_text(part).contains("in the middle of it")
    });
    let (path, body) = story.tap(&orchard);
    orchard.tap(&path, &body);
    let left = "SELECT count(*) FROM runs n JOIN workers w ON w.generation=1 WHERE n.generation=2
        AND w.stopped=0";
    until("the next one is there", || {
        assert_eq!(story.place.number(left), Some(0));
        story.runs() == 2
    });
    story.went_on(&orchard);
    orchard.stop();
}

/// Codex says of a command that ends with it that it failed. Nothing failed there but what failed before.
#[test]
fn a_command_that_ends_with_its_agent_did_not_fail() {
    let (story, orchard) = Story::new(Orchard::start);
    let ran = |name: &str, is: &str, code: Option<i32>, state: &str| {
        let ran = json!({ "type": format!("item.{is}"), "item": { "id": name, "exit_code": code,
            "type": "command_execution", "command": name, "aggregated_output": "", "status": state } });
        let file = story.place.path(&format!("{name}-{is}.jsonl"));
        fs::write(&file, format!("{ran}\n")).unwrap();
        format!("repeat codex {}\n", file.display())
    };
    // The end of the first command comes right away, and that of the other one with the end of its agent.
    let codex = [
        "ignore-signals\n",
        &ran("grep", "started", None, "in_progress"),
        &ran("grep", "completed", Some(1), "failed"),
        &ran("wait", "started", None, "in_progress"),
        "say I am in the middle of it.\nrun sleep 60\n",
        &ran("wait", "completed", Some(143), "failed"),
        "hang",
    ];
    let works = WORKS.replacen("say I am in the middle of it.\nhang", &codex.concat(), 1);
    story.place.script("implement", &works);
    orchard.start_phase(&story.task, PART);
    let part = orchard.until(&story.task, PART, |part| {
        orchard.log_text(part).contains("in the middle of it")
    });
    let part = phase(&part, PART);
    let (path, body) = story.tap(&orchard);
    orchard.tap(&path, &body);
    orchard.until_status(&story.task, PART, "result");
    let lines = orchard.log(part);
    let of = |id: &str| -> Vec<_> {
        let its = lines.as_array().unwrap().iter();
        let its = its.filter(|line| line["step"]["id"] == id);
        its.map(|line| {
            (
                text(&line["step"]["state"]).to_owned(),
                line["step"]["code"].as_i64(),
            )
        })
        .collect()
    };
    let running = || ("running".to_owned(), None);
    assert_eq!(of("grep"), [running(), ("failed".into(), Some(1))]);
    assert_eq!(of("wait"), [running(), running()], "nobody saw it fail");
    orchard.stop();
}

/// Its conversation is lost meanwhile. A new agent would be somebody whom the owner did not mean.
#[test]
fn no_new_agent_comes_instead() {
    let hold = std::cell::RefCell::new(None);
    let (story, orchard) = Story::at_work(|place| {
        let (orchard, one) = Orchard::start_and_hold_at(place, "interrupt is due");
        hold.replace(Some(one));
        orchard
    });
    let hold = hold.take().unwrap();
    hold.on();
    let (path, body) = story.tap(&orchard);
    orchard.tap(&path, &body);
    hold.until_there();
    fs::write(story.place.scripts().join("signed-in"), "robin").unwrap();
    hold.go_on();
    until("it is over", || {
        let run = story.part(&orchard)["run"].clone();
        run["generation"] == 1 && run["interrupted"]["goesOn"] == false
            || run["generation"] == 2 && run["ending"] == "failed"
    });
    let runs = story.runs();
    story.nothing_starts(&orchard, runs);
    let log = orchard.log_text(&story.part(&orchard));
    assert!(!log.contains("I remember"), "{log}");
    orchard.stop();
}

/// The proof comes only after the minute, when the page has said that nothing starts. What the store refuses
/// then is no new minute either.
#[test]
fn a_proof_that_comes_too_late_starts_nothing() {
    is_too_late("interrupt is looked at", 3);
}

/// Its end is proven in time, and something before the start takes the rest of the minute.
#[test]
fn a_start_that_comes_too_late_is_none() {
    // The run has to end within this, also on a busy computer. Otherwise nobody comes to the point.
    is_too_late("interrupt is due", 20);
}

fn is_too_late(point: &str, minute: u64) {
    let kept = std::cell::RefCell::new(None);
    let limits = format!("{LIMITS}|interrupt={}", minute * 1000);
    let (story, orchard) = Story::at_work(|place| {
        let (at, hold) = Hold::at(place, point);
        let fails = place.path("fail");
        let fail = format!("late interrupt={}", fails.display());
        kept.replace(Some((hold, fails)));
        let set = [
            ("ORCHARD_HOLD_AT", &*at),
            ("ORCHARD_FAIL_AT", &*fail),
            ("ORCHARD_LIMITS", &*limits),
        ];
        Orchard::start_with(&own(env!("CARGO_BIN_EXE_orchard")), place, &set)
    });
    let (hold, fails) = kept.take().unwrap();
    hold.on();
    let (path, body) = story.tap(&orchard);
    orchard.tap(&path, &body);
    hold.until_there();
    let ended = "SELECT count(*) FROM workers WHERE stopped=1";
    until("its end is proven", || story.place.number(ended) == Some(1));
    sleep(Duration::from_secs(minute + 1));
    // Whoever was about to start it is refused by the store itself, and never comes to the other one.
    let looks = point == "interrupt is looked at";
    if looks {
        fs::write(&fails, "").unwrap();
    }
    hold.go_on();
    until("the store refused once", || !fails.exists());
    assert_eq!(
        story.until_over(&orchard),
        "It is not confirmed that it ended."
    );
    story.nothing_starts(&orchard, 1);
    orchard.stop();
}

/// Its account ran out right before the tap, and its process has ended or not. Whoever goes on would run into
/// the same limit, on a plan of the owner.
#[test]
fn a_limit_that_it_ran_into_at_the_same_moment_counts() {
    // What Claude Code says of it before it says how it ended, as in the runner's `claude-usage-limit` sample.
    let named = [
        json!({ "type": "rate_limit_event", "rate_limit_info": { "status": "rejected", "resetsAt": 4_102_444_800_i64 } }),
        json!({ "type": "assistant", "error": "rate_limit", "message": { "content": [{ "type": "text", "text": "You've hit your session limit" }] } }),
    ];
    let named = named.map(|line| format!("{line}\n")).concat();
    for how in ["ended", "hangs", "only named"] {
        eprintln!("{how}");
        let ended = how == "ended";
        let hold = std::cell::RefCell::new(None);
        let (story, orchard) = Story::new(|place| {
            let (orchard, one) = Orchard::start_and_hold_at(place, "agent ended");
            hold.replace(Some(one));
            orchard
        });
        let hold = hold.take().unwrap();
        // The words of its tool are there, and the tool is not gone yet.
        let stays = "leave echo {\"kind\":\"limit\"}\nwait 1\nsay Its plan is used up.\nhang";
        let lines = story.place.path("limit.jsonl");
        fs::write(&lines, &named).unwrap();
        let only_named = format!(
            "repeat claude {}\nsay Its plan is used up.\nhang",
            lines.display()
        );
        let ends = match how {
            "ended" => "limit 3600",
            "hangs" => stays,
            _ => &only_named,
        };
        let works = WORKS.replacen("hang", ends, 1);
        story.place.script("implement", &works);
        if ended {
            hold.on();
        }
        orchard.start_phase(&story.task, PART);
        if ended {
            hold.until_there();
        } else {
            orchard.until(&story.task, PART, |part| {
                orchard.log_text(part).contains("Its plan is used up")
            });
        }
        let (path, body) = story.tap(&orchard);
        orchard.tap(&path, &body);
        if ended {
            hold.go_on();
        }
        assert_eq!(
            story.until_over(&orchard),
            "Its account has reached its limit."
        );
        story.nothing_starts(&orchard, 1);
        let detail = story.part(&orchard)["run"]["detail"].clone();
        assert!(
            text(&detail).starts_with("You interrupted it. "),
            "{detail}"
        );
        // It left something that it had not saved, and nobody can promise yet who gets that.
        let log = orchard.log_text(&story.part(&orchard));
        assert!(
            log.contains("Only the agent that this interrupt starts gets them"),
            "{log}"
        );
        assert!(!log.contains("and it goes on with them"), "{log}");
        orchard.stop();
    }
}

fn interrupt_without_a_place() -> (Story, Orchard, Hold, String) {
    let kept = std::cell::RefCell::new(None);
    let (story, orchard) = Story::at_work(|place| {
        let (at, hold) = Hold::at(place, "interrupt is due");
        kept.replace(Some(hold));
        let limits = format!("{LIMITS}|interrupt=6000");
        Orchard::start_with(
            &own(env!("CARGO_BIN_EXE_orchard")),
            place,
            &[("ORCHARD_HOLD_AT", &at), ("ORCHARD_LIMITS", &limits)],
        )
    });
    let limits = format!("/api/projects/{}/limits", story.project);
    orchard.tap(&limits, &json!({"field":"tasks","value":1}));
    let other = orchard.add_task(&story.project, "Other");
    let hold = kept.take().unwrap();
    hold.on();
    let (path, body) = story.tap(&orchard);
    orchard.tap(&path, &body);
    hold.until_there();
    orchard.start_phase(&other, PART);
    (story, orchard, hold, limits)
}

#[test]
fn a_proven_interrupt_waits_for_a_task_place() {
    let (story, orchard, hold, limits) = interrupt_without_a_place();
    hold.go_on();
    sleep(Duration::from_secs(7));
    let shown = story.part(&orchard);
    assert_eq!(
        shown["run"]["interrupted"]["goesOn"], true,
        "{}",
        shown["run"]["interrupted"]
    );
    assert_eq!(story.runs(), 2);
    let why = "1 task running. It goes on when a place is free.";
    assert_eq!(shown["run"]["interrupted"]["why"], why);
    assert_eq!(shown["run"]["interrupted"]["projectLimit"], true);
    let inbox = orchard.get("/api/inbox");
    let item = inbox["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["phaseId"] == shown["id"])
        .unwrap();
    assert_eq!(item["detail"], why);
    orchard.tap(&limits, &json!({"field":"tasks","value":2,"was":1}));
    let task = orchard.until_status(&story.task, PART, "result");
    assert_eq!(phase(&task, PART)["run"]["generation"], 2);
    assert_eq!(story.runs(), 3);
    orchard.stop();
}

#[test]
fn waiting_for_a_place_does_not_renew_an_interrupt() {
    let (story, orchard, hold, limits) = interrupt_without_a_place();
    story
        .place
        .sql("UPDATE interrupts SET at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-3597 seconds')");
    hold.go_on();
    // Nothing else changes in the project before this tap expires.
    assert_eq!(story.until_over(&orchard), "It waited too long.");
    orchard.tap(&limits, &json!({"field":"tasks","value":2,"was":1}));
    story.nothing_starts(&orchard, 2);
    orchard.resume(&story.task, PART);
    orchard.until_status(&story.task, PART, "result");
    assert_eq!(story.runs(), 3);
    orchard.stop();
}
