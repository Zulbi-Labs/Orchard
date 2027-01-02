use std::{
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    Adapter, Answered, Assignment, Availability, ByUse, Conversation, Ending, Exit, Failure, Kind,
    LineKind, LogLine, Model, Reader, Reset, Stream, Talks, Trouble, WhyNot, answer_in, at, called,
    check, environment, failure, gateway, has, installed, instructions_stay_inside, is_a_model,
    is_an_id, models, probe, remove_named, spellings, steers, takes_any_case, text, whole,
};
use crate::{
    claude_names::STEERS,
    error::{Result, refused},
    run::Launch,
    short_way,
    step::{Does, Edit, Step, StepState, Todo, Words},
    toolbox::tool_folders,
};

#[cfg(target_os = "linux")]
mod commands;
mod talk;

const NO_COMMANDS: &str = "Claude Code can't run commands on this computer. Choose another tool.";

/// Anthropic's Claude Code, checked against 2.1.354. Where nothing else is said, the limits below are what
/// its documentation says. The owner's tap that every run needs is the Host's to enforce.
pub struct Claude {
    pub program: PathBuf,
    /// `None` for the owner's own plan.
    pub by_use: Option<ByUse>,
}

const OWN: &[&str] = &["CLAUDE_CONFIG_DIR"];

/// The only tools of its own it gets. Leaving out `Agent` leaves out subagents.
const TOOLS: &str = "Bash,Read,Edit,Write";

/// Both allowed and to be asked about. Its sandbox lets commands pass the second rule, so only those
/// inside run. Outside it would ask, and [`ALONE`] makes that a no.
const COMMANDS: &str = "Bash";

const KEEPS_NOTHING: &str = "--no-session-persistence";

/// Where it keeps files with the ID of a conversation in their names. It has no command that removes
/// one conversation.
const KEPT: [&str; 6] = [
    "projects",
    "file-history",
    "session-env",
    "tasks",
    "todos",
    "debug",
];

/// Without the owner's own setup, and without anybody who could answer it.
const ALONE: [&str; 12] = [
    "--print",
    "--output-format",
    "stream-json",
    "--verbose",
    "--restricted",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--no-chrome",
    "--permission-mode",
    "dontAsk",
    "--permission-prompts",
    "none",
];

/// Files of people and of other programs, and terminals, where the owner may type a password.
#[cfg(not(target_os = "linux"))]
const CLOSED: &[&str] = &[
    "/Users",
    "/Volumes",
    "/private/tmp",
    "/private/var/tmp",
    "/private/var/folders",
    // Settings and data of servers that Homebrew installed.
    "/opt/homebrew/etc",
    "/opt/homebrew/var",
    "/usr/local/etc",
    "/usr/local/var",
    "/dev/tty*",
    "/dev/ptmx",
];

/// Instead of loading the project's instructions, it reads them with its own confined tool.
const INSTRUCTIONS: &str = "Before you start, read AGENTS.md or CLAUDE.md in this folder if \
    there is one. Read the ones in deeper folders when you work there.";

const QUIET: &[(&str, &str)] = &[
    // Claude Code reads these files itself, outside its sandbox, also through a link that a worker
    // makes while it runs. This keeps out the owner's own as well.
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1"),
    ("CLAUDE_CODE_DISABLE_CRON", "1"),
    gateway::QUIET,
    ("ENABLE_CLAUDEAI_MCP_SERVERS", "false"),
];

impl Claude {
    pub fn installed(path: &str) -> Self {
        let program = installed("claude", path);
        Self {
            program,
            by_use: None,
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn reading(&self) -> Result<(Vec<String>, Vec<String>)> {
        Ok((
            CLOSED.iter().map(|path| (*path).to_owned()).collect(),
            Vec::new(),
        ))
    }

    /// The program that it starts again in its sandbox, to keep commands from the sockets of
    /// others. If they cannot read it, each of them ends with 127 and says nothing.
    #[cfg(target_os = "linux")]
    fn itself(&self) -> Result<PathBuf> {
        use super::{started_by, unusual};
        use std::{fs, io::Read};

        let Ok(program) = fs::canonicalize(&self.program) else {
            return refused("Claude Code is not installed");
        };
        let program = started_by(&program).unwrap_or(program);
        if program
            .to_str()
            .is_none_or(|path| path.chars().any(unusual))
        {
            return refused(format!(
                "Orchard cannot open {} to Claude Code's sandbox, because its name holds special \
                 characters",
                program.display()
            ));
        }
        let mut start = [0; 4];
        let read = fs::File::open(&program).and_then(|mut file| file.read_exact(&mut start));
        // A shim of mise is a link to mise itself, which then starts another program.
        if read.is_err() || start != *b"\x7fELF" || program.ends_with("mise") {
            return refused(format!(
                "{} only starts Claude Code, and Orchard cannot tell from where. No command would \
                 work in its sandbox. Install Claude Code itself, or put its own folder first in \
                 PATH",
                program.display()
            ));
        }
        Ok(program)
    }

    /// What its commands cannot read, and what they can after all. Everything is closed that is
    /// not opened by name, because the same disk can be mounted a second time in any place, as in
    /// WSL below `/mnt/wslg/distro`. `/` also closes what appears there later. Claude Code does not
    /// say what it makes of `/`, so each folder that is there now is named too. `/proc` and `/dev`
    /// are the sandbox's own.
    #[cfg(target_os = "linux")]
    fn reading(&self) -> Result<(Vec<String>, Vec<String>)> {
        use super::unusual;
        use crate::{
            error::refused,
            sandbox::{SERVERS, SETTINGS, SYSTEM},
        };
        use std::{fs, path::Path};

        let plain = |path: &Path| !text(path).chars().any(unusual);
        let mut closed: Vec<String> = SERVERS.map(Into::into).into();
        closed.push("/".into());
        for entry in fs::read_dir("/")? {
            let entry = entry?;
            let path = entry.path();
            let ours = |own: &[&str]| own.iter().any(|own| path == Path::new(own));
            // What a link leads to is closed or open by its own name.
            if entry.file_type()?.is_symlink() || ours(&SYSTEM) || ours(&["/proc", "/dev"]) {
                continue;
            }
            if path.to_str().is_none() || !plain(&path) {
                return refused(format!(
                    "Orchard cannot close {} to Claude Code, because its name holds special \
                     characters",
                    path.display()
                ));
            }
            closed.push(text(&path));
        }
        closed.sort();
        // The last is how tests find `localhost`.
        let open = SYSTEM.iter().chain(&SETTINGS).chain(&["/etc/hosts"]);
        let mut open: Vec<String> = open.map(|path| (*path).to_owned()).collect();
        open.push(text(&self.itself()?));
        Ok((closed, open))
    }

    /// Its sandbox puts an empty file in the place of each forbidden name while a command runs, and
    /// `git add .` fails at those. A save does not read this list, so it hides no edit.
    #[cfg(target_os = "linux")]
    fn let_git_pass(folder: &std::path::Path) -> Result<()> {
        use crate::{claude_names::FORBIDDEN, error::refused};
        use std::{fs, io::Write};
        let git = folder.join(".git");
        if !fs::symlink_metadata(&git).is_ok_and(|git| git.is_dir()) {
            return Ok(());
        }
        let names = STEERS.iter().chain(&FORBIDDEN);
        let lines: String = names.map(|name| format!("/{name}\n")).collect();
        let why = "# Claude Code's sandbox puts empty files here while a command runs.\n";
        // A worker had this folder before, so nothing here is written through a link.
        let info = git.join("info");
        match fs::symlink_metadata(&info) {
            Ok(info) if info.is_dir() => {}
            Ok(_) => return refused(format!("{} is not a folder", info.display())),
            Err(_) => fs::create_dir(&info)?,
        }
        let new = info.join("exclude.new");
        match fs::remove_file(&new) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        fs::File::create_new(&new)?.write_all(format!("{why}{lines}").as_bytes())?;
        Ok(fs::rename(new, info.join("exclude"))?)
    }

    /// `temporary` is the run's scratch folder by the path that its commands get.
    fn settings(&self, assignment: &Assignment, temporary: &Path) -> Result<Value> {
        // Two slashes start an absolute path in a permission rule.
        let rule = |tool: &str, path| format!("{tool}(/{}/**)", text(path));
        let private = &assignment.private;
        let mut deny = vec![rule("Read", private), rule("Edit", private)];
        deny.extend(assignment.readable.iter().map(|p| rule("Edit", p)));
        let folder = text(&assignment.folder);
        let tools = assignment.mcp.tools.iter();
        let mut allow: Vec<String> = tools.map(|t| format!("mcp__orchard__{t}")).collect();
        if !assignment.only_orchard {
            allow.extend(["Read".into(), rule("Edit", &assignment.folder)]);
            // Without this it asks about some commands in the sandbox, such as a loop, and nobody answers.
            allow.push(COMMANDS.into());
        }
        let home = env::home_dir().unwrap_or_else(|| "/Users".into());
        let mut open = vec![text(&assignment.folder), text(&assignment.scratch)];
        if temporary != assignment.scratch {
            open.push(text(temporary));
        }
        if !assignment.only_orchard {
            open.extend(assignment.readable.iter().map(|p| text(p)));
        }
        // Whoever can write into the private folder can sign in as the owner.
        let mut deny_write = vec![text(private)];
        deny_write.extend(assignment.readable.iter().map(|p| text(p)));
        // Its sandbox opens these again if they are there, whatever else is closed.
        #[cfg(target_os = "linux")]
        deny_write.push("/tmp/claude".into());
        #[cfg(not(target_os = "linux"))]
        deny_write.extend([
            "/private/tmp/claude".into(),
            format!("/private/tmp/claude-{}", short_way::me()),
        ]);
        // Each name that is not there gets an empty file on Linux while a command runs, so there are
        // no more names than the disk needs.
        let any_case = takes_any_case(&assignment.folder);
        for name in STEERS.iter().flat_map(|name| match any_case {
            true => spellings(name),
            false => vec![(*name).to_owned()],
        }) {
            deny.push(format!("Edit(/{folder}/{name})"));
            deny.push(format!("Edit(/{folder}/{name}/**)"));
            deny_write.push(format!("{folder}/{name}"));
        }
        let mut closed = vec![text(&home), text(private)];
        let (more_closed, more_open) = self.reading()?;
        closed.extend(more_closed);
        open.extend(more_open);
        Ok(json!({
            "disableAllHooks": true,
            "autoMemoryEnabled": false,
            "permissions": {
                "allow": allow,
                "deny": deny,
                "ask": [COMMANDS],
                "blockReadsOutsideWorkingDirectories": true,
                "blockWritesOutsideWorkingDirectories": true,
                "disableBypassPermissionsMode": "disable",
            },
            "sandbox": {
                "enabled": true,
                "failIfUnavailable": true,
                "autoAllowBashIfSandboxed": true,
                "allowUnsandboxedCommands": false,
                "filesystem": {
                    "allowWrite": [text(&assignment.scratch)],
                    "denyRead": closed,
                    "allowRead": open,
                    "denyWrite": deny_write,
                },
                "network": { "allowedDomains": [], "strictAllowlist": true },
            },
        }))
    }
}

impl Adapter for Claude {
    fn kind(&self) -> Kind {
        Kind::Claude
    }

    #[cfg(target_os = "linux")]
    fn commands(&self) -> super::CommandCheck {
        commands::check()
    }

    fn available(&self) -> Availability {
        let Some(version) = probe::version(&self.program) else {
            return Availability {
                version: None,
                why_not: Some(WhyNot::no_version(&self.program, "Claude Code")),
                who: None,
            };
        };
        if let Some(by_use) = &self.by_use {
            let goes = gateway::claude_to(&self.program, &by_use.address);
            return Availability {
                version: Some(version),
                why_not: goes.why_not_there("Claude Code", &by_use.address),
                who: Some(by_use.id.clone()),
            };
        }
        let limit = Duration::from_secs(10);
        let status = probe::ask_with(
            &self.program,
            &["auth", "status"],
            OWN,
            &[gateway::QUIET],
            limit,
        )
        .and_then(|a| {
            let status = serde_json::from_str::<Value>(&a.out).ok()?;
            (a.success || status["loggedIn"] == false).then_some(status)
        });
        // The same person can have a plan of their own and one of a team.
        let who = status.as_ref().and_then(|s| {
            let (email, team) = (s["email"].as_str()?, s["orgId"].as_str()?);
            (!email.trim().is_empty() && !team.trim().is_empty()).then(|| format!("{email} {team}"))
        });
        let why_not = match status {
            Some(s) if s["loggedIn"] == false => Some(WhyNot::signed_out(
                "Claude Code is signed out. Run claude auth login",
            )),
            Some(s)
                if s["loggedIn"] == true
                    && at(&s, "/authMethod") == "claude.ai"
                    // A tap may start on a confirmed login even when the tool omits
                    // the team. Only the pair above can prove a payer for a later start.
                    && ["email", "orgId"].iter().all(|key| {
                        s.get(key).is_none_or(|v| v.as_str().is_some_and(|x| !x.trim().is_empty()))
                    }) =>
            {
                None
            }
            Some(s)
                if s["loggedIn"] == true
                    && matches!(at(&s, "/authMethod"), "api_key_helper" | "api_key") =>
            {
                Some(WhyNot::definite(
                    "Claude Code is not signed in with a Claude plan",
                ))
            }
            _ => Some(WhyNot::passing(
                "Claude Code did not say whether it is signed in",
            )),
        };
        let why_not = gateway::of_claude(&self.program).why_not("Claude Code", why_not);
        Availability {
            version: Some(version),
            why_not,
            who,
        }
    }

    fn models(&self) -> Option<Vec<Model>> {
        let settings = r#"{"disableAllHooks":true,"autoMemoryEnabled":false}"#;
        let more = [
            KEEPS_NOTHING,
            "--input-format",
            "stream-json",
            "--tools",
            "",
        ];
        let args = [&ALONE[..], &more, &["--settings", settings]].concat();
        let command = probe::question(&self.program, &args, OWN, QUIET);
        let limit = Duration::from_secs(10);
        let answer = probe::answer_to(command, models::ASK_CLAUDE, 4 << 20, limit)?;
        models::of_claude(&answer.out)
    }

    fn goes_on(&self) -> bool {
        true
    }

    fn takes_an_id(&self) -> bool {
        true
    }

    /// A gateway can have names of its own, and the one that answers is not one to ask for there.
    fn model_of(&self, _: &Conversation) -> Option<String> {
        self.by_use.as_ref().map(|by_use| by_use.model.clone())
    }

    fn forget(&self, conversation: &Conversation, _: &Path) -> Result<()> {
        // Everything of it is in its own folder.
        let (None, Some(id)) = (&self.by_use, &conversation.id) else {
            return Ok(());
        };
        let own = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
        let home = own.or_else(|| Some(env::home_dir()?.join(".claude")));
        match home.filter(|home| home.is_absolute()) {
            Some(home) => remove_named(&home, &KEPT, id),
            None => refused("Orchard does not know where Claude Code keeps its conversations"),
        }
    }

    fn prepare(&self, assignment: &Assignment) -> Result<Launch> {
        let assignment = &check(assignment)?;
        instructions_stay_inside(&assignment.folder, steers::CLAUDE)?;
        #[cfg(target_os = "linux")]
        Self::let_git_pass(&assignment.folder)?;
        // Such as the project for a Lead. Toolchains are large, and nobody works in them.
        let tools = tool_folders(&env::home_dir().unwrap_or_default());
        let projects = assignment
            .readable
            .iter()
            .filter(|path| !tools.contains(path));
        for folder in projects.clone().filter(|path| path.is_dir()) {
            instructions_stay_inside(folder, steers::CLAUDE)?;
        }
        let kept = assignment.conversation.as_ref();
        let earlier = kept.map(Conversation::earlier).transpose()?.flatten();
        let run = &assignment.run;
        let mcp = json!({ "mcpServers": { "orchard": {
            "type": "stdio",
            "command": text(&assignment.mcp.program),
            "args": assignment.mcp.args,
        }}});
        let mcp = run.write("claude-mcp.json", mcp.to_string().as_bytes())?;
        let temporary = short_way::to(&assignment.scratch)?;
        let mut settings = self.settings(assignment, &temporary)?;
        let mut env = match &self.by_use {
            None => environment(assignment, OWN),
            Some(by_use) => {
                settings["apiKeyHelper"] = helper(assignment)?.into();
                let mut env = environment(assignment, &[]);
                let model = assignment.model.as_ref().unwrap_or(&by_use.model);
                let home = match kept {
                    None => run.folder("claude")?,
                    Some(kept) => kept.open_home(&assignment.private)?,
                };
                env.extend(through(by_use, model, &home));
                env
            }
        };
        let settings = settings.to_string();
        let settings = run.write("claude-settings.json", settings.as_bytes())?;
        let mut args: Vec<String> = ALONE.map(Into::into).into();
        args.extend(match (kept, earlier) {
            (None, _) => vec![KEEPS_NOTHING.into()],
            (_, Some(id)) => vec!["--resume".into(), id.into()],
            (Some(kept), None) => match kept.id.as_deref().filter(|id| is_an_id(id)) {
                Some(id) => vec!["--session-id".into(), id.into()],
                None => return refused("Claude Code needs an ID for its conversation"),
            },
        });
        // Its words come while it writes them.
        args.push("--include-partial-messages".into());
        // Its help says that nothing at all turns off every tool of its own.
        let tools = if assignment.only_orchard { "" } else { TOOLS };
        args.extend(["--tools".into(), tools.into()]);
        args.extend(["--append-system-prompt".into(), INSTRUCTIONS.into()]);
        args.extend(["--mcp-config".into(), text(&mcp)]);
        args.extend(["--settings".into(), text(&settings)]);
        // On Linux Claude Code can create .claude/.cc-writes in each --add-dir even with denyWrite.
        // Two runs can then block each other in a shared tool folder. Commands read it through
        // the sandbox like single files, until Claude Code leaves read-only folders alone.
        // https://github.com/Zulbi-Labs/Orchard/actions/runs/52834471361/job/163555396574
        #[cfg(target_os = "linux")]
        let folders = projects;
        #[cfg(not(target_os = "linux"))]
        let folders = assignment.readable.iter();
        for path in folders.filter(|path| !assignment.only_orchard && path.is_dir()) {
            args.extend(["--add-dir".into(), text(path)]);
        }
        let first = self.by_use.as_ref().map(|by_use| &by_use.model);
        if let Some(model) = assignment.model.as_ref().or(first) {
            args.extend(["--model".into(), model.clone()]);
        }
        if let Some(effort) = &assignment.effort {
            args.extend(["--effort".into(), effort.clone()]);
        }
        // Otherwise its own temporary files are in /tmp, which its commands cannot read then.
        env.push(("CLAUDE_CODE_TMPDIR".into(), text(&temporary)));
        env.extend(QUIET.iter().map(|(k, v)| ((*k).into(), (*v).into())));
        Ok(Launch {
            program: self.program.clone(),
            args,
            env,
            folder: assignment.folder.clone(),
            stdin: Some(run.write("task", assignment.task.as_bytes())?),
            talks: false,
        })
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(ClaudeReader::default())
    }

    fn why_deaf(&self) -> Option<&'static str> {
        None
    }

    /// Only the input is another one, so the run is as closed as every other.
    fn talks(&self, assignment: &Assignment) -> Result<Talks> {
        let mut launch = self.prepare(assignment)?;
        launch.args.extend(talk::HEARS.map(Into::into));
        launch.stdin = Some(assignment.run.pipe()?);
        launch.talks = true;
        let reader = talk::TalkReader::new(&assignment.task);
        Ok(Talks::Yes(launch, Box::new(reader)))
    }
}

/// The line for a shell that Claude Code runs whenever it needs a token: at first, after some
/// minutes, and when the old one is refused. It runs outside of the sandbox of the commands.
fn helper(assignment: &Assignment) -> Result<String> {
    let Some(token) = &assignment.token else {
        return refused("Such an account needs a command for its token");
    };
    let program = text(&token.program);
    let words = [&program].into_iter().chain(&token.args);
    let words = words.map(|word| format!("'{}'", word.replace('\'', r"'\''")));
    Ok(words.collect::<Vec<_>>().join(" "))
}

/// Names for every kind of work that Claude Code chooses a model for by itself.
const MODELS: [&str; 7] = [
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    // Also for small work on the side.
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_AUTO_MODE_MODEL",
];

/// An empty settings folder keeps the owner's sign-in out, so their plan never pays instead.
fn through(by_use: &ByUse, model: &str, folder: &Path) -> Vec<(String, String)> {
    let headers = by_use.headers.iter();
    let headers: Vec<_> = headers
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    let mut env = vec![
        ("CLAUDE_CONFIG_DIR".into(), text(folder)),
        ("ANTHROPIC_BASE_URL".into(), by_use.address.clone()),
    ];
    if !headers.is_empty() {
        env.push(("ANTHROPIC_CUSTOM_HEADERS".into(), headers.join("\n")));
    }
    env.extend(MODELS.map(|name| (name.into(), model.into())));
    env
}

#[derive(Default)]
struct ClaudeReader {
    usage: super::usage::Reports,
    ending: Option<Ending>,
    /// The category Claude Code gave the last failed request.
    category: String,
    /// What it said about that request, unless it went on.
    failed: Option<String>,
    resets: Option<Reset>,
    trouble: Trouble,
    /// The full name of the model that it asks for, until that one answered.
    asked: String,
    model: Option<Answered>,
    is_news: bool,
    words: Words,
    asks_for: Option<String>,
    may_have_asked: bool,
    shortened: bool,
    /// Its tools at work, by their ID, with what stands on their line.
    at_work: HashMap<String, LogLine>,
    ran_command: bool,
    refused_command: bool,
}

impl Reader for ClaudeReader {
    fn usage(&self) -> crate::Usage {
        self.usage.usage()
    }
    fn command_state(&self) -> crate::CommandState {
        use crate::CommandState::*;
        if self.ran_command {
            Clear
        } else if self.at_work.iter().any(|(id, line)| {
            !id.is_empty() && line.step.as_ref().is_some_and(|s| s.does == Does::Command)
        }) {
            Pending
        } else if self.refused_command {
            AllRefused(NO_COMMANDS)
        } else {
            Clear
        }
    }

    fn line(&mut self, stream: Stream, line: &[u8]) -> Vec<LogLine> {
        let event = match (stream, serde_json::from_slice::<Value>(line)) {
            (Stream::Out, Ok(event)) => event,
            (stream, _) => {
                // Nobody knows what such a line of its answer would have said.
                self.may_have_asked |= stream == Stream::Out && !line.trim_ascii().is_empty();
                self.trouble.note(line);
                return Vec::new();
            }
        };
        // Without its conversation it ends with this alone, before it begins.
        self.may_have_asked |= at(&event, "/type") != "result";
        match (at(&event, "/type"), at(&event, "/subtype")) {
            ("system", "init") => {
                self.asked = at(&event, "/model").into();
                self.asks_for = is_a_model(&self.asked).then(|| self.asked.clone());
                strangers(&event)
            }
            ("system", "api_retry") => vec![LogLine::new(
                LineKind::Problem,
                format!(
                    "Claude Code is trying again after an error: {}",
                    at(&event, "/error")
                ),
            )],
            ("assistant", _) => {
                self.category = at(&event, "/error").into();
                if self.category.is_empty() {
                    // It recovered, so an earlier limit does not explain what comes later.
                    self.resets = None;
                    self.trouble.went_on();
                }
                let within = event["parent_tool_use_id"].as_str();
                if within.is_none() {
                    let said = blocks(&event).filter_map(|block| block["text"].as_str());
                    self.failed = (!self.category.is_empty()).then(|| said.collect());
                }
                // A helper can have a smaller one, and the run is not made by that.
                if within.is_none() {
                    self.name(at(&event, "/message/model"));
                }
                blocks(&event)
                    .flat_map(|block| self.did(block, within))
                    .collect()
            }
            ("user", _) => {
                self.trouble.went_on();
                blocks(&event).filter_map(|b| self.came_back(b)).collect()
            }
            // A helper's own words are in its message, once that is complete.
            ("stream_event", _) if event["parent_tool_use_id"].is_null() => {
                match at(&event, "/event/delta/type") {
                    "text_delta" => self.words.add(at(&event, "/event/delta/text")),
                    _ => Vec::new(),
                }
            }
            ("system", "compact_boundary") => {
                self.shortened = true;
                Vec::new()
            }
            ("system", "task_notification") => self.ended_behind(&event).into_iter().collect(),
            ("rate_limit_event", _) => {
                let info = &event["rate_limit_info"];
                if info["status"] == "rejected" {
                    self.category = "rate_limit".into();
                    self.resets = info["resetsAt"].as_i64().map(Reset::at);
                }
                Vec::new()
            }
            ("result", _) => {
                self.usage.report(crate::Usage::claude(&event));
                self.ending = Some(self.result(&event));
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn answered(&mut self) -> Option<Answered> {
        let news = std::mem::take(&mut self.is_news);
        self.model.clone().filter(|_| news)
    }

    fn asks_for(&mut self) -> Option<String> {
        self.asks_for.take()
    }

    fn shortened(&mut self) -> bool {
        std::mem::take(&mut self.shortened)
    }

    fn did_nothing(&self) -> bool {
        !self.may_have_asked && !matches!(self.ending, Some(Ending::Finished))
    }

    fn limit(&self) -> Option<Ending> {
        // Not the event alone. After that it can still go on, for example with what is paid besides the plan.
        let said = self.failed.as_deref().and_then(|said| self.at_limit(said));
        said.or_else(|| self.trouble.limit())
    }

    fn end(&mut self, exit: Exit) -> Ending {
        let ending = self.trouble.end(self.ending.take(), exit);
        if ending == Ending::Finished
            && let crate::CommandState::AllRefused(why) = self.command_state()
        {
            return Ending::failed(Failure::PermissionDenied, why);
        }
        ending
    }
}

impl ClaudeReader {
    fn name(&mut self, model: &str) {
        // Claude Code wrote such a message itself, for example about a request that failed.
        if model == "<synthetic>" {
            return;
        }
        let named = Answered::new(&self.asked, model);
        if (named.as_ref()).is_some_and(|named| named.instead_of.is_none()) {
            // Another one later works beside it, and not in its place.
            self.asked.clear();
        }
        if named.is_some() && named != self.model {
            (self.model, self.is_news) = (named, true);
        }
    }

    /// The last failed request, if a usage limit was the reason.
    fn at_limit(&self, detail: &str) -> Option<Ending> {
        match (&*self.category, &self.resets) {
            // A 429 can also be a short pause. Only a limit has a reset time or says so.
            ("rate_limit", None) => {
                let is_limit = matches!(failure(detail), Failure::UsageLimit { .. });
                is_limit.then(|| Ending::said(detail))
            }
            ("rate_limit", resets) => {
                let resets = resets.clone();
                Some(Ending::failed(Failure::UsageLimit { resets }, detail))
            }
            ("billing_error", _) => {
                Some(Ending::failed(Failure::UsageLimit { resets: None }, detail))
            }
            _ => None,
        }
    }

    fn result(&mut self, event: &Value) -> Ending {
        let said = at(event, "/result");
        if event["stop_reason"] == "refusal" {
            return Ending::failed(Failure::Refusal, said);
        }
        // `subtype` can say success for a request that failed. `is_error` cannot.
        if event["is_error"] == false && at(event, "/subtype") == "success" {
            return Ending::Finished;
        }
        // Some results have no text, only these.
        let errors = event["errors"].as_array().into_iter().flatten();
        let errors = errors.filter_map(Value::as_str);
        let errors: Vec<_> = errors.filter(|error| !error.trim().is_empty()).collect();
        let all = errors.join("; ");
        let detail = match (said, &*all) {
            ("", "") => at(event, "/subtype"),
            ("", all) => all,
            (said, _) => said,
        };
        // It goes on about a script and a command of its own, which the owner has neither of here.
        if detail.starts_with("Your apiKeyHelper script is failing") {
            return Ending::failed(Failure::SignedOut, "Claude Code got no token");
        }
        if let Some(limit) = self.at_limit(detail) {
            return limit;
        }
        let failure = match self.category.as_str() {
            "rate_limit" => return Ending::unsure(Failure::Connection, detail),
            // It gives this code also if the account may not do it. Then it goes on: "if your
            // sign-in is current, ask your admin about your access".
            "authentication_failed"
                if ["403", "sign-in is current"]
                    .iter()
                    .any(|words| has(&detail.to_lowercase(), words)) =>
            {
                return Ending::unsure(Failure::SignedOut, detail);
            }
            "authentication_failed" => Failure::SignedOut,
            // Signing in again changes neither. Its own words say more.
            "oauth_org_not_allowed" | "account_on_hold" => Failure::Unknown,
            "overloaded" | "server_error" => Failure::Connection,
            // Nobody knows which of them ended it.
            _ if said.is_empty() && errors.len() > 1 => {
                return Ending::unsure(Failure::Unknown, detail);
            }
            _ => return Ending::said(detail),
        };
        Ending::failed(failure, detail)
    }
}

/// Says so if anything but Orchard's server was loaded. The flags should make that impossible.
fn strangers(event: &Value) -> Vec<LogLine> {
    let servers = event["mcp_servers"].as_array().into_iter().flatten();
    let mut lines = Vec::new();
    let mut orchard = false;
    for server in servers {
        match (at(server, "/name"), at(server, "/status")) {
            ("orchard", "connected" | "pending") => orchard = true,
            ("orchard", _) => {}
            (name, _) => lines.push(LogLine::new(
                LineKind::Problem,
                format!("Claude Code also loaded the MCP server {name}"),
            )),
        }
    }
    if !orchard {
        let text = "Claude Code did not reach Orchard's tools";
        lines.push(LogLine::new(LineKind::Problem, text));
    }
    lines
}

fn blocks(event: &Value) -> impl Iterator<Item = &Value> {
    event["message"]["content"].as_array().into_iter().flatten()
}

/// What the tools of Claude Code are for. Those that are not here are shown as they came.
fn does(name: &str) -> Does {
    match name {
        "Bash" => Does::Command,
        "Read" => Does::Read,
        "Edit" | "Write" => Does::Edit,
        "Grep" | "Glob" | "WebSearch" => Does::Search,
        "TodoWrite" => Does::Plan,
        "Agent" | "Task" => Does::Helper,
        name if name.starts_with("mcp__") => Does::Call,
        _ => Does::Other,
    }
}

impl ClaudeReader {
    fn did(&mut self, block: &Value, within: Option<&str>) -> Vec<LogLine> {
        let thought = |text: &str| {
            let mut step = Step::new(Does::Thought, "", StepState::Done);
            step.within = within.map(Into::into);
            step.got = whole(&text.into());
            let line = step.line(text.trim());
            Vec::from_iter((!line.text.is_empty()).then_some(line))
        };
        match at(block, "/type") {
            "text" if within.is_some() => thought(at(block, "/text")),
            "text" => self.words.whole(at(block, "/text")),
            "thinking" => thought(at(block, "/thinking")),
            "tool_use" => {
                let line = began(block, within);
                self.at_work.insert(at(block, "/id").into(), line.clone());
                vec![line]
            }
            _ => Vec::new(),
        }
    }

    fn came_back(&mut self, block: &Value) -> Option<LogLine> {
        if at(block, "/type") != "tool_result" {
            return None;
        }
        let got = answer_in(&block["content"]);
        let failed = block["is_error"] == true;
        let id = at(block, "/tool_use_id");
        let Some(mut line) = self.at_work.remove(id) else {
            return Some(LogLine::new(LineKind::Problem, got?)).filter(|_| failed);
        };
        let step = line.step.as_mut()?;
        if !id.is_empty() && step.does == Does::Command {
            let refused = failed && got.as_deref().is_some_and(|text| {
                text.trim() == "Exit code 1\napply-seccomp: write /proc/self/setgroups (nested userns is capability-restricted; caller must provide CAP_SYS_ADMIN): Permission denied"
            });
            self.refused_command |= refused;
            self.ran_command |= !refused;
        }
        // Everything that it was given stands in its first line.
        (step.given, step.got) = (None, got);
        if failed {
            let said = step
                .got
                .as_deref()
                .and_then(|got| got.strip_prefix("Exit code "));
            step.code = said.and_then(|said| said.lines().next()?.trim().parse().ok());
        }
        step.state = match failed {
            true => StepState::Failed,
            // This is only the answer that it began.
            false if step.background => StepState::Running,
            false => StepState::Done,
        };
        if step.state == StepState::Running {
            self.at_work.insert(id.into(), line.clone());
        }
        Some(line)
    }

    /// Something in the background has ended.
    fn ended_behind(&mut self, event: &Value) -> Option<LogLine> {
        let mut line = self.at_work.remove(at(event, "/tool_use_id"))?;
        let step = line.step.as_mut()?;
        step.state = match at(event, "/status") {
            "completed" => StepState::Done,
            _ => StepState::Failed,
        };
        step.got = whole(&event["summary"]);
        Some(line)
    }
}

fn began(block: &Value, within: Option<&str>) -> LogLine {
    let (name, input) = (at(block, "/name"), &block["input"]);
    let does = does(name);
    let mut step = Step::new(does, at(block, "/id"), StepState::Running);
    step.within = within.map(Into::into);
    step.background = input["run_in_background"] == true;
    step.given = whole(input);
    let said = |key: &str| whole(&input[key]);
    let text = match does {
        Does::Command => said("command"),
        Does::Edit => {
            step.edits = vec![Edit {
                path: at(input, "/file_path").into(),
                was: said("old_string"),
                now: said("new_string").or_else(|| said("content")),
            }];
            said("file_path")
        }
        Does::Search => said("pattern").or_else(|| said("query")),
        Does::Plan => {
            let all = input["todos"].as_array().into_iter().flatten();
            step.plan = all.map(todo).collect();
            Some("Plan".into())
        }
        Does::Helper => said("description"),
        _ => None,
    };
    if let Some((server, tool)) = name
        .strip_prefix("mcp__")
        .and_then(|name| name.split_once("__"))
    {
        return called(step, server, tool);
    }
    let path = (does == Does::Read).then(|| said("file_path")).flatten();
    match path {
        // It gets short like every path of the worker's own folder.
        Some(path) => LogLine {
            path: Some(path),
            ..step.line("read")
        },
        None => step.line(text.unwrap_or_else(|| name.into())),
    }
}

fn todo(one: &Value) -> Todo {
    Todo {
        text: at(one, "/content").into(),
        state: match at(one, "/status") {
            "completed" => Some(StepState::Done),
            "in_progress" => Some(StepState::Running),
            _ => None,
        },
    }
}
