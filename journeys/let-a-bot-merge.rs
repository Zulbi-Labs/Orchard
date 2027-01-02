// Guards rights, data: who may ask a bot to merge, and that it is asked once
// Runs with: slow rights
// In Orchard: no, A local port
//! In some repositories nobody merges but a bot. The demo has one, with the real program for
//! pull requests and a stand-in for GitHub. The owner only adds the pull requests to a task.

mod program;

use std::{
    fs,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant, SystemTime},
};

use program::Orchard;
use serde_json::{Value, json};

const TASK: &str = "Show free places before signing in";
/// One of the demo itself, where somebody merges with a tap.
const ELSEWHERE: &str = "github.com/ridgeline/web/pull/212";

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("no text: {value}"))
}

fn until<T>(what: &str, mut is: impl FnMut() -> Result<T, Value>) -> T {
    let began = Instant::now();
    loop {
        match is() {
            Ok(done) => return done,
            Err(now) => assert!(began.elapsed().as_secs() < 60, "not {what}: {now}"),
        }
        sleep(Duration::from_millis(100));
    }
}

#[test]
fn the_demo_fills_on_the_normal_worker_stack() {
    assert!(Doors::demo().host.stop().success());
}

struct Doors {
    host: Orchard,
    task: String,
}

impl Doors {
    fn demo() -> Self {
        Self::with(Orchard::demo())
    }

    fn with(host: Orchard) -> Self {
        // The artifact types are there once the demo linked its flag.
        let task = until("a full demo", || {
            let projects = host.get("/api/projects");
            let Some(id) = projects[0]["id"].as_str() else {
                return Err(projects);
            };
            let tasks = host.get(&format!("/api/projects/{id}/tasks"));
            let mut all = tasks.as_array().unwrap().iter();
            let task = all.find(|task| task["title"] == TASK);
            let id = task.map(|task| text(&task["id"]).to_owned());
            let linked = |id: &String| host.task(id)["artifacts"].as_array().unwrap().len() == 1;
            id.filter(linked).ok_or(tasks)
        });
        Self { host, task }
    }

    /// What can happen by itself at what was found, as the page says it before the link.
    fn would(&self, one: &Value) -> Value {
        let (task, theirs) = (&self.task, text(&one["theirs"]));
        let mut of = format!("task={task}&kind=orchard%2Fpull-request&theirs={theirs}");
        if let Some(place) = one["place"].as_str() {
            of += &format!("&place={place}");
        }
        self.host.get(&format!("/api/artifacts/would?{of}"))
    }

    /// Pastes the link and adds what it is to the task, as on the page.
    fn add(&self, number: u32) -> String {
        let link = format!("https://github.com/ridgeline/doors/pull/{number}");
        let found = self.host.get(&format!("/api/artifacts/find?text={link}"));
        let one = &found["found"][0];
        let link = json!({"kindId": one["kindId"], "theirs": one["theirs"], "taskId": self.task,
            "role": "The door reader for this", "wants": [],
            "place": one["place"], "byItself": self.would(one)["byItself"]});
        let artifact = self.host.tap("/api/artifacts", &link);
        format!("/api/artifacts/{}", text(&artifact["id"]))
    }

    /// Looks until its newest request is like this. Each look lets the bot's job go on.
    fn look_until(&self, at: &str, what: &str, is: impl Fn(&Value) -> bool) -> Value {
        until(what, || {
            let now = self.host.get(at);
            let mut merges = now["actions"].as_array().unwrap().iter();
            let newest = merges.find(|one| one["action"] == "merge");
            if is(newest.map_or(&Value::Null, |one| &one["request"])) {
                return Ok(now);
            }
            self.host.tap(&format!("{at}/look"), &json!({}));
            Err(now)
        })
    }

    /// What lies in the folder of the demo, beside its project.
    fn file(&self, name: &str) -> PathBuf {
        let repo = self.host.get("/api/projects")[0]["repo"].clone();
        Path::new(text(&repo)).with_file_name(name)
    }

    fn lines(&self, number: u32) -> Vec<Value> {
        let said = fs::read(self.file("bot.json")).unwrap();
        let mut said: Value = serde_json::from_slice(&said).unwrap();
        let comments = said[number.to_string()]["comments"].take();
        serde_json::from_value(comments).unwrap()
    }

    /// What was written there for the bots, without the mark of Orchard.
    fn orders(&self, number: u32) -> Vec<String> {
        let lines = self.lines(number).into_iter();
        let first = |line: Value| text(&line["body"]).lines().next().unwrap().to_owned();
        lines.map(first).collect()
    }

    /// What Mira sets there. The programs read and write the same file, one after another.
    fn labels(&self, number: u32, labels: &[&str]) {
        self.at_source(number, labels, false);
    }

    fn at_source(&self, number: u32, labels: &[&str], queued: bool) {
        self.change_at(number, |one| {
            one["labels"] = json!(labels);
            one["queued"] = json!(queued);
        });
    }

    fn change_at(&self, number: u32, change: impl FnOnce(&mut Value)) {
        let taken = self.file("bot.json.taken");
        until("the file for itself", || {
            fs::create_dir(&taken).map_err(|error| json!(error.to_string()))
        });
        let file = self.file("bot.json");
        let mut all: Value = match fs::read(&file) {
            Ok(said) => serde_json::from_slice(&said).unwrap(),
            Err(_) => {
                let none = json!({"comments": [], "jobs": []});
                json!({"41": none, "42": none, "43": none, "44": none})
            }
        };
        change(&mut all[number.to_string()]);
        fs::write(file, all.to_string()).unwrap();
        fs::remove_dir(taken).unwrap();
    }

    /// The owner's yes to the merge, as the page would send it now.
    fn yes(&self, at: &str) -> Value {
        let now = self.host.get(at);
        let mut can = now["can"].as_array().unwrap().iter();
        let merge = can.find(|one| one["name"] == "merge").unwrap();
        json!({"action": "merge", "input": [], "version": now["version"], "reading": now["reading"],
            "shown": merge["shown"]})
    }

    fn pause_over(&self) {
        use sqlx::{ConnectOptions, sqlite::SqliteConnectOptions};
        let database = self.file("data").join("private/orchard.db");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let options = SqliteConnectOptions::new().filename(database);
            let mut database = options.connect().await.unwrap();
            let change = "UPDATE action_requests SET next_at=unixepoch()*1000+1000 WHERE next_at IS NOT NULL";
            let done = sqlx::query(change).execute(&mut database).await.unwrap();
            assert_eq!(done.rows_affected(), 1);
        });
    }
}

#[test]
fn a_delayed_503_with_a_visible_comment_never_orders_a_second_merge() {
    one_order_after_a_lost_answer(41);
}

#[test]
fn a_delayed_503_without_a_visible_comment_never_orders_a_second_merge() {
    one_order_after_a_lost_answer(42);
}

fn one_order_after_a_lost_answer(number: u32) {
    let doors = Doors::demo();
    let kind = doors.file("artifact-types").join("pull-request");
    // Keep the demo's reads. Exercise the real writer with a gateway that loses the
    // answer after recording the comment, before the bot has posted a job.
    let github = kind.join("github.mjs");
    fs::rename(&github, kind.join("demo-github.mjs")).unwrap();
    fs::write(
        kind.join("writer.mjs"),
        include_str!("../artifact-types/pull-request/github.mjs"),
    )
    .unwrap();
    let bot = kind.join("bot.mjs");
    let source = fs::read_to_string(&bot).unwrap();
    fs::write(
        &bot,
        source.replace("if (order.test(body.body))", "if (false)"),
    )
    .unwrap();
    fs::write(
        github,
        r#"
export { signedIn, signIn, textOf } from "./demo-github.mjs";
import * as demo from "./demo-github.mjs";
export async function graphql(...args) {
  const data = await demo.graphql(...args);
  if (data.node?.number === 42) data.node.comments.nodes = [];
  return data;
}
process.env.ORCHARD_TOKEN = "stand-in";
globalThis.fetch = async (url, { method, body }) => {
  await demo.send("github.com", method, new URL(url).pathname, JSON.parse(body));
  return Response.json({}, { status: 503, headers: { "retry-after": "1" } });
};
const writer = await import("./writer.mjs");
export const Refused = writer.Refused;
export const send = (host, method, ...rest) =>
  (method === "GET" ? demo : writer).send(host, method, ...rest);
"#,
    )
    .unwrap();
    let all = doors.host.get("/api/kinds");
    let kind = all["attached"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["id"] == "orchard/pull-request")
        .unwrap();
    let agreed = doors.host.tap(
        "/api/kinds/orchard%2Fpull-request/agree",
        &json!({"shown": kind["shown"], "override": kind["override"]["number"]}),
    );
    // Approving the replacement writer leaves the bot's standing rule paused.
    let reader = agreed["attached"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["id"] == "orchard/pull-request")
        .unwrap();
    let rules = &reader["override"];
    assert_eq!(rules["rests"][0]["at"], "Rules");
    doors.host.tap(
        "/api/kinds/orchard%2Fpull-request/override",
        &json!({"text": rules["text"], "after": rules["number"], "files": reader["shown"]}),
    );
    let at = doors.add(number);
    let settled = |now: &Value| {
        matches!(
            now["actions"][0]["state"].as_str(),
            Some("asked" | "did" | "unsure" | "refused")
        )
    };
    let first = until("the first answer", || {
        let now = doors.host.get(&at);
        if settled(&now) {
            return Ok(now);
        }
        doors.host.tap(&format!("{at}/look"), &json!({}));
        Err(now["actions"].clone())
    });
    assert_eq!(doors.orders(number), ["/merge"]);
    if first["actions"][0]["request"]["nextAt"].is_string() {
        doors.pause_over();
    }
    sleep(Duration::from_secs(2));
    for _ in 0..3 {
        doors.host.tap(&format!("{at}/look"), &json!({}));
    }
    assert_eq!(doors.orders(number), ["/merge"], "{}", first["actions"][0]);
    assert_eq!(
        first["actions"][0]["state"],
        if number == 41 { "asked" } else { "unsure" }
    );
}

#[test]
fn the_bot_merges_after_a_fault_of_the_machines_and_the_task_hears_of_a_real_failure() {
    let doors = Doors::demo();
    // The link says where it is, so the page names what the owner let happen there, and nothing of others.
    let titles = |one: &Value| -> Vec<String> {
        let all = doors.would(one)["byItself"].take();
        let all = all.as_array().unwrap().iter();
        all.map(|one| text(&one["title"]).to_owned()).collect()
    };
    let find = |link: &str| {
        let of = format!("/api/artifacts/find?text=https://github.com/{link}");
        doors.host.get(&of)["found"][0].clone()
    };
    let mut found = find("ridgeline/doors/pull/41");
    let both = ["Merge with the bot", "Run CI"];
    assert_eq!(found["place"], "github.com/ridgeline/doors");
    assert_eq!(titles(&found), both);
    let unread = json!({"kindId": found["kindId"], "theirs": found["theirs"], "taskId": doors.task,
        "place": found["place"], "role": "The door reader for this", "wants": []});
    let (code, why) = doors.host.refused("/api/artifacts", &unread);
    let no = "Your rules let something else happen by itself now. Look at it again.";
    assert_eq!((code, &*why), (409, no));
    // One of the demo itself, and a new one at the same place. Nothing of Doors can happen there.
    let one = find(ELSEWHERE.strip_prefix("github.com/").unwrap());
    assert!(one["artifactId"].is_string(), "{one}");
    assert_eq!(titles(&one), [""; 0]);
    let new = json!({"theirs": "github.com/new", "place": one["place"]});
    assert_eq!(titles(&new), [""; 0]);
    // Without a place it can be at any of them.
    found.as_object_mut().unwrap().remove("place");
    assert_eq!(titles(&found), both);
    let (flaky, real) = (doors.add(41), doors.add(42));

    // Only the machines failed. Nobody is asked, and Orchard says when it asks again.
    let failed = |request: &Value| request["state"] == "failed";
    let now = doors.look_until(&flaky, "a job that ran out of time", failed);
    let first = &now["actions"][0];
    assert_eq!(first["title"], "Merge with the bot");
    let request = &first["request"];
    assert_eq!(
        (&first["state"], &request["why"], &request["outcome"]),
        (&json!("asked"), &json!("flaky"), &json!("timed_out"))
    );
    assert!(request["nextAt"].is_string(), "{request}");
    doors.pause_over();
    let happened = |request: &Value| request["state"] == "happened";
    let now = doors.look_until(&flaky, "merged", happened);
    let tries = now["actions"][0]["request"]["tries"].as_array().unwrap();
    assert_eq!((tries.len(), doors.lines(41).len()), (2, 2), "{now}");
    let line = doors.lines(41)[0]["body"].clone();
    assert!(text(&line).starts_with("/merge\n"), "{line}");

    // The content failed. It is not tried again, and the task has the news with the link.
    let now = doors.look_until(&real, "a job that failed", failed);
    let request = &now["actions"][0]["request"];
    assert_eq!(
        (&request["why"], &request["stopped"], &request["nextAt"]),
        (&json!("real"), &json!("real"), &Value::Null)
    );
    assert_eq!(doors.lines(42).len(), 1);
    let task = doors.host.task(&doors.task);
    let news = |title: &str| {
        let mut all = task["artifacts"].as_array().unwrap().iter();
        let one = all.find(|one| one["artifact"]["title"] == title).unwrap();
        let mut all = one["waiting"].as_array().unwrap().iter();
        all.find(|one| one["event"] == "request.failed").cloned()
    };
    assert_eq!(news("Open the door ten minutes before a class"), None);
    let news = news("Let the desk pause a pass").unwrap_or_else(|| panic!("{task}"));
    let link = text(&news["request"]["link"]);
    assert!(
        link.starts_with("https://github.com/ridgeline/doors/pull/42/checks"),
        "{news}"
    );
    assert!(doors.host.stop().success());
}

fn done(now: &Value, action: &str) -> Vec<Value> {
    let all = now["actions"].as_array().unwrap().iter();
    all.filter(|one| one["action"] == action).cloned().collect()
}

fn rule<'a>(now: &'a Value, action: &str) -> &'a Value {
    let mut all = now["rules"].as_array().unwrap().iter();
    all.find(|one| one["action"] == action)
        .unwrap_or(&Value::Null)
}

fn waits_for(now: &Value) -> Vec<&str> {
    let all = rule(now, "merge")["waitsFor"].as_array().unwrap();
    all.iter().map(|one| text(&one["title"])).collect()
}

/// The owner adds all four, so that none counts on another.
#[test]
fn a_missing_job_is_started_first_and_a_reviewer_who_only_commented_is_waited_for() {
    let doors = Doors::demo();
    let missing = doors.add(43);

    let page = doors.host.get(&missing);
    let link = &page["links"][0];
    assert_eq!(link["access"]["change"], false);
    assert!(doors.orders(43).is_empty());
    let route = format!("/api/links/{}/access", text(&link["id"]));
    doors.host.tap(&route, &json!({"number":link["number"],"shown":link["access"]["shown"],"action":"change","allow":true}));
    // Orchard asks for the job at once, and for the merge only once the job passed.
    let now = until("a job that was asked for", || {
        let now = doors.host.get(&missing);
        let all = done(&now, "run_ci");
        // Orchard keeps it before the program writes the line.
        let asked = all.iter().filter(|one| one["state"] != "running").count() == 1;
        if asked { Ok(now) } else { Err(now) }
    });
    assert_eq!(doors.orders(43), ["/ci run"]);
    assert_eq!(done(&now, "merge"), Vec::<Value>::new());
    assert_eq!(
        waits_for(&now),
        ["All checks ended, and none failed", "Can it be merged"]
    );
    let [reviewed, real, flaky] = [44, 42, 41].map(|number| doors.add(number));
    let happened = |request: &Value| request["state"] == "happened";
    let now = doors.look_until(&missing, "merged after its job", happened);
    assert_eq!(doors.orders(43), ["/ci run", "/merge"]);
    let [ci, merge] = ["run_ci", "merge"].map(|action| done(&now, action));
    let tries = |all: &[Value]| all[0]["request"]["tries"].as_array().unwrap().len();
    assert_eq!((ci.len(), tries(&ci)), (1, 1), "{now}");
    assert_eq!(ci[0]["request"]["state"], "happened", "{now}");
    assert_eq!((merge.len(), tries(&merge)), (1, 1), "{now}");

    // GitHub would merge this one. Only the reviewer who commented is still waited for.
    let now = until("a rule for all reviewers", || {
        let now = doors.host.get(&reviewed);
        let only = "Asked for a review and did not approve what it is now";
        if waits_for(&now) == [only] {
            return Ok(now);
        }
        Err(now)
    });
    let field = |name: &str| {
        let mut all = now["fields"].as_array().unwrap().iter();
        all.find(|one| one["name"] == name).unwrap()["value"].clone()
    };
    assert_eq!(field("merge"), "ready", "{now}");
    assert_eq!(field("reviews_awaited"), 0, "{now}");
    let said = text(&rule(&now, "merge")["says"]);
    assert!(said.contains(" for this one as soon as "), "{said}");
    doors.host.tap(&format!("{reviewed}/look"), &json!({}));
    assert_eq!(doors.orders(44), Vec::<String>::new());

    // A minute later. The time of the demo's file is when both began to count.
    let count = fs::File::options()
        .append(true)
        .open(doors.file("reviewers-count"));
    let earlier = SystemTime::now() - Duration::from_secs(60);
    count.unwrap().set_modified(earlier).unwrap();
    let now = doors.look_until(&reviewed, "merged once both approved", happened);
    assert_eq!(doors.orders(44), ["/merge"]);
    assert_eq!(done(&now, "merge").len(), 1, "{now}");

    // The other two go their own ways beside these, and nobody starts a job there.
    let failed = |request: &Value| request["state"] == "failed";
    doors.look_until(&flaky, "a job that ran out of time", failed);
    doors.look_until(&real, "a job that failed", failed);
    for number in [41, 42] {
        assert_eq!(doors.orders(number), ["/merge"]);
    }

    // Only there. Elsewhere nobody can see it, because no other repository has that bot.
    let all = doors.host.get("/api/artifacts");
    let mut all = all.as_array().unwrap().iter();
    let elsewhere = format!("https://{ELSEWHERE}");
    let elsewhere = all.find(|one| one["link"] == elsewhere).unwrap();
    let elsewhere = format!("/api/artifacts/{}", text(&elsewhere["id"]));
    for (at, is_there) in [(&missing, true), (&elsewhere, false)] {
        let now = doors.host.get(at);
        let mut can = now["can"].as_array().unwrap().iter();
        assert_eq!(can.any(|one| one["name"] == "run_ci"), is_there, "{now}");
    }
    assert!(doors.host.stop().success());
}

fn accepted_task(host: &Orchard, project: &str) -> String {
    let tasks = host.get(&format!("{project}/tasks"));
    let task = tasks
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["title"] == "Sell day passes to guests")
        .unwrap();
    text(&task["id"]).to_owned()
}

fn asks_for_merge(host: &Orchard, task: &str, number: u32) -> bool {
    let inbox = host.get("/api/inbox");
    inbox["items"].as_array().unwrap().iter().any(|item| {
        item["taskId"] == task
            && item["kind"] == "to_merge"
            && item["section"] == "needs_you"
            && item["detail"] == format!("Pull request #{number} is ready for you to merge.")
    })
}

#[test]
fn a_rule_without_checks_or_a_reviewer_still_needs_the_owner() {
    for missing in ["unchecked", "unreviewed"] {
        let mut doors = Doors::demo();
        let host = &doors.host;
        let project = format!(
            "/api/projects/{}",
            text(&host.get("/api/projects")[0]["id"])
        );
        doors.task = accepted_task(host, &project);
        doors.change_at(42, |one| {
            one["labels"] = json!(["Do-Not-Merge"]);
            one[missing] = json!(true);
        });
        let at = doors.add(42);
        let look = || host.tap(&format!("{at}/look"), &json!({}));
        let now = look();
        assert_eq!(now["hold"]["there"], HELD);
        if missing == "unreviewed" {
            host.tap(&format!("{project}/rules"), &json!({
                "kindId":"orchard/pull-request","action":"merge","artifactId":now["id"],
                "who":"by_itself","conditions":[],"input":[],"shown":doors.yes(&at)["shown"],"number":rule(&now,"merge")["number"]
            }));
        }
        let asks = || asks_for_merge(host, &doors.task, 42);
        assert!(!asks(), "{missing} held");
        assert!(host.task(&doors.task)["merging"].is_null());
        doors.labels(42, &[]);
        if missing == "unchecked" {
            doors.change_at(42, |one| {
                one["unchecked"] = json!(false);
                one["checking"] = json!(true)
            });
            let now = look();
            assert!(
                now["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f["name"] == "checks" && f["value"] == "waiting")
            );
            assert!(!asks(), "a check is running");
            assert_eq!(
                host.task(&doors.task)["merging"],
                "Orchard is waiting for the checks before it can merge."
            );
            doors.change_at(42, |one| {
                one["unchecked"] = json!(true);
                one["checking"] = json!(false)
            });
        }
        let now = look();
        let (name, value) = if missing == "unchecked" {
            ("checks", json!("none"))
        } else {
            ("approvals", json!(0))
        };
        assert!(
            now["fields"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["name"] == name && f["value"] == value),
            "{}",
            now["fields"]
        );
        let merging = &host.task(&doors.task)["merging"];
        if missing == "unreviewed" {
            assert_eq!(merging, "It merges by itself once a reviewer approves.");
        } else {
            assert!(merging.is_null());
        }
        assert!(asks(), "{missing} without a hold");
        assert!(doors.orders(42).is_empty());
        host.tap(&format!("{at}/act"), &doors.yes(&at));
        assert_eq!(doors.orders(42), ["/merge"]);
        assert!(doors.host.stop().success());
    }
}

#[test]
fn home_still_asks_when_the_owner_left_a_push_without_an_answer() {
    use sqlx::{ConnectOptions, sqlite::SqliteConnectOptions};
    let mut doors = Doors::demo();
    let host = &doors.host;
    let project = format!(
        "/api/projects/{}",
        text(&host.get("/api/projects")[0]["id"])
    );
    doors.task = accepted_task(host, &project);
    doors.change_at(42, |one| {
        one["labels"] = json!(["Do-Not-Merge"]);
        one["unreviewed"] = true.into();
    });
    let at = doors.add(42);
    let look = || host.tap(&format!("{at}/look"), &json!({}));
    let now = look();
    host.tap(
        &format!("{project}/rules"),
        &json!({
            "kindId":"orchard/pull-request","action":"merge","artifactId":now["id"],
            "who":"by_itself","conditions":[{"field":"approvals","atLeast":1}],"input":[],
            "shown":doors.yes(&at)["shown"],"number":rule(&now,"merge")["number"]
        }),
    );
    doors.labels(42, &[]);
    let open = look();
    let asks = || asks_for_merge(host, &doors.task, 42);
    assert!(asks());
    let database = doors.file("data").join("private/orchard.db");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut db = SqliteConnectOptions::new().filename(database).connect().await.unwrap();
        let changed = sqlx::query("INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
                parent,files,author,title,text,credit,at,sent_by,commit_id,state,onto,branch_there,request_there,unsure_since,let_be,line)
            SELECT space,'left',task,result,'github','github.com','ridgeline/doors',0,'main','orchard/x',
                'base',files,'Owner','Doors','','',1,'owner',?,'half',42,'yes','maybe',1,1,line
            FROM task_results WHERE task=? AND NOT is_out")
            .bind(text(&open["version"])).bind(&doors.task).execute(&mut db).await.unwrap();
        assert_eq!(changed.rows_affected(), 1);
    });
    for approved in [false, true] {
        doors.change_at(42, |one| one["unreviewed"] = (!approved).into());
        look();
        assert_eq!(
            host.task(&doors.task)["merging"],
            "Orchard is still checking what reached GitHub."
        );
        assert!(asks(), "after leaving the push, approved={approved}");
        assert!(doors.orders(42).is_empty());
    }
    host.tap(&format!("{at}/act"), &doors.yes(&at));
    assert_eq!(doors.orders(42), ["/merge"]);
    assert!(doors.host.stop().success());
}

#[test]
fn a_linked_pull_request_waits_for_the_rule_then_the_owner() {
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "a rule began");
    let temp = tempfile::tempdir().unwrap();
    let mut doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    let host = &doors.host;
    let project = format!(
        "/api/projects/{}",
        text(&host.get("/api/projects")[0]["id"])
    );
    doors.task = accepted_task(host, &project);
    let asks = |number| asks_for_merge(host, &doors.task, number);
    // GitHub would let the owner merge, but their own rule still waits for a reviewer.
    let at = doors.add(44);
    until("only one reviewer left", || {
        let now = host.get(&at);
        let waiting = host.task(&doors.task)["merging"]
            == "It merges by itself once every requested reviewer approves.";
        waiting.then_some(now.clone()).ok_or(now)
    });
    assert!(!asks(44));
    for automatic in [true, false] {
        if !automatic {
            let now = host.get(&at);
            host.tap(&format!("{project}/rules"), &json!({
                "kindId":"orchard/pull-request","action":"merge","artifactId":now["id"],
                "who":"owner","conditions":[],"input":[],"shown":doors.yes(&at)["shown"],"number":rule(&now,"merge")["number"]
            }));
        }
        assert_eq!(asks(44), !automatic);
        let held = host.tap(&format!("{at}/hold"), &json!({}));
        assert!(!asks(44), "Orchard hold, rule={automatic}");
        assert_eq!(host.refused(&format!("{at}/act"), &doors.yes(&at)).0, 422);
        host.tap(
            &format!("{at}/hold/end"),
            &json!({
                "number":held["hold"]["own"]["number"], "afterHold":held["hold"]["afterHold"]
            }),
        );
        doors.labels(44, &["Do-Not-Merge"]);
        host.tap(&format!("{at}/look"), &json!({}));
        assert!(!asks(44), "GitHub hold, rule={automatic}");
        assert_eq!(host.refused(&format!("{at}/act"), &doors.yes(&at)).0, 422);
        doors.labels(44, &[]);
        host.tap(&format!("{at}/look"), &json!({}));
        assert_eq!(asks(44), !automatic);
    }
    // A second hand-linked pull request goes straight to the bot. Its receipt is already there.
    hold.on();
    doors.add(42);
    hold.until_there();
    assert_eq!(
        host.task(&doors.task)["merging"],
        "The merge is in progress."
    );
    assert!(!asks(42));
    assert!(asks(44));
    hold.go_on();
    host.tap(&format!("{at}/act"), &doors.yes(&at));
    assert_eq!(doors.orders(44), ["/merge"]);
    assert!(!asks(44));
    assert!(doors.host.stop().success());
}

#[test]
fn a_pause_or_a_new_choice_before_the_bot_comment_stops_it() {
    // Both pulls are ready to merge. They differ only in what happens after the bot gets a
    // comment. Give each change of rule its own pull, and the project-wide pause its own demo.
    for choices in [&[("pause", 42)][..], &[("owner", 41), ("lead", 42)]] {
        let place = program::Place::new();
        let (point, hold) = program::Hold::at(&place, "action asks");
        let temp = tempfile::tempdir().unwrap();
        let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
        let host = &doors.host;
        let project = format!(
            "/api/projects/{}",
            text(&host.get("/api/projects")[0]["id"])
        );
        for &(choice, number) in choices {
            hold.on();
            let at = doors.add(number);
            hold.until_there();
            let now = host.get(&at);
            if choice == "pause" {
                host.tap(&format!("{project}/pause"), &json!({"newest":0}));
            } else {
                let merge = now["can"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|one| one["name"] == "merge")
                    .unwrap();
                let rule = json!({"kindId":"orchard/pull-request","action":"merge","artifactId":at.rsplit('/').next().unwrap(),
                "who":choice,"conditions":[],"input":[],"shown":merge["shown"],"number":0});
                host.tap(&format!("{project}/rules"), &rule);
            }
            hold.go_on();
            let stopped = until("stopped before the comment", || {
                let now = host.get(&at);
                if now["actions"][0]["state"] == "outdated" {
                    Ok(now)
                } else {
                    Err(now)
                }
            });
            let why = text(&stopped["actions"][0]["says"]);
            assert!(
                why.contains(if choice == "pause" {
                    "paused"
                } else {
                    "changed"
                }),
                "{why}"
            );
            assert!(!doors.file("bot.json").exists() || doors.orders(number).is_empty());
            if choice == "pause" {
                let on =
                    json!({"pause":host.get("/api/projects")[0]["paused"]["number"],"starts":[]});
                host.tap(&format!("{project}/go-on"), &on);
                until("one comment after the pause", || {
                    if doors.file("bot.json").exists() && doors.orders(number) == ["/merge"] {
                        Ok(())
                    } else {
                        Err(host.get(&at))
                    }
                });
                assert_eq!(doors.orders(number), ["/merge"]);
            }
        }
        doors.host.stop();
    }
}

#[test]
fn losing_the_host_after_the_receipt_before_the_yes_writes_nothing() {
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "a rule began");
    let temp = tempfile::tempdir().unwrap();
    let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    hold.on();
    let at = doors.add(42);
    hold.until_there();
    let file = doors.file("bot.json");
    let now = doors.host.get(&at);
    assert_eq!(now["actions"][0]["state"], "running");
    assert!(now["actions"][0]["decidedAt"].is_string(), "{now}");
    // The program can still write after its Host is gone, so only its end counts.
    let programs = |of: &dyn Fn(&str, &str) -> bool| -> Vec<String> {
        let ps = std::process::Command::new("/bin/ps")
            .args(["-A", "-o", "pid=,ppid=,command="])
            .output();
        let all = String::from_utf8_lossy(&ps.unwrap().stdout).into_owned();
        let lines = all.lines().filter(|line| line.contains("main.mjs"));
        let ids = lines.filter_map(|line| {
            let mut words = line.split_whitespace();
            let (id, parent) = (words.next()?, words.next()?);
            of(id, parent).then(|| id.to_owned())
        });
        ids.collect()
    };
    let host = doors.host.id().to_string();
    let waiting = programs(&|_, parent| parent == host);
    assert!(!waiting.is_empty(), "nobody waits for the answer");
    doors.host.stop_with("-KILL");
    until("the end of the program", || {
        let left = programs(&|id, _| waiting.iter().any(|one| one == id));
        left.is_empty().then_some(()).ok_or(json!(left))
    });
    if file.exists() {
        let outside: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        assert_eq!(outside["42"]["comments"], json!([]));
    }
}

const HELD: &str = "the label “Do-Not-Merge”, set by mira";

/// The rule lets the bot merge as soon as it can, and nothing but the hold is in its way.
#[test]
fn a_label_or_the_owners_hold_stops_the_bot_until_both_are_gone() {
    let doors = Doors::demo();
    let host = &doors.host;
    doors.labels(42, &["Do-Not-Merge"]);
    let at = doors.add(42);
    let look = format!("{at}/look");
    let there = |now: &Value| now["hold"]["there"].clone();
    let now = until("held by its label", || {
        let now = host.get(&at);
        if there(&now) == HELD {
            Ok(now)
        } else {
            Err(now)
        }
    });
    assert_eq!(now["hold"]["own"], Value::Null, "{now}");
    let (code, why) = host.refused(&format!("{at}/act"), &doors.yes(&at));
    assert!(code == 422 && why.contains(HELD), "{code} {why}");

    // The owner holds it too, so it stays as it is when the label goes.
    let now = host.tap(&format!("{at}/hold"), &json!({}));
    let own = now["hold"]["own"]["number"].clone();
    assert!(own.is_i64(), "{now}");
    doors.labels(42, &[]);
    let now = host.tap(&look, &json!({}));
    assert_eq!(there(&now), Value::Null, "{now}");
    let (code, why) = host.refused(&format!("{at}/act"), &doors.yes(&at));
    assert!(code == 422 && why.contains("in Orchard"), "{code} {why}");

    assert_eq!(doors.orders(42), Vec::<String>::new());
    assert_eq!(now["hold"]["byItself"], true);
    let end = format!("{at}/hold/end");
    assert_eq!(host.refused(&end, &json!({"number":own})).0, 409);
    let now = host.tap(
        &end,
        &json!({"number": own,"afterHold":now["hold"]["afterHold"]}),
    );
    assert_eq!(now["hold"]["own"], Value::Null, "{now}");
    doors.look_until(&at, "a single order after the last hold", |request| {
        request["state"] == "failed"
    });
    assert_eq!(doors.orders(42), ["/merge"]);
    assert!(doors.host.stop().success());
}

#[test]
fn without_a_rule_a_merge_after_release_waits_for_the_owner() {
    let doors = Doors::demo();
    let host = &doors.host;
    doors.labels(42, &["Do-Not-Merge"]);
    let at = doors.add(42);
    let look = format!("{at}/look");
    let project = host.task(&doors.task)["projectId"].clone();
    let rule = json!({"kindId":"orchard/pull-request","action":"merge","artifactId":host.get(&at)["id"],
        "who":"owner","conditions":[],"input":[],"number":0,"shown":doors.yes(&at)["shown"]});
    host.tap(&format!("/api/projects/{}/rules", text(&project)), &rule);
    assert_ne!(host.get(&at)["hold"]["byItself"], true);
    doors.labels(42, &[]);
    host.tap(&look, &json!({}));
    sleep(Duration::from_millis(1500));
    let now = host.tap(&look, &json!({}));
    assert_eq!(
        now["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["name"] == "merge")
            .unwrap()["value"],
        "ready",
        "{now}"
    );
    assert_eq!(doors.orders(42), Vec::<String>::new());

    // A label that comes after the last look stops the tap too.
    doors.labels(42, &["Do-Not-Merge"]);
    let (code, why) = host.refused(&format!("{at}/act"), &doors.yes(&at));
    assert!(code == 422 && why.contains(HELD), "{code} {why}");
    assert_eq!(doors.orders(42), Vec::<String>::new());
    doors.labels(42, &[]);
    host.tap(&look, &json!({}));
    host.tap(&format!("{at}/act"), &doors.yes(&at));
    assert_eq!(doors.orders(42), ["/merge"]);
    assert!(doors.host.stop().success());
}

/// The Host has recorded the action. Only the program can still see the label.
#[test]
fn a_label_in_the_last_moment_stops_the_comment_for_the_bot() {
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "a rule began|an artifact type did it");
    let temp = tempfile::tempdir().unwrap();
    let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    doors.labels(42, &["Do-Not-Merge"]);
    let at = doors.add(42);
    let host = &doors.host;
    let project = host.task(&doors.task)["projectId"].clone();
    let rule = json!({"kindId":"orchard/pull-request","action":"merge","artifactId":host.get(&at)["id"],
        "who":"by_itself","when":"as_soon_as_possible","again":{"tries":1,"minutes":1},
        "conditions":[],"input":[],"number":0,"shown":doors.yes(&at)["shown"]});
    host.tap(&format!("/api/projects/{}/rules", text(&project)), &rule);
    hold.on();
    doors.labels(42, &[]);
    host.tap(&format!("{at}/look"), &json!({}));
    hold.until_there();
    doors.labels(42, &["Do-Not-Merge"]);
    hold.on();
    hold.go_on();
    // It is gone again before Orchard looks itself.
    hold.until_there();
    assert_eq!(doors.orders(42), Vec::<String>::new());
    doors.labels(42, &[]);
    hold.go_on();
    let now = until("an end", || {
        let now = doors.host.get(&at);
        let state = &now["actions"].as_array().unwrap().last().unwrap()["state"];
        if state == "running" {
            Err(now)
        } else {
            Ok(now)
        }
    });
    let done = now["actions"].as_array().unwrap().last().unwrap();
    assert_eq!(done["state"], "refused", "{now}");
    assert!(text(&done["says"]).contains(HELD), "{done}");
    assert!(done["request"].is_null(), "{done}");
    doors.look_until(&at, "the first order after the label is gone", |request| {
        request["state"] == "failed" && request["why"] == "real"
    });
    assert_eq!(doors.orders(42), ["/merge"]);
    assert!(doors.host.stop().success());
}

/// A request already with the bot can fail. Even when its retry falls due, the bot gets no second order.
#[test]
fn a_hold_stops_the_retry_of_a_bot_merge() {
    let doors = Doors::demo();
    let at = doors.add(41);
    let now = doors.look_until(&at, "a failed machine", |request| {
        request["state"] == "failed"
    });
    assert!(now["actions"][0]["request"]["nextAt"].is_string(), "{now}");
    let held = doors.host.tap(&format!("{at}/hold"), &json!({}));
    let number = &held["hold"]["own"]["number"];
    doors.pause_over();
    sleep(Duration::from_millis(1500));
    let look = format!("{at}/look");
    let now = doors.host.tap(&look, &json!({}));
    assert_eq!(now["hold"]["own"]["number"], *number);
    assert_eq!(doors.orders(41), ["/merge"]);
    doors.host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":number,"afterHold":now["hold"]["afterHold"]}),
    );
    doors.look_until(&at, "the retry after the hold", |request| {
        request["state"] == "happened"
    });
    assert_eq!(doors.orders(41), ["/merge", "/merge"]);
    doors.host.stop();
}

/// A first look sees a label. The follow-up about the checks on that commit no longer does.
#[test]
fn a_hold_in_the_first_of_two_readings_stops_the_bot() {
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "looks again for parts");
    let temp = tempfile::tempdir().unwrap();
    let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    doors.at_source(42, &["Do-Not-Merge"], true);
    hold.on();
    let at = std::thread::scope(|scope| {
        let link = scope.spawn(|| doors.add(42));
        hold.until_there();
        let task = doors.host.task(&doors.task);
        let linked = task["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| &one["artifact"])
            .find(|one| one["kindId"] == "orchard/pull-request")
            .unwrap();
        let now = doors
            .host
            .get(&format!("/api/artifacts/{}", text(&linked["id"])));
        let shown = now["hold"]["there"].is_string();
        assert!(doors.orders(42).is_empty());
        doors.labels(42, &[]);
        hold.go_on();
        assert!(shown, "{now}");
        assert_eq!(now["hold"]["underWay"], true, "{now}");
        assert_eq!(
            now["hold"]["stopAt"], "https://github.com/ridgeline/doors/pull/42",
            "{now}"
        );
        link.join().unwrap()
    });
    doors.look_until(&at, "a new look after the label is gone", |request| {
        request["state"] == "failed"
    });
    assert_eq!(doors.orders(42), ["/merge"]);
}

/// While the program waits for permission, even its last reading at GitHub is over.
#[test]
fn the_last_permission_waits_for_a_hold_and_spends_no_try() {
    for first in [true, false] {
        let place = program::Place::new();
        let (point, hold) = program::Hold::at(&place, "a merge asks to send");
        let temp = tempfile::tempdir().unwrap();
        let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
        let host = &doors.host;
        let number = if first { 42 } else { 41 };
        if first {
            hold.on();
        }
        let at = doors.add(number);
        if !first {
            let page = doors.look_until(&at, "a failed machine", |r| r["state"] == "failed");
            assert!(page["actions"][0]["request"]["nextAt"].is_string());
            hold.on();
            doors.pause_over();
        }
        hold.until_there();
        let held = host.tap(&format!("{at}/hold"), &json!({}));
        let own = &held["hold"]["own"]["number"];
        hold.go_on();
        assert_ne!(held["hold"]["underWay"], true, "{held}");
        let now = until("the refused action", || {
            let now = host.get(&at);
            if now["actions"][0]["state"] == "refused" {
                Ok(now)
            } else {
                Err(now)
            }
        });
        assert!(now["actions"][0]["request"].is_null(), "{now}");
        assert_eq!(doors.orders(number).len(), usize::from(!first));
        host.tap(
            &format!("{at}/hold/end"),
            &json!({"number":own,"afterHold":now["hold"]["afterHold"]}),
        );
        let now = doors.look_until(&at, "one order after release", |r| {
            if first {
                r["state"] == "failed"
            } else {
                r["state"] == "happened"
            }
        });
        let sent = if first { 1 } else { 2 };
        assert_eq!(doors.orders(number).len(), sent);
        assert_eq!(
            now["actions"][0]["request"]["tries"]
                .as_array()
                .unwrap()
                .len(),
            sent
        );
        assert!(doors.host.stop().success());
    }
}

#[test]
fn a_hold_before_or_after_the_last_permission_for_an_owner_tap() {
    for (point, sent) in [("a merge asks to send", false), ("a merge was sent", true)] {
        let place = program::Place::new();
        let (point, hold) = program::Hold::at(&place, point);
        let temp = tempfile::tempdir().unwrap();
        let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
        let host = &doors.host;
        doors.labels(42, &["Do-Not-Merge"]);
        let at = doors.add(42);
        let project = host.task(&doors.task)["projectId"].clone();
        let rule = json!({"kindId":"orchard/pull-request","action":"merge","artifactId":host.get(&at)["id"],
            "who":"owner","conditions":[],"input":[],"number":0,"shown":doors.yes(&at)["shown"]});
        host.tap(&format!("/api/projects/{}/rules", text(&project)), &rule);
        doors.labels(42, &[]);
        host.tap(&format!("{at}/look"), &json!({}));
        let yes = doors.yes(&at);
        let act = format!("{at}/act");
        hold.on();
        std::thread::scope(|scope| {
            let action = scope.spawn(|| {
                let receipt = host.tap(&act, &yes);
                if sent {
                    assert_eq!(receipt["state"], "asked", "{receipt}");
                } else {
                    assert_eq!(receipt["state"], "refused", "{receipt}");
                    assert!(text(&receipt["says"]).contains("hold"), "{receipt}");
                    assert!(receipt["request"].is_null(), "{receipt}");
                }
            });
            hold.until_there();
            let page = host.tap(&format!("{at}/hold"), &json!({}));
            hold.go_on();
            assert_eq!(page["hold"]["underWay"] == true, sent, "{page}");
            action.join().unwrap();
        });
        assert_eq!(doors.orders(42).len(), usize::from(sent));
        assert!(doors.host.stop().success());
    }
}

#[test]
fn a_quick_release_describes_the_rule_before_the_program_stops() {
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "a merge asks to send");
    let temp = tempfile::tempdir().unwrap();
    let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    let host = &doors.host;
    hold.on();
    let at = doors.add(42);
    hold.until_there();
    let held = host.tap(&format!("{at}/hold"), &json!({}));
    let card = &held["hold"];
    let end = json!({"number":card["own"]["number"], "afterHold":card["afterHold"]});
    std::thread::scope(|scope| {
        let release = scope.spawn(|| host.tap(&format!("{at}/hold/end"), &end));
        until("release before the program continues", || {
            let now = host.get(&at);
            now["hold"]["own"].is_null().then_some(()).ok_or(now)
        });
        hold.go_on();
        release.join().unwrap();
    });
    assert_eq!(card["byItself"], true, "{card}");
    assert!(
        text(&card["afterHold"]).contains("merges by itself"),
        "{card}"
    );
    let page = doors.look_until(&at, "one order", |r| r["state"] == "failed");
    assert_eq!(doors.orders(42), ["/merge"]);
    assert_eq!(
        page["actions"][0]["request"]["tries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(doors.host.stop().success());
}

#[test]
fn a_cancelled_tap_leaves_the_automatic_rule_free() {
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "a merge asks to send");
    let temp = tempfile::tempdir().unwrap();
    let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    let host = &doors.host;
    doors.labels(42, &["Do-Not-Merge"]);
    let at = doors.add(42);
    let project = format!(
        "/api/projects/{}",
        text(&host.task(&doors.task)["projectId"])
    );
    host.tap(&format!("{project}/pause"), &json!({"newest":0}));
    doors.labels(42, &[]);
    host.tap(&format!("{at}/look"), &json!({}));
    let yes = doors.yes(&at);
    hold.on();
    std::thread::scope(|scope| {
        let action = scope.spawn(|| host.tap(&format!("{at}/act"), &yes));
        hold.until_there();
        host.tap(&format!("{at}/hold"), &json!({}));
        hold.go_on();
        let receipt = action.join().unwrap();
        assert_eq!(receipt["state"], "refused", "{receipt}");
        assert!(receipt["request"].is_null(), "{receipt}");
    });
    let on = json!({"pause":host.get("/api/projects")[0]["paused"]["number"],"starts":[]});
    host.tap(&format!("{project}/go-on"), &on);
    let now = host.tap(&format!("{at}/look"), &json!({}));
    assert_eq!(now["hold"]["byItself"], true, "{}", now["hold"]);
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":now["hold"]["own"]["number"],"afterHold":now["hold"]["afterHold"]}),
    );
    let page = doors.look_until(&at, "one automatic order", |r| r["state"] == "failed");
    assert_eq!(doors.orders(42), ["/merge"]);
    assert_eq!(
        page["actions"][0]["request"]["tries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(doors.host.stop().success());
}

#[test]
fn a_pause_before_the_last_permission_spends_nothing() {
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "a merge asks to send");
    let temp = tempfile::tempdir().unwrap();
    let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    let host = &doors.host;
    let project = format!(
        "/api/projects/{}",
        text(&host.task(&doors.task)["projectId"])
    );
    hold.on();
    let at = doors.add(42);
    hold.until_there();
    host.tap(&format!("{project}/pause"), &json!({"newest":0}));
    hold.go_on();
    until("stopped", || {
        let now = host.get(&at);
        if now["actions"][0]["state"] == "running" {
            Err(now)
        } else {
            Ok(())
        }
    });
    let now = host.get(&at);
    assert_eq!(now["actions"][0]["says"], "The project is paused.", "{now}");
    assert_eq!(now["actions"][0]["request"], Value::Null);
    assert!(doors.orders(42).is_empty());
    let held = host.tap(&format!("{at}/hold"), &json!({}));
    assert_eq!(held["hold"]["byItself"], true, "{held}");
    let pause = format!("{project}/pause");
    let merges = || {
        let page = host.get(&pause);
        let actions = page["actions"].as_array().into_iter().flatten();
        let ours = actions.filter(|one| one["id"] == now["id"] && one["about"] == "merge");
        (ours.cloned().collect::<Vec<_>>(), page)
    };
    let (held_back, page) = merges();
    assert!(held_back.is_empty(), "{page}");
    host.tap(
        &format!("{at}/hold/end"),
        &json!({"number":held["hold"]["own"]["number"],"afterHold":held["hold"]["afterHold"]}),
    );
    let (released, page) = merges();
    assert_eq!(released.len(), 1, "{page}");
    assert_eq!(released[0]["taskId"], doors.task);
    let on = json!({"pause":host.get("/api/projects")[0]["paused"]["number"],"starts":[]});
    host.tap(&format!("{project}/go-on"), &on);
    let page = doors.look_until(&at, "one automatic order", |r| r["state"] == "failed");
    assert_eq!(doors.orders(42), ["/merge"]);
    assert_eq!(
        page["actions"][0]["request"]["tries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(doors.host.stop().success());
}

#[test]
fn a_linked_merge_comes_before_the_missing_project_repository() {
    let table: Value = serde_json::from_str(include_str!("../web/tests/merge-cases.json")).unwrap();
    let place = program::Place::new();
    let (point, hold) = program::Hold::at(&place, "a rule began");
    let temp = tempfile::tempdir().unwrap();
    let doors = Doors::with(Orchard::demo_with(temp.path(), Some(&point)));
    let host = &doors.host;
    let task = &doors.task;
    let project = &host.get("/api/projects")[0];
    let mut was = project["upstream"].clone();
    was.as_object_mut().unwrap().remove("readAt");
    host.tap(
        &format!("/api/projects/{}/upstream", text(&project["id"])),
        &json!({"was": was}),
    );
    let steps = host.task(task)["phases"].clone();
    let steps = steps.as_array().unwrap();
    let last = text(&steps.last().unwrap()["name"]);
    for step in steps {
        let name = text(&step["name"]);
        if step["status"] == "done" {
            continue;
        }
        if step["status"] != "result" {
            let shown = host.until(task, name, |phase| phase["baseCommit"].is_string());
            let (path, mut body) = program::start(&shown, name);
            host.choose(&mut body, "codex");
            host.tap(&path, &body);
            host.until_status(task, name, "result");
        }
        if name != last {
            host.accept(task, name, true);
        }
    }
    let local = &host.task(task)["afterAcceptance"];
    assert_eq!(local["nothing"], table["linked"][3]["before"]);
    assert_eq!(local["accept"], json!([]));
    hold.on();
    doors.add(42);
    hold.until_there();
    let shown = host.task(task);
    assert_eq!(shown["merging"], table["linked"][0]["before"]);
    let effects = &shown["afterAcceptance"]["accept"];
    host.accept(task, last, true);
    hold.go_on();
    assert_eq!(effects.as_array().unwrap().len(), 1);
    assert_eq!(effects[0]["fact"]["kind"], "merge");
    assert_eq!(
        effects[0]["says"],
        format!(
            "ridgeline/doors#42 — {}",
            text(&table["linked"][0]["before"])
        )
    );
    assert_eq!(host.task(task)["pullRequest"], Value::Null);
    assert!(doors.host.stop().success());
}
