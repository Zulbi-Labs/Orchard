//! A draft from a design, and the same change ready for its owner's decision.

use std::fs;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::{opening::*, program::*, sending::*};
use serde_json::{Value, json};

pub fn may_draft(task: &str) -> String {
    format!("/api/tasks/{task}/may-draft")
}

/// The approval with everything on screen, and the yes to a draft beside it.
pub fn yes(orchard: &Orchard, task: &str) -> Value {
    let may = orchard.get(&may_draft(task));
    assert_eq!(may["why"], Value::Null, "{may:#}");
    let mut body = with_id(&approval(&orchard.task(task)));
    body["drafts"] = json!({ "says": may["says"], "shown": may["shown"] });
    body
}

pub fn approve(task: &str) -> String {
    format!("/api/tasks/{task}/approve")
}

/// A task whose design is approved together with that.
pub fn drafts(orchard: &Orchard, project: &str, title: &str) -> String {
    let task = orchard.draft_task(project, title, SMALL_CHANGE, DESIGN);
    let now = orchard.tap(&approve(&task), &yes(orchard, &task));
    assert!(now["drafts"]["says"].is_string(), "{now:#}");
    task
}

pub fn hands_in(orchard: &Orchard, task: &str) -> Value {
    orchard.start_phase(task, "Implement");
    result(orchard, task)
}

/// What the first phase handed in now.
pub fn result(orchard: &Orchard, task: &str) -> Value {
    let now = orchard.until_status(task, "Implement", "result");
    phase(&now, "Implement")["result"].clone()
}

/// This result is there as a draft that nobody accepted yet.
pub fn has(desk: &Desk, orchard: &Orchard, task: &str, result: &Value) -> Value {
    let began = Instant::now();
    loop {
        let now = orchard.task(task);
        let (sent, wish) = (&now["pullRequest"], &now["wish"]);
        if sent["state"] == "opened" && sent["work"] == result["commit"] {
            break;
        }
        let late = began.elapsed() > Duration::from_secs(60);
        assert!(!late, "the draft has it: {sent:#}\n{wish:#}");
        sleep(Duration::from_millis(40));
    }
    let sent = desk.is_there_once(orchard, task);
    assert_eq!(
        (&sent["beforeYes"], &sent["draft"], &sent["resultId"]),
        (&json!(true), &json!(true), &result["id"]),
        "{sent:#}"
    );
    assert_eq!(link(orchard, &sent)["confirmed"], true, "{sent:#}");
    assert_eq!(orchard.task(task)["stage"], "open");
    sent
}

/// The same folder-backed service as the draft tests, with a comparison and the
/// two permissions that the pull request program asks before it writes.
pub fn reviewed_change() -> (Desk, Orchard, String, String, Hold) {
    reviewed_with(PASSES)
}

pub fn reviewed_with(check: &[&str]) -> (Desk, Orchard, String, String, Hold) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (host, stop) = reviewing(&desk);
    let project = project(&host, &desk, check);
    let task = drafts(&host, &project, "Alarms");
    let sent = has(&desk, &host, &task, &hands_in(&host, &task));
    host.accept(&task, "Implement", true);
    host.start_phase(&task, "Verify");
    host.until_status(&task, "Verify", "result");
    host.accept(&task, "Verify", true);
    host.start_phase(&task, "Review");
    host.until_status(&task, "Review", "result");
    host.until(&task, "Review", checks_ended);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    host.tap(&format!("{at}/look"), &json!({}));
    (desk, host, task, at, stop)
}

pub fn reviewing(desk: &Desk) -> (Orchard, Hold) {
    reviewing_held_at(desk, "a merge asks to send")
}

pub fn reviewing_held_at(desk: &Desk, points: &str) -> (Orchard, Hold) {
    let folder = desk.place.data().join("artifact-types/pull");
    let name = "orchard/pull-request";
    let manifest = folder.join("artifact-type.json");
    let mut kind: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    kind["name"] = name.into();
    kind["comparison"] = true.into();
    kind["icon"] = "pull_request".into();
    kind["draft"]["ends"] = "make_ready".into();
    kind["actions"][1]["name"] = "make_ready".into();
    for i in [0, 1] {
        kind["actions"][i]["didIt"] = true.into();
    }
    kind["actions"][0]["input"] = json!([
        {"name":"method","title":"Method","type":"choice","values":["squash","merge","rebase"]},
        {"name":"base","title":"Target","type":"text"}
    ]);
    for (field, of) in [
        ("base", "text"),
        ("merge_methods", "text"),
        ("merge", "text"),
        ("in_queue", "yes_no"),
        ("auto_merge", "yes_no"),
    ] {
        kind["fields"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":field,"title":field,"type":of}));
    }
    kind["fields"].as_array_mut().unwrap().push(json!({
        "name":"checks", "title":"Checks", "type":"choice",
        "values":["none", "waiting", "passed", "failed"], "perVersion":true
    }));
    kind["merge"]["noChecks"] = json!([{"field":"checks","is":"none"}]);
    kind["actions"][0]["later"] = json!({
        "happened":[{"field":"state","is":"merged"}],
        "failed":[{"field":"in_queue","is":false},{"field":"state","is":"open"}]
    });
    kind["fields"][0]["values"] = json!(["open", "closed", "merged"]);
    fs::write(manifest, kind.to_string()).unwrap();
    let file = folder.join("main.mjs");
    let repository = json!(desk.there);
    let source=fs::read_to_string(&file).unwrap().replace("against: 0,",r#"base: one.base.ref, merge_methods: "squash", merge: "ready", in_queue: one.in_queue ?? false, auto_merge: false, against: 0,"#)
        .replace("checked: true", r#"checked: (one.checks ?? "passed") === "passed", checks: one.checks ?? "passed""#)
        .replace("entries: [], data: {}",r#"entries: [], data: {account:"kim"}"#)
        .replace("  case \"act\":", &format!(r#"  case "comparison":
    const pr = all().find(one => asked.artifact.id === "node-" + one.number);
    const git = (...args) => execFileSync("git", ["--git-dir", {repository}, ...args], {{encoding:"utf8"}}).trim();
    const tip = git("rev-parse", "refs/heads/" + pr.base.ref);
    const from = git("merge-base", tip, pr.head.sha);
    say({{comparison:{{repository:"tide/timer",number:pr.number,head:pr.head.sha,base:pr.base.ref,tip,from,queue:false}}}});
    break;
  case "did_it":
    say(all().some(one => asked.artifact.id === "node-" + one.number && one.state === "merged") ? {{did:{{says:"Merged."}}}} : {{unsure:"Still looking."}});
    break;
  case "act":
    if (!asked.comparison) appendFileSync(here("by-rule"), asked.action + "\n");
    if (is("breaks")) process.exit(3);
    say({{prepareMerge:true}});
    if (!line().ready) {{say({{refused:"No."}});break;}}
    if (is("refuse")) {{say({{refused:"No."}});break;}}"#))
        .replace("({ ...one, draft: false })", r#"("node-" + one.number === asked.artifact.id ? { ...one, draft: false } : one)"#)
        .replace("asked.action === \"ready\"", "asked.action === \"make_ready\"")
        .replace("    say({ did: { says: asked.action",r#"    if (asked.action === "merge") {
      if (is("queue")) {
        writeFileSync(here("all"),JSON.stringify(all().map(one=>"node-"+one.number === asked.artifact.id ? {...one,in_queue:true}:one)));
        say({did:{says:"In line.",asked:true}});
        break;
      }
      writeFileSync(here("all"),JSON.stringify(all().map(one=>"node-"+one.number === asked.artifact.id ? {...one,state:"merged"}:one)));
      writeFileSync(here("kind-done"),"");
      if (is("wait")) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 30000);
    }
    say({ did: { says: asked.action"#);
    fs::write(file, source).unwrap();
    // The built-in pull request program comes from beside the executable.
    // An artifact type added under the data folder cannot replace it.
    let home = desk.place.path("build");
    let program = home.join("orchard");
    fs::create_dir_all(home.join("artifact-types")).unwrap();
    written_program::copy_program(&own(env!("CARGO_BIN_EXE_orchard")), &program);
    let built = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for part in ["packs", "extensions"] {
        let status = std::process::Command::new("cp")
            .arg("-R")
            .arg(built.join(part))
            .arg(&home)
            .status()
            .unwrap();
        assert!(status.success());
    }
    fs::rename(folder, home.join("artifact-types/pull-request")).unwrap();
    if desk.place.path("flags.json").exists() {
        assert!(
            std::process::Command::new("cp")
                .arg("-R")
                .arg(built.join("artifact-types/flag-file"))
                .arg(home.join("artifact-types"))
                .status()
                .unwrap()
                .success()
        );
    }
    let (at, stop) = Hold::at(&desk.place, points);
    let host = Orchard::start_with(&program, &desk.place, &[("ORCHARD_HOLD_AT", &at)]);
    agree_to(&host, name);
    (host, stop)
}
