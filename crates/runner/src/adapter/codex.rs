mod talk;

use std::{
    collections::HashMap,
    fs, mem,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    Adapter, Answered, Assignment, Availability, ByUse, Conversation, Ending, Exit, Failure, Kind,
    LONGEST_ANSWER, LONGEST_CALL, LineKind, LogLine, Model, Person, Reader, Stream, Talks, Trouble,
    WhatIsLeft, WhyNot, answer_in, at, called, check, environment, for_commands, gateway,
    installed, instructions_stay_inside, is_a_model, is_an_id, left, models,
    probe::{self, Next, Talked},
    started_by, steers, text, whole,
};
use talk::{Begins, Features, LeavesOut, Names, Rules, TalkReader};

use crate::{
    error::{Result, refused},
    run::Launch,
    step::{Does, Edit, Step, StepState, Todo},
};

/// OpenAI's Codex CLI. Checked with codex-cli 0.179.0, the long answers also with 0.180.0.
pub struct Codex {
    pub program: PathBuf,
    /// `None` for the owner's own plan.
    pub by_use: Option<ByUse>,
}

const OWN: &[&str] = &["CODEX_HOME"];

/// Everything that reaches past the folder or brings in the owner's own setup. A name this
/// version does not know is an error, so an update cannot quietly bring one back.
const OFF: &[&str] = &[
    "apps",
    "browser_use",
    "browser_use_external",
    "browser_use_full_cdp_access",
    "computer_use",
    "daemon_auto_start",
    "goals",
    "hooks",
    "image_generation",
    "in_app_browser",
    "in_app_local_automation",
    "memories",
    "multi_agent",
    "plugins",
    "remote_plugin",
    "shell_snapshot",
    "skill_mcp_dependency_install",
    "tool_suggest",
    "workspace_dependencies",
];

/// No Codex knows it. It is asked for where a name that is passed over would open the most.
const NO_NAME: &str = "no_codex_knows_this";

/// With [`Assignment::only_orchard`]. Models that call their tools from a script keep that one, which
/// has no files and no network of its own, and in it a tool that edits files. [`Codex::permissions`] stops
/// that one. `tests/long_answers.rs` tries it.
const ITS_OWN_TOOLS: &[&str] = &["shell_tool", "sleep_tool", "unified_exec", "view_image"];

/// Also when it is only asked something.
const QUIET: &[&str] = &[
    "check_for_update_on_startup=false",
    "analytics.enabled=false",
];

const SETTINGS: &[&str] = &[
    "approval_policy=\"never\"",
    "web_search=\"disabled\"",
    "allow_login_shell=false",
    "history.persistence=\"none\"",
    "skills.bundled.enabled=false",
    "skills.include_instructions=false",
    "default_permissions=\"orchard\"",
    ORCHARD_DIRECTLY,
];

/// Most models call every tool from a script, and Codex cuts what the script prints, whatever the
/// limit of the tool is. So they get Orchard's tools beside that. Another name than this one has no
/// effect, and Codex does not say so. `tests/long_answers.rs` does.
const ORCHARD_DIRECTLY: &str =
    "features.code_mode={direct_only_tool_namespaces=[\"mcp__orchard\"]}";

/// Said to every agent there. <https://github.com/openai/codex/issues/41175> is open, and 0.180.0
/// still does this. After an update of Codex, run the test
/// `the_usual_programs_run_in_the_sandbox_of_codex` by hand on Linux. It fails once this can go.
const ON_LINUX: &str = "\n\nIn the sandbox of your commands, Node's spawnSync, execSync and \
    execFileSync report EPERM even if the program they started ran to its end. Look at `status` in \
    the result or the thrown error before you run it again: 0 means that it worked, another number \
    is a real failure, and null means that it never started or was killed. Orchard's checks run \
    outside of that sandbox and do not have this problem.";

impl Codex {
    pub fn installed(path: &str) -> Self {
        let program = installed("codex", path);
        let by_use = None;
        Self { program, by_use }
    }

    /// Asks its app server one thing. Its help calls that experimental. With 0.179.0 it started no
    /// thread for any of these questions. `Err` holds what it said instead of an answer.
    fn ask(
        &self,
        stop: &AtomicBool,
        method: &str,
        params: Value,
    ) -> std::io::Result<Talked<std::result::Result<Value, String>>> {
        let mut args = vec!["app-server", "--listen", "stdio://"];
        // It has no switch that leaves out the owner's own setup, so turn off what a run does too.
        args.extend(QUIET.iter().flat_map(|setting| ["--config", setting]));
        args.extend(OFF.iter().flat_map(|feature| ["--disable", feature]));
        let command = probe::question(&self.program, &args, OWN, &[]);
        let said = asks(command, stop, &Value::Null, [(method, params)])?;
        Ok(match said {
            Talked::Said(said) => Talked::Said(said.map(|[one]| one)),
            Talked::TooSlow => Talked::TooSlow,
            Talked::Stopped => Talked::Stopped,
        })
    }

    /// What Codex says about its setup when it is started just as this run would be: the settings with their
    /// sources, its features, and whether another device controls it. `None` also if this version does not
    /// know one of Orchard's own settings, because then it ends at once.
    fn look(&self, args: &[String], env: &[(String, String)], folder: &Path) -> Option<[Value; 3]> {
        let args: Vec<&str> = args.iter().map(|arg| &**arg).collect();
        let mut command = probe::question(&self.program, &args, &[], &[]);
        command.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
        // It answers the last one only to whoever says that they know its experiments.
        let can = json!({ "experimentalApi": true });
        let all = [
            (talk::ASKS_SETTINGS, talk::which_settings(&text(folder))),
            ("experimentalFeature/list", json!({ "limit": 1000 })),
            ("remoteControl/status/read", Value::Null),
        ];
        match asks(command, &AtomicBool::new(false), &can, all) {
            Ok(Talked::Said(said)) => said.ok(),
            _ => None,
        }
    }

    /// Whether this Codex ends if it does not know a setting that Orchard gives this run. Only its own word
    /// for it counts, and not that it was too slow or failed in another way.
    fn refuses_what_it_does_not_know(&self, args: &[String], env: &[(String, String)]) -> bool {
        let unknown = format!("permissions.orchard.{NO_NAME}=1");
        let mut args: Vec<&str> = args.iter().map(|arg| &**arg).collect();
        args.extend(["--config", &unknown]);
        let mut command = probe::question(&self.program, &args, &[], &[]);
        command.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
        let said = probe::answer_alone(command, left::LIMIT, &AtomicBool::new(false));
        said.is_ok_and(|said| {
            said.is_some_and(|said| {
                said.code.is_some_and(|code| code != 0) && said.err.contains(NO_NAME)
            })
        })
    }

    /// The conversations that Orchard began in this folder, by the name of their client. It calls what an
    /// app server began "vscode", whoever asked for it.
    fn began_in(&self, folder: &str) -> Result<Vec<String>> {
        let mut ours = Vec::new();
        // The owner sees what an app server began among their own, and can put it into the archive. That is
        // asked last, or one that moves there meanwhile is missed.
        for archived in [false, true] {
            let about = json!({ "cwd": folder, "modelProviders": [], "archived": archived, "limit": 1000,
                "sourceKinds": ["exec", "vscode", "appServer"] });
            let Some(said) = self.answer("thread/list", about) else {
                return refused("Codex did not say which conversations it keeps");
            };
            // One that is on the next page would stay for good, and nobody would know.
            if !said["nextCursor"].is_null() {
                return refused("Codex did not name all conversations of the folder");
            }
            for one in said["data"].as_array().into_iter().flatten() {
                if at(one, "/cwd") != folder {
                    continue;
                }
                match (at(one, "/source"), at(one, "/originator")) {
                    (_, talk::NAME) => {}
                    // Nothing says whose this is. The owner put it there, so it is theirs to keep.
                    ("exec", _) if archived => {
                        // It can have gone there since the first look.
                        ours.retain(|id| id != at(one, "/id"));
                        continue;
                    }
                    ("exec", _) => {}
                    (_, "") => {
                        return refused("Codex did not say who began a conversation there");
                    }
                    // The owner can have opened the folder with a Codex of their own.
                    _ => continue,
                }
                let id = at(one, "/id");
                // A copy that the owner made to go on with it themselves has the name of the first client
                // too. The list says nothing of that.
                let about = json!({ "threadId": id, "includeTurns": false });
                let read = self.answer("thread/read", about).unwrap_or_default();
                match read["thread"].get("forkedFromId") {
                    Some(Value::Null) => ours.push(id.to_owned()),
                    Some(Value::String(_)) => {}
                    _ => return refused("Codex did not say whether a conversation is a copy"),
                }
            }
        }
        Ok(ours)
    }

    /// Like [`Self::ask`], for whoever only needs the answer.
    fn answer(&self, method: &str, params: Value) -> Option<Value> {
        match self.ask(&AtomicBool::new(false), method, params) {
            Ok(Talked::Said(answer)) => answer.ok(),
            _ => None,
        }
    }

    /// It starts from nothing readable.
    fn permissions(assignment: &Assignment, program: &Path) -> String {
        let mut rules = vec![
            (":root".to_owned(), "deny"),
            (":minimal".to_owned(), "read"),
            (":slash_tmp".to_owned(), "deny"),
        ];
        // Codex starts itself in the sandbox to read and change files.
        rules.extend(itself(program).iter().map(|p| (text(p), "read")));
        rules.push((text(&assignment.private), "deny"));
        if !assignment.only_orchard {
            rules.extend(assignment.readable.iter().map(|p| (text(p), "read")));
        }
        let rules: Vec<String> = rules
            .iter()
            .map(|(path, access)| format!("{}=\"{access}\"", quoted(path)))
            .collect();
        let base = match assignment.only_orchard {
            true => ":read-only",
            false => ":workspace",
        };
        format!(
            "permissions.orchard={{extends=\"{base}\",filesystem={{{}}},network={{enabled=false}}}}",
            rules.join(",")
        )
    }

    /// Commands get little of Codex's own environment, so they are told the rest here.
    fn variables(assignment: &Assignment) -> String {
        let set = for_commands(assignment).map(|(key, value)| format!("{key}={}", quoted(&value)));
        let set: Vec<String> = set.collect();
        format!(
            "shell_environment_policy={{inherit=\"core\",set={{{}}}}}",
            set.join(",")
        )
    }

    fn mcp(assignment: &Assignment) -> String {
        let list = |items: &[String]| {
            let items: Vec<String> = items.iter().map(|a| quoted(a)).collect();
            items.join(",")
        };
        // It counts four bytes as a token, so this is enough for characters of every size.
        let whole = assignment.mcp.tools.iter();
        let whole: Vec<String> = whole
            .map(|tool| format!("{}={{output_token_limit={LONGEST_ANSWER}}}", quoted(tool)))
            .collect();
        format!(
            "mcp_servers.orchard={{command={},args=[{}],enabled_tools=[{}],tools={{{}}},required=true,tool_timeout_sec={LONGEST_CALL},default_tools_approval_mode=\"approve\"}}",
            quoted(&text(&assignment.mcp.program)),
            list(&assignment.mcp.args),
            list(&assignment.mcp.tools),
            whole.join(","),
        )
    }

    /// The program by its real path, because the sandbox compares those, and the usual one is a link.
    fn starts_in(&self, assignment: &Assignment) -> Result<PathBuf> {
        instructions_stay_inside(&assignment.folder, steers::CODEX)?;
        match fs::canonicalize(&self.program) {
            Ok(program) => Ok(program),
            Err(_) => refused("Codex is not installed"),
        }
    }

    fn model<'a>(&'a self, assignment: &'a Assignment) -> Option<&'a String> {
        let first = self.by_use.as_ref().map(|by_use| &by_use.model);
        assignment.model.as_ref().or(first)
    }

    /// What closes the room of a run, however Codex is started.
    #[expect(clippy::type_complexity)]
    fn closed(
        &self,
        assignment: &Assignment,
        program: &Path,
    ) -> Result<(Vec<String>, Vec<(String, String)>)> {
        let effort = assignment.effort.as_ref();
        let effort = effort.map(|effort| format!("model_reasoning_effort={}", quoted(effort)));
        let settings = SETTINGS.iter().chain(QUIET).map(|s| (*s).to_owned());
        let own = [
            Self::variables(assignment),
            Self::permissions(assignment, program),
            Self::mcp(assignment),
        ];
        let mut env = environment(assignment, OWN);
        let mut provider = Vec::new();
        if let Some(by_use) = &self.by_use {
            provider.extend(through(by_use, assignment)?);
            // Without the owner's sign-in, so their plan never pays instead.
            let home = text(&match &assignment.conversation {
                None => assignment.run.folder("codex")?,
                Some(kept) => kept.open_home(&assignment.private)?,
            });
            env = environment(assignment, &[]);
            env.push(("CODEX_HOME".into(), home));
        }
        let mut args = Vec::new();
        for setting in settings.chain(own).chain(provider).chain(effort) {
            args.extend(["--config".into(), setting]);
        }
        let own = ITS_OWN_TOOLS.iter().filter(|_| assignment.only_orchard);
        for feature in OFF.iter().chain(own) {
            args.extend(["--disable".into(), (*feature).into()]);
        }
        Ok((args, env))
    }
}

/// Asks an app server all of this at once.
fn asks<const N: usize>(
    command: Command,
    stop: &AtomicBool,
    can: &Value,
    all: [(&str, Value); N],
) -> std::io::Result<Talked<std::result::Result<[Value; N], String>>> {
    let about = json!({ "name": talk::NAME, "title": null, "version": env!("CARGO_PKG_VERSION") });
    let hello = json!({ "id": 1, "method": "initialize",
        "params": { "clientInfo": about, "capabilities": can } });
    let mut says = format!("{}\n", json!({ "method": "initialized" }));
    for (id, (method, params)) in (2..).zip(all) {
        says += &format!(
            "{}\n",
            json!({ "id": id, "method": method, "params": params })
        );
    }
    let mut has_begun = false;
    let mut answers = [const { None }; N];
    probe::talk(command, format!("{hello}\n"), left::LIMIT, stop, |line| {
        let mut said: Value = serde_json::from_str(line).unwrap_or_default();
        // It only tells something.
        if said["id"].is_null() {
            return Next::Wait;
        }
        let id = said["id"].as_i64();
        let is_answer = said.get("result").is_some();
        if id == Some(1) && is_answer && !mem::replace(&mut has_begun, true) {
            return Next::Say(mem::take(&mut says));
        }
        let mine = id.and_then(|id| answers.get_mut(usize::try_from(id - 2).ok()?));
        match mine {
            Some(mine) if is_answer => *mine = Some(said["result"].take()),
            Some(_) if said["error"].is_object() => {
                return Next::Done(Err(at(&said, "/error/message").into()));
            }
            // It wants something, such as a sign-in.
            _ => return Next::Stop,
        }
        match answers.iter().all(Option::is_some) {
            true => Next::Done(Ok(answers
                .each_mut()
                .map(|one| one.take().unwrap_or_default()))),
            false => Next::Wait,
        }
    })
}

/// The task, and what every agent there has to know.
fn told(assignment: &Assignment) -> String {
    let mut task = assignment.task.clone();
    if cfg!(target_os = "linux") && !assignment.only_orchard {
        task.push_str(ON_LINUX);
    }
    task
}

/// How long Codex waits for a token. The Host gives up earlier.
const TOKEN_LIMIT: Duration = Duration::from_secs(110);

/// Codex runs the command for a token itself, without a shell and outside of the sandbox of its
/// commands: at first, after some minutes, and when the old one is refused.
fn through(by_use: &ByUse, assignment: &Assignment) -> Result<[String; 2]> {
    let Some(token) = &assignment.token else {
        return refused("Such an account needs a command for its token");
    };
    let args: Vec<_> = token.args.iter().map(|arg| quoted(arg)).collect();
    let auth = format!(
        ",auth={{command={},args=[{}],timeout_ms={}}}",
        quoted(&text(&token.program)),
        args.join(","),
        TOKEN_LIMIT.as_millis()
    );
    Ok([
        gateway::PROVIDER.into(),
        gateway::provider(&by_use.address, &by_use.headers, &auth),
    ])
}

/// What Codex needs to start itself again. From npm and pnpm, `codex` is a script that starts a
/// program from another package beside it. Only these packages are named, by their real paths.
fn itself(program: &Path) -> Vec<PathBuf> {
    let mut all = vec![program.to_owned()];
    let script = started_by(program).unwrap_or_else(|| program.to_owned());
    if !script.ends_with("@openai/codex/bin/codex.js") {
        return all;
    }
    let beside = script
        .ancestors()
        .nth(3)
        .and_then(|at| fs::read_dir(at).ok());
    let mut packages: Vec<_> = beside
        .into_iter()
        .flatten()
        .flatten()
        .filter(|package| {
            let name = package.file_name();
            name == "codex" || name.to_string_lossy().starts_with("codex-")
        })
        .filter_map(|package| fs::canonicalize(package.path()).ok())
        .collect();
    packages.sort();
    all.extend(packages);
    all
}

/// A JSON string is also a TOML string, apart from one character that `check` refuses in paths.
pub(super) fn quoted(text: &str) -> String {
    Value::from(text.replace('\u{7f}', "")).to_string()
}

impl Adapter for Codex {
    fn kind(&self) -> Kind {
        Kind::Codex
    }

    fn available(&self) -> Availability {
        let Some(version) = probe::version(&self.program) else {
            return Availability {
                version: None,
                why_not: Some(WhyNot::no_version(&self.program, "Codex")),
                who: None,
            };
        };
        if let Some(by_use) = &self.by_use {
            let goes = gateway::codex_to(&self.program, by_use);
            return Availability {
                version: Some(version),
                why_not: goes.why_not_there("Codex", &by_use.address),
                who: Some(by_use.id.clone()),
            };
        }
        let limit = Duration::from_secs(10);
        let status = probe::ask(&self.program, &["login", "status"], OWN, limit);
        let why_not = match status.map(|a| (a.success, a.out + &a.err)) {
            None => Some(WhyNot::slow("Codex")),
            Some((false, said)) if said.trim() == "Not logged in" => {
                Some(WhyNot::signed_out("Codex is signed out. Run codex login"))
            }
            Some((true, said)) if said.trim() == "Logged in using ChatGPT" => None,
            // An API key would bill someone other than the plan the owner was shown.
            Some((true, said))
                if said.trim() == "API key configured"
                    || said.trim().starts_with("Logged in using an API key")
                        && said.lines().count() == 1 =>
            {
                Some(WhyNot::definite("Codex is not signed in with ChatGPT"))
            }
            Some(_) => Some(WhyNot::passing("Codex did not say whether it is signed in")),
        };
        let why_not = gateway::of_codex(&self.program).why_not("Codex", why_not);
        Availability {
            version: Some(version),
            why_not,
            who: None,
        }
    }

    /// It has no other command for this, and calls this one a help for finding faults. If it goes one
    /// day, there is no list. Signed in, it first asks its maker for a newer one.
    fn models(&self) -> Option<Vec<Model>> {
        let command = probe::question(&self.program, &["debug", "models"], OWN, &[]);
        // Each model comes with all that is told to it, which was 1 MB with 0.180.0.
        let answer = probe::answer_to(command, "", 16 << 20, Duration::from_secs(10))?;
        models::of_codex(&answer.out)
    }

    fn goes_on(&self) -> bool {
        true
    }

    /// `login status` does not say it.
    fn person(&self) -> Person {
        if self.by_use.is_some() {
            return Person::NoMore;
        }
        let said = self.answer("account/read", json!({ "refreshToken": false }));
        let said = said.unwrap_or_default();
        // The same person can have a plan of their own and one of a team.
        let plan = &said["workspaceRouting"]["chatgptAccountId"];
        match (said["userId"].as_str(), plan.as_str()) {
            (Some(person), Some(plan)) => Person::Is(format!("{person} {plan}")),
            _ => Person::Unknown,
        }
    }

    /// Without a model Codex goes on with the one that is its first today, and does not say so.
    fn model_of(&self, conversation: &Conversation) -> Option<String> {
        if let Some(by_use) = &self.by_use {
            return Some(by_use.model.clone());
        }
        let id = conversation.id.as_deref().filter(|id| is_an_id(id))?;
        let about = json!({ "threadId": id, "includeTurns": false });
        let said = self.answer("thread/read", about)?;
        let model = said["thread"]["model"].as_str()?;
        is_a_model(model).then(|| model.to_owned())
    }

    fn forget(&self, conversation: &Conversation, folder: &Path) -> Result<()> {
        // Everything of it is in its own folder.
        if self.by_use.is_some() {
            return Ok(());
        }
        let ids = match &conversation.id {
            Some(id) => vec![id.clone()],
            // The run ended before anybody heard the ID. No other run ever began in its folder.
            None => self.began_in(&text(folder))?,
        };
        for id in ids {
            if !is_an_id(&id) {
                return refused("That is not the ID of a conversation");
            }
            let limit = Duration::from_secs(10);
            let done = probe::ask(&self.program, &["delete", "--force", &id], OWN, limit);
            if done.is_some_and(|done| done.success) {
                continue;
            }
            // It says the same about one that is gone and one that it could not remove.
            let about = json!({ "threadId": id, "includeTurns": false });
            let asked = self.ask(&AtomicBool::new(false), "thread/read", about);
            if !matches!(asked, Ok(Talked::Said(Err(why))) if why.contains("not loaded")) {
                return refused("Codex did not remove a conversation");
            }
        }
        Ok(())
    }

    fn what_is_left(&self, stop: &AtomicBool) -> std::result::Result<WhatIsLeft, WhyNot> {
        if self.by_use.is_some() {
            let why = "Orchard does not know the limits of an account that is paid by use";
            return Err(WhyNot::definite(why));
        }
        match self.ask(stop, "account/rateLimits/read", Value::Null) {
            Err(_) => Err(WhyNot::no_version(&self.program, "Codex")),
            Ok(Talked::TooSlow) => Err(WhyNot::slow("Codex")),
            Ok(Talked::Said(Ok(limits))) => {
                left::of_codex(&limits).ok_or_else(|| WhyNot::not_left("Codex"))
            }
            // It wants something, such as a sign-in, or it does not know the question.
            Ok(Talked::Said(Err(_)) | Talked::Stopped) => Err(WhyNot::not_left("Codex")),
        }
    }

    fn prepare(&self, assignment: &Assignment) -> Result<Launch> {
        let assignment = &check(assignment)?;
        let program = self.starts_in(assignment)?;
        let kept = assignment.conversation.as_ref();
        let earlier = kept.map(Conversation::earlier).transpose()?.flatten();
        let mut args: Vec<String> = ["exec", "--json"].map(Into::into).into();
        if kept.is_none() {
            args.push("--ephemeral".into());
        }
        let alone = ["--ignore-user-config", "--ignore-rules", "--strict-config"];
        args.extend(alone.map(Into::into));
        // `resume` refuses this one, and a conversation that began without them stays so. Turning off
        // `multi_agent` is not enough: newer models have them from another feature.
        if earlier.is_none() {
            args.push("--no-subagents".into());
        }
        let plain = ["--skip-git-repo-check", "--color", "never", "--cd"];
        args.extend(plain.map(Into::into));
        args.push(text(&assignment.folder));
        if let Some(model) = self.model(assignment) {
            args.extend(["--model".into(), model.clone()]);
        }
        let (rest, env) = self.closed(assignment, &program)?;
        args.extend(rest);
        if let Some(id) = earlier {
            args.extend(["resume".into(), id.into()]);
        }
        // Read the task from stdin, where other programs cannot see it.
        args.push("-".into());
        let task = told(assignment);
        Ok(Launch {
            program,
            args,
            env,
            folder: assignment.folder.clone(),
            stdin: Some(assignment.run.write("task", task.as_bytes())?),
            talks: false,
        })
    }

    fn why_deaf(&self) -> Option<&'static str> {
        None
    }

    fn talks(&self, assignment: &Assignment) -> Result<Talks> {
        let assignment = &check(assignment)?;
        let program = self.starts_in(assignment)?;
        let kept = assignment.conversation.as_ref();
        let earlier = kept.map(Conversation::earlier).transpose()?.flatten();
        let model = self.model(assignment);
        let names = Names {
            model: model.is_some(),
            effort: assignment.effort.is_some(),
        };
        let (rest, env) = self.closed(assignment, &program)?;
        let own_home = env.iter().find(|(name, _)| name == "CODEX_HOME");
        let own_home = own_home.map(|(_, home)| PathBuf::from(home));
        let home = own_home.or_else(Rules::home);
        let rules = Rules::of(home.clone(), &assignment.folder);
        if let Err(why) = rules.none() {
            return Ok(Talks::No(why));
        }
        if rules.has_the_owners() {
            let version = probe::version(&self.program).unwrap_or_default();
            if !talk::rules_stay_inside(&version) {
                let why = "Nobody tried yet whether your rules for commands stay inside the sandbox of this version of Codex";
                return Ok(Talks::No(why.into()));
            }
        }
        let mut args: Vec<String> = ["app-server", "--listen", "stdio://"]
            .map(Into::into)
            .into();
        args.extend(rest);
        let own = talk::ALWAYS.iter().map(|one| (*one).to_owned());
        let own = own.chain(talk::named(model));
        // Whatever provider the owner has set up, their plan is the one that was shown.
        let plan = self
            .by_use
            .is_none()
            .then(|| "model_provider=\"openai\"".to_owned());
        // Else Codex writes into the owner's settings that it trusts this folder, once a thread begins there.
        // Without trust the agent would not get the project's AGENTS.md. What such a project could
        // set is in `.codex`, and with that no thread begins, see `Rules`.
        let folder = quoted(&text(&assignment.folder));
        let own = own.chain([format!("projects={{{folder}={{trust_level=\"trusted\"}}}}")]);
        for setting in own.chain(plan) {
            args.extend(["--config".into(), setting]);
        }
        let no = |why: &str| Ok(Talks::No(why.into()));
        let look = |args: &[String]| self.look(args, &env, &assignment.folder);
        let silent = "This version of Codex did not answer what Orchard has to know before";
        // `exec` has a switch that refuses every setting it does not know, and this one would also refuse
        // the owner's. If it passes over such a name, nobody knows whether it has all of Orchard's.
        if !self.refuses_what_it_does_not_know(&args, &env) {
            return no("This version of Codex could pass over a setting of Orchard");
        }
        let Some([settings, features, mut remote]) = look(&args) else {
            return no(silent);
        };
        let Some(mut features) = Features::of(&features) else {
            return no("Codex did not say which features it has");
        };
        let leaves_out = match LeavesOut::of(&settings["layers"], names, &features) {
            Ok(leaves_out) => leaves_out,
            Err(why) => return Ok(Talks::No(why)),
        };
        if !leaves_out.settings.is_empty() {
            for setting in &leaves_out.settings {
                args.extend(["--config".into(), setting.clone()]);
            }
            // What counts is how all of it works together.
            let Some([_, now, still]) = look(&args) else {
                return no(silent);
            };
            let Some(now) = Features::of(&now) else {
                return no(silent);
            };
            (features, remote) = (now, still);
        }
        if !features.are_as_with_exec() {
            return no(
                "Your settings of Codex change a feature that Orchard cannot set back for a run",
            );
        }
        // Whoever controls it from there could also give orders outside of the sandbox.
        if at(&remote, "/status") != "disabled" {
            return no("Codex lets another device control it");
        }
        let reader = TalkReader::new(Begins {
            folder: text(&assignment.folder),
            task: told(assignment),
            model: model.cloned(),
            earlier: earlier.map(Into::into),
            is_kept: kept.is_some(),
            names,
            features,
            leaves_out,
            rules,
        });
        let launch = Launch {
            program,
            args,
            env,
            folder: assignment.folder.clone(),
            stdin: Some(assignment.run.pipe()?),
            talks: true,
        };
        Ok(Talks::Yes(launch, Box::new(reader)))
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(CodexReader::default())
    }

    fn inside(
        &self,
        assignment: &Assignment,
        program: &Path,
        args: &[String],
    ) -> Result<Option<Launch>> {
        let assignment = &check(assignment)?;
        let Ok(codex) = fs::canonicalize(&self.program) else {
            return refused("Codex is not installed");
        };
        let mut all: Vec<String> = ["sandbox", "--permission-profile", "orchard", "--config"]
            .map(Into::into)
            .into();
        all.extend([Self::permissions(assignment, &codex), "--".into()]);
        all.push(text(program));
        all.extend_from_slice(args);
        let mut env = environment(assignment, &[]);
        // This command cannot leave out the owner's settings, so it gets a home without any.
        let home = assignment.run.folder("codex-without-settings")?;
        env.push(("CODEX_HOME".into(), text(&home)));
        Ok(Some(Launch {
            program: codex,
            args: all,
            env,
            folder: assignment.folder.clone(),
            stdin: None,
            talks: false,
        }))
    }
}

#[derive(Default)]
struct CodexReader {
    usage: super::usage::Reports,
    ending: Option<Ending>,
    trouble: Trouble,
    model: Option<Answered>,
    /// What each helper was started for, by its ID.
    helpers: HashMap<String, String>,
    conversation: Option<String>,
    may_have_asked: bool,
}

impl Reader for CodexReader {
    fn usage(&self) -> crate::Usage {
        self.usage.usage()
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
        self.event(&event)
    }

    fn answered(&mut self) -> Option<Answered> {
        self.model.take()
    }

    fn conversation(&mut self) -> Option<String> {
        self.conversation.take()
    }

    fn did_nothing(&self) -> bool {
        !self.may_have_asked
    }

    fn limit(&self) -> Option<Ending> {
        self.trouble.limit()
    }

    fn end(&mut self, exit: Exit) -> Ending {
        self.trouble.end(self.ending.take(), exit)
    }
}

impl CodexReader {
    fn event(&mut self, event: &Value) -> Vec<LogLine> {
        // It prints an answer only once a piece of it is complete. So with the turn it can have begun.
        let is_error = at(event, "/item/type") == "error";
        let before = ["thread.started", "error", "turn.failed"].contains(&at(event, "/type"));
        self.may_have_asked |= !before && !is_error;
        match at(event, "/type") {
            "thread.started" => {
                let id = at(event, "/thread_id");
                self.conversation = is_an_id(id).then(|| id.into());
                Vec::new()
            }
            kind @ ("item.started" | "item.updated" | "item.completed") => {
                let item = &event["item"];
                if !is_error {
                    self.trouble.went_on();
                }
                let over = kind == "item.completed";
                if is_error
                    && over
                    && let Some(answered) = rerouted(at(item, "/message"))
                {
                    self.model = Some(answered);
                }
                match at(item, "/type") {
                    "collab_tool_call" => self.helpers(item, over),
                    _ => did(item, over),
                }
            }
            "turn.completed" => {
                self.usage.report(crate::Usage {
                    tokens: super::usage::tokens(&event["usage"], false),
                    cost_micros: None,
                });
                self.ending = Some(Ending::Finished);
                Vec::new()
            }
            "turn.failed" => {
                let mut said = at(event, "/error/message");
                let mut ending = Ending::said(said);
                // It goes on about files of this run.
                if said.contains("provider auth command") {
                    said = "Codex got no token";
                    ending = Ending::failed(Failure::SignedOut, said);
                }
                self.ending = Some(ending);
                vec![LogLine::new(LineKind::Problem, said)]
            }
            // Codex repeats the last one in `turn.failed`. Earlier ones are its own retries.
            "error" => {
                self.trouble.note(at(event, "/message").as_bytes());
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

/// Codex says nothing about the model as long as it is the one it asked for, and nothing if the
/// service does not name one.
fn rerouted(said: &str) -> Option<Answered> {
    let (asked, model) = said.strip_prefix("model rerouted: ")?.split_once(" -> ")?;
    // A reason can follow.
    Answered::new(asked, model.split(' ').next()?)
}

impl CodexReader {
    /// One call can be about several of them, and says how each one stands.
    fn helpers(&mut self, item: &Value, over: bool) -> Vec<LogLine> {
        let mut lines = Vec::new();
        if over {
            lines.push(LogLine::new(LineKind::Problem, "It used a subagent"));
        }
        for (id, how) in item["agents_states"].as_object().into_iter().flatten() {
            let asked = at(item, "/prompt");
            let is_new = !self.helpers.contains_key(id);
            let what = self
                .helpers
                .entry(id.clone())
                .or_insert_with(|| asked.into());
            let state = match at(how, "/status") {
                "pending_init" | "running" => StepState::Running,
                "completed" | "shutdown" => StepState::Done,
                _ => StepState::Failed,
            };
            let mut step = Step::new(Does::Helper, id, state);
            step.given = is_new.then(|| whole(&item["prompt"])).flatten();
            step.got = whole(&how["message"]);
            let title = what.lines().next().filter(|line| !line.trim().is_empty());
            lines.push(step.line(title.unwrap_or("Helper")));
        }
        lines
    }
}

/// An item comes when it begins and once more when it is over, each time with all that is known.
fn did(item: &Value, over: bool) -> Vec<LogLine> {
    let step = |does| {
        let state = match (over, at(item, "/status")) {
            (false, _) => StepState::Running,
            (true, "failed" | "declined") => StepState::Failed,
            (true, _) => StepState::Done,
        };
        Step::new(does, at(item, "/id"), state)
    };
    vec![match at(item, "/type") {
        "agent_message" if over => LogLine::new(LineKind::Said, at(item, "/text")),
        "reasoning" if over => Step {
            got: whole(&item["text"]),
            ..step(Does::Thought)
        }
        .line(at(item, "/text")),
        "error" if over => LogLine::new(LineKind::Problem, at(item, "/message")),
        "command_execution" => {
            let code = item["exit_code"].as_i64();
            Step {
                code: code.and_then(|code| code.try_into().ok()),
                got: whole(&item["aggregated_output"]),
                ..step(Does::Command)
            }
            .line(at(item, "/command"))
        }
        "file_change" => {
            let changes = item["changes"].as_array().into_iter().flatten();
            let edits = changes.map(|change| Edit {
                path: at(change, "/path").into(),
                ..Edit::default()
            });
            let step = Step {
                edits: edits.collect(),
                given: whole(&item["changes"]),
                ..step(Does::Edit)
            };
            let first = step.edits.first().map(|edit| edit.path.clone());
            step.line(first.unwrap_or_default())
        }
        "mcp_tool_call" => {
            let error = whole(&item["error"]["message"]);
            let answer = &item["result"];
            let step = Step {
                given: whole(&item["arguments"]),
                got: error.or_else(|| match &answer["structured_content"] {
                    Value::Null => answer_in(&answer["content"]),
                    structured => whole(structured),
                }),
                ..step(Does::Call)
            };
            called(step, at(item, "/server"), at(item, "/tool"))
        }
        "web_search" => step(Does::Search).line(format!("Web search: {}", at(item, "/query"))),
        "todo_list" => {
            let all = item["items"].as_array().into_iter().flatten();
            let plan = all.map(|one| Todo {
                text: at(one, "/text").into(),
                state: (one["completed"] == true).then_some(StepState::Done),
            });
            Step {
                plan: plan.collect(),
                ..step(Does::Plan)
            }
            .line("Plan")
        }
        // Around what a script of the model does. Each of those comes by itself.
        "tool_call" if at(item, "/tool") == "exec" => return Vec::new(),
        "agent_message" | "reasoning" | "error" => return Vec::new(),
        // A later version can have others.
        kind => Step {
            given: whole(item),
            ..step(Does::Other)
        }
        .line(kind),
    }]
}
