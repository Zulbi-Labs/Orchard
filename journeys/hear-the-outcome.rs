// Guards rights, tap, data: an action is asked for again only as the owner allowed
// Runs with: none
// In Orchard: yes
//! An action that only asks a bot for something, through the real Host with the artifact type of a stranger.
//! It never reads as done before it happened, and it goes on without an agent and after a stop. The
//! bot is a stand-in that writes into the file, and hours pass by moving what the data says.

mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod switch;

use std::fs;

use program::*;
use serde_json::{Value, json};
use switch::*;

const JOB: &str = "bot/off";

/// A switch that a bot turns off when somebody leaves a wish in the file.
fn with_a_bot() -> Outside {
    let outside = Outside::new();
    outside.rewrite("artifact-type.json", |text| {
        let mut kind: Value = serde_json::from_str(&text).unwrap();
        kind["fields"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": "bot", "title": "The bot",
            "type": "choice", "values": ["idle", "at_work", "failed"]}));
        kind["fields"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": "locked", "title": "Locked", "type": "yes_no"}));
        kind["parts"] =
            json!({"title": "Job of the bot", "outcomes": {"timed_out": "ran out of time"}});
        kind["actions"].as_array_mut().unwrap().push(json!({
            "name": "turn_off", "title": "Turn it off", "says": "Asks the bot to turn it off.",
            "input": [], "changes": "The bot is asked to turn it off.",
            "protects": "The switch still says what it said when you looked.",
            "didIt": true, "seenByOthers": true, "canBeUndone": true,
            "later": {"happened": [{"field": "state", "is": "off"}],
                "failed": [{"field": "bot", "is": "failed"}], "minutes": 60},
            "possibleIf": [{"field": "locked", "is": false}],
            "choices": [{"name": "tested", "title": "When it is tested",
                "says": "Once the test of this version passed.",
                "conditions": [{"field": "test", "is": "passed"}]}],
        }));
        kind["actions"].as_array_mut().unwrap().push(json!({
            "name": "remark", "title": "Leave a remark", "says": "Writes a line that a bot can read.",
            "input": [{"name": "text", "title": "Text", "type": "text"}], "changes": "The file says: {text}",
            "protects": "The switch still says what it said when you looked.",
            "didIt": true, "seenByOthers": true, "canBeUndone": true, "canAsk": true,
        }));
        kind.to_string()
    });
    let follow = json!(outside.place.path("follow.txt")).to_string();
    outside.rewrite("main.mjs", |text| {
        text.replace(
            "const { remarks = [], test, last, ...own } = all;",
            "const { remarks = [], test, last, bot, locked, wishes, jobs, line, ...own } = all;",
        )
        .replace(
            "function act({ artifact, input, operation }) {\n  const file = read(artifact.id);",
            "function act({ artifact, action, input, operation }) {
  const file = read(artifact.id);
  if (action === \"turn_off\" || action === \"remark\") {
    if (file.version !== artifact.version) return { refused: \"The switch was changed since.\" };
    const wishes = [...(file.all.wishes ?? []), operation];
    writeFileSync(artifact.id, JSON.stringify({ ...file.all, wishes, line: input.text, bot: \"at_work\" }));
    return { did: { ...(action === \"turn_off\" && { asked: true }), says: \"The bot has the wish.\" } };
  }",
        )
        .replace(
            "    const { last, version } = read(asked.artifact.id);\n",
            "    const { all, last, version } = read(asked.artifact.id);
    if (asked.action === \"turn_off\") {
      say(all.wishes?.includes(asked.operation) ? { did: { asked: true, says: \"The wish is there.\" } } : { did_not: \"There is no such wish.\" });
      break;
    }\n",
        )
        .replace(
            "for (const { id } of asked.artifacts) say(look(id));",
            &format!(
                "for (const {{ id, follow = [] }} of asked.artifacts) {{
      writeFileSync({follow}, follow.map(({{ name, version, own }}) => `${{name}} ${{version}}${{own ? \" own\" : \"\"}}`).join(\", \") + \"\\n\", {{ flag: \"a\" }});
      const said = look(id);
      if (said.reading) {{
        const {{ jobs = [], bot = \"idle\", locked = false }} = read(id).all;
        const known = ({{ name, version }}) => follow.some((one) => one.name === name && one.version === version);
        Object.assign(said.reading.fields, {{ bot, locked }});
        if (follow.length && jobs !== \"nobody knows\") said.reading.parts = jobs.filter(known);
      }}
      say(said);
    }}"
            ),
        )
    });
    outside
}

struct Desk {
    host: Orchard,
    outside: Outside,
    project: String,
    task: String,
    artifact: Value,
}

impl Desk {
    fn open(outside: Outside, start: impl FnOnce(&Place) -> Orchard) -> Self {
        let host = start(&outside.place);
        let project = host.add_project(&outside.place);
        let task = host.add_task(&project, "New menu");
        agree(&host);
        let artifact = link_with_changes(&host, &outside, "new-menu", &task);
        Self {
            host,
            outside,
            project,
            task,
            artifact,
        }
    }

    fn rules(&self) -> String {
        format!("/api/projects/{}/rules", self.project)
    }

    fn rule(&self, more: Value) -> Value {
        let mut rule = json!({"kindId": "example/switch-file", "action": "turn_off",
            "who": "by_itself", "conditions": [], "input": [], "shown": shown(&self.host)["shown"],
            "number": 0});
        for (name, value) in more.as_object().unwrap() {
            rule[name] = value.clone();
        }
        rule
    }

    fn here(&self) -> Value {
        self.host.get(&at(&self.artifact, ""))
    }

    fn look(&self) -> Value {
        look(&self.host, &self.artifact)
    }

    fn passes(&self) -> Value {
        let version = self.look()["version"].clone();
        self.outside.change("new-menu", |switch| {
            switch["test"] = json!({"about": version, "says": "passed"});
        });
        self.look()
    }

    fn bot(&self, is: &str) {
        self.outside
            .change("new-menu", |switch| switch["bot"] = is.into());
    }

    /// What each look so far had to say about parts.
    fn follow(&self) -> Vec<String> {
        let all = fs::read_to_string(self.outside.place.path("follow.txt")).unwrap();
        all.lines().map(Into::into).collect()
    }

    fn wishes(&self) -> usize {
        let there = self.outside.says("new-menu");
        there["wishes"].as_array().map_or(0, Vec::len)
    }

    /// The first one of these that has come this far.
    fn until_asked(&self, times: usize, state: &str) -> Value {
        until(&format!("{times} times, {state}"), || {
            let now = self.here();
            let actions = now["actions"].as_array().unwrap();
            let is = actions.len() == times && actions[0]["request"]["state"] == state;
            is.then_some(now)
        })
    }

    /// The pause before the next try is over.
    fn pause_over(&self) {
        let place = &self.outside.place;
        place.sql(
            "UPDATE action_requests SET next_at=unixepoch()*1000+1000 WHERE next_at IS NOT NULL",
        );
    }

    fn tap(&self) -> Value {
        let now = self.here();
        json!({"action": "turn_off", "input": [], "version": now["version"],
            "reading": now["reading"], "shown": shown(&self.host)["shown"]})
    }

    /// The next Orchard for the same data. The last one is dead by then.
    fn anew(self, start: impl FnOnce(&Place) -> Orchard) -> Self {
        let Self { host, outside, .. } = self;
        host.died();
        Self {
            host: start(&outside.place),
            outside,
            ..self
        }
    }

    fn says(&self, action: &Value) {
        let text = json!({"format": 1, "kind": "example/switch-file",
            "defaults": {"actions": action}});
        let files = shown(&self.host)["shown"].clone();
        let body = json!({"text": text.to_string(), "after": 0, "files": files});
        self.host.tap(&format!("{KIND}/override"), &body);
    }

    fn stop(self) {
        self.host.stop();
    }
}

#[test]
fn a_rule_asks_again_by_itself_also_after_a_stop_and_never_says_done_too_early() {
    let desk = Desk::open(with_a_bot(), |place| {
        Orchard::start_and_die_at(place, Some("a rule began"))
    });
    // Only what exists can be chosen, and only what asks is tried again.
    let (status, _) = desk
        .host
        .refused(&desk.rules(), &desk.rule(json!({"when": "never"})));
    assert_eq!(status, 400);
    let often = json!({"when": "tested", "again": {"tries": 11, "minutes": 5}});
    let (_, why) = desk.host.refused(&desk.rules(), &desk.rule(often));
    assert!(why.contains("1 to 10"), "{why}");
    let percent = json!({"action": "set_percent", "again": {"tries": 2, "minutes": 5},
        "conditions": [{"field": "test", "is": "passed"}], "input": [{"name": "percent", "is": 1}]});
    let (_, why) = desk.host.refused(&desk.rules(), &desk.rule(percent));
    assert!(why.contains("asks for something"), "{why}");

    let there = desk
        .host
        .tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    let rule = &there["rules"][0];
    assert_eq!(rule["when"], "tested");
    assert_eq!(rule["again"], json!({"tries": 3, "minutes": 5}));
    assert_eq!(
        rule["says"],
        "Orchard does “Turn it off” by itself as soon as “Test” is “passed”. It does it for exactly \
         the version that it checked, and once for each version. If that fails, it tries again \
         after 5 minutes and then after longer pauses, 3 times in all."
    );
    let waits = &desk.here()["rules"][0]["waitsFor"];
    assert_eq!(waits, &json!([{"title": "Test", "needs": "“passed”"}]));

    // It dies between the yes and the program. The source has no trace, so that try failed.
    desk.passes();
    let Desk {
        host,
        outside,
        project,
        task,
        artifact,
    } = desk;
    host.died();
    let host = Orchard::start(&outside.place);
    let desk = Desk {
        host,
        outside,
        project,
        task,
        artifact,
    };
    let now = desk.until_asked(1, "failed");
    assert_eq!(
        (&now["actions"][0]["state"], desk.wishes()),
        (&json!("did_not"), 0)
    );
    assert!(now["actions"][0]["request"]["nextAt"].is_string(), "{now}");
    let rests = &now["rules"][0]["rests"];
    assert_eq!(rests, "It failed. The next try comes after a pause.");
    let project = format!("/api/projects/{}", desk.project);
    let pause = format!("{project}/pause");
    desk.host.tap(&pause, &json!({"newest":0}));
    let page = desk.host.get(&pause);
    assert_eq!(page["actions"][0]["taskId"], desk.task, "{page}");
    assert!(
        text(&page["actions"][0]["says"]).contains("next try"),
        "{page}"
    );
    assert_eq!(desk.wishes(), 0);
    desk.host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":page["newest"],"starts":[]}),
    );

    // Nobody looks by hand from here on.
    desk.pause_over();
    let now = desk.until_asked(2, "asked");
    let one = &now["actions"][0];
    assert_eq!(
        (&one["state"], &one["by"]),
        (&json!("asked"), &json!("rule"))
    );
    assert_eq!(one["request"]["tries"].as_array().unwrap().len(), 2);
    assert_eq!(desk.wishes(), 1);
    assert_eq!(events(&now), <[&str; 0]>::default());

    desk.bot("failed");
    let now = desk.look();
    assert_eq!(now["actions"][0]["request"]["why"], "unknown");
    desk.host.stop();
    // What is due while Orchard is off is done after its start.
    desk.outside
        .place
        .sql("UPDATE action_requests SET next_at=unixepoch()*1000+1000 WHERE next_at IS NOT NULL");
    let host = Orchard::start(&desk.outside.place);
    let desk = Desk { host, ..desk };
    let now = desk.until_asked(3, "asked");
    assert_eq!((desk.wishes(), now["asks"].clone()), (2, json!(0)));

    desk.outside
        .change("new-menu", |switch| switch["on"] = false.into());
    let now = desk.look();
    let one = &now["actions"][0];
    assert_eq!(
        (&one["state"], &one["request"]["state"]),
        (&json!("asked"), &json!("happened"))
    );
    assert_eq!(
        one["request"]["happenedTo"], now["version"],
        "somebody could have changed it"
    );
    let news = now["news"].as_array().unwrap();
    let happened = news.iter().find(|one| one["event"] == "request.happened");
    let happened = happened.unwrap_or_else(|| panic!("{now}"));
    assert_eq!(happened["request"]["title"], "Turn it off");
    assert_eq!(happened["request"]["askedFor"], one["version"]);
    desk.stop();
}

#[test]
fn the_last_failure_stands_under_needs_you_and_one_tap_asks_again() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    let tested = json!({"when": "tested", "again": {"tries": 1, "minutes": 1}});
    desk.host.tap(&desk.rules(), &desk.rule(tested));
    desk.passes();
    desk.until_asked(1, "asked");
    let inbox = || {
        let all = desk.host.get("/api/inbox");
        let mut all = all["items"].as_array().unwrap().clone();
        all.retain(|one| one["kind"] == "action");
        all
    };
    assert_eq!(inbox(), <[Value; 0]>::default());
    // A tap changes nothing about what is open.
    let (status, why) = desk.host.refused(&at(&desk.artifact, "/act"), &desk.tap());
    assert!(
        status == 422 && why.contains("asked for already"),
        "{status} {why}"
    );

    desk.bot("failed");
    let now = desk.look();
    assert_eq!(now["actions"][0]["request"]["stopped"], "last_try");
    assert_eq!(now["asks"], 1);
    let waits = inbox();
    assert_eq!(waits.len(), 1, "{waits:?}");
    assert_eq!(
        waits[0]["detail"],
        "“Turn it off” failed, and there is no try left."
    );
    let done = desk.host.tap(&at(&desk.artifact, "/act"), &desk.tap());
    assert_eq!(done["state"], "asked", "{done}");
    assert_eq!(
        done["request"]["tries"].as_array().unwrap().len(),
        1,
        "a new count"
    );
    assert_eq!((inbox().len(), desk.wishes()), (0, 2));

    // Nobody answers. That is no failure, and the owner says how it went.
    let place = &desk.outside.place;
    place.sql("UPDATE action_requests SET until=2 WHERE state='asked'");
    let now = desk.look();
    assert_eq!(now["actions"][0]["request"]["state"], "no_answer");
    let waits = inbox();
    let detail = "“Turn it off” was asked for, and nobody answered in time.";
    assert_eq!(waits[0]["detail"], detail);
    let id = text(&now["actions"][0]["id"]).to_owned();
    let settled = desk.host.tap(
        &format!("/api/actions/{id}/settle"),
        &json!({"happened": true}),
    );
    assert_eq!(settled["request"]["state"], "happened", "{settled}");
    assert_eq!(
        (settled["state"].clone(), inbox().len()),
        (json!("asked"), 0)
    );
    desk.stop();
}

#[test]
fn no_next_try_waits_for_what_is_not_possible_any_more() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    desk.host
        .tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    desk.passes();
    desk.until_asked(1, "asked");
    desk.outside.change("new-menu", |switch| {
        switch["bot"] = "failed".into();
        switch["locked"] = true.into();
    });
    desk.look();
    desk.pause_over();
    let now = until("an end of the tries", || {
        let now = desk.here();
        now["actions"][0]["request"]["stopped"]
            .is_string()
            .then_some(now)
    });
    let request = &now["actions"][0]["request"];
    assert_eq!(request["stopped"], "condition", "{now}");
    // The agent hears of it, and nobody waits for the owner.
    let news = now["news"].as_array().unwrap();
    let failed = news.iter().find(|one| one["event"] == "request.failed");
    assert_eq!(failed.unwrap()["request"]["why"], "real", "{now}");
    assert_eq!((&now["asks"], desk.wishes()), (&json!(0), 1), "{now}");
    desk.stop();
}

fn held_retry(desk: &Desk, shown: &Value) {
    let request = &shown["actions"][0]["request"];
    assert!(request["nextAt"].is_null(), "{request}");
    assert_eq!(
        request["retryWaits"], "The retry waits for the task to come back.",
        "{request}"
    );
    let times = desk
        .outside
        .place
        .rows("SELECT CAST(next_at AS TEXT) FROM action_requests WHERE next_at IS NOT NULL");
    assert_eq!(times.len(), 1, "{request}");
}

#[test]
fn a_failure_seen_while_dropped_keeps_its_next_try_only_until_the_rule_ends() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    host.tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    desk.passes();
    desk.until_asked(1, "asked");
    host.tap(
        &format!("/api/tasks/{task}/drop"),
        &dropping(&host.task(task)),
    );
    desk.bot("failed");
    let dropped = desk.look();
    held_retry(&desk, &dropped);
    assert_eq!(dropped["rules"], json!([]), "{dropped}");

    host.tap(&format!("{}/end", desk.rules()), &json!({}));
    let ended = desk.look();
    let request = &ended["actions"][0]["request"];
    assert_eq!(request["stopped"], "rule", "{request}");
    assert!(request["nextAt"].is_null(), "{request}");
    assert_eq!(events(&desk.look()), ["request.failed"]);
    assert_eq!(desk.wishes(), 1);
    desk.stop();
}

#[test]
fn a_drop_at_the_last_look_holds_the_retry_and_gives_no_rule_to_a_new_tap() {
    let mut hold = None;
    let desk = Desk::open(with_a_bot(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let (host, task, hold) = (&desk.host, &desk.task, hold.unwrap());
    host.tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    desk.passes();
    desk.until_asked(1, "asked");
    desk.bot("failed");
    desk.look();
    hold.on();
    desk.pause_over();
    hold.until_there();
    let there = host.task(task);
    let path = format!("/api/tasks/{task}");
    host.tap(&format!("{path}/drop"), &dropping(&there));
    hold.go_on();
    let dropped = desk.look();
    held_retry(&desk, &dropped);
    assert_eq!(desk.wishes(), 1);

    // Only the owner asks again. Taking the task up gives neither request a next try.
    let asked = host.tap(&at(&desk.artifact, "/act"), &desk.tap());
    assert_eq!(asked["state"], "asked", "{asked}");
    let up = json!({"publication": approval(&there)["publication"]});
    host.tap(&format!("{path}/take-up"), &up);
    desk.bot("failed");
    let now = desk.look();
    assert_eq!(now["actions"][0]["request"]["stopped"], "no_rule", "{now}");
    assert!(now["actions"][1]["request"]["nextAt"].is_null(), "{now}");
    assert_eq!(events(&desk.look()), ["request.failed"]);
    assert_eq!(desk.wishes(), 2);
    desk.stop();
}

/// Its question can stand for days, and an agent that waits for the next try hears that it takes longer. A no holds it back
/// for the other tasks of the project too.
#[test]
fn a_next_try_for_a_task_that_came_back_waits_for_the_owner_and_says_so() {
    for says_no in [false, true] {
        waits_and_says_so(says_no);
    }
}

fn waits_and_says_so(says_no: bool) {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    host.tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    desk.passes();
    desk.until_asked(1, "asked");
    desk.bot("failed");
    let failed = desk.look();
    let request = &failed["actions"][0]["request"];
    assert_eq!(request["state"], "failed", "{request}");
    assert!(request["nextAt"].is_string(), "{request}");
    let there = host.task(task);
    let path = format!("/api/tasks/{task}");
    host.tap(&format!("{path}/drop"), &dropping(&there));
    let dropped = desk.look();
    held_retry(&desk, &dropped);
    let up = json!({"publication": approval(&there)["publication"]});
    host.tap(&format!("{path}/take-up"), &up);
    let restored = desk.here();
    assert_eq!(
        restored["actions"][0]["request"]["nextAt"], request["nextAt"],
        "{restored}"
    );
    let due = |minutes: u32| {
        desk.outside.place.sql(&format!(
            "UPDATE action_requests SET next_at=unixepoch()*1000-{minutes}*60000 WHERE next_at IS NOT NULL"
        ));
    };
    let told = || {
        let news = desk.look()["news"].as_array().unwrap().clone();
        let of = |one: &&Value| one["event"] == "request.failed";
        let why = |one: &Value| one["request"]["why"].clone();
        news.iter().filter(of).map(why).collect::<Vec<_>>()
    };
    due(1);
    desk.look();
    let asks = until("asked", || host.task(task).get("rulesRest").cloned());
    if says_no {
        let no = format!("/api/actions/{}/decline", text(&asks["then"][0]["id"]));
        host.tap(&no, &json!({}));
        let other = host.add_task(&desk.project, "Old menu");
        link_with_changes(host, &desk.outside, "new-menu", &other);
        host.tap(&format!("{path}/drop"), &dropping(&host.task(task)));
    }
    assert_eq!(told(), <[Value; 0]>::default(), "it can still come soon");
    due(61);
    until("told", || (!told().is_empty()).then_some(()));
    assert_eq!((told(), desk.wishes()), (vec![json!("waits")], 1));
    desk.stop();
}

#[test]
fn a_part_belongs_to_the_version_that_is_there() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    let follow = || desk.follow();
    assert_eq!(follow(), [""], "nobody wants to know of any");
    let first = desk.here()["version"].clone();
    let missing = json!([{"field": format!("part {JOB}"), "is": "missing"},
        {"field": "test", "is": "passed"}]);
    desk.host
        .tap(&desk.rules(), &desk.rule(json!({"conditions": missing})));
    let now = desk.look();
    let one = format!("{JOB} {}", text(&first));
    assert_eq!(follow().last(), Some(&one));
    let rule = &now["rules"][0];
    assert_eq!(rule["conditions"][0]["holds"], true, "{rule}");
    let run = json!([{"name": JOB, "version": first, "run": "7", "state": "running"}]);
    desk.outside
        .change("new-menu", |switch| switch["jobs"] = run);
    let now = desk.look();
    let waits = json!({"title": JOB, "needs": "“missing”", "is": "running"});
    assert_eq!(now["rules"][0]["waitsFor"][0], waits);

    // The same look asks again once it knows that another version is there.
    let looks = follow().len();
    desk.outside
        .change("new-menu", |switch| switch["percent"] = 50.into());
    let now = desk.look();
    let two = format!("{JOB} {}", text(&now["version"]));
    assert_eq!(follow()[looks..], [one, two]);
    assert_eq!(now["rules"][0]["conditions"][0]["holds"], true, "{now}");
    desk.stop();
}

#[test]
fn an_agent_reads_that_it_was_only_asked_for_and_hears_why_it_failed() {
    let outside = with_a_bot();
    outside.place.script("implement", "write a.txt One\nhang\n");
    let desk = Desk::open(outside, Orchard::start);
    let run = desk.host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let ask = |tool: &str, given: Value| call(&desk.outside.place, run, tool, &given).unwrap();
    let id = &desk.artifact["id"];
    let worker = json!({"who": "worker"});
    desk.host.tap(&desk.rules(), &desk.rule(worker));
    let there = ask("read_artifact", json!({"artifact": id, "look": true}));
    let events: Vec<_> = (there["events"].as_array().unwrap().iter())
        .map(|one| text(&one["event"]))
        .filter(|event| event.contains('.'))
        .collect();
    assert_eq!(
        events,
        ["request.happened", "request.failed", "request.no_answer"]
    );
    let proposed = ask(
        "propose_action",
        json!({"artifact": id, "action": "turn_off", "input": [], "reading": there["reading"],
            "why": "Nobody needs it."}),
    );
    assert_eq!(proposed["state"], "asked", "{proposed}");
    assert_eq!(proposed["request"], json!({"state": "asked"}));
    desk.bot("failed");
    desk.look();
    let there = ask("read_artifact", json!({"artifact": id}));
    let earlier = &there["earlier"][0];
    assert_eq!(
        (&earlier["state"], &earlier["request"]["state"]),
        (&json!("asked"), &json!("failed"))
    );

    let news = ask("take_messages", json!({}));
    let all = news["artifacts"].as_array().unwrap();
    let failed = all.iter().find(|one| one["event"] == "request.failed");
    let failed = failed.unwrap_or_else(|| panic!("{news}"));
    assert_eq!(failed["action"], "turn_off");
    assert_eq!(
        failed["request"],
        json!({"state": "failed", "why": "unknown"})
    );
    desk.stop();
}

/// A made-up company turns it off with a line that its bot reads. The job of the bot tells how that
/// went, and nothing of it is known to the artifact type.
#[test]
fn a_line_for_a_bot_stands_in_and_the_job_of_the_bot_tells_how_it_went() {
    let outside = with_a_bot();
    outside.place.script("implement", "write a.txt One\nhang\n");
    let desk = Desk::open(outside, Orchard::start);
    let run = desk.host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let news = || call(&desk.outside.place, run, "take_messages", &json!({})).unwrap();
    // The newest one is the last.
    let failed = |news: &Value| {
        let all = news["artifacts"].as_array().cloned().unwrap_or_default();
        let mut all = all.into_iter();
        all.rfind(|one| one["event"] == "request.failed")
    };
    let jobs = |all: Value| {
        desk.outside
            .change("new-menu", |switch| switch["jobs"] = all);
        desk.look()
    };
    let version = desk.passes()["version"].clone();
    let job = |name: &str, run: &str, state: &str, outcome: Option<&str>| {
        let mut one = json!({"name": name, "version": version, "run": run, "state": state,
            "link": format!("https://ci.example/{run}")});
        if let Some(outcome) = outcome {
            one["outcome"] = outcome.into();
        }
        one
    };

    // Somebody else asked the bot already, so Orchard waits for the end of that.
    jobs(json!([job(JOB, "1", "running", None)]));
    let acme = json!({"format": 1, "kind": "example/switch-file", "defaults": {"actions": {"turn_off": {
        "title": "Turn it off with the bot", "does": "remark", "with": {"text": "/off {version}"},
        "later": {"part": JOB, "also": ["bot/smoke"], "flaky": ["timed_out"], "real": ["bot/smoke"]},
        "who": {"may": "by_itself", "when": "tested"}}}}});
    let files = shown(&desk.host)["shown"].clone();
    desk.host.tap(
        "/api/kinds/example%2Fswitch-file/override",
        &json!({"text": acme.to_string(), "after": 0, "files": files}),
    );
    desk.look();
    allow_changes(&desk.host, &desk.artifact, &desk.task);
    let now = desk.look();
    let can = now["can"].as_array().unwrap();
    let off = can.iter().find(|one| one["name"] == "turn_off").unwrap();
    assert_eq!(off["later"], json!({"part": JOB, "minutes": 60}), "{off}");
    let tap = |now: &Value| {
        json!({"action": "turn_off", "input": [], "version": now["version"],
            "reading": now["reading"], "shown": off["shown"]})
    };
    let (_, why) = desk.host.refused(&at(&desk.artifact, "/act"), &tap(&now));
    assert!(why.contains("https://ci.example/1"), "{why}");
    assert_eq!(desk.wishes(), 0);

    // If nobody can say what is at work, an old run could count for the new line.
    jobs(json!("nobody knows"));
    let (_, why) = desk.host.refused(&at(&desk.artifact, "/act"), &tap(&now));
    assert!(why.contains("Nobody can tell now what is at work"), "{why}");
    assert_eq!(desk.wishes(), 0);

    // The old run failed. That says nothing about the line that comes now.
    let old = job(JOB, "1", "failed", Some("timed_out"));
    jobs(json!([old]));
    let now = desk.until_asked(1, "asked");
    let line = format!("/off {}", text(&version));
    assert_eq!(desk.outside.says("new-menu")["line"], *line);
    assert_eq!(now["actions"][0]["state"], "asked");

    // A fault of the machines: nobody but the page hears of it, and Orchard asks again.
    let flaky = job(JOB, "2", "failed", Some("timed_out"));
    let now = jobs(json!([flaky, old]));
    let request = &now["actions"][0]["request"];
    assert_eq!(
        (
            &request["state"],
            &request["why"],
            &request["outcome"],
            &request["link"]
        ),
        (
            &json!("failed"),
            &json!("flaky"),
            &json!("timed_out"),
            &json!("https://ci.example/2")
        )
    );
    assert!(request["nextAt"].is_string(), "{request}");
    assert_eq!(failed(&news()), None);

    // A job of somebody else does not end, and the next try is long due.
    let theirs = job(JOB, "9", "running", None);
    jobs(json!([theirs, flaky, old]));
    let long_due = "UPDATE action_requests SET next_at=next_at-2*60*60*1000 WHERE state='failed'";
    desk.outside.place.sql(long_due);
    desk.look();
    let heard = until("a word about the wait", || failed(&news()));
    assert_eq!(heard["request"]["why"], "waits", "{heard}");
    assert_eq!(desk.wishes(), 1);
    jobs(json!([flaky, old]));
    desk.pause_over();
    desk.look();
    desk.until_asked(2, "asked");

    // A test of the content failed as well, so another try would not help and the agent hears it.
    let now = jobs(json!([
        job(JOB, "3", "failed", Some("timed_out")),
        flaky,
        old,
        job("bot/smoke", "4", "failed", None)
    ]));
    let request = &now["actions"][0]["request"];
    assert_eq!(
        (&request["why"], &request["stopped"], &request["also"]),
        (&json!("real"), &json!("real"), &json!(["bot/smoke"]))
    );
    let heard = news();
    let failed = failed(&heard).unwrap_or_else(|| panic!("{heard}"));
    assert_eq!(
        failed["request"],
        json!({"state": "failed", "why": "real", "part": JOB, "outcome": "timed_out", "also": ["bot/smoke"]})
    );
    assert_eq!(
        failed["othersWrote"]["link"], "https://ci.example/3",
        "{failed}"
    );
    assert_eq!(desk.wishes(), 2);
    desk.stop();
}

/// Somebody changes the content while the bot is at work. Its job is still about what was there, and
/// says nothing about whether the new content is fit, also once nobody wants the bot any more.
#[test]
fn a_job_is_followed_at_the_version_that_it_was_asked_for() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    let version = desk.passes()["version"].clone();
    let over = |text: &str, after: usize| {
        let files = shown(&desk.host)["shown"].clone();
        let body = json!({"text": text, "after": after, "files": files});
        let path = "/api/kinds/example%2Fswitch-file/override";
        desk.host.tap(path, &body);
    };
    let bot = json!({"format": 1, "kind": "example/switch-file", "defaults": {"actions": {"turn_off": {
        "does": "remark", "with": {"text": "/off"}, "later": {"part": JOB},
        "who": {"may": "by_itself", "when": "tested"}}}}});
    over(&bot.to_string(), 0);
    desk.look();
    allow_changes(&desk.host, &desk.artifact, &desk.task);
    desk.look();
    desk.until_asked(1, "asked");
    let none = json!({"format": 1, "kind": "example/switch-file", "defaults": {}});
    over(&none.to_string(), 1);
    desk.outside
        .change("new-menu", |switch| switch["percent"] = 50.into());
    desk.look();
    let asked_for = format!("{JOB} {} own", text(&version));
    assert_eq!(desk.follow().last(), Some(&asked_for));

    let passed = json!([{"name": JOB, "version": version, "run": "1", "state": "passed"}]);
    desk.outside
        .change("new-menu", |switch| switch["jobs"] = passed);
    let now = desk.look();
    let one = &now["actions"][0];
    assert_eq!(one["request"]["state"], "happened", "{one}");
    assert_eq!(one["request"]["happenedTo"], now["version"]);
    desk.stop();
}

/// B17: it dies at each point, and the wish is there once for each try.
#[test]
fn a_kill_at_any_point_never_asks_twice_for_one_try() {
    let dies_at = |point| move |place: &Place| Orchard::start_and_die_at(place, Some(point));
    let desk = Desk::open(with_a_bot(), dies_at("an artifact type did it"));
    desk.host
        .tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    desk.passes();

    // The bot has the wish, and nobody kept the answer.
    let desk = desk.anew(Orchard::start);
    desk.until_asked(1, "asked");
    assert_eq!(desk.wishes(), 1);

    // It waits for the bot.
    desk.host.signal("-KILL");
    desk.bot("failed");
    let desk = desk.anew(Orchard::start);
    desk.look();
    desk.until_asked(1, "failed");

    // It waits for the pause.
    desk.host.signal("-KILL");
    let desk = desk.anew(dies_at("a rule began"));
    assert_eq!(desk.wishes(), 1);
    desk.pause_over();

    // The next try began, and the bot never got its wish.
    let desk = desk.anew(Orchard::start);
    let now = desk.until_asked(2, "failed");
    assert_eq!(now["actions"][0]["state"], "did_not");
    assert_eq!(desk.wishes(), 1);
    desk.pause_over();
    desk.until_asked(3, "asked");
    assert_eq!(desk.wishes(), 2);
    desk.stop();
}

/// B20: two windows tap while a rule is about to do the same.
#[test]
fn two_taps_and_a_rule_at_once_leave_one_wish() {
    let mut hold = None;
    let desk = Desk::open(with_a_bot(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let hold = hold.unwrap();
    desk.passes();
    let tap = desk.tap();
    hold.on();
    desk.host
        .tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    hold.until_there();
    let refused = std::thread::scope(|scope| {
        let taps = [(); 2].map(|()| {
            scope.spawn(|| {
                let mut tap = tap.clone();
                tap["requestId"] = new_id().into();
                desk.host
                    .try_tap(&at(&desk.artifact, "/act"), &tap)
                    .unwrap()
            })
        });
        hold.go_on();
        taps.map(|tap| tap.join().unwrap())
    });
    for (status, why) in refused {
        assert!([409, 422].contains(&status), "{status} {why}");
    }
    let now = desk.until_asked(1, "asked");
    assert_eq!(now["actions"][0]["by"], "rule");
    assert_eq!(desk.wishes(), 1);
    desk.stop();
}

/// The artifact type calls it a request, and the owner only gives it more time.
#[test]
fn a_request_of_the_kind_holds_later_commits_whatever_the_owner_says_about_its_end() {
    let holds = |action: Value, name: &str| {
        let desk = Desk::open(with_a_bot(), Orchard::start);
        desk.says(&action);
        let now = desk.look();
        let can = now["can"].as_array().unwrap();
        let one = can.iter().find(|one| one["name"] == name);
        let one = one.unwrap_or_else(|| panic!("{now}"));
        let mut tap = desk.tap();
        tap["action"] = name.into();
        tap["shown"] = one["shown"].clone();
        let done = desk.host.tap(&at(&desk.artifact, "/act"), &tap);
        assert_eq!(done["request"]["state"], "asked", "{done}");
        let holds = desk
            .outside
            .place
            .number("SELECT holds FROM action_requests");
        desk.stop();
        holds
    };
    let sooner = json!({"turn_off": {"later": {"minutes": 5}}});
    assert_eq!(holds(sooner, "turn_off"), Some(1));
    let own = json!({"off_soon": {"title": "Off soon", "does": "turn_off"}});
    assert_eq!(holds(own, "off_soon"), Some(1));
    let line = json!({"ask_bot": {"title": "Ask the bot", "does": "remark",
        "with": {"text": "/off"}, "later": {"part": JOB}}});
    assert_eq!(holds(line, "ask_bot"), Some(0));
}

/// Only its proof names the job. A run that began since the last look belongs to somebody else.
#[test]
fn a_tap_looks_first_for_a_part_that_is_only_a_proof() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    desk.says(
        &json!({"turn_off": {"does": "remark", "with": {"text": "/off"},
        "later": {"happened": [{"part": JOB, "is": "passed"}]}}}),
    );
    let now = desk.look();
    let can = now["can"].as_array().unwrap();
    let off = can.iter().find(|one| one["name"] == "turn_off").unwrap();
    let run = json!([{"name": JOB, "version": now["version"], "run": "1", "state": "passed"}]);
    // What the tap saw stays the same but for the job.
    let mut tap = desk.tap();
    tap["shown"] = off["shown"].clone();
    desk.outside
        .change("new-menu", |switch| switch["jobs"] = run);
    let done = desk.host.tap(&at(&desk.artifact, "/act"), &tap);
    assert_eq!(done["request"]["state"], "asked", "{done}");
    let now = desk.look();
    assert_eq!(now["actions"][0]["request"]["state"], "asked", "{now}");
    desk.stop();
}

/// A page from before the project was archived does not even make Orchard look.
#[test]
fn a_tap_looks_at_nothing_in_an_archived_project() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    desk.says(
        &json!({"turn_off": {"does": "remark", "with": {"text": "/off"},
        "later": {"happened": [{"part": JOB, "is": "passed"}]}}}),
    );
    let now = desk.look();
    let can = now["can"].as_array().unwrap();
    let off = can.iter().find(|one| one["name"] == "turn_off").unwrap();
    let mut tap = desk.tap();
    tap["shown"] = off["shown"].clone();
    let path = format!("/api/projects/{}/archive", desk.project);
    let card = desk.host.get(&path);
    let seen = json!({"newest": card["newest"], "openTasks": card["openTasks"], "stops": [],
        "pullRequests": [], "waitedForBy": []});
    desk.host.tap(&path, &seen);
    let looks = desk.follow().len();
    let (_, why) = desk.host.refused(&at(&desk.artifact, "/act"), &tap);
    assert!(why.contains("You archived this project"), "{why}");
    assert_eq!((desk.follow().len(), desk.wishes()), (looks, 0));
    desk.stop();
}

#[test]
fn a_retry_without_permission_says_once_that_it_is_waiting() {
    let desk = Desk::open(with_a_bot(), Orchard::start);
    let host = &desk.host;
    host.tap(&desk.rules(), &desk.rule(json!({"when": "tested"})));
    desk.passes();
    desk.until_asked(1, "asked");
    desk.bot("failed");
    desk.look();
    let shown = desk.here();
    let link = &shown["links"][0];
    let route = format!("/api/links/{}/access", text(&link["id"]));
    host.tap(&route, &json!({"number":link["number"],"shown":link["access"]["shown"],"action":"change","allow":false}));
    let due = |minutes: u32| {
        desk.outside.place.sql(&format!(
            "UPDATE action_requests SET next_at=unixepoch()*1000-{minutes}*60000 WHERE next_at IS NOT NULL"
        ));
    };
    let told = || {
        let news = desk.look()["news"].as_array().unwrap().clone();
        let of = |one: &&Value| one["event"] == "request.failed";
        let why = |one: &Value| one["request"]["why"].clone();
        news.iter().filter(of).map(why).collect::<Vec<_>>()
    };
    due(1);
    desk.look();
    assert_eq!(told(), <[Value; 0]>::default(), "it can still come soon");
    due(61);
    until("told", || (!told().is_empty()).then_some(()));
    assert_eq!((told(), desk.wishes()), (vec![json!("waits")], 1));
    desk.stop();
}
