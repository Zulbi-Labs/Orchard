// Guards rights, tap, data: a tap starts what it approved, once and nothing more
// Runs with: start
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! One yes is enough. The owner approves a design and its phases start, one after the other. They answer
//! a question or send a result back, and the same phase goes on. They accept the last result, and its
//! pull request opens. Nobody taps a second time, and nothing happens twice.

mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod sending;

use std::{thread, time::Duration};

use program::*;
use sending::{ended, made_up_github, send_all};
use serde_json::{Value, json};

const WORKS: &str = r#"
call take_messages {}
write notes.md New cases live beside the code.
call finish_phase {"summary": "Done", "gaps": [], "handled": "$ids"}
finish
"#;
const READS: &str = r#"
call take_messages {}
call finish_phase {"summary": "Read it", "gaps": [], "handled": "$ids"}
finish
"#;
fn scripts(place: &Place) {
    place.script("implement", WORKS);
    place.script("verify", READS);
    place.script("review", CLEAR);
}

/// A task whose design nobody approved yet.
fn new_task(orchard: &Orchard, project: &str) -> Value {
    let task = json!({
        "title": "Quiet hours", "outcome": "At night nothing rings.",
        "workflow": SMALL_CHANGE, "fingerprint": orchard.fingerprint(SMALL_CHANGE),
        "design": DESIGN,
    });
    orchard.tap(&format!("/api/projects/{project}/tasks"), &task)
}

/// “Approve and start”, for everything that is not accepted yet.
fn approve_and_start(orchard: &Orchard, task: &Value) -> (String, Value) {
    let mut body = approval(task);
    let phases = task["phaseDetails"].as_array().unwrap().iter();
    let phases: Vec<_> = (phases.filter(|phase| phase["status"] != "done"))
        .map(|phase| text(&phase["name"]))
        .collect();
    let before = task.get("startsBefore").cloned();
    body["requestId"] = new_id().into();
    body["startsItself"] = json!({
        "accountId": STAND_IN, "signedIn": orchard.signed_in(STAND_IN),
        "phases": seen_phases(task, &phases), "startsFrom": orchard.starts_from(task),
        "before": before.unwrap_or_else(|| json!({ "number": 0, "holds": false })), "keep": true,
    });
    (format!("/api/tasks/{}/approve", id(task)), body)
}

const SPENDS: &str = "/api/accounts/stand-in/budget";

/// Allowing the stand-in without a limit, for the work that is on screen.
fn allow(shown: &Value) -> Value {
    let starts = shown["starts"].as_array().unwrap().iter();
    let starts =
        starts.map(|one| json!({ "phaseId": one["phaseId"], "approval": one["approval"] }));
    let goes_on = shown["goesOn"].as_array().unwrap().iter();
    let goes_on = goes_on
        .map(|one| json!({ "phaseId": one["phaseId"], "generation": one["generation"] }))
        .collect::<Vec<_>>();
    json!({ "budget": "no_limit", "was": "not_set", "starts": starts.collect::<Vec<_>>(), "goesOn": goes_on, "later": shown["later"] })
}

/// The same tap from a page that shows this pause.
fn in_the_pause(
    number: &Value,
    task: &Value,
    (path, mut body): (String, Value),
) -> (String, Value) {
    for part in ["startsItself", "continues"] {
        if body.get(part).is_some() {
            body[part]["pause"] = number.clone();
            body[part]["pace"] = task["pace"].clone();
        }
    }
    (path, body)
}

fn id(task: &Value) -> &str {
    text(&task["id"])
}

fn ran(task: &Value, name: &str) -> i64 {
    phase(task, name)["run"]["generation"].as_i64().unwrap_or(0)
}

/// It asked, and now its script would finish.
fn until_it_asks(orchard: &Orchard, place: &Place, task: &str) -> Value {
    place.script("implement", ASKS);
    orchard.start_phase(task, "Implement");
    let asks = orchard.until_status(task, "Implement", "asks");
    scripts(place);
    asks
}

/// Orchard looks for what may start at every change. One of these would do it.
fn stays_with(orchard: &Orchard, project: &str, task: &str, runs: i64) {
    for _ in 0..2 {
        new_task(orchard, project);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(ran(&orchard.task(task), "Implement"), runs);
    }
}

#[test]
fn from_the_design_to_the_last_phase_nobody_taps_to_start() {
    let place = Place::new();
    scripts(&place);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = new_task(&orchard, &project);
    // Two screens at once. Only one of them approves.
    let taps = [(); 2].map(|()| approve_and_start(&orchard, &task));
    let statuses = thread::scope(|scope| {
        let taps = taps.each_ref().map(|(path, body)| {
            let orchard = &orchard;
            scope.spawn(move || orchard.try_tap(path, body).unwrap().0)
        });
        let mut statuses = taps.map(|tap| tap.join().unwrap());
        statuses.sort_unstable();
        statuses
    });
    assert_eq!(statuses, [200, 409]);

    // Nobody decided what the account may spend. The yes is kept, and the owner reads what is missing.
    let id = id(&task);
    let stuck = || orchard.task(id)["startsItself"]["stuck"].clone();
    while stuck().is_null() {
        thread::sleep(Duration::from_millis(40));
    }
    assert_eq!(
        stuck(),
        "Implement. Decide first what Stand-in may spend. Until then nothing starts by itself on it."
    );
    // Another default for new tasks changes nothing of what the owner approved, neither now nor at its runs.
    let default = format!("/api/projects/{project}/agent");
    let (was, other) = (
        json!({ "accountId": STAND_IN }),
        json!({ "accountId": STAND_IN, "asks": { "effort": "high" } }),
    );
    let approved = orchard.task(id)["startsItself"].clone();
    orchard.tap(&default, &json!({ "was": was, "agent": other }));
    assert_eq!(orchard.task(id)["startsItself"], approved);
    let shown = orchard.get(SPENDS);
    let first = &shown["starts"][0];
    assert_eq!(
        (&first["taskId"], &first["name"], &first["accountId"]),
        (&json!(id), &json!("Implement"), &json!(STAND_IN))
    );
    assert_eq!(first.get("detail"), None, "only the budget holds it");
    orchard.tap(SPENDS, &allow(&shown));
    let names = task["phases"].as_array().unwrap().iter();
    for name in names.map(|phase| text(&phase["name"])) {
        orchard.until_status(id, name, "result");
        orchard.accept(id, name, true);
    }
    let done = orchard.task(id);
    assert_eq!(done["stage"], "on_its_way");
    for phase in done["phaseDetails"].as_array().unwrap() {
        assert_eq!(phase["run"]["generation"], 1, "{phase:#}");
        assert_eq!(phase["run"].get("asks"), None, "the new default: {phase:#}");
    }
    assert_eq!(done["startsItself"], Value::Null);
    orchard.tap(&default, &json!({ "was": other, "agent": was }));
    // It asked once which agent works here.
    let agent = |orchard: &Orchard| orchard.get("/api/projects")[0]["agent"].clone();
    assert_eq!(agent(&orchard), json!({ "accountId": STAND_IN }));

    // The owner changes it there, for what is on screen. A yes elsewhere never does.
    let path = format!("/api/projects/{project}/agent");
    assert_eq!(orchard.refused(&path, &json!({})).0, 409);
    orchard.tap(&path, &json!({ "was": agent(&orchard) }));
    assert_eq!(agent(&orchard), Value::Null);
    let other = json!({ "accountId": STAND_IN, "asks": { "effort": "high" } });
    orchard.tap(&path, &json!({ "agent": other }));
    let (path, body) = approve_and_start(&orchard, &new_task(&orchard, &project));
    orchard.tap(&path, &body);
    assert_eq!(agent(&orchard), other);
    orchard.stop();
}

/// The Lead's list, of three tasks. It says nothing about who starts what. The second task waits for
/// the design of the third one, which is a draft.
fn a_list(orchard: &Orchard, place: &Place, lead: &Value, project: &str) -> Value {
    let line = |key: &str, waits: Value, accept: bool| {
        json!({
            "key": key, "title": key, "outcome": "At night nothing rings.",
            "workflow": SMALL_CHANGE, "waits": waits,
            "design": { "text": DESIGN, "accept": accept },
        })
    };
    let waits = json!([{ "onNew": "draft", "until": "design_approved", "why": "It says how." }]);
    let tasks = json!([
        line("free", json!([]), true),
        line("held", waits, true),
        line("draft", json!([]), false),
    ]);
    let list = json!({ "why": "Nights are loud.", "tasks": tasks });
    call(place, lead, "propose_tasks", &list).unwrap();
    orchard.get(&format!("/api/projects/{project}/proposals"))[0].clone()
}

/// The owner accepts it, and these lines start with the usual agent of the project.
fn accept_and_start(orchard: &Orchard, list: &Value, keys: &[&str], agent: &Value) -> Value {
    let start = |key: &&str| {
        json!({
            "key": key, "accountId": STAND_IN, "kind": "stand_in",
            "signedIn": orchard.signed_in(STAND_IN),
        })
    };
    let mut body = json!({
        "requestId": new_id(), "proposal": list["number"], "base": list["base"],
        "flags": list["flags"], "startsFrom": orchard.starts_from(list),
        "starts": Vec::from_iter(keys.iter().map(start)),
    });
    if !keys.is_empty() {
        body["usual"] = match agent {
            Value::Null => json!({}),
            agent => json!({ "agent": agent }),
        };
    }
    body
}

/// A project whose Lead works on a wish, so that it can send lists.
fn with_a_lead(place: &Place) -> (Orchard, String, Value) {
    scripts(place);
    place.script("lead", "hang\n");
    let orchard = Orchard::start(place);
    let project = orchard.add_project_with(place, &json!([]));
    orchard.add_lead(&project);
    let wish = json!({
        "text": "Make the nights quiet.", "accountId": STAND_IN,
        "signedIn": orchard.signed_in(STAND_IN), "generation": 0, "working": false, "newest": 0,
    });
    orchard.tap(&format!("/api/projects/{project}/lead/messages"), &wish);
    let runs = "SELECT phase FROM runs JOIN phases ON id=phase WHERE task IS NULL";
    loop {
        if let Some(phase) = place.rows(runs).pop() {
            let lead = json!({ "id": phase, "run": { "generation": 1 } });
            return (orchard, project, lead);
        }
        thread::sleep(Duration::from_millis(40));
    }
}

/// The tasks that an accepted list became, in its order.
fn made(lists: &Value) -> Vec<String> {
    let tasks = lists[0]["tasks"].as_array().unwrap().iter();
    tasks.map(|line| text(&line["taskId"]).to_owned()).collect()
}

/// What of these tasks needs the owner, by the names in the list.
fn needs(orchard: &Orchard, tasks: &[&str; 3]) -> Vec<(&'static str, String)> {
    let inbox = orchard.get("/api/inbox");
    let items = inbox["items"].as_array().unwrap().iter();
    let items = items.filter(|item| item["section"] == "needs_you");
    let mut needs: Vec<_> = items
        .filter_map(|item| {
            let place = tasks.iter().position(|task| item["taskId"] == *task)?;
            let name = ["free", "held", "draft"][place];
            Some((name, text(&item["kind"]).to_owned()))
        })
        .collect();
    needs.sort();
    needs
}

fn approve_draft(orchard: &Orchard, draft: &str, starts: Option<&str>) {
    let path = format!("/api/tasks/{draft}/approve");
    let mut design = approval(&orchard.task(draft));
    let plan = approval_preview(orchard, draft, &design);
    let effects = &plan["effects"];
    if let Some(held) = starts {
        let task = orchard.task(held);
        let step = id(phase(&task, "Implement"));
        assert_eq!(effects.as_array().unwrap().len(), 1, "{plan}");
        assert_eq!(effects[0]["says"], "“held” may start Implement.");
        let fact = &effects[0]["fact"];
        assert_eq!(fact["kind"], "start");
        assert!(text(&fact["target"]).starts_with(&format!("{step}@")));
        assert_eq!(orchard.refused(&path, &design).0, 409);
        assert_eq!(ran(&orchard.task(held), "Implement"), 0);
        design["effects"] = json!([fact]);
    } else {
        assert_eq!(effects, &json!([]), "{plan}");
    }
    orchard.tap(&path, &design);
}

/// The tap on a list approves designs, so it can let their work start too, also where the Lead said
/// nothing about it. Whatever starts later waits under Needs you as soon as it can start, and no sooner.
#[test]
fn a_list_starts_what_its_tap_approved_or_waits_until_it_is_ready() {
    let place = Place::new();
    let (orchard, project, lead) = with_a_lead(&place);
    let at = |rest: &str| format!("/api/projects/{project}/{rest}");
    let accept = at("proposals/accept");
    let row = |name: &'static str, kind: &str| (name, kind.to_owned());

    // “Accept, start later” starts nothing and pauses nothing.
    let list = a_list(&orchard, &place, &lead, &project);
    let every = json!({ "phases": ["Implement", "Verify", "Review"] });
    let starts = |line: usize| list["tasks"][line]["starts"].clone();
    assert_eq!([0, 1, 2].map(starts), [every.clone(), every, Value::Null]);
    let later = accept_and_start(&orchard, &list, &[], &Value::Null);
    let tasks = made(&orchard.tap(&accept, &later));
    let [free, held, draft] = [0, 1, 2].map(|n| &*tasks[n]);
    let names = [free, held, draft];
    let first = [row("draft", "approve_design"), row("free", "start")];
    assert_eq!(needs(&orchard, &names), first, "the held one still waits");
    approve_draft(&orchard, draft, None);
    let ready = ["draft", "free", "held"].map(|name| row(name, "start"));
    assert_eq!(needs(&orchard, &names), ready);
    stays_with(&orchard, &project, free, 0);

    // “Accept and start when ready”, with an agent that the project has only since then, is refused.
    let list = a_list(&orchard, &place, &lead, &project);
    let both = ["free", "held"];
    let old = accept_and_start(&orchard, &list, &both, &Value::Null);
    let agent = json!({ "accountId": STAND_IN });
    orchard.tap(&at("agent"), &json!({ "agent": agent }));
    let (status, said) = orchard.refused(&accept, &old);
    assert!(
        status == 409 && said.starts_with("This has changed"),
        "{said}"
    );
    // Nor can any page let the draft start.
    let more = accept_and_start(&orchard, &list, &["draft"], &agent);
    let (status, said) = orchard.refused(&accept, &more);
    let why = "“draft” cannot start by itself";
    assert!(status == 422 && said.contains(why), "{status}: {said}");
    let lists = orchard.get(&at("proposals"));
    assert_eq!(lists[0]["state"], "open", "nothing was created");

    let now = accept_and_start(&orchard, &list, &both, &agent);
    let done = orchard.tap(&accept, &now);
    assert_eq!(done[0]["tasks"][0]["starts"]["accountId"], STAND_IN);
    let tasks = made(&done);
    let [free, held, draft] = [0, 1, 2].map(|n| &*tasks[n]);
    let again = orchard.tap(&accept, &now);
    assert_eq!(made(&again), tasks);
    for name in ["Implement", "Verify", "Review"] {
        orchard.until_status(free, name, "result");
        orchard.accept(free, name, true);
    }
    let names = [free, held, draft];
    assert_eq!(needs(&orchard, &names), [row("draft", "approve_design")]);
    assert_eq!(ran(&orchard.task(held), "Implement"), 0);
    // Its design was all that the second one waited for. The third one asks first, as nobody let it start.
    approve_draft(&orchard, draft, Some(held));
    orchard.until_status(held, "Implement", "result");
    let rows = [row("draft", "start"), row("held", "result")];
    assert_eq!(needs(&orchard, &names), rows);
    for (task, runs) in [(free, 1), (held, 1), (draft, 0)] {
        assert_eq!(ran(&orchard.task(task), "Implement"), runs);
    }
    orchard.stop();
}

/// The owner leaves one task out. It is never created, the others are as with the whole list, and the
/// Lead hears which one it was.
#[test]
fn what_the_owner_leaves_out_is_no_task_and_the_lead_hears_it() {
    let place = Place::new();
    let (orchard, project, lead) = with_a_lead(&place);
    let at = |rest: &str| format!("/api/projects/{project}/{rest}");
    let agent = json!({ "accountId": STAND_IN });
    orchard.tap(&at("agent"), &json!({ "agent": agent }));
    let list = a_list(&orchard, &place, &lead, &project);
    assert_eq!(list["tasks"][1]["waits"][0]["until"], "design_approved");
    let accept = at("proposals/accept");
    let without = |leaves: Value, starts: &[&str]| {
        let mut body = accept_and_start(&orchard, &list, starts, &agent);
        body["leaves"] = leaves;
        body
    };
    let left = "A task that you leave out cannot start.";
    let waits = "“held” waits for “draft”, which you leave out. Leave out both, or neither.";
    let every = "Every task of the list is left out. Take one back, or decline the list.";
    let unknown = "This list has no such task, so it cannot be left out.";
    for (leaves, starts, why) in [
        (json!(["held"]), &["held"][..], left),
        (json!(["draft"]), &["free"], waits),
        (json!(["free", "held", "draft"]), &[], every),
        (json!(["else"]), &["free"], unknown),
    ] {
        let (_, said) = orchard.refused(&accept, &without(leaves, starts));
        assert!(said.ends_with(why), "{said}");
    }
    assert_eq!(orchard.get(&at("proposals"))[0]["state"], "open");

    let done = orchard.tap(&accept, &without(json!(["held"]), &["free"]));
    let lines = done[0]["tasks"].as_array().unwrap();
    assert_eq!(lines.len(), 3, "the owner still sees what they left out");
    let became = Vec::from_iter(lines.iter().map(|line| line["taskId"].is_string()));
    assert_eq!(became, [true, false, true]);
    assert_eq!(lines[1]["starts"], Value::Null);
    let free = text(&lines[0]["taskId"]);
    orchard.until_status(free, "Implement", "result");
    let titles = place.rows("SELECT title FROM tasks ORDER BY title");
    assert_eq!(titles, ["draft", "free"]);
    let plan = call(&place, &lead, "read_plan", &json!({})).unwrap();
    assert_eq!(plan["lists"][0]["leftOut"], json!(["held"]), "{plan:#}");
    orchard.stop();
}

/// What a list lets start is an approval as any other. It counts in the pause that was on screen, and
/// ends when the owner takes back what its account may spend.
#[test]
fn what_a_list_lets_start_ends_with_the_budget_of_its_account() {
    let place = Place::new();
    let (orchard, project, lead) = with_a_lead(&place);
    let at = |rest: &str| format!("/api/projects/{project}/{rest}");
    let agent = json!({ "accountId": STAND_IN });
    orchard.tap(&at("agent"), &json!({ "agent": agent }));
    let list = a_list(&orchard, &place, &lead, &project);
    let accept = at("proposals/accept");
    let mut body = accept_and_start(&orchard, &list, &["held"], &agent);
    let paused = orchard.tap(&at("pause"), &json!({ "newest": 0 }));
    let number = &paused["paused"]["number"];
    let (status, said) = orchard.refused(&accept, &body);
    assert!(status == 409, "it saw no pause: {status}: {said}");
    body["pause"] = number.clone();
    let on = json!({ "pause": number, "starts": [] });
    orchard.tap(&at("go-on"), &on);
    let (status, said) = orchard.refused(&accept, &body);
    assert!(status == 409, "it saw a pause: {status}: {said}");

    body.as_object_mut().unwrap().remove("pause");
    body["requestId"] = new_id().into();
    let tasks = made(&orchard.tap(&accept, &body));
    let [held, draft] = [1, 2].map(|n| &*tasks[n]);
    let holds = || orchard.task(held)["startsItself"]["holds"].clone();
    assert_eq!(holds(), true);
    let budget = |now: &str, was: &str| {
        let set = json!({ "budget": now, "was": was, "later": true });
        orchard.tap("/api/accounts/stand-in/budget", &set);
    };
    budget("not_set", "no_limit");
    assert_eq!(holds(), false);
    // Giving it again is no yes to this task, also when nothing else is in its way.
    budget("no_limit", "not_set");
    approve_draft(&orchard, draft, None);
    stays_with(&orchard, &project, held, 0);
    orchard.stop();
}

/// The tap that allows an account counts for the work that stood beside it. What got ready meanwhile
/// asks again.
#[test]
fn allowing_an_account_starts_what_the_page_named_and_nothing_else() {
    let place = Place::new();
    scripts(&place);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let empty = orchard.get(SPENDS);
    let nothing = |later: bool| json!({ "starts": [], "goesOn": [], "later": later });
    assert_eq!(empty, nothing(true));
    let approved = || {
        let (path, body) = approve_and_start(&orchard, &new_task(&orchard, &project));
        text(&orchard.tap(&path, &body)["id"]).to_owned()
    };
    let one = approved();
    let shown = orchard.get(SPENDS);
    let named = |shown: &Value| -> Vec<String> {
        let starts = shown["starts"].as_array().unwrap().iter();
        starts.map(|one| text(&one["taskId"]).into()).collect()
    };
    assert_eq!(named(&shown), [&*one]);
    let two = approved();
    // A page that names nothing, one from before the second yes, and one that made something up.
    let mut wrong = allow(&shown);
    wrong["starts"][0]["approval"] = json!(99);
    for old in [allow(&empty), allow(&shown), wrong] {
        let (status, said) = orchard.refused(SPENDS, &old);
        assert!(
            status == 409 && said.contains("What would start now"),
            "{said}"
        );
    }
    for task in [&one, &two] {
        stays_with(&orchard, &project, task, 0);
    }
    let shown = orchard.get(SPENDS);
    assert_eq!(named(&shown).len(), 2);
    assert!(named(&shown).contains(&one) && named(&shown).contains(&two));
    let mut tap = allow(&shown);
    tap["requestId"] = new_id().into();
    orchard.tap(SPENDS, &tap);
    for task in [&one, &two] {
        orchard.until_status(task, "Implement", "result");
    }
    assert_eq!(
        orchard.get(SPENDS),
        nothing(false),
        "nothing waits for this any more"
    );
    // Its answer was lost. The same tap again only shows what it did.
    assert_eq!(orchard.tap(SPENDS, &tap)["budget"], "no_limit");
    orchard.stop();
}

/// The yes is stored before anything starts. So the next Host starts what the last one owed, once.
#[test]
fn a_crash_between_the_yes_and_the_start_loses_and_doubles_nothing() {
    let place = Place::new();
    scripts(&place);
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let task = new_task(&orchard, &project);
    let id = id(&task);
    orchard.stop();

    let orchard = Orchard::start_and_die_at(&place, Some("approve recorded"));
    let (path, approve) = approve_and_start(&orchard, &task);
    assert_eq!(orchard.try_tap(&path, &approve), None);
    orchard.died();
    place.script("implement", ASKS);
    let orchard = Orchard::start_and_die_at(&place, Some("answer recorded"));
    let asks = orchard.until_status(id, "Implement", "asks");
    // The page never got its answer, so it sends the same tap again.
    orchard.tap(&path, &approve);
    assert_eq!(ran(&orchard.task(id), "Implement"), 1);

    scripts(&place);
    let (path, answer) = answer_and_go_on(&orchard, &asks);
    assert_eq!(orchard.try_tap(&path, &answer), None);
    orchard.died();
    let orchard = Orchard::start(&place);
    orchard.until_status(id, "Implement", "result");
    orchard.tap(&path, &answer);
    stays_with(&orchard, &project, id, 2);
    orchard.stop();
}

#[test]
fn an_answer_lets_the_same_phase_go_on_once() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let [task, other] = ["Alarms", "Bells"].map(|title| orchard.add_task(&project, title));
    let asks = until_it_asks(&orchard, &place, &task);

    // “Something else” without a word says nothing, and the question stays.
    let (path, body) = answer_and_go_on(&orchard, &asks);
    let mut silent = body.clone();
    silent["requestId"] = new_id().into();
    silent.as_object_mut().unwrap().remove("responseId");
    let (status, why) = orchard.refused(&path, &silent);
    assert_eq!(
        (
            status,
            open_question(&orchard.task(&task))["state"].as_str()
        ),
        (400, Some("open")),
        "{why}"
    );

    // Every part of it is what was on screen.
    for (part, wrong) in [
        ("accountId", json!("codex")),
        ("plan", json!(7)),
        ("newest", json!(7)),
        ("signedIn", json!("somebody else")),
        ("pause", json!(1)),
        ("asks", json!({ "effort": "high" })),
    ] {
        let mut old = body.clone();
        old["requestId"] = new_id().into();
        old["continues"][part] = wrong;
        assert_eq!(orchard.refused(&path, &old).0, 409, "{part}");
    }
    // A page that never read the project cannot say where the work starts from.
    let mut unread = body.clone();
    unread["requestId"] = new_id().into();
    let said = unread["continues"].as_object_mut().unwrap();
    assert!(said.remove("startsFrom").is_some());
    let (status, why) = orchard.refused(&path, &unread);
    assert_eq!(status, 400);
    assert!(why.contains("startsFrom"), "{why}");

    // Two screens at once. The budget that nobody set holds back only what nobody tapped.
    let mut again = body.clone();
    again["requestId"] = new_id().into();
    let statuses = thread::scope(|scope| {
        let taps = [&body, &again].map(|body| {
            let (orchard, path) = (&orchard, &path);
            scope.spawn(move || orchard.try_tap(path, body).unwrap().0)
        });
        let mut statuses = taps.map(|tap| tap.join().unwrap());
        statuses.sort_unstable();
        statuses
    });
    assert_eq!(statuses, [200, 409]);
    let shown = orchard.until_status(&task, "Implement", "result");
    assert_eq!(ran(&shown, "Implement"), 2);
    assert_eq!(
        phase(&shown, "Implement")["goesOn"],
        Value::Null,
        "it is used up"
    );
    stays_with(&orchard, &project, &task, 2);

    // A page from before only records the answer.
    let asks = until_it_asks(&orchard, &place, &other);
    let (path, mut old) = answer_and_go_on(&orchard, &asks);
    old.as_object_mut().unwrap().remove("continues");
    orchard.tap(&path, &old);
    let shown = orchard.until_status(&other, "Implement", "continue");
    assert_eq!(phase(&shown, "Implement")["goesOn"], Value::Null);
    stays_with(&orchard, &project, &other, 1);
    orchard.stop();
}

/// A page from before still offers to take the answer back. It must not say that nothing starts by itself
/// any more, because the answer started something already.
#[test]
fn an_answer_that_was_used_is_neither_used_again_nor_taken_back() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Alarms");
    let asks = until_it_asks(&orchard, &place, &task);
    // The pause holds the answer until the page showed its number.
    let pause = format!("/api/projects/{project}/pause");
    let number = orchard.tap(&pause, &json!({ "newest": 0 }))["paused"]["number"].clone();
    let (path, body) = in_the_pause(&number, &asks, answer_and_go_on(&orchard, &asks));
    orchard.tap(&path, &body);
    let answer = phase(&orchard.task(&task), "Implement")["goesOn"]["number"].clone();
    assert!(answer.is_i64(), "{answer}");
    let starts = orchard.get(&pause)["starts"].clone();
    let starts: Vec<_> = (starts.as_array().unwrap().iter())
        .map(|one| json!({ "phaseId": one["phaseId"], "approval": one["approval"] }))
        .collect();
    let go_on = format!("/api/projects/{project}/go-on");
    orchard.tap(&go_on, &json!({ "pause": number, "starts": starts }));
    let shown = orchard.until_status(&task, "Implement", "result");
    assert_eq!(phase(&shown, "Implement")["goesOn"], Value::Null);
    stays_with(&orchard, &project, &task, 2);

    let late = json!({ "number": answer });
    let (status, why) = orchard.refused(&format!("/api/tasks/{task}/ask-first"), &late);
    assert_eq!(status, 409, "{why}");
    stays_with(&orchard, &project, &task, 2);
    orchard.stop();
}

/// Whatever is in the way, the answer is kept, and the owner reads what it is.
#[test]
fn an_answer_waits_for_what_is_in_its_way() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let titles = ["Alarms", "Bells", "Chimes"];
    let [paused, spent, taken] = titles.map(|title| orchard.add_task(&project, title));
    let [_, second, _] =
        [&paused, &spent, &taken].map(|task| until_it_asks(&orchard, &place, task));
    let goes_on = |task: &str| phase(&orchard.task(task), "Implement")["goesOn"].clone();

    let pause = format!("/api/projects/{project}/pause");
    let number = orchard.tap(&pause, &json!({ "newest": 0 }))["paused"]["number"].clone();
    for task in [&paused, &taken] {
        let asks = orchard.task(task);
        let (path, body) = in_the_pause(&number, &asks, answer_and_go_on(&orchard, &asks));
        orchard.tap(&path, &body);
    }
    assert_eq!(
        goes_on(&paused)["says"],
        "It goes on once the project does."
    );
    stays_with(&orchard, &project, &paused, 1);
    assert_eq!(
        goes_on(&paused)["stuck"],
        Value::Null,
        "a pause asks nobody"
    );
    // The owner can take it back, and then it is a tap on Continue again.
    let ask = json!({ "number": goes_on(&taken)["number"] });
    orchard.tap(&format!("/api/tasks/{taken}/ask-first"), &ask);
    assert_eq!(goes_on(&taken)["holds"], false);
    // The tap that ends the pause names what starts then.
    let starts = orchard.get(&pause)["starts"].clone();
    let go_on = format!("/api/projects/{project}/go-on");
    let named = |starts: &Value| {
        let starts = starts.as_array().unwrap().iter();
        let seen = |one: &Value| json!({ "phaseId": one["phaseId"], "approval": one["approval"] });
        starts.map(seen).collect::<Vec<_>>()
    };
    assert_eq!(named(&starts).len(), 1);
    assert_eq!(
        orchard
            .refused(&go_on, &json!({ "pause": number, "starts": [] }))
            .0,
        409
    );
    orchard.tap(
        &go_on,
        &json!({ "pause": number, "starts": named(&starts) }),
    );
    let shown = orchard.until_status(&paused, "Implement", "result");
    assert_eq!(ran(&shown, "Implement"), 2);

    place.sql("UPDATE accounts SET budget='spent' WHERE id='stand-in'");
    let (path, body) = answer_and_go_on(&orchard, &second);
    orchard.tap(&path, &body);
    while goes_on(&spent)["stuck"].is_null() {
        thread::sleep(Duration::from_millis(40));
    }
    assert_eq!(ran(&orchard.task(&spent), "Implement"), 1);
    let inbox = orchard.get("/api/inbox")["items"].clone();
    let mut inbox = inbox.as_array().unwrap().iter();
    let row = inbox.find(|item| item["taskId"] == spent).unwrap();
    assert_eq!(
        (&row["section"], &row["detail"]),
        (&json!("needs_you"), &goes_on(&spent)["stuck"])
    );
    // Here also an answer waits for the budget, so the tap names it too.
    let mut budget = allow(&orchard.get(SPENDS));
    budget["was"] = "spent".into();
    assert_eq!(budget["starts"].as_array().unwrap().len(), 1);
    orchard.tap(SPENDS, &budget);
    let shown = orchard.until_status(&spent, "Implement", "result");
    assert_eq!(ran(&shown, "Implement"), 2);
    assert_eq!(ran(&orchard.task(&taken), "Implement"), 1);
    orchard.stop();
}

/// Whether anybody set a budget makes no difference for an answer. So the tap that sets one says nothing of
/// an answer that waits for something else.
#[test]
fn allowing_an_account_does_not_name_an_answer_that_waits_for_a_limit() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Alarms");
    let asks = until_it_asks(&orchard, &place, &task);
    let limited = |until: &str| place.sql(&format!("UPDATE runs SET limited_until={until}"));
    limited("unixepoch()+3600");
    let (path, body) = answer_and_go_on(&orchard, &asks);
    orchard.tap(&path, &body);
    orchard.until(&task, "Implement", |phase| {
        let stuck = phase["goesOn"]["stuck"].as_str();
        stuck.is_some_and(|why| why.contains("limit"))
    });
    let shown = orchard.get(SPENDS);
    assert_eq!(shown, json!({ "starts": [], "goesOn": [], "later": true }));
    orchard.tap(SPENDS, &allow(&shown));
    stays_with(&orchard, &project, &task, 1);
    limited("NULL");
    new_task(&orchard, &project);
    let shown = orchard.until_status(&task, "Implement", "result");
    assert_eq!(ran(&shown, "Implement"), 2);
    orchard.stop();
}

/// An answer goes with a budget that nobody ever set. But here the owner took it back while the answer
/// waited, and that is their newer word.
#[test]
fn what_the_owner_takes_back_from_an_account_ends_an_answer_that_waits() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let titles = ["Alarms", "Bells"];
    let [task, other] = titles.map(|title| orchard.add_task(&project, title));
    let asks = until_it_asks(&orchard, &place, &task);
    // The approval of phases waits as well.
    let (path, body) = by_itself(&orchard, &orchard.task(&other), STAND_IN, &["Verify"]);
    orchard.tap(&path, &body);

    let limited = |until: &str| {
        place.rows(&format!(
            "UPDATE runs SET limited_until={until} RETURNING phase"
        ))
    };
    limited("unixepoch()+3600");
    let (path, body) = answer_and_go_on(&orchard, &asks);
    orchard.tap(&path, &body);
    let goes_on = || phase(&orchard.task(&task), "Implement")["goesOn"].clone();
    while goes_on()["stuck"].is_null() {
        thread::sleep(Duration::from_millis(40));
    }
    assert!(text(&goes_on()["stuck"]).contains("limit"));

    let budget = |now: &str, was: &str| {
        let set = json!({ "budget": now, "was": was, "later": true });
        orchard.tap("/api/accounts/stand-in/budget", &set);
    };
    budget("not_set", "no_limit");
    let says = "It does not go on by itself any more, because you took back what its account may \
                spend.";
    assert_eq!(goes_on()["says"], says);
    assert_eq!(orchard.task(&other)["startsItself"]["holds"], false);
    limited("NULL");
    stays_with(&orchard, &project, &task, 1);
    // Giving it again is no yes to this run.
    budget("no_limit", "not_set");
    stays_with(&orchard, &project, &task, 1);
    orchard.resume(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    orchard.stop();
}

/// A new design goes on where the old one was, with everything that is not accepted.
#[test]
fn a_new_design_goes_on_with_what_is_left() {
    let place = Place::new();
    scripts(&place);
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Alarms");
    orchard.start_phase(&task, "Implement");
    orchard.until_status(&task, "Implement", "result");
    let new = json!({ "text": format!("{DESIGN}\nMore.\n"), "after": 1 });
    let shown = orchard.tap(&format!("/api/tasks/{task}/design"), &new);
    let (path, body) = approve_and_start(&orchard, &shown);
    orchard.tap(&path, &body);
    let shown = orchard.until(&task, "Implement", |phase| {
        phase["status"] == "result" && phase["run"]["generation"] == 2
    });
    assert_eq!(phase(&shown, "Implement")["run"]["revision"], 2);
    orchard.accept(&task, "Implement", true);
    orchard.until_status(&task, "Verify", "result");

    // One that fails asks the owner. The yes was for one run.
    let other = new_task(&orchard, &project);
    place.script("implement", "crash 1\n");
    let (path, body) = approve_and_start(&orchard, &other);
    orchard.tap(&path, &body);
    orchard.until_status(id(&other), "Implement", "stopped");
    stays_with(&orchard, &project, id(&other), 1);
    orchard.stop();
}

/// Tab A shows the task, something changes in tab B, and then the tap of tab A arrives.
fn is_late(orchard: &Orchard, (path, body): &(String, Value)) {
    let (status, why) = orchard.refused(path, body);
    assert_eq!(status, 409, "{why}");
}

fn edit(orchard: &Orchard, task: &str) -> Value {
    let new = json!({ "text": format!("{DESIGN}\nMore.\n"), "after": 1 });
    orchard.tap(&format!("/api/tasks/{task}/design"), &new)
}

/// It ran and was stopped since. Then the set of those at work looks as it did before.
#[test]
fn a_late_approval_brings_no_stopped_phase_back() {
    let place = Place::new();
    place.script("implement", "hang\n");
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Alarms");
    let approve = approve_and_start(&orchard, &edit(&orchard, &task));
    orchard.start_phase(&task, "Implement");
    let working = orchard.until_status(&task, "Implement", "working");
    let stop = text(&phase(&working, "Implement")["id"]);
    let stop = format!("/api/phases/{stop}/stop");
    orchard.tap(&stop, &json!({ "generation": 1 }));
    orchard.until_status(&task, "Implement", "stopped");
    scripts(&place);
    is_late(&orchard, &approve);
    stays_with(&orchard, &project, &task, 1);
    orchard.stop();
}

/// The worker asked and its run is over, but nobody has confirmed yet that all of it is gone. The answer
/// waits for that, and nothing starts beside it.
#[test]
fn an_answer_says_that_it_waits_for_an_end_that_nobody_confirmed() {
    let place = Place::new();
    let (orchard, end) = Orchard::start_and_hold_at(&place, "run ended");
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Alarms");
    end.on();
    let asks = until_it_asks(&orchard, &place, &task);
    end.until_there();
    let (path, body) = answer_and_go_on(&orchard, &asks);
    let shown = orchard.tap(&path, &body);
    let stuck = |task: &Value| phase(task, "Implement")["goesOn"]["stuck"].clone();
    assert_eq!(stuck(&shown), Value::Null, "Orchard may only need a moment");

    let began = std::time::Instant::now();
    while stuck(&orchard.task(&task)).is_null() {
        assert!(began.elapsed().as_secs() < 40, "it waits without a word");
        thread::sleep(Duration::from_millis(100));
    }
    let why = stuck(&orchard.task(&task));
    assert!(text(&why).contains("not confirmed yet"), "{why}");
    let inbox = orchard.get("/api/inbox")["items"].clone();
    let mut inbox = inbox.as_array().unwrap().iter();
    let row = inbox.find(|item| item["taskId"] == task).unwrap();
    assert_eq!(
        (&row["section"], &row["detail"]),
        (&json!("needs_you"), &why)
    );
    stays_with(&orchard, &project, &task, 1);

    end.go_on();
    let shown = orchard.until_status(&task, "Implement", "result");
    assert_eq!(ran(&shown, "Implement"), 2);
    orchard.stop();
}

/// The design got an edit that nobody approved yet, and a worker would start with it on record.
#[test]
fn an_answer_from_before_an_edit_starts_nothing() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Bells");
    let answer = answer_and_go_on(&orchard, &until_it_asks(&orchard, &place, &task));
    edit(&orchard, &task);
    is_late(&orchard, &answer);
    let shown = orchard.task(&task);
    assert_eq!(open_question(&shown)["state"], "open");
    stays_with(&orchard, &project, &task, 1);
    orchard.stop();
}

/// The branch that the work would start from, or that its merges are looked for in, is another one now.
#[test]
fn a_yes_counts_only_for_the_branches_that_were_on_screen() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    place.git(&["branch", "next"]);
    let project = orchard.add_project_with(&place, &json!([]));
    let settings = |base: &str, was: &str| {
        let path = format!("/api/projects/{project}/settings");
        let named = |base: &str| json!({ "name": "Bells", "base": base, "checks": [] });
        let mut body = named(base);
        body["was"] = named(was);
        orchard.tap(&path, &body);
    };
    let name = orchard.get("/api/projects")[0]["name"].clone();
    assert_eq!(name, "Bells");
    let outside = |now: Value, was: Value| {
        let mut body = json!({});
        for (part, value) in [("upstream", now), ("was", was)] {
            if !value.is_null() {
                body[part] = value;
            }
        }
        orchard.tap(&format!("/api/projects/{project}/upstream"), &body);
    };
    let asks = orchard.add_task(&project, "Alarms");
    let shown = until_it_asks(&orchard, &place, &asks);
    let unstarted = new_task(&orchard, &project);
    let late = |orchard: &Orchard| {
        let answer = answer_and_go_on(orchard, &shown);
        [answer, approve_and_start(orchard, &unstarted)]
    };

    let there = place.scripts().join("upstreams/github.com/tide/timer.git");
    std::fs::create_dir_all(there.parent().unwrap()).unwrap();
    place.git(&["clone", "--quiet", "--bare", ".", there.to_str().unwrap()]);

    // The tap comes from a page that is older than the change.
    let taps = late(&orchard);
    settings("next", "main");
    for tap in &taps {
        is_late(&orchard, tap);
    }
    let taps = late(&orchard);
    let github = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
    outside(github.clone(), Value::Null);
    for tap in &taps {
        is_late(&orchard, tap);
    }
    assert_eq!(ran(&orchard.task(id(&unstarted)), "Implement"), 0);

    // The change comes while the yes waits. The pause keeps both here until then.
    let waits = |change: &dyn Fn()| {
        let paused = orchard.get("/api/projects")[0]["paused"]["number"].clone();
        assert_eq!(paused, Value::Null);
        let newest = orchard.get(&format!("/api/projects/{project}/pause"))["newest"].clone();
        let pause = format!("/api/projects/{project}/pause");
        let number = orchard.tap(&pause, &json!({ "newest": newest }))["paused"]["number"].clone();
        let task = new_task(&orchard, &project);
        let tap = in_the_pause(&number, &task, approve_and_start(&orchard, &task));
        orchard.tap(&tap.0, &tap.1);
        assert_eq!(orchard.task(id(&task))["startsItself"]["holds"], true);
        change();
        let ended = orchard.task(id(&task))["startsItself"].clone();
        assert_eq!(ended["holds"], false);
        let says = text(&ended["says"]);
        assert!(
            says.contains("you changed where its project's work starts"),
            "{says}"
        );
        let on = json!({ "pause": number, "starts": [] });
        orchard.tap(&format!("/api/projects/{project}/go-on"), &on);
        stays_with(&orchard, &project, id(&task), 0);
    };
    waits(&|| outside(Value::Null, github.clone()));
    // Back and forth is no way to bring it back.
    waits(&|| {
        settings("main", "next");
        settings("next", "main");
    });
    stays_with(&orchard, &project, &asks, 1);
    orchard.stop();
}

/// The page said that the project is paused, and by now it is not.
#[test]
fn a_yes_that_was_given_in_a_pause_counts_only_in_it() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Chimes");
    until_it_asks(&orchard, &place, &task);
    let unstarted = new_task(&orchard, &project);
    let pause = format!("/api/projects/{project}/pause");
    let number = orchard.tap(&pause, &json!({ "newest": 0 }))["paused"]["number"].clone();
    let asks = orchard.task(&task);
    let taps = [
        in_the_pause(&number, &asks, answer_and_go_on(&orchard, &asks)),
        in_the_pause(&number, &unstarted, approve_and_start(&orchard, &unstarted)),
    ];
    let on = json!({ "pause": number, "starts": [] });
    orchard.tap(&format!("/api/projects/{project}/go-on"), &on);
    for tap in &taps {
        is_late(&orchard, tap);
    }
    stays_with(&orchard, &project, &task, 1);
    assert_eq!(ran(&orchard.task(id(&unstarted)), "Implement"), 0);
    orchard.stop();
}

/// It is kept with the tap that chose it, so a crash loses neither, and the same tap again does not
/// bring back what the owner took away since.
#[test]
fn a_usual_agent_comes_with_its_tap_and_only_once() {
    let place = Place::new();
    scripts(&place);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = new_task(&orchard, &project);
    orchard.stop();
    let agent = |orchard: &Orchard| orchard.get("/api/projects")[0]["agent"].clone();
    let set = format!("/api/projects/{project}/agent");
    let stand_in = json!({ "accountId": STAND_IN });

    let orchard = Orchard::start_and_die_at(&place, Some("approve recorded"));
    let (path, approve) = approve_and_start(&orchard, &task);
    assert_eq!(orchard.try_tap(&path, &approve), None);
    orchard.died();
    let orchard = Orchard::start(&place);
    assert_eq!(agent(&orchard), stand_in, "after a crash");
    orchard.tap(&set, &json!({ "was": stand_in }));
    orchard.tap(&path, &approve);
    assert_eq!(agent(&orchard), Value::Null, "the same approval again");

    let other = orchard.add_task(&project, "Bells");
    let (path, mut body) = start(&orchard.task(&other), "Implement");
    body["keep"] = true.into();
    body["requestId"] = new_id().into();
    orchard.tap(&path, &body);
    assert_eq!(agent(&orchard), stand_in);
    orchard.tap(&set, &json!({ "was": stand_in }));
    orchard.tap(&path, &body);
    assert_eq!(agent(&orchard), Value::Null, "the same start again");
    orchard.stop();
}

/// The last result of a task whose work goes to GitHub, and what GitHub was asked.
struct Last {
    place: Place,
    github: std::path::PathBuf,
}

impl Last {
    fn new() -> Self {
        let place = Place::new();
        let (_, github) = made_up_github(&place);
        Self { place, github }
    }

    /// Everything but the last phase is accepted.
    fn result(&self, orchard: &Orchard) -> String {
        let project = orchard.add_project_with(&self.place, &json!([]));
        let at = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
        let path = format!("/api/projects/{project}/upstream");
        orchard.tap(&path, &json!({ "upstream": at }));
        let task = orchard.add_task(&project, "Alarms");
        for name in ["Implement", "Verify", LAST] {
            orchard.start_phase(&task, name);
            orchard.until_status(&task, name, "result");
            if name != LAST {
                orchard.accept(&task, name, true);
            }
        }
        task
    }

    fn opened(&self) -> usize {
        let asked = std::fs::read_to_string(self.github.join("asked")).unwrap_or_default();
        asked.matches("POST").count()
    }
}

const LAST: &str = "Review";

/// “Accept and open the pull request”, for exactly what the page shows.
fn accept_and_send(orchard: &Orchard, task: &str) -> (String, Value) {
    let shown = orchard.task(task);
    let result = text(&phase(&shown, LAST)["result"]["id"]).to_owned();
    let would = orchard.get(&format!("/api/tasks/{task}/pull-request?result={result}"));
    let (path, mut body) = decide(&shown, LAST, "accept");
    body["requestId"] = new_id().into();
    body["effects"] = effects(&shown, "send");
    body["sends"] = send_all(&would);
    (path, body)
}

#[test]
fn accepting_the_last_result_opens_its_pull_request() {
    let last = Last::new();
    let orchard = Orchard::start(&last.place);
    let task = last.result(&orchard);
    let status = |name: &str| orchard.until_status(&task, LAST, name);

    // Without the result, there is nothing to send yet. Another one never waited for the owner.
    let would = format!("/api/tasks/{task}/pull-request");
    assert_eq!(orchard.try_get(&would).unwrap().0, 422);
    let earlier = phase(&status("result"), "Implement")["result"]["id"].clone();
    let other = format!("{would}?result={}", text(&earlier));
    assert_eq!(orchard.try_get(&other).unwrap().0, 409);

    // Whatever differs from the screen refuses both, and nothing was accepted or sent.
    let (path, body) = accept_and_send(&orchard, &task);
    let wrong = [
        ("/commit", json!("0".repeat(40))),
        ("/publication", json!(7)),
        ("/sends/sends/author", json!("Sam <sam@example.com>")),
        ("/sends/sends/repository", json!("tide/clock")),
        ("/sends/sends/branch", json!("main")),
        ("/sends/sends/resultId", earlier),
        ("/sends/title", json!("")),
        ("/decision", json!("send_back")),
    ];
    for (part, wrong) in wrong {
        let mut old = body.clone();
        old["requestId"] = new_id().into();
        *old.pointer_mut(part).unwrap() = wrong;
        let (code, why) = orchard.refused(&path, &old);
        assert!([400, 409, 422].contains(&code), "{part}: {code} {why}");
        assert!(!why.contains("is accepted"), "{part}: {why}");
        assert_eq!(
            phase(&status("result"), LAST)["result"]["decision"],
            Value::Null,
            "{part}"
        );
    }
    assert_eq!(orchard.task(&task)["pullRequest"], Value::Null);
    assert_eq!(last.opened(), 0);

    // Two screens at once, and then the first of them once more.
    let mut again = body.clone();
    again["requestId"] = new_id().into();
    let codes = thread::scope(|scope| {
        let taps = [&body, &again].map(|body| {
            let (orchard, path) = (&orchard, &path);
            scope.spawn(move || orchard.try_tap(path, body).unwrap())
        });
        taps.map(|tap| tap.join().unwrap())
    });
    let mut sorted = codes.each_ref().map(|(code, _)| *code);
    sorted.sort_unstable();
    assert_eq!(sorted, [200, 409], "{codes:?}");
    let sent = ended(&orchard, &task, 1);
    assert_eq!(
        (&sent["state"], &sent["number"]),
        (&json!("opened"), &json!(7)),
        "{sent}"
    );
    assert_eq!(sent["title"], body["sends"]["title"]);
    let mine = if codes[0].0 == 200 { &body } else { &again };
    orchard.tap(&path, mine);
    let mut late = body.clone();
    late["requestId"] = new_id().into();
    let (code, why) = orchard.refused(&path, &late);
    let another = "Another tap sent this task's work already, so this one sent nothing.";
    assert!(code == 409 && why.starts_with(another), "{code}: {why}");
    // The same tap says one thing only.
    let mut other = mine.clone();
    other["sends"]["title"] = "Another".into();
    let (code, why) = orchard.refused(&path, &other);
    assert_eq!(code, 400, "{why}");
    assert!(why.contains("already sent with something else"), "{why}");
    let done = orchard.task(&task);
    assert_eq!(phase(&done, LAST)["result"]["decision"]["kind"], "accepted");
    assert_eq!(
        (done["stage"].as_str(), last.opened()),
        (Some("on_its_way"), 1)
    );
    orchard.stop();
}

/// The yes to the result is kept, whatever becomes of the sending.
#[test]
fn what_was_accepted_stays_so_when_nothing_was_sent() {
    let last = Last::new();
    let orchard = Orchard::start(&last.place);
    let task = last.result(&orchard);
    let (path, body) = accept_and_send(&orchard, &task);
    orchard.stop();
    let orchard = Orchard::start_and_die_at(&last.place, Some("accept recorded"));
    assert_eq!(orchard.try_tap(&path, &body), None);
    orchard.died();

    // Meanwhile somebody else would be the author. The page never got its answer, and asks again.
    last.place.git(&["config", "user.name", "Sam"]);
    let orchard = Orchard::start(&last.place);
    let (code, why) = orchard.refused(&path, &body);
    assert_eq!(code, 409, "{why}");
    assert!(
        why.starts_with("The result is accepted. Nothing was sent yet: "),
        "{why}"
    );
    let shown = orchard.task(&task);
    assert_eq!(
        (shown["stage"].as_str(), &shown["pullRequest"]),
        (Some("on_its_way"), &Value::Null)
    );

    // As it was on screen, the same tap goes on where it ended.
    last.place.git(&["config", "user.name", "Kim"]);
    orchard.tap(&path, &body);
    assert_eq!(ended(&orchard, &task, 1)["state"], "opened");
    orchard.tap(&path, &body);
    assert_eq!(last.opened(), 1);
    orchard.stop();
}

#[test]
fn what_is_sent_back_goes_on_once() {
    let place = Place::new();
    scripts(&place);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let [task, other] = ["Alarms", "Bells"].map(|title| orchard.add_task(&project, title));
    let back = |task: &str| {
        orchard.start_phase(task, "Implement");
        let shown = orchard.until_status(task, "Implement", "result");
        let (path, mut body) = decide(&shown, "Implement", "send_back");
        body["requestId"] = new_id().into();
        body["note"] = "Ring once.".into();
        body["continues"] = goes_on(&orchard, &shown, "Implement");
        (path, body)
    };

    let (path, body) = back(&task);
    let wrong = [
        ("/decision", json!("accept")),
        ("/continues/accountId", json!("codex")),
        ("/continues/plan", json!(7)),
        ("/continues/newest", json!(7)),
        ("/continues/signedIn", json!("somebody else")),
        ("/continues/startsFrom", json!("another branch")),
        ("/note", json!(" ")),
    ];
    for (part, wrong) in wrong {
        let mut old = body.clone();
        old["requestId"] = new_id().into();
        *old.pointer_mut(part).unwrap() = wrong;
        let (code, why) = orchard.refused(&path, &old);
        assert!([400, 409, 422].contains(&code), "{part}: {code} {why}");
        orchard.until_status(&task, "Implement", "result");
    }
    // The page did not say that anything is paused.
    let mut paused = body.clone();
    paused["requestId"] = new_id().into();
    paused["continues"]["pause"] = 1.into();
    assert_eq!(orchard.refused(&path, &paused).0, 409);
    orchard.tap(&path, &body);
    let again = orchard.until(&task, "Implement", |phase| {
        phase["status"] == "result" && phase["run"]["generation"] == 2
    });
    assert!(
        orchard
            .log_text(phase(&again, "Implement"))
            .contains("Ring once.")
    );
    orchard.tap(&path, &body);
    stays_with(&orchard, &project, &task, 2);

    // Alone, the note waits for the owner to let it go on.
    let (path, mut only) = back(&other);
    only.as_object_mut().unwrap().remove("continues");
    orchard.tap(&path, &only);
    let shown = orchard.until_status(&other, "Implement", "continue");
    assert_eq!(phase(&shown, "Implement")["goesOn"], Value::Null);
    stays_with(&orchard, &project, &other, 1);
    orchard.stop();
}

const ASKS_THREE: &str = r#"
call request_help {"kind": "clarification", "goal": "g", "situation": "s", "ask": "Which clock?", "blocking": true, "safeDefault": "Wait.", "moreQuestions": [{"kind": "clarification", "goal": "g", "situation": "s", "ask": "Which bell?", "blocking": true, "safeDefault": "Wait."}, {"kind": "clarification", "goal": "g", "situation": "s", "ask": "Which night?", "blocking": true, "safeDefault": "Wait."}]}
finish
"#;

/// One tap for these questions of a task, with a note each.
fn answers(task: &Value, asks: &[&str]) -> (String, Value) {
    let all = task["requests"].as_array().unwrap();
    let mut said = asks.iter().map(|ask| {
        let one = all.iter().find(|one| one["ask"] == *ask).unwrap();
        let (path, mut body) = answer(task, one);
        body.as_object_mut().unwrap().remove("responseId");
        body["note"] = format!("To “{ask}”: the first.").into();
        (path, one["id"].clone(), body)
    });
    let (path, _, mut body) = said.next().unwrap();
    let more = said.map(|(_, id, body)| {
        json!({ "questionId": id, "version": body["version"], "publication": body["publication"], "note": body["note"] })
    });
    body["more"] = more.collect::<Vec<_>>().into();
    body["requestId"] = new_id().into();
    (path, body)
}

fn open(task: &Value) -> usize {
    let requests = task["requests"].as_array().unwrap().iter();
    requests.filter(|one| one["state"] == "open").count()
}

#[test]
fn the_tap_that_answers_the_last_of_several_questions_lets_the_phase_go_on_once() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Alarms");
    place.script("implement", ASKS_THREE);
    orchard.start_phase(&task, "Implement");
    let asks = orchard.until_status(&task, "Implement", "asks");
    assert_eq!((open(&asks), ran(&asks, "Implement")), (3, 1));
    // The words of the agent end the run, so the script of the next one is there before any answer.
    scripts(&place);

    let line = |orchard: &Orchard| {
        let inbox = orchard.get("/api/inbox");
        let items = inbox["items"].as_array().unwrap().iter();
        let mut its = items.filter(|item| item["taskId"] == *task && item["kind"] == "question");
        let line = its
            .next()
            .map(|item| (item["title"].clone(), item["questions"].clone()));
        assert!(its.next().is_none(), "one line for all of them");
        line
    };
    assert_eq!(line(&orchard), Some(("Which clock?".into(), 3.into())));

    // It cannot go on while a question is open, and then nothing of the tap counts.
    let (path, mut early) = answers(&asks, &["Which bell?", "Which clock?"]);
    early["continues"] = goes_on(&orchard, &asks, "Implement");
    assert_eq!(orchard.refused(&path, &early).0, 409);
    assert_eq!(open(&orchard.task(&task)), 3);
    // One question that somebody answered meanwhile takes the others along.
    let mut twice = early.clone();
    twice.as_object_mut().unwrap().remove("continues");
    twice["more"][0]["version"] = 7.into();
    twice["requestId"] = new_id().into();
    assert_eq!(orchard.refused(&path, &twice).0, 409);
    assert_eq!(open(&orchard.task(&task)), 3);

    let (path, some) = answers(&asks, &["Which bell?", "Which clock?"]);
    let left = orchard.tap(&path, &some);
    assert_eq!(
        (open(&left), &left["phases"][0]["status"]),
        (1, &json!("asks"))
    );
    assert_eq!(line(&orchard), Some(("Which night?".into(), Value::Null)));
    stays_with(&orchard, &project, &task, 1);
    orchard.stop();

    // Orchard dies right after it wrote the last answer down, and the page sends the tap again.
    let orchard = Orchard::start_and_die_at(&place, Some("answer recorded"));
    let left = orchard.task(&task);
    let (path, mut last) = answers(&left, &["Which night?"]);
    last["continues"] = goes_on(&orchard, &left, "Implement");
    assert_eq!(orchard.try_tap(&path, &last), None);
    orchard.died();
    let orchard = Orchard::start(&place);
    let done = orchard.until_status(&task, "Implement", "result");
    orchard.tap(&path, &last);
    let heard = orchard.log_text(phase(&done, "Implement"));
    for ask in ["Which clock?", "Which bell?", "Which night?"] {
        assert!(
            heard.contains(&format!("To “{ask}”: the first.")),
            "{heard}"
        );
    }
    stays_with(&orchard, &project, &task, 2);
    orchard.stop();
}

#[test]
fn the_lead_suggests_a_model_but_the_list_starts_only_the_owners_choice() {
    let place = Place::new();
    let (host, project, lead) = with_a_lead(&place);
    let proposal = json!({"why":"Nights are loud.","tasks":[{
        "key":"quiet", "title":"Quiet hours","outcome":"At night nothing rings.",
        "workflow":SMALL_CHANGE,"waits":[], "design":{"text":DESIGN,"accept":true},
        "starts":{"account":STAND_IN,"phases":["Implement","Review"],
        "agents":[{"step":"Review","account":STAND_IN,"model":"suggested"}]}
    }]});
    call(&place, &lead, "propose_tasks", &proposal).unwrap();
    let path = format!("/api/projects/{project}/proposals");
    let list = &host.get(&path)[0];
    assert_eq!(
        list["tasks"][0]["starts"]["suggestedModels"][0]["model"],
        "suggested"
    );
    let mut body = accept_and_start(&host, list, &["quiet"], &Value::Null);
    body.as_object_mut().unwrap().remove("usual");
    body["starts"][0]["agents"] = json!([{"phaseId":"Review","accountId":STAND_IN,"signedIn":host.signed_in(STAND_IN),"asks":{"effort":"high"}}]);
    let (_, why) = host.refused(&format!("{path}/accept"), &body);
    assert!(why.contains("who starts each step"), "{why}");
    body["starts"][0]["choices"] = json!([
        {"phaseId":"Implement", "source":"task", "accountId":STAND_IN},
        {"phaseId":"Review", "source":"owner", "accountId":STAND_IN, "effort":"high"}
    ]);
    let accepted = host.tap(&format!("{path}/accept"), &body);
    assert_eq!(
        accepted[0]["tasks"][0]["starts"]["agents"][0]["asks"],
        json!({"effort":"high"})
    );
    let task = host.task(&made(&accepted)[0]);
    let agent = &task["startsItself"]["agents"][0];
    assert_eq!(agent["phaseId"], phase(&task, "Review")["id"]);
    assert_eq!(agent["asks"], json!({"effort":"high"}));
    host.stop();
}
