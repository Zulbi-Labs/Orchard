//! A small artifact type of a stranger that opens pull requests at the folder that stands in for GitHub, and the
//! taps of the owner about it.

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use serde_json::{Value, json};

use crate::{program::*, sending::*};

pub const KIND: &str = "cafe/pull";

/// The files in the folder of [`GH`] whose names begin with `kind-` change how it answers: `more` is a
/// commit of somebody else on top of ours, `late` is there only once somebody moves it to `all`, `job`
/// is a check that passed, `checks` has fields and what failed ones said, for each number of commits of
/// ours, and `squashes` has the repository where a merge makes a commit of its own. It
/// writes down every question. With `counts` each one that it opens gets the next number from 7 on.
pub const PROGRAM: &str = r#"
import { execFileSync } from "node:child_process";
import { appendFileSync, existsSync, readFileSync, readSync, writeFileSync } from "node:fs";
const here = (name) => new URL(name, HERE);
const is = (mode) => existsSync(here(`kind-${mode}`));
const say = (line) => process.stdout.write(JSON.stringify(line) + "\n");
const line = () => {
  const all = [];
  for (const one = Buffer.alloc(1); readSync(0, one, 0, 1) && one[0] !== 10;) all.push(one[0]);
  return JSON.parse(Buffer.from(all).toString() || "{}");
};
const asked = line();
appendFileSync(here("kind-asked"), JSON.stringify(asked) + "\n");
if (asked.question === "create") writeFileSync(here("kind-login"), process.env.GH_CONFIG_DIR ?? "");
if (asked.question === "create") writeFileSync(here("kind-token"), `${process.env.ORCHARD_TOKEN} ${process.env.GH_TOKEN}`);
const place = is("no-place") ? undefined : is("moves") ? "github.com/tide/clock" : "github.com/tide/timer";
const all = () => JSON.parse(readFileSync(here("all"), "utf8"));
const link = ({ number }) => `https://github.com/tide/timer/pull/${number}`;
const squash = (one) => {
  const git = (...what) => execFileSync("git", ["--git-dir", readFileSync(here("kind-squashes"), "utf8"), ...what], { encoding: "utf8" }).trim();
  const made = git("-c", "user.name=Kim", "-c", "user.email=kim@example.com", "commit-tree", `${one.head.sha}^{tree}`, "-p", "main", "-m", one.title);
  if (!is("lags")) git("update-ref", "refs/heads/main", made);
  writeFileSync(here("all"), JSON.stringify([{ ...one, state: "closed", merged_at: "2026-01-01T00:00:00Z", merge_commit_sha: made }]));
};
const look = ({ id, follow = [], whyFailed }) => {
  const one = all().find(({ number }) => id === `node-${number}`);
  if (!one) return { id, gone: "It is not there." };
  const parts = is("job") ? follow.map(({ name, version }) => ({ name, version, run: "1", state: "passed" })) : [];
  const all_checks = is("checks") ? JSON.parse(readFileSync(here("kind-checks"), "utf8")) : [];
  const seen = is("heads") ? readFileSync(here("kind-heads"), "utf8").split("\n") : [];
  if (is("checks") && !seen.includes(one.head.sha)) { seen.push(one.head.sha); writeFileSync(here("kind-heads"), seen.filter(Boolean).join("\n")); }
  const { why, ...checks } = all_checks[seen.filter(Boolean).indexOf(one.head.sha)] ?? {};
  return { id, reading: { ...(whyFailed && { whyFailed: why }), parts, title: one.title, place, link: link(one), version: one.head.sha, fields: { approvals: 1, ...one.extra, state: one.state, draft: one.draft, was_draft: one.was_draft ?? one.draft, drafts_again: one.drafts_again ?? 0, on_hold: false, held_by: null, against: 0, checked: true, ...checks }, entries: [], data: {} } };
};
switch (asked.question) {
  case "find": {
    const one = all().find((each) => link(each) === asked.text);
    const found = is("finds-another") ? { number: 8, title: "Of somebody else" } : one;
    say(one && !is("finds-nothing") ? { found: { id: `node-${is("wrong-id") ? 8 : found.number}`, title: found.title, link: link(found), place } } : { failed: "GitHub does not answer." });
    break;
  }
  case "look":
    for (const one of asked.artifacts) say(look(one));
    break;
  case "act":
    say({ mayI: true });
    if (!line().yes) { say({ refused: "Orchard said no." }); break; }
    appendFileSync(here(`${asked.action}s`), asked.artifact.id + "\n");
    if (asked.action === "merge" && is("lost-merge")) { say({ unsure: "No answer." }); break; }
    if (asked.action === "merge" && is("squashes")) squash(all()[0]);
    if (asked.action === "ready") writeFileSync(here("all"), JSON.stringify(all().map((one) => ({ ...one, draft: false }))));
    say({ did: { says: asked.action === "merge" ? "It is merged." : "It is there." } });
    break;
  case "create": {
    const { commit: { id, base }, input: { title, text, draft }, place: at } = asked;
    if (is("refuses")) { say({ refused: "This sign-in may open nothing here." }); break; }
    const repo = { full_name: "tide/timer" };
    const others = all(), number = 7 + (is("counts") ? others.length : 0);
    const one = { number, title, body: text, user: { login: is("theirs") ? "sam" : "kim" }, draft: draft && !is("no-draft"), was_draft: draft && !is("no-draft"), state: "open", merged_at: null, head: { sha: is("other") || is("more") ? "1".repeat(40) : id, repo }, base: { ref: base, repo } };
    if (is("more")) writeFileSync(here("commits"), JSON.stringify([{ sha: id }, { sha: one.head.sha }]));
    if (!is("claims")) { writeFileSync(here(is("late") ? "late" : "all"), JSON.stringify(is("counts") ? [...others, one] : [one, ...others.filter((other) => other.number !== number)])); appendFileSync(here("opened"), `${number}\n`); }
    if (is("dies")) process.kill(process.pid, "SIGKILL");
    say({ did: { says: "It is open.", made: { id: `node-${number}`, title, link: link(one), place: at } } });
  }
}
say({ done: true });
"#;

pub struct Desk {
    pub place: Place,
    /// The repository there, and the folder of [`GH`].
    pub there: PathBuf,
    pub github: PathBuf,
}

impl Desk {
    pub fn new() -> Self {
        let place = Place::new();
        let (there, github) = made_up_github(&place);
        let kind = place.data().join("artifact-types/pull");
        fs::create_dir_all(&kind).unwrap();
        for folder in [place.data(), place.data().join("artifact-types")] {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let says = json!({
            "format": 1, "name": KIND, "version": "1.0.0", "title": "Pull request",
            "description": "A pull request.", "command": ["node", "./main.mjs"],
            "finds": [{"says": "Its address", "example": "https://github.com/cafe/shop/pull/1",
                "starts": ["https://github.com/"]}],
            "fields": [
                {"name": "state", "title": "State", "type": "choice", "values": ["open", "closed"]},
                {"name": "draft", "title": "Draft", "type": "yes_no"},
                {"name": "was_draft", "title": "Ever a draft", "type": "yes_no"},
                {"name": "drafts_again", "title": "Times a draft again", "type": "number"},
                {"name": "on_hold", "title": "On hold", "type": "yes_no"},
                {"name": "held_by", "title": "What holds it", "type": "text"},
                {"name": "against", "title": "Who wants changes", "type": "number"},
                {"name": "checked", "title": "Its checks passed", "type": "yes_no",
                    "perVersion": true},
                {"name":"reviews_awaited","title":"Requested reviews","type":"number"},
                {"name": "approvals", "title": "Approvals", "type": "number", "perVersion": true}],
            // Nothing merges by itself without checks and a review, and somebody did both here.
            "merge": {"hold": "on_hold", "heldBy": "held_by",
                "unopposed": [{"field": "against", "atMost": 0}],
                "checked": [{"field": "checked", "is": true}],
                "reviewed": [{"field": "approvals", "atLeast": 1}]},
            "draft": {"field": "draft", "ever": "was_draft", "again": "drafts_again", "ends": "ready"},
            "place": {"title": "Repository", "example": "github.com/cafe/shop"},
            "settings": [{"name": "team", "title": "Team", "type": "text", "value": "nobody"}],
            "events": [{"name": "changed", "says": "It has other commits", "suggests": "batch",
                "when": {"field": "version", "changes": true}}],
            "creates": {"from": "commit", "title": "Open", "says": "Opens it.",
                "input": [{"name": "title", "title": "Title", "type": "text"},
                    {"name": "text", "title": "Text", "type": "long_text"},
                    {"name": "draft", "title": "As a draft", "type": "yes_no"}],
                "changes": "It is open.", "seenByOthers": true, "canBeUndone": false},
            "actions": [{"name": "merge", "effect": "merge", "title": "Merge", "says": "Merges it.", "input": [],
                "asksBefore": true,
                "changes": "It is merged.", "protects": "Its commit is the one you saw.",
                "seenByOthers": true, "canBeUndone": false},
                {"name": "ready", "title": "Make it ready", "says": "It is no draft any more.",
                "input": [], "asksBefore": true, "changes": "It is ready.", "protects": "Its commit is the one you saw.",
                "sets": ["draft"], "seenByOthers": true, "canBeUndone": true},
                {"name": "comment", "effect": "comment", "title": "Comment", "says": "Writes a comment.",
                "asksBefore": true,
                "input": [{"name": "text", "title": "Text", "type": "long_text"}],
                "changes": "It has your comment.", "protects": "Nothing.", "canAsk": true,
                "seenByOthers": true, "canBeUndone": false}],
            "parts": {"title": "Check", "outcomes": {"timed_out": "ran out of time"}},
            "reaches": ["Only a folder."],
        });
        fs::write(kind.join("artifact-type.json"), says.to_string()).unwrap();
        let here = json!(format!(
            "file://{}/",
            github.canonicalize().unwrap().display()
        ));
        let program = PROGRAM.replace("HERE", &here.to_string());
        fs::write(kind.join("main.mjs"), program).unwrap();
        Self {
            place,
            there,
            github,
        }
    }

    pub fn set(&self, name: &str, there: bool) {
        let file = self.github.join(name);
        match there {
            true => fs::write(file, "").unwrap(),
            false => fs::remove_file(file).unwrap(),
        }
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.github.join(name)).unwrap_or_default()
    }

    /// What the artifact type was asked with this question.
    pub fn asked(&self, question: &str) -> Vec<Value> {
        let all = self.read("kind-asked");
        let all = all.lines().map(|line| serde_json::from_str(line).unwrap());
        all.filter(|one: &Value| one["question"] == question)
            .collect()
    }

    pub fn by_gh(&self) -> usize {
        self.read("asked").matches("POST").count()
    }

    pub fn head(&self, branch: &str) -> String {
        let named = format!("refs/heads/{branch}");
        git(&self.there, &["rev-parse", &named]).trim().to_owned()
    }

    pub fn branches(&self) -> usize {
        let of_orchard = ["for-each-ref", "refs/heads/orchard"];
        git(&self.there, &of_orchard).lines().count()
    }

    pub fn merges(&self) -> usize {
        self.read("merges").lines().count()
    }

    pub fn comments(&self) -> usize {
        self.read("comments").lines().count()
    }

    /// Everything that is linked or opened of this task, once.
    pub fn is_there_once(&self, orchard: &Orchard, task: &str) -> Value {
        until("it is linked", || {
            !orchard.task(task)["pullRequest"]["artifactId"].is_null()
        });
        let task = orchard.task(task);
        let sent = task["pullRequest"].clone();
        assert_eq!(sent["state"], "opened", "{sent}");
        assert_eq!(sent["notLinked"], false, "{sent}");
        let artifacts = task["artifacts"].as_array().unwrap();
        assert_eq!(artifacts.len(), 1, "{artifacts:?}");
        assert_eq!(artifacts[0]["artifact"]["id"], sent["artifactId"]);
        assert_eq!(self.branches(), 1);
        assert_eq!(self.head(text(&sent["branch"])), sent["commit"]);
        sent
    }
}

pub fn pull_request(task: &str) -> String {
    format!("/api/tasks/{task}/pull-request")
}

pub fn kind(orchard: &Orchard, kind: &str) -> Value {
    let all = orchard.get("/api/kinds");
    let mut all = all["attached"].as_array().unwrap().iter();
    let one = all.find(|one| one["id"] == kind);
    one.expect("it is there").clone()
}

pub fn shown(orchard: &Orchard, of: &str) -> Value {
    kind(orchard, of)["shown"].clone()
}

/// What the owner wants to be different, everywhere and at places.
pub fn differs(orchard: &Orchard, defaults: Value, places: Value) {
    let text =
        json!({"format": 1, "kind": KIND, "defaults": {"actions": defaults}, "places": places});
    let now = kind(orchard, KIND);
    let after = now.pointer("/override/number").cloned();
    let new = json!({
        "text": text.to_string(), "after": after.unwrap_or(json!(0)), "files": now["shown"],
    });
    let path = format!("/api/kinds/{}/override", KIND.replace('/', "%2F"));
    orchard.tap(&path, &new);
}

pub fn agree(orchard: &Orchard) {
    agree_to(orchard, KIND);
}

pub fn agree_to(orchard: &Orchard, kind: &str) {
    let now = self::kind(orchard, kind);
    let mut shown = json!({ "shown": now["shown"] });
    if let Some(number) = now.pointer("/override/number") {
        shown["override"] = number.clone();
    }
    let kind = kind.replace('/', "%2F");
    orchard.tap(&format!("/api/kinds/{kind}/agree"), &shown);
}

/// The owner lets the project merge by itself.
pub fn merges_by_itself(orchard: &Orchard, project: &str) {
    let rule = rule_by_itself(orchard, "merge");
    orchard.tap(&format!("/api/projects/{project}/rules"), &rule);
}

/// It happens as soon as the pull request is open.
pub fn rule_by_itself(orchard: &Orchard, action: &str) -> Value {
    let kind = kind(orchard, KIND);
    let mut all = kind["actions"].as_array().unwrap().iter();
    let one = all.find(|one| one["name"] == action).unwrap();
    json!({"kindId": KIND, "action": action, "who": "by_itself", "input": [],
        "conditions": [{"field": "state", "is": "open"}], "shown": one["shown"], "number": 0})
}

/// The only link of what was sent.
pub fn link(orchard: &Orchard, sent: &Value) -> Value {
    let one = orchard.get(&format!("/api/artifacts/{}", text(&sent["artifactId"])));
    assert_eq!(one["links"].as_array().unwrap().len(), 1, "{one}");
    one["links"][0].clone()
}

/// In words of the owner.
pub fn mine(would: &Value) -> Value {
    let mut send = send_all(would);
    send["title"] = "Ring at eight".into();
    send["text"] = "Mine".into();
    send["draft"] = false.into();
    send
}

/// The same as a draft, at which no choice of the owner acts.
pub fn draft(would: &Value) -> Value {
    let mut send = mine(would);
    send["draft"] = true.into();
    send
}

pub fn opens(orchard: &Orchard, project: &str, was: &Value, kind: &str) -> Value {
    let mut next = was.clone();
    next["opens"] = kind.into();
    let path = format!("/api/projects/{project}/upstream");
    let mut tap = with_id(&json!({ "upstream": next, "was": was }));
    orchard.tap(&path, &tap);
    // The same tap says one thing only.
    tap["upstream"]["opens"] = "another/one".into();
    let (_, why) = orchard.refused(&path, &tap);
    assert!(why.contains("already sent with something else"), "{why}");
    next
}

pub fn take_off(orchard: &Orchard, link: &Value) {
    let off = json!({ "number": link["number"], "endsYes":link["unlinkEndsYes"] });
    orchard.tap(&format!("/api/links/{}/unlink", text(&link["id"])), &off);
}

/// Data that an older program wrote. What was sent there is open as #7. Gives the task and its project.
pub fn from_before(desk: &Desk, dump: &str) -> (&'static str, String) {
    desk.place.new_database(dump);
    let one = |question: &str| desk.place.rows(question).remove(0);
    let repo = json!({"full_name": "tide/timer"});
    let there = json!([{"number": 7, "title": "Ring at eight", "body": "Mine", "draft": false,
        "state": "open", "merged_at": null, "base": {"ref": "main", "repo": repo},
        "head": {"sha": one("SELECT commit_id FROM sendings"), "repo": repo}}]);
    fs::write(desk.github.join("all"), there.to_string()).unwrap();
    ("t2", one("SELECT id FROM projects"))
}

/// How the newest action at what was sent went, after another look there.
pub fn request(orchard: &Orchard, sent: &Value) -> Value {
    let look = format!("/api/artifacts/{}/look", text(&sent["artifactId"]));
    orchard.tap(&look, &json!({}))["actions"][0].clone()
}

pub const HERE: &str = "github.com/Tide/Timer";

pub fn hides(orchard: &Orchard) {
    let hide = json!({ HERE: {"actions": {"create": {"hide": true}}} });
    differs(orchard, json!({}), hide);
}

pub fn with_id(tap: &Value) -> Value {
    let mut tap = tap.clone();
    tap["requestId"] = new_id().into();
    tap
}

/// The worker changes a file with these steps, asks for a pull request twice and hands in.
pub fn works(desk: &Desk, steps: &str, wish: Option<&Value>) {
    let asks = wish.map(|wish| format!("call create_artifact {wish}\n").repeat(2));
    let script = format!(
        "call take_messages {{}}\nappend notes.txt x\n{steps}{}call finish_phase {{\"summary\": \
         \"Secret words of the worker\", \"gaps\": [\"A gap\"], \"handled\": \"$ids\"}}\nfinish\n",
        asks.unwrap_or_default()
    );
    desk.place.script("implement", &script);
}

/// A project whose only check runs this.
pub fn project(orchard: &Orchard, desk: &Desk, check: &[&str]) -> String {
    let checks = match check {
        [] => json!([]),
        check => json!([{ "name": "Rings", "command": check }]),
    };
    let project = orchard.add_project_with(&desk.place, &checks);
    let at = json!({ "host": "github.com", "repository": "tide/timer", "branch": "main" });
    let path = format!("/api/projects/{project}/upstream");
    orchard.tap(&path, &json!({ "upstream": at }));
    project
}

pub const PASSES: &[&str] = &["test", "-f", "notes.txt"];

pub fn nothing_left(desk: &Desk) {
    assert_eq!(desk.branches(), 0);
    assert_eq!(desk.asked("create"), [Value::Null; 0]);
    assert_eq!(desk.by_gh(), 0);
}

pub fn wish_tap(task: &str, what: &str) -> String {
    format!("/api/tasks/{task}/wish/{what}")
}

/// Nothing of it happens, however long somebody waits. A right that acts does so at once.
pub fn stays_so(orchard: &Orchard, desk: &Desk, task: &str) {
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(desk.asked("create"), [Value::Null; 0]);
    let sent = orchard.task(task)["pullRequest"]["state"].clone();
    assert!([Value::Null, json!("half")].contains(&sent), "{sent}");
}

pub fn pause(orchard: &Orchard, project: &str) {
    let path = format!("/api/projects/{project}/pause");
    let newest = orchard.get(&path)["newest"].clone();
    orchard.tap(&path, &json!({ "newest": newest }));
}

pub fn go_on(orchard: &Orchard, project: &str) {
    let newest = orchard.get(&format!("/api/projects/{project}/pause"))["newest"].clone();
    let on = json!({ "pause": newest, "starts": [] });
    orchard.tap(&format!("/api/projects/{project}/go-on"), &on);
}

pub fn signs_in(desk: &Desk, login: &str, id: i64) {
    let one = json!({ "login": login, "id": id });
    fs::write(desk.github.join("account"), one.to_string()).unwrap();
}

pub fn parallel_reviews(desk: &Desk, skip: bool) -> [&'static str; 2] {
    let pack = desk.place.path("packs/together");
    let flow = pack.join("workflows/change");
    fs::create_dir_all(&flow).unwrap();
    fs::write(
        pack.join("pack.json"),
        json!({"format":1,"name":"together","version":"1.0.0","description":"Review together.",
        "skills":[], "workflows":["change"]})
        .to_string(),
    )
    .unwrap();
    let names = ["Code", "Tests"];
    let reviews = names.map(|name| json!({"name":name,"purpose":format!("Check {name}."),"proof":"A word.","skills":[], "readOnly":true, "review":true}));
    let mut flow_json = json!({"version":"1.0.0","name":"Change","description":"One change.",
        "phases":[{"name":"Build","steps":[{"name":"Implement","purpose":"Build it.","proof":"A file.","skills":[],"readOnly":false}]},
        {"name":"Review","parallel":true,"steps":reviews}]});
    if skip {
        flow_json["phases"].as_array_mut().unwrap().push(json!({"name":"Later","optional":"When a report helps.","steps":[
            {"name":"Report","purpose":"Sum up.","proof":"What changed.","skills":[],"readOnly":true}
        ]}));
    }
    fs::write(flow.join("workflow.json"), flow_json.to_string()).unwrap();
    fs::write(flow.join("design.md"), DESIGN).unwrap();
    for name in ["code", "tests"] {
        desk.place.script(name, "call get_brief {}\ncall finish_phase {\"summary\":\"Checked.\",\"review\":\"clear\",\"scope\":\"inside\",\"gaps\":[]}\nfinish\n");
    }
    names
}
