// Guards rights, tap, leaves, data: an agent only asks, the owner says what is sent, and it is sent once
// Runs with: outside
// In Orchard: no, A local port, and to start a sandbox for a project's checks, and Node
//! An agent asks for a pull request, and the owner sends it, changes it or says no. If they gave the right
//! for it, Orchard opens it once, and everything that they did not say yes to waits for them. A folder
//! stands in for GitHub.

mod approval_table;
mod automatic_writes;
#[allow(dead_code)] // Each journey uses its own part of it.
mod opening;
mod places;
mod program;
mod returned;
#[allow(dead_code)]
mod reviewed;
#[allow(dead_code)] // Each journey uses its own part of it.
mod sending;
mod shop;
mod start_paths;

use std::fs;

use opening::*;
use program::*;
use sending::*;
use serde_json::{Value, json};

const TITLE: &str = "Ring at eight";
const TEXT: &str = "Please read this, @kim. It fixes #12.";

fn wish(title: &str) -> Value {
    json!({"why": "The team reads it there.", "input": [{"name": "title", "value": title},
        {"name": "text", "value": TEXT}, {"name": "draft", "value": "false"}]})
}

fn begun(points: Option<&str>) -> (Desk, Orchard, String) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", Some(&wish(TITLE)));
    let orchard = Orchard::start_and_die_at(&desk.place, points);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    (desk, orchard, project)
}

fn may_create(project: &str) -> String {
    format!("/api/projects/{project}/may-create")
}

/// The tap that gives this right, as it is on screen.
fn right(orchard: &Orchard, project: &str, (who, draft, words): (&str, bool, bool)) -> Value {
    let now = orchard.get(&may_create(project));
    let mut choices = now["choices"].as_array().unwrap().iter();
    let is = |one: &&Value| {
        (&one["who"], &one["draft"], &one["words"]) == (&json!(who), &json!(draft), &json!(words))
    };
    let one = choices.find(is).unwrap_or_else(|| panic!("{now:#}"));
    let mut tap = with_id(one);
    tap["number"] = now["number"].clone();
    tap
}

fn allow(orchard: &Orchard, project: &str, choice: (&str, bool, bool)) -> Value {
    orchard.tap(&may_create(project), &right(orchard, project, choice))
}

fn accept_all(orchard: &Orchard, task: &str) {
    for phase in orchard.task(task)["phases"].as_array().unwrap() {
        let name = text(&phase["name"]);
        orchard.start_phase(task, name);
        orchard.until_status(task, name, "result");
        orchard.accept(task, name, true);
    }
}

/// What waits for the owner about pull requests that somebody asked for.
fn asks(orchard: &Orchard) -> Vec<Value> {
    let inbox = orchard.get("/api/inbox");
    let items = inbox["items"].as_array().unwrap().iter();
    let items = items.filter(|one| one["kind"] == "wish" && one["section"] == "needs_you");
    items.cloned().collect()
}

/// It was asked about for sure, because the page of the task says why it waits.
fn waits(orchard: &Orchard, task: &str, why: &str) {
    until(why, || !orchard.task(task)["wish"]["problem"].is_null());
    let wish = orchard.task(task)["wish"].clone();
    assert!(text(&wish["problem"]).contains(why), "{why}: {wish}");
    assert_eq!(wish["state"], "asks", "{wish}");
    let all = asks(orchard);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0]["detail"], wish["problem"]);
}

fn message(desk: &Desk, commit: &Value) -> String {
    git(&desk.there, &["log", "-1", "--format=%B", text(commit)])
}

#[test]
fn what_a_worker_asks_for_is_in_the_form_of_the_owner_and_leaves_with_their_tap() {
    let (desk, orchard, project) = begun(None);
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    let waiting = orchard.task(&task)["wish"].clone();
    assert_eq!(
        (&waiting["state"], &waiting["by"], &waiting["why"]),
        (
            &json!("waits"),
            &json!("agent"),
            &json!("The team reads it there.")
        )
    );
    assert_eq!(asks(&orchard), [Value::Null; 0]);
    let kept = desk.place.number("SELECT count(*) FROM create_wishes");
    assert_eq!(kept, Some(1), "asked twice is asked once");
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);

    let wish = orchard.task(&task)["wish"].clone();
    assert_eq!(wish["state"], "asks", "{wish}");
    assert_eq!(wish["id"], waiting["id"]);
    let all = asks(&orchard);
    assert_eq!((all.len(), &all[0]["why"]), (1, &wish["why"]), "{all:?}");
    nothing_left(&desk);

    let path = pull_request(&task);
    let would = orchard.get(&path);
    assert_eq!(would["title"], TITLE);
    let says = text(&would["text"]);
    assert!(says.starts_with("Please read this, "), "{says}");
    assert!(
        !says.contains("@kim") && !says.contains("fixes #12"),
        "{says}"
    );
    assert!(says.contains("Made with Orchard by"), "{says}");
    assert_eq!(would["textDoes"], Value::Null);
    let shown = &would["wish"];
    assert_eq!(shown["gave"], json!(["draft", "text", "title"]), "{shown}");
    assert_eq!(
        (&shown["ownTitle"], &shown["id"]),
        (&json!("Alarms"), &wish["id"])
    );
    assert!(text(&shown["ownText"]).contains("Secret words of the worker"));

    // Whoever did not see it says yes to something else.
    let mut send = with_id(&send_all(&would));
    assert_eq!(orchard.refused(&path, &send).0, 409);
    send["wish"] = shown["id"].clone();
    send["requestId"] = new_id().into();
    send["title"] = "Alarms at eight".into();
    orchard.tap(&path, &send);
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["title"], "Alarms at eight");
    assert_eq!(sent["allowedBy"], Value::Null);
    assert!(message(&desk, &sent["commit"]).starts_with("Alarms at eight\n"));
    // The same tap again, after an answer that got lost.
    orchard.tap(&path, &send);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(orchard.task(&task)["wish"], Value::Null);
    assert_eq!(asks(&orchard), [Value::Null; 0]);
}

/// The last result waits, with one tap that accepts it and sends its pull request as the page shows it.
fn last_of(orchard: &Orchard, project: &str) -> (String, String, Value) {
    let task = orchard.add_task(project, "Alarms");
    for name in ["Implement", "Verify", "Review"] {
        orchard.start_phase(&task, name);
        orchard.until_status(&task, name, "result");
        if name != "Review" {
            orchard.accept(&task, name, true);
        }
    }
    let shown = orchard.task(&task);
    let result = text(&phase(&shown, "Review")["result"]["id"]).to_owned();
    let would = orchard.get(&format!("{}?result={result}", pull_request(&task)));
    let (path, mut body) = decide(&shown, "Review", "accept");
    body["requestId"] = new_id().into();
    body["effects"] = effects(&shown, "send");
    body["sends"] = send_all(&would);
    body["sends"]["wish"] = would["wish"]["id"].clone();
    (task, path, body)
}

#[test]
fn what_an_agent_asks_for_goes_with_the_tap_that_accepts() {
    let (desk, orchard, project) = begun(None);
    let (task, path, body) = last_of(&orchard, &project);
    assert_eq!(body["sends"]["title"], TITLE);
    assert_eq!(body["sends"]["wish"], orchard.task(&task)["wish"]["id"]);

    // Whoever did not see it says yes to something else, and nothing is accepted.
    let mut other = with_id(&body);
    other["sends"].as_object_mut().unwrap().remove("wish");
    assert_eq!(orchard.refused(&path, &other).0, 409);
    assert_eq!(orchard.task(&task)["stage"], "open");
    nothing_left(&desk);

    orchard.tap(&path, &body);
    assert_eq!(desk.is_there_once(&orchard, &task)["title"], TITLE);
    assert_eq!(orchard.task(&task)["wish"], Value::Null);
    assert_eq!(asks(&orchard), [Value::Null; 0]);
}

/// A right would open it as soon as everything is accepted, with its own words.
#[test]
fn a_right_does_not_come_before_the_owner_who_accepts_and_sends_with_one_tap() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", Some(&wish(TITLE)));
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "accept recorded");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let (task, path, mut body) = last_of(&orchard, &project);
    allow(&orchard, &project, ("by_itself", true, false));
    body["sends"]["title"] = "My own words".into();
    hold.on();
    std::thread::scope(|scope| {
        let tap = scope.spawn(|| orchard.tap(&path, &body));
        hold.until_there();
        assert_eq!(orchard.task(&task)["stage"], "on_its_way");
        // This lets every right look at once.
        pause(&orchard, &project);
        go_on(&orchard, &project);
        stays_so(&orchard, &desk, &task);
        nothing_left(&desk);
        hold.go_on();
        tap.join().unwrap();
    });
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["title"], "My own words");
    assert_eq!(sent["allowedBy"], Value::Null);
}

#[test]
fn the_task_names_the_rule_that_opens_and_comments_without_a_tap() {
    for draft in [true, false] {
        let (desk, host, project) = begun(None);
        let mut comment = rule_by_itself(&host, "comment");
        comment["input"] = json!([{"name":"text","is":"Checked"}]);
        host.tap(&format!("/api/projects/{project}/rules"), &comment);
        let task = host.add_task(&project, "Alarms");
        let rows = |actions: &[&str], by_rule| {
            for action in actions {
                let row = host.action_row(&task, action);
                assert_eq!(row["workflow"], "No limit", "{row}");
                assert_eq!(
                    row["task"],
                    if by_rule { "By itself" } else { "Ask me" },
                    "{row}"
                );
                if by_rule {
                    assert_eq!(row["source"], "Project rule", "{row}");
                }
            }
        };
        rows(&["push", "open", "answer", "merge", "change"], false);
        rows(&["comment"], true);
        allow(&host, &project, ("by_itself", draft, false));
        rows(&["push", "open", "comment"], true);
        assert_eq!(desk.comments(), 0);
        accept_all(&host, &task);
        let sent = desk.is_there_once(&host, &task);
        assert_eq!(sent["draft"], draft);
        if draft {
            rows(&["push", "open"], true);
            rows(&["comment", "merge"], false);
            assert_eq!(desk.comments(), 0);
            continue;
        }
        until("the comment was written", || desk.comments() == 1);
        // This project uses cafe/pull. Only orchard/pull-request also counts its comments as replies.
        rows(&["push", "open", "comment"], true);
        rows(&["answer", "change", "merge"], false);
        assert_eq!(desk.merges(), 0);
    }
}

#[test]
fn the_task_names_the_agent_who_can_comment_before_opening() {
    fn allow_comment(host: &Orchard, project: &str, who: &str) {
        let mut comment = rule_by_itself(host, "comment");
        comment["who"] = who.into();
        comment["input"] = json!([{"name":"text","is":"Checked"}]);
        host.tap(&format!("/api/projects/{project}/rules"), &comment);
    }
    for (who, source) in [("lead", "Lead"), ("worker", "Worker")] {
        let (desk, host, project) = begun(None);
        host.add_lead(&project);
        let task = host.add_task(&project, "Alarms");
        allow_comment(&host, &project, who);
        let row = host.action_row(&task, "comment");
        assert_eq!(row["task"], "By itself", "{row}");
        assert_eq!(row["source"], source, "{row}");
        assert_eq!(desk.comments(), 0);
        host.stop();

        let (desk, host, project) = with_request_rules();
        host.add_lead(&project);
        let linked = host.add_task(&project, "Timers");
        linked_request(&desk, &host, &linked, None, false, 1, 0);
        allow_comment(&host, &project, who);
        let both = host.action_row(&linked, "comment");
        assert_eq!(both["task"], "By itself", "{both}");
        assert_eq!(
            both["source"],
            format!("{source} · Ask me for “By hand”"),
            "{both}"
        );
        assert_eq!(desk.comments(), 0);
    }
}

/// The words of an agent get into the pull request only if the owner said yes to that, and never into
/// the commit, whose words count.
#[test]
fn with_the_right_it_opens_once_and_the_commit_has_no_word_of_an_agent() {
    for words in [true, false] {
        let (desk, orchard, project) = begun(None);
        merges_by_itself(&orchard, &project);
        let now = allow(&orchard, &project, ("worker", false, words));
        let says = text(&now["now"]["says"]);
        for part in [
            "If the worker of a task asks for it",
            "github.com/tide/timer for main",
            "Kim <kim@example.com>",
            "“Merge” can happen by itself",
        ] {
            assert!(says.contains(part), "{part}: {says}");
        }
        assert_eq!(now["now"]["rests"], Value::Null, "{now:#}");
        let task = orchard.add_task(&project, "Alarms");
        accept_all(&orchard, &task);
        let sent = desk.is_there_once(&orchard, &task);
        assert_eq!(sent["allowedBy"], says);
        assert_eq!(orchard.action_row(&task, "open")["source"], "Worker");
        assert_eq!(sent["draft"], false, "the owner said that");
        let asked = desk.asked("create");
        assert_eq!(asked.len(), 1);
        let input = &asked[0]["input"];
        assert_eq!(input["title"], if words { TITLE } else { "Alarms" });
        assert_eq!(sent["title"], input["title"]);
        let body = text(&input["text"]);
        assert_eq!(body.starts_with("Please read this"), words, "{body}");
        assert!(body.contains("Made with Orchard by"), "{body}");
        assert_eq!(body.contains("- Rings: passed"), !words, "{body}");
        for word in ["Secret words", "A gap", "@kim", "fixes #12"] {
            assert!(!body.contains(word), "{word}: {body}");
        }
        let message = message(&desk, &sent["commit"]);
        assert!(message.starts_with("Alarms\n"), "{message}");
        for word in ["Ring", "read this", "Secret", "gap"] {
            assert!(!message.contains(word), "{word}: {message}");
        }
        // The other choice of the owner counts for it at once, as the sentence said.
        until("the rule acts", || desk.merges() == 1);
        assert_eq!(asks(&orchard), [Value::Null; 0]);

        // A second result goes nowhere without their tap, whoever asks.
        better(&orchard, &task, "Quieter.");
        let wish = orchard.task(&task)["wish"].clone();
        assert_eq!(wish["state"], "asks", "{wish}");
        assert_eq!(wish["allowed"], Value::Null, "{wish}");
        assert_eq!(asks(&orchard).len(), 1);
        assert_eq!(orchard.task(&task)["pullRequest"]["number"], 7);
        assert_eq!(desk.head(text(&sent["branch"])), sent["commit"]);
        assert_eq!(desk.asked("create").len(), 1);
        let would = orchard.get(&pull_request(&task));
        assert_eq!(would["sends"]["onto"], 7);
        assert_eq!(would["wish"]["gave"], json!(["title"]), "{would:#}");
    }
}

#[test]
fn nothing_leaves_before_the_owner_accepted_or_after_they_sent_it_back() {
    let (desk, orchard, project) = begun(None);
    allow(&orchard, &project, ("worker", true, true));
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    let first = orchard.task(&task)["wish"].clone();
    assert_eq!(
        (&first["state"], &first["allowed"]),
        (&json!("waits"), &json!(true))
    );
    // The next run asks for nothing.
    works(&desk, "", None);
    let task_now = orchard.until(&task, "Implement", |phase| {
        phase["checks"]
            .as_array()
            .is_some_and(|all| all.iter().all(|one| one["state"] == "pass"))
    });
    let (path, mut back) = decide(&task_now, "Implement", "send_back");
    back["note"] = "Quieter.".into();
    orchard.tap(&path, &back);
    let old = orchard.task(&task)["wish"].clone();
    assert_eq!((&old["state"], &old["id"]), (&json!("old"), &first["id"]));
    assert!(text(&old["problem"]).contains("sent back"), "{old}");
    orchard.until_status(&task, "Implement", "continue");
    orchard.resume(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    let old = orchard.task(&task)["wish"].clone();
    assert_eq!(old["state"], "old", "{old}");
    assert_eq!(asks(&orchard), [Value::Null; 0]);
    let would = orchard.get(&pull_request(&task));
    assert_eq!(
        (&would["wish"], &would["title"]),
        (&Value::Null, &json!("Alarms"))
    );
    let mut send = send_all(&would);
    send["wish"] = first["id"].clone();
    assert_eq!(orchard.refused(&pull_request(&task), &send).0, 409);
    nothing_left(&desk);
}

type Change = fn(&Desk, &Orchard, &str);

/// What the owner did not say yes to waits for them with the reason, and nothing of it is outside.
fn waits_after(check: &[&str], steps: &str, title: &str, change: Change, why: &str) {
    let desk = Desk::new();
    let asks = wish(title);
    works(&desk, steps, Some(&asks));
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, check);
    allow(&orchard, &project, ("by_itself", false, true));
    change(&desk, &orchard, &project);
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    waits(&orchard, &task, why);
    nothing_left(&desk);
    // Their own tap still sends it.
    let would = orchard.get(&pull_request(&task));
    assert_eq!(
        would["wish"]["problem"],
        orchard.task(&task)["wish"]["problem"]
    );
}

fn no_change(_: &Desk, _: &Orchard, _: &str) {}

#[test]
fn work_that_the_owner_has_to_look_at_waits_for_them() {
    let ci = "run mkdir -p .github/workflows\nappend .github/workflows/ci.yml on: push\n";
    waits_after(&[], "", TITLE, no_change, "No check ran");
    waits_after(&["false"], "", TITLE, no_change, "Not every check");
    waits_after(PASSES, ci, TITLE, no_change, ".github/workflows/ci.yml");
}

#[test]
fn another_place_or_author_than_the_owner_said_yes_to_waits_for_them() {
    waits_after(
        PASSES,
        "",
        TITLE,
        |desk, _, _| desk.set("public", true),
        "More people can read",
    );
    waits_after(
        PASSES,
        "",
        TITLE,
        |desk, _, _| drop(desk.place.git(&["config", "user.name", "Lee"])),
        "Its author would be Lee",
    );
    waits_after(
        PASSES,
        "",
        TITLE,
        |desk, orchard, project| {
            git(&desk.there, &["branch", "next", "main"]);
            let was = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
            let mut next = was.clone();
            next["branch"] = "next".into();
            let path = format!("/api/projects/{project}/upstream");
            orchard.tap(&path, &json!({ "upstream": next, "was": was }));
        },
        "You allowed this for main",
    );
}

#[test]
fn what_happens_afterwards_or_how_it_is_opened_is_part_of_the_yes() {
    waits_after(
        PASSES,
        "",
        TITLE,
        |_, orchard, project| merges_by_itself(orchard, project),
        "“Merge” can happen by itself there too",
    );
    waits_after(
        PASSES,
        "",
        TITLE,
        |_, orchard, _| differs(orchard, json!({"create": {"title": "Open it"}}), json!({})),
        "has changed since you allowed this",
    );
}

/// The Lead accepted it, so nobody but the owner can say that it leaves.
#[test]
fn a_result_that_only_the_lead_accepted_waits_for_the_owner() {
    waits_if_decided(
        "role='lead', permission='setting', setting=1, generation=1, reason='Fine.'",
        "The Lead accepted",
    );
}

/// The checks accepted a step before the last one. That starts the next step, and no more.
#[test]
fn work_with_a_step_that_only_the_checks_accepted_waits_for_the_owner() {
    waits_if_decided(
        "role='checks', permission='beforehand', beforehand=1
        WHERE turn=(SELECT min(turn) FROM result_decisions)",
        "Its checks accepted a step of it",
    );
}

/// The work is there and the right rests. Then a decision about it is like this one, and the right goes on.
fn waits_if_decided(like: &str, why: &str) {
    let (desk, orchard, project) = begun(None);
    allow(&orchard, &project, ("by_itself", true, false));
    let pausing = orchard.get(&format!("/api/projects/{project}/pause"));
    let pause = json!({ "newest": pausing["newest"] });
    let task = orchard.add_task(&project, "Alarms");
    for phase in orchard.task(&task)["phases"].as_array().unwrap() {
        orchard.start_phase(&task, text(&phase["name"]));
        orchard.until_status(&task, text(&phase["name"]), "result");
        if phase
            == orchard.task(&task)["phases"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()
        {
            break;
        }
        orchard.accept(&task, text(&phase["name"]), true);
    }
    // While the project is paused the right rests.
    orchard.tap(&format!("/api/projects/{project}/pause"), &pause);
    orchard.accept_all(&task);
    let now = orchard.get(&may_create(&project));
    assert_eq!(now["now"]["rests"], "This project is paused.");
    nothing_left(&desk);
    orchard.stop();
    desk.place
        .sql(&format!("UPDATE result_decisions SET {like}"));
    let orchard = Orchard::start(&desk.place);
    nothing_left(&desk);
    let pausing = orchard.get(&format!("/api/projects/{project}/pause"));
    let on = json!({ "pause": pausing["newest"], "starts": [] });
    orchard.tap(&format!("/api/projects/{project}/go-on"), &on);
    waits(&orchard, &task, why);
    nothing_left(&desk);
}

#[test]
fn a_no_of_the_owner_counts_for_the_same_work_whoever_asks_again() {
    let (desk, orchard, project) = begun(None);
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    let id = orchard.task(&task)["wish"]["id"].clone();
    let path = format!("/api/tasks/{task}/wish/decline");
    let no = with_id(&json!({ "wish": id }));
    assert_eq!(orchard.tap(&path, &no)["wish"], Value::Null);
    orchard.tap(&path, &no);
    let (status, _) = orchard.refused(&path, &json!({ "wish": id }));
    assert_eq!(status, 409);

    allow(&orchard, &project, ("by_itself", true, false));
    orchard.accept(&task, "Implement", true);
    // A later run that changes nothing hands in the same commit and asks as well.
    let asks_again = format!(
        "call take_messages {{}}\ncall create_artifact {}\ncall finish_phase {{\"summary\": \
         \"Fine\", \"gaps\": [], \"handled\": \"$ids\"}}\nfinish\n",
        wish("Another title")
    );
    desk.place.script("default", &asks_again);
    orchard.accept_all(&task);
    let log = orchard.log_text(phase(&orchard.task(&task), "Verify"));
    assert!(log.contains("orchard create_artifact"), "{log}");
    assert_eq!(asks(&orchard), [Value::Null; 0]);
    assert_eq!(orchard.task(&task)["wish"], Value::Null);
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    // Another task of the same project opens, so Orchard looked at both.
    desk.place.script("default", "call take_messages {}\ncall finish_phase {\"summary\": \"Done\", \"gaps\": [], \"handled\": \"$ids\"}\nfinish\n");
    let other = orchard.add_task(&project, "Louder");
    accept_all(&orchard, &other);
    until("the other one is open", || {
        orchard.task(&other)["pullRequest"]["state"] == "opened"
    });
    assert_eq!(orchard.task(&task)["pullRequest"], Value::Null);
    assert_eq!(desk.asked("create").len(), 1);
}

/// Orchard dies there, and the next one finds what is there.
fn stops(point: &str) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", Some(&wish(TITLE)));
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("worker", true, true));
    let task = orchard.add_task(&project, "Alarms");
    orchard.stop();
    let orchard = Orchard::start_and_die_at(&desk.place, Some(point));
    orchard.start_phase(&task, "Implement");
    if point != "wish kept" {
        for name in ["Implement", "Verify", "Review"] {
            if name != "Implement" {
                orchard.start_phase(&task, name);
            }
            orchard.until_status(&task, name, "result");
            let now = orchard.until(&task, name, checks_ended);
            let (path, body) = decide(&now, name, "accept");
            // The last one can be answered or not.
            let _ = orchard.try_tap(&path, &with_id(&body));
        }
    }
    orchard.died();
    // The time in which something can still arrive there is over.
    desk.set("waited", true);
    let waited = desk.github.join("waited");
    let waited = ("ORCHARD_WAITED", waited.to_str().unwrap());
    let orchard = Orchard::start_as(&desk.place, Some(waited));
    if point == "wish kept" {
        let kept = orchard.task(&task)["wish"].clone();
        assert_eq!(kept["state"], "waits", "{kept}");
        orchard.resume(&task, "Implement");
        orchard.until_status(&task, "Implement", "result");
        orchard.accept(&task, "Implement", true);
        orchard.accept_all(&task);
    }
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["title"], TITLE, "{point}");
    assert_eq!(desk.read("opened"), "7\n", "{point}: opened once");
    let open = "SELECT count(*) FROM create_wishes WHERE state<>'replaced'";
    assert_eq!(desk.place.number(open), Some(1), "{point}");
    assert_eq!(asks(&orchard), [Value::Null; 0]);
}

#[test]
fn a_stop_before_anything_leaves_opens_it_once_all_the_same() {
    ["wish kept", "create ready", "create recorded"]
        .into_iter()
        .for_each(stops);
}

#[test]
fn a_stop_while_it_leaves_opens_it_once_all_the_same() {
    ["kind asked", "sending ended"].into_iter().for_each(stops);
}

const BY_TAP: &str = "Another tap sent this task's work already, so this one sent nothing.";
const BY_RIGHT: &str =
    "Orchard sent this task's work already, as you allowed, so this tap sent nothing.";

fn too_late(orchard: &Orchard, path: &str, tap: &Value, says: &str) {
    let (code, why) = orchard.refused(path, tap);
    assert!(code == 409 && why.contains(says), "{code}: {why}");
}

/// Orchard tries once more by itself. After that the owner hears of it.
#[test]
fn one_that_fails_goes_on_once_and_then_waits_for_the_owner() {
    let (desk, orchard, project) = begun(None);
    desk.set("kind-refuses", true);
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    let first = ended(&orchard, &task, 1);
    assert_eq!(desk.asked("create").len(), 1);
    let half = |orchard: &Orchard| {
        let inbox = orchard.get("/api/inbox");
        let items = inbox["items"].as_array().unwrap().iter();
        items.filter(|one| one["kind"] == "pull_request").count()
    };
    assert_eq!(half(&orchard), 0, "Orchard goes on with it");
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    ended(&orchard, &task, 2);
    assert_eq!(half(&orchard), 1);
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    let sent = orchard.task(&task)["pullRequest"].clone();
    assert_eq!(sent["shown"]["tries"], 2, "{sent}");
    assert_eq!(desk.asked("create").len(), 2);

    // A right that is gone does not go on with anything, and the owner still can.
    desk.set("kind-refuses", false);
    let path = pull_request(&task);
    let finishes = format!("{path}/finish");
    // This is a tap too, and it sends nothing.
    let leave = json!({ "shown": sent["shown"], "problem": sent["problem"] });
    orchard.tap(&format!("{path}/leave"), &leave);
    let anew = send_all(&orchard.get(&path));
    let older = json!({ "shown": first["shown"] });
    too_late(&orchard, &finishes, &older, BY_RIGHT);
    let finish = json!({ "shown": sent["shown"] });
    orchard.tap(&finishes, &finish);
    desk.is_there_once(&orchard, &task);
    // A right sent it first, but it was a tap that went through now.
    for (path, tap) in [(&finishes, &finish), (&finishes, &older), (&path, &anew)] {
        too_late(&orchard, path, tap, BY_TAP);
    }
    assert_eq!(desk.asked("create").len(), 3);
}

/// One stopped on its way, and then something changes about the right that sent it.
fn does_not_go_on_after(change: Change) -> String {
    let (desk, orchard, project) = begun(None);
    desk.set("kind-refuses", true);
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    ended(&orchard, &task, 1);
    change(&desk, &orchard, &project);
    desk.set("kind-refuses", false);
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    let half = || {
        let inbox = orchard.get("/api/inbox");
        let mut items = inbox["items"].as_array().unwrap().iter();
        items.any(|one| one["kind"] == "pull_request")
    };
    until("it is for the owner now", half);
    assert_eq!(desk.asked("create").len(), 1);
    let sent = orchard.task(&task)["pullRequest"].clone();
    assert_eq!(
        (&sent["state"], &sent["shown"]["tries"]),
        (&json!("half"), &json!(1))
    );
    text(&sent["problem"]).to_owned()
}

#[test]
fn a_right_that_ended_or_is_about_something_else_goes_on_with_nothing() {
    does_not_go_on_after(|_, orchard, project| {
        let number = orchard.get(&may_create(project))["number"].clone();
        let end = with_id(&json!({ "number": number }));
        let now = orchard.tap(&may_create(project), &end);
        assert_eq!((&now["now"], &now["number"]), (&Value::Null, &json!(0)));
        orchard.tap(&may_create(project), &end);
    });
    let why = does_not_go_on_after(|desk, _, _| {
        desk.place.git(&["config", "user.name", "Lee"]);
    });
    assert!(why.contains("Its author would be Lee"), "{why}");
}

/// What the inbox says of a task that is not over.
fn lines(inbox: &Value, task: &str) -> Vec<String> {
    let items = inbox["items"].as_array().unwrap().iter();
    let its = items.filter(|one| one["taskId"] == task && one["section"] != "settled");
    its.map(|one| format!("{} {}", text(&one["section"]), text(&one["kind"])))
        .collect()
}

fn says(orchard: &Orchard, task: &str) -> Vec<String> {
    lines(&orchard.get("/api/inbox"), task)
}

/// The page and Home say what the inbox says, so it has one line for as long as nobody else is at it.
#[test]
fn accepted_work_needs_the_owner_until_they_open_it_or_say_no() {
    let (desk, orchard, project) = begun(None);
    let says = |task: &str| says(&orchard, task);
    let asked = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &asked);
    assert_eq!(says(&asked), ["needs_you wish"], "one line for one tap");
    let id = orchard.task(&asked)["wish"]["id"].clone();
    orchard.tap(&wish_tap(&asked, "decline"), &json!({ "wish": id }));
    assert_eq!(says(&asked), ["waiting waiting"], "nobody works on it");

    works(&desk, "", None);
    let task = orchard.add_task(&project, "Louder");
    accept_all(&orchard, &task);
    assert_eq!(says(&task), ["needs_you to_open"]);
    let path = pull_request(&task);
    orchard.tap(&path, &with_id(&send_all(&orchard.get(&path))));
    desk.is_there_once(&orchard, &task);
    assert_eq!(says(&task), [""; 0], "the rest happens at GitHub");
}

/// Changes the pull request at GitHub.
fn at_github(desk: &Desk, change: impl Fn(&mut Value)) {
    let mut all: Value = serde_json::from_str(&desk.read("all")).unwrap();
    change(&mut all[0]);
    fs::write(desk.github.join("all"), all.to_string()).unwrap();
}

/// Orchard asks GitHub, and reads the branch, at each tap that starts something which waits for a merge.
fn asks_github(orchard: &Orchard, waits: &str) {
    let (path, body) = start(&orchard.task(waits), "Implement");
    orchard.try_tap(&path, &body).unwrap();
}

fn until_seen(orchard: &Orchard, (waits, task): (&str, &str), stands: &str) {
    until("Orchard sees it", || {
        asks_github(orchard, waits);
        orchard.task(task)["pullRequest"]["stands"] == stands
    });
}

#[test]
fn work_that_is_in_no_pull_request_or_nobody_can_find_needs_the_owner() {
    let (desk, orchard, project) = begun(None);
    works(&desk, "", None);
    let task = orchard.add_task(&project, "Louder");
    let after = orchard.add_task(&project, "Alarms");
    let plan = json!({ "version": orchard.task(&after)["plan"]["version"], "waits": [
        { "on": task, "step": "phase", "phase": "Implement", "until": "merged" }] });
    orchard.tap(&format!("/api/tasks/{after}/waits"), &plan);
    accept_all(&orchard, &task);
    let path = pull_request(&task);
    orchard.tap(&path, &with_id(&send_all(&orchard.get(&path))));
    desk.is_there_once(&orchard, &task);

    at_github(&desk, |one| one["state"] = "closed".into());
    until_seen(&orchard, (&after, &task), "closed");
    assert_eq!(says(&orchard, &task), ["waiting waiting"]);
    better(&orchard, &task, "Quieter.");
    assert_eq!(
        says(&orchard, &task),
        ["needs_you to_open"],
        "it is in none"
    );

    fs::write(desk.github.join("number"), "8").unwrap();
    orchard.tap(&path, &with_id(&send_all(&orchard.get(&path))));
    until("another one is open", || {
        orchard.task(&task)["pullRequest"]["stands"] == "open"
    });
    // Somebody pushes something else there and merges that.
    at_github(&desk, |one| {
        one["state"] = "closed".into();
        one["merged_at"] = "2026-01-01T00:00:00Z".into();
        one["merge_commit_sha"] = "2".repeat(40).into();
        one["head"]["sha"] = "1".repeat(40).into();
    });
    // While nobody can read the branch, the work may well be in it.
    let away = desk.there.with_extension("away");
    fs::rename(&desk.there, &away).unwrap();
    until_seen(&orchard, (&after, &task), "merged");
    assert_eq!(says(&orchard, &task), [""; 0]);
    fs::rename(&away, &desk.there).unwrap();
    until("Orchard looked for it", || {
        asks_github(&orchard, &after);
        says(&orchard, &task) == ["needs_you to_settle"]
    });
    let inbox = orchard.get("/api/inbox");
    let mut items = inbox["items"].as_array().unwrap().iter();
    let item = items.find(|one| one["kind"] == "to_settle").unwrap();
    let detail = text(&item["detail"]);
    assert!(
        detail.contains("does not find this work in main"),
        "{detail}"
    );

    // Either word of the owner settles it.
    let say = |reached: bool| {
        let now = orchard.task(&task);
        let words = now["plan"]["words"].as_array().unwrap().iter();
        let newest = words.filter_map(|word| word["number"].as_i64()).max();
        let word = json!({ "resultId": now["pullRequest"]["resultId"], "point": "merged",
            "newest": newest.unwrap_or(0), "reached": reached });
        orchard.tap(&format!("/api/tasks/{task}/points"), &word);
    };
    say(false);
    assert_eq!(says(&orchard, &task), ["waiting waiting"]);
    say(true);
    assert_eq!(says(&orchard, &task), [""; 0]);
}

/// Any agent can link something, and what was open once can be closed.
#[test]
fn a_linked_pull_request_silences_the_request_only_while_it_is_open() {
    let desk = Desk::new();
    let kind = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let mut says_kind: Value = serde_json::from_str(&fs::read_to_string(&kind).unwrap()).unwrap();
    says_kind["icon"] = "pull_request".into();
    fs::write(&kind, says_kind.to_string()).unwrap();
    works(&desk, "", None);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let task = orchard.add_task(&project, "Louder");
    accept_all(&orchard, &task);
    assert_eq!(says(&orchard, &task), ["needs_you to_open"]);

    let repo = json!({ "full_name": "tide/timer" });
    let theirs = json!([{ "number": 7, "title": "By hand", "body": "", "draft": false,
        "state": "open", "merged_at": null, "user": { "login": "kim" },
        "head": { "sha": "1".repeat(40), "repo": repo }, "base": { "ref": "main", "repo": repo } }]);
    fs::write(desk.github.join("all"), theirs.to_string()).unwrap();
    let new = json!({ "kindId": KIND, "theirs": "node-7", "taskId": task, "wants": [],
        "role": "Opened by hand", "place": "github.com/tide/timer" });
    let linked = orchard.tap("/api/artifacts", &new);
    assert_eq!(says(&orchard, &task), [""; 0], "it goes on there");
    at_github(&desk, |one| one["state"] = "closed".into());
    let look = format!("/api/artifacts/{}/look", text(&linked["id"]));
    until("it is read again", || {
        orchard.tap(&look, &json!({}));
        says(&orchard, &task) == ["needs_you to_open"]
    });
}

/// The inbox is read while the tap that accepts and sends is between its two steps.
#[test]
fn nobody_is_asked_to_open_what_they_are_just_sending() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "accept recorded|way read");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let (task, path, body) = last_of(&orchard, &project);
    let held = desk.place.path("hold.here");
    let there = || fs::read_dir(&held).map_or(vec![], |all| all.flatten().collect::<Vec<_>>());
    hold.on();
    std::thread::scope(|scope| {
        let tap = scope.spawn(|| orchard.tap(&path, &body));
        hold.until_there();
        let first = there()[0].path();
        hold.on();
        let inbox = scope.spawn(|| orchard.get("/api/inbox"));
        until("the inbox is read", || there().len() == 2);
        fs::remove_file(first).unwrap();
        tap.join().unwrap();
        hold.go_on();
        let asks = lines(&inbox.join().unwrap(), &task);
        assert!(!asks.contains(&"needs_you to_open".into()), "{asks:?}");
    });
    desk.is_there_once(&orchard, &task);
}

#[test]
fn a_new_right_opens_nothing_that_was_accepted_before() {
    let (desk, orchard, project) = begun(None);
    works(&desk, "", None);
    let old = orchard.add_task(&project, "Louder");
    accept_all(&orchard, &old);
    allow(&orchard, &project, ("by_itself", true, false));
    let new = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &new);
    // Orchard looks at the older one first.
    desk.is_there_once(&orchard, &new);
    assert_eq!(orchard.task(&old)["pullRequest"], Value::Null);
    assert_eq!(orchard.task(&old)["wish"], Value::Null);
}

#[test]
fn a_tap_after_a_right_opened_it_hears_that() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "create ready");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    hold.on();
    accept_all(&orchard, &task);
    hold.until_there();
    let path = pull_request(&task);
    let tap = send_all(&orchard.get(&path));
    hold.go_on();
    desk.is_there_once(&orchard, &task);
    too_late(&orchard, &path, &tap, BY_RIGHT);
    assert_eq!(desk.asked("create").len(), 1);
}

/// The page says so only as long as it is true: not while the artifact type that opens it is hidden, and again after that. What an
/// agent asked for stays with the owner instead, and only their yes to it opens it.
#[test]
fn work_that_came_back_asks_to_be_opened_only_while_somebody_can_open_it() {
    for agent_asked in [false, true] {
        for taps_while_hidden in [false, true] {
            opens_only_while_somebody_can(agent_asked, taps_while_hidden);
        }
    }
}

fn opens_only_while_somebody_can(agent_asked: bool, taps_while_hidden: bool) {
    let (desk, orchard, project) = begun(None);
    if !agent_asked {
        works(&desk, "", None);
    }
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    let phases = orchard.task(&task)["phases"].as_array().unwrap().clone();
    for (at, phase) in phases.iter().enumerate() {
        let name = text(&phase["name"]);
        orchard.start_phase(&task, name);
        orchard.until_status(&task, name, "result");
        if at + 1 == phases.len() {
            // Or it would leave before the owner drops it.
            pause(&orchard, &project);
        }
        orchard.accept(&task, name, true);
    }
    let path = format!("/api/tasks/{task}");
    let shown = orchard.task(&task);
    orchard.tap(&format!("{path}/drop"), &dropping(&shown));
    let up = json!({"publication": approval(&shown)["publication"],
        "resultId": dropping(&shown)["resultId"]});
    orchard.tap(&format!("{path}/take-up"), &up);
    assert_eq!(orchard.task(&task).get("rulesRest"), None);
    go_on(&orchard, &project);
    let asks = || {
        until("asked", || orchard.task(&task).get("rulesRest").is_some());
        orchard.task(&task)["rulesRest"].clone()
    };
    let before = asks();
    let title = &before["then"][0]["title"];
    assert_eq!(title, "Open the pull request of this work");
    let still_asks = before["then"][0]["stillAsks"] == true;
    assert_eq!(still_asks, agent_asked, "{before}");

    let tap = |rests: &Value| json!({"tasks": [{"taskId": task, "since": rests["since"], "then": [rests["then"][0]["id"]]}]});
    let let_act = format!("{path}/let-rules-act");
    differs(&orchard, json!({ "create": { "hide": true } }), json!({}));
    assert_eq!(orchard.task(&task).get("rulesRest"), None);
    assert_eq!(orchard.refused(&let_act, &tap(&before)).0, 409);
    if taps_while_hidden {
        // Nobody can ask about it, and that does not keep the owner from letting rules act. It asks as soon as it can.
        let nothing = json!({"tasks": [{"taskId": task, "since": before["since"], "then": []}]});
        orchard.tap(&let_act, &nothing);
        assert_eq!(desk.branches(), 0, "it is hidden");
    }
    differs(&orchard, json!({}), json!({}));
    if !agent_asked {
        let rests = asks();
        assert_eq!(desk.branches(), 0, "nobody tapped");
        orchard.tap(&let_act, &tap(&rests));
    }
    if agent_asked {
        let shown = orchard.task(&task);
        assert_eq!(shown.get("rulesRest"), None, "no rule would open it");
        assert_eq!(shown["wish"]["state"], "asks", "{shown}");
        let why = text(&shown["wish"]["problem"]);
        assert!(why.contains("it waits for you"), "{why}");
        nothing_left(&desk);
        let open = pull_request(&task);
        let would = orchard.get(&open);
        let mut send = send_all(&would);
        send["wish"] = would["wish"]["id"].clone();
        orchard.tap(&open, &send);
    }
    desk.is_there_once(&orchard, &task);
    orchard.stop();
}

/// The place of the work does not answer, so nobody can say what would be opened. That keeps no tap for the rules back, and
/// Home names the work until the right asked.
#[test]
fn rules_can_act_again_while_the_place_does_not_answer() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "create chosen");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    for name in ["Implement", "Verify", "Review"] {
        orchard.start_phase(&task, name);
        orchard.until_status(&task, name, "result");
        if name == "Review" {
            // Or it would leave before the owner drops it.
            pause(&orchard, &project);
        }
        orchard.accept(&task, name, true);
    }
    let path = format!("/api/tasks/{task}");
    let shown = orchard.task(&task);
    orchard.tap(&format!("{path}/drop"), &dropping(&shown));
    let up = json!({"publication": approval(&shown)["publication"],
        "resultId": dropping(&shown)["resultId"]});
    orchard.tap(&format!("{path}/take-up"), &up);
    hold.on();
    go_on(&orchard, &project);
    hold.until_there();
    let home = || says(&orchard, &task);
    assert_eq!(home(), ["needs_you to_open"]);

    let away = desk.there.with_extension("away");
    fs::rename(&desk.there, &away).unwrap();
    let since = desk
        .place
        .rows("SELECT CAST(at AS TEXT) FROM resting_rules");
    let since: i64 = since[0].parse().unwrap();
    let tap = json!({"tasks": [{"taskId": task, "since": since, "then": []}]});
    orchard.tap(&format!("{path}/let-rules-act"), &tap);
    assert_eq!(home(), ["needs_you to_open"], "no list named it");
    fs::rename(&away, &desk.there).unwrap();
    hold.go_on();
    until("asked", || orchard.task(&task).get("rulesRest").is_some());
    nothing_left(&desk);
    orchard.stop();
}

/// The worker asked before anybody accepted its work, so there was nothing to ask the owner yet when they let their rules
/// act. The page does not say that it opens by itself, and it does not.
#[test]
fn what_a_worker_asked_for_too_early_to_be_on_the_list_waits_for_the_owner() {
    for was_replaced in [false, true] {
        waits_though_too_early(was_replaced);
    }
}

fn waits_though_too_early(was_replaced: bool) {
    let (desk, orchard, project) = begun(None);
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    let says = || {
        let wish = orchard.task(&task)["wish"].clone();
        (wish["state"].clone(), wish["allowed"].clone())
    };
    assert_eq!(says(), (json!("waits"), json!(true)));
    let path = format!("/api/tasks/{task}");
    let shown = orchard.task(&task);
    orchard.tap(&format!("{path}/drop"), &dropping(&shown));
    let up = json!({"publication": approval(&shown)["publication"]});
    orchard.tap(&format!("{path}/take-up"), &up);
    assert_eq!(says(), (json!("waits"), Value::Null));
    // Something else of the task would be on the list, so the owner taps.
    let since = desk
        .place
        .rows("SELECT CAST(at AS TEXT) FROM resting_rules");
    let since: i64 = since[0].parse().unwrap();
    let tap = json!({"tasks": [{"taskId": task, "since": since, "then": []}]});
    orchard.tap(&format!("{path}/let-rules-act"), &tap);
    assert_eq!(says(), (json!("waits"), Value::Null));

    if was_replaced {
        // As if somebody asked for something else since, and that is over too.
        desk.place
            .sql("UPDATE create_wishes SET state='replaced', ended_by='lead', ended_at=1");
    }
    orchard.accept(&task, "Implement", true);
    let phases = orchard.task(&task)["phases"].as_array().unwrap().clone();
    for name in phases.iter().skip(1).map(|phase| text(&phase["name"])) {
        orchard.start_phase(&task, name);
        orchard.until_status(&task, name, "result");
        orchard.accept(&task, name, true);
    }
    waits(&orchard, &task, "it waits for you");
    nothing_left(&desk);
    orchard.stop();
}

#[test]
fn what_is_opened_another_way_since_is_out_of_date_and_nobody_can_send_it() {
    let (desk, orchard, project) = begun(None);
    let task = orchard.add_task(&project, "Alarms");
    orchard.accept_all(&task);
    let path = pull_request(&task);
    let would = orchard.get(&path);
    let mut send = send_all(&would);
    send["wish"] = would["wish"]["id"].clone();
    assert_eq!(asks(&orchard).len(), 1);
    let is_old = |says: &str| {
        let wish = orchard.task(&task)["wish"].clone();
        assert_eq!(wish["state"], "old", "{wish}");
        assert!(text(&wish["problem"]).contains(says), "{says}: {wish}");
        assert_eq!(asks(&orchard), [Value::Null; 0]);
        let (status, _) = orchard.refused(&path, &send);
        assert!([409, 422].contains(&status), "{status}");
        nothing_left(&desk);
    };
    differs(&orchard, json!({"create": {"title": "Open it"}}), json!({}));
    is_old("different since");
    hides(&orchard);
    is_old("hid");
    differs(&orchard, json!({}), json!({}));
    let now = orchard.task(&task);
    assert_eq!(now["wish"]["state"], "asks", "it is as it was");
    // The owner fixed the draft at the artifact type, so no agent can say something else and no right either.
    let fixed = json!({"create": {"with": {"draft": true}}});
    differs(&orchard, fixed, json!({}));
    let choices = orchard.get(&may_create(&project))["choices"].clone();
    let choices = choices.as_array().unwrap().clone();
    assert!(!choices.is_empty());
    assert!(
        choices.iter().all(|one| one["draft"] == true),
        "{choices:?}"
    );
    works(&desk, "", Some(&wish("Louder")));
    better(&orchard, &task, "Louder.");
    let log = orchard.log_text(phase(&orchard.task(&task), "Implement"));
    assert!(log.contains("always"), "{log}");
}

#[test]
fn a_dropped_task_and_a_task_with_later_work_say_that_it_is_out_of_date() {
    let (desk, orchard, project) = begun(None);
    let task = orchard.add_task(&project, "Alarms");
    orchard.accept_all(&task);
    works(&desk, "", None);
    better(&orchard, &task, "Quieter.");
    let old = orchard.task(&task)["wish"].clone();
    assert_eq!(old["state"], "old", "{old}");
    assert_eq!(orchard.get(&pull_request(&task))["wish"], Value::Null);
    works(&desk, "", Some(&wish(TITLE)));
    better(&orchard, &task, "Louder.");
    assert_eq!(orchard.task(&task)["wish"]["state"], "asks");
    let drop = dropping(&orchard.task(&task));
    orchard.tap(&format!("/api/tasks/{task}/drop"), &drop);
    let old = orchard.task(&task)["wish"].clone();
    assert!(text(&old["problem"]).contains("dropped"), "{old}");
    assert_eq!(asks(&orchard), [Value::Null; 0]);
    nothing_left(&desk);
}

/// A right is for what comes after it. Older work leaves only once somebody asks for it since.
#[test]
fn a_lead_asks_for_accepted_work_and_a_new_right_opens_nothing_old() {
    let (desk, orchard, project) = begun(None);
    works(&desk, "", None);
    desk.place.script("lead", "hang\n");
    let (old, asked) = (
        orchard.add_task(&project, "Louder"),
        orchard.add_task(&project, "Alarms"),
    );
    orchard.accept_all(&old);
    orchard.accept_all(&asked);
    orchard.add_lead(&project);
    allow(&orchard, &project, ("lead", true, false));
    let write = json!({ "text": "Ask for Alarms.", "accountId": "stand-in",
        "signedIn": orchard.signed_in("stand-in"), "generation": 0, "working": false,
        "newest": 0 });
    orchard.tap(&format!("/api/projects/{project}/lead/messages"), &write);
    let of_lead = "SELECT phase FROM runs JOIN phases ON id=phase WHERE task IS NULL";
    until("the Lead runs", || !desk.place.rows(of_lead).is_empty());
    let id = desk.place.rows(of_lead).remove(0);
    let lead = json!({ "id": id, "run": { "generation": 1 } });
    let ask = |given: Value| call(&desk.place, &lead, "create_artifact", &given);
    let no = ask(json!({ "input": [], "why": "It is done." })).unwrap_err();
    assert!(no.contains("`task`"), "{no}");
    let no = ask(json!({ "task": "t-99", "input": [], "why": "It is done." })).unwrap_err();
    assert!(no.contains("cannot"), "{no}");
    let mine = json!({ "task": asked, "input": [], "why": "It is done." });
    ask(mine.clone()).unwrap();
    until("it is open", || {
        orchard.task(&asked)["pullRequest"]["state"] == "opened"
    });
    desk.is_there_once(&orchard, &asked);
    let again = ask(mine).unwrap();
    assert_eq!(again["state"], "opened", "{again}");
    assert_eq!(again["link"], "https://github.com/tide/timer/pull/7");
    assert_eq!(orchard.task(&old)["pullRequest"], Value::Null);
    assert_eq!(desk.asked("create").len(), 1);
}

#[test]
fn the_right_is_one_sentence_that_the_owner_saw() {
    let (desk, orchard, project) = begun(None);
    let path = may_create(&project);
    let tap = right(&orchard, &project, ("worker", true, false));
    let mut other = tap.clone();
    other["says"] = "Everything is fine.".into();
    assert_eq!(orchard.refused(&path, &other).0, 409);
    let mut lead = tap.clone();
    lead["who"] = "lead".into();
    assert_eq!(orchard.refused(&path, &lead).0, 409, "there is no Lead");
    orchard.tap(&path, &tap);
    // The same tap again changes nothing, and another one from the same screen is too late.
    assert_eq!(orchard.tap(&path, &tap)["number"], 1);
    let (_, why) = orchard.refused(&path, &with_id(&json!({ "number": 0 })));
    assert!(!why.is_empty());

    // The setting for actions cannot give it, and ends it with everything else.
    let of_action = json!({"kindId": KIND, "action": "create", "who": "by_itself", "input": [],
        "conditions": [], "shown": shown(&orchard, KIND), "number": 0});
    let (_, why) = orchard.refused(&format!("/api/projects/{project}/rules"), &of_action);
    assert!(why.contains("its own setting"), "{why}");
    assert_eq!(
        orchard.get(&format!("/api/projects/{project}/rules"))["rules"],
        json!([])
    );
    orchard.tap(&format!("/api/projects/{project}/rules/end"), &json!({}));
    assert_eq!(orchard.get(&path)["now"], Value::Null);

    // GitHub's program has no artifact type that the owner agreed to, so only they can use it.
    let at = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
    opens(&orchard, &project, &at, "gh");
    let now = orchard.get(&path);
    assert_eq!(now["choices"], json!([]), "{now}");
    assert!(text(&now["why"]).contains("gh"), "{now}");
    nothing_left(&desk);
}

#[test]
fn data_from_right_before_goes_on_and_nothing_of_it_opens_by_itself() {
    let desk = Desk::new();
    let (sent, project) = from_before(&desk, include_str!("from-44.sql"));
    let before = desk.place.rows("SELECT title || text FROM sendings");
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let accepted = "t12";
    let now = orchard.task(sent);
    assert_eq!(now["pullRequest"]["state"], "opened", "{now}");
    assert_eq!(
        (&now["wish"], &now["pullRequest"]["allowedBy"]),
        (&Value::Null, &Value::Null)
    );
    let rules = orchard.get(&format!("/api/projects/{project}/rules"));
    assert_eq!(rules["rules"][0]["action"], "merge", "{rules}");
    let now = orchard.get(&may_create(&project));
    assert_eq!((&now["number"], &now["now"]), (&json!(0), &Value::Null));
    allow(&orchard, &project, ("by_itself", true, false));
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    assert_eq!(orchard.task(accepted)["pullRequest"], Value::Null);
    assert_eq!(desk.asked("create"), [Value::Null; 0]);
    let after = desk.place.rows("SELECT title || text FROM sendings");
    assert_eq!(after, before);
    let one_each = "SELECT sql FROM sqlite_master WHERE name='one_action_rule'";
    let one_each = desk.place.rows(one_each).remove(0);
    assert!(one_each.contains("binds IS NULL"), "{one_each}");
    // The numbers of the rules go on.
    let numbers = desk
        .place
        .rows("SELECT number || action FROM action_rules ORDER BY number");
    assert_eq!(numbers.last().unwrap(), "2create", "{numbers:?}");
    assert!(fs::metadata(desk.place.data()).is_ok());
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Decides {
    No,
    AnotherRight,
    /// They take it back, and give it again once this one has ended.
    NoRight,
    Pause,
}

fn take_back(orchard: &Orchard, project: &str) {
    let number = orchard.get(&may_create(project))["number"].clone();
    orchard.tap(&may_create(project), &json!({ "number": number }));
}

/// The owner gives the right again, and the next work goes by it.
fn counts_again(orchard: &Orchard, desk: &Desk, project: &str) {
    allow(orchard, project, ("worker", true, false));
    let next = orchard.add_task(project, "Bells");
    accept_all(orchard, &next);
    let sent = desk.is_there_once(orchard, &next);
    assert!(sent["allowedBy"].is_string(), "{sent}");
}

/// The owner decides something while the right is at work, held at this point or in the middle of the push.
fn held_at(point: &str, decides: Decides) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", Some(&wish(TITLE)));
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, point);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("worker", true, false));
    let task = orchard.add_task(&project, "Alarms");
    for name in ["Implement", "Verify"] {
        orchard.start_phase(&task, name);
        orchard.until_status(&task, name, "result");
        orchard.accept(&task, name, true);
    }
    orchard.start_phase(&task, "Review");
    orchard.until_status(&task, "Review", "result");
    let id = orchard.task(&task)["wish"]["id"].clone();
    let is_push = point == "push";
    match is_push {
        true => desk.set("lags", true),
        false => hold.on(),
    }
    orchard.accept(&task, "Review", true);
    match is_push {
        true => until("the push arrives", || desk.github.join("arrived").exists()),
        false => hold.until_there(),
    }
    let began = point != "create chosen";
    let now = orchard.task(&task);
    if began {
        assert_eq!(now["pullRequest"]["state"], "sending", "{now}");
        assert_eq!(now["pullRequest"]["wish"], id, "it can still be stopped");
    }
    match decides {
        Decides::No => {
            let said = orchard.tap(&wish_tap(&task, "decline"), &json!({ "wish": id }));
            assert_eq!(said["saidNo"]["id"], id);
        }
        // With the same words, so only its number says that it is another one.
        Decides::AnotherRight => drop(allow(&orchard, &project, ("worker", true, false))),
        Decides::NoRight => take_back(&orchard, &project),
        Decides::Pause => pause(&orchard, &project),
    }
    match is_push {
        true => desk.set("lags", false),
        false => hold.go_on(),
    }
    if !began {
        stays_so(&orchard, &desk, &task);
        nothing_left(&desk);
        assert_eq!(orchard.task(&task)["pullRequest"], Value::Null);
        match decides {
            Decides::Pause => {
                go_on(&orchard, &project);
                desk.is_there_once(&orchard, &task);
            }
            Decides::NoRight => counts_again(&orchard, &desk, &project),
            _ => {}
        }
        return;
    }
    let half = ended(&orchard, &task, 1);
    assert_eq!(half["state"], "half", "{half}");
    let why = text(&half["problem"]);
    let says = match decides {
        Decides::No => "You stopped it",
        Decides::AnotherRight | Decides::NoRight => "You took back the right that sent it",
        Decides::Pause => "This project was paused",
    };
    assert!(why.contains(says), "{point}, {decides:?}: {why}");
    let (branches, there) = match point {
        "push" | "create opens" => (
            1,
            "The branch was sent to tide/timer, and no pull request for main has this commit",
        ),
        _ => (0, "Nothing of it is at tide/timer"),
    };
    assert!(why.contains(there), "{point}, {decides:?}: {why}");
    let at_github = (desk.branches(), desk.by_gh());
    assert_eq!(at_github, (branches, 0), "{point}, {decides:?}");
    stays_so(&orchard, &desk, &task);
    if decides == Decides::Pause {
        // It rested, and goes on by itself.
        go_on(&orchard, &project);
        desk.is_there_once(&orchard, &task);
        return;
    }
    if decides == Decides::NoRight && branches == 0 {
        counts_again(&orchard, &desk, &project);
        let old = orchard.task(&task)["pullRequest"].clone();
        assert_eq!(old["state"], "half", "a new right goes on with nothing old");
        return;
    }
    // Not after a restart either. The owner still can.
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    stays_so(&orchard, &desk, &task);
    let finish = json!({ "shown": orchard.task(&task)["pullRequest"]["shown"] });
    orchard.tap(&format!("{}/finish", pull_request(&task)), &finish);
    desk.is_there_once(&orchard, &task);
    let now = orchard.task(&task);
    assert_eq!(now["saidNo"], Value::Null, "they sent it themselves");
}

fn held_everywhere(decides: Decides) {
    std::thread::scope(|all| {
        for point in [
            "create chosen",
            "create held",
            "create pushes",
            "push",
            "create opens",
        ] {
            all.spawn(move || held_at(point, decides));
        }
    });
}

#[test]
fn a_no_on_the_way_stops_what_a_right_sends() {
    held_everywhere(Decides::No);
}

#[test]
fn another_right_does_not_go_on_with_what_the_one_before_began() {
    held_everywhere(Decides::AnotherRight);
}

#[test]
fn a_right_that_is_taken_back_on_the_way_sends_nothing_more_until_it_is_given_again() {
    held_everywhere(Decides::NoRight);
}

#[test]
fn a_pause_on_the_way_holds_what_a_right_sends_until_it_is_over() {
    held_everywhere(Decides::Pause);
}

/// The looks at GitHub begin with everything as the owner allowed it, and end with something else.
#[test]
fn what_the_right_does_not_name_stops_it_before_the_push_too() {
    std::thread::scope(|all| {
        for point in ["create held", "create pushes"] {
            for is_author in [true, false] {
                all.spawn(move || {
                    let (desk, orchard, project, hold) = held_by_right(point);
                    let task = orchard.add_task(&project, "Alarms");
                    hold.on();
                    accept_all(&orchard, &task);
                    hold.until_there();
                    match is_author {
                        true => drop(desk.place.git(&["config", "user.name", "Lee"])),
                        false => merges_by_itself(&orchard, &project),
                    }
                    hold.go_on();
                    let half = ended(&orchard, &task, 1);
                    let why = text(&half["problem"]);
                    let says = match is_author {
                        true => "Its author would be Lee",
                        false => "“Merge” can happen by itself there too",
                    };
                    assert!(why.contains(says), "{point}: {why}");
                    assert!(why.contains(NOTHING_THERE), "{point}: {why}");
                    stays_so(&orchard, &desk, &task);
                    nothing_left(&desk);
                });
            }
        }
    });
}

/// A right by itself, in a Host that can be held at this point.
fn held_by_right(point: &str) -> (Desk, Orchard, String, Hold) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, point);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("by_itself", false, false));
    (desk, orchard, project, hold)
}

const NOTHING_THERE: &str = "Nothing of it is at tide/timer";
const BRANCH_THERE: &str =
    "The branch was sent to tide/timer, and no pull request for main has this commit";

/// Orchard goes on once by itself after a failure. A pause is none, so it does not use that up.
#[test]
fn a_pause_in_the_second_try_holds_it_only_until_it_is_over() {
    std::thread::scope(|all| {
        for (point, there) in [
            ("create pushes", NOTHING_THERE),
            ("create opens", BRANCH_THERE),
        ] {
            all.spawn(move || {
                let (desk, orchard, project, hold) = held_by_right(point);
                hook(&desk.there, "pre-receive", "exit 1");
                let task = orchard.add_task(&project, "Alarms");
                accept_all(&orchard, &task);
                let half = ended(&orchard, &task, 1);
                assert!(
                    text(&half["problem"]).contains("could not be sent"),
                    "{half}"
                );
                hook(&desk.there, "pre-receive", "exit 0");
                hold.on();
                pause(&orchard, &project);
                go_on(&orchard, &project);
                hold.until_there();
                pause(&orchard, &project);
                let pending = orchard.get(&format!("/api/projects/{project}/pause"));
                hold.go_on();
                let line = &pending["actions"][0];
                assert_eq!(line["taskId"], task, "{point}: {pending}");
                assert!(
                    text(&line["says"]).contains("tide/timer")
                        && text(&line["says"]).contains("may go on"),
                    "{point}: {pending}"
                );
                let half = ended(&orchard, &task, 2);
                let why = text(&half["problem"]);
                assert!(why.contains("This project was paused"), "{point}: {why}");
                assert!(why.contains(there), "{point}: {why}");
                stays_so(&orchard, &desk, &task);
                let page = orchard.get(&format!("/api/projects/{project}/pause"));
                assert_eq!(
                    page["sendings"],
                    json!([{
                        "shown": half["shown"], "taskId": task, "title": "Alarms",
                        "repository": "tide/timer", "branch": half["branch"]
                    }]),
                    "{point}: {page}"
                );
                go_on(&orchard, &project);
                let sent = desk.is_there_once(&orchard, &task);
                assert_eq!(sent["shown"]["tries"], 3, "{sent}");
            });
        }
    });
}

#[test]
fn taking_back_the_right_while_paused_stops_the_first_send_too() {
    let (desk, orchard, project, _hold) = held_by_right("create opens");
    let (task, path, mut body) = last_of(&orchard, &project);
    body.as_object_mut().unwrap().remove("sends");
    pause(&orchard, &project);
    body["effects"] = effects(&orchard.task(&task), "accept");
    orchard.tap(&path, &body);
    let page = || orchard.get(&format!("/api/projects/{project}/pause"));
    assert_eq!(page()["actions"][0]["taskId"], task);
    take_back(&orchard, &project);
    assert_eq!(page()["actions"], Value::Null);
    go_on(&orchard, &project);
    stays_so(&orchard, &desk, &task);
    assert!(desk.asked("create").is_empty());
}

#[test]
fn the_pause_lists_only_what_the_right_still_sends() {
    let (desk, orchard, project, hold) = held_by_right("create opens");
    let task = orchard.add_task(&project, "Alarms");
    hold.on();
    accept_all(&orchard, &task);
    hold.until_there();
    pause(&orchard, &project);
    hold.go_on();
    let half = ended(&orchard, &task, 1);
    let page = || orchard.get(&format!("/api/projects/{project}/pause"));
    assert_eq!(page()["sendings"][0]["shown"], half["shown"]);
    take_back(&orchard, &project);
    assert_eq!(page()["sendings"], Value::Null);
    go_on(&orchard, &project);
    stays_so(&orchard, &desk, &task);
    assert_eq!(orchard.task(&task)["pullRequest"]["shown"], half["shown"]);
}

/// A pause or a right that ended is not about the owner's own tap. That they do not want this work any
/// more, or want it elsewhere, is, until Orchard asks for the pull request.
#[test]
fn the_owners_own_tap_goes_on_unless_they_take_back_what_it_was_about() {
    std::thread::scope(|all| {
        for what in ["pause and right", "drop", "result", "place", "kind"] {
            all.spawn(move || own_tap_held(what, "create pushes", KIND));
            all.spawn(move || own_tap_held(what, "create opens", KIND));
        }
    });
}

#[test]
fn the_owners_own_tap_is_asked_about_again_before_gh_opens_it_too() {
    std::thread::scope(|all| {
        for what in ["pause and right", "drop", "result", "place"] {
            all.spawn(move || own_tap_held(what, "create opens", "gh"));
        }
    });
}

/// The owner does this while their own tap is held there. Before the opening it is a "Finish", with the
/// branch at GitHub since the first try.
fn own_tap_held(what: &str, point: &str, opener: &str) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, point);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let is_gh = opener == "gh";
    if is_gh {
        let at = goes_to(&orchard);
        opens(&orchard, &project, &at, "gh");
    } else {
        allow(&orchard, &project, ("worker", true, false));
    }
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    let path = pull_request(&task);
    let send = send_all(&orchard.get(&path));
    let refuses = if is_gh { "refuses" } else { "kind-refuses" };
    let before = usize::from(point == "create opens");
    if before == 1 {
        desk.set(refuses, true);
        orchard.tap(&path, &send);
        let half = ended(&orchard, &task, 1);
        desk.set(refuses, false);
        hold.on();
        orchard.tap(
            &format!("{path}/finish"),
            &json!({ "shown": half["shown"] }),
        );
    } else {
        hold.on();
        orchard.tap(&path, &send);
    }
    hold.until_there();
    let says = match what {
        "drop" => {
            let drop = dropping(&orchard.task(&task));
            orchard.tap(&format!("/api/tasks/{task}/drop"), &drop);
            "You dropped this task."
        }
        "result" => {
            reopen(&orchard, &task, "Quieter.");
            "The result that it was for does not count any more."
        }
        "place" => {
            goes_to_next(&orchard, &desk, &project);
            "This project's work goes somewhere else now."
        }
        "kind" => {
            differs(&orchard, json!({ "create": { "hide": true } }), json!({}));
            "You hid"
        }
        _ => {
            if !is_gh {
                take_back(&orchard, &project);
            }
            pause(&orchard, &project);
            ""
        }
    };
    hold.go_on();
    if says.is_empty() {
        desk.is_there_once(&orchard, &task);
        return;
    }
    let half = ended(&orchard, &task, if before == 0 { 1 } else { 2 });
    let why = text(&half["problem"]);
    let about = format!("{what}, {point}, {opener}: {why}");
    assert_eq!(half["state"], "half", "{about}");
    assert!(why.contains(says), "{about}");
    let there = if before == 0 {
        NOTHING_THERE
    } else {
        BRANCH_THERE
    };
    assert!(why.contains(there), "{about}");
    assert_eq!(desk.branches(), before, "{about}");
    let asked = desk.asked("create").len() + desk.by_gh();
    assert_eq!(asked, before, "only the first try asked: {about}");
}

/// As the owner's tap sends it, so without when Orchard read it.
fn goes_to(orchard: &Orchard) -> Value {
    let mut at = orchard.get("/api/projects")[0]["upstream"].clone();
    at.as_object_mut().unwrap().remove("readAt");
    at
}

fn goes_to_next(orchard: &Orchard, desk: &Desk, project: &str) {
    git(&desk.there, &["branch", "next", "main"]);
    let was = goes_to(orchard);
    let mut next = was.clone();
    next["branch"] = "next".into();
    let path = format!("/api/projects/{project}/upstream");
    orchard.tap(&path, &json!({ "upstream": next, "was": was }));
}

/// Its pull request is open, so that one stays, with what was sent before.
#[test]
fn a_later_commit_is_held_back_too_if_it_is_about_something_else_now() {
    std::thread::scope(|all| {
        for what in ["result", "place"] {
            all.spawn(move || {
                let desk = Desk::new();
                follows_its_branch(&desk.there, &desk.github);
                works(&desk, "", None);
                let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "create pushes");
                agree(&orchard);
                let project = project(&orchard, &desk, PASSES);
                let task = orchard.add_task(&project, "Alarms");
                accept_all(&orchard, &task);
                let path = pull_request(&task);
                orchard.tap(&path, &send_all(&orchard.get(&path)));
                let first = desk.is_there_once(&orchard, &task);
                better(&orchard, &task, "Quieter.");
                let would = orchard.get(&path);
                assert_eq!(would["sends"]["onto"], 7, "{would}");
                hold.on();
                orchard.tap(&path, &send_all(&would));
                hold.until_there();
                let says = match what {
                    "result" => {
                        reopen(&orchard, &task, "Louder.");
                        "The result that it was for does not count any more."
                    }
                    _ => {
                        goes_to_next(&orchard, &desk, &project);
                        "This project's work goes somewhere else now."
                    }
                };
                hold.go_on();
                let half = ended(&orchard, &task, 1);
                assert_eq!(half["state"], "half", "{what}: {half}");
                let why = text(&half["problem"]);
                assert!(why.contains(says), "{what}: {why}");
                let there = "The pull request has only what you sent before.";
                assert!(why.contains(there), "{what}: {why}");
                assert_eq!(desk.head(text(&first["branch"])), first["commit"], "{what}");
            });
        }
    });
}

/// From there on nobody can take it back, so the page does not say that anybody did.
#[test]
fn a_no_that_comes_too_late_is_refused() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", Some(&wish(TITLE)));
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "create may open");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("worker", true, false));
    let task = orchard.add_task(&project, "Alarms");
    hold.on();
    accept_all(&orchard, &task);
    hold.until_there();
    assert_eq!(orchard.task(&task)["pullRequest"]["wish"], Value::Null);
    let id = desk.place.rows("SELECT id FROM create_wishes").remove(0);
    let no = json!({ "wish": id });
    assert_eq!(orchard.refused(&wish_tap(&task, "decline"), &no).0, 409);
    hold.go_on();
    desk.is_there_once(&orchard, &task);
    assert_eq!(orchard.task(&task)["saidNo"], Value::Null);
}

/// Whatever files come later, only the owner opens something, until they let the right count here again.
#[test]
fn a_no_holds_for_the_task_and_not_only_for_its_files() {
    for early in [true, false] {
        let (desk, orchard, project) = begun(None);
        let task = orchard.add_task(&project, "Alarms");
        orchard.start_phase(&task, "Implement");
        orchard.until_status(&task, "Implement", "result");
        if !early {
            orchard.accept(&task, "Implement", true);
            orchard.accept_all(&task);
        }
        let wish_now = || orchard.task(&task)["wish"].clone();
        let id = wish_now()["id"].clone();
        let decline = wish_tap(&task, "decline");
        let said = orchard.tap(&decline, &json!({ "wish": id }));
        assert_eq!(said["saidNo"]["id"], id);
        assert_eq!(said["saidNo"]["rule"], Value::Null, "there is no right yet");
        let right = allow(&orchard, &project, ("by_itself", true, false));
        assert_eq!(orchard.task(&task)["saidNo"]["rule"], right["number"]);
        works(&desk, "append more.txt y\n", Some(&wish("Another title")));
        match early {
            true => {
                let now = orchard.until(&task, "Implement", checks_ended);
                let (path, mut back) = decide(&now, "Implement", "send_back");
                back["note"] = "Quieter.".into();
                orchard.tap(&path, &back);
                orchard.until_status(&task, "Implement", "continue");
                orchard.resume(&task, "Implement");
                orchard.until_status(&task, "Implement", "result");
                orchard.accept(&task, "Implement", true);
                orchard.accept_all(&task);
            }
            false => better(&orchard, &task, "Quieter."),
        }
        // An agent can ask again for the new result, and that waits for the owner's tap.
        let again = wish_now();
        assert_eq!(
            (&again["state"], &again["allowed"]),
            (&json!("asks"), &Value::Null)
        );
        assert_eq!(asks(&orchard).len(), 1);
        stays_so(&orchard, &desk, &task);
        nothing_left(&desk);

        // They let it count again, and that is for what comes from then on, as with a new right.
        let no = orchard.task(&task)["saidNo"].clone();
        let again = json!({ "no": no["id"], "rule": no["rule"] });
        let said = orchard.tap(&wish_tap(&task, "let-rule-count"), &again);
        assert_eq!(said["saidNo"], Value::Null);
        stays_so(&orchard, &desk, &task);
        nothing_left(&desk);
        works(&desk, "append most.txt y\n", None);
        better(&orchard, &task, "Louder.");
        desk.is_there_once(&orchard, &task);
    }
}

#[test]
fn putting_away_what_is_out_of_date_decides_nothing() {
    let (desk, orchard, project) = begun(None);
    allow(&orchard, &project, ("worker", true, false));
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    let away = wish_tap(&task, "put-away");
    let first = json!({ "wish": orchard.task(&task)["wish"]["id"] });
    // The page said that it is old, and it is not.
    assert_eq!(orchard.refused(&away, &first).0, 409);
    let now = orchard.until(&task, "Implement", checks_ended);
    let (path, mut back) = decide(&now, "Implement", "send_back");
    back["note"] = "Quieter.".into();
    orchard.tap(&path, &back);
    let said = orchard.tap(&away, &first);
    assert_eq!(
        (&said["wish"], &said["saidNo"]),
        (&Value::Null, &Value::Null)
    );
    orchard.until_status(&task, "Implement", "continue");
    orchard.resume(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    desk.is_there_once(&orchard, &task);
}

#[test]
fn another_account_than_the_owner_said_yes_to_waits_for_them() {
    waits_after(
        PASSES,
        "",
        TITLE,
        |desk, _, _| signs_in(desk, "kim", 34),
        "The account kim would open it",
    );
    waits_after(
        PASSES,
        "",
        TITLE,
        |desk, _, _| desk.set("nobody", true),
        "does not say which account",
    );
}

#[test]
fn a_right_names_the_account_and_there_is_none_without_it() {
    let (desk, orchard, project) = begun(None);
    desk.set("nobody", true);
    let now = orchard.get(&may_create(&project));
    assert_eq!(now["choices"], json!([]), "{now}");
    assert!(text(&now["why"]).contains("does not say which account"));
    desk.set("nobody", false);
    let now = allow(&orchard, &project, ("by_itself", true, false));
    let says = text(&now["now"]["says"]);
    assert!(
        says.contains("the account kim at github.com opens it"),
        "{says}"
    );
    let binds = desk.place.rows("SELECT binds FROM action_rules");
    assert!(binds[0].contains("\"github.com/12\""), "{binds:?}");
    // The same person with a new name.
    signs_in(&desk, "kim-at-tide", 12);
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    desk.is_there_once(&orchard, &task);
}

const KIMS: &str = "made-up-token-of-12";

/// A right by itself, whose sending is held at this point or in the middle of the push. What happens
/// there comes before it goes on.
fn sends_while(point: &str, happens: impl Fn(&Desk)) -> (Desk, Orchard, String) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let file = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let mut says: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let gh = desk.place.scripts().join("gh");
    says["token"] = json!([gh, "auth", "token", "--hostname", "github.com"]);
    fs::write(file, says.to_string()).unwrap();
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, point);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    let is_push = point == "push";
    match is_push {
        true => desk.set("lags", true),
        false => hold.on(),
    }
    accept_all(&orchard, &task);
    match is_push {
        true => until("the push arrives", || desk.github.join("arrived").exists()),
        false => hold.until_there(),
    }
    happens(&desk);
    match is_push {
        true => desk.set("lags", false),
        false => hold.go_on(),
    }
    (desk, orchard, task)
}

fn is_nowhere_to_read(desk: &Desk) {
    assert!(!desk.read("asked").contains("made-up"), "in no argument");
    let kept = "SELECT problem || seen || text || operation FROM sendings";
    assert!(!desk.place.rows(kept).concat().contains("made-up"));
}

/// Who is signed in once the token was asked who it is changes nothing for this sending, neither for the
/// push nor for the opening.
#[test]
fn everything_that_a_right_sends_goes_with_the_one_token_that_was_checked() {
    std::thread::scope(|all| {
        for point in ["create held", "push", "create opens"] {
            all.spawn(move || {
                let (desk, orchard, task) = sends_while(point, |desk| signs_in(desk, "lee", 34));
                desk.is_there_once(&orchard, &task);
                assert_eq!(desk.read("kind-token"), format!("{KIMS} {KIMS}"), "{point}");
                let with = desk.read("with");
                let looks: Vec<_> = with
                    .lines()
                    .filter(|one| one.contains("state=all"))
                    .collect();
                assert!(looks.len() > 1, "{point}: {with}");
                assert!(
                    looks.iter().all(|one| one.starts_with(KIMS)),
                    "{point}: {with}"
                );
                // Before the push, and before the opening.
                let asked = format!("{KIMS} api --hostname github.com --method GET user");
                assert!(with.matches(&asked).count() > 1, "{point}: {with}");
                // Once it is there, the artifact type looks at it with a token of its own.
                let (sending, _) = with.rsplit_once(KIMS).unwrap();
                assert_eq!(sending.matches("auth token").count(), 1, "{point}: {with}");
                is_nowhere_to_read(&desk);
            });
        }
    });
}

#[test]
fn another_account_before_the_token_is_taken_sends_nothing() {
    let (desk, orchard, task) = sends_while("create recorded", |desk| signs_in(desk, "lee", 34));
    let half = ended(&orchard, &task, 1);
    let why = text(&half["problem"]);
    assert!(why.contains("The account lee would open it"), "{why}");
    stays_so(&orchard, &desk, &task);
    nothing_left(&desk);
}

/// Nobody gets another token for it, also not after a restart, so the owner decides.
#[test]
fn a_token_that_stops_working_on_the_way_ends_it() {
    std::thread::scope(|all| {
        for point in ["create held", "push", "create opens"] {
            all.spawn(move || {
                let (desk, orchard, task) = sends_while(point, |desk| desk.set("stopped", true));
                let half = ended(&orchard, &task, 1);
                assert_eq!(half["state"], "half", "{point}: {half}");
                let why = text(&half["problem"]);
                assert!(why.contains("gh is not signed in"), "{point}: {why}");
                desk.set("stopped", false);
                orchard.stop();
                let orchard = Orchard::start(&desk.place);
                stays_so(&orchard, &desk, &task);
                let half = orchard.task(&task)["pullRequest"].clone();
                assert_eq!(half["shown"]["tries"], 1, "{point}: {half}");
                assert_eq!(
                    desk.read("with").matches("auth token").count(),
                    1,
                    "{point}"
                );
                is_nowhere_to_read(&desk);
                // The owner still can, with what they are signed in as then.
                let finish = json!({ "shown": half["shown"] });
                orchard.tap(&format!("{}/finish", pull_request(&task)), &finish);
                desk.is_there_once(&orchard, &task);
            });
        }
    });
}

/// GitHub or `gh` can repeat it, and the page then does not.
#[test]
fn a_token_is_in_no_reason_why_it_stopped() {
    let (desk, orchard, task) = sends_while("push", |desk| desk.set("tells", true));
    let half = ended(&orchard, &task, 1);
    let why = text(&half["problem"]);
    assert!(why.contains("No answer for (a token)"), "{why}");
    is_nowhere_to_read(&desk);
}

/// Nobody can tell whose token another program prints.
#[test]
fn a_kind_with_a_token_from_elsewhere_needs_the_tap() {
    let (desk, orchard, project) = begun(None);
    let file = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let mut says: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    says["token"] = json!(["printf", "made-up-token"]);
    fs::write(file, says.to_string()).unwrap();
    until("it is another artifact type", || {
        orchard.get("/api/kinds")["attached"][0]["agreed"] != json!(true)
    });
    agree(&orchard);
    let now = orchard.get(&may_create(&project));
    assert_eq!(now["choices"], json!([]), "{now}");
    assert!(
        text(&now["why"]).contains("another program than gh"),
        "{now}"
    );
}

/// The sentence says that it is no draft. Only together with the words of the agent it says that they
/// can want one.
#[test]
fn a_wish_for_a_draft_counts_only_if_the_sentence_says_so() {
    let mut wants = wish(TITLE);
    wants["input"][2]["value"] = "true".into();
    for words in [true, false] {
        let (desk, orchard, project) = begun(None);
        works(&desk, "", Some(&wants));
        let now = allow(&orchard, &project, ("worker", false, words));
        let says = text(&now["now"]["says"]);
        assert_eq!(says.contains("unless the agent wants one"), words, "{says}");
        let (task, path, _) = last_of(&orchard, &project);
        let page = orchard.task(&task);
        let (_, body) = decide(&page, "Review", "accept");
        assert_eq!(
            body["effects"][0]["kind"],
            if words { "draft" } else { "open" },
            "{says}"
        );
        orchard.tap(&path, &body);
        let sent = desk.is_there_once(&orchard, &task);
        assert_eq!(sent["draft"], words, "{says}");
    }
}

/// What the owner chose at the artifact type counts for a right too, and its sentence says so.
#[test]
fn the_sentence_says_what_the_owner_chose_at_the_kind() {
    let (desk, orchard, project) = begun(None);
    let starts = json!({"create": {"starts": {"draft": true, "text": "Read the notes first."}}});
    differs(&orchard, starts, json!({}));
    let choices = orchard.get(&may_create(&project))["choices"].clone();
    let choices = choices.as_array().unwrap();
    assert!(!choices.is_empty());
    for one in choices {
        assert_eq!(one["draft"], true, "it begins as one: {one}");
        assert!(text(&one["says"]).contains("It is a draft"), "{one}");
    }
    let now = allow(&orchard, &project, ("by_itself", true, false));
    let says = text(&now["now"]["says"]);
    let yours = "Its text is your own words, as you chose them for it. Its title is Orchard’s own";
    assert!(says.contains(yours), "{says}");

    // The phases after the work can be left out, and it goes all the same.
    assert!(
        says.contains("A phase that you left out does not stop it"),
        "{says}"
    );
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    orchard.accept(&task, "Implement", true);
    let page = orchard.task(&task);
    let leave =
        json!({ "rest": page["rest"], "effects":[page["afterEnding"]["accept"][0]["fact"]] });
    orchard.tap(&format!("/api/tasks/{task}/leave-out"), &leave);
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["draft"], true);
    let asked = desk.asked("create").remove(0);
    assert_eq!(asked["input"]["text"], "Read the notes first.");

    // One that is fixed is that for the agents too.
    let fixed = json!({"create": {"with": {"draft": false, "title": "From Orchard"}}});
    differs(&orchard, fixed, json!({}));
    let choices = orchard.get(&may_create(&project))["choices"].clone();
    for one in choices.as_array().unwrap() {
        let says = text(&one["says"]);
        assert!(says.contains("It is no draft. "), "{says}");
        assert!(says.contains("Its title is your own words"), "{says}");
    }
}

/// Another artifact type has an action with the name of the right, and the owner says who may do that.
#[test]
fn an_action_called_create_has_a_rule_like_every_other_one() {
    let (desk, orchard, project) = begun(None);
    let (kinds, other) = (desk.place.data().join("artifact-types"), "tide/ticket");
    let says = fs::read_to_string(kinds.join("pull/artifact-type.json")).unwrap();
    let mut says: Value = serde_json::from_str(&says).unwrap();
    says["name"] = other.into();
    says.as_object_mut().unwrap().remove("creates");
    says["actions"][0]["name"] = "create".into();
    says["finds"][0]["starts"] = json!(["https://tickets.test/"]);
    says["finds"][0]["example"] = "https://tickets.test/1".into();
    fs::create_dir(kinds.join("ticket")).unwrap();
    fs::write(kinds.join("ticket/artifact-type.json"), says.to_string()).unwrap();
    fs::copy(kinds.join("pull/main.mjs"), kinds.join("ticket/main.mjs")).unwrap();
    agree_to(&orchard, other);
    let action = kind(&orchard, other)["actions"][0].clone();
    assert_eq!(action["name"], "create");
    allow(&orchard, &project, ("by_itself", true, false));
    let path = format!("/api/projects/{project}/rules");
    let mut rule = json!({"kindId": other, "action": "create", "who": "by_itself", "input": [],
        "conditions": [{"field": "state", "is": "open"}], "shown": action["shown"], "number": 0});
    let now = orchard.tap(&path, &rule);
    let one = &now["rules"][0];
    assert_eq!(
        (&one["kindId"], &one["action"]),
        (&json!(other), &json!("create"))
    );
    // A new right ends the one before, and nothing else.
    allow(&orchard, &project, ("by_itself", true, false));
    assert_eq!(orchard.get(&path)["rules"].as_array().unwrap().len(), 1);
    rule["number"] = one["number"].clone();
    rule["who"] = Value::Null;
    assert_eq!(orchard.tap(&path, &rule)["rules"], json!([]));
    assert_ne!(orchard.get(&may_create(&project))["now"], Value::Null);
}

/// Both decisions can change after the slow look and before the tap is saved.
#[test]
fn a_tap_for_a_wish_checks_the_rules_and_the_wish_again() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", Some(&wish(TITLE)));
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "send ready");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    let path = pull_request(&task);
    for more in [true, false] {
        let would = orchard.get(&path);
        let wish = &would["wish"]["id"];
        assert!(wish.is_string(), "{would}");
        let mut send = with_id(&send_all(&would));
        send["wish"] = wish.clone();
        let then = &would["sends"]["becomes"]["byItself"];
        assert_eq!(then.as_array().unwrap().len(), usize::from(!more));
        hold.on();
        std::thread::scope(|scope| {
            let tapped = scope.spawn(|| orchard.refused(&path, &send));
            hold.until_there();
            if more {
                merges_by_itself(&orchard, &project);
            } else {
                orchard.tap(&wish_tap(&task, "decline"), &json!({"wish": wish}));
            }
            hold.go_on();
            let (status, why) = tapped.join().unwrap();
            assert_eq!(status, 409, "{why}");
            if more {
                assert!(why.contains("by itself"), "{why}");
            }
        });
        nothing_left(&desk);
    }
}

#[test]
fn the_same_title_is_not_the_same_action_for_a_right_to_open() {
    let (desk, orchard, project) = begun(None);
    let change = |words: &str| {
        let thank = json!({"thank": {"title": "Say thanks", "does": "comment",
            "with": {"text": words}, "who": {"may": "by_itself",
            "conditions": [{"field": "state", "is": "open"}]}}});
        differs(&orchard, json!({}), json!({ HERE: { "actions": thank } }));
    };
    let choice = ("worker", false, false);
    change("Thanks");
    let before = right(&orchard, &project, choice);
    assert!(text(&before["says"]).contains("Say thanks"));
    change("Thank you");
    let after = right(&orchard, &project, choice);
    assert_eq!(before["says"], after["says"]);
    let path = may_create(&project);
    assert_eq!(orchard.refused(&path, &before).0, 409);
    orchard.tap(&path, &after);
    change("Thanks again");
    let now = orchard.get(&path);
    assert!(text(&now["now"]["rests"]).contains("Say thanks"), "{now}");
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    waits(&orchard, &task, "Say thanks");
    nothing_left(&desk);
}

/// Data 53 did not count the tries that the owner stopped. What a right had begun there has its one retry still.
#[test]
fn what_a_right_began_with_data_53_goes_on_once() {
    let (desk, orchard, project) = begun(None);
    desk.set("kind-refuses", true);
    allow(&orchard, &project, ("by_itself", true, false));
    let task = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &task);
    ended(&orchard, &task, 1);
    orchard.stop();
    desk.place.rows("ALTER TABLE sendings DROP COLUMN stopped");
    desk.place.rows("PRAGMA user_version = 53");
    let orchard = Orchard::start(&desk.place);
    ended(&orchard, &task, 2);
    assert_eq!(
        desk.place.number("PRAGMA user_version"),
        Some(orchard_store::VERSION)
    );
    let stopped = desk.place.number("SELECT stopped FROM sendings");
    assert_eq!(stopped, Some(0));
    assert!(desk.place.data().join("private/before/data-53").exists());
}

#[test]
fn a_title_from_data_45_cannot_let_a_different_action_happen() {
    let (desk, orchard, project) = begun(None);
    merges_by_itself(&orchard, &project);
    let right = allow(&orchard, &project, ("worker", false, false));
    assert_eq!(right["now"]["rests"], Value::Null);
    orchard.stop();
    desk.place.rows("UPDATE action_rules SET binds=json_set(json_remove(binds, '$.actions'), '$.by_itself', json_array('Merge')) WHERE binds IS NOT NULL");
    desk.place.rows("ALTER TABLE proposals DROP COLUMN message");
    desk.place.rows("PRAGMA user_version = 45");
    let orchard = Orchard::start(&desk.place);
    let after = orchard.get(&may_create(&project));
    assert_eq!(after["now"]["says"], right["now"]["says"]);
    assert!(text(&after["now"]["rests"]).contains("Merge"), "{after}");
    assert_eq!(
        desk.place.number("PRAGMA user_version"),
        Some(orchard_store::VERSION)
    );
    assert_eq!(
        desk.place
            .number("SELECT count(*) FROM pragma_table_info('proposals') WHERE name='message'"),
        Some(1)
    );
    assert!(desk.place.data().join("private/before/data-45").exists());
}

#[test]
fn new_readers_or_another_account_on_the_held_token_stop_the_push() {
    for readers in [true, false] {
        let (desk, orchard, task) = sends_while("create pushes", |desk| {
            if readers {
                desk.set("public", true);
            } else {
                fs::write(desk.github.join(KIMS), r#"{"login":"kim","id":34}"#).unwrap();
            }
        });
        let half = ended(&orchard, &task, 1);
        let why = text(&half["problem"]);
        let expected = if readers {
            "More people can read"
        } else {
            "The account kim would open it"
        };
        assert!(why.contains(expected), "{why}");
        nothing_left(&desk);
        orchard.stop();
    }
}

#[test]
fn reconnecting_never_sends_what_was_accepted_offline() {
    let (desk, orchard, project) = begun(None);
    works(&desk, "", None);
    let choice = ("by_itself", true, false);
    allow(&orchard, &project, choice);
    let path = format!("/api/projects/{project}/upstream");
    let at = goes_to(&orchard);
    orchard.tap(&path, &json!({ "was": at }));
    let old = orchard.add_task(&project, "Offline");
    accept_all(&orchard, &old);
    orchard.stop();

    let orchard = Orchard::start(&desk.place);
    nothing_left(&desk);
    orchard.tap(&path, &json!({ "upstream": at }));
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    until("the right ended or sent the work", || {
        orchard.get(&may_create(&project))["number"] == 0
            || orchard.task(&old)["pullRequest"]["state"] == "opened"
    });
    nothing_left(&desk);
    allow(&orchard, &project, choice);
    let later = orchard.add_task(&project, "Later");
    accept_all(&orchard, &later);
    desk.is_there_once(&orchard, &later);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(orchard.task(&old)["pullRequest"], Value::Null);
    orchard.stop();
}

#[test]
fn only_accept_leaves_publication_to_the_owner() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "create chosen");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("by_itself", true, false));
    let (task, path, mut tap) = last_of(&orchard, &project);
    tap["decision"] = "only_accept".into();
    tap["effects"] = effects(&orchard.task(&task), "onlyAccept");
    assert!(tap.as_object_mut().unwrap().remove("sends").is_some());
    hold.on();
    orchard.tap(&path, &tap);
    drop(orchard);
    nothing_left(&desk);

    let orchard = Orchard::start(&desk.place);
    let other = orchard.add_task(&project, "Later");
    accept_all(&orchard, &other);
    until("the rule has run", || {
        [&task, &other]
            .iter()
            .any(|id| orchard.task(id)["pullRequest"]["state"] == "opened")
    });
    assert_eq!(orchard.task(&task)["pullRequest"], Value::Null);
    desk.is_there_once(&orchard, &other);
    orchard.stop();
}

#[test]
fn only_accept_keeps_a_worker_request_for_a_later_manual_send() {
    let (desk, orchard, project) = begun(None);
    allow(&orchard, &project, ("by_itself", true, false));
    let (task, path, mut body) = last_of(&orchard, &project);
    body["decision"] = "only_accept".into();
    body["effects"] = effects(&orchard.task(&task), "onlyAccept");
    assert!(orchard.refused(&path, &body).1.contains("Only accept"));
    assert_eq!(orchard.task(&task)["stage"], "open");
    body.as_object_mut().unwrap().remove("sends");
    orchard.tap(&path, &body);
    orchard.tap(&path, &body);
    body["decision"] = "accept".into();
    assert!(orchard.refused(&path, &body).1.contains("already sent"));
    stays_so(&orchard, &desk, &task);
    nothing_left(&desk);
    let path = pull_request(&task);
    let would = orchard.get(&path);
    assert!(would["wish"]["id"].is_string());
    let mut manual = with_id(&send_all(&would));
    manual["wish"] = would["wish"]["id"].clone();
    orchard.tap(&path, &manual);
    orchard.tap(&path, &manual);
    assert_eq!(
        desk.is_there_once(&orchard, &task)["allowedBy"],
        Value::Null
    );
    assert_eq!(desk.asked("create").len(), 1);
    orchard.stop();
}

#[test]
fn archiving_a_pending_wish_keeps_the_other_projects_inbox_open() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", Some(&wish(TITLE)));
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "wishes read");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let readers = orchard.tap("/api/readers", &json!({ "name": "Inbox" }));
    let asked = orchard.add_task(&project, "Alarms");
    accept_all(&orchard, &asked);
    assert_eq!(says(&orchard, &asked), ["needs_you wish"]);
    let wish = orchard.task(&asked)["wish"]["id"].clone();

    let other = Place::new();
    let second = orchard.add_project_with(&other, &json!([]));
    desk.place.script("implement", r#"
call request_help {"kind": "clarification", "goal": "Test it", "situation": "One file.", "ask": "Where?", "blocking": true, "safeDefault": "Wait."}
finish
"#);
    let question = orchard.add_task(&second, "Clock");
    orchard.start_phase(&question, "Implement");
    until("the other question needs the owner", || {
        says(&orchard, &question)
            .iter()
            .any(|line| line.starts_with("needs_you "))
    });
    let before = says(&orchard, &question);

    let path = format!("/api/projects/{project}/archive");
    let card = orchard.get(&path);
    let seen = json!({ "newest": card["newest"], "openTasks": card["openTasks"],
        "stops": [], "pullRequests": [], "waitedForBy": [] });
    hold.on();
    let archived = std::thread::scope(|scope| {
        let reading = scope.spawn(|| orchard.get("/api/inbox"));
        hold.until_there();
        let archived = orchard.tap(&path, &seen);
        hold.go_on();
        let inbox = reading.join().unwrap();
        assert_eq!(lines(&inbox, &question), before);
        assert!(!lines(&inbox, &asked).contains(&"needs_you wish".into()));
        archived
    });
    let during = orchard.try_get("/api/inbox").unwrap();
    let needs = reader_needs(&readers[0]);
    let items = needs["needsYou"].as_array().unwrap();
    assert!(items.iter().any(|one| one["task"]["id"] == question));
    assert!(items.iter().all(|one| one["task"]["id"] != asked));
    let back = json!({ "pause": archived[0]["pause"] });
    orchard.tap(&format!("/api/projects/{project}/bring-back"), &back);
    assert_eq!(orchard.task(&asked)["wish"]["id"], wish);
    go_on(&orchard, &project);
    assert_eq!(says(&orchard, &asked), ["needs_you wish"]);
    assert_eq!(during.0, 200, "GET /api/inbox: {}", during.1);
    assert_eq!(lines(&during.1, &question), before);
    assert!(lines(&during.1, &asked).is_empty());
}

#[test]
fn a_restart_keeps_the_draft_the_owner_chose_when_accepting() {
    the_owner_still_sends(true);
}

#[test]
fn a_failed_second_write_keeps_the_draft_the_owner_chose_when_accepting() {
    the_owner_still_sends(false);
}

fn the_owner_still_sends(restart: bool) {
    let (desk, orchard, project) = begun(None);
    let (task, path, mut body) = last_of(&orchard, &project);
    allow(&orchard, &project, ("by_itself", false, false));
    body["sends"]["draft"] = true.into();
    body["sends"]["title"] = "For discussion".into();
    body["effects"] = effects(&orchard.task(&task), "sendDraft");
    let orchard = if restart {
        orchard.stop();
        let orchard = Orchard::start_and_die_at(&desk.place, Some("accept recorded"));
        assert_eq!(orchard.try_tap(&path, &body), None);
        orchard.died();
        Orchard::start(&desk.place)
    } else {
        desk.place.rows(
            "CREATE TRIGGER fail_write BEFORE INSERT ON sendings WHEN NEW.allowed_by IS NULL
            BEGIN SELECT RAISE(ABORT, 'cannot record the sending'); END",
        );
        let (_, why) = orchard.refused(&path, &body);
        assert!(
            why.starts_with("The result is accepted. Nothing was sent yet:"),
            "{why}"
        );
        desk.place.rows("DROP TRIGGER fail_write");
        orchard
    };
    assert_eq!(orchard.task(&task)["stage"], "on_its_way");
    for _ in 0..2 {
        pause(&orchard, &project);
        go_on(&orchard, &project);
    }
    stays_so(&orchard, &desk, &task);
    let pending = "SELECT count(*) FROM result_decisions WHERE pending_send IS NOT NULL";
    assert_eq!(desk.place.number(pending), Some(1));
    let mut changed = body.clone();
    changed["sends"]["draft"] = false.into();
    assert_eq!(orchard.refused(&path, &changed).0, 400);
    assert_eq!(desk.place.number(pending), Some(1));
    for _ in 0..2 {
        orchard.tap(&path, &body);
    }
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["draft"], true);
    assert_eq!(sent["title"], body["sends"]["title"]);
    assert_eq!(sent["allowedBy"], Value::Null);
    assert_eq!(desk.place.number(pending), Some(0));
    let accepted = format!(
        "SELECT count(*) FROM result_decisions WHERE result='{}'",
        text(&body["resultId"])
    );
    assert_eq!(desk.place.number(&accepted), Some(1));
    assert_eq!(desk.asked("create").len(), 1);
}

#[test]
fn what_accept_says_is_checked_against_what_opens() {
    opening_cases(|row| row["paused"] != true && row["outdated"] != true && row["hidden"] != true);
}

#[test]
fn what_accept_says_while_the_project_is_paused() {
    opening_cases(|row| row["paused"] == true);
}

#[test]
fn what_accept_says_about_an_outdated_request() {
    opening_cases(|row| row["outdated"] == true);
}

#[test]
fn a_hidden_way_of_opening_cannot_keep_the_owner_out_of_the_loop() {
    opening_cases(|row| row["hidden"] == true);
}

fn opening_cases(include: impl Fn(&Value) -> bool) {
    let table: Value = serde_json::from_str(include_str!("../web/tests/merge-cases.json")).unwrap();
    let mut tried = 0;
    for row in table["opening"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| include(row))
    {
        tried += 1;
        let who = text(&row["who"]);
        let asks = row["asks"] == true;
        let before = row["sent"] == true;
        let offline = row["reachable"] == false;
        let opens = row["opens"] == true;
        let tap = text(&row["tap"]);
        let desk = Desk::new();
        follows_its_branch(&desk.there, &desk.github);
        works(&desk, "", asks.then(|| wish(TITLE)).as_ref());
        let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "create chosen");
        agree(&orchard);
        let project = project(&orchard, &desk, PASSES);
        allow(&orchard, &project, (who, false, false));
        let (task, path, mut body) = last_of(&orchard, &project);
        if tap != "send" {
            body.as_object_mut().unwrap().remove("sends");
        }
        if tap == "onlyAccept" {
            body["decision"] = "only_accept".into();
        }
        if before {
            let other = orchard.add_task(&project, "Bells");
            let plan = json!({"version": orchard.task(&other)["plan"]["version"], "waits": [
                {"on":task,"step":"phase","phase":"Implement","until":"merged"}]});
            orchard.tap(&format!("/api/tasks/{other}/waits"), &plan);
            body["effects"] = effects(&orchard.task(&task), tap);
            orchard.tap(&path, &body);
            desk.is_there_once(&orchard, &task);
            at_github(&desk, |one| one["state"] = "closed".into());
            until_seen(&orchard, (&other, &task), "closed");
            for phase in reopen(&orchard, &task, "Quieter.") {
                let name = text(&phase["name"]);
                orchard.resume(&task, name);
                orchard.until_status(&task, name, "result");
                if name != "Review" {
                    orchard.accept(&task, name, true);
                }
            }
            body = decide(&orchard.task(&task), "Review", "accept").1;
        }
        let gh = fs::read_to_string(desk.place.scripts().join("gh")).unwrap();
        if offline {
            hold.on();
            desk.place.program_in_scripts(
                "gh",
                "#!/bin/sh\necho 'error connecting to api.github.com' >&2\nexit 1\n",
            );
            let proposal = format!("{}?result={}", pull_request(&task), text(&body["resultId"]));
            let (status, why) = orchard.try_get(&proposal).unwrap();
            assert_ne!(status, 200, "{row}: {why}");
        }
        if row["paused"] == true {
            pause(&orchard, &project);
        }
        if row["hidden"] == true {
            differs(&orchard, json!({"create": {"hide": true}}), json!({}));
        }
        if row["outdated"] == true {
            differs(&orchard, json!({"create": {"title": "Open it"}}), json!({}));
            assert_eq!(orchard.task(&task)["wish"]["state"], "old");
        }
        let shown = orchard.task(&task);
        let preview = &shown["afterAcceptance"];
        body["effects"] = effects(&shown, tap);
        let effects = preview[tap].as_array().unwrap();
        let sentence = effects
            .first()
            .map_or(&preview["nothing"], |one| &one["says"]);
        let expected = text(&row["before"]).replace("{task}", text(&shown["shortName"]));
        assert_eq!(sentence, &expected, "{row}");
        assert_eq!(effects.len(), usize::from(opens), "{row}");
        if opens {
            assert_eq!(
                effects[0]["fact"]["kind"],
                if tap == "send" { "send" } else { "open" }
            );
            assert_eq!(effects[0]["fact"]["later"], row["paused"] == true);
            assert!(text(&effects[0]["fact"]["target"]).ends_with(text(&body["commit"])));
        }
        orchard.tap(&path, &body);
        if row["paused"] == true {
            assert!(desk.asked("create").is_empty());
            let page = orchard.get(&format!("/api/projects/{project}/pause"));
            let actions = &page["actions"];
            assert_eq!(actions.as_array().map(Vec::len), Some(1), "{page}");
            assert_eq!(actions[0]["taskId"], task);
            assert_eq!(actions[0]["title"], shown["title"]);
            assert!(
                text(&actions[0]["says"]).contains("open a pull request"),
                "{page}"
            );
            assert!(text(&actions[0]["says"]).contains("tide/timer"), "{page}");
            go_on(&orchard, &project);
        }
        if offline && opens {
            // GitHub was away for the proposal and the tap. Only the real dispatch can get here.
            hold.until_there();
            assert!(desk.asked("create").is_empty());
            desk.place.program_in_scripts("gh", &gh);
            hold.go_on();
        }
        if opens {
            desk.is_there_once(&orchard, &task);
        } else {
            let expected = "needs_you to_open";
            until(&format!("{row}: {expected}"), || {
                says(&orchard, &task).contains(&expected.to_owned())
            });
        }
        assert_eq!(
            desk.asked("create").len(),
            usize::from(before) + usize::from(opens),
            "{row}"
        );
        if tap == "onlyAccept" {
            assert_eq!(preview["accept"][0]["fact"]["kind"], "open");
        }
        orchard.stop();
    }
    assert!(tried > 0);
}

/// The ten lists in the selection table: nothing, a ready request or a draft now
/// or later, each with or without another pull request that is already merging.
#[test]
fn what_opens_beside_a_linked_merge_matches_the_accept_button() {
    for (draft, paused) in [(false, false), (true, false), (false, true), (true, true)] {
        accept_beside_merge(draft, paused, true);
    }
}

#[test]
fn a_draft_that_waits_for_the_project_goes_on_after_acceptance() {
    accept_beside_merge(true, true, false);
}

fn accept_beside_merge(draft: bool, paused: bool, linked: bool) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    pull_kind(&desk);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "a rule began");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("by_itself", draft, false));
    let (task, path, mut body) = last_of(&orchard, &project);
    body.as_object_mut().unwrap().remove("sends");
    if linked {
        let there = linked_request(&desk, &orchard, &task, None, false, 1, 0);
        let mut rule = rule_by_itself(&orchard, "merge");
        rule["artifactId"] = there["id"].clone();
        hold.on();
        orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
        hold.until_there();
    }
    if paused {
        pause(&orchard, &project);
    }
    let shown = orchard.task(&task);
    let preview = &shown["afterAcceptance"];
    body["effects"] = effects(&shown, "accept");
    orchard.tap(&path, &body);
    if linked {
        hold.go_on();
    }
    if paused {
        assert!(desk.asked("create").is_empty());
        go_on(&orchard, &project);
    }
    until("the new request arrives", || {
        orchard.task(&task)["pullRequest"]["state"] == "opened"
    });
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(orchard.task(&task)["pullRequest"]["draft"], draft);
    if linked {
        until("the other request merged", || desk.merges() == 1);
        assert_eq!(preview["accept"][0]["fact"]["kind"], "merge", "{preview}");
        assert!(text(&preview["accept"][0]["says"]).contains("#42"));
    }
    let at = usize::from(linked);
    assert_eq!(
        preview["onlyAccept"],
        json!(&preview["accept"].as_array().unwrap()[..at])
    );
    assert_eq!(preview["accept"].as_array().unwrap().len(), at + 1);
    let opening = &preview["accept"][at];
    assert_eq!(
        opening["fact"]["kind"],
        if draft { "draft" } else { "open" }
    );
    assert_eq!(opening["fact"]["later"], paused);
    assert!(text(&opening["fact"]["target"]).ends_with(text(&body["commit"])));
    assert!(text(&opening["says"]).contains("tide/timer"));
    orchard.stop();
}

#[test]
fn accepting_after_a_pause_needs_another_look() {
    older_page("paused");
}

#[test]
fn accepting_after_an_opening_right_needs_another_look() {
    older_page("nothing");
}

#[test]
fn accepting_a_draft_that_would_open_ready_needs_another_look() {
    older_page("draft");
}

fn older_page(before: &str) {
    let (desk, orchard, project) = begun(None);
    if before != "nothing" {
        allow(&orchard, &project, ("by_itself", before == "draft", false));
    }
    let (task, path, _) = last_of(&orchard, &project);
    if before == "paused" {
        pause(&orchard, &project);
    }
    let old = orchard.task(&task);
    let (_, stale) = decide(&old, "Review", "accept");
    if before == "paused" {
        go_on(&orchard, &project);
    } else {
        allow(&orchard, &project, ("by_itself", false, false));
    }
    let mut missing = stale.clone();
    missing.as_object_mut().unwrap().remove("effects");
    for tap in [stale, missing] {
        let (status, why) = orchard.refused(&path, &tap);
        assert_eq!(status, 409);
        assert_eq!(why, "This changed. Look again.");
        assert_eq!(phase(&orchard.task(&task), "Review")["status"], "result");
        assert!(desk.asked("create").is_empty());
    }
    let (_, fresh) = decide(&orchard.task(&task), "Review", "accept");
    let tap = with_id(&fresh);
    orchard.tap(&path, &tap);
    desk.is_there_once(&orchard, &task);
    orchard.tap(&path, &tap);
    assert_eq!(desk.asked("create").len(), 1);
    orchard.stop();
}

#[test]
fn a_ready_opening_names_the_merge_that_follows() {
    let (desk, orchard, project) = begun(None);
    merges_by_itself(&orchard, &project);
    allow(&orchard, &project, ("by_itself", false, false));
    let (task, path, _) = last_of(&orchard, &project);
    let shown = orchard.task(&task);
    let one = &shown["afterAcceptance"]["accept"][0];
    let (_, body) = decide(&shown, "Review", "accept");
    let merge_row = || {
        let row = orchard.action_row(&task, "merge");
        assert_eq!(row["task"], "By itself", "{row}");
        assert_eq!(row["source"], "Project rule", "{row}");
    };
    merge_row();
    assert_eq!(body["effects"][0]["then"][0]["action"], "merge");
    let mut missing = body.clone();
    missing["effects"][0]["then"] = json!([]);
    assert_eq!(orchard.refused(&path, &missing).0, 409);
    assert!(desk.asked("create").is_empty());
    orchard.tap(&path, &body);
    until("the new request merged", || desk.merges() == 1);
    merge_row();
    assert!(text(&one["says"]).contains("merge"), "{one}");
    orchard.stop();
}

#[test]
fn keeping_merge_for_a_person_changes_what_accept_will_do() {
    let (desk, orchard, project) = begun(None);
    merges_by_itself(&orchard, &project);
    allow(&orchard, &project, ("by_itself", false, false));
    let (task, path, _) = last_of(&orchard, &project);
    let (_, before) = decide(&orchard.task(&task), "Review", "accept");
    assert_eq!(before["effects"][0]["then"][0]["action"], "merge");
    orchard.tap(
        &format!("/api/projects/{project}/needs-person"),
        &json!({"action":"merge"}),
    );
    assert_eq!(orchard.refused(&path, &before).0, 409);
    assert!(desk.asked("create").is_empty());
    let (_, now) = decide(&orchard.task(&task), "Review", "accept");
    let row = orchard.action_row(&task, "merge");
    assert_eq!(row["task"], "Ask me", "{row}");
    assert_eq!(row["source"], "Project", "{row}");
    assert_eq!(now["effects"][0]["then"], json!([]));
    orchard.tap(&path, &now);
    desk.is_there_once(&orchard, &task);
    assert_eq!(desk.merges(), 0);
    orchard.stop();
}

fn pull_kind(desk: &Desk) {
    let kind = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let mut says_kind: Value = serde_json::from_str(&fs::read_to_string(&kind).unwrap()).unwrap();
    says_kind["icon"] = "pull_request".into();
    says_kind["fields"].as_array_mut().unwrap().extend([
        json!({"name":"in_queue","title":"In the merge queue","type":"yes_no"}),
        json!({"name":"auto_merge","title":"Automatic merge","type":"yes_no"}),
    ]);
    fs::write(&kind, says_kind.to_string()).unwrap();
}

fn linked_request(
    desk: &Desk,
    orchard: &Orchard,
    task: &str,
    phase: Option<&Value>,
    queued: bool,
    approvals: u32,
    awaited: u32,
) -> Value {
    let repo = json!({ "full_name": "tide/timer" });
    let other = json!([{ "number": 42, "extra": {"in_queue":queued,"approvals":approvals,"reviews_awaited":awaited}, "title": "By hand", "body": "", "draft": false,
            "state": "open", "merged_at": null, "user": { "login": "kim" },
            "head": { "sha": "1".repeat(40), "repo": repo }, "base": { "ref": "main", "repo": repo } }]);
    fs::write(desk.github.join("all"), other.to_string()).unwrap();
    let mut new = json!({ "kindId": KIND, "theirs": "node-42", "taskId": task, "wants": [],
            "role": "Opened by hand", "place": "github.com/tide/timer" });
    if let Some(id) = phase {
        new["phaseId"] = id.clone();
    }
    orchard.tap("/api/artifacts", &new)
}

#[test]
fn an_approval_cannot_clear_findings_from_the_review_in_orchard() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    pull_kind(&desk);
    desk.place.script("review", &CLEAR.replace(
        r#""review": "clear""#,
        r#""review": "findings", "findings": [{"weight":"matters", "text":"Wrong time.", "evidence":"Read the title."}]"#,
    ));
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let (task, path, _) = last_of(&orchard, &project);
    let there = linked_request(&desk, &orchard, &task, None, false, 0, 0);
    let result = phase(&orchard.task(&task), "Review")["result"]["id"].clone();
    // This is the reviewed result already on the open request.
    desk.place.in_database(async |db| {
        let sent = sqlx::query("INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
                parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,request_there,stood,artifact,line)
            SELECT p.space,'sent',p.task,r.id,'github','github.com','tide/timer',0,'main','orchard/x',
                'base',r.files,'Owner','Timer','','',1,'owner',?,'opened',42,'yes','open',?,p.line
            FROM phases p JOIN results r ON r.space=p.space AND r.phase=p.id
            WHERE r.id=? AND p.review AND r.review='findings'")
            .bind(text(&there["version"])).bind(text(&there["id"])).bind(text(&result)).execute(db).await.unwrap();
        assert_eq!(sent.rows_affected(), 1);
    });
    let mut rule = rule_by_itself(&orchard, "merge");
    rule["artifactId"] = there["id"].clone();
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    let shown = orchard.task(&task);
    for tap in ["accept", "onlyAccept"] {
        let after = &shown["afterAcceptance"][tap];
        assert!(
            text(&after[0]["says"]).contains("Only you can merge"),
            "{after}"
        );
        assert_eq!(after[0]["fact"]["then"], json!([]));
    }
    let (_, tap) = decide(&shown, "Review", "only_accept");
    orchard.tap(&path, &tap);
    let file = desk.github.join("all");
    let mut all: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    all[0]["extra"]["approvals"] = 1.into();
    fs::write(file, all.to_string()).unwrap();
    orchard.tap(
        &format!("/api/artifacts/{}/look", text(&there["id"])),
        &json!({}),
    );
    let page = orchard.task(&task);
    assert!(text(&page["merging"]).contains("Only you can merge"));
    assert_eq!(desk.merges(), 0);
    orchard.stop();
}

#[test]
fn only_accept_names_each_independent_merge_even_during_a_pause() {
    for state in [
        "unrequested",
        "artifact type only",
        "waiting",
        "paused",
        "queued",
        "uncertain",
    ] {
        let desk = Desk::new();
        follows_its_branch(&desk.there, &desk.github);
        works(&desk, "", None);
        pull_kind(&desk);
        let orchard = Orchard::start(&desk.place);
        agree(&orchard);
        let project = project(&orchard, &desk, PASSES);
        let (task, path, _) = last_of(&orchard, &project);
        let waiting = matches!(state, "waiting" | "paused");
        let there = linked_request(
            &desk,
            &orchard,
            &task,
            None,
            state == "queued",
            u32::from(!waiting && !matches!(state, "unrequested" | "artifact type only")),
            u32::from(waiting),
        );
        if state != "queued" {
            let mut rule = rule_by_itself(&orchard, "merge");
            rule["artifactId"] = there["id"].clone();
            if state == "uncertain" {
                desk.set("kind-lost-merge", true);
            } else if state != "artifact type only" {
                rule["conditions"] = json!([{"field":"approvals","atLeast":1}]);
            }
            orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
        }
        if state == "paused" {
            pause(&orchard, &project);
        }
        if state == "uncertain" {
            until("no answer to the merge", || {
                orchard.task(&task)["afterAcceptance"]["accept"][0]["says"]
                    .as_str()
                    .is_some_and(|s| s.contains("not yet known"))
            });
        }
        let shown = orchard.task(&task);
        let after = &shown["afterAcceptance"];
        assert_eq!(after["accept"], after["onlyAccept"]);
        let kind = match state {
            "unrequested" | "artifact type only" | "waiting" | "paused" => "merge",
            _ => state,
        };
        let one = &after["accept"][0];
        assert_eq!(one["fact"]["kind"], "merge", "{state}: {after}");
        if kind == "queued" {
            assert!(text(&one["says"]).contains("merge queue"));
        }
        if kind == "uncertain" {
            assert!(text(&one["says"]).contains("not yet known"));
        }
        assert_eq!(one["fact"]["later"], state == "paused");
        if kind == "merge" {
            assert!(text(&one["says"]).contains("a reviewer approves"), "{one}");
        }
        let (_, tap) = decide(&shown, "Review", "only_accept");
        let mut stale = tap.clone();
        stale["effects"] = json!([]);
        assert_eq!(orchard.refused(&path, &stale).0, 409);
        orchard.tap(&path, &tap);
        assert_eq!(desk.merges(), usize::from(state == "uncertain"));
        if matches!(state, "unrequested" | "artifact type only") {
            assert!(text(&one["says"]).contains("tide/timer#42"), "{one}");
            assert_eq!(one["fact"]["then"], json!([]), "independent of acceptance");
            let file = desk.github.join("all");
            let mut all: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            all[0]["extra"]["approvals"] = 1.into();
            fs::write(file, all.to_string()).unwrap();
            orchard.tap(
                &format!("/api/artifacts/{}/look", text(&there["id"])),
                &json!({}),
            );
            until(
                "the announced rule merges without a request for review",
                || desk.merges() == 1,
            );
        }
        assert!(desk.asked("create").is_empty());
        orchard.stop();
    }
}

#[test]
fn sending_a_draft_with_accept_does_not_also_merge_it() {
    let (desk, orchard, project) = begun(None);
    merges_by_itself(&orchard, &project);
    let (task, path, mut tap) = last_of(&orchard, &project);
    let shown = orchard.task(&task);
    assert_eq!(tap["effects"][0]["then"][0]["action"], "merge");
    tap["sends"]["draft"] = true.into();
    assert_eq!(orchard.refused(&path, &tap).0, 409);
    assert_eq!(phase(&orchard.task(&task), "Review")["status"], "result");
    assert!(desk.asked("create").is_empty());
    tap["effects"] = effects(&shown, "sendDraft");
    assert_eq!(tap["effects"][0]["then"], json!([]));
    orchard.tap(&path, &tap);
    let draft = desk.is_there_once(&orchard, &task);
    assert_eq!(draft["draft"], true);
    assert_eq!(desk.merges(), 0);
    orchard.stop();
}

fn accept_and_add(orchard: &Orchard, task: &str) -> (String, Value) {
    for step in reopen(orchard, task, "Quieter.") {
        let name = text(&step["name"]);
        orchard.resume(task, name);
        orchard.until_status(task, name, "result");
        if name != "Review" {
            orchard.accept(task, name, true);
        }
    }
    let shown = orchard.until(task, "Review", checks_ended);
    let (path, mut again) = decide(&shown, "Review", "accept");
    let result = text(&again["resultId"]);
    let would = orchard.get(&format!("{}?result={result}", pull_request(task)));
    assert_eq!(would["sends"]["onto"], 7);
    again["sends"] = send_all(&would);
    again["sends"]["wish"] = would["wish"]["id"].clone();
    again["effects"] = effects(&shown, "send");
    assert_eq!(again["effects"][0]["kind"], "add");
    assert!(text(&again["effects"][0]["target"]).contains("tide/timer#7@"));
    (path, again)
}

#[test]
fn sending_to_a_ready_request_with_accept_adds_to_that_number() {
    let (desk, orchard, project) = begun(None);
    let (task, path, first) = last_of(&orchard, &project);
    orchard.tap(&path, &first);
    let sent = desk.is_there_once(&orchard, &task);
    let (path, again) = accept_and_add(&orchard, &task);
    orchard.tap(&path, &again);
    until("the new work arrived", || {
        let now = &orchard.task(&task)["pullRequest"];
        now["state"] == "opened" && now["commit"] != sent["commit"]
    });
    assert_eq!(desk.is_there_once(&orchard, &task)["number"], 7);
    assert_eq!(desk.asked("create").len(), 1);
    orchard.stop();
}

fn home_before_the_update(finished: bool) {
    let (desk, orchard, task, hold) = home_while_review_changes();
    let first = orchard.task(&task)["pullRequest"]["commit"].clone();
    let held = desk.place.path("hold.here");
    let there = || fs::read_dir(&held).map_or(vec![], |all| all.flatten().collect::<Vec<_>>());
    hold.on();
    let (during, fresh, result) = std::thread::scope(|scope| {
        let reading = scope.spawn(|| says(&orchard, &task));
        hold.until_there();
        let home = there()[0].path();
        let (path, body) = accept_and_add(&orchard, &task);
        let result = body["resultId"].clone();
        hold.on();
        let host = &orchard;
        let tap = scope.spawn(move || host.tap(&path, &body));
        until("the update is accepted", || there().len() == 2);
        let (during, fresh) = if finished {
            let update = there().into_iter().find(|one| one.path() != home).unwrap();
            fs::remove_file(update.path()).unwrap();
            tap.join().unwrap();
            hold.go_on();
            (reading.join().unwrap(), says(&orchard, &task))
        } else {
            fs::remove_file(home).unwrap();
            let during = reading.join().unwrap();
            let fresh = says(&orchard, &task);
            hold.go_on();
            tap.join().unwrap();
            (during, fresh)
        };
        (during, fresh, result)
    });
    until("the new work arrived", || {
        let now = &orchard.task(&task)["pullRequest"];
        now["state"] == "opened" && now["commit"] != first
    });
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["number"], 7);
    assert_eq!(sent["resultId"], result);
    assert_eq!(sent["holdsAccepted"], true);
    assert_eq!(desk.merges(), 0);
    assert!(!fresh.contains(&"needs_you to_open".into()), "{fresh:?}");
    assert_eq!(during, fresh);
}

#[test]
fn home_started_before_accept_and_send_does_not_ask_for_that_update() {
    home_before_the_update(false);
}

#[test]
fn home_does_not_ask_for_an_update_that_was_sent_while_it_loaded() {
    home_before_the_update(true);
}

fn another_tap_during_an_update(replay: bool) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let points = if replay {
        "accept recorded"
    } else {
        "send ready|accept recorded"
    };
    let (orchard, hold) = reviewed::reviewing_held_at(&desk, points);
    let project = project(&orchard, &desk, PASSES);
    let (task, first_path, first) = last_of(&orchard, &project);
    orchard.tap(&first_path, &first);
    let before = desk.is_there_once(&orchard, &task);
    let (path, body) = accept_and_add(&orchard, &task);
    let held = desk.place.path("hold.here");
    let there = || fs::read_dir(&held).map_or(vec![], |all| all.flatten().collect::<Vec<_>>());
    hold.on();
    let (other, during) = std::thread::scope(|scope| {
        let second_window = (!replay).then(|| {
            let tap = scope.spawn(|| orchard.try_tap(&path, &with_id(&body)));
            hold.until_there();
            let ready = there()[0].path();
            hold.on();
            (tap, ready)
        });
        let sending = scope.spawn(|| orchard.tap(&path, &body));
        let other = if let Some((tap, ready)) = second_window {
            until("both windows are ready", || there().len() == 2);
            let update = there().into_iter().find(|one| one.path() != ready).unwrap();
            hold.on();
            fs::remove_file(update.path()).unwrap();
            until("the update is accepted", || there().len() == 2);
            fs::remove_file(ready).unwrap();
            tap.join().unwrap()
        } else {
            hold.until_there();
            orchard.try_tap(&first_path, &first)
        };
        let during = [says(&orchard, &task), says(&orchard, &task)];
        hold.go_on();
        sending.join().unwrap();
        (other.unwrap(), during)
    });
    assert_eq!(other.0, if replay { 200 } else { 409 }, "{other:?}");
    if !replay {
        assert_eq!(
            other.1["message"],
            "This has changed since the page showed it. Look at it again."
        );
    }
    until("the update is on the request", || {
        let now = &orchard.task(&task)["pullRequest"];
        now["state"] == "opened" && now["commit"] != before["commit"]
    });
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["number"], 7);
    assert_eq!(sent["resultId"], body["resultId"]);
    assert_eq!(sent["holdsAccepted"], true);
    let parent = git(
        &desk.there,
        &["log", "-1", "--format=%P", text(&sent["commit"])],
    );
    assert_eq!(parent.trim(), before["commit"]);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(desk.merges(), 0);
    assert_eq!(during, [Vec::<String>::new(), vec![]]);
    orchard.tap(
        &format!("/api/artifacts/{}/look", text(&sent["artifactId"])),
        &json!({}),
    );
    let after = says(&orchard, &task);
    assert!(after.contains(&"needs_you to_merge".into()), "{after:?}");
    assert!(!after.contains(&"needs_you to_open".into()), "{after:?}");
}

#[test]
fn a_refused_tap_does_not_end_the_owners_update() {
    another_tap_during_an_update(false);
}

#[test]
fn a_replayed_tap_does_not_end_the_owners_update() {
    another_tap_during_an_update(true);
}

#[test]
fn leaving_out_a_review_checks_the_effects_of_the_earlier_result() {
    let (desk, orchard, project) = begun(None);
    allow(&orchard, &project, ("by_itself", false, false));
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    let page = orchard.accept(&task, "Implement", true);
    let path = format!("/api/tasks/{task}/leave-out");
    let old = json!({"rest":page["rest"]});
    assert_eq!(orchard.refused(&path, &old).0, 409);
    assert_eq!(page["afterEnding"]["accept"][0]["fact"]["kind"], "open");
    let mut body = old;
    body["effects"] = json!([page["afterEnding"]["accept"][0]["fact"]]);
    pause(&orchard, &project);
    assert_eq!(orchard.refused(&path, &body).0, 409);
    let now = orchard.task(&task);
    assert_eq!(now["rest"], body["rest"]);
    assert!(desk.asked("create").is_empty());
    assert_eq!(now["afterEnding"]["accept"][0]["fact"]["later"], true);
    body["effects"] = json!([now["afterEnding"]["accept"][0]["fact"]]);
    body["requestId"] = "leave-review".into();
    orchard.tap(&path, &body);
    go_on(&orchard, &project);
    desk.is_there_once(&orchard, &task);
    orchard.tap(&path, &body);
    assert_eq!(desk.asked("create").len(), 1);
    orchard.stop();
}

#[test]
fn a_linked_merge_starting_does_not_change_the_tap() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    pull_kind(&desk);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "a rule began");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let (task, path, _) = last_of(&orchard, &project);
    let there = linked_request(&desk, &orchard, &task, None, false, 1, 1);
    let mut rule = rule_by_itself(&orchard, "merge");
    rule["artifactId"] = there["id"].clone();
    rule["conditions"] = json!([{"field":"approvals","atLeast":2}]);
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    let before = orchard.task(&task);
    let (_, body) = decide(&before, "Review", "only_accept");
    let file = desk.github.join("all");
    let mut all: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    all[0]["extra"]["approvals"] = 2.into();
    all[0]["extra"]["reviews_awaited"] = 0.into();
    hold.on();
    fs::write(file, all.to_string()).unwrap();
    orchard.tap(
        &format!("/api/artifacts/{}/look", text(&there["id"])),
        &json!({}),
    );
    hold.until_there();
    let during = orchard.task(&task);
    assert!(text(&during["afterAcceptance"]["accept"][0]["says"]).contains("in progress"));
    assert_eq!(effects(&during, "onlyAccept"), body["effects"]);
    orchard.tap(&path, &body);
    hold.go_on();
    until("one merge", || desk.merges() == 1);
    assert!(
        text(&before["afterAcceptance"]["accept"][0]["says"]).contains("2 people have approved")
    );
    orchard.stop();
}

#[test]
fn a_ready_request_names_custom_conditions_in_the_owners_words() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    pull_kind(&desk);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let mut rule = rule_by_itself(&orchard, "merge");
    rule["conditions"] = json!([{"field":"approvals","atLeast":2},{"field":"draft","is":false},{"field":"drafts_again","atMost":1}]);
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    allow(&orchard, &project, ("by_itself", false, false));
    let (task, path, _) = last_of(&orchard, &project);
    let page = orchard.task(&task);
    let one = &page["afterAcceptance"]["accept"][0];
    let says = text(&one["says"]);
    assert!(
        says.contains("2 people have approved") && says.contains("Times a draft again"),
        "{one}"
    );
    assert!(
        !says.contains("drafts_again") && !says.contains("“draft”") && !says.contains("approvals"),
        "{says}"
    );
    let (_, body) = decide(&page, "Review", "accept");
    orchard.tap(&path, &body);
    desk.is_there_once(&orchard, &task);
    assert_eq!(desk.merges(), 0);
    orchard.stop();
}

#[test]
fn switching_off_the_last_steps_checks_what_follows_the_approval() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    with_a_rollout(&desk.place);
    let file = desk.place.path("packs/own/workflows/ship/workflow.json");
    let mut pack: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    pack["phases"].as_array_mut().unwrap().pop();
    fs::write(file, pack.to_string()).unwrap();
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    allow(&orchard, &project, ("by_itself", false, false));
    let task = orchard.tap(
        &format!("/api/projects/{project}/tasks"),
        &may_leave_out(&orchard, "## Outcome\n\nQuiet nights."),
    );
    let id = text(&task["id"]);
    let path = format!("/api/tasks/{id}/approve");
    let mut first = approval(&task);
    first["optional"] = switched(true, false);
    orchard.tap(&path, &first);
    orchard.start_phase(id, "Implement");
    orchard.until_status(id, "Implement", "result");
    let page = orchard.accept(id, "Implement", true);
    let mut again = approval(&page);
    again["optional"] = switched(false, false);
    assert_eq!(orchard.refused(&path, &again).0, 409);
    assert_eq!(
        orchard.task(id)["design"]["publication"],
        page["design"]["publication"]
    );
    assert!(desk.asked("create").is_empty());
    let after = &page["afterEnding"];
    assert_eq!(after["accept"][0]["fact"]["kind"], "open", "{after}");
    again["effects"] = json!([after["accept"][0]["fact"]]);
    again["requestId"] = "switch-off".into();
    let done = orchard.tap(&path, &again);
    assert_eq!(accepted(&done), after["endsWith"].as_str());
    desk.is_there_once(&orchard, id);
    orchard.tap(&path, &again);
    assert_eq!(desk.asked("create").len(), 1);
    orchard.stop();
}

#[test]
fn a_link_by_hand_leaves_the_other_change_waiting_to_open() {
    let desk = Desk::new();
    let kind = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let mut definition: Value = serde_json::from_str(&fs::read_to_string(&kind).unwrap()).unwrap();
    definition["icon"] = "pull_request".into();
    fs::write(&kind, definition.to_string()).unwrap();
    works(&desk, "", None);
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let design = TWO_CHANGES.replace("stands on: data", "stands on: nothing");
    let task = orchard.draft_task(&project, "Two", SMALL_CHANGE, &design);
    let before = orchard.task(&task);
    let mut yes = approval(&before);
    yes["changes"] = read_changes(&before);
    let approved = orchard.tap(&format!("/api/tasks/{task}/approve"), &yes);
    for index in 0..2 {
        let mine = || of(&orchard.task(&task), index);
        for name in ["Implement", "Verify", "Review"] {
            let (path, body) = start(&mine(), name);
            orchard.tap(&path, &body);
            until("the result and its checks", || {
                let task = mine();
                let step = phase(&task, name);
                step["status"] == "result"
                    && step.get("handoffBlocked").is_none()
                    && checks_ended(step)
            });
            let (path, body) = decide(&mine(), name, "accept");
            orchard.tap(&path, &body);
        }
    }
    let waiting = || {
        let inbox = orchard.get("/api/inbox");
        let items = inbox["items"].as_array().unwrap().iter();
        items
            .filter(|one| one["taskId"] == task && one["kind"] == "to_open")
            .map(|one| one["changeId"].clone())
            .collect::<Vec<_>>()
    };
    until("both accepted changes need pull requests", || {
        waiting().len() == 2
    });
    let repo = json!({ "full_name": "tide/timer" });
    let theirs = json!([{ "number": 7, "title": "By hand", "body": "", "draft": false,
        "state": "open", "merged_at": null, "user": { "login": "kim" },
        "head": { "sha": "1".repeat(40), "repo": repo }, "base": { "ref": "main", "repo": repo } }]);
    fs::write(desk.github.join("all"), theirs.to_string()).unwrap();
    let new = json!({ "kindId": KIND, "theirs": "node-7", "taskId": task, "wants": [],
        "phaseId": approved["changes"][0]["phaseIds"][0],
        "role": "Opened by hand", "place": "github.com/tide/timer" });
    orchard.tap("/api/artifacts", &new);
    assert_eq!(waiting(), [approved["changes"][1]["id"].clone()]);
}

#[test]
fn only_the_last_acceptance_of_a_review_group_opens_the_pull_request() {
    for [first, last] in [["Tests", "Code"], ["Code", "Tests"]] {
        accept_together(first, last, Together::End);
    }
}

#[test]
fn accepting_a_peer_changes_what_the_other_tap_will_do() {
    accept_together("Tests", "Code", Together::Race);
}

#[test]
fn skipping_a_step_after_parallel_review_opens_the_result_that_closed_the_group() {
    accept_together("Tests", "Code", Together::Skip);
}

#[test]
fn reopening_a_peer_brings_back_the_report_before_the_next_acceptance() {
    accept_together("Tests", "Code", Together::Reopen);
}

enum Together {
    End,
    Race,
    Skip,
    Reopen,
}

fn accept_together(first: &str, last: &str, how: Together) {
    let race = matches!(how, Together::Race);
    let skip = matches!(how, Together::Skip | Together::Reopen);
    let reopen = matches!(how, Together::Reopen);
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let names = parallel_reviews(&desk, skip);
    if reopen {
        desk.place.script("tests", r#"call get_brief {}
call take_messages {}
call finish_phase {"summary":"Checked.","review":"clear","scope":"inside","gaps":[],"handled":"$ids"}
finish
"#);
        desk.place.script(
            "report",
            "call get_brief {}\ncall finish_phase {\"summary\":\"Ready.\",\"gaps\":[]}\nfinish\n",
        );
    }
    let orchard = Orchard::start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    merges_by_itself(&orchard, &project);
    if !reopen {
        allow(&orchard, &project, ("by_itself", false, false));
    }
    let id = orchard.draft_task(&project, "Alarms", "together/change", DESIGN);
    let mut yes = approval(&orchard.task(&id));
    yes["optional"] = json!(names.map(|name| json!({"part":"step","name":name,"on":true})));
    if skip {
        yes["optional"]
            .as_array_mut()
            .unwrap()
            .push(json!({"part":"phase","name":"Later","on":true}));
    }
    orchard.tap(&format!("/api/tasks/{id}/approve"), &yes);
    orchard.start_phase(&id, "Implement");
    orchard.until_status(&id, "Implement", "result");
    orchard.accept(&id, "Implement", true);

    orchard.start_phase(&id, first);
    orchard.until_status(&id, first, "result");
    if race {
        orchard.start_phase(&id, last);
        orchard.until_status(&id, last, "result");
    }
    let shown = orchard.task(&id);
    let stale = race.then(|| decide(&shown, last, "accept"));
    let (path, body) = decide(&shown, first, "accept");
    assert_eq!(body["effects"], json!([]));
    assert!(shown["afterAcceptance"].is_null());
    orchard.tap(&path, &body);
    assert!(desk.asked("create").is_empty());
    assert_eq!(desk.merges(), 0);
    if let Some((path, mut stale)) = stale {
        assert_eq!(orchard.refused(&path, &stale).0, 409);
        stale["decision"] = json!("only_accept");
        assert_eq!(orchard.refused(&path, &stale).0, 409);
        stale.as_object_mut().unwrap().remove("finishes");
        assert_eq!(orchard.refused(&path, &stale).0, 409);
    } else {
        orchard.start_phase(&id, last);
        orchard.until_status(&id, last, "result");
    }
    let shown = orchard.task(&id);
    let (path, mut body) = decide(&shown, last, "accept");
    if reopen {
        let page = orchard.tap(&path, &body);
        assert_eq!(page["rest"]["resultId"], body["resultId"]);
        let left = orchard.tap(
            &format!("/api/tasks/{id}/leave-out"),
            &json!({"rest":page["rest"]}),
        );
        assert_eq!(left["acceptedResult"], body["resultId"]);
        assert_eq!(phase(&left, "Report")["status"], "left_out");
        let peer = phase(&left, first);
        let path = format!("/api/phases/{}/reopen", text(&peer["id"]));
        let mut undo = json!({"resultId":peer["result"]["id"],"publication":1,"undoes":[],
            "closes":[], "saves":[], "note":"Check again."});
        assert_eq!(orchard.refused(&path, &undo).0, 409);
        undo["leftOut"] = left["leftOut"]["id"].clone();
        let open = orchard.tap(&path, &undo);
        assert!(open["leftOut"].is_null());
        assert!(open["acceptedResult"].is_null());
        assert_eq!(phase(&open, "Report")["status"], "blocked");
        allow(&orchard, &project, ("by_itself", false, false));
        orchard.resume(&id, first);
        let ready = orchard.until_status(&id, first, "result");
        let (path, accept) = decide(&ready, first, "accept");
        assert_eq!(accept["finishes"], false);
        assert_eq!(accept["effects"], json!([]));
        let page = orchard.tap(&path, &accept);
        assert!(page["acceptedResult"].is_null());
        assert_eq!(phase(&page, "Report")["status"], "ready");
        assert!(desk.asked("create").is_empty());
        assert_eq!(desk.merges(), 0);
        orchard.start_phase(&id, "Report");
        let ready = orchard.until_status(&id, "Report", "result");
        let (path, report) = decide(&ready, "Report", "accept");
        assert_eq!(report["finishes"], true);
        assert_eq!(report["effects"][0]["kind"], "open");
        assert!(text(&ready["afterAcceptance"]["accept"][0]["says"]).contains("merge"));
        let done = orchard.tap(&path, &report);
        assert_eq!(done["acceptedResult"], report["resultId"]);
        body = report;
    } else if skip {
        assert_eq!(body["effects"], json!([]));
        let page = orchard.tap(&path, &body);
        assert_eq!(page["rest"]["resultId"], body["resultId"]);
        assert_eq!(page["afterEnding"]["endsWith"], body["resultId"]);
        let effect = &page["afterEnding"]["accept"][0];
        assert_eq!(effect["fact"]["kind"], "open");
        let path = format!("/api/tasks/{id}/leave-out");
        let mut leave = json!({"rest":page["rest"]});
        assert_eq!(orchard.refused(&path, &leave).0, 409);
        leave["effects"] = json!([effect["fact"]]);
        let left = orchard.tap(&path, &leave);
        assert_eq!(left["acceptedResult"], body["resultId"]);
    } else {
        assert_eq!(body["effects"][0]["kind"], "open");
        assert!(text(&shown["afterAcceptance"]["accept"][0]["says"]).contains("merge"));
        orchard.tap(&path, &body);
    }
    until("merged", || desk.merges() == 1);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(
        orchard.task(&id)["pullRequest"]["resultId"],
        body["resultId"]
    );
    orchard.stop();
}

#[test]
fn bringing_back_a_finished_change_shows_the_pull_request_it_opens() {
    restored_change(true);
}

#[test]
fn bringing_back_a_finished_change_without_a_rule_still_names_the_result() {
    restored_change(false);
}

fn restored_change(opens: bool) {
    restored_under(opens, approval_table::Hold::Paused);
}

fn restored_under(opens: bool, state: approval_table::Hold) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let host = Orchard::start(&desk.place);
    agree(&host);
    let project = project(&host, &desk, PASSES);
    if opens {
        allow(&host, &project, ("by_itself", false, false));
    }
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    let pause = format!("/api/projects/{project}/pause");
    returned::leave_data_out(&host, &task, || {
        host.tap(&pause, &json!({"newest":host.get(&pause)["newest"]}));
    });
    if state == approval_table::Hold::Now {
        go_on(&host, &project);
    }
    let page = returned::back(&host, &task, TWO_CHANGES);
    if state == approval_table::Hold::Paused || !opens {
        returned::checked(&host, &task, &page, if opens { "open" } else { "finish" });
    }
    let after = &page["changes"][1]["afterApproval"];
    let effect = &after["accept"][0];
    if opens {
        assert_eq!(effect["fact"]["kind"], "open", "{effect}");
        assert_eq!(
            effect["fact"]["later"],
            state == approval_table::Hold::Paused
        );
    } else {
        assert_eq!(effect["fact"]["kind"], "finish", "{effect}");
        assert_eq!(effect["fact"]["target"], after["endsWith"]);
    }
    let expected: &[&str] = if opens { &["open"] } else { &[] };
    approval_table::compare(&desk.place, &host, &task, &page, expected, state, || {
        if state == approval_table::Hold::Paused {
            assert!(desk.asked("create").is_empty());
            state.release(&host, &project);
        }
        if opens {
            until("the one pull request", || desk.asked("create").len() == 1);
        } else {
            assert!(desk.asked("create").is_empty());
        }
    });
    host.stop();
}

#[test]
fn returning_with_an_open_pull_request_shows_the_merge_rule() {
    returning_request("rule");
}

#[test]
fn returning_frees_the_merge_of_a_pull_request_linked_to_its_step() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    pull_kind(&desk);
    let host = Orchard::start(&desk.place);
    agree(&host);
    let project = project(&host, &desk, PASSES);
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::finish_data(&host, &task, || {});
    let data = of(&host.task(&task), 0);
    let step = &phase(&data, "Review")["id"];
    let linked = linked_request(&desk, &host, &task, Some(step), false, 1, 0);
    returned::leave_out(&host, &task);
    merges_by_itself(&host, &project);
    let look = format!("/api/artifacts/{}/look", text(&linked["id"]));
    host.tap(&look, &json!({}));
    let page = returned::back(&host, &task, TWO_CHANGES);
    let yes = returned::checked(&host, &task, &page, "rule");
    let path = format!("/api/tasks/{task}/approve");
    let mut old = yes.clone();
    old["effects"][0]["then"] = json!([]);
    assert_eq!(host.refused(&path, &old).0, 409);
    assert_eq!(desk.merges(), 0);
    host.tap(&path, &yes);
    host.tap(&look, &json!({}));
    until("one merge", || desk.merges() == 1);
    assert!(desk.asked("create").is_empty());
    host.stop();
}

#[test]
fn returning_with_a_draft_does_not_make_it_ready() {
    returning_request("draft");
}

#[test]
fn returning_shows_a_merge_already_allowed_at_github() {
    returning_request("previousYes");
}

#[test]
fn returning_does_not_reuse_a_yes_given_after_a_draft() {
    returning_request("afterDraft");
}

#[test]
fn returning_with_a_new_dependency_shows_what_the_merge_waits_for() {
    returning_request("lower");
}

fn returning_request(case: &str) {
    request_under(case, approval_table::Hold::Now);
}

fn request_under(case: &str, state: approval_table::Hold) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    if state == approval_table::Hold::Failed {
        let path = desk
            .place
            .data()
            .join("artifact-types/pull/artifact-type.json");
        let mut kind: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        kind["fields"].as_array_mut().unwrap().push(json!({"name":"checks","title":"Checks","type":"choice","values":["waiting","failed","passed"],"perVersion":true}));
        fs::write(path, kind.to_string()).unwrap();
    }
    if case != "rule" {
        pull_kind(&desk);
    }
    let host = Orchard::start(&desk.place);
    agree(&host);
    let project = project(&host, &desk, PASSES);
    allow(
        &host,
        &project,
        ("by_itself", matches!(case, "draft" | "afterDraft"), false),
    );
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    let path = format!("/api/tasks/{task}/approve");
    returned::finish_data(&host, &task, || {});
    until("the linked pull request", || {
        let page = host.task(&task);
        let sent = &page["changes"][0]["pullRequest"];
        sent["state"] == "opened" && !sent["artifactId"].is_null()
    });
    let sent = &host.task(&task)["changes"][0]["pullRequest"];
    let artifact = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    let at = format!("{artifact}/look");
    let yes_after_draft = || {
        let now = host.get(&artifact);
        let names = &now["afterDraft"]["byItself"];
        assert_eq!(names[0]["action"], "merge", "{names}");
        host.tap(
            &format!("{artifact}/after-draft"),
            &json!({
                "version":now["version"],"again":0,"byItself":names
            }),
        );
    };
    if case == "held" {
        host.tap(&format!("{artifact}/hold"), &json!({}));
    }
    if case == "afterDraft" {
        pause(&host, &project);
        merges_by_itself(&host, &project);
        at_github(&desk, |one| one["draft"] = false.into());
        host.tap(&at, &json!({}));
        yes_after_draft();
    }
    returned::leave_out(&host, &task);
    match case {
        "previousYes" => at_github(&desk, |one| one["extra"] = json!({"auto_merge":true})),
        "afterDraft" => go_on(&host, &project),
        _ => {
            host.tap(
                &format!("/api/projects/{project}/rules"),
                &state.rule(&host, "merge"),
            );
        }
    }
    state.before_pull(&host, &desk, &at);
    state.pause(&host, &project);
    let design = if case == "lower" {
        TWO_CHANGES.replace("```change\nname: data", "```change\nname: first\ntitle: A new base\nstands on: nothing\n```\n\n```change\nname: data")
            .replace("in the data\nstands on: nothing", "in the data\nstands on: first")
    } else {
        TWO_CHANGES.to_owned()
    };
    let page = returned::back(&host, &task, &design);
    let mut yes = if case == "held" {
        let lines = returned::plan(&host, &task, &page);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0]["fact"]["kind"], "finish");
        returned::yes(&page)
    } else if case == "rule" && state != approval_table::Hold::Now {
        let mut yes = returned::yes(&page);
        let lines = returned::plan(&host, &task, &page);
        assert_eq!(lines[0]["fact"]["then"][0]["action"], "merge", "{lines:?}");
        yes["effects"] = json!([lines[0]["fact"]]);
        yes
    } else {
        returned::checked(&host, &task, &page, case)
    };
    if case == "rule" {
        let mut old = yes.clone();
        old["effects"][0]["then"] = json!([]);
        assert_eq!(host.refused(&path, &old).0, 409);
        old["effects"] = json!([{"kind":"finish","target":page["changes"][1]["afterApproval"]["endsWith"],"later":false,"then":[]}]);
        assert_eq!(host.refused(&path, &old).0, 409);
    }
    assert_eq!(desk.merges(), 0);
    if case == "draft" {
        yes["effects"][0]["then"] = json!([{"action":"ready","shown":"ready","conditions":[]}]);
        assert_eq!(host.refused(&path, &yes).0, 409);
        yes["effects"][0]["then"] = json!([]);
    }
    let check = || {
        if case == "rule" && state != approval_table::Hold::Now {
            let row = host.action_row(&task, "merge");
            assert_eq!(row["task"], "By itself", "{state:?} {row}");
        }
        state.release_pull(&host, &project, &desk, &at);
        if case == "rule" {
            until("one merge", || desk.merges() == 1);
        } else {
            assert_eq!(desk.merges(), 0);
        }
    };
    let done = if case == "lower" {
        // This rule is due only after the base merges.
        let done = host.tap(&path, &yes);
        check();
        done
    } else {
        let expected: &[&str] = if case == "rule" { &["merge"] } else { &[] };
        approval_table::compare(&desk.place, &host, &task, &page, expected, state, check)
    };
    if case == "afterDraft" {
        assert_eq!(host.get(&artifact)["afterDraft"]["still"], false);
        yes_after_draft();
        until("one merge after a new yes", || desk.merges() == 1);
    }
    let data = done["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == page["changes"][1]["id"])
        .unwrap();
    assert_eq!(
        data["pullRequest"]["draft"],
        matches!(case, "draft" | "afterDraft")
    );
    let requests: Value = serde_json::from_str(&desk.read("all")).unwrap();
    assert_eq!(requests[0]["draft"], case == "draft");
    assert!(desk.read("readys").is_empty());
    assert_eq!(desk.asked("create").len(), 1);
    host.stop();
}

#[test]
fn returning_can_finish_the_task_that_another_waits_for() {
    let (desk, host, project) = begun(None);
    works(&desk, "", None);
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::leave_data_out(&host, &task, || {});
    let next = host.add_task(&project, "Next");
    host.tap(
        &format!("/api/tasks/{next}/waits"),
        &json!({
            "version":host.task(&next)["plan"]["version"],
            "waits":[{"on":task,"step":"phase","phase":"Implement","until":"accepted"}]
        }),
    );
    let only = TWO_CHANGES.split("```change\nname: page").next().unwrap();
    let page = returned::back(&host, &task, only);
    let yes = returned::checked(&host, &task, &page, "waitingTask");
    assert_eq!(phase(&host.task(&next), "Implement")["status"], "blocked");
    host.tap(&format!("/api/tasks/{task}/approve"), &yes);
    host.until_status(&next, "Implement", "ready");
    host.stop();
}

#[test]
fn returning_with_an_unmatched_ending_is_not_an_empty_approval() {
    let (desk, host, project) = begun(None);
    works(&desk, "", None);
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::leave_data_out(&host, &task, || {});
    let page = returned::back(&host, &task, TWO_CHANGES);
    // Simulate the write ending at a different step from the last accepted one on the card.
    desk.place.rows(
        "CREATE TRIGGER different_end AFTER INSERT ON publications BEGIN
        INSERT INTO left_out(space,id,task,result,publication,at,by)
        SELECT new.space,'different',new.task,result,new.number,1,'owner' FROM step_results
        WHERE space=new.space AND task=new.task ORDER BY position LIMIT 1; END",
    );
    let path = format!("/api/tasks/{task}/approve");
    assert_eq!(host.refused(&path, &returned::yes(&page)).0, 409);
    assert!(desk.place.rows("SELECT id FROM left_out").is_empty());
    assert_eq!(host.task(&task)["changes"][1]["out"], true);
    desk.place.rows("DROP TRIGGER different_end");
    host.tap(&path, &returned::checked(&host, &task, &page, "finish"));
    host.stop();
}

#[test]
fn a_busy_writer_holds_only_the_approval_preview() {
    use std::time::{Duration, Instant};
    let (desk, host, project) = begun(None);
    works(&desk, "", None);
    let task = host.draft_task(&project, "Two", SMALL_CHANGE, TWO_CHANGES);
    returned::leave_data_out(&host, &task, || {});
    let page = returned::back(&host, &task, TWO_CHANGES);
    let yes = returned::yes(&page);
    let expected = returned::plan_for(&host, &task, &yes);
    assert_eq!(expected[0]["fact"]["kind"], "finish");
    let (begun, ready) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| desk.place.write_for(Duration::from_secs(7), &begun));
        ready.recv().unwrap();
        let started = Instant::now();
        let now = host.task(&task);
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(now["design"], page["design"]);
        assert_eq!(now["changes"][1]["out"], true);
        assert!(now["changes"][1].get("afterApproval").is_none());
        let started = Instant::now();
        let plan = approval_preview(&host, &task, &yes);
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(plan.get("effects").is_none(), "{plan}");
        assert_eq!(plan["busy"], true);
        assert_eq!(plan["returning"][0], page["changes"][1]["id"]);
    });
    assert_eq!(returned::plan_for(&host, &task, &yes), expected);
    host.stop();
}

fn with_request_rules() -> (Desk, Orchard, String) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    pull_kind(&desk);
    let path = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let mut kind: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    kind["actions"].as_array_mut().unwrap().push(json!({
        "name": "label", "title": "Label", "says": "Adds a label.", "input": [],
        "asksBefore": true, "changes": "It has a label.", "protects": "Nothing.",
        "seenByOthers": true, "canBeUndone": true
    }));
    fs::write(path, kind.to_string()).unwrap();
    let host = Orchard::start(&desk.place);
    agree(&host);
    let project = project(&host, &desk, PASSES);
    (desk, host, project)
}

fn request_rules(host: &Orchard, project: &str, draft: bool) {
    for name in ["comment", "label", "merge"] {
        let mut rule = rule_by_itself(host, name);
        if name == "comment" {
            rule["input"] = json!([{"name":"text","is":"Checked"}]);
        }
        host.tap(&format!("/api/projects/{project}/rules"), &rule);
    }
    allow(host, project, ("by_itself", draft, false));
}

fn request_rows(host: &Orchard, task: &str, asks_for_other: &[&str]) {
    for action in ["comment", "change", "ready", "merge"] {
        let row = host.action_row(task, action);
        if action == "ready" {
            assert_eq!(row["task"], "Ask me", "{row}");
        } else {
            assert_eq!(row["task"], "By itself", "{row}");
            if asks_for_other.contains(&action) {
                assert!(
                    text(&row["source"]).contains("Ask me for “By hand”"),
                    "{row}"
                );
            }
        }
    }
}

fn actions_on(desk: &Desk, number: usize, allowed: &[&str]) {
    for action in ["comment", "label", "ready", "merge"] {
        let id = format!("node-{number}");
        let count = || {
            desk.read(&format!("{action}s"))
                .lines()
                .filter(|line| *line == id)
                .count()
        };
        if allowed.contains(&action) {
            until(&format!("{action} on #{number}"), || count() > 0);
        }
        assert_eq!(
            count(),
            usize::from(allowed.contains(&action)),
            "{action} on #{number}"
        );
    }
}

#[test]
fn the_request_that_can_open_counts_beside_each_link() {
    for (linked, asks, acts) in [
        ("none", &[][..], &[][..]),
        ("allowed", &[], &["comment", "label", "merge"]),
        ("held", &["merge"], &["comment", "label"]),
        ("without access", &["comment", "change"], &["merge"]),
    ] {
        let (desk, host, project) = with_request_rules();
        let (task, path, _) = last_of(&host, &project);
        if linked != "none" {
            let other = linked_request(&desk, &host, &task, None, false, 1, 0);
            let at = format!("/api/artifacts/{}", text(&other["id"]));
            if linked == "held" {
                host.tap(&format!("{at}/hold"), &json!({}));
            }
            if linked != "without access" {
                for action in ["comment", "change"] {
                    let link = &host.get(&at)["links"][0];
                    host.tap(&format!("/api/links/{}/access", text(&link["id"])),
                        &json!({"number":link["number"],"shown":link["access"]["shown"],"action":action,"allow":true}));
                }
            }
        }
        request_rules(&host, &project, false);
        actions_on(&desk, 42, acts);
        request_rows(&host, &task, asks);
        let (_, tap) = decide(&host.task(&task), "Review", "accept");
        host.tap(&path, &tap);
        actions_on(&desk, 7, &["comment", "label", "merge"]);
        actions_on(&desk, 42, acts);
        request_rows(&host, &task, asks);
        host.stop();
    }
}

#[test]
fn each_change_can_get_its_own_request() {
    for stood in ["closed", "merged"] {
        let (desk, host, project) = with_request_rules();
        desk.set("kind-counts", true);
        request_rules(&host, &project, false);
        let design = TWO_CHANGES.replace("stands on: data", "stands on: nothing");
        let task = host.draft_task(&project, "Two", SMALL_CHANGE, &design);
        let before = host.task(&task);
        let mut yes = approval(&before);
        yes["changes"] = read_changes(&before);
        host.tap(&format!("/api/tasks/{task}/approve"), &yes);
        for index in 0..2 {
            let mine = || of(&host.task(&task), index);
            request_rows(&host, &task, &[]);
            for name in ["Implement", "Verify", "Review"] {
                let (path, body) = start(&mine(), name);
                host.tap(&path, &body);
                until("the result and its checks", || {
                    let task = mine();
                    let step = phase(&task, name);
                    step["status"] == "result"
                        && step.get("handoffBlocked").is_none()
                        && checks_ended(step)
                });
                let (path, body) = decide(&mine(), name, "accept");
                host.tap(&path, &body);
            }
            actions_on(&desk, 7 + index, &["comment", "label", "merge"]);
            if index == 0 {
                at_github(&desk, |one| {
                    one["state"] = "closed".into();
                    if stood == "merged" {
                        one["merged_at"] = "2026-01-01T00:00:00Z".into();
                        one["merge_commit_sha"] = one["head"]["sha"].clone();
                    }
                });
                desk.place.in_database(async |db| {
                    let sent = sqlx::query("UPDATE sendings SET stood=? WHERE task=? AND number=7")
                        .bind(stood)
                        .bind(&task)
                        .execute(db)
                        .await
                        .unwrap();
                    assert_eq!(sent.rows_affected(), 1);
                });
                let page = host.task(&task);
                assert_eq!(page["changes"][0]["pullRequest"]["stands"], stood);
                assert!(page["changes"][1]["pullRequest"].is_null());
            }
        }
        actions_on(&desk, 7, &["comment", "label", "merge"]);
        host.stop();
    }
}

#[test]
fn an_open_draft_is_the_only_request_when_every_change_has_its_own() {
    let (desk, host, project) = with_request_rules();
    request_rules(&host, &project, true);
    let task = host.add_task(&project, "Only one");
    accept_all(&host, &task);
    let sent = desk.is_there_once(&host, &task);
    assert_eq!(sent["draft"], true);
    for action in ["comment", "change", "ready", "merge"] {
        let row = host.action_row(&task, action);
        assert_eq!(row["task"], "Ask me", "{row}");
    }
    actions_on(&desk, 7, &[]);
    host.stop();
}

fn opened_for_review(by_rule: bool) -> (Desk, Orchard, String, Value) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let orchard = reviewed::reviewing(&desk).0;
    let project = project(&orchard, &desk, PASSES);
    if by_rule {
        allow(&orchard, &project, ("by_itself", false, false));
    }
    let task = orchard.add_task(&project, "Louder");
    accept_all(&orchard, &task);
    if !by_rule {
        let path = pull_request(&task);
        orchard.tap(&path, &with_id(&send_all(&orchard.get(&path))));
    }
    let sent = desk.is_there_once(&orchard, &task);
    orchard.tap(
        &format!("/api/artifacts/{}/look", text(&sent["artifactId"])),
        &json!({}),
    );
    assert_eq!(says(&orchard, &task), ["needs_you to_merge"]);
    assert_eq!(sent["holdsAccepted"], true);
    (desk, orchard, task, sent)
}

fn reopen_review(orchard: &Orchard, task: &str) {
    let was = orchard.task(task);
    let review = phase(&was, "Review");
    let body = json!({ "resultId": review["result"]["id"], "publication": 1, "undoes": [],
        "closes": [], "saves": [], "note": "Look again." });
    orchard.tap(
        &format!("/api/phases/{}/reopen", text(&review["id"])),
        &body,
    );
    assert_eq!(orchard.task(task)["pullRequest"]["holdsAccepted"], false);
}

fn accept_review_again(orchard: &Orchard, task: &str) {
    reopen_review(orchard, task);
    orchard.resume(task, "Review");
    orchard.until_status(task, "Review", "result");
    orchard.accept(task, "Review", true);
}

fn review_again(by_rule: bool) {
    let (desk, orchard, task, sent) = opened_for_review(by_rule);
    accept_review_again(&orchard, &task);
    assert_eq!(says(&orchard, &task), ["needs_you to_merge"]);
    let now = orchard.task(&task);
    assert_ne!(phase(&now, "Review")["result"]["id"], sent["resultId"]);
    assert_eq!(now["pullRequest"]["holdsAccepted"], true);
    assert_eq!(now["pullRequest"]["commit"], sent["commit"]);
    let (status, why) = orchard.try_get(&pull_request(&task)).unwrap();
    assert_eq!(status, 422);
    assert_eq!(
        why["message"],
        "Pull request #7 was opened for this result already."
    );
    assert_eq!(desk.merges(), 0);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    let review = orchard.get(&format!("{at}/review-merge"));
    orchard.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":review["shown"]}),
    );
    until("the owner merged the same commit", || desk.merges() == 1);
    orchard.stop();
}

#[test]
fn after_another_review_the_owner_can_merge_the_request_they_opened() {
    review_again(false);
}

#[test]
fn after_another_review_the_owner_can_merge_the_request_a_rule_opened() {
    review_again(true);
}

#[test]
fn after_another_implementation_the_pull_request_still_needs_the_new_files() {
    let (desk, orchard, task, sent) = opened_for_review(false);
    better(&orchard, &task, "Change it again.");
    let now = orchard.task(&task);
    assert_ne!(phase(&now, "Review")["result"]["commit"], sent["work"]);
    assert_eq!(now["pullRequest"]["holdsAccepted"], false);
    let home = orchard.get("/api/inbox");
    assert_eq!(lines(&home, &task), ["needs_you to_open"]);
    assert!(
        home["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|one| one["taskId"] == task
                && one["detail"] == "What you accepted last is not in its pull request yet.")
    );
    assert_eq!(orchard.get(&pull_request(&task))["sends"]["onto"], 7);
    assert_eq!(desk.merges(), 0);
    orchard.stop();
}

fn home_while_review_changes() -> (Desk, Orchard, String, Hold) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let (orchard, hold) = Orchard::start_and_hold_at(&desk.place, "way read|accept recorded");
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    let task = orchard.add_task(&project, "Louder");
    accept_all(&orchard, &task);
    let path = pull_request(&task);
    orchard.tap(&path, &with_id(&send_all(&orchard.get(&path))));
    desk.is_there_once(&orchard, &task);
    (desk, orchard, task, hold)
}

#[test]
fn home_read_while_review_is_withdrawn_does_not_ask_to_send_or_merge() {
    let (desk, orchard, task, hold) = home_while_review_changes();
    hold.on();
    let during = std::thread::scope(|scope| {
        let reading = scope.spawn(|| orchard.get("/api/inbox"));
        hold.until_there();
        reopen_review(&orchard, &task);
        hold.go_on();
        reading.join().unwrap()
    });
    for home in [during, orchard.get("/api/inbox")] {
        let asks = lines(&home, &task);
        assert!(
            !asks
                .iter()
                .any(|one| one == "needs_you to_open" || one == "needs_you to_merge"),
            "{asks:?}"
        );
        assert!(
            !home["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|one| one["taskId"] == task
                    && one["detail"] == "What you accepted last is not in its pull request yet.")
        );
    }
    let (status, why) = orchard.try_get(&pull_request(&task)).unwrap();
    assert_eq!(status, 422);
    assert!(
        text(&why["message"]).starts_with("Review is not accepted yet."),
        "{why}"
    );
    assert_eq!(desk.merges(), 0);
}

#[test]
fn home_read_during_a_second_review_does_not_ask_for_the_same_files() {
    let (_desk, orchard, task, hold) = home_while_review_changes();
    let before = says(&orchard, &task);
    hold.on();
    let during = std::thread::scope(|scope| {
        let reading = scope.spawn(|| says(&orchard, &task));
        hold.until_there();
        accept_review_again(&orchard, &task);
        hold.go_on();
        reading.join().unwrap()
    });
    assert_eq!(says(&orchard, &task), before);
    assert_eq!(during, before);
}

#[test]
fn a_merge_of_a_replaced_head_does_not_claim_the_reviewed_work() {
    let (desk, orchard, task, _) = opened_for_review(false);
    accept_review_again(&orchard, &task);
    at_github(&desk, |one| {
        one["state"] = "closed".into();
        one["merged_at"] = "2026-01-01T00:00:00Z".into();
        one["merge_commit_sha"] = "2".repeat(40).into();
        one["head"]["sha"] = "1".repeat(40).into();
    });
    let (status, why) = orchard.try_get(&pull_request(&task)).unwrap();
    assert_eq!(status, 422, "{why}");
    assert_eq!(
        why["message"],
        "Pull request #7 was merged after its branch changed. Check whether your work is in main."
    );
    assert_eq!(desk.merges(), 0);
}
