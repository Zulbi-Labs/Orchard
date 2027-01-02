//! Codex through its app server, which takes the owner's words while a turn goes on. `codex exec` hears
//! nothing after its task. Its help calls the app server experimental, so whatever is not known here
//! ends in the usual way of running or in a refusal, and never in a run that is more open.

use std::{
    collections::HashMap,
    env, fs, mem,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::{
    Answered, CodexReader, Ending, Exit, Failure, LineKind, LogLine, OFF, Reader, Stream, at,
    is_a_model, is_an_id, quoted,
};
use crate::{
    adapter::{Became, OwnerWords, Steered},
    step::Todo,
};

/// Who asks. Codex keeps it with each conversation that begins so, see `Codex::forget`.
pub(super) const NAME: &str = "orchard";

pub(super) const ASKS_SETTINGS: &str = "config/read";

pub(super) fn which_settings(folder: &str) -> Value {
    json!({ "cwd": folder, "includeLayers": true })
}

/// The owner's own setup, as far as it matters to a run. `codex exec` can leave it out, and the app server
/// cannot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct LeavesOut {
    /// What the run says so that nothing of it counts, in the words of `--config`.
    pub settings: Vec<String>,
    /// Features under names that Codex does not list. Most have no effect, and some are an older name of
    /// one that has, see [`Features::are_as_with_exec`].
    unlisted: Vec<String>,
}

/// Each feature that this Codex knows.
#[derive(Debug, Clone, Default)]
pub(super) struct Features(HashMap<String, Feature>);

#[derive(Debug, Clone, Copy)]
struct Feature {
    is_on: bool,
    /// Where nobody says anything.
    by_default: bool,
}

impl Features {
    /// As the app server lists them. `None` if some are missing.
    pub fn of(said: &Value) -> Option<Self> {
        let all = said["data"].as_array().filter(|all| !all.is_empty())?;
        let one = |one: &Value| {
            let feature = Feature {
                is_on: one["enabled"].as_bool()?,
                by_default: one["defaultEnabled"].as_bool()?,
            };
            Some((at(one, "/name").into(), feature))
        };
        let all = all.iter().map(one).collect::<Option<_>>()?;
        said["nextCursor"].is_null().then_some(Self(all))
    }

    /// Whatever the owner's setup says and under which name: all that Orchard turns off is off, and the rest
    /// is as Codex has it by itself.
    pub fn are_as_with_exec(&self) -> bool {
        self.0.iter().all(|(name, feature)| {
            let is_off = OFF.contains(&name.as_str());
            feature.is_on == (feature.by_default && !is_off)
        })
    }
}

/// They change only how Codex looks to a person, or belong to a feature that is off in a run, or the
/// run has its own.
const NO_MATTER: &[&str] = &[
    "analytics",
    "check_for_update_on_startup",
    "desktop",
    "file_opener",
    "history",
    "marketplaces",
    "memories",
    "multi_agent",
    "notice",
    "notify",
    "personality",
    "plugins",
    "projects",
    "status_line",
    "tui",
];

/// What `codex exec` does without being told. Subagents would work with other models than the one that the
/// owner chose, and turning off the feature `multi_agent` takes them only from older models.
pub(super) const ALWAYS: &[&str] = &["notify=[]", "agents.enabled=false"];

/// What the run names itself. Without that the owner's setting would count.
#[derive(Debug, Clone, Copy)]
pub(super) struct Names {
    pub model: bool,
    pub effort: bool,
}

impl LeavesOut {
    /// `layers` as the app server names them. `Err` says in plain words what Orchard cannot leave out.
    pub fn of(layers: &Value, names: Names, features: &Features) -> Result<Self, String> {
        let Some(layers) = layers.as_array() else {
            return Err("Codex did not say which settings it follows".into());
        };
        let mut out = Self::default();
        for layer in layers {
            let from = at(layer, "/name/type");
            let Some(all) = layer["config"].as_object() else {
                return Err("Codex did not say which settings it follows".into());
            };
            let is_off = !at(layer, "/disabledReason").is_empty();
            match from {
                "sessionFlags" | "packagedDefaults" => {}
                // Also one that is empty or off now: its folder can hold more than this, and Codex can turn
                // it on by itself when a thread begins there.
                "project" => {
                    return Err("The project has settings of its own for Codex".into());
                }
                _ if all.is_empty() || is_off => {}
                "user" | "system" => out.leave(all, names, features)?,
                _ => return Err("Your organization sets how Codex works".into()),
            }
        }
        out.settings.sort();
        out.settings.dedup();
        Ok(out)
    }

    fn leave(
        &mut self,
        all: &Map<String, Value>,
        names: Names,
        features: &Features,
    ) -> Result<(), String> {
        for (name, value) in all {
            match name.as_str() {
                "model" if names.model => {}
                "model_reasoning_effort" if names.effort => {}
                "service_tier" => self.settings.push("service_tier=\"default\"".into()),
                "mcp_servers" => {
                    for server in value.as_object().into_iter().flat_map(Map::keys) {
                        // One of that name would mix with Orchard's own.
                        if !is_plain(server) || server == "orchard" {
                            return Err("A tool server of yours in Codex has a name that Orchard cannot turn off".into());
                        }
                        self.settings
                            .push(format!("mcp_servers.{server}.enabled=false"));
                    }
                }
                "features" => {
                    for (feature, value) in value.as_object().into_iter().flatten() {
                        // The run has its own word for these. A table would mix with that.
                        if feature == "code_mode" && value.is_object() {
                            return Err("Your settings of Codex say more about “code_mode” than Orchard can leave out of a run".into());
                        }
                        if feature == "code_mode" || OFF.contains(&feature.as_str()) {
                            continue;
                        }
                        match features.0.get(feature) {
                            Some(Feature { by_default, .. }) => {
                                self.settings
                                    .push(format!("features.{feature}={by_default}"));
                            }
                            // Codex refuses such a name from Orchard.
                            None => self.unlisted.push(format!("{feature}={value}")),
                        }
                    }
                }
                name if NO_MATTER.contains(&name) => {}
                name => {
                    return Err(format!(
                        "Your settings of Codex have “{name}”, which Orchard cannot leave out of a run"
                    ));
                }
            }
        }
        Ok(())
    }
}

/// The versions of Codex in which a rule that allows a command does not let it out of a sandbox that hides
/// files, which that of a run does. In a sandbox that hides nothing it does. The test
/// `a_rule_of_the_owner_does_not_open_the_room` tries both with the installed one.
const RULES_STAY_INSIDE: &[&str] = &["0.179.0"];

/// Only the very version that was tried counts.
pub(super) fn rules_stay_inside(version: &str) -> bool {
    RULES_STAY_INSIDE.contains(&version)
}

/// What Codex can find beside the settings that it names. `codex exec` can ignore it, and the app server
/// cannot.
#[derive(Debug, Default)]
pub(super) struct Rules {
    /// Of the owner and of the system.
    homes: Vec<PathBuf>,
    /// The whole folder, because it can also hold settings and rules of the project.
    project: Vec<PathBuf>,
}

impl Rules {
    /// `home` is the one of Codex in this run.
    pub fn of(home: Option<PathBuf>, folder: &Path) -> Self {
        let homes = [home, Some("/etc/codex".into())].into_iter().flatten();
        // Up to the folder with `.git`, which is where a project begins for Codex.
        let root = folder.ancestors().find(|above| above.join(".git").exists());
        let root = root.unwrap_or(folder);
        let inside = folder.ancestors().take_while(|at| at.starts_with(root));
        Self {
            homes: homes.map(|home| home.join("rules")).collect(),
            project: inside.map(|at| at.join(".codex")).collect(),
        }
    }

    /// The owner's own folder of Codex, as Codex finds it.
    pub fn home() -> Option<PathBuf> {
        let named = env::var_os("CODEX_HOME").filter(|home| !home.is_empty());
        named
            .map(PathBuf::from)
            .or_else(|| Some(env::home_dir()?.join(".codex")))
    }

    /// Whether nothing of the project counts.
    pub fn none(&self) -> Result<(), String> {
        match self.project.iter().all(is_empty) {
            true => Ok(()),
            false => Err("The project has settings of its own for Codex".into()),
        }
    }

    pub fn has_the_owners(&self) -> bool {
        !self.homes.iter().all(is_empty)
    }
}

/// Not if nobody can look.
fn is_empty(folder: &PathBuf) -> bool {
    match fs::read_dir(folder) {
        Ok(mut inside) => inside.next().is_none(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// It stands in a dotted path, where everything else would need quotes.
fn is_plain(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    !name.is_empty() && name.bytes().all(plain)
}

/// What a run begins with.
#[derive(Debug)]
pub(super) struct Begins {
    pub folder: String,
    pub task: String,
    pub model: Option<String>,
    /// The thread that it goes on with.
    pub earlier: Option<String>,
    /// Codex keeps the thread.
    pub is_kept: bool,
    pub names: Names,
    pub features: Features,
    /// As the command line of this run has it.
    pub leaves_out: LeavesOut,
    pub rules: Rules,
}

const HELLO: i64 = 1;
const SETTINGS: i64 = 2;
const THREAD: i64 = 3;
const SETTINGS_AGAIN: i64 = 4;
const TITLE: i64 = 5;
const TURN: i64 = 6;
/// And then one more for each message.
const FIRST_WORDS: i64 = 100;

pub(super) struct TalkReader {
    begins: Begins,
    reader: CodexReader,
    says: Vec<u8>,
    thread: String,
    /// Words go to this turn only, and never to a later one.
    turn: Option<String>,
    before: Option<i64>,
    reports: crate::adapter::usage::Reports,
    is_over: bool,
    /// They came before the turn began.
    early: Vec<OwnerWords>,
    /// The requests in `says`. No answer to them can come before they went out.
    asks: Vec<i64>,
    /// Those that went out and are not answered yet.
    waits: Vec<i64>,
    /// The ID of a message for each request with words that is not answered yet.
    asked: HashMap<i64, String>,
    next: i64,
    /// Sent, and neither repeated nor refused.
    open: Vec<String>,
    steered: Vec<Steered>,
    asks_for: Option<String>,
    is_shortened: bool,
    about_settings: Vec<String>,
}

impl TalkReader {
    pub fn new(begins: Begins) -> Self {
        let about = json!({ "name": NAME, "title": null, "version": env!("CARGO_PKG_VERSION") });
        let hello = json!({ "clientInfo": about, "capabilities": null });
        let mut all = Self {
            before: begins.earlier.is_none().then_some(0),
            reports: Default::default(),
            begins,
            reader: CodexReader::default(),
            says: Vec::new(),
            thread: String::new(),
            turn: None,
            is_over: false,
            early: Vec::new(),
            asks: Vec::new(),
            waits: Vec::new(),
            asked: HashMap::new(),
            next: FIRST_WORDS,
            open: Vec::new(),
            steered: Vec::new(),
            asks_for: None,
            is_shortened: false,
            about_settings: Vec::new(),
        };
        all.ask(HELLO, "initialize", &hello);
        all
    }

    fn say(&mut self, line: &Value) {
        self.says.extend_from_slice(format!("{line}\n").as_bytes());
    }

    fn ask(&mut self, id: i64, method: &str, params: &Value) {
        self.asks.push(id);
        self.say(&json!({ "id": id, "method": method, "params": params }));
    }

    fn fails(&mut self, ending: Ending) {
        self.reader.ending.get_or_insert(ending);
        self.ends();
    }

    /// Nothing more is said to it, so it ends by itself. That also holds for what stands ready, such as the
    /// task, and nobody waits for words that never went out.
    fn ends(&mut self) {
        self.is_over = true;
        self.says.clear();
        for id in mem::take(&mut self.asks) {
            if let Some(words) = self.asked.remove(&id) {
                self.refuse(words);
            }
        }
        for words in mem::take(&mut self.early) {
            self.refuse(words.id);
        }
    }

    fn refuse(&mut self, id: String) {
        self.open.retain(|one| *one != id);
        let became = Became::Refused("The agent had just finished".into());
        self.steered.push(Steered { id, became });
    }

    fn give(&mut self, words: OwnerWords) {
        let id = self.next;
        self.next += 1;
        let params = json!({ "threadId": self.thread, "expectedTurnId": self.turn,
            "clientUserMessageId": words.id, "input": input(&words.text) });
        self.ask(id, "turn/steer", &params);
        self.asked.insert(id, words.id.clone());
        self.open.push(words.id);
    }

    fn answered(&mut self, id: i64, said: &Value) {
        let place = self.waits.iter().position(|one| *one == id);
        let was_asked = place.map(|i| self.waits.swap_remove(i)).is_some();
        if was_asked && let Some(words) = self.asked.remove(&id) {
            // A yes only means that it was taken. The agent has it once the turn repeats it.
            if said["error"].is_object() && self.open.contains(&words) {
                self.refuse(words);
            }
            return;
        }
        // Nothing more is asked or begun after the end, whatever still comes in.
        if self.is_over {
            return;
        }
        if !was_asked {
            // Whoever waits for the right one could wait forever. And nobody knows what this one means.
            self.reader.may_have_asked = true;
            let why = "Codex answered something that Orchard did not ask";
            return self.fails(Ending::unsure(Failure::Unknown, why));
        }
        // Without its title the conversation goes on as well.
        if id == TITLE {
            return;
        }
        if said["error"].is_object() {
            let why = at(said, "/error/message").to_owned();
            return self.fails(Ending::said(&why));
        }
        let result = &said["result"];
        match id {
            HELLO => {
                self.say(&json!({ "method": "initialized" }));
                self.ask(
                    SETTINGS,
                    ASKS_SETTINGS,
                    &which_settings(&self.begins.folder),
                );
            }
            // The owner can have changed them since Orchard looked. Codex reads them once more when the thread
            // begins, so what changes in that moment can start a tool server of theirs. No model hears of it.
            SETTINGS | SETTINGS_AGAIN if !self.are_as_before(&result["layers"]) => self.changed(),
            SETTINGS => self.begin(),
            SETTINGS_AGAIN => self.begin_turn(),
            THREAD => {
                let thread = at(result, "/thread/id");
                if !is_an_id(thread) {
                    let why = "Codex began no conversation";
                    return self.fails(Ending::unsure(Failure::Unknown, why));
                }
                let earlier = self.begins.earlier.as_deref();
                if earlier.is_some_and(|earlier| !earlier.eq_ignore_ascii_case(thread)) {
                    let why = "Codex went on with another conversation than this one";
                    return self.fails(Ending::unsure(Failure::Unknown, why));
                }
                self.thread = thread.into();
                self.reader.conversation = Some(thread.into());
                let model = at(result, "/model");
                self.asks_for = is_a_model(model).then(|| model.into());
                let about = which_settings(&self.begins.folder);
                self.ask(SETTINGS_AGAIN, ASKS_SETTINGS, &about);
            }
            TURN => self.turn_began(at(result, "/turn/id")),
            _ => {}
        }
    }

    fn begin(&mut self) {
        let mut thread = json!({ "cwd": self.begins.folder, "model": self.begins.model });
        let method = match &self.begins.earlier {
            Some(id) => {
                thread["threadId"] = json!(id);
                thread["excludeTurns"] = json!(true);
                "thread/resume"
            }
            None => {
                thread["ephemeral"] = json!(!self.begins.is_kept);
                "thread/start"
            }
        };
        self.ask(THREAD, method, &thread);
    }

    fn are_as_before(&self, layers: &Value) -> bool {
        let Begins {
            names,
            features,
            leaves_out,
            rules,
            ..
        } = &self.begins;
        let now = LeavesOut::of(layers, *names, features);
        now.as_ref() == Ok(leaves_out) && rules.none().is_ok()
    }

    fn changed(&mut self) {
        let why = "The settings of Codex changed while it started, so no agent began. Try again";
        self.fails(Ending::unsure(Failure::Changed, why));
    }

    fn begin_turn(&mut self) {
        // Codex shows such a conversation among the owner's own, so they have to know it there.
        if self.begins.is_kept && self.begins.earlier.is_none() {
            let title = json!({ "threadId": self.thread, "name": "An agent of Orchard" });
            self.ask(TITLE, "thread/name/set", &title);
        }
        let turn = json!({ "threadId": self.thread, "input": input(&self.begins.task) });
        self.begins.task.clear();
        // A model can be asked from here on, whether Codex still says so or not.
        self.reader.may_have_asked = true;
        self.ask(TURN, "turn/start", &turn);
    }

    /// The answer and the notice can come in either order.
    fn turn_began(&mut self, id: &str) {
        if id.is_empty() || self.turn.is_some() || self.is_over {
            return;
        }
        self.turn = Some(id.into());
        for words in mem::take(&mut self.early) {
            self.give(words);
        }
    }

    fn told(&mut self, event: &Value) -> Vec<LogLine> {
        let params = &event["params"];
        // Only Orchard's own belongs to a run. Another one can have come into the settings and left them again
        // between the two looks. Codex names it before it answers the second one.
        let is_a_server = at(event, "/method") == "mcpServer/startupStatus/updated";
        if is_a_server && at(params, "/name") != "orchard" {
            if !self.is_over && self.reader.may_have_asked {
                let why =
                    "Codex started a tool server that is not Orchard's, so Orchard ended the run";
                self.fails(Ending::unsure(Failure::Unknown, why));
            } else if !self.is_over {
                self.changed();
            }
            return Vec::new();
        }
        // A helper has a thread of its own, and does not speak for the agent. A run offers none.
        let other = params["threadId"].as_str();
        if other.is_some_and(|id| !self.thread.is_empty() && id != self.thread) {
            return Vec::new();
        }
        let kind = match at(event, "/method") {
            "thread/tokenUsage/updated" => {
                // The total belongs to the whole thread. On a resume only a reading
                // before this turn can tell how much of it was already counted.
                if other == Some(&self.thread) && !self.thread.is_empty() {
                    let n =
                        crate::adapter::usage::count(&params["tokenUsage"]["total"]["totalTokens"]);
                    if !self.reader.may_have_asked {
                        self.reports.baseline(n, self.before);
                        self.before = n;
                    } else if self.turn.is_some()
                        && self.turn.as_deref() == params["turnId"].as_str()
                    {
                        self.reports.baseline(n, self.before);
                        let tokens = n
                            .zip(self.before)
                            .and_then(|(n, b)| n.checked_sub(b))
                            .filter(|n| *n >= 0);
                        self.reports.report(crate::Usage {
                            tokens,
                            cost_micros: None,
                        });
                    }
                }
                return Vec::new();
            }
            "item/started" => "item.started",
            "item/completed" => "item.completed",
            "turn/started" => {
                // Only the one that Orchard asked for.
                if self.waits.contains(&TURN) {
                    self.turn_began(at(params, "/turn/id"));
                }
                return self.pass(&json!({ "type": "turn.started" }));
            }
            // A run that Orchard gave up stays that, however the turn ended.
            "turn/completed" if self.is_over => return Vec::new(),
            "turn/completed" if self.turn.is_none() => {
                self.reader.may_have_asked = true;
                let why = "Codex ended a turn that Orchard did not begin";
                self.fails(Ending::unsure(Failure::Unknown, why));
                return Vec::new();
            }
            "turn/completed" => {
                let lines = self.turn_over(&params["turn"]);
                self.ends();
                return lines;
            }
            "turn/plan/updated" => return self.plan(params),
            "error" => {
                let message = at(params, "/error/message");
                return self.pass(&json!({ "type": "error", "message": message }));
            }
            "model/rerouted" => {
                let (from, to) = (at(params, "/fromModel"), at(params, "/toModel"));
                return self.warns(&format!("model rerouted: {from} -> {to}"));
            }
            // About the owner's settings, which do not count here. The same words come again as a "warning".
            "configWarning" => {
                self.about_settings.push(at(params, "/summary").into());
                return Vec::new();
            }
            // Such as that the provider flagged the account.
            "warning" | "guardianWarning" => {
                let message = at(params, "/message");
                if self.about_settings.iter().any(|one| one == message) {
                    return Vec::new();
                }
                return self.warns(message);
            }
            _ => return Vec::new(),
        };
        let item = &params["item"];
        match at(item, "/type") {
            "userMessage" => {
                let id = at(item, "/clientId");
                if self.open.iter().any(|one| one == id) {
                    self.open.retain(|one| one != id);
                    let (id, became) = (id.into(), Became::Got);
                    self.steered.push(Steered { id, became });
                }
                Vec::new()
            }
            "subAgentActivity" => match (kind, at(item, "/kind")) {
                ("item.completed", "started") => {
                    vec![LogLine::new(LineKind::Problem, "It used a subagent")]
                }
                _ => Vec::new(),
            },
            "contextCompaction" => {
                self.is_shortened |= kind == "item.completed";
                Vec::new()
            }
            _ => self.pass(&json!({ "type": kind, "item": as_exec(item) })),
        }
    }

    fn pass(&mut self, event: &Value) -> Vec<LogLine> {
        self.reader.event(event)
    }

    /// As `codex exec` writes it.
    fn warns(&mut self, message: &str) -> Vec<LogLine> {
        let item = json!({ "type": "error", "message": message });
        self.pass(&json!({ "type": "item.completed", "item": item }))
    }

    fn turn_over(&mut self, turn: &Value) -> Vec<LogLine> {
        match at(turn, "/status") {
            "completed" => self.pass(&json!({ "type": "turn.completed" })),
            "interrupted" => {
                self.reader.ending = Some(Ending::Stopped);
                Vec::new()
            }
            _ => self.pass(&json!({ "type": "turn.failed", "error": turn["error"] })),
        }
    }

    fn plan(&mut self, params: &Value) -> Vec<LogLine> {
        use crate::step::{Does, Step, StepState};
        let all = params["plan"].as_array().into_iter().flatten();
        let plan: Vec<Todo> = all
            .map(|one| Todo {
                text: at(one, "/step").into(),
                state: match at(one, "/status") {
                    "completed" => Some(StepState::Done),
                    "inProgress" => Some(StepState::Running),
                    _ => None,
                },
            })
            .collect();
        let id = format!("plan {}", at(params, "/turnId"));
        let step = Step {
            plan,
            ..Step::new(Does::Plan, &id, StepState::Running)
        };
        vec![step.line("Plan")]
    }
}

fn input(text: &str) -> Value {
    json!([{ "type": "text", "text": text, "text_elements": [] }])
}

/// The same item, as `codex exec` writes it.
fn as_exec(item: &Value) -> Value {
    let mut all = Map::new();
    for (name, value) in item.as_object().into_iter().flatten() {
        all.insert(snake(name), value.clone());
    }
    for name in ["type", "status"] {
        if let Some(word) = item[name].as_str() {
            all.insert(name.into(), snake(word).into());
        }
    }
    match at(item, "/type") {
        "reasoning" => {
            let parts = |name: &str| {
                let all = item[name].as_array().into_iter().flatten();
                let all: Vec<&str> = all.filter_map(Value::as_str).collect();
                all.join("\n\n")
            };
            let summary = parts("summary");
            let text = match summary.is_empty() {
                true => parts("content"),
                false => summary,
            };
            all.insert("text".into(), text.into());
        }
        "mcpToolCall" => {
            let answer = &item["result"];
            let answer = json!({ "content": answer["content"],
                "structured_content": answer["structuredContent"] });
            all.insert("result".into(), answer);
        }
        "collabAgentToolCall" => {
            all.insert("type".into(), "collab_tool_call".into());
            let states = item["agentsStates"].as_object().into_iter().flatten();
            let states = states.map(|(id, how)| {
                let status = snake(at(how, "/status"));
                let how = json!({ "status": status, "message": how["message"] });
                (id.clone(), how)
            });
            all.insert("agents_states".into(), Value::Object(states.collect()));
        }
        _ => {}
    }
    Value::Object(all)
}

/// `aggregatedOutput` as `aggregated_output`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

impl Reader for TalkReader {
    fn usage(&self) -> crate::Usage {
        self.reports.usage()
    }
    fn line(&mut self, stream: Stream, line: &[u8]) -> Vec<LogLine> {
        let said = match (stream, serde_json::from_slice::<Value>(line)) {
            (Stream::Out, Ok(said)) if said.is_object() => said,
            _ => return self.reader.line(stream, line),
        };
        match (&said["id"], said["method"].is_string()) {
            (id, false) if !id.is_null() => {
                self.answered(id.as_i64().unwrap_or_default(), &said);
                Vec::new()
            }
            (_, true) if !said["id"].is_null() => {
                // It asks for something, such as a permission. In a run nobody gives one.
                let no = json!({ "code": -32601, "message": "Orchard gives no answer to this" });
                self.say(&json!({ "id": said["id"], "error": no }));
                Vec::new()
            }
            // It could not even read what was asked, and says nothing more to that.
            (_, false) if !said["error"].is_null() => {
                self.answered(0, &said);
                Vec::new()
            }
            _ => self.told(&said),
        }
    }

    fn answered(&mut self) -> Option<Answered> {
        self.reader.answered()
    }

    fn conversation(&mut self) -> Option<String> {
        self.reader.conversation()
    }

    fn asks_for(&mut self) -> Option<String> {
        self.asks_for.take()
    }

    fn shortened(&mut self) -> bool {
        mem::take(&mut self.is_shortened)
    }

    fn did_nothing(&self) -> bool {
        self.reader.did_nothing()
    }

    fn steer(&mut self, words: OwnerWords) {
        if self.is_over {
            self.refuse(words.id);
        } else if self.turn.is_none() {
            self.early.push(words);
        } else {
            self.give(words);
        }
    }

    fn says(&mut self) -> Vec<u8> {
        self.waits.append(&mut self.asks);
        mem::take(&mut self.says)
    }

    fn has_said_all(&self) -> bool {
        self.is_over && self.says.is_empty()
    }

    fn steered(&mut self) -> Vec<Steered> {
        mem::take(&mut self.steered)
    }

    fn limit(&self) -> Option<Ending> {
        self.reader.limit()
    }

    fn end(&mut self, exit: Exit) -> Ending {
        self.reader.end(exit)
    }
}

/// What the run names, in the words of `--config`.
pub(super) fn named(model: Option<&String>) -> Option<String> {
    model.map(|model| format!("model={}", quoted(model)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: Names = Names {
        model: true,
        effort: true,
    };
    const THREAD_ID: &str = "0199a1b2-0000-7000-8000-000000000001";

    fn user(config: &Value) -> Value {
        json!([
            { "name": { "type": "sessionFlags" }, "config": { "hooks": {} }, "version": "1" },
            { "name": { "type": "user", "file": "/c.toml" }, "config": config, "version": "1" },
            { "name": { "type": "system", "file": "/s.toml" }, "config": {}, "version": "1" },
        ])
    }

    /// Whether each is on, and whether it is by default.
    fn listed(all: &[(&str, bool, bool)]) -> Value {
        let one = |(name, is_on, by_default): &(&str, bool, bool)| json!({ "name": name, "enabled": is_on, "defaultEnabled": by_default });
        json!({ "data": all.iter().map(one).collect::<Vec<_>>(), "nextCursor": null })
    }

    fn features() -> Features {
        let all = [
            ("js_repl", true, false),
            ("shell_tool", false, true),
            ("view_image", true, true),
        ];
        Features::of(&listed(&all)).unwrap()
    }

    #[test]
    fn every_feature_has_to_be_as_with_exec_whatever_turned_it_on_or_off() {
        let are = |all: &[_]| Features::of(&listed(all)).unwrap().are_as_with_exec();
        let good = [
            ("apps", false, true),
            ("shell_tool", true, true),
            ("js_repl", false, false),
        ];
        assert!(are(&good));
        for bad in [
            ("apps", true, true),
            ("shell_tool", false, true),
            ("js_repl", true, false),
        ] {
            assert!(!are(&[good[1], bad]), "{bad:?}");
        }
    }

    #[test]
    fn whatever_orchard_cannot_leave_out_of_a_run_keeps_the_usual_way() {
        let of = |config: Value| LeavesOut::of(&user(&config), NAMES, &features());
        assert_eq!(of(json!({})), Ok(LeavesOut::default()));
        let settings = json!({ "model": "m", "model_reasoning_effort": "high", "tui": { "a": 1 },
            "service_tier": "fast", "mcp_servers": { "b-1": {}, "a": {} },
            "features": { "js_repl": true, "shell_tool": false, "view_image": true, "memories": true,
                "code_mode": true, "nobody_knows_it": true } });
        let left = of(settings).unwrap();
        assert_eq!(left.unlisted, ["nobody_knows_it=true"]);
        assert_eq!(
            left.settings,
            [
                "features.js_repl=false",
                "features.shell_tool=true",
                "features.view_image=true",
                "mcp_servers.a.enabled=false",
                "mcp_servers.b-1.enabled=false",
                "service_tier=\"default\""
            ]
        );
        assert!(of(json!({ "features": { "code_mode": { "x": 1 } } })).is_err());
        for name in [
            "model_provider",
            "model_providers",
            "permissions",
            "shell_environment_policy",
            "sandbox_mode",
            "instructions",
            "agents",
            "something_new",
        ] {
            let why = of(json!({ name: {} })).unwrap_err();
            assert!(why.contains(name), "{why}");
        }
        assert!(of(json!({ "mcp_servers": { "orchard": {} } })).is_err());
        assert!(of(json!({ "mcp_servers": { "a.b": {} } })).is_err());

        // A run without a model of its own would take the owner's.
        let nothing = Names {
            model: false,
            effort: false,
        };
        for name in ["model", "model_reasoning_effort"] {
            assert!(LeavesOut::of(&user(&json!({ name: "x" })), nothing, &features()).is_err());
        }
        for from in ["project", "mdm", "enterpriseManaged", "something new"] {
            let layers = json!([{ "name": { "type": from }, "config": { "model": "m" } }]);
            assert!(
                LeavesOut::of(&layers, NAMES, &features()).is_err(),
                "{from}"
            );
        }
        // Codex turns one on by itself once a thread begins there.
        for config in [json!({}), json!({ "mcp_servers": { "a": {} } })] {
            let layer = json!([{ "name": { "type": "project" }, "config": config,
                "disabledReason": "not trusted" }]);
            assert!(
                LeavesOut::of(&layer, NAMES, &features()).is_err(),
                "{layer}"
            );
        }
        assert!(LeavesOut::of(&Value::Null, NAMES, &features()).is_err());
        let mut more = listed(&[("a", true, true)]);
        more["nextCursor"] = "1".into();
        for features in [Value::Null, json!({ "data": [{ "name": "a" }] }), more] {
            assert!(Features::of(&features).is_none(), "{features}");
        }
    }

    #[test]
    fn whatever_a_project_could_set_and_every_rule_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let (home, work) = (dir.path().join(".codex"), dir.path().join("above/work"));
        fs::create_dir_all(home.join("rules")).unwrap();
        fs::create_dir_all(&work).unwrap();
        fs::create_dir(work.with_file_name(".git")).unwrap();
        let rules = Rules::of(Some(home.clone()), &work);
        // The folder above the project is the owner's, and Codex does not look there for a project.
        assert_eq!(rules.none(), Ok(()));
        assert!(!rules.has_the_owners());
        fs::write(home.join("rules/default.rules"), "").unwrap();
        assert!(rules.has_the_owners());
        for at in [&work, work.parent().unwrap()] {
            fs::create_dir_all(at.join(".codex/rules")).unwrap();
            assert!(rules.none().is_err(), "{}", at.display());
            fs::remove_dir_all(at.join(".codex")).unwrap();
        }
        fs::write(work.join(".codex"), "").unwrap();
        assert!(rules.none().is_err(), "Nobody can look into it");
    }

    #[test]
    fn a_turn_counts_only_its_own_part_of_the_thread_total() {
        let report = |thread: &str, turn: &str, n: i64| {
            json!({
                "method": "thread/tokenUsage/updated",
                "params": { "threadId": thread, "turnId": turn, "tokenUsage": { "total": {"totalTokens": n} } }
            })
        };
        for (earlier, before, expected) in [
            (None, None, Some(80)),
            (Some(THREAD_ID), None, None),
            (Some(THREAD_ID), Some(45), Some(35)),
        ] {
            let mut agent = reader_of(true, earlier);
            agent.thread = THREAD_ID.into();
            if let Some(n) = before {
                agent.told(&report(THREAD_ID, "old", n));
            }
            agent.reader.may_have_asked = true;
            agent.turn = Some("this".into());
            for n in [50, 80, 80] {
                agent.told(&report(THREAD_ID, "this", n));
            }
            agent.told(&report("another", "this", 99));
            agent.told(&report(THREAD_ID, "old", 99));
            assert_eq!(agent.usage().tokens, expected);
        }
    }

    #[test]
    fn a_resumed_total_cannot_go_backwards() {
        let mut agent = reader_of(true, Some(THREAD_ID));
        agent.thread = THREAD_ID.into();
        let report = |n| {
            json!({"method":"thread/tokenUsage/updated","params":{
                "threadId":THREAD_ID,"turnId":"this","tokenUsage":{"total":{"totalTokens":n}}
            }})
        };
        agent.told(&report(45));
        agent.reader.may_have_asked = true;
        agent.turn = Some("this".into());
        for n in [80, 80, 50] {
            agent.told(&report(n));
        }
        assert_eq!(agent.usage().tokens, None);
    }

    #[test]
    fn a_final_total_can_follow_completion() {
        let mut agent = reader();
        agent.thread = THREAD_ID.into();
        agent.reader.may_have_asked = true;
        agent.turn = Some("this".into());
        let report = |n| {
            json!({"method":"thread/tokenUsage/updated","params":{
                "threadId":THREAD_ID,"turnId":"this","tokenUsage":{"total":{"totalTokens":n}}
            }})
        };
        agent.told(&report(10));
        agent.told(&json!({"method":"turn/completed","params":{"threadId":THREAD_ID,"turn":{"id":"this","status":"completed"}}}));
        agent.told(&report(100));
        assert_eq!(agent.usage().tokens, Some(100));
    }

    fn reader() -> TalkReader {
        reader_of(false, None)
    }

    fn reader_of(is_kept: bool, earlier: Option<&str>) -> TalkReader {
        let mut reader = TalkReader::new(Begins {
            folder: "/work".into(),
            task: "The task".into(),
            model: Some("m".into()),
            earlier: earlier.map(Into::into),
            is_kept,
            names: NAMES,
            features: features(),
            leaves_out: LeavesOut::default(),
            rules: Rules::default(),
        });
        assert_eq!(methods(&mut reader), ["initialize"]);
        reader
    }

    fn hears(reader: &mut TalkReader, said: &Value) -> Vec<LogLine> {
        reader.line(Stream::Out, said.to_string().as_bytes())
    }

    fn requests(reader: &mut TalkReader) -> Vec<Value> {
        let says = String::from_utf8(reader.says()).unwrap();
        let all = says.lines().map(|line| serde_json::from_str(line).unwrap());
        all.collect()
    }

    fn methods(reader: &mut TalkReader) -> Vec<String> {
        let all = requests(reader);
        all.iter().map(|one| at(one, "/method").into()).collect()
    }

    fn are(reader: &mut TalkReader, id: i64, config: &Value) {
        let layers = user(config);
        hears(reader, &json!({ "id": id, "result": { "layers": layers } }));
    }

    /// Up to the thread, and what it says then.
    fn with_a_thread(reader: &mut TalkReader, begins: &str) {
        with_a_thread_until(reader, begins);
        assert_eq!(methods(reader), ["config/read"]);
        assert_eq!(reader.conversation().as_deref(), Some(THREAD_ID));
    }

    fn with_a_thread_until(reader: &mut TalkReader, begins: &str) {
        hears(reader, &json!({ "id": HELLO, "result": {} }));
        assert_eq!(methods(reader), ["initialized", "config/read"]);
        are(reader, SETTINGS, &json!({}));
        assert_eq!(methods(reader), [begins]);
        let thread = json!({ "thread": { "id": THREAD_ID }, "model": "m" });
        hears(reader, &json!({ "id": THREAD, "result": thread }));
    }

    /// Up to the moment in which the agent works.
    fn at_work() -> TalkReader {
        let mut reader = reader();
        with_a_thread(&mut reader, "thread/start");
        are(&mut reader, SETTINGS_AGAIN, &json!({}));
        assert_eq!(methods(&mut reader), ["turn/start"]);
        reader
    }

    /// The owner sees it in Codex among their own, and has to know whose it is.
    #[test]
    fn a_new_conversation_that_codex_keeps_gets_a_title_and_goes_on_without_one() {
        let mut new = reader_of(true, None);
        with_a_thread(&mut new, "thread/start");
        are(&mut new, SETTINGS_AGAIN, &json!({}));
        assert_eq!(methods(&mut new), ["thread/name/set", "turn/start"]);
        let no = json!({ "code": -32600, "message": "no" });
        hears(&mut new, &json!({ "id": TITLE, "error": no }));
        assert!(!new.has_said_all());
        let mut later = reader_of(true, Some(THREAD_ID));
        with_a_thread(&mut later, "thread/resume");
        are(&mut later, SETTINGS_AGAIN, &json!({}));
        assert_eq!(methods(&mut later), ["turn/start"]);
    }

    /// The words would go to another agent, and what is kept would name this one.
    #[test]
    fn a_conversation_that_is_not_the_one_asked_for_gets_no_word() {
        let mut later = reader_of(true, Some("0199a1b2-0000-7000-8000-000000000002"));
        with_a_thread_until(&mut later, "thread/resume");
        assert_eq!(requests(&mut later), [] as [Value; 0]);
        assert_eq!(later.conversation(), None);
        assert!(later.has_said_all());
    }

    #[test]
    fn an_answer_to_nothing_that_was_asked_ends_the_run() {
        // The title and the turn were not asked for yet.
        for id in [json!(0), json!(77), json!("1"), json!(TITLE), json!(TURN)] {
            let mut reader = reader();
            hears(&mut reader, &json!({ "id": id, "result": {} }));
            assert!(reader.has_said_all(), "{id}");
            assert!(!reader.did_nothing(), "nobody knows, so nobody else begins");
        }
        // The right one comes after that, in one piece with it.
        let mut reader = reader();
        with_a_thread(&mut reader, "thread/start");
        hears(&mut reader, &json!({ "id": 77, "result": {} }));
        are(&mut reader, SETTINGS_AGAIN, &json!({}));
        assert_eq!(requests(&mut reader), [] as [Value; 0]);
        // Its own word for what it was told last can come after the end.
        let mut reader = at_work();
        begins(&mut reader);
        reader.steer(words("1"));
        requests(&mut reader);
        over(&mut reader);
        hears(&mut reader, &json!({ "id": FIRST_WORDS, "result": {} }));
        let exit = Exit {
            code: Some(0),
            signal: None,
        };
        assert_eq!(reader.end(exit), Ending::Finished);
    }

    #[test]
    fn what_stands_ready_does_not_go_out_after_the_end() {
        let other = json!({ "method": "mcpServer/startupStatus/updated",
            "params": { "threadId": THREAD_ID, "name": "mine", "status": "starting" } });
        for last in [json!({ "id": 77, "result": {} }), other] {
            let mut reader = reader();
            with_a_thread(&mut reader, "thread/start");
            are(&mut reader, SETTINGS_AGAIN, &json!({}));
            hears(&mut reader, &last);
            assert_eq!(requests(&mut reader), [] as [Value; 0], "{last}");
            assert!(reader.has_said_all());
        }
    }

    #[test]
    fn an_answer_before_the_question_went_out_is_none() {
        let mut reader = reader();
        with_a_thread_until(&mut reader, "thread/start");
        are(&mut reader, SETTINGS_AGAIN, &json!({}));
        assert_eq!(requests(&mut reader), [] as [Value; 0]);
        assert!(reader.has_said_all());
    }

    #[test]
    fn a_turn_that_ends_before_it_was_asked_for_is_none() {
        let begun = json!({ "method": "turn/started",
            "params": { "threadId": THREAD_ID, "turn": { "id": "turn-1" } } });
        for says_it_began in [false, true] {
            let mut reader = reader();
            with_a_thread(&mut reader, "thread/start");
            are(&mut reader, SETTINGS_AGAIN, &json!({}));
            if says_it_began {
                hears(&mut reader, &begun);
            }
            over(&mut reader);
            assert_eq!(requests(&mut reader), [] as [Value; 0]);
            let ending = reader.end(Exit {
                code: Some(0),
                signal: None,
            });
            assert!(matches!(ending, Ending::Failed { .. }), "{ending:?}");
        }
    }

    #[test]
    fn words_that_stood_ready_at_the_end_are_refused_once_and_never_go_out() {
        // Neither its refusal nor another answer can come before they went out.
        for answer in [77, FIRST_WORDS] {
            let mut reader = at_work();
            reader.steer(words("1"));
            begins(&mut reader);
            let error = json!({ "code": -32600, "message": "no" });
            hears(&mut reader, &json!({ "id": answer, "error": error }));
            assert_eq!(requests(&mut reader), [] as [Value; 0], "{answer}");
            assert_eq!(became(&mut reader), [("1".into(), false)], "{answer}");
            assert!(reader.has_said_all());
        }
    }

    #[test]
    fn a_question_that_codex_could_not_read_ends_the_run() {
        let mut reader = reader();
        let error = json!({ "code": -32700, "message": "Parse error" });
        hears(&mut reader, &json!({ "id": null, "error": error }));
        assert!(reader.has_said_all());
    }

    #[test]
    fn a_run_that_orchard_gave_up_does_not_become_a_good_one() {
        let mut reader = at_work();
        begins(&mut reader);
        hears(&mut reader, &json!({ "id": 77, "result": {} }));
        over(&mut reader);
        let exit = Exit {
            code: Some(0),
            signal: None,
        };
        let ending = reader.end(exit);
        assert!(matches!(ending, Ending::Failed { .. }), "{ending:?}");
    }

    /// Else another agent could begin with the same yes of the owner.
    #[test]
    fn a_model_can_have_been_asked_as_soon_as_the_turn_was() {
        let mut reader = reader();
        with_a_thread(&mut reader, "thread/start");
        assert!(reader.did_nothing());
        are(&mut reader, SETTINGS_AGAIN, &json!({}));
        assert!(!reader.did_nothing());
    }

    #[test]
    fn only_the_very_version_that_was_tried_counts() {
        assert!(rules_stay_inside("0.179.0"));
        for other in ["0.179.0-alpha.1", "10.179.0", "0.179.01", ""] {
            assert!(!rules_stay_inside(other), "{other}");
        }
    }

    fn begins(reader: &mut TalkReader) {
        let turn = json!({ "turn": { "id": "turn-1" } });
        hears(reader, &json!({ "id": TURN, "result": turn }));
    }

    fn words(id: &str) -> OwnerWords {
        OwnerWords {
            id: id.into(),
            text: format!("Words {id}"),
        }
    }

    fn repeats(reader: &mut TalkReader, id: &str) {
        let item = json!({ "type": "userMessage", "id": "i", "clientId": id, "content": [] });
        let params = json!({ "threadId": THREAD_ID, "turnId": "turn-1", "item": item });
        hears(
            reader,
            &json!({ "method": "item/started", "params": params }),
        );
        hears(
            reader,
            &json!({ "method": "item/completed", "params": params }),
        );
    }

    fn over(reader: &mut TalkReader) {
        let turn = json!({ "id": "turn-1", "status": "completed", "items": [] });
        let params = json!({ "threadId": THREAD_ID, "turn": turn });
        hears(
            reader,
            &json!({ "method": "turn/completed", "params": params }),
        );
    }

    fn became(reader: &mut TalkReader) -> Vec<(String, bool)> {
        let all = reader.steered().into_iter();
        all.map(|one| (one.id, one.became == Became::Got)).collect()
    }

    #[test]
    fn an_agent_got_words_only_once_its_turn_repeats_them() {
        let mut reader = at_work();
        // Before the turn is known nothing can go to it.
        reader.steer(words("1"));
        assert_eq!(requests(&mut reader), [] as [Value; 0]);
        begins(&mut reader);
        reader.steer(words("2"));
        let sent = requests(&mut reader);
        let of = |one: &Value, name: &str| at(&one["params"], name).to_owned();
        assert_eq!(
            sent.iter()
                .map(|one| of(one, "/clientUserMessageId"))
                .collect::<Vec<_>>(),
            ["1", "2"]
        );
        assert!(
            sent.iter()
                .all(|one| of(one, "/expectedTurnId") == "turn-1")
        );

        hears(
            &mut reader,
            &json!({ "id": FIRST_WORDS, "result": { "turnId": "turn-1" } }),
        );
        assert_eq!(became(&mut reader), [], "Taken is not got");
        repeats(&mut reader, "a message of nobody");
        repeats(&mut reader, "2");
        assert_eq!(became(&mut reader), [("2".into(), true)]);
        assert!(!reader.has_said_all());
        over(&mut reader);
        assert_eq!(became(&mut reader), [], "Nobody knows about the first one");
        assert!(reader.has_said_all(), "So Codex can end");
        let exit = Exit {
            code: Some(0),
            signal: None,
        };
        assert_eq!(reader.end(exit), Ending::Finished);
    }

    #[test]
    fn words_that_come_too_late_or_are_refused_never_begin_another_turn() {
        let mut reader = at_work();
        begins(&mut reader);
        reader.steer(words("1"));
        requests(&mut reader);
        let error = json!({ "code": -32600, "message": "no active turn to steer" });
        hears(&mut reader, &json!({ "id": FIRST_WORDS, "error": error }));
        assert_eq!(became(&mut reader), [("1".into(), false)]);
        over(&mut reader);
        reader.steer(words("2"));
        assert_eq!(became(&mut reader), [("2".into(), false)]);
        assert_eq!(requests(&mut reader), [] as [Value; 0]);
    }

    #[test]
    fn no_model_is_asked_with_other_settings_than_those_that_orchard_looked_at() {
        let server = json!({ "mcp_servers": { "new": {} } });
        // Nobody looks at the features again, and this is an older name of one.
        let feature = json!({ "features": { "connectors": true } });
        for (has_a_thread, new) in [
            (false, &server),
            (true, &server),
            (false, &feature),
            (true, &feature),
        ] {
            let mut reader = reader();
            let id = match has_a_thread {
                false => {
                    hears(&mut reader, &json!({ "id": HELLO, "result": {} }));
                    requests(&mut reader);
                    SETTINGS
                }
                true => {
                    with_a_thread(&mut reader, "thread/start");
                    SETTINGS_AGAIN
                }
            };
            are(&mut reader, id, new);
            assert_eq!(requests(&mut reader), [] as [Value; 0]);
            assert!(reader.has_said_all());
            assert!(reader.did_nothing());
            let exit = Exit {
                code: Some(0),
                signal: None,
            };
            let ending = reader.end(exit);
            let is_changed = matches!(
                &ending,
                Ending::Failed {
                    failure: Failure::Changed,
                    ..
                }
            );
            assert!(is_changed, "{ending:?}");
        }
    }

    #[test]
    fn a_tool_server_that_is_not_orchards_ends_the_run_before_any_word_to_a_model() {
        let starts = |name: &str| {
            json!({ "method": "mcpServer/startupStatus/updated",
                "params": { "threadId": THREAD_ID, "name": name, "status": "starting" } })
        };
        for (name, ends) in [("orchard", false), ("mine", true)] {
            let mut reader = reader();
            with_a_thread(&mut reader, "thread/start");
            hears(&mut reader, &starts(name));
            are(&mut reader, SETTINGS_AGAIN, &json!({}));
            assert_eq!(requests(&mut reader).is_empty(), ends, "{name}");
            assert_eq!(reader.has_said_all(), ends, "{name}");
            assert_eq!(reader.did_nothing(), ends, "{name}");
        }
    }

    #[test]
    fn nobody_reads_that_no_agent_began_once_one_did() {
        let mut reader = at_work();
        begins(&mut reader);
        let params = json!({ "threadId": THREAD_ID, "name": "mine", "status": "starting" });
        let other = json!({ "method": "mcpServer/startupStatus/updated", "params": params });
        hears(&mut reader, &other);
        assert!(reader.has_said_all());
        let ending = reader.end(Exit {
            code: Some(0),
            signal: None,
        });
        let is_said = matches!(&ending, Ending::Failed { failure: Failure::Unknown, detail, .. }
            if detail.contains("Orchard ended the run"));
        assert!(is_said, "{ending:?}");
    }

    #[test]
    fn what_codex_warns_of_is_in_the_log() {
        let mut reader = at_work();
        begins(&mut reader);
        let rerouted = json!({ "threadId": THREAD_ID, "turnId": "turn-1", "fromModel": "m",
            "toModel": "other", "reason": "highRiskCyberActivity" });
        // The settings of the owner that it does not know come twice, and count for nothing here.
        let ignored = "Codex is ignoring 1 unrecognized configuration setting.";
        let settings = json!({ "summary": ignored, "details": null });
        let warning = |says: &str| json!({ "method": "warning", "params": { "threadId": THREAD_ID, "message": says } });
        let mut lines = Vec::new();
        for event in [
            json!({ "method": "model/rerouted", "params": rerouted }),
            json!({ "method": "configWarning", "params": settings }),
            warning(ignored),
            warning("Your account was flagged"),
        ] {
            lines.extend(hears(&mut reader, &event));
        }
        assert_eq!(Reader::answered(&mut reader), Answered::new("m", "other"));
        let lines: Vec<_> = lines.iter().map(|line| (line.kind, &*line.text)).collect();
        let expected = ["model rerouted: m -> other", "Your account was flagged"];
        assert_eq!(lines, expected.map(|text| (LineKind::Problem, text)));
    }

    /// A run offers none, so whoever reads the log has to learn of one.
    #[test]
    fn a_subagent_is_told_once() {
        let mut reader = at_work();
        begins(&mut reader);
        let mut lines = Vec::new();
        for method in ["item/started", "item/completed"] {
            let item = json!({ "type": "subAgentActivity", "id": "i", "kind": "started",
                "agentThreadId": "t", "agentPath": "/root/helper" });
            let params = json!({ "threadId": THREAD_ID, "turnId": "turn-1", "item": item });
            lines.extend(hears(
                &mut reader,
                &json!({ "method": method, "params": params }),
            ));
        }
        let lines: Vec<_> = lines.iter().map(|line| (line.kind, &*line.text)).collect();
        assert_eq!(lines, [(LineKind::Problem, "It used a subagent")]);
    }

    #[test]
    fn nobody_gives_a_permission_that_codex_asks_for() {
        let mut reader = at_work();
        begins(&mut reader);
        requests(&mut reader);
        let asks =
            json!({ "id": 7, "method": "item/commandExecution/requestApproval", "params": {} });
        hears(&mut reader, &asks);
        let said = requests(&mut reader);
        assert_eq!(said.len(), 1);
        assert_eq!(said[0]["id"], 7);
        assert!(said[0]["error"].is_object() && said[0]["result"].is_null());
    }
}
