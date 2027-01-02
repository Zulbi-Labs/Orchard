// Guards leaves, rights, tap, data: a draft opens only by the yes to its design, says who can read it, and opens once
// Runs with: any
// In Orchard: no, A local port and Node
//! With the approval of a design the owner lets Orchard open the work as a draft. It opens once, as soon as
//! the work is handed in, and repairs go onto it. Nothing else follows from that yes, and whatever ends it
//! or speaks against it leaves the rest to their own tap. A folder stands in for GitHub.

#[allow(dead_code)] // Each journey uses its own part of it.
mod opening;
mod places;
mod program;
mod reviewed;
#[allow(dead_code)]
mod sending;

use std::fs;
use std::thread::sleep;
use std::time::Duration;

use opening::*;
use program::*;
use reviewed::*;
use sending::*;
use serde_json::{Value, json};

/// GitHub, a project whose work goes there, and an Orchard that starts like this.
fn begun(start: impl FnOnce(&Place) -> Orchard) -> (Desk, Orchard, String) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let orchard = start(&desk.place);
    agree(&orchard);
    let project = project(&orchard, &desk, PASSES);
    (desk, orchard, project)
}

fn held(point: &str) -> (Desk, Orchard, String, Hold) {
    held_with(point, |_| {})
}

fn held_with(point: &str, prepare: impl FnOnce(&Place)) -> (Desk, Orchard, String, Hold) {
    let mut hold = None;
    let (desk, orchard, project) = begun(|place| {
        prepare(place);
        let (orchard, held) = Orchard::start_and_hold_at(place, point);
        hold = Some(held);
        orchard
    });
    (desk, orchard, project, hold.unwrap())
}

fn send_back(orchard: &Orchard, task: &str, note: &str) {
    let now = orchard.until(task, "Implement", checks_ended);
    let (path, mut back) = decide(&now, "Implement", "send_back");
    back["note"] = note.into();
    orchard.tap(&path, &back);
}

/// The owner sends it back, and the same agent hands in again.
fn again(orchard: &Orchard, task: &str, note: &str) -> Value {
    send_back(orchard, task, note);
    orchard.resume(task, "Implement");
    result(orchard, task)
}

/// Nothing opens, and the task says why.
fn waits(orchard: &Orchard, task: &str, why: &str) {
    until(why, || !orchard.task(task)["wish"]["problem"].is_null());
    let wish = orchard.task(task)["wish"].clone();
    assert!(text(&wish["problem"]).contains(why), "{why}: {wish}");
}

/// What its pull request has did not change, however long somebody waits.
fn keeps(desk: &Desk, orchard: &Orchard, task: &str, was: &Value) {
    sleep(Duration::from_millis(1500));
    assert_eq!(desk.head(text(&was["branch"])), was["commit"]);
    assert_eq!(desk.asked("create").len(), 1);
    let now = orchard.task(task)["pullRequest"].clone();
    assert_eq!(now["commit"], was["commit"], "{now:#}");
}

/// Something is different at GitHub about the only pull request.
fn at_github(desk: &Desk, change: impl FnOnce(&mut Value)) {
    let all = desk.github.join("all");
    let mut there: Value = serde_json::from_str(&fs::read_to_string(&all).unwrap()).unwrap();
    change(&mut there[0]);
    fs::write(&all, there.to_string()).unwrap();
}

#[test]
fn an_approved_design_opens_one_draft_and_every_repair_goes_onto_it() {
    let (desk, orchard, project) = begun(Orchard::start);
    merges_by_itself(&orchard, &project);
    let task = orchard.draft_task(&project, "Alarms", SMALL_CHANGE, DESIGN);
    let may = orchard.get(&may_draft(&task));
    let says = text(&may["says"]);
    for part in [
        "As soon as the work of this task is handed in",
        "as a draft pull request, before anybody accepted it",
        "github.com/tide/timer for main",
        "It is private",
        "The author is Kim <kim@example.com>, and the account kim at github.com opens it",
        "Everything else waits for you",
    ] {
        assert!(says.contains(part), "{part}: {says}");
    }
    assert!(!says.contains("Merge"), "{says}");
    let yes = yes(&orchard, &task);
    let now = orchard.tap(&approve(&task), &yes);
    assert_eq!(now["drafts"]["says"], says);
    for action in ["push", "open"] {
        let row = orchard.action_row(&task, action);
        assert_eq!(row["task"], "By itself", "{row}");
        assert_eq!(row["source"], "Approved design");
    }
    // The same tap again, after an answer that got lost.
    orchard.tap(&approve(&task), &yes);
    assert_eq!(
        desk.place.number("SELECT count(*) FROM draft_rights"),
        Some(1)
    );
    nothing_left(&desk);

    let first = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    assert_eq!(first["title"], "Alarms");
    assert_eq!(first["allowedBy"], says);
    let asked = desk.asked("create");
    let input = &asked[0]["input"];
    assert_eq!(
        (&input["title"], &input["draft"]),
        (&json!("Alarms"), &json!(true))
    );
    let body = text(&input["text"]);
    assert!(body.contains("before anybody accepted the work"), "{body}");
    assert!(body.contains("Made with Orchard by"), "{body}");
    for word in ["Secret words", "A gap", "passed"] {
        assert!(!body.contains(word), "{word}: {body}");
    }

    let second = has(&desk, &orchard, &task, &again(&orchard, &task, "Quieter."));
    assert_ne!(second["commit"], first["commit"]);
    assert_eq!(second["onto"], true);
    let parent = git(
        &desk.there,
        &["rev-parse", &format!("{}^", text(&second["commit"]))],
    );
    assert_eq!(
        parent.trim(),
        text(&first["commit"]),
        "nothing is overwritten"
    );
    let message = git(
        &desk.there,
        &["log", "-1", "--format=%B", text(&second["commit"])],
    );
    assert!(message.starts_with("Alarms: later changes\n"), "{message}");
    assert!(!message.contains("Secret"), "{message}");
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(
        desk.merges(),
        0,
        "no choice of the owner acts on what nobody accepted"
    );

    // Accepting it sends nothing, and only then the pull request is the one of the accepted work.
    orchard.accept(&task, "Implement", true);
    let now = orchard.accept_all(&task);
    let sent = &now["pullRequest"];
    assert_eq!(sent["beforeYes"], false, "{sent:#}");
    assert_eq!(sent["resultId"], json!(accepted(&now)));
    assert_eq!(now["stage"], "on_its_way");
    keeps(&desk, &orchard, &task, &second);
    assert_eq!(desk.merges(), 0, "it is a draft still");
    let (status, why) = orchard.try_get(&pull_request(&task)).unwrap();
    assert_eq!(status, 422, "it is there already: {why}");

    // Somebody merges it at GitHub, and the task is done by that.
    let mine = desk.place.path("mine");
    let (from, to) = (desk.there.to_str().unwrap(), mine.to_str().unwrap());
    desk.place.git(&["clone", "--quiet", from, to]);
    let branch = format!("origin/{}", text(&second["branch"]));
    git(&mine, &["merge", "--quiet", "--no-ff", "-m", "It", &branch]);
    git(&mine, &["push", "--quiet", "origin", "HEAD:main"]);
    at_github(&desk, |one| {
        one["state"] = "closed".into();
        one["merged_at"] = "2026-01-01T00:00:00Z".into();
    });
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    until("the merge is found", || {
        orchard.task(&task)["stage"] == "done"
    });
}

/// No choice of the owner acts at a draft, whoever ends it, until they say yes to what is there. With that
/// tap they read what it does.
#[test]
fn a_choice_that_acts_by_itself_waits_until_the_owner_says_yes_after_the_draft() {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = drafts(&orchard, &project, "Alarms");
    // It is nothing that the sentence of the design named, so the draft opens as before.
    merges_by_itself(&orchard, &project);
    let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    let id = text(&sent["artifactId"]).to_owned();
    let shown = || orchard.get(&format!("/api/artifacts/{id}"));
    let look = || orchard.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
    let rests = || {
        look();
        sleep(Duration::from_millis(1500));
        assert_eq!(desk.merges(), 0);
        let now = shown();
        let rule = &now["rules"][0];
        assert_eq!(
            rule["who"], "by_itself",
            "the choice stays in sight: {now:#}"
        );
        text(&rule["rests"]).to_owned()
    };
    assert!(rests().contains("nothing happens at a draft by itself"));
    let now = shown();
    assert_eq!(now["afterDraft"]["still"], true, "{now:#}");
    let names = now["afterDraft"]["byItself"].clone();
    assert!(text(&names[0]["title"]).contains("Merge"), "{names:#}");
    assert!(names.as_array().unwrap().len() == 1, "{names:#}");

    // Another task that it belongs to is no way around that, and accepting the work says nothing about it.
    let other = orchard.add_task(&project, "Beside it");
    let would = format!("/api/artifacts/would?task={other}&kind={KIND}&theirs=node-7");
    assert_eq!(orchard.get(&would)["byItself"], json!([]));
    let new = json!({ "kindId": KIND, "theirs": "node-7", "taskId": other, "role": "Mine too",
        "wants": [], "byItself": [] });
    orchard.tap("/api/artifacts", &new);
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    assert!(rests().contains("draft"));
    let path = format!("/api/artifacts/{id}/after-draft");
    let yes = |more: Value| {
        let mut body = json!({ "version": shown()["version"], "again": 0, "byItself": names });
        body.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        body
    };
    let (status, why) = orchard.refused(&path, &yes(json!({})));
    assert_eq!(status, 409, "it is one still: {why}");

    // Somebody else ends the draft at GitHub.
    at_github(&desk, |one| one["draft"] = false.into());
    assert!(rests().contains("only after your yes to exactly what is there now"));
    assert_eq!(shown()["afterDraft"]["still"], false);
    for (wrong, why) in [
        (json!({ "version": "older" }), "another commit"),
        (json!({ "again": 1 }), "it was a draft more often"),
        (json!({ "byItself": [] }), "nobody read what acts then"),
    ] {
        assert_eq!(orchard.refused(&path, &yes(wrong)).0, 409, "{why}");
    }
    assert_eq!(desk.merges(), 0);
    assert_eq!(
        orchard.refused(&path, &yes(json!({}))).0,
        409,
        "the first card named only one task"
    );
    let both = shown()["afterDraft"]["byItself"].clone();
    assert_eq!(both.as_array().unwrap().len(), 2);
    for id in [&task, &other] {
        assert_eq!(named(&both, "merge", Some(id))["title"], "Merge");
    }
    let now = orchard.tap(&path, &yes(json!({"byItself":both})));
    assert_eq!(now["afterDraft"], Value::Null, "{now:#}");
    look();
    until("the choice acts", || desk.merges() == 1);
}

/// From now on this needs a person in the project. Gives the number of that.
/// The yes to the design does not go around that, neither for the first draft nor for a repair. The page
/// says so before the tap and at the task, and nobody asks the owner about work that they did not accept.
#[test]
fn a_push_setting_holds_existing_drafts_and_withholds_the_option() {
    const SAYS: &str = "Pushing a commit always needs a person";
    let (desk, orchard, project) = begun(Orchard::start);
    let open = drafts(&orchard, &project, "Alarms");
    let sent = has(&desk, &orchard, &open, &hands_in(&orchard, &open));
    let next = drafts(&orchard, &project, "Bells");
    let late = orchard.draft_task(&project, "Clocks", SMALL_CHANGE, DESIGN);
    let read = yes(&orchard, &late);
    let number = keeps_for_a_person(&orchard, &project, "push");

    again(&orchard, &open, "Quieter.");
    hands_in(&orchard, &next);
    for task in [&open, &next] {
        let now = orchard.task(task);
        assert!(
            now["kept"]
                .as_array()
                .unwrap()
                .iter()
                .any(|one| one["action"] == "push" && text(&one["says"]).contains(SAYS)),
            "{}",
            now["kept"]
        );
        assert_eq!(now["wish"], Value::Null);
        assert!(now["drafts"].is_object());
    }
    keeps(&desk, &orchard, &open, &sent);

    let may = orchard.get(&may_draft(&late));
    assert!(text(&may["kept"]["says"]).contains(SAYS), "{may:#}");
    assert_eq!(may["shown"], Value::Null);
    assert_eq!(may["says"], Value::Null);
    // An approval already on its way can still accept the design. No push follows.
    orchard.tap(&approve(&late), &read);
    hands_in(&orchard, &late);
    keeps(&desk, &orchard, &open, &sent);
    assert_eq!(orchard.task(&late)["pullRequest"], Value::Null);
    needs_no_person(&orchard, &project, &number);
    for task in [&open, &next, &late] {
        assert_eq!(orchard.task(task)["drafts"], Value::Null);
    }

    // Ending it lets nothing go that waited.
    keeps(&desk, &orchard, &open, &sent);
    assert_eq!(orchard.task(&next)["pullRequest"], Value::Null);
}

/// The owner saw no merge rule. A new one needs a new yes, including after a hold has ended.
#[test]
fn an_old_yes_after_a_draft_does_not_allow_a_new_merge_rule() {
    for held in [false, true] {
        let (desk, orchard, project) = begun(Orchard::start);
        let task = drafts(&orchard, &project, "Alarms");
        let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
        orchard.accept(&task, "Implement", true);
        orchard.accept_all(&task);
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        let look = || orchard.tap(&format!("{at}/look"), &json!({}));
        let now = look();
        assert_eq!(now["afterDraft"]["still"], true, "{now:#}");
        let yes = |now: &Value| json!({ "version": now["version"], "reading": now["reading"], "again": 0, "byItself": now["afterDraft"]["byItself"] });
        let old = yes(&now);
        assert_eq!(old["byItself"], json!([]));
        let path = format!("{at}/after-draft");
        let number = keeps_for_a_person(&orchard, &project, "merge");
        merges_by_itself(&orchard, &project);
        at_github(&desk, |one| one["draft"] = false.into());
        let shown = look();
        assert_eq!(shown["afterDraft"]["still"], false);
        assert_eq!(shown["afterDraft"]["byItself"][0]["action"], "merge");
        assert_eq!(shown["rules"][0]["kept"]["action"], "merge");
        needs_no_person(&orchard, &project, &number);
        if held {
            let before = yes(&look());
            let own = orchard.tap(&format!("{at}/hold"), &json!({}));
            orchard.tap(
                &format!("{at}/hold/end"),
                &json!({"number":own["hold"]["own"]["number"],"afterHold":own["hold"]["afterHold"]}),
            );
            assert_eq!(
                orchard.refused(&path, &before).0,
                409,
                "a hold ended that tap"
            );
        }
        let (status, why) = orchard.refused(&path, &old);
        assert_eq!(status, 409, "{why}");
        assert!(
            why.contains("What your rules can do has changed. Read them again."),
            "{why}"
        );
        assert_eq!(desk.merges(), 0);
        let own = held.then(|| orchard.tap(&format!("{at}/hold"), &json!({})));
        let now = orchard.tap(&path, &yes(&look()));
        assert_eq!(now["afterDraft"], Value::Null, "{now}");
        if let Some(own) = own {
            let now = look();
            assert_eq!(now["hold"]["byItself"], true, "{now}");
            assert_eq!(desk.merges(), 0);
            let released = orchard.tap(
                &format!("{at}/hold/end"),
                &json!({"number":own["hold"]["own"]["number"],"afterHold":now["hold"]["afterHold"]}),
            );
            assert_eq!(released["afterDraft"], Value::Null, "{released}");
            look();
        }
        until("the choice acts once", || desk.merges() == 1);
        look();
        assert_eq!(desk.merges(), 1);
        orchard.stop();
    }
}

/// Also if they once let that happen by itself. Their tap names what acts from then on.
#[test]
fn only_the_owner_ends_the_draft_and_they_read_what_acts_then() {
    let (desk, orchard, project) = begun(Orchard::start);
    // The artifact type knew no drafts yet when they chose that.
    let file = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let knows = fs::read_to_string(&file).unwrap();
    let mut before: Value = serde_json::from_str(&knows).unwrap();
    before.as_object_mut().unwrap().remove("draft").unwrap();
    fs::write(&file, before.to_string()).unwrap();
    agree(&orchard);
    let rules = format!("/api/projects/{project}/rules");
    orchard.tap(&rules, &rule_by_itself(&orchard, "ready"));
    fs::write(&file, knows).unwrap();
    agree(&orchard);
    merges_by_itself(&orchard, &project);
    let (_, why) = orchard.refused(&rules, &rule_by_itself(&orchard, "ready"));
    assert!(why.contains("always your own tap"), "{why}");

    let task = drafts(&orchard, &project, "Alarms");
    let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    // Its workflow asks for a review, and nothing merges by itself before that ended.
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    orchard.tap(&format!("{at}/look"), &json!({}));
    sleep(Duration::from_millis(1500));
    assert_eq!((desk.read("readys"), desk.merges()), (String::new(), 0));
    for action in ["ready", "merge"] {
        assert_eq!(orchard.action_row(&task, action)["task"], "Ask me");
    }
    let now = orchard.get(&at);
    let mut rules = now["rules"].as_array().unwrap().iter();
    let old = rules.find(|one| one["action"] == "ready").unwrap();
    assert_eq!(old["who"], "by_itself", "it stays in sight: {old:#}");
    assert!(
        text(&old["rests"]).contains("Only you can do this now"),
        "{old:#}"
    );

    let mut can = now["can"].as_array().unwrap().iter();
    let ready = can.find(|one| one["name"] == "ready").unwrap();
    assert_eq!(ready["onlyYou"], true, "{ready:#}");
    let names = &now["afterDraft"]["byItself"];
    assert_eq!(
        names.as_array().unwrap().len(),
        1,
        "only the merge: {names:#}"
    );
    let mut yes = json!({ "action": "ready", "input": [], "version": now["version"],
        "reading": now["reading"], "shown": ready["shown"], "byItself": [] });
    let act = format!("{at}/act");
    assert_eq!(
        orchard.refused(&act, &yes).0,
        409,
        "nobody read what acts then"
    );
    assert_eq!(desk.read("readys"), "");
    yes["byItself"] = names.clone();
    assert_eq!(orchard.tap(&act, &yes)["state"], "did");
    orchard.tap(&format!("{at}/look"), &json!({}));
    until("the choice acts", || desk.merges() == 1);
    assert_eq!(desk.read("readys").lines().count(), 1);
}

#[test]
fn an_approval_without_it_opens_nothing_and_an_old_page_gives_nothing() {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = orchard.add_task(&project, "Alarms");
    assert_eq!(orchard.task(&task)["drafts"], Value::Null);
    hands_in(&orchard, &task);
    stays_so(&orchard, &desk, &task);
    nothing_left(&desk);
    assert_eq!(orchard.task(&task)["wish"], Value::Null);

    // Something is different than on screen, so the design is not approved either.
    let next = orchard.draft_task(&project, "Bells", SMALL_CHANGE, DESIGN);
    let late = yes(&orchard, &next);
    desk.set("public", true);
    let (status, why) = orchard.refused(&approve(&next), &late);
    assert_eq!(status, 409, "{why}");
    assert_eq!(orchard.task(&next)["design"]["publication"], Value::Null);
    let says = orchard.get(&may_draft(&next))["says"].clone();
    assert!(text(&says).contains("Everybody can read it"), "{says}");
    let late = yes(&orchard, &next);

    // Without a place no pull request comes of it, and nobody is asked.
    let at = orchard.get("/api/projects")[0]["upstream"].clone();
    let was = json!({ "host": at["host"], "repository": at["repository"], "branch": at["branch"] });
    orchard.tap(
        &format!("/api/projects/{project}/upstream"),
        &json!({ "was": was }),
    );
    assert_eq!(orchard.get(&may_draft(&next)), json!({}));
    let (status, why) = orchard.refused(&approve(&next), &late);
    assert_eq!(status, 409, "{why}");
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ends {
    /// Nobody approved the newer version yet.
    Design,
    Pause,
    AskFirst,
}

fn end(orchard: &Orchard, (project, task): (&str, &str), how: Ends) {
    match how {
        Ends::Design => {
            let new = json!({ "text": format!("{DESIGN}\nMore.\n"), "after": 1 });
            orchard.tap(&format!("/api/tasks/{task}/design"), &new);
        }
        Ends::Pause => {
            pause(orchard, project);
            go_on(orchard, project);
        }
        Ends::AskFirst => {
            let number = orchard.task(task)["drafts"]["number"].clone();
            let path = format!("/api/tasks/{task}/end-drafts");
            assert_eq!(orchard.refused(&path, &json!({ "number": 99 })).0, 409);
            let end = with_id(&json!({ "number": number }));
            orchard.tap(&path, &end);
            orchard.tap(&path, &end);
        }
    }
}

/// The owner ends it, before the draft is there or while a repair is still to come.
fn ends(how: Ends, after_the_first: bool) {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = drafts(&orchard, &project, "Alarms");
    let first = after_the_first.then(|| has(&desk, &orchard, &task, &hands_in(&orchard, &task)));
    end(&orchard, (&project, &task), how);
    assert_eq!(orchard.task(&task)["drafts"], Value::Null, "{how:?}");
    match &first {
        Some(first) => {
            again(&orchard, &task, "Quieter.");
            keeps(&desk, &orchard, &task, first);
        }
        None => {
            hands_in(&orchard, &task);
            stays_so(&orchard, &desk, &task);
            nothing_left(&desk);
        }
    }
    // Not after a restart either.
    orchard.stop();
    let orchard = Orchard::start(&desk.place);
    match &first {
        Some(first) => keeps(&desk, &orchard, &task, first),
        None => stays_so(&orchard, &desk, &task),
    }
}

#[test]
fn a_newer_design_a_pause_and_a_word_of_the_owner_end_it() {
    for how in [Ends::Design, Ends::Pause, Ends::AskFirst] {
        std::thread::scope(|all| {
            for after_the_first in [false, true] {
                all.spawn(move || ends(how, after_the_first));
            }
        });
    }
}

/// The owner decides while Orchard sends the draft. Until it asks for the pull request that still counts.
#[test]
fn what_the_owner_decides_on_the_way_stops_it() {
    // All at once are more programs than a busy computer starts in time.
    for point in [
        "create chosen",
        "create held",
        "create pushes",
        "create opens",
    ] {
        std::thread::scope(|all| {
            for how in [
                Some(Ends::Design),
                Some(Ends::AskFirst),
                Some(Ends::Pause),
                None,
            ] {
                all.spawn(move || on_the_way(point, how));
            }
        });
    }
}

/// `None` is a no.
fn on_the_way(point: &str, how: Option<Ends>) {
    let began = point != "create chosen";
    if how.is_none() && !began {
        return;
    }
    let (desk, orchard, project, hold) = held(point);
    let task = drafts(&orchard, &project, "Alarms");
    hold.on();
    hands_in(&orchard, &task);
    hold.until_there();
    let about = format!("{point}, {how:?}");
    match how {
        Some(how) => end(&orchard, (&project, &task), how),
        None => {
            let id = orchard.task(&task)["pullRequest"]["wish"].clone();
            orchard.tap(&wish_tap(&task, "decline"), &json!({ "wish": id }));
        }
    }
    hold.go_on();
    if began {
        let half = ended(&orchard, &task, 1);
        assert_eq!(half["state"], "half", "{about}: {half}");
        assert_eq!(half["beforeYes"], true, "{about}");
    }
    stays_so(&orchard, &desk, &task);
    assert_eq!(orchard.task(&task)["drafts"], Value::Null, "{about}");
    // What comes next waits for the owner too, and they still can send it once they accepted it.
    works(&desk, "", None);
    if how != Some(Ends::Design) {
        again(&orchard, &task, "Quieter.");
        stays_so(&orchard, &desk, &task);
        orchard.accept(&task, "Implement", true);
        orchard.accept_all(&task);
        let path = pull_request(&task);
        orchard.tap(&path, &send_all(&orchard.get(&path)));
        let sent = desk.is_there_once(&orchard, &task);
        assert_eq!(sent["beforeYes"], false, "{about}");
        assert_eq!(sent["draft"], false, "{about}");
    }
}

/// The next result is there while the first one is still on its way. It goes on top, and nothing twice.
#[test]
fn a_repair_that_is_faster_than_the_first_draft_goes_on_top_of_it() {
    let (desk, orchard, project, hold) = held("create opens");
    let task = drafts(&orchard, &project, "Alarms");
    hold.on();
    hands_in(&orchard, &task);
    hold.until_there();
    let next = again(&orchard, &task, "Quieter.");
    hold.go_on();
    has(&desk, &orchard, &task, &next);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(desk.read("opened"), "7\n");
}

/// Orchard dies there, and the next one finds what is there.
fn stops(point: &str, at_the_repair: bool) {
    let (desk, orchard, project) = begun(|place| {
        // Even a second push of the same commit leaves the branch looking right.
        place.before_git(&format!(
            r#"if [ "$1" = push ]; then echo push >> '{}'; fi"#,
            place.path("pushes").display()
        ));
        Orchard::start(place)
    });
    let task = drafts(&orchard, &project, "Alarms");
    if at_the_repair {
        has(&desk, &orchard, &task, &hands_in(&orchard, &task));
        send_back(&orchard, &task, "Quieter.");
    }
    orchard.stop();
    let orchard = Orchard::start_and_die_at(&desk.place, Some(point));
    match at_the_repair {
        true => orchard.resume(&task, "Implement"),
        false => orchard.start_phase(&task, "Implement"),
    };
    orchard.died();
    // The time in which something can still arrive there is over.
    desk.set("waited", true);
    let waited = desk.github.join("waited");
    let waited = ("ORCHARD_WAITED", waited.to_str().unwrap());
    let orchard = Orchard::start_as(&desk.place, Some(waited));
    has(&desk, &orchard, &task, &result(&orchard, &task));
    assert_eq!(desk.read("opened"), "7\n", "{point}: opened once");
    let pushes = fs::read_to_string(desk.place.path("pushes")).unwrap();
    assert_eq!(
        pushes.lines().count(),
        if at_the_repair { 2 } else { 1 },
        "{point}: one push per result"
    );
    assert_eq!(desk.by_gh(), 0, "{point}");
}

#[test]
fn a_stop_at_any_point_opens_one_and_sends_each_result_once() {
    // The queue runs five copies together. Seven Hosts per copy can starve the first
    // send before it reaches the stop. Run one first send and one repair at a time.
    std::thread::scope(|all| {
        all.spawn(|| {
            for point in [
                "create ready",
                "create recorded",
                "kind asked",
                "sending ended",
            ] {
                stops(point, false);
            }
        });
        for point in ["create ready", "create recorded", "sending ended"] {
            stops(point, true);
        }
    });
}

type Change = fn(&Desk, &Orchard, &str);

/// What the owner did not say yes to opens nothing. The task says why, and their own tap still sends it.
fn waits_after(steps: &str, change: Change, why: &str) {
    let (desk, orchard, project) = begun(Orchard::start);
    works(&desk, steps, None);
    let task = drafts(&orchard, &project, "Alarms");
    change(&desk, &orchard, &project);
    hands_in(&orchard, &task);
    waits(&orchard, &task, why);
    stays_so(&orchard, &desk, &task);
    nothing_left(&desk);
    let inbox = orchard.get("/api/inbox");
    let mut items = inbox["items"].as_array().unwrap().iter();
    assert!(!items.any(|one| one["kind"] == "wish"), "{inbox}");
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    assert_eq!(orchard.task(&task)["wish"]["state"], "asks");
    orchard.get(&pull_request(&task));
    nothing_left(&desk);
}

#[test]
fn what_the_owner_did_not_say_yes_to_opens_nothing() {
    let ci = "run mkdir -p .github/workflows\nappend .github/workflows/ci.yml on: push\n";
    let all: [(&str, Change, &str); 5] = [
        (ci, |_, _, _| {}, ".github/workflows/ci.yml"),
        (
            "",
            |desk, _, _| desk.set("public", true),
            "More people can read",
        ),
        (
            "",
            |desk, _, _| signs_in(desk, "kim", 34),
            "The account kim would open it",
        ),
        (
            "",
            |desk, _, _| drop(desk.place.git(&["config", "user.name", "Lee"])),
            "Its author would be Lee",
        ),
        (
            "",
            |_, orchard, _| differs(orchard, json!({"create": {"title": "Open it"}}), json!({})),
            "has changed since you allowed this",
        ),
    ];
    std::thread::scope(|scope| {
        for (steps, change, why) in all {
            scope.spawn(move || waits_after(steps, change, why));
        }
    });
}

/// Somebody did something with it at GitHub. A repair does not go there, and nothing takes its place.
#[test]
fn nothing_goes_onto_one_that_somebody_took_over() {
    type Change = fn(&mut Value);
    let all: [(&str, Change); 4] = [
        ("closed", |one| one["state"] = "closed".into()),
        ("merged", |one| {
            one["state"] = "closed".into();
            one["merged_at"] = "2026-01-01T00:00:00Z".into();
        }),
        ("no draft any more", |one| one["draft"] = false.into()),
        ("other commits", |one| {
            one["head"]["sha"] = "1".repeat(40).into()
        }),
    ];
    std::thread::scope(|scope| {
        for (what, change) in all {
            scope.spawn(move || {
                let (desk, orchard, project) = begun(Orchard::start);
                let task = drafts(&orchard, &project, "Alarms");
                let first = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
                at_github(&desk, change);
                again(&orchard, &task, "Quieter.");
                keeps(&desk, &orchard, &task, &first);
                orchard.stop();
                let orchard = Orchard::start(&desk.place);
                keeps(&desk, &orchard, &task, &first);
                assert_eq!(desk.branches(), 1, "{what}");
            });
        }
    });
}

/// Nobody hears whether it arrived. Orchard looks there, and asks for no second one.
#[test]
fn an_answer_that_gets_lost_is_looked_up() {
    let (desk, orchard, project) = begun(Orchard::start);
    desk.set("kind-dies", true);
    let task = drafts(&orchard, &project, "Alarms");
    let result = hands_in(&orchard, &task);
    has(&desk, &orchard, &task, &result);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(desk.read("opened"), "7\n");
}

/// The owner accepts the first phase, and the draft is there or on its way. A later phase that hands in
/// nothing new changes nothing about it.
#[test]
fn accepting_while_it_leaves_sends_nothing_else() {
    let (desk, orchard, project, hold) = held("create opens");
    let task = drafts(&orchard, &project, "Alarms");
    hold.on();
    hands_in(&orchard, &task);
    hold.until_there();
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    let now = orchard.task(&task);
    assert_eq!(now["pullRequest"]["beforeYes"], false, "{now:#}");
    let path = pull_request(&task);
    assert_eq!(orchard.try_get(&path).unwrap().0, 422, "it is being sent");
    hold.go_on();
    until("it is open", || {
        orchard.task(&task)["pullRequest"]["state"] == "opened"
    });
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["resultId"], json!(accepted(&orchard.task(&task))));
    assert_eq!(desk.asked("create").len(), 1);
}

/// Between Orchard's look at the draft and the push there are more looks, which can take minutes.
#[test]
fn no_repair_goes_onto_one_that_became_ready_before_the_push() {
    let (desk, orchard, project, hold) = held("create pushes");
    let task = drafts(&orchard, &project, "Alarms");
    let first = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    send_back(&orchard, &task, "Quieter.");
    hold.on();
    orchard.resume(&task, "Implement");
    result(&orchard, &task);
    hold.until_there();
    at_github(&desk, |one| one["draft"] = false.into());
    hold.go_on();
    until("the task says why", || {
        let now = orchard.task(&task).to_string();
        now.contains("is no draft any more, and nobody accepted this commit yet")
    });
    assert_eq!(desk.head(text(&first["branch"])), first["commit"]);
}

/// A no holds for its own change, so the owner can still let Orchard open the others with another version of
/// the design.
#[test]
fn a_no_to_one_change_leaves_the_yes_to_drafts_of_the_others() {
    let (desk, orchard, project) = begun(Orchard::start);
    let id = orchard.draft_task(&project, "Quiet hours", SMALL_CHANGE, TWO_CHANGES);
    let mut body = with_id(&approval(&orchard.task(&id)));
    body["changes"] = read_changes(&orchard.task(&id));
    orchard.tap(&approve(&id), &body);
    hands_in(&orchard, &id);
    let says_no = |change: i64| {
        // The one who built it asked for it.
        let step = format!(
            "SELECT id FROM phases WHERE task='{id}' AND line='{id}-{change}' AND name='Implement'"
        );
        let step = desk.place.rows(&step).remove(0);
        desk.place.rows(&format!(
            "INSERT OR IGNORE INTO workers(space,phase,generation,state,automatic,own_logins,stopped)
            VALUES ('home','{step}',1,'fenced',0,0,1) RETURNING phase"
        ));
        desk.place.rows(&format!(
            "INSERT INTO create_wishes(space,id,task,line,phase,generation,by,input,why,how,state,turn,at,
                ended_by,ended_at)
            SELECT p.space,'no-{change}',p.task,'{id}-{change}',p.id,1,'agent','{{}}','','','declined',1,1,
                'drew',1 FROM phases p WHERE p.id='{step}' RETURNING id"
        ));
    };
    let writes = |design: &str| {
        let number = orchard.task(&id)["design"]["latest"]["number"].clone();
        let new = json!({ "text": design, "after": number });
        orchard.tap(&format!("/api/tasks/{id}/design"), &new);
    };
    says_no(1);
    writes(&TWO_CHANGES.replace("nothing rings", "no bell rings"));
    let may = orchard.get(&may_draft(&id));
    assert!(may["says"].is_string(), "{may:#}");
    says_no(2);
    let why = orchard.get(&may_draft(&id))["why"].clone();
    assert!(text(&why).starts_with("You said no to"), "{why}");
    writes(&format!(
        "{TWO_CHANGES}\n```change\nname: mail\ntitle: Quiet hours in the mail\nstands on: nothing\n```\n"
    ));
    let may = orchard.get(&may_draft(&id));
    assert!(may["says"].is_string(), "one more is new: {may:#}");
}

/// The owner's yes is given and still at work when they add the pull request to another task too. Nothing names
/// later what the rule of that task does, so this link does.
#[test]
fn a_link_while_the_draft_ends_names_what_acts() {
    let (desk, orchard, project, hold) = held("an artifact type did it");
    let task = drafts(&orchard, &project, "Alarms");
    let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    let other = orchard.add_task(&project, "Beside it");
    let mut rule = rule_by_itself(&orchard, "merge");
    rule["taskId"] = other.clone().into();
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    let would = || {
        let would = format!("/api/artifacts/would?task={other}&kind={KIND}&theirs=node-7");
        orchard.get(&would)["byItself"].clone()
    };
    assert_eq!(would(), json!([]), "the yes is still to come");

    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    let now = orchard.tap(&format!("{at}/look"), &json!({}));
    let mut can = now["can"].as_array().unwrap().iter();
    let ready = can.find(|one| one["name"] == "ready").unwrap();
    let yes = json!({ "action": "ready", "input": [], "version": now["version"],
        "reading": now["reading"], "shown": ready["shown"], "byItself": [] });
    let link = |names: &Value| {
        let new = json!({ "kindId": KIND, "theirs": "node-7", "taskId": other, "role": "Mine too",
            "wants": [], "byItself": names, "endsYes": true });
        orchard.try_tap("/api/artifacts", &with_id(&new)).unwrap()
    };
    hold.on();
    std::thread::scope(|scope| {
        let ends = scope.spawn(|| orchard.tap(&format!("{at}/act"), &yes));
        hold.until_there();
        let names = would();
        assert_eq!(names[0]["action"], "merge", "{names}");
        let path = format!("/api/artifacts/would?task={other}&kind={KIND}&theirs=node-7");
        assert_eq!(orchard.get(&path)["endsYes"], true);
        assert_eq!(link(&json!([])).0, 409, "the owner did not read that");
        // It is saved at once, and answered when nobody is at the artifact any more.
        let links = scope.spawn(move || link(&names));
        until("it is linked", || {
            let all = orchard.get(&at)["links"].clone();
            let mut all = all.as_array().unwrap().iter();
            all.any(|one| one["taskId"] == *other && one["confirmed"] == true)
        });
        assert_eq!(desk.merges(), 0);
        hold.go_on();
        assert_eq!(links.join().unwrap().0, 200);
        assert_eq!(ends.join().unwrap()["state"], "did");
    });
    let page = orchard.get(&at);
    assert_eq!(desk.merges(), 0);
    assert_eq!(
        page["afterDraft"]["byItself"][0]["action"], "merge",
        "{page}"
    );
    orchard.tap(
        &format!("{at}/after-draft"),
        &json!({
            "version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]
        }),
    );
    until("the rule that they read acts", || desk.merges() == 1);
}

fn only_accept(orchard: &Orchard, task: &str) {
    let now = orchard.until(task, "Implement", checks_ended);
    let (path, body) = decide(&now, "Implement", "only_accept");
    orchard.tap(&path, &body);
}

#[test]
fn only_accept_after_drafts_end_leaves_the_repair_to_send() {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = drafts(&orchard, &project, "Alarms");
    let first = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    end(&orchard, (&project, &task), Ends::AskFirst);
    let repair = again(&orchard, &task, "Quieter.");
    assert_ne!(repair["commit"], first["work"]);
    only_accept(&orchard, &task);
    let now = orchard.accept_all(&task);
    let sent = &now["pullRequest"];
    assert_eq!(sent["commit"], first["commit"]);
    assert_eq!(sent["holdsAccepted"], false);
    let inbox = orchard.get("/api/inbox");
    assert!(
        inbox["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|one| one["taskId"] == task && one["kind"] == "to_open"),
        "{inbox}"
    );
    assert_eq!(orchard.get(&pull_request(&task))["sends"]["onto"], 7);
    assert_eq!(sent["beforeYes"], false);
}

fn only_accept_at(point: &str) {
    let (desk, orchard, project, hold) = held(point);
    let task = drafts(&orchard, &project, "Alarms");
    hold.on();
    hands_in(&orchard, &task);
    hold.until_there();
    only_accept(&orchard, &task);
    hold.go_on();
    if point != "create chosen" {
        assert_eq!(ended(&orchard, &task, 1)["state"], "half", "{point}");
    }
    stays_so(&orchard, &desk, &task);
    if point != "create opens" {
        nothing_left(&desk);
    }
    assert!(orchard.task(&task)["drafts"].is_null(), "{point}");
}

#[test]
fn only_accept_stops_a_draft_before_recording_it() {
    only_accept_at("create chosen");
}

#[test]
fn only_accept_stops_a_recorded_draft_before_pushing() {
    only_accept_at("create pushes");
}

#[test]
fn only_accept_stops_a_pushed_draft_before_opening() {
    only_accept_at("create opens");
}

#[test]
fn only_accept_ends_a_draft_right_given_during_a_pause() {
    let (desk, orchard, project) = begun(Orchard::start);
    pause(&orchard, &project);
    let task = drafts(&orchard, &project, "Alarms");
    let now = orchard.until(&task, "Implement", |phase| phase["baseCommit"].is_string());
    let (path, mut body) = start(&now, "Implement");
    body["pause"] = orchard.get(&format!("/api/projects/{project}/pause"))["newest"].clone();
    body["pace"] = now["pace"].clone();
    orchard.tap(&path, &body);
    result(&orchard, &task);
    let page = format!("/api/projects/{project}/pause");
    let preview = orchard.get(&page);
    assert_eq!(preview["actions"][0]["taskId"], task, "{preview}");
    assert!(text(&preview["actions"][0]["says"]).contains("open a draft pull request"));
    only_accept(&orchard, &task);
    assert!(orchard.get(&page)["actions"].is_null());
    go_on(&orchard, &project);
    stays_so(&orchard, &desk, &task);
    nothing_left(&desk);
    assert!(orchard.task(&task)["drafts"].is_null());
}

#[test]
fn a_draft_after_a_design_retries_from_where_building_began() {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = orchard.draft_task(&project, "Alarms", BUILD_A_CHANGE, "Quiet at night.");
    let (path, body) = accepting(&orchard.task(&task));
    orchard.tap(&path, &body);
    let mine = json!({ "after": 1, "text": DESIGN, "isDesign": true, "accepted": 1 });
    orchard.tap(&format!("/api/tasks/{task}/design"), &mine);
    let mut body = yes(&orchard, &task);
    body["withoutReview"] = true.into();
    orchard.tap(&approve(&task), &body);
    orchard.stop();
    let orchard = Orchard::start_and_die_at(&desk.place, Some("create recorded"));
    orchard.start_phase(&task, "Implement");
    orchard.died();
    desk.set("waited", true);
    let waited = desk.github.join("waited");
    let orchard = Orchard::start_as(
        &desk.place,
        Some(("ORCHARD_WAITED", waited.to_str().unwrap())),
    );
    has(&desk, &orchard, &task, &result(&orchard, &task));
    assert_eq!(desk.read("opened"), "7\n");
}

/// The draft of a change goes on top of the one below, so it waits until that one is there. The owner opens
/// that one, and nobody has to say anything about the other. Once it is closed, nothing brings its work along.
#[test]
fn the_draft_of_a_change_comes_after_the_one_that_it_stands_on() {
    let (desk, orchard, project) = begun(Orchard::start);
    desk.set("kind-counts", true);
    desk.set("kind-refuses", true);
    let id = orchard.draft_task(&project, "Quiet hours", SMALL_CHANGE, TWO_CHANGES);
    let mut body = yes(&orchard, &id);
    body["changes"] = read_changes(&orchard.task(&id));
    orchard.tap(&approve(&id), &body);
    let page = |orchard: &Orchard, change: usize| of(&orchard.task(&id), change);
    let change = |orchard: &Orchard, change: usize| orchard.task(&id)["changes"][change].clone();
    let has = |orchard: &Orchard, at: usize, name: &str| {
        until("it has a result and its checks ended", || {
            let now = page(orchard, at);
            let now = phase(&now, name);
            let ended = |one: &Value| one["state"] == "pass" || one["state"] == "fail";
            now["status"] == "result" && now["checks"].as_array().unwrap().iter().all(ended)
        });
        page(orchard, at)
    };
    let works = |orchard: &Orchard, at: usize, name: &str| {
        let (path, body) = start(&page(orchard, at), name);
        orchard.tap(&path, &body);
        has(orchard, at, name)
    };

    // GitHub does not take the first one.
    for name in ["Implement", "Verify", "Review"] {
        let now = works(&orchard, 0, name);
        if name == "Implement" {
            until("it was refused", || {
                change(&orchard, 0)["pullRequest"]["state"] == "half"
            });
        }
        let (path, mut body) = decide(&now, name, "accept");
        body["despiteChecks"] = true.into();
        orchard.tap(&path, &body);
    }
    let first = change(&orchard, 0)["pullRequest"].clone();
    let implement = works(&orchard, 1, "Implement");
    sleep(Duration::from_millis(1500));
    assert_eq!(desk.branches(), 1, "the second one waits");
    let waits = change(&orchard, 1);
    assert!(waits["pullRequest"].is_null(), "{waits:#}");
    assert!(
        waits["wish"].is_null(),
        "there is nothing to decide: {waits:#}"
    );

    desk.set("kind-refuses", false);
    let finish =
        json!({ "shown": change(&orchard, 0)["pullRequest"]["shown"], "requestId": new_id() });
    orchard.tap(&format!("{}/finish", pull_request(&id)), &finish);
    until("both are open", || {
        (0..2).all(|at| change(&orchard, at)["pullRequest"]["state"] == "opened")
    });
    let [low, high] = [0, 1].map(|at| change(&orchard, at)["pullRequest"].clone());
    assert_eq!((&low["number"], &high["number"]), (&json!(7), &json!(8)));
    assert_eq!(high["beforeYes"], true, "{high:#}");
    assert_eq!(
        high["work"],
        phase(&implement, "Implement")["result"]["commit"]
    );
    let parent = |sent: &Value| {
        let of = format!("{}^", text(&sent["commit"]));
        git(&desk.there, &["rev-parse", &of]).trim().to_owned()
    };
    assert_eq!(parent(&high), text(&low["commit"]));
    assert_eq!(first["branch"], low["branch"]);
    let asked = desk.asked("create");
    let says = text(&asked.last().unwrap()["input"]["text"]);
    assert!(
        says.starts_with("It stands on #7. Merge that one first."),
        "{says}"
    );

    // The base branch goes on. That one can only come in once the first change is part of it.
    let mine = desk.place.path("mine");
    let (from, to) = (desk.there.to_str().unwrap(), mine.to_str().unwrap());
    desk.place.git(&["clone", "--quiet", from, to]);
    fs::write(mine.join("other.txt"), "Of others").unwrap();
    git(&mine, &["add", "other.txt"]);
    git(&mine, &["commit", "--quiet", "-m", "Of others"]);
    git(&mine, &["push", "--quiet", "origin", "HEAD:main"]);
    let main = git(&mine, &["rev-parse", "HEAD"]).trim().to_owned();
    let now = page(&orchard, 1);
    let (path, mut back) = decide(&now, "Implement", "send_back");
    back["note"] = "Quieter.".into();
    orchard.tap(&path, &back);
    let (path, mut body) = resume(&page(&orchard, 1), "Implement");
    body["newerBase"] = main.into();
    let (code, why) = orchard.refused(&path, &body);
    assert_eq!(code, 422, "{why}");
    assert!(why.contains("which is not merged yet"), "{why}");
    until("the newer base is known", || {
        phase(&page(&orchard, 0), "Implement")["baseMoved"] == true
    });
    let now = page(&orchard, 1);
    let begins = phase(&now, "Implement");
    assert_ne!(begins["baseMoved"], true, "it is not on that branch");
    assert!(begins["newerBase"].is_null(), "{begins:#}");
    orchard.stop();

    // Somebody closes the first one.
    let all: Value = serde_json::from_str(&desk.read("all")).unwrap();
    let mut all = all.as_array().unwrap().clone();
    all[0]["state"] = "closed".into();
    fs::write(desk.github.join("all"), json!(all).to_string()).unwrap();
    for one in &all {
        let file = desk.github.join(one["number"].to_string());
        fs::write(file, json!([one]).to_string()).unwrap();
    }
    let orchard = Orchard::start(&desk.place);
    until("it is seen", || {
        change(&orchard, 0)["pullRequest"]["stands"] == "closed"
    });
    let (path, body) = resume(&page(&orchard, 1), "Implement");
    orchard.tap(&path, &body);
    has(&orchard, 1, "Implement");
    until("the task says why", || {
        !change(&orchard, 1)["wish"]["problem"].is_null()
    });
    let wish = change(&orchard, 1)["wish"].clone();
    assert!(
        text(&wish["problem"]).contains("pull request #7 of that one was closed"),
        "{wish:#}"
    );
    assert_eq!(desk.head(text(&high["branch"])), high["commit"]);
}

fn keeps_for_a_person(orchard: &Orchard, project: &str, action: &str) -> Value {
    let here = format!("/api/projects/{project}/needs-person");
    let all = orchard.tap(&here, &json!({ "action": action }));
    let mut all = all.as_array().unwrap().iter();
    let one = all.find(|one| one["action"] == action).unwrap();
    one["here"]["number"].clone()
}

fn needs_no_person(orchard: &Orchard, project: &str, number: &Value) {
    let end = format!("/api/projects/{project}/needs-person/end");
    orchard.tap(&end, &json!({ "number": number, "shown": [], "lets": [] }));
}

#[test]
fn the_yes_after_a_draft_promises_nothing_that_needs_a_person() {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = drafts(&orchard, &project, "Alarms");
    merges_by_itself(&orchard, &project);
    let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    // Its workflow asks for a review, and nothing merges by itself before that ended.
    orchard.accept(&task, "Implement", true);
    orchard.accept_all(&task);
    let id = text(&sent["artifactId"]).to_owned();
    let names = || orchard.get(&format!("/api/artifacts/{id}"))["afterDraft"]["byItself"].clone();
    assert_eq!(names()[0]["asks"], Value::Null, "{:#}", names());
    // The right of the whole project names it in its sentence too.
    let promised = || {
        let may = orchard.get(&format!("/api/projects/{project}/may-create"));
        let all = may["choices"].as_array().unwrap().iter();
        all.filter(|one| text(&one["says"]).contains("“Merge"))
            .count()
    };
    assert!(promised() > 0);
    let number = keeps_for_a_person(&orchard, &project, "merge");
    assert_eq!(promised(), 0, "a person has to do it");
    let read = names();
    assert_eq!(read[0]["asks"], true, "{read:#}");

    at_github(&desk, |one| one["draft"] = false.into());
    let now = orchard.tap(&format!("/api/artifacts/{id}/look"), &json!({}));
    assert_eq!(now["afterDraft"]["still"], false, "{now:#}");
    needs_no_person(&orchard, &project, &number);
    let yes = |names: &Value| json!({ "version": now["version"], "again": 0, "byItself": names });
    let path = format!("/api/artifacts/{id}/after-draft");
    assert_eq!(orchard.refused(&path, &yes(&read)).0, 409);
    assert_eq!(desk.merges(), 0);
    orchard.tap(&path, &yes(&names()));
    until("the choice acts", || desk.merges() == 1);
}

/// A setting can end between the look and the question, or after the question is saved.
#[test]
fn lifting_a_personal_setting_ends_the_yes_even_before_the_question_is_saved() {
    for (say_yes, before_question) in [(false, false), (true, false), (true, true)] {
        let (desk, orchard, project, hold) = held("looked for a rule");
        let task = drafts(&orchard, &project, "Alarms");
        let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
        orchard.accept(&task, "Implement", true);
        orchard.accept_all(&task);
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        let look = || orchard.tap(&format!("{at}/look"), &json!({}));
        let number = keeps_for_a_person(&orchard, &project, "merge");
        merges_by_itself(&orchard, &project);
        at_github(&desk, |one| one["draft"] = false.into());
        let now = look();
        assert_eq!(now["afterDraft"]["byItself"][0]["action"], "merge");
        assert_eq!(now["rules"][0]["kept"]["action"], "merge");
        if before_question {
            hold.on();
        }
        if say_yes {
            orchard.tap(
                &format!("{at}/after-draft"),
                &json!({
                    "version":now["version"],"again":0,"byItself":now["afterDraft"]["byItself"]
                }),
            );
            if before_question {
                hold.until_there();
            } else {
                until("asks the owner", || {
                    orchard.get(&at)["actions"][0]["state"] == "asks"
                });
            }
        }
        assert_eq!(desk.merges(), 0);
        needs_no_person(&orchard, &project, &number);
        if before_question {
            hold.go_on();
        }
        let after = look();
        assert_eq!(after["afterDraft"]["still"], false, "{after}");
        assert_eq!(desk.merges(), 0);
        orchard.stop();
    }
}

#[test]
fn the_draft_card_names_what_an_open_rule_may_need() {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = drafts(&orchard, &project, "Alarms");
    let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    let mut rule = rule_by_itself(&orchard, "comment");
    rule["who"] = "worker".into();
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    keeps_for_a_person(&orchard, &project, "merge");
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    let now = orchard.tap(&format!("{at}/look"), &json!({}));
    let shown = &now["afterDraft"]["byItself"][0];
    assert_eq!(shown["action"], "comment", "{shown}");
    assert!(shown["asks"].is_null(), "{shown}");
    assert_eq!(shown["asksToMerge"], true, "{shown}");
}

#[test]
fn a_draft_waits_for_the_agreed_kind() {
    let (desk, orchard, project) = begun(Orchard::start);
    let task = drafts(&orchard, &project, "Alarms");
    merges_by_itself(&orchard, &project);
    let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    at_github(&desk, |one| one["draft"] = false.into());
    let now = orchard.tap(&format!("{at}/look"), &json!({}));
    assert_eq!(now["afterDraft"]["still"], false);
    let file = desk
        .place
        .data()
        .join("artifact-types/pull/artifact-type.json");
    let before = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("{before}\n")).unwrap();
    assert!(kind(&orchard, KIND)["agreedAt"].is_null());
    let here = orchard.get(&at);
    assert!(here["afterDraft"].is_null(), "{}", here["afterDraft"]);
    let yes = json!({"version":now["version"],"again":0,"byItself":[]});
    let (_, why) = orchard.refused(&format!("{at}/after-draft"), &yes);
    assert!(why.contains("files"), "{why}");
}
/// Each rule goes through both settings, with and without a yes, at each state of the files.
#[test]
fn the_draft_card_and_the_saved_terms_agree_for_each_input() {
    for personal in [true, false] {
        let (desk, orchard, project) = begun(Orchard::start);
        let file = desk
            .place
            .data()
            .join("artifact-types/pull/artifact-type.json");
        let mut files: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        for (name, field) in [("fixed", "text"), ("amount", "number")] {
            let mut action = files["actions"][2].clone();
            action["name"] = name.into();
            action["title"] = name.into();
            action["input"][0]["type"] = field.into();
            files["actions"].as_array_mut().unwrap().push(action);
        }
        fs::write(&file, files.to_string()).unwrap();
        agree(&orchard);
        let task = drafts(&orchard, &project, "Alarms");
        let sent = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        let rules = format!("/api/projects/{project}/rules");
        let choices = [
            ("fixed", json!([{"name":"text", "is":"Yes"}])),
            ("amount", json!([{"name":"text", "atMost":10}])),
            ("comment", json!([])),
        ];
        let save = |previous: Option<&Value>| {
            for (name, limits) in &choices {
                let mut rule = rule_by_itself(&orchard, name);
                rule["who"] = "worker".into();
                rule["input"] = limits.clone();
                if let Some(previous) = previous {
                    rule["number"] = named(&previous["rules"], name, None)["number"].clone();
                }
                orchard.tap(&rules, &rule);
            }
        };
        save(None);
        if personal {
            keeps_for_a_person(&orchard, &project, "merge");
        }
        at_github(&desk, |one| one["draft"] = false.into());
        let look = || orchard.tap(&format!("{at}/look"), &json!({}));
        let yes = |page: &Value| {
            json!({
                "version":page["version"], "again":0, "byItself":page["afterDraft"]["byItself"]
            })
        };
        let path = format!("{at}/after-draft");
        for approved in [false, true] {
            let before = look();
            let shown = &before["afterDraft"]["byItself"];
            assert_eq!(shown.as_array().unwrap().len(), 3);
            for (name, _) in &choices {
                let one = named(shown, name, Some(&task));
                let asks = personal && *name == "comment";
                assert!(one["asks"].is_null(), "{one}");
                assert_eq!(one["asksToMerge"] == true, asks, "{one}");
            }
            let read = yes(&before);
            if approved {
                orchard.tap(&path, &read);
                assert_eq!(
                    desk.place
                        .rows("SELECT names->'actions' FROM draft_yeses WHERE ended IS NULL"),
                    [r#"["merge","outside"]"#]
                );
            }
            let page = orchard.get(&at);
            let project_rules = orchard.get(&rules);
            for (name, _) in &choices {
                for (all, id) in [(&page, Some(task.as_str())), (&project_rules, None)] {
                    let line = named(&all["rules"], name, id);
                    assert!(line["kept"].is_null(), "{line}");
                    assert_eq!(
                        text(&line["says"]).contains("asks you before a merge"),
                        personal && *name == "comment",
                        "{line}"
                    );
                }
                let line = named(&page["rules"], name, Some(&task));
                assert_eq!(line["rests"].is_null(), approved, "{line}");
            }
            if approved {
                links_after_yes(&orchard, &project, &at);
            }
            files["description"] = format!("New files {approved}.").into();
            fs::write(&file, files.to_string()).unwrap();
            assert!(kind(&orchard, KIND)["agreedAt"].is_null());
            for agreed in [false, true] {
                let page = if agreed {
                    agree(&orchard);
                    look()
                } else {
                    orchard.get(&at)
                };
                assert!(page["afterDraft"].is_null(), "{}", page["afterDraft"]);
                orchard.refused(&path, &read);
                let project_rules = orchard.get(&rules);
                for (name, _) in &choices {
                    let line = named(&page["rules"], name, Some(&task));
                    assert!(
                        text(&line["rests"]).contains(if agreed {
                            "Save it again"
                        } else {
                            "files"
                        }),
                        "{line}"
                    );
                    let rule = named(&project_rules["rules"], name, None);
                    assert_eq!(rule["saveAgain"] == true, agreed, "{rule}");
                }
                if agreed {
                    save(Some(&project_rules));
                    assert!(look()["afterDraft"].is_object());
                }
            }
        }
    }
}

fn named<'a>(rules: &'a Value, name: &str, task: Option<&str>) -> &'a Value {
    rules
        .as_array()
        .unwrap()
        .iter()
        .find(|one| {
            one["action"] == name && one["taskId"].as_str() == task && one["artifactId"].is_null()
        })
        .unwrap_or_else(|| panic!("Missing {name} for {task:?} in {rules}"))
}

/// The same terms stand. A new set of rules needs a yes in either direction.
fn links_after_yes(orchard: &Orchard, project: &str, at: &str) {
    let other = orchard.add_task(project, "Beside it");
    let would = format!("/api/artifacts/would?task={other}&kind={KIND}&theirs=node-7");
    let approve = |changed: bool| {
        let page = orchard.get(at);
        assert_eq!(page["afterDraft"].is_object(), changed, "{page}");
        if changed {
            let yes = json!({
                "version":page["version"], "again":0, "byItself":page["afterDraft"]["byItself"]
            });
            orchard.tap(&format!("{at}/after-draft"), &yes);
        }
    };
    for changed in [false, true] {
        if changed {
            let mut rule = rule_by_itself(orchard, "comment");
            rule["taskId"] = other.clone().into();
            rule["who"] = "worker".into();
            rule["input"] = json!([{"name":"text","is":"Checked"}]);
            orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
        }
        let named = orchard.get(&would);
        assert_eq!(named["endsYes"] == true, changed, "{named}");
        let add = json!({"kindId":KIND, "theirs":"node-7", "taskId":other, "role":"Mine too",
            "wants":[], "byItself":named["byItself"], "lead":named["lead"], "worker":named["worker"], "endsYes":named["endsYes"]});
        orchard.tap("/api/artifacts", &add);
        approve(changed);
        let page = orchard.get(at);
        let link = page["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["taskId"] == other)
            .unwrap();
        assert_eq!(link["unlinkEndsYes"] == true, changed, "{link}");
        take_off(orchard, link);
        approve(changed);
        if changed {
            let page = orchard.tap("/api/artifacts", &add);
            let link = page["links"]
                .as_array()
                .unwrap()
                .iter()
                .find(|one| one["taskId"] == other)
                .unwrap();
            take_off(orchard, link);
            approve(true);
        }
    }
}

#[test]
fn the_card_and_the_worker_agree_on_what_a_link_allows() {
    for origin in ["owner", "agent", "confirmed"] {
        let (desk, host, project) = begun(Orchard::start);
        let task = drafts(&host, &project, "Alarms");
        let sent = has(&desk, &host, &task, &hands_in(&host, &task));
        let id = text(&sent["artifactId"]);
        let at = format!("/api/artifacts/{id}");
        let mut rule = rule_by_itself(&host, "comment");
        rule["who"] = "worker".into();
        host.tap(&format!("/api/projects/{project}/rules"), &rule);
        at_github(&desk, |one| one["draft"] = false.into());
        host.tap(&format!("{at}/look"), &json!({}));
        let approve = || {
            let page = host.get(&at);
            let yes = json!({"version":page["version"], "again":0, "byItself":page["afterDraft"]["byItself"]});
            let page = host.tap(&format!("{at}/after-draft"), &yes);
            assert!(page["afterDraft"].is_null(), "{page}");
        };
        approve();
        let other = host.add_task(&project, "Beside it");
        let scope = host.tap(
            &format!("/api/projects/{project}/initiatives"),
            &json!({"name":"Bells", "goal":"Alert on time.", "reachedWhen":"The bells ring."}),
        );
        host.tap(
            &format!("/api/tasks/{other}/initiative"),
            &json!({"initiativeId":scope["id"]}),
        );
        host.tap(
            &format!("/api/initiatives/{}/needs-person", text(&scope["id"])),
            &json!({"action":"merge"}),
        );
        desk.place.script("implement", "hang\n");
        let work = host.start_phase(&other, "Implement");
        let run = phase(&work, "Implement");
        let ask = |tool, body: Value| call(&desk.place, run, tool, &body).unwrap();
        let propose = |worker: &Value, words: &str| {
            let ask = |tool, body: Value| call(&desk.place, worker, tool, &body).unwrap();
            let page = ask("read_artifact", json!({"artifact":id, "look":true}));
            ask(
                "propose_action",
                json!({"artifact":id, "action":"comment", "reading":page["reading"],
                "input":[{"name":"text","value":words}],"why":"It was checked."}),
            )
        };
        let allow_comment = |worker: &Value, task: &str| {
            assert_eq!(propose(worker, "Before the grant")["state"], "asks");
            assert_eq!(desk.comments(), 0);
            let page = host.get(&at);
            let link = page["links"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["taskId"] == task)
                .unwrap();
            assert_eq!(link["access"]["comment"], false, "{link}");
            let change = format!("/api/links/{}/access", text(&link["id"]));
            let page = host.tap(&change, &json!({"number":link["number"],"shown":link["access"]["shown"],"action":"comment","allow":true}));
            assert!(page["afterDraft"].is_null(), "{page}");
        };
        let current = || {
            let page = host.get(&at);
            page["links"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["taskId"] == other)
                .unwrap()
                .clone()
        };
        if origin == "owner" {
            let named = host.get(&format!(
                "/api/artifacts/would?task={other}&kind={KIND}&theirs=node-7"
            ));
            assert_eq!(named["endsYes"], true, "{named}");
            assert_eq!(named["worker"][0]["action"], "comment", "{named}");
            let mut body = json!({"kindId":KIND,"theirs":"node-7","taskId":other,"role":"Mine too",
                "wants":[],"worker":named["worker"]});
            assert_eq!(host.refused("/api/artifacts", &body).0, 409);
            body["endsYes"] = true.into();
            host.tap("/api/artifacts", &body);
        } else {
            let mine = host.add_task(&project, "Already linked");
            let named = host.get(&format!(
                "/api/artifacts/would?task={mine}&kind={KIND}&theirs=node-7"
            ));
            assert_ne!(named["endsYes"], true, "{named}");
            host.tap(
                "/api/artifacts",
                &json!({"kindId":KIND,"theirs":"node-7","taskId":mine,"role":"Here",
                "wants":[],"worker":named["worker"]}),
            );
            let link = ask(
                "link_artifact",
                json!({"names":"https://github.com/tide/timer/pull/7","role":"Mine too"}),
            );
            assert_eq!(link["artifact"], id, "{link}");
            let page = host.get(&at);
            assert!(page["afterDraft"].is_null(), "{page}");
            let here = current();
            assert_eq!(here["confirmEndsYes"], true, "{here}");
            assert_ne!(here["unlinkEndsYes"], true, "{here}");
            assert_eq!(here["worker"][0]["action"], "comment", "{here}");
            assert_eq!(here["worker"][0]["asksToMerge"], true, "{here}");
            let pending = host.get(&format!(
                "/api/artifacts/would?task={mine}&kind={KIND}&theirs=node-7"
            ));
            assert_eq!(
                pending, named,
                "the terms of a confirmed link stay the same"
            );
            assert_eq!(propose(run, "Before confirmation")["state"], "asks");
            assert_eq!(desk.comments(), 0);
            if origin == "agent" {
                let work = host.start_phase(&mine, "Implement");
                let worker = phase(&work, "Implement");
                allow_comment(worker, &mine);
                let done = propose(worker, "Checked");
                assert_eq!(done["state"], "did", "{done}");
                let kept = propose(worker, "/merge");
                assert_eq!(kept["state"], "asks", "{kept}");
                assert_eq!(desk.comments(), 1);
                take_off(&host, &here);
                assert!(host.get(&at)["afterDraft"].is_null());
                continue;
            }
            let path = format!("/api/links/{}", text(&here["id"]));
            let mut body =
                json!({"number":here["number"],"role":here["role"],"wants":[],"endsYes":true});
            assert_eq!(host.refused(&path, &body).0, 409);
            body["worker"] = here["worker"].clone();
            body["endsYes"] = false.into();
            assert_eq!(host.refused(&path, &body).0, 409);
            body["endsYes"] = true.into();
            host.tap(&path, &body);
        }
        assert!(host.get(&at)["afterDraft"].is_object());
        approve();
        allow_comment(run, &other);
        let done = propose(run, "Checked");
        assert_eq!(done["state"], "did", "{done}");
        let kept = propose(run, "/merge");
        assert_eq!(kept["state"], "asks", "{kept}");
        assert_eq!(desk.comments(), 1);
        let link = current();
        assert_eq!(link["unlinkEndsYes"], true, "{link}");
        let unlink = format!("/api/links/{}/unlink", text(&link["id"]));
        assert_eq!(
            host.refused(&unlink, &json!({"number":link["number"]})).0,
            409
        );
        take_off(&host, &link);
        assert!(host.get(&at)["afterDraft"].is_object());
    }
}

#[test]
fn a_restart_keeps_the_owners_choice_over_a_half_sent_draft() {
    let (desk, orchard, project, hold) = held("accept recorded");
    pause(&orchard, &project);
    let task = drafts(&orchard, &project, "Alarms");
    for name in ["Implement", "Verify", "Review"] {
        let now = orchard.until(&task, name, |phase| phase["baseCommit"].is_string());
        let (path, mut body) = start(&now, name);
        body["pause"] = orchard.get(&format!("/api/projects/{project}/pause"))["newest"].clone();
        body["pace"] = now["pace"].clone();
        orchard.tap(&path, &body);
        orchard.until_status(&task, name, "result");
        if name != "Review" {
            orchard.accept(&task, name, true);
        }
    }
    desk.set("kind-refuses", true);
    go_on(&orchard, &project);
    let half = ended(&orchard, &task, 1);
    assert_eq!(half["state"], "half");
    assert_eq!(desk.asked("create").len(), 1);
    let shown = orchard.until(&task, "Review", checks_ended);
    let result = text(&phase(&shown, "Review")["result"]["id"]).to_owned();
    let would = orchard.get(&format!("{}?result={result}", pull_request(&task)));
    let (path, mut body) = decide(&shown, "Review", "accept");
    body["requestId"] = new_id().into();
    body["despiteChecks"] = true.into();
    body["sends"] = send_all(&would);
    body["sends"]["title"] = "The words of the owner".into();
    body["sends"]["draft"] = false.into();
    assert_eq!(body["sends"]["instead"], half["shown"]);
    assert_eq!(orchard.refused(&path, &body).0, 409);
    body["effects"] = effects(&shown, "send");
    hold.on();
    std::thread::scope(|all| {
        let tap = all.spawn(|| orchard.try_tap(&path, &body));
        hold.until_there();
        orchard.signal("-KILL");
        assert_eq!(tap.join().unwrap(), None);
    });
    orchard.died();

    desk.set("kind-refuses", false);
    let orchard = Orchard::start(&desk.place);
    let pending = "SELECT count(*) FROM result_decisions WHERE pending_send IS NOT NULL";
    assert_eq!(desk.place.number(pending), Some(1));
    let now = orchard.task(&task);
    assert_eq!(now["pullRequest"]["state"], "half");
    assert_eq!(now["pullRequest"]["wish"], Value::Null);
    assert_eq!(desk.asked("create").len(), 1);
    for _ in 0..2 {
        orchard.tap(&path, &body);
    }
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["title"], body["sends"]["title"]);
    assert_eq!(
        desk.asked("create")[1]["input"]["text"],
        body["sends"]["text"]
    );
    assert_eq!(sent["draft"], false);
    assert_eq!(sent["allowedBy"], Value::Null);
    assert_eq!(desk.asked("create").len(), 2);
    assert_eq!(desk.place.number(pending), Some(0));
}

/// An agent can hold back a merge, but cannot change what the owner approved.
#[test]
fn an_unconfirmed_link_can_ask_first_only_while_it_is_there() {
    for (pause, decline) in [(false, false), (false, true), (true, false), (true, true)] {
        let (desk, host, project) = begun(Orchard::start);
        let task = drafts(&host, &project, "Alarms");
        merges_by_itself(&host, &project);
        let sent = has(&desk, &host, &task, &hands_in(&host, &task));
        host.accept(&task, "Implement", true);
        host.accept_all(&task);
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        let other = host.add_task(&project, "Beside it");
        let scope = host.tap(
            &format!("/api/projects/{project}/initiatives"),
            &json!({"name":"Bells", "goal":"Alert on time.", "reachedWhen":"The bells ring."}),
        );
        host.tap(
            &format!("/api/tasks/{other}/initiative"),
            &json!({"initiativeId":scope["id"]}),
        );
        host.tap(
            &format!("/api/initiatives/{}/needs-person", text(&scope["id"])),
            &json!({"action":"merge"}),
        );
        desk.place.script("implement", "hang\n");
        let work = host.start_phase(&other, "Implement");
        let run = phase(&work, "Implement");
        let body = json!({"names":"https://github.com/tide/timer/pull/7","role":"Mine too"});
        call(&desk.place, run, "link_artifact", &body).unwrap();
        at_github(&desk, |one| one["draft"] = false.into());
        let look = || host.tap(&format!("{at}/look"), &json!({}));
        let page = look();
        let card = &page["afterDraft"];
        assert_eq!(page["rules"][0]["kept"]["action"], "merge", "{page}");
        assert_eq!(card["byItself"][0]["waitsForLink"], true, "{card}");
        assert!(
            text(&card["byItself"][0]["title"]).contains("Alarms"),
            "{card}"
        );
        let yes = json!({"version":page["version"],"again":0,"byItself":card["byItself"]});
        host.tap(&format!("{at}/after-draft"), &yes);
        until("asks the owner", || {
            host.get(&at)["actions"][0]["state"] == "asks"
        });
        if pause {
            let held = host.tap(&format!("{at}/hold"), &json!({}));
            until("the question is withdrawn", || {
                host.get(&at)["actions"][0]["state"] == "outdated"
            });
            host.tap(&format!("{at}/hold/end"), &json!({"number":held["hold"]["own"]["number"], "afterHold":held["hold"]["afterHold"]}));
            until("the link asks again", || {
                host.get(&at)["actions"][0]["state"] == "asks"
            });
        }
        let page = host.get(&at);
        let link = page["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["taskId"] == other)
            .unwrap();
        assert_eq!(link["confirmed"], false);
        assert_ne!(link["unlinkEndsYes"], true);
        assert_eq!(desk.merges(), 0);
        if decline {
            host.tap(
                &format!("/api/actions/{}/decline", text(&page["actions"][0]["id"])),
                &json!({}),
            );
        }
        take_off(&host, link);
        let page = look();
        assert!(page["afterDraft"].is_null(), "{page}");
        if decline {
            assert_eq!(page["actions"][0]["state"], "declined", "{page}");
            assert_eq!(desk.merges(), 0);
        } else {
            until("one merge after the link is gone", || desk.merges() == 1);
        }
        let page = host.get(&at);
        assert!(
            page["actions"]
                .as_array()
                .unwrap()
                .iter()
                .all(|one| one["state"] != "asks"),
            "{page}"
        );
        host.stop();
    }
}

#[test]
fn restarting_before_permission_knows_the_merge_never_left() {
    let (desk, host, project, hold) = held("a merge asks to send");
    let task = drafts(&host, &project, "Alarms");
    merges_by_itself(&host, &project);
    let sent = has(&desk, &host, &task, &hands_in(&host, &task));
    host.accept(&task, "Implement", true);
    host.accept_all(&task);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    at_github(&desk, |one| one["draft"] = false.into());
    let page = host.tap(&format!("{at}/look"), &json!({}));
    hold.on();
    host.tap(
        &format!("{at}/after-draft"),
        &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
    );
    hold.until_there();
    host.tap(
        &format!("/api/projects/{project}/pause"),
        &json!({"newest":0}),
    );
    host.stop_with("-KILL");
    let host = Orchard::start(&desk.place);
    let page = host.tap(&format!("{at}/hold"), &json!({}));
    assert_eq!(
        page["actions"][0]["state"], "refused",
        "{}",
        page["actions"]
    );
    assert_ne!(page["hold"]["underWay"], true, "{}", page["hold"]);
    assert_eq!(desk.merges(), 0);
    let on = json!({"pause":host.get("/api/projects")[0]["paused"]["number"],"starts":[]});
    host.tap(&format!("/api/projects/{project}/go-on"), &on);
    let page = host.get(&at);
    assert_eq!(page["hold"]["byItself"], true, "{}", page["hold"]);
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":page["hold"]["own"]["number"],"afterHold":page["hold"]["afterHold"]}),
    );
    until("one merge after release", || desk.merges() == 1);
    host.stop();
}

/// A merge that is ready, with the Host held at a point on its way.
fn waiting_to_merge(point: &str) -> (Desk, Orchard, String, Hold, String) {
    let (desk, host, project, hold) = held(point);
    let task = drafts(&host, &project, "Alarms");
    merges_by_itself(&host, &project);
    let sent = has(&desk, &host, &task, &hands_in(&host, &task));
    host.accept(&task, "Implement", true);
    host.accept_all(&task);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    at_github(&desk, |one| one["draft"] = false.into());
    let page = host.tap(&format!("{at}/look"), &json!({}));
    hold.on();
    host.tap(
        &format!("{at}/after-draft"),
        &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
    );
    hold.until_there();
    (desk, host, project, hold, at)
}

#[test]
fn needing_a_person_at_the_last_permission_leaves_a_question() {
    let (desk, host, project, hold, at) = waiting_to_merge("a merge asks to send");
    keeps_for_a_person(&host, &project, "merge");
    hold.go_on();
    until("the reservation ends", || {
        host.get(&at)["actions"][0]["state"] == "refused"
    });
    let now = host.get(&at);
    assert_eq!(now["afterDraft"]["byItself"][0]["asks"], true, "{now}");
    assert_eq!(desk.merges(), 0);
    host.tap(
        &format!("{at}/after-draft"),
        &json!({"version":now["version"],"again":0,"byItself":now["afterDraft"]["byItself"]}),
    );
    until("it asks", || host.get(&at)["actions"][0]["state"] == "asks");
    assert_eq!(desk.merges(), 0);
    let now = host.get(&at);
    assert!(
        now["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|one| one["state"] == "refused"
                && one["says"] == "You chose that this needs a person here."),
        "{now}"
    );
}

/// The program asks to prepare first and then reads at its source, as the one for pull requests does.
fn reads_before_sending(place: &Place) {
    let file = place.data().join("artifact-types/pull/main.mjs");
    let was = fs::read_to_string(&file).unwrap();
    let now = was.replace(
        "  case \"act\":\n",
        "  case \"act\":\n    if (asked.action === \"merge\") {\n      say({ prepareMerge: true });\n      if (!line().ready) { say({ refused: \"Orchard said no.\" }); break; }\n      writeFileSync(here(\"kind-reads\"), \"\");\n      while (is(\"slow\")) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);\n    }\n",
    );
    assert_ne!(was, now);
    fs::write(&file, now).unwrap();
}

fn while_reading(what: &str) -> usize {
    let (desk, host, project) = begun(|place| {
        reads_before_sending(place);
        Orchard::start(place)
    });
    let task = drafts(&host, &project, "Alarms");
    merges_by_itself(&host, &project);
    let sent = has(&desk, &host, &task, &hands_in(&host, &task));
    host.accept(&task, "Implement", true);
    host.accept_all(&task);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    at_github(&desk, |one| one["draft"] = false.into());
    let page = host.tap(&format!("{at}/look"), &json!({}));
    if what != "control" {
        desk.set("kind-slow", true);
    }
    host.tap(
        &format!("{at}/after-draft"),
        &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
    );
    until("it reads", || desk.github.join("kind-reads").exists());
    let host = match what {
        "stop" => {
            host.signal("-INT");
            host.ended();
            desk.set("kind-slow", false);
            Orchard::start(&desk.place)
        }
        "kill" => {
            host.stop_with("-KILL");
            desk.set("kind-slow", false);
            Orchard::start(&desk.place)
        }
        _ => host,
    };
    until("one merge after the reading", || {
        host.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
    host.stop();
    desk.merges()
}

#[test]
fn stopping_while_the_program_reads_spends_no_try() {
    let all = ["control", "kill", "stop"].map(|what| (what, while_reading(what)));

    assert_eq!(all.map(|(_, merges)| merges), [1; 3]);
}

/// A workflow without a review cannot rely on a missing review to stop the old commit.
#[test]
fn taking_back_the_work_stops_the_old_commit_until_the_next_one_is_read() {
    taking_back_at(&[
        "accept recorded",
        "on its way",
        "released before accepting",
        "another pull request",
    ]);
}

#[test]
fn a_squash_after_a_repeated_review_finishes_the_task() {
    taking_back_at(&["the same files"]);
}

fn taking_back_at(points: &[&str]) {
    for &point in points {
        let (desk, host, project, hold) = held_with("accept recorded", show_pull_request);
        fs::copy(
            desk.place.scripts().join("implement.txt"),
            desk.place.scripts().join("fix.txt"),
        )
        .unwrap();
        let task = host.add_task_with(&project, "Alarms", "engineering/fix-a-bug");
        let sends = |first: bool| {
            if !first {
                let file = desk.place.scripts().join("fix.txt");
                let was = fs::read_to_string(&file).unwrap();
                fs::write(
                    &file,
                    was.replace("append notes.txt x", "append notes.txt quieter"),
                )
                .unwrap();
            }
            let phases = if first {
                host.task(&task)["phases"].as_array().unwrap().clone()
            } else {
                reopen(&host, &task, "Quieter.")
            };
            let last = phases.len() - 1;
            for (place, phase) in phases.iter().enumerate() {
                let name = text(&phase["name"]);
                if first {
                    host.start_phase(&task, name);
                } else {
                    host.resume(&task, name);
                }
                host.until_status(&task, name, "result");
                if place < last {
                    host.accept(&task, name, true);
                }
            }
            let name = text(&phases[last]["name"]).to_owned();
            let shown = host.until(&task, &name, checks_ended);
            let id = text(&phase(&shown, &name)["result"]["id"]).to_owned();
            let would = host.get(&format!("{}?result={id}", pull_request(&task)));
            let (path, mut body) = decide(&shown, &name, "accept");
            body["requestId"] = new_id().into();
            body["despiteChecks"] = true.into();
            body["effects"] = effects(&shown, "send");
            body["sends"] = send_all(&would);
            body["sends"]["draft"] = false.into();
            if !would["wish"].is_null() {
                body["sends"]["wish"] = would["wish"]["id"].clone();
            }
            (path, body)
        };
        let (path, body) = sends(true);
        host.tap(&path, &body);
        let sent = desk.is_there_once(&host, &task);
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        let number = host.tap(&format!("{at}/hold"), &json!({}))["hold"]["own"]["number"].clone();
        if point == "another pull request" {
            let mut all: Value = serde_json::from_str(&desk.read("all")).unwrap();
            let mut other = all[0].clone();
            other["number"] = 8.into();
            all.as_array_mut().unwrap().push(other);
            fs::write(desk.github.join("all"), all.to_string()).unwrap();
            let card = host.tap(
                "/api/artifacts",
                &json!({"kindId":KIND,"theirs":"node-8",
                "taskId":task,"role":"Another change","wants":[]}),
            );
            let other = format!("/api/artifacts/{}", text(&card["id"]));
            let eight = host.tap(&format!("{other}/look"), &json!({}));
            assert_eq!(eight["version"], host.get(&at)["version"]);
            let _ = reopen(&host, &task, "One more look.");
            let seven = host.tap(&format!("{at}/look"), &json!({}));
            assert!(seven["hold"]["takenBack"].is_string());
            let eight = host.tap(&format!("{other}/look"), &json!({}));
            assert_eq!(eight["hold"]["takenBack"], Value::Null);
            assert_eq!(eight["hold"]["own"], Value::Null);
            merges_by_itself(&host, &project);
            until("only the other pull request merges", || {
                host.tap(&format!("{other}/look"), &json!({}));
                desk.merges() == 1
            });
            host.stop();
            assert_eq!(desk.read("merges"), "node-8\n");
            continue;
        }
        merges_by_itself(&host, &project);
        let released = point == "released before accepting";
        if point == "the same files" || released {
            let file = desk.place.scripts().join("fix.txt");
            let script = fs::read_to_string(&file).unwrap();
            fs::write(&file, script.replace("append notes.txt x", "")).unwrap();
            let phases = host.task(&task)["phaseDetails"].as_array().unwrap().clone();
            let end = phases.last().unwrap();
            host.tap(&format!("/api/phases/{}/reopen", text(&end["id"])), &json!({
                "resultId": end["result"]["id"], "publication": 1, "undoes": [], "closes": [], "saves": [], "note": "Check again.",
            }));
            if released {
                let now = host.tap(&format!("{at}/look"), &json!({}));
                let free = json!({"number":number,"afterHold":now["hold"]["afterHold"]});
                host.tap(&format!("{at}/hold/end"), &free);
            }
            let name = text(&end["name"]);
            host.resume(&task, name);
            host.until_status(&task, name, "result");
            host.until(&task, name, checks_ended);
            let now = host.tap(&format!("{at}/look"), &json!({}));
            assert!(now["hold"]["takenBack"].is_string());
            if released {
                accept_same_files(&desk, &host, &task, name, &at);
                host.stop();
                assert_eq!(desk.merges(), 1);
                continue;
            }
            assert_eq!(effects(&host.task(&task), "accept"), json!([]));
            host.accept(&task, name, true);
            let now = host.tap(&format!("{at}/look"), &json!({}));
            assert!(now["hold"]["takenBack"].is_null(), "{}", now["hold"]);
            assert_eq!(
                desk.place
                    .rows("SELECT CAST(count(*) AS TEXT) FROM sendings"),
                ["1"]
            );
            assert_eq!(
                desk.place
                    .rows("SELECT CAST(count(*) AS TEXT) FROM sending_results"),
                ["2"]
            );
            fs::write(
                desk.github.join("kind-squashes"),
                desk.there.canonicalize().unwrap().to_str().unwrap(),
            )
            .unwrap();
            let free = json!({"number":number,"afterHold":now["hold"]["afterHold"]});
            host.tap(&format!("{at}/hold/end"), &free);
            until("the accepted commit merges", || {
                host.tap(&format!("{at}/look"), &json!({}));
                desk.merges() == 1
            });
            until("GitHub squashed the accepted files", || {
                let pull = &serde_json::from_str::<Value>(&desk.read("all")).unwrap()[0];
                pull["merge_commit_sha"].is_string()
                    && pull["merge_commit_sha"] != pull["head"]["sha"]
            });
            host.stop();
            assert_eq!(desk.merges(), 1);
            let host = Orchard::start(&desk.place);
            until("the pull request was merged", || {
                host.task(&task)["pullRequest"]["stands"] == "merged"
            });
            until("the repeated review counts as merged", || {
                host.task(&task)["stage"] == "done"
            });
            let pull = &serde_json::from_str::<Value>(&desk.read("all")).unwrap()[0];
            let proof = format!(
                "has {}, which GitHub names for the merge of pull request #7",
                text(&pull["merge_commit_sha"])
            );
            let page = host.task(&task);
            assert!(
                page["plan"]["words"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|word| {
                        word["proof"]
                            .as_str()
                            .is_some_and(|why| why.ends_with(&proof))
                    }),
                "{page}"
            );
            host.stop();
            continue;
        }
        let (path, body) = sends(false);
        let old = desk.read("all");
        if point == "accept recorded" {
            hold.on();
        } else {
            fs::write(desk.github.join("pushing"), "").unwrap();
            let _ = fs::remove_file(desk.github.join("arrived"));
        }
        std::thread::scope(|all| {
            let tap = all.spawn(|| host.tap(&path, &body));
            if point == "accept recorded" {
                hold.until_there();
            } else {
                until("the push is there", || desk.github.join("arrived").exists());
            }
            let now = host.tap(&format!("{at}/look"), &json!({}));
            let free = json!({"number":number,"afterHold":now["hold"]["afterHold"]});
            host.tap(&format!("{at}/hold/end"), &free);
            let now = host.tap(&format!("{at}/look"), &json!({}));
            assert!(
                text(&now["hold"]["takenBack"]).contains("You took this work back"),
                "{point}: {now}"
            );
            assert_eq!(desk.merges(), 0);
            assert_eq!(desk.read("all"), old);
            if point == "accept recorded" {
                hold.go_on();
            } else {
                fs::remove_file(desk.github.join("pushing")).unwrap();
            }
            tap.join().unwrap();
        });
        until("it has the newer work", || desk.read("all") != old);
        until("the new commit merges", || {
            let now = host.tap(&format!("{at}/look"), &json!({}));
            now["hold"]["takenBack"].is_null() && desk.merges() == 1
        });
        host.stop();
        assert_eq!(desk.merges(), 1);
    }
}

#[test]
fn a_database_fault_at_the_last_permission_spends_no_try() {
    let (desk, host, _, hold, at) = waiting_to_merge("a merge asks to send");
    // Fail only the write that gives the first reservation its last permission.
    desk.place.rows(
        "CREATE TRIGGER cannot_send BEFORE UPDATE OF merge_send ON artifact_actions
        WHEN new.merge_send='sent' AND NOT EXISTS
            (SELECT 1 FROM artifact_actions WHERE merge_send='stopped')
        BEGIN SELECT raise(ABORT,'could not save permission'); END",
    );
    hold.go_on();
    until("the failure was recorded", || {
        desk.place
            .number("SELECT max(failures) FROM merge_failures")
            == Some(1)
    });
    assert_eq!(desk.merges(), 0);
    desk.place.rows("UPDATE merge_failures SET next_at=0");
    until("the rule acts after the fault", || {
        host.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
    host.stop();
    assert_eq!(
        desk.place
            .rows("SELECT says FROM artifact_actions WHERE merge_send='stopped'"),
        ["The last check failed."]
    );
    assert_eq!(desk.merges(), 1);
}

#[test]
fn a_broken_program_rests_then_stops_before_the_merge() {
    for before in [true, false] {
        let (desk, host, project) = begun(|place| {
            reads_before_sending(place);
            let file = place.data().join("artifact-types/pull/main.mjs");
            let was = fs::read_to_string(&file).unwrap();
            let at = if before {
                r#"say({ prepareMerge: true });"#
            } else {
                r#"while (is("slow"))"#
            };
            let script = was.replace(at, &format!(r#"if (is("breaks")) process.exit(3); {at}"#));
            assert_ne!(script, was);
            fs::write(file, script).unwrap();
            Orchard::start(place)
        });
        desk.set("kind-breaks", true);
        let task = drafts(&host, &project, "Alarms");
        merges_by_itself(&host, &project);
        let sent = has(&desk, &host, &task, &hands_in(&host, &task));
        host.accept(&task, "Implement", true);
        host.accept_all(&task);
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        at_github(&desk, |one| one["draft"] = false.into());
        let look = || host.tap(&format!("{at}/look"), &json!({}));
        let page = look();
        host.tap(
            &format!("{at}/after-draft"),
            &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
        );
        let count = |query| desk.place.number(query);
        for (failures, minutes) in [(1, 5), (2, 15), (3, 0)] {
            until("a failed start", || {
                count("SELECT max(failures) FROM merge_failures") == Some(failures)
            });
            let page = look();
            assert_eq!(desk.merges(), 0);
            assert_eq!(
                count("SELECT count(*) FROM artifact_actions WHERE action='merge'"),
                Some(failures)
            );
            assert_eq!(count("SELECT in_a_row FROM artifacts"), Some(0));
            assert_eq!(count("SELECT count(*) FROM action_requests"), Some(0));
            let receipt = &page["actions"][0];
            assert!(text(&receipt["says"]).contains("permission"), "{receipt}");
            assert_eq!(
                receipt["state"],
                if before { "outdated" } else { "refused" }
            );
            if minutes > 0 {
                let wait = count("SELECT next_at-x.ended_at FROM merge_failures f JOIN artifact_actions x ON x.id=f.last").unwrap();
                assert!((wait - minutes * 60_000).abs() < 5000, "{wait}");
                assert_eq!(count("SELECT count(*) FROM actions_for_owner"), Some(0));
                let held = host.tap(&format!("{at}/hold"), &json!({}));
                assert_eq!(held["hold"]["byItself"], true, "{held}");
                let warning = text(&held["hold"]["afterHold"]);
                assert!(warning.contains("merges by itself"), "{warning}");
                host.tap(
                    &format!("{at}/hold/end"),
                    &json!({
                        "number":held["hold"]["own"]["number"], "afterHold":warning
                    }),
                );
                assert_eq!(desk.merges(), 0);
                desk.place.rows("UPDATE merge_failures SET next_at=0");
                look();
            } else {
                assert_eq!(count("SELECT count(*) FROM actions_for_owner"), Some(1));
                assert_eq!(receipt["mergeStopped"], true);
                let inbox = host.get("/api/inbox");
                let notices: Vec<_> = inbox["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|item| item["actionId"] == receipt["id"])
                    .collect();
                assert_eq!(notices.len(), 1, "{inbox}");
                assert!(text(&notices[0]["detail"]).contains("Merge not sent"));
                assert_eq!(page["hold"]["afterHold"], Value::Null);
                let held = host.tap(&format!("{at}/hold"), &json!({}));
                assert!(held["hold"]["afterHold"].is_null(), "{held}");
                assert_eq!(count("SELECT count(*) FROM actions_for_owner"), Some(0));
                assert_ne!(held["actions"][0]["mergeStopped"], true);
                host.tap(
                    &format!("{at}/hold/end"),
                    &json!({
                        "number":held["hold"]["own"]["number"]
                    }),
                );
                assert_eq!(count("SELECT count(*) FROM actions_for_owner"), Some(1));
                for _ in 0..3 {
                    look();
                }
                assert_eq!(
                    count("SELECT count(*) FROM artifact_actions WHERE action='merge'"),
                    Some(3)
                );
                desk.set("kind-breaks", false);
                let now = host.get(&at);
                let merge = now["can"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|one| one["name"] == "merge")
                    .unwrap();
                host.tap(
                    &format!("{at}/act"),
                    &json!({"action":"merge","input":[],"version":now["version"],
                    "reading":now["reading"],"shown":merge["shown"],"retryOf":receipt["id"]}),
                );
                assert_eq!(desk.merges(), 1);
                assert_eq!(count("SELECT count(*) FROM actions_for_owner"), Some(0));
            }
        }
        host.stop();
    }
}

#[test]
fn the_last_yes_names_a_draft_that_the_design_can_open() {
    let (desk, orchard, project, hold) = held("create chosen");
    let task = drafts(&orchard, &project, "Alarms");
    hold.on();
    hands_in(&orchard, &task);
    hold.until_there();
    orchard.accept(&task, "Implement", true);
    orchard.start_phase(&task, "Verify");
    orchard.until_status(&task, "Verify", "result");
    orchard.accept(&task, "Verify", true);
    orchard.start_phase(&task, "Review");
    let shown = orchard.until_status(&task, "Review", "result");
    let effects = &shown["afterAcceptance"]["accept"];
    assert!(desk.asked("create").is_empty());
    orchard.accept(&task, "Review", true);
    hold.go_on();
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["draft"], true);
    assert_eq!(effects.as_array().unwrap().len(), 1);
    assert_eq!(effects[0]["fact"]["kind"], "draft");
    assert_eq!(effects[0]["fact"]["later"], false);
    assert_eq!(
        effects[0]["says"],
        format!(
            "Can open a draft for {} in tide/timer.",
            text(&shown["shortName"])
        )
    );
}

#[test]
fn accepting_more_work_names_the_draft_that_gets_it() {
    let (desk, orchard, project, hold) = held("create chosen");
    let task = drafts(&orchard, &project, "Alarms");
    has(&desk, &orchard, &task, &hands_in(&orchard, &task));
    hold.on();
    let repair = again(&orchard, &task, "Quieter.");
    hold.until_there();
    orchard.accept(&task, "Implement", true);
    orchard.start_phase(&task, "Verify");
    orchard.until_status(&task, "Verify", "result");
    orchard.accept(&task, "Verify", true);
    orchard.start_phase(&task, "Review");
    let shown = orchard.until_status(&task, "Review", "result");
    let effects = &shown["afterAcceptance"]["accept"];
    orchard.accept(&task, "Review", true);
    hold.go_on();
    until("the draft has the new work", || {
        let sent = &orchard.task(&task)["pullRequest"];
        sent["state"] == "opened" && sent["work"] == repair["commit"]
    });
    let sent = desk.is_there_once(&orchard, &task);
    assert_eq!(sent["number"], 7);
    assert_eq!(desk.asked("create").len(), 1);
    assert_eq!(effects.as_array().unwrap().len(), 1);
    assert_eq!(effects[0]["fact"]["kind"], "add");
    assert!(text(&effects[0]["fact"]["target"]).contains("tide/timer#7@"));
    assert!(
        text(&effects[0]["says"]).contains("Adds this work to #7"),
        "{effects}"
    );
    orchard.stop();
}

#[test]
fn the_release_warns_while_a_push_has_no_answer() {
    let (desk, host, _, stop, at) = waiting_to_merge("a merge asks to send");
    let held = host.tap(&format!("{at}/hold"), &json!({}));
    stop.go_on();
    desk.place.rows(
        "UPDATE sendings SET state='half', number=NULL, onto=7, stood=NULL,
        request_there='maybe', unsure_since=1, let_be=1",
    );
    let page = host.get(&at);
    assert_eq!(page["hold"]["byItself"], true, "{page}");
    let warning = text(&page["hold"]["afterHold"]);
    assert!(warning.contains("merges by itself"), "{warning}");
    host.tap(
        &format!("{at}/hold/end"),
        &json!({
            "number":held["hold"]["own"]["number"], "afterHold":warning
        }),
    );
    host.tap(&format!("{at}/look"), &json!({}));
    assert_eq!(desk.merges(), 0);
    desk.place.rows(
        "UPDATE sendings SET state='opened', number=7, onto=NULL, stood='open',
        request_there='yes', unsure_since=NULL, let_be=0",
    );
    until("the known push can merge without another tap", || {
        host.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
    host.stop();
    assert_eq!(desk.merges(), 1);
}

#[test]
fn acceptance_names_the_merge_that_waits_for_checks() {
    let (desk, host, project) = begun(|place| {
        show_pull_request(place);
        let path = place.data().join("artifact-types/pull/artifact-type.json");
        let mut kind: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        kind["fields"].as_array_mut().unwrap().push(json!({
            "name":"checks", "title":"Checks", "type":"choice", "values":["waiting","passed"]
        }));
        fs::write(path, kind.to_string()).unwrap();
        Orchard::start(place)
    });
    let task = drafts(&host, &project, "Alarms");
    merges_by_itself(&host, &project);
    let sent = has(&desk, &host, &task, &hands_in(&host, &task));
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    at_github(&desk, |one| one["draft"] = false.into());
    let checks = |passed| {
        let state = if passed { "passed" } else { "waiting" };
        fs::write(
            desk.github.join("kind-checks"),
            json!([{"checked":passed,"checks":state}]).to_string(),
        )
        .unwrap();
        host.tap(&format!("{at}/look"), &json!({}))
    };
    let page = checks(false);
    host.tap(
        &format!("{at}/after-draft"),
        &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
    );
    host.accept(&task, "Implement", true);
    for name in ["Verify", "Review"] {
        host.start_phase(&task, name);
        host.until_status(&task, name, "result");
        if name == "Verify" {
            host.accept(&task, name, true);
        }
    }
    let page = host.until(&task, "Review", checks_ended);
    let shown = &page["afterAcceptance"]["accept"];
    assert_eq!(shown[0]["fact"]["kind"], "merge", "{shown}");
    assert_eq!(shown[0]["fact"]["then"][0]["action"], "merge");
    let why = "Orchard is waiting for the checks before it can merge.";
    assert!(text(&shown[0]["says"]).contains(why), "{shown}");
    let (path, mut body) = decide(&page, "Review", "accept");
    body["effects"] = json!([]);
    body["despiteChecks"] = true.into();
    assert_eq!(host.refused(&path, &body).0, 409);
    let accepted = host.accept(&task, "Review", true);
    assert_eq!(accepted["merging"], why);
    assert_eq!(desk.merges(), 0);
    checks(true);
    until("the checks free the announced merge", || desk.merges() == 1);
    host.stop();
    assert_eq!(desk.merges(), 1);
}

#[test]
fn leaving_out_a_review_names_the_merge_that_acceptance_frees() {
    for (held, requested) in [(false, 0), (false, 1), (true, 0)] {
        let (desk, host, project) = begun(|place| {
            show_pull_request(place);
            Orchard::start(place)
        });
        let task = drafts(&host, &project, "Alarms");
        merges_by_itself(&host, &project);
        let sent = has(&desk, &host, &task, &hands_in(&host, &task));
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        at_github(&desk, |one| {
            one["draft"] = false.into();
            one["extra"] = json!({"approvals":0,"reviews_awaited":requested});
        });
        let page = host.tap(&format!("{at}/look"), &json!({}));
        host.tap(
            &format!("{at}/after-draft"),
            &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
        );
        assert_eq!(desk.merges(), 0);
        if held {
            host.tap(&format!("{at}/hold"), &json!({}));
        }
        let page = host.accept(&task, "Implement", true);
        assert_eq!(desk.merges(), 0);
        let path = format!("/api/tasks/{task}/leave-out");
        let mut leave = json!({"rest":page["rest"],"effects":[]});
        let effects = &page["afterEnding"]["accept"];
        if held {
            assert_eq!(effects, &json!([]));
        } else {
            assert_eq!(
                effects[0]["fact"]["kind"], "merge",
                "{}",
                page["afterEnding"]
            );
            assert!(
                text(&effects[0]["says"]).contains("counts as the review"),
                "{effects}"
            );
            assert_eq!(host.refused(&path, &leave).0, 409);
            let mut unrelated = effects[0]["fact"].clone();
            assert_eq!(unrelated["then"][0]["action"], "merge");
            unrelated["then"] = json!([]);
            leave["effects"] = json!([unrelated]);
            assert_eq!(host.refused(&path, &leave).0, 409);
            assert_eq!(desk.merges(), 0);
            leave["effects"] = json!([effects[0]["fact"]]);
            if requested == 0 {
                // Keep even the result and pull request the same. The design now names the change.
                let line = desk
                    .place
                    .rows("UPDATE lines SET name='alarms',title='Alarms' RETURNING id")
                    .remove(0);
                assert_eq!(host.refused(&path, &leave).0, 409);
                assert_eq!(desk.merges(), 0);
                let now = host.task(&task);
                let fact = &now["afterEnding"]["accept"][0]["fact"];
                let result = text(&now["afterEnding"]["endsWith"]);
                let previous = text(&effects[0]["fact"]["target"]);
                assert_eq!(fact["target"], format!("{line}@{result}:{previous}"));
                leave["effects"] = json!([fact]);
            }
        }
        host.tap(&path, &leave);
        host.tap(&format!("{at}/look"), &json!({}));
        if !held {
            until("the announced merge", || desk.merges() == 1);
        }
        host.stop();
        assert_eq!(desk.merges(), usize::from(!held));
    }
}

fn show_pull_request(place: &Place) {
    let kind = place.data().join("artifact-types/pull/artifact-type.json");
    let mut pull: Value = serde_json::from_slice(&fs::read(&kind).unwrap()).unwrap();
    pull["icon"] = "pull_request".into();
    fs::write(kind, pull.to_string()).unwrap();
}

fn accept_same_files(desk: &Desk, host: &Orchard, task: &str, name: &str, at: &str) {
    let page = host.task(task);
    let shown = &page["afterAcceptance"]["accept"];
    assert_eq!(shown[0]["fact"]["kind"], "merge", "{shown}");
    assert_eq!(shown[0]["fact"]["then"][0]["action"], "merge");
    let (path, mut body) = decide(&page, name, "accept");
    body["despiteChecks"] = true.into();
    body["effects"] = json!([]);
    assert_eq!(host.refused(&path, &body).0, 409);
    assert_eq!(desk.merges(), 0);
    host.accept(task, name, true);
    until("only the announced merge goes through", || {
        host.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
}

#[test]
fn sending_a_draft_back_still_opposes_the_same_files_until_superseded() {
    for superseded in [false, true] {
        let (desk, host, project) = begun(|place| {
            show_pull_request(place);
            Orchard::start(place)
        });
        let task = drafts(&host, &project, "Alarms");
        merges_by_itself(&host, &project);
        let sent = has(&desk, &host, &task, &hands_in(&host, &task));
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        let file = desk.place.scripts().join("implement.txt");
        let script = fs::read_to_string(&file).unwrap();
        fs::write(&file, script.replace("append notes.txt x", "")).unwrap();
        again(&host, &task, "Check again.");
        at_github(&desk, |one| one["draft"] = false.into());
        host.accept(&task, "Implement", true);
        host.start_phase(&task, "Verify");
        host.until_status(&task, "Verify", "result");
        host.accept(&task, "Verify", true);
        host.start_phase(&task, "Review");
        host.until_status(&task, "Review", "result");
        host.until(&task, "Review", checks_ended);
        if superseded {
            // Simulate a draft with an earlier refusal in the superseded history.
            desk.place
                .rows("UPDATE results SET superseded=1 WHERE decision='sent_back'");
        }
        let page = host.tap(&format!("{at}/look"), &json!({}));
        host.tap(
            &format!("{at}/after-draft"),
            &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
        );
        let now = host.tap(&format!("{at}/look"), &json!({}));
        assert!(now["hold"]["takenBack"].is_string(), "{now}");
        if superseded {
            accept_same_files(&desk, &host, &task, "Review", &at);
        } else {
            assert_eq!(effects(&host.task(&task), "accept"), json!([]));
            host.accept(&task, "Review", true);
            let now = host.tap(&format!("{at}/look"), &json!({}));
            assert!(now["hold"]["takenBack"].is_null(), "{now}");
        }
        host.stop();
        assert_eq!(desk.merges(), usize::from(superseded));
    }
}

#[test]
fn leaving_out_the_rest_after_taking_work_back_names_the_merge_of_the_same_files() {
    for held in [false, true] {
        let (desk, host, project) = begun(|place| {
            show_pull_request(place);
            Orchard::start(place)
        });
        let task = drafts(&host, &project, "Alarms");
        merges_by_itself(&host, &project);
        let sent = has(&desk, &host, &task, &hands_in(&host, &task));
        let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
        host.accept(&task, "Implement", true);
        let file = desk.place.scripts().join("implement.txt");
        let script = fs::read_to_string(&file).unwrap();
        fs::write(&file, script.replace("append notes.txt x", "")).unwrap();
        let all = host.task(&task);
        let one = phase(&all, "Implement").clone();
        host.tap(&format!("/api/phases/{}/reopen", text(&one["id"])), &json!({
            "resultId": one["result"]["id"], "publication": one["result"]["publication"], "undoes": [], "closes": [], "saves": [], "note": "Check again.",
        }));
        host.resume(&task, "Implement");
        host.until_status(&task, "Implement", "result");
        host.until(&task, "Implement", checks_ended);
        at_github(&desk, |one| one["draft"] = false.into());
        let page = host.tap(&format!("{at}/look"), &json!({}));
        host.tap(
            &format!("{at}/after-draft"),
            &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
        );
        host.accept(&task, "Implement", true);

        let now = host.tap(&format!("{at}/look"), &json!({}));
        assert!(now["hold"]["takenBack"].is_string(), "{now}");
        if held {
            host.tap(&format!("{at}/hold"), &json!({}));
        }
        let page = host.task(&task);
        let path = format!("/api/tasks/{task}/leave-out");
        let mut leave = json!({"rest":page["rest"],"effects":[]});
        let effects = &page["afterEnding"]["accept"];
        if held {
            assert_eq!(effects, &json!([]));
        } else {
            let fact = &effects[0]["fact"];
            assert_eq!(fact["kind"], "merge", "{}", page["afterEnding"]);
            assert_eq!(fact["then"][0]["action"], "merge");
            assert_eq!(host.refused(&path, &leave).0, 409);
            leave["effects"] = json!([fact]);
        }
        assert_eq!(desk.merges(), 0);
        host.tap(&path, &leave);
        let after = host.tap(&format!("{at}/look"), &json!({}));
        assert!(after["hold"]["takenBack"].is_null(), "{after}");
        if !held {
            until("leaving out the rest frees the announced merge", || {
                desk.merges() == 1
            });
        }
        host.stop();
        assert_eq!(desk.merges(), usize::from(!held));
    }
}

fn reviewers(
    first: Option<&str>,
    last: &str,
    findings: bool,
    skip: bool,
) -> (Desk, Orchard, String, String, [&'static str; 2]) {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    let names = parallel_reviews(&desk, true);
    desk.place.script("tests", r#"call get_brief {}
call take_messages {}
call finish_phase {"summary":"Checked.","review":"clear","scope":"inside","gaps":[],"handled":"$ids"}
finish
"#);
    if findings {
        desk.place.script("tests", r#"call get_brief {}
call finish_phase {"summary":"Something to fix.","review":"findings","scope":"inside","gaps":[],"findings":[{"weight":"matters","text":"Wrong hour.","evidence":"At midnight."}]}
finish
"#);
    }
    let (host, _) = reviewing(&desk);
    let project = project(&host, &desk, PASSES);
    let task = host.draft_task(&project, "Alarms", "together/change", DESIGN);
    let mut shown = yes(&host, &task);
    shown["optional"] = json!(
        names.map(|name| json!({"part":"step","name":name,"on":Some(name)==first || name==last}))
    );
    shown["optional"]
        .as_array_mut()
        .unwrap()
        .push(json!({"part":"phase","name":"Later","on":skip}));
    host.tap(&approve(&task), &shown);
    let sent = has(&desk, &host, &task, &hands_in(&host, &task));
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    host.accept(&task, "Implement", true);
    for name in first.into_iter().chain([last]) {
        host.start_phase(&task, name);
        host.until_status(&task, name, "result");
    }
    (desk, host, task, at, names)
}

#[test]
fn reopening_a_peer_ends_the_confirmation_even_when_the_files_stay_the_same() {
    let (desk, host, task, at, _) = reviewers(Some("Tests"), "Code", false, false);
    host.accept(&task, "Tests", true);
    let page = host.accept(&task, "Code", true);
    let peer = phase(&page, "Tests");
    let look = || host.tap(&format!("{at}/look"), &json!({}));
    look();
    host.tap(&format!("{at}/hold"), &json!({}));
    let review = host.get(&format!("{at}/review-merge"));
    assert_eq!(review["resultId"], phase(&page, "Code")["result"]["id"]);
    let confirm = format!("{at}/confirm-merge");
    let old = json!({"shown":text(&review["shown"])});
    host.tap(&confirm, &old);
    assert!(look()["mergeOffer"]["waiting"].is_string());
    host.tap(&format!("/api/phases/{}/reopen",text(&peer["id"])), &json!({
        "resultId":peer["result"]["id"], "publication":1, "undoes":[], "closes":[], "saves":[], "note":"Check again."
    }));
    assert_eq!(
        desk.place
            .rows("SELECT coalesce(ended,'open') FROM merge_yes"),
        ["result"]
    );
    host.resume(&task, "Tests");
    host.until_status(&task, "Tests", "result");
    let page = host.accept(&task, "Tests", true);
    let again = look();
    assert!(again["mergeOffer"]["waiting"].is_null(), "{again}");
    assert!(
        text(&again["mergeOffer"]["notice"]).contains("result"),
        "{again}"
    );
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":again["hold"]["own"]["number"],"afterHold":again["hold"]["afterHold"]}),
    );
    assert_eq!(host.refused(&confirm, &old).0, 409);
    assert_eq!(desk.merges(), 0);
    let fresh = host.get(&format!("{at}/review-merge"));
    assert_eq!(fresh["resultId"], phase(&page, "Tests")["result"]["id"]);
    host.tap(&confirm, &json!({"shown":text(&fresh["shown"])}));
    until("one merge", || desk.merges() == 1);
    host.stop();
    assert_eq!(desk.merges(), 1);
}

#[test]
fn only_the_review_that_finishes_the_change_can_confirm_its_merge() {
    for (first, last, findings, skip) in [
        (Some("Tests"), "Code", false, false),
        (Some("Code"), "Tests", false, false),
        (Some("Code"), "Tests", true, false),
        (None, "Code", false, false),
        (Some("Tests"), "Code", false, true),
    ] {
        let (desk, host, task, at, names) = reviewers(first, last, findings, skip);
        let page = host.task(&task);
        let result = &phase(&page, last)["result"]["id"];
        let look = || host.tap(&format!("{at}/look"), &json!({}));
        if let Some(first) = first {
            let waiting = look();
            let steps = &waiting["mergeOffer"]["reviews"];
            for (i, name) in names.iter().enumerate() {
                assert_eq!(
                    steps[i]["id"],
                    phase(&page, name)["id"],
                    "{}",
                    waiting["mergeOffer"]
                );
                assert_eq!(steps[i]["name"], *name);
            }
            let (status, why) =
                host.refused(&format!("{at}/confirm-merge"), &json!({"shown":"old"}));
            assert_eq!(status, 422, "{why}");
            assert!(why.contains("Decide the other reviews"), "{why}");
            assert_eq!(desk.merges(), 0);
            host.accept(&task, first, true);
        }
        if skip {
            let page = host.accept(&task, last, true);
            assert!(
                look()["mergeOffer"].is_null(),
                "the report is still enabled"
            );
            let left = host.tap(
                &format!("/api/tasks/{task}/leave-out"),
                &json!({"rest":page["rest"],"effects":[]}),
            );
            assert_eq!(left["acceptedResult"], *result);
            assert_eq!(phase(&left, "Report")["status"], "left_out");
        }
        assert!(look()["mergeOffer"]["reviews"].is_null());
        let review = host.get(&format!("{at}/review-merge"));
        assert_eq!(&review["resultId"], result, "{review}");
        if findings {
            assert!(review["shown"].is_null(), "{review}");
            assert!(text(&review["reviews"]).contains("not cleared"));
        } else {
            host.tap(
                &format!("{at}/confirm-merge"),
                &json!({"shown":text(&review["shown"])}),
            );
            until("one merge", || desk.merges() == 1);
            assert_eq!(
                desk.place.rows("SELECT result FROM merge_yes"),
                [text(result)]
            );
        }
        host.stop();
        assert_eq!(desk.merges(), usize::from(!findings));
    }
}

#[test]
fn a_confirmation_makes_the_reviewed_change_ready_and_merges_it_once() {
    let (desk, host, task, at, _) = reviewed_change();
    let shown = host.get(&format!("{at}/review-merge"));
    assert_eq!(shown["number"], 7, "{shown}");
    assert_eq!(shown["head"], shown["changes"]["to"]);
    let yes = json!({"shown":text(&shown["shown"])});
    host.tap(&format!("{at}/confirm-merge"), &yes);
    until("one merge", || desk.merges() == 1);
    host.tap(&format!("{at}/look"), &json!({}));
    assert_eq!(
        host.task(&task)["pullRequest"]["artifactId"],
        at.rsplit('/').next().unwrap()
    );
    host.stop();
    assert_eq!(desk.read("make_readys").lines().count(), 1);
    assert_eq!(desk.merges(), 1);
    assert!(
        desk.place
            .rows("SELECT artifact FROM draft_yeses")
            .is_empty()
    );
}

#[test]
fn resume_lists_a_confirmed_draft_even_while_its_type_is_away() {
    let (desk, host, task, at, _) = reviewed_change();
    let project = text(&host.task(&task)["projectId"]).to_owned();
    pause(&host, &project);
    let shown = host.get(&format!("{at}/review-merge"));
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":text(&shown["shown"])}),
    );
    let preview = || {
        let page = host.get(&format!("/api/projects/{project}/pause"));
        let line = &page["actions"][0];
        assert_eq!(line["taskId"], task, "{page}");
        assert!(
            text(&line["says"]).contains("mark ready and then merge"),
            "{page}"
        );
        assert!(desk.read("make_readys").is_empty());
        assert_eq!(desk.merges(), 0);
    };
    preview();
    let folder = desk.place.path("build/artifact-types/pull-request");
    let away = desk.place.path("build/pull.away");
    fs::rename(&folder, &away).unwrap();
    preview();
    go_on(&host, &project);
    fs::rename(away, folder).unwrap();
    host.tap(&format!("{at}/look"), &json!({}));
    until("the confirmed merge", || desk.merges() == 1);
    host.stop();
    assert_eq!(desk.read("make_readys").lines().count(), 1);
    assert_eq!(desk.merges(), 1);
}

#[test]
fn a_hold_after_confirmation_waits_for_release_and_a_fresh_look() {
    let (desk, host, _, at, stop) = reviewed_change();
    let shown = host.get(&format!("{at}/review-merge"));
    stop.on();
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":text(&shown["shown"])}),
    );
    stop.until_there();
    let page = host.tap(&format!("{at}/hold"), &json!({}));
    stop.go_on();
    assert!(
        text(&page["hold"]["afterHold"]).contains("confirmed"),
        "{page}"
    );
    assert_eq!(desk.merges(), 0);
    assert!(desk.read("make_readys").is_empty());
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":page["hold"]["own"]["number"],"afterHold":page["hold"]["afterHold"]}),
    );
    until("the confirmed merge after release", || desk.merges() == 1);
    host.stop();
    assert_eq!(desk.merges(), 1);
    assert_eq!(desk.read("make_readys").lines().count(), 1);
}

#[test]
fn releasing_a_confirmed_merge_while_away_still_warns() {
    let (desk, host, _, at, stop) = reviewed_change();
    let shown = host.get(&format!("{at}/review-merge"));
    stop.on();
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":text(&shown["shown"])}),
    );
    stop.until_there();
    let page = host.tap(&format!("{at}/hold"), &json!({}));
    stop.go_on();
    assert!(
        text(&page["hold"]["afterHold"]).contains("confirmed"),
        "{page}"
    );
    assert_eq!(desk.merges(), 0);
    assert!(desk.read("make_readys").is_empty());
    desk.place
        .sql("UPDATE artifacts SET place_before='github.com/old/timer'");
    let page = host.get(&at);
    let words = text(&page["hold"]["afterHold"]);
    assert!(
        words.contains("confirmed") && words.contains("github.com/old/timer"),
        "{page}"
    );
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":page["hold"]["own"]["number"],"afterHold":page["hold"]["afterHold"]}),
    );
    host.tap(&format!("{at}/look"), &json!({}));
    assert!(desk.read("make_readys").is_empty());
    assert_eq!(desk.merges(), 0);
    desk.place.sql("UPDATE artifacts SET place_before=NULL");
    host.tap(&format!("{at}/look"), &json!({}));
    until("the confirmed merge after return", || desk.merges() == 1);
    host.stop();
    assert_eq!(desk.merges(), 1);
    assert_eq!(desk.read("make_readys").lines().count(), 1);
}

#[test]
fn changing_the_target_and_back_never_renews_the_confirmation() {
    let (desk, host, _, at, _) = reviewed_change();
    host.tap(&format!("{at}/hold"), &json!({}));
    let shown = host.get(&format!("{at}/review-merge"));
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":text(&shown["shown"])}),
    );
    for base in ["other", "main"] {
        at_github(&desk, |one| one["base"]["ref"] = base.into());
        host.tap(&format!("{at}/look"), &json!({}));
    }
    assert_eq!(desk.place.rows("SELECT ended FROM merge_yes"), ["terms"]);
    let now = host.get(&at);
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":now["hold"]["own"]["number"],"afterHold":now["hold"]["afterHold"]}),
    );
    host.tap(&format!("{at}/look"), &json!({}));
    host.stop();
    assert!(desk.read("make_readys").is_empty());
    assert_eq!(desk.merges(), 0);
}

#[test]
fn a_restart_after_the_confirmed_merge_asks_for_the_answer_without_sending_again() {
    let (desk, host, _, at, _) = reviewed_change();
    let shown = host.get(&format!("{at}/review-merge"));
    desk.set("kind-wait", true);
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":text(&shown["shown"])}),
    );
    until("the merge reached its source", || {
        desk.github.join("kind-done").exists()
    });
    host.stop_with("-KILL");
    desk.set("kind-wait", false);
    let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
    until("Orchard asks what happened", || {
        !desk.asked("did_it").is_empty()
    });
    let page = host.tap(&format!("{at}/look"), &json!({}));
    assert!(page["afterDraft"].is_null(), "{page}");
    host.stop();
    assert_eq!(desk.merges(), 1);
    assert_eq!(desk.read("make_readys").lines().count(), 1);
}

#[test]
fn withdrawing_a_confirmation_keeps_acceptance_and_does_not_let_a_rule_act() {
    let (desk, host, task, at, _) = reviewed_change();
    host.tap(&format!("{at}/hold"), &json!({}));
    let shown = host.get(&format!("{at}/review-merge"));
    let page = host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown": text(&shown["shown"])}),
    );
    let number = &page["mergeOffer"]["withdraw"];
    assert!(number.is_number(), "{page}");
    let now = host.tap(
        &format!("{at}/withdraw-merge"),
        &json!({"number":number,"taskId":task}),
    );
    assert!(now["mergeOffer"]["withdraw"].is_null(), "{now}");
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":now["hold"]["own"]["number"],"afterHold":now["hold"]["afterHold"]}),
    );
    host.tap(&format!("{at}/look"), &json!({}));
    host.stop();
    assert_eq!(
        desk.place.rows("SELECT ended FROM merge_yes"),
        ["withdrawn"]
    );
    assert_eq!(
        desk.place
            .rows("SELECT decision FROM results JOIN merge_yes ON results.id=merge_yes.result"),
        ["accepted"]
    );
    assert!(
        desk.place
            .rows("SELECT artifact FROM draft_yeses")
            .is_empty()
    );
    assert!(desk.read("make_readys").is_empty());
    assert_eq!(desk.merges(), 0);
}

#[test]
fn a_waiting_rule_is_not_enabled_by_confirming_the_merge() {
    let (desk, host, task, at, _) = reviewed_change();
    let before = host.get(&format!("{at}/review-merge"));
    automatic_merge(&host, &task, 1);
    let path = format!("{at}/confirm-merge");
    assert_eq!(
        host.refused(&path, &json!({"shown":text(&before["shown"])}))
            .0,
        409
    );
    assert!(desk.place.rows("SELECT artifact FROM merge_yes").is_empty());
    at_github(&desk, |one| one["draft"] = false.into());
    let page = host.tap(&format!("{at}/look"), &json!({}));
    assert!(page["afterDraft"].is_object(), "{page}");
    let now = host.get(&format!("{at}/review-merge"));
    let yes = json!({"shown":text(&now["shown"])});
    host.tap(&path, &yes);
    until("the one merge", || desk.merges() == 1);
    let end = host.tap(&format!("{at}/look"), &json!({}));
    assert!(end["afterDraft"].is_null(), "{end}");
    assert_ne!(host.refused(&path, &yes).0, 200);
    host.stop();
    assert!(
        desk.place
            .rows("SELECT artifact FROM draft_yeses")
            .is_empty()
    );
    assert_eq!(desk.merges(), 1);
    assert!(desk.read("make_readys").is_empty());
}

#[test]
fn a_pending_merge_can_be_withdrawn_at_the_last_permission() {
    let (desk, host, task, at, stop) = reviewed_change();
    at_github(&desk, |one| one["draft"] = false.into());
    host.tap(&format!("{at}/look"), &json!({}));
    let now = host.get(&format!("{at}/review-merge"));
    stop.on();
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":text(&now["shown"])}),
    );
    stop.until_there();
    let page = host.get(&at);
    let number = &page["mergeOffer"]["withdraw"];
    assert!(number.is_number(), "{}", page["mergeOffer"]);
    host.tap(
        &format!("{at}/withdraw-merge"),
        &json!({"taskId":task,"number":number}),
    );
    stop.go_on();
    host.tap(&format!("{at}/look"), &json!({}));
    host.stop();
    assert_eq!(desk.merges(), 0);
    assert_eq!(
        desk.place.rows("SELECT ended FROM merge_yes"),
        ["withdrawn"]
    );
}

#[test]
fn a_failed_confirmation_does_not_repeat_and_can_be_withdrawn() {
    for failure in ["kind-breaks", "kind-refuse"] {
        let (desk, host, task, at, _) = reviewed_change();
        at_github(&desk, |one| one["draft"] = false.into());
        host.tap(&format!("{at}/look"), &json!({}));
        let now = host.get(&format!("{at}/review-merge"));
        desk.set(failure, true);
        host.tap(
            &format!("{at}/confirm-merge"),
            &json!({"shown":text(&now["shown"])}),
        );
        until("the failed attempt is recorded", || {
            !desk
                .place
                .rows("SELECT id FROM artifact_actions WHERE action='merge' AND state='refused'")
                .is_empty()
        });
        let page = host.tap(&format!("{at}/look"), &json!({}));
        let offer = &page["mergeOffer"];
        assert!(
            text(&offer["waiting"]).contains("could not go through"),
            "{failure}: {offer}"
        );
        let number = &offer["withdraw"];
        assert!(number.is_number(), "{failure}: {offer}");
        host.tap(
            &format!("{at}/withdraw-merge"),
            &json!({"taskId":task,"number":number}),
        );
        host.stop();
        assert_eq!(desk.merges(), 0);
        assert_eq!(
            desk.place.rows("SELECT ended FROM merge_yes"),
            ["withdrawn"]
        );
        assert_eq!(desk.asked("act").len(), 1);
    }
}

#[test]
fn only_a_known_exit_from_the_merge_queue_allows_a_new_confirmation() {
    let (desk, host, task, at, _) = reviewed_change();
    desk.set("kind-queue", true);
    let review = format!("{at}/review-merge");
    let path = format!("{at}/confirm-merge");
    let before = host.get(&review);
    host.tap(&path, &json!({"shown":before["shown"]}));
    until("entered the queue", || desk.merges() == 1);
    let page = host.tap(&format!("{at}/look"), &json!({}));
    assert!(page["mergeOffer"]["waiting"].is_string(), "{page}");
    assert!(page["mergeOffer"]["withdraw"].is_null());
    assert_eq!(
        host.refused(
            &format!("{at}/withdraw-merge"),
            &json!({"taskId":task,"number":1})
        )
        .0,
        409
    );
    assert_eq!(desk.place
        .rows("UPDATE action_requests SET state='no_answer', why='unknown' WHERE name='merge' RETURNING name"), ["merge"]);
    assert!(host.get(&at)["mergeOffer"]["waiting"].is_string());
    assert_eq!(desk.merges(), 1);
    at_github(&desk, |one| one["in_queue"] = false.into());
    let after = host.tap(&format!("{at}/look"), &json!({}));
    assert!(after["mergeOffer"]["waiting"].is_null(), "{after}");
    assert!(text(&after["mergeOffer"]["notice"]).contains("left the queue"));
    assert_eq!(desk.merges(), 1);
    assert_eq!(
        host.refused(&path, &json!({"shown":before["shown"]})).0,
        409
    );
    let again = host.get(&review);
    desk.set("kind-queue", false);
    host.tap(&path, &json!({"shown":again["shown"]}));
    until("the new confirmation merges", || desk.merges() == 2);
    host.stop();
    assert_eq!(desk.merges(), 2);
}

#[test]
fn agreeing_to_a_draft_without_checks_names_both_effects_before_it_merges() {
    let (desk, host, task, at, _) = reviewed_with(&[]);
    host.accept(&task, "Review", true);
    at_github(&desk, |one| one["checks"] = "none".into());
    host.tap(&format!("{at}/look"), &json!({}));
    let review = host.get(&format!("{at}/review-merge"));
    let accepts = text(&review["acceptance"]);
    assert!(
        accepts.contains("Already accepted") && accepts.contains("ready"),
        "{accepts}"
    );
    assert!(text(&review["checks"]).contains("no checks"), "{review}");
    assert_eq!(desk.merges(), 0);
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":review["shown"]}),
    );
    until("the confirmed change with no checks merges", || {
        desk.merges() == 1
    });
    host.stop();
    assert_eq!(desk.read("make_readys").lines().count(), 1);
    assert_eq!(desk.merges(), 1);
}

fn automatic_merge(host: &Orchard, task: &str, approvals: i64) {
    let name = "orchard/pull-request";
    let shown = kind(host, name)["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "merge")
        .unwrap()["shown"]
        .clone();
    let project = text(&host.task(task)["projectId"]).to_owned();
    host.tap(
        &format!("/api/projects/{project}/rules"),
        &json!({
            "kindId":name, "action":"merge", "who":"by_itself", "number":0, "shown":shown,
            "conditions":[{"field":"approvals","atLeast":approvals}],
            "input":[{"name":"method","is":"squash"},{"name":"base","is":"main"}]
        }),
    );
}

#[test]
fn a_confirmation_names_and_binds_the_rule_freed_by_acceptance() {
    let (desk, host, task, at, stop) = reviewed_change();
    host.accept(&task, "Review", true);
    let one = phase(&host.task(&task), "Review").clone();
    host.tap(&format!("/api/phases/{}/reopen", text(&one["id"])), &json!({
        "resultId": one["result"]["id"], "publication": one["result"]["publication"], "undoes": [], "closes": [], "saves": [], "note": "Check again.",
    }));
    until("the last reviewer has stopped", || {
        !desk.place.rows(&format!("SELECT w.phase FROM workers w JOIN runs r USING(space,phase,generation) WHERE w.phase='{}' AND w.stopped=1 AND r.aside_files IS NOT NULL", text(&one["id"]))).is_empty()
    });
    host.resume(&task, "Review");
    host.until_status(&task, "Review", "result");
    host.until(&task, "Review", checks_ended);
    automatic_merge(&host, &task, 2);
    at_github(&desk, |one| {
        one["draft"] = false.into();
        one["extra"] = json!({"reviews_awaited":1});
    });
    let page = host.tap(&format!("{at}/look"), &json!({}));
    host.tap(
        &format!("{at}/after-draft"),
        &json!({"version":page["version"],"again":0,"byItself":page["afterDraft"]["byItself"]}),
    );
    let held = host.tap(&format!("{at}/hold"), &json!({}));
    let review = format!("{at}/review-merge");
    let path = format!("{at}/confirm-merge");
    let before = host.get(&review);
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":held["hold"]["own"]["number"],"afterHold":held["hold"]["afterHold"]}),
    );
    let page = host.tap(&format!("{at}/look"), &json!({}));
    let ordinary = host.task(&task)["afterAcceptance"]["onlyAccept"].clone();
    assert_eq!(
        ordinary[0]["fact"]["then"][0]["action"], "merge",
        "{ordinary} {page}"
    );
    let now = host.get(&review);
    let says = text(&now["acceptance"]);
    assert!(
        says.contains(text(&ordinary[0]["says"])) && says.contains("Withdrawing"),
        "{says}"
    );
    assert_eq!(
        host.refused(&path, &json!({"shown":before["shown"]})).0,
        409
    );
    assert!(desk.place.rows("SELECT number FROM merge_yes").is_empty());
    stop.on();
    let page = host.tap(&path, &json!({"shown":now["shown"]}));
    stop.until_there();
    host.tap(
        &format!("{at}/withdraw-merge"),
        &json!({"taskId":task,"number":page["mergeOffer"]["withdraw"]}),
    );
    stop.go_on();
    at_github(&desk, |one| one["extra"] = json!({"approvals":2}));
    until("the independent rule merges the accepted result", || {
        host.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
    host.stop();
    assert_eq!(desk.read("by-rule").trim(), "merge");
    assert_eq!(desk.merges(), 1);
}

#[test]
fn unlinking_ends_the_confirmation_and_keeps_the_outcome_of_any_send() {
    for sent in [false, true] {
        let (desk, host, task, at, stop) = reviewed_change();
        at_github(&desk, |one| one["draft"] = false.into());
        let page = host.tap(&format!("{at}/look"), &json!({}));
        let review = host.get(&format!("{at}/review-merge"));
        if sent {
            desk.set("kind-wait", true);
        } else {
            stop.on();
        }
        host.tap(
            &format!("{at}/confirm-merge"),
            &json!({"shown":review["shown"]}),
        );
        if sent {
            until("the request is out", || {
                desk.github.join("kind-done").exists()
            });
        } else {
            stop.until_there();
        }
        take_off(&host, &page["links"][0]);
        assert_eq!(
            desk.place
                .rows("SELECT coalesce(ended,'open') FROM merge_yes"),
            ["unlinked"]
        );
        if sent {
            host.stop_with("-KILL");
            desk.set("kind-wait", false);
            let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
            until("recovery finds the answer on the original task", || {
                host.task(&task)["mergeHistory"][0]
                    .as_str()
                    .is_some_and(|s| s.contains("#7") && s.contains("merged"))
            });
            assert!(!desk.asked("did_it").is_empty());
            host.stop();
        } else {
            stop.go_on();
            let after = host.tap(&format!("{at}/look"), &json!({}));
            assert!(after["mergeOffer"].is_null(), "{}", after["mergeOffer"]);
            assert!(
                host.task(&task)["mergeHistory"][0]
                    .as_str()
                    .is_some_and(|s| s.contains("stopped"))
            );
            host.stop();
        }
        assert_eq!(desk.merges(), usize::from(sent));
    }
}

#[test]
fn a_merge_review_says_what_the_tap_can_do() {
    for accepted in [false, true] {
        for rule in [false, true] {
            let (desk, host, task, at, _) = reviewed_change();
            if accepted {
                host.accept(&task, "Review", true);
            }
            if rule {
                automatic_merge(&host, &task, 2);
            }
            let review = format!("{at}/review-merge");
            let path = format!("{at}/confirm-merge");
            let look = format!("{at}/look");
            let mut seen = Value::Null;
            for held in [false, true] {
                if held {
                    host.tap(&format!("{at}/hold"), &json!({}));
                }
                for draft in [true, false] {
                    for queued in [true, false] {
                        at_github(&desk, |one| {
                            one["draft"] = draft.into();
                            one["in_queue"] = queued.into();
                            one["extra"] = json!({"reviews_awaited":1});
                        });
                        let page = host.tap(&look, &json!({}));
                        if rule
                            && !draft
                            && !queued
                            && page["afterDraft"].is_object()
                            && page["afterDraft"]["still"] == false
                        {
                            host.tap(&format!("{at}/after-draft"), &json!({"version":page["version"],"reading":page["reading"],"again":page["afterDraft"]["again"],"byItself":page["afterDraft"]["byItself"]}));
                        }
                        for (state, label, can) in [
                            ("none", "no checks", true),
                            ("running", "pending", false),
                            ("fail", "failed", false),
                            ("unknown", "incomplete", false),
                            ("pass", "passed", true),
                        ] {
                            if state == "none" {
                                desk.place.rows("INSERT OR REPLACE INTO task_checks(space,task,checks) SELECT space,id,'[]' FROM tasks");
                            } else {
                                desk.place.rows("DELETE FROM task_checks");
                                desk.place
                                    .rows(&format!("UPDATE checks SET state='{state}'"));
                            }
                            let now = host.get(&review);
                            let says = text(&now["acceptance"]);
                            assert!(text(&now["checks"]).contains(label), "{state}: {now}");
                            assert_eq!(now["hold"].is_string(), held, "{now}");
                            assert_eq!(now["shown"].is_string(), can && !queued, "{now}");
                            if queued {
                                assert!(says.contains("already underway"), "{now}");
                            } else {
                                assert_eq!(says.contains("Already accepted"), accepted, "{now}");
                                assert_eq!(says.contains("makes the draft ready"), draft, "{now}");
                                if !accepted {
                                    let ordinary =
                                        host.task(&task)["afterAcceptance"]["onlyAccept"].clone();
                                    let freed = ordinary.as_array().unwrap().iter().any(|effect| {
                                        !effect["fact"]["then"].as_array().unwrap().is_empty()
                                    });
                                    assert_eq!(
                                        says.contains("does not stop that rule"),
                                        freed,
                                        "{ordinary} {now}"
                                    );
                                }
                            }
                            if can && !queued {
                                seen = now["shown"].clone();
                            } else if !seen.is_null() && state == "fail" {
                                assert_eq!(host.refused(&path, &json!({"shown":seen})).0, 409);
                            }
                        }
                    }
                }
            }
            let page = host.tap(&path, &json!({"shown":seen}));
            assert!(page["mergeOffer"]["withdraw"].is_number(), "{page}");
            let phase = phase(&host.task(&task), "Review").clone();
            assert_eq!(phase["status"], "done");
            assert_eq!(
                desk.place.rows(&format!(
                    "SELECT decision FROM results WHERE id='{}'",
                    text(&phase["result"]["id"])
                )),
                ["accepted"]
            );
            assert_eq!(desk.merges(), 0);
            take_off(&host, &page["links"][0]);
            assert_eq!(host.try_get(&review).unwrap().0, 409);
            assert_eq!(host.refused(&path, &json!({"shown":seen})).0, 409);
            let held = host.get(&at);
            host.tap(&format!("{at}/hold/end"), &json!({"number":held["hold"]["own"]["number"],"afterHold":held["hold"]["afterHold"]}));
            host.tap(&look, &json!({}));
            host.stop();
            assert_eq!(desk.merges(), 0);
            assert!(desk.read("make_readys").is_empty());
        }
    }
}

#[test]
fn confirming_a_merge_reads_the_flag_again_even_at_the_same_share() {
    let desk = Desk::new();
    follows_its_branch(&desk.there, &desk.github);
    works(&desk, "", None);
    places::add_places(&desk.place);
    let file = desk.place.path("flags.json");
    let shop = desk.place.path("shop.json");
    fs::write(&shop, json!({"version":"release","has":[]}).to_string()).unwrap();
    let choose = |key: &str| {
        let menu = json!({"state":"ENABLED","variants":{"new":true,"classic":false},
            "defaultVariant":"classic","targeting":{"fractional":[{"var":key},["new",25],["classic",75]]}});
        fs::write(&file, json!({"flags":{"menu":menu}}).to_string()).unwrap();
    };
    choose("targetingKey");
    let (host, _) = reviewing(&desk);
    let flag = "orchard/flag-file";
    agree_to(&host, flag);
    agree_to(&host, places::PLACE);
    let project = project(&host, &desk, PASSES);
    let design = format!(
        "{DESIGN}\n```behind\nflag: {}#menu\nvariant: new\nruns in: {}\n```",
        file.display(),
        shop.display()
    );
    let task = host.draft_task(&project, "Alarms", SMALL_CHANGE, &design);
    let found = host.get(&format!(
        "/api/artifacts/find?text={}%23menu",
        file.display()
    ));
    host.tap("/api/artifacts", &json!({"kindId":flag,"theirs":found["found"][0]["theirs"],"taskId":task,"role":"Flag","wants":[]}));
    places::link_place(&host, shop.to_str().unwrap(), &task);
    let mut body = yes(&host, &task);
    body["behind"] = host.task(&task)["behind"]["shown"].clone();
    host.tap(&approve(&task), &body);
    let result = hands_in(&host, &task);
    until("the draft and its link", || {
        let page = host.task(&task);
        let sent = &page["pullRequest"];
        sent["state"] == "opened"
            && sent["work"] == result["commit"]
            && sent["artifactId"].is_string()
    });
    let page = host.task(&task);
    let sent = &page["pullRequest"];
    let artifacts = page["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 3);
    assert!(
        artifacts
            .iter()
            .any(|a| a["artifact"]["id"] == sent["artifactId"])
    );
    assert_eq!(sent["draft"], true);
    assert_eq!(sent["resultId"], result["id"]);
    assert_eq!(desk.head(text(&sent["branch"])), sent["commit"]);
    assert_eq!(desk.branches(), 1);
    host.accept(&task, "Implement", true);
    host.start_phase(&task, "Verify");
    host.until_status(&task, "Verify", "result");
    host.accept(&task, "Verify", true);
    host.start_phase(&task, "Review");
    host.until_status(&task, "Review", "result");
    host.until(&task, "Review", checks_ended);
    let at = format!("/api/artifacts/{}", text(&sent["artifactId"]));
    host.tap(&format!("{at}/look"), &json!({}));
    let review = || host.get(&format!("{at}/review-merge"));
    let old = review();
    assert!(text(&old["acceptance"]).contains("25%"), "{old}");
    choose("account");
    let path = format!("{at}/confirm-merge");
    assert_eq!(host.refused(&path, &json!({"shown":old["shown"]})).0, 409);
    assert_eq!(phase(&host.task(&task), "Review")["status"], "result");
    assert_eq!(desk.merges(), 0);
    let now = review();
    assert_eq!(now["acceptance"], old["acceptance"]);
    assert_ne!(now["shown"], old["shown"]);
    host.tap(&path, &json!({"shown":now["shown"]}));
    until("one merge", || desk.merges() == 1);
    host.stop();
}

/// The owner confirmed the merge during a pause. The head moves and comes back.
#[test]
fn resume_leaves_out_a_confirmation_ended_by_another_head() {
    let (desk, host, task, at, _) = reviewed_change();
    let project = text(&host.task(&task)["projectId"]).to_owned();
    pause(&host, &project);
    let shown = host.get(&format!("{at}/review-merge"));
    host.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":text(&shown["shown"])}),
    );
    let actions = || host.get(&format!("/api/projects/{project}/pause"))["actions"].clone();
    let page = actions();
    assert_eq!(page[0]["taskId"], task);
    assert!(text(&page[0]["says"]).contains("mark ready and then merge"));
    let mut was = Value::Null;
    at_github(&desk, |one| {
        was = one["head"]["sha"].clone();
        one["head"]["sha"] = "1".repeat(40).into();
    });
    host.tap(&format!("{at}/look"), &json!({}));
    assert_eq!(desk.place.rows("SELECT ended FROM merge_yes"), ["head"]);
    assert!(actions().is_null());
    go_on(&host, &project);
    at_github(&desk, |one| one["head"]["sha"] = was.clone());
    host.tap(&format!("{at}/look"), &json!({}));
    host.stop();
    assert_eq!(desk.place.rows("SELECT ended FROM merge_yes"), ["head"]);
    assert!(desk.read("make_readys").is_empty());
    assert_eq!(desk.merges(), 0);
}

#[test]
fn an_update_to_a_draft_waits_for_the_place() {
    for reserved in [false, true] {
        let (desk, orchard, project, hold) = held("create pushes");
        let task = drafts(&orchard, &project, "Alarms");
        let first = has(&desk, &orchard, &task, &hands_in(&orchard, &task));
        let at = format!("/api/artifacts/{}", text(&first["artifactId"]));
        let moved = || {
            desk.place
                .sql("UPDATE artifacts SET place_before='github.com/old/timer'")
        };
        if reserved {
            hold.on();
        } else {
            moved();
        }
        let work = again(&orchard, &task, "Quieter.");
        if reserved {
            hold.until_there();
            moved();
            hold.go_on();
            until("the update stopped", || {
                desk.place
                    .number("SELECT count(*) FROM sendings WHERE state='half' AND stopped>0")
                    == Some(1)
            });
        } else {
            orchard.until(&task, "Implement", checks_ended);
            assert_eq!(desk.place.number("SELECT count(*) FROM sendings"), Some(1));
        }
        assert_eq!(desk.head(text(&first["branch"])), first["commit"]);
        let page = orchard.get(&at);
        assert_eq!(page["byItself"][0]["action"], "update_draft");
        orchard.tap(
            &format!("{at}/place"),
            &json!({"place":page["place"],"byItself":page["byItself"]}),
        );
        let second = has(&desk, &orchard, &task, &work);
        assert_ne!(second["commit"], first["commit"]);
        assert_eq!(desk.asked("create").len(), 1);
        orchard.stop();
    }
}
