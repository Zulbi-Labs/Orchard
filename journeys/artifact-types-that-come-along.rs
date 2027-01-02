// Guards rights: an action with the real artifact types needs its tap
// Runs with: none
// In Orchard: yes
//! The artifact types that come with Orchard, each through the real Host: what it finds, its reading, its news
//! and an action with one tap. Everything outside is a file or an answer that was recorded.

mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod switch;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};

use orchard_packs::outside::{Exchange, Outside as Recorded};
use program::*;
use serde_json::{Value, json};
use switch::{at, events, field, look, until};

fn of_orchard(what: &str) -> String {
    format!("{}/../../artifact-types/{what}", env!("CARGO_MANIFEST_DIR"))
}

/// Agrees to the files that the page shows. Gives what the page knows of the artifact type.
fn agree(host: &Orchard, kind: &str) -> Value {
    let all = host.get("/api/kinds");
    let mut all = all["attached"].as_array().unwrap().iter();
    let shown = all.find(|one| one["id"] == kind).expect("it is there");
    let to = format!("/api/kinds/{}/agree", kind.replace('/', "%2F"));
    host.tap(&to, &json!({ "shown": shown["shown"] }));
    shown.clone()
}

fn link(host: &Orchard, kind: &str, text_of: &str, task: &str) -> Value {
    let found = host.get(&format!("/api/artifacts/find?text={text_of}"));
    let one = &found["found"][0];
    assert_eq!(one["kindId"], kind, "{found}");
    host.tap(
        "/api/artifacts",
        &json!({"kindId": kind, "theirs": one["theirs"], "taskId": task, "role": "Its result",
            "wants": []}),
    )
}

/// The answers of GitHub in one step of a case of the artifact type.
fn answers(case: &str, step: usize) -> Vec<Exchange> {
    let case = fs::read(of_orchard(&format!("pull-request/cases/{case}.json"))).unwrap();
    let case: Value = serde_json::from_slice(&case).unwrap();
    serde_json::from_value(case["steps"][step]["outside"].clone()).unwrap()
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for one in fs::read_dir(from).unwrap() {
        let one = one.unwrap();
        let to = to.join(one.file_name());
        if one.file_type().unwrap().is_dir() {
            copy(&one.path(), &to);
        } else {
            fs::copy(one.path(), to).unwrap();
        }
    }
}

#[test]
fn changed_deployment_reader_needs_a_fresh_approval() {
    const ID: &str = "cafe/deployment";
    let place = Place::new();
    let types = place.data().join("artifact-types");
    let folder = types.join("deployment");
    copy(of_orchard("deployment").as_ref(), &folder);
    for path in [&place.data(), &types] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let file = folder.join("artifact-type.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert!(manifest.get("share").is_none() && manifest.get("actions").is_none());
    manifest["name"] = json!(ID);
    fs::write(file, manifest.to_string()).unwrap();
    let host = Orchard::start(&place);
    let shown = || {
        host.get("/api/kinds")["attached"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["id"] == ID)
            .unwrap()
            .clone()
    };
    agree(&host, ID);
    let before = shown();
    assert!(before["agreedAt"].is_string());
    let reader = folder.join("github.mjs");
    let text = fs::read_to_string(&reader).unwrap();
    fs::write(reader, format!("{text}\n")).unwrap();
    let pending = shown();
    assert_ne!(before["shown"], pending["shown"]);
    assert!(pending.get("agreedAt").is_none());
    assert_eq!(pending["changed"], json!(["github.mjs"]));
    assert_eq!(pending["actions"], json!([]));
    assert_eq!(pending["uses"], json!([]));
    agree(&host, ID);
    let after = shown();
    assert!(after["agreedAt"].is_string());
    assert_eq!(after["changed"], json!([]));
    host.stop();
}

/// Orchard tells a program nothing of a stand-in. So this copy of the artifact type asks a file where it is,
/// and has a name of its own beside the one that comes along.
#[test]
fn a_pull_request_from_its_link_to_the_merge() {
    const KIND: &str = "cafe/pull-request";
    let place = Place::new();
    let kinds = place.data().join("artifact-types");
    copy(
        of_orchard("pull-request").as_ref(),
        &kinds.join("pull-request"),
    );
    for folder in [&place.data(), &kinds] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let proposal = kinds.join("proposal");
    fs::create_dir(&proposal).unwrap();
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/artifact/readings");
    for name in ["outside-git.json", "proposal.mjs"] {
        fs::copy(cases.join(name), proposal.join(name)).unwrap();
    }
    let sample: Value =
        serde_json::from_slice(&fs::read(proposal.join("outside-git.json")).unwrap()).unwrap();
    let mut manifest = sample["manifest"].clone();
    manifest["events"].as_array_mut().unwrap().push(json!({
        "name":"commented","says":"Someone commented.","when":{"entry":"comment"},"suggests":"batch"
    }));
    fs::write(proposal.join("artifact-type.json"), manifest.to_string()).unwrap();
    let counter = place.path("diff-reads");
    let access = place.path("access");
    fs::write(&access, "open").unwrap();
    let program = proposal.join("proposal.mjs");
    let script = fs::read_to_string(&program).unwrap().replace(
        "const copy = structuredClone(reading);",
        &format!(
            r#"
        if (item.diff) process.getBuiltinModule("node:fs").appendFileSync({}, "x");
        const access = readFileSync({}, "utf8");
        if (access === "source") {{ say({{ id, unknown: "Access refused.", denied: true }}); continue; }}
        if (access === "denied") {{ say({{ id, unknown: "No access." }}); continue; }}
        const copy = structuredClone(reading);
        if (access === "patch" && item.diff) copy.details.parts.diff = {{ status: "denied" }};
        if (access === "updated") copy.entries[0].text = "Labels only. Updated.";
        if (access === "mixed") {{
            copy.details.parts.discussion = {{ status: "denied" }};
            copy.details.parts.targets = {{ status: "denied" }};
            copy.entries = [];
        }}
        if (access === "different") copy.actsAs = "another";
    "#,
            json!(counter),
            json!(access)
        ),
    );
    fs::write(program, script).unwrap();
    let told = place.path("where-github-is");
    let rewrite = |file: &str, from: &str, to: &str| {
        let file = kinds.join("pull-request").join(file);
        let before = fs::read_to_string(&file).unwrap();
        assert_eq!(before.split(from).count(), 2, "{from}");
        fs::write(file, before.replace(from, to)).unwrap();
    };
    rewrite(
        "artifact-type.json",
        "\"orchard/pull-request\"",
        &json!(KIND).to_string(),
    );
    // Only the built-in program may ask for the one-time merge comparison.
    rewrite(
        "artifact-type.json",
        "\"comparison\": true",
        "\"comparison\": false",
    );
    let reads = format!(
        "process.getBuiltinModule(\"node:fs\").readFileSync({}, \"utf8\")",
        json!(told)
    );
    rewrite("github.mjs", "process.env.ORCHARD_OUTSIDE", &reads);
    let gh = "#!/bin/sh\ncase \"$*\" in 'auth token --hostname github.com') echo a-made-up-token ;; *) exit 1 ;; esac";
    // The folder that is first in the `PATH` of Orchard.
    fs::create_dir_all(place.path("tools")).unwrap();
    write_program(&place.path("tools/gh"), gh);

    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    let task = host.add_task(&project, "New menu");
    // Exactly these requests, and each once.
    let while_github = |says: Vec<Exchange>, does: &dyn Fn() -> Value| {
        let github = Recorded::open(says).unwrap();
        fs::write(&told, github.address()).unwrap();
        let answer = does();
        assert_eq!(github.close(), [""; 0], "{answer}");
        answer
    };

    let pull_type = agree(&host, KIND);
    let other = agree(&host, "sample/proposal");
    assert_eq!(pull_type["supports"]["family"], "change_request");
    assert_eq!(pull_type["supports"]["family"], other["supports"]["family"]);
    let both = [answers("find", 0), answers("life", 0)].concat();
    let url = "https://github.com/cafe/shop/pull/12";
    let artifact = while_github(both, &|| link(&host, KIND, url, &task));
    assert_eq!(artifact["title"], "New menu", "{artifact}");
    assert_eq!(artifact["link"], url);
    assert_eq!(*field(&artifact, "checks"), "waiting");
    let details =
        |one: &Value| serde_json::from_str::<Value>(one["details"].as_str().unwrap()).unwrap();
    assert!(details(&artifact)["parts"]["checks"]["items"].is_array());
    assert!(details(&artifact)["parts"].get("diff").is_none());
    let panel = &artifact["panel"]["address"];
    assert!(panel.is_string(), "{artifact}");

    let unread = |status: u16| {
        let outside = json!([{"method":"POST", "url":"https://api.github.com/graphql", "status":status, "body":{"message":"Unavailable"}}]);
        while_github(serde_json::from_value(outside).unwrap(), &|| {
            look(&host, &artifact)
        })
    };
    let outage = unread(503);
    assert_eq!(outage["details"], artifact["details"]);
    place.sql("UPDATE artifacts SET place_before='old/private'");
    assert_eq!(host.get(&at(&artifact, ""))["placeBefore"], "old/private");
    for status in [401, 503, 403, 404] {
        let denied = unread(status);
        assert!(denied.get("details").is_none(), "{status}");
        assert!(denied.get("panel").is_none());
        assert!(denied.get("place").is_none());
        assert!(denied.get("placeBefore").is_none());
        assert!(!denied.to_string().contains("old/private"));
        assert_eq!(denied["entries"], json!([]));
        assert_eq!(denied["news"], json!([]));
        assert!(!denied.to_string().contains("New menu"));
        assert!(!host.get("/api/artifacts").to_string().contains("New menu"));
    }
    place.sql("UPDATE artifacts SET place_before=NULL");
    let restored = while_github(answers("life", 0), &|| look(&host, &artifact));
    assert_eq!(restored["details"], artifact["details"]);
    // An unreadable source cannot disprove the last queue entry.
    place.sql("UPDATE artifacts SET fields=json_set(fields,'$.in_queue',json('true')), why='offline', why_since=1");
    let held = host.tap(&at(&artifact, "/hold"), &json!({}));
    assert_eq!(held["hold"]["underWay"], true, "the last queue entry");
    // The card can have moved since it shared an address with the queued pull request.
    place.sql("INSERT INTO artifacts(space,id,kind,theirs,title,link,changed_at)
        SELECT space,'card','local/card','12','Card','https://example.com/12',changed_at FROM artifacts LIMIT 1");
    place.sql(
        "INSERT INTO artifact_addresses(space,artifact,address)
        SELECT space,'card',address FROM artifact_addresses LIMIT 1",
    );
    let card = host.get("/api/artifacts/card");
    assert_eq!(
        card["hold"]["underWay"], true,
        "the queue at another address: {card}"
    );
    assert_eq!(card["hold"]["stopAt"], url);
    let cleared = while_github(answers("life", 0), &|| {
        host.tap(
            &at(&artifact, "/hold/end"),
            &json!({"number":held["hold"]["own"]["number"]}),
        )
    });
    assert_eq!(cleared["hold"]["underWay"], false);

    place.script("implement", "hang\n");
    let run = host.start_phase(&task, "Implement");
    let run = phase(&run, "Implement");
    let send = |tool, args: Value| call(&place, run, tool, &args).unwrap();
    send("get_brief", json!({}));
    send("take_messages", json!({}));
    let reading = while_github(answers("life", 0), &|| {
        send(
            "read_artifact",
            json!({"artifact":artifact["id"], "look":true}),
        )
    });
    let outcomes = [
        "checks_passed",
        "checks_failed",
        "checks_passed_some_skipped",
    ];
    let names = reading["events"].as_array().unwrap();
    for event in outcomes {
        assert!(names.iter().any(|one| one["event"] == event), "{names:?}");
    }
    send(
        "wait_for",
        json!({
            "note":"Read the checks again before deciding.",
            "on":[{"artifact":reading["artifact"],"reading":reading["reading"],"events":outcomes}]
        }),
    );
    host.until_status(&task, "Implement", "waits");

    let artifact = while_github(answers("life", 2), &|| look(&host, &artifact));
    assert_eq!(*field(&artifact, "checks"), "failed");
    assert!(events(&artifact).contains(&"checks_failed"), "{artifact}");
    // News settles for 30 seconds, and `act-on-an-artifact` waits for that.
    place.sql("UPDATE news_waits SET since=since-30000");
    place.sql("UPDATE artifact_news SET at=at-30000");
    let ended = until("the failed check ends the wait", || {
        let view = host.task(&task);
        let ended = phase(&view, "Implement")["waitsFor"]["ended"].is_string();
        ended.then_some(view)
    });
    assert!(phase(&ended, "Implement")["waitsFor"]["needsTap"].is_string());
    let waiting = host.task(&task)["artifacts"][0]["waiting"].clone();
    assert!(!waiting.as_array().unwrap().is_empty());

    let kinds = host.get("/api/kinds");
    let mut kinds = kinds["attached"].as_array().unwrap().iter();
    let shown = &kinds.find(|one| one["id"] == KIND).unwrap()["shown"];
    let merge = |artifact: &Value| {
        json!({"action": "merge", "version": artifact["version"], "reading": artifact["reading"], "shown": shown,
            "input": [{"name": "method", "value": "squash"}, {"name": "base", "value": "main"}]})
    };
    // GitHub merges no draft, and Orchard knows that it is one. So nobody asks GitHub.
    let path = at(&artifact, "/act");
    let (status, why) = host.refused(&path, &merge(&artifact));
    assert_eq!(status, 422, "{why}");
    assert!(why.contains("only if “Still a draft” is “no”"), "{why}");
    // An earlier answer about the same commit says it is ready. The draft and its failed checks stay.
    let old = while_github(answers("checks", 0), &|| look(&host, &artifact));
    assert_eq!(old["why"], orchard_store::OLDER);
    assert_eq!(old["reading"], artifact["reading"]);
    assert_eq!(*field(&old, "draft"), true);
    assert_eq!(*field(&old, "checks"), "failed");

    // The next commit is ready, and GitHub checks that very commit when merging.
    let artifact = while_github(answers("life", 8), &|| look(&host, &artifact));
    assert_eq!(artifact.get("why"), None);
    assert_ne!(artifact["version"], old["version"]);
    assert_eq!(*field(&artifact, "draft"), false, "{artifact}");
    let merge = merge(&artifact);
    // Before a merge Orchard looks once more, because somebody can have put it on hold since.
    let all = [answers("life", 8), answers("merge", 0), answers("life", 12)];
    let done = while_github(all.concat(), &|| host.tap(&path, &merge));
    assert_eq!(done["state"], "did", "{done}");
    assert_eq!(
        done["says"],
        "It is merged into main, as commit cccccccccc."
    );
    let artifact = host.get(&at(&artifact, ""));
    assert_eq!(artifact["version"], merge["version"]);
    assert_eq!(*field(&artifact, "state"), "merged");

    let second = host.add_task(&project, "Change two labels");
    let proposal = link(&host, "sample/proposal", "proposal:17", &second);
    assert_eq!(
        details(&proposal)["parts"]["targets"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(details(&proposal)["parts"].get("diff").is_none());
    let path = at(&proposal, "");
    let reading = &proposal["reading"];
    let link_id = proposal["links"][0]["id"].as_str().unwrap();
    let url = format!("{path}/diff?link={link_id}&reading={reading}");
    let before = host.get(&path);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| host.get(&url));
        let second = host.get(&url);
        assert_eq!(first.join().unwrap(), second);
        let part: Value = serde_json::from_str(second["part"].as_str().unwrap()).unwrap();
        assert_eq!(
            part,
            sample["answers"][0]["reading"]["details"]["parts"]["diff"]
        );
    });
    assert_eq!(fs::read_to_string(&counter).unwrap(), "x");
    fs::write(&access, "patch").unwrap();
    let withheld = host.get(&url);
    let part: Value = serde_json::from_str(withheld["part"].as_str().unwrap()).unwrap();
    assert_eq!(part, json!({"status":"denied"}));
    for state in ["denied", "different"] {
        fs::write(&access, state).unwrap();
        assert_ne!(host.try_get(&url).unwrap().0, 200);
        fs::write(&access, "open").unwrap();
        host.get(&url);
    }
    assert_eq!(fs::read_to_string(&counter).unwrap(), "xxxxxx");
    assert_ne!(
        host.try_get(&format!("{path}/diff?link=other&reading={reading}"))
            .unwrap()
            .0,
        200
    );
    assert_ne!(
        host.try_get(&format!("{path}/diff?link={link_id}&reading=0"))
            .unwrap()
            .0,
        200
    );
    let after = host.get(&path);
    for field in ["reading", "details", "news", "actions", "readAt"] {
        assert_eq!(after[field], before[field]);
    }
    fs::write(&access, "source").unwrap();
    let blocked = host.get(&url);
    let part: Value = serde_json::from_str(blocked["part"].as_str().unwrap()).unwrap();
    assert_eq!(part, json!({"status":"denied", "source":true}));
    // Each GET uses a fresh connection. Closing the first page cannot expose the saved reading.
    let hidden = host.get(&path);
    assert_eq!(hidden["reading"], before["reading"]);
    assert_eq!(hidden["readAt"], before["readAt"]);
    assert_eq!(hidden["state"], "unknown");
    assert_eq!(hidden["accessDenied"], true);
    assert!(hidden.get("details").is_none());
    assert_eq!(hidden["entries"], json!([]));
    assert_ne!(host.try_get(&url).unwrap().0, 200);
    assert_eq!(fs::read_to_string(&counter).unwrap(), "xxxxxxx");
    fs::write(&access, "denied").unwrap();
    look(&host, &proposal);
    assert!(host.get(&path).get("details").is_none());
    fs::write(&access, "open").unwrap();
    look(&host, &proposal);
    let restored = host.get(&path);
    assert_eq!(restored["details"], before["details"]);
    assert_eq!(restored["entries"][0]["text"], "Labels only.");
    fs::write(&access, "updated").unwrap();
    let updated = look(&host, &proposal);
    assert!(events(&updated).contains(&"commented"));
    assert!(
        updated["news"]
            .to_string()
            .contains("Labels only. Updated.")
    );
    fs::write(&access, "mixed").unwrap();
    let url = format!("{path}/diff?link={link_id}&reading={}", updated["reading"]);
    let mixed = host.get(&url);
    let part: Value = serde_json::from_str(mixed["part"].as_str().unwrap()).unwrap();
    assert_eq!(
        part["items"],
        sample["answers"][0]["reading"]["details"]["parts"]["diff"]["items"]
    );
    let check_hidden = || {
        let now = host.get(&path);
        for name in ["discussion", "targets"] {
            assert_eq!(details(&now)["parts"][name], json!({"status":"denied"}));
        }
        assert_eq!(
            details(&now)["parts"]["checks"],
            details(&before)["parts"]["checks"]
        );
        assert!(details(&now)["parts"].get("diff").is_none());
        assert_eq!(now["entries"], json!([]));
        assert!(!events(&now).contains(&"commented"));
        assert!(!host.task(&second).to_string().contains("Labels only."));
        now
    };
    let hidden = check_hidden();
    for field in ["reading", "actions", "readAt", "fields"] {
        assert_eq!(hidden[field], updated[field]);
    }
    assert_eq!(part["withheld"], json!(["discussion", "targets"]));
    look(&host, &proposal);
    assert_eq!(check_hidden()["reading"], updated["reading"]);
    fs::write(&access, "denied").unwrap();
    look(&host, &proposal);
    check_hidden();
    fs::write(&access, "updated").unwrap();
    let again = look(&host, &proposal);
    assert_eq!(again["entries"], updated["entries"]);
    assert_eq!(again["details"], updated["details"]);
    assert_eq!(again["news"], updated["news"]);
    host.stop();
}

/// The same with a source that needs no account, exactly as it comes along.
#[test]
fn a_flag_in_a_file_from_its_name_to_a_new_share() {
    const KIND: &str = "orchard/flag-file";
    let place = Place::new();
    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    let task = host.add_task(&project, "New menu");
    let folder = place.path("").canonicalize().unwrap();
    let flags = folder.join("flags.json");
    fs::copy(of_orchard("flag-file/example.json"), &flags).unwrap();

    let kind = agree(&host, KIND);
    let artifact = link(&host, KIND, &format!("{}%23menu", flags.display()), &task);
    assert_eq!(*field(&artifact, "percent"), 15, "{artifact}");
    assert_eq!(*field(&artifact, "state"), "on");

    let written = fs::read_to_string(&flags).unwrap();
    let off = written.replacen("\"ENABLED\"", "\"DISABLED\"", 1);
    fs::write(&flags, off).unwrap();
    let artifact = look(&host, &artifact);
    assert!(events(&artifact).contains(&"switched"), "{artifact}");

    let share = json!({"action": "set_share", "version": artifact["version"],
        "reading": artifact["reading"], "shown": kind["shown"],
        "input": [{"name": "variant", "value": "new"}, {"name": "percent", "value": 40}]});
    let done = host.tap(&at(&artifact, "/act"), &share);
    assert_eq!(done["state"], "did", "{done}");
    let now: Value = serde_json::from_slice(&fs::read(&flags).unwrap()).unwrap();
    let rule = &now["flags"]["menu"]["targeting"]["fractional"];
    assert_eq!(rule[1], json!(["new", 40]), "{now}");
    let artifact = host.get(&at(&artifact, ""));
    assert_eq!(*field(&artifact, "percent"), 40);

    switch::allow_changes(&host, &artifact, &task);
    // What a rule waits for is what the owner does now, so nobody waits for the next regular look.
    let rule = json!({"kindId": KIND, "action": "advance", "who": "by_itself",
        "conditions": [{"field": "state", "is": "on"}], "number": 0, "shown": kind["shown"],
        "input": [{"name": "variant", "is": "new"}, {"name": "percent", "is": 60}]});
    host.tap(&format!("/api/projects/{project}/rules"), &rule);
    let on = json!({"action": "switch", "version": artifact["version"], "shown": kind["shown"],
        "reading": artifact["reading"], "input": [{"name": "state", "value": "on"}]});
    assert_eq!(host.tap(&at(&artifact, "/act"), &on)["state"], "did");
    let began = Instant::now();
    until("advanced", || {
        let now = host.get(&at(&artifact, ""));
        (*field(&now, "percent") == 60).then_some(())
    });
    assert!(began.elapsed().as_secs() < 20, "only a regular look did it");
    host.stop();
}

/// Ten more of a hundred a day, but one file only by the owner.
#[test]
fn one_file_is_an_exception_from_what_happens_everywhere() {
    const KIND: &str = "orchard/flag-file";
    let place = Place::new();
    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    let task = host.add_task(&project, "New menu");
    let folder = place.path("").canonicalize().unwrap();
    let (shop, bank) = (folder.join("shop.json"), folder.join("bank.json"));
    for file in [&shop, &bank] {
        fs::copy(of_orchard("flag-file/example.json"), file).unwrap();
    }
    let kind = agree(&host, KIND);
    let [shop, bank] =
        [shop, bank].map(|file| link(&host, KIND, &format!("{}%23menu", file.display()), &task));

    let who = json!({"may": "by_itself", "everyHours": 24, "conditions": [{"field": "state", "is": "on"}], "input": {"variant": {"is": "new"},
        "percent": {"from": "percent", "step": 10, "atMost": 100}}});
    let mut places = json!({});
    places[text(&bank["place"])] = json!({"actions": {"advance": {"who": {"may": "owner"}}}});
    let mine = json!({"format": 1, "kind": KIND, "places": places,
        "defaults": {"actions": {"advance": {"who": who}}}});
    let new = json!({"text": mine.to_string(), "after": 0, "files": kind["shown"]});
    host.tap("/api/kinds/orchard%2Fflag-file/override", &new);
    switch::allow_changes(&host, &bank, &task);
    switch::allow_changes(&host, &shop, &task);
    until("one step", || {
        let now = host.get(&at(&shop, ""));
        (*field(&now, "percent") == 25).then_some(())
    });
    for one in [&shop, &bank] {
        look(&host, one);
    }
    sleep(Duration::from_millis(1500));
    let percent = |one: &Value| field(&host.get(&at(one, "")), "percent").clone();
    assert_eq!((percent(&shop), percent(&bank)), (json!(25), json!(15)));
    host.stop();
}

fn saved_review() -> (Place, Orchard) {
    let place = Place::new();
    let host = Orchard::start(&place);
    agree(&host, "orchard/pull-request");
    place.sql("INSERT INTO artifacts(space,id,kind,theirs,title,reading,version,digest,changed_at,details)
        SELECT space,'change',kind,'17','Menu',1,'now',digest,1,
        '{\"parts\":{\"checks\":{\"status\":\"complete\",\"items\":[{\"version\":\"now\",\"result\":\"passed\"}]}}}'
        FROM kind_yes WHERE kind='orchard/pull-request' AND ended_at IS NULL");
    (place, host)
}

fn review_visible(host: &Orchard, visible: bool) {
    let card = &host.get("/api/artifacts")[0];
    let open = host.get("/api/artifacts/change");
    for one in [card, &open] {
        assert_eq!(one["reviewFiles"].is_string(), visible);
        assert_eq!(one["reviewCounts"]["passed"] == 1, visible);
    }
    assert_eq!(open["details"].is_string(), visible);
}

#[test]
fn review_cards_require_the_files_that_read_the_change() {
    let (place, host) = saved_review();
    review_visible(&host, true);
    place.sql("UPDATE artifacts SET digest='earlier files'");
    review_visible(&host, false);
    host.stop();
}

#[test]
fn review_cards_require_permission() {
    let (_place, host) = saved_review();
    review_visible(&host, true);
    let types = host.get("/api/kinds");
    let yes = types["attached"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["id"] == "orchard/pull-request")
        .unwrap();
    host.tap(
        "/api/kinds/orchard%2Fpull-request/take-back",
        &json!({"at": yes["yesAt"]}),
    );
    review_visible(&host, false);
    host.stop();
}

#[test]
fn review_checks_distinguish_skipped_absent_failed_and_unread_after_merge() {
    let (place, host) = saved_review();
    for (result, overall, reached) in [
        ("failed", "failed", false),
        ("unknown", "passed", false),
        ("skipped", "passed_some_skipped", true),
        ("passed", "passed", true),
        ("none", "none", true),
    ] {
        let checks = if result == "none" {
            json!([])
        } else {
            json!([{"title":"Build","version":"now","result":result}])
        };
        let fields =
            json!({"state":"merged","checks":overall,"checks_ended_well": result != "none"});
        let details = json!({"parts":{"checks":{"status":"complete","items":checks}}});
        place.sql(&format!(
            "UPDATE artifacts SET fields='{fields}', details='{details}'"
        ));
        let card = &host.get("/api/artifacts")[0];
        let checks = card["steps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|step| step["shows"] == "checks")
            .unwrap();
        assert_eq!(checks["reached"], reached, "{result}");
    }
    host.stop();
}

#[test]
fn review_cards_count_a_standing_objection_after_a_push_but_not_an_old_approval() {
    let (place, host) = saved_review();
    let votes = json!([
        {"version":"before","vote":"opposed","voter":"first","counts":"yes"},
        {"version":"before","vote":"approved","voter":"second","counts":"yes"},
        {"version":"before","vote":"opposed","voter":"third","counts":"no"}
    ]);
    let details = json!({"parts":{"votes":{"status":"complete","items":votes}}});
    place.sql(&format!("UPDATE artifacts SET details='{details}'"));
    assert_eq!(
        host.get("/api/artifacts")[0]["reviewCounts"],
        json!({"opposed":1})
    );
    host.stop();
}
