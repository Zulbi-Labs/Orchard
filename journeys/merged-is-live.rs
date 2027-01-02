// Guards rights: an agent reads only the answer about its own task
// Runs with: outside, artifact-types
// In Orchard: no, A local port, and to start a sandbox for a project's checks, and Node
//! Merged is not live. A small artifact type of a stranger says what a place contains, and Orchard asks it about
//! the merges of the linked tasks. A folder stands in for GitHub.

#[allow(dead_code)]
mod opening;
mod places;
mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod sending;

use std::fs;

use opening::*;
use places::*;
use program::*;
use sending::*;
use serde_json::{Value, json};

/// The answers for each task: the change, and whether it is there.
fn contains(artifact: &Value) -> Vec<(&str, &str, &str)> {
    let all = artifact["contains"].as_array().unwrap().iter();
    all.map(|one| {
        (
            text(&one["taskId"]),
            text(&one["version"]),
            text(&one["is"]),
        )
    })
    .collect()
}

/// The owner sends the work and merges it with its artifact. Gives what was sent.
fn merge(desk: &Desk, orchard: &Orchard, task: &str) -> Value {
    let path = pull_request(task);
    orchard.tap(&path, &send_all(&orchard.get(&path)));
    until("it is linked", || {
        !orchard.task(task)["pullRequest"]["artifactId"].is_null()
    });
    let sent = orchard.task(task)["pullRequest"].clone();
    let artifact = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    until("it was read", || orchard.get(&artifact)["reading"] != 0);
    let there = desk.there.canonicalize().unwrap();
    fs::write(desk.github.join("kind-squashes"), there.to_str().unwrap()).unwrap();
    let there = orchard.get(&artifact);
    let mut can = there["can"].as_array().unwrap().iter();
    let merge = can.find(|one| one["name"] == "merge").unwrap();
    let yes = json!({ "action": "merge", "input": [], "version": there["version"],
        "reading": there["reading"], "shown": merge["shown"] });
    let done = orchard.tap(&format!("{artifact}/act"), &yes);
    assert_eq!(done["state"], "did", "{done}");
    sent
}

fn news(task: &Value, list: &str) -> Vec<String> {
    let mut all = task["artifacts"].as_array().unwrap().iter();
    let place = all.find(|one| one["artifact"]["kindId"] == PLACE).unwrap();
    let all = place[list].as_array().unwrap().iter();
    all.map(|one| text(&one["event"]).to_owned()).collect()
}

#[test]
fn a_place_says_whether_the_merge_of_a_task_is_there() {
    let desk = Desk::new();
    add_places(&desk.place);
    // Nothing comes just because it is time to look around again.
    let seldom = ("ORCHARD_LIMITS", "look around=600000");
    let orchard = Orchard::start_as(&desk.place, Some(seldom));
    agree(&orchard);
    agree_to(&orchard, PLACE);
    let (project, task) = finished_task(&orchard, &desk.place);
    let other = orchard.add_task(&project, "Bells");
    let file = desk.place.path("shop.json");
    let at = file.to_str().unwrap();
    let runs = |version: &str, has: &[&str]| {
        let says = json!({ "version": version, "has": has });
        fs::write(&file, says.to_string()).unwrap();
    };
    runs("v1", &[]);
    let place = link_place(&orchard, at, &task);
    assert_eq!(link_place(&orchard, at, &other), place);
    let look = || orchard.tap(&format!("{place}/look"), &json!({}));
    assert_eq!(look()["contains"], json!([]), "nothing was merged yet");

    // The owner merges the work, and GitHub makes a commit of its own of it.
    let sent = merge(&desk, &orchard, &task);
    let merged = desk.head("main");
    assert_ne!(sent["commit"], json!(merged));
    until("the merge is known, and the task done", || {
        orchard.get(&place)["contains"] != json!([]) && orchard.task(&task)["stage"] == "done"
    });
    let before = orchard.get(&place);
    // Without another look nobody can tell.
    let of_task = |is| vec![(&*task, &*merged, is)];
    if contains(&before) != of_task("no") {
        assert_eq!(contains(&before), of_task("cannot_tell"), "{before}");
    }
    let there = look();
    assert_eq!(contains(&there), of_task("no"), "{there}");
    assert_eq!(there["contains"][0]["says"], "It runs v1.");
    let asked = fs::read_to_string(format!("{at}.asked")).unwrap();
    let asked = asked.lines().last().unwrap().to_owned();
    assert_eq!(asked, json!([merged]).to_string());

    runs("v2", &[&merged]);
    assert_eq!(contains(&look()), of_task("yes"));
    // The task is finished, so this waits beside it and asks nobody for anything.
    let on_home = |host: &Orchard| {
        let inbox = host.get("/api/inbox");
        inbox["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|one| one["taskId"] == task && one["kind"] == "news")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(on_home(&orchard).is_empty());
    let done = orchard.task(&task);
    assert_eq!(news(&done, "waiting"), ["change.arrived"], "{done:#}");
    assert_eq!(news(&orchard.task(&task), "held"), [""; 0]);
    for list in ["waiting", "held"] {
        assert_eq!(news(&orchard.task(&other), list), [""; 0], "not theirs");
    }

    // Nobody can read it. The older yes is none.
    fs::write(&file, "?").unwrap();
    assert_eq!(contains(&look()), of_task("cannot_tell"));
    runs("v1", &[]);
    let back = look();
    assert_eq!(contains(&back), of_task("no"));
    assert_eq!(news(&orchard.task(&task), "held"), ["change.left"]);
    assert_eq!(news(&orchard.task(&other), "held"), [""; 0]);
    let first = on_home(&orchard);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["section"], "needs_you");
    assert_eq!(first[0]["detail"], "One piece of news waits for you.");
    runs("v3", &[&merged]);
    assert_eq!(contains(&look()), of_task("yes"));
    runs("v1", &[]);
    assert_eq!(contains(&look()), of_task("no"));
    orchard.stop();

    // Stand in for a failed request arriving after the rollback on the same link.
    desk.place.sql(
        "UPDATE artifact_news SET event='request.failed', says='The request failed.', at=at+1000
        WHERE seq=(SELECT max(seq) FROM artifact_news WHERE event='change.left')",
    );
    let orchard = Orchard::start_as(&desk.place, Some(seldom));
    let done = orchard.task(&task);
    assert_eq!(news(&done, "held"), ["change.left", "request.failed"]);
    let link = done["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["artifact"]["kindId"] == PLACE)
        .unwrap();
    let mixed = on_home(&orchard);
    assert_eq!(mixed.len(), 1);
    assert_eq!(mixed[0]["detail"], "2 pieces of news wait for you.");
    assert_eq!(mixed[0]["at"], link["held"][0]["at"]);
    assert_eq!(mixed[0]["at"], first[0]["at"]);
    let path = format!("/api/links/{}/news", text(&link["linkId"]));
    orchard.tap(
        &path,
        &json!({"news": [link["held"][1]["id"]], "send": false}),
    );
    assert_eq!(on_home(&orchard), first);
    let pause = format!("/api/projects/{project}/pause");
    orchard.tap(&pause, &json!({"newest": orchard.get(&pause)["newest"]}));
    assert_eq!(on_home(&orchard)[0]["section"], "paused");
    assert_eq!(news(&orchard.task(&task), "held"), ["change.left"]);
    orchard.tap(
        &path,
        &json!({"news": [link["held"][0]["id"]], "send": false}),
    );
    assert!(news(&orchard.task(&task), "held").is_empty());
    assert!(on_home(&orchard).is_empty());
    orchard.stop();
}

/// It gets the answer as a fact, and none of the words of others that it rests on.
#[test]
fn an_agent_reads_only_what_is_there_of_its_own_task() {
    let desk = Desk::new();
    add_places(&desk.place);
    let orchard = Orchard::start(&desk.place);
    agree_to(&orchard, PLACE);
    let project = orchard.add_project_with(&desk.place, &json!([]));
    let [mine, other] = ["Alarms", "Bells"].map(|title| orchard.add_task(&project, title));
    let file = desk.place.path("shop.json");
    fs::write(
        &file,
        json!({"version": "v2", "has": ["c1", "c2"]}).to_string(),
    )
    .unwrap();
    let at = file.to_str().unwrap();
    let place = link_place(&orchard, at, &mine);
    link_place(&orchard, at, &other);
    for (task, commit) in [(&mine, "c1"), (&other, "c2")] {
        desk.place.merged(task, commit);
    }
    desk.place.script("implement", "hang\n");
    let run = orchard.start_phase(&mine, "Implement");
    let run = phase(&run, "Implement");
    let id = place.rsplit('/').next().unwrap();
    let read = json!({ "artifact": id, "look": true });
    let there = call(&desk.place, run, "read_artifact", &read).unwrap();
    let expected = json!([{ "task": mine, "version": "c1", "is": "yes" }]);
    assert_eq!(there["contains"], expected, "{there}");
    let names = there["events"].as_array().unwrap().iter();
    let names: Vec<_> = names.map(|one| text(&one["event"])).collect();
    assert!(names.contains(&"change.arrived") && names.contains(&"change.left"));
    orchard.stop();
}
