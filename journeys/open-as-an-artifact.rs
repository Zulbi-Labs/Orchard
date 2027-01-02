// Guards rights, tap, leaves, data: what is sent is opened once and never touches what is somebody else's
// Runs with: slow rights
// In Orchard: no, A local port, and to start a sandbox for a project's checks, and Node
//! What the owner sends becomes an artifact of its task: opened by its artifact type or by `gh`, there only once
//! whatever stops on the way, and never something that belongs to somebody else. A folder stands in for
//! GitHub, and the artifact type is a small one of a stranger that reads and writes there.

#[allow(dead_code)]
mod opening;
mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod sending;

use std::{fs, path::PathBuf};

use opening::*;
use program::*;
use sending::*;
use serde_json::{Value, json};

/// The titles of what can happen by itself, as the page names them.
fn named(by_itself: &Value) -> Vec<&str> {
    let all = by_itself.as_array().unwrap().iter();
    all.map(|one| text(&one["title"])).collect()
}

/// The only link of what was sent.
fn at_github() -> Value {
    json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" })
}

#[test]
fn the_kind_opens_what_the_owner_agreed_to_and_the_task_has_it_once() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let (project, task) = finished_task(&orchard, &desk.place);
    merges_by_itself(&orchard, &project);
    let path = pull_request(&task);
    let would = orchard.get(&path);
    let merge = json!({"action": "merge", "title": "Merge", "shown": shown(&orchard, KIND),
        "taskId": task, "decision":"Bells · BEL-1 “Alarms” — Orchard can do “Merge” by itself, even right away."});
    let mut becomes = json!({
        "kindId": KIND, "title": "Pull request", "opens": true, "byItself": [merge],
        "shown": shown(&orchard, KIND),
    });
    assert_eq!(would["sends"]["becomes"], becomes);
    assert_eq!(would["create"]["title"], "Open", "{would}");
    assert_eq!(
        orchard.get(&format!("/api/tasks/{task}"))["artifacts"],
        json!([])
    );
    // Whoever agreed to something else about that agreed to nothing.
    let mut other = mine(&would);
    other["sends"]["becomes"]["opens"] = false.into();
    assert_eq!(orchard.refused(&path, &other).0, 409);
    assert_eq!(desk.asked("create"), [Value::Null; 0]);

    let tap = with_id(&mine(&would));
    orchard.tap(&path, &tap);
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(
        (&sent["number"], &sent["draft"]),
        (&json!(7), &json!(false)),
        "{sent}"
    );
    let asked = desk.asked("create");
    assert_eq!(asked.len(), 1);
    let mut asked = asked[0].clone();
    let operation = asked["operation"].take();
    assert!(!text(&operation).is_empty());
    let question = json!({
        "format": 1, "question": "create", "place": "github.com/tide/timer", "operation": null,
        "commit": {"id": sent["commit"], "branch": sent["branch"], "base": "main"},
        "input": {"title": "Ring at eight", "text": "Mine", "draft": false},
        "settings": {"team": "nobody"},
    });
    assert_eq!(asked, question, "and it hears nothing else");
    assert_eq!(desk.by_gh(), 0);
    // The owner's yes named this artifact type, so what they chose for it counts at once.
    let linked = link(&orchard, &sent);
    assert_eq!(
        (&linked["confirmed"], &linked["by"]),
        (&json!(true), &json!("owner"))
    );
    until("the rule acts", || desk.merges() == 1);

    // A later commit goes onto it. That opens nothing, and it is no draft of its own. The rule counts
    // for it all the same.
    better(&orchard, &task, "Quieter.");
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["onto"], 7);
    becomes["opens"] = false.into();
    becomes.as_object_mut().unwrap().remove("shown");
    assert_eq!(would["sends"]["becomes"], becomes);
    let mut again = send_all(&would);
    again["draft"] = true.into();
    assert_eq!(orchard.refused(&path, &again).0, 400);
    let sending = orchard.tap(&path, &send_all(&would));
    let of = &sending["pullRequest"]["artifactId"];
    assert_eq!(*of, sent["artifactId"], "it stays on the card meanwhile");
    until("the later one is there", || {
        orchard.task(&task)["pullRequest"]["onto"] == true
            && orchard.task(&task)["pullRequest"]["state"] == "opened"
    });
    let later = desk.is_there_once(&orchard, &task);
    assert_eq!(later["artifactId"], sent["artifactId"]);
    assert_eq!(desk.asked("create").len(), 1);

    // What the owner takes off stays off.
    take_off(&orchard, &linked);
    orchard.stop();
    let found = desk.asked("find").len();
    let orchard = Orchard::start(&desk.place);
    orchard.tap(&path, &tap);
    assert_eq!(orchard.task(&task)["artifacts"], json!([]));
    assert_eq!(orchard.task(&task)["pullRequest"]["notLinked"], false);
    assert_eq!(desk.asked("find").len(), found);
}

#[test]
fn what_gh_opened_becomes_one_too_but_no_older_rule_acts_on_it() {
    for dump in [include_str!("from-41.sql"), include_str!("from-42.sql")] {
        let desk = Desk::new();
        let (task, project) = from_before(&desk, dump);
        // The owner allows the artifact type and a rule, and only then Orchard looks for what nobody follows.
        let orchard = Orchard::start(&desk.place);
        agree(&orchard);
        merges_by_itself(&orchard, &project);
        orchard.stop();
        let orchard = Orchard::start(&desk.place);
        until("it is linked", || {
            !orchard.task(task)["pullRequest"]["artifactId"].is_null()
        });
        let now = orchard.task(task);
        let sent = &now["pullRequest"];
        assert_eq!(
            (&sent["state"], &sent["notLinked"], &sent["problem"]),
            (&json!("opened"), &json!(false), &Value::Null)
        );
        // The other one is what the owner followed before.
        assert_eq!(now["artifacts"].as_array().unwrap().len(), 2, "{now}");
        assert_eq!((desk.asked("create").len(), desk.by_gh()), (0, 0));
        let linked = link(&orchard, sent);
        assert_eq!(linked["confirmed"], false, "{linked}");
        let look = format!("/api/artifacts/{}/look", text(&sent["artifactId"]));
        orchard.tap(&look, &json!({}));
        assert_eq!(desk.merges(), 0, "nobody said yes to that");
        let yes = json!({ "number": linked["number"], "role": linked["role"], "wants": [],
            "byItself": linked["byItself"] });
        orchard.tap(&format!("/api/links/{}", text(&linked["id"])), &yes);
        orchard.tap(&look, &json!({}));
        until("the rule acts", || desk.merges() == 1);
    }
}

#[test]
fn data_from_right_before_keeps_the_link_what_was_asked_for_and_what_is_different() {
    let desk = Desk::new();
    let (task, _) = from_before(&desk, include_str!("from-43.sql"));
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    // It looks for what nobody follows yet as soon as it starts.
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    until("it is known as the same", || {
        !orchard.task(task)["pullRequest"]["artifactId"].is_null()
    });
    let now = orchard.task(task);
    let (sent, artifacts) = (&now["pullRequest"], now["artifacts"].as_array().unwrap());
    assert_eq!(sent["state"], "opened", "{sent}");
    assert_eq!(artifacts.len(), 1, "{artifacts:?}");
    assert_eq!(artifacts[0]["artifact"]["id"], sent["artifactId"]);
    let linked = link(&orchard, sent);
    assert_eq!(
        (&linked["by"], &linked["confirmed"]),
        (&json!("owner"), &json!(true))
    );
    let merge = |orchard: &Orchard| {
        let kind = kind(orchard, KIND);
        let mut all = kind["actions"].as_array().unwrap().iter();
        all.find(|one| one["name"] == "merge").unwrap()["title"].clone()
    };
    assert_eq!(merge(&orchard), "Merge with the bot");

    let asked = request(&orchard, sent);
    assert_eq!(asked["request"]["state"], "no_answer", "{asked}");
    // An answer that comes later still counts.
    desk.set("kind-job", true);
    let asked = request(&orchard, sent);
    assert_eq!(asked["request"]["state"], "happened", "{asked}");
    assert_eq!((desk.comments(), desk.by_gh()), (0, 0));
    assert_eq!(desk.asked("create"), [Value::Null; 0]);
}

/// The bot is asked at once, and until its job ends nothing goes on top of what it may merge.
#[test]
fn what_was_just_opened_is_read_and_a_rule_asks_a_bot_to_merge_it() {
    let desk = Desk::new();
    // Nothing comes just because it is time to look around again.
    let seldom = ("ORCHARD_LIMITS", "look around=600000");
    let orchard = Orchard::start_as(&desk.place, Some(seldom));
    agree(&orchard);
    let by_bot = json!({"merge": {"title": "Merge with the bot", "does": "comment",
        "with": {"text": "/merge"}, "later": {"part": "bot/merge"},
        "who": {"may": "by_itself", "conditions": [{"field": "state", "is": "open"}]}}});
    differs(&orchard, json!({}), json!({ HERE: { "actions": by_bot } }));
    let (_, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    let would = orchard.get(&path);
    let becomes = &would["sends"]["becomes"];
    assert_eq!(named(&becomes["byItself"]), ["Merge with the bot"]);
    orchard.tap(&path, &mine(&would));
    let sent = desk.is_there_once(&orchard, &task);
    until("the bot is asked", || desk.comments() == 1);
    let asked = request(&orchard, &sent);
    assert_eq!(asked["title"], "Merge with the bot", "{asked}");
    assert_eq!(asked["request"]["state"], "asked", "{asked}");

    better(&orchard, &task, "Quieter.");
    let later = send_all(&orchard.get(&path));
    let (code, why) = orchard.refused(&path, &later);
    assert_eq!(code, 422, "{why}");
    assert!(why.contains("Something was asked for"), "{why}");
    desk.set("kind-job", true);
    let asked = request(&orchard, &sent);
    assert_eq!(asked["request"]["state"], "happened", "{asked}");
    orchard.tap(&path, &later);
    assert_eq!(ended(&orchard, &task, 1)["onto"], true);
    assert_eq!((desk.asked("create").len(), desk.merges()), (1, 0));
}

/// Bells waits until Alarms is merged, and the owner merges it with its artifact. Nothing comes just because
/// it is time to look around again.
fn merges_what_another_task_waits_for(base_lags: bool) {
    let desk = Desk::new();
    let seldom = ("ORCHARD_LIMITS", "look around=600000");
    let orchard = Orchard::start_as(&desk.place, Some(seldom));
    agree(&orchard);
    let (project, task) = finished_task(&orchard, &desk.place);
    let next = orchard.add_task(&project, "Bells");
    let wait = json!({ "on": task, "step": "phase", "phase": "Implement", "until": "merged" });
    let plan = json!({ "version": orchard.task(&next)["plan"]["version"], "waits": [wait] });
    orchard.tap(&format!("/api/tasks/{next}/waits"), &plan);
    let says = || {
        let task = orchard.task(&next);
        let says = task["plan"]["says"].as_str().unwrap_or_default();
        says.to_owned()
    };
    let waits = "Implement waits until “Alarms” is merged.";
    // Nobody was asked for a merge yet, so only the owner could say it.
    assert_eq!(
        says(),
        format!("{waits} Orchard cannot see whether “Alarms” is merged. Say so once it is true.")
    );
    let path = pull_request(&task);
    orchard.tap(&path, &send_all(&orchard.get(&path)));
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(
        says(),
        format!("{waits} Orchard asks GitHub once a minute whether “Alarms” is merged.")
    );
    let artifact = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    until("it was read", || orchard.get(&artifact)["reading"] != 0);

    let there = desk.there.canonicalize().unwrap();
    fs::write(desk.github.join("kind-squashes"), there.to_str().unwrap()).unwrap();
    if base_lags {
        desk.set("kind-lags", true);
    }
    let there = orchard.get(&artifact);
    let mut can = there["can"].as_array().unwrap().iter();
    let merge = can.find(|one| one["name"] == "merge").unwrap();
    let yes = json!({ "action": "merge", "input": [], "version": there["version"],
        "reading": there["reading"], "shown": merge["shown"] });
    let done = orchard.tap(&format!("{artifact}/act"), &yes);
    assert_eq!(done["state"], "did", "{done}");
    if base_lags {
        let known = "GitHub says that “Alarms” is merged. Orchard looks for that in the base branch \
                     once a minute.";
        until("what GitHub says is known", || {
            says() == format!("{waits} {known}")
        });
        assert_eq!(
            phase(&orchard.task(&next), "Implement")["status"],
            "blocked"
        );
    } else {
        until("the merge is known", || says().is_empty());
        assert_eq!(phase(&orchard.task(&next), "Implement")["status"], "ready");
    }
}

#[test]
fn what_waits_for_a_merge_is_free_right_after_it() {
    merges_what_another_task_waits_for(false);
}

#[test]
fn a_merge_that_only_github_shows_yet_is_said_and_starts_nothing() {
    merges_what_another_task_waits_for(true);
}

fn stops(point: &str, kind_dies: bool) {
    let desk = Desk::new();
    let orchard = Orchard::start_and_die_at(&desk.place, Some(point));
    agree(&orchard);
    let (_, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    let tap = draft(&orchard.get(&path));
    if kind_dies {
        desk.set("kind-dies", true);
        orchard.tap(&path, &tap);
        ended(&orchard, &task, 1);
        orchard.stop();
    } else {
        let _ = orchard.try_tap(&path, &with_id(&tap));
        orchard.died();
    }
    // The time in which an answer can still arrive is over.
    desk.set("waited", true);
    let waited = desk.github.join("waited");
    let waited = ("ORCHARD_WAITED", waited.to_str().unwrap());
    let orchard = Orchard::start_as(&desk.place, Some(waited));
    let sent = ended(&orchard, &task, 1);
    if desk.github.join("opened").exists() {
        // Nobody asks for it here, because Orchard has to look it up by itself.
        until("Orchard found what was opened", || {
            orchard.task(&task)["pullRequest"]["state"] == "opened"
        });
    } else if sent["state"] == "half" {
        orchard.get(&path);
        let sent = orchard.task(&task)["pullRequest"].clone();
        if sent["state"] == "half" {
            let shown = json!({ "shown": sent["shown"], "byItself": sent["becomes"]["byItself"] });
            orchard.tap(&format!("{path}/finish"), &shown);
        }
    }
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(desk.read("opened"), "7\n", "{point}: opened once");
    assert_eq!(link(&orchard, &sent)["confirmed"], true, "{point}");
    assert_eq!(sent["draft"], true, "{point}");
    assert_eq!(desk.by_gh(), 0, "{point}");
}

#[test]
fn a_stop_right_after_the_tap_or_before_the_kind_opens_nothing_twice() {
    stops("send recorded", false);
    stops("kind asked", false);
}

#[test]
fn an_answer_that_was_lost_is_looked_up() {
    stops("nowhere", true);
    stops("sending ended", false);
}

#[test]
fn a_stop_before_the_link_links_it_once() {
    stops("sending kept", false);
    stops("sending found", false);
}

#[test]
fn only_the_link_is_tried_again_while_nobody_finds_it() {
    let desk = Desk::new();
    desk.set("kind-finds-nothing", true);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let (_, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let sent = ended(&orchard, &task, 1);
    assert_eq!(sent["state"], "opened", "{sent}");
    assert_eq!(sent["notLinked"], true, "{sent}");
    until("it was looked for", || !desk.asked("find").is_empty());
    assert_eq!(orchard.task(&task)["artifacts"], json!([]));
    orchard.stop();
    desk.set("kind-finds-nothing", false);
    let orchard = Orchard::start(&desk.place);
    desk.is_there_once(&orchard, &task);
    assert_eq!(desk.asked("create").len(), 1);
}

#[test]
fn one_that_the_owner_took_off_before_orchard_found_it_stays_off() {
    let desk = Desk::new();
    desk.set("kind-finds-nothing", true);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let (_, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    ended(&orchard, &task, 1);
    until("it was looked for", || !desk.asked("find").is_empty());
    desk.set("kind-finds-nothing", false);
    let own = json!({"kindId": KIND, "theirs": "node-7", "taskId": task, "role": "Mine",
        "wants": []});
    let one = orchard.tap("/api/artifacts", &own);
    take_off(&orchard, &one["links"][0]);
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    until("Orchard found it", || {
        !orchard.task(&task)["pullRequest"]["artifactId"].is_null()
    });
    let task = orchard.task(&task);
    assert_eq!(task["pullRequest"]["artifactId"], one["id"]);
    assert_eq!(task["artifacts"], json!([]));
}

#[test]
fn with_two_kinds_that_can_the_one_that_the_owner_chose_has_it() {
    const FIRST: &str = "acme/pull";
    let desk = Desk::new();
    let kinds = desk.place.data().join("artifact-types");
    fs::create_dir(kinds.join("acme")).unwrap();
    for file in ["artifact-type.json", "main.mjs"] {
        let says = fs::read_to_string(kinds.join("pull").join(file)).unwrap();
        fs::write(kinds.join("acme").join(file), says.replace(KIND, FIRST)).unwrap();
    }
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    agree_to(&orchard, FIRST);
    let (project, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    let nobody = &orchard.get(&path)["sends"]["becomes"];
    assert!(nobody.is_null(), "Orchard picks none: {nobody}");
    opens(&orchard, &project, &at_github(), KIND);
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["becomes"]["kindId"], KIND);
    orchard.tap(&path, &mine(&would));
    let sent = desk.is_there_once(&orchard, &task);
    let one = orchard.get(&format!("/api/artifacts/{}", text(&sent["artifactId"])));
    assert_eq!(one["kindId"], KIND);
    assert_eq!(link(&orchard, &sent)["confirmed"], true);
}

/// `other` opens it with somebody else's commit, and `claims` opens nothing.
fn says_it_did(mode: &str) {
    let desk = Desk::new();
    desk.set(mode, true);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let (_, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let sent = ended(&orchard, &task, 1);
    assert_eq!(sent["state"], "half", "{mode}: {sent}");
    assert!(sent["artifactId"].is_null(), "{mode}: {sent}");
    assert_eq!(orchard.task(&task)["artifacts"], json!([]), "{mode}");
}

#[test]
fn what_a_kind_only_claims_is_no_pull_request() {
    says_it_did("kind-claims");
    says_it_did("kind-other");
}

#[test]
fn a_branch_of_somebody_else_stays_and_the_kind_hears_nothing() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let (_, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    let would = orchard.get(&path);
    let branch = text(&would["sends"]["branch"]);
    git(&desk.there, &["branch", branch, "main"]);
    let theirs = desk.head(branch);
    // It came after Orchard had looked, or Orchard would name another one.
    let _ = orchard.try_tap(&path, &with_id(&mine(&would)));
    until("the tap is over", || {
        orchard.task(&task)["pullRequest"]["state"] != "sending"
    });
    assert_eq!(desk.head(branch), theirs);
    assert_eq!(desk.asked("create"), [Value::Null; 0]);
    assert_eq!(orchard.task(&task)["artifacts"], json!([]));
}

#[test]
fn a_kind_that_refuses_leaves_the_choice_of_another_way() {
    let desk = Desk::new();
    desk.set("kind-refuses", true);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let (project, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let half = ended(&orchard, &task, 1);
    let why = text(&half["problem"]);
    assert!(why.contains("This sign-in may open nothing here."), "{why}");
    assert!(
        why.contains("choose that in the project's settings"),
        "{why}"
    );
    assert_eq!(desk.by_gh(), 0, "nobody chose that yet");

    let at = format!("/api/projects/{project}/upstream");
    let mut nobody = at_github();
    nobody["opens"] = "cafe/nobody".into();
    let nobody = json!({ "upstream": nobody, "was": at_github() });
    let (code, why) = orchard.refused(&at, &nobody);
    assert!((400..500).contains(&code), "{why}");
    let gh = opens(&orchard, &project, &at_github(), "gh");
    assert_eq!(orchard.get("/api/projects")[0]["upstream"]["opens"], "gh");
    let old = json!({ "upstream": gh, "was": at_github() });
    assert_eq!(orchard.refused(&at, &old).0, 409);

    let would = orchard.get(&path);
    assert_eq!(would["sends"]["becomes"]["opens"], false, "{would}");
    orchard.tap(&path, &mine(&would));
    until("it is linked", || {
        !orchard.task(&task)["pullRequest"]["artifactId"].is_null()
    });
    let sent = orchard.task(&task)["pullRequest"].clone();
    assert_eq!((desk.by_gh(), desk.asked("create").len()), (1, 1));
    // The owner read that it becomes one of this artifact type.
    assert_eq!(link(&orchard, &sent)["confirmed"], true);
}

/// The artifact type may open for this task. Gives the project, the task and its path.
fn ready(desk: &Desk, orchard: &Orchard) -> (String, String, String) {
    agree(orchard);
    let (project, task) = finished_task(orchard, &desk.place);
    let path = pull_request(&task);
    (project, task, path)
}

#[test]
fn only_the_one_that_orchard_looked_at_is_linked() {
    let desk = Desk::new();
    desk.set("kind-finds-another", true);
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    assert_eq!(ended(&orchard, &task, 1)["number"], 7);
    until("it was looked for", || !desk.asked("find").is_empty());
    // This waits for what goes on in it.
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    until("it was looked for again", || desk.asked("find").len() == 2);
    orchard.stop();
    desk.set("kind-finds-another", false);
    let orchard = Orchard::start(&desk.place);
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(link(&orchard, &sent)["confirmed"], true);
    let one = orchard.get(&format!("/api/artifacts/{}", text(&sent["artifactId"])));
    assert_eq!(one["link"], sent["address"]);
}

/// It is opened, but as something else than the owner agreed to. `late` if Orchard sees that only when
/// it looks for a lost answer.
fn opens_something_else(mode: &str, late: bool, says: &str) {
    let desk = Desk::new();
    desk.set(mode, true);
    if late {
        desk.set("kind-late", true);
        desk.set("kind-dies", true);
    }
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    merges_by_itself(&orchard, &project);
    orchard.tap(&path, &draft(&orchard.get(&path)));
    if late {
        assert_eq!(ended(&orchard, &task, 1)["state"], "half", "{mode}");
        fs::rename(desk.github.join("late"), desk.github.join("all")).unwrap();
        // The page asks what would be sent anew, and that looks first.
        let _ = orchard.try_get(&path);
    }
    until("it is linked", || {
        !orchard.task(&task)["pullRequest"]["artifactId"].is_null()
    });
    let sent = orchard.task(&task)["pullRequest"].clone();
    assert_eq!(sent["state"], "opened", "{mode}");
    let why = text(&sent["problem"]);
    assert!(why.contains(says), "{mode}: {why}");
    assert_eq!(link(&orchard, &sent)["confirmed"], false, "{mode}");
    let look = format!("/api/artifacts/{}/look", text(&sent["artifactId"]));
    orchard.tap(&look, &json!({}));
    assert_eq!(desk.merges(), 0, "{mode}: nobody said yes to that");
    if mode == "kind-no-draft" && !late {
        follows_its_branch(&desk.there, &desk.github);
        better(&orchard, &task, "Quieter.");
        let would = orchard.get(&path);
        assert_eq!(would["sends"]["onto"], 7);
        assert!(would["sends"]["becomes"].is_null(), "{would}");
    }
}

/// Before the artifact type found it, somebody adds a commit to it, or takes theirs out again.
fn changes_before_the_link(theirs_first: bool) {
    let desk = Desk::new();
    desk.set("kind-finds-nothing", true);
    if theirs_first {
        desk.set("kind-more", true);
    }
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let sent = ended(&orchard, &task, 1);
    assert_eq!(sent["changed"], theirs_first, "{sent}");
    orchard.stop();
    let (ours, theirs) = (text(&sent["commit"]).to_owned(), "1".repeat(40));
    let (was, now) = match theirs_first {
        true => (&theirs, &ours),
        false => (&ours, &theirs),
    };
    let all = desk.read("all").replace(was, now);
    fs::write(desk.github.join("all"), all).unwrap();
    let orchard = Orchard::start(&desk.place);
    until("Orchard sees it", || {
        orchard.task(&task)["pullRequest"]["changed"] != theirs_first
    });
    orchard.stop();
    desk.set("kind-finds-nothing", false);
    let orchard = Orchard::start(&desk.place);
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(link(&orchard, &sent)["confirmed"], false, "{theirs_first}");
}

#[test]
fn what_changes_before_the_link_waits_for_the_owner_too() {
    changes_before_the_link(false);
    changes_before_the_link(true);
}

#[test]
fn what_goes_onto_one_that_was_opened_again_opens_nothing() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    merges_by_itself(&orchard, &project);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let first = desk.is_there_once(&orchard, &task);
    let state = |is: &str| {
        let was = if is == "open" { "closed" } else { "open" };
        let (was, is) = [was, is].map(|one| format!("\"state\":\"{one}\"")).into();
        let all = desk.read("all").replace(&was, &is);
        fs::write(desk.github.join("all"), all).unwrap();
    };
    better(&orchard, &task, "Quieter.");
    state("closed");
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["becomes"]["opens"], true, "{would}");
    desk.set("kind-refuses", true);
    orchard.tap(&path, &mine(&would));
    assert_eq!(ended(&orchard, &task, 1)["state"], "half");
    state("open");
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["onto"], 7, "{would}");
    let merge = json!({"action": "merge", "title": "Merge", "shown": shown(&orchard, KIND),
        "taskId": task, "decision":"Bells · BEL-1 “Alarms” — Orchard can do “Merge” by itself, even right away."});
    let becomes = json!({
        "kindId": KIND, "title": "Pull request", "opens": false, "byItself": [merge],
    });
    assert_eq!(would["sends"]["becomes"], becomes);
    orchard.tap(&path, &send_all(&would));
    until("the later one is there", || {
        let sent = &orchard.task(&task)["pullRequest"];
        sent["onto"] == true && sent["state"] == "opened"
    });
    assert_eq!(
        orchard.task(&task)["pullRequest"]["artifactId"],
        first["artifactId"]
    );
    assert_eq!(desk.asked("create").len(), 2);
}

#[test]
fn what_is_not_exactly_what_the_owner_sent_waits_for_their_yes() {
    opens_something_else("kind-more", false, "Somebody changed");
    opens_something_else(
        "kind-no-draft",
        false,
        "It was no draft when Orchard first saw it",
    );
}

#[test]
fn the_same_counts_for_one_that_is_found_after_a_lost_answer() {
    opens_something_else("kind-more", true, "Somebody changed");
    opens_something_else(
        "kind-no-draft",
        true,
        "It was no draft when Orchard first saw it",
    );
    opens_something_else("kind-theirs", true, "Somebody else may have opened it");
}

/// Its number came back from the opening, or it has the owner's account and words.
#[test]
fn what_certainly_is_the_owners_is_confirmed_at_once() {
    for (mode, opener) in [("kind-theirs", KIND), ("lost", "gh")] {
        let desk = Desk::new();
        desk.set(mode, true);
        let orchard = Orchard::start(&desk.place);
        let (project, task, path) = ready(&desk, &orchard);
        opens(&orchard, &project, &at_github(), opener);
        orchard.tap(&path, &mine(&orchard.get(&path)));
        let sent = desk.is_there_once(&orchard, &task);
        assert_eq!(link(&orchard, &sent)["confirmed"], true, "{mode}: {sent}");
        assert!(sent["problem"].is_null(), "{mode}: {sent}");
    }
}

#[test]
fn after_a_lost_answer_the_kind_is_not_asked_again_for_ten_minutes() {
    let desk = Desk::new();
    desk.set("kind-late", true);
    desk.set("kind-dies", true);
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    merges_by_itself(&orchard, &project);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let half = ended(&orchard, &task, 1);
    assert_eq!(half["state"], "half", "{half}");
    assert_eq!(named(&half["becomes"]["byItself"]), ["Merge"], "{half}");
    let finish = format!("{path}/finish");
    let shown = json!({ "shown": half["shown"], "byItself": half["becomes"]["byItself"] });
    let (code, why) = orchard.refused(&finish, &shown);
    assert_eq!(code, 422, "{why}");
    assert!(why.contains("finish it in 10 minutes"), "{why}");
    assert_eq!(desk.asked("create").len(), 1);

    fs::rename(desk.github.join("late"), desk.github.join("all")).unwrap();
    let (_, why) = orchard.refused(&finish, &shown);
    assert!(why.contains("It is there: pull request #7"), "{why}");
    let sent = desk.is_there_once(&orchard, &task);
    assert!(sent["becomes"].is_null(), "{sent}");
    assert_eq!(link(&orchard, &sent)["confirmed"], true);
    assert_eq!(desk.asked("create").len(), 1);
}

#[test]
fn another_kind_does_not_take_the_place_of_the_one_that_the_owner_named() {
    const FIRST: &str = "acme/pull";
    let desk = Desk::new();
    desk.set("kind-finds-nothing", true);
    let kinds = desk.place.data().join("artifact-types");
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    ended(&orchard, &task, 1);
    until("it was looked for", || !desk.asked("find").is_empty());
    fs::create_dir(kinds.join("acme")).unwrap();
    for file in ["artifact-type.json", "main.mjs"] {
        let says = fs::read_to_string(kinds.join("pull").join(file)).unwrap();
        fs::write(kinds.join("acme").join(file), says.replace(KIND, FIRST)).unwrap();
    }
    agree_to(&orchard, FIRST);
    orchard.stop();
    desk.set("kind-finds-nothing", false);
    // Its files are other ones than those that the owner agreed to.
    let program = kinds.join("pull/main.mjs");
    let was = fs::read_to_string(&program).unwrap();
    fs::write(&program, format!("{was}\n// Newer")).unwrap();
    let found = desk.asked("find").len();
    let orchard = Orchard::start(&desk.place);
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(desk.asked("find").len(), found);
    assert_eq!(orchard.task(&task)["pullRequest"]["notLinked"], true);
    orchard.stop();
    fs::write(&program, was).unwrap();
    let orchard = Orchard::start(&desk.place);
    let sent = desk.is_there_once(&orchard, &task);
    let one = orchard.get(&format!("/api/artifacts/{}", text(&sent["artifactId"])));
    assert_eq!(one["kindId"], KIND);
    assert_eq!(link(&orchard, &sent)["confirmed"], true);
}

/// Another window changes who opens it, after Orchard looked and before the tap is written down.
#[test]
fn whoever_opens_it_is_still_the_one_that_the_owner_chose_in_the_step_of_the_tap() {
    let desk = Desk::new();
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "send ready");
    let (project, task, path) = ready(&desk, &orchard);
    let meanwhile = |path: &str, tap: &Value, change: &dyn Fn()| {
        hold.on();
        std::thread::scope(|scope| {
            let tapped = scope.spawn(|| orchard.refused(path, tap));
            hold.until_there();
            change();
            hold.go_on();
            tapped.join().unwrap()
        })
    };
    let tap = with_id(&mine(&orchard.get(&path)));
    let (code, why) = meanwhile(&path, &tap, &|| {
        opens(&orchard, &project, &at_github(), "gh");
    });
    assert_eq!(code, 409, "{why}");
    assert!(orchard.task(&task)["pullRequest"].is_null());
    assert_eq!((desk.by_gh(), desk.asked("create").len()), (0, 0));

    // The same for Finish.
    let mut gh = at_github();
    gh["opens"] = "gh".into();
    let kind = opens(&orchard, &project, &gh, KIND);
    desk.set("kind-refuses", true);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let half = ended(&orchard, &task, 1);
    let shown = with_id(&json!({ "shown": half["shown"] }));
    let finish = format!("{path}/finish");
    let (code, why) = meanwhile(&finish, &shown, &|| {
        opens(&orchard, &project, &kind, "gh");
    });
    assert_eq!(code, 409, "{why}");
    let (_, why) = orchard.refused(&finish, &json!({ "shown": half["shown"] }));
    assert!(why.contains("You chose somebody else"), "{why}");
    assert_eq!((desk.by_gh(), desk.asked("create").len()), (0, 1));
}

/// `as_agreed` if the first one was exactly what the owner sent.
fn a_later_one_before_the_link(as_agreed: bool) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    desk.set("kind-finds-nothing", true);
    if !as_agreed {
        desk.set("kind-no-draft", true);
    }
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    merges_by_itself(&orchard, &project);
    let would = orchard.get(&path);
    let send = if as_agreed {
        mine(&would)
    } else {
        draft(&would)
    };
    orchard.tap(&path, &send);
    ended(&orchard, &task, 1);
    better(&orchard, &task, "Quieter.");
    let would = orchard.get(&path);
    let by_itself = &would["sends"]["becomes"]["byItself"];
    match as_agreed {
        true => assert_eq!(named(by_itself), ["Merge"]),
        false => assert!(by_itself.is_null(), "{would}"),
    }
    orchard.tap(&path, &send_all(&would));
    until("the later one is there", || {
        let sent = &orchard.task(&task)["pullRequest"];
        sent["onto"] == true && sent["state"] == "opened"
    });
    orchard.stop();
    desk.set("kind-finds-nothing", false);
    let orchard = Orchard::start(&desk.place);
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(link(&orchard, &sent)["confirmed"], as_agreed);
}

#[test]
fn a_later_commit_keeps_the_yes_that_opened_it() {
    a_later_one_before_the_link(true);
    a_later_one_before_the_link(false);
}

#[test]
fn an_exception_for_the_task_and_a_link_that_ended_say_that_nothing_happens_by_itself() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    merges_by_itself(&orchard, &project);
    let rule = json!({"kindId": KIND, "action": "merge", "who": "owner", "input": [],
        "conditions": [], "shown": shown(&orchard, KIND), "number": 0, "taskId": task});
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["becomes"]["byItself"], json!([]));
    orchard.tap(&path, &mine(&would));
    let sent = desk.is_there_once(&orchard, &task);
    take_off(&orchard, &link(&orchard, &sent));
    better(&orchard, &task, "Quieter.");
    let would = orchard.get(&path);
    assert!(would["sends"]["becomes"].is_null(), "{would}");
}

/// Two taps at once with what one page showed. One goes through, and the other one says so.
fn twice(orchard: &Orchard, path: &str, tap: &Value) {
    let tap = || orchard.try_tap(path, tap).unwrap();
    let mut both = std::thread::scope(|scope| {
        let both = [(); 2].map(|()| scope.spawn(tap));
        both.map(|one| one.join().unwrap())
    });
    both.sort_by_key(|(code, _)| *code);
    one_went_through(&both);
}

fn one_went_through([first, second]: &[(u16, Value); 2]) {
    assert_eq!((first.0, second.0), (200, 409), "{first:?}\n{second:?}");
    assert!(text(&second.1["message"]).contains(ANOTHER), "{second:?}");
}

const ANOTHER: &str = "Another tap sent this task's work already, so this one sent nothing.";

#[test]
fn two_taps_at_once_open_one() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    let tap = mine(&orchard.get(&path));
    desk.set("kind-refuses", true);
    twice(&orchard, &path, &tap);
    let half = ended(&orchard, &task, 1);
    assert_eq!(desk.asked("create").len(), 1);
    desk.set("kind-refuses", false);
    let shown = json!({ "shown": half["shown"] });
    twice(&orchard, &format!("{path}/finish"), &shown);
    desk.is_there_once(&orchard, &task);
    assert_eq!(desk.asked("create").len(), 2);
    assert_eq!(desk.read("opened"), "7\n");
}

/// Both taps in the same second make the same commit and keep it under the same name. Here all seconds
/// are the same, and Git holds that name for the first one much longer than it lets the second one wait.
#[test]
fn two_taps_that_keep_the_same_commit_at_once_open_one() {
    let desk = Desk::new();
    let held = desk.place.path("held");
    let at = held.display();
    desk.place.before_git(&format!(
        "[ \"$GIT_AUTHOR_NAME\" = Orchard ] || export GIT_AUTHOR_DATE='@0 +0000' GIT_COMMITTER_DATE='@0 +0000'\n\
         case \"$*\" in\n\
         'show --no-patch'*) echo >> '{at}.made';;\n\
         'update-ref refs/orchard/sent/'*) if mv '{at}' '{at}.here' 2>/dev/null; then\n\
         {{ printf 'start\\nupdate %s %s\\nprepare\\n' \"$2\" \"$3\"\n\
         while [ -e '{at}.here' ]; do sleep 0.02; done; echo commit; }} | $git update-ref --stdin\n\
         exit; fi;;\nesac"
    ));
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    let tap = draft(&orchard.get(&path));
    fs::write(&held, "").unwrap();
    let here = desk.place.path("held.here");
    let made = desk.place.path("held.made");
    let mut both = std::thread::scope(|scope| {
        let both = [(); 2].map(|()| scope.spawn(|| orchard.try_tap(&path, &tap).unwrap()));
        until("both made the commit and one keeps it", || {
            let made = fs::read_to_string(&made).unwrap_or_default();
            here.exists() && made.lines().count() == 2
        });
        // Git waits 100 ms for a name.
        std::thread::sleep(std::time::Duration::from_secs(1));
        fs::remove_file(&here).unwrap();
        both.map(|one| one.join().unwrap())
    });
    both.sort_by_key(|(code, _)| *code);
    one_went_through(&both);
    desk.is_there_once(&orchard, &task);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(desk.read("opened"), "7\n");
}

/// The other tap comes when the first one is already on its way, half there or open. Each of these had a
/// reason of its own to stop it, and none of them said what had happened.
#[test]
fn a_tap_after_another_one_hears_that_it_was_sent() {
    let desk = Desk::new();
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "sending ended");
    let (project, task, path) = ready(&desk, &orchard);
    let finish = format!("{path}/finish");
    let too_late = |path: &str, tap: &Value| {
        let (code, why) = orchard.refused(path, tap);
        assert_eq!(code, 409, "{why}");
        assert!(why.contains(ANOTHER), "{why}");
    };
    let tap = draft(&orchard.get(&path));
    desk.set("kind-refuses", true);
    hold.on();
    orchard.tap(&path, &tap);
    hold.until_there();
    assert_eq!(orchard.task(&task)["pullRequest"]["state"], "sending");
    too_late(&path, &tap);
    hold.go_on();
    let half = ended(&orchard, &task, 1);
    assert_eq!(half["state"], "half", "{half}");
    too_late(&path, &tap);

    let shown = json!({ "shown": half["shown"] });
    let anew = send_all(&orchard.get(&path));
    desk.set("kind-refuses", false);
    orchard.tap(&finish, &shown);
    desk.is_there_once(&orchard, &task);
    too_late(&finish, &shown);
    too_late(&path, &anew);
    too_late(&path, &tap);
    assert_eq!(desk.asked("create").len(), 2);
    assert_eq!(desk.read("opened"), "7\n");

    // What is wrong with the tap itself or with its project is still said.
    let mut wrong = tap.clone();
    wrong["title"] = "".into();
    assert_eq!(orchard.refused(&path, &wrong).0, 400);
    let archive = format!("/api/projects/{project}/archive");
    let card = orchard.get(&archive);
    let seen = json!({ "newest": card["newest"], "openTasks": card["openTasks"], "stops": [],
        "pullRequests": [{ "taskId": task, "number": 7 }], "waitedForBy": [] });
    orchard.tap(&archive, &seen);
    let (code, why) = orchard.try_tap(&path, &tap).unwrap();
    assert_eq!(
        (code, &why["archivedProject"]),
        (422, &json!(project)),
        "{why}"
    );
}

/// While this file is there, Git keeps no commit.
fn git_keeps_nothing(desk: &Desk) -> PathBuf {
    let fails = desk.place.path("fails");
    desk.place.before_git(&format!(
        "case \"$*\" in 'update-ref refs/orchard/sent/'*)\n\
         [ ! -e '{}' ] || {{ echo 'fatal: made up' >&2; exit 128; }};;\nesac",
        fails.display()
    ));
    fails
}

fn made_up() -> (u16, String) {
    (500, "git: fatal: made up.".into())
}

/// Nobody else tapped, so whatever Git says is what the owner reads.
#[test]
fn a_tap_alone_that_git_fails_is_a_failure() {
    let desk = Desk::new();
    let fails = git_keeps_nothing(&desk);
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    let failed = |tap: &Value| {
        let was = orchard.task(&task)["pullRequest"].clone();
        fs::write(&fails, "").unwrap();
        assert_eq!(orchard.refused(&path, tap), made_up());
        fs::remove_file(&fails).unwrap();
        assert_eq!(orchard.task(&task)["pullRequest"], was);
    };
    let tap = draft(&orchard.get(&path));
    failed(&tap);
    assert_eq!((desk.asked("create").len(), desk.branches()), (0, 0));
    desk.set("kind-refuses", true);
    orchard.tap(&path, &tap);
    ended(&orchard, &task, 1);
    // The one before is on screen, so it is not another one either.
    desk.set("kind-refuses", false);
    let anew = send_all(&orchard.get(&path));
    failed(&anew);
    assert_eq!(desk.asked("create").len(), 1);
    orchard.tap(&path, &anew);
    desk.is_there_once(&orchard, &task);
}

/// The page sent the same tap twice, and only the slower one failed. That one is no other tap, whether
/// it had looked at the task by then or not.
#[test]
fn a_tap_that_came_through_on_another_way_does_not_say_that_it_sent_nothing() {
    ["send refused", "send looked"].into_iter().for_each(slower);
}

fn slower(point: &str) {
    let desk = Desk::new();
    let fails = git_keeps_nothing(&desk);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, point);
    let (_, task, path) = ready(&desk, &orchard);
    let tap = with_id(&draft(&orchard.get(&path)));
    fs::write(&fails, "").unwrap();
    hold.on();
    std::thread::scope(|scope| {
        let slower = scope.spawn(|| orchard.refused(&path, &tap));
        hold.until_there();
        fs::remove_file(&fails).unwrap();
        orchard.tap(&path, &tap);
        hold.go_on();
        assert_eq!(slower.join().unwrap(), made_up(), "{point}");
    });
    orchard.tap(&path, &tap);
    desk.is_there_once(&orchard, &task);
    assert_eq!(desk.asked("create").len(), 1);
}

#[test]
fn a_title_with_signs_that_nobody_sees_is_refused() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    let mut tap = mine(&orchard.get(&path));
    for sign in ['\u{200b}', '\u{202e}'] {
        tap["title"] = format!("Ring{sign} at eight").into();
        let (code, why) = orchard.refused(&path, &tap);
        assert_eq!(code, 400, "{why}");
        assert!(why.contains("signs that nobody can see"), "{why}");
    }
    assert!(orchard.task(&task)["pullRequest"].is_null());
}

#[test]
fn what_is_different_at_one_repository_counts_there_and_nowhere_else() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    let before = orchard.get(&path);
    assert_eq!(before["sends"]["becomes"]["shown"], shown(&orchard, KIND));
    let there = json!({
        "settings": {"team": "Night shift"},
        "actions": {
            "create": {"title": "Open for the shop", "with": {"draft": true}, "starts": {"text": "Ask @kim. Fixes #12"}},
            "merge": {"who": {"may": "by_itself", "conditions": [{"field": "state", "is": "open"}]}},
        },
    });
    // Nothing of what counts at another one is here, and not even the old question is another one.
    differs(&orchard, json!({}), json!({"github.com/tide/clock": there}));
    let would = orchard.get(&path);
    for part in ["sends", "create", "title", "text", "draft"] {
        assert_eq!(would[part], before[part]);
    }

    differs(&orchard, json!({}), json!({ HERE: there }));
    let (code, why) = orchard.refused(&path, &draft(&would));
    assert_eq!(code, 409, "nobody said yes to this: {why}");
    let would = orchard.get(&path);
    let create = &would["create"];
    assert_eq!(create["title"], "Open for the shop", "{would}");
    assert_eq!(create["shown"], would["sends"]["becomes"]["shown"]);
    assert_ne!(create["shown"], before["create"]["shown"]);
    assert_eq!(
        (&would["draft"], &would["text"]),
        (&json!(true), &json!("Ask @kim. Fixes #12"))
    );
    let does = "On GitHub, “@kim” would call them, “Fixes #12” would close that issue.";
    assert_eq!(
        (&would["textDoes"], &before["textDoes"]),
        (&json!(does), &Value::Null)
    );
    assert_eq!(named(&would["sends"]["becomes"]["byItself"]), ["Merge"]);
    let mut other = draft(&would);
    other["draft"] = false.into();
    let (code, why) = orchard.refused(&path, &other);
    assert!(
        code == 400 && why.contains("“As a draft” is always “yes”"),
        "{why}"
    );
    assert_eq!(desk.asked("create"), [Value::Null; 0]);

    orchard.tap(&path, &draft(&would));
    let sent = desk.is_there_once(&orchard, &task);
    let asked = desk.asked("create");
    assert_eq!(asked[0]["settings"], json!({"team": "Night shift"}));
    assert_eq!(asked[0]["input"]["draft"], true);
    // What the owner allowed there rests as long as it is a draft, and says so.
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    let now = orchard.tap(&format!("{at}/look"), &json!({}));
    let rests = text(&now["rules"][0]["rests"]);
    assert!(rests.contains("nothing happens at a draft"), "{now:#}");
    assert_eq!(desk.merges(), 0);
}

#[test]
fn where_the_owner_hid_it_nobody_opens_one_in_its_place() {
    let desk = Desk::new();
    desk.set("kind-refuses", true);
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    let half = ended(&orchard, &task, 1);
    let hide = json!({ HERE: {"actions": {"create": {"hide": true}}} });
    differs(&orchard, json!({}), hide);
    let hidden = |(code, why): (u16, String)| {
        assert_eq!(code, 422, "{why}");
        assert!(
            why.contains(
                "You hid “Open” of the artifact type Pull request for github.com/tide/timer"
            ),
            "{why}"
        );
    };
    let would_not = || {
        let (code, no) = orchard.try_get(&path).unwrap();
        (code, text(&no["message"]).to_owned())
    };
    hidden(would_not());
    hidden(orchard.refused(
        &format!("{path}/finish"),
        &json!({ "shown": half["shown"] }),
    ));
    let mut named = at_github();
    named["opens"] = KIND.into();
    let at = format!("/api/projects/{project}/upstream");
    hidden(orchard.refused(&at, &json!({ "upstream": named, "was": at_github() })));
    assert_eq!((desk.by_gh(), desk.asked("create").len()), (0, 1));

    // One that does not fit any more, or that nobody can read, is no way around it either.
    let was = desk.place.number("SELECT max(number) FROM kind_overrides");
    for (text, says) in [
        (
            r#"{"format":1,"kind":"cafe/pull","defaults":{"actions":{"create":{"does":"merge"}}}}"#,
            "nothing else can stand in for it",
        ),
        ("{}", "cannot be read any more"),
    ] {
        desk.place.sql(&format!(
            "UPDATE kind_overrides SET text='{text}' WHERE number={}",
            was.unwrap()
        ));
        let (code, why) = would_not();
        assert!(code == 422 && why.contains(says), "{why}");
    }

    // The owner can say that somebody else does it.
    opens(&orchard, &project, &at_github(), "gh");
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["becomes"]["opens"], false, "{would}");
    assert!(would["create"].is_null() && would["sends"]["becomes"]["shown"].is_null());
    orchard.tap(&path, &mine(&would));
    until("gh opened it", || desk.by_gh() == 1);
    assert_eq!(desk.asked("create").len(), 1);
}

/// Another window lets more happen by itself, after Orchard looked and right before anything is sent. The
/// yes was not one to that, whether a rule of the project says it or what is different for the owner.
#[test]
fn a_rule_that_begins_during_the_tap_needs_a_yes_of_its_own() {
    let desk = Desk::new();
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "send ready");
    let (project, task, path) = ready(&desk, &orchard);
    let who = json!({"may": "by_itself", "conditions": [{"field": "state", "is": "open"}]});
    let begins = |more: Value| differs(&orchard, json!({}), json!({ HERE: { "actions": more } }));
    let no = "Your rules let something else happen by itself now. Look at it again.";
    let meanwhile = |path: &str, tap: &Value, begins: &dyn Fn()| {
        hold.on();
        std::thread::scope(|scope| {
            let tapped = scope.spawn(|| orchard.refused(path, tap));
            hold.until_there();
            begins();
            hold.go_on();
            let (code, why) = tapped.join().unwrap();
            assert_eq!((code, &*why), (409, no));
        });
    };
    let would = orchard.get(&path);
    assert_eq!(named(&would["sends"]["becomes"]["byItself"]), [""; 0]);
    let rule = || merges_by_itself(&orchard, &project);
    meanwhile(&path, &mine(&would), &rule);
    assert_eq!((desk.asked("create").len(), desk.branches()), (0, 0));

    // It says so now. That one ended is no reason to refuse.
    desk.set("kind-refuses", true);
    let mut would = orchard.get(&path);
    assert_eq!(named(&would["sends"]["becomes"]["byItself"]), ["Merge"]);
    let close = json!({"action": "close", "title": "Close", "shown": "ended"});
    let by_itself = &mut would["sends"]["becomes"]["byItself"];
    by_itself.as_array_mut().unwrap().push(close);
    orchard.tap(&path, &mine(&would));
    let half = ended(&orchard, &task, 1);
    assert_eq!(half["state"], "half", "{half}");
    assert_eq!(named(&half["becomes"]["byItself"]), ["Merge"], "{half}");

    // The same before it goes on.
    let finish = format!("{path}/finish");
    let shown = |of: &Value| json!({"shown": of["shown"], "byItself": of["becomes"]["byItself"]});
    let asked = desk.asked("create").len();
    let (code, why) = orchard.refused(&finish, &json!({ "shown": half["shown"] }));
    assert_eq!((code, &*why), (409, no));
    let thank = json!({"thank": {"title": "Say thanks", "does": "comment",
        "with": {"text": "Thanks"}, "who": who}});
    meanwhile(&finish, &shown(&half), &|| begins(thank.clone()));
    assert_eq!(desk.asked("create").len(), asked);
    let half = orchard.task(&task)["pullRequest"].clone();
    let both = ["Merge", "Say thanks"];
    assert_eq!(named(&half["becomes"]["byItself"]), both, "{half}");
    desk.set("kind-refuses", false);
    orchard.tap(&finish, &shown(&half));
    desk.is_there_once(&orchard, &task);
}

/// Another window changes how it is opened, after Orchard looked and before the artifact type is asked.
#[test]
fn the_yes_is_for_how_it_was_opened_then() {
    let desk = Desk::new();
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "send ready");
    let (_, task, path) = ready(&desk, &orchard);
    let tap = with_id(&mine(&orchard.get(&path)));
    hold.on();
    std::thread::scope(|scope| {
        let tapped = scope.spawn(|| orchard.tap(&path, &tap));
        hold.until_there();
        let create = json!({"with": {"text": "Why?"}, "starts": {"title": "Another"}});
        let team = json!({ HERE: {
            "settings": {"team": "Night shift"}, "actions": {"create": create},
        } });
        differs(&orchard, json!({}), team);
        hold.go_on();
        tapped.join().unwrap();
    });
    let half = ended(&orchard, &task, 1);
    let why = "How the artifact type Pull request opens it has changed since you sent this. Send it anew.";
    assert!(text(&half["problem"]).contains(why), "{half}");
    let finish = json!({ "shown": half["shown"] });
    let (code, no) = orchard.refused(&format!("{path}/finish"), &finish);
    assert!(code == 409 && no.contains(why), "{no}");
    assert_eq!(
        (desk.by_gh(), desk.asked("create").len(), desk.branches()),
        (0, 0, 0)
    );
    // What the owner wrote before stays, but for what they fixed since.
    let would = orchard.get(&path);
    assert_eq!(
        (&would["title"], &would["text"]),
        (&json!("Ring at eight"), &json!("Why?"))
    );
    orchard.tap(&path, &send_all(&would));
    desk.is_there_once(&orchard, &task);
    let asked = desk.asked("create");
    assert_eq!(
        (asked.len(), &asked[0]["settings"]["team"]),
        (1, &json!("Night shift"))
    );
}

/// The artifact type never says where it is, so what counts there could be something else. And GitHub calls the
/// repository by another name, so Orchard does not know which exception counts.
#[test]
fn where_nobody_knows_the_place_nothing_happens_by_itself() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    desk.set("kind-no-place", true);
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    let merges = json!({"merge": {"who": {"may": "by_itself", "conditions": [{"field": "state", "is": "open"}]}}});
    let clock = json!({"github.com/tide/clock": {"actions": {"merge": {"hide": true}, "create": {"hide": true}}}});
    differs(&orchard, merges, clock);

    desk.set("renamed", true);
    let (code, no) = orchard.try_get(&path).unwrap();
    assert!(
        code == 422 && text(&no["message"]).contains("is called tide/clock"),
        "{no}"
    );
    desk.set("renamed", false);

    let would = orchard.get(&path);
    assert_eq!(named(&would["sends"]["becomes"]["byItself"]), ["Merge"]);
    desk.set("renamed", true);
    assert_eq!(orchard.refused(&path, &mine(&would)).0, 422);
    assert_eq!((desk.asked("create").len(), desk.branches()), (0, 0));
    desk.set("renamed", false);
    orchard.tap(&path, &mine(&would));
    let sent = desk.is_there_once(&orchard, &task);
    let look = format!("/api/artifacts/{}/look", text(&sent["artifactId"]));
    orchard.tap(&look, &json!({}));
    // Also not by a rule that the owner saves for exactly this one now.
    let one = orchard.get(&format!("/api/artifacts/{}", text(&sent["artifactId"])));
    let mut can = one["can"].as_array().unwrap().iter();
    let merge = can.find(|one| one["name"] == "merge").unwrap();
    let rule = json!({"kindId": KIND, "action": "merge", "who": "by_itself", "input": [],
        "artifactId": sent["artifactId"], "conditions": [{"field": "state", "is": "open"}],
        "shown": merge["shown"], "number": 0});
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    orchard.tap(&look, &json!({}));
    assert_eq!(desk.merges(), 0);
    better(&orchard, &task, "Quieter.");
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["onto"], 7);
    assert_eq!(would["sends"]["becomes"]["byItself"], json!([]), "{would}");
}

/// GitHub calls the repository by another name as soon as the pull request is there. The owner's yes
/// named what counts at the old one.
#[test]
fn what_counts_where_it_was_not_sent_to_waits_for_the_owner() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    let merges = json!({"merge": {"who": {"may": "by_itself", "conditions": [{"field": "state", "is": "open"}]}}});
    let clock = json!({"github.com/tide/clock": {"actions": merges}});
    differs(&orchard, json!({}), clock);
    let would = orchard.get(&path);
    assert_eq!(named(&would["sends"]["becomes"]["byItself"]), [""; 0]);
    desk.set("kind-moves", true);
    orchard.tap(&path, &mine(&would));
    let sent = desk.is_there_once(&orchard, &task);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    until("it was read", || orchard.get(&at)["reading"] != 0);
    let moved = orchard.get(&at);
    assert_eq!(
        (&moved["place"], &moved["placeBefore"]),
        (
            &json!("github.com/tide/clock"),
            &json!("github.com/tide/timer")
        ),
        "{moved}"
    );
    assert_eq!(named(&moved["byItself"]), ["Merge"]);
    orchard.tap(&format!("{at}/look"), &json!({}));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(desk.merges(), 0);
    let yes = json!({"place": moved["place"], "byItself": moved["byItself"]});
    orchard.tap(&format!("{at}/place"), &yes);
    until("it is merged", || desk.merges() == 1);
}

/// Another task has it already, and Orchard read it at another place than the owner sent it to.
#[test]
fn one_that_orchard_knows_at_another_place_waits_for_the_owners_yes() {
    let desk = Desk::new();
    desk.set("kind-finds-nothing", true);
    desk.set("kind-moves", true);
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    ended(&orchard, &task, 1);
    let another = orchard.add_task(&project, "Another");
    let new = json!({"kindId": KIND, "theirs": "node-7", "taskId": another, "role": "Theirs", "wants": []});
    let there = orchard.tap("/api/artifacts", &new);
    assert_eq!(there["place"], "github.com/tide/clock", "{there}");
    orchard.stop();
    desk.set("kind-finds-nothing", false);
    let orchard = Orchard::start(&desk.place);
    desk.is_there_once(&orchard, &task);
    let there = orchard.get(&format!("/api/artifacts/{}", text(&there["id"])));
    let mut links = there["links"].as_array().unwrap().iter();
    let ours = links.find(|one| one["taskId"] == *task).unwrap();
    assert_eq!(ours["confirmed"], false, "{there}");
}

#[test]
fn a_rule_for_what_the_action_was_before_is_not_named() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    let (project, _, path) = ready(&desk, &orchard);
    merges_by_itself(&orchard, &project);
    let by_itself = || orchard.get(&path)["sends"]["becomes"]["byItself"].clone();
    let called = json!({"actions": {"merge": {"title": "Merge now"}}});
    differs(
        &orchard,
        json!({}),
        json!({"github.com/tide/clock": called}),
    );
    assert_eq!(named(&by_itself()), ["Merge"]);
    differs(&orchard, json!({}), json!({ HERE: called }));
    assert_eq!(by_itself(), json!([]));
}

/// While the commit is on its way, something changes. Then nobody opens anything, and the page says that
/// the branch is there.
fn changes_on_the_way(
    allowed: bool,
    change: &dyn Fn(&Orchard, &str),
    says: &str,
) -> (Desk, Orchard, String) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    let orchard = Orchard::start(&desk.place);
    if allowed {
        agree(&orchard);
    }
    let (project, task) = finished_task(&orchard, &desk.place);
    let path = pull_request(&task);
    let would = orchard.get(&path);
    assert_eq!(would["sends"]["becomes"].is_null(), !allowed, "{would}");
    desk.set("lags", true);
    orchard.tap(&path, &mine(&would));
    until("the branch arrived", || {
        desk.github.join("arrived").exists()
    });
    change(&orchard, &project);
    desk.set("lags", false);
    let half = ended(&orchard, &task, 1);
    let why = text(&half["problem"]);
    assert!(why.contains(says), "{says}: {half}");
    assert!(why.contains("The branch was sent to tide/timer"), "{why}");
    assert_eq!((desk.by_gh(), desk.asked("create").len()), (0, 0), "{says}");
    assert_eq!(desk.branches(), 1);
    (desk, orchard, task)
}

#[test]
fn what_changes_while_the_commit_is_on_its_way_counts() {
    let hid = "You hid “Open” of the artifact type Pull request for github.com/tide/timer";
    changes_on_the_way(true, &|orchard, _| hides(orchard), hid);
    let gh = |orchard: &Orchard, project: &str| {
        opens(orchard, project, &at_github(), "gh");
    };
    changes_on_the_way(true, &gh, "You chose somebody else to open pull requests");
    // The same for `gh`, which was the only one that could.
    let kind = |orchard: &Orchard, _: &str| {
        agree(orchard);
        hides(orchard);
    };
    changes_on_the_way(false, &kind, hid);

    let team = |orchard: &Orchard, _: &str| {
        differs(
            orchard,
            json!({}),
            json!({ HERE: {"settings": {"team": "Night shift"}} }),
        );
    };
    let says = "How the artifact type Pull request opens it has changed since you sent this. Send it anew.";
    let (desk, orchard, task) = changes_on_the_way(true, &team, says);
    let path = pull_request(&task);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    until("it is opened", || {
        orchard.task(&task)["pullRequest"]["number"] == 7
    });
    assert_eq!(desk.asked("create")[0]["settings"]["team"], "Night shift");
}

/// Its files change, or nobody can read them any more, while somebody edits them.
#[test]
fn what_the_owner_hid_stays_so_while_the_kind_rests() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    let (project, task, path) = ready(&desk, &orchard);
    hides(&orchard);
    let folder = desk.place.data().join("artifact-types/pull");
    let change = |file: &str, text: &str| {
        let was = fs::read_to_string(folder.join(file)).unwrap();
        fs::write(folder.join(file), format!("{was}{text}")).unwrap();
        was
    };
    let refused = |says: &str| {
        let (code, no) = orchard.try_get(&path).unwrap();
        assert!(code == 422 && text(&no["message"]).contains(says), "{no}");
    };
    refused("You hid “Open” of the artifact type Pull request");
    change("main.mjs", "\n// Newer");
    refused("You hid “Open” of the artifact type Pull request");
    let whole = change("artifact-type.json", "}");
    refused("You hid “Open a new one” of the artifact type cafe/pull");
    fs::write(folder.join("artifact-type.json"), whole).unwrap();

    // One that the owner chose stands still too, and nobody takes its place.
    differs(
        &orchard,
        json!({}),
        json!({ HERE: {"settings": {"team": "Night shift"}} }),
    );
    agree(&orchard);
    let kind = opens(&orchard, &project, &at_github(), KIND);
    change("main.mjs", "\n// Newer still");
    refused("The files of the artifact type Pull request have changed.");
    opens(&orchard, &project, &kind, "gh");
    orchard.tap(&path, &mine(&orchard.get(&path)));
    assert_eq!(ended(&orchard, &task, 1)["state"], "opened");
    assert_eq!((desk.by_gh(), desk.asked("create").len()), (1, 0));
}

#[test]
fn an_id_of_another_one_is_not_linked() {
    let desk = Desk::new();
    let orchard = Orchard::start(&desk.place);
    let (_, task, path) = ready(&desk, &orchard);
    let repo = json!({"full_name": "tide/timer"});
    let theirs = json!([{"number": 8, "title": "Of somebody else", "body": "", "draft": false,
        "state": "open", "merged_at": null, "base": {"ref": "main", "repo": repo},
        "head": {"sha": "8".repeat(40), "repo": repo}}]);
    fs::write(desk.github.join("all"), theirs.to_string()).unwrap();
    let own = json!({"kindId": KIND, "theirs": "node-8", "taskId": task, "role": "Mine",
        "wants": []});
    let eight = orchard.tap("/api/artifacts", &own);
    let eight = orchard.tap(
        &format!("/api/artifacts/{}/look", text(&eight["id"])),
        &json!({}),
    );
    assert_eq!(eight["link"], "https://github.com/tide/timer/pull/8");
    fs::write(desk.github.join("all"), "[]").unwrap();

    desk.set("kind-wrong-id", true);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    assert_eq!(ended(&orchard, &task, 1)["state"], "opened");
    until("it was looked for", || !desk.asked("find").is_empty());
    // This waits for what goes on in it.
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    until("it was looked for again", || desk.asked("find").len() == 2);
    let sent = orchard.task(&task)["pullRequest"].clone();
    assert_eq!(
        (&sent["artifactId"], &sent["notLinked"]),
        (&Value::Null, &json!(true))
    );
    orchard.stop();
    desk.set("kind-wrong-id", false);
    let orchard = Orchard::start(&desk.place);
    until("it is linked", || {
        !orchard.task(&task)["pullRequest"]["artifactId"].is_null()
    });
    let sent = orchard.task(&task)["pullRequest"].clone();
    assert_ne!(sent["artifactId"], eight["id"]);
    assert_eq!(link(&orchard, &sent)["confirmed"], true);
}

/// Orchard pushes with the sign-in of this folder, so the artifact type has to find the same one.
#[test]
fn the_kind_signs_in_as_whoever_pushes() {
    let desk = Desk::new();
    let folder = desk.place.path("another-login").display().to_string();
    let orchard = Orchard::start_as(&desk.place, Some(("GH_CONFIG_DIR", &folder)));
    let (_, task, path) = ready(&desk, &orchard);
    orchard.tap(&path, &mine(&orchard.get(&path)));
    desk.is_there_once(&orchard, &task);
    assert_eq!(
        (desk.read("login").trim(), &*desk.read("kind-login")),
        (&*folder, &*folder)
    );
}

#[test]
fn only_a_receipt_for_this_tasks_own_open_request_keeps_its_rules_after_acceptance() {
    for found_later in [false, true] {
        let desk = Desk::new();
        follows_its_branch(&desk.there, &desk.github);
        let orchard = Orchard::start(&desk.place);
        let (project, task, path) = ready(&desk, &orchard);
        let who = json!({"may":"by_itself","conditions":[{"field":"state","is":"open"}]});
        let actions = json!({
            "thanks":{"title":"Say thanks","does":"comment","with":{"text":"Thanks"},"who":who},
            "run_ci":{"title":"Start checks","does":"comment","with":{"text":"/check"},"later":{"part":"bot/check"},"who":who}
        });
        differs(&orchard, actions, json!({}));
        let would = orchard.get(&path);
        let preview = would["sends"]["becomes"]["byItself"].as_array().unwrap();
        assert_eq!(preview.len(), 2, "{would}");
        for rule in preview {
            assert!(text(&rule["decision"]).contains("by itself"), "{rule}");
        }
        let orchard = if found_later {
            desk.set("kind-dies", true);
            orchard.tap(&path, &mine(&would));
            ended(&orchard, &task, 1);
            orchard.stop();
            desk.set("waited", true);
            let waited = desk.github.join("waited");
            Orchard::start_as(
                &desk.place,
                Some(("ORCHARD_WAITED", waited.to_str().unwrap())),
            )
        } else {
            orchard.tap(&path, &mine(&would));
            orchard
        };
        let sent = desk.is_there_once(&orchard, &task);
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        let shown = orchard.tap(&format!("{at}/look"), &json!({}));
        assert_eq!(shown["rules"].as_array().unwrap().len(), 2, "{shown}");
        for rule in shown["rules"].as_array().unwrap() {
            let before = preview
                .iter()
                .find(|r| r["action"] == rule["action"])
                .unwrap();
            if found_later {
                let ended = if rule["action"] == "thanks" {
                    "Comment ended"
                } else {
                    "Change ended"
                };
                assert!(text(&rule["decision"]).contains(ended), "{rule}");
            } else {
                assert_eq!(rule["decision"], before["decision"]);
            }
        }
        if !found_later {
            until("the comment and job reached the pull request", || {
                desk.comments() == 2
            });
            let mut comments: Vec<_> = desk
                .asked("act")
                .into_iter()
                .map(|a| a["input"]["text"].clone())
                .collect();
            comments.sort_by_key(Value::to_string);
            assert_eq!(comments, [json!("/check"), json!("Thanks")]);
        }
        let mut all: Value = serde_json::from_str(&desk.read("all")).unwrap();
        for state in ["closed", "merged"] {
            all[0]["state"] = "closed".into();
            if state == "merged" {
                all[0]["merged_at"] = "2026-01-01T00:00:00Z".into();
            }
            fs::write(desk.github.join("all"), all.to_string()).unwrap();
            orchard.try_get(&path).unwrap();
            assert_eq!(orchard.task(&task)["pullRequest"]["stands"], state);
            let stopped = orchard.tap(&format!("{at}/look"), &json!({}));
            for rule in stopped["rules"].as_array().unwrap() {
                assert!(!text(&rule["decision"]).contains("by itself"), "{rule}");
            }
            assert_eq!(desk.comments(), if found_later { 0 } else { 2 });
        }
        let archive = format!("/api/projects/{project}/archive");
        let card = orchard.get(&archive);
        orchard.tap(&archive,&json!({"newest":card["newest"],"openTasks":card["openTasks"],"stops":[],"pullRequests":[],"waitedForBy":[]}));
        assert_eq!(orchard.get(&at)["rules"], json!([]));
        assert_eq!(desk.comments(), if found_later { 0 } else { 2 });
        orchard.stop();
    }
}
