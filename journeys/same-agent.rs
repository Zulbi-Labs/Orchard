// Guards rights, tap, data: when an agent may go on in its conversation, and that its brief is never lost
// Runs with: start
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! The same agent goes on in its own conversation wherever that is safe, and a new one takes over
//! wherever it is not. The owner reads which of the two it was, and why.

mod program;

use std::{
    fs,
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};

use program::*;
use serde_json::{Value, json};

const PART: &str = "Implement";
const SAME: &str = "The same agent goes on.";

/// Its first run hands in a result. Each later one says what it remembers and what its brief has.
const WORKS: &str = r#"
call get_brief {}
call take_messages {}
remember the bells
write notes.md New cases live beside the code.
call finish_phase {"summary": "Done", "gaps": [], "handled": "$ids"}
finish
== run 2
recall
call get_brief {}
call take_messages {}
write more.md More of them.
call finish_phase {"summary": "Done again", "gaps": [], "handled": "$ids"}
finish
"#;

struct Story {
    place: Place,
    project: String,
    task: String,
}

impl Story {
    fn new(script: &str) -> (Self, Orchard) {
        let place = Place::new();
        place.script("implement", script);
        fs::write(place.scripts().join("signed-in"), "kim").unwrap();
        let orchard = Orchard::start(&place);
        let project = orchard.add_project_with(&place, &json!([]));
        let task = orchard.add_task(&project, "Quiet hours");
        (
            Self {
                place,
                project,
                task,
            },
            orchard,
        )
    }

    /// With the result of the first run on screen.
    fn with_a_result() -> (Self, Orchard) {
        let (story, orchard) = Self::new(WORKS);
        orchard.start_phase(&story.task, PART);
        orchard.until_status(&story.task, PART, "result");
        (story, orchard)
    }

    fn part(&self, orchard: &Orchard) -> Value {
        phase(&orchard.task(&self.task), PART).clone()
    }

    /// “Ask for changes”, and then “Continue”.
    fn send_back(&self, orchard: &Orchard) {
        self.only_send_back(orchard);
        go_on(orchard, &self.task, |_| {});
    }

    fn only_send_back(&self, orchard: &Orchard) {
        let task = orchard.task(&self.task);
        let (path, mut body) = decide(&task, PART, "send_back");
        body["note"] = "Also for the alarm.".into();
        orchard.tap(&path, &body);
    }

    /// What the page says of the newest run, and everything that its agents said.
    fn after(&self, orchard: &Orchard, status: &str) -> (String, String) {
        let task = orchard.until_status(&self.task, PART, status);
        let part = phase(&task, PART);
        let agent = part["run"]["agent"].as_str().unwrap_or_default();
        (agent.into(), orchard.log_text(part))
    }

    /// Verify and Review say what they remember, and find nothing.
    fn script_the_others(&self) {
        let review = format!("recall\n{CLEAR}");
        self.place.script("review", &review);
        let verify = r#"recall
call take_messages {}
call finish_phase {"summary": "Done", "gaps": [], "handled": "$ids"}
finish
"#;
        self.place.script("verify", verify);
    }

    fn conversations(&self) -> Vec<PathBuf> {
        let kept = self.place.data().join("private/conversations");
        let all = fs::read_dir(kept).into_iter().flatten();
        let mut all: Vec<_> = all.map(|one| one.unwrap().path()).collect();
        all.sort();
        all
    }

    fn lose_the_conversation(&self) {
        for file in fs::read_dir(&self.conversations()[0]).unwrap() {
            fs::remove_file(file.unwrap().path()).unwrap();
        }
    }

    /// The Host removes one right after a run, and otherwise soon.
    fn until_kept(&self, how_many: usize) {
        for _ in 0..200 {
            if self.conversations().len() == how_many {
                return;
            }
            sleep(Duration::from_millis(50));
        }
        panic!(
            "{how_many} are not what is kept: {:?}",
            self.conversations()
        );
    }
}

/// A result is there before its agent has ended, and until then nobody takes its place.
fn until_it_stopped(orchard: &Orchard, path: &str, body: &Value) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let Some((status, said)) = orchard.try_tap(path, body) else {
            return; // This Host was to die here.
        };
        if status == 200 {
            return;
        }
        let said = said.to_string();
        let soon = ["not confirmed yet", "still stopping", "is still keeping"];
        let waits = soon.iter().any(|words| said.contains(words));
        assert!(waits && Instant::now() < deadline, "{said}");
        sleep(Duration::from_millis(100));
    }
}

fn until_it_is_over(orchard: &Orchard, story: &Story) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while story
        .place
        .number("SELECT count(*) FROM workers WHERE stopped=0")
        != Some(0)
    {
        assert!(Instant::now() < deadline, "{:#}", story.part(orchard));
        sleep(Duration::from_millis(40));
    }
}

/// “Continue”.
fn go_on(orchard: &Orchard, task: &str, choose: impl Fn(&mut Value)) {
    let (path, mut body) = resume(&orchard.task(task), PART);
    choose(&mut body);
    until_it_stopped(orchard, &path, &body);
}

fn a_new_one(why: &str) -> String {
    format!("A new agent took over, because {why}.")
}

#[test]
fn whoever_is_asked_for_changes_still_knows_what_it_did() {
    let (story, orchard) = Story::with_a_result();
    let first = story.part(&orchard);
    assert_eq!(first["run"].get("agent"), None, "nobody was there before");
    story.send_back(&orchard);
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, SAME);
    assert!(log.contains("I remember: run 1, the bells, run 2"), "{log}");

    // Its brief has the owner's order and its last save, and not what it knows.
    let (_, second) = log.split_once("I remember").unwrap();
    assert!(second.contains("The owner sent the last result of this phase back."));
    assert!(second.contains("Also for the alarm."), "{second}");
    assert!(second.contains("\"lastSave\""), "{second}");
    for known in [
        "\"design\"",
        "Between 22",
        "## Scope",
        "## Start from the brief",
    ] {
        assert!(log.contains(known), "{known} was in the first one");
        assert!(!second.contains(known), "{known}: {second}");
    }

    // Everybody but the owner is kept out, and it is gone with the work.
    let [kept] = &story.conversations()[..] else {
        panic!("{:?}", story.conversations());
    };
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(kept).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    story.script_the_others();
    orchard.accept(&story.task, PART, true);
    orchard.accept_all(&story.task);
    story.until_kept(0);
    orchard.stop();
}

fn ready_for_review() -> Story {
    let (story, orchard) = Story::with_a_result();
    story.script_the_others();
    orchard.accept(&story.task, PART, true);
    orchard.start_phase(&story.task, "Verify");
    orchard.until_status(&story.task, "Verify", "result");
    orchard.accept(&story.task, "Verify", true);
    until_it_is_over(&orchard, &story);
    orchard.stop();
    story
}

fn hold_first_cleanup(story: &Story) -> (Orchard, Hold) {
    let (at, held) = Hold::at(&story.place, "conversations checked");
    held.on();
    let orchard = Orchard::start_as(&story.place, Some(("ORCHARD_HOLD_AT", &at)));
    held.until_there();
    (orchard, held)
}

#[test]
fn accepting_after_the_last_worker_stopped_removes_its_conversations() {
    let story = ready_for_review();
    // Let the startup sweep pass so only the final worker can ask for the next look.
    let (orchard, held) = hold_first_cleanup(&story);
    held.go_on();

    held.on();
    orchard.start_phase(&story.task, "Review");
    orchard.until_status(&story.task, "Review", "result");
    until_it_is_over(&orchard, &story);
    held.until_there();
    // The query saw an unaccepted result. Acceptance must get another look even during cleanup.
    assert_eq!(story.conversations().len(), 3);
    orchard.accept(&story.task, "Review", true);
    held.go_on();
    story.until_kept(0);
    orchard.stop();
}

#[test]
fn leaving_out_the_rest_removes_the_conversation_of_the_accepted_step() {
    let (story, orchard) = Story::with_a_result();
    orchard.accept(&story.task, PART, true);
    until_it_is_over(&orchard, &story);
    orchard.stop();

    let (orchard, held) = hold_first_cleanup(&story);
    assert_eq!(story.conversations().len(), 1);
    let rest = orchard.task(&story.task)["rest"].clone();
    let path = format!("/api/tasks/{}/leave-out", story.task);
    orchard.tap(&path, &json!({ "rest": rest }));
    held.go_on();
    story.until_kept(0);
    orchard.stop();
}

#[test]
fn dropping_after_the_worker_stopped_removes_its_conversation() {
    let (story, orchard) = Story::with_a_result();
    until_it_is_over(&orchard, &story);
    orchard.stop();
    let (orchard, held) = hold_first_cleanup(&story);
    assert_eq!(story.conversations().len(), 1);
    let task = orchard.task(&story.task);
    orchard.tap(&format!("/api/tasks/{}/drop", story.task), &dropping(&task));
    held.go_on();
    story.until_kept(0);
    orchard.stop();
}

#[test]
fn confirming_a_stop_on_retry_removes_the_last_conversation() {
    let story = ready_for_review();
    let orchard = Orchard::start_and_die_at(&story.place, Some("run ended"));
    orchard.start_phase(&story.task, "Review");
    orchard.died();

    // Fail the startup repair once. The sweep retries it while the Host takes requests.
    let fail = story.place.path("fail");
    fs::write(&fail, "").unwrap();
    let failure = format!("end recorded={}", fail.display());
    let (at, held) = Hold::at(&story.place, "run ended");
    held.on();
    let orchard = Orchard::start_with(
        &own(env!("CARGO_BIN_EXE_orchard")),
        &story.place,
        &[("ORCHARD_FAIL_AT", &failure), ("ORCHARD_HOLD_AT", &at)],
    );
    held.until_there();
    assert!(!fail.exists());
    orchard.accept(&story.task, "Review", true);
    // Only the unconfirmed worker still needs its conversation.
    story.until_kept(1);
    held.go_on();
    until_it_is_over(&orchard, &story);
    story.until_kept(0);
    orchard.stop();
}

#[test]
fn an_agent_that_lost_its_brief_gets_all_of_it_again() {
    let (story, orchard) = Story::with_a_result();
    story.place.script("implement", "hang");
    story.send_back(&orchard);
    let part = phase(&orchard.until_status(&story.task, PART, "working"), PART).clone();
    let brief = |part: &Value| call(&story.place, part, "get_brief", &json!({})).unwrap();
    let short = brief(&part);
    assert!(
        text(&short["goesOn"]).contains("call get_brief again"),
        "{short}"
    );
    assert_eq!(short.get("design"), None);
    assert_eq!(short["skills"], json!([]));
    for _ in 0..2 {
        let whole = brief(&part);
        assert_eq!(whole.get("goesOn"), None);
        assert_eq!(text(&whole["design"]["text"]), DESIGN);
        assert!(!whole["skills"].as_array().unwrap().is_empty());
        assert!(text(&whole["returned"]).contains("sent the last result"));
    }
    orchard.stop();
}

/// It reads why, and what to do now.
#[test]
fn a_result_from_before_the_owners_note_was_read_is_refused() {
    let (story, orchard) = Story::with_a_result();
    story.place.script("implement", "hang");
    story.send_back(&orchard);
    let part = phase(&orchard.until_status(&story.task, PART, "working"), PART).clone();
    let done = json!({ "summary": "Done again", "gaps": [] });
    let finish = || call(&story.place, &part, "finish_phase", &done);
    call(&story.place, &part, "get_brief", &json!({})).unwrap();
    let why = finish().unwrap_err();
    assert!(
        why.starts_with("A message came for you that you have not read."),
        "{why}"
    );
    assert!(
        why.contains("Call take_messages") && why.contains("your run goes on"),
        "{why}"
    );
    call(&story.place, &part, "take_messages", &json!({})).unwrap();
    finish().unwrap();
    orchard.stop();
}

#[test]
fn an_answer_and_a_stop_change_nothing_about_who_it_is() {
    let (story, orchard) = Story::new(&format!("remember the question\n{ASKS}"));
    orchard.start_phase(&story.task, PART);
    let asks = orchard.until_status(&story.task, PART, "asks");
    story.place.script(
        "implement",
        "recall\ncall get_brief {}\ncall take_messages {}\nremember the answer\nsay Ready\nhang",
    );
    let (path, body) = answer_and_go_on(&orchard, &asks);
    orchard.tap(&path, &body);
    let is_ready =
        |phase: &Value| phase["status"] == "working" && orchard.log_text(phase).contains("Ready");
    let task = orchard.until(&story.task, PART, is_ready);
    let part = phase(&task, PART);
    assert_eq!(part["run"]["agent"], SAME);

    let stop = json!({ "generation": part["run"]["generation"] });
    orchard.tap(&format!("/api/phases/{}/stop", text(&part["id"])), &stop);
    orchard.until_status(&story.task, PART, "continue");
    story.place.script("implement", WORKS);
    go_on(&orchard, &story.task, |_| {});
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, SAME);
    let all = "I remember: run 1, the question, run 2, the answer, run 3";
    assert!(log.contains(all), "{log}");
    orchard.stop();
}

/// The owner's tap is one right to start. A tool that cannot go on costs no second one, and starts
/// exactly one new agent.
#[test]
fn a_conversation_that_is_lost_costs_one_new_agent_and_no_tap() {
    let (story, orchard) = Story::with_a_result();
    story.lose_the_conversation();
    story.send_back(&orchard);
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(
        agent,
        a_new_one("the last one never got to work in its thread")
    );
    assert!(log.contains("I remember: run 2\n"), "{log}");
    assert_eq!(log.matches("I remember").count(), 1);
    assert_eq!(story.part(&orchard)["run"]["generation"], 2);
    // It has the whole brief, because it knows nothing.
    let (_, second) = log.split_once("I remember").unwrap();
    assert!(second.contains("Between 22"), "{second}");
    story.until_kept(1);

    // The new one goes on from here.
    story.send_back(&orchard);
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, SAME);
    assert!(log.contains("I remember: run 2, run 3"), "{log}");
    orchard.stop();
}

/// Nobody can say that such an agent did nothing. So its run failed, and the next one needs a tap.
#[test]
fn an_agent_that_began_to_work_is_never_started_a_second_time() {
    let too_long = "garbage 17000000\ncrash 3";
    for script in [
        "say I begin\ncrash 3",
        "call get_brief {}\ncrash 3",
        too_long,
    ] {
        let (story, orchard) = Story::with_a_result();
        story.place.script("implement", script);
        story.send_back(&orchard);
        let (agent, _) = story.after(&orchard, "continue");
        assert_eq!(agent, SAME);
        let part = story.part(&orchard);
        assert_eq!(part["run"]["generation"], 2);
        assert_eq!(part["run"]["ending"], "failed");
        assert_eq!(story.conversations().len(), 1);
        orchard.stop();
    }
}

/// Whatever Orchard was doing, one agent at most has the conversation afterwards, and the owner's next tap
/// goes on with it or with a new one that says why. If there was a process, its tool can have shortened the
/// conversation without anybody hearing of it, so the next one reads everything.
#[test]
fn a_dead_host_leaves_nobody_in_the_conversation() {
    let goes_on = [
        ("agent decided", false),
        ("guard waits", false),
        ("process recorded", true),
        ("agent runs", true),
    ];
    for (point, had_process) in goes_on {
        let (story, orchard) = Story::with_a_result();
        story.only_send_back(&orchard);
        // A Host that goes before it is over does not know whether everything arrived.
        until_it_is_over(&orchard, &story);
        orchard.stop();
        story
            .place
            .script("implement", "say I begin\nremember a crash\nhang");
        let orchard = Orchard::start_and_die_at(&story.place, Some(point));
        go_on(&orchard, &story.task, |_| {});
        orchard.died();

        story.place.script("implement", WORKS);
        let orchard = Orchard::start(&story.place);
        orchard.until_status(&story.task, PART, "continue");
        assert_eq!(story.part(&orchard)["run"]["ending"], "lost", "{point}");
        go_on(&orchard, &story.task, |_| {});
        let (agent, log) = story.after(&orchard, "result");
        assert_eq!(agent, SAME, "{point}");
        assert!(
            log.contains("I remember: run 1, the bells"),
            "{point}: {log}"
        );
        assert!(log.contains("run 3"), "{point}: {log}");
        let third = log.rsplit_once("I remember").unwrap().1;
        assert_eq!(
            third.contains("Between 22"),
            had_process,
            "{point}: {third}"
        );
        orchard.stop();
    }
}

/// Then the answer with the rest of its brief never came, and Orchard cannot tell. Whoever goes on reads
/// all of it, and has the design before it hands anything in.
#[test]
fn a_host_that_died_with_the_brief_in_its_hands_gives_all_of_it_again() {
    let (story, orchard) = Story::new(WORKS);
    orchard.stop();
    let orchard = Orchard::start_and_die_at(&story.place, Some("brief given"));
    orchard.start_phase(&story.task, PART);
    orchard.died();

    let orchard = Orchard::start(&story.place);
    orchard.until_status(&story.task, PART, "stopped");
    go_on(&orchard, &story.task, |_| {});
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, SAME);
    let (_, second) = log.split_once("I remember").unwrap();
    for all in ["Between 22", "## Scope", "## Start from the brief"] {
        assert!(second.contains(all), "{all}: {second}");
    }
    assert!(!second.contains("goesOn"), "{second}");

    // This one ended its turn after it had read all of it, so the next one gets only what is new.
    story.send_back(&orchard);
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, SAME);
    let third = log.rsplit_once("I remember").unwrap().1;
    assert!(third.contains("goesOn"), "{third}");
    assert!(!third.contains("Between 22"), "{third}");
    orchard.stop();
}

/// Its tool showed the brief. But the agent was cut off before it ended a turn, and what its tool had
/// kept by then is not known.
#[test]
fn whoever_was_stopped_before_its_turn_ended_reads_all_of_it_again() {
    let reads = "call get_brief {}\ncall take_messages {}\nsay Ready\nhang";
    let (story, orchard) = Story::new(reads);
    orchard.start_phase(&story.task, PART);
    let is_ready =
        |phase: &Value| phase["status"] == "working" && orchard.log_text(phase).contains("Ready");
    let task = orchard.until(&story.task, PART, is_ready);
    let part = phase(&task, PART);
    let stop = json!({ "generation": part["run"]["generation"] });
    orchard.tap(&format!("/api/phases/{}/stop", text(&part["id"])), &stop);
    orchard.until_status(&story.task, PART, "stopped");
    story.place.script("implement", WORKS);
    go_on(&orchard, &story.task, |_| {});
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, SAME);
    let (_, second) = log.split_once("I remember").unwrap();
    assert!(second.contains("Between 22"), "{second}");
    orchard.stop();
}

/// Then nobody knows what is left of its brief there. It does not matter in which run that was.
#[test]
fn whoever_goes_on_after_its_conversation_was_shortened_reads_all_of_it_again() {
    let work = |shortens: &str| {
        format!(
            "recall\ncall get_brief {{}}\ncall take_messages {{}}\n{shortens}\
             call finish_phase {{\"summary\": \"Done\", \"gaps\": [], \"handled\": \"$ids\"}}\nfinish\n"
        )
    };
    let (shortens, only_works) = (work("shorten\n"), work(""));
    let (story, orchard) = Story::new(&format!(
        "{shortens}== run 2\n{only_works}== run 3\n{shortens}== run 4\n{only_works}"
    ));
    orchard.start_phase(&story.task, PART);
    orchard.until_status(&story.task, PART, "result");
    for (run, has_all) in [(2, true), (3, false), (4, true)] {
        story.send_back(&orchard);
        let (agent, log) = story.after(&orchard, "result");
        assert_eq!(agent, SAME);
        let its = log.rsplit_once("I remember").unwrap().1;
        assert!(its.contains(&format!("run {run}")), "{its}");
        assert_eq!(its.contains("Between 22"), has_all, "run {run}: {its}");
    }
    orchard.stop();
}

/// The database refuses for a while to take down that the conversation was shortened.
#[test]
fn that_a_conversation_was_shortened_is_said_again_at_its_end() {
    let work = |shortens: &str| {
        format!(
            "recall\ncall get_brief {{}}\ncall take_messages {{}}\n{shortens}\
             call finish_phase {{\"summary\": \"Done\", \"gaps\": [], \"handled\": \"$ids\"}}\nfinish\n"
        )
    };
    let (story, orchard) = Story::new(&format!(
        "{}== run 2\n{}== run 3\n{}",
        work(""),
        work("shorten\nsay It is short now.\nwait 1\n"),
        work("")
    ));
    orchard.start_phase(&story.task, PART);
    let arrived = "SELECT count(*) FROM conversations WHERE brief='arrived'";
    orchard.until(&story.task, PART, |part| {
        part["status"] == "result" && story.place.number(arrived) == Some(1)
    });
    story.place.rows(
        "CREATE TRIGGER refuses BEFORE UPDATE OF brief ON conversations
        WHEN NOT EXISTS (SELECT 1 FROM log_lines WHERE text LIKE '%It is short now%')
        BEGIN SELECT raise(ABORT, 'not now'); END",
    );
    for has_all in [false, true] {
        story.send_back(&orchard);
        let (agent, log) = story.after(&orchard, "result");
        assert_eq!(agent, SAME);
        let its = log.rsplit_once("I remember").unwrap().1;
        assert_eq!(its.contains("Between 22"), has_all, "{its}");
    }
    orchard.stop();
}

/// The new one was decided, and its Host died before it started it.
#[test]
fn a_dead_host_between_the_two_agents_starts_no_third_one() {
    let (story, orchard) = Story::with_a_result();
    story.only_send_back(&orchard);
    orchard.stop();
    story.lose_the_conversation();
    let orchard = Orchard::start_and_die_at(&story.place, Some("new agent instead"));
    go_on(&orchard, &story.task, |_| {});
    orchard.died();
    let orchard = Orchard::start(&story.place);
    orchard.until_status(&story.task, PART, "continue");
    assert_eq!(story.part(&orchard)["run"]["generation"], 2);
    go_on(&orchard, &story.task, |_| {});
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, a_new_one("the thread of the last one is not there"));
    assert!(log.contains("I remember: run 3\n"), "{log}");
    story.until_kept(1);
    orchard.stop();
}

#[test]
fn a_new_design_or_another_model_gets_a_new_agent() {
    let (story, orchard) = Story::with_a_result();
    story.only_send_back(&orchard);
    let bigger = |body: &mut Value| body["asks"] = json!({ "model": "bigger" });
    go_on(&orchard, &story.task, bigger);
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, a_new_one("the model is another"));
    assert!(log.contains("I remember: run 2\n"), "{log}");
    story.until_kept(1);

    let path = format!("/api/tasks/{}/design", story.task);
    let design = format!("{DESIGN}\nAnd no lamp shines.\n");
    let task = orchard.task(&story.task);
    let body = json!({ "text": design, "after": task["design"]["latest"]["number"] });
    orchard.tap(&path, &body);
    let task = orchard.task(&story.task);
    let path = format!("/api/tasks/{}/approve", story.task);
    orchard.tap(&path, &approval(&task));
    go_on(&orchard, &story.task, bigger);
    let (agent, _) = story.after(&orchard, "result");
    assert_eq!(agent, a_new_one("you said yes to another version"));
    orchard.stop();
}

/// What one person's agent read is not for another one, who may pay with another plan too.
#[test]
fn another_person_gets_a_new_agent_also_if_they_come_during_the_start() {
    let (story, orchard) = Story::with_a_result();
    let signs_in = |name: &str| fs::write(story.place.scripts().join("signed-in"), name).unwrap();
    signs_in("lee");
    story.send_back(&orchard);
    let (agent, log) = story.after(&orchard, "result");
    let another = a_new_one("another person is signed in, or the account was changed");
    assert_eq!(agent, another);
    assert!(log.contains("I remember: run 2\n"), "{log}");
    story.only_send_back(&orchard);
    orchard.stop();

    let (orchard, held) = Orchard::start_and_hold_at(&story.place, "guard waits");
    held.on();
    go_on(&orchard, &story.task, |_| {});
    held.until_there();
    signs_in("kim");
    held.go_on();
    story.after(&orchard, "continue");
    let part = story.part(&orchard);
    let why = text(&part["run"]["detail"]);
    assert!(why.contains("Somebody else is signed in"), "{why}");
    assert!(!orchard.log_text(&part).contains("run 3"));
    go_on(&orchard, &story.task, |_| {});
    let (agent, log) = story.after(&orchard, "result");
    assert_eq!(agent, another);
    assert!(log.contains("I remember: run 4\n"), "{log}");
    orchard.stop();
}

/// The tool answers most of the time. Without an answer the work goes on, and nobody goes on with what
/// could be somebody else's conversation.
#[test]
fn a_tool_that_does_not_say_who_is_signed_in_costs_the_conversation_and_no_tap() {
    let (story, orchard) = Story::with_a_result();
    let signs_in = |name: &str| fs::write(story.place.scripts().join("signed-in"), name).unwrap();
    story.only_send_back(&orchard);
    orchard.stop();
    let (orchard, held) = Orchard::start_and_hold_at(&story.place, "guard waits");
    let unknown = a_new_one("Orchard cannot tell whether the same person is signed in");
    // The first of these was to go on, and the second one is new from the beginning.
    for run in [2, 3] {
        signs_in("kim");
        held.on();
        go_on(&orchard, &story.task, |_| {});
        held.until_there();
        signs_in("");
        held.go_on();
        let (agent, log) = story.after(&orchard, "result");
        assert_eq!(agent, unknown);
        assert_eq!(story.part(&orchard)["run"]["generation"], run);
        assert!(log.contains(&format!("I remember: run {run}\n")), "{log}");
        assert_eq!(log.matches("I remember").count(), run - 1, "{log}");
        story.only_send_back(&orchard);
    }
    // Now it answers all the time, but nobody is sure whose the last conversation is.
    signs_in("kim");
    go_on(&orchard, &story.task, |_| {});
    assert_eq!(story.after(&orchard, "result").0, unknown);
    orchard.stop();
}

/// The checks of earlier work can end while a later step waits for the owner.
#[test]
fn whoever_goes_on_hears_how_a_check_of_earlier_work_ended() {
    let place = Place::new();
    place.script("implement", WORKS);
    place.script("verify", &format!("call get_brief {{}}{ASKS}"));
    let orchard = Orchard::start(&place);
    let checks = json!([{ "name": "Hangs", "command": ["sh", "-c", "sleep 600"] }]);
    let project = orchard.add_project_with(&place, &checks);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.start_phase(&task, PART);
    let shown = orchard.until(&task, PART, |part| {
        part["status"] == "result" && part["checks"][0]["state"] == "running"
    });
    let (path, mut accept) = decide(&shown, PART, "accept");
    accept["despiteChecks"] = true.into();
    orchard.tap(&path, &accept);
    orchard.start_phase(&task, "Verify");
    let asks = orchard.until_status(&task, "Verify", "asks");
    assert!(
        orchard
            .log_text(phase(&asks, "Verify"))
            .contains("\"state\": \"running\"")
    );

    let part = phase(&asks, PART);
    let check = &part["checks"][0];
    let stop = json!({ "commit": check["commit"], "name": check["name"],
        "attempt": check["attempt"] });
    let path = format!("/api/phases/{}/checks/stop", text(&part["id"]));
    orchard.tap(&path, &stop);
    let asks = orchard.until_checked(&task, PART);
    let state = &phase(&asks, PART)["checks"][0]["state"];
    assert_ne!(state, "running");
    place.script("verify", "recall\ncall get_brief {}\nsay Ready\nhang");
    let (path, mut body) = answer(&asks, open_question(&asks));
    body["continues"] = goes_on(&orchard, &asks, "Verify");
    orchard.tap(&path, &body);
    let is_ready = |part: &Value| orchard.log_text(part).contains("Ready");
    orchard.until(&task, "Verify", is_ready);
    // Its log can be newer than the page that it was looked up from.
    let shown = orchard.task(&task);
    let part = phase(&shown, "Verify");
    assert_eq!(part["run"]["agent"], SAME);
    let log = orchard.log_text(part);
    let (_, second) = log.split_once("I remember").unwrap();
    assert!(second.contains(&format!("\"state\": {state}")), "{second}");
    orchard.stop();
}

/// The right to start is gone with the owner's stop, also for the one that would take the place.
#[test]
fn after_a_stop_no_new_agent_takes_the_place_of_one_that_could_not_go_on() {
    let (story, orchard) = Story::with_a_result();
    story.only_send_back(&orchard);
    orchard.stop();
    story.lose_the_conversation();
    let (orchard, held) = Orchard::start_and_hold_at(&story.place, "new agent instead");
    held.on();
    go_on(&orchard, &story.task, |_| {});
    held.until_there();
    let part = story.part(&orchard);
    let stop = json!({ "generation": part["run"]["generation"] });
    orchard.tap(&format!("/api/phases/{}/stop", text(&part["id"])), &stop);
    held.go_on();
    until_it_is_over(&orchard, &story);
    let (_, log) = story.after(&orchard, "continue");
    assert!(!log.contains("I remember"), "{log}");
    assert_eq!(story.part(&orchard)["run"]["ending"], "stopped");
    orchard.stop();
}

/// Whoever made a part of the change gives no independent review of it, and the review of repaired work
/// begins anew.
#[test]
fn a_review_never_goes_on_in_the_conversation_of_the_work() {
    let (story, orchard) = Story::with_a_result();
    orchard.accept(&story.task, PART, true);
    story.script_the_others();
    let phases = orchard.task(&story.task)["phases"].clone();
    for part in phases.as_array().unwrap().iter().skip(1) {
        let name = text(&part["name"]);
        orchard.start_phase(&story.task, name);
        let task = orchard.until_status(&story.task, name, "result");
        let part = phase(&task, name);
        assert_eq!(part["run"].get("agent"), None, "{name}");
        let log = orchard.log_text(part);
        assert!(log.contains("I remember: run 1\n"), "{name}: {log}");
        orchard.accept(&story.task, name, true);
    }
    orchard.stop();
}

/// Changes to the review itself are for its reviewer, who knows what it looked at. Work that was repaired
/// is for another one, whatever became of the first review.
#[test]
fn only_the_review_of_repaired_work_gets_a_new_reviewer() {
    for accepted in [false, true] {
        let (story, orchard) = Story::with_a_result();
        story.script_the_others();
        orchard.accept(&story.task, PART, true);
        orchard.start_phase(&story.task, "Verify");
        orchard.until_status(&story.task, "Verify", "result");
        orchard.accept(&story.task, "Verify", true);
        orchard.start_phase(&story.task, "Review");
        orchard.until_status(&story.task, "Review", "result");
        let goes_on = |name: &str, run: i64| {
            let (path, body) = resume(&orchard.task(&story.task), name);
            until_it_stopped(&orchard, &path, &body);
            let task = orchard.until(&story.task, name, |phase| {
                phase["run"]["generation"] == run
                    && phase["status"] == "result"
                    && phase.get("handoffBlocked").is_none()
            });
            let part = phase(&task, name);
            let agent = text(&part["run"]["agent"]).to_owned();
            (agent, orchard.log_text(part))
        };

        let (path, mut body) = decide(&orchard.task(&story.task), "Review", "send_back");
        body["note"] = "Look at the night too.".into();
        orchard.tap(&path, &body);
        assert_eq!(goes_on("Review", 2).0, SAME);
        if accepted {
            orchard.accept(&story.task, "Review", true);
        }

        let task = orchard.task(&story.task);
        let later = &task["phaseDetails"].as_array().unwrap()[1..];
        let undoes = later.iter().filter(|one| one["status"] == "done");
        let undoes: Vec<_> = undoes.map(|one| &one["result"]["id"]).collect();
        let saves = later.iter().filter(|one| one["save"].is_object());
        let saves = saves
            .map(|one| json!({ "phaseId": one["id"], "number": one["save"]["number"] }))
            .collect::<Vec<_>>();
        let work = phase(&task, PART);
        let body = json!({ "resultId": work["result"]["id"], "publication": 1, "undoes": undoes,
            "closes": [], "saves": saves, "note": "The review is right." });
        orchard.tap(&format!("/api/phases/{}/reopen", text(&work["id"])), &body);
        goes_on(PART, 2);
        orchard.accept(&story.task, PART, true);
        goes_on("Verify", 2);
        orchard.accept(&story.task, "Verify", true);
        let (agent, log) = goes_on("Review", 3);
        assert_eq!(agent, a_new_one("work before this step changed"));
        assert!(log.contains("I remember: run 3\n"), "{log}");
        orchard.stop();
    }
}

#[test]
fn a_dropped_task_keeps_no_conversation() {
    let (story, orchard) = Story::with_a_result();
    assert_eq!(story.conversations().len(), 1);
    let task = orchard.task(&story.task);
    orchard.tap(&format!("/api/tasks/{}/drop", story.task), &dropping(&task));
    story.until_kept(0);
    orchard.stop();
}

/// Whatever a link leads to is not Orchard's to remove.
#[test]
fn a_conversation_behind_a_link_stays() {
    let (story, orchard) = Story::with_a_result();
    orchard.stop();
    let (own, outside) = (
        story.place.data().join("private/conversations"),
        story.place.path("outside"),
    );
    fs::rename(&own, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &own).unwrap();
    let orchard = Orchard::start(&story.place);
    let task = orchard.task(&story.task);
    orchard.tap(&format!("/api/tasks/{}/drop", story.task), &dropping(&task));
    // A new Orchard looks at once.
    orchard.stop();
    let orchard = Orchard::start(&story.place);
    sleep(Duration::from_millis(1500));
    assert_eq!(story.conversations().len(), 1);
    // With a real folder again, the next Orchard finishes it.
    orchard.stop();
    fs::remove_file(&own).unwrap();
    fs::rename(&outside, &own).unwrap();
    let orchard = Orchard::start(&story.place);
    story.until_kept(0);
    orchard.stop();
}

/// An archived one can come back, and a deleted one cannot.
#[test]
fn a_conversation_goes_with_its_project() {
    let (story, orchard) = Story::with_a_result();
    let project = &story.project;
    let path = format!("/api/projects/{project}");
    let card = orchard.get(&format!("{path}/archive"));
    let seen = json!({ "newest": card["newest"], "openTasks": card["openTasks"], "stops": [],
        "pullRequests": [], "waitedForBy": [] });
    let archived = orchard.tap(&format!("{path}/archive"), &seen);
    let mut all = archived.as_array().unwrap().iter();
    let archived = all.find(|one| one["id"] == *project).unwrap();
    assert_eq!(story.conversations().len(), 1);
    let delete = json!({ "pause": archived["pause"], "name": archived["name"],
        "onlyHere": archived["onlyHere"] });
    until_it_stopped(&orchard, &format!("{path}/delete"), &delete);
    story.until_kept(0);
    orchard.stop();
}
