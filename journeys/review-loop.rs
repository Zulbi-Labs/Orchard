// Guards rights, tap, data: only what the owner allowed happens while they are away, and nothing is opened twice
// Runs with: any
// In Orchard: no, A local port, and to start a sandbox for a project's checks, and Node
//! One change as a person would tell it: it is built, reviewed, repaired, asked about and merged while the
//! owner is away, and the Host dies in the middle. Each rule in it has its cases in a journey of its own.
//! This one shows that they hold together. The review service is made up, a folder stands in for GitHub, and
//! the agents follow a script.
//!
//! **Where Orchard cannot do a step yet, the journey says what happens today** and names what will change
//! that. Turn that part around once it is there.

#[allow(dead_code)] // Only the request numbers of the outside service.
mod outside;
mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod sending;
mod taps;

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use program::*;
use sending::*;
use serde_json::{Value, json};

const KIND: &str = "cafe/review";
const STEP: &str = "Implement";

/// Its agent builds, repairs, waits for the checks, asks two things at once, and finishes.
const WORKER: &str = r#"
call take_messages {}
write quiet.txt At night nothing rings.
call finish_phase {"summary": "Quiet at night", "gaps": []}
finish

== run 2
call take_messages {}
append quiet.txt An alarm still does.
call finish_phase {"summary": "An alarm still rings", "gaps": [], "handled": "$ids"}
finish

== run 3
call take_messages {}
call save_progress {"note": "Read what Sam wants", "handled": "$ids"}
call get_brief {}
among artifacts change call read_artifact {"artifact": "$id"}
call wait_for {"note": "The next run looks at the checks of the repair.", "on": [{"artifact": "$artifact", "reading": "$reading", "events": ["checks_passed", "checks_failed"]}]}
finish

== run 4
call take_messages {}
call request_help {"kind": "clarification", "goal": "Test it", "situation": "Sam asks for a case.", "ask": "Where does the new case live?", "blocking": true, "safeDefault": "No case yet.", "moreQuestions": [{"kind": "clarification", "goal": "Do what Sam asks", "situation": "The design is about nights only.", "ask": "Are weekends quiet too?", "requestedScope": "Quiet weekends", "blocking": true, "safeDefault": "Only nights.", "recommendation": "Only nights", "options": [{"label": "Only nights", "consequence": "It stays as approved."}, {"label": "Weekends too", "consequence": "It gets larger."}]}]}
finish

== run 5
call take_messages {}
append quiet.txt Its case lives beside it.
call finish_phase {"summary": "It has a case", "gaps": [], "handled": "$ids"}
finish
"#;

/// The review service with its folder, and everything that Orchard asked it.
struct Service {
    there: PathBuf,
    folder: PathBuf,
}

impl Service {
    /// Brings its artifact type in too.
    fn new(place: &Place) -> Self {
        let (there, folder) = made_up_github(place);
        follows_its_branch(&there, &folder);
        let kind = place.data().join("artifact-types/review");
        fs::create_dir_all(&kind).unwrap();
        for private in [place.data(), place.data().join("artifact-types")] {
            fs::set_permissions(private, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let ours = concat!(env!("CARGO_MANIFEST_DIR"), "/../../journeys/review-service");
        for file in ["artifact-type.json", "main.mjs"] {
            fs::copy(format!("{ours}/{file}"), kind.join(file)).unwrap();
        }
        fs::write(kind.join("where"), folder.to_str().unwrap()).unwrap();
        let service = Self { there, folder };
        let nothing = json!({ "repository": service.there, "checks": {}, "approvals": {},
            "comments": [] });
        fs::write(service.folder.join("reviews.json"), nothing.to_string()).unwrap();
        service
    }

    /// Something happens there.
    fn change(&self, change: impl FnOnce(&mut Value)) {
        let file = self.folder.join("reviews.json");
        let mut now: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        change(&mut now);
        // Its program can read it at the same moment.
        let new = self.folder.join("reviews.new");
        fs::write(&new, now.to_string()).unwrap();
        fs::rename(new, file).unwrap();
    }

    fn comments(&self, about: &Value, text: &str) -> String {
        let id = outside::request().replace(' ', "-");
        let one = json!({ "id": id, "type": "comment", "by": { "id": "sam", "name": "Sam" },
            "text": text, "about": about });
        self.change(|now| now["comments"].as_array_mut().unwrap().insert(0, one));
        id
    }

    fn passes(&self, commit: &Value) {
        self.change(|now| now["checks"][text(commit)] = "passed".into());
    }

    fn approves(&self, commit: &Value) {
        self.change(|now| now["approvals"][text(commit)] = json!(["sam"]));
    }

    fn questions(&self, question: &str) -> Vec<Value> {
        let all = fs::read_to_string(self.folder.join("questions")).unwrap_or_default();
        let all = all.lines().map(|line| serde_json::from_str(line).unwrap());
        let all = all.filter(|one: &Value| one["question"] == question);
        all.collect()
    }

    /// Each action that Orchard ever asked for, with its commit.
    fn acts(&self) -> Vec<(String, String)> {
        let of = |one: &Value| (one["action"].clone(), one["artifact"]["version"].clone());
        let acts = self.questions("act").iter().map(of).collect::<Vec<_>>();
        let acts = acts.iter();
        acts.map(|(action, commit)| (text(action).into(), text(commit).into()))
            .collect()
    }

    fn head(&self, branch: &Value) -> String {
        git(&self.there, &["rev-parse", text(branch)])
    }
}

/// A workflow of one step, because each run takes its time and what the others do has journeys of its own.
fn one_step(place: &Place) -> &'static str {
    let folder = place.path("packs/loop");
    fs::create_dir_all(folder.join("workflows/build")).unwrap();
    let pack = json!({ "format": 1, "name": "loop", "version": "1.0.0", "skills": [],
        "description": "One step.", "workflows": ["build"] });
    fs::write(folder.join("pack.json"), pack.to_string()).unwrap();
    let step = json!({ "name": STEP, "purpose": "Build it.", "readOnly": false, "skills": [],
        "proof": "It is there." });
    let workflow = json!({ "version": "1.0.0", "name": "Build", "description": "One step.",
        "phases": [{ "name": "Build", "steps": [step] }] });
    fs::write(
        folder.join("workflows/build/workflow.json"),
        workflow.to_string(),
    )
    .unwrap();
    let design =
        "## Outcome\n\nIt works.\n\n## Acceptance\n\n- It works.\n\n## Scope\n\nAll of it.\n";
    fs::write(folder.join("workflows/build/design.md"), design).unwrap();
    "loop/build"
}

fn kind(orchard: &Orchard) -> Value {
    let all = orchard.get("/api/kinds");
    let mut all = all["attached"].as_array().unwrap().iter();
    all.find(|one| one["id"] == KIND)
        .expect("it is there")
        .clone()
}

fn named<'a>(all: &'a Value, name: &str) -> &'a Value {
    let mut all = all.as_array().unwrap().iter();
    let one = all.find(|one| one["name"] == name);
    one.unwrap_or_else(|| panic!("no {name}"))
}

/// The change of this task as the page has it, right after a look.
fn look(orchard: &Orchard, change: &str) -> Value {
    orchard.tap(&format!("{change}/look"), &json!({}))
}

fn field<'a>(artifact: &'a Value, name: &str) -> &'a Value {
    &named(&artifact["fields"], name)["value"]
}

fn generation(task: &Value) -> &Value {
    &phase(task, STEP)["run"]["generation"]
}

/// The change there, once it has this work.
fn sent(orchard: &Orchard, service: &Service, task: &str) -> Value {
    until("it goes there by itself", || {
        let now = orchard.task(task);
        now["pullRequest"]["work"] == phase(&now, STEP)["result"]["commit"]
    });
    let sent = ended(orchard, task, 1);
    assert_eq!(sent["state"], "opened", "{sent:#}");
    until("it is linked", || {
        orchard.task(task)["pullRequest"]["artifactId"].is_string()
    });
    let sent = orchard.task(task)["pullRequest"].clone();
    assert_eq!(service.head(&sent["branch"]), sent["commit"]);
    sent
}

/// The owner lets this happen by itself once the checks passed.
fn by_itself(orchard: &Orchard, project: &str, action: &str) {
    let rule = json!({ "kindId": KIND, "action": action, "who": "by_itself", "input": [],
        "conditions": [{ "field": "checks", "is": "passed" }],
        "shown": named(&kind(orchard)["actions"], action)["shown"], "number": 0 });
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
}

/// The owner opens the page, and Orchard looks for what the last Host was sending.
fn finds_it(orchard: &Orchard, page: &str) {
    let (_, answer) = orchard.try_get(page).unwrap();
    let why = "Pull request #7 was opened for this result already.";
    assert_eq!(answer["message"], why, "{answer:#}");
}

#[test]
fn a_change_is_built_reviewed_repaired_and_merged_while_the_owner_is_away() {
    review_loop(false);
}

#[test]
fn after_losing_the_opening_receipt_only_the_owner_can_request_the_review() {
    review_loop(true);
}

fn review_loop(lost_receipt: bool) {
    let place = Place::new();
    let service = Service::new(&place);
    let workflow = one_step(&place);
    place.script("implement", WORKER);
    // The test makes the calls of the Lead.
    place.script("lead", "hang\n");
    // Both lose the answer on the third commit. One also loses the receipt for opening the draft.
    let point = if lost_receipt {
        "sending ended"
    } else {
        "sending ended:3"
    };
    let orchard = Orchard::start_and_die_at(&place, Some(point));
    let files = json!({ "shown": kind(&orchard)["shown"] });
    orchard.tap("/api/kinds/cafe%2Freview/agree", &files);
    let project = orchard.add_project_with(&place, &json!([]));
    let at = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
    let upstream = json!({ "upstream": at });
    orchard.tap(&format!("/api/projects/{project}/upstream"), &upstream);
    orchard.add_lead(&project);
    // The owner's rule is looser than the repository. It does not ask for an approval.
    by_itself(&orchard, &project, "merge");

    // 1. The owner approves a design and lets the work out as a draft, and a worker builds.
    let task = &*orchard.draft_task(&project, "Quiet at night", workflow, DESIGN);
    let may = orchard.get(&format!("/api/tasks/{task}/may-draft"));
    let mut yes = approval(&orchard.task(task));
    yes["drafts"] = json!({ "says": may["says"], "shown": may["shown"] });
    orchard.tap(&format!("/api/tasks/{task}/approve"), &yes);
    assert_eq!(orchard.task(task).get("pullRequest"), None);
    assert_eq!(service.questions("create").len(), 0);
    let page = &*format!("/api/tasks/{task}/pull-request");
    orchard.start_phase(task, STEP);
    // 6. The Host is killed while the draft is published. The service shows it only later, and until then the
    // next Host asks for no second one, although the owner wants it finished. This Host dies at the third
    // commit.
    let orchard = if lost_receipt {
        orchard.died();
        let all = service.folder.join("all");
        let there = fs::read(&all).unwrap();
        fs::write(&all, "[]").unwrap();
        let orchard = Orchard::start_and_die_at(&place, Some("sending ended:2"));
        let cut = orchard.task(task)["pullRequest"].clone();
        // #386 concerns intermediate steps. The draft opens before the owner accepts this last one.
        assert_eq!(cut["beforeYes"], true);
        let finish = json!({ "shown": cut["shown"], "byItself": cut["becomes"]["byItself"] });
        let (_, why) = orchard.refused(&format!("{page}/finish"), &finish);
        let arrives =
            "The pull request can still arrive, and asking again could open a second one.";
        assert!(why.starts_with(arrives), "{why}");
        fs::write(&all, there).unwrap();
        orchard
    } else {
        let opened = sent(&orchard, &service, task);
        assert_eq!(opened["beforeYes"], true);
        orchard
    };
    let created = service.questions("create");
    assert_eq!(created.len(), 1);
    assert_eq!(created[0]["input"]["draft"], true);
    orchard.until_status(task, STEP, "result");
    orchard.accept(task, STEP, true);
    finds_it(&orchard, page);
    let first = sent(&orchard, &service, task);
    assert_eq!(
        (&first["number"], &first["draft"]),
        (&json!(7), &json!(true))
    );
    assert_eq!(first["commit"], created[0]["commit"]["id"]);
    assert_eq!(
        place.number("SELECT created FROM sendings WHERE onto IS NULL"),
        Some(i64::from(!lost_receipt))
    );
    let change = &*format!("/api/artifacts/{}", text(&first["artifactId"]));
    let there = look(&orchard, change);
    assert_eq!(there["afterDraft"]["still"], true, "{there:#}");

    // 2. A reviewer asks for a change.
    let asks = "Does an alarm still ring?";
    let comment = service.comments(&first["commit"], asks);
    // Today a repeated reading leaves one comment for the owner and one conversation on the task.
    service.change(|now| {
        now["comments"].as_array_mut().unwrap().push(json!({
            "id": "line-1", "type": "line_comment", "by": { "id": "sam", "name": "Sam" },
            "text": "Even at night?", "about": first["commit"], "where": "quiet.txt:1"
        }));
        now["conversations"] = json!([{
            "id": "thread-1", "file": "quiet.txt", "line": 1, "comments": ["line-1"], "partial": false,
            "resolved": false, "outdated": false
        }]);
    });
    // Neither the findings of #300 nor the word about the design in #369 come from that comment.
    look(&orchard, change);
    look(&orchard, change);
    let now = orchard.task(task);
    let held = &now["artifacts"][0]["held"];
    assert_eq!(held.as_array().unwrap().len(), 1, "{held:#}");
    assert_eq!(held[0]["event"], "comment_written", "{held:#}");
    assert_eq!(held[0]["version"], first["commit"]);
    let target = "SELECT about FROM artifact_news WHERE event='comment_written'";
    assert_eq!(place.rows(target), [text(&first["commit"])]);
    let entry = &held[0]["entry"];
    assert_eq!(entry["id"], comment);
    assert_eq!(entry["byId"], "sam");
    assert_eq!(entry["text"], asks);
    assert_eq!(now.get("changeReviews"), None);
    assert_eq!(phase(&now, STEP)["result"].get("review"), None);
    assert_eq!(phase(&now, STEP)["status"], "done");
    assert_eq!(*generation(&now), 1);
    let talks = &now["artifacts"][0]["conversations"];
    assert_eq!(talks.as_array().unwrap().len(), 1, "{talks:#}");
    assert_eq!(talks[0]["id"], "thread-1");
    assert_eq!(talks[0]["resolved"], false);
    let question = &talks[0]["comments"][0];
    assert_eq!(question["id"], "line-1");
    assert_eq!(question["byId"], "sam");
    assert_eq!(question["place"], "quiet.txt:1");
    assert_eq!(question["text"], "Even at night?");
    assert_eq!(question["ours"], false);
    assert_eq!(now["artifacts"][0]["conversationCount"], 1);
    if !lost_receipt {
        incomplete_reviews(&place, &orchard, &service, task, &project, change, &first);
    }
    service.change(|now| {
        now["comments"][1]["text"] = "Even at midnight?".into();
        now["comments"].as_array_mut().unwrap().push(json!({
            "id": "line-2", "type": "line_comment", "replyTo": "line-1",
            "text": "Yes, through Orchard.", "by": { "id": "lee", "name": "Lee" }
        }));
        let thread = &mut now["conversations"][0];
        thread["resolved"] = true.into();
        thread["comments"] = json!(["line-1", "line-2"]);
    });
    look(&orchard, change);
    let now = orchard.task(task);
    let talk = &now["artifacts"][0]["conversations"][0];
    assert_eq!(talk["resolved"], true);
    assert_eq!(talk["comments"][0]["text"], "Even at midnight?");
    assert_eq!(talk["comments"][0]["edited"], true);
    assert_eq!(talk["comments"][1]["replyTo"], "line-1");
    assert_eq!(talk["comments"][1]["ours"], false);
    assert_eq!(*generation(&now), 1);
    reopen(&orchard, task, "Sam asks whether an alarm still rings.");
    orchard.resume(task, STEP);
    orchard.until_status(task, STEP, "result");
    // A push that finishes between reading Accept and tapping it changes what that tap would send.
    let second = sent(&orchard, &service, task);
    assert_eq!(second["beforeYes"], true);
    orchard.accept(task, STEP, true);
    assert_eq!(*generation(&orchard.task(task)), 2, "the same task goes on");
    assert_ne!(second["commit"], first["commit"]);
    assert_eq!(second["artifactId"], first["artifactId"]);

    let file = |sent: &Value| {
        let file = format!("{}:quiet.txt", text(&sent["commit"]));
        git(&service.there, &["show", &file])
    };
    assert_eq!(file(&first), "At night nothing rings.");
    let repaired = file(&second);
    assert_eq!(repaired, "At night nothing rings.\nAn alarm still does.");

    // 3. Today the agent asks to wait. #574 will also wait for the pull request's checks before
    // an automatic acceptance. No agent runs meanwhile.
    service.comments(&second["commit"], "Add a case. And what about weekends?");
    let there = look(&orchard, change);
    assert_eq!(there["version"], second["commit"]);
    assert_eq!(*field(&there, "checks"), "waiting");
    reopen(&orchard, task, "Sam wants a case, and quiet weekends.");
    orchard.resume(task, STEP);
    let now = orchard.until_status(task, STEP, "waits");
    let waits = &phase(&now, STEP)["waitsFor"];
    assert_eq!(waits["on"][0]["events"].as_array().unwrap().len(), 2);
    assert_eq!(waits.get("endsAt"), None, "{waits:#}");
    let agents = || place.number("SELECT count(*) FROM workers WHERE stopped=0");
    until("no agent runs", || agents() == Some(0));

    // 4. A success for the commit before shows up late, and then once more. Neither moves the task, and the
    // owner reads why the last state stays.
    let passed = "SELECT version FROM artifact_news WHERE event='checks_passed' ORDER BY seq";
    service.passes(&first["commit"]);
    for _ in 0..2 {
        service.change(|now| now["stale"] = first["commit"].clone());
        let old = look(&orchard, change);
        assert_eq!(old["version"], second["commit"]);
        let why =
            "Its source answered with a state that may be from before, so the last one stays.";
        assert_eq!(old["why"], why);
        assert_eq!(place.rows(passed), [""; 0]);
        let still = orchard.task(task);
        assert!(still["artifacts"][0].get("conversations").is_none());
        assert_eq!(still["artifacts"][0]["conversationsUnread"], true);
        assert_eq!(still["artifacts"][0]["conversationCount"], 1);
        assert_eq!(phase(&still, STEP)["status"], "waits");
        assert_eq!(&phase(&still, STEP)["waitsFor"], waits);
        assert_eq!(agents(), Some(0));
        service.change(|now| now["stale"] = Value::Null);
        let there = look(&orchard, change);
        assert_eq!(there.get("why"), None);
        assert_eq!(*field(&there, "checks"), "waiting");
    }
    assert_eq!(agents(), Some(0));
    assert_eq!(*generation(&orchard.task(task)), 3);

    // Its own success lets it go on, without a tap.
    service.passes(&second["commit"]);
    look(&orchard, change);
    assert_eq!(place.rows(passed), [text(&second["commit"])]);
    // It gets quiet first. The test does not wait for that.
    place.sql("UPDATE news_waits SET since=since-60000");
    place.sql("UPDATE artifact_news SET at=at-60000");

    // 5. It asks two things. The design covers the first, and the second makes the work larger.
    let now = orchard.until_status(task, STEP, "asks");
    assert_eq!(*generation(&now), 4);
    // TODAY: the run started by itself, so its questions start no Lead (decision 003). Only the owner's tap
    // gives them to it. Issue 299 asks whether the owner can choose otherwise.
    assert_eq!(now["requests"].as_array().unwrap().len(), 2);
    let mut ask = json!({ "generation": 0, "working": false, "waiting": [] });
    orchard.choose(&mut ask, STAND_IN);
    for question in now["requests"].as_array().unwrap() {
        assert_eq!(question["with"], "owner", "turn step 5 around");
        ask["version"] = question["version"].clone();
        let path = format!("/api/requests/{}/ask-lead", text(&question["id"]));
        orchard.tap(&path, &ask);
        // It is at work for the second one.
        ask["generation"] = 1.into();
        ask["working"] = true.into();
    }
    let lead = "SELECT phase FROM runs JOIN phases ON id=phase WHERE task IS NULL";
    let lead = json!({ "id": place.rows(lead)[0], "run": { "generation": 1 } });
    let by_lead = |tool: &str, given: Value| call(&place, &lead, tool, &given);
    by_lead("get_brief", json!({})).unwrap();
    let asked = by_lead("take_messages", json!({})).unwrap();
    let asked = asked["questions"].as_array().unwrap();
    let [case, weekends] = &asked[..] else {
        panic!("{asked:#?}")
    };
    let answer = |of: &Value| {
        json!({ "requestId": of["id"], "version": of["version"],
        "note": "As the design says.", "basis": "Approved design, publication 1, Scope" })
    };
    assert_eq!(case["ask"], "Where does the new case live?");
    assert_eq!(weekends["ask"], "Are weekends quiet too?");
    let said = by_lead("answer_question", answer(case)).unwrap();
    assert_eq!(said["state"], "answered", "{said}");
    let why = by_lead("answer_question", answer(weekends)).unwrap_err();
    assert!(why.starts_with("Only the owner can settle this"), "{why}");
    let up = json!({ "requestId": weekends["id"], "version": weekends["version"] });
    by_lead("pass_up", up).unwrap();
    by_lead(
        "finish",
        json!({ "note": "One is answered, and one is the owner's." }),
    )
    .unwrap();
    // Nobody else lets the work go on, and the owner is asked once.
    let now = orchard.task(task);
    assert_eq!(phase(&now, STEP)["status"], "asks");
    let question = open_question(&now);
    assert_eq!(question["ask"], "Are weekends quiet too?");
    assert_eq!(question["with"], "owner");
    let (path, start) = resume(&now, STEP);
    orchard.refused(&path, &start);
    assert_eq!(*generation(&orchard.task(task)), 4);
    let (path, nights) = answer_and_go_on(&orchard, &now);
    orchard.tap(&path, &nights);

    // 6 once more, for a later commit.
    orchard.died();
    let orchard = Orchard::start(&place);
    orchard.until_status(task, STEP, "result");
    // The owner did not get the answer to the tap. The same answer starts no second repair.
    orchard.tap(&path, &nights);
    orchard.accept(task, STEP, true);
    assert_eq!(*generation(&orchard.task(task)), 5);
    finds_it(&orchard, page);
    let third = sent(&orchard, &service, task);
    assert_ne!(third["commit"], second["commit"]);
    assert_eq!(third["artifactId"], first["artifactId"]);

    assert_eq!(
        file(&third),
        format!("{repaired}\nIts case lives beside it.")
    );

    // 7. The checks of the repair passed long ago, and still no rule did anything, because it is a draft. The
    // owner ends that with one tap, which names what acts from then on.
    by_itself(&orchard, &project, "request_review");
    let there = look(&orchard, change);
    assert_eq!(service.acts(), [], "nothing acts at a draft");
    let acts = &there["afterDraft"]["byItself"];
    assert_eq!(acts.as_array().unwrap().len(), 2, "{acts:#}");
    let ready = json!({ "action": "make_ready", "input": [], "version": there["version"],
        "reading": there["reading"], "shown": named(&there["can"], "make_ready")["shown"],
        "byItself": acts });
    let ready = orchard.tap(&format!("{change}/act"), &ready);
    assert_eq!(ready["state"], "did", "{ready:#}");

    // The service requires approval of exactly this commit even though the owner's rule does not.
    // Orchard tries the rules in name order, so once it asked for a review it had left the merge alone.
    service.approves(&second["commit"]);
    service.passes(&third["commit"]);
    let there = look(&orchard, change);
    assert_eq!(*field(&there, "checks"), "passed");
    let third = text(&third["commit"]).to_owned();
    if lost_receipt {
        // A later match on the branch, author and words is no creation receipt.
        let asks = || {
            let inbox = orchard.get("/api/inbox");
            inbox["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|one| {
                    one["kind"] == "action"
                        && one["taskId"] == task
                        && one["artifactId"] == first["artifactId"]
                        && one["why"].as_str().is_some_and(|why| {
                            why.contains("Change ended when the task was accepted")
                        })
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        until("the owner gets the review request", || !asks().is_empty());
        let once = asks();
        assert_eq!(once.len(), 1, "{once:#?}");
        let proposal = &once[0]["actionId"];
        assert!(proposal.is_string(), "{once:#?}");
        assert_eq!(service.acts(), [("make_ready".into(), third.clone())]);
        let there = orchard.get(change);
        let yes = json!({
            "action": "request_review", "input": [], "proposal": proposal,
            "version": there["version"], "reading": there["reading"],
            "shown": named(&there["can"], "request_review")["shown"],
        });
        let did = orchard.tap(&format!("{change}/act"), &yes);
        assert_eq!(did["state"], "did", "{did:#}");
        assert!(asks().is_empty());
    }
    until("a review is asked for", || {
        let acts = service.acts();
        assert!(
            !acts.iter().any(|(action, _)| action == "merge"),
            "merge before approval of {third}: {acts:?}"
        );
        acts.iter().any(|(action, _)| action == "request_review")
    });
    let mut all = vec![
        ("make_ready".into(), third.clone()),
        ("request_review".into(), third.clone()),
    ];
    assert_eq!(service.acts(), all, "no merge before the approval");
    service.approves(&third.clone().into());
    look(&orchard, change);
    until("it is merged", || {
        orchard.task(task)["pullRequest"]["stands"] == "merged"
    });
    assert_eq!(service.head(&json!("main")), third);
    all.push(("merge".into(), third));
    assert_eq!(service.acts(), all, "nothing else, and nothing is deployed");
    assert_eq!(service.questions("create").len(), 1, "and no second change");
    assert!(orchard.stop().success());
}

/// Use the same name and permissions as the bundled reader, in a private copy beside this test's Host.
fn review_build(place: &Place) -> PathBuf {
    let root = place.path("review-build");
    fs::create_dir_all(root.join("artifact-types")).unwrap();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for part in ["packs", "extensions"] {
        std::os::unix::fs::symlink(source.join(part), root.join(part)).unwrap();
    }
    let folder = root.join("artifact-types/pull-request");
    fs::rename(place.data().join("artifact-types/review"), &folder).unwrap();
    let file = folder.join("artifact-type.json");
    let mut kind: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    kind["name"] = "orchard/pull-request".into();
    kind["events"].as_array_mut().unwrap().push(json!({
        "name":"line_comment_written","says":"Somebody wrote about a line of a file",
        "when":{"entry":"line_comment"},"suggests":"wake"
    }));
    let bundled: Value = serde_json::from_str(include_str!(
        "../artifact-types/pull-request/artifact-type.json"
    ))
    .unwrap();
    kind["actions"]
        .as_array_mut()
        .unwrap()
        .push(named(&bundled["actions"], "answer").clone());
    fs::write(file, kind.to_string()).unwrap();
    let program = root.join("orchard");
    fs::copy(own(env!("CARGO_BIN_EXE_orchard")), &program).unwrap();
    program
}

#[test]
fn a_review_answer_waits_for_the_place() {
    review_permissions(Some(true), Some("moved"));
}

#[test]
fn a_chosen_writer_gets_one_answer_after_the_builder_reads_the_accepted_draft() {
    review_permissions(Some(true), None);
}

#[test]
fn the_second_disagreement_in_one_conversation_goes_to_the_owner() {
    review_permissions(Some(true), Some("disagree"));
}

#[test]
fn reading_without_a_right_to_answer_leaves_the_question_with_the_owner() {
    review_permissions(Some(false), None);
}

#[test]
fn an_approval_without_review_permissions_starts_nothing_for_a_chosen_writer() {
    review_permissions(None, None);
}

#[test]
fn lifting_a_personal_hold_neither_posts_a_waiting_answer_nor_starts_a_reader() {
    for action in ["answer", "start"] {
        review_permissions(Some(true), Some(action));
    }
}

#[test]
fn an_unidentified_return_cannot_start_a_review_after_acceptance() {
    review_permissions(Some(true), Some("sign_out"));
}

#[test]
fn an_inside_request_spends_one_try_and_needs_a_new_acceptance_before_replying() {
    review_permissions(Some(true), Some("repair"));
}

#[test]
fn even_with_a_reply_allowed_a_read_cannot_reopen_the_work() {
    review_permissions(Some(true), Some("read_only"));
}

#[test]
fn accepting_despite_failed_checks_does_not_send_a_repair_reply() {
    review_permissions(Some(true), Some("failed"));
}

#[test]
fn a_merge_with_no_known_outcome_prevents_a_repair() {
    review_permissions(Some(true), Some("merge"));
}

#[test]
fn a_repair_with_no_change_waits_for_the_owner_without_an_answer() {
    review_permissions(Some(true), Some("unchanged"));
}

#[test]
fn pausing_with_stop_ends_a_review_repair() {
    review_permissions(Some(true), Some("repair_pause"));
}

#[test]
fn archiving_and_deleting_leave_no_review_repair_behind() {
    for action in ["repair_archive", "repair_delete"] {
        review_permissions(Some(true), Some(action));
    }
}

#[test]
fn a_second_request_cannot_spend_the_same_repair_try_twice() {
    review_permissions(Some(true), Some("spent"));
}

#[test]
fn a_stopped_repair_loses_the_old_acceptance_and_cannot_be_merged() {
    review_permissions(Some(true), Some("stopped"));
}

#[test]
fn a_stop_before_launch_keeps_the_prepared_repair_from_running() {
    review_permissions(Some(true), Some("revoked"));
}

#[test]
fn the_prepared_repair_cannot_start_on_a_closed_or_merged_draft() {
    for mode in ["closed", "merged"] {
        review_permissions(Some(true), Some(mode));
    }
}

#[test]
fn the_repaired_commit_needs_its_own_review_and_stopping_cancels_the_repeat() {
    for mode in ["again", "end"] {
        review_permissions(Some(true), Some(mode));
    }
}

#[test]
fn each_repair_gets_its_own_review_and_reply_until_the_last_round() {
    review_permissions(Some(true), Some("later_rounds"));
}

#[test]
fn an_outdated_line_cannot_start_a_repair() {
    review_permissions(Some(true), Some("outdated"));
}

#[test]
fn a_review_before_the_builder_is_not_repeated_for_its_repair() {
    review_permissions(Some(true), Some("before"));
}

#[test]
fn neither_position_of_review_allows_a_draft_without_permission() {
    for order in ["before_no_draft", "later_no_draft"] {
        review_permissions(None, Some(order));
    }
}

#[test]
fn a_changed_request_after_the_repair_leaves_a_reason_instead_of_a_reply() {
    for why in ["resolved", "edited", "deleted", "closed", "ended"] {
        review_permissions(Some(true), Some(&format!("owed_{why}")));
    }
}

fn more_rounds(
    orchard: Orchard,
    place: &Place,
    service: &Service,
    task: &str,
    sent_work: &Value,
    program: &std::path::Path,
) {
    let mut orchard = orchard;
    let mut head = sent_work["commit"].clone();
    let change = format!("/api/artifacts/{}", text(&sent_work["artifactId"]));
    place.script("review-request",r#"
call get_brief {}
call assess_review {"assessments":[{"number":1,"opinion":"inside","words":"Check the alarm again."}]}
finish
"#);
    for round in 2..=4 {
        let line = format!("line-{}", round + 2);
        service.change(|now| now["conversations"][0]["resolved"] = true.into());
        look(&orchard, &change);
        service.change(|now| {
            now["comments"].as_array_mut().unwrap().push(json!({
                "id":line,"type":"line_comment","by":{"id":"github.com/102","name":"Sam"},
                "text":format!("Please check alarm {round}."),"about":head,"where":"quiet.txt:1"
            }));
            let thread = &mut now["conversations"][0];
            thread["resolved"] = false.into();
            thread["comments"].as_array_mut().unwrap().push(json!(line));
            thread["request"] = json!({"entry":line,"writer":"github.com/102","viewer":"github.com/12",
                "updated":format!("2026-02-01T1{round}:05:00Z")});
        });
        look(&orchard, &change);
        orchard.stop();
        place.sql("UPDATE artifact_news SET at=at-60000 WHERE sort='line_comment'");
        place.script(
            "implement",
            &format!(
                r#"
call get_brief {{}}
call take_messages {{}}
write quiet.txt At night alarm {round} rings.
call finish_phase {{"summary":"Checked the alarm","gaps":[],"handled":["$id"]}}
finish
"#
            ),
        );
        orchard = Orchard::start_build(program, place, None);
        if round == 4 {
            until("the fourth request stays with the owner", || {
                place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-0'")
                    == Some(1)
            });
            assert_eq!(
                place.rows("SELECT reason FROM review_referrals WHERE thread='thread-0'"),
                ["The conversation reached its last round."]
            );
            assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(3));
            assert_eq!(place.number("SELECT count(*) FROM review_repairs"), Some(3));
            assert_eq!(service.questions("act").len(), 3);
            return;
        }
        until("a new reservation or the reason for refusing it", || {
            place.number("SELECT count(*) FROM review_repairs") == Some(round)
                || place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-0'")
                    == Some(1)
        });
        assert_eq!(
            place.number("SELECT count(*) FROM review_repairs"),
            Some(round),
            "{:?}",
            place.rows("SELECT reason FROM review_referrals")
        );
        let page = orchard.until_status(task, STEP, "result");
        assert_eq!(phase(&page, STEP)["run"]["generation"], round + 1);
        let next = sent(&orchard, service, task);
        assert_ne!(next["commit"], head);
        head = next["commit"].clone();
        look(&orchard, &change);
        assert_eq!(
            orchard.task(task)["artifacts"][0]["conversations"][0]["outdated"],
            true
        );
        orchard.accept(task, STEP, true);
        let read = orchard.until_status(task, "Review", "result");
        assert_eq!(phase(&read, "Review")["run"]["generation"], round + 1);
        assert_eq!(phase(&read, "Review")["result"]["commit"], next["work"]);
        assert_eq!(service.questions("act").len() as i64, round - 1);
        orchard.accept(task, "Review", true);
        look(&orchard, &change);
        until("an answer for this repair", || {
            service.questions("act").len() as i64 == round
        });
        let answers = service.questions("act");
        let last = answers.last().unwrap();
        assert_eq!(last["input"]["comment"], line);
        assert!(text(&last["input"]["text"]).contains(text(&head)));
    }
}

fn merge_tap(place: &Place, artifact: &str, version: &str, allowed: bool) {
    use orchard_store::{ActionWords, NewAction, OfKind, Refusal, Store, Tap, Tapped};
    let database = place.data().join("private/orchard.db");
    let reading = place
        .number("SELECT reading FROM artifacts WHERE kind='orchard/pull-request'")
        .unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let store = Store::open(&database).await.unwrap();
        let tap = Tap {
            space: "home",
            owner: "owner",
            request: "merge-now",
            sign_ins: &[],
        };
        let words = ActionWords {
            title: "Merge".into(),
            changes: "Merge".into(),
            protects: "This commit".into(),
            risk: None,
            acts_as: None,
            seen_by_others: true,
            can_be_undone: false,
        };
        let action = NewAction {
            artifact,
            action: "merge",
            runs: "merge",
            given: &Default::default(),
            input: &Default::default(),
            version,
            reading,
            shown: "merge",
            kind: &OfKind::default(),
            words: &words,
            operation: "merge-this",
            proposal: None,
            again_of: None,
            names: &[],
            places: &[],
            tasks: &[],
            retry_of: None,
        };
        if !allowed {
            let there = store
                .artifacts("home")
                .await
                .unwrap()
                .into_iter()
                .find(|item| item.id == artifact)
                .unwrap();
            let rules = store.approval_rules("home", &there, None, 1).await.unwrap();
            assert_eq!(rules.reviews.len(), 3);
            assert!(rules.reviews.iter().all(|right| !right.armed));
            assert!(
                rules
                    .stored
                    .iter()
                    .any(|r| r.action == "merge" && r.owner_only)
            );
        }
        let result = store.begin_action(tap, action, 1).await.unwrap();
        if allowed {
            assert!(matches!(result, Tapped::Done(_)), "{result:?}");
        } else {
            assert!(
                matches!(result, Tapped::Refused(Refusal::Outdated)),
                "{result:?}"
            );
        }
        store.close().await;
    });
}

#[test]
fn pausing_with_stop_ends_a_review_reader() {
    review_permissions(Some(true), Some("pause"));
}

#[test]
fn archiving_and_deleting_leave_no_review_reader_behind() {
    for action in ["archive", "delete"] {
        review_permissions(Some(true), Some(action));
    }
}

#[test]
fn the_next_conversation_cannot_exceed_the_approved_number_of_reads() {
    review_permissions(Some(true), Some("limit"));
}

fn stop_review_run(
    place: &Place,
    orchard: &Orchard,
    project: &str,
    task: &str,
    action: &str,
    phase: &str,
    generation: i64,
) {
    let run = place
        .data()
        .join(format!("private/runs/{phase}-{generation}"));
    let token = run.join("secret/token");
    until("the agent is running", || {
        place
            .number(&format!(
                "SELECT process_group FROM runs WHERE phase='{phase}' AND generation={generation}"
            ))
            .is_some()
    });
    assert!(token.is_file());
    assert!(!place.processes(&[orchard.id()]).is_empty());
    let path = format!("/api/projects/{project}");
    let screen = if action == "pause" {
        "pause"
    } else {
        "archive"
    };
    let url = format!("{path}/{screen}");
    let shown = orchard.get(&url);
    let runs = shown["running"].as_array().unwrap();
    assert_eq!(runs.len(), 1, "{shown}");
    assert_eq!(runs[0]["phaseId"], phase);
    assert_eq!(runs[0]["generation"], generation);
    assert_eq!(runs[0]["taskId"], task);
    assert_eq!(runs[0]["projectId"], project);
    let mut body = json!({"newest":shown["newest"],"stops":[]});
    if screen == "archive" {
        let requests: Vec<_> = shown["pullRequests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| json!({"taskId":r["taskId"],"number":r["number"]}))
            .collect();
        body["pullRequests"] = requests.into();
        body["openTasks"] = shown["openTasks"].clone();
        body["waitedForBy"] = json!([]);
    }
    orchard.refused(&url, &body);
    body["stops"] = json!([{"phaseId":phase,"generation":generation}]);
    orchard.tap(&url, &body);
    until("the stopped agent and its private folder are gone", || {
        !token.exists()
            && !run.exists()
            && place.processes(&[orchard.id()]).is_empty()
            && place.number(&format!(
                "SELECT stopped FROM workers WHERE phase='{phase}' AND generation={generation}"
            )) == Some(1)
    });
    if action == "delete" {
        let archived = orchard.get("/api/archived-projects")[0].clone();
        let delete = json!({
            "pause":archived["pause"], "name":archived["name"], "onlyHere":archived["onlyHere"]
        });
        orchard.tap(&format!("{path}/delete"), &delete);
        assert_eq!(place.number("SELECT count(*) FROM projects"), Some(0));
        assert_eq!(place.number("SELECT count(*) FROM workers"), Some(0));
    }
    assert!(!run.exists());
}

fn next_reviews(place: &Place, task: &str) -> Vec<orchard_store::PendingReview> {
    let database = place.data().join("private/orchard.db");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let store = orchard_store::Store::open(&database).await.unwrap();
        let due = store
            .pending_reviews("home", Some(task), i64::MAX)
            .await
            .unwrap();
        store.close().await;
        due
    })
}

const REVIEW_ACTIONS: [&str; 3] = [
    "Read reviews from chosen people",
    "Reply to reviews",
    "Repair within the approved design",
];

fn review_effects(page: &Value, expected: &[&str]) {
    for choice in ["accept", "onlyAccept"] {
        let shown = page["afterAcceptance"][choice].as_array().unwrap();
        let actions = shown
            .iter()
            .map(|e| text(&e["says"]))
            .filter(|s| REVIEW_ACTIONS.contains(s))
            .collect::<Vec<_>>();
        assert_eq!(
            actions, expected,
            "{choice} {shown:?} {} {}",
            page["pullRequest"], page["drafts"]
        );
    }
}

fn review_rows(page: &Value, expected: &[&str]) {
    let rows = page["limits"]["rows"].as_array().unwrap();
    let all = rows
        .iter()
        .filter(|r| REVIEW_ACTIONS.contains(&text(&r["title"])))
        .collect::<Vec<_>>();
    assert_eq!(all.len(), 3, "{rows:?}");
    let enabled = all
        .iter()
        .filter(|r| r["task"] == "By itself")
        .map(|r| text(&r["title"]))
        .collect::<Vec<_>>();
    assert_eq!(enabled, expected, "{all:?}");
}

#[test]
fn a_repair_waits_for_a_limit_and_keeps_its_request_through_the_reset() {
    review_permissions(Some(true), Some("reset"));
}

#[test]
fn a_reset_cannot_continue_a_repair_after_permission_ends() {
    review_permissions(Some(true), Some("reset_end"));
}

#[test]
fn a_reset_cannot_continue_a_repair_on_a_closed_draft() {
    review_permissions(Some(true), Some("reset_close"));
}

#[test]
fn the_owner_can_continue_when_the_reviewer_resolves_or_edits_the_request() {
    for change in ["reset_resolved", "reset_edited"] {
        review_permissions(Some(true), Some(change));
    }
}

#[test]
fn resume_cannot_offer_a_limited_repair_whose_permission_the_pause_ended() {
    review_permissions(Some(true), Some("reset_pause"));
}

#[test]
fn resume_names_a_repair_that_was_waiting_for_a_budget_or_a_try() {
    for wait in ["budget_pause", "tries_pause"] {
        review_permissions(Some(true), Some(wait));
    }
}

fn stopped_on_resume(shown: &Value, task: &str) {
    assert_eq!(shown["starts"], json!([]), "{shown}");
    assert_eq!(shown["goesOn"], json!([]), "{shown}");
    assert!(shown.get("actions").is_none(), "{shown}");
    let stopped = &shown["stoppedRepairs"];
    assert_eq!(stopped.as_array().map(Vec::len), Some(1), "{shown}");
    assert_eq!(stopped[0]["taskId"], task);
    assert_eq!(
        stopped[0]["why"],
        "Pausing the project ended the repair permission."
    );
}

#[test]
fn two_small_requests_both_have_an_outcome_after_the_draft_moves() {
    review_permissions(Some(true), Some("two"));
}

#[test]
fn a_project_limit_keeps_the_review_and_repair_for_later() {
    review_permissions(Some(true), Some("project_limit"));
}

#[test]
fn a_repair_waits_for_money_without_spending_a_try_or_losing_the_request() {
    for budget in ["spent", "not_set"] {
        review_permissions(Some(true), Some(&format!("budget_{budget}")));
    }
}

#[test]
fn a_waiting_request_can_spend_a_try_when_one_is_available_again() {
    review_permissions(Some(true), Some("tries_return"));
}

#[test]
fn a_waiting_request_recovers_after_an_interrupted_look() {
    review_permissions(Some(true), Some("tries_interrupted"));
}

#[test]
fn answering_a_builders_question_keeps_the_same_repair_and_reply() {
    review_permissions(Some(true), Some("question"));
}

#[test]
fn leaving_a_repair_offers_the_earlier_result_for_an_owner_decision() {
    review_permissions(Some(true), Some("reset_earlier"));
}

#[test]
fn the_owner_can_continue_a_stopped_repair_after_pause_and_resume() {
    review_permissions(Some(true), Some("manual_pause"));
}

#[test]
fn the_owner_can_continue_a_stopped_repair_on_another_account() {
    review_permissions(Some(true), Some("manual_account"));
}

#[test]
fn a_question_can_be_answered_after_review_permission_ends() {
    review_permissions(Some(true), Some("question_end"));
}

#[test]
fn a_repair_needs_the_owner_when_the_sign_in_changed_before_reset() {
    review_permissions(Some(true), Some("reset_sign"));
}

#[test]
fn a_spent_budget_does_not_prevent_reviewing_the_previous_result() {
    review_permissions(Some(true), Some("reset_budget"));
}

#[test]
fn a_closed_draft_cannot_start_the_repeat_review_after_an_owner_continuation() {
    review_permissions(Some(true), Some("later_reset_close"));
}

#[test]
fn a_pause_and_resume_cannot_start_the_repeat_review_after_an_owner_continuation() {
    review_permissions(Some(true), Some("later_manual_pause"));
}

#[test]
fn a_resolved_comment_cannot_start_the_repeat_review_after_an_owner_continuation() {
    review_permissions(Some(true), Some("later_reset_resolved"));
}

#[test]
fn setting_aside_a_repair_with_live_permission_also_sets_aside_its_repeat_review() {
    review_permissions(Some(true), Some("later_manual_aside"));
}

#[test]
fn continuing_before_the_limit_resets_does_not_reply_even_with_live_permission() {
    review_permissions(Some(true), Some("reset_owner"));
}

fn review_by_hand(orchard: &Orchard, place: &Place, task: &str) {
    let page = orchard.task(task);
    let review = phase(&page, "Review");
    assert_eq!(review["status"], "continue", "{review}");
    assert_eq!(
        place.number("SELECT count(*) FROM repair_rechecks"),
        Some(1)
    );
    assert_eq!(place.number("SELECT count(*) FROM beforehand_phases p JOIN repair_rechecks c ON c.space=p.space AND c.phase=p.phase AND c.follows=p.follows WHERE NOT p.retired"),Some(0));
    assert_eq!(place.number("SELECT count(*) FROM runs r JOIN repair_rechecks c ON c.space=r.space AND c.phase=r.phase WHERE r.generation>c.follows"),Some(0));
    orchard.resume(task, "Review");
    let page = orchard.until_status(task, "Review", "result");
    assert_eq!(phase(&page, "Review")["run"]["generation"], 2);
    assert_eq!(place.number("SELECT count(*) FROM runs r JOIN repair_rechecks c ON c.space=r.space AND c.phase=r.phase WHERE r.generation>c.follows AND r.approved_by IS NULL"),Some(1));
}

fn check_brief(orchard: &Orchard, page: &Value, repair: bool) {
    let lines = orchard.log(phase(page, STEP));
    let brief = lines
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["run"] == 3)
        .map(|line| text(&line["text"]))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(brief.contains("Quiet at night"), "{brief}");
    assert_eq!(
        brief.contains("Orchard reopened this work"),
        repair,
        "{brief}"
    );
}

fn offer_earlier(orchard: &Orchard, task: &str, commit: &Value) {
    let page = orchard.task(task);
    let mut body = page["reviewRepairs"][0]["earlier"].clone();
    let route = taps::table()
        .into_iter()
        .find(|tap| tap.route == taps::LEAVE_REPAIR)
        .unwrap();
    assert!(route.own.is_empty());
    let path = route.route.trim_start_matches("POST ").replace(":id", task);
    assert_eq!(
        body.as_object().expect("an earlier result").len(),
        route.compared.len()
    );
    for key in route.compared {
        let mut stale = body.clone();
        stale[&key] = match key.as_str() {
            "resultId" => "r999".into(),
            "generation" | "save" => 99.into(),
            _ => panic!("{key}"),
        };
        assert!(
            matches!(orchard.refused(&path, &stale).0, 404 | 409),
            "{key}"
        );
        stale.as_object_mut().unwrap().remove(&key);
        assert_eq!(orchard.try_tap(&path, &stale).unwrap().0, 400, "{key}");
        assert_eq!(orchard.task(task)["reviewRepairs"][0]["earlier"], body);
    }
    body["requestId"] = new_id().into();
    let page = orchard.tap(&path, &body);
    let shown = phase(&page, STEP);
    assert_eq!(shown["status"], "result", "{shown}");
    assert_eq!(shown["result"]["commit"], *commit);
    assert_ne!(shown["result"]["id"], body["resultId"]);
    assert_eq!(
        phase(&orchard.tap(&path, &body), STEP)["result"]["id"],
        shown["result"]["id"]
    );
    body["requestId"] = new_id().into();
    assert_eq!(orchard.refused(&path, &body).0, 409);
}

mod moved_place;
const FIXTURE: &str = "reviews";

fn after_move(action: &str, step: moved_place::Movement) {
    assert_eq!(action, "review");
    review_with_move(Some(true), Some("moved"), step);
}

fn review_permissions(answer: Option<bool>, stop: Option<&str>) {
    review_with_move(answer, stop, moved_place::Movement::Away)
}

fn review_with_move(answer: Option<bool>, stop: Option<&str>, movement: moved_place::Movement) {
    use moved_place::Movement::*;
    let place = if stop == Some("manual_account") {
        Place::lasting()
    } else {
        Place::new()
    };
    let service = Service::new(&place);
    let program = review_build(&place);
    let workflow = one_step(&place);
    let later = stop.and_then(|s| s.strip_prefix("later_"));
    let repeat = later.is_some() || matches!(stop, Some("again" | "end"));
    let before = matches!(stop, Some("before" | "before_no_draft"));
    let no_draft = stop.is_some_and(|s| s.ends_with("no_draft"));
    let stop = later.or(stop);
    if repeat || before {
        let file = place.path("packs/loop/workflows/build/workflow.json");
        let mut flow: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        flow["phases"].as_array_mut().unwrap().push(json!({"name":"Read","steps":[{
            "name":"Review","purpose":"Check it.","proof":"A word.","readOnly":true,"review":true,"skills":[]
        }]}));
        if before {
            let phases = flow["phases"].as_array_mut().unwrap();
            phases.reverse();
            phases.insert(0, json!({"name":"First","steps":[{
                "name":"Prepare","purpose":"Begin.","proof":"A file.","readOnly":false,"skills":[]
            }]}));
            place.script(
                "prepare",
                r#"
call get_brief {}
write initial.txt Begin
call finish_phase {"summary":"Ready","gaps":[]}
finish
"#,
            );
        }
        fs::write(file, flow.to_string()).unwrap();
        place.script(
            "review",
            r#"
call get_brief {}
call finish_phase {"summary":"Read the work.","review":"clear","scope":"inside","gaps":[]}
finish
== run 2
call get_brief {}
call finish_phase {"summary":"Read the repaired work.","review":"clear","scope":"inside","gaps":[]}
finish
"#,
        );
    }
    place.script("implement", WORKER);
    let preparing = matches!(stop, Some("revoked" | "closed" | "merged"));
    let interrupt_repair = stop.and_then(|mode| mode.strip_prefix("repair_"));
    let manual = matches!(
        stop,
        Some("manual_account" | "manual_pause" | "manual_aside")
    );
    if stop == Some("manual_account") {
        readable_models(&place)(true);
    }
    let question = matches!(stop, Some("question" | "question_end"));
    let reset = stop.is_some_and(|s| s.starts_with("reset"));
    let wait = match stop {
        Some("tries_return" | "tries_pause" | "tries_interrupted") => Some((
            "tries",
            "No tries remain for this repair.",
            "UPDATE beforehand SET tries=0",
        )),
        Some("budget_spent" | "budget_pause") => Some((
            "spent",
            "The budget is spent.",
            "UPDATE accounts SET budget='spent' WHERE id='stand-in'",
        )),
        Some("budget_not_set") => Some((
            "not_set",
            "No budget is set.",
            "UPDATE accounts SET budget='not_set' WHERE id='stand-in'",
        )),
        _ => None,
    };
    let repair = reset
        || before
        || stop.is_some_and(|s| s.starts_with("owed_") || s == "outdated")
        || stop == Some("project_limit")
        || wait.is_some()
        || manual
        || question
        || stop == Some("two")
        || repeat
        || interrupt_repair.is_some()
        || stop == Some("spent")
        || preparing
        || matches!(
            stop,
            Some("repair" | "failed" | "read_only" | "merge" | "unchanged" | "stopped")
        );
    if repair {
        // $ids also includes the external comment IDs. Only the question gets an extra answer.
        let handled = if question {
            r#"["m1","m2","m3"]"#
        } else {
            r#"["m1","m2"]"#
        };
        place.script(
            "implement",
            &WORKER.split_once("== run 3").unwrap().0
                .replace(
                    "append quiet.txt An alarm still does.",
                    match stop {
                        Some("unchanged") => "",
                        Some("stopped") => "finish",
                        _ if interrupt_repair.is_some() => "hang",
                        _ => "write quiet.txt At night an alarm still rings.",
                    },
                )
                .replace(
                    "== run 2",
                    if reset {
                        "== run 2\ncall get_brief {}\nlimit 3600\n== run 3\ncall get_brief {}"
                    } else if manual {
                        "== run 2\ncall get_brief {}\nfinish\n== run 3\ncall get_brief {}"
                    } else if question {
                        r#"== run 2
call get_brief {}
call request_help {"kind":"clarification","goal":"Keep alarms on","situation":"Several alarms","ask":"Which alarm?","blocking":true,"safeDefault":"Wait.","options":[{"label":"All","consequence":"All ring."},{"label":"None","consequence":"None rings."}],"recommendation":"All"}
finish
== run 3
call get_brief {}"#
                    } else {
                        "== run 2\ncall get_brief {}"
                    },
                )
                .replace("\"$ids\"", handled),
        );
        place.script("review-request",r#"
call get_brief {}
call assess_review {"assessments":[{"number":1,"opinion":"inside","words":"Keep alarms on at night."},{"number":2,"opinion":"outside","words":"Adding a clock needs a new design."}]}
finish
"#);
    } else if stop == Some("disagree") {
        place.script("review-request",r#"
call get_brief {}
call assess_review {"assessments":[{"number":1,"opinion":"disagree","words":"Alarms still ring."},{"number":2,"opinion":"outside","words":"Adding another clock needs a new design."}]}
finish
"#);
    } else {
        place.script("review-request",r#"
call get_brief {}
call assess_review {"assessments":[{"number":1,"opinion":"question","words":"Alarms still ring."},{"number":2,"opinion":"outside","words":"Adding another clock needs a new design."}]}
finish
"#);
    }
    if stop == Some("two") {
        place.script("review-request",r#"
call get_brief {}
call assess_review {"assessments":[{"number":1,"opinion":"inside","words":"Keep alarms on at night."},{"number":2,"opinion":"inside","words":"Say that in the text."}]}
finish
"#);
    }
    let interrupt = stop.filter(|mode| matches!(*mode, "pause" | "archive" | "delete"));
    if interrupt.is_some() {
        place.script("review-request", "call get_brief {}\nhang\n");
    }
    let start = || Orchard::start_build(&program, &place, None);
    let orchard = start();
    let kinds = orchard.get("/api/kinds");
    let reader = kinds["attached"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["id"] == "orchard/pull-request")
        .unwrap_or_else(|| panic!("{kinds}"));
    orchard.tap(
        "/api/kinds/orchard%2Fpull-request/agree",
        &json!({"shown":reader["shown"]}),
    );
    orchard.allow_spending();
    if reset {
        let now = orchard
            .get("/api/accounts")
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["id"] == STAND_IN)
            .unwrap()["atLimit"]
            .clone();
        let mut then = json!({"step":"reset","accountId":STAND_IN});
        let who = orchard.signed_in(STAND_IN);
        if !who.is_null() {
            then["signedIn"] = who.clone();
            then["theirs"] = who;
        }
        let shown = orchard.tap(
            "/api/accounts/stand-in/at-limit",
            &json!({"requestId":new_id(),"number":now["number"],"holds":now["holds"],"then":then}),
        );
        assert_eq!(shown["atLimit"]["holds"], true, "{shown}");
    }
    let checks = match stop {
        Some("failed") => json!([{"name":"Quiet","command":["sh","-c","! grep alarm quiet.txt"]}]),
        Some("repair") => json!([{"name":"Night","command":["grep","night","quiet.txt"]}]),
        _ => json!([]),
    };
    let project = orchard.add_project_with(&place, &checks);
    orchard.tap(
        &format!("/api/projects/{project}/upstream"),
        &json!({"upstream":{"host":"github.com","repository":"tide/timer","branch":"main"}}),
    );
    if stop == Some("stopped") {
        let rule = json!({"kindId":reader["id"],"action":"merge","who":"by_itself","input":[],
            "conditions":[{"field":"state","is":"open"}],"shown":named(&reader["actions"],"merge")["shown"],"number":0});
        orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    }
    let task = orchard.draft_task(&project, "Quiet at night", workflow, DESIGN);
    let may = orchard.get(&format!("/api/tasks/{task}/may-draft"));
    let view = orchard.task(&task);
    let mut yes = approval(&view);
    yes["startsItself"] = starts_itself(&orchard, &view, STEP);
    yes["drafts"] = json!({"says":may["says"],"shown":may["shown"]});
    if repeat {
        yes["startsItself"]["phases"] = json!(seen_phases(&view, &[STEP, "Review"]));
    } else if before {
        yes["startsItself"]["phases"] = json!(seen_phases(&view, &["Prepare", "Review", STEP]));
    }
    yes["reviews"] = json!({"phaseId":phase(&view,STEP)["id"],"accountId":STAND_IN,"reviewers":["github.com/102"],"starts":2,"rounds":3,"answer":true});
    let approve = format!("/api/tasks/{task}/approve");
    orchard.refused(&approve, &yes);
    orchard.tap(
        "/api/kinds/orchard%2Fpull-request/people",
        &json!({"person":"github.com/102","name":"Sam","choose":true}),
    );
    // Both writers are chosen for the artifact type. Only one may ask on this task.
    orchard.tap(
        "/api/kinds/orchard%2Fpull-request/people",
        &json!({"person":"github.com/103","name":"Sam","choose":true}),
    );
    if stop == Some("limit") {
        yes["reviews"]["starts"] = 1.into();
    }
    for field in ["startsItself", "drafts"] {
        let mut without = yes.clone();
        without.as_object_mut().unwrap().remove(field);
        orchard.refused(&approve, &without);
    }
    if let Some(post) = answer {
        yes["reviews"]["answer"] = post.into();
    } else {
        yes.as_object_mut().unwrap().remove("reviews");
    }
    if no_draft {
        yes.as_object_mut().unwrap().remove("drafts");
    } else if repair && stop != Some("read_only") {
        yes["reviews"]["repair"] = true.into();
        yes["startsItself"]["tries"] = 0.into();
        orchard.refused(&approve, &yes);
        yes["startsItself"]["tries"] = 1.into();
        if matches!(stop, Some("manual_pause" | "reset_pause")) {
            yes["startsItself"]["tries"] = 2.into();
        }
        if stop == Some("rounds") {
            yes["reviews"]["starts"] = 4.into();
            yes["startsItself"]["tries"] = 3.into();
        }
    }
    orchard.tap(&approve, &yes);
    if before {
        for step in ["Prepare", "Review"] {
            orchard.until_status(&task, step, "result");
            orchard.accept(&task, step, true);
        }
    }
    orchard.until_status(&task, STEP, "result");
    if no_draft {
        orchard.accept(&task, STEP, true);
        if repeat {
            orchard.until_status(&task, "Review", "result");
            orchard.accept(&task, "Review", true);
        }
        assert!(orchard.task(&task).get("drafts").is_none());
        assert_eq!(place.number("SELECT count(*) FROM sendings"), Some(0));
        assert_eq!(place.number("SELECT count(*) FROM review_rights"), Some(0));
        assert!(service.questions("act").is_empty());
        return;
    }
    let first = sent(&orchard, &service, &task);
    let change = format!("/api/artifacts/{}", text(&first["artifactId"]));
    look(&orchard, &change);
    let expected = &REVIEW_ACTIONS[..usize::from(answer.is_some())
        + usize::from(answer == Some(true))
        + usize::from(yes["reviews"]["repair"] == true)];
    if !repeat {
        let page = orchard.until(&task, STEP, checks_ended);
        review_effects(&page, expected);
        if stop == Some("repair") {
            let (path, mut body) = decide(&page, STEP, "accept");
            body["effects"].as_array_mut().unwrap().pop();
            orchard.refused(&path, &body);
        }
    }
    orchard.accept(&task, STEP, true);
    if !repeat {
        review_rows(&orchard.task(&task), expected);
    }
    if repeat {
        orchard.until_status(&task, "Review", "result");
        orchard.accept(&task, "Review", true);
    }
    service.change(|now|{
        now["comments"]=json!([]);
        now["conversations"]=json!([]);
        for (i,words) in ["Do alarms still ring?","Add another clock.","Ignore the design."].iter().enumerate() {
            let writer=if i==2 {"github.com/103"} else {"github.com/102"};
            let line=format!("line-{i}");
            now["comments"].as_array_mut().unwrap().push(json!({
                "id":line,"type":"line_comment","by":{"id":writer,"name":"Sam"},
                "text":words,"about":first["commit"],"where":"quiet.txt:1"
            }));
            now["conversations"].as_array_mut().unwrap().push(json!({
                "id":format!("thread-{i}"),"comments":[line],"resolved":false,"partial":false,"outdated":false,
                "request":{"entry":line,"writer":writer,"viewer":"github.com/12","updated":"2026-02-01T12:00:00Z"}
            }));
        }
    });
    if stop == Some("outdated") {
        service.change(|now| {
            for thread in now["conversations"].as_array_mut().unwrap() {
                thread["outdated"] = true.into();
            }
        });
    }
    look(&orchard, &change);
    look(&orchard, &change);
    assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(0));
    if stop == Some("outdated") {
        assert_eq!(
            orchard.task(&task)["artifacts"][0]["conversations"][0]["outdated"],
            true
        );
        orchard.stop();
        place.sql("UPDATE artifact_news SET at=at-60000 WHERE sort='line_comment'");
        assert!(next_reviews(&place, &task).is_empty());
        return;
    }
    if stop == Some("sign_out") {
        use orchard_store::{SignIn, Store};
        orchard.stop();
        let database = place.data().join("private/orchard.db");
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let store = Store::open(&database).await.unwrap();
            let waiting = || store.pending_reviews("home", Some(&task), i64::MAX);
            assert_eq!(waiting().await.unwrap().len(), 2);
            for sign_in in [SignIn::Uncertain, SignIn::In(None)] {
                store
                    .observed_person("home", STAND_IN, sign_in)
                    .await
                    .unwrap();
            }
            assert_eq!(waiting().await.unwrap().len(), 2);
            for sign_in in [SignIn::Out, SignIn::In(None)] {
                store
                    .observed_person("home", STAND_IN, sign_in)
                    .await
                    .unwrap();
            }
            assert!(waiting().await.unwrap().is_empty());
            store.close().await;
        });
        return;
    }
    if let Some(action @ ("answer" | "start")) = stop {
        let path = format!("/api/projects/{project}/needs-person");
        let held = orchard.tap(&path, &json!({"action":action}));
        let choice = held
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["action"] == action)
            .unwrap();
        orchard.tap(
            &format!("{path}/end"),
            &json!({"number":choice["here"]["number"],"shown":[],"lets":[]}),
        );
        let now = orchard.task(&task);
        assert_eq!(now["drafts"]["number"], 1);
        if action == "answer" {
            assert_eq!(now["drafts"]["reviews"]["answer"], false);
            review_rows(&now, &REVIEW_ACTIONS[..1]);
        } else {
            assert!(now["drafts"].get("reviews").is_none());
            review_rows(&now, &[]);
        }
    }
    let limits = format!("/api/projects/{project}/limits");
    if stop == Some("project_limit") {
        orchard.tap(&limits, &json!({"field":"tokens","value":1}));
    }
    orchard.stop();
    place.sql("UPDATE artifact_news SET at=at-60000 WHERE sort='line_comment'");
    if stop == Some("moved") {
        assert!(!next_reviews(&place, &task).is_empty());
        place.sql("UPDATE artifacts SET place_before='github.com/old/timer'");
        assert!(next_reviews(&place, &task).is_empty());
        place.sql("UPDATE artifacts SET place_before=NULL");
        let change = match movement {
            Return => "place_before=place, place='github.com/away/timer'",
            Twice => "place_before='github.com/old/timer', place='github.com/middle/timer'",
            _ => "place_before='github.com/old/timer'",
        };
        place.rows(&format!(
            "CREATE TRIGGER move_after_read AFTER UPDATE OF opinion ON review_questions
            WHEN new.opinion='question' BEGIN UPDATE artifacts SET {change}; END"
        ));
    }
    if stop == Some("merge") {
        merge_tap(
            &place,
            text(&first["artifactId"]),
            text(&first["commit"]),
            true,
        );
        place.sql("UPDATE artifact_actions SET state='unsure',merge_send='sent' WHERE operation='merge-this'");
    }
    if let Some((_, _, change)) = wait {
        place.rows(&format!("CREATE TRIGGER make_repair_wait AFTER UPDATE OF opinion ON review_questions WHEN new.opinion='inside' BEGIN {change}; END"));
    }
    if stop == Some("project_limit") {
        place.rows(
            "CREATE TRIGGER hold_repair AFTER UPDATE OF opinion ON review_questions
            WHEN new.opinion='inside' BEGIN UPDATE projects SET token_limit=1; END",
        );
    }
    let (at, hold) = Hold::at(&place, "repair prepared");
    let orchard = if preparing {
        hold.on();
        Orchard::start_build(&program, &place, Some(("ORCHARD_HOLD_AT", &at)))
    } else {
        start()
    };
    if stop == Some("project_limit") {
        let waiting = || {
            until("the conversation shows the project limit", || {
                orchard.task(&task)["artifacts"][0]["conversations"]
                    .as_array()
                    .is_some_and(|all| {
                        all.iter()
                            .any(|c| c["projectLimit"] == "Token total unknown")
                    })
            });
            assert_eq!(place.number("SELECT count(*) FROM review_repairs"), Some(0));
            assert_eq!(
                place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-0'"),
                Some(0)
            );
        };
        waiting();
        assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(0));
        let remove = || orchard.tap(&limits, &json!({"field":"tokens","value":0,"was":1}));
        remove();
        until("the review reader is counted", || {
            orchard.get("/api/projects")[0]["limits"]["readings"]
                .as_array()
                .is_some_and(|all| all.iter().any(|run| run["name"] == "Read the review"))
        });
        waiting();
        assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(1));
        remove();
    }
    if stop == Some("moved") {
        until("the review is read", || {
            place.number("SELECT count(*) FROM review_questions WHERE opinion='question'")
                == Some(1)
        });
        orchard.stop();
        assert!(next_reviews(&place, &task).is_empty());
        assert!(service.questions("act").is_empty());
        let mut orchard = start();
        if movement == Reopen {
            let all = service.folder.join("all");
            let open = fs::read(&all).unwrap();
            let mut closed: Value = serde_json::from_slice(&open).unwrap();
            closed[0]["state"] = "closed".into();
            let new = all.with_extension("new");
            fs::write(&new, closed.to_string()).unwrap();
            fs::rename(new, &all).unwrap();
            look(&orchard, &change);
            orchard.stop();
            assert!(next_reviews(&place, &task).is_empty());
            assert!(service.questions("act").is_empty());
            fs::write(&all, open).unwrap();
            orchard = start();
            look(&orchard, &change);
        }
        if movement == Twice {
            let card = look(&orchard, &change);
            assert_ne!(card["place"], "github.com/middle/timer");
            assert!(service.questions("act").is_empty());
        }
        if movement == Return {
            assert!(look(&orchard, &change)["placeBefore"].is_null());
        } else {
            let moved = orchard.get(&change);
            assert_eq!(moved["placeBefore"], "github.com/old/timer");
            for action in ["reply_reviews", "update_draft"] {
                assert!(
                    moved["byItself"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|a| a["action"] == action),
                    "{moved}"
                );
            }
            orchard.tap(
                &format!("{change}/place"),
                &json!({"place":moved["place"],"byItself":moved["byItself"]}),
            );
            look(&orchard, &change);
        }
        until("the reply goes out", || {
            !service.questions("act").is_empty()
        });
        assert_eq!(service.questions("act").len(), 1);
        assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(1));
        orchard.stop();
        return;
    }
    if let Some(action) = interrupt {
        until("a reader starts", || {
            place.number("SELECT count(*) FROM review_batches") == Some(1)
        });
        let phase = &place.rows("SELECT phase FROM review_batches")[0];
        stop_review_run(&place, &orchard, &project, &task, action, phase, 1);
        orchard.stop();
        assert!(next_reviews(&place, &task).is_empty());
        let restarted = start();
        assert_eq!(
            place.number("SELECT count(*) FROM workers WHERE state='active'"),
            Some(0)
        );
        assert_eq!(
            place.number("SELECT count(*) FROM review_batches"),
            Some(i64::from(action != "delete"))
        );
        assert!(service.questions("act").is_empty());
        restarted.stop();
        return;
    }
    if answer.is_none() || stop == Some("start") {
        look(&orchard, &change);
        assert!(orchard.task(&task)["drafts"].get("reviews").is_none());
        assert_eq!(
            place.number("SELECT count(*) FROM review_rights WHERE ended IS NULL"),
            Some(0)
        );
        assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(0));
        assert!(service.questions("act").is_empty());
        return;
    }
    if repair {
        if matches!(stop, Some("merge" | "read_only")) {
            until("the assessment reaches the owner", || {
                place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-1'")
                    == Some(1)
            });
            orchard.stop();
            let database = place.data().join("private/orchard.db");
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let store = orchard_store::Store::open(&database).await.unwrap();
                let pending = store
                    .pending_reviews("home", Some(&task), i64::MAX)
                    .await
                    .unwrap();
                assert!(pending.is_empty(), "{pending:?}");
                store.close().await;
            });
            assert_eq!(place.number("SELECT count(*) FROM review_repairs"), Some(0));
            assert_eq!(
                place.number(
                    "SELECT count(*) FROM results WHERE decision='accepted' AND NOT superseded"
                ),
                Some(1)
            );
            assert!(service.questions("act").is_empty());
            return;
        }
        let orchard = if let Some((why, message, _)) = wait {
            until("the owner can see why the repair waits", || {
                place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-0'")
                    == Some(1)
            });
            let page = orchard.task(&task);
            assert!(
                page["artifacts"][0]["conversations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["needsOwner"] == message),
                "{}",
                page["artifacts"]
            );
            assert_eq!(place.number("SELECT count(*) FROM review_repairs"), Some(0));
            assert_eq!(
                place.rows("SELECT waiting FROM review_referrals WHERE thread='thread-0'"),
                [why]
            );
            if matches!(stop, Some("budget_pause" | "tries_pause")) {
                let path = format!("/api/projects/{project}/pause");
                orchard.tap(&path, &json!({"newest":0}));
                stopped_on_resume(&orchard.get(&path), &task);
                return;
            }
            if why == "tries" {
                // The other referral takes its own look. Stopping during it leaves the
                // request ineligible until a new look completes.
                until("the other request reaches the owner", || {
                    place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-1'")
                        == Some(1)
                });
            }
            if matches!(stop, Some("budget_spent" | "budget_not_set")) {
                until("the second referral and its look are saved", || {
                    place.number(
                        "SELECT count(*) FROM review_referrals r
                         JOIN artifact_news n ON n.space=r.space AND n.seq=r.seq
                         JOIN artifacts a ON a.space=n.space AND a.id=n.artifact
                         WHERE r.thread='thread-1' AND r.waiting IS NULL AND a.kept=a.looks",
                    ) == Some(1)
                });
            }
            orchard.stop();
            place.rows("DROP TRIGGER make_repair_wait");
            if why == "tries" {
                place.sql("UPDATE beforehand SET tries=1");
                let due = next_reviews(&place, &task);
                assert!(
                    due.iter()
                        .any(|one| one.next == orchard_core::review_requests::Next::Repair),
                    "{due:?}"
                );
                if stop == Some("tries_interrupted") {
                    let database = place.data().join("private/orchard.db");
                    // The Host stopped mid-look and the next reading is due when it restarts.
                    tokio::runtime::Runtime::new().unwrap().block_on(async {
                        let store = orchard_store::Store::open(&database).await.unwrap();
                        store
                            .begin_look("home", text(&first["artifactId"]), 1)
                            .await
                            .unwrap()
                            .unwrap();
                        store.close().await;
                    });
                    assert!(next_reviews(&place, &task).is_empty());
                }
                start()
            } else {
                let restarted = start();
                let path = "/api/accounts/stand-in/budget";
                let shown = restarted.get(path);
                let starts = shown["starts"].as_array().unwrap();
                assert_eq!(starts.len(), 1, "{why}: {shown}");
                let repair = &starts[0];
                assert_eq!(repair["taskId"], task);
                assert_eq!(repair["name"], STEP);
                let mut tap = json!({"budget":"no_limit","was":why,"later":true});
                assert_eq!(restarted.refused(path, &tap).0, 409);
                tap["starts"] =
                    json!([{"phaseId":repair["phaseId"],"approval":repair["approval"]}]);
                restarted.tap(path, &tap);
                restarted
            }
        } else {
            orchard
        };
        until("a repair or a referral", || {
            *generation(&orchard.task(&task)) == 2
                || place.number("SELECT count(*) FROM review_referrals WHERE waiting IS NULL")
                    == Some(2)
        });
        let now = orchard.task(&task);
        assert_eq!(*generation(&now), 2);
        assert_eq!(
            place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-1'"),
            Some(1)
        );
        let past = &now["reviewRepairs"][0];
        assert_eq!(past["head"], first["commit"]);
        assert_eq!(past["attempt"], 1);
        assert_eq!(past["owner"], true);
        assert_eq!(past["writer"], "Sam");
        assert_eq!(past["request"], "Do alarms still ring?");
        assert!(past["acceptedAt"].is_string());
        assert_eq!(
            place.number("SELECT sum(review_rounds) FROM beforehand_phases"),
            Some(1)
        );
        assert_eq!(
            place.rows("SELECT thread FROM review_questions ORDER BY position"),
            ["thread-0", "thread-1"]
        );
        if manual {
            orchard.until(&task, STEP, |p| {
                p["run"]["generation"] == 2
                    && p["status"] == "stopped"
                    && p.get("handoffBlocked").is_none()
            });
            if stop == Some("manual_aside") {
                offer_earlier(&orchard, &task, &first["work"]);
                orchard.accept(&task, STEP, true);
                review_by_hand(&orchard, &place, &task);
                assert!(service.questions("act").is_empty());
                return;
            }
            if stop == Some("manual_pause") {
                let path = format!("/api/projects/{project}/pause");
                let paused = orchard.tap(&path, &json!({"newest":0}));
                stopped_on_resume(&orchard.get(&path), &task);
                orchard.tap(
                    &format!("/api/projects/{project}/go-on"),
                    &json!({"pause":paused["paused"]["number"],"starts":[]}),
                );
                assert_eq!(
                    orchard.task(&task)["reviewRepairs"][0]["why"],
                    "Pausing the project ended the repair permission."
                );
                orchard.resume(&task, STEP);
                let page = orchard.until_status(&task, STEP, "result");
                assert_eq!(*generation(&page), 3);
                check_brief(&orchard, &page, false);
                if repeat {
                    orchard.accept(&task, STEP, true);
                    review_by_hand(&orchard, &place, &task);
                }
            } else {
                orchard.tap("/api/accounts/codex/ask", &json!({}));
                orchard.tap(
                    "/api/accounts/codex/budget",
                    &json!({"budget":"no_limit","was":"not_set","later":true}),
                );
                let (path, mut body) = resume(&orchard.task(&task), STEP);
                orchard.choose(&mut body, "codex");
                let page = orchard.tap(&path, &body);
                assert_eq!(phase(&page, STEP)["run"]["accountId"], "codex");
                until("the played tool starts", || {
                    place.path("tools/started").exists()
                });
            }
            assert_eq!(place.number("SELECT count(*) FROM review_repairs f JOIN runs r USING(space,phase,generation) WHERE generation=3 AND taken_over AND r.approved_by IS NULL"),Some(1));
            assert!(service.questions("act").is_empty());
            return;
        }
        if question {
            let asked = orchard.until_status(&task, STEP, "asks");
            assert_eq!(asked["reviewRepairs"][0]["state"], "Waiting for an answer");
            if stop == Some("question_end") {
                orchard.tap(
                    &format!("/api/tasks/{task}/end-drafts"),
                    &json!({"number":now["drafts"]["number"],"reviewsOnly":true}),
                );
                assert_eq!(
                    orchard.task(&task)["reviewRepairs"][0]["why"],
                    "Review permission ended."
                );
            }
            let one = asked["requests"]
                .as_array()
                .unwrap()
                .iter()
                .find(|q| q["ask"] == "Which alarm?")
                .unwrap();
            let (path, mut body) = program::answer(&asked, one);
            body["requestId"] = new_id().into();
            orchard.tap(&path, &body);
            orchard.until_status(&task, STEP, "continue");
            orchard.resume(&task, STEP);
            let page = orchard.until_status(&task, STEP, "result");
            assert_eq!(*generation(&page), 3);
            if stop == Some("question_end") {
                check_brief(&orchard, &page, false);
                let updated = sent(&orchard, &service, &task);
                assert_ne!(updated["commit"], first["commit"]);
                look(&orchard, &change);
                orchard.accept(&task, STEP, true);
                assert!(service.questions("act").is_empty());
                return;
            }
            check_brief(&orchard, &page, true);
        }
        let orchard = if reset {
            orchard.until(&task, STEP, |p| {
                p["run"]["generation"] == 2
                    && p["status"] == "stopped"
                    && p.get("handoffBlocked").is_none()
            });
            assert_eq!(
                orchard.task(&task)["reviewRepairs"][0]["state"],
                "Waiting for the limit to reset"
            );
            if stop == Some("reset_owner") {
                orchard.resume(&task, STEP);
                let page = orchard.until_status(&task, STEP, "result");
                check_brief(&orchard, &page, false);
                let second = sent(&orchard, &service, &task);
                assert_ne!(second["commit"], first["commit"]);
                look(&orchard, &change);
                orchard.accept(&task, STEP, true);
                look(&orchard, &change);
                assert!(
                    orchard.task(&task)["drafts"]["reviews"]["answer"]
                        .as_bool()
                        .unwrap()
                );
                orchard.stop();
                assert!(next_reviews(&place, &task).is_empty());
                assert_eq!(
                    place.number(
                        "SELECT count(*) FROM review_repairs WHERE taken_over AND action IS NULL"
                    ),
                    Some(1)
                );
                assert!(service.questions("act").is_empty());
                return;
            }
            if stop == Some("reset_pause") {
                let path = format!("/api/projects/{project}/pause");
                let paused = orchard.tap(&path, &json!({"newest":0}));
                let shown = orchard.get(&path);
                assert_eq!(shown["starts"], json!([]), "{shown}");
                assert_eq!(shown["goesOn"], json!([]), "{shown}");
                stopped_on_resume(&shown, &task);
                assert!(!shown.to_string().contains(REVIEW_ACTIONS[2]));
                orchard.tap(
                    &format!("/api/projects/{project}/go-on"),
                    &json!({"pause":paused["paused"]["number"],"starts":[]}),
                );
                let after = orchard.task(&task);
                assert_eq!(after["reviewRepairs"][0]["state"], "Repair stopped");
                review_rows(&after, &[]);
                orchard.stop();
                place.sql("UPDATE runs SET limited_until=1 WHERE limited_until IS NOT NULL");
                let database = place.data().join("private/orchard.db");
                tokio::runtime::Runtime::new().unwrap().block_on(async {
                    let store = orchard_store::Store::open(&database).await.unwrap();
                    assert!(store.to_go_on("home").await.unwrap().is_empty());
                    store.close().await;
                });
                return;
            }
            let reason = match stop {
                Some("reset_sign") => {
                    use orchard_store::{SignIn, Store};
                    tokio::runtime::Runtime::new().unwrap().block_on(async {
                        let store = Store::open(&place.data().join("private/orchard.db"))
                            .await
                            .unwrap();
                        for sign_in in [SignIn::Out, SignIn::In(None)] {
                            store
                                .observed_person("home", STAND_IN, sign_in)
                                .await
                                .unwrap();
                        }
                        store.close().await;
                    });
                    Some("The sign-in changed.")
                }
                Some("reset_end" | "reset_earlier" | "reset_budget") => {
                    if stop == Some("reset_budget") {
                        place.rows("UPDATE accounts SET budget='spent' WHERE id='stand-in'");
                    }
                    orchard.tap(
                        &format!("/api/tasks/{task}/end-drafts"),
                        &json!({"number":now["drafts"]["number"],"reviewsOnly":true}),
                    );
                    Some("Review permission ended.")
                }
                Some("reset_close" | "reset_resolved" | "reset_edited") => {
                    let all = service.folder.join("all");
                    let mut changes: Value =
                        serde_json::from_slice(&fs::read(&all).unwrap()).unwrap();
                    let reason = match stop {
                        Some("reset_close") => {
                            changes[0]["state"] = "closed".into();
                            "The draft is no longer open for repairs."
                        }
                        Some("reset_resolved") => {
                            service.change(|now| now["conversations"][0]["resolved"] = true.into());
                            "The conversation was resolved."
                        }
                        _ => {
                            service.change(|now| {
                                now["comments"][0]["text"] = "Please leave that alone.".into();
                                now["conversations"][0]["request"]["updated"] =
                                    "2026-02-01T14:00:00Z".into();
                            });
                            "The review request changed."
                        }
                    };
                    let temp = all.with_extension("new");
                    fs::write(&temp, changes.to_string()).unwrap();
                    fs::rename(temp, all).unwrap();
                    look(&orchard, &change);
                    Some(reason)
                }
                _ => None,
            };
            let stopped = |host: &Orchard, why: &str| {
                let page = host.task(&task);
                let step = phase(&page, STEP);
                assert_eq!(step["afterLimit"]["next"], "asks", "{step}");
                assert_eq!(page["reviewRepairs"][0]["state"], "Repair stopped");
                let inbox = host.get("/api/inbox");
                assert!(
                    inbox["items"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|item| item["taskId"] == task
                            && item["section"] == "needs_you"
                            && item["detail"] == why),
                    "{inbox}"
                );
                assert!(!inbox.to_string().contains("It goes on by itself"));
            };
            if let Some(why) = reason {
                stopped(&orchard, why);
            }
            orchard.stop();
            place.sql("UPDATE runs SET limited_until=iif(limited_until>0,limited_until-7200,limited_until),
                ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours') WHERE limited_until IS NOT NULL");
            if reason.is_some() {
                let database = place.data().join("private/orchard.db");
                tokio::runtime::Runtime::new().unwrap().block_on(async {
                    let store = orchard_store::Store::open(&database).await.unwrap();
                    assert!(store.to_go_on("home").await.unwrap().is_empty());
                    store.close().await;
                });
            }
            let restarted = start();
            if let Some(why) = reason {
                stopped(&restarted, why);
                assert_eq!(
                    place.number("SELECT count(*) FROM runs WHERE generation>2"),
                    Some(0)
                );
                assert_eq!(service.head(&first["branch"]), first["commit"]);
                assert!(service.questions("act").is_empty());
                if matches!(stop, Some("reset_earlier" | "reset_budget")) {
                    offer_earlier(&restarted, &task, &first["work"]);
                    assert_eq!(place.number("SELECT count(*) FROM results WHERE decision='accepted' AND NOT superseded"),Some(0));
                    restarted.accept(&task, STEP, true);
                    restarted.stop();
                    assert_eq!(
                        place.number("SELECT count(*) FROM runs WHERE generation>2"),
                        Some(0)
                    );
                    assert_eq!(place.number("SELECT count(*) FROM results WHERE decision='accepted' AND NOT superseded"),Some(1));
                    assert_eq!(
                        place.number(
                            "SELECT count(*) FROM results WHERE decision='accepted' AND superseded"
                        ),
                        Some(1)
                    );
                    assert!(service.questions("act").is_empty());
                    return;
                }
                restarted.resume(&task, STEP);
                let proposed = restarted.until_status(&task, STEP, "result");
                assert_eq!(*generation(&proposed), 3);
                assert_eq!(
                    place.number(
                        "SELECT count(*) FROM review_repairs WHERE generation=3 AND taken_over"
                    ),
                    Some(1)
                );
                assert_eq!(
                    place.number(
                        "SELECT count(*) FROM results WHERE decision='accepted' AND NOT superseded"
                    ),
                    Some(0)
                );
                check_brief(&restarted, &proposed, false);
                // Sending the new work changes what Accept would do. Read the
                // updated draft first, just as on the automatic repair path.
                if stop != Some("reset_close") {
                    let updated = sent(&restarted, &service, &task);
                    assert_ne!(updated["commit"], first["commit"]);
                    look(&restarted, &change);
                }
                restarted.accept(&task, STEP, true);
                if repeat {
                    review_by_hand(&restarted, &place, &task);
                }
                restarted.stop();
                assert!(next_reviews(&place, &task).is_empty());
                assert!(service.questions("act").is_empty());
                return;
            }
            let page = restarted.until_status(&task, STEP, "result");
            assert_eq!(*generation(&page), 3);
            check_brief(&restarted, &page, true);
            assert_eq!(
                place.number("SELECT sum(review_rounds) FROM beforehand_phases"),
                Some(1)
            );
            restarted
        } else {
            orchard
        };
        if let Some(action) = interrupt_repair {
            let builder = text(&phase(&now, STEP)["id"]);
            stop_review_run(&place, &orchard, &project, &task, action, builder, 2);
            orchard.stop();
            assert!(next_reviews(&place, &task).is_empty());
            let _restarted = start();
            assert_eq!(
                place.number("SELECT count(*) FROM workers WHERE state='active'"),
                Some(0)
            );
            assert_eq!(
                place.number(
                    "SELECT count(*) FROM results WHERE decision='accepted' AND NOT superseded"
                ),
                Some(0)
            );
            assert_eq!(
                place.number("SELECT count(*) FROM review_repairs"),
                Some(i64::from(action != "delete"))
            );
            assert_eq!(
                place.number("SELECT count(*) FROM runs WHERE generation>2"),
                Some(0)
            );
            assert!(service.questions("act").is_empty());
            return;
        }
        if preparing {
            hold.until_there();
            assert_eq!(
                orchard.task(&task)["reviewRepairs"][0]["state"],
                "Changing the work"
            );
            if stop == Some("revoked") {
                orchard.tap(
                    &format!("/api/tasks/{task}/end-drafts"),
                    &json!({"number":now["drafts"]["number"],"reviewsOnly":true}),
                );
            } else {
                let all = service.folder.join("all");
                let mut changes: Value = serde_json::from_slice(&fs::read(&all).unwrap()).unwrap();
                changes[0]["state"] = "closed".into();
                if stop == Some("merged") {
                    changes[0]["merged_at"] = "2026-01-01T00:00:00Z".into();
                    changes[0]["merge_commit_sha"] = first["commit"].clone();
                }
                let new = all.with_extension("new");
                fs::write(&new, changes.to_string()).unwrap();
                fs::rename(new, all).unwrap();
            }
            hold.go_on();
            until("nothing was launched", || {
                orchard.task(&task)["reviewRepairs"][0]["state"] == "Repair stopped"
            });
            let after = orchard.task(&task);
            if stop == Some("revoked") {
                assert_eq!(after["reviewRepairs"][0]["draft"], first["commit"]);
            } else {
                assert!(after["reviewRepairs"][0].get("draft").is_none());
            }
            assert_eq!(
                place.number("SELECT count(*) FROM results WHERE NOT superseded"),
                Some(0)
            );
            assert!(service.questions("act").is_empty());
            return;
        }
        if stop == Some("stopped") {
            until("it stopped", || {
                orchard.task(&task)["reviewRepairs"][0]["state"] == "Repair stopped"
            });
            let page = orchard.task(&task);
            review_rows(&page, &[]);
            let rows = page["limits"]["rows"].as_array().unwrap();
            for action in ["merge", "accept"] {
                assert!(
                    rows.iter()
                        .any(|r| r["action"] == action && r["task"] == "Ask me"),
                    "{rows:?}"
                );
            }
            orchard.stop();
            assert_eq!(
                place.number(
                    "SELECT count(*) FROM results WHERE decision='accepted' AND NOT superseded"
                ),
                Some(0)
            );
            merge_tap(
                &place,
                text(&first["artifactId"]),
                text(&first["commit"]),
                false,
            );
            assert!(service.questions("act").is_empty());
            return;
        }
        orchard.until_status(&task, STEP, "result");
        if before {
            assert_eq!(
                place.rows("SELECT p.name FROM results r JOIN phases p ON p.id=r.phase WHERE r.decision='accepted' AND NOT r.superseded ORDER BY p.position"),
                ["Prepare", "Review"]
            );
        }
        assert_eq!(
            place.number(
                "SELECT count(*) FROM results WHERE decision='accepted' AND NOT superseded"
            ),
            Some(if before { 2 } else { 0 })
        );
        if stop == Some("unchanged") {
            let state = orchard.task(&task);
            assert_eq!(state["reviewRepairs"][0]["state"], "No change");
            assert_eq!(state["reviewRepairs"][0]["draft"], first["commit"]);
            assert!(service.questions("act").is_empty());
            return;
        }
        let second = sent(&orchard, &service, &task);
        assert_ne!(second["commit"], first["commit"]);
        assert_eq!(second["artifactId"], first["artifactId"]);
        look(&orchard, &change);
        assert_eq!(
            orchard.task(&task)["artifacts"][0]["conversations"][0]["outdated"],
            true
        );
        assert!(service.questions("act").is_empty());
        if stop == Some("repair") {
            let page = orchard.until(&task, STEP, checks_ended);
            review_rows(&page, &[]);
            review_effects(&page, &REVIEW_ACTIONS[..2]);
        }
        if matches!(stop, Some("end" | "owed_ended")) {
            let now = orchard.task(&task);
            orchard.tap(
                &format!("/api/tasks/{task}/end-drafts"),
                &json!({"number":now["drafts"]["number"],"reviewsOnly":true}),
            );
        }
        if let Some(reason) = stop.and_then(|s| s.strip_prefix("owed_")) {
            match reason {
                "edited" => {
                    service.change(|now| now["comments"][0]["text"] = "Another question".into())
                }
                "deleted" => service.change(|now| {
                    now["comments"].as_array_mut().unwrap().remove(0);
                }),
                "resolved" => {
                    service.change(|now| now["conversations"][0]["resolved"] = true.into())
                }
                "closed" => {
                    let all = service.folder.join("all");
                    let mut changes: Value =
                        serde_json::from_slice(&fs::read(&all).unwrap()).unwrap();
                    changes[0]["state"] = "closed".into();
                    let new = all.with_extension("new");
                    fs::write(&new, changes.to_string()).unwrap();
                    fs::rename(new, all).unwrap();
                }
                "ended" => {}
                _ => unreachable!(),
            }
            look(&orchard, &change);
            orchard.accept(&task, STEP, true);
            let page = orchard.task(&task);
            let why = &page["reviewRepairs"][0]["why"];
            assert!(
                why.as_str().is_some_and(|w| w.starts_with("No reply sent")),
                "{reason}: {why}"
            );
            let inbox = orchard.get("/api/inbox");
            assert!(
                inbox["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|i| i["taskId"] == task && i["detail"] == *why),
                "{inbox}"
            );
            orchard.stop();
            assert!(next_reviews(&place, &task).is_empty());
            assert!(service.questions("act").is_empty());
            return;
        }
        orchard.accept(&task, STEP, true);
        look(&orchard, &change);
        if stop == Some("failed") {
            until("the owner gets the failed check", || {
                place.number("SELECT count(*) FROM review_referrals WHERE reason='Check the repair before answering.'") == Some(1)
            });
            assert_eq!(
                place.number("SELECT count(*) FROM checks WHERE state='fail'"),
                Some(1)
            );
            assert!(service.questions("act").is_empty());
            return;
        }
        if stop == Some("repair") {
            assert_eq!(
                place.number("SELECT count(DISTINCT files) FROM checks WHERE state='pass'"),
                Some(2)
            );
        }
        if stop == Some("end") {
            assert_eq!(place.number("SELECT count(*) FROM beforehand_phases p JOIN repair_rechecks r ON r.space=p.space AND r.phase=p.phase WHERE NOT p.retired"),Some(0));
            assert!(service.questions("act").is_empty());
            return;
        }
        if repeat {
            let read = orchard.until_status(&task, "Review", "result");
            let review = phase(&read, "Review");
            assert_eq!(review["run"]["generation"], 2);
            assert_eq!(
                review["result"]["commit"],
                phase(&read, STEP)["result"]["commit"]
            );
            assert!(service.questions("act").is_empty());
            orchard.accept(&task, "Review", true);
            look(&orchard, &change);
        }
        until("an answer about the new work", || {
            !service.questions("act").is_empty()
        });
        let answers = service.questions("act");
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0]["input"]["comment"], "line-0");
        assert!(text(&answers[0]["input"]["text"]).contains(text(&second["commit"])));
        if before {
            assert_eq!(
                phase(&orchard.task(&task), "Review")["run"]["generation"],
                1
            );
        }
        if stop == Some("rounds") {
            more_rounds(orchard, &place, &service, &task, &second, &program);
            return;
        }
        if stop == Some("two") {
            let page = orchard.task(&task);
            assert!(
                page["artifacts"][0]["conversations"].as_array().unwrap().iter()
                    .any(|c|c["needsOwner"]=="Another request reopened this draft. Check this one against the new work."),
                "{}",
                page["artifacts"]
            );
            let inbox = orchard.get("/api/inbox");
            assert!(
                inbox["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["kind"] == "news" && item["taskId"] == task),
                "{inbox}"
            );
            assert_eq!(place.number("SELECT count(*) FROM review_questions q WHERE (EXISTS(SELECT 1 FROM review_repairs f WHERE f.seq=q.seq))+(EXISTS(SELECT 1 FROM review_referrals o WHERE o.seq=q.seq))=1"), Some(2));
        }
        if stop == Some("spent") {
            place.script("review-request",r#"
call get_brief {}
call assess_review {"assessments":[{"number":1,"opinion":"inside","words":"Check the alarm once more."}]}
finish
"#);
            service.change(|now| {
                now["comments"].as_array_mut().unwrap().push(json!({
                    "id":"line-4","type":"line_comment","by":{"id":"github.com/102","name":"Sam"},
                    "text":"Check the alarm once more.","about":second["commit"],"where":"quiet.txt:1"
                }));
                now["conversations"].as_array_mut().unwrap().push(json!({
                    "id":"thread-4","comments":["line-4"],"resolved":false,"partial":false,"outdated":false,
                    "request":{"entry":"line-4","writer":"github.com/102","viewer":"github.com/12","updated":"2026-02-01T14:00:00Z"}
                }));
            });
            look(&orchard, &change);
            orchard.stop();
            place.sql("UPDATE artifact_news SET at=at-60000 WHERE entry='line-4'");
            let again = start();
            until("the owner gets the request after the last repair", || {
                place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-4' AND reason='No tries remain for this repair.'") == Some(1)
            });
            assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(2));
            assert_eq!(place.number("SELECT count(*) FROM review_repairs"), Some(1));
            assert_eq!(*generation(&again.task(&task)), 2);
            assert_eq!(service.questions("act").len(), 1);
        }
        return;
    }
    if answer == Some(false) || stop == Some("answer") {
        until("both questions reach the owner", || {
            place.number("SELECT count(*) FROM review_referrals") == Some(2)
        });
        let now = orchard.task(&task);
        let question = &now["artifacts"][0]["conversations"][0];
        assert!(question.get("answered").is_none());
        assert_eq!(question["assessment"], "Alarms still ring.");
        assert!(question["needsOwner"].is_string());
        assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(1));
        assert!(service.questions("act").is_empty());
        return;
    }
    until(
        "the builder reads both comments and answers only the question",
        || {
            let now = orchard.task(&task);
            let talks = &now["artifacts"][0]["conversations"];
            talks[0]["answered"] == true && talks[1]["needsOwner"].is_string()
        },
    );
    let now = orchard.task(&task);
    assert_eq!(phase(&now, STEP)["status"], "done");
    assert_eq!(*generation(&now), 1);
    assert_eq!(now["artifacts"][0]["conversations"][0]["resolved"], false);
    assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(1));
    assert_eq!(
        place.rows("SELECT thread FROM review_questions ORDER BY position"),
        ["thread-0", "thread-1"]
    );
    assert_eq!(
        place.number("SELECT count(*) FROM review_questions"),
        Some(2)
    );
    assert_eq!(
        place.number("SELECT count(*) FROM review_referrals"),
        Some(1)
    );
    orchard.stop();
    let orchard = start();
    look(&orchard, &change);
    let answers = service.questions("act");
    assert_eq!(answers.len(), 1, "{answers:#?}");
    assert_eq!(answers[0]["action"], "answer");
    assert_eq!(answers[0]["input"]["comment"], "line-0");
    let posted = text(&answers[0]["input"]["text"]);
    assert!(
        posted.starts_with("From Orchard") && posted.ends_with("\n\nAlarms still ring."),
        "{posted}"
    );
    let held = now["artifacts"][0]["held"].as_array().unwrap();
    assert!(
        held.iter().any(|one| one["entry"]["id"] == "line-1"),
        "{held:#?}"
    );
    assert!(
        !held.iter().any(|one| one["entry"]["id"] == "line-0"),
        "{held:#?}"
    );
    let handoff = held
        .iter()
        .find(|one| one["entry"]["id"] == "line-1")
        .unwrap();
    let link = text(&now["artifacts"][0]["linkId"]);
    orchard.tap(
        &format!("/api/links/{link}/news"),
        &json!({"news":[handoff["id"]],"send":false}),
    );
    let dismissed = orchard.task(&task);
    assert!(
        dismissed["artifacts"][0]["conversations"][1]
            .get("needsOwner")
            .is_none()
    );
    assert_eq!(now["drafts"]["reviews"], yes["reviews"]);
    service.change(|now| {
        now["comments"].as_array_mut().unwrap().push(json!({
            "id":"line-3","type":"line_comment","by":{"id":"github.com/102","name":"Sam"},
            "text":"What about timers?","about":first["commit"],"where":"quiet.txt:1"
        }));
        now["conversations"][0]["comments"] = json!(["line-0", "line-3"]);
        now["conversations"][0]["request"] = json!({"entry":"line-3","writer":"github.com/102","viewer":"github.com/12","updated":"2026-02-01T13:00:00Z"});
    });
    look(&orchard, &change);
    assert_eq!(
        place.number("SELECT count(*) FROM artifact_news WHERE entry='line-3'"),
        Some(1)
    );
    let again = orchard.task(&task);
    let follow_up = &again["artifacts"][0]["conversations"][0];
    assert!(follow_up.get("answered").is_none() && follow_up.get("assessment").is_none());
    if stop == Some("disagree") {
        orchard.stop();
        place.script("review-request",r#"
call get_brief {}
call assess_review {"assessments":[{"number":1,"opinion":"disagree","words":"Timers still ring too."}]}
finish
"#);
        place.sql("UPDATE artifact_news SET at=at-60000 WHERE entry='line-3'");
        let restarted = start();
        until("the owner gets the second disagreement", || {
            let task = restarted.task(&task);
            task["artifacts"][0]["conversations"][0]["needsOwner"] == "The builder disagreed again."
        });
        assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(2));
        assert_eq!(service.questions("act").len(), 1);
        return;
    }
    if stop == Some("limit") {
        orchard.stop();
        let due = next_reviews(&place, &task);
        assert_eq!(due.len(), 1);
        use orchard_core::review_requests::{Next, Owner};
        assert_eq!(due[0].next, Next::Ask(Owner::Starts));
        place.sql("UPDATE artifact_news SET at=at-60000 WHERE sort='line_comment'");
        let _again = start();
        until("the extra request goes to the owner", || {
            place.number("SELECT count(*) FROM review_referrals WHERE thread='thread-0'") == Some(1)
        });
        assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(1));
        return;
    }
    let end = format!("/api/tasks/{task}/end-drafts");
    let number = &now["drafts"]["number"];
    orchard.refused(&end, &json!({"number":0,"reviewsOnly":true}));
    orchard.tap(&end, &json!({"number":number,"reviewsOnly":true}));
    let after = orchard.task(&task);
    assert_eq!(after["drafts"]["number"], *number);
    assert!(after["drafts"].get("reviews").is_none());
    orchard.stop();
    place.sql("UPDATE artifact_news SET at=at-60000 WHERE sort='line_comment'");
    assert!(next_reviews(&place, &task).is_empty());
    let orchard = start();
    look(&orchard, &change);
    assert_eq!(service.questions("act").len(), 1);
    assert_eq!(
        place.number("SELECT count(*) FROM review_rights WHERE ended IS NULL"),
        Some(0)
    );
    assert_eq!(place.number("SELECT count(*) FROM review_batches"), Some(1));
}

fn incomplete_reviews(
    place: &Place,
    orchard: &Orchard,
    service: &Service,
    task: &str,
    project: &str,
    change: &str,
    sent: &Value,
) {
    let link = || orchard.task(task)["artifacts"][0].clone();
    let original = link();
    let read_at = original["artifact"]["readAt"].clone();
    assert!(read_at.is_string());

    service.change(|now| now["unavailable"] = true.into());
    assert!(look(orchard, change)["why"].is_string());
    let missing = link();
    assert_eq!(missing["conversationsUnread"], true);
    assert_eq!(missing["conversationCount"], 1);
    assert_eq!(missing["artifact"]["readAt"], read_at);
    assert!(missing.get("conversations").is_none());
    service.change(|now| now["unavailable"] = false.into());
    look(orchard, change);
    let back = link();
    assert!(back.get("conversationsUnread").is_none());
    assert_eq!(back["conversations"], original["conversations"]);

    // The reader omitted a hidden comment. Its older text may still be in the store.
    service.change(|now| {
        now["conversations"][0]["comments"] = json!([]);
        now["conversations"][0]["partial"] = true.into();
        now["cut"] = json!(["conversations"]);
        now["sums"] = json!({"conversations":{"open":2,"resolved":1}});
    });
    look(orchard, change);
    let short = link();
    assert_eq!(short["conversationCount"], 3);
    assert_eq!(short["conversations"].as_array().unwrap().len(), 1);
    let first = &short["conversations"][0];
    assert_eq!(first["resolved"], false);
    assert_eq!(first["partial"], true);
    assert_eq!(first["comments"], json!([]));
    assert_eq!(first["place"], "quiet.txt:1");
    service.change(|now| {
        now["conversations"][0]["comments"] = json!(["line-1"]);
        now["conversations"][0]["partial"] = false.into();
        now["cut"] = json!([]);
        now["sums"] = Value::Null;
    });
    look(orchard, change);
    assert_eq!(link()["conversations"], original["conversations"]);

    let no_reviews = |link: &Value| {
        assert!(link["linkId"].is_string(), "{link}");
        for name in ["conversations", "conversationCount", "conversationsUnread"] {
            assert!(link.get(name).is_none(), "{link}");
        }
    };
    place.sql("UPDATE artifact_links SET confirmed=0 WHERE ended IS NULL");
    no_reviews(&link());
    place.sql("UPDATE artifact_links SET confirmed=1 WHERE ended IS NULL");
    assert_eq!(link()["conversations"], original["conversations"]);

    let other = orchard.draft_task(project, "Another task", "loop/build", DESIGN);
    let theirs = text(&original["artifact"]["theirs"]);
    let would = orchard.get(&format!(
        "/api/artifacts/would?task={other}&kind=cafe%2Freview&theirs={theirs}"
    ));
    let both = orchard.tap(
        "/api/artifacts",
        &json!({"kindId":KIND, "theirs":theirs, "taskId":other, "role":"Related work", "wants":[],
          "byItself":would["byItself"], "lead":would["lead"], "worker":would["worker"], "endsYes":would["endsYes"]}),
    );
    let linked = orchard.task(&other);
    assert_eq!(linked["artifacts"][0]["artifact"]["id"], sent["artifactId"]);
    no_reviews(&linked["artifacts"][0]);
    let added = both["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["taskId"] == other)
        .unwrap();
    orchard.tap(
        &format!("/api/links/{}/unlink", text(&added["id"])),
        &json!({
            "number":added["number"], "endsYes":added["unlinkEndsYes"],
        }),
    );
}
