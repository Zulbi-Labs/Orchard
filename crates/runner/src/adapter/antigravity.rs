use std::{
    env, fs, io::ErrorKind, path::Path, path::PathBuf, sync::atomic::AtomicBool, time::Duration,
};

use serde_json::{Map, Value, json};

use super::{
    Adapter, Assignment, Availability, Ending, Exit, Failure, Kind, LONGEST_CALL, LogLine, Reader,
    Stream, Trouble, WhatIsLeft, WhyNot, at, called, check, environment, folded, installed,
    instructions_stay_inside, left, probe, reached_out, spellings,
    steers::{ANTIGRAVITY, CUSTOM, GEMINI},
    text, whole,
};
use crate::{
    error::{Result, refused},
    private::TOOL_LOG,
    run::Launch,
    step::{Does, Edit, Step, StepState, Words},
    text::{one_line, plain},
};

/// Google's Antigravity CLI. Checked with agy 1.6.1.
pub struct Antigravity {
    pub program: PathBuf,
    pub home: PathBuf,
}

/// What may be in one of them. Hooks, MCP servers, plugins and lists that point to other
/// folders can start programs outside the sandbox, and it runs them without asking.
const HARMLESS: &[&str] = &["skills", "rules", "AGENTS.md", "GEMINI.md", ".DS_Store"];

/// Refuses every tool that it does not name: others reach the web, other agents, the browser or a
/// time after the run, and no setting leaves them out.
const HOOK: &str = include_str!("antigravity-hook.sh");

const REFUSED: &str = "Orchard does not allow this. Go on without it.";

/// What the hook reads a call with. The first is part of macOS, the second a package on Linux.
const HOOK_READERS: [&str; 2] = ["/usr/bin/plutil", "/usr/bin/jq"];

/// The log says at which files.
const READS: &[&str] = &[
    "read_file",
    "view_file",
    "list_dir",
    "find_by_name",
    "grep_search",
];

const WRITES: &[&str] = &[
    "write_file",
    "edit_file",
    "write_to_file",
    "replace_file_content",
    "multi_replace_file_content",
];

/// Its own list of steps. It reaches nothing, but it is no tool that Orchard knows, so the hook
/// refuses it. Models try it anyway and go on without it.
const NOTES: &str = "update_steps";

const LOCAL: &[&str] = &[
    "command_status",
    "manage_task",
    "send_command_input",
    "wait",
    "wait_5_seconds",
    "finish",
    "list_permissions",
];

/// Where its own log says what it waited for or how it went, besides warnings and errors.
const TELLING: [&str; 7] = [
    "auth.go",
    "code_assist_client.go",
    "http_helpers.go",
    "machine_generate.go",
    "printmode.go",
    "server.go",
    "streaminput.go",
];

/// Whether a line of [`TOOL_LOG`] can help to find out why a run failed. `None` if it belongs to
/// the line before it. Most of the others only tell how the tool was set up, and one of them
/// names the owner's account.
pub fn tool_log_says_why(line: &str) -> Option<bool> {
    // I1223 13:09:27.030751  1 file.go:432] text
    let (kind, rest) = line.split_at_checked(1)?;
    let (head, _) = rest.split_once("] ")?;
    let mut head = head.split_whitespace();
    let is_date = |date: &str| date.len() == 4 && date.bytes().all(|b| b.is_ascii_digit());
    head.next().filter(|date| is_date(date))?;
    let (file, _) = head.nth(2)?.split_once(':')?;
    match kind {
        "W" | "E" | "F" => Some(true),
        "I" => Some(TELLING.contains(&file)),
        _ => None,
    }
}

impl Antigravity {
    pub fn installed(path: &str) -> Self {
        let program = installed("agy", path);
        let home = env::home_dir().unwrap_or_default();
        Self { program, home }
    }

    fn settings(assignment: &Assignment) -> Value {
        let mut allow = vec!["mcp(orchard/*)".to_owned()];
        let read = assignment.readable.iter();
        allow.extend(read.map(|p| format!("read_file({})", text(p))));
        let mut deny = vec![
            "read_url(*)".to_owned(),
            "execute_url(*)".to_owned(),
            format!("read_file({})", text(&assignment.private)),
            format!("write_file({})", text(&assignment.private)),
        ];
        // Otherwise a worker could plant a hook here, and the tool would run it unsandboxed. The
        // disk may take .AGENTS for .agents, and the tool does not say that its rules do.
        let folder = text(&assignment.folder);
        let names = CUSTOM.iter().chain(&[GEMINI]);
        deny.extend(
            names
                .flat_map(|name| spellings(name))
                .map(|n| format!("write_file({folder}/{n})")),
        );
        json!({
            "agentMode": "accept-edits",
            "toolPermission": "proceed-in-sandbox",
            "enableTerminalSandbox": true,
            "allowNonWorkspaceAccess": false,
            "artifactReviewPolicy": "always-proceed",
            "disableSlashCommands": true,
            "sharedServer": "off",
            // Never pay with credits once the plan's quota is used up.
            "useG1Credits": false,
            "permissions": { "allow": allow, "ask": [], "deny": deny },
        })
    }
}

impl Antigravity {
    /// What keeps any run from working or from being safe, asked again before each one.
    fn in_the_way(&self) -> Option<WhyNot> {
        hook_is_blind(&HOOK_READERS)
            .map(WhyNot::definite)
            .or_else(|| self.own_servers(&AtomicBool::new(false)))
            .or_else(|| self.own_setup())
    }

    /// The owner's own MCP servers start with every run, outside the sandbox, and no flag or
    /// setting of one run stops them. Seen with agy 1.6.4: a server with `disabled: true` starts
    /// too, also with `agy models` and `agy usage`, but not with `agy mcp list`. So this comes
    /// before all of those. The disabled ones can be left alone once agy no longer starts them, and
    /// all of them once it can leave them out for one run.
    fn own_servers(&self, stop: &AtomicBool) -> Option<WhyNot> {
        let Some(mut servers) = self.servers_in_file() else {
            return Some(WhyNot::definite(
                "Orchard cannot tell whether Antigravity has MCP servers of its own, because it \
                 cannot read ~/.gemini/config/mcp_config.json",
            ));
        };
        let list = probe::question(&self.program, &["mcp", "list"], &[], &[]);
        let list = probe::run_to_end(list, Duration::from_secs(10), stop);
        let list = match list.ok().flatten() {
            None => return Some(WhyNot::slow("Antigravity")),
            Some(a) if !a.success => {
                return Some(WhyNot::passing(
                    "Antigravity could not list its MCP servers",
                ));
            }
            Some(a) => a.out,
        };
        let Some(listed) = listed_servers(&list) else {
            return Some(WhyNot::definite(
                "Orchard cannot tell whether Antigravity has MCP servers of its own, because it \
                 does not understand what `agy mcp list` says",
            ));
        };
        servers.extend(listed);
        servers.sort();
        servers.dedup();
        (!servers.is_empty()).then(|| WhyNot::definite(servers_in_the_way(&servers)))
    }

    /// `None` if the file is there and cannot be understood.
    fn servers_in_file(&self) -> Option<Vec<String>> {
        let text = match fs::read_to_string(self.home.join(".gemini/config/mcp_config.json")) {
            Ok(text) if text.trim().is_empty() => return Some(vec![]),
            Ok(text) => text,
            Err(why) if why.kind() == ErrorKind::NotFound => return Some(vec![]),
            Err(_) => return None,
        };
        let file: Map<String, Value> = serde_json::from_str(&text).ok()?;
        match file.get("mcpServers") {
            None => Some(vec![]),
            Some(servers) => Some(servers.as_object()?.keys().cloned().collect()),
        }
    }

    /// The owner's own plugins and hooks load in every run and cannot be turned off for one. Their
    /// own rules may allow more than ours, and nothing says which of them win.
    fn own_setup(&self) -> Option<WhyNot> {
        let limit = Duration::from_secs(10);
        let plugins = probe::ask(&self.program, &["plugin", "list", "--json"], &[], limit);
        match plugins {
            None => return Some(WhyNot::slow("Antigravity")),
            Some(a) if !a.success => {
                return Some(WhyNot::passing("Antigravity could not list its plugins"));
            }
            Some(a) if a.out.trim() != "[]" => {
                return Some(WhyNot::definite(
                    "Antigravity has plugins, which one run cannot turn off",
                ));
            }
            Some(_) => {}
        }
        self.own_files().map(WhyNot::definite)
    }

    fn own_files(&self) -> Option<&'static str> {
        if fs::symlink_metadata(self.home.join(".gemini/config/hooks.json")).is_ok() {
            return Some("Antigravity has hooks, which one run cannot turn off");
        }
        let settings = self.home.join(".gemini/antigravity-cli/settings.json");
        if fs::symlink_metadata(&settings).is_err() {
            return None;
        }
        let settings = fs::read(settings).ok();
        let settings = settings.and_then(|s| serde_json::from_slice::<Value>(&s).ok());
        let Some(settings) = settings.filter(Value::is_object) else {
            return Some("The settings of Antigravity could not be read");
        };
        let empty = |value: Option<&Value>| match value {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => text.is_empty(),
            Some(Value::Array(list)) => list.is_empty(),
            Some(_) => false,
        };
        let rules = &settings["permissions"];
        if !(rules.is_null() || rules.is_object()) || !empty(rules.get("allow")) {
            return Some(
                "The settings of Antigravity allow actions, which one run cannot turn off",
            );
        }
        // All other keys that matter are set for the run. These have no value for "none".
        let others = ["sandboxProxy", "modelProvider", "gcp", "customModelsConfig"];
        others
            .iter()
            .any(|key| !empty(settings.get(key)))
            .then_some("Antigravity is set up with a proxy, or to use something else than the plan")
    }
}

impl Adapter for Antigravity {
    fn kind(&self) -> Kind {
        Kind::Antigravity
    }

    fn why_deaf(&self) -> Option<&'static str> {
        Some("Antigravity takes no words before it has finished")
    }

    fn available(&self) -> Availability {
        let Some(version) = probe::version(&self.program) else {
            return Availability {
                version: None,
                why_not: Some(WhyNot::no_version(&self.program, "Antigravity")),
                who: None,
            };
        };
        Availability {
            version: Some(version),
            why_not: self.in_the_way().or_else(|| signed_out(&self.program)),
            who: None,
        }
    }

    fn what_is_left(&self, stop: &AtomicBool) -> std::result::Result<WhatIsLeft, WhyNot> {
        // It would start these too, and one may be new since the last look.
        if let Some(why) = self.own_servers(stop) {
            return Err(why);
        }
        // A server of its own would go on afterwards. These have to stand before the command.
        let no_server = ["--no-server", "--settings", r#"{"sharedServer":"off"}"#];
        let args = [&no_server[..], &["usage", "--json"]].concat();
        let command = probe::question(&self.program, &args, &[], &[]);
        // Google's service answers this too. Seen with agy 1.6.4.
        match probe::answer_alone(command, left::LIMIT, stop) {
            Err(_) => Err(WhyNot::no_version(&self.program, "Antigravity")),
            Ok(None) => Err(WhyNot::slow("Antigravity")),
            Ok(Some(answer)) => Some(answer)
                .filter(|answer| answer.success)
                .and_then(|answer| left::of_antigravity(&answer.out))
                .ok_or_else(|| WhyNot::not_left("Antigravity")),
        }
    }

    fn prepare(&self, assignment: &Assignment) -> Result<Launch> {
        let assignment = &check(assignment)?;
        // It has no switch for its own tools, and none that keeps a conversation out of its folder.
        if assignment.only_orchard {
            return refused("Antigravity cannot work without its own tools");
        }
        // Something may have been added or removed since `available`.
        if let Some(why) = self.in_the_way() {
            return refused(if why.passing {
                format!("{}. That can pass, so try again", why.text)
            } else {
                why.text
            });
        }
        customized(&assignment.folder)?;
        let run = &assignment.run;
        // It has no flag for MCP servers, but reads this from every folder it is given.
        let own = run.folder("antigravity")?;
        run.folder("antigravity/.agents")?;
        // Otherwise it offers only the names, and keeps how to call them in a file outside the
        // worker's folder.
        let tools: Map<String, Value> = assignment
            .mcp
            .tools
            .iter()
            .map(|name| (name.clone(), json!({ "eager": true })))
            .collect();
        let mcp = json!({ "mcpServers": { "orchard": {
            "command": text(&assignment.mcp.program),
            "args": assignment.mcp.args,
            "enabledTools": assignment.mcp.tools,
            "tools": tools,
            "timeoutSeconds": LONGEST_CALL,
        }}});
        run.write(
            "antigravity/.agents/mcp_config.json",
            mcp.to_string().as_bytes(),
        )?;
        let hooks = json!({ "orchard": { "PreToolUse": [{
            "matcher": "*",
            // The call goes on without an answer when the time is up.
            "hooks": [{ "type": "command", "command": HOOK, "timeout": 120 }],
        }]}});
        run.write(
            "antigravity/.agents/hooks.json",
            hooks.to_string().as_bytes(),
        )?;
        let settings = Self::settings(assignment).to_string();
        let settings = run.write("antigravity-settings.json", settings.as_bytes())?;
        let message = json!({ "event": "user", "message": { "content": assignment.task } });

        let mut args: Vec<String> = [
            "--no-server",
            "--sandbox",
            "--mode",
            "accept-edits",
            "--disable-slash-commands",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
        ]
        .map(Into::into)
        .into();
        args.extend(["--settings".into(), text(&settings)]);
        args.extend(["--add-dir".into(), text(&own)]);
        args.extend(["--log-file".into(), text(&run.path().join(TOOL_LOG))]);
        if let Some(model) = &assignment.model {
            args.extend(["--model".into(), model.clone()]);
        }
        if let Some(effort) = &assignment.effort {
            args.extend(["--effort".into(), effort.clone()]);
        }
        Ok(Launch {
            program: self.program.clone(),
            args,
            env: environment(assignment, &[]),
            folder: assignment.folder.clone(),
            stdin: Some(run.write("task", format!("{message}\n").as_bytes())?),
            talks: false,
        })
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(AntigravityReader::default())
    }
}

/// The names of all servers, also of the disabled ones, from what `agy mcp list` prints. `None` if any line
/// is not as expected, because a server that is overlooked would run without a sandbox.
///
/// ```text
/// NAME   TYPE   STATUS    COMMAND/URL
/// mcpls  stdio  disabled  /usr/local/bin/mcpls
/// ```
fn listed_servers(list: &str) -> Option<Vec<String>> {
    let mut lines = list.lines().filter(|line| !line.trim().is_empty());
    let head = lines.next()?;
    if head.trim() == "No MCP servers configured." {
        return lines.next().is_none().then(Vec::new);
    }
    if head
        .split_whitespace()
        .ne(["NAME", "TYPE", "STATUS", "COMMAND/URL"])
    {
        return None;
    }
    // Names and commands can hold spaces, so only the place of a column says what is in it. The
    // head is plain ASCII, and the columns are aligned by characters.
    let (kind, status, command) = (
        head.find("TYPE")?,
        head.find("STATUS")?,
        head.find("COMMAND")?,
    );
    let mut servers = lines.peekable();
    servers.peek()?;
    let mut names = Vec::new();
    for line in servers {
        let line: Vec<char> = line.chars().collect();
        let column = |from: usize, to: usize| {
            let text: String = line.get(from..to)?.iter().collect();
            // Two spaces end each column, so nothing of one reaches into the next.
            text.ends_with("  ").then(|| text.trim().to_owned())
        };
        let name = column(0, kind)?;
        match &*column(status, command)? {
            _ if name.is_empty() => return None,
            "disabled" | "enabled" => names.push(name),
            _ => return None,
        }
    }
    Some(names)
}

fn servers_in_the_way(names: &[String]) -> String {
    let named: Vec<_> = names.iter().map(|name| one_line(name, 60)).collect();
    let plain = |name: &String| {
        !name.starts_with('-')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let commands = named.iter().map(|name| match plain(name) {
        true => format!("`agy mcp remove {name}`"),
        false => format!("`agy mcp remove` and the name {name}"),
    });
    format!(
        "Antigravity has MCP servers of its own: {}. It starts them beside every worker, outside \
         the worker's sandbox, a disabled one as well, and Orchard cannot leave them out for one \
         run. Take them out with {}. That also forgets how they are set up, and it counts for your \
         own Antigravity sessions",
        named.join(", "),
        commands.collect::<Vec<_>>().join(", "),
    )
}

/// Without one of them the hook refuses every tool, so a run would only waste the plan.
fn hook_is_blind(readers: &[&str]) -> Option<&'static str> {
    let found = readers.iter().any(|reader| Path::new(reader).is_file());
    (!found).then_some("Antigravity needs jq in /usr/bin. Install the package jq")
}

/// It has no command that only says whether it is signed in. Listing models needs a sign-in and
/// asks no model anything.
fn signed_out(program: &Path) -> Option<WhyNot> {
    match probe::ask(program, &["models"], &[], Duration::from_secs(20)) {
        // Google's service sometimes takes a minute to answer this.
        None => Some(WhyNot::slow("Antigravity")),
        Some(a) if (a.out.clone() + &a.err).trim() == "Please sign in" => Some(WhyNot::signed_out(
            "Antigravity is signed out. Run agy login",
        )),
        Some(a) if a.success && a.err.trim().is_empty() && lists_models(&a.out) => None,
        Some(_) => Some(WhyNot::passing("Antigravity could not list its models")),
    }
}

// A heading or a model of another family says nothing about sign-in. A diagnostic beside
// an otherwise readable list makes the probe inconclusive.
fn lists_models(text: &str) -> bool {
    let mut found = false;
    for line in text.lines() {
        let line = line.trim().to_ascii_lowercase();
        if [
            "sign in",
            "signed out",
            "not signed in",
            "not logged in",
            "login required",
            "authentication required",
            "error",
            "failed",
            "could not",
            "cannot",
            "timed out",
            "unauthorized",
            "forbidden",
        ]
        .iter()
        .any(|word| line.contains(word))
        {
            return false;
        }
        found |= line == "gemini"
            || line
                .strip_prefix("gemini")
                .and_then(|rest| rest.strip_prefix([' ', '-']))
                .is_some_and(|version| version.starts_with(|ch: char| ch.is_ascii_digit()));
    }
    found
}

/// It says that it only looks at the top of a project. This looks everywhere, in case it does more.
fn customized(folder: &Path) -> Result<()> {
    fn walk(root: &Path, at: &Path) -> Result<()> {
        for entry in fs::read_dir(at)? {
            let entry = entry?;
            let path = entry.path();
            let shown = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string();
            let name = folded(&entry.file_name());
            if name == ".git" {
                continue;
            }
            if name == GEMINI {
                return refused(format!(
                    "The project has {shown}, which Antigravity could run code from"
                ));
            }
            let is_folder = entry.file_type()?.is_dir();
            if CUSTOM.contains(&&*name) {
                if !is_folder {
                    return refused(format!("{shown} in the project is not a plain folder"));
                }
                harmless(&path, &shown)?;
            }
            if is_folder {
                walk(root, &path)?;
            }
        }
        Ok(())
    }
    walk(folder, folder)?;
    instructions_stay_inside(folder, &[CUSTOM, ANTIGRAVITY].concat())
}

fn harmless(custom: &Path, shown: &str) -> Result<()> {
    for entry in fs::read_dir(custom)? {
        let entry = entry?.file_name();
        if !HARMLESS.iter().any(|ok| entry == *ok) {
            return refused(format!(
                "The project has {shown}/{}. Antigravity would run what it names outside its \
                 sandbox, without asking.",
                entry.to_string_lossy()
            ));
        }
    }
    Ok(())
}

#[derive(Default)]
struct AntigravityReader {
    usage: super::usage::Reports,
    ending: Option<Ending>,
    words: Words,
    trouble: Trouble,
    /// The last step of which it is known that it began.
    began: Option<i64>,
}

impl Reader for AntigravityReader {
    fn usage(&self) -> crate::Usage {
        self.usage.usage()
    }
    fn line(&mut self, stream: Stream, line: &[u8]) -> Vec<LogLine> {
        let event = match (stream, serde_json::from_slice::<Value>(line)) {
            (Stream::Out, Ok(event)) => event,
            _ => {
                self.trouble.note(line);
                return Vec::new();
            }
        };
        match at(&event, "/event") {
            "step_update" => self.step(&event["step_update"]),
            "result" => {
                self.usage.report(crate::Usage {
                    tokens: super::usage::count(&event["result"]["usage"]["total_tokens"]),
                    cost_micros: None,
                });
                self.ending = Some(result(&event["result"]));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn limit(&self) -> Option<Ending> {
        self.trouble.limit()
    }

    fn end(&mut self, exit: Exit) -> Ending {
        self.trouble.end(self.ending.take(), exit)
    }
}

impl AntigravityReader {
    fn step(&mut self, step: &Value) -> Vec<LogLine> {
        let active = step["state"] == "ACTIVE";
        // Also one that only began or that failed: the tool was at work after its complaint.
        self.trouble.went_on();
        match at(step, "/step_type") {
            "agent_response" => {
                let mut lines = self.words.add(at(step, "/text_delta"));
                if !active {
                    lines.extend(self.words.end());
                }
                lines
            }
            // Names the helpers only while it starts them.
            "subagent" if active => {
                let what = "It tried to start a helper agent, which Orchard turns off";
                reached_out(what, &step["subagent_info"])
            }
            "subagent" if step["state"] == "ERROR" => Vec::new(),
            "subagent" => reached_out("It ran a helper agent", &step["subagent_info"]),
            _ if at(step, "/tool_name").is_empty() => Vec::new(),
            // It says so again and again while a tool works.
            _ if active => {
                let index = step["step_index"].as_i64();
                let is_new = self.began.replace(index.unwrap_or(-1)) != index;
                Vec::from_iter(began(step).filter(|_| is_new))
            }
            _ => tool(step),
        }
    }
}

fn tool(step: &Value) -> Vec<LogLine> {
    let name = at(step, "/tool_name");
    let input = &step["tool_info"]["parameters"];
    let error = at(step, "/tool_info/error/message");
    let own = name.strip_prefix("mcp_orchard_");
    if name == NOTES && error.contains(REFUSED) {
        return Vec::new();
    }
    let line = match name {
        _ if own.is_some() || name == "run_command" => None,
        _ if [LOCAL, READS, WRITES].concat().contains(&name) => None,
        // Everything else counts as reaching out, also what a later version adds.
        _ if error.is_empty() => Some(format!("It used {name}, which Orchard turns off")),
        _ => Some(format!("It tried {name} and was refused: {error}")),
    };
    if let Some(what) = line {
        return reached_out(&what, input);
    }
    let mut line = known(step, StepState::Done);
    if let Some(step) = line.step.as_mut().filter(|_| !error.is_empty()) {
        (step.state, step.got) = (StepState::Failed, Some(error.into()));
    }
    vec![line]
}

/// Only of the tools that it may have. The others say more once they are over.
fn began(step: &Value) -> Option<LogLine> {
    let name = at(step, "/tool_name");
    let known_here = name.starts_with("mcp_orchard_")
        || [READS, LOCAL, WRITES].concat().contains(&name)
        || name == "run_command";
    known_here.then(|| known(step, StepState::Running))
}

fn known(step: &Value, state: StepState) -> LogLine {
    let name = at(step, "/tool_name");
    let input = &step["tool_info"]["parameters"];
    let output = at(step, "/tool_info/output");
    let of = |does| Step {
        given: whole(input),
        got: whole(&output.into()),
        ..Step::new(does, step["step_index"].to_string(), state)
    };
    if let Some(tool) = name.strip_prefix("mcp_orchard_") {
        return called(of(Does::Call), "orchard", tool);
    }
    if name == "run_command" {
        let code = code(output);
        let state = match code {
            None | Some(0) => state,
            Some(_) => StepState::Failed,
        };
        let step = of(Does::Command);
        return Step {
            code,
            state,
            ..step
        }
        .line(at(input, "/CommandLine"));
    }
    if READS.contains(&name) {
        let does = match name {
            "read_file" | "view_file" | "list_dir" => Does::Read,
            _ => Does::Search,
        };
        let (text, path) = looked(name, input);
        return LogLine {
            path,
            ..of(does).line(text)
        };
    }
    if LOCAL.contains(&name) {
        return of(Does::Other).line(name);
    }
    let path = match at(input, "/Path") {
        "" => at(input, "/TargetFile"),
        path => path,
    };
    let edits = vec![Edit {
        path: path.into(),
        ..Edit::default()
    }];
    Step {
        edits,
        ..of(Does::Edit)
    }
    .line(path)
}

/// The tool with everything it was given. A later version may have other words for a search.
fn looked(name: &str, input: &Value) -> (String, Option<String>) {
    let (mut what, mut path) = (vec![name.to_owned()], None);
    for (key, value) in input.as_object().into_iter().flatten() {
        let Some(given) = value.as_str().filter(|text| !text.is_empty()) else {
            continue;
        };
        let given = plain(given.as_bytes(), 300);
        let is_path = ["Path", "File", "Dir"]
            .iter()
            .any(|word| key.contains(word));
        match is_path && path.is_none() {
            true => path = Some(given),
            false => what.push(given),
        }
    }
    (what.join(" "), path)
}

/// The code is only given in words, on a line of its own.
fn code(output: &str) -> Option<i32> {
    let line = output
        .lines()
        .take(3)
        .find_map(|l| l.strip_prefix("Command exited with code "))?;
    line.trim_end_matches('.').parse().ok()
}

fn result(result: &Value) -> Ending {
    let error = at(result, "/error");
    if result["status"] != "SUCCESS" {
        let detail = match error {
            "" => at(result, "/status"),
            error => error,
        };
        return Ending::said(detail);
    }
    // A denied action ends the turn at once, and it still calls that a success. What it said
    // before proves nothing.
    let denied = result["denied_actions"]
        .as_array()
        .is_some_and(|d| !d.is_empty());
    if denied {
        let action = at(result, "/denied_actions/0/action");
        let detail = format!("Denied action: {action}");
        return Ending::failed(Failure::PermissionDenied, &detail);
    }
    Ending::Finished
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_says_which_file_and_not_that_a_list_of_steps_was_refused() {
        assert!(HOOK.contains(REFUSED));
        let step = |name: &str, input: Value, error: &str| {
            tool(&json!({ "tool_name": name, "tool_info": {
                "parameters": input, "error": { "message": error },
            } }))
        };
        let shown = |name: &str, input| step(name, input, "")[0].shown(Path::new("/work"));
        let read = json!({ "Path": "/work/a/b.txt", "StartLine": 3 });
        assert_eq!(shown("read_file", read), "read_file a/b.txt");
        assert_eq!(shown("list_dir", json!({ "Path": "/work" })), "list_dir .");
        let elsewhere = json!({ "Path": "/workshop/a.txt" });
        assert_eq!(shown("read_file", elsewhere), "read_file /workshop/a.txt");
        // What was searched for or run stays as it was.
        let search = json!({ "Query": "/work/src", "SearchPath": "/work/web" });
        assert_eq!(shown("grep_search", search), "grep_search /work/src web");
        let command = json!({ "CommandLine": "ls /work/a" });
        assert_eq!(shown("run_command", command), "ls /work/a");
        assert_eq!(
            shown("write_file", json!({ "Path": "/work/a.txt" })),
            "a.txt"
        );
        let long = shown(
            "read_file",
            json!({ "Path": format!("/{}", "x".repeat(400)) }),
        );
        assert!(long.ends_with("xx…") && long.len() < 400, "{long}");
        let refused = format!("tool call denied by pre-tool hook: {REFUSED}");
        assert_eq!(step(NOTES, json!({ "steps": "one" }), &refused), []);
        // If it ran, the hook did not do its work. And whatever could reach out stays in the log.
        assert!(step(NOTES, json!({}), "")[0].always);
        let search = step("search_web", json!({ "query": "pomelo" }), &refused);
        assert!(search[0].always && search[0].text.contains("pomelo"));
    }

    #[test]
    fn a_hook_that_can_read_nothing_is_told_before_a_run() {
        assert_eq!(hook_is_blind(&["/does/not/exist", "/bin/sh"]), None);
        let why = hook_is_blind(&["/does/not/exist"]).unwrap();
        assert!(why.contains("jq"), "{why}");
    }
}
