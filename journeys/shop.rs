//! A shop with a flag in a file, a number in another one, and a small artifact type that says what runs there.
//! Whoever uses it turns the clock.
#![allow(dead_code)] // Each journey uses its own part of this.

use std::{
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::Write as _,
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use orchard_core::moment::moment;
use serde_json::{Value, json};

use crate::{places::*, program::*};

pub const FLAG: &str = "orchard/flag-file";
pub const NUMBER: &str = "orchard/number-file";
pub const LOG: &str = "orchard/log-file";
pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;
pub const OFTEN: (&str, &str) = ("ORCHARD_LIMITS", "look around=200");
/// How often the made-up shop writes its number down.
pub const APART: i64 = 5 * MINUTE;
/// How often it writes into its log, if it has one.
const LOGS_APART: i64 = 45 * MINUTE;

/// The shop outside of Orchard, and the task that brings its new menu.
pub struct Shop {
    pub place: Place,
    folder: PathBuf,
}

pub fn agree(host: &Orchard, kind: &str) {
    let all = host.get("/api/kinds");
    let mut all = all["attached"].as_array().unwrap().iter();
    let shown = all.find(|one| one["id"] == kind).expect("it is there");
    let to = format!("/api/kinds/{}/agree", kind.replace('/', "%2F"));
    host.tap(&to, &json!({ "shown": shown["shown"] }));
}

impl Shop {
    pub fn new() -> Self {
        Self::at(Place::new())
    }

    pub fn at(place: Place) -> Self {
        add_places(&place);
        let folder = place.path("").canonicalize().unwrap();
        let shop = Self { place, folder };
        let flags = json!({ "flags": { "menu": {
            "state": "DISABLED", "variants": { "new": true, "classic": false },
            "defaultVariant": "classic",
            "targeting": { "fractional": [{ "var": "targetingKey" }, ["new", 0], ["classic", 100]] },
        }, "banner": { "state": "DISABLED", "variants": { "a": 1 }, "defaultVariant": "a" }}});
        fs::write(shop.path("flags.json"), flags.to_string()).unwrap();
        fs::write(shop.path("errors.jsonl"), "").unwrap();
        shop.runs(&[]);
        shop
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    pub fn design(&self) -> String {
        let at = |name| self.path(name).display().to_string();
        format!(
            "# A new menu\n\n## Outcome\n\nPeople see the new menu.\n\n\
             ## Approach\n\nShow it behind the menu flag.\n\n## Scope\n\nNavigation only.\n\n\
             ## Acceptance\n\n- The old menu returns with the flag off.\n\n## Rollout\n\n```rollout\nflag: {}#menu\nwith: variant = new\nneeds: this change\n\
             runs in: {}\nsteps: 10% for 24 hours, 100% for 24 hours\n\
             watch: {}, good up to 0.1, off from 0.2, at least 500\n\
             if a number turns bad: turn it off\noff is enough: yes\n\
             clean up: 14 days after everyone has it\n```\n",
            at("flags.json"),
            at("shop.json"),
            at("errors.jsonl"),
        )
    }

    pub fn runs(&self, has: &[&str]) {
        let says = json!({ "version": "release 7", "has": has });
        fs::write(self.path("shop.json"), says.to_string()).unwrap();
    }

    pub fn turned(&self) -> i64 {
        let turned = fs::read_to_string(self.place.scripts().join("clock"));
        turned.map_or(0, |text| text.parse().unwrap())
    }

    pub fn now(&self) -> i64 {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        i64::try_from(now.as_millis()).unwrap() + self.turned()
    }

    /// Time passes. The shop measures all the while, and this is what it finds.
    pub fn passes(&self, by: i64, value: f64) {
        let now = self.now();
        let mut lines = fs::read_to_string(self.path("errors.jsonl")).unwrap();
        let mut at = now;
        while at <= now + by {
            let time = moment(at);
            writeln!(lines, r#"{{"time":"{time}","value":{value},"count":120}}"#).unwrap();
            at += APART;
        }
        fs::write(self.path("errors.jsonl"), lines).unwrap();
        let mut at = now;
        while self.path("shop.log").exists() && at <= now + by {
            self.logs_at(at, "GET /menu 200");
            at += LOGS_APART;
        }
        self.waits(by);
    }

    /// Time passes, and nothing is measured any more.
    pub fn waits(&self, by: i64) {
        let turned = self.turned() + by;
        fs::write(self.place.scripts().join("clock"), turned.to_string()).unwrap();
    }

    pub fn logs_at(&self, at: i64, words: &str) {
        let mut options = OpenOptions::new();
        let options = options.create(true).append(true);
        let mut file = options.open(self.path("shop.log")).unwrap();
        writeln!(file, "{} {words}", moment(at)).unwrap();
    }

    /// Whether it is on, and for how many of a hundred.
    pub fn flag(&self) -> (bool, i64) {
        let all: Value =
            serde_json::from_slice(&fs::read(self.path("flags.json")).unwrap()).unwrap();
        let menu = &all["flags"]["menu"];
        let share = &menu["targeting"]["fractional"][1];
        assert_eq!(share[0], "new", "{all}");
        (menu["state"] == "ENABLED", share[1].as_i64().unwrap())
    }

    pub fn host(&self) -> Orchard {
        Orchard::start_as(&self.place, Some(OFTEN))
    }

    pub fn host_with(&self, more: &[(&str, &str)]) -> Orchard {
        let program = PathBuf::from(env!("CARGO_BIN_EXE_orchard"))
            .canonicalize()
            .unwrap();
        let all = [&[OFTEN], more].concat();
        Orchard::start_with(&program, &self.place, &all)
    }

    /// The task with everything that its design names, not approved yet.
    pub fn task(&self, host: &Orchard) -> String {
        self.task_of(host, SMALL_CHANGE)
    }

    pub fn task_of(&self, host: &Orchard, workflow: &str) -> String {
        for kind in [FLAG, NUMBER, PLACE] {
            agree(host, kind);
        }
        let project = host.add_project(&self.place);
        let task = json!({
            "title": "A new menu", "outcome": "People see the new menu.", "workflow": workflow,
            "fingerprint": host.fingerprint(workflow), "design": self.design(),
        });
        let task = host.tap(&format!("/api/projects/{project}/tasks"), &task);
        text(&task["id"]).into()
    }

    pub fn link(&self, host: &Orchard, kind: &str, name: &str, task: &str) -> String {
        let text_of = self.path(name).display().to_string().replace('#', "%23");
        let found = host.get(&format!("/api/artifacts/find?text={text_of}"));
        let one = &found["found"][0];
        assert_eq!(one["kindId"], kind, "{found}");
        let link = json!({ "kindId": kind, "theirs": one["theirs"], "taskId": task,
            "role": "What it needs", "wants": [] });
        text(&host.tap("/api/artifacts", &link)["id"]).into()
    }

    pub fn link_all(&self, host: &Orchard, task: &str) {
        self.link(host, FLAG, "flags.json#menu", task);
        self.link(host, PLACE, "shop.json", task);
        self.link(host, NUMBER, "errors.jsonl", task);
    }

    /// Its change is merged, and this is the commit of that.
    pub fn merged(&self, task: &str) {
        self.place.merged(task, "c1");
        self.runs(&["c1"]);
    }

    /// How often anything was asked to move the flag.
    pub fn moves(&self) -> Vec<String> {
        self.place.rows(
            "SELECT m.becomes||' '||x.state FROM rollout_moves m
            JOIN artifact_actions x ON x.space=m.space AND x.id=m.action WHERE m.number>0 ORDER BY m.rowid",
        )
    }
}

/// The design with a log, which is linked. Nobody approved it yet.
pub fn with_logs(shop: &Shop, host: &Orchard) -> (String, String) {
    with_logs_from(shop, host, LOG)
}

pub fn with_logs_from(shop: &Shop, host: &Orchard, kind: &str) -> (String, String) {
    host.allow_spending();
    agree(host, kind);
    shop.logs_at(shop.now() - MINUTE, "The shop opens");
    let task = shop.task(host);
    let log = format!(
        "50% for 24 hours, 100% for 24 hours\nlogs: {}, at most 3 reads, ask me after 2 hours",
        shop.path("shop.log").display()
    );
    let text = shop.design().replace("100% for 24 hours", &log);
    let new = json!({ "after": 1, "text": text });
    host.tap(&format!("/api/tasks/{task}/design"), &new);
    shop.link_all(host, &task);
    let log = shop.link(host, kind, "shop.log", &task);
    (task, log)
}

pub fn read_plans(task: &Value) -> Value {
    let plans = task["rolloutPlans"]["plans"].as_array().unwrap().iter();
    plans
        .map(|plan| {
            assert_eq!(plan["missing"], json!([]), "{plan}");
            let mut read = json!({ "says": plan["says"], "shown": plan["shown"] });
            if let Some(before) = plan.get("before") {
                read["before"] = before.clone();
            }
            read
        })
        .collect()
}

/// The owner approves the design, and that Orchard moves the flag as the page says it.
pub fn approve(host: &Orchard, task: &str) {
    let shown = host.task(task);
    let mut body = approval(&shown);
    body["rollouts"] = read_plans(&shown);
    host.tap(&format!("/api/tasks/{task}/approve"), &body);
}

pub fn rollout(host: &Orchard, task: &str) -> Value {
    host.task(task)["rollouts"][0].clone()
}

/// Until the file shows this share, and the page a rollout that goes on. The time of a step begins only
/// once Orchard has seen its move, so whoever turns the clock before that turns it for the step before.
pub fn until_share(shop: &Shop, host: &Orchard, task: &str, share: i64) -> Value {
    until_seen(host, task, |one| {
        // The file can change after we read the page, so the page has to name the share too.
        // After another approval there is no move yet: only `false` says that one is under way.
        one["state"] == "opens"
            && one["share"] == format!("{share}%")
            && one["moves"][0]["seen"] != false
            && shop.flag() == (true, share)
    })
}

pub fn until_seen(host: &Orchard, task: &str, wanted: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let one = rollout(host, task);
        if wanted(&one) {
            return one;
        }
        assert!(Instant::now() < end, "it stays so: {one}");
        sleep(Duration::from_millis(50));
    }
}

pub fn until_state(host: &Orchard, task: &str, state: &str) -> Value {
    until_seen(host, task, |one| one["state"] == state)
}

pub fn taps(host: &Orchard, rollout: &Value, does: &str) -> Value {
    host.tap(&flag_path(rollout), &tap_on(rollout, does))
}

pub fn flag_path(rollout: &Value) -> String {
    format!("/api/rollouts/{}", text(&rollout["id"]))
}

/// What the page sends if this is on screen.
pub fn tap_on(rollout: &Value, does: &str) -> Value {
    let mut body = json!({ "does": does });
    if !["pause", "off"].contains(&does) {
        body["shown"] = rollout["shown"].clone();
    }
    if does == "yes" {
        body["asks"] = rollout["asks"]["id"].clone();
    }
    body
}

pub fn waits_for_owner(host: &Orchard) -> Vec<String> {
    let inbox = host.get("/api/inbox");
    let all = inbox["items"].as_array().unwrap().iter();
    let all = all.filter(|item| item["kind"] == "rollout");
    all.map(|item| text(&item["detail"]).to_owned()).collect()
}
