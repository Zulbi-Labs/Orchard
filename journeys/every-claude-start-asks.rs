// Guards rights, tap: nothing begins on a Claude plan without the owner's own yes
// Runs with: start
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! Nothing begins on somebody's Claude plan unless they said yes to that task or action, now or before.
//! Decision 003 says why. The functions that can lead to a start are read from the code, so that a new one
//! fails here until somebody says which artifact type it is. Another call inside one of them is not seen. Each way
//! without a tap is played twice with the same steps: on a stand-in, where it starts, and on a plan with a
//! played Claude Code, which writes down that it began.

#[allow(dead_code)]
mod opening;
mod places;
mod program;
#[allow(dead_code)]
mod reviewed;
#[allow(dead_code)]
mod sending;
mod shop;
#[allow(dead_code)] // Each journey uses its own part of it.
mod switch;

use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};

use program::*;
use serde_json::{Value, json};
use switch::Outside;

const CLAUDE: &str = "claude";
/// What the same steps do on each account.
const ACCOUNTS: [(&str, bool); 2] = [(STAND_IN, true), (CLAUDE, false)];
const BUILD: &str = "Implement";
/// Free on a disk with 500 GB, in millions of bytes.
const PLENTY: u64 = 200_000;
/// Too little for a start.
const LITTLE: u64 = 5_000;

mod start_paths;
use start_paths::{WAYS, Way::*};

/// The functions below this folder with such a line, each with the first one. Their names have the whole
/// path, because several files have the same name.
fn functions_with(name: &str, folder: &Path, words: &[&str], all: &mut BTreeMap<String, String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_stem().unwrap().to_str().unwrap();
        if path.is_dir() {
            functions_with(&format!("{name}/{file}"), &path, words, all);
        }
        if path.extension().is_none_or(|kind| kind != "rs") {
            continue;
        }
        let code = fs::read_to_string(&path).unwrap();
        let mut function = "";
        for line in code.lines().map(str::trim_start) {
            if line.starts_with("mod tests {") {
                break;
            }
            let begins = line.split_once("fn ").filter(|(before, _)| {
                let mut words = before.split_whitespace();
                words.all(|word| word.starts_with("pub") || ["async", "const"].contains(&word))
            });
            if let Some((_, rest)) = begins {
                function = rest.split(['(', '<']).next().unwrap();
            } else if !line.starts_with("//") && words.iter().any(|word| line.contains(word)) {
                let key = format!("{name}/{file}::{function}");
                all.entry(key).or_insert_with(|| line.into());
            }
        }
    }
}

#[test]
fn every_run_counts_in_the_write_that_starts_it() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../store/src");
    for word in [
        "INSERT INTO runs(",
        "INSERT INTO workers(",
        "project_limits::check(",
    ] {
        let mut found = BTreeMap::new();
        functions_with("store", &source, &[word], &mut found);
        assert_eq!(
            found.into_keys().collect::<Vec<_>>(),
            ["store/workers::insert_worker"],
            "{word}"
        );
    }
}

#[test]
fn every_way_to_start_is_known() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = BTreeMap::new();
    let begins = [
        ".launch(",
        ".launch_with(",
        // What the owner's taps call, here and in the store.
        ".start(",
        ".resume(",
        ".ask_lead(",
        ".write_to_lead(",
        ".begin_with_lead(",
        ".start_review(",
        ".begin_review(",
        ".begin_review_repair(",
        ".create_review(",
        ".start_thread(",
        ".begin_thread(",
        ".write_in_thread(",
        ".write_there(",
        ".interrupt_with_note(",
        ".interrupt_lead(",
        ".interrupt_thread(",
        // What the store makes for nobody's tap.
        ".start_approved(",
        ".continue_awaited(",
        ".go_on_after_limit(",
        ".start_lead(",
        ".start_interrupted(",
        "store.replace(",
    ];
    functions_with("host", &source.join("host/src"), &begins, &mut found);
    let makes = [
        "insert_worker(",
        "first_worker(",
        "next_run(",
        " follow(",
        "hand_over(",
        ".start(&mut tx",
        ".start(tx",
        "start_or_not(",
        "Trigger::",
        "Asker::",
    ];
    functions_with("store", &source.join("store/src"), &makes, &mut found);
    let new = found
        .iter()
        .filter(|(way, _)| !WAYS.iter().any(|(known, _)| known == way));
    let new: Vec<_> = new.collect();
    assert!(
        new.is_empty(),
        "say in WAYS who said yes to these: {new:#?}"
    );
    let gone = WAYS.iter().filter(|(way, _)| !found.contains_key(*way));
    let gone: Vec<_> = gone.map(|(way, _)| way).collect();
    assert!(gone.is_empty(), "no start any more: {gone:#?}");
    let here = include_str!("every-claude-start-asks.rs");
    for (way, kind) in WAYS {
        if let ByItself(case) | Same(case) = kind {
            assert!(
                here.contains(&format!("fn {case}()")),
                "{way} has no {case}"
            );
        }
    }
}

/// The two agents do the same: they say that they began, wait, and end as they are told. What an agent
/// asks of Orchard this test asks for them.
struct World {
    outside: Outside,
    host: Option<Orchard>,
    project: String,
}

/// On a Mac a Host that is stopped in the middle of a run leaves the short link to its scratch folder.
impl Drop for World {
    fn drop(&mut self) {
        drop(self.host.take());
        let runs = fs::read_dir(self.place().data().join("scratch"));
        for run in runs.into_iter().flatten().flatten() {
            let _ = orchard_runner::remove_short_way(&run.path());
        }
    }
}

impl World {
    fn new() -> Self {
        let outside = Outside::at(Place::lasting());
        let place = &outside.place;
        let agent = place.path("agent.sh");
        let [began, over] = ["began", "over"].map(|name| place.path(name));
        let steps = format!(
            "echo \"$1\" >> '{began}'\nuntil [ -e '{over}' ]; do sleep 0.05; done\nrm '{over}'\n",
            began = began.display(),
            over = over.display()
        );
        fs::write(&agent, steps).unwrap();
        let claude = made_up(place, CLAUDE);
        claude(&format!(
            r#"here=$(dirname "$0")
case "$*" in
  auth*) exec cat "$here/who";;
  *--replay-user-messages*) ;;
  *--input-format*) [ -f "$here/models" ] || exit 1
    read -r line; cat "$here/models"; cat; exit 0;;
esac
printf '%s\0' "$PWD" "$CLAUDE_CODE_TMPDIR" "$@" > "$here/launch"
[ -f "$here/silent" ] || echo '{{"type":"system","subtype":"init","model":"claude-opus-5-6","mcp_servers":[{{"name":"orchard","status":"connected"}}]}}'
sh '{agent}' claude
if [ -e "$here/limit" ]; then
  echo "{{\"type\":\"rate_limit_event\",\"rate_limit_info\":{{\"status\":\"rejected\",\"resetsAt\":$(($(date +%s) + 3600))}}}}"
  echo '{{"type":"result","subtype":"success","is_error":true,"result":"You have hit your limit"}}'
  exit 1
fi
echo '{{"type":"result","subtype":"success","is_error":false,"result":"Done"}}'
"#,
            agent = agent.display()
        ));
        let mut world = Self {
            outside,
            host: None,
            project: String::new(),
        };
        world.signs_in("anna");
        world.free(PLENTY);
        world.scripts("finish");
        world.start();
        // Everything that the owner can allow for an account is allowed.
        for (account, _) in ACCOUNTS {
            let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
            let path = format!("/api/accounts/{account}/budget");
            world.host().tap(&path, &budget);
        }
        world.project = world.host().add_project_with(world.place(), &json!([]));
        world
    }

    fn place(&self) -> &Place {
        &self.outside.place
    }

    fn host(&self) -> &Orchard {
        self.host.as_ref().unwrap()
    }

    fn start(&mut self) {
        let disk = self.place().path("disk");
        let limits = format!("{LIMITS}|look for room=100|waiting for sign-in=100");
        let (hold, _) = self.hold();
        let variables = [
            ("ORCHARD_HOLD_AT", &*hold),
            ("ORCHARD_DISK", disk.to_str().unwrap()),
            ("ORCHARD_LIMITS", &limits),
        ];
        let program = own(env!("CARGO_BIN_EXE_orchard"));
        self.host = Some(Orchard::start_with(&program, self.place(), &variables));
        self.is_asked();
    }

    /// Between the end of an interrupted agent and its next run. It holds nothing until it is put on.
    fn hold(&self) -> (String, Hold) {
        Hold::at(self.place(), "interrupt is due")
    }

    fn is_asked(&self) {
        let shown = self.host().tap("/api/accounts/claude/ask", &json!({}));
        assert_eq!(shown["account"]["available"], true, "{shown}");
    }

    fn again(&mut self) {
        assert!(self.host.take().unwrap().stop().success());
        self.start();
    }

    fn signs_in(&self, who: &str) {
        let who = json!({
            "loggedIn": true, "authMethod": "claude.ai", "email": format!("{who}@example.invalid"),
            "orgId": "7",
        });
        fs::write(self.place().path("tools/who"), who.to_string()).unwrap();
    }

    /// Replaced at once, because Orchard can read it at any moment.
    fn free(&self, millions: u64) {
        let new = self.place().path("disk.new");
        fs::write(&new, format!("{millions} 500000")).unwrap();
        fs::rename(new, self.place().path("disk")).unwrap();
    }

    /// How every agent ends once it is told to: with `finish` or at its `limit`.
    fn scripts(&self, end: &str) {
        let agent = self.place().path("agent.sh");
        let steps = format!("run sh {} {STAND_IN}\n{end}\n", agent.display());
        for name in ["implement", "verify", "review", "lead"] {
            self.place().script(name, &steps);
        }
        if end != "finish" {
            fs::write(self.place().path("tools/limit"), "").unwrap();
        }
    }

    /// The accounts on which an agent really began, in order.
    fn began(&self) -> Vec<String> {
        let began = fs::read_to_string(self.place().path("began")).unwrap_or_default();
        began.lines().map(str::to_owned).collect()
    }

    fn until_began(&self, expected: &[&str]) {
        let since = Instant::now();
        while self.began().len() < expected.len() {
            let runs =
                "SELECT phase||' '||generation||' '||ifnull(ending,'')||' '||detail FROM runs";
            assert!(
                since.elapsed().as_secs() < 30,
                "only {:?} began: {:#?}",
                self.began(),
                self.place().rows(runs)
            );
            sleep(Duration::from_millis(40));
        }
        assert_eq!(self.began(), expected);
    }

    /// The next agent that looks ends now.
    fn ends(&self) {
        let over = self.place().path("over");
        fs::write(&over, "").unwrap();
        let since = Instant::now();
        while over.exists() {
            assert!(since.elapsed().as_secs() < 30, "no agent ends");
            sleep(Duration::from_millis(40));
        }
    }

    fn task(&self, title: &str) -> String {
        self.host().add_task(&self.project, title)
    }

    /// The owner's tap on Start.
    fn starts(&self, task: &str, name: &str, account: &str) {
        let is_ready = |phase: &Value| phase["baseCommit"].is_string();
        let shown = self.host().until(task, name, is_ready);
        let (path, mut body) = start(&shown, name);
        self.host().choose(&mut body, account);
        self.host().tap(&path, &body);
    }

    /// A call of the agent that works on this phase.
    fn asks(&self, task: &str, name: &str, tool: &str, given: &Value) -> Value {
        let shown = self.host().task(task);
        call(self.place(), phase(&shown, name), tool, given).unwrap()
    }

    /// Its agent does its work, and the owner accepts it.
    fn is_done(&self, task: &str, name: &str) {
        self.asks(task, name, "get_brief", &json!({}));
        let mut done = json!({ "summary": "Quiet at night", "gaps": [] });
        if name == "Review" {
            done["review"] = "clear".into();
        }
        self.asks(task, name, "finish_phase", &done);
        self.ends();
        self.host().until_status(task, name, "result");
        self.host().accept(task, name, true);
    }

    /// Orchard looks at every change for what may start, each second and when it starts itself.
    fn nothing_more_begins(&mut self, expected: &[&str], what: &str) {
        for _ in 0..2 {
            for _ in 0..3 {
                self.task("Wakes it");
                sleep(Duration::from_millis(500));
                assert_eq!(self.began(), expected, "{what}");
            }
            self.again();
        }
        sleep(Duration::from_millis(1500));
        assert_eq!(self.began(), expected, "{what}, in another Host");
    }

    /// The owner chooses what follows once this account is at its limit. Gives the answer.
    fn at_limit(&self, account: &str, step: &str, onto: &str) -> (u16, Value) {
        let host = self.host();
        let choice = json!({
            "requestId": new_id(), "number": 0, "holds": false,
            "then": {
                "step": step, "accountId": onto, "signedIn": host.signed_in(account),
                "theirs": host.signed_in(onto),
            },
        });
        let path = format!("/api/accounts/{account}/at-limit");
        host.try_tap(&path, &choice).unwrap()
    }

    fn runs(&self) -> Option<i64> {
        self.place().number("SELECT count(*) FROM runs")
    }

    /// On a stand-in the next agent began, and on a Claude plan nobody did.
    fn is_next(&mut self, starts: bool, so_far: &[&str], account: &str, what: &str) {
        match starts {
            true => self.until_began(&[so_far, &[account]].concat()),
            false => {
                self.nothing_more_begins(so_far, what);
                // Not even one that ended before its agent was there.
                assert_eq!(self.runs(), i64::try_from(so_far.len()).ok(), "{what}");
            }
        }
    }
}

#[test]
fn a_yes_to_build_does_not_let_a_review_start_a_claude_plan() {
    for (account, starts) in ACCOUNTS {
        let mut world = World::new();
        sending::made_up_github(world.place());
        world.again();
        let host = world.host();
        opening::agree_to(host, "orchard/pull-request");
        host.tap(
            "/api/kinds/orchard%2Fpull-request/people",
            &json!({"person":"github.com/102","name":"Sam","choose":true}),
        );
        let project = &world.project;
        host.tap(
            &format!("/api/projects/{project}/upstream"),
            &json!({"upstream":{"host":"github.com","repository":"tide/timer","branch":"main"}}),
        );
        let task = host.draft_task(project, "Quiet hours", SMALL_CHANGE, DESIGN);
        let shown = host.task(&task);
        let mut yes = reviewed::yes(host, &task);
        yes["startsItself"] = starts_itself(host, &shown, BUILD);
        host.choose(&mut yes["startsItself"], account);
        yes["reviews"] = json!({"phaseId":phase(&shown,BUILD)["id"],"accountId":account,
            "reviewers":["github.com/102"],"starts":1,"rounds":1,"answer":false});
        let path = reviewed::approve(&task);
        if starts {
            host.tap(&path, &yes);
        } else {
            host.refused(&path, &yes);
            assert_eq!(world.runs(), Some(0));
            yes.as_object_mut().unwrap().remove("reviews");
            host.tap(&path, &yes);
        }
        assert_eq!(
            world.place().number("SELECT count(*) FROM review_rights"),
            Some(i64::from(starts))
        );
    }
}

#[test]
fn allowing_a_provider_to_read_logs_does_not_start_a_claude_plan() {
    for (account, starts) in ACCOUNTS {
        let shop = shop::Shop::new();
        made_up(&shop.place, CLAUDE)(
            r#"
case "$*" in
  auth*) echo '{"loggedIn":true,"authMethod":"claude.ai","email":"owner@example.invalid","orgId":"7"}'; exit 0;;
  *--replay-user-messages*) ;;
  *--input-format*) exit 1;; # It is asked for its models.
esac
touch "$(dirname "$0")/launched"
"#,
        );
        shop.place.script("logs", "call get_brief {}\nalone call answer_logs {\"says\":\"clear\",\"words\":\"All well.\"}\nfinish\n");
        let host = shop.host();
        let (task, artifact) = shop::with_logs(&shop, &host);
        let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
        host.tap("/api/accounts/claude/budget", &budget);
        let permission = json!({ "artifactId": artifact, "accountId": account, "yes": true });
        let shown = host.tap(&format!("/api/tasks/{task}/log-readers"), &permission);
        let agents = shown["rolloutPlans"]["plans"][0]["logs"]["agents"]
            .as_array()
            .unwrap();
        let agent = agents
            .iter()
            .find(|one| one["accountId"] == account)
            .unwrap();
        assert_eq!(agent["getsThem"], true);
        assert_eq!(agent.get("whyNot").is_none(), starts, "{agent}");
        let mut body = approval(&shown);
        body["rollouts"] = shop::read_plans(&shown);
        body["rollouts"][0]["reader"] = json!({ "accountId": account });
        let path = format!("/api/tasks/{task}/approve");
        if starts {
            host.tap(&path, &body);
            shop.merged(&task);
            shop.passes(shop::HOUR, 0.01);
            shop::until_share(&shop, &host, &task, 10);
            shop.passes(shop::DAY, 0.01);
            shop::until_share(&shop, &host, &task, 50);
        } else {
            let (_, why) = host.refused(&path, &body);
            assert!(why.contains("may not read"), "{why}");
            assert!(host.task(&task)["rollouts"].as_array().unwrap().is_empty());
        }
        assert_eq!(
            shop.place.number("SELECT count(*) FROM runs"),
            Some(i64::from(starts))
        );
        assert!(!shop.place.path("tools/launched").exists());
        host.stop();
    }
}

#[test]
fn news_that_an_agent_waited_for_starts_nothing() {
    for (account, starts) in ACCOUNTS {
        let mut world = World::new();
        switch::agree(world.host());
        let task = world.task("Quiet hours");
        world.starts(&task, BUILD, account);
        world.until_began(&[account]);
        world.asks(&task, BUILD, "get_brief", &json!({}));
        let linked = json!({ "names": world.outside.file("new-menu"), "role": "The switch" });
        let linked = world.asks(&task, BUILD, "link_artifact", &linked);
        let on = json!([{
            "artifact": linked["artifact"], "reading": linked["reading"], "events": ["turned_off"],
        }]);
        let wait = json!({ "note": "The next run looks why it was turned off.", "on": on });
        world.asks(&task, BUILD, "wait_for", &wait);
        world.ends();
        world.host().until_status(&task, BUILD, "waits");

        let off = |switch: &mut Value| switch["on"] = false.into();
        world.outside.change("new-menu", off);
        switch::look(world.host(), &json!({ "id": linked["artifact"] }));
        // Orchard waits half a minute for more news.
        for of in ["news_waits SET since=since", "artifact_news SET at=at"] {
            world.place().sql(&format!("UPDATE {of}-30000"));
        }
        let came = |phase: &Value| {
            phase["waitsFor"]["ended"].is_string() || phase["run"]["generation"] == 2
        };
        world.host().until(&task, BUILD, came);
        world.is_next(starts, &[account], account, "the news came");
        if !starts {
            let needs_tap = |phase: &Value| phase["waitsFor"]["needsTap"].is_string();
            world.host().until(&task, BUILD, needs_tap);
        }
    }
}

#[test]
fn the_end_of_a_limit_starts_nothing() {
    for (account, starts) in ACCOUNTS {
        let mut world = World::new();
        world.scripts("limit 3600");
        let (status, said) = world.at_limit(account, "reset", account);
        assert_eq!(status, if starts { 200 } else { 422 }, "{said}");
        if !starts {
            // Not even if the choice stands there with whoever is signed in, as another program could
            // have left it. The owner can choose this account only as the backup of another one.
            let (status, said) = world.at_limit(STAND_IN, "backup", CLAUDE);
            assert_eq!(status, 200, "{said}");
            world.place().sql(
                "UPDATE limit_choices SET step='reset', account=onto, person=onto_person,
                known_as=onto_known_as",
            );
        }
        let task = world.task("Quiet hours");
        world.starts(&task, BUILD, account);
        world.until_began(&[account]);
        world.asks(&task, BUILD, "get_brief", &json!({}));
        world.ends();
        let shown = world.host().until_status(&task, BUILD, "stopped");
        let run = &phase(&shown, BUILD)["run"];
        assert_eq!(run["atLimit"], true, "{run}");
        world.place().sql(
            "UPDATE runs SET limited_until=limited_until-7200,
            ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours')",
        );
        world.is_next(starts, &[account], account, "the limit is over");
        if !starts {
            let taps = |phase: &Value| phase["afterLimit"]["next"] == "taps";
            let shown = world.host().until(&task, BUILD, taps);
            assert_eq!(phase(&shown, BUILD)["limitIsOver"], true);
        }
    }
}

/// The owner can name a Claude plan as the backup of another account. That puts a button at the work.
#[test]
fn a_backup_on_a_claude_plan_waits_for_a_tap() {
    let mut world = World::new();
    world.scripts("limit 3600");
    let (status, said) = world.at_limit(STAND_IN, "backup", CLAUDE);
    assert_eq!(status, 200, "{said}");
    let task = world.task("Quiet hours");
    world.starts(&task, BUILD, STAND_IN);
    world.until_began(&[STAND_IN]);
    world.asks(&task, BUILD, "get_brief", &json!({}));
    world.ends();
    let shown = world
        .host()
        .until(&task, BUILD, |phase| phase["afterLimit"].is_object());
    let after = &phase(&shown, BUILD)["afterLimit"];
    assert_eq!(
        (&after["next"], &after["accountId"]),
        (&json!("taps"), &json!(CLAUDE))
    );
    world.is_next(false, &[STAND_IN], CLAUDE, "a Claude plan is the backup");
}

#[test]
fn a_question_starts_no_lead() {
    for (account, starts) in ACCOUNTS {
        let mut world = World::new();
        let lead = json!({ "accountId": account, "startsItself": true });
        let path = format!("/api/projects/{}/lead", world.project);
        let shown = world.host().tap(&path, &lead);
        assert_eq!(shown["lead"]["startsItself"], starts, "{shown}");
        if !starts {
            // Not even if the setting says so, as another program could have left it.
            assert!(world.host.take().unwrap().stop().success());
            world
                .place()
                .sql("UPDATE projects SET lead_starts_itself=1");
            world.start();
        }
        let task = world.task("Quiet hours");
        world.starts(&task, BUILD, STAND_IN);
        world.until_began(&[STAND_IN]);
        world.asks(&task, BUILD, "get_brief", &json!({}));
        let asks = json!({
            "kind": "clarification", "goal": "Test it", "situation": "One file.",
            "ask": "Where do the cases go?", "blocking": true, "safeDefault": "Wait.",
        });
        world.asks(&task, BUILD, "request_help", &asks);
        world.ends();
        world.is_next(starts, &[STAND_IN], account, "a worker asked");
        if !starts {
            let shown = world.host().task(&task);
            assert_eq!(open_question(&shown)["with"], "owner");
        }
    }
}

/// What Claude Code received at one start.
struct Received {
    flags: Vec<String>,
    /// Without the folders that are exactly this start's own.
    settings: String,
    /// By which it reaches its scratch folder. On a Mac this is a short link.
    temporary: String,
    scratch: String,
}

/// Each run gets fresh folders and its own connection to Orchard. Compare the settings and
/// command line as Claude Code receives them, apart from those names and the conversation ID.
/// The names have to be those of exactly this start.
fn received(world: &World, task: &str, start: u32) -> Received {
    let launch = fs::read_to_string(world.place().path("tools/launch")).unwrap();
    let mut args = launch.split_terminator('\0');
    let folder = args.next().unwrap();
    let temporary = args.next().unwrap();
    let shown = world.host().task(task);
    let run = format!("{}-{start}", text(&phase(&shown, BUILD)["id"]));
    let data = world.place().data();
    let own = |kind: &str| data.join(kind).join(&run).to_str().unwrap().to_owned();
    let scratch = own("scratch");
    assert_eq!(folder, own("work"));
    let mut reads = vec![json!(folder), json!(scratch)];
    if cfg!(target_os = "linux") {
        assert_eq!(temporary, scratch);
    } else {
        // Claude Code passes over a longer one.
        let name = temporary.strip_prefix("/private/tmp/orch-");
        assert_eq!(name.map(str::len), Some(8), "{temporary}");
        assert_eq!(fs::read_link(temporary).unwrap(), Path::new(&scratch));
        reads.push(json!(temporary));
    }
    let mut settings = None;
    let mut flags = Vec::new();
    while let Some(arg) = args.next() {
        match arg {
            "--session-id" | "--resume" | "--mcp-config" => {
                args.next().unwrap();
            }
            // On the next start Orchard names the model that the first run reported.
            "--model" => assert_eq!(args.next(), Some("claude-opus-5-6")),
            "--settings" => {
                let file = fs::read_to_string(args.next().unwrap()).unwrap();
                let mut given: Value = serde_json::from_str(&file).unwrap();
                let files = &mut given["sandbox"]["filesystem"];
                assert_eq!(files["allowWrite"].take(), json!([scratch]));
                let more = files["allowRead"].as_array_mut().unwrap();
                assert_eq!(more.drain(..reads.len()).collect::<Vec<_>>(), reads);
                // Two starts that both reach the folders of all runs look the same.
                for all in [data.as_path(), Path::new(temporary).parent().unwrap()] {
                    let reaches = |path: &Path| path.starts_with(all) || all.starts_with(path);
                    assert!(!more.iter().any(|path| reaches(Path::new(text(path)))));
                }
                let rest = given.to_string();
                assert!(!rest.contains("ITS WORK") && !rest.contains("/.."));
                // A path, and a rule, which has one slash more.
                let rest = rest.replace(&format!("\"{folder}/"), "\"ITS WORK/");
                settings = Some(rest.replace(&format!("(/{folder}/"), "(ITS WORK/"));
            }
            _ => flags.push(arg.to_owned()),
        }
    }
    let settings = settings.unwrap();
    // Neither this run nor another one is named anywhere else.
    let all = format!("{settings}{}", flags.concat());
    for runs in [
        data.join("work"),
        data.join("scratch"),
        "/private/tmp/orch-".into(),
    ] {
        assert!(!all.contains(runs.to_str().unwrap()), "{}", runs.display());
    }
    Received {
        flags,
        settings,
        temporary: temporary.to_owned(),
        scratch,
    }
}

#[cfg_attr(on_a_mac_too, doc = "Only there a link leads to the scratch folder")]
#[test]
fn an_answer_gives_claude_the_owners_words_and_no_more_access() {
    let world = World::new();
    let task = world.task("Test the change");
    world.starts(&task, BUILD, CLAUDE);
    world.until_began(&[CLAUDE]);
    let before = received(&world, &task, 1);
    let brief = world.asks(&task, BUILD, "get_brief", &json!({}));
    let grant = "Grant Bash for this phase";
    let asks = json!({
        "kind": "permission", "goal": "Run the tests", "situation": "A command was refused.",
        "ask": "May I run Bash commands in this worktree?", "blocking": true,
        "subjectRevision": brief["design"]["subjectRevision"], "requestedScope": "Bash",
        "recommendation": grant, "safeDefault": "Wait.",
        "options": [
            {"label": grant, "consequence": "I run the tests."},
            {"label": "Skip the tests", "consequence": "The change is untested."}
        ],
    });
    world.asks(&task, BUILD, "request_help", &asks);
    world.ends();
    let host = world.host();
    let shown = host.until_status(&task, BUILD, "asks");
    let question = open_question(&shown);
    assert_eq!(question["recommendation"], question["options"][0]["label"]);
    let (path, mut body) = answer_and_go_on(host, &shown);
    host.choose(&mut body["continues"], CLAUDE);
    world.free(LITTLE);
    host.tap(&path, &body);
    fs::write(world.place().path("tools/who"), r#"{"loggedIn":false}"#).unwrap();
    host.tap("/api/accounts/claude/ask", &json!({}));
    let waiting = host.task(&task);
    let answer = &phase(&waiting, BUILD)["goesOn"];
    assert_eq!(answer["says"], "Sign in to Claude Code.", "{answer}");
    assert_eq!(answer["holds"], true);
    assert!(
        host.get("/api/inbox")
            .to_string()
            .contains("Sign in to Claude Code.")
    );
    world.signs_in("anna");
    world.free(PLENTY);
    world.until_began(&[CLAUDE, CLAUDE]);
    let after = received(&world, &task, 2);
    assert!(after.flags == before.flags, "Claude’s access flags changed");
    let same = after.settings == before.settings;
    assert!(same, "Claude’s sandbox settings changed");
    let earlier = fs::canonicalize(&before.temporary).ok();
    assert_ne!(
        earlier,
        Some(after.scratch.into()),
        "each start has its own"
    );
    world.asks(&task, BUILD, "get_brief", &json!({}));
    let heard = world.asks(&task, BUILD, "take_messages", &json!({}));
    assert_eq!(heard["messages"][0]["chosen"]["label"], grant, "{heard}");
    world.ends();
}

/// The one way in which something begins on a Claude plan without a tap at that moment: the owner named
/// it before. Then it begins once, and what they did not name does not begin.
#[test]
fn a_yes_from_before_starts_what_it_names_and_nothing_else() {
    let mut world = World::new();
    let [task, other] = ["Quiet hours", "Alarms"].map(|title| world.task(title));
    let shown = world
        .host()
        .until(&task, BUILD, |phase| phase["baseCommit"].is_string());
    let (path, body) = by_itself(world.host(), &shown, CLAUDE, &[BUILD, "Verify"]);
    world.host().tap(&path, &body);
    world.until_began(&[CLAUDE]);
    world.is_done(&task, BUILD);
    world.until_began(&[CLAUDE; 2]);
    world.is_done(&task, "Verify");
    world.nothing_more_begins(&[CLAUDE; 2], "Review was not named");
    assert_eq!(world.runs(), Some(2));
    for (task, name) in [(&task, "Review"), (&other, BUILD)] {
        assert_eq!(phase(&world.host().task(task), name)["status"], "ready");
    }
}

fn ask_where(world: &World, task: &str) {
    let ask = json!({
        "kind": "clarification", "goal": "Test it", "situation": "One file.",
        "ask": "Where do the cases go?", "blocking": true, "safeDefault": "Wait.",
        "options": [
            {"label":"Beside the code","consequence":"The cases stay close to the change."},
            {"label":"In tests","consequence":"The cases stay together."}
        ],
    });
    world.asks(task, BUILD, "request_help", &ask);
}

const FULL: &str = "claude-opus-5-6";

fn forget_model(world: &World) {
    let place = world.place();
    place.sql("UPDATE conversations SET model=NULL");
    place.rows("DELETE FROM run_models");
    fs::write(place.path("tools/silent"), "").unwrap();
    let list =
        json!({"type":"control_response","response":{"response":{"models":[{"value":FULL}]}}});
    fs::write(place.path("tools/models"), format!("{list}\n")).unwrap();
}

fn same_with_choice(world: &World, task: &str, step: &str, way: &str) {
    world.until_began(&[CLAUDE, CLAUDE]);
    let launch = fs::read_to_string(world.place().path("tools/launch")).unwrap();
    assert!(launch.contains("--resume\0"), "{way}: {launch:?}");
    assert!(
        launch.contains("--model\0claude-opus-5-6\0"),
        "{way}: {launch:?}"
    );
    // The tool can write its arguments before the Host returns from starting it.
    world.host().until(task, step, |_| {
        world
            .place()
            .number("SELECT count(*) FROM conversations WHERE model IS NOT NULL")
            == Some(1)
    });
    assert_eq!(
        world.place().rows("SELECT model FROM conversations"),
        [FULL],
        "{way}"
    );
}

#[test]
fn the_next_step_keeps_the_conversation_with_the_approved_full_name() {
    let world = World::new();
    let host = world.host();
    let task = host.add_task_with(&world.project, "Quiet hours", "engineering/fix-a-bug");
    world.starts(&task, "Reproduce", CLAUDE);
    world.until_began(&[CLAUDE]);
    world.is_done(&task, "Reproduce");
    forget_model(&world);
    let shown = host.until(&task, "Fix", |p| p["baseCommit"].is_string());
    let (path, mut body) = by_itself(host, &shown, STAND_IN, &["Fix"]);
    let id = &phase(&shown, "Fix")["id"];
    body["agents"] = json!([{
        "phaseId":id,"accountId":CLAUDE,"signedIn":host.signed_in(CLAUDE),"asks":{"model":FULL}
    }]);
    body["choices"] = json!([{"phaseId":id,"accountId":CLAUDE,"source":"same","model":FULL}]);
    for choice in [Value::Null, json!("claude-opus-4-1")] {
        let mut invalid = body.clone();
        invalid["agents"][0]["asks"]["model"] = choice.clone();
        invalid["choices"][0]["model"] = choice;
        host.refused(&path, &invalid);
        assert_eq!(world.runs(), Some(1));
    }
    host.tap(&path, &body);
    same_with_choice(&world, &task, "Fix", "approved");
}

#[test]
fn choosing_a_listed_model_fills_the_gap_in_the_same_conversation() {
    for way in ["continue", "repeat", "restart", "limit", "answer"] {
        let mut world = World::new();
        if way == "limit" {
            world.scripts("limit 3600");
        }
        let task = world.task("Quiet hours");
        let host = world.host();
        let shown = host.until(&task, BUILD, |p| p["baseCommit"].is_string());
        let (path, mut body) = start(&shown, BUILD);
        host.choose(&mut body, CLAUDE);
        if matches!(way, "answer" | "repeat") {
            body["asks"] = json!({"model":FULL});
        }
        host.tap(&path, &body);
        world.until_began(&[CLAUDE]);
        world.asks(&task, BUILD, "get_brief", &json!({}));
        if way == "answer" {
            ask_where(&world, &task);
        }
        world.ends();
        let status = if way == "answer" { "asks" } else { "stopped" };
        host.until_status(&task, BUILD, status);
        if way == "limit" {
            world.place().sql(
                "UPDATE runs SET limited_until=limited_until-7200,
                ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours')",
            );
        }
        forget_model(&world);
        if way != "continue" {
            world.again();
        }
        let host = world.host();
        let shown = host.until_status(&task, BUILD, status);
        if way == "answer" {
            let (path, mut body) = answer_and_go_on(host, &shown);
            host.choose(&mut body["continues"], CLAUDE);
            body["continues"]["asks"] = json!({"model":FULL});
            host.tap(&path, &body);
        } else {
            let (path, mut body) = resume(&shown, BUILD);
            host.choose(&mut body, CLAUDE);
            for asks in [Value::Null, json!({"model":"claude-opus-4-1"})] {
                body["asks"] = asks;
                let (_, why) = host.refused(&path, &body);
                assert!(why.contains("Choose a model"), "{way}: {why}");
                assert_eq!(world.runs(), Some(1));
            }
            body["asks"] = json!({"model":FULL});
            host.tap(&path, &body);
        }
        same_with_choice(&world, &task, BUILD, way);
    }
}

#[test]
fn work_under_way_at_the_upgrade_keeps_the_recorded_name_behind_opus() {
    for way in ["answer", "interrupt", "restart", "limit"] {
        let mut world = World::new();
        if way == "limit" {
            world.scripts("limit 3600");
        }
        let task = world.task("Quiet hours");
        let host = world.host();
        let shown = host.until(&task, BUILD, |p| p["baseCommit"].is_string());
        let (path, mut body) = start(&shown, BUILD);
        host.choose(&mut body, CLAUDE);
        body["asks"] = json!({"model": "opus"});
        host.tap(&path, &body);
        world.until_began(&[CLAUDE]);
        let launch = || fs::read_to_string(world.place().path("tools/launch")).unwrap();
        assert!(launch().contains("--model\0opus\0"));
        world.asks(&task, BUILD, "get_brief", &json!({}));
        let (_, hold) = world.hold();
        match way {
            "answer" => {
                ask_where(&world, &task);
                world.ends();
                host.until_status(&task, BUILD, "asks");
            }
            "interrupt" => {
                hold.on();
                let (path, mut note) = note(&host.task(&task), BUILD, "Leave the alarm alone.");
                note["interrupt"] = true.into();
                note["requestId"] = new_id().into();
                host.tap(&path, &note);
                hold.until_there();
            }
            "limit" => {
                world.ends();
                host.until_status(&task, BUILD, "stopped");
                world.place().sql(
                    "UPDATE runs SET limited_until=limited_until-7200,
                    ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours')",
                );
            }
            _ => {}
        }
        let old = world.host.take().unwrap();
        if way == "interrupt" {
            old.signal("-KILL");
            old.died();
            hold.go_on();
        } else {
            assert!(old.stop().success());
        }
        let place = world.place();
        assert_eq!(
            place.rows("SELECT model FROM conversations"),
            ["claude-opus-5-6"],
            "{way}"
        );
        for old in [
            "TRIGGER limits_account",
            "TRIGGER drafts_accepted",
            "TRIGGER drafts_left_out",
            "TRIGGER drafts_insert",
            "VIEW link_phases",
            "VIEW check_states",
            "TRIGGER access_accepted",
            "TRIGGER access_skipped",
            "TRIGGER access_done",
            "VIEW accepted_tasks",
            "VIEW task_results",
            "VIEW phase_facts",
            "VIEW left_out_now",
            "VIEW step_results",
            "VIEW unfinished_reviews",
        ] {
            place.rows(&format!("DROP {old}"));
        }
        for (table, columns) in [
            ("phases", "parallel"),
            ("runs", "approved_by"),
            ("beforehand", "exact_models lost_phase"),
            (
                "beforehand_phases",
                "review_rounds retired unidentified keep_model agent person model effort",
            ),
        ] {
            for column in columns.split_whitespace() {
                place.rows(&format!("ALTER TABLE {table} DROP COLUMN {column}"));
            }
        }
        place.rows("PRAGMA user_version=96");
        assert_eq!(place.number("PRAGMA user_version"), Some(96));
        world.start();
        let host = world.host();
        assert_eq!(
            world.place().number(
                "SELECT count(*) FROM sqlite_schema WHERE type='trigger' AND name='limits_account'"
            ),
            Some(1)
        );
        if way == "answer" {
            let shown = host.until_status(&task, BUILD, "asks");
            let (path, mut body) = answer_and_go_on(host, &shown);
            host.choose(&mut body["continues"], CLAUDE);
            body["continues"]["asks"] = phase(&shown, BUILD)["run"]["asks"].clone();
            host.tap(&path, &body);
        } else if way != "interrupt" {
            // Even after its limit a Claude plan still needs this tap.
            let shown = host.until_status(&task, BUILD, "stopped");
            let (path, mut body) = resume(&shown, BUILD);
            host.choose(&mut body, CLAUDE);
            body["asks"] = json!({"model":"opus"});
            host.tap(&path, &body);
        }
        world.until_began(&[CLAUDE, CLAUDE]);
        let launch = fs::read_to_string(world.place().path("tools/launch")).unwrap();
        assert!(launch.contains("--resume\0"), "{way}: {launch:?}");
        assert!(
            launch.contains("--model\0claude-opus-5-6\0"),
            "{way}: {launch:?}"
        );
        assert!(!launch.contains("\0opus\0"), "{way}");
    }
}

/// Orchard was killed while an agent worked. What it left is no reason to begin another.
#[test]
fn a_run_that_was_lost_starts_no_other() {
    let mut world = World::new();
    let task = world.task("Quiet hours");
    world.starts(&task, BUILD, CLAUDE);
    world.until_began(&[CLAUDE]);
    let host = world.host.take().unwrap();
    host.signal("-KILL");
    host.died();
    world.start();
    world.host().until_status(&task, BUILD, "stopped");
    world.nothing_more_begins(&[CLAUDE], "the run was lost");
    assert_eq!(world.runs(), Some(1));
}

/// A tap that waits for room on the disk can wait for hours, and through another Host. It is still a yes
/// for that one run on that account, and only as long as nothing speaks against it.
#[test]
fn a_start_that_waits_for_room_is_the_one_that_the_owner_tapped() {
    type Meanwhile = fn(&World, &str);
    let nothing: Meanwhile = |_, _| {};
    let cases: [(&str, Meanwhile); 5] = [
        ("nothing", nothing),
        ("the owner stopped it", |world, task| {
            let shown = world.host().task(task);
            let one = phase(&shown, BUILD);
            let stop = json!({ "generation": one["run"]["generation"] });
            let path = format!("/api/phases/{}/stop", text(&one["id"]));
            world.host().tap(&path, &stop);
        }),
        ("the owner dropped the task", |world, task| {
            let shown = world.host().task(task);
            let path = format!("/api/tasks/{task}/drop");
            world.host().tap(&path, &dropping(&shown));
        }),
        ("the owner approved another design", |world, task| {
            let new = json!({ "text": format!("{DESIGN}\nMore.\n"), "after": 1 });
            let shown = world.host().tap(&format!("/api/tasks/{task}/design"), &new);
            let path = format!("/api/tasks/{task}/approve");
            world.host().tap(&path, &approval(&shown));
        }),
        ("somebody else signed in", |world, _| world.signs_in("ben")),
    ];
    for (what, meanwhile) in cases {
        let mut world = World::new();
        let task = world.task("Quiet hours");
        world.free(LITTLE);
        world.starts(&task, BUILD, CLAUDE);
        let waits = |task: &Value| task["phases"][0]["noRoom"].is_string();
        let since = Instant::now();
        while !waits(&world.host().task(&task)) {
            assert!(since.elapsed().as_secs() < 30, "it does not wait");
            sleep(Duration::from_millis(40));
        }
        meanwhile(&world, &task);
        world.again();
        world.free(PLENTY);
        let mut expected: &[&str] = &[];
        if what == "nothing" {
            expected = &[CLAUDE];
            world.until_began(expected);
            world.is_done(&task, BUILD);
        }
        if what == "somebody else signed in" {
            // It was refused, and did not only take too long to be seen here.
            let refused = |phase: &Value| {
                let said = phase["run"]["detail"].as_str().unwrap_or_default();
                said.contains("Somebody else is signed in")
            };
            world.host().until(&task, BUILD, refused);
        }
        world.nothing_more_begins(expected, what);
        assert_eq!(world.runs(), Some(1), "{what}");
    }
}

/// The owner interrupts Claude and writes to it. That tap ends the run, and later, without another one, the
/// same agent goes on. It is a yes for that agent once, and only as long as nothing speaks against it.
#[test]
fn an_interrupt_lets_the_agent_that_the_owner_named_go_on_once() {
    type Meanwhile = fn(&World);
    let nothing: Meanwhile = |_| {};
    let cases: [(&str, Meanwhile, usize, i64); 3] = [
        ("nothing", nothing, 2, 2),
        (
            "the owner paused the project",
            |world| {
                let path = format!("/api/projects/{}/pause", world.project);
                world.host().tap(&path, &json!({ "newest": 0 }));
            },
            1,
            1,
        ),
        // The run is there already when its tool says who pays now, and ends before an agent works.
        (
            "somebody else signed in",
            |world| world.signs_in("ben"),
            1,
            2,
        ),
    ];
    for (what, meanwhile, agents, runs) in cases {
        let mut world = World::new();
        let task = world.task("Quiet hours");
        world.starts(&task, BUILD, CLAUDE);
        world.until_began(&[CLAUDE]);
        world.asks(&task, BUILD, "get_brief", &json!({}));
        let (_, hold) = world.hold();
        hold.on();
        let (path, mut words) = note(&world.host().task(&task), BUILD, "Leave the alarm alone.");
        words["interrupt"] = true.into();
        words["requestId"] = new_id().into();
        world.host().tap(&path, &words);
        hold.until_there();
        meanwhile(&world);
        hold.go_on();
        let expected = vec![CLAUDE; agents];
        world.until_began(&expected);
        match what {
            "nothing" => {
                let same = |phase: &Value| phase["run"]["agent"] == "The same agent goes on.";
                world.host().until(&task, BUILD, same);
                // The page that lost the answer sends the same tap again.
                world.host().tap(&path, &words);
                // It cannot end before it has read what the owner wrote.
                let told = world.asks(&task, BUILD, "take_messages", &json!({}));
                let told = told["messages"].as_array().unwrap();
                assert!(text(&told[0]["text"]).contains("Leave the alarm alone."));
                let read: Vec<_> = told.iter().map(|one| &one["id"]).collect();
                let kept = json!({ "note": "Read it", "handled": read });
                world.asks(&task, BUILD, "save_progress", &kept);
                world.is_done(&task, BUILD);
            }
            "somebody else signed in" => {
                let refused = |phase: &Value| {
                    let said = phase["run"]["detail"].as_str().unwrap_or_default();
                    phase["run"]["generation"] == 2 && said.contains("Somebody else is signed in")
                };
                world.host().until(&task, BUILD, refused);
            }
            _ => {
                let over = |phase: &Value| phase["run"]["interrupted"]["goesOn"] == false;
                world.host().until(&task, BUILD, over);
            }
        }
        world.nothing_more_begins(&expected, what);
        assert_eq!(world.runs(), Some(runs), "{what}");
    }
}

#[test]
fn one_approval_names_a_claude_plan_only_for_the_review() {
    let world = World::new();
    let host = world.host();
    let task = host.draft_task(&world.project, "Quiet hours", SMALL_CHANGE, DESIGN);
    let shown = host.task(&task);
    let mut body = approval(&shown);
    let mut starts = starts_itself(host, &shown, BUILD);
    starts["phases"] = seen_phases(&shown, &[BUILD, "Verify", "Review"]).into();
    starts["agents"] = json!([{
        "phaseId":phase(&shown, "Review")["id"], "accountId":CLAUDE,
        "signedIn":host.signed_in(CLAUDE)
    }]);
    let choices = [BUILD, "Verify", "Review"].map(|step| {
        json!({
            "phaseId":phase(&shown,step)["id"], "accountId":STAND_IN,"source":"task"
        })
    });
    starts["choices"] = json!(choices);
    body["startsItself"] = starts;
    let path = format!("/api/tasks/{task}/approve");
    // The list still says the task agent, but the start would use another account.
    let (_, why) = host.refused(&path, &body);
    assert!(why.contains("Who would start a step"), "{why}");
    body["startsItself"]["choices"][2] = json!({
        "phaseId":phase(&shown, "Review")["id"], "accountId":CLAUDE,"source":"owner"
    });
    body["startsItself"]["choices"]
        .as_array_mut()
        .unwrap()
        .swap(1, 2);
    host.tap(&path, &body);
    world.until_began(&[STAND_IN]);
    world.is_done(&task, BUILD);
    world.until_began(&[STAND_IN, STAND_IN]);
    fs::write(world.place().path("tools/who"), r#"{"loggedIn":false}"#).unwrap();
    let asked = host.tap("/api/accounts/claude/ask", &json!({}));
    assert_eq!(asked["account"]["available"], false);
    world.is_done(&task, "Verify");
    let waits = &host.task(&task)["startsItself"];
    assert_eq!(waits["holds"], true, "{waits}");
    assert!(
        text(&waits["says"]).contains("Waits until you are signed in"),
        "{waits}"
    );
    assert!(
        host.get("/api/inbox")
            .to_string()
            .contains("Waits until you are signed in")
    );
    world.signs_in("anna");
    // No account or task page is open. Only the Host can notice.
    world.until_began(&[STAND_IN, STAND_IN, CLAUDE]);
    world.is_done(&task, "Review");
    assert_eq!(world.runs(), Some(3));
}

#[test]
fn a_model_of_the_unused_task_agent_cannot_hold_back_a_step() {
    let world = World::new();
    let host = world.host();
    let task = host.draft_task(&world.project, "Quiet hours", SMALL_CHANGE, DESIGN);
    let shown = host.task(&task);
    let mut body = approval(&shown);
    let mut starts = starts_itself(host, &shown, BUILD);
    let id = &phase(&shown, BUILD)["id"];
    starts["accountId"] = CLAUDE.into();
    starts["signedIn"] = host.signed_in(CLAUDE);
    starts["asks"] = json!({"model":"opus"});
    fs::write(world.place().path("tools/who"), r#"{"loggedIn":false}"#).unwrap();
    assert_eq!(
        host.tap("/api/accounts/claude/ask", &json!({}))["account"]["available"],
        false
    );
    starts["agents"] =
        json!([{"phaseId":id,"accountId":STAND_IN,"signedIn":host.signed_in(STAND_IN)}]);
    starts["choices"] = json!([{"phaseId":id,"accountId":STAND_IN,"source":"owner"}]);
    body["startsItself"] = starts;
    host.tap(&format!("/api/tasks/{task}/approve"), &body);
    world.until_began(&[STAND_IN]);
    world.is_done(&task, BUILD);
    assert_eq!(world.runs(), Some(1));
}

#[test]
fn a_signed_out_retry_needs_the_owner_while_no_agent_works() {
    let world = World::new();
    let host = world.host();
    let task = world.task("Retry after sign-in");
    let shown = host.task(&task);
    let (path, mut yes) = by_itself(host, &shown, CLAUDE, &[BUILD]);
    yes["tries"] = 1.into();
    host.tap(&path, &yes);
    world.until_began(&[CLAUDE]);
    world.asks(&task, BUILD, "get_brief", &json!({}));
    fs::write(world.place().path("tools/who"), r#"{"loggedIn":false}"#).unwrap();
    host.tap("/api/accounts/claude/ask", &json!({}));
    world.ends();
    let stopped = host.until_status(&task, BUILD, "stopped");
    let next = &phase(&stopped, BUILD)["tries"]["next"];
    assert_eq!(next["is"], "owner", "{next}");
    let inbox = host.get("/api/inbox");
    let item = inbox["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["taskId"] == task)
        .unwrap();
    assert_eq!(item["section"], "needs_you", "{item}");
    assert_eq!(item["detail"], next["says"]);
    assert!(
        host.get("/api/inbox")
            .to_string()
            .contains("Waits until you are signed in")
    );
    world.signs_in("anna");
    world.until_began(&[CLAUDE, CLAUDE]);
    world.ends();
}

#[test]
fn a_hand_in_waits_for_the_commands_claude_reported() {
    let refused = "Exit code 1\napply-seccomp: write /proc/self/setgroups (nested userns is capability-restricted; caller must provide CAP_SYS_ADMIN): Permission denied";
    let reason = "Claude Code can't run commands on this computer. Choose another tool.";
    for (failed, delayed) in [(true, false), (true, true), (false, true)] {
        let mut world = World::new();
        let file = world.place().path("agent.sh");
        let original = fs::read_to_string(&file).unwrap();
        let mut steps = String::new();
        for id in ["one", "two"] {
            let began = json!({"type":"assistant","message":{"content":[{
                "type":"tool_use","id":id,"name":"Bash","input":{"command":"make test"}
            }]}});
            let ended = json!({"type":"user","message":{"content":[{
                "type":"tool_result","tool_use_id":id,"is_error":id=="one" || failed,"content":refused
            }]}});
            steps.push_str(&format!("echo '{began}'\n"));
            if delayed && id == "two" {
                steps.push_str(&original);
            }
            steps.push_str(&format!("printf '%s\\n' '{ended}'\n"));
        }
        if delayed {
            steps.push_str(original.split_once('\n').unwrap().1);
        } else {
            steps.push_str(&original);
        }
        fs::write(file, steps).unwrap();
        let task = world.task("Test the change");
        world.starts(&task, BUILD, CLAUDE);
        world.until_began(&[CLAUDE]);
        world.asks(&task, BUILD, "get_brief", &json!({}));
        let shown = world.host().task(&task);
        let place = world.place();
        let result = std::thread::scope(|scope| {
            let hand_in = scope.spawn(|| {
                call(
                    place,
                    phase(&shown, BUILD),
                    "finish_phase",
                    &json!({"summary":"All tests pass","gaps":[]}),
                )
            });
            if delayed {
                sleep(Duration::from_millis(300));
                assert!(
                    !hand_in.is_finished(),
                    "still waiting for the second command"
                );
                world.ends();
            }
            hand_in.join().unwrap()
        });
        if failed {
            assert_eq!(result.unwrap_err(), reason);
            world.host().until_status(&task, BUILD, "stopped");
            world.again();
            let after = world.host().task(&task);
            let one = phase(&after, BUILD);
            assert_eq!(one["status"], "stopped", "{one}");
            assert_eq!(one["run"]["ending"], "failed", "{one}");
            assert_eq!(one["run"]["detail"], reason, "{one}");
        } else {
            result.unwrap();
            world.ends();
            world.host().until_status(&task, BUILD, "result");
        }
    }
}
