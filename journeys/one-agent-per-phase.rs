// Guards rights, tap, data: which agent may start and go on, and nothing runs twice
// Runs with: start
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! A workflow has phases, and a phase has steps. One agent does the steps of a phase in one conversation,
//! except for those that say otherwise and for a review.

mod program;

use std::{
    fs,
    time::{Duration, Instant},
};

use program::*;
use serde_json::{Value, json};

const FIX_A_BUG: &str = "engineering/fix-a-bug";
const FIRST: &str = "Reproduce";
const NEXT: &str = "Fix";
/// It has `ownAgent`.
const OWN: &str = "Verify";
const SAME: &str = "The same agent goes on.";

/// It remembers something, says what its brief has, and hands in a result.
const WORKS: &str = r#"
recall
call get_brief {}
call take_messages {}
remember the bells
write reproduced.md It rings at night.
call finish_phase {"summary": "Reproduced by ringing", "gaps": [], "handled": "$ids"}
finish
"#;
const GOES_ON: &str = r#"
recall
call get_brief {}
call take_messages {}
remember the repair
write fixed.md It is quiet.
call finish_phase {"summary": "Repaired", "gaps": [], "handled": "$ids"}
finish
"#;
/// The same for a run that asks for everything again.
const LOST: &str = r#"
recall
call get_brief {}
call take_messages {}
say It is gone.
call get_brief {}
write fixed.md It is quiet.
call finish_phase {"summary": "Repaired", "gaps": [], "handled": "$ids"}
finish
"#;

struct Story {
    place: Place,
    task: String,
}

impl Story {
    fn new() -> (Self, Orchard) {
        let place = Place::new();
        place.script("reproduce", WORKS);
        place.script("fix", GOES_ON);
        place.script("verify", WORKS);
        fs::write(place.scripts().join("signed-in"), "kim").unwrap();
        let orchard = Orchard::start(&place);
        let project = orchard.add_project_with(&place, &json!([]));
        let task = orchard.add_task_with(&project, "Quiet hours", FIX_A_BUG);
        (Self { place, task }, orchard)
    }

    /// The owner accepted the first step, and its run is over. The page shows a result while the agent still
    /// talks, and whoever stops Orchard then stops it in the middle of a turn, so it hears its brief again.
    fn with_the_first_step() -> (Self, Orchard) {
        let (story, orchard) = Self::new();
        story.does(&orchard, FIRST);
        orchard.accept(&story.task, FIRST, true);
        orchard.until(&story.task, FIRST, |_| story.no_run_is_left());
        (story, orchard)
    }

    fn no_run_is_left(&self) -> bool {
        let left = "SELECT count(*) FROM workers WHERE stopped=0";
        self.place.number(left) == Some(0)
    }

    fn does(&self, orchard: &Orchard, step: &str) -> (String, String) {
        orchard.start_phase(&self.task, step);
        self.after(orchard, step, "result")
    }

    /// What the page says of the newest run of a step, and everything that its agents said.
    fn after(&self, orchard: &Orchard, step: &str, status: &str) -> (String, String) {
        let task = orchard.until_status(&self.task, step, status);
        let step = phase(&task, step);
        let agent = step["run"]["agent"].as_str().unwrap_or_default();
        (agent.into(), orchard.log_text(step))
    }

    fn sends_back(&self, orchard: &Orchard, step: &str, note: &str) {
        let (path, mut body) = decide(&orchard.task(&self.task), step, "send_back");
        body["note"] = note.into();
        orchard.tap(&path, &body);
    }

    fn goes_on(&self, orchard: &Orchard, step: &str) {
        self.goes_on_with(orchard, step, &Value::Null);
    }

    /// “Continue”, once nothing is left of the last run.
    fn goes_on_with(&self, orchard: &Orchard, step: &str, asks: &Value) {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let (path, mut body) = resume(&orchard.task(&self.task), step);
            if !asks.is_null() {
                body["asks"] = asks.clone();
            }
            let (status, said) = orchard.try_tap(&path, &body).unwrap();
            if status == 200 {
                return;
            }
            let said = said.to_string();
            let soon = [
                "not confirmed yet",
                "still stopping",
                "is still keeping",
                "outdated",
            ];
            let waits = soon.iter().any(|words| said.contains(words));
            assert!(waits && Instant::now() < deadline, "{said}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The run whose agent goes on with this step, as the page can say it before the tap.
    fn whose(&self, orchard: &Orchard, step: &str) -> Option<(String, i64)> {
        let task = orchard.task(&self.task);
        let same = &phase(&task, step)["sameAgent"];
        let mut steps = task["phaseDetails"].as_array().unwrap().iter();
        let of = steps.find(|one| one["id"] == same["phaseId"])?;
        Some((
            of["name"].as_str()?.into(),
            same["generation"].as_i64().unwrap(),
        ))
    }

    fn generation(&self, orchard: &Orchard, step: &str) -> Option<i64> {
        phase(&orchard.task(&self.task), step)["run"]["generation"].as_i64()
    }

    fn reopen(&self, orchard: &Orchard, step: &str) {
        let task = orchard.task(&self.task);
        let later = task["phaseDetails"].as_array().unwrap().iter();
        let later = later.skip_while(|one| one["name"] != step).skip(1);
        let later: Vec<_> = later.filter(|one| one["save"].is_object()).collect();
        let saves = (later.iter())
            .map(|one| json!({ "phaseId": one["id"], "number": one["save"]["number"] }));
        let undoes = later.iter().filter(|one| one["status"] == "done");
        let undoes: Vec<_> = undoes.map(|one| &one["result"]["id"]).collect();
        let step = phase(&task, step);
        let body = json!({ "resultId": step["result"]["id"], "publication": 1, "undoes": undoes,
            "closes": [], "saves": saves.collect::<Vec<_>>(), "note": "It also rings at noon." });
        let path = format!("/api/phases/{}/reopen", text(&step["id"]));
        orchard.tap(&path, &body);
    }

    fn conversations(&self) -> usize {
        let kept = self.place.data().join("private/conversations");
        fs::read_dir(kept).into_iter().flatten().count()
    }

    fn until_kept(&self, how_many: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.conversations() != how_many {
            assert!(
                Instant::now() < deadline,
                "{} are kept",
                self.conversations()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn a_new_one(why: &str) -> String {
    format!("A new agent took over, because {why}.")
}

/// The brief that a run read, as its log has it.
fn has_its_whole_brief(log: &str) -> bool {
    // The design, and Orchard's own skill.
    log.contains("Between 22") && log.contains("name: work-on-orchard")
}

#[test]
fn the_agent_of_a_phase_goes_on_with_its_next_step() {
    let of = |step: &str, run| Some((step.to_owned(), run));
    let (story, orchard) = Story::new();
    assert_eq!(story.whose(&orchard, FIRST), None);
    let (agent, log) = story.does(&orchard, FIRST);
    assert_eq!(agent, "");
    assert!(has_its_whole_brief(&log), "{log}");
    // The owner can let the next steps start by themselves now, and reads who that is.
    assert_eq!(story.whose(&orchard, NEXT), of(FIRST, 1));
    assert_eq!(story.whose(&orchard, OWN), None);
    orchard.accept(&story.task, FIRST, true);
    assert_eq!(story.whose(&orchard, FIRST), None, "it is done");
    // It goes on, but nothing starts without the right to it.
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(story.generation(&orchard, NEXT), None);
    assert_eq!(story.whose(&orchard, NEXT), of(FIRST, 1));

    let (agent, log) = story.does(&orchard, NEXT);
    assert_eq!(agent, SAME);
    assert_eq!(story.generation(&orchard, NEXT), Some(1));
    assert!(log.contains("I remember: run 1, the bells"), "{log}");
    // Only what is new to it: this step and its skill, and which results are its own.
    assert!(!has_its_whole_brief(&log), "{log}");
    assert!(log.contains("another step of the same task"), "{log}");
    assert!(
        log.contains("Repair the cause that Reproduce found"),
        "{log}"
    );
    assert!(log.contains("name: implement"), "{log}");
    assert!(!log.contains("name: investigate"), "{log}");
    assert!(log.contains("\"yours\": true"), "{log}");
    assert!(!log.contains("Reproduced by ringing"), "{log}");

    // Asked for changes, it knows the step.
    let task = orchard.task(&story.task);
    let (path, mut body) = decide(&task, NEXT, "send_back");
    body["note"] = "Also for the alarm.".into();
    orchard.tap(&path, &body);
    story.place.script("fix", LOST);
    assert_eq!(story.whose(&orchard, NEXT), of(NEXT, 1));
    story.goes_on(&orchard, NEXT);
    let (agent, log) = story.after(&orchard, NEXT, "result");
    assert_eq!(agent, SAME);
    let (_, second) = log.rsplit_once("I remember").unwrap();
    let (first, again) = second.split_once("It is gone.").unwrap();
    assert!(first.contains("the repair"), "{first}");
    assert!(first.contains("what is new or may have changed"), "{first}");
    assert!(!first.contains("name: implement"), "{first}");
    // Whoever lost it gets everything, also the words of the step before.
    assert!(has_its_whole_brief(again), "{again}");
    assert!(again.contains("Reproduced by ringing"), "{again}");
    orchard.accept(&story.task, NEXT, true);

    assert_eq!(story.whose(&orchard, OWN), None);
    let (agent, log) = story.does(&orchard, OWN);
    assert_eq!(agent, "", "it is the first of its own");
    assert!(log.contains("I remember: run 1\n"), "{log}");
    assert!(!log.contains("the bells\n"), "{log}");
    assert!(has_its_whole_brief(&log), "{log}");
    assert!(log.contains("Reproduced by ringing"), "{log}");
    assert!(!log.contains("\"yours\""), "{log}");
    orchard.accept(&story.task, OWN, true);
    story.until_kept(0);
    orchard.stop();
}

/// It knows nothing of the first step but what Orchard kept, and hears that whole, with whose words they
/// are, also if the first one never said that it heard them. A step with an agent of its own hears it with
/// the results.
#[test]
fn another_model_gets_a_new_agent_that_hears_what_the_first_one_was_told() {
    hears_what_the_first_one_was_told(WORKS);
    hears_what_the_first_one_was_told(&WORKS.replace("\"$ids\"", "[]"));
}

fn hears_what_the_first_one_was_told(first: &str) {
    let (story, orchard) = Story::new();
    story.place.script("reproduce", first);
    story.does(&orchard, FIRST);
    story.sends_back(&orchard, FIRST, "The bells of the church stay.");
    story.goes_on(&orchard, FIRST);
    story.after(&orchard, FIRST, "result");
    orchard.accept(&story.task, FIRST, true);

    let (path, mut body) = start(&orchard.task(&story.task), NEXT);
    body["asks"] = json!({ "model": "bigger" });
    orchard.tap(&path, &body);
    let (agent, log) = story.after(&orchard, NEXT, "result");
    assert_eq!(agent, a_new_one("the model is another"));
    assert!(log.contains("I remember: run 1\n"), "{log}");
    assert!(has_its_whole_brief(&log), "{log}");
    let (_, before) = log.split_once("\"toldBefore\"").expect("it hears it");
    assert!(before.contains("The bells of the church stay."), "{before}");
    assert!(before.contains("\"phase\": \"Reproduce\""), "{before}");
    assert!(before.contains("\"kind\": \"note\""), "{before}");
    assert_eq!(
        log.matches("The bells of the church stay.").count(),
        1,
        "told once: {log}"
    );
    // Nobody goes on with the first one any more.
    story.until_kept(1);

    // What this step itself took up stands with it, and not once more.
    for (note, model) in [("The clock too.", "bigger"), ("And the phone.", "biggest")] {
        story.sends_back(&orchard, NEXT, note);
        story.goes_on_with(&orchard, NEXT, &json!({ "model": model }));
        story.after(&orchard, NEXT, "result");
    }
    let (_, log) = story.after(&orchard, NEXT, "result");
    let (_, last) = log.rsplit_once("I remember").unwrap();
    let (own, before) = last.split_once("\"toldBefore\"").unwrap();
    assert!(own.contains("The clock too."), "{own}");
    assert!(before.contains("The bells of the church stay."), "{before}");
    assert!(!before.contains("The clock too."), "{before}");
    orchard.accept(&story.task, NEXT, true);

    let (_, log) = story.does(&orchard, OWN);
    assert!(!log.contains("toldBefore"), "{log}");
    let (_, there) = log.split_once("\"earlier\"").expect("it hears results");
    assert_eq!(there.matches("\"told\"").count(), 2, "{there}");
    for note in [
        "The bells of the church stay.",
        "The clock too.",
        "And the phone.",
    ] {
        assert_eq!(there.matches(note).count(), 1, "{note}: {there}");
    }
    orchard.stop();
}

/// It goes on in the conversation where it heard that.
#[test]
fn what_an_agent_heard_itself_is_not_told_again_with_its_result() {
    let (story, orchard) = Story::new();
    story.does(&orchard, FIRST);
    story.sends_back(&orchard, FIRST, "The bells of the church stay.");
    story.goes_on(&orchard, FIRST);
    story.after(&orchard, FIRST, "result");
    orchard.accept(&story.task, FIRST, true);
    let (agent, log) = story.does(&orchard, NEXT);
    assert_eq!(agent, SAME);
    assert!(log.contains("\"yours\": true"), "{log}");
    assert!(!log.contains("\"told\""), "{log}");
    assert!(!log.contains("The bells of the church stay."), "{log}");
    orchard.stop();
}

#[test]
fn a_new_agent_does_not_inherit_an_unhandled_note_for_undone_work() {
    let (story, orchard) = Story::with_the_first_step();
    story.does(&orchard, NEXT);
    story.sends_back(&orchard, NEXT, "Also in the barn.");
    story
        .place
        .script("fix", &GOES_ON.replace(r#""$ids""#, "[]"));
    story.goes_on(&orchard, NEXT);
    let (_, log) = story.after(&orchard, NEXT, "result");
    assert!(log.contains("Also in the barn."), "{log}");
    orchard.accept(&story.task, NEXT, true);
    story.reopen(&orchard, FIRST);
    story.goes_on(&orchard, FIRST);
    let (_, log) = story.after(&orchard, FIRST, "result");
    assert!(!log.contains("Also in the barn."), "{log}");
}

/// The agent would still believe in work that is gone, so the opened step and the ones after it get a
/// new one.
#[test]
fn a_step_that_is_opened_again_gets_a_new_agent_if_later_work_is_undone() {
    let (story, orchard) = Story::with_the_first_step();
    story.does(&orchard, NEXT);
    story.sends_back(&orchard, NEXT, "Also in the barn.");
    story.goes_on(&orchard, NEXT);
    story.after(&orchard, NEXT, "result");
    orchard.accept(&story.task, NEXT, true);
    story.reopen(&orchard, FIRST);
    assert_eq!(story.whose(&orchard, FIRST), None, "whoever starts it");
    story.goes_on(&orchard, FIRST);
    let (agent, log) = story.after(&orchard, FIRST, "result");
    assert_eq!(
        agent,
        a_new_one("the last one still had work in mind that is undone now")
    );
    assert!(log.contains("I remember: run 2\n"), "{log}");
    assert!(!log.contains("toldBefore"), "that work is undone: {log}");
    orchard.accept(&story.task, FIRST, true);
    story.goes_on(&orchard, NEXT);
    let (agent, log) = story.after(&orchard, NEXT, "result");
    assert_eq!(agent, SAME, "with the new one of the step before");
    assert!(log.contains("I remember: run 2, the bells"), "{log}");
    story.until_kept(1);
    orchard.stop();

    // Nothing after it was done yet, so nothing that it believes is gone.
    let (story, orchard) = Story::with_the_first_step();
    story.reopen(&orchard, FIRST);
    story.goes_on(&orchard, FIRST);
    let (agent, _) = story.after(&orchard, FIRST, "result");
    assert_eq!(agent, SAME);
    orchard.stop();
}

/// The owner accepts and starts while the agent still says its last words. Two never talk in one
/// conversation, so the next step waits for the end of the first, and not for ever.
#[test]
fn the_next_step_waits_until_the_last_run_is_over() {
    for (limit, seconds, agent) in [
        ("last run=60000", 6, SAME.to_owned()),
        // However slow this computer is, it still runs when the next one asks.
        (
            "last run=1",
            50,
            a_new_one("the last one may still be running"),
        ),
    ] {
        let slow = format!("wait {seconds}\nremember the end\nfinish\n");
        let slow = WORKS.replace("finish\n", &slow);
        let (story, orchard) = Story::new();
        orchard.stop();
        story.place.script("reproduce", &slow);
        let limits = format!("last words=60000|last calls=1000|{limit}");
        let orchard = Orchard::start_as(&story.place, Some(("ORCHARD_LIMITS", &limits)));
        orchard.start_phase(&story.task, FIRST);
        orchard.until(&story.task, FIRST, |step| step["status"] == "result");
        orchard.accept(&story.task, FIRST, true);
        let (found, log) = story.does(&orchard, NEXT);
        assert_eq!(found, agent, "{limit}");
        assert_eq!(log.contains("the bells, the end"), agent == SAME, "{log}");
        assert_eq!(story.generation(&orchard, NEXT), Some(1));
        orchard.stop();
    }
}

/// Each time one run is lost, nothing starts by itself, and the next tap goes on from there. The step is
/// still new to an agent that never read about it. If there was a process, its tool can have shortened the
/// conversation without anybody hearing of it, so then it reads everything.
#[test]
fn a_host_that_dies_between_two_steps_runs_nothing_twice() {
    for (point, had_process) in [
        ("start recorded", false),
        ("agent decided", false),
        ("process recorded", true),
        ("agent runs", true),
    ] {
        let (story, orchard) = Story::with_the_first_step();
        orchard.stop();
        story.place.script("fix", "say I begin\nhang");
        let orchard = Orchard::start_and_die_at(&story.place, Some(point));
        let (path, body) = start(&orchard.task(&story.task), NEXT);
        let _ = orchard.try_tap(&path, &body);
        orchard.died();

        story.place.script("fix", GOES_ON);
        let orchard = Orchard::start(&story.place);
        orchard.until_status(&story.task, NEXT, "stopped");
        assert_eq!(story.generation(&orchard, NEXT), Some(1), "{point}");
        story.goes_on(&orchard, NEXT);
        let (agent, log) = story.after(&orchard, NEXT, "result");
        assert_eq!(agent, SAME, "{point}");
        assert_eq!(story.generation(&orchard, NEXT), Some(2), "{point}");
        assert!(log.contains("run 1, the bells"), "{point}: {log}");
        assert!(log.contains("name: implement"), "{point}: {log}");
        assert_eq!(has_its_whole_brief(&log), had_process, "{point}: {log}");
        orchard.stop();
    }
}

/// Only an agent that ended a turn after its tool had shown the brief surely has it. Whoever was stopped before
/// reads all about the step again, and keeps what it knew before. If Orchard died meanwhile, nobody knows
/// even that.
#[test]
fn a_step_is_told_again_unless_its_agent_ended_a_turn_with_it() {
    for (end, dies, has_step, has_all) in [
        ("finish", true, false, false),
        ("hang", false, true, false),
        ("hang", true, true, true),
    ] {
        let (story, orchard) = Story::with_the_first_step();
        let script = format!("call get_brief {{}}\ncall take_messages {{}}\nsay I begin\n{end}");
        story.place.script("fix", &script);
        orchard.start_phase(&story.task, NEXT);
        let begins = |step: &Value| orchard.log_text(step).contains("I begin");
        let task = orchard.until(&story.task, NEXT, begins);
        if end == "hang" && !dies {
            let step = phase(&task, NEXT);
            let stop = json!({ "generation": step["run"]["generation"] });
            orchard.tap(&format!("/api/phases/{}/stop", text(&step["id"])), &stop);
        }
        if end == "finish" || !dies {
            orchard.until(&story.task, NEXT, |step| {
                step["status"] == "stopped" && story.no_run_is_left()
            });
        }
        if dies {
            orchard.stop_with("-KILL");
        } else {
            orchard.stop();
        }

        story.place.script("fix", GOES_ON);
        let orchard = Orchard::start(&story.place);
        orchard.until_status(&story.task, NEXT, "stopped");
        story.goes_on(&orchard, NEXT);
        let (agent, log) = story.after(&orchard, NEXT, "result");
        assert_eq!(agent, SAME);
        let (_, log) = log.rsplit_once("I remember").unwrap();
        assert_eq!(log.contains("name: implement"), has_step, "{log}");
        assert_eq!(has_its_whole_brief(log), has_all, "{log}");
        orchard.stop();
    }
}

/// Its last turn never ended, so nobody knows what its tool kept of the design. It goes on and reads all.
#[test]
fn a_step_after_a_turn_that_never_ended_gets_the_whole_brief() {
    let (story, orchard) = Story::new();
    let script = WORKS.replace("finish\n", "hang\n");
    story.place.script("reproduce", &script);
    orchard.start_phase(&story.task, FIRST);
    orchard.until(&story.task, FIRST, |step| step["status"] == "result");
    orchard.accept(&story.task, FIRST, true);
    orchard.start_phase(&story.task, NEXT);
    let (agent, log) = story.after(&orchard, NEXT, "result");
    assert_eq!(agent, SAME);
    assert!(log.contains("run 1, the bells"), "{log}");
    assert!(has_its_whole_brief(&log), "{log}");
    orchard.stop();
}

/// Closing Orchard while a step waits decides nothing about its agent.
#[test]
fn a_step_that_waited_when_orchard_closed_still_has_its_agent() {
    let (story, orchard) = Story::new();
    orchard.stop();
    let slow = WORKS.replace("finish\n", "wait 50\nfinish\n");
    story.place.script("reproduce", &slow);
    let (at, hold) = Hold::at(&story.place, "model looked up");
    let variables = [
        ("ORCHARD_LIMITS", "last words=60000|last calls=1000"),
        ("ORCHARD_HOLD_AT", &*at),
    ];
    let program = own(env!("CARGO_BIN_EXE_orchard"));
    let orchard = Orchard::start_with(&program, &story.place, &variables);
    orchard.start_phase(&story.task, FIRST);
    orchard.until(&story.task, FIRST, |step| step["status"] == "result");
    orchard.accept(&story.task, FIRST, true);
    orchard.start_phase(&story.task, NEXT);
    std::thread::sleep(Duration::from_millis(500));
    hold.on();
    orchard.stop();
    assert!(hold.is_wanted(), "it asked a tool while Orchard closed");
    goes_on_after_closing(&story);
}

/// The same while it asks the tool for the model of that agent.
#[test]
fn a_step_that_looked_up_its_model_when_orchard_closed_still_has_its_agent() {
    let (story, orchard) = Story::with_the_first_step();
    orchard.stop();
    let (orchard, hold) = Orchard::start_and_hold_at(&story.place, "model looked up");
    hold.on();
    orchard.start_phase(&story.task, NEXT);
    hold.until_there();
    orchard.signal("-INT");
    std::thread::sleep(Duration::from_millis(500));
    hold.go_on();
    // Only waits for its end.
    orchard.stop_with("-0");
    goes_on_after_closing(&story);
}

fn goes_on_after_closing(story: &Story) {
    let new = "SELECT count(*) FROM runs WHERE conversation IS NOT NULL";
    assert_eq!(story.place.number(new), Some(1));
    let orchard = Orchard::start(&story.place);
    orchard.until_status(&story.task, NEXT, "stopped");
    story.goes_on(&orchard, NEXT);
    let (agent, log) = story.after(&orchard, NEXT, "result");
    assert_eq!(agent, SAME);
    assert!(log.contains("run 1, the bells"), "{log}");
    orchard.stop();
}

/// The one yes to all steps names each run. That one agent does several of them adds none, and each has
/// the account that the yes named.
#[test]
fn a_yes_to_every_step_starts_each_of_them_once() {
    let (story, orchard) = Story::new();
    orchard.allow_spending();
    let task = orchard.task(&story.task);
    let (path, body) = by_itself(&orchard, &task, STAND_IN, &[FIRST, NEXT, OWN]);
    assert_eq!(orchard.action_row(&story.task, "start")["task"], "Ask me");
    orchard.tap(&path, &body);
    let approved = orchard.until_status(&story.task, FIRST, "result");
    let starts = approved["limits"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["action"] == "start" && row["task"] == "By itself")
        .map(|row| text(&row["step"]))
        .collect::<Vec<_>>();
    assert_eq!(starts, [NEXT, OWN]);
    for step in [FIRST, NEXT, OWN] {
        let (agent, _) = story.after(&orchard, step, "result");
        assert_eq!(agent == SAME, step == NEXT, "{step}");
        assert_eq!(story.generation(&orchard, step), Some(1), "{step}");
        orchard.accept(&story.task, step, true);
    }
    let runs = story.place.number("SELECT count(*) FROM runs");
    assert_eq!(runs, Some(3));
    orchard.stop();
}
