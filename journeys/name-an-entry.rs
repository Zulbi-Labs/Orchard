// Guards rights: an action answers only an entry that is there
// Runs with: none
// In Orchard: yes
//! An action answers what somebody wrote outside. The owner and an agent name it out of the reading that
//! they saw, and Orchard asks the program nothing about one that is not there.

mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod switch;

use std::fs;

use program::*;
use serde_json::{Value, json};
use switch::*;

/// The example with an input that names a remark, and two remarks in the file.
fn remarked() -> Outside {
    let outside = Outside::new();
    outside.rewrite("artifact-type.json", |text| {
        let input = "\"startsWith\": \"percent\" }";
        let about = r#""startsWith": "percent" }, { "name": "about", "title": "Because of", "type": "text", "optional": true, "entries": ["remark"] }"#;
        text.replacen(input, about, 1)
    });
    remarks(&outside, &["r1", "r2"]);
    outside
}

fn remarks(outside: &Outside, there: &[&str]) {
    let remark =
        |id: &&str| json!({"id": id, "by": {"id": "kim", "name": "Kim"}, "text": "Too many"});
    let all: Vec<_> = there.iter().map(remark).collect();
    outside.change("new-menu", |switch| switch["remarks"] = all.into());
}

fn because_of(host: &Orchard, artifact: &Value, percent: u32, id: &str) -> Value {
    let mut yes = to(host, artifact, percent);
    let input = yes["input"].as_array_mut().unwrap();
    input.push(json!({"name": "about", "value": id}));
    yes
}

fn acts(outside: &Outside) -> usize {
    outside.asked().iter().filter(|one| *one == "act").count()
}

#[test]
fn the_owner_acts_only_on_an_entry_that_is_there() {
    let outside = remarked();
    let host = Orchard::start(&outside.place);
    let task = a_task(&host, &outside);
    agree(&host);
    let input = &shown(&host)["actions"][0]["input"][1];
    assert_eq!(input["entries"], json!(["Remark"]), "{input}");
    let artifact = link(&host, &outside, "new-menu", &task);
    let sort = &artifact["entries"][0]["sort"];
    assert_eq!(*sort, input["entries"][0], "the page can compare them");

    let act = at(&artifact, "/act");
    let (status, why) = host.refused(&act, &because_of(&host, &artifact, 20, "r9"));
    assert!(
        status == 409 && why.contains("Because of names nothing"),
        "{status} {why}"
    );
    let done = host.tap(&act, &because_of(&host, &artifact, 20, "r1"));
    assert_eq!(done["state"], "did", "{done}");

    // Somebody took it away meanwhile. The version is the same, so only this can notice it.
    remarks(&outside, &["r2"]);
    let artifact = look(&host, &artifact);
    let ran = acts(&outside);
    let mut yes = because_of(&host, &artifact, 30, "r1");
    assert_eq!(host.refused(&act, &yes).0, 409);
    assert_eq!(acts(&outside), ran, "its program was asked");
    yes["input"].as_array_mut().unwrap().pop();
    assert_eq!(host.tap(&act, &yes)["state"], "did", "it is optional");
    host.stop();
}

#[test]
fn an_agent_names_one_that_it_read_and_a_rule_looks_whether_it_is_still_there() {
    let outside = remarked();
    outside.place.script("implement", "write a.txt One\nhang\n");
    let host = Orchard::start(&outside.place);
    let project = host.add_project(&outside.place);
    let task = host.add_task(&project, "New menu");
    agree(&host);
    let artifact = link(&host, &outside, "new-menu", &task);
    let run = host.start_phase(&task, "Implement");
    let run = phase(&run, "Implement");
    let ask = |tool: &str, given: Value| call(&outside.place, run, tool, &given);
    let read = json!({"artifact": artifact["id"], "look": true});
    let there = ask("read_artifact", read).unwrap();
    let entry = &there["saidByOthers"]["entries"][0];
    let input = &there["actions"][0]["input"][1];
    assert_eq!(input["entries"], json!([entry["sort"]]), "{input}");

    let propose = |id: &Value, percent: &str| {
        let input = json!([{"name": "percent", "value": percent}, {"name": "about", "value": id}]);
        let wanted = json!({
            "artifact": artifact["id"], "action": "set_percent", "input": input,
            "reading": there["reading"], "why": "They asked for it.",
        });
        ask("propose_action", wanted)
    };
    let why = propose(&json!("r9"), "20").unwrap_err();
    assert!(
        why.contains("Because of names nothing") && why.contains("`id`"),
        "{why}"
    );
    let draft = propose(&entry["id"], "20").unwrap();
    assert_eq!(draft["state"], "asks", "{draft}");
    let no = format!("/api/actions/{}/decline", text(&draft["id"]));
    host.tap(&no, &json!({}));

    let rule = json!({"kindId": "example/switch-file", "action": "set_percent", "who": "worker",
        "conditions": [], "input": [], "shown": shown(&host)["shown"], "number": 0});
    host.tap(&format!("/api/projects/{project}/rules"), &rule);
    allow_changes(&host, &artifact, &task);
    assert_eq!(propose(&json!("r1"), "25").unwrap()["state"], "did");
    // Nobody has looked since, so only the look right before it can notice.
    let there = ask(
        "read_artifact",
        json!({"artifact": artifact["id"], "look": true}),
    )
    .unwrap();
    let ran = acts(&outside);
    fs::write(
        outside.file("new-menu"),
        json!({"title": "new-menu", "on": true, "percent": 25, "owner": "running"}).to_string(),
    )
    .unwrap();
    let wanted = json!({
        "artifact": artifact["id"], "action": "set_percent", "reading": there["reading"], "why": "Again.",
        "input": [{"name": "percent", "value": "30"}, {"name": "about", "value": "r2"}],
    });
    let left = ask("propose_action", wanted).unwrap();
    assert_ne!(left["state"], "did", "{left}");
    assert_eq!(acts(&outside), ran);
    host.stop();
}

#[test]
fn a_kind_proposes_nothing_about_an_entry_that_is_not_there() {
    let outside = remarked();
    outside.rewrite("main.mjs", |text| {
        let one = "input: { percent: 10 }";
        let two = "input: { percent: 10, about: \"r1\" }, why: \"Kim asked.\" }, \
                   { action: \"set_percent\", input: { percent: 5, about: \"r9\" }";
        text.replacen(one, two, 1)
    });
    let place = &outside.place;
    place.script(
        "implement",
        "append notes.txt x\ncall finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n",
    );
    let host = Orchard::start(place);
    let task = a_task(&host, &outside);
    agree(&host);
    let artifact = link(&host, &outside, "new-menu", &task);
    host.start_phase(&task, "Implement");
    host.until_status(&task, "Implement", "result");
    host.accept(&task, "Implement", true);
    let shown = until("proposed", || {
        let now = host.get(&at(&artifact, ""));
        (now["actions"][0]["state"] == "asks").then_some(now)
    });
    let drafts: Vec<_> = (shown["actions"].as_array().unwrap().iter())
        .map(|one| &one["input"][0]["value"])
        .collect();
    assert_eq!(drafts, ["r1"], "{shown}");
    host.stop();
}

/// A busy source gives only its newest ones, and an old question can still wait for its answer.
#[test]
fn an_old_entry_can_be_answered_until_a_whole_reading_leaves_it_out() {
    let outside = remarked();
    outside.rewrite("main.mjs", |text| {
        text.replace("test, last, ...own", "test, last, cut, ...own")
            .replace("reading: {", "reading: { more: file.all.cut === true,")
    });
    outside.place.script("implement", "write a.txt One\nhang\n");
    let host = Orchard::start(&outside.place);
    let task = a_task(&host, &outside);
    agree(&host);
    let artifact = link(&host, &outside, "new-menu", &task);
    let new: Vec<_> = (0..200).map(|n| format!("n{n}")).collect();
    remarks(&outside, &new.iter().map(|id| &**id).collect::<Vec<_>>());
    outside.change("new-menu", |switch| switch["cut"] = true.into());
    let now = look(&host, &artifact);
    let shows = |now: &Value, id: &str| {
        let entries = now["entries"].as_array().unwrap();
        entries.iter().any(|one| one["id"] == id)
    };
    assert!(shows(&now, "n199") && !shows(&now, "r1"));

    let run = host.start_phase(&task, "Implement");
    let run = phase(&run, "Implement");
    let wanted = json!({
        "artifact": artifact["id"], "action": "set_percent", "reading": now["reading"], "why": "Kim asked.",
        "input": [{"name": "percent", "value": "20"}, {"name": "about", "value": "r1"}],
    });
    let draft = call(&outside.place, run, "propose_action", &wanted).unwrap();
    assert_eq!(draft["state"], "asks", "{draft}");
    let now = host.get(&at(&artifact, ""));
    assert!(shows(&now, "r1"), "the owner reads what a draft is about");
    let act = at(&artifact, "/act");
    let mut yes = because_of(&host, &now, 20, "r1");
    yes["proposal"] = draft["id"].clone();
    assert_eq!(host.tap(&act, &yes)["state"], "did");

    outside.change("new-menu", |switch| switch["cut"] = false.into());
    let now = look(&host, &artifact);
    let (status, why) = host.refused(&act, &because_of(&host, &now, 30, "r1"));
    assert!(status == 409 && why.contains("gone"), "{status} {why}");
    host.stop();
}
