// Guards data, rights: one agent builds the changes of a task after each other, each from what is accepted
// Runs with: rights, start
// In Orchard: no, A local port and Node
//! One task with several changes, the second on top of the first, from the design to all merges. The real
//! program, git and the owner's repository. The agents follow scripts, and the owner merges by hand. A
//! folder and a script stand in for GitHub.

#[allow(dead_code)]
mod opening;
mod program;
#[allow(dead_code)]
mod reviewed;
#[allow(dead_code)] // The journeys that send need more of it.
mod sending;

use std::{
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};

use program::*;
use sending::{follows_its_branch, made_up_github, send_all};
use serde_json::{Value, json};

const BUILDS: &str = "call get_brief {}\ncall take_messages {}\nappend notes.md One more line.\n\
call finish_phase {\"summary\": \"Added a line\", \"gaps\": [], \"handled\": \"$ids\"}\nfinish\n";
const READS: &str = "call take_messages {}\n\
call finish_phase {\"summary\": \"Read it\", \"gaps\": [], \"handled\": \"$ids\"}\nfinish\n";

/// Longer than elsewhere, because the Host looks for a merge by hand only now and then.
fn until(what: &str, is: impl Fn() -> bool) {
    let began = Instant::now();
    while !is() {
        assert!(began.elapsed() < Duration::from_secs(90), "never: {what}");
        sleep(Duration::from_millis(50));
    }
}

fn states(task: &Value) -> Vec<&str> {
    let changes = task["changes"].as_array().unwrap().iter();
    changes.map(|change| text(&change["state"])).collect()
}

/// Its agents do every step of this change, and the owner accepts each. Gives the branch of the work.
/// One that `began` needs no tap for its first step.
fn builds(orchard: &Orchard, id: &str, change: usize, began: bool) -> String {
    for name in ["Implement", "Verify", "Review"] {
        if !(began && name == "Implement") {
            let (path, body) = start(&of(&orchard.task(id), change), name);
            orchard.tap(&path, &body);
        }
        until("it has a result", || {
            phase(&of(&orchard.task(id), change), name)["status"] == "result"
        });
        let task = orchard.task(id);
        let (path, mut body) = decide(&of(&task, change), name, "accept");
        body["despiteChecks"] = true.into();
        if name == "Review" {
            assert!(task["afterAcceptance"].is_null());
            assert!(task["changes"][change]["afterAcceptance"].is_object());
            assert!(task["changes"][1 - change]["afterAcceptance"].is_null());
            let mut stale = body.clone();
            stale["effects"] = json!([{
                "kind": "open", "target": "another change", "later": false, "then": [],
            }]);
            assert_eq!(orchard.refused(&path, &stale).0, 409);
        }
        orchard.tap(&path, &body);
    }
    until("its branch is there", || {
        let task = of(&orchard.task(id), change);
        phase(&task, "Implement")["delivery"]["state"] == "delivered"
    });
    let task = of(&orchard.task(id), change);
    text(&phase(&task, "Implement")["branch"]).to_owned()
}

#[test]
fn one_agent_builds_the_second_change_on_the_accepted_work_of_the_first() {
    let place = Place::new();
    // The owner merges in their own folder, so nothing else may be under way there.
    place.git(&["reset", "--quiet", "--hard"]);
    place.git(&["checkout", "--quiet", "main"]);
    place.script("implement", BUILDS);
    place.script("verify", READS);
    place.script("review", CLEAR);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let id = orchard.draft_task(&project, "Quiet hours", SMALL_CHANGE, TWO_CHANGES);

    // The tap says what the page showed about the changes, and without that nothing is approved.
    let task = orchard.task(&id);
    assert!(task.get("changes").is_none(), "one until it is approved");
    let names = &task["namesChanges"]["changes"];
    assert_eq!(names[0]["says"], "Goes on with the work so far");
    assert_eq!(
        names[1]["says"],
        "New, after “Quiet hours in the data” is accepted"
    );
    assert_eq!(names[1]["standsOn"], "Quiet hours in the data");
    let path = format!("/api/tasks/{id}/approve");
    let blind = approval(&task);
    assert_eq!(orchard.refused(&path, &blind).0, 409);
    let mut seen = blind;
    seen["changes"] = read_changes(&task);
    let task = orchard.tap(&path, &seen);
    assert_eq!(states(&task), ["yours", "waits"]);
    assert_eq!(task["phaseDetails"].as_array().unwrap().len(), 6);
    assert_eq!(task["changesMerged"], json!({ "merged": 0, "of": 2 }));
    for name in ["pullRequest", "rest", "leftOut"] {
        assert!(task.get(name).is_none(), "{name} is of one change");
    }

    // Nothing can begin on work that nobody accepted.
    let page = of(&task, 1);
    let says = text(&task["changes"][1]["says"]);
    assert_eq!(says, "Waits until “Quiet hours in the data” is accepted.");
    let (path, body) = start(&page, "Implement");
    assert_eq!(orchard.refused(&path, &body).0, 422);
    assert_eq!(states(&orchard.task(&id)), ["yours", "waits"]);

    let first = builds(&orchard, &id, 0, false);
    let accepted = place.git(&["rev-parse", &first]);
    // The Host dies in between.
    orchard.signal("-9");
    orchard.died();
    let orchard = Orchard::start(&place);
    let task = orchard.task(&id);
    assert_eq!(
        (states(&task), &task["stage"]),
        (vec!["accepted", "yours"], &json!("open"))
    );

    // The same agent goes on, on top of the accepted work that is merged nowhere yet.
    let page = of(&task, 1);
    let begins = phase(&page, "Implement");
    assert_eq!(begins["baseCommit"], *accepted);
    assert_eq!(
        begins["sameAgent"]["phaseId"],
        phase(&of(&task, 0), "Implement")["id"]
    );
    let second = builds(&orchard, &id, 1, false);
    assert_ne!(first, second);
    let task = orchard.task(&id);
    let built = phase(&of(&task, 1), "Implement").clone();
    assert_eq!(built["baseCommit"], *accepted);
    assert!(built.get("newerBase").is_none(), "{built}");
    assert_ne!(built["baseMoved"], true, "that is no newer base branch");
    let log = orchard.log_text(&built);
    assert!(log.contains("Quiet hours on the page"), "{log}");
    let notes = place.git(&["show", &format!("{second}:notes.md")]);
    assert_eq!(notes.matches("One more line.").count(), 2, "{notes}");
    assert_eq!(states(&task), ["accepted", "accepted"]);
    let says = text(&task["changes"][1]["says"]);
    assert!(
        says.ends_with("“Quiet hours in the data” has to be merged before it."),
        "{says}"
    );

    place.git(&["merge", "--quiet", "--no-ff", "-m", "The data", &first]);
    until("the merge is seen", || {
        states(&orchard.task(&id)) == ["merged", "accepted"]
    });
    let task = orchard.task(&id);
    assert_eq!(
        (&task["stage"], &task["changesMerged"]["merged"]),
        (&json!("on_its_way"), &json!(1))
    );
    let says = text(&task["changes"][1]["says"]);
    assert!(!says.contains("before it"), "{says}");

    place.git(&["merge", "--quiet", "--no-ff", "-m", "The page", &second]);
    until("all of it is merged", || {
        orchard.task(&id)["stage"] == "done"
    });
    let task = orchard.task(&id);
    assert_eq!(task["changesMerged"], json!({ "merged": 2, "of": 2 }));
}

const THREE: &str = "## Outcome\n\nAt night nothing rings.\n\n\
## Approach\n\nCheck the time before ringing.\n\n## Scope\n\nChange the clock and its page.\n\n\
## Acceptance\n\n- An alarm still rings.\n\n## Changes\n\n\
```change\nname: data\ntitle: Quiet hours in the data\nstands on: nothing\n```\n\n\
```change\nname: page\ntitle: Quiet hours on the page\nstands on: data\n```\n\n\
```change\nname: words\ntitle: Words for quiet hours\nstands on: nothing\n```\n";

/// The owner's place at GitHub, as somebody else sees and merges it.
struct GitHub {
    place: Place,
    id: String,
    there: PathBuf,
    folder: PathBuf,
    mine: PathBuf,
}

impl GitHub {
    fn pull(&self, orchard: &Orchard, change: usize) -> Value {
        orchard.task(&self.id)["changes"][change]["pullRequest"].clone()
    }

    fn path(&self, orchard: &Orchard, change: usize) -> String {
        let line = orchard.task(&self.id)["changes"][change]["id"].clone();
        format!("/api/tasks/{}/pull-request?change={}", self.id, text(&line))
    }

    /// The tap on “Open” for this change, which gets this number there. `None` if the Host dies of it.
    fn opens(&self, orchard: &Orchard, change: usize, number: i64) -> Option<Value> {
        std::fs::write(self.folder.join("number"), number.to_string()).unwrap();
        let would = orchard.get(&self.path(orchard, change));
        let mut body = send_all(&would);
        body["requestId"] = new_id().into();
        let path = format!("/api/tasks/{}/pull-request", self.id);
        orchard.try_tap(&path, &body).map(|(code, said)| {
            assert_eq!(code, 200, "{said}");
            would
        })
    }

    /// It is there once, whatever the owner still has to say for that.
    fn is_there(&self, orchard: &Orchard, change: usize, number: i64) -> Value {
        until("it is open", || {
            if self.pull(orchard, change)["state"] == "half" {
                // A look can find it, and else the owner says to go on.
                let _ = orchard.try_get(&self.path(orchard, change));
                let sent = self.pull(orchard, change);
                let body = json!({ "shown": sent["shown"], "requestId": new_id() });
                let path = format!("/api/tasks/{}/pull-request/finish", self.id);
                let _ = orchard.try_tap(&path, &body);
            }
            self.pull(orchard, change)["state"] == "opened"
        });
        let sent = self.pull(orchard, change);
        assert_eq!(sent["number"], number, "{sent}");
        // From now on it is asked for by its number.
        let all = self.folder.join("all");
        if std::fs::read_to_string(&all).unwrap().trim() != "[]" {
            std::fs::rename(&all, self.folder.join(number.to_string())).unwrap();
            std::fs::write(&all, "[]").unwrap();
        }
        sent
    }

    fn opened(&self) -> usize {
        let asked = std::fs::read_to_string(self.folder.join("asked")).unwrap_or_default();
        asked.matches("POST").count()
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.mine, args).trim().to_owned()
    }

    fn by_hand(&self, branch: &str) -> String {
        self.merge_branch(branch, false)
    }

    fn merge_branch(&self, branch: &str, squash: bool) -> String {
        let to = format!("{branch}:refs/heads/by-hand");
        self.place
            .git(&["push", "--quiet", self.there.to_str().unwrap(), &to]);
        self.git(&["fetch", "--quiet"]);
        if squash {
            self.git(&["merge", "--quiet", "--squash", "origin/by-hand"]);
            self.git(&["commit", "--quiet", "-m", "By hand"]);
        } else {
            self.git(&[
                "merge",
                "--quiet",
                "--no-ff",
                "-m",
                "By hand",
                "origin/by-hand",
            ]);
        }
        self.git(&["push", "--quiet", "origin", "HEAD:main"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn close_lower(&self) {
        let file = self.folder.join("7");
        let mut all: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        all[0]["state"] = "closed".into();
        std::fs::write(file, all.to_string()).unwrap();
        self.place
            .sql("UPDATE sendings SET stood='closed' WHERE number=7");
    }

    fn say_lower_merged(&self, orchard: &Orchard, reached: bool) {
        let task = orchard.task(&self.id);
        let words = task["plan"]["words"].as_array().unwrap();
        let newest = words
            .iter()
            .filter_map(|word| word["number"].as_i64())
            .max()
            .unwrap_or(0);
        let word = json!({
            "resultId": accepted(&of(&task, 0)), "newest": newest,
            "point": "merged", "reached": reached, "note": "",
        });
        orchard.tap(&format!("/api/tasks/{}/points", self.id), &word);
    }

    fn more_on(&self, branch: &str) {
        self.git(&["fetch", "--quiet"]);
        self.git(&[
            "checkout",
            "--quiet",
            "--detach",
            &format!("origin/{branch}"),
        ]);
        std::fs::write(self.mine.join("another.txt"), "Somebody else's work").unwrap();
        self.git(&["add", "another.txt"]);
        self.git(&["commit", "--quiet", "-m", "Another change"]);
        self.git(&["push", "--quiet", "origin", &format!("HEAD:{branch}")]);
        self.git(&["checkout", "--quiet", "main"]);
    }

    fn merges_another_head(&self, first: &Value) -> String {
        let main = self.merges(first, true);
        let file = self.folder.join("7");
        let mut one: Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        one[0]["head"]["sha"] = "1".repeat(40).into();
        std::fs::write(file, one.to_string()).unwrap();
        self.place
            .sql("UPDATE sendings SET stood='merged',as_sent=0 WHERE number=7");
        main
    }

    /// Somebody merges it there. A squash makes one commit that is not the one that was sent.
    fn merges(&self, sent: &Value, squash: bool) -> String {
        self.git(&["fetch", "--quiet"]);
        let branch = format!("origin/{}", text(&sent["branch"]));
        match squash {
            true => {
                self.git(&["merge", "--quiet", "--squash", &branch]);
                self.git(&["commit", "--quiet", "-m", "Squashed"]);
            }
            false => {
                self.git(&["merge", "--quiet", "--no-ff", "-m", "It", &branch]);
            }
        }
        self.git(&["push", "--quiet", "origin", "HEAD:main"]);
        let main = self.git(&["rev-parse", "HEAD"]);
        let file = self.folder.join(sent["number"].to_string());
        let one = std::fs::read_to_string(&file).unwrap();
        let one = one.trim().trim_start_matches('[').trim_end_matches(']');
        let mut one: Value = serde_json::from_str(one).unwrap();
        one["state"] = "closed".into();
        one["merged_at"] = "2026-01-01T00:00:00Z".into();
        one["merge_commit_sha"] = json!(main);
        std::fs::write(&file, format!("[{one}]\n")).unwrap();
        main
    }
}

/// The owner opens what they accepted of this change again.
fn reopens(orchard: &Orchard, id: &str, change: usize) {
    let task = of(&orchard.task(id), change);
    let phases = task["phaseDetails"].as_array().unwrap();
    let undoes = phases[1..].iter().map(|one| one["result"]["id"].clone());
    let saves = phases[1..].iter().filter(|one| !one["save"].is_null());
    let saves = saves.map(|one| json!({ "phaseId": one["id"], "number": one["save"]["number"] }));
    let body = json!({
        "resultId": phases[0]["result"]["id"], "publication": 1, "closes": [], "note": "Go on.",
        "undoes": undoes.collect::<Vec<_>>(), "saves": saves.collect::<Vec<_>>(),
    });
    orchard.tap(
        &format!("/api/phases/{}/reopen", text(&phases[0]["id"])),
        &body,
    );
}

/// The agent hands in, and the owner accepts, whatever of this change is left.
fn accepts(orchard: &Orchard, id: &str, change: usize) {
    for name in ["Implement", "Verify", "Review"] {
        let now = || of(&orchard.task(id), change);
        let task = now();
        if phase(&task, name)["status"] == "ready" {
            let (path, body) = start(&task, name);
            orchard.tap(&path, &body);
        } else if phase(&task, name)["status"] == "continue" {
            until("the worker can continue", || {
                phase(&now(), name).get("handoffBlocked").is_none()
            });
            let (path, body) = resume(&now(), name);
            orchard.tap(&path, &body);
        }
        until("it has a result", || {
            phase(&now(), name)["status"] == "result"
        });
        let (path, mut body) = decide(&now(), name, "accept");
        body["despiteChecks"] = true.into();
        orchard.tap(&path, &body);
    }
}

fn at_github(design: &str, stop: Option<&str>) -> (GitHub, Orchard) {
    let place = Place::new();
    let (there, folder) = made_up_github(&place);
    follows_its_branch(&there, &folder);
    place.script("implement", BUILDS);
    place.script("verify", READS);
    place.script("review", CLEAR);
    let mine = place.path("mine");
    place.git(&[
        "clone",
        "--quiet",
        there.to_str().unwrap(),
        mine.to_str().unwrap(),
    ]);

    let orchard = Orchard::start_and_die_at(&place, stop);
    let project = orchard.add_project_with(&place, &json!([]));
    let at = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
    let path = format!("/api/projects/{project}/upstream");
    orchard.tap(&path, &json!({ "upstream": at }));
    let id = orchard.draft_task(&project, "Quiet hours", SMALL_CHANGE, design);
    let task = orchard.task(&id);
    let mut seen = approval(&task);
    seen["changes"] = read_changes(&task);
    orchard.tap(&format!("/api/tasks/{id}/approve"), &seen);
    let github = GitHub {
        place,
        id: id.clone(),
        there,
        folder,
        mine,
    };

    (github, orchard)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lower {
    AnotherHead,
    Squashed,
    ByHand,
    StillOpen,
    Closed,
    OwnersWord,
}

/// A change can start on the accepted work or on a branch that already has it.
/// Only the owner's later merge brings the upper work into main.
#[test]
fn sending_after_the_merge_keeps_the_start_and_the_work_of_both_sides() {
    use Lower::*;
    for (how, accepted_before) in [
        (AnotherHead, true),
        (Squashed, true),
        (ByHand, true),
        (ByHand, false),
    ] {
        opening_stays_possible(how, accepted_before);
    }
}

#[test]
fn a_hand_merge_counts_even_when_a_pull_request_is_open_or_closed() {
    for how in [Lower::StillOpen, Lower::Closed] {
        opening_stays_possible(how, false);
    }
}

#[test]
fn a_hand_squash_counts_on_the_owners_word_at_the_start() {
    opening_stays_possible(Lower::OwnersWord, false);
}

fn opening_stays_possible(how: Lower, accepted_before: bool) {
    // Each tap really opens a pull request, so play both from a fresh task.
    for moved in [false, true] {
        let by_hand = !matches!(how, Lower::AnotherHead | Lower::Squashed);
        let (github, orchard) = at_github(TWO_CHANGES, None);
        let id = &github.id;
        let branch = builds(&orchard, id, 0, false);
        let accepted = github.place.git(&["rev-parse", &branch]);
        github
            .place
            .script("implement", &BUILDS.replace("notes.md", "page.md"));
        if accepted_before {
            assert_eq!(
                phase(&of(&orchard.task(id), 1), "Implement")["baseCommit"],
                accepted
            );
            accepts(&orchard, id, 1);
        }
        if matches!(how, Lower::StillOpen | Lower::Closed) {
            github.opens(&orchard, 0, 7).unwrap();
            github.is_there(&orchard, 0, 7);
        }
        let first = (!by_hand).then(|| {
            github.opens(&orchard, 0, 7).unwrap();
            let sent = github.is_there(&orchard, 0, 7);
            let preview = orchard.get(&github.path(&orchard, 1));
            assert_eq!(preview["sends"]["parent"], sent["commit"]);
            sent
        });
        orchard.stop();

        let main = if let Some(first) = &first {
            github.more_on(text(&first["branch"]));
            let main = github.merges(first, how == Lower::Squashed);
            github
                .place
                .sql("UPDATE sendings SET stood='merged',as_sent=0 WHERE number=7");
            main
        } else {
            if how == Lower::Closed {
                github.close_lower();
            }
            github.merge_branch(&branch, how == Lower::OwnersWord)
        };
        let orchard = Orchard::start(&github.place);
        if how == Lower::OwnersWord {
            github.say_lower_merged(&orchard, true);
        }
        until("the merge is seen", || {
            states(&orchard.task(id))[0] == "merged"
        });
        if !accepted_before {
            until("the upper work can start on the merge", || {
                let page = of(&orchard.task(id), 1);
                let step = phase(&page, "Implement");
                step["baseCommit"] == main && step["status"] == "ready"
            });
            accepts(&orchard, id, 1);
        }
        let task = orchard.task(id);
        assert_eq!(states(&task), ["merged", "accepted"]);
        let before = orchard.get(&github.path(&orchard, 1));
        let parent = match &first {
            Some(sent) => text(&sent["commit"]),
            None if accepted_before => &accepted,
            None => &main,
        };
        assert_eq!(before["sends"]["parent"], *parent);
        orchard.stop();

        if moved {
            github.git(&["commit", "--quiet", "--allow-empty", "-m", "More on main"]);
            github.git(&["push", "--quiet", "origin", "HEAD:main"]);
        }
        let newest = github.git(&["rev-parse", "HEAD"]);
        let orchard = Orchard::start(&github.place);
        let shown = github.opens(&orchard, 1, 8).unwrap();
        assert_eq!(shown["baseCommit"], newest);
        assert_eq!(shown["sends"], before["sends"], "{how:?}, moved {moved}");
        assert_eq!(shown["sends"]["parent"], *parent);
        let second = github.is_there(&orchard, 1, 8);
        assert_eq!(git(&github.there, &["rev-parse", "main"]), newest);
        assert_eq!(
            git(
                &github.there,
                &["rev-parse", &format!("{}^", text(&second["commit"]))]
            ),
            *parent
        );
        orchard.stop();

        github.merges(&second, false);
        for file in ["notes.md", "page.md"] {
            assert_eq!(
                github
                    .git(&["show", &format!("HEAD:{file}")])
                    .matches("One more line.")
                    .count(),
                1
            );
        }
        if !by_hand {
            assert_eq!(
                github.git(&["show", "HEAD:another.txt"]),
                "Somebody else's work"
            );
        }
    }
}

#[test]
fn a_start_before_the_hand_merge_still_needs_the_lower_work() {
    let design = TWO_CHANGES.replace("stands on: data", "stands on: nothing");
    let (github, orchard) = at_github(&design, None);
    let id = &github.id;
    let branch = builds(&orchard, id, 0, false);
    github
        .place
        .script("implement", &BUILDS.replace("notes.md", "page.md"));
    accepts(&orchard, id, 1);
    let ask = github.path(&orchard, 1);
    let mut old = send_all(&orchard.get(&ask));
    old["requestId"] = new_id().into();
    orchard.stop();
    github.by_hand(&branch);
    github
        .place
        .sql("UPDATE lines SET stands_on=task||'-1' WHERE number=2");
    let orchard = Orchard::start(&github.place);
    until("the merge is seen", || {
        states(&orchard.task(id))[0] == "merged"
    });
    let (code, why) = orchard.try_get(&ask).unwrap();
    assert_eq!(code, 422, "{why}");
    assert!(text(&why["message"]).contains("Reopen Implement"), "{why}");
    let path = format!("/api/tasks/{id}/pull-request");
    assert_eq!(orchard.refused(&path, &old).0, 422);
    assert_eq!(github.opened(), 0);
    orchard.stop();
}

#[test]
fn a_word_after_the_start_does_not_cover_the_work_already_done() {
    let (github, orchard) = at_github(TWO_CHANGES, None);
    let id = &github.id;
    let branch = builds(&orchard, id, 0, false);
    github
        .place
        .script("implement", &BUILDS.replace("notes.md", "page.md"));
    orchard.stop();
    let main = github.merge_branch(&branch, true);
    let orchard = Orchard::start(&github.place);
    github.say_lower_merged(&orchard, true);
    until("the squash is the start", || {
        phase(&of(&orchard.task(id), 1), "Implement")["baseCommit"] == main
    });
    accepts(&orchard, id, 1);
    let ask = github.path(&orchard, 1);
    let mut old = send_all(&orchard.get(&ask));
    old["requestId"] = new_id().into();
    github.say_lower_merged(&orchard, true);
    assert_eq!(orchard.get(&ask)["sends"]["parent"], main);
    for reached in [false, true] {
        github.say_lower_merged(&orchard, reached);
        let (code, why) = orchard.try_get(&ask).unwrap();
        assert_eq!(code, 422, "a later word {reached}: {why}");
        let path = format!("/api/tasks/{id}/pull-request");
        assert_eq!(orchard.refused(&path, &old).0, 422);
        assert_eq!(github.opened(), 0);
    }
    github.git(&["commit", "--quiet", "--allow-empty", "-m", "More on main"]);
    github.git(&["push", "--quiet", "origin", "HEAD:main"]);
    let newest = github.git(&["rev-parse", "HEAD"]);
    bring_in(&orchard, id, &newest);
    let shown = github.opens(&orchard, 1, 8).unwrap();
    assert_eq!(shown["sends"]["parent"], newest);
    github.is_there(&orchard, 1, 8);
    orchard.stop();
}

#[test]
fn a_squash_after_acceptance_names_the_way_to_bring_it_in() {
    let (github, orchard) = at_github(TWO_CHANGES, None);
    let id = &github.id;
    let branch = builds(&orchard, id, 0, false);
    github
        .place
        .script("implement", &BUILDS.replace("notes.md", "page.md"));
    accepts(&orchard, id, 1);
    let main = github.merge_branch(&branch, true);
    github.say_lower_merged(&orchard, true);
    let (code, why) = orchard.try_get(&github.path(&orchard, 1)).unwrap();
    assert_eq!(code, 422, "{why}");
    let message = text(&why["message"]);
    assert!(message.contains("Quiet hours in the data"), "{message}");
    assert!(
        message.contains("Reopen Implement, and bring in the newest base branch"),
        "{message}"
    );
    assert!(!message.contains("Push your"), "{message}");
    assert_eq!(github.opened(), 0);
    bring_in(&orchard, id, &main);
    let shown = github.opens(&orchard, 1, 8).unwrap();
    assert_eq!(shown["sends"]["parent"], main);
    github.is_there(&orchard, 1, 8);
    orchard.stop();
}

fn bring_in(orchard: &Orchard, id: &str, main: &str) {
    reopens(orchard, id, 1);
    until("the newest base is offered", || {
        let page = of(&orchard.task(id), 1);
        let (path, mut body) = resume(&page, "Implement");
        body["newerBase"] = "1".repeat(40).into();
        assert_eq!(orchard.refused(&path, &body).0, 409);
        phase(&of(&orchard.task(id), 1), "Implement")["newerBase"] == main
    });
    let page = of(&orchard.task(id), 1);
    let (path, mut body) = resume(&page, "Implement");
    body["newerBase"] = main.into();
    orchard.tap(&path, &body);
    accepts(orchard, id, 1);
}

/// A squash of somebody else's head need never contain the accepted commit.
#[test]
fn a_start_above_another_head_needs_the_merge_in_its_base() {
    let (github, orchard) = at_github(TWO_CHANGES, None);
    let id = &github.id;
    accepts(&orchard, id, 0);
    github.opens(&orchard, 0, 7).unwrap();
    let first = github.is_there(&orchard, 0, 7);
    orchard.stop();
    let main = github.merges_another_head(&first);
    let file = github.folder.join("7");
    let answer = std::fs::read_to_string(&file).unwrap();
    let silent = github.folder.join("silent-7");
    std::fs::write(&silent, "").unwrap();
    let orchard = Orchard::start(&github.place);
    let page = || of(&orchard.task(id), 1);
    until("the newest base", || {
        phase(&page(), "Implement")["baseCommit"] == main
    });
    let looks = || {
        std::fs::read_to_string(github.folder.join("asked"))
            .unwrap()
            .matches("pulls/7")
            .count()
    };
    let before = looks();
    let task = page();
    assert_eq!(phase(&task, "Implement")["status"], "ready");
    assert_eq!(looks(), before, "showing the page does not ask GitHub");
    let (path, body) = start(&task, "Implement");
    let (code, why) = orchard.refused(&path, &body);
    assert_eq!(code, 422, "{why}");
    assert!(why.contains("Try again"), "{why}");
    std::fs::remove_file(silent).unwrap();
    std::fs::write(&file, answer.replace(&main, &"2".repeat(40))).unwrap();
    let (code, why) = orchard.refused(&path, &body);
    assert_eq!(code, 422, "{why}");
    assert!(why.contains("base branch"), "{why}");
    assert_eq!(phase(&page(), "Implement")["status"], "ready");
    std::fs::write(file, answer).unwrap();
    orchard.tap(&path, &body);
    until("it has a result", || {
        phase(&page(), "Implement")["status"] == "result"
    });
    assert_eq!(phase(&page(), "Implement")["baseCommit"], main);
    orchard.stop();
}

/// An earlier design had the page on its own. Its start is still in main.
#[test]
fn what_began_on_main_waits_for_what_it_stands_on_now() {
    let independent = TWO_CHANGES.replace("stands on: data", "stands on: nothing");
    let (github, orchard) = at_github(&independent, None);
    let id = &github.id;
    accepts(&orchard, id, 0);
    github
        .place
        .script("implement", &BUILDS.replace("notes.md", "page.md"));
    accepts(&orchard, id, 1);
    github.opens(&orchard, 0, 7).unwrap();
    let first = github.is_there(&orchard, 0, 7);
    assert!(orchard.get(&github.path(&orchard, 1))["sends"].is_object());
    orchard.stop();

    github
        .place
        .sql("UPDATE lines SET stands_on=task||'-1' WHERE number=2");
    let orchard = Orchard::start(&github.place);
    let (code, why) = orchard.try_get(&github.path(&orchard, 1)).unwrap();
    assert_eq!(code, 422, "{why}");
    assert!(text(&why["message"]).contains("Quiet hours in the data"));
    orchard.stop();

    // The reading says somebody pushed another commit and merged it. Now the newest base can come in.
    let main = github.merges_another_head(&first);
    let orchard = Orchard::start(&github.place);
    let task = orchard.task(id);
    assert_eq!(states(&task), ["merged", "accepted"]);
    assert!(!text(&task["changes"][1]["says"]).contains("before it"));
    orchard.stop();

    github.place.sql(
        "UPDATE results SET decision='sent_back',note='Again'
        WHERE id=(SELECT result FROM sendings WHERE number=7)",
    );
    let orchard = Orchard::start(&github.place);
    let task = orchard.task(id);
    let says = text(&task["changes"][1]["says"]);
    assert!(
        says.ends_with("Work on “Quiet hours in the data” is open again."),
        "{says}"
    );
    bring_in(&orchard, id, &main);
    let ask = github.path(&orchard, 1);
    let silent = github.folder.join("silent-7");
    std::fs::write(&silent, "").unwrap();
    let (code, why) = orchard.try_get(&ask).unwrap();
    assert_eq!(code, 422, "{why}");
    assert!(text(&why["message"]).contains("Try again"), "{why}");
    std::fs::remove_file(silent).unwrap();
    let (code, why) = orchard.try_get(&ask).unwrap();
    assert_eq!(code, 200, "the page offered the merge below: {why}");
    orchard.stop();

    github.git(&["commit", "--quiet", "--allow-empty", "-m", "More on main"]);
    github.git(&["push", "--quiet", "origin", "HEAD:main"]);
    let orchard = Orchard::start(&github.place);
    let (code, why) = orchard.try_get(&ask).unwrap();
    assert_eq!(code, 200, "the start still contains the merge: {why}");
    assert_eq!(why["sends"]["parent"], main);
    orchard.stop();
}

fn open_stack(count: usize) -> (opening::Desk, Orchard, String, String) {
    stack_with(count, false)
}

fn stack_with(count: usize, reviewable: bool) -> (opening::Desk, Orchard, String, String) {
    let desk = opening::Desk::new();
    desk.set("kind-counts", true);
    follows_its_branch(&desk.there, &desk.github);
    desk.place.script("implement", BUILDS);
    desk.place.script("verify", READS);
    desk.place.script("review", CLEAR);
    let orchard = if reviewable {
        reviewed::reviewing(&desk).0
    } else {
        let path = desk
            .place
            .data()
            .join("artifact-types/pull/artifact-type.json");
        let mut kind: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        kind["icon"] = "pull_request".into();
        std::fs::write(path, kind.to_string()).unwrap();
        let orchard = Orchard::start(&desk.place);
        opening::agree(&orchard);
        orchard
    };
    let project = orchard.add_project_with(&desk.place, &json!([]));
    let at = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
    orchard.tap(
        &format!("/api/projects/{project}/upstream"),
        &json!({ "upstream": at }),
    );
    let design = THREE.replace(
        "Words for quiet hours\nstands on: nothing",
        "Words for quiet hours\nstands on: page",
    );
    let id = orchard.draft_task(&project, "Quiet hours", SMALL_CHANGE, &design);
    let task = orchard.task(&id);
    let mut seen = approval(&task);
    seen["changes"] = read_changes(&task);
    orchard.tap(&format!("/api/tasks/{id}/approve"), &seen);
    let path = opening::pull_request(&id);
    let sent = |at: usize| orchard.task(&id)["changes"][at]["pullRequest"].clone();
    for at in 0..count {
        accepts(&orchard, &id, at);
        let task = orchard.task(&id);
        let line = text(&task["changes"][at]["id"]);
        let ready = orchard.get(&format!("{path}?change={line}"));
        orchard.tap(&path, &send_all(&ready));
        until("it is linked", || !sent(at)["artifactId"].is_null());
    }
    (desk, orchard, project, id)
}

fn merge_by_hand(desk: &opening::Desk, sent: &Value, index: usize) {
    land(desk, sent, index, false);
}

fn land(desk: &opening::Desk, sent: &Value, index: usize, squash: bool) {
    let commit = push_lower(desk, sent, squash);
    let mut all: Value = serde_json::from_str(&desk.read("all")).unwrap();
    all[index]["state"] = "closed".into();
    all[index]["merged_at"] = "2026-01-01T00:00:00Z".into();
    all[index]["merge_commit_sha"] = commit.into();
    std::fs::write(desk.github.join("all"), all.to_string()).unwrap();
    for one in all.as_array().unwrap() {
        std::fs::write(
            desk.github.join(one["number"].to_string()),
            json!([one]).to_string(),
        )
        .unwrap();
    }
}

fn push_lower(desk: &opening::Desk, sent: &Value, squash: bool) -> String {
    let mine = desk.place.path("mine");
    desk.place.git(&[
        "clone",
        "--quiet",
        desk.there.to_str().unwrap(),
        mine.to_str().unwrap(),
    ]);
    let branch = format!("origin/{}", text(&sent["branch"]));
    if squash {
        git(&mine, &["merge", "--quiet", "--squash", &branch]);
        git(&mine, &["commit", "--quiet", "-m", "Squashed"]);
    } else {
        git(
            &mine,
            &["merge", "--quiet", "--no-ff", "-m", "Together", &branch],
        );
    }
    git(&mine, &["push", "--quiet", "origin", "HEAD:main"]);
    git(&mine, &["rev-parse", "HEAD"]).trim().into()
}

#[test]
fn releasing_the_upper_hold_names_the_merge_after_the_lower_one() {
    release_upper(false);
}

#[test]
fn releasing_the_upper_hold_still_warns_while_a_push_has_no_answer() {
    release_upper(true);
}

fn release_upper(unanswered: bool) {
    let (desk, orchard, project, id) = open_stack(2);
    let task = orchard.task(&id);
    let upper = &task["changes"][1]["pullRequest"]["artifactId"];
    let at = format!("/api/artifacts/{}", text(upper));
    let held = orchard.tap(&format!("{at}/hold"), &json!({}));
    let number = &held["hold"]["own"]["number"];
    assert!(held["hold"]["afterHold"].is_null());

    let mut rule = opening::rule_by_itself(&orchard, "merge");
    rule["artifactId"] = upper.clone();
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    let card = orchard.tap(&format!("{at}/look"), &json!({}));
    let warning = &card["hold"]["afterHold"];
    assert_eq!(
        warning,
        "Without the hold it merges by itself once “Quiet hours in the data” is merged and checks and reviews are good."
    );
    if unanswered {
        desk.place.rows(
            "UPDATE sendings SET state='half', onto=number, number=NULL, stood=NULL,
                request_there='maybe', unsure_since=1, let_be=1 WHERE number=8",
        );
        assert_eq!(orchard.get(&at)["hold"]["afterHold"], *warning);
    }
    let end = format!("{at}/hold/end");
    assert_eq!(orchard.refused(&end, &json!({"number":number})).0, 409);
    let released = orchard.tap(&end, &json!({"number":number,"afterHold":warning}));
    assert!(released["hold"]["own"].is_null());
    if unanswered {
        orchard.tap(&format!("{at}/look"), &json!({}));
        assert_eq!(
            orchard.task(&id)["changes"][1]["merging"],
            "Merge “Quiet hours in the data” first. Orchard is still checking what reached GitHub."
        );
        desk.place.rows(
            "UPDATE sendings SET state='opened', number=onto, onto=NULL, stood='open',
                request_there='yes', unsure_since=NULL, let_be=0 WHERE onto=8",
        );
    }
    assert_eq!(desk.merges(), 0);
    orchard.stop();
    merge_by_hand(&desk, &task["changes"][0]["pullRequest"], 0);
    let orchard = Orchard::start(&desk.place);
    until("Orchard merges the released change", || {
        orchard.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
    orchard.stop();
    assert_eq!(desk.merges(), 1);
}

#[test]
fn accepting_the_upper_review_names_the_merge_after_the_lower_one() {
    let (desk, orchard, project, id) = open_stack(2);
    let page = || of(&orchard.task(&id), 1);
    let task = page();
    let review = phase(&task, "Review");
    let upper = &task["changes"][1]["pullRequest"]["artifactId"];
    let at = format!("/api/artifacts/{}", text(upper));
    orchard.tap(
        &format!("/api/phases/{}/reopen", text(&review["id"])),
        &json!({"resultId":review["result"]["id"], "publication":1, "undoes":[], "closes":[], "saves":[], "note":"Check again."}),
    );
    let mut rule = opening::rule_by_itself(&orchard, "merge");
    rule["artifactId"] = upper.clone();
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    orchard.tap(&format!("{at}/look"), &json!({}));
    until("the worker can continue", || {
        phase(&page(), "Review").get("handoffBlocked").is_none()
    });
    let (path, body) = resume(&page(), "Review");
    orchard.tap(&path, &body);
    until("it has a result", || {
        phase(&page(), "Review")["status"] == "result"
    });
    let shown = page();
    let effect = &shown["afterAcceptance"]["accept"][0];
    let says = "Once “Quiet hours in the data” is merged, Orchard will merge this change.";
    assert_eq!(effect["fact"]["then"][0]["action"], "merge", "{effect}");
    assert!(text(&effect["says"]).contains(says), "{effect}");
    let (path, mut body) = decide(&shown, "Review", "accept");
    body["despiteChecks"] = true.into();
    let mut blind = body.clone();
    blind["effects"] = json!([]);
    assert_eq!(orchard.refused(&path, &blind).0, 409);
    let accepted = orchard.tap(&path, &body);
    assert_eq!(accepted["changes"][1]["merging"], says);
    assert_eq!(desk.merges(), 0);
    orchard.stop();
    merge_by_hand(&desk, &task["changes"][0]["pullRequest"], 0);
    let orchard = Orchard::start(&desk.place);
    until("Orchard merges the upper change", || {
        orchard.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
    orchard.stop();
    assert_eq!(desk.merges(), 1);
}

/// The middle one took the work of the lowest one along. That one is still open at GitHub.
#[test]
fn the_owner_can_merge_above_the_middle_change_that_brought_the_lowest_along() {
    let (desk, orchard, _, id) = open_stack(3);
    let sent = |at: usize| orchard.task(&id)["changes"][at]["pullRequest"].clone();
    let artifact = format!("/api/artifacts/{}", text(&sent(2)["artifactId"]));
    let middle = sent(1);
    orchard.stop();

    merge_by_hand(&desk, &middle, 1);
    let orchard = Orchard::start(&desk.place);
    until("the middle one was merged", || {
        let task = orchard.task(&id);
        task["changes"][1]["pullRequest"]["stands"] == "merged"
    });
    let there = orchard.tap(&format!("{artifact}/look"), &json!({}));
    let mut can = there["can"].as_array().unwrap().iter();
    let merge = can.find(|one| one["name"] == "merge").unwrap();
    let yes = json!({ "action": "merge", "input": [], "version": there["version"],
        "reading": there["reading"], "shown": merge["shown"] });
    assert_eq!(
        orchard.tap(&format!("{artifact}/act"), &yes)["state"],
        "did"
    );
    assert_eq!(desk.merges(), 1);
}

/// The first is merged with a squash. The second stands on it and waits for that. The third is sent back
/// and repaired meanwhile. The Host dies at one step after another, and nothing leaves twice.
#[test]
fn three_changes_of_a_task_go_out_and_merge_each_for_itself() {
    let (github, orchard) = at_github(THREE, Some("accept recorded:6"));
    let id = github.id.clone();
    // The second one is built on accepted work that is nowhere but here. The Host dies as the owner
    // accepts the last step of it.
    accepts(&orchard, &id, 0);
    for name in ["Implement", "Verify"] {
        let now = || of(&orchard.task(&id), 1);
        let (path, body) = start(&now(), name);
        orchard.tap(&path, &body);
        until("it has a result", || {
            phase(&now(), name)["status"] == "result"
        });
        let (path, mut body) = decide(&now(), name, "accept");
        body["despiteChecks"] = true.into();
        orchard.tap(&path, &body);
    }
    let now = || of(&orchard.task(&id), 1);
    let (path, body) = start(&now(), "Review");
    orchard.tap(&path, &body);
    until("it has a result", || {
        phase(&now(), "Review")["status"] == "result"
    });
    let (path, mut body) = decide(&now(), "Review", "accept");
    body["despiteChecks"] = true.into();
    assert!(orchard.try_tap(&path, &body).is_none(), "it died");
    orchard.died();
    let orchard = Orchard::start_and_die_at(&github.place, Some("send recorded"));
    let task = orchard.task(&id);
    assert_eq!(states(&task), ["accepted", "accepted", "yours"]);
    assert_eq!(
        phase(&of(&task, 1), "Implement")["baseCommit"],
        phase(&of(&task, 0), "Review")["result"]["commit"]
    );

    // It goes out only on top of the first one, so that one has to be there.
    let (code, why) = orchard.try_get(&github.path(&orchard, 1)).unwrap();
    assert_eq!(code, 422, "{why}");
    let first =
        "This stands on “Quiet hours in the data”. Open the pull request of that one first.";
    assert_eq!(why["message"], first);
    assert!(github.opens(&orchard, 0, 7).is_none(), "it died");
    orchard.died();
    let orchard = Orchard::start_and_die_at(&github.place, Some("sending ended:2"));
    let first = github.is_there(&orchard, 0, 7);
    assert_eq!(github.opened(), 1);

    // The Host dies once it is open, before that is on record.
    assert!(github.pull(&orchard, 1).is_null());
    let would = github.opens(&orchard, 1, 8);
    orchard.died();
    let orchard = Orchard::start(&github.place);
    let second = github.is_there(&orchard, 1, 8);
    assert_eq!(github.opened(), 2, "each once");
    let commits = |sent: &Value| {
        let of = format!("main..{}", text(&sent["branch"]));
        git(&github.there, &["rev-list", &of])
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(commits(&first), [text(&first["commit"])]);
    assert_eq!(
        commits(&second),
        [text(&second["commit"]), text(&first["commit"])],
        "nothing goes along that has no pull request"
    );
    let posted = std::fs::read_to_string(github.folder.join("posted")).unwrap();
    assert!(
        posted.contains("It stands on #7. Merge that one first."),
        "{posted}"
    );
    if let Some(would) = would {
        assert_eq!(would["sends"]["parent"], first["commit"]);
        assert_eq!(would["conflicts"], json!([]));
    }

    // What the owner sends back goes on alone.
    let words = BUILDS.replace("notes.md", "words.md");
    github.place.script("implement", &words);
    let now = || of(&orchard.task(&id), 2);
    let (path, body) = start(&now(), "Implement");
    orchard.tap(&path, &body);
    let handed_in = || phase(&now(), "Implement")["status"] == "result";
    until("it has a result", handed_in);
    let (path, mut body) = decide(&now(), "Implement", "send_back");
    body["note"] = "Shorter.".into();
    orchard.tap(&path, &body);
    let task = orchard.task(&id);
    assert_eq!(states(&task), ["accepted", "accepted", "yours"]);
    for (change, sent) in [&first, &second].into_iter().enumerate() {
        let now = github.pull(&orchard, change);
        for part in ["state", "number", "commit"] {
            assert_eq!(now[part], sent[part], "{part} of {now}");
        }
    }
    accepts(&orchard, &id, 2);
    let words = {
        github.opens(&orchard, 2, 9).unwrap();
        github.is_there(&orchard, 2, 9)
    };
    assert_eq!(commits(&words), [text(&words["commit"])]);
    orchard.stop();

    // The squash is another commit than the one that the second change stands on, so git finds lines of
    // both sides. Orchard knows where the second one began.
    let main = github.merges(&first, true);
    let orchard = Orchard::start_and_die_at(&github.place, Some("newer base recorded"));
    until("the merge is seen", || {
        states(&orchard.task(&id)) == ["merged", "accepted", "accepted"]
    });
    let merged = &orchard.task(&id)["changesMerged"];
    assert_eq!(merged, &json!({ "merged": 1, "of": 3 }));
    github.git(&["fetch", "--quiet"]);
    let above = format!("origin/{}", text(&second["branch"]));
    let alone = std::process::Command::new("git")
        .args(["merge-tree", "--write-tree", "HEAD", &above])
        .current_dir(&github.mine)
        .output()
        .unwrap();
    assert_eq!(alone.status.code(), Some(1), "GitHub cannot merge it");
    reopens(&orchard, &id, 1);
    let begins = || phase(&of(&orchard.task(&id), 1), "Implement").clone();
    let brings = |commit: &str| {
        let (path, mut body) = resume(&of(&orchard.task(&id), 1), "Implement");
        body["newerBase"] = commit.into();
        (path, body)
    };
    until("the newest base is offered", || {
        // A tap reads the branch again.
        let (path, body) = brings(&"1".repeat(40));
        let (code, why) = orchard.refused(&path, &body);
        assert_eq!(code, 409, "{why}");
        begins()["newerBase"] == *main
    });
    let save = begins()["save"]["number"].as_i64().unwrap_or(0);
    let ask = format!(
        "/api/phases/{}/newer-base?of={main}&save={save}",
        text(&begins()["id"])
    );
    until("nothing is in the way", || {
        let (code, said) = orchard.try_get(&ask).unwrap();
        code == 200 && said["conflicts"] == json!([])
    });
    let (path, body) = brings(&main);
    let _ = orchard.try_tap(&path, &body);
    orchard.died();
    let orchard = Orchard::start(&github.place);
    until("the lost run is seen", || {
        let status = phase(&of(&orchard.task(&id), 1), "Implement")["status"].clone();
        status == "stopped" || status == "continue"
    });
    github.place.script("implement", BUILDS);
    let (path, body) = resume(&of(&orchard.task(&id), 1), "Implement");
    orchard.tap(&path, &body);
    accepts(&orchard, &id, 1);
    let would = github.opens(&orchard, 1, 8).unwrap();
    let sends = &would["sends"];
    assert_eq!(
        (&sends["onto"], &sends["joined"]),
        (&json!(8), &json!(main))
    );
    assert!(sends.get("standsOn").is_none(), "{sends}");
    until("the next commit is there", || {
        let now = github.pull(&orchard, 1);
        now["state"] == "opened" && now["commit"] != second["commit"]
    });
    let second = github.pull(&orchard, 1);
    assert_eq!(github.opened(), 3, "it is the same pull request");
    orchard.stop();

    let on: Option<String> = github.place.in_database(async |db| {
        sqlx::query_scalar("SELECT stands_on FROM sendings WHERE number=8 AND later IS NULL")
            .fetch_one(db)
            .await
            .unwrap()
    });
    assert_eq!(
        on.as_deref(),
        first["commit"].as_str(),
        "the squash came in with main"
    );
    github.merges(&second, false);
    github.merges(&words, false);
    let orchard = Orchard::start(&github.place);
    until("all of it is merged", || {
        orchard.task(&id)["stage"] == "done"
    });
    let task = orchard.task(&id);
    assert_eq!(task["changesMerged"], json!({ "merged": 3, "of": 3 }));
    assert_eq!(github.opened(), 3);
    orchard.stop();
}

#[test]
fn one_agent_builds_the_second_change_on_the_first_once_that_is_merged() {
    let place = Place::new();
    // The owner merges in their own folder, so nothing else may be under way there.
    place.git(&["reset", "--quiet", "--hard"]);
    place.git(&["checkout", "--quiet", "main"]);
    place.script("implement", BUILDS);
    place.script("verify", READS);
    place.script("review", CLEAR);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let id = orchard.draft_task(&project, "Quiet hours", SMALL_CHANGE, TWO_CHANGES);

    // The tap says what the page showed about the changes, and without that nothing is approved.
    let task = orchard.task(&id);
    assert!(task.get("changes").is_none(), "one until it is approved");
    let names = &task["namesChanges"]["changes"];
    assert_eq!(names[0]["says"], "Goes on with the work so far");
    assert_eq!(
        names[1]["says"],
        "New, after “Quiet hours in the data” is accepted"
    );
    assert_eq!(names[1]["standsOn"], "Quiet hours in the data");
    let path = format!("/api/tasks/{id}/approve");
    let blind = approval(&task);
    assert_eq!(orchard.refused(&path, &blind).0, 409);
    let mut seen = blind;
    seen["changes"] = read_changes(&task);
    let task = orchard.tap(&path, &seen);
    assert_eq!(states(&task), ["yours", "waits"]);
    assert_eq!(task["phaseDetails"].as_array().unwrap().len(), 6);
    assert_eq!(task["changesMerged"], json!({ "merged": 0, "of": 2 }));
    for name in ["pullRequest", "rest", "leftOut"] {
        assert!(task.get(name).is_none(), "{name} is of one change");
    }

    let first = builds(&orchard, &id, 0, false);
    let task = orchard.task(&id);
    assert_eq!(states(&task), ["accepted", "yours"]);
    // Once the owner reports a merge, start only from a branch that contains the work.
    let words = task["plan"]["words"].as_array().unwrap().iter();
    let newest = words.filter_map(|word| word["number"].as_i64()).max();
    let word = json!({
        "resultId": accepted(&of(&task, 0)), "newest": newest.unwrap_or(0), "point": "merged", "reached": true,
        "note": "",
    });
    orchard.tap(&format!("/api/tasks/{id}/points"), &word);
    orchard.allow_spending();
    let page = of(&orchard.task(&id), 1);
    let (path, body) = by_itself(&orchard, &page, STAND_IN, &["Implement"]);
    orchard.tap(&path, &body);
    let says = "Implement starts from main, and Orchard cannot see whether “Quiet hours in the data” is \
                in it.";
    until("it says why it does not begin", || {
        orchard.task(&id)["startsItself"]["stuck"]
            == format!("{says} Start it yourself if that is fine.")
    });
    let task = orchard.task(&id);
    assert_eq!(states(&task), ["merged", "yours"]);
    let next = phase(&of(&task, 1), "Implement").clone();
    assert_eq!(
        next["startsWithout"],
        json!({ "says": says, "asksFirst": true })
    );
    // The same agent goes on.
    let first_step = phase(&of(&task, 0), "Implement")["id"].clone();
    assert_eq!(next["sameAgent"]["phaseId"], first_step);

    // The Host dies, and the owner merges meanwhile.
    orchard.signal("-9");
    orchard.died();
    place.git(&["merge", "--quiet", "--no-ff", "-m", "The data", &first]);
    let orchard = Orchard::start(&place);
    until("it begins once the branch has the merge", || {
        phase(&of(&orchard.task(&id), 1), "Implement")["run"]["generation"] == 1
    });
    let task = orchard.task(&id);
    assert_eq!(
        (&task["stage"], &task["changesMerged"]["merged"]),
        (&json!("open"), &json!(1))
    );

    let main = place.git(&["rev-parse", "main"]);
    let second = builds(&orchard, &id, 1, true);
    assert_ne!(first, second);
    let task = orchard.task(&id);
    let built = phase(&of(&task, 1), "Implement").clone();
    assert_eq!(built["baseCommit"], *main);
    let log = orchard.log_text(&built);
    assert!(log.contains("Quiet hours on the page"), "{log}");
    assert_eq!(
        (states(&task), &task["stage"]),
        (vec!["merged", "accepted"], &json!("on_its_way"))
    );
    let notes = place.git(&["show", &format!("{second}:notes.md")]);
    assert_eq!(notes.matches("One more line.").count(), 2, "{notes}");

    place.git(&["merge", "--quiet", "--no-ff", "-m", "The page", &second]);
    until("all of it is merged", || {
        orchard.task(&id)["stage"] == "done"
    });
    let task = orchard.task(&id);
    assert_eq!(task["changesMerged"], json!({ "merged": 2, "of": 2 }));
}

#[test]
fn the_words_for_each_change_match_what_a_tap_does() {
    let place = Place::new();
    place.script("implement", BUILDS);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let independent = TWO_CHANGES.replace("stands on: data", "stands on: nothing");
    let single = TWO_CHANGES
        .split_once("\n\n```change\nname: page")
        .unwrap()
        .0;
    for (name, design, expected) in [
        ("One", single, None),
        ("Independent", &independent, Some("Implement can start.")),
        (
            "Stack",
            TWO_CHANGES,
            Some("Waits until “Quiet hours in the data” is accepted."),
        ),
        (
            "Removed",
            &independent,
            Some("Not in the design any more. Nobody works on it."),
        ),
        ("Returned", &independent, Some("Implement is not finished.")),
    ] {
        let id = orchard.draft_task(&project, name, SMALL_CHANGE, design);
        let path = format!("/api/tasks/{id}/approve");
        let before = orchard.task(&id);
        let mut seen = approval(&before);
        if expected.is_some() {
            assert_eq!(
                before["namesChanges"]["ifStarts"],
                "What you let start by itself counts for the new change too."
            );
        }
        if name == "Stack" {
            assert_eq!(
                before["namesChanges"]["changes"][1]["says"],
                "New, after “Quiet hours in the data” is accepted"
            );
        }
        seen["changes"] = read_changes(&before);
        seen["requestId"] = new_id().into();
        let task = orchard.tap(&path, &seen);
        let again = orchard.tap(&path, &seen);
        assert_eq!(task["changes"], again["changes"]);
        seen["requestId"] = new_id().into();
        assert_eq!(orchard.refused(&path, &seen).0, 409);
        let Some(expected) = expected else {
            assert!(task.get("changes").is_none());
            assert_eq!(phase(&task, "Implement")["status"], "ready");
            continue;
        };
        let (begin, body) = start(&of(&task, 1), "Implement");
        match name {
            "Removed" => {
                let revision =
                    json!({ "text": single, "after": task["design"]["latest"]["number"] });
                let shown = orchard.tap(&format!("/api/tasks/{id}/design"), &revision);
                let mut yes = approval(&shown);
                yes["changes"] = read_changes(&shown);
                orchard.tap(&path, &yes);
                orchard.refused(&begin, &body);
            }
            "Returned" => {
                orchard.tap(&begin, &body);
                until("the second has a result", || {
                    phase(&of(&orchard.task(&id), 1), "Implement")["status"] == "result"
                });
                let result = of(&orchard.task(&id), 1);
                let (where_to, mut back) = decide(&result, "Implement", "send_back");
                back["note"] = "Try again".into();
                orchard.tap(&where_to, &back);
                let now = orchard.task(&id);
                assert_eq!(phase(&of(&now, 1), "Implement")["status"], "continue");
                assert_eq!(phase(&of(&now, 0), "Implement")["status"], "ready");
            }
            "Stack" => assert_eq!(orchard.refused(&begin, &body).0, 422),
            _ => {
                assert_eq!(task["changes"][1]["says"], expected);
                orchard.tap(&begin, &body);
                until("the independent change ran", || {
                    phase(&of(&orchard.task(&id), 1), "Implement")["status"] == "result"
                });
                continue;
            }
        }
        let now = orchard.task(&id);
        assert_eq!(now["changes"][1]["says"], expected, "{name}");
        assert_eq!(now["changes"][1]["stage"], "open", "{name}");
    }
}

#[test]
fn only_one_of_three_changes_is_next() {
    let place = Place::new();
    place.script("implement", "hang\n");
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let mut design = TWO_CHANGES.replace("stands on: data", "stands on: nothing");
    design.push_str("\n\n```change\nname: tests\ntitle: The tests\nstands on: nothing\n```\n");
    let id = orchard.draft_task(&project, "Three", SMALL_CHANGE, &design);
    let before = orchard.task(&id);
    let mut seen = approval(&before);
    seen["changes"] = read_changes(&before);
    let task = orchard.tap(&format!("/api/tasks/{id}/approve"), &seen);
    let (begin, body) = start(&of(&task, 0), "Implement");
    orchard.tap(&begin, &body);
    until("the first is at work", || {
        states(&orchard.task(&id))[0] == "working"
    });
    let task = orchard.task(&id);
    assert_eq!(task["changes"][1]["says"], "Next, once the agent is free.");
    assert_eq!(task["changes"][2]["says"], "Waits for the agent.");
    orchard.stop();
}

#[test]
fn a_confirmation_only_merges_its_own_change_after_the_lower_one() {
    let (desk, orchard, _, id) = stack_with(2, true);
    let task = orchard.task(&id);
    let lower = &task["changes"][0]["pullRequest"];
    let upper = &task["changes"][1]["pullRequest"];
    let path = |sent: &Value| format!("/api/artifacts/{}", text(&sent["artifactId"]));
    let (a, b) = (path(lower), path(upper));
    for at in [&a, &b] {
        orchard.tap(&format!("{at}/look"), &json!({}));
    }
    let first = orchard.get(&format!("{a}/review-merge"));
    let second = orchard.get(&format!("{b}/review-merge"));
    assert_eq!(first["number"], 7);
    assert_eq!(second["number"], 8);
    assert_ne!(first["resultId"], second["resultId"]);
    assert!(
        text(&second["hold"]).contains("Quiet hours in the data"),
        "{second}"
    );
    assert_eq!(
        orchard
            .refused(
                &format!("{a}/confirm-merge"),
                &json!({"shown":second["shown"]})
            )
            .0,
        409
    );
    let pending = orchard.tap(
        &format!("{b}/confirm-merge"),
        &json!({"shown":second["shown"]}),
    );
    assert!(
        text(&pending["mergeOffer"]["waiting"]).contains("Quiet hours in the data"),
        "{pending}"
    );
    let number = &pending["mergeOffer"]["withdraw"];
    assert!(number.is_number(), "{pending}");
    assert_eq!(
        orchard
            .refused(
                &format!("{a}/withdraw-merge"),
                &json!({"taskId":id,"number":number})
            )
            .0,
        409
    );
    let held = orchard.tap(&format!("{b}/hold"), &json!({}));
    let warning = text(&held["hold"]["afterHold"]);
    assert!(
        warning.contains("confirmed")
            && warning.contains("Quiet hours in the data")
            && warning.contains("ask again"),
        "{warning}"
    );
    orchard.tap(
        &format!("{b}/hold/end"),
        &json!({"number":held["hold"]["own"]["number"],"afterHold":warning}),
    );
    orchard.tap(&format!("{b}/look"), &json!({}));
    assert_eq!(desk.merges(), 0);
    orchard.stop();
    land(&desk, lower, 0, true);
    let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
    until(
        "only the upper confirmation acts after the lower change lands",
        || {
            host.tap(&format!("{b}/look"), &json!({}));
            desk.merges() == 1
        },
    );
    host.stop();
    assert_eq!(desk.read("merges").trim(), "node-8");
    assert_eq!(desk.merges(), 1);
}

#[test]
fn confirming_the_upper_result_names_the_rule_after_the_lower_merge() {
    let (desk, orchard, project, id) = stack_with(2, true);
    let page = || of(&orchard.task(&id), 1);
    let task = page();
    let review = phase(&task, "Review");
    let upper = &task["changes"][1]["pullRequest"]["artifactId"];
    let at = format!("/api/artifacts/{}", text(upper));
    orchard.tap(
        &format!("/api/phases/{}/reopen", text(&review["id"])),
        &json!({"resultId":review["result"]["id"], "publication":1, "undoes":[], "closes":[], "saves":[], "note":"Check again."}),
    );
    let name = "orchard/pull-request";
    let kinds = opening::kind(&orchard, name);
    let shown = &kinds["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "merge")
        .unwrap()["shown"];
    let mut rule = json!({"kindId":name, "action":"merge", "who":"by_itself", "number":0, "shown":shown,
        "conditions":[{"field":"state","is":"open"}],
        "input":[{"name":"method","is":"squash"},{"name":"base","is":"main"}]});
    rule["artifactId"] = upper.clone();
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
    orchard.tap(&format!("{at}/look"), &json!({}));
    until("the worker can continue", || {
        phase(&page(), "Review").get("handoffBlocked").is_none()
    });
    let (path, body) = resume(&page(), "Review");
    orchard.tap(&path, &body);
    until("it has a result", || {
        phase(&page(), "Review")["status"] == "result"
    });
    let shown = page();
    let effect = &shown["afterAcceptance"]["accept"][0];
    let says = "Once “Quiet hours in the data” is merged, Orchard will merge this change.";
    assert_eq!(effect["fact"]["then"][0]["action"], "merge", "{effect}");
    assert!(text(&effect["says"]).contains(says), "{effect}");
    let now = orchard.get(&format!("{at}/review-merge"));
    let warning = text(&now["acceptance"]);
    assert!(
        warning.contains(text(&effect["says"])) && warning.contains("Withdrawing"),
        "{now}"
    );
    // Accepting the upper result alone frees both this rule and the third change.
    // The lower merge gets its own confirmation. A failure to save their joint
    // receipt must roll back both rows.
    let lower = &task["changes"][0];
    let first = &lower["pullRequest"]["artifactId"];
    let lower_at = format!("/api/artifacts/{}", text(first));
    orchard.tap(&format!("{lower_at}/hold"), &json!({}));
    let bottom = orchard.get(&format!("{lower_at}/review-merge"));
    let list = format!("/api/tasks/{id}/decide-changes");
    let picks = json!([
        {"line":task["changes"][1]["id"], "artifact":upper, "head":now["head"], "review":now["shown"], "merge":false, "withoutChecks":false},
        {"line":lower["id"], "artifact":first, "head":bottom["head"], "review":bottom["shown"], "merge":true, "withoutChecks":bottom["withoutChecks"]},
    ]);
    let preview = orchard.tap(&list, &json!({"shown":"preview","picks":picks}));
    assert!(preview["shown"].is_string(), "{preview}");
    let effects = &preview["rows"][1]["effects"];
    assert!(
        effects.as_array().unwrap().contains(&effect["says"]),
        "{effects}"
    );
    assert!(
        effects.to_string().contains("Words for quiet hours"),
        "{effects}"
    );
    let unchanged = || {
        assert!(desk.place.rows("SELECT artifact FROM merge_yes").is_empty());
        assert!(
            desk.place
                .rows("SELECT request FROM commands WHERE what LIKE '%yes to all%'")
                .is_empty()
        );
        assert_eq!(phase(&page(), "Review")["status"], "result");
        assert_eq!(desk.merges(), 0);
    };
    unchanged();
    desk.place.rows("CREATE TRIGGER cannot_record BEFORE INSERT ON commands WHEN new.what LIKE '%yes to all%' BEGIN SELECT raise(ABORT,'could not save receipt'); END");
    let failed = orchard.refused(&list, &json!({"shown":preview["shown"],"picks":picks}));
    assert!(failed.0 >= 500, "{failed:?}");
    unchanged();
    desk.place.rows("DROP TRIGGER cannot_record");
    let page = orchard.tap(
        &format!("{at}/confirm-merge"),
        &json!({"shown":now["shown"]}),
    );
    orchard.tap(
        &format!("{at}/withdraw-merge"),
        &json!({"taskId":id,"number":page["mergeOffer"]["withdraw"]}),
    );
    assert_eq!(desk.merges(), 0);
    orchard.stop();
    merge_by_hand(&desk, &task["changes"][0]["pullRequest"], 0);
    let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
    until("only the announced rule can go on", || {
        host.tap(&format!("{at}/look"), &json!({}));
        desk.merges() == 1
    });
    host.stop();
    assert_eq!(desk.read("merges").trim(), "node-8");
    assert_eq!(desk.read("by-rule").trim(), "merge");
}

#[test]
fn a_branch_merge_does_not_say_which_commit_github_merged() {
    let (desk, orchard, _, id) = stack_with(2, true);
    let task = orchard.task(&id);
    let lower = &task["changes"][0]["pullRequest"];
    let upper = &task["changes"][1]["pullRequest"];
    let at = format!("/api/artifacts/{}", text(&upper["artifactId"]));
    let review = format!("{at}/review-merge");
    let confirm = format!("{at}/confirm-merge");
    let look = format!("{at}/look");
    orchard.tap(&look, &json!({}));
    let before = orchard.get(&review);
    orchard.tap(&confirm, &json!({"shown":before["shown"]}));
    orchard.stop();

    push_lower(&desk, lower, false);
    let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
    until("the branch shows the lower work", || {
        states(&host.task(&id))[0] == "merged"
    });
    assert_eq!(
        host.task(&id)["changes"][0]["pullRequest"]["stands"],
        "open"
    );
    until("the earlier confirmation ends", || {
        host.tap(&look, &json!({}))["mergeOffer"]["notice"].is_string()
    });
    let fresh = host.get(&review);
    let offer = host.get(&at);
    let reason = text(&offer["mergeOffer"]["notice"]);
    let warning = text(&fresh["acceptance"]);
    assert_ne!(before["changes"]["from"], fresh["changes"]["from"]);
    assert!(
        warning.contains("which commit")
            && !warning.contains("different commit")
            && reason.contains("comparison changed")
            && !reason.contains("different commit"),
        "{warning} / {reason}"
    );
    assert_eq!(desk.merges(), 0);
    host.tap(&confirm, &json!({"shown":fresh["shown"]}));
    until(
        "only the fresh confirmation lets the upper change merge",
        || {
            host.tap(&look, &json!({}));
            desk.merges() == 1
        },
    );
    host.stop();
    assert_eq!(desk.read("merges").trim(), "node-8");
}

#[test]
fn the_upper_confirmation_needs_a_new_comparison_after_a_merge_commit() {
    another_review(2);
}

#[test]
fn only_a_new_confirmation_counts_above_a_merge_of_the_middle_change() {
    another_review(3);
}

fn another_review(count: usize) {
    let (desk, orchard, _, id) = stack_with(count, true);
    let task = orchard.task(&id);
    let lower = &task["changes"][count - 2]["pullRequest"];
    let upper = &task["changes"][count - 1]["pullRequest"];
    let at = format!("/api/artifacts/{}", text(&upper["artifactId"]));
    let review = format!("{at}/review-merge");
    let confirm = format!("{at}/confirm-merge");
    let look = format!("{at}/look");
    orchard.tap(&look, &json!({}));
    let before = orchard.get(&review);
    let old = json!({"shown":before["shown"]});
    orchard.tap(&confirm, &old);
    orchard.stop();
    merge_by_hand(&desk, lower, count - 2);
    let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
    until("the lower one is merged", || {
        host.task(&id)["changes"][count - 2]["pullRequest"]["stands"] == "merged"
    });
    host.tap(&look, &json!({}));
    let fresh = host.get(&review);
    assert_ne!(
        before["changes"]["from"], fresh["changes"]["from"],
        "{fresh}"
    );
    assert!(
        text(&before["acceptance"]).contains("ask again"),
        "{before}"
    );
    until("the first confirmation ends with its reason", || {
        host.tap(&look, &json!({}))["mergeOffer"]["notice"].is_string()
    });
    let offer = &host.get(&at)["mergeOffer"];
    let reason = text(&offer["notice"]);
    if count == 3 {
        assert!(reason.contains("different commit"), "{offer}");
        assert!(
            text(&fresh["acceptance"]).contains("different commit"),
            "{fresh}"
        );
    } else {
        assert!(reason.contains("comparison changed"), "{offer}");
    }
    assert!(offer["waiting"].is_null(), "{offer}");
    let home = host.get("/api/inbox");
    assert!(
        home.to_string().contains(&format!(
            "Pull request #{} is ready for you to merge.",
            upper["number"]
        )),
        "{home}"
    );
    assert_eq!(host.refused(&confirm, &old).0, 409);
    assert_eq!(desk.merges(), 0);
    host.tap(&confirm, &json!({"shown":fresh["shown"]}));
    until("only the new review lets the owner merge", || {
        host.tap(&look, &json!({}));
        desk.merges() == 1
    });
    host.stop();
    assert_eq!(
        desk.read("merges").trim(),
        format!("node-{}", upper["number"])
    );
}

#[test]
fn another_head_below_needs_an_explicit_yes_even_when_the_difference_stays_the_same() {
    let (desk, orchard, _, id) = stack_with(2, true);
    let task = orchard.task(&id);
    let lower = &task["changes"][0]["pullRequest"];
    let at = format!(
        "/api/artifacts/{}",
        text(&task["changes"][1]["pullRequest"]["artifactId"])
    );
    let review = format!("{at}/review-merge");
    let confirm = format!("{at}/confirm-merge");
    let look = format!("{at}/look");
    orchard.tap(&look, &json!({}));
    let old = orchard.get(&review);
    orchard.stop();

    let other = desk.place.path("other");
    git(
        &desk.there,
        &["clone", "--quiet", ".", other.to_str().unwrap()],
    );
    let branch = text(&lower["branch"]);
    git(&other, &["checkout", "--quiet", branch]);
    git(
        &other,
        &["commit", "--quiet", "--allow-empty", "-m", "Another head"],
    );
    git(&other, &["push", "--quiet", "origin", branch]);
    let mut all: Value = serde_json::from_str(&desk.read("all")).unwrap();
    all[0]["head"]["sha"] = git(&other, &["rev-parse", "HEAD"]).trim().into();
    std::fs::write(desk.github.join("all"), all.to_string()).unwrap();
    land(&desk, lower, 0, true);

    let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
    until("the lower one is merged as another commit", || {
        host.task(&id)["changes"][0]["pullRequest"]["stands"] == "merged"
    });
    host.tap(&look, &json!({}));
    let fresh = host.get(&review);
    assert_eq!(old["changes"]["from"], fresh["changes"]["from"]);
    assert!(
        text(&fresh["acceptance"]).contains("different commit"),
        "{fresh}"
    );
    assert_ne!(old["shown"], fresh["shown"]);
    assert_eq!(
        host.refused(&confirm, &json!({"shown":old["shown"]})).0,
        409
    );
    host.tap(&confirm, &json!({"shown":fresh["shown"]}));
    until(
        "a new confirmation can merge above the other commit",
        || {
            host.tap(&look, &json!({}));
            desk.merges() == 1
        },
    );
    host.stop();
    assert_eq!(desk.read("merges").trim(), "node-8");
}

#[test]
fn a_changed_row_says_what_moved_and_keeps_the_other_confirmation() {
    for changed in ["commit", "terms", "effects"] {
        let (desk, orchard, _, id) = stack_with(2, true);
        let page = || of(&orchard.task(&id), 1);
        let task = page();
        let review = phase(&task, "Review");
        orchard.tap(
            &format!("/api/phases/{}/reopen", text(&review["id"])),
            &json!({"resultId":review["result"]["id"], "publication":1, "undoes":[], "closes":[], "saves":[], "note":"Check again."}),
        );
        until("the worker can continue", || {
            phase(&page(), "Review").get("handoffBlocked").is_none()
        });
        let (path, body) = resume(&page(), "Review");
        orchard.tap(&path, &body);
        until("it has a result", || {
            phase(&page(), "Review")["status"] == "result"
        });
        let pick = |i: usize| {
            let change = &task["changes"][i];
            let artifact = text(&change["pullRequest"]["artifactId"]);
            let at = format!("/api/artifacts/{artifact}");
            orchard.tap(&format!("{at}/look"), &json!({}));
            if i == 0 {
                orchard.tap(&format!("{at}/hold"), &json!({}));
            }
            let now = orchard.get(&format!("{at}/review-merge"));
            assert_eq!(now["accepted"], i == 0, "{now}");
            json!({"line":change["id"],"artifact":artifact,"head":now["head"],"review":now["shown"],
                "merge":i==0,"withoutChecks":i==0 && now["withoutChecks"]==true})
        };
        let picks = json!([pick(0), pick(1)]);
        let path = format!("/api/tasks/{id}/decide-changes");
        let preview = orchard.tap(&path, &json!({"shown":"preview","picks":picks}));
        assert!(preview["shown"].is_string(), "{preview}");
        assert!(
            preview["rows"][1]["effects"]
                .to_string()
                .contains("Words for quiet hours")
        );
        let expected = match changed {
            "commit" | "terms" => {
                let file = desk.github.join("all");
                let mut all: Value =
                    serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
                assert_eq!(all[1]["head"]["sha"], picks[1]["head"]);
                let reason = if changed == "commit" {
                    all[1]["head"]["sha"] = picks[0]["head"].clone();
                    "The change or its commit moved."
                } else {
                    // It is the same commit and the same next step, now on a draft.
                    all[1]["draft"] = true.into();
                    "The review, checks or terms changed."
                };
                std::fs::write(file, all.to_string()).unwrap();
                reason
            }
            _ => {
                let next = of(&orchard.task(&id), 2);
                let (permit, start) = by_itself(&orchard, &next, STAND_IN, &["Implement"]);
                orchard.tap(&permit, &start);
                "What would happen after acceptance changed."
            }
        };
        let tap = json!({"requestId":new_id(), "shown":preview["shown"], "picks":picks});
        let receipt = orchard.tap(&path, &tap);
        assert_eq!(
            receipt["rows"][1]["refused"], expected,
            "{changed}: {receipt}"
        );
        assert!(receipt["rows"][1]["confirmation"].is_null());
        assert!(receipt["rows"][0]["confirmation"].is_number(), "{receipt}");
        assert_eq!(orchard.tap(&path, &tap), receipt);
        assert_eq!(phase(&page(), "Review")["status"], "result");
        assert_eq!(desk.merges(), 0);
        orchard.stop();
    }
}

#[test]
fn yes_to_all_only_confirms_the_selected_commits_from_the_bottom() {
    let (desk, orchard, _, id) = stack_with(3, true);
    let task = orchard.task(&id);
    let changes = task["changes"].as_array().unwrap();
    let path = format!("/api/tasks/{id}/decide-changes");
    let artifact = |i: usize| text(&changes[i]["pullRequest"]["artifactId"]);
    let at = |i| format!("/api/artifacts/{}", artifact(i));
    for i in 0..3 {
        orchard.tap(&format!("{}/look", at(i)), &json!({}));
        orchard.tap(&format!("{}/hold", at(i)), &json!({}));
    }
    let pick = |i| {
        let review = orchard.get(&format!("{}/review-merge", at(i)));
        assert_eq!(review["accepted"], true, "{review}");
        assert!(review["shown"].is_string(), "{review}");
        json!({"line":changes[i]["id"],"artifact":artifact(i),"head":review["head"],
            "review":review["shown"],"merge":true,"withoutChecks":review["withoutChecks"]})
    };
    let active = || {
        desk.place
            .rows("SELECT artifact FROM merge_yes WHERE ended IS NULL ORDER BY number")
    };
    let recorded = || {
        desk.place
            .rows("SELECT request FROM commands WHERE what LIKE '%yes to all%' ORDER BY request")
    };
    for mask in 0..8 {
        let selected: Vec<_> = (0..3).filter(|i| mask & (1 << i) != 0).collect();
        let picks: Vec<_> = selected.iter().rev().copied().map(pick).collect();
        let look = json!({"picks":picks,"shown":"preview"});
        if selected.is_empty() {
            assert_eq!(orchard.refused(&path, &look).0, 409);
            continue;
        }
        let before = recorded();
        let preview = orchard.tap(&path, &look);
        assert!(preview["shown"].is_string(), "{preview}");
        assert_eq!(recorded(), before);
        assert!(active().is_empty());
        let mut body = json!({"requestId":new_id(),"picks":picks,"shown":preview["shown"]});
        let mut changed = body.clone();
        changed["picks"][0]["merge"] = false.into();
        assert_eq!(orchard.refused(&path, &changed).0, 409);
        assert!(active().is_empty());
        if mask == 7 {
            // A separate confirmation arrived while the list was open.
            let middle = orchard.tap(
                &format!("{}/confirm-merge", at(1)),
                &json!({"shown":picks[1]["review"]}),
            );
            assert!(middle["mergeOffer"]["withdraw"].is_number());
        }
        let receipt = orchard.tap(&path, &body);
        assert_eq!(orchard.tap(&path, &body), receipt);
        assert_eq!(recorded().len(), before.len() + 1);
        for (position, &i) in selected.iter().enumerate() {
            let row = &receipt["rows"][position];
            assert_eq!(row["line"], changes[i]["id"]);
            assert_eq!(row["head"], preview["rows"][position]["head"]);
            assert_eq!(row["effects"], preview["rows"][position]["effects"]);
            if mask == 7 && i == 1 {
                assert!(
                    row["refused"].is_string() && row["confirmation"].is_null(),
                    "{receipt}"
                );
            } else {
                assert!(
                    row["confirmation"].is_number() && row["refused"].is_null(),
                    "{receipt}"
                );
            }
        }
        if mask == 7 {
            assert_eq!(active(), [artifact(1), artifact(0), artifact(2)]);
            orchard.stop();
            let host = Orchard::start_with(&desk.place.path("build/orchard"), &desk.place, &[]);
            assert_eq!(host.tap(&path, &body), receipt);
            body["picks"][0]["head"] = "another".into();
            let (status, why) = host.refused(&path, &body);
            assert_eq!(status, 400);
            assert!(why.contains("already sent"), "{why}");
            body["requestId"] = new_id().into();
            assert_eq!(host.refused(&path, &body).0, 409);
            host.stop();
            assert_eq!(active().len(), 3);
            assert_eq!(desk.merges(), 0);
            return;
        }
        assert_eq!(
            active(),
            selected.iter().copied().map(artifact).collect::<Vec<_>>()
        );
        for (n, i) in selected.into_iter().enumerate() {
            orchard.tap(
                &format!("{}/withdraw-merge", at(i)),
                &json!({"taskId":id,"number":receipt["rows"][n]["confirmation"]}),
            );
        }
        assert!(active().is_empty());
    }
}
