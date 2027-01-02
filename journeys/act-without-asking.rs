// Guards rights, tap, leaves, data: only what the owner allowed happens by itself, and once, and no token shows
// Runs with: outside
// In Orchard: yes
//! What the owner allowed beforehand happens without a tap, and nothing else does: exactly once, for
//! exactly what Orchard saw right before, and only as long as the right is there. Through the real
//! Host with the artifact type of a stranger.

mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod switch;

use std::{fs, os::unix::fs::symlink, path::Path};

use program::*;
use serde_json::{Value, json};
use switch::*;

struct Desk {
    host: Orchard,
    outside: Outside,
    project: String,
    task: String,
}

impl Desk {
    fn open(outside: Outside, start: impl FnOnce(&Place) -> Orchard) -> Self {
        let host = start(&outside.place);
        let project = host.add_project(&outside.place);
        let task = host.add_task(&project, "New menu");
        agree(&host);
        Self {
            host,
            outside,
            project,
            task,
        }
    }

    fn at(&self, what: &str) -> String {
        format!("/api/projects/{}/rules{what}", self.project)
    }

    fn rule(&self, who: &str, more: Value) -> Value {
        let there = self.host.get(&self.at(""));
        let mut rule = json!({"kindId": "example/switch-file", "action": "set_percent", "who": who,
            "conditions": [], "input": [], "shown": shown(&self.host)["shown"], "number": 0});
        for (name, value) in more.as_object().unwrap() {
            rule[name] = value.clone();
        }
        let same = |one: &&Value| {
            ["artifactId", "taskId"].map(|of| one.get(of))
                == ["artifactId", "taskId"].map(|of| rule.get(of))
        };
        let mut there = there["rules"].as_array().unwrap().iter();
        if let Some(one) = there.find(same) {
            rule["number"] = one["number"].clone();
        }
        rule
    }

    fn let_act(&self, who: &str, more: Value) -> Value {
        self.host.tap(&self.at(""), &self.rule(who, more))
    }

    /// Its test says that it passed, for the version that is there now.
    fn passes(&self, artifact: &Value) -> Value {
        let version = look(&self.host, artifact)["version"].clone();
        self.outside.change("new-menu", |switch| {
            switch["test"] = json!({"about": version, "says": "passed"});
        });
        look(&self.host, artifact)
    }

    fn until_acted(&self, artifact: &Value, times: usize) -> Value {
        until("acted", || {
            let now = self.host.get(&at(artifact, ""));
            let actions = now["actions"].as_array().unwrap();
            let ended = actions.iter().all(|one| one["state"] != "running");
            (actions.len() == times && ended).then_some(now)
        })
    }

    fn acts(&self) -> usize {
        let asked = self.outside.asked();
        asked.iter().filter(|one| *one == "act").count()
    }
}

fn if_passed(percent: u32) -> Value {
    json!({"conditions": [{"field": "test", "is": "passed"}, {"field": "state", "is": "on"}],
        "input": [{"name": "percent", "is": percent}]})
}

#[test]
fn by_itself_it_happens_once_for_what_orchard_saw_right_before() {
    let mut hold = None;
    let desk = Desk::open(Outside::new(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let (hold, host) = (hold.unwrap(), &desk.host);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let no = desk.rule(
        "by_itself",
        json!({"conditions": if_passed(50)["conditions"]}),
    );
    assert!(host.refused(&desk.at(""), &no).1.contains("Percent"));

    let there = desk.let_act("by_itself", if_passed(50));
    let says = "Orchard does “Change how many people get it” by itself, with";
    assert!(
        text(&there["rules"][0]["says"]).starts_with(says),
        "{there}"
    );
    // A stale number changes nothing.
    let mut old = desk.rule("lead", json!({}));
    old["number"] = 0.into();
    assert_eq!(host.refused(&desk.at(""), &old).0, 409);
    // Nobody knows the result of the test, and that is no yes.
    let shown = host.get(&at(&artifact, ""));
    let test = &shown["rules"][0]["conditions"][0];
    assert_eq!(test["says"], "“Test” is “passed”", "{shown}");
    assert_eq!(test.get("holds"), None, "{shown}");

    // Somebody changes it in the moment after Orchard looked.
    hold.on();
    desk.passes(&artifact);
    hold.until_there();
    desk.outside
        .change("new-menu", |switch| switch["owner"] = "Lee".into());
    hold.go_on();
    let shown = desk.until_acted(&artifact, 1);
    let one = &shown["actions"][0];
    assert_eq!(
        (&one["state"], &one["by"]),
        (&json!("refused"), &json!("rule"))
    );
    assert_eq!(desk.outside.says("new-menu")["percent"], 10);

    desk.passes(&artifact);
    let shown = desk.until_acted(&artifact, 2);
    let done = &shown["actions"][0];
    assert_eq!(
        (&done["state"], &done["decidedBy"]),
        (&json!("did"), &json!("Drew"))
    );
    assert_eq!(done["rule"], there["rules"][0]["says"]);
    assert_eq!(desk.outside.says("new-menu")["percent"], 50);
    // Its own change and that of somebody else are new versions, and no reason.
    look(host, &artifact);
    desk.outside
        .change("new-menu", |switch| switch["owner"] = "Kim".into());
    look(host, &artifact);
    // The next one is there because its test passed too.
    desk.outside
        .change("new-menu", |switch| switch["percent"] = 20.into());
    desk.passes(&artifact);
    let shown = desk.until_acted(&artifact, 3);
    assert_eq!(shown["actions"][0]["state"], "did", "{shown}");
    assert_eq!(desk.acts(), 3);
    desk.host.stop();
}

#[test]
fn a_crash_right_after_the_yes_of_a_rule_never_does_it_twice() {
    let desk = Desk::open(Outside::new(), |place| {
        Orchard::start_and_die_at(place, Some("a rule began"))
    });
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    desk.passes(&artifact);
    let Desk {
        host,
        outside,
        project,
        task,
    } = desk;
    host.died();
    assert_eq!(outside.says("new-menu")["percent"], 10);
    let host = Orchard::start(&outside.place);
    let desk = Desk {
        host,
        outside,
        project,
        task,
    };
    let shown = until("settled", || {
        let now = desk.host.get(&at(&artifact, ""));
        (now["actions"][0]["state"] == "did_not").then_some(now)
    });
    assert_eq!(shown["actions"].as_array().unwrap().len(), 1);
    look(&desk.host, &artifact);
    // A later one happens, and the one before did not happen meanwhile.
    desk.outside
        .change("new-menu", |switch| switch["owner"] = "Lee".into());
    desk.passes(&artifact);
    desk.until_acted(&artifact, 2);
    assert_eq!(desk.acts(), 1);
    desk.host.stop();
}

#[test]
fn an_agent_does_what_it_may_and_the_rest_is_a_draft() {
    let outside = Outside::new();
    outside.place.script("implement", "write a.txt One\nhang\n");
    outside.switch("other", 10, "Kim");
    let desk = Desk::open(outside, Orchard::start);
    let host = &desk.host;
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let run = host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let ask = |tool: &str, given: Value| call(&desk.outside.place, run, tool, &given).unwrap();
    let propose = |id: &Value, percent: &str| {
        let there = ask("read_artifact", json!({"artifact": id, "look": true}));
        let input = json!([{"name": "percent", "value": percent}]);
        ask(
            "propose_action",
            json!({"artifact": id, "action": "set_percent", "input": input,
                "reading": there["reading"], "why": "It went well."}),
        )
    };
    let id = &artifact["id"];
    let up_to_30 = json!({"input": [{"name": "percent", "atMost": 30}]});
    // The right of another one is none.
    host.add_lead(&desk.project);
    desk.let_act("lead", up_to_30.clone());
    assert_eq!(propose(id, "12")["state"], "asks");
    // It ends with that Lead, and does not come back with the same one.
    let was = json!({"accountId": STAND_IN, "startsItself": true});
    let off = json!({"startsItself": false, "was": was});
    let accepts = format!("/api/projects/{}/accepts", desk.project);
    assert_eq!(host.get(&accepts)["leadActs"], true);
    host.tap(&format!("/api/projects/{}/lead", desk.project), &off);
    assert_eq!(host.get(&desk.at(""))["rules"], json!([]));
    assert_eq!(host.get(&accepts)["leadActs"], false);
    let (status, why) = host.refused(&desk.at(""), &desk.rule("lead", up_to_30.clone()));
    assert!(status == 422 && why.contains("no Lead"), "{status} {why}");
    host.tap(&format!("/api/projects/{}/lead", desk.project), &was);
    assert_eq!(host.get(&desk.at(""))["rules"], json!([]));

    desk.let_act("worker", up_to_30);
    // What a worker may do is not the Lead's and stays with another one.
    assert_eq!(host.get(&accepts)["leadActs"], false);
    let done = propose(id, "20");
    assert_eq!(done["state"], "did", "{done}");
    assert_eq!(done["programSaid"], "20 % of the people get it now.");
    let shown = host.get(&at(&artifact, ""));
    let one = &shown["actions"][0];
    assert_eq!(
        (&one["by"], &one["decidedBy"]),
        (&json!("agent"), &json!("Drew"))
    );
    assert_eq!(
        one["rule"],
        "The worker of a linked task may do “Change how many people get it” without asking you, with \
         “Percent” at most 30, if “State” is “on”. Otherwise it is a draft for you."
    );
    assert_eq!(propose(id, "40")["state"], "asks", "it is too much");

    // One that the agent linked itself waits until the owner has seen it.
    let new = json!({"names": desk.outside.file("other"), "role": "Another switch"});
    let other = ask("link_artifact", new);
    assert_eq!(propose(&other["artifact"], "20")["state"], "asks");
    let theirs = host.get(&format!("/api/artifacts/{}", text(&other["artifact"])));
    let link = &theirs["links"][0];
    let mut seen = json!({"number": link["number"], "role": link["role"], "wants": []});
    let path = format!("/api/links/{}", text(&link["id"]));
    assert_eq!(host.refused(&path, &seen).0, 409);
    assert_eq!(link["worker"][0]["action"], "set_percent", "{link}");
    seen["worker"] = link["worker"].clone();
    host.tap(&path, &seen);
    assert_eq!(propose(&other["artifact"], "19")["state"], "asks");
    allow_changes(host, &theirs, &desk.task);
    assert_eq!(propose(&other["artifact"], "21")["state"], "did");

    // The artifact type says what every rule needs. Nobody chose it here, and the owner reads it.
    let there = host.get(&desk.at(""));
    let says = text(&there["rules"][0]["says"]);
    assert!(says.contains("“State” is “on”"), "{says}");
    desk.outside
        .change("other", |switch| switch["on"] = false.into());
    assert_eq!(propose(&other["artifact"], "23")["state"], "asks");
    let there = look(host, &json!({"id": other["artifact"]}));
    let own = host.tap(&at(&there, "/act"), &to(host, &there, 24));
    assert_eq!(own["state"], "did", "the owner's own tap needs none of it");

    // An exception for one artifact counts more than the choice for the project.
    let there = desk.let_act("owner", json!({"artifactId": id}));
    let mut rules = there["rules"].as_array().unwrap().iter();
    let here = rules.find(|rule| rule["artifactId"] == *id).unwrap();
    let says = "“Change how many people get it” waits for you each time for this one.";
    assert_eq!(here["says"], says);
    assert_eq!(propose(id, "22")["state"], "asks");
    assert_eq!(desk.outside.says("new-menu")["percent"], 20);
    assert_eq!(desk.acts(), 3);
    desk.host.stop();
}

/// The owner lets a rule do it, and says that such a thing always needs a person. So the rule asks them, for
/// exactly what it would have done, and says why.
#[test]
fn what_needs_a_person_waits_for_the_tap_and_the_page_says_why() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let host = &desk.host;
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    let here = format!("/api/projects/{}/needs-person", desk.project);
    let of = |all: &Value| {
        let mut all = all.as_array().unwrap().iter();
        all.find(|one| one["action"] == "outside").unwrap().clone()
    };
    let kept = host.tap(&here, &json!({"action": "outside"}));
    let number = of(&kept)["here"]["number"].clone();
    assert_eq!(of(&host.get("/api/needs-person")).get("here"), None);
    let name = host.get("/api/projects")[0]["name"].clone();
    let says = format!("Changing this always needs a person in “{}”.", text(&name));
    let rule = &host.get(&desk.at(""))["rules"][0];
    assert_eq!(rule["kept"]["says"], says, "{rule}");

    desk.passes(&artifact);
    let shown = desk.until_acted(&artifact, 1);
    let asks = &shown["actions"][0];
    assert_eq!(
        (&asks["state"], &asks["by"], &asks["why"]),
        (&json!("asks"), &json!("rule"), &json!(says))
    );
    assert_eq!(shown["kept"][0]["says"], says);
    assert_eq!(desk.acts(), 0);
    let inbox = host.get("/api/inbox").to_string();
    assert!(inbox.contains(text(&artifact["id"])), "{inbox}");

    // An old page ends nothing, and the end sends nothing.
    let end = format!("{here}/end");
    let old = json!({"number": 99, "shown": [], "lets": []});
    assert_eq!(host.refused(&end, &old).0, 409);
    let goes_on = format!("/api/needs-person/{number}/goes-on");
    assert_eq!(host.get(&goes_on), json!([]));
    host.tap(&end, &json!({"number": number, "shown": [], "lets": []}));
    look(host, &artifact);
    std::thread::sleep(std::time::Duration::from_millis(900));
    let shown = host.get(&at(&artifact, ""));
    assert_eq!(shown["actions"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&shown["actions"][0]["state"], desk.acts()),
        (&json!("asks"), 0)
    );

    // What the rule wants no more is no question any more.
    desk.outside
        .change("new-menu", |switch| switch["owner"] = "Lee".into());
    look(host, &artifact);
    until("nothing is asked", || {
        let shown = host.get(&at(&artifact, ""));
        (shown["actions"][0]["state"] == "outdated").then_some(())
    });
    desk.host.stop();
}

/// What a rule waits for can be there since the last look, and the next one by itself is a minute away.
#[test]
fn a_new_rule_and_each_look_of_an_agent_count_at_once() {
    let outside = Outside::new();
    outside.place.script("implement", "write a.txt One\nhang\n");
    let desk = Desk::open(outside, Orchard::start);
    let host = &desk.host;
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let run = host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let passes = |version: &Value| {
        desk.outside.change("new-menu", |switch| {
            switch["test"] = json!({"about": version, "says": "passed"});
        });
    };
    passes(&artifact["version"]);
    desk.let_act("by_itself", if_passed(50));
    let shown = desk.until_acted(&artifact, 1);
    assert_eq!(shown["actions"][0]["state"], "did", "{shown}");

    // It has another version now, for which no test ran.
    desk.outside
        .change("new-menu", |switch| switch["owner"] = "Lee".into());
    let there = look(host, &artifact);
    passes(&there["version"]);
    let read = json!({"artifact": artifact["id"], "look": true});
    call(&desk.outside.place, run, "read_artifact", &read).unwrap();
    desk.until_acted(&artifact, 2);
}

fn waits_for_change(host: &Orchard, task: &str, actor: &str) -> Value {
    let project = host.get("/api/projects");
    let summary = host.task(task);
    let name = text(&project[0]["name"]);
    let key = text(&summary["shortName"]);
    let title = text(&summary["title"]);
    json!([{"action":"set_percent","title":"Change how many people get it","shown":shown(host)["shown"],
        "permission":"change","taskId":task,"decision":format!("{name} · {key} “{title}” — {actor} needs Change to do “Change how many people get it”.")}])
}

/// The page says what the owner's rules let happen by itself there, and the tap is a yes to that only.
#[test]
fn a_link_is_a_yes_to_the_rules_that_its_page_named_and_to_no_other() {
    let outside = Outside::new();
    outside.place.script("implement", "write a.txt One\nhang\n");
    let desk = Desk::open(outside, Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    let file = desk.outside.file("new-menu");
    let other_task = host.add_task(&desk.project, "Old menu");
    let would = |task: &str| would_act(host, &desk.outside, "new-menu", task);
    let does = waits_for_change(host, task, "Orchard");

    // A rule for an agent lets nothing happen by itself, and an exception is only for its task.
    let nothing = json!([]);
    assert_eq!(would(task), nothing);
    desk.let_act("worker", if_passed(50));
    assert_eq!(would(task), nothing);
    desk.let_act("by_itself", if_passed(50));
    let waits = json!({"taskId": other_task, "number": 0});
    host.tap(&desk.at(""), &desk.rule("owner", waits));
    assert_eq!((would(task), would(&other_task)), (does.clone(), nothing));

    // It acts there once the pause is over, so the page says it also now.
    let project = format!("/api/projects/{}", desk.project);
    host.tap(&format!("{project}/pause"), &json!({"newest": 0}));
    assert_eq!(would(task), does);
    let on = json!({"pause": host.get("/api/projects")[0]["paused"]["number"], "starts": []});
    host.tap(&format!("{project}/go-on"), &on);

    // The page only reads it. Nobody has to look at the thing for it.
    assert_eq!(desk.outside.asked(), [""; 0]);
    assert_eq!(host.get("/api/artifacts"), json!([]));

    // The rule began after the page said that nothing happens, or did something else then.
    let mut new = to_link(&desk.outside, "new-menu", task);
    let no = "Your rules let something else happen by itself now. Look at it again.";
    let mut another = does.clone();
    another[0]["shown"] = "another".into();
    for read in [Value::Null, json!([]), another] {
        new["byItself"] = read;
        let (code, why) = host.refused("/api/artifacts", &new);
        assert_eq!((code, &*why), (409, no));
    }
    assert_eq!(host.get("/api/artifacts"), json!([]));

    // At the other task nothing would happen. So it needs no yes there.
    let there = host.tap(
        "/api/artifacts",
        &to_link(&desk.outside, "new-menu", &other_task),
    );
    desk.passes(&there);
    assert_eq!(desk.acts(), 0);

    // An agent linked it to the first one. That is the same tap, and it says the same.
    let run = host.start_phase(task, "Implement");
    let run = phase(&run, "Implement");
    let link = json!({"names": file, "role": "The switch of the menu"});
    call(&desk.outside.place, run, "link_artifact", &link).unwrap();
    let link = || {
        let there = host.get(&at(&there, ""));
        let mut links = there["links"].as_array().unwrap().iter();
        links.find(|one| one["taskId"] == *task).unwrap().clone()
    };
    let before = link();
    assert_eq!(
        (&before["confirmed"], &before["byItself"]),
        (&json!(false), &does)
    );
    let path = format!("/api/links/{}", text(&before["id"]));
    let mut yes = json!({"number": before["number"], "role": before["role"], "wants": []});
    let (code, why) = host.refused(&path, &yes);
    assert_eq!((code, &*why), (409, no));
    assert_eq!(
        (link()["confirmed"].clone(), desk.acts()),
        (json!(false), 0)
    );
    yes["byItself"] = before["byItself"].clone();
    yes["requestId"] = new_id().into();
    host.tap(&path, &yes);
    assert_eq!(desk.acts(), 0);
    allow_changes(host, &there, task);
    let now = desk.until_acted(&there, 1);
    assert_eq!(now["actions"][0]["state"], "did", "{now}");
    let confirmed = link();
    assert_eq!(confirmed.get("byItself"), None, "{confirmed}");

    // The same tap once more is no other one. And what the link is can change without any yes to rules.
    host.tap(&path, &yes);
    let role = json!({"number": confirmed["number"], "role": "Another role", "wants": []});
    host.tap(&path, &role);
}

/// One less than the page named is no reason to ask again.
#[test]
fn a_rule_that_ended_since_the_page_named_it_holds_no_link_back() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    desk.let_act("by_itself", if_passed(50));
    let mut new = to_link(&desk.outside, "new-menu", &desk.task);
    new["byItself"] = would_act(&desk.host, &desk.outside, "new-menu", &desk.task);
    assert_eq!(new["byItself"].as_array().unwrap().len(), 1);
    desk.let_act("owner", json!({}));
    let artifact = desk.host.tap("/api/artifacts", &new);
    desk.passes(&artifact);
    assert_eq!(desk.acts(), 0);
}

/// Orchard compares and then keeps the link. No rule can begin between the two.
#[test]
fn a_rule_waits_for_the_link_that_is_being_made() {
    let mut hold = None;
    let desk = Desk::open(Outside::new(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "link compared");
        hold = Some(held);
        host
    });
    let (hold, host) = (hold.unwrap(), &desk.host);
    let rule = desk.rule("by_itself", if_passed(50));
    let mut new = to_link(&desk.outside, "new-menu", &desk.task);
    new["requestId"] = new_id().into();
    hold.on();
    std::thread::scope(|scope| {
        let linked = scope.spawn(|| host.tap("/api/artifacts", &new));
        hold.until_there();
        let saved = scope.spawn(|| host.tap(&desk.at(""), &rule));
        std::thread::sleep(std::time::Duration::from_millis(700));
        let waits = !saved.is_finished();
        hold.go_on();
        linked.join().unwrap();
        saved.join().unwrap();
        assert!(waits, "the rule was saved in between");
    });
    // The same tap once more is no other one, whatever began since.
    host.tap("/api/artifacts", &new);
}

/// A page only reads this, however busy the database is.
#[test]
fn nobody_who_writes_holds_back_what_the_page_says_of_the_rules() {
    let outside = Outside::new();
    outside.place.script("implement", "write a.txt One\nhang\n");
    let desk = Desk::open(outside, Orchard::start);
    let (host, place) = (&desk.host, &desk.outside.place);
    desk.let_act("by_itself", if_passed(50));
    let run = host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let new = json!({"names": desk.outside.file("new-menu"), "role": "The switch of the menu"});
    let linked = call(place, run, "link_artifact", &new).unwrap();
    let path = format!("/api/artifacts/{}", text(&linked["artifact"]));
    let writes = std::time::Duration::from_secs(4);
    let (begun, begins) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || place.write_for(writes, &begun));
        begins.recv().unwrap();
        let there = host.get(&path);
        let would = would_act(host, &desk.outside, "new-menu", &desk.task);
        assert!(
            !writer.is_finished(),
            "a read waited for the one who writes"
        );
        assert_eq!(there["links"][0]["byItself"], would, "{there}");
        assert_eq!(would.as_array().unwrap().len(), 1);
    });
}

/// The look before an action takes a while, and everything can end meanwhile.
#[test]
fn nothing_runs_for_a_right_that_ended_during_the_look() {
    let outside = Outside::new();
    outside.place.script("implement", "write a.txt One\nhang\n");
    let mut hold = None;
    let desk = Desk::open(outside, |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let (hold, host) = (hold.unwrap(), &desk.host);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let run = host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    desk.let_act("worker", json!({}));
    let ask = |tool: &str, given: Value| call(&desk.outside.place, run, tool, &given);
    let read = json!({"artifact": artifact["id"], "look": true});
    let there = ask("read_artifact", read).unwrap();
    let wanted = json!({"artifact": artifact["id"], "action": "set_percent",
        "input": [{"name": "percent", "value": "20"}], "reading": there["reading"], "why": "It is time."});
    hold.on();
    std::thread::scope(|scope| {
        let asked = scope.spawn(|| ask("propose_action", wanted));
        hold.until_there();
        let stop = json!({"generation": run["run"]["generation"]});
        host.tap(&format!("/api/phases/{}/stop", text(&run["id"])), &stop);
        host.until(&desk.task, "Implement", |phase| {
            phase["status"] != "working"
        });
        hold.go_on();
        let _ = asked.join().unwrap();
    });
    let shown = host.get(&at(&artifact, ""));
    assert_eq!(shown["actions"][0]["state"], "asks", "{shown}");

    // The owner takes the yes to the files back.
    desk.passes(&artifact);
    hold.on();
    desk.let_act("by_itself", if_passed(50));
    hold.until_there();
    let yes_at = switch::shown(host)["yesAt"].clone();
    host.tap(&format!("{KIND}/take-back"), &json!({ "at": yes_at }));
    hold.go_on();
    let one = until("refused", || {
        let shown = host.get(&at(&artifact, ""));
        let ended = |one: &&Value| one["by"] == "rule" && one["state"] != "running";
        let mut actions = shown["actions"].as_array().unwrap().iter();
        actions.find(ended).cloned()
    });
    assert_eq!(one["state"], "refused", "{one}");
    assert!(text(&one["says"]).contains("You did not agree"), "{one}");
    assert_eq!(desk.acts(), 0);
    assert_eq!(desk.outside.says("new-menu")["percent"], 10);
}

/// A program starts by its path, so what was opened before says nothing about what runs.
#[test]
fn another_folder_in_the_place_of_a_kind_does_not_run() {
    let other = |outside: &Outside, old: &Path, new: &Path| {
        fs::create_dir(new).unwrap();
        for file in ["artifact-type.json", "main.mjs"] {
            fs::copy(old.join(file), new.join(file)).unwrap();
        }
        outside.rewrite("main.mjs", |text| {
            text.replace("function act(", "// Another one.\nfunction act(")
        });
    };
    for is_same in [false, true] {
        let mut hold = None;
        let desk = Desk::open(Outside::new(), |place| {
            let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
            hold = Some(held);
            host
        });
        let (hold, host) = (hold.unwrap(), &desk.host);
        let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
        desk.passes(&artifact);
        hold.on();
        desk.let_act("by_itself", if_passed(50));
        hold.until_there();
        let old = desk.outside.place.path("the-old-folder");
        let there = desk.outside.kind("artifact-type.json");
        let there = there.parent().unwrap();
        fs::rename(there, &old).unwrap();
        if is_same {
            symlink(&old, there).unwrap();
        } else {
            other(&desk.outside, &old, there);
        }
        hold.go_on();
        let shown = desk.until_acted(&artifact, 1);
        let one = &shown["actions"][0];
        assert_eq!(one["state"], "refused", "{one}");
        assert!(text(&one["says"]).contains("have changed"), "{one}");
        assert_eq!(desk.acts(), 0);
    }
}

/// The owner's rule is for what the worker proposes, and the draft of an artifact type stays the artifact type's.
#[test]
fn a_worker_that_wants_the_same_as_a_kind_has_its_own_draft() {
    let outside = Outside::new();
    outside.rewrite("artifact-type.json", |text| {
        text.replace("[\"result_accepted\"]", "[\"phase_started\"]")
    });
    outside.place.script("implement", "write a.txt One\nhang\n");
    let desk = Desk::open(outside, Orchard::start);
    let host = &desk.host;
    desk.outside.switch("new-menu", 50, "running");
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    desk.let_act("worker", json!({}));
    let run = host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let of_kind = desk.until_acted(&artifact, 1)["actions"][0].clone();
    assert_eq!(
        (&of_kind["by"], &of_kind["state"]),
        (&json!("kind"), &json!("asks"))
    );
    let ask = |tool: &str, given: Value| call(&desk.outside.place, run, tool, &given);
    let read = json!({"artifact": artifact["id"], "look": true});
    let there = ask("read_artifact", read).unwrap();
    let wanted = json!({"artifact": artifact["id"], "action": "set_percent",
        "input": [{"name": "percent", "value": "10"}], "reading": there["reading"], "why": "It is time."});
    let own = ask("propose_action", wanted).unwrap();
    assert_ne!(own["id"], of_kind["id"], "{own}");
    assert_eq!(own["state"], "did", "{own}");
}

#[test]
fn nobody_else_acts_between_the_look_and_the_action() {
    let mut hold = None;
    let desk = Desk::open(Outside::new(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let (hold, host) = (hold.unwrap(), &desk.host);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let shown = desk.passes(&artifact);
    hold.on();
    desk.let_act("by_itself", if_passed(50));
    hold.until_there();
    std::thread::scope(|scope| {
        let taps = scope.spawn(|| host.refused(&at(&artifact, "/act"), &to(host, &shown, 20)));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert_eq!(desk.acts(), 0, "the tap came in between");
        hold.go_on();
        assert_eq!(taps.join().unwrap().0, 409);
    });
    let shown = desk.until_acted(&artifact, 1);
    assert_eq!(shown["actions"][0]["by"], "rule", "{shown}");
    assert_eq!(desk.outside.says("new-menu")["percent"], 50);
}

/// The look that the rule itself makes is cut off, so nobody knows whether it is still right. The one
/// before that is the look at a new rule.
#[test]
fn nothing_begins_while_orchard_stops() {
    let outside = Outside::new();
    let [slow, first, here] =
        ["slow", "slow.first", "slow.here"].map(|name| outside.place.path(name));
    outside.rewrite("main.mjs", |text| {
        let waits = format!(
            "const {{ existsSync }} = await import(\"node:fs\");\n\
             if (asked.question === \"look\" && existsSync({slow})) {{\n\
             if (existsSync({first})) {{\nwriteFileSync({here}, \"\");\n\
             await new Promise((go) => setTimeout(go, 20000));\n}}\n\
             writeFileSync({first}, \"\");\n}}\nswitch (asked.question) {{",
            slow = json!(slow),
            first = json!(first),
            here = json!(here)
        );
        text.replace("switch (asked.question) {", &waits)
    });
    let desk = Desk::open(outside, Orchard::start);
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    desk.passes(&artifact);
    fs::write(&slow, "").unwrap();
    desk.let_act("by_itself", if_passed(50));
    until("looks", || here.exists().then_some(()));
    let Desk { host, outside, .. } = desk;
    host.stop();
    let rows = outside.place.rows("SELECT state FROM artifact_actions");
    assert!(rows.is_empty(), "{rows:?}");
}

/// A program can repeat its token wherever it says something.
#[test]
fn no_word_of_a_program_shows_its_token() {
    let outside = Outside::new();
    outside.rewrite("artifact-type.json", |text| {
        let token = "\"token\": [\"printf\", \"made-up-secret-12345\"], \"icon\"";
        text.replacen("\"icon\"", token, 1)
    });
    outside.rewrite("main.mjs", |text| {
        text.replace(
            "switch (asked.question) {",
            "if (asked.question === \"look\") {\n\
             const why = `The server refused ${process.env.ORCHARD_TOKEN}`;\n\
             for (const { id } of asked.artifacts) console.log(JSON.stringify({ id, unknown: why }));\n\
             console.log(JSON.stringify({ done: true }));\nprocess.exit();\n}\n\
             switch (asked.question) {",
        )
    });
    let desk = Desk::open(outside, Orchard::start);
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    assert_eq!(artifact["why"], "The server refused (a token)");
}

/// The owner puts the task aside and takes it up again. Meanwhile everything that the rule waits for came.
#[test]
fn a_rule_asks_once_for_a_task_that_came_back_until_the_owner_lets_it_act() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    let path = format!("/api/tasks/{}", desk.task);
    let shown = desk.host.task(&desk.task);
    desk.host.tap(&format!("{path}/drop"), &dropping(&shown));
    desk.passes(&artifact);
    let up = json!({"publication": approval(&shown)["publication"]});
    desk.host.tap(&format!("{path}/take-up"), &up);
    allow_changes(&desk.host, &artifact, &desk.task);

    let asks = |host: &Orchard| {
        until("asked", || {
            let rests = host.task(&desk.task)["rulesRest"].clone();
            rests.is_object().then_some(rests)
        })
    };
    let rests = asks(&desk.host);
    let because = "You took this task up again, so your rules ask you first.";
    assert_eq!(rests["because"], because, "{rests}");
    let would = &rests["then"][0];
    assert_eq!(
        (&would["artifactId"], &would["on"]),
        (&artifact["id"], &json!("new-menu"))
    );
    let page = desk.host.get(&at(&artifact, ""));
    assert_eq!(page["rulesRest"], json!([rests]));
    let question = &page["actions"][0];
    assert_eq!(
        (&question["state"], &question["by"], &question["id"]),
        (&json!("asks"), &json!("rule"), &would["id"])
    );
    let inbox = desk.host.get("/api/inbox");
    let needs = inbox["items"].as_array().unwrap().iter();
    let needs =
        needs.filter(|one| one["artifactId"] == artifact["id"] && one["section"] == "needs_you");
    assert_eq!(needs.count(), 1, "{inbox}");
    // It stays one question, also after more looks and another start of Orchard.
    look(&desk.host, &artifact);
    desk.host.stop();
    let host = Orchard::start(&desk.outside.place);
    assert_eq!(asks(&host), rests);
    look(&host, &artifact);
    let page = host.get(&at(&artifact, ""));
    assert_eq!(page["actions"].as_array().unwrap().len(), 1, "{page}");
    let asked = desk.outside.asked();
    assert!(!asked.iter().any(|one| one == "act"), "nobody tapped");
    assert_eq!(desk.outside.says("new-menu")["percent"], 10);

    let path = format!("{path}/let-rules-act");
    let named = |then: Value| json!({"tasks": [{"taskId": &desk.task, "since": rests["since"], "then": then}]});
    let (status, why) = host.refused(&path, &named(json!([])));
    assert_eq!(status, 409, "{why}");
    let task = host.tap(&path, &named(json!([would["id"]])));
    assert_eq!(task.get("rulesRest"), None);
    until("acted", || {
        (desk.outside.says("new-menu")["percent"] == 50).then_some(())
    });
    let page = until("ended", || {
        let page = host.get(&at(&artifact, ""));
        (page["actions"][0]["state"] == "did").then_some(page)
    });
    assert_eq!(page["rulesRest"], json!([]));
    host.stop();
}

impl Desk {
    /// The owner puts this task aside and takes it up again.
    fn comes_back(&self, task: &str) {
        let shown = self.host.task(task);
        let path = format!("/api/tasks/{task}");
        self.host.tap(&format!("{path}/drop"), &dropping(&shown));
        let up = json!({"publication": approval(&shown)["publication"]});
        self.host.tap(&format!("{path}/take-up"), &up);
        for one in self.host.get("/api/artifacts").as_array().unwrap() {
            if one["links"]
                .as_array()
                .unwrap()
                .iter()
                .any(|link| link["taskId"] == task)
            {
                allow_changes(&self.host, one, task);
            }
        }
    }

    /// What rules would do once they act again, if that is another list than this one.
    fn would(&self, before: &Value) -> Value {
        until("asked", || {
            let rests = self.host.task(&self.task).get("rulesRest").cloned();
            rests.filter(|rests| rests != before)
        })
    }
}

/// The rule was about to act when its task came back, so it asked instead. Nobody takes that back at once.
#[test]
fn a_question_that_came_during_a_look_stays() {
    let mut hold = None;
    let desk = Desk::open(Outside::new(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let (hold, host) = (hold.unwrap(), &desk.host);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    hold.on();
    desk.passes(&artifact);
    hold.until_there();
    desk.comes_back(&desk.task);
    hold.go_on();
    desk.would(&Value::Null);
    // The next look is after everything that this one did.
    look(host, &artifact);
    let page = host.get(&at(&artifact, ""));
    let states = page["actions"].as_array().unwrap().iter();
    let states: Vec<_> = states.map(|one| &one["state"]).collect();
    assert_eq!(states, ["asks"], "{page}");
    assert_eq!(desk.acts(), 0);
    desk.host.stop();
}

/// The no is for every task of the project. So nobody asks the source once more for one that never went.
#[test]
fn nobody_looks_again_for_what_the_owner_said_no_to() {
    let mut hold = None;
    let desk = Desk::open(Outside::new(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "rules looked at");
        hold = Some(held);
        host
    });
    let (hold, host) = (hold.unwrap(), &desk.host);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    desk.comes_back(&desk.task);
    desk.passes(&artifact);
    let asks = desk.would(&Value::Null);
    let no = format!("/api/actions/{}/decline", text(&asks["then"][0]["id"]));
    host.tap(&no, &json!({}));
    let other = host.add_task(&desk.project, "Old menu");
    link_with_changes(host, &desk.outside, "new-menu", &other);
    let looks = || {
        let asked = desk.outside.asked();
        asked.iter().filter(|one| *one == "look").count()
    };
    let before = looks();
    // Each time until a round came to its end. The first one can be from before the other task was there.
    for _ in 0..3 {
        hold.on();
        look(host, &artifact);
        hold.until_there();
        hold.go_on();
    }
    assert_eq!(looks() - before, 3, "only the owner looked");
    assert_eq!(desk.acts(), 0);
    desk.host.stop();
}

/// The tap for a list as it was on screen.
fn lets(rests: &Value) -> Value {
    let then = rests["then"].as_array().unwrap().iter();
    let then: Vec<_> = then.map(|one| &one["id"]).collect();
    json!({"tasks": [{"taskId": rests["taskId"], "since": rests["since"], "then": then}]})
}

/// Another rule asks another question, and one that did not ask yet does so before the tap counts.
#[test]
fn to_let_rules_act_counts_only_for_what_they_would_do_now() {
    let mut hold = None;
    let outside = Outside::new();
    outside.switch("old-menu", 10, "running");
    let desk = Desk::open(outside, |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let (hold, host) = (hold.unwrap(), &desk.host);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let older = link_with_changes(host, &desk.outside, "old-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    desk.comes_back(&desk.task);
    desk.passes(&artifact);
    let path = format!("/api/tasks/{}/let-rules-act", desk.task);
    let half = desk.would(&Value::Null);
    let says = |rests: &Value| text(&rests["then"][0]["changes"]).to_owned();
    assert!(says(&half).contains("50 %"), "{half}");

    desk.let_act("by_itself", if_passed(100));
    assert_eq!(host.refused(&path, &lets(&half)).0, 409);
    let all = desk.would(&half);
    assert!(says(&all).contains("100 %"), "{all}");

    let version = look(host, &older)["version"].clone();
    desk.outside.change("old-menu", |switch| {
        switch["test"] = json!({"about": version, "says": "passed"});
    });
    hold.on();
    look(host, &older);
    hold.until_there();
    std::thread::scope(|scope| {
        let tap = scope.spawn(|| host.refused(&path, &lets(&all)).0);
        std::thread::sleep(std::time::Duration::from_millis(500));
        hold.go_on();
        assert_eq!(tap.join().unwrap(), 409);
    });
    let both = desk.would(&all);
    assert_eq!(both["then"].as_array().unwrap().len(), 2, "{both}");
    assert_eq!(desk.acts(), 0, "nobody tapped");
    host.tap(&path, &lets(&both));
    for name in ["new-menu", "old-menu"] {
        until("acted", || {
            (desk.outside.says(name)["percent"] == 100).then_some(())
        });
    }
    desk.host.stop();
}

/// Nobody can read one of them when the owner lets their rules act. It can be passed already, and no list can say that. So it
/// asks for itself once it can be read.
#[test]
fn what_nobody_could_read_at_the_tap_asks_for_itself() {
    let outside = Outside::new();
    outside.switch("old-menu", 10, "running");
    let desk = Desk::open(outside, Orchard::start);
    let host = &desk.host;
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let older = link_with_changes(host, &desk.outside, "old-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    desk.comes_back(&desk.task);
    let mut switch = desk.outside.says("old-menu");
    switch["test"] = json!({"about": look(host, &older)["version"], "says": "passed"});
    let file = desk.outside.file("old-menu");
    fs::write(&file, "{").unwrap();
    assert!(look(host, &older)["why"].is_string());
    desk.passes(&artifact);
    let first = desk.would(&Value::Null);
    assert_eq!(named(&first), ["new-menu"]);
    let path = format!("/api/tasks/{}/let-rules-act", desk.task);
    host.tap(&path, &lets(&first));
    until("acted", || {
        (desk.outside.says("new-menu")["percent"] == 50).then_some(())
    });

    fs::write(&file, switch.to_string()).unwrap();
    look(host, &older);
    let second = desk.would(&Value::Null);
    assert_eq!(named(&second), ["old-menu"]);
    assert_eq!(desk.percents()[1], 10, "nobody tapped for this one");
    host.tap(&path, &lets(&second));
    until("acted there", || (desk.percents()[1] == 50).then_some(()));
    desk.host.stop();
}

impl Desk {
    fn pauses(&self) {
        let path = format!("/api/projects/{}/pause", self.project);
        let newest = self.host.get(&path)["newest"].clone();
        self.host.tap(&path, &json!({ "newest": newest }));
    }

    fn goes_on(&self) {
        let path = format!("/api/projects/{}", self.project);
        let pause = self.host.get(&format!("{path}/pause"))["newest"].clone();
        let on = json!({ "pause": pause, "starts": [] });
        self.host.tap(&format!("{path}/go-on"), &on);
    }

    fn percents(&self) -> [Value; 2] {
        ["new-menu", "old-menu"].map(|name| self.outside.says(name)["percent"].clone())
    }

    /// The test of the older one passed too.
    fn older_passes(&self, older: &Value) {
        let version = look(&self.host, older)["version"].clone();
        self.outside.change("old-menu", |switch| {
            switch["test"] = json!({"about": version, "says": "passed"});
        });
        look(&self.host, older);
    }
}

/// What would happen, each with the title of where.
fn named(rests: &Value) -> Vec<&str> {
    let then = rests["then"].as_array().unwrap().iter();
    then.map(|one| text(&one["on"])).collect()
}

/// Both tasks have one switch, and one of them has another one too. The owner sees one question for what both would do,
/// and each task says all that happens once rules act for it. What they said no to happens for neither.
#[test]
fn two_tasks_that_came_back_ask_once_and_each_names_all_that_it_would_do() {
    for says_no in [false, true] {
        let outside = Outside::new();
        outside.switch("old-menu", 10, "running");
        let desk = Desk::open(outside, Orchard::start);
        let (host, task) = (&desk.host, &desk.task);
        let other = host.add_task(&desk.project, "Other menu");
        let both = link_with_changes(host, &desk.outside, "new-menu", &other);
        link_with_changes(host, &desk.outside, "new-menu", task);
        let older = link_with_changes(host, &desk.outside, "old-menu", task);
        desk.let_act("by_itself", if_passed(50));
        desk.comes_back(&other);
        desk.comes_back(task);
        desk.passes(&both);
        let shared = desk.would(&Value::Null);
        let theirs = until("asked there", || {
            host.task(&other).get("rulesRest").cloned()
        });
        assert_eq!(shared["then"], theirs["then"], "one question");
        let page = host.get(&at(&both, ""));
        assert_eq!(page["rulesRest"].as_array().unwrap().len(), 1, "{page}");
        assert_eq!(page["actions"].as_array().unwrap().len(), 1, "{page}");
        let inbox = host.get("/api/inbox");
        let needs = inbox["items"].as_array().unwrap().iter();
        let needs = needs.filter(|one| one["artifactId"] == both["id"]);
        assert_eq!(needs.count(), 1, "{inbox}");

        if says_no {
            let id = text(&page["actions"][0]["id"]);
            host.tap(&format!("/api/actions/{id}/decline"), &json!({}));
            assert_eq!(host.task(task).get("rulesRest"), None);
            assert_eq!(host.task(&other).get("rulesRest"), None);
        }
        desk.older_passes(&older);
        let rests = until("asked for the older one", || {
            let rests = host.task(task).get("rulesRest").cloned();
            rests.filter(|rests| named(rests).contains(&"old-menu"))
        });
        let all: &[&str] = match says_no {
            true => &["old-menu"],
            false => &["new-menu", "old-menu"],
        };
        assert_eq!(named(&rests), all);
        host.tap(&format!("/api/tasks/{task}/let-rules-act"), &lets(&rests));
        let after = match says_no {
            true => [10, 50],
            false => [50, 50],
        };
        until("acted", || {
            (desk.percents()[1] == 50 && (says_no || desk.percents()[0] == 50)).then_some(())
        });
        look(host, &both);
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(desk.percents(), after);
        desk.host.stop();
    }
}

/// Nothing asks in a pause, so what passes meanwhile is on no list, and no tap can let it happen.
#[test]
fn rules_that_rest_wait_for_the_end_of_a_pause() {
    let outside = Outside::new();
    outside.switch("old-menu", 10, "running");
    let desk = Desk::open(outside, Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", task);
    let older = link_with_changes(host, &desk.outside, "old-menu", task);
    desk.let_act("by_itself", if_passed(50));
    desk.comes_back(task);
    desk.passes(&artifact);
    let before = desk.would(&Value::Null);
    desk.pauses();
    desk.older_passes(&older);
    let path = format!("/api/tasks/{task}/let-rules-act");
    assert_eq!(host.task(task).get("rulesRest"), None);
    assert_eq!(host.refused(&path, &lets(&before)).0, 409);
    let page = host.get(&at(&artifact, ""));
    assert_eq!(page["actions"][0]["state"], "asks", "a yes to this works");
    desk.goes_on();
    assert_eq!(host.refused(&path, &lets(&before)).0, 409, "one is new");
    let rests = until("asked for both", || {
        let rests = host.task(task).get("rulesRest").cloned();
        rests.filter(|rests| named(rests).len() == 2)
    });
    assert_eq!(desk.percents(), [10, 10]);
    host.tap(&path, &lets(&rests));
    until("acted", || (desk.percents() == [50, 50]).then_some(()));
    desk.host.stop();
}

/// Each project has a rule of its own, so each asks for itself.
#[test]
fn a_paused_project_keeps_no_question_of_another_one_back() {
    for says_no in [false, true] {
        two_projects_ask(says_no);
    }
}

fn two_projects_ask(says_no: bool) {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", task);
    desk.outside.place.git(&["branch", "second"]);
    let repo = desk.outside.place.repo();
    let new = json!({"name": "Second", "repo": repo, "git": repo.join(".git"), "base": "second",
        "checks": []});
    let project = text(&host.tap("/api/projects", &new)["id"]).to_owned();
    let other = host.add_task(&project, "Other menu");
    link_with_changes(host, &desk.outside, "new-menu", &other);
    desk.let_act("by_itself", if_passed(50));
    let mut rule = desk.rule("by_itself", if_passed(50));
    rule["number"] = 0.into();
    host.tap(&format!("/api/projects/{project}/rules"), &rule);
    desk.pauses();
    desk.comes_back(task);
    desk.comes_back(&other);
    desk.passes(&artifact);
    until("asked there", || {
        host.task(&other).get("rulesRest").cloned()
    });
    assert_eq!(host.task(task).get("rulesRest"), None);

    // The owner answers for one project only: the other one asks after a no too, and both questions stand at once.
    let asks = || {
        let page = host.get(&at(&artifact, ""));
        let all = page["actions"].as_array().unwrap().iter();
        let asks = all.filter(|one| one["state"] == "asks");
        asks.map(|one| text(&one["id"]).to_owned())
            .collect::<Vec<_>>()
    };
    if says_no {
        let no = format!("/api/actions/{}/decline", asks()[0]);
        host.tap(&no, &json!({}));
    }
    desk.goes_on();
    let many = if says_no { 1 } else { 2 };
    until("asked here", || host.task(task).get("rulesRest").cloned());
    assert_eq!(asks().len(), many);
    desk.host.stop();
}

/// Its program never runs again before the next yes, so nothing would happen after a tap.
#[test]
fn a_question_of_a_rule_goes_away_with_the_yes_to_its_kind() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", task);
    desk.let_act("by_itself", if_passed(50));
    desk.comes_back(task);
    desk.passes(&artifact);
    let rests = desk.would(&Value::Null);
    let back = json!({ "at": shown(host)["yesAt"] });
    host.tap(&format!("{KIND}/take-back"), &back);
    assert_eq!(host.task(task).get("rulesRest"), None);
    agree(host);
    assert_ne!(
        desk.would(&Value::Null)["then"],
        rests["then"],
        "asked anew"
    );
    assert_eq!(desk.acts(), 0);
    desk.host.stop();
}

/// Nobody has to say no to what no rule wants any more.
#[test]
fn a_question_of_a_rule_goes_away_with_the_rule() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    let artifact = link_with_changes(host, &desk.outside, "new-menu", task);
    desk.let_act("by_itself", if_passed(50));
    let shown = host.task(task);
    host.tap(&format!("/api/tasks/{task}/drop"), &dropping(&shown));
    let up = json!({"publication": approval(&shown)["publication"]});
    let back = host.tap(&format!("/api/tasks/{task}/take-up"), &up);
    assert_eq!(back.get("rulesRest"), None, "no rule would act yet");
    desk.passes(&artifact);
    let rests = || host.task(task).get("rulesRest").cloned();
    until("asked", rests);
    host.tap(&desk.at("/end"), &json!({}));
    assert_eq!(rests(), None);
    assert_eq!(desk.acts(), 0);
    desk.host.stop();
}

#[test]
fn resume_lists_a_rule_before_its_test_passes() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let host = &desk.host;
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    desk.let_act("by_itself", if_passed(50));
    let project = format!("/api/projects/{}", desk.project);
    let pause = format!("{project}/pause");
    host.tap(&pause, &json!({"newest": 0}));
    let page = host.get(&pause);
    assert_eq!(desk.acts(), 0);
    host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":page["newest"],"starts":[]}),
    );
    assert_eq!(desk.acts(), 0);
    desk.passes(&artifact);
    desk.until_acted(&artifact, 1);
    assert_eq!(desk.outside.says("new-menu")["percent"], 50);
    assert_eq!(page["actions"][0]["taskId"], desk.task, "{page}");
    assert!(
        text(&page["actions"][0]["says"]).contains("conditions"),
        "{page}"
    );
    desk.host.stop();
}

#[test]
fn a_rule_rests_in_a_pause_and_after_changed_files_and_one_tap_ends_all() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let host = &desk.host;
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    let project = format!("/api/projects/{}", desk.project);
    host.tap(&format!("{project}/pause"), &json!({"newest": 0}));
    let there = desk.let_act("by_itself", if_passed(50));
    let rests = |there: &Value| text(&there["rules"][0]["rests"]).to_owned();
    assert_eq!(rests(&there), "The project is paused.");
    let shown = desk.passes(&artifact);
    assert_eq!(rests(&shown), "The project is paused.");
    assert_eq!(shown["rules"][0]["conditions"][0]["holds"], true);

    // Another yes to the files is none to the rule.
    desk.outside
        .rewrite("main.mjs", |text| text + "\n// Another line.\n");
    agree(host);
    let on = json!({"pause": host.get("/api/projects")[0]["paused"]["number"], "starts": []});
    host.tap(&format!("{project}/go-on"), &on);
    let shown = look(host, &artifact);
    assert!(rests(&shown).contains("have changed"), "{shown}");
    assert_eq!(desk.acts(), 0);
    allow_changes(host, &shown, &desk.task);
    desk.let_act("by_itself", if_passed(50));
    desk.until_acted(&artifact, 1);
    assert_eq!(desk.outside.says("new-menu")["percent"], 50);

    let ended = host.tap(&desk.at("/end"), &json!({}));
    assert_eq!(ended["rules"], json!([]));
    desk.outside
        .change("new-menu", |switch| switch["percent"] = 5.into());
    let shown = desk.passes(&artifact);
    assert_eq!(shown["rules"], json!([]));
    host.tap(&at(&artifact, "/act"), &to(host, &shown, 7));
    assert_eq!(desk.acts(), 2, "only the owner's own one came since");
    fs::remove_file(desk.outside.file("new-menu")).unwrap();
    desk.host.stop();
}

/// The same artifact type, whose program can hear the answer to its last question. `act` is what it does then.
fn with_a_last_question(act: &str) -> Outside {
    let outside = Outside::new();
    outside.rewrite("artifact-type.json", |text| {
        text.replace("\"didIt\": true", "\"didIt\": true, \"asksBefore\": true")
    });
    outside.rewrite("main.mjs", |text| {
        text.replace(
            "const asked = JSON.parse(readFileSync(0, \"utf8\"));",
            "const { createInterface } = await import(\"node:readline\");\n\
             const lines = createInterface({ input: process.stdin })[Symbol.asyncIterator]();\n\
             const asked = JSON.parse((await lines.next()).value);",
        )
        .replace("say(act(asked));", act)
        .replace(
            "say({ done: true });",
            "say({ done: true });\nprocess.stdin.destroy();",
        )
    });
    outside
}

const ASKS_AND_ACTS: &str = "say({ mayI: true });\n\
    const answer = JSON.parse((await lines.next()).value);\n\
    say(answer.yes ? act(asked) : { refused: answer.no });";

#[test]
fn an_early_refusal_is_visible_and_counts_once() {
    let outside = with_a_last_question("say({ refused: \"The check failed.\" });");
    let desk = Desk::open(outside, Orchard::start);
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    desk.passes(&artifact);
    desk.let_act("by_itself", if_passed(50));
    let shown = desk.until_acted(&artifact, 1);
    assert_eq!(shown["actions"][0]["state"], "refused");
    assert_eq!(shown["actions"][0]["says"], "The check failed.");
    for _ in 0..2 {
        look(&desk.host, &artifact);
    }
    assert_eq!(desk.acts(), 1);
    desk.host.stop();
}

#[test]
fn stopping_orchard_before_the_last_question_is_no_refusal() {
    // The first program reads until somebody ends it. The one after the start asks at once.
    let outside = with_a_last_question(&format!(
        "if (!readFileSync(ASKED, \"utf8\").includes(\"again\")) {{\n\
               writeFileSync(ASKED, \"reads\\n\", {{ flag: \"a\" }});\n\
               await new Promise(() => setInterval(() => {{}}, 1000));\n\
             }}\n\
             {ASKS_AND_ACTS}"
    ));
    let desk = Desk::open(outside, Orchard::start);
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    desk.passes(&artifact);
    desk.let_act("by_itself", if_passed(50));
    until("read before the last question", || {
        desk.outside.asked().contains(&"reads".into()).then_some(())
    });
    let Desk {
        host,
        outside,
        project,
        task,
    } = desk;
    assert!(host.stop().success());
    assert_eq!(outside.says("new-menu")["percent"], 10);

    fs::write(outside.place.path("asked.txt"), "again\n").unwrap();
    let desk = Desk {
        host: Orchard::start(&outside.place),
        outside,
        project,
        task,
    };
    let there = desk.host.get(&at(&artifact, ""));
    let refused = |now: &Value| {
        let mut all = now["actions"].as_array().unwrap().iter();
        all.any(|one| one["state"] == "refused")
    };
    assert!(!refused(&there), "{there}");
    look(&desk.host, &artifact);
    let shown = desk.until_acted(&artifact, 1);
    assert_eq!(shown["actions"][0]["state"], "did", "{shown}");
    assert_eq!(desk.outside.says("new-menu")["percent"], 50);
    look(&desk.host, &artifact);
    desk.until_acted(&artifact, 1);
    assert_eq!(desk.acts(), 1);
    desk.host.stop();
}

#[test]
fn a_fault_of_orchard_at_the_last_question_uses_no_try() {
    let mut fails = None;
    let desk = Desk::open(with_a_last_question(ASKS_AND_ACTS), |place| {
        let (host, file) = Orchard::start_and_fail_at(place, "a rule is decided");
        fails = Some(file);
        host
    });
    let fails = fails.unwrap();
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    desk.passes(&artifact);
    fs::write(&fails, "").unwrap();
    desk.let_act("by_itself", if_passed(50));
    until("failed at the last question", || {
        (!fails.exists()).then_some(())
    });
    look(&desk.host, &artifact);
    let shown = desk.until_acted(&artifact, 1);
    assert_eq!(shown["actions"][0]["state"], "did", "{shown}");
    assert_eq!(desk.outside.says("new-menu")["percent"], 50);
    assert_eq!(desk.acts(), 2);
    desk.host.stop();
}

/// No look is due for a day, so only the end of the first one can start the second.
#[test]
fn a_pause_that_is_over_before_the_last_question_only_delays_the_rule() {
    let outside = with_a_last_question(ASKS_AND_ACTS);
    outside.rewrite("artifact-type.json", |text| {
        text.replacen("\"icon\"", "\"every\": 86400,\n  \"icon\"", 1)
    });
    let mut hold = None;
    let desk = Desk::open(outside, |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "action asks");
        hold = Some(held);
        host
    });
    let (host, hold) = (&desk.host, hold.unwrap());
    let artifact = link_with_changes(host, &desk.outside, "new-menu", &desk.task);
    desk.passes(&artifact);
    hold.on();
    desk.let_act("by_itself", if_passed(50));
    hold.until_there();
    let project = format!("/api/projects/{}", desk.project);
    host.tap(&format!("{project}/pause"), &json!({"newest": 0}));
    let pause = host.get("/api/projects")[0]["paused"]["number"].clone();
    let on = json!({"pause": pause, "starts": []});
    host.tap(&format!("{project}/go-on"), &on);
    hold.go_on();
    let shown = desk.until_acted(&artifact, 2);
    let states = [0, 1].map(|at| text(&shown["actions"][at]["state"]));
    assert_eq!(states, ["did", "outdated"], "{shown}");
    assert_eq!(desk.outside.says("new-menu")["percent"], 50);
    assert_eq!(desk.acts(), 2);
    desk.host.stop();
}

/// Rules for the Lead and the worker are named by `would` too, survive a pause, obey exceptions,
/// and travel with the tap that links the artifact.
#[test]
fn a_link_carries_the_rules_for_the_lead_and_the_worker_too() {
    let desk = Desk::open(Outside::new(), Orchard::start);
    let (host, task) = (&desk.host, &desk.task);
    let other_task = host.add_task(&desk.project, "Old menu");
    let would = |task: &str| {
        let theirs = desk.outside.file("new-menu");
        let of = format!(
            "task={task}&kind=example%2Fswitch-file&theirs={}",
            theirs.display()
        );
        host.get(&format!("/api/artifacts/would?{of}"))
    };
    let does = waits_for_change(host, task, "The worker");
    let none = json!([]);

    // A worker rule counts for the task, is blocked by an "Only me" task exception, and still counts while paused.
    desk.let_act("worker", json!({}));
    let waits = json!({"taskId": other_task, "number": 0});
    host.tap(&desk.at(""), &desk.rule("owner", waits));
    assert_eq!(
        would(task),
        json!({"byItself": none, "lead": none, "worker": does})
    );
    assert_eq!(
        would(&other_task),
        json!({"byItself": none, "lead": none, "worker": none})
    );

    let project = format!("/api/projects/{}", desk.project);
    host.tap(&format!("{project}/pause"), &json!({"newest": 0}));
    assert_eq!(would(task)["worker"], does);
    let on = json!({"pause": host.get("/api/projects")[0]["paused"]["number"], "starts": []});
    host.tap(&format!("{project}/go-on"), &on);

    // Without the worker rule on the tap, or with a stale one, the Host refuses with 409.
    let mut new = to_link(&desk.outside, "new-menu", task);
    let no = "Your rules let an agent do something else now. Look at it again.";
    let mut stale = does.clone();
    stale[0]["shown"] = "other".into();
    for read in [Value::Null, json!([]), stale] {
        new["worker"] = read;
        let (code, why) = host.refused("/api/artifacts", &new);
        assert_eq!((code, &*why), (409, no));
    }
    assert_eq!(host.get("/api/artifacts"), json!([]));

    // Switching from worker to Lead is a different right: sending only `worker` is refused, sending `lead` succeeds.
    host.add_lead(&desk.project);
    desk.let_act("lead", json!({}));
    let does = waits_for_change(host, task, "The Lead");
    assert_eq!(
        would(task),
        json!({"byItself": none, "lead": does, "worker": none})
    );
    new["worker"] = does.clone();
    let (code, why) = host.refused("/api/artifacts", &new);
    assert_eq!((code, &*why), (409, no));

    // One fewer right than the page named holds no link back.
    new["lead"] = does.clone();
    new["worker"] = none.clone();
    desk.let_act("owner", json!({}));
    let linked = host.tap("/api/artifacts", &new);
    assert!(linked["id"].is_string(), "{linked}");

    // For an artifact Orchard already knows, a rule or "Only me" exception scoped to that artifact
    // alone counts when linking it to a second task of the project.
    let second_task = host.add_task(&desk.project, "Second menu");
    let artifact_id = linked["id"].clone();
    let does = waits_for_change(host, &second_task, "The worker");
    desk.let_act("worker", json!({"artifactId": artifact_id}));
    assert_eq!(
        would(&second_task),
        json!({"byItself": none, "lead": none, "worker": does})
    );
    let mut second = to_link(&desk.outside, "new-menu", &second_task);
    let (code, why) = host.refused("/api/artifacts", &second);
    assert_eq!((code, &*why), (409, no));

    // A wider project worker rule is hidden by an "Only me" exception on this artifact alone.
    desk.let_act("worker", json!({}));
    desk.let_act("owner", json!({"artifactId": artifact_id}));
    assert_eq!(
        would(&second_task),
        json!({"byItself": none, "lead": none, "worker": none})
    );
    second["worker"] = none;
    let linked_again = host.tap("/api/artifacts", &second);
    assert_eq!(linked_again["id"], artifact_id, "{linked_again}");
    desk.host.stop();
}

#[test]
fn unlink_during_the_last_look_and_restart_never_revives_permission() {
    let mut hold = None;
    let desk = Desk::open(Outside::new(), |place| {
        let (host, held) = Orchard::start_and_hold_at(place, "looked for a rule");
        hold = Some(held);
        host
    });
    let hold = hold.unwrap();
    let artifact = link_with_changes(&desk.host, &desk.outside, "new-menu", &desk.task);
    let old = &artifact["links"][0];
    desk.let_act("by_itself", if_passed(50));
    hold.on();
    desk.passes(&artifact);
    hold.until_there();
    let path = format!("/api/links/{}", text(&old["id"]));
    desk.host
        .tap(&format!("{path}/unlink"), &json!({"number":old["number"]}));
    hold.go_on();
    desk.host.stop();
    let host = Orchard::start(&desk.outside.place);
    let again = link(&host, &desk.outside, "new-menu", &desk.task);
    let new = &again["links"][0];
    assert_ne!(new["id"], old["id"]);
    assert_eq!(new["access"]["change"], false);
    let stale = json!({"number":old["number"],"shown":old["access"]["shown"],"action":"change","allow":true});
    assert_eq!(host.refused(&format!("{path}/access"), &stale).0, 404);
    let shown = look(&host, &again);
    assert_eq!(shown["rules"][0]["missing"], "change");
    assert_eq!(desk.outside.says("new-menu")["percent"], 10);
    allow_changes(&host, &again, &desk.task);
    until("allowed again", || {
        (desk.outside.says("new-menu")["percent"] == 50).then_some(())
    });
    host.stop();
}

#[test]
fn bringing_work_back_and_approving_again_only_grant_the_ticks_on_that_tap() {
    let outside = Outside::new();
    outside.place.script("implement", "write menu.txt Lunch\ncall take_messages {}\ncall finish_phase {\"summary\":\"Lunch\",\"gaps\":[],\"handled\":\"$ids\"}\nfinish\n");
    let host = Orchard::start(&outside.place);
    let task = a_task(&host, &outside);
    agree(&host);
    let artifact = link_with_changes(&host, &outside, "new-menu", &task);
    let path = format!("/api/tasks/{task}");
    host.start_phase(&task, "Implement");
    host.until_checked(&task, "Implement");
    let rest = host.accept(&task, "Implement", true)["rest"].clone();
    let left = host.tap(&format!("{path}/leave-out"), &json!({"rest":rest}));
    let back = format!("{path}/bring-back");
    let current = || host.get(&at(&artifact, ""))["links"][0]["access"]["change"].clone();
    let proposed = |task: &Value| {
        let one = &task["artifacts"][0];
        let mut choice = one["proposal"].clone();
        assert_eq!(choice["change"], true, "{one}");
        choice["linkId"] = one["linkId"].clone();
        choice
    };
    let choice = proposed(&left);
    assert!(current().is_null());
    let mut body = json!({"leftOut":left["leftOut"]["id"]});
    assert_eq!(host.refused(&back, &body).0, 409);
    body["access"] = json!([choice]);
    let again = host.tap(&back, &body);
    assert_eq!(current(), true);
    let approval_path = format!("{path}/approve");
    let mut yes = approval(&again);
    yes["access"] = json!([choice]);
    assert_eq!(host.refused(&approval_path, &yes).0, 409);
    let mut now = proposed(&again);
    now["change"] = false.into();
    yes["access"] = json!([now]);
    host.tap(&approval_path, &yes);
    assert_eq!(current(), false);
    host.stop();
}

#[test]
fn a_link_can_only_be_granted_in_or_after_the_first_approval() {
    let outside = Outside::new();
    let host = Orchard::start(&outside.place);
    let project = host.add_project(&outside.place);
    let task = host.draft_task(&project, "First approval", SMALL_CHANGE, DESIGN);
    agree(&host);
    let artifact = link(&host, &outside, "new-menu", &task);
    let one = &artifact["links"][0];
    assert!(one.get("access").is_none(), "{one}");
    let read = host.task(&task);
    let mut yes = approval(&read);
    let offer = &mut yes["access"][0];
    assert_eq!(offer["change"], false);
    let route = format!("/api/links/{}/access", text(&one["id"]));
    let first =
        json!({"number":one["number"],"shown":offer["shown"],"action":"change","allow":true});
    assert_eq!(host.refused(&route, &first).0, 409);
    offer["change"] = true.into();
    host.tap(&format!("/api/tasks/{task}/approve"), &yes);
    assert_eq!(
        host.get(&at(&artifact, ""))["links"][0]["access"]["change"],
        true
    );
    host.stop();
}
