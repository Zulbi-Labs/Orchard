// Guards rights, tap, leaves, data, room: the whole way with the real program
// Runs with: slow data, rights, start
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! The seven steps of the MVP over real HTTP, with the real `orchard` program, real git, real
//! checks in their sandbox and real processes. Only the agents' thinking is a script.

mod program;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use program::*;
use serde_json::{Value, json};

/// Asks something routine, then something only the owner decides, proposes a result with a check
/// that fails, continues after it was sent back, and repairs it after the review.
const QUIET: &str = r#"
call get_brief {}
call take_messages {}
write quiet.txt At night nothing rings.
call request_help {"kind": "clarification", "goal": "Test it", "situation": "There is no folder for tests.", "ask": "Where do the new cases live?", "blocking": true, "safeDefault": "No cases yet."}
finish

== run 2
call take_messages {}
append quiet.txt The cases live beside it.
call save_progress {"note": "Placed the cases", "handled": "$ids"}
call request_help {"kind": "decision", "goal": "Know when night is", "situation": "People travel.", "ask": "Which time counts?", "subjectRevision": "publication-1", "designRef": {"artifactRef": "scope", "revision": "publication-1"}, "blocking": true, "options": [{"label": "Phone", "consequence": "It follows the traveler."}, {"label": "Home", "consequence": "It stays the same."}], "recommendation": "Phone", "safeDefault": "Nothing is muted."}
finish

== run 3
call take_messages {}
append quiet.txt The time of the phone counts.
append quiet.txt TODO say when the morning begins
call save_progress {"note": "Used the decision", "handled": "$ids"}
call attach_evidence {"claim": "Nothing rings at night", "method": "Read quiet.txt", "observed": "It says so"}
call finish_phase {"summary": "Quiet at night", "gaps": ["The morning"]}
finish

== run 4
call take_messages {}
append quiet.txt Seven is morning.
call finish_phase {"summary": "Quiet at night until seven", "gaps": [], "handled": "$ids"}
finish

== run 5
call take_messages {}
write quiet.txt From 22 to 7 of the phone's time nothing rings, except an alarm.
call finish_phase {"summary": "Alarms ring", "gaps": [], "handled": "$ids"}
finish
"#;

const ASKS: &str = r#"
call request_help {"kind": "clarification", "goal": "Test it", "situation": "One file.", "ask": "Where do the cases go?", "blocking": true, "safeDefault": "Wait."}
finish
"#;

const LOUD: &str = r#"
call get_brief {}
write loud.txt An alarm is loud.
# Long enough to be at work still when the other task has its answer, also on a busy computer.
wait 10
call save_progress {"note": "Louder"}
call finish_phase {"summary": "Louder alarms", "gaps": []}
finish
"#;

const LEAD: &str = r#"
call get_brief {}
call take_messages {}
write notes.md New cases live beside the code.
call answer_question {"requestId": "$id", "version": 1, "note": "Beside the code.", "basis": "Approved design, publication 1, Scope"}
call finish {"note": "Settled where cases live"}
finish

== run 2
call get_brief {}
call take_messages {}
call pass_up {"requestId": "$id", "version": 1, "note": "I recommend the phone's time.", "reworded": {"goal": "Know when night is", "situation": "People travel.", "ask": "Whose clock decides when it is night?", "safeDefault": "Nothing is muted.", "recommendation": "The phone's", "options": [{"label": "The phone's", "consequence": "Night follows the traveler."}, {"label": "The one at home", "consequence": "Night stays the same."}]}}
call finish {"note": "Passed one up"}
finish
"#;

const READ_ONLY: &str = r#"
call get_brief {}
call take_messages {}
write scribble.txt This belongs to nobody.
call save_progress {"note": "Read it"}
call attach_evidence {"claim": "I read it", "method": "Reading", "observed": "Words"}
call finish_phase {"summary": "I read it", "gaps": []}
finish
"#;

fn runs(phase: &Value) -> usize {
    phase["history"].as_array().unwrap().len() + usize::from(phase.get("run").is_some())
}

/// The one message of a kind that waits for the next run.
fn waits<'a>(phase: &'a Value, kind: &str) -> &'a str {
    let mut waiting = phase["waiting"].as_array().unwrap().iter();
    let message = waiting.find(|message| message["kind"] == kind);
    text(&message.unwrap_or_else(|| panic!("{:#}", phase["waiting"]))["text"])
}

fn states(phase: &Value) -> Vec<&str> {
    let checks = phase["checks"].as_array().unwrap().iter();
    checks.map(|check| text(&check["state"])).collect()
}

#[test]
#[cfg_attr(on_a_mac_too, doc = "The whole way, with real checks in its sandbox")]
fn a_task_goes_through_all_seven_steps_beside_another_one() {
    let place = Place::new();
    place.script("quiet-hours.implement", QUIET);
    place.script("louder-alarms.implement", LOUD);
    place.script("lead", LEAD);
    place.script("verify", READ_ONLY);
    let with_a_word = READ_ONLY.replace(
        "\"gaps\": []",
        "\"gaps\": [\"Alarms\"], \"review\": \"findings\"",
    );
    place.script("review", &with_a_word);
    let owners = place.untouched_part();
    let base = place.git(&["rev-parse", "main"]);
    let orchard = Orchard::start(&place);

    // 1 and 2: a project, a Lead, and two tasks whose design is approved.
    let project = orchard.add_project(&place);
    orchard.add_lead(&project);
    let quiet = &orchard.add_task(&project, "Quiet hours");
    let loud = &orchard.add_task(&project, "Louder alarms");
    let task = orchard.task(quiet);
    assert_eq!(phase(&task, "Implement")["baseCommit"], *base);
    assert!(place.git(&["branch", "--list", "orchard/*"]).is_empty());

    // 3: Start, for both at the same time.
    orchard.start_phase(loud, "Implement");
    orchard.start_phase(quiet, "Implement");

    // 5: the Lead settles the routine question by itself. That starts no worker.
    let task = orchard.until_status(quiet, "Implement", "continue");
    assert_eq!(phase(&orchard.task(loud), "Implement")["status"], "working");
    let request = &task["requests"][0];
    assert_eq!(request["answer"]["kind"], "interpretation");
    assert_eq!(request["answer"]["by"], "Lead");
    assert_eq!(request["answer"]["label"], "Beside the code.");
    assert!(request["answer"].get("note").is_none(), "{request}");
    let inbox = orchard.get("/api/inbox");
    let mut items = inbox["items"].as_array().unwrap().iter();
    let settled = items.find(|item| item["kind"] == "lead_answered").unwrap();
    assert_eq!(settled["detail"], "Beside the code.");
    let implement = phase(&task, "Implement");
    assert_eq!(runs(implement), 1);
    assert_eq!(implement["run"]["ending"], "asked");
    assert_eq!(
        waits(implement, "interpretation"),
        "Where do the new cases live?\n\nBeside the code.\n\n\
         Based on: Approved design, publication 1, Scope"
    );
    // The brief had the design, its cases, and how to use Orchard.
    let log = orchard.log_text(implement);
    assert!(log.contains("Between 22 and 7 nothing rings."), "{log}");
    assert!(
        log.contains("publication\\\": 1") || log.contains("\"publication\": 1"),
        "{log}"
    );
    // It also said what runs in the sandbox, which was tried before the worker started.
    assert!(log.contains("node v"), "{log}");
    assert!(log.contains("cargo: not found"), "{log}");

    // 6: Continue. The next question is a decision, so the Lead can only pass it up.
    orchard.resume(quiet, "Implement");
    let task = orchard.until(quiet, "Implement", |phase| {
        phase["status"] == "asks" && phase["run"]["generation"] == 2
    });
    let _ = task;
    let task = wait_for_owner(&orchard, quiet);
    let question = open_question(&task);
    assert_eq!(question["kind"], "decision");
    assert_eq!(question["ask"], "Whose clock decides when it is night?");
    assert_eq!(question["leadNote"], "I recommend the phone's time.");
    assert_eq!(question["wordings"], 2);
    assert_eq!(question["original"]["ask"], "Which time counts?");

    // The owner answers. That starts nothing either.
    let (path, body) = answer(&task, question);
    let mut outdated = body.clone();
    outdated["version"] = 1.into();
    assert_eq!(orchard.refused(&path, &outdated).0, 409);
    orchard.tap(&path, &body);
    let task = orchard.until_status(quiet, "Implement", "continue");
    let implement = phase(&task, "Implement");
    assert_eq!(runs(implement), 2);
    assert!(waits(implement, "decision").contains("The phone's"));

    // 4 and 7: a result with a failing check, which the owner sends back with a note.
    orchard.resume(quiet, "Implement");
    orchard.until_status(quiet, "Implement", "result");
    let task = orchard.until_checked(quiet, "Implement");
    let implement = phase(&task, "Implement");
    assert_eq!(
        states(implement),
        ["fail", "pass"],
        "{:#}",
        implement["checks"]
    );
    assert!(text(&implement["checks"][0]["output"]).contains("TODO say when"));
    assert_eq!(implement["evidence"][0]["current"], true);
    let (path, body) = decide(&task, "Implement", "accept");
    let (status, why) = orchard.refused(&path, &body);
    assert!(
        status == 422 && why.contains("Not every check"),
        "{status} {why}"
    );
    let (_, mut back) = decide(&task, "Implement", "send_back");
    back["note"] = "When is it morning?".into();
    orchard.tap(&path, &back);
    let task = orchard.until_status(quiet, "Implement", "continue");
    let waiting = phase(&task, "Implement")["waiting"].to_string();
    assert!(waiting.contains("When is it morning?") && waiting.contains("No TODO: fail"));

    // The check still fails, and the owner accepts that on purpose.
    orchard.resume(quiet, "Implement");
    orchard.until_status(quiet, "Implement", "result");
    orchard.until_checked(quiet, "Implement");
    let task = orchard.accept(quiet, "Implement", true);
    let implement = phase(&task, "Implement");
    assert_eq!(implement["status"], "done");
    assert_eq!(implement["evidence"][0]["current"], false);
    let then = implement["result"]["decision"]["checks"].as_array();
    let then = then.unwrap().iter();
    let then: Vec<_> = then.map(|one| (&one["name"], &one["state"])).collect();
    let mut now = implement["checks"].as_array().unwrap().clone();
    now.sort_by_key(|check| text(&check["name"]).to_owned());
    let now: Vec<_> = now
        .iter()
        .map(|one| (&one["name"], &one["state"]))
        .collect();
    assert_eq!(then, now, "the decision keeps them");
    assert!(then.iter().any(|(_, state)| *state == "fail"));
    let branch = text(&implement["branch"]).to_owned();
    let accepted = text(&implement["result"]["commit"]).to_owned();
    assert_eq!(place.git(&["rev-parse", &branch]), accepted);
    assert_eq!(place.git(&["merge-base", &branch, "main"]), base);

    // The other task was never in the way, and has only its own files.
    orchard.until_status(loud, "Implement", "result");
    orchard.until_checked(loud, "Implement");
    let other = orchard.accept(loud, "Implement", false);
    let other = text(&phase(&other, "Implement")["branch"]).to_owned();
    let files = place.git(&["diff", "--name-only", "main", &other]);
    assert_eq!(files, "loud.txt");

    // The read-only phases start from the accepted commit and save no files.
    orchard.start_phase(quiet, "Verify");
    orchard.until_status(quiet, "Verify", "result");
    // What it changed anyway is set aside as soon as its process is gone.
    let task = orchard.until(quiet, "Verify", |phase| {
        phase["run"]["setAside"]["files"] == 1
    });
    let verify = phase(&task, "Verify");
    assert_eq!(verify["result"]["commit"], *accepted);
    orchard.until_checked(quiet, "Verify");
    let aside = text(&verify["run"]["setAside"]["ref"]);
    let path = format!("/api/phases/{}/changes?of={aside}", text(&verify["id"]));
    assert_eq!(orchard.get(&path)["files"][0]["path"], "scribble.txt");
    orchard.accept(quiet, "Verify", true);
    let task = orchard.task(quiet);
    assert_eq!(phase(&task, "Review")["baseCommit"], *accepted);
    orchard.start_phase(quiet, "Review");
    let task = orchard.until_status(quiet, "Review", "result");
    // A note after a result makes it outdated, because the result does not know about it.
    let review = phase(&task, "Review");
    let (path, note) = note(&task, "Review", "Look at alarms.");
    assert_eq!(note["outdates"], review["result"]["id"]);
    let after = orchard.tap(&path, &note);
    assert_eq!(phase(&after, "Review")["status"], "continue");
    let (path, body) = decide(&task, "Review", "accept");
    assert_eq!(orchard.refused(&path, &body).0, 409);

    // The review found something, so the owner takes the first result back.
    let task = orchard.task(quiet);
    let implement = phase(&task, "Implement");
    let path = format!("/api/phases/{}/reopen", text(&implement["id"]));
    let saves = ["Verify", "Review"].map(|name| {
        let phase = phase(&task, name);
        json!({ "phaseId": phase["id"], "number": phase["save"]["number"] })
    });
    let mut reopen = json!({
        "resultId": implement["result"]["id"], "publication": 1, "undoes": [], "closes": [],
        "saves": saves, "note": "An alarm has to ring.",
    });
    assert_eq!(orchard.refused(&path, &reopen).0, 409);
    reopen["undoes"] = json!([phase(&task, "Verify")["result"]["id"]]);
    let task = orchard.tap(&path, &reopen);
    assert_eq!(phase(&task, "Verify")["status"], "blocked");
    assert_eq!(phase(&task, "Review")["status"], "blocked");
    orchard.resume(quiet, "Implement");
    orchard.until_status(quiet, "Implement", "result");
    let task = orchard.until_checked(quiet, "Implement");
    assert_eq!(states(phase(&task, "Implement")), ["pass", "pass"]);
    orchard.accept(quiet, "Implement", false);
    let again = place.git(&["rev-parse", &branch]);
    assert_ne!(again, accepted);
    let text_now = place.git(&["show", &format!("{branch}:quiet.txt")]);
    assert_eq!(
        text_now,
        "From 22 to 7 of the phone's time nothing rings, except an alarm."
    );

    // Later phases start over from the new commit.
    for name in ["Verify", "Review"] {
        orchard.resume(quiet, name);
        orchard.until_status(quiet, name, "result");
        let task = orchard.until_checked(quiet, name);
        assert_eq!(phase(&task, name)["result"]["commit"], *again);
        orchard.accept(quiet, name, false);
    }
    let summary = orchard.task(quiet);
    let done = summary["phases"].as_array().unwrap();
    assert!(done.iter().all(|phase| phase["status"] == "done"));
    let messages = orchard.log_text(phase(&summary, "Implement"));
    assert!(
        !messages.contains("Nothing was"),
        "a tool refused: {messages}"
    );

    // Nothing is left behind, and the owner's repository has only the new branches.
    let own = [orchard.id()];
    // A run is tidied up after its result was accepted. That takes many short git commands, so
    // what runs says nothing while its folders are there. They are looked at first.
    let left = || {
        let folders = ["work", "scratch", "readable", "private/runs"].into_iter();
        let folders = folders.map(|folder| std::fs::read_dir(place.data().join(folder)).unwrap());
        let files = folders.flatten().map(|entry| entry.unwrap().path());
        let mut left: Vec<_> = files.map(|path| path.display().to_string()).collect();
        left.extend(place.processes(&own));
        left
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let left = left();
        if left.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "{left:?}");
        sleep(Duration::from_millis(50));
    }
    assert!(orchard.stop().success());
    assert_eq!(left(), Vec::<String>::new());
    place.assert_untouched(&owners);
    let branches = place.git(&["branch", "--list", "--format=%(refname:short)", "orchard/*"]);
    let mut expected = [branch, other];
    expected.sort_unstable();
    assert_eq!(branches.lines().collect::<Vec<_>>(), expected);
}

fn wait_for_owner(orchard: &Orchard, task: &str) -> Value {
    loop {
        let task = orchard.until(task, "Implement", |phase| phase["status"] == "asks");
        if open_question(&task)["with"] == "owner" {
            return task;
        }
        sleep(Duration::from_millis(40));
    }
}

/// A visitor finds something to do at once, and nothing they can click leads nowhere.
#[test]
fn the_demo_is_full_of_work_and_all_of_it_can_be_finished() {
    let orchard = Orchard::demo();
    let began = Instant::now();
    // The link comes once everything stands where it is meant to, so the first page moves no more.
    let inbox = orchard.get("/api/inbox");
    let lines = inbox["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 11, "{lines:#?}");
    let project = orchard.get("/api/projects")[0].clone();
    let repo = PathBuf::from(text(&project["repo"]));
    assert_eq!(orchard.get("/api/session")["demo"], true);
    let about = std::fs::metadata(repo.parent().unwrap()).unwrap();
    assert_eq!(about.permissions().mode() & 0o777, 0o700);
    let accounts = orchard.get("/api/accounts");
    let names: Vec<_> = accounts
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["id"])
        .collect();
    assert_eq!(
        names,
        ["antigravity", "claude", "codex"],
        "nobody meets the word stand-in"
    );
    let mine = Place::new();
    let untouched = mine.untouched_part();
    let mine_too = json!({
        "name": "Mine", "repo": mine.repo(), "git": "/x/.git", "base": "main", "checks": [],
    });
    let (status, why) = orchard.refused("/api/projects", &mine_too);
    assert_eq!(status, 422, "{why}");
    assert!(why.contains("demo"), "{why}");
    let tasks = orchard.get(&format!("/api/projects/{}/tasks", text(&project["id"])));
    let ids: Vec<_> = (tasks.as_array().unwrap().iter())
        .map(|task| text(&task["id"]).to_owned())
        .collect();
    assert!(ids.len() >= 10);
    // Pages and pictures of the demo name its owner, and not whoever is signed in at this computer.
    let sent = demo_task(&orchard, "Send a reminder the evening before a class");
    assert_eq!(orchard.task(&sent)["leftOut"]["by"], "Robin Hale");
    // One works for minutes, so that there is something to watch. Nobody has to wait for it.
    let watched = demo_task(&orchard, "Members can move a booking to another day");
    let working = orchard.until_status(&watched, "Implement", "working");
    let working = phase(&working, "Implement");
    let stop = json!({ "generation": working["run"]["generation"] });
    orchard.tap(&format!("/api/phases/{}/stop", text(&working["id"])), &stop);
    // One waits until this one is merged.
    let mut sells = Some(demo_task(&orchard, "Sell day passes to guests"));
    loop {
        assert!(began.elapsed().as_secs() < 300, "{ids:?}");
        if let Some(task) = sells.take_if(|task| next_phase(&orchard.task(task)).is_none()) {
            send_and_merge(&orchard, &task);
        }
        let mut left = ids
            .iter()
            .filter_map(|id| Some((id, next_phase(&orchard.task(id))?)));
        let Some(first) = left.next() else {
            break;
        };
        let moved = std::iter::once(first).chain(left);
        if moved
            .filter(|(id, name)| move_on(&orchard, id, name))
            .count()
            == 0
        {
            sleep(Duration::from_millis(100));
        }
    }
    let branches = git(&repo, &["branch", "--list", "orchard/*"]);
    assert_eq!(branches.lines().count(), ids.len(), "{branches}");
    mine.assert_untouched(&untouched);
    assert!(orchard.stop().success());
    assert!(!repo.exists(), "it leaves nothing behind");
}

/// Opens its pull request at the demo's GitHub, waits for the checks there and merges it.
fn send_and_merge(orchard: &Orchard, task: &str) {
    let path = format!("/api/tasks/{task}/pull-request");
    let mut shown = orchard.get(&path);
    let mut send = json!({});
    for field in ["sends", "title", "text", "draft"] {
        send[field] = shown[field].take();
    }
    orchard.tap(&path, &send);
    let began = Instant::now();
    loop {
        assert!(began.elapsed().as_secs() < 60, "nobody can merge it");
        sleep(Duration::from_millis(200));
        let task = orchard.task(task);
        let mut all = task["artifacts"].as_array().unwrap().iter();
        let Some(pull) = all.find(|one| one["artifact"]["version"].is_string()) else {
            continue;
        };
        let at = format!("/api/artifacts/{}", text(&pull["artifact"]["id"]));
        orchard.tap(&format!("{at}/look"), &json!({}));
        let now = orchard.get(&at);
        let mut fields = now["fields"].as_array().unwrap().iter();
        if !fields.any(|one| one["name"] == "merge" && one["value"] == "ready") {
            continue;
        }
        let mut can = now["can"].as_array().unwrap().iter();
        let merge = can.find(|one| one["name"] == "merge").unwrap();
        let tap = json!({
            "action": "merge",
            "input": [{ "name": "method", "value": "squash" }, { "name": "base", "value": "main" }],
            "version": now["version"], "reading": now["reading"], "shown": merge["shown"],
        });
        assert_eq!(orchard.tap(&format!("{at}/act"), &tap)["state"], "did");
        return;
    }
}

/// A demo that was killed cannot remove its folder, so the next one does. It takes no other one: a
/// running demo holds its own, and a folder without the proof of a demo can be anybody's.
#[test]
fn a_new_demo_removes_only_the_folders_of_demos_that_are_gone() {
    use std::{os::unix::process::ExitStatusExt, process::Stdio};

    let place = Place::new();
    let temporary = place.path("temporary");
    fs::create_dir(&temporary).unwrap();
    // Both Hosts have their real demo folders, keys and locks before either fills the story.
    let start = || {
        let mut command = Command::new(own(env!("CARGO_BIN_EXE_orchard")));
        command
            .args(["serve", "--demo", "--port", "0", "--web", "/nowhere"])
            .env_clear()
            .env("HOME", std::env::home_dir().unwrap())
            .env("PATH", path())
            .env("TMPDIR", &temporary)
            .env("ORCHARD_LIMITS", LIMITS)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        command
    };
    let folder = |except: Option<&Path>| {
        let folders: Vec<_> = fs::read_dir(&temporary)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|one| Some(one.as_path()) != except && one.join("data").is_dir())
            .collect();
        assert_eq!(folders.len(), 1, "{folders:?}");
        let folder = &folders[0];
        assert!(folder.join("data/private/host.key").is_file());
        folder.clone()
    };
    struct Starting(std::process::Child);
    impl Drop for Starting {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let (at, held) = Hold::at(&place, "data opened");
    held.on();
    let mut running = Starting(start().env("ORCHARD_HOLD_AT", at).spawn().unwrap());
    held.until_there();
    let kept = folder(None);
    let lock = fs::File::open(kept.join("data/host.lock")).unwrap();
    assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
    drop(lock);
    let killed = start()
        .env("ORCHARD_DIE_AT", "data opened")
        .status()
        .unwrap();
    assert_eq!(killed.signal(), Some(9), "{killed}");
    let left = folder(Some(&kept));
    assert!(left.join("data").is_dir());
    // Everything of a demo, each time without one thing that proves it.
    let copy = |name: &str, without: &str| {
        let copy = temporary.join(name);
        let copied = Command::new("cp").arg("-a").args([&left, &copy]).status();
        assert!(copied.unwrap().success());
        match without {
            "" => {}
            "data/private/host.key" => fs::remove_file(copy.join(without)).unwrap(),
            folder => fs::remove_dir_all(copy.join(folder)).unwrap(),
        }
        copy
    };
    let others = [
        copy("mine", ""),
        copy("orchard-demo-prepared", ""),
        copy("orchard-demo-0A1B2C3D", ""),
        copy("orchard-demo-0a1b2c3", ""),
        copy("orchard-demo-00000001", "ridgeline-web"),
        copy("orchard-demo-00000002", "scripts"),
        // It only starts.
        copy("orchard-demo-00000003", "data/private/host.key"),
    ];

    let next = Orchard::demo_in(&temporary);
    let repo = next.get("/api/projects")[0]["repo"].clone();
    let current = Path::new(text(&repo)).parent().unwrap().to_owned();
    assert!(!left.exists());
    for folder in others.iter().chain([&kept, &current]) {
        assert!(folder.join("data").is_dir(), "{folder:?}");
    }
    assert!(next.stop().success());
    let stopped = Command::new("/bin/kill")
        .arg("-INT")
        .arg(running.0.id().to_string())
        .status()
        .unwrap();
    assert!(stopped.success());
    held.go_on();
    assert!(running.0.wait().unwrap().success());
    assert!(!kept.exists());
}

/// A pull request and a flag, with the real programs of both artifact types. Only GitHub is a stand-in.
#[test]
fn the_demo_has_things_outside_that_really_change() {
    let orchard = Orchard::demo();
    let began = Instant::now();
    let of = |title: &str, kind: &str| {
        let task = orchard.task(&demo_task(&orchard, title));
        let mut all = task["artifacts"].as_array().unwrap().iter();
        let one = all.find(|one| one["artifact"]["kindId"] == kind);
        let one = one.unwrap_or_else(|| panic!("{task:#}"));
        format!("/api/artifacts/{}", text(&one["artifact"]["id"]))
    };
    let field = |artifact: &Value, name: &str| {
        let mut fields = artifact["fields"].as_array().unwrap().iter();
        fields.find(|one| one["name"] == name).unwrap()["value"].clone()
    };
    let act = |at: &str, action: &str, input: Value, proposal: Option<&Value>| {
        let (artifact, kinds) = (orchard.get(at), orchard.get("/api/kinds"));
        let mut kinds = kinds["attached"].as_array().unwrap().iter();
        let kind = kinds.find(|kind| kind["id"] == artifact["kindId"]).unwrap();
        let tap = json!({
            "action": action, "input": input, "proposal": proposal,
            "version": artifact["version"], "reading": artifact["reading"], "shown": kind["shown"],
        });
        let done = orchard.tap(&format!("{at}/act"), &tap);
        assert_eq!(done["state"], "did", "{done}");
        orchard.get(at)
    };

    // The owner switches the flag on, and their rule takes the next step by itself.
    let flag = of("Show free places before signing in", "orchard/flag-file");
    assert_eq!(orchard.get(&flag)["links"][0]["access"]["change"], true);
    act(
        &flag,
        "switch",
        json!([{ "name": "state", "value": "on" }]),
        None,
    );
    loop {
        let artifact = orchard.get(&flag);
        if field(&artifact, "percent") == 25.0 {
            let mut actions = artifact["actions"].as_array().unwrap().iter();
            assert!(actions.any(|one| one["by"] == "rule" && one["state"] == "did"));
            break;
        }
        assert!(began.elapsed().as_secs() < 90, "{artifact}");
        sleep(Duration::from_millis(100));
    }
    let share =
        json!([{ "name": "variant", "value": "shown" }, { "name": "percent", "value": 40 }]);
    let after = act(&flag, "set_share", share, None);
    assert_eq!(field(&after, "percent"), 40.0, "{after}");
    let repo = orchard.get("/api/projects")[0]["repo"].clone();
    let file = Path::new(text(&repo)).with_file_name("flags/flags.json");
    let flags: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    let rule = flags["flags"]["free-places"]["targeting"].to_string();
    assert!(rule.contains(r#"["shown",40]"#), "{rule}");

    // The Lead left an answer as a draft. Sent, it settles the only open conversation, and the
    // approval comes with it.
    let title = "Send a reminder the evening before a class";
    let pull = of(title, "orchard/pull-request");
    let task = demo_task(&orchard, title);
    let conversation = || {
        let task = orchard.task(&task);
        let mut links = task["artifacts"].as_array().unwrap().iter();
        let link = links
            .find(|link| link["artifact"]["id"] == task["pullRequest"]["artifactId"])
            .unwrap();
        let mut threads = link["conversations"].as_array().unwrap().iter();
        threads.find(|thread| thread["id"] == "T1").unwrap().clone()
    };
    let draft = loop {
        let artifact = orchard.get(&pull);
        let mut actions = artifact["actions"].as_array().unwrap().iter();
        if let Some(draft) = actions.find(|one| one["state"] == "asks") {
            break draft.clone();
        }
        assert!(began.elapsed().as_secs() < 90, "{artifact}");
        sleep(Duration::from_millis(100));
    };
    let before = conversation();
    assert_eq!(before["resolved"], false);
    assert_eq!(before["comments"].as_array().unwrap().len(), 1);
    let after = act(&pull, "answer", draft["input"].clone(), Some(&draft["id"]));
    assert_eq!(field(&after, "open_conversations"), 0, "{after}");
    assert_eq!(field(&after, "review"), "approved", "{after}");
    let replied = conversation();
    assert_eq!(replied["resolved"], true);
    assert_eq!(
        replied["comments"][1]["replyTo"],
        before["comments"][0]["id"]
    );
    assert_eq!(replied["comments"][1]["ours"], true);
    assert!(orchard.stop().success());
}

/// Runs share its open files, and the usual limit is low. A tool that it asks tells which limit it got.
#[test]
#[cfg_attr(on_a_mac_too, doc = "Its limits are others")]
fn orchard_may_open_more_files_where_the_system_allows_it() {
    let program = own(env!("CARGO_BIN_EXE_orchard"));
    for (limits, then) in [
        ("ulimit -S -n 256", "8192"),
        ("ulimit -S -n 256 && ulimit -H -n 300", "300"),
        ("ulimit -S -n 9000", "9000"),
    ] {
        let place = Place::lasting();
        let script = |path: &Path, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            write_program(path, &format!("#!/bin/sh\n{text}\n"));
        };
        let (starter, told) = (place.path("starter"), place.path("told"));
        let start = format!("{limits} && exec '{}' \"$@\"", program.display());
        script(&starter, &start);
        let tells = format!("ulimit -S -n >> '{}'", told.display());
        script(&place.path("tools/claude"), &tells);
        let orchard = Orchard::start_build(&starter, &place, None);
        let began = Instant::now();
        let said = loop {
            orchard.get("/api/accounts");
            let said = fs::read_to_string(&told).unwrap_or_default();
            if said.ends_with('\n') {
                break said;
            }
            assert!(
                began.elapsed().as_secs() < 30,
                "no tool was asked: {limits}"
            );
            sleep(Duration::from_millis(50));
        };
        assert_eq!(said.lines().next(), Some(then), "{limits}");
        assert!(orchard.stop().success());
    }
}

/// An update is a new build beside the old one. Nothing of the folder where it was built counts then.
#[test]
fn a_build_that_moved_works_with_the_packs_and_the_extension_beside_it() {
    let place = Place::new();
    let moved = place.path("moved");
    let program = moved.join("target/debug/orchard");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    written_program::copy_program(&own(env!("CARGO_BIN_EXE_orchard")), &program);
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for part in ["packs", "extensions"] {
        let mut copy = Command::new("cp");
        let copied = copy.arg("-R").arg(built.join(part)).arg(&moved).status();
        assert!(copied.unwrap().success());
    }
    let pack = moved.join("packs/engineering/pack.json");
    let mut words: Value = serde_json::from_slice(&fs::read(&pack).unwrap()).unwrap();
    words["description"] = "The pack of the build that moved.".into();
    fs::write(&pack, words.to_string()).unwrap();
    let runs = moved.join("extensions/run-checks/main.mjs");
    let itself = fs::read_to_string(&runs).unwrap();
    let says = "const plain = (output) => ";
    assert!(itself.contains(says));
    let marked = format!("{says}\"By the one that moved. \" + ");
    fs::write(&runs, itself.replace(says, &marked)).unwrap();

    place.script("implement", "call get_brief {}\nwrite quiet.txt Quiet.\ncall finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n");
    let orchard = Orchard::start_build(&program, &place, None);
    let packs = orchard.get("/api/packs").to_string();
    assert!(
        packs.contains("The pack of the build that moved."),
        "{packs}"
    );
    let task = orchard.add_task(&orchard.add_project(&place), "Quiet hours");
    orchard.start_phase(&task, "Implement");
    let done = orchard.until_checked(&task, "Implement");
    let done = phase(&done, "Implement");
    assert_eq!(done["status"], "result");
    let said = text(&done["checks"][0]["output"]);
    assert!(said.starts_with("By the one that moved."), "{said}");
    assert!(orchard.stop().success());
}

/// The commands of some tools may write to temporary folders, so a worker could leave something in
/// Orchard's own folder there.
#[test]
#[cfg_attr(on_a_mac_too, doc = "Its temporary folders lie elsewhere")]
fn no_tool_ever_runs_while_the_data_is_in_a_temporary_folder() {
    let shared = tempfile::tempdir_in("/tmp").unwrap();
    for (place, may) in [
        (Place::new(), false),
        (Place::at(shared), false),
        (Place::lasting(), true),
    ] {
        let _says = made_up_codex(&place);
        let orchard = Orchard::start(&place);
        let began = Instant::now();
        let account = loop {
            let accounts = orchard.get("/api/accounts");
            let mut accounts = accounts.as_array().unwrap().iter();
            let account = accounts.find(|a| a["id"] == "codex").unwrap().clone();
            if account["asking"] != true {
                break account;
            }
            assert!(began.elapsed().as_secs() < 60, "{account}");
            sleep(Duration::from_millis(100));
        };
        assert_eq!(account["available"], may, "{account}");
        let why = account["why"].as_str().unwrap_or_default();
        assert_eq!(why.contains("temporary folder"), !may, "{why}");
        assert!(orchard.stop().success());
        assert_eq!(place.path("tools/ran").exists(), may);
    }
}

/// The owner can sign in with a key at any time, which costs money. So whatever starts a worker
/// asks the tool again if its good answer is not from a moment ago.
#[test]
fn nothing_starts_on_an_old_answer_of_a_tool() {
    let place = Place::lasting();
    let says = made_up_codex(&place);
    place.script(
        "implement",
        r#"
call request_help {"kind": "clarification", "goal": "Test it", "situation": "One file.", "ask": "Where do the cases go?", "blocking": true, "safeDefault": "Wait."}
finish
"#,
    );
    let orchard = Orchard::start_with_old_answers(&place);
    let switch = || {
        says("echo Logged in using ChatGPT");
        let answer = orchard.tap("/api/accounts/codex/ask", &json!({}));
        assert_eq!(answer["account"]["available"], true, "{answer}");
        says("echo Logged in using an API key");
    };
    let refused = |(path, mut body): (String, Value)| {
        switch();
        orchard.choose(&mut body, "codex");
        let (status, said) = orchard.refused(&path, &body);
        assert_eq!(status, 422, "{path}: {said}");
        assert_eq!(said, "Codex is not signed in with ChatGPT.", "{path}");
    };
    let project = orchard.add_project(&place);
    let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
    orchard.tap("/api/accounts/codex/budget", &budget);
    let lead = json!({ "accountId": "codex", "startsItself": true });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    let task = orchard.add_task(&project, "Quiet hours");
    refused(start(&orchard.task(&task), "Implement"));

    // A Lead that wakes up by itself. The question goes to the owner instead.
    switch();
    orchard.start_phase(&task, "Implement");
    let began = Instant::now();
    let question = loop {
        let now = orchard.task(&task);
        if now["requests"][0]["with"] == "owner" {
            break now["requests"][0].clone();
        }
        assert!(began.elapsed().as_secs() < 60, "{:#}", now["requests"]);
        sleep(Duration::from_millis(100));
    };
    let lead = || orchard.get("/api/projects")[0]["lead"].clone();
    assert_eq!(lead()["run"], Value::Null);

    let ask = json!({
        "version": question["version"], "generation": 0, "working": false, "waiting": [],
    });
    let id = text(&question["id"]);
    refused((format!("/api/requests/{id}/ask-lead"), ask));
    let write = json!({
        "text": "Where are we?", "generation": 0, "working": false, "newest": 0,
    });
    refused((format!("/api/projects/{project}/lead/messages"), write));
    assert_eq!(lead()["run"], Value::Null);

    let (path, mut body) = answer(&orchard.task(&task), &question);
    body.as_object_mut().unwrap().remove("responseId");
    body["note"] = "Beside the code.".into();
    orchard.tap(&path, &body);
    orchard.until_status(&task, "Implement", "continue");
    refused(resume(&orchard.task(&task), "Implement"));
    assert_eq!(
        phase(&orchard.task(&task), "Implement")["run"]["generation"],
        1
    );
    assert!(orchard.stop().success());
}

#[test]
fn the_lead_keeps_the_question_until_it_can_read_the_model_list() {
    let place = Place::lasting();
    let readable = readable_models(&place);
    readable(true);
    place.script("implement", ASKS);
    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
    host.tap("/api/accounts/codex/budget", &budget);
    let ask = || host.tap("/api/accounts/codex/ask", &json!({}));
    ask();
    let lead = || host.get("/api/projects")[0]["lead"].clone();
    let choice = json!({"accountId":"codex","startsItself":true,"asks":{"model":"six"}});
    host.tap(&format!("/api/projects/{project}/lead"), &choice);
    readable(false);
    ask();
    let task = host.add_task(&project, "Quiet hours");
    host.start_phase(&task, "Implement");
    let since = Instant::now();
    loop {
        let now = lead();
        assert!(now["run"].is_null(), "{now}");
        if now["detail"]
            .as_str()
            .is_some_and(|s| s.contains("cannot read the models of Codex"))
        {
            break;
        }
        assert!(since.elapsed().as_secs() < 30, "{now}");
        sleep(Duration::from_millis(50));
    }
    assert_eq!(open_question(&host.task(&task))["with"], "lead");
    readable(true);
    ask();
    let since = Instant::now();
    loop {
        let now = lead();
        if now["run"]["asks"]["model"] == "six" {
            assert!(
                now["detail"]
                    .as_str()
                    .is_none_or(|s| !s.contains("cannot read")),
                "{now}"
            );
            break;
        }
        assert!(since.elapsed().as_secs() < 30, "{now}");
        sleep(Duration::from_millis(50));
    }
}

/// The Lead asks its tool for what the owner chose, also when a question starts it.
#[test]
fn the_owner_chooses_the_model_of_the_lead() {
    let place = Place::lasting();
    let says = made_up_codex(&place);
    says(
        "echo $1 >> \"$(dirname \"$0\")/calls\"
        case $1 in debug) cat \"$(dirname \"$0\")/models\";; *) echo Logged in using ChatGPT;; esac",
    );
    let calls = || std::fs::read_to_string(place.path("tools/calls")).unwrap();
    let offers = |name: &str| {
        let list = json!({ "models": [{ "slug": name, "visibility": "list",
            "supported_reasoning_levels": [{ "effort": "low" }] }] });
        std::fs::write(place.path("tools/models"), list.to_string()).unwrap();
    };
    offers("six");
    place.script("implement", ASKS);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
    orchard.tap("/api/accounts/codex/budget", &budget);
    let path = format!("/api/projects/{project}/lead");
    let by_itself =
        |asks: Value| json!({ "accountId": "codex", "startsItself": true, "asks": asks });
    // Before the tool said anything, nobody knows its list, and then any name is taken.
    orchard.tap("/api/accounts/codex/ask", &json!({}));
    // Nobody looks on when a question starts it, so a name has to be one of the list.
    let (status, why) = orchard.refused(&path, &by_itself(json!({ "model": "seven" })));
    assert_eq!(status, 422);
    assert!(
        why.starts_with("Codex does not list the model seven."),
        "{why}"
    );
    let asks = json!({ "model": "six", "effort": "low" });
    let shown = orchard.tap(&path, &by_itself(asks.clone()));
    assert_eq!(shown["lead"]["asks"], asks);

    // The tool has another list by the time that a worker asks, and the owner looked at it since.
    offers("five");
    orchard.tap("/api/accounts/codex/ask", &json!({}));
    let lead = || orchard.get("/api/projects")[0]["lead"].clone();
    let asks_the_owner = |title: &str| {
        let task = orchard.add_task(&project, title);
        orchard.start_phase(&task, "Implement");
        let began = Instant::now();
        let question = loop {
            let now = orchard.task(&task);
            if now["requests"][0]["with"] == "owner" {
                break now["requests"][0].clone();
            }
            assert!(began.elapsed().as_secs() < 60, "{:#}", now["requests"]);
            sleep(Duration::from_millis(100));
        };
        let because =
            "The Lead's tool does not list the model or the effort that you chose for it.";
        assert_eq!(question["ownerBecause"], because);
        assert_eq!(lead()["run"], Value::Null);
    };
    let before = calls();
    asks_the_owner("Quiet hours");
    let new_calls = calls()[before.len()..].to_owned();
    assert_eq!(new_calls.matches("debug").count(), 1, "{new_calls}");
    // The next question is no reason to ask the tool again, not even who is signed in.
    let before = calls();
    asks_the_owner("Loud hours");
    assert_eq!(calls(), before);

    // Whoever changes it says what was on screen, also of this.
    let mut new = by_itself(json!({ "model": "five" }));
    new["was"] = json!({ "accountId": "codex", "startsItself": true });
    assert_eq!(orchard.refused(&path, &new).0, 409);
    new["was"]["asks"] = asks;
    assert_eq!(orchard.tap(&path, &new)["lead"]["asks"], new["asks"]);
    let write = json!({
        "accountId": "codex", "signedIn": orchard.signed_in("codex"), "text": "Where are we?",
        "generation": 0, "working": false, "newest": 0,
    });
    orchard.tap(&format!("/api/projects/{project}/lead/messages"), &write);
    assert_eq!(lead()["run"]["asks"], new["asks"]);
}

/// Two people can have the same tool on one computer. The page shows the account of one of them, and
/// the Host hears of the other only when it asks the tool for this very tap.
#[test]
fn a_tap_starts_nothing_for_somebody_the_page_did_not_know() {
    let place = Place::lasting();
    let says = made_up(&place, "claude");
    let is = |who: &str| {
        says(&format!(
            "echo '{{\"loggedIn\": true, \"authMethod\": \"claude.ai\", \
             \"email\": \"{who}@example.invalid\", \"orgId\": \"7\"}}'"
        ));
    };
    place.script("implement", ASKS);
    is("anna");
    let orchard = Orchard::start_with_old_answers(&place);
    let project = orchard.add_project(&place);
    let lead = json!({ "accountId": "claude", "startsItself": false });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    let runs = || place.rows("SELECT phase FROM runs").len();
    let only_for_the_one_shown = |path: &str, mut body: Value| {
        is("anna");
        let shown = orchard.tap("/api/accounts/claude/ask", &json!({}))["account"].clone();
        assert_eq!(shown["available"], true, "{shown}");
        orchard.choose(&mut body, "claude");
        is("ben");
        let before = runs();
        let (status, why) = orchard.refused(path, &body);
        let other = "Another person is signed in to this account now.";
        assert!(status == 409 && why.starts_with(other), "{path}: {why}");
        assert_eq!(runs(), before, "{path}");
        // A page from before this rule.
        let mut old = body.clone();
        old.as_object_mut().unwrap().remove("signedIn");
        let (_, why) = orchard.refused(path, &old);
        assert!(why.starts_with("This page does not know"), "{path}: {why}");
        // The owner read that, so this tap is for the other person.
        orchard.choose(&mut body, "claude");
        orchard.tap(path, &body);
        assert_ne!(runs(), before, "{path}");
    };
    let task = orchard.add_task(&project, "Quiet hours");
    let (path, body) = start(&orchard.task(&task), "Implement");
    only_for_the_one_shown(&path, body);
    // The made-up tool fails at once.
    orchard.until_status(&task, "Implement", "stopped");
    let (path, body) = resume(&orchard.task(&task), "Implement");
    only_for_the_one_shown(&path, body);

    let write = json!({
        "text": "Where are we?", "generation": 0, "working": false, "newest": 0,
    });
    only_for_the_one_shown(&format!("/api/projects/{project}/lead/messages"), write);
    let began = Instant::now();
    while orchard.get("/api/projects")[0]["lead"]["run"]["endedAt"].is_null() {
        assert!(began.elapsed().as_secs() < 60);
        sleep(Duration::from_millis(100));
    }
    let asks = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&asks, "Implement");
    let question = orchard.until_status(&asks, "Implement", "asks")["requests"][0].clone();
    let ask = json!({
        "version": question["version"], "generation": 1, "working": false, "waiting": [],
    });
    let path = format!("/api/requests/{}/ask-lead", text(&question["id"]));
    only_for_the_one_shown(&path, ask);
    assert!(orchard.stop().success());
}

/// Claude Code gets its brief in one piece. Without it, it worked without the design.
#[test]
fn no_tool_ends_a_phase_without_its_brief() {
    let place = Place::lasting();
    let says = made_up(&place, "claude");
    says(
        "case \"$*\" in *--mcp-config*) exec sleep 600 ;; esac\n\
         echo '{\"loggedIn\": true, \"authMethod\": \"claude.ai\", \"email\": \"a@example.invalid\"}'",
    );
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.tap("/api/accounts/claude/ask", &json!({}));
    let (path, mut body) = start(&orchard.task(&task), "Implement");
    orchard.choose(&mut body, "claude");
    orchard.tap(&path, &body);
    let view = orchard.until_status(&task, "Implement", "working");
    let done = json!({ "summary": "Done", "gaps": [] });
    ends_only_with_its_brief(&place, phase(&view, "Implement"), "finish_phase", &done);
    orchard.until_status(&task, "Implement", "result");
    assert!(orchard.stop().success());
}

/// Between the look at who is signed in and the start, the Host prepares the Lead's notes. Whoever
/// signs in meanwhile was never on the owner's screen.
#[test]
fn a_lead_never_starts_for_somebody_who_signs_in_during_the_tap() {
    let place = Place::lasting();
    let says = made_up(&place, "claude");
    let ran = place.path("ran");
    let is = |who: &str| {
        says(&format!(
            "echo \"$1\" >> '{}'\necho '{{\"loggedIn\": true, \"authMethod\": \"claude.ai\", \
             \"email\": \"{who}@example.invalid\", \"orgId\": \"7\"}}'",
            ran.display()
        ));
    };
    place.script("implement", ASKS);
    is("anna");
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "person compared");
    let project = orchard.add_project_with(&place, &json!([]));
    let lead = json!({ "accountId": "claude", "startsItself": false });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    let asks = || {
        let shown = orchard.tap("/api/accounts/claude/ask", &json!({}))["account"].clone();
        assert_eq!(shown["available"], true, "{shown}");
    };
    let never_starts = |path: &str, mut body: Value, generation: i64| {
        is("anna");
        asks();
        orchard.choose(&mut body, "claude");
        hold.on();
        std::thread::scope(|scope| {
            let tap = scope.spawn(|| orchard.tap(path, &body));
            hold.until_there();
            is("ben");
            asks();
            hold.go_on();
            tap.join().unwrap();
        });
        let began = Instant::now();
        let run = loop {
            let run = orchard.get("/api/projects")[0]["lead"]["run"].clone();
            if run["generation"] == generation && run["endedAt"].is_string() {
                break run;
            }
            assert!(began.elapsed().as_secs() < 30, "{run:#}");
            sleep(Duration::from_millis(50));
        };
        let why = "It could not start. Somebody else is signed in to Claude Code now.";
        assert_eq!(run["detail"], why, "{path}: {run:#}");
        let ran = std::fs::read_to_string(&ran).unwrap();
        assert!(ran.lines().all(|line| line == "auth"), "{path}: {ran}");
    };
    let write = json!({
        "text": "Where are we?", "generation": 0, "working": false, "newest": 0,
    });
    never_starts(&format!("/api/projects/{project}/lead/messages"), write, 1);
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    let question = orchard.until_status(&task, "Implement", "asks")["requests"][0].clone();
    let ask = json!({
        "version": question["version"], "generation": 1, "working": false, "waiting": [],
    });
    let path = format!("/api/requests/{}/ask-lead", text(&question["id"]));
    never_starts(&path, ask, 2);
}

/// Nothing starts, and the Lead goes on for whoever started it.
#[test]
fn a_question_reaches_a_lead_at_work_whoever_is_signed_in() {
    let place = Place::new();
    place.script("implement", ASKS);
    place.script("lead", "hang\n");
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let lead = json!({ "accountId": STAND_IN, "startsItself": false });
    orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
    let mut ask = json!({ "generation": 0, "working": false, "waiting": [] });
    orchard.choose(&mut ask, STAND_IN);
    for title in ["Quiet hours", "Alarms"] {
        let task = orchard.add_task(&project, title);
        orchard.start_phase(&task, "Implement");
        let question = orchard.until_status(&task, "Implement", "asks")["requests"][0].clone();
        ask["version"] = question["version"].clone();
        let path = format!("/api/requests/{}/ask-lead", text(&question["id"]));
        let shown = orchard.tap(&path, &ask);
        assert_eq!(shown["requests"][0]["with"], "lead", "{shown:#}");
        // For the second one the Lead is at work, and the page showed somebody else.
        ask["generation"] = 1.into();
        ask["working"] = true.into();
        ask["signedIn"] = "somebody else".into();
    }
    assert_eq!(
        orchard.get("/api/projects")[0]["lead"]["run"]["generation"],
        1
    );
}

/// A message that no run answered is only a word. Whatever happens around it, the Lead starts on
/// somebody's Claude plan only when the owner taps.
#[test]
fn a_message_that_is_left_over_never_starts_the_lead() {
    let place = Place::lasting();
    let says = made_up(&place, "claude");
    let is = |who: &str| {
        says(&format!(
            "echo '{{\"loggedIn\": true, \"authMethod\": \"claude.ai\", \
             \"email\": \"{who}@example.invalid\", \"orgId\": \"7\"}}'"
        ));
    };
    let finishes = r#"
call finish_phase {"summary": "Quiet at night", "gaps": []}
finish
"#;
    let signed_in = |orchard: &Orchard, who: &str| {
        is(who);
        let shown = orchard.tap("/api/accounts/claude/ask", &json!({}))["account"].clone();
        assert_eq!(shown["available"], true, "{shown}");
    };
    let orchard = Orchard::start(&place);
    signed_in(&orchard, "anna");
    let project = orchard.add_project(&place);
    let set_lead = format!("/api/projects/{project}/lead");
    let on = json!({ "accountId": "claude", "startsItself": false });
    orchard.tap(&set_lead, &on);
    let path = format!("/api/projects/{project}/lead/messages");
    let mut write = json!({
        "text": "Where are we?", "accountId": "claude",
        "signedIn": orchard.signed_in("claude"), "generation": 0, "working": false,
        "newest": 0,
    });
    orchard.tap(&path, &write);
    let run = |orchard: &Orchard| orchard.get("/api/projects")[0]["lead"]["run"].clone();
    let began = Instant::now();
    while !run(&orchard)["endedAt"].is_string() {
        assert!(began.elapsed().as_secs() < 60, "{:#}", run(&orchard));
        sleep(Duration::from_millis(100));
    }
    assert!(orchard.stop().success());
    // The made-up tool fails. This is the case in which a start would be the least surprising.
    place.sql(
        "UPDATE runs SET ending='finished'
        WHERE phase IN (SELECT id FROM phases WHERE task IS NULL)",
    );

    let orchard = Orchard::start(&place);
    let workers_come_and_go = |what: &str| {
        for (script, status) in [(ASKS, "asks"), (finishes, "result")] {
            place.script("implement", script);
            let task = orchard.add_task(&project, "Quiet hours");
            orchard.start_phase(&task, "Implement");
            orchard.until_status(&task, "Implement", status);
        }
        sleep(Duration::from_secs(1));
        assert_eq!(run(&orchard)["generation"], 1, "{what}");
        assert_eq!(orchard.get(&path)[0]["state"], "waits", "{what}");
    };
    workers_come_and_go("another Host");
    signed_in(&orchard, "ben");
    workers_come_and_go("somebody else");
    orchard.tap(&set_lead, &json!({ "startsItself": false, "was": on }));
    orchard.tap(&set_lead, &on);
    workers_come_and_go("a Lead that was set again");

    write.as_object_mut().unwrap().remove("text");
    orchard.choose(&mut write, "claude");
    write["generation"] = 1.into();
    write["newest"] = 1.into();
    orchard.tap(&path, &write);
    assert_eq!(run(&orchard)["generation"], 2);
}

/// The owner opens the Lead from a task. It gets the words that they read above theirs, and no others.
/// A refresh keeps the conversation for the owner, leaves it out for the next Lead, and starts nothing.
#[test]
fn the_lead_gets_what_the_page_showed_and_begins_anew_on_a_tap() {
    let place = Place::new();
    place.script("lead", "hang\n");
    place.script("implement", ASKS);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    orchard.add_lead(&project);
    let task = orchard.add_task(&project, "Quiet hours");
    let path = format!("/api/projects/{project}/lead/messages");
    let title = json!({ "kind": "task", "taskId": task, "says": "Task: Quiet hours" });
    let write = |says: &str, about: Value, generation: i64, newest: i64, mark: Option<i64>| {
        let mut body = json!({
            "text": says, "accountId": STAND_IN, "signedIn": STAND_IN, "generation": generation,
            "working": false, "newest": newest, "about": about,
        });
        if let Some(mark) = mark {
            body["mark"] = mark.into();
        }
        body
    };
    for (about, status) in [
        (
            json!({ "kind": "task", "taskId": task, "says": "Task: Loud" }),
            409,
        ),
        (
            json!({ "kind": "task", "taskId": task, "id": "x", "says": "Task: Quiet hours" }),
            409,
        ),
        (
            json!({ "kind": "result", "taskId": task, "id": "r", "says": "Result of Build: Quiet hours" }),
            409,
        ),
        (
            json!({ "kind": "task", "taskId": "t-none", "says": "Task: Quiet hours" }),
            404,
        ),
    ] {
        let refused = orchard.refused(&path, &write("Now?", about, 0, 0, None));
        assert_eq!(refused.0, status, "{refused:?}");
    }
    let mut silent = write("", title.clone(), 0, 0, None);
    silent.as_object_mut().unwrap().remove("text");
    assert_eq!(orchard.refused(&path, &silent).0, 400);
    let runs = || place.number("SELECT count(*) FROM runs").unwrap();
    assert_eq!(runs(), 0, "a tap that is refused starts nothing");

    let talk = orchard.tap(&path, &write("Now?", title.clone(), 0, 0, None));
    assert_eq!(talk[0]["about"], title);
    let lead = lead_at_work(&place);
    let read = call(&place, &lead, "take_messages", &json!({})).unwrap();
    assert_eq!(read["conversation"][0]["about"], title);
    let answer = json!({ "answers": 1, "text": "Yes." });
    call(&place, &lead, "reply_to_owner", &answer).unwrap();

    let refresh = format!("/api/projects/{project}/lead/refresh");
    let mut fresh = json!({ "generation": 1, "working": false, "newest": 2 });
    assert_eq!(orchard.refused(&refresh, &fresh).0, 409, "it is at work");
    fresh["working"] = true.into();
    let talk = orchard.tap(&refresh, &fresh);
    let line = &talk[1]["marks"][0];
    assert_eq!(
        (&line["what"], &line["ended"]),
        (&json!("refreshed"), &json!(1))
    );
    let shown = || orchard.get("/api/projects")[0]["lead"].clone();
    assert_eq!(shown()["status"], "stopped");
    let began = Instant::now();
    while shown()["isEnding"] == true {
        assert!(began.elapsed().as_secs() < 30, "{:#}", shown());
        sleep(Duration::from_millis(40));
    }
    sleep(Duration::from_millis(500));
    assert_eq!(runs(), 1, "nothing starts before the owner writes");

    let next = write("And now?", Value::Null, 1, 2, line["n"].as_i64());
    orchard.tap(&path, &next);
    let lead = lead_in_run(&place, 2);
    let read = call(&place, &lead, "take_messages", &json!({})).unwrap();
    let lines = read["conversation"].as_array().unwrap();
    assert_eq!((lines.len(), &lines[0]["text"]), (1, &json!("And now?")));
    assert_eq!(read["conversationLeftOut"], 2);
    assert_eq!(orchard.get(&path).as_array().unwrap().len(), 3);
}

/// Who wrote a pull request can steer what its reviewer says. No Lead reads that, also not as what the
/// owner asks about.
#[test]
fn the_lead_gets_no_words_from_the_review_of_a_stranger_with_a_message() {
    let place = Place::new();
    place.script("lead", "hang\n");
    place.script("quiet-hours.implement", ASKS);
    place.script(
        "alarms.implement",
        "call take_messages {}\nwrite bell.txt Ring.\n\
         call finish_phase {\"summary\": \"It rings.\", \"gaps\": [], \"handled\": \"$ids\"}\n\
         finish\n",
    );
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let [asks, ends] = ["Quiet hours", "Alarms"].map(|title| orchard.add_task(&project, title));
    for task in [&asks, &ends] {
        orchard.start_phase(task, "Implement");
    }
    let question = orchard.until_status(&asks, "Implement", "asks");
    let question = open_question(&question);
    let result = orchard.until_status(&ends, "Implement", "result");
    let result = phase(&result, "Implement")["result"].clone();
    orchard.add_lead(&project);
    until_there(
        &place,
        "SELECT 'free' WHERE NOT EXISTS (SELECT 1 FROM runs WHERE ended_at IS NULL OR aside_files IS NULL)",
    );
    orchard.stop();
    for (task, whose) in [(&asks, "others_copy"), (&ends, "own_copy")] {
        place.sql(&format!(
            "INSERT INTO reviews(space,task,host,scope,name,version,base,read_at,whose,copy)
            SELECT space,id,'github.com','tide/timer','12','c','b',0,'{whose}','sam/timer' FROM tasks
            WHERE id='{task}'"
        ));
        // A review has always checks of its own.
        place.sql(&format!(
            "INSERT INTO task_checks(space,task,checks) SELECT space,id,'[]' FROM tasks WHERE id='{task}'"
        ));
    }
    let orchard = Orchard::start(&place);
    let path = format!("/api/projects/{project}/lead/messages");
    let write = |about: &Value, newest: i64| {
        json!({
            "text": "And this?", "accountId": STAND_IN, "signedIn": STAND_IN, "newest": newest,
            "generation": newest.min(1), "working": newest > 0, "about": about,
        })
    };
    let says = format!("Question: {}", text(&question["ask"]));
    let asked = json!({ "kind": "question", "taskId": asks, "id": question["id"], "says": says });
    assert_eq!(orchard.refused(&path, &write(&asked, 0)).0, 409);
    let task = json!({ "kind": "task", "taskId": asks, "says": "Task: Quiet hours" });
    orchard.tap(&path, &write(&task, 0));
    lead_at_work(&place);
    let own = json!({
        "kind": "result", "taskId": ends, "id": result["id"], "says": "Result of Implement: Alarms",
    });
    let talk = orchard.tap(&path, &write(&own, 1));
    assert_eq!((&talk[0]["about"], &talk[1]["about"]), (&task, &own));
}

/// Antigravity asks its servers for tools before its model says anything. If it did not, the model
/// would go on for minutes and could save nothing.
#[test]
fn an_agent_that_starts_without_our_tools_ends_at_once() {
    let place = Place::lasting();
    let (tools, home) = (place.path("tools"), place.path("home"));
    std::fs::create_dir(&tools).unwrap();
    std::fs::create_dir(&home).unwrap();
    let agy = tools.join("agy");
    let script = r#"#!/bin/sh
case "$1" in
--version) echo 1.6.3 ;;
mcp) echo "No MCP servers configured." ;;
plugin) echo "[]" ;;
models) echo "Gemini" ;;
*)
    { env; ls; } > "$HOME/given"
    while [ "$1" != --log-file ]; do shift; done
    echo "E1223 13:09:27.030751  1 mcp.go:4] no tools for kim@example.com" > "$2"
    echo '{"event":"init","init":{"tools":["run_command"]}}'
    echo '{"event":"step_update","step_update":{"state":"DONE","step_type":"tool","tool_name":"run_command","tool_info":{"parameters":{"CommandLine":"ls -la"},"output":"Command exited with code 0."}}}'
    exec sleep 600 ;;
esac
"#;
    write_program(&agy, script);
    // The owner's own Antigravity may be set up in a way that no run may start with.
    let orchard = Orchard::start_as(&place, Some(("HOME", home.to_str().unwrap())));
    let began = Instant::now();
    loop {
        let accounts = orchard.get("/api/accounts");
        let mut accounts = accounts.as_array().unwrap().iter();
        let account = accounts.find(|a| a["id"] == "antigravity").unwrap();
        if account["available"] == true {
            break;
        }
        assert!(began.elapsed().as_secs() < 60, "{account}");
        sleep(Duration::from_millis(100));
    }
    place.add_to_main("mise.toml", "[env]\nBELL = 'low'\n");
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    let (path, mut body) = start(&orchard.task(&task), "Implement");
    orchard.choose(&mut body, "antigravity");
    orchard.tap(&path, &body);
    let ended = orchard.until(&task, "Implement", |phase| phase["status"] == "stopped");
    let run = &phase(&ended, "Implement")["run"];
    let why = "Antigravity started without Orchard's tools. Nothing was changed. Try again.";
    assert_eq!(
        (&run["ending"], text(&run["detail"])),
        (&json!("failed"), why)
    );
    // The tool runs outside its sandbox, and mise there would run what a worker wrote.
    let given = std::fs::read_to_string(home.join("given")).unwrap();
    assert!(given.lines().any(|line| line == "mise.toml"), "{given}");
    assert!(!given.contains("MISE_"), "{given}");
    assert!(orchard.stop().success());
    // Why it had none may be in the tool's own log, which the owner alone can read.
    let logs = std::fs::read_dir(place.data().join("private/tool-logs")).unwrap();
    let logs = logs.map(|log| std::fs::read_to_string(log.unwrap().path()).unwrap());
    let kept = "E1223 13:09:27.030751  1 mcp.go:4] no tools for [address]\n";
    assert_eq!(logs.collect::<Vec<_>>(), [kept]);
}

/// A tool that is only slow or fails once is not gone. But no worker starts on what it said before.
#[test]
fn a_tool_that_fails_once_keeps_its_good_answer_and_starts_nothing() {
    let place = Place::lasting();
    let says = made_up_codex(&place);
    let orchard = Orchard::start(&place);
    let account = || {
        let accounts = orchard.get("/api/accounts");
        let mut accounts = accounts.as_array().unwrap().iter();
        accounts.find(|a| a["id"] == "codex").unwrap().clone()
    };
    let until_ready = || {
        let began = Instant::now();
        while account()["available"] != true {
            assert!(began.elapsed().as_secs() < 60, "{}", account());
            sleep(Duration::from_millis(100));
        }
    };
    let ask = || orchard.tap("/api/accounts/codex/ask", &json!({}))["account"].clone();
    until_ready();
    assert_eq!(account()["kept"], Value::Null);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");

    says("exit 3");
    let shown = ask();
    assert_eq!(shown["available"], true, "{shown}");
    let why = "Codex did not say whether it is signed in.";
    assert_eq!(shown["kept"]["why"], why);
    assert!(text(&shown["kept"]["at"]).ends_with('Z'), "{shown}");
    assert_eq!(account(), shown);
    let (path, mut body) = start(&orchard.task(&task), "Implement");
    orchard.choose(&mut body, "codex");
    let (status, said) = orchard.refused(&path, &body);
    assert_eq!(status, 422, "{said}");
    assert_eq!(said, format!("{why} That can pass, so try again."));
    assert_eq!(phase(&orchard.task(&task), "Implement")["run"], Value::Null);

    says("echo Not logged in; exit 1");
    let shown = ask();
    assert_eq!(shown["available"], false);
    assert_eq!(shown["why"], "Codex is signed out. Run codex login.");
    assert_eq!(shown["billed"], "unknown", "no plan is there to pay");
    assert_eq!(shown["kept"], Value::Null);

    // Nobody asks from here on, and reading the accounts does so only once a minute.
    says("exit 3");
    let shown = ask();
    assert_eq!(shown["why"], format!("{why} Orchard asks again by itself."));
    says("echo Logged in using ChatGPT");
    until_ready();
    assert!(orchard.stop().success());
}

/// The other option, the owner's own words, and a result that goes back twice. Each ends in
/// another way: a closed terminal, a request of the system and Ctrl-C. None leaves anything.
#[test]
fn the_demo_does_what_the_owner_answered() {
    let own = json!({ "note": "Half of the money." });
    let answers = [
        (Some(1), "there is no money back", "-HUP"),
        (Some(0), "you get the class as credit", "-TERM"),
        (None, "The desk tells you", "-INT"),
    ];
    std::thread::scope(|scope| {
        for (option, code, signal) in answers {
            let own = &own;
            scope.spawn(move || {
                let orchard = Orchard::demo();
                demo_after(&orchard, option, own, code);
                let repo = orchard.get("/api/projects")[0]["repo"].clone();
                assert!(orchard.stop_with(signal).success(), "{signal}");
                let folder = Path::new(text(&repo)).parent().unwrap();
                assert!(!folder.exists(), "{signal} leaves {}", folder.display());
            });
        }
    });
}

/// What the owner decides becomes news for the Lead, and news has numbers too, like the messages.
#[test]
fn the_lead_of_the_demo_answers_whatever_was_decided_before() {
    let decisions = ["a design", "a result", "the list", "a thread"];
    std::thread::scope(|scope| {
        for first in 0..decisions.len() {
            scope.spawn(move || {
                let mut order = decisions;
                order.rotate_left(first);
                decide_and_ask_the_lead(order);
            });
        }
    });
}

fn decide_and_ask_the_lead(order: [&str; 4]) {
    let orchard = Orchard::demo();
    let project = text(&orchard.get("/api/projects")[0]["id"]).to_owned();
    let at = |what: &str| format!("/api/projects/{project}{what}");
    let list = |what: &str| orchard.get(&at(what)).as_array().unwrap().clone();
    // A decision can wake it before it is asked.
    let at_rest = || {
        let began = Instant::now();
        loop {
            let lead = orchard.get("/api/projects")[0]["lead"].clone();
            if lead["status"] != "working" && lead["isEnding"] != true {
                break lead["run"].clone();
            }
            assert!(began.elapsed().as_secs() < 60, "{order:?}: {lead:#}");
            sleep(Duration::from_millis(100));
        }
    };
    // The answer begins like this, and brings that many lists.
    let ask = |says: &str, begins: &str, brings: usize, thread: Option<Value>| {
        let run = at_rest();
        let (before, lists) = (list("/lead/messages"), list("/proposals"));
        let mut body = json!({
            "text": says, "generation": run["generation"], "working": false,
            "newest": before.last().unwrap()["n"],
        });
        orchard.choose(&mut body, DEMO_ACCOUNT);
        if let Some(thread) = thread {
            body["thread"] = thread;
        }
        orchard.tap(&at("/lead/messages"), &body);
        let run = at_rest();
        let now = list("/lead/messages");
        let whole = (now.len(), before.len() + 2);
        assert_eq!(whole.0, whole.1, "{order:?}, {says}: {run:#} {now:#?}");
        let answer = text(&now.last().unwrap()["text"]);
        assert!(answer.starts_with(begins), "{order:?}, {says}: {answer}");
        let now = list("/proposals");
        assert_eq!(now.len(), lists.len() + brings, "{order:?}: {now:#?}");
    };
    let mut asked = false;
    let mut ask_on = || match std::mem::replace(&mut asked, true) {
        false => ask("What is missing?", "Two things are open", 1, None),
        true => ask("And now?", "I do not know that", 0, None),
    };
    for decision in order {
        match decision {
            "a design" => {
                let id = demo_task(&orchard, "Name classes so that beginners find theirs");
                let approval = approval(&orchard.task(&id));
                orchard.tap(&format!("/api/tasks/{id}/approve"), &approval);
            }
            "a result" => {
                let id = demo_task(&orchard, "Show free places before signing in");
                orchard.accept(&id, "Implement", true);
            }
            "the list" => {
                let open = list("/proposals");
                let open = open.iter().find(|list| list["state"] == "open").unwrap();
                let accept = json!({
                    "proposal": open["number"], "base": open["base"], "flags": [], "starts": [],
                    "startsFrom": orchard.starts_from(&json!({ "projectId": project })),
                });
                orchard.tap(&at("/proposals/accept"), &accept);
            }
            _ => {
                let mut begin = json!({ "text": "How?" });
                orchard.choose(&mut begin, DEMO_ACCOUNT);
                let thread = orchard.tap("/api/threads", &begin);
                let id = text(&thread["id"]);
                let began = Instant::now();
                // The numbers go on from the thread that the demo begins with.
                let newest = loop {
                    let thread = orchard.get(&format!("/api/threads/{id}"));
                    if thread["run"]["ending"] == "finished" {
                        break thread["newest"].clone();
                    }
                    assert!(began.elapsed().as_secs() < 60, "{order:?}: {thread:#}");
                    sleep(Duration::from_millis(100));
                };
                let thread = json!({ "threadId": id, "newest": newest });
                ask(
                    "Do it.",
                    "I left you a list with one new task",
                    1,
                    Some(thread),
                );
            }
        }
        ask_on();
    }
}

/// The Lead already answered this one, so the next worker must not go on as if that still held.
#[test]
fn the_demo_heeds_a_corrected_answer_of_the_lead() {
    std::thread::scope(|scope| {
        for after_the_work in [false, true] {
            scope.spawn(move || correct_the_lead(after_the_work));
        }
    });
}

fn correct_the_lead(after_the_work: bool) {
    let orchard = Orchard::demo();
    let id = demo_task(&orchard, "Open on the gym somebody chose last");
    let seen = orchard.until(&id, "Implement", |phase| phase["status"] == "continue");
    let question = seen["requests"][0].clone();
    assert_eq!(question["answer"]["kind"], "interpretation");
    let correct = |words: &str| {
        let task = orchard.task(&id);
        let (path, mut body) = answer(&task, &task["requests"][0]);
        body.as_object_mut().unwrap().remove("responseId");
        body["note"] = words.into();
        orchard.tap(&path, &body);
        orchard.until_status(&id, "Implement", "continue");
        resume_in_demo(&orchard, &id);
        orchard.until_status(&id, "Implement", "result")
    };
    if after_the_work {
        orchard.until_status(&id, "Implement", "continue");
        resume_in_demo(&orchard, &id);
        let done = orchard.until_status(&id, "Implement", "result");
        assert_eq!(phase(&done, "Implement")["result"]["gaps"], json!([]));
    }

    let done = correct("In the address of the page.");
    let implement = phase(&done, "Implement");
    let gaps = implement["result"]["gaps"].to_string();
    assert!(gaps.contains("not built yet"), "{gaps}");
    let commit = text(&implement["result"]["commit"]);
    let path = format!("/api/phases/{}/changes?of={commit}", text(&implement["id"]));
    let changes = orchard.get(&path)["files"].to_string();
    assert!(changes.contains("README.md"), "{changes}");
    let done = orchard.until_checked(&id, "Implement");
    for check in phase(&done, "Implement")["checks"].as_array().unwrap() {
        assert_eq!(check["state"], "pass", "{check:#}");
    }
}

/// Whose name a script has in the demo.
const DEMO_ACCOUNT: &str = "codex";

fn resume_in_demo(orchard: &Orchard, task: &str) {
    let (path, mut body) = resume(&orchard.task(task), "Implement");
    orchard.choose(&mut body, DEMO_ACCOUNT);
    orchard.tap(&path, &body);
}

/// The task of the demo with this title, once it is there.
fn demo_task(orchard: &Orchard, title: &str) -> String {
    let project = || {
        orchard.get("/api/projects")[0]["id"]
            .as_str()
            .map(str::to_owned)
    };
    let began = Instant::now();
    loop {
        assert!(began.elapsed().as_secs() < 30, "the task never came");
        let tasks = project().map(|id| orchard.get(&format!("/api/projects/{id}/tasks")));
        let tasks = tasks
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        let mut found = tasks.filter(|task| task["title"] == title);
        if let Some(task) = found.next() {
            return text(&task["id"]).to_owned();
        }
        sleep(Duration::from_millis(100));
    }
}

fn demo_after(orchard: &Orchard, option: Option<usize>, own: &Value, code: &str) {
    let id = demo_task(orchard, "Cancel a booking up to two hours before");
    let asks = orchard.until_status(&id, "Implement", "asks");
    let question = open_question(&asks).clone();
    let (path, mut body) = answer(&asks, &question);
    match option {
        Some(n) => body["responseId"] = question["options"][n]["responseId"].clone(),
        None => {
            body.as_object_mut().unwrap().remove("responseId");
            body["note"] = own["note"].clone();
        }
    }
    orchard.tap(&path, &body);
    orchard.until_status(&id, "Implement", "continue");
    resume_in_demo(orchard, &id);
    for again in [false, true] {
        let done = orchard.until_status(&id, "Implement", "result");
        let implement = phase(&done, "Implement").clone();
        let commit = text(&implement["result"]["commit"]);
        let changes = format!("/api/phases/{}/changes?of={commit}", text(&implement["id"]));
        let changes = orchard.get(&changes)["files"].to_string();
        assert!(changes.contains(code), "{option:?}: {changes}");
        let gaps = implement["result"]["gaps"].to_string();
        // It says so when it cannot do what was asked.
        let says = match (again, option) {
            (true, _) => "I could not tell from the note",
            (false, None) => "Your answer is not a rule in the code yet",
            (false, Some(_)) => "[]",
        };
        assert!(gaps.contains(says), "{option:?}, {again}: {gaps}");
        let done = orchard.until_checked(&id, "Implement");
        for check in phase(&done, "Implement")["checks"].as_array().unwrap() {
            assert_eq!(check["state"], "pass", "{option:?}: {check:#}");
        }
        if !again {
            let (path, mut back) = decide(&done, "Implement", "send_back");
            back["note"] = "Say it in the README too.".into();
            orchard.tap(&path, &back);
            orchard.until_status(&id, "Implement", "continue");
            resume_in_demo(orchard, &id);
        }
    }
}

fn next_phase(task: &Value) -> Option<String> {
    let phases = task["phaseDetails"].as_array().unwrap();
    let next =
        (phases.iter()).find(|phase| phase["status"] != "done" && phase["status"] != "left_out")?;
    Some(text(&next["name"]).into())
}

/// Does what the page offers for a phase. False if there is nothing to do yet.
fn move_on(orchard: &Orchard, id: &str, name: &str) -> bool {
    let task = orchard.task(id);
    let phase = phase(&task, name);
    let (path, mut body) = match text(&phase["status"]) {
        "blocked" => (format!("/api/tasks/{id}/approve"), approval(&task)),
        _ if phase.get("handoffBlocked").is_some() => return false,
        "ready" => start(&task, name),
        // Orchard looks at the repository right before a start. Until somebody merged, it says no.
        "waits" => start(&task, name),
        "continue" | "stopped" => resume(&task, name),
        "asks" if open_question(&task)["with"] == "owner" => answer(&task, open_question(&task)),
        "result" => {
            let (path, mut body) = decide(&task, name, "accept");
            body["despiteChecks"] = true.into();
            (path, body)
        }
        "working" | "asks" => return false,
        other => panic!("{name} of {id} is {other}: {}", orchard.log_text(phase)),
    };
    if body.get("accountId").is_some() {
        orchard.choose(&mut body, DEMO_ACCOUNT);
    }
    // A check may end between the look and the tap. Then the page asks to look again.
    let (status, answer) = orchard.try_tap(&path, &body).expect("Orchard answers");
    let is_early = phase["status"] == "waits" && status == 422;
    assert!(
        [200, 409].contains(&status) || is_early,
        "{path} {body}: {answer}"
    );
    status == 200
}

/// Silence can mean a long command or a provider that hangs. The page can say how long it lasts.
#[test]
fn the_page_knows_when_a_working_agent_last_wrote() {
    let place = Place::new();
    place.script("implement", "say Reading\nhang\n");
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.start_phase(&task, "Implement");
    let is_there = |phase: &Value| phase["run"]["lastSign"].is_string();
    let working = orchard.until(&task, "Implement", is_there);
    let run = &phase(&working, "Implement")["run"];
    assert!(text(&run["lastSign"]) >= text(&run["startedAt"]), "{run}");
    let id = text(&phase(&working, "Implement")["id"]);
    let stop = json!({ "generation": run["generation"] });
    orchard.tap(&format!("/api/phases/{id}/stop"), &stop);
    let ended = orchard.until_status(&task, "Implement", "stopped");
    assert!(!is_there(phase(&ended, "Implement")), "it has ended");
}

const HAS_CHECKED: &str = "call get_brief {}\nwrite quiet-test.txt From 22 to 7 nothing rings.\n\
    call save_progress {\"note\": \"Half\"}\n\
    call attach_evidence {\"claim\": \"Quiet\", \"method\": \"Read it\", \"observed\": \"Yes\"}\n\
    call finish_phase {\"summary\": \"Quiet at night\", \"gaps\": []}\nfinish\n";

/// A project with a check, and with a Lead that starts by itself and then hangs. The owner chose
/// nothing about results.
fn has_a_lead(place: &Place) -> (Orchard, String) {
    place.script("implement", HAS_CHECKED);
    place.script("lead", "hang\n");
    let orchard = Orchard::start(place);
    let checks = json!([{ "name": "Has a README", "command": ["test", "-s", "README.md"] }]);
    let project = orchard.add_project_with(place, &checks);
    orchard.add_lead(&project);
    (orchard, project)
}

/// The same with a first task. The Lead may accept what Implement leaves in it and in every later
/// task.
fn lets_the_lead_accept(place: &Place) -> (Orchard, String, String) {
    let (orchard, project) = has_a_lead(place);
    let task = orchard.add_task(&project, "Quiet at night");
    let set = accepts(&orchard, SMALL_CHANGE, &["Implement"]);
    let said = orchard.tap(&format!("/api/projects/{project}/accepts"), &set);
    assert_eq!(said["onlyByTap"], Value::Null, "{said:#}");
    (orchard, project, task)
}

/// The tap that lets the Lead accept these phases once the checks passed, the review only if it is
/// clear, and leaves the others to the owner.
fn accepts(orchard: &Orchard, workflow: &str, by_lead: &[&str]) -> Value {
    let packs = orchard.get("/api/packs");
    let packs = packs.as_array().unwrap().iter();
    let mut all = packs.flat_map(|pack| pack["workflows"].as_array().unwrap());
    let shown = all.find(|one| one["id"] == workflow).unwrap();
    let phases = shown["phases"].as_array().unwrap().iter().map(|phase| {
        let (who, needs) = match by_lead.contains(&text(&phase["name"])) {
            true if phase["review"] == true => (
                "lead_when_sure",
                json!(["checks_passed", "independent_review"]),
            ),
            true => ("lead_when_sure", json!(["checks_passed"])),
            false => ("owner", json!([])),
        };
        json!({ "phase": phase["name"], "who": who, "needs": needs })
    });
    json!({
        "workflow": workflow, "fingerprint": shown["fingerprint"],
        "phases": phases.collect::<Vec<_>>(), "leadAccountId": STAND_IN,
    })
}

/// The first run of the Lead, once it is there.
fn lead_at_work(place: &Place) -> Value {
    lead_in_run(place, 1)
}

fn lead_in_run(place: &Place, generation: i64) -> Value {
    let lead = until_there(
        place,
        &format!(
            "SELECT phase FROM runs JOIN phases ON id=phase
            WHERE task IS NULL AND generation={generation}"
        ),
    );
    json!({ "id": lead[0], "run": { "generation": generation } })
}

fn until_there(place: &Place, what: &str) -> Vec<String> {
    let began = Instant::now();
    loop {
        let found = place.rows(what);
        if !found.is_empty() {
            return found;
        }
        assert!(began.elapsed().as_secs() < 20, "never there: {what}");
        sleep(Duration::from_millis(40));
    }
}

/// The phase has its result and every check on it has ended. The save before it has checks too, so
/// their end alone says nothing about a result.
fn until_tried(orchard: &Orchard, task: &str, name: &str) -> Value {
    orchard.until_status(task, name, "result");
    orchard.until_checked(task, name)
}

/// Orchard looked at the result of this phase, and gave it to the Lead or to the owner.
fn until_offered(place: &Place, said: &Value, name: &str) -> Value {
    let result = phase(said, name)["result"]["id"].clone();
    let id = text(&result);
    until_there(
        place,
        &format!("SELECT result FROM result_offers WHERE result='{id}'"),
    );
    result
}

fn yes(result: &Value) -> Value {
    json!({ "resultId": result, "answer": "accept", "reason": "It does what Scope says." })
}

/// What the Lead reads in the parts of its result, in order.
fn read_parts(place: &Place, lead: &Value, result: &Value) -> Vec<Value> {
    let mut pieces = vec![];
    for part in 1.. {
        let read = json!({ "resultId": result, "part": part });
        let read = call(place, lead, "read_result", &read).unwrap();
        assert!(serde_json::to_string_pretty(&read).unwrap().len() < 20_000);
        pieces.extend(read["pieces"].as_array().unwrap().clone());
        if read["of"] == part {
            break;
        }
    }
    pieces
}

fn about<'a>(pieces: &'a [Value], what: &str) -> Vec<&'a str> {
    let pieces = pieces.iter().filter(|one| one["about"] == what);
    pieces.map(|one| text(&one["text"])).collect()
}

/// Whoever chooses nothing has what they always had, also with a Lead that could take a result by
/// itself. A choice later on is only for what comes after it.
#[test]
fn without_a_choice_every_result_goes_to_the_owner() {
    let place = Place::new();
    let (orchard, project) = has_a_lead(&place);
    let path = format!("/api/projects/{project}/accepts");
    assert_eq!(
        orchard.get(&path),
        json!({ "settings": [], "leadActs": false })
    );
    let task = orchard.add_task(&project, "Quiet at night");
    orchard.start_phase(&task, "Implement");
    let said = until_tried(&orchard, &task, "Implement");
    let first = &phase(&said, "Implement")["result"];
    assert_eq!(first["offer"], Value::Null, "{first:#}");
    let inbox = orchard.get("/api/inbox");
    let items = inbox["items"].as_array().unwrap().iter();
    let mine: Vec<_> = items
        .filter(|one| one["taskId"] == task)
        .map(|one| (&one["kind"], &one["section"]))
        .collect();
    assert_eq!(mine, [(&json!("result"), &json!("needs_you"))]);

    // Orchard hands the next result to the Lead, so it has passed over this one by then.
    let set = accepts(&orchard, SMALL_CHANGE, &["Implement"]);
    orchard.tap(&path, &set);
    let second = orchard.add_task(&project, "Quiet at noon");
    orchard.start_phase(&second, "Implement");
    let said = orchard.until_status(&second, "Implement", "result");
    let next = until_offered(&place, &said, "Implement");
    let offered = place.rows("SELECT result FROM result_offers");
    assert_eq!(offered, [text(&next)]);
    let (path, yes) = decide(&orchard.task(&task), "Implement", "accept");
    let done = orchard.tap(&path, &yes);
    let decision = &phase(&done, "Implement")["result"]["decision"];
    assert_eq!(
        (&decision["kind"], &decision["leadSaid"]),
        (&json!("accepted"), &Value::Null),
        "{decision:#}"
    );
}

/// The owner lets the Lead accept what Implement leaves. The Lead gets it with its change, by itself,
/// says yes, and the branch is there. Nothing else starts. The same case goes to the owner once they
/// took that back.
#[test]
fn the_lead_accepts_a_result_where_the_owner_lets_it() {
    let place = Place::new();
    let (orchard, project, task) = lets_the_lead_accept(&place);
    let rules = || {
        let shown = orchard.task(&task);
        let phases = shown["phaseDetails"].as_array().unwrap().iter();
        let rules = phases.map(|one| one["leadAcceptsIf"].clone());
        rules.collect::<Vec<_>>()
    };
    let checked = [json!(["checks_passed"]), Value::Null, Value::Null];
    assert_eq!(rules(), checked);
    // One that starts only by a tap gets no result, so the page must not say that it does.
    for itself in [false, true] {
        let was = json!({ "accountId": STAND_IN, "startsItself": !itself });
        let lead = json!({ "accountId": STAND_IN, "startsItself": itself, "was": was });
        orchard.tap(&format!("/api/projects/{project}/lead"), &lead);
        assert_eq!(rules() == checked, itself);
        let row = orchard.action_row(&task, "accept");
        assert_eq!(row["task"] == "By itself", itself, "{row}");
        assert_eq!(row["source"] == "Lead", itself, "{row}");
    }
    let in_inbox = |task: &str| {
        let inbox = orchard.get("/api/inbox");
        let mut items = inbox["items"].as_array().unwrap().iter();
        let its = items.find(|one| one["taskId"] == task && one["kind"] == "result");
        its.map(|one| one["section"].clone())
    };
    orchard.start_phase(&task, "Implement");
    let said = orchard.until_status(&task, "Implement", "result");
    let result = phase(&said, "Implement")["result"]["id"].clone();
    let lead = lead_at_work(&place);
    let now = orchard.task(&task);
    let expected = json!({ "with": "lead" });
    assert_eq!(phase(&now, "Implement")["result"]["offer"], expected);
    assert_eq!(in_inbox(&task), Some(json!("waiting")));
    let early = call(&place, &lead, "answer_result", &yes(&result)).unwrap_err();
    assert!(early.contains("nothing was accepted"), "{early}");

    let told = call(&place, &lead, "take_messages", &json!({})).unwrap();
    let expected = json!([
        { "resultId": result, "task": "Quiet at night", "phase": "Implement", "parts": 1 }
    ]);
    assert_eq!(told["results"], expected);
    let pieces = read_parts(&place, &lead, &result);
    let order: Vec<_> = pieces.iter().map(|one| text(&one["about"])).collect();
    let expected = [
        "phase",
        "design",
        "commit",
        "change",
        "changedTests",
        "checks",
        "reviews",
        "workerSays",
        "workerEvidence",
    ];
    assert_eq!(order, expected);
    for (what, expected) in [
        ("changedTests", "quiet-test.txt"),
        ("checks", "Has a README: pass"),
        ("reviews", "None of this commit."),
        ("workerSays", "Quiet at night"),
        ("workerEvidence", "Quiet (Read it): Yes"),
    ] {
        assert_eq!(about(&pieces, what), [expected], "{what}");
    }
    assert_eq!(pieces[3]["name"], "quiet-test.txt");
    let patch = about(&pieces, "change")[0];
    assert!(patch.contains("+From 22 to 7 nothing rings."), "{patch}");

    for _ in 0..2 {
        let done = call(&place, &lead, "answer_result", &yes(&result)).unwrap();
        let expected = json!({ "resultId": result, "accepted": true, "with": "lead" });
        assert_eq!(done, expected);
    }
    let done = orchard.until_status(&task, "Implement", "done");
    let decided = &phase(&done, "Implement")["result"]["decision"];
    let expected = json!([STAND_IN, "It does what Scope says."]);
    assert_eq!(json!([decided["by"], decided["leadSaid"]]), expected);
    let news = orchard.get("/api/news").to_string();
    assert_eq!(
        news.matches("The Lead accepted Implement of “Quiet at night”.")
            .count(),
        1
    );
    let branch = place.git(&[
        "branch",
        "--contains",
        text(&phase(&done, "Implement")["result"]["commit"]),
    ]);
    assert!(branch.contains("orchard/"), "{branch}");
    let after = orchard.task(&task);
    assert_eq!(after["phaseDetails"][1]["status"], "ready", "{after:#}");

    // It thinks again, and hears that its yes stands.
    let doubt = json!({ "resultId": result, "answer": "leave_to_owner", "reason": "I doubt it." });
    let said = call(&place, &lead, "answer_result", &doubt).unwrap();
    assert_eq!(
        (&said["accepted"], &said["with"]),
        (&json!(true), &json!("lead"))
    );
    let why = text(&said["because"]);
    assert!(why.starts_with("You accepted this already"), "{why}");
    let after = orchard.task(&task);
    assert_eq!(phase(&after, "Implement")["status"], "done");

    // It is taken back, so the next result is the owner's alone.
    let path = format!("/api/projects/{project}/accepts/take-back");
    orchard.tap(&path, &json!({ "numbers": [1] }));
    let second = orchard.add_task(&project, "Quiet at noon");
    orchard.start_phase(&second, "Implement");
    let said = until_tried(&orchard, &second, "Implement");
    let result = &phase(&said, "Implement")["result"]["id"];
    let told = call(&place, &lead, "take_messages", &json!({})).unwrap();
    assert_eq!(told["results"], Value::Null);
    let refused = call(&place, &lead, "answer_result", &yes(result)).unwrap_err();
    assert!(refused.contains("nothing was accepted"), "{refused}");
    let after = orchard.task(&second);
    assert_eq!(phase(&after, "Implement")["status"], "result");
    let result = &phase(&after, "Implement")["result"];
    assert_eq!(result["offer"], Value::Null, "nobody offered it");
    assert_eq!(phase(&after, "Implement")["leadAcceptsIf"], Value::Null);
    assert_eq!(in_inbox(&second), Some(json!("needs_you")));
    let (path, yes) = decide(&after, "Implement", "accept");
    let done = orchard.tap(&path, &yes);
    let decided = &phase(&done, "Implement")["result"]["decision"];
    assert_eq!(decided["leadSaid"], Value::Null, "{decided:#}");
}

const EXAMPLE: &str = "example/describe-a-release";
const PURPOSE: &str =
    "Write CHANGELOG.md for the release named in the design. Change no other file.";

/// Nobody gets a softer rule by editing a file. The page says what is different, and one more tap
/// gives the right for the new text.
#[test]
fn an_edited_workflow_asks_the_owner_again() {
    let place = Place::new();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/pack/example");
    let folder = place.path("packs/example");
    fs::create_dir_all(folder.parent().unwrap()).unwrap();
    let copied = Command::new("cp")
        .arg("-R")
        .args([&example, &folder])
        .status();
    assert!(copied.unwrap().success());
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let path = format!("/api/projects/{project}/accepts");
    let (lead, reason) = (format!("/api/projects/{project}/lead"), || {
        orchard.get(&path)["onlyByTap"].clone()
    });
    assert_eq!(reason(), Value::Null, "there is no Lead");
    let mut asks = json!({ "accountId": STAND_IN, "startsItself": false });
    orchard.tap(&lead, &asks);
    assert_eq!(reason(), "no_budget");
    orchard.allow_spending();
    assert_eq!(reason(), "lead_asks");
    asks["was"] = json!({ "accountId": STAND_IN, "startsItself": false });
    asks["startsItself"] = json!(true);
    orchard.tap(&lead, &asks);
    assert_eq!(reason(), Value::Null);

    let mut set = accepts(&orchard, EXAMPLE, &["Write"]);
    // The page cannot leave a phase out or change what one is.
    let mut fewer = set.clone();
    fewer["phases"].as_array_mut().unwrap().pop();
    let (status, why) = orchard.refused(&path, &fewer);
    assert!(status == 400 && why.contains("not the phases"), "{why}");
    let mut early = set.clone();
    early["phases"][0]["needs"] = json!(["checks_passed", "independent_review"]);
    let (status, why) = orchard.refused(&path, &early);
    assert!(status == 400 && why.contains("before Write ends"), "{why}");
    let said = orchard.tap(&path, &set);
    let setting = &said["settings"][0];
    assert_eq!(
        (&setting["since"], &setting["changes"]),
        (&json!("same"), &json!([]))
    );
    assert_eq!(setting["phases"], set["phases"]);

    let file = folder.join("workflows/describe-a-release/workflow.json");
    let edited = fs::read_to_string(&file)
        .unwrap()
        .replacen(PURPOSE, "Do it fast.", 1);
    fs::write(&file, edited).unwrap();
    let setting = &orchard.get(&path)["settings"][0];
    assert_eq!(setting["since"], "changed", "{setting:#}");
    let expected = json!([{
        "place": ["workflow", "phases", "Write", "purpose"], "was": PURPOSE, "now": "Do it fast.",
    }]);
    assert_eq!(setting["changes"], expected);
    set["was"] = json!({ "number": setting["number"], "ended": false });
    let (status, why) = orchard.refused(&path, &set);
    assert!(
        status == 409 && why.contains("pack of this workflow"),
        "{why}"
    );
    // It names the text that the changes lead to, so the tap is about what one read.
    assert_eq!(setting["fingerprint"], orchard.fingerprint(EXAMPLE));
    set["fingerprint"] = setting["fingerprint"].clone();
    let said = orchard.tap(&path, &set);
    assert_eq!(said["settings"][0]["since"], "same");
    assert_eq!(said["settings"][0]["number"], 2);

    fs::rename(&folder, place.path("elsewhere")).unwrap();
    assert_eq!(orchard.get(&path)["settings"][0]["since"], "gone");
}

const HOLDS: &str =
    "call get_brief {}\ncall finish_phase {\"summary\": \"It holds\", \"gaps\": []}\nfinish\n";

/// The result of this phase, which Orchard has offered to somebody.
fn until_result(orchard: &Orchard, place: &Place, task: &str, name: &str) -> Value {
    let said = until_tried(orchard, task, name);
    until_offered(place, &said, name)
}

/// The Lead hears of the result and reads all of it. This is what it reads of the reviews.
fn reads_it(place: &Place, lead: &Value, result: &Value) -> String {
    call(place, lead, "take_messages", &json!({})).unwrap();
    let pieces = read_parts(place, lead, result);
    about(&pieces, "reviews").concat()
}

fn accepts_it(place: &Place, lead: &Value, result: &Value) {
    reads_it(place, lead, result);
    let done = call(place, lead, "answer_result", &yes(result)).unwrap();
    assert_eq!(done["with"], "lead", "{done}");
}

/// The Lead leaves a result to the owner with words for the worker. They wait for the owner's tap, and
/// the worker gets what the owner made of them.
#[test]
fn the_owner_sends_what_the_lead_would_ask_the_worker_to_change() {
    let place = Place::new();
    let (orchard, project, task) = lets_the_lead_accept(&place);
    orchard.start_phase(&task, "Implement");
    let first = until_result(&orchard, &place, &task, "Implement");
    let lead = lead_at_work(&place);
    reads_it(&place, &lead, &first);
    let (reason, repair) = ("I would send it back.", "Nothing shows the *morning*.");
    let both = |answer: &str| json!({ "resultId": first, "answer": answer, "reason": reason, "repair": repair });
    let refused = call(&place, &lead, "answer_result", &both("accept")).unwrap_err();
    assert!(refused.contains("nothing was accepted"), "{refused}");
    let mut long = both("leave_to_owner");
    long["repair"] = json!("a".repeat(1_201));
    call(&place, &lead, "answer_result", &long).unwrap_err();
    let now = orchard.task(&task);
    let expected = json!({ "with": "lead" });
    assert_eq!(phase(&now, "Implement")["result"]["offer"], expected);
    for _ in 0..2 {
        let left = call(&place, &lead, "answer_result", &both("leave_to_owner")).unwrap();
        assert_eq!(left["with"], "owner", "{left}");
    }

    // The owner sees the words, and nothing was sent.
    let offer = json!({
        "with": "owner", "because": "The Lead leaves it to you.", "note": reason, "repair": repair,
    });
    let now = orchard.task(&task);
    let implement = phase(&now, "Implement");
    assert_eq!(implement["status"], "result");
    assert_eq!(implement["result"]["offer"], offer);
    assert_eq!(implement["result"]["decision"], Value::Null);
    assert_eq!(implement["waiting"], json!([]));
    assert_eq!(place.rows("SELECT result FROM result_decisions"), [""; 0]);

    // An empty field is an empty note, also here.
    let (path, mut back) = decide(&now, "Implement", "send_back");
    for empty in [json!(" "), Value::Null] {
        back["note"] = empty;
        let (status, why) = orchard.refused(&path, &back);
        assert_eq!(status, 400, "{why}");
    }
    let words = "Show the morning in the test.";
    back["note"] = json!(words);
    orchard.tap(&path, &back);
    let sent = orchard.until_status(&task, "Implement", "continue");
    let implement = phase(&sent, "Implement");
    let waiting = implement["waiting"].to_string();
    assert!(
        waiting.contains(words) && !waiting.contains(repair),
        "{waiting}"
    );
    let result = &implement["result"];
    let kept = json!([result["decision"]["note"], result["offer"]["repair"]]);
    assert_eq!(kept, json!([words, repair]));

    // The next result has none of it.
    let reads = "call get_brief {}\ncall take_messages {}";
    place.script(
        "implement",
        &HAS_CHECKED.replace("call get_brief {}", reads),
    );
    orchard.resume(&task, "Implement");
    let second = until_result(&orchard, &place, &task, "Implement");
    assert_ne!(first, second);
    let now = orchard.task(&task);
    let offer = &phase(&now, "Implement")["result"]["offer"];
    assert_eq!(
        (&offer["note"], &offer["repair"]),
        (&Value::Null, &Value::Null)
    );
    let ours = &orchard.get(&format!("/api/projects/{project}/accepts"))["settings"];
    assert_eq!(ours.as_array().unwrap().len(), 1, "no right came or went");
}

/// The Lead accepts what passed the checks and a review, also after Orchard started again. Once the
/// owner took that back, the same case is theirs, also after another start.
#[test]
fn a_reviewed_result_is_the_leads_until_the_owner_takes_that_back() {
    let place = Place::new();
    place.script("verify", HOLDS);
    let (orchard, project) = has_a_lead(&place);
    let path = format!("/api/projects/{project}/accepts");
    let set = accepts(&orchard, SMALL_CHANGE, &["Implement", "Review"]);
    orchard.tap(&path, &set);
    let verify = |orchard: &Orchard, task: &str| {
        orchard.start_phase(task, "Verify");
        orchard.until_status(task, "Verify", "result");
        orchard.accept(task, "Verify", false);
        orchard.start_phase(task, "Review");
        until_result(orchard, &place, task, "Review")
    };

    let task = orchard.add_task(&project, "Quiet at night");
    orchard.start_phase(&task, "Implement");
    let result = until_result(&orchard, &place, &task, "Implement");
    let lead = lead_at_work(&place);
    accepts_it(&place, &lead, &result);
    ends_only_with_its_brief(&place, &lead, "finish", &json!({ "note": "Accepted one" }));
    until_there(
        &place,
        "SELECT ending FROM runs JOIN phases ON id=phase
        WHERE task IS NULL AND ending='finished'",
    );
    orchard.stop();

    let orchard = Orchard::start(&place);
    let review = verify(&orchard, &task);
    let lead = lead_in_run(&place, 2);
    let read = reads_it(&place, &lead, &review);
    assert_eq!(read, "Review: clear");
    let done = call(&place, &lead, "answer_result", &yes(&review)).unwrap();
    assert_eq!(done["with"], "lead", "{done}");
    let done = orchard.until_status(&task, "Review", "done");
    let decided = &phase(&done, "Review")["result"]["decision"];
    let expected = json!([STAND_IN, "It does what Scope says."]);
    assert_eq!(json!([decided["by"], decided["leadSaid"]]), expected);
    let decided = &phase(&done, "Verify")["result"]["decision"];
    assert_eq!(decided["leadSaid"], Value::Null, "the owner did");

    // The same again, but the owner takes it back before the Lead answers.
    let second = orchard.add_task(&project, "Quiet at noon");
    orchard.start_phase(&second, "Implement");
    let result = until_result(&orchard, &place, &second, "Implement");
    accepts_it(&place, &lead, &result);
    let review = verify(&orchard, &second);
    reads_it(&place, &lead, &review);
    orchard.tap(&format!("{path}/take-back"), &json!({ "numbers": [1] }));
    let owners = "The owner did something about it themselves.";
    let refused = |result: &Value, because: &str| json!({ "resultId": result, "accepted": false, "with": "owner", "because": because });
    let answer = call(&place, &lead, "answer_result", &yes(&review)).unwrap();
    assert_eq!(answer, refused(&review, owners));
    orchard.stop();

    let orchard = Orchard::start(&place);
    let after = orchard.task(&second);
    let after = phase(&after, "Review");
    assert_eq!(after["status"], "result", "{after:#}");
    assert_eq!(after["result"]["offer"], json!({ "with": "owner" }));
    let inbox = orchard.get("/api/inbox");
    let mut items = inbox["items"].as_array().unwrap().iter();
    let its = items.find(|one| one["taskId"] == second).unwrap();
    assert_eq!(
        (&its["kind"], &its["section"]),
        (&json!("result"), &json!("needs_you"))
    );
    let done = orchard.accept(&second, "Review", false);
    let decided = &phase(&done, "Review")["result"]["decision"];
    assert_eq!(decided["leadSaid"], Value::Null, "{decided:#}");
    let runs =
        "SELECT generation FROM runs JOIN phases ON id=phase WHERE task IS NULL AND generation>2";
    assert!(place.rows(runs).is_empty(), "no Lead started for it");
}

/// A review that found something, and one of a commit that is not the newest any more, are the
/// owner's. What was found says nothing about the repaired commit, and the page's data names the
/// setting and what each decision of the Lead rested on.
#[test]
fn a_review_with_findings_or_of_an_older_commit_is_the_owners() {
    let place = Place::new();
    place.script("verify", HOLDS);
    let (orchard, project) = has_a_lead(&place);
    let reads = "call get_brief {}\ncall take_messages {}";
    let reads_first = HAS_CHECKED.replace("call get_brief {}", reads);
    let found = "call get_brief {}\ncall finish_phase {\"summary\": \"It rings\", \
                 \"gaps\": [\"It rings at six\"], \"review\": \"findings\"}\nfinish\n";
    place.script("review", found);
    let set = accepts(&orchard, SMALL_CHANGE, &["Implement", "Review"]);
    orchard.tap(&format!("/api/projects/{project}/accepts"), &set);
    let task = orchard.add_task(&project, "Quiet at night");
    let start = |name: &str| match phase(&orchard.task(&task), name)["run"].is_null() {
        true => orchard.start_phase(&task, name),
        false => orchard.resume(&task, name),
    };
    let review = || {
        start("Verify");
        orchard.until_status(&task, "Verify", "result");
        orchard.accept(&task, "Verify", false);
        start("Review");
        until_result(&orchard, &place, &task, "Review")
    };
    let shown = |name: &str| phase(&orchard.task(&task), name)["result"].clone();
    // The owner has the work done again, on other files.
    let again = |line: &str| {
        let now = orchard.task(&task);
        let phases = now["phaseDetails"].as_array().unwrap();
        let later = || phases[1..].iter();
        let accepted = later().filter(|one| one["status"] == "done");
        let saves = later().filter(|one| !one["save"].is_null());
        let saves =
            saves.map(|one| json!({ "phaseId": one["id"], "number": one["save"]["number"] }));
        let body = json!({
            "resultId": phases[0]["result"]["id"], "publication": 1, "closes": [], "note": line,
            "undoes": accepted.map(|one| one["result"]["id"].clone()).collect::<Vec<_>>(),
            "saves": saves.collect::<Vec<_>>(),
        });
        let id = text(&phases[0]["id"]);
        place.script(
            "implement",
            &reads_first.replace("From 22 to 7 nothing rings.", line),
        );
        orchard.tap(&format!("/api/phases/{id}/reopen"), &body);
        orchard.until_status(&task, "Implement", "continue");
        orchard.resume(&task, "Implement");
        until_result(&orchard, &place, &task, "Implement")
    };

    orchard.start_phase(&task, "Implement");
    let built = until_result(&orchard, &place, &task, "Implement");
    let lead = lead_at_work(&place);
    accepts_it(&place, &lead, &built);
    let first = shown("Implement")["commit"].clone();

    let findings = review();
    let offer = shown("Review")["offer"].clone();
    assert_eq!(offer["with"], "owner", "{offer:#}");
    let why = text(&offer["because"]);
    for reason in ["A review of this commit found something.", "names a gap"] {
        assert!(why.contains(reason), "{why}");
    }
    let refused = call(&place, &lead, "answer_result", &yes(&findings)).unwrap_err();
    assert!(refused.contains("nothing was accepted"), "{refused}");
    assert_eq!(shown("Review")["decision"], Value::Null);
    assert_eq!(phase(&orchard.task(&task), "Review")["status"], "result");

    // The repair is another commit, so what was found does not hold for it.
    place.script("review", CLEAR);
    let repaired = again("From 22 to 6 nothing rings.");
    accepts_it(&place, &lead, &repaired);
    let second = shown("Implement");
    assert_ne!(second["commit"], first);
    let decided = &second["decision"];
    assert_eq!(
        json!([decided["by"], decided["setting"], decided["reviews"]]),
        json!([STAND_IN, 1, []]),
        "{decided:#}"
    );

    // What is small does not take the review from the Lead, who reads it before any yes. Then there is a
    // newer commit.
    let small = r#""review": "clear", "findings": [{"weight": "small", "text": "Six is early.", "evidence": "Read it.", "place": {"file": "quiet-test.txt", "line": 1}}]"#;
    assert!(CLEAR.contains("\"review\": \"clear\""));
    place.script("review", &CLEAR.replace("\"review\": \"clear\"", small));
    let clear = review();
    assert_eq!(shown("Review")["offer"], json!({ "with": "lead" }));
    let read = "Review: clear\nFinding 1, small, `quiet-test.txt`, line 1: Six is early.\nEvidence: Read it.";
    assert_eq!(reads_it(&place, &lead, &clear), read);
    let third = again("From 21 to 6 nothing rings.");
    assert_ne!(shown("Implement")["commit"], second["commit"]);
    let late = call(&place, &lead, "answer_result", &yes(&clear)).unwrap();
    assert_eq!(
        json!([late["accepted"], late["with"]]),
        json!([false, "owner"]),
        "{late}"
    );
    let now = orchard.task(&task);
    let review_now = phase(&now, "Review");
    assert_eq!(review_now["status"], "blocked", "{review_now:#}");
    assert_eq!(review_now["result"], Value::Null, "the old one is gone");
    accepts_it(&place, &lead, &third);

    let newest = review();
    accepts_it(&place, &lead, &newest);
    orchard.until_status(&task, "Review", "done");
    let decided = &shown("Review")["decision"];
    let passed = json!([{ "name": "Has a README", "state": "pass", "attempt": 1 }]);
    assert_eq!(
        json!([
            decided["by"],
            decided["setting"],
            decided["checks"],
            decided["reviews"]
        ]),
        json!([STAND_IN, 1, passed, [{ "resultId": newest, "word": "clear" }]]),
        "{decided:#}"
    );
}

/// A check that ends after a newer one was asked for says nothing, and neither does a review that
/// another one replaced, although both are about the same commit.
#[test]
fn only_the_newest_check_and_review_of_a_commit_count() {
    let place = Place::new();
    place.script("implement", HAS_CHECKED);
    place.script("verify", HOLDS);
    place.script("lead", "hang\n");
    let (orchard, hold) = Orchard::start_and_hold_at(&place, "check ended");
    let checks = json!([{ "name": "Has a README", "command": ["test", "-s", "README.md"] }]);
    let project = orchard.add_project_with(&place, &checks);
    orchard.add_lead(&project);
    let set = accepts(&orchard, SMALL_CHANGE, &["Implement", "Review"]);
    orchard.tap(&format!("/api/projects/{project}/accepts"), &set);
    let task = orchard.add_task(&project, "Quiet at night");
    let again = || {
        let said = orchard.task(&task);
        let phase = phase(&said, "Implement");
        let shown = json!({ "commit": phase["result"]["commit"], "checks": seen_checks(phase) });
        orchard.tap(
            &format!("/api/phases/{}/checks", text(&phase["id"])),
            &shown,
        );
    };

    // The first one passed, and before Orchard writes that down, the owner asks for another.
    hold.on();
    orchard.start_phase(&task, "Implement");
    hold.until_there();
    orchard.until_status(&task, "Implement", "result");
    again();
    let offers = "SELECT checks FROM result_offers";
    assert!(place.rows(offers).is_empty());
    hold.go_on();
    let result = until_result(&orchard, &place, &task, "Implement");
    let second = r#"[[["Has a README",["test","-s","README.md"]],2]]"#;
    assert_eq!(place.rows(offers), [second]);
    let lead = lead_at_work(&place);
    reads_it(&place, &lead, &result);

    // The Lead read of the second one, and the third is another.
    again();
    orchard.until_checked(&task, "Implement");
    let answer = call(&place, &lead, "answer_result", &yes(&result)).unwrap();
    let why = "A check changed or ran again after Orchard looked at the result.";
    assert_eq!(
        json!([answer["accepted"], answer["because"]]),
        json!([false, why])
    );
    let after = orchard.task(&task);
    let after = phase(&after, "Implement");
    assert_eq!(after["checks"][0]["attempt"], 3);
    assert_eq!(
        after["result"]["offer"],
        json!({ "with": "owner", "because": why })
    );
    orchard.accept(&task, "Implement", false);

    orchard.start_phase(&task, "Verify");
    orchard.until_status(&task, "Verify", "result");
    orchard.accept(&task, "Verify", false);
    orchard.start_phase(&task, "Review");
    let first = until_result(&orchard, &place, &task, "Review");
    reads_it(&place, &lead, &first);
    let (path, mut back) = decide(&orchard.task(&task), "Review", "send_back");
    back["note"] = json!("Look at the morning too.");
    orchard.tap(&path, &back);
    orchard.until_status(&task, "Review", "continue");
    orchard.resume(&task, "Review");
    let second = until_result(&orchard, &place, &task, "Review");
    assert_ne!(first, second);
    let answer = call(&place, &lead, "answer_result", &yes(&first)).unwrap();
    assert_eq!(answer["accepted"], false, "{answer}");
    let after = orchard.task(&task);
    let after = phase(&after, "Review");
    assert_eq!(after["status"], "result", "{after:#}");
    let implement = orchard.task(&task);
    let implement = &phase(&implement, "Implement")["result"]["commit"];
    assert_eq!(&after["result"]["commit"], implement, "the same commit");
    accepts_it(&place, &lead, &second);
    orchard.until_status(&task, "Review", "done");
}

/// It had read the result when Orchard stopped. Nobody says yes in its place, and no other Lead is
/// asked again.
#[test]
fn a_lead_that_orchard_cut_off_leaves_the_result_to_the_owner() {
    let place = Place::new();
    let (orchard, _, task) = lets_the_lead_accept(&place);
    orchard.start_phase(&task, "Implement");
    let result = until_result(&orchard, &place, &task, "Implement");
    reads_it(&place, &lead_at_work(&place), &result);
    orchard.stop();

    let orchard = Orchard::start(&place);
    let expected = json!({ "with": "owner", "because": "The Lead ended without handling it." });
    let after = orchard.until(&task, "Implement", |one| one["result"]["offer"] == expected);
    assert_eq!(phase(&after, "Implement")["status"], "result");
}

/// An agent tool cuts a long answer and tells nobody. So the Lead reads in parts, and its yes counts
/// only after the last of them.
#[test]
fn a_lead_has_read_all_that_it_accepts() {
    let place = Place::new();
    let (orchard, project, task) = lets_the_lead_accept(&place);
    let long = "Nothing rings at night. ".repeat(1_800);
    let more = format!("append quiet-test.txt {long}\ncall finish_phase");
    place.script(
        "implement",
        &HAS_CHECKED.replace("call finish_phase", &more),
    );
    orchard.start_phase(&task, "Implement");
    let lead = lead_at_work(&place);
    let told = call(&place, &lead, "take_messages", &json!({})).unwrap();
    let given = &told["results"][0];
    let (result, parts) = (&given["resultId"], given["parts"].as_i64().unwrap());
    assert_eq!(parts, 3, "{told:#}");
    for (read, missing) in [(3, "1, 2"), (1, "2")] {
        let part = json!({ "resultId": result, "part": read });
        call(&place, &lead, "read_result", &part).unwrap();
        let refused = call(&place, &lead, "answer_result", &yes(result)).unwrap_err();
        let expected = format!("These parts are missing: {missing}.");
        assert!(refused.contains(&expected), "{refused}");
        assert!(refused.contains("nothing was accepted"), "{refused}");
    }
    let none = json!({ "resultId": result, "part": 4 });
    let refused = call(&place, &lead, "read_result", &none).unwrap_err();
    assert!(refused.contains("The last one is 3."), "{refused}");
    let pieces = read_parts(&place, &lead, result);
    let patch = about(&pieces, "change").concat();
    assert!(patch.contains(long.trim_end()), "it is torn apart");
    // The words are about the save before this one, so they say nothing here.
    assert_eq!(about(&pieces, "workerEvidence"), ["None for this commit."]);
    call(&place, &lead, "answer_result", &yes(result)).unwrap();

    // The owner sends the next one back, and the second try leaves the same files.
    place.script("implement", HAS_CHECKED);
    let again = orchard.add_task(&project, "Quiet at noon");
    orchard.start_phase(&again, "Implement");
    let said = until_tried(&orchard, &again, "Implement");
    until_offered(&place, &said, "Implement");
    let commit = |said: &Value| phase(said, "Implement")["result"]["commit"].clone();
    let first = commit(&said);
    let (path, mut back) = decide(&said, "Implement", "send_back");
    back["note"] = json!("Look once more.");
    orchard.tap(&path, &back);
    let second = "call get_brief {}\ncall take_messages {}\n\
                  call save_progress {\"note\": \"Looked\"}\n\
                  call attach_evidence {\"claim\": \"Quiet\", \"method\": \"Tried it\", \"observed\": \"Still\"}\n\
                  call finish_phase {\"summary\": \"The same\", \"gaps\": []}\nfinish\n";
    place.script("implement", second);
    orchard.until_status(&again, "Implement", "continue");
    orchard.resume(&again, "Implement");
    orchard.until_status(&again, "Implement", "result");
    let said = orchard.until_checked(&again, "Implement");
    assert_eq!(commit(&said), first);
    let result = until_offered(&place, &said, "Implement");
    call(&place, &lead, "take_messages", &json!({})).unwrap();
    let pieces = read_parts(&place, &lead, &result);
    let evidence = about(&pieces, "workerEvidence");
    assert_eq!(
        evidence,
        ["Quiet (Tried it): Still"],
        "not that of the first try"
    );
}

/// The owner has what the Lead cannot read, with the reason, and it does not hold up the next one.
#[test]
fn a_result_that_nobody_can_read_holds_up_no_other() {
    let place = Place::new();
    let (orchard, project, broken) = lets_the_lead_accept(&place);
    // As if the commit where its work began was gone.
    place.rows(&format!(
        "CREATE TRIGGER lost AFTER INSERT ON results
        WHEN new.phase IN (SELECT id FROM phases WHERE task='{broken}') BEGIN
            UPDATE runs SET base='{}' WHERE phase=new.phase; END",
        "0".repeat(40)
    ));
    orchard.start_phase(&broken, "Implement");
    let why = |task: &str| {
        let said = until_tried(&orchard, task, "Implement");
        let id = until_offered(&place, &said, "Implement");
        let id = text(&id);
        place.rows(&format!(
            "SELECT coalesce(owner_because,'') FROM result_offers WHERE result='{id}'"
        ))
    };
    assert_eq!(why(&broken), ["Orchard could not read the change."]);

    let long = HAS_CHECKED.replace("From 22 to 7", &"x".repeat(70_000));
    place.script("implement", &long);
    let other = orchard.add_task(&project, "Quiet all day");
    orchard.start_phase(&other, "Implement");
    let expected = "The Lead cannot read what changed in quiet-test.txt.";
    assert_eq!(why(&other), [expected]);

    place.script("implement", HAS_CHECKED);
    let good = orchard.add_task(&project, "Quiet at noon");
    orchard.start_phase(&good, "Implement");
    assert_eq!(why(&good), [""], "it is with the Lead");
    let told = call(&place, &lead_at_work(&place), "take_messages", &json!({})).unwrap();
    assert_eq!(told["results"][0]["task"], "Quiet at noon", "{told:#}");
}

#[test]
fn a_copy_grants_nothing_even_when_restoring_the_same_text() {
    let place = Place::new();
    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    let path = format!("/api/projects/{project}/accepts");
    host.tap(
        &format!("/api/projects/{project}/lead"),
        &json!({"accountId":STAND_IN,"startsItself":false}),
    );
    let set = accepts(&host, BUILD_A_CHANGE, &["Verify"]);
    host.tap(&path, &set);
    let supplied = host.fingerprint(BUILD_A_CHANGE);
    let mut base = supplied.clone();
    let save = "/api/workflow-copies/all";
    let project_save = format!("/api/workflow-copies/{project}");
    let mut steps = vec![];
    let packs = host.get("/api/packs");
    let flow = packs
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["workflows"].as_array().unwrap())
        .find(|w| w["id"] == BUILD_A_CHANGE)
        .unwrap();
    for (i, step) in flow["phases"].as_array().unwrap().iter().enumerate() {
        steps.push(json!({"id":format!("pack/{}/{i}", text(&supplied)), "name":step["name"],"lane":step["partOf"],"purpose":step["purpose"],"proof":step["proof"]}));
    }
    for (at, field, bad) in [
        (1, "review", json!(false)),
        (4, "ownAgent", json!(false)),
        (3, "optional", json!("skip")),
        (2, "readOnly", json!(true)),
        (2, "accountId", json!("other")),
    ] {
        let mut forged = steps.clone();
        forged[at][field] = bad;
        let (_, why) = host.refused(
            save,
            &json!({"base":base,"compared":supplied,"steps":forged}),
        );
        assert!(why.contains(text(&forged[at]["name"])), "{why}");
    }
    for at in 0..steps.len() {
        let mut fewer = steps.clone();
        let missing = fewer.remove(at);
        let (_, why) = host.refused(
            save,
            &json!({"base":base,"compared":supplied,"steps":fewer}),
        );
        assert!(why.contains(text(&missing["name"])), "{why}");
    }
    let mut early = steps.clone();
    early.swap(2, 4);
    assert!(
        host.refused(
            save,
            &json!({"base":base,"compared":supplied,"steps":early})
        )
        .1
        .contains("Review")
    );
    steps[2]["purpose"] = json!("Keep both doors open.");
    let mut before = json!({"base":base,"compared":supplied,"steps":steps});
    for (index, scope) in [save, save, project_save.as_str(), project_save.as_str()]
        .into_iter()
        .enumerate()
    {
        let mut body = if index == 0 {
            before.clone()
        } else {
            json!({"base":base,"compared":supplied,"restore":supplied})
        };
        body["requestId"] = json!(new_id());
        let saved = host.tap(scope, &body);
        assert_eq!(host.tap(scope, &body), saved);
        assert_eq!(host.refused(scope, &before).0, 409);
        if index == 0 {
            assert_eq!(host.refused(&project_save, &before).0, 409);
        }
        before = json!({"base":base,"compared":supplied,"steps":steps});
        let copy = &saved
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["scope"] == if index < 2 { "all" } else { &project })
            .unwrap();
        assert_eq!(copy["revision"], index % 2 + 1);
        let next = &copy["flow"]["fingerprint"];
        assert!(next != &base && next != &supplied);
        base = next.clone();
        assert_eq!(host.get(&path)["settings"][0]["since"], "changed");
        assert_eq!(host.refused(&path, &set).0, 409);
        assert!(place.rows("SELECT id FROM tasks").is_empty());
        assert!(place.rows("SELECT phase FROM runs").is_empty());
    }
    assert_eq!(
        place.rows("SELECT snapshot FROM workflow_versions").len(),
        4
    );
}

fn editable_pack(place: &Place) -> (PathBuf, PathBuf) {
    let moved = place.path("moved");
    let program = moved.join("target/debug/orchard");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    written_program::copy_program(&own(env!("CARGO_BIN_EXE_orchard")), &program);
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for part in ["packs", "extensions"] {
        assert!(
            Command::new("cp")
                .arg("-R")
                .arg(built.join(part))
                .arg(&moved)
                .status()
                .unwrap()
                .success()
        );
    }
    (program, moved.join("packs/engineering"))
}

fn edits_of(host: &Orchard, copy: Option<&Value>) -> Vec<Value> {
    let packs = host.get("/api/packs");
    let flow = copy.map(|c| &c["flow"]).unwrap_or_else(|| {
        packs
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["workflows"].as_array().unwrap())
            .find(|w| w["id"] == BUILD_A_CHANGE)
            .unwrap()
    });
    flow["phases"].as_array().unwrap().iter().enumerate().map(|(i,step)| {
        let id=copy.map_or_else(||json!(format!("pack/{}/{i}",text(&flow["fingerprint"]))), |c|c["stepIds"][i].clone());
        json!({"id":id,"name":step["name"],"lane":step["partOf"],"purpose":step["purpose"],"proof":step["proof"]})
    }).collect()
}

#[test]
fn only_the_compared_pack_can_supply_a_copy_or_restore_it() {
    let place = Place::new();
    let (program, builtin) = editable_pack(&place);
    let folder = place.path("packs/engineering");
    fs::create_dir_all(folder.parent().unwrap()).unwrap();
    fs::rename(&builtin, &folder).unwrap();
    // The moved program needs a manifest beside it to look here for the other packs.
    fs::create_dir(&builtin).unwrap();
    fs::write(builtin.join("pack.json"), "{}").unwrap();
    let file = folder.join("workflows/build-a-change/workflow.json");
    let original = fs::read(&file).unwrap();
    let mut pack: Value = serde_json::from_slice(&original).unwrap();
    pack["phases"][1]["steps"][0]["purpose"] = json!("Only from this folder.");
    fs::write(&file, pack.to_string()).unwrap();
    let host = Orchard::start_build(&program, &place, None);
    let project = host.add_project(&place);
    let save = "/api/workflow-copies/all";
    let a = host.fingerprint(BUILD_A_CHANGE);
    let saved = host.tap(save, &json!({"base":a,"compared":a,"restore":a}));
    let base = &saved[0]["flow"]["fingerprint"];
    assert_eq!(saved[0]["target"], a);
    let mut edit = edits_of(&host, Some(&saved[0]));
    edit.insert(
        4,
        json!({"name":"Read through","lane":"Build","purpose":"Read.","proof":"Report."}),
    );
    pack["phases"][1]["steps"].as_array_mut().unwrap().insert(2,json!({"name":"Read through","purpose":"Write.","proof":"Report.","skills":[],"readOnly":false}));
    fs::write(&file, pack.to_string()).unwrap();
    let b = host.fingerprint(BUILD_A_CHANGE);
    assert_ne!(a, b);
    for body in [
        json!({"base":base,"compared":a,"steps":edit}),
        json!({"base":base,"compared":a,"restore":b}),
        json!({"base":base,"compared":b,"restore":a}),
    ] {
        let (code, reason) = host.refused(save, &body);
        assert_eq!(code, 409, "{reason}");
        assert!(reason.contains("Compare"), "{reason}");
    }
    let updated = host.get("/api/workflow-copies");
    assert_eq!(updated[0]["target"], b);
    assert_eq!(updated[0]["flow"], saved[0]["flow"]);
    assert!(updated[0]["blocked"].is_null());
    let fork = format!("/api/workflow-copies/{project}");
    let copies = host.tap(&fork, &json!({"base":base,"compared":b,"restore":b}));
    let own = &copies[1];
    let mut collision = edits_of(&host, Some(own));
    assert_eq!(collision[4]["name"], "Read through");
    collision[4].as_object_mut().unwrap().remove("id");
    let (_, reason) = host.refused(
        &fork,
        &json!({"base":own["flow"]["fingerprint"],"compared":b,"steps":collision}),
    );
    assert!(reason.contains("Read through"), "{reason}");
    fs::remove_dir_all(&builtin).unwrap();
    fs::rename(&folder, &builtin).unwrap();
    fs::write(
        builtin.join("workflows/build-a-change/workflow.json"),
        original,
    )
    .unwrap();
    let blocked = host.get("/api/workflow-copies");
    assert!(blocked[0]["blocked"].is_string());
    assert!(blocked[1]["blocked"].is_string());
    assert_eq!(blocked[0]["flow"], saved[0]["flow"]);
    let make = format!("/api/projects/{project}/tasks");
    let task = json!({
        "title":"New","outcome":"Quiet","workflow":BUILD_A_CHANGE,
        "design":"## Outcome\n\nQuiet.","fingerprint":own["flow"]["fingerprint"]
    });
    assert_eq!(host.refused(&make, &task).0, 404);
    assert!(place.rows("SELECT id FROM tasks").is_empty());
    fs::rename(&builtin, &folder).unwrap();
    let available = host.get("/api/workflow-copies");
    assert!(available[1]["blocked"].is_null());
    assert_eq!(available[1]["flow"], own["flow"]);
    host.tap(&make, &task);
}

#[test]
fn a_preset_name_is_not_a_preset_and_optional_verify_stays_optional() {
    let place = Place::new();
    let (program, builtin) = editable_pack(&place);
    let file = builtin.join("workflows/build-a-change/workflow.json");
    let mut pack: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    pack["phases"][1]["steps"][1]["optional"] = json!("Only for this check.");
    pack["phases"][1]["steps"].as_array_mut().unwrap().insert(2,json!({"name":"Read through","purpose":"Inspect.","proof":"Report.","skills":[],"readOnly":true,"ownAgent":true,"model":"small"}));
    fs::write(&file, pack.to_string()).unwrap();
    let host = Orchard::start_build(&program, &place, None);
    let project = host.add_project(&place);
    let shared = "/api/workflow-copies/all";
    let supplied = host.fingerprint(BUILD_A_CHANGE);
    let mut edits = edits_of(&host, None);
    let required = edits.remove(4);
    assert!(
        host.refused(
            shared,
            &json!({"base":supplied,"compared":supplied,"steps":edits})
        )
        .1
        .contains("Read through")
    );
    edits.insert(4, required);
    let mut copy = host.tap(
        shared,
        &json!({"base":supplied,"compared":supplied,"steps":edits}),
    )[0]
    .clone();
    let fork = format!("/api/workflow-copies/{project}");
    for (i, path) in [shared, shared, fork.as_str(), fork.as_str()]
        .iter()
        .enumerate()
    {
        let mut steps = edits_of(&host, Some(&copy));
        if i == 0 {
            steps.remove(3);
        }
        steps[2]["purpose"] = json!(format!("Build {i}."));
        let all = host.tap(
            path,
            &json!({"base":copy["flow"]["fingerprint"],"compared":supplied,"steps":steps}),
        );
        copy = all.as_array().unwrap().last().unwrap().clone();
        assert_eq!(copy["flow"]["phases"][3]["name"], "Read through");
        assert_eq!(copy["flow"]["phases"][4]["name"], "Review");
    }
}

#[test]
fn a_repeated_agreement_uses_the_receipt_before_todays_steps() {
    let place = Place::new();
    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    host.add_lead(&project);
    let path = format!("/api/projects/{project}/accepts");
    let mut set = accepts(&host, BUILD_A_CHANGE, &["Verify"]);
    set["requestId"] = json!(new_id());
    let first = host.tap(&path, &set);
    let mut steps = edits_of(&host, None);
    steps.push(json!({"name":"Read through","lane":"Build","purpose":"Read.","proof":"Report."}));
    let base = &set["fingerprint"];
    host.tap(
        "/api/workflow-copies/all",
        &json!({"base":base,"compared":base,"steps":steps}),
    );
    let again = host.tap(&path, &set);
    assert_eq!(
        first["settings"][0]["number"],
        again["settings"][0]["number"]
    );
    assert_eq!(again["settings"][0]["since"], "changed");
    for field in ["fingerprint", "phases"] {
        let mut other = set.clone();
        other[field] = if field == "phases" {
            json!([])
        } else {
            json!("changed")
        };
        host.refused(&path, &other);
    }
    assert_eq!(
        place
            .rows("SELECT CAST(number AS TEXT) FROM who_accepts")
            .len(),
        1
    );
}

#[test]
fn an_agreement_lost_before_the_upgrade_is_still_the_same_tap() {
    let place = Place::new();
    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    host.add_lead(&project);
    let path = format!("/api/projects/{project}/accepts");
    let mut taps = vec![];
    for previous in [None, Some(1)] {
        for (index, workflow) in [BUILD_A_CHANGE, SMALL_CHANGE].into_iter().enumerate() {
            let mut set = accepts(&host, workflow, &["Verify"]);
            set["requestId"] = json!(new_id());
            if let Some(n) = previous {
                set["was"] = json!({"number":n+index,"ended":false});
            }
            host.tap(&path, &set);
            taps.push(set);
        }
    }
    host.stop();
    // The earlier Host recorded only the workflow ID here and hashed the snapshot itself.
    place.rows("UPDATE commands SET what=json_set(what,'$[2][0]',json_extract(what,'$[2][0][0]')) WHERE json_extract(what,'$[0]')='who accepts'");
    place.rows("UPDATE who_accepts SET snapshot=json_set(snapshot,'$.packVersion','0.1.0') WHERE number<=2");
    let snapshots = place.rows("SELECT snapshot FROM who_accepts ORDER BY number");
    assert_ne!(snapshots[0], snapshots[2]);
    for (set, snapshot) in taps.iter_mut().zip(&snapshots) {
        set["fingerprint"] = json!(orchard_host::hash(snapshot));
    }
    place.rows("DROP TABLE workflow_versions");
    let version = place.rows("SELECT CAST(user_version-1 AS TEXT) FROM pragma_user_version");
    place.rows(&format!("PRAGMA user_version={}", version[0]));
    let host = Orchard::start(&place);
    let before = host.get(&path);
    let saved = || place.rows("SELECT CAST(number AS TEXT) FROM who_accepts ORDER BY number");
    assert_eq!(saved(), ["1", "2", "3", "4"]);
    for (i, tap) in taps.into_iter().enumerate() {
        assert_eq!(host.tap(&path, &tap), before);
        for (field, value) in [
            ("phases", json!([])),
            (
                "fingerprint",
                json!(orchard_host::hash(&snapshots[(i + 2) % 4])),
            ),
            ("leadAccountId", json!("other")),
        ] {
            let mut changed = tap.clone();
            changed[field] = value;
            assert_eq!(host.refused(&path, &changed).0, 400);
        }
    }
    assert_eq!(saved(), ["1", "2", "3", "4"]);
    assert_eq!(host.get(&path), before);
}

#[test]
fn a_proposal_keeps_its_provider_when_another_pack_takes_its_name() {
    for external in [true, false] {
        let place = Place::new();
        let (program, builtin) = editable_pack(&place);
        let folder = place.path("packs/engineering");
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        let supply_folder = || {
            fs::rename(&builtin, &folder).unwrap();
            fs::create_dir(&builtin).unwrap();
            fs::write(builtin.join("pack.json"), "{}").unwrap();
            let file = folder.join("workflows/build-a-change/workflow.json");
            let mut pack: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            pack["phases"][1]["steps"][0]["purpose"] = json!("Only from the folder.");
            fs::write(&file, pack.to_string()).unwrap();
        };
        let file = builtin.join("workflows/build-a-change/workflow.json");
        let original = fs::read(&file).unwrap();
        if external {
            supply_folder();
        }
        place.script("lead", "hang\n");
        let host = Orchard::start_build(&program, &place, None);
        let project = host.add_project_with(&place, &json!([]));
        let a = host.fingerprint(BUILD_A_CHANGE);
        let copies = host.tap(
            "/api/workflow-copies/all",
            &json!({"base":a,"compared":a,"restore":a}),
        );
        host.add_lead(&project);
        host.tap(&format!("/api/projects/{project}/lead/messages"),&json!({
            "text":"Make a bell.","accountId":STAND_IN,"signedIn":STAND_IN,"generation":0,"working":false,"newest":0
        }));
        let lead = lead_at_work(&place);
        call(&place,&lead,"propose_tasks",&json!({"why":"One task.","tasks":[{
            "key":"bell","title":"Bell","outcome":"It rings.","workflow":BUILD_A_CHANGE,
            "fingerprint":copies[0]["flow"]["fingerprint"],"waits":[],"brief":{"text":"## Outcome\n\nIt rings.","accept":true}
        }]})).unwrap();
        let saved = || {
            host.get(&format!("/api/projects/{project}/proposals"))[0]["tasks"][0]["workflow"]
                .clone()
        };
        let before = saved();
        assert_eq!(
            before["packFrom"],
            if external { "folder" } else { "orchard" }
        );
        assert_eq!(
            before["phases"][2]["purpose"] == "Only from the folder.",
            external
        );
        if external {
            fs::remove_dir_all(&builtin).unwrap();
            fs::rename(&folder, &builtin).unwrap();
            fs::write(&file, original).unwrap();
        } else {
            supply_folder();
        }
        let after = saved();
        assert!(after["stale"].is_string());
        assert_eq!(after["phases"], before["phases"]);
        assert_eq!(after["packFrom"], before["packFrom"]);
    }
}
