// Guards room, leaves: what each tool of an agent is forbidden, and no token shows
// Runs with: accounts
// In Orchard: yes
//! Command lines and output of each tool. No tool is started here.

#[path = "common/written_program.rs"]
mod written_program;

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

use orchard_runner::{
    Adapter, Answered, Antigravity, Assignment, ByUse, Claude, Codex, Ending, Error, Exit, Failure,
    Kind, Launch, LeftOf, LineKind, LogLine, McpCommand, Name, Reset, RunFolder, StandIn, Stream,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use written_program::write_program;

const TOKEN: &str = "a-secret-token";
const DONE: Exit = Exit {
    code: Some(0),
    signal: None,
};

/// The scratch folders of a test, so that no short way to one stays after it.
struct Ways(Vec<PathBuf>);

impl Drop for Ways {
    fn drop(&mut self) {
        for scratch in &self.0 {
            let _ = orchard_runner::remove_short_way(scratch);
        }
    }
}

thread_local!(static WAYS: RefCell<Ways> = const { RefCell::new(Ways(Vec::new())) });

fn assignment(dir: &TempDir) -> Assignment {
    let root = dir.path().canonicalize().unwrap();
    let make = |name: &str| {
        let path = root.join(name);
        fs::create_dir_all(&path).unwrap();
        path
    };
    let private = make("private");
    let run = RunFolder::open(&private, &Name::new("run-1").unwrap()).unwrap();
    let token = run.write_token(TOKEN).unwrap();
    fs::write(root.join("orchard"), "").unwrap();
    WAYS.with_borrow_mut(|ways| ways.0.push(root.join("scratch")));
    Assignment {
        folder: make("work"),
        scratch: make("scratch"),
        private,
        run,
        generation: 2,
        readable: vec![make("tools")],
        files: Vec::new(),
        task: "Do the whole task".into(),
        mcp: McpCommand {
            program: root.join("orchard"),
            args: ["mcp", "--token-file", token.to_str().unwrap()]
                .map(Into::into)
                .into(),
            tools: ["get_brief", "finish_phase"].map(Into::into).into(),
        },
        only_orchard: false,
        conversation: None,
        token: None,
        model: Some("some-model".into()),
        effort: Some("low".into()),
        path: "/usr/bin:/bin".into(),
        env: vec![("OPENSSL_CONF".into(), "/dev/null".into())],
    }
}

/// Answers like an Antigravity without any setup of the owner's.
fn antigravity() -> Antigravity {
    antigravity_of("no-setup", "No MCP servers configured.", "[]", None)
}

fn antigravity_of(name: &str, servers: &str, plugins: &str, settings: Option<&str>) -> Antigravity {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let home = dir.join(format!("{name}-{}", std::process::id()));
    let config = home.join(".gemini/antigravity-cli");
    fs::create_dir_all(&config).unwrap();
    if let Some(text) = settings {
        fs::write(config.join("settings.json"), text).unwrap();
    }
    let program = home.join("agy");
    // Tests run at the same time, and a program that is being written cannot start.
    if !program.exists() {
        let text = format!(
            "#!/bin/sh\necho \"$*\" >> \"${{0%/*}}/asked\"\ncase \"$*\" in\n\
             --version) echo 1.6.4 ;;\n'mcp list') echo '{servers}' ;;\n\
             'plugin list --json') echo '{plugins}' ;;\n*) exit 1 ;;\nesac\n"
        );
        write_program(&program, &text);
    }
    Antigravity { program, home }
}

/// Any program will do, but it has to be there.
fn claude() -> Claude {
    Claude {
        program: "/usr/bin/true".into(),
        by_use: None,
    }
}

fn tools() -> [Box<dyn Adapter>; 4] {
    let program = || PathBuf::from("/tool");
    [
        Box::new(Codex {
            program: "/usr/bin/true".into(),
            by_use: None,
        }),
        Box::new(claude()),
        Box::new(antigravity()),
        Box::new(StandIn {
            model: None,
            program: program(),
            args: Vec::new(),
            script: "/script".into(),
        }),
    ]
}

/// The arguments with this test's folders replaced, one line each.
fn shown(dir: &TempDir, adapter: &dyn Adapter) -> String {
    let launch = adapter.prepare(&assignment(dir)).unwrap();
    let root = dir.path().canonicalize().unwrap();
    launch.args.join("\n").replace(root.to_str().unwrap(), "/R")
}

#[cfg_attr(on_a_mac_too, doc = "Tools get the words of another sandbox")]
#[test]
fn the_codex_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let codex = Codex {
        program: "/usr/bin/true".into(),
        by_use: None,
    };
    assert_eq!(
        shown(&dir, &codex),
        include_str!("samples/codex-arguments.txt").trim_end()
    );
}

/// The script of npm and pnpm starts a program from the package beside it. npm links to the script,
/// pnpm writes another one that names it, and keeps each package in a place of its own.
#[cfg_attr(on_a_mac_too, doc = "Links, and folders with two names")]
#[test]
fn codex_from_npm_or_pnpm_can_start_itself_in_its_sandbox() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let beside = root.join("node_modules/@openai");
    let script = beside.join("codex/bin/codex.js");
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::write(&script, "").unwrap();
    fs::create_dir_all(root.join("store/program")).unwrap();
    symlink(
        root.join("store/program"),
        beside.join("codex-this-computer"),
    )
    .unwrap();
    fs::create_dir_all(beside.join("another")).unwrap();
    let (npm, pnpm) = (root.join("npm-codex"), root.join("pnpm-codex"));
    symlink(&script, &npm).unwrap();
    let text = format!("#!/bin/sh\n# cmd-shim-target={}\n", script.display());
    fs::write(&pnpm, text).unwrap();
    for program in [npm, pnpm] {
        let said = shown(
            &dir,
            &Codex {
                program,
                by_use: None,
            },
        );
        for open in ["node_modules/@openai/codex", "store/program"] {
            assert!(said.contains(&format!(r#""/R/{open}"="read""#)), "{said}");
        }
        for closed in [
            "node_modules",
            "node_modules/@openai",
            "node_modules/@openai/another",
        ] {
            assert!(!said.contains(&format!(r#""/R/{closed}"="#)), "{said}");
        }
    }
}

#[cfg_attr(on_a_mac_too, doc = "Tools get the words of another sandbox")]
#[test]
fn the_claude_command_line_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let claude = claude();
    let expected = include_str!("samples/claude-arguments.txt").trim_end();
    assert_eq!(shown(&dir, &claude), expected);
    let run = dir.path().join("private/run-1");
    let read = |name: &str| -> Value {
        serde_json::from_slice(&fs::read(run.join(name)).unwrap()).unwrap()
    };
    assert_eq!(
        read("claude-mcp.json")["mcpServers"]
            .as_object()
            .unwrap()
            .len(),
        1
    );
    let settings = read("claude-settings.json");
    assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);
    assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
    assert_eq!(settings["sandbox"]["network"]["strictAllowlist"], true);
    assert_eq!(settings["disableAllHooks"], true);
    let private = dir.path().canonicalize().unwrap().join("private");
    // The home folder is closed to commands as a whole, apart from what the run needs.
    let files = &settings["sandbox"]["filesystem"];
    let closed = files["denyRead"].to_string();
    let home = std::env::home_dir().unwrap();
    for path in [home.to_str().unwrap(), private.to_str().unwrap()] {
        assert!(closed.contains(&format!("{path:?}")), "{path} in {closed}");
    }
    #[cfg(not(target_os = "linux"))]
    for path in [
        "/Users",
        "/Volumes",
        "/opt/homebrew/etc",
        "/opt/homebrew/var",
        "/usr/local/etc",
        "/usr/local/var",
    ] {
        assert!(closed.contains(&format!("{path:?}")), "{path} in {closed}");
    }
    let root = dir.path().canonicalize().unwrap();
    let own: Vec<_> = ["work", "scratch", "tools"].map(|n| root.join(n)).into();
    let mut open = files["allowRead"].as_array().unwrap().clone();
    // On a Mac the short way to the scratch folder comes behind it.
    if !cfg!(target_os = "linux") {
        let short = open.remove(2);
        assert_eq!(fs::canonicalize(short.as_str().unwrap()).unwrap(), own[1]);
    }
    assert_eq!(json!(open[..3]), json!(own));
    // The programs and settings of the system. On a Mac they were never closed.
    assert_eq!(open.len() > 3, cfg!(target_os = "linux"));
    // Each tool by name, so one that Orchard did not offer is not allowed either.
    let allowed = settings["permissions"]["allow"].to_string();
    assert!(allowed.contains(r#""mcp__orchard__get_brief","mcp__orchard__finish_phase""#));
    assert!(!allowed.contains(r#""mcp__orchard""#) && !allowed.contains("mcp__orchard__*"));
    // The second rule counts only for a command outside of the sandbox, and nobody is there to answer.
    assert!(allowed.contains(r#""Bash""#));
    assert_eq!(settings["permissions"]["ask"], json!(["Bash"]));
    // Nothing is loaded by the tool itself, which works outside the sandbox: neither the owner's
    // own instructions nor a link that a worker makes while it runs.
    let launch = claude.prepare(&assignment(&dir)).unwrap();
    let off = ("CLAUDE_CODE_DISABLE_CLAUDE_MDS".to_owned(), "1".to_owned());
    assert!(launch.env.contains(&off));
    let rule = format!("Read(/{}/**)", private.display());
    assert_eq!(settings["permissions"]["deny"][0], rule);
}

/// Every name that is not there gets an empty file while a command runs, so there are only as many
/// as the disk needs. Git in the worker's folder passes over them.
#[cfg_attr(on_a_mac_too, doc = "One name in two spellings")]
#[test]
fn claude_code_gets_no_more_forbidden_names_than_the_disk_needs() {
    let dir = tempfile::tempdir().unwrap();
    let assignment = assignment(&dir);
    let work = &assignment.folder;
    let root = dir.path().canonicalize().unwrap();
    let forbidden = || {
        claude().prepare(&assignment).unwrap();
        let settings = fs::read(root.join("private/run-1/claude-settings.json")).unwrap();
        let settings: Value = serde_json::from_slice(&settings).unwrap();
        let rules = settings["sandbox"]["filesystem"]["denyWrite"].clone();
        let rules: Vec<PathBuf> = serde_json::from_value(rules).unwrap();
        let ours = rules.iter().filter_map(|path| path.strip_prefix(work).ok());
        let mut ours: Vec<_> = ours.map(|name| name.to_str().unwrap().to_owned()).collect();
        ours.sort();
        ours
    };
    // Without `.git` nobody can tell what the disk does.
    let all = forbidden();
    assert!(all.len() > 200 && all.contains(&".CLAUDE".into()));

    let init = Command::new("git").args(["init", "-q"]).arg(work).status();
    assert!(init.unwrap().success());
    let same = fs::metadata(work.join(".GIT")).is_ok();
    match same {
        true => assert_eq!(forbidden(), all),
        false => assert_eq!(forbidden(), [".claude", ".mcp.json"]),
    }
    if same || cfg!(not(target_os = "linux")) {
        return;
    }
    for name in [".claude", ".mcp.json", ".bashrc", ".idea"] {
        fs::write(work.join(name), "").unwrap();
    }
    fs::write(work.join("mine"), "").unwrap();
    let mut status = Command::new("git");
    status.arg("-C").arg(work).args(["status", "--short"]);
    let status = status.output().unwrap();
    assert_eq!(String::from_utf8(status.stdout).unwrap(), "?? mine\n");

    // Orchard writes the list anew, and through no link.
    let info = work.join(".git/info");
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    for name in ["exclude", "exclude.new"] {
        let theirs = outside.join(name);
        fs::write(&theirs, "theirs").unwrap();
        let _ = fs::remove_file(info.join(name));
        std::os::unix::fs::symlink(&theirs, info.join(name)).unwrap();
        forbidden();
        assert_eq!(fs::read_to_string(theirs).unwrap(), "theirs");
        let list = fs::symlink_metadata(info.join("exclude")).unwrap();
        assert!(list.is_file() && list.len() > 100);
    }
    fs::remove_dir_all(&info).unwrap();
    std::os::unix::fs::symlink(&outside, &info).unwrap();
    let refused = claude().prepare(&assignment).unwrap_err().to_string();
    assert!(refused.contains("is not a folder"), "{refused}");
    fs::remove_file(&info).unwrap();

    // A fresh copy has no such file of its own, so the disk takes both names for one.
    fs::write(work.join(".GIT"), "").unwrap();
    assert_eq!(forbidden(), all);
}

/// Its sandbox starts it again. Where that cannot work, every command would fail and say nothing.
#[cfg(target_os = "linux")]
#[test]
fn claude_code_that_cannot_start_itself_in_its_sandbox_is_refused() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let make = |name: &str, text: &str| {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    };
    let real = |name: &str| {
        let path = make(name, "");
        fs::copy("/usr/bin/true", &path).unwrap();
        path
    };
    let pnpm = |name: &str, target: &Path| {
        let text = format!("#!/bin/sh\n# cmd-shim-target={}\n", target.display());
        make(name, &text)
    };
    let prepare = |program: PathBuf| {
        Claude {
            program,
            by_use: None,
        }
        .prepare(&assignment(&dir))
    };

    let script = make("script", "#!/bin/sh\nexec claude \"$@\"\n");
    let mise = real("tools/mise");
    symlink(&mise, root.join("shim")).unwrap();
    let cases = [
        (root.join("nowhere"), "is not installed"),
        (real("a,b/claude"), "special characters"),
        (
            pnpm("pnpm-comma", &real("c,d/claude")),
            "special characters",
        ),
        (pnpm("pnpm-script", &script), "only starts Claude Code"),
        (script, "only starts Claude Code"),
        (root.join("shim"), "only starts Claude Code"),
        (make("empty", ""), "only starts Claude Code"),
    ];
    for (program, says) in cases {
        let shown = program.display().to_string();
        match prepare(program) {
            Err(Error::Refused(why)) => assert!(why.contains(says), "{shown}: {why}"),
            other => panic!("{shown}: {other:?}"),
        }
    }

    // A link, as from Anthropic and npm, and the script of pnpm. Their program is opened.
    let program = real("versions/1.2.3");
    symlink(&program, root.join("link")).unwrap();
    for start in [root.join("link"), pnpm("pnpm", &program)] {
        prepare(start).unwrap();
        let settings = fs::read(root.join("private/run-1/claude-settings.json")).unwrap();
        let settings: Value = serde_json::from_slice(&settings).unwrap();
        let open = &settings["sandbox"]["filesystem"]["allowRead"];
        let open = open.as_array().unwrap();
        assert!(open.contains(&Value::from(program.to_str().unwrap())));
    }
}

#[test]
fn the_antigravity_command_line_and_settings() {
    let dir = tempfile::tempdir().unwrap();
    let antigravity = antigravity();
    let expected = include_str!("samples/antigravity-arguments.txt").trim_end();
    assert_eq!(shown(&dir, &antigravity), expected);
    let root = dir.path().canonicalize().unwrap();
    let own = root.join("private/run-1/antigravity/.agents/mcp_config.json");
    let servers: Value = serde_json::from_slice(&fs::read(own).unwrap()).unwrap();
    assert_eq!(servers["mcpServers"].as_object().unwrap().len(), 1);
    assert_eq!(servers["mcpServers"]["orchard"]["timeoutSeconds"], 900);
    for tool in ["get_brief", "finish_phase"] {
        assert_eq!(
            servers["mcpServers"]["orchard"]["tools"][tool]["eager"],
            true
        );
    }
    let settings = fs::read(root.join("private/run-1/antigravity-settings.json")).unwrap();
    let settings: Value = serde_json::from_slice(&settings).unwrap();
    assert_eq!(settings["useG1Credits"], false);
    assert_eq!(settings["enableTerminalSandbox"], true);
    let deny = settings["permissions"]["deny"].to_string();
    // The disk takes .AGENTS for .agents, and nothing says that the tool's rules do.
    for path in [
        "work/.agents",
        "work/.AGENTS",
        "work/.Agent",
        "work/_agentS",
        "work/.agent\u{17f}",
        "work/.GEMINI",
    ] {
        let rule = format!("write_file({}/{path})", root.display());
        assert!(deny.contains(&rule), "{path}");
    }
    for action in ["read_file", "write_file"] {
        assert!(deny.contains(&format!("{action}({}/private)", root.display())));
    }
}

/// For whoever reads what strangers may have written. `long_answers.rs` asks the real Codex.
#[test]
fn who_gets_only_orchards_tools_has_no_shell_and_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let alone = Assignment {
        only_orchard: true,
        ..assignment(&dir)
    };
    let launch = claude().prepare(&alone).unwrap();
    assert!(!launch.args.iter().any(|arg| arg == "--add-dir"));
    let at = launch.args.iter().position(|arg| arg == "--tools").unwrap();
    assert_eq!(launch.args[at + 1], "");
    let settings = fs::read(dir.path().join("private/run-1/claude-settings.json")).unwrap();
    let settings: Value = serde_json::from_slice(&settings).unwrap();
    let allowed = &settings["permissions"]["allow"];
    let only = json!(["mcp__orchard__get_brief", "mcp__orchard__finish_phase"]);
    assert_eq!(*allowed, only);

    let [codex, _, antigravity, _] = tools();
    let args = codex.prepare(&alone).unwrap().args.join(" ");
    assert!(!args.contains(alone.readable[0].to_str().unwrap()));
    assert!(args.contains("network={enabled=false}"));
    for tool in ["shell_tool", "sleep_tool", "unified_exec", "view_image"] {
        assert!(args.contains(&format!("--disable {tool}")), "{args}");
    }
    assert!(args.contains(r#"permissions.orchard={extends=":read-only""#));

    let refused = antigravity.prepare(&alone).unwrap_err().to_string();
    assert!(refused.contains("its own tools"), "{refused}");
}

#[cfg_attr(on_a_mac_too, doc = "Tools get the words of another sandbox")]
#[test]
fn a_token_or_the_task_never_shows_in_arguments_or_environment() {
    let dir = tempfile::tempdir().unwrap();
    for tool in tools() {
        let launch = tool.prepare(&assignment(&dir)).unwrap();
        let visible = format!("{:?} {:?}", launch.args, launch.env);
        assert!(!visible.contains(TOKEN), "{:?}", tool.kind());
        assert!(!visible.contains("whole task"), "{:?}", tool.kind());
        let input = fs::read_to_string(launch.stdin.unwrap()).unwrap();
        assert!(input.contains("whole task"));
        let warned = tool.kind() == orchard_runner::Kind::Codex && cfg!(target_os = "linux");
        assert_eq!(input.contains("report EPERM"), warned, "{input}");
        // Keys would change who pays. Nothing outside this list may pass by accident.
        let allowed = [
            "HOME",
            "USER",
            "LOGNAME",
            "LANG",
            "PATH",
            "TMPDIR",
            "CODEX_HOME",
            "CLAUDE_CONFIG_DIR",
            "ENABLE_CLAUDEAI_MCP_SERVERS",
            "OPENSSL_CONF",
            "GIT_CONFIG_GLOBAL",
            "GIT_CONFIG_NOSYSTEM",
            "CLAUDE_CODE_TMPDIR",
        ];
        for (key, _) in launch.env {
            let quiet = key.starts_with("CLAUDE_CODE_DISABLE_");
            assert!(quiet || allowed.contains(&key.as_str()), "{key}");
        }
    }
}

#[test]
fn text_that_could_add_a_rule_or_a_flag_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let odd = root.join("odd\",\"x");
    fs::create_dir(&odd).unwrap();
    let link = root.join("link");
    std::os::unix::fs::symlink("/", &link).unwrap();
    let folder = root.join("folder");
    fs::create_dir(&folder).unwrap();
    for tool in tools() {
        let refuse = |change: &dyn Fn(&mut Assignment)| {
            let mut assignment = assignment(&dir);
            change(&mut assignment);
            let refused = matches!(tool.prepare(&assignment), Err(Error::Refused(_)));
            assert!(refused, "{:?}", tool.kind());
        };
        refuse(&|a| a.readable.push(odd.clone()));
        refuse(&|a| a.readable.push(link.clone()));
        refuse(&|a| a.files.push(odd.clone()));
        refuse(&|a| a.files.push(link.clone()));
        refuse(&|a| a.files.push(folder.clone()));
        refuse(&|a| a.folder = "relative".into());
        refuse(&|a| a.scratch = a.run.path().into());
        // A folder that is open to the worker cannot hold the private one either.
        refuse(&|a| a.folder = root.clone());
        refuse(&|a| a.readable.push(root.clone()));
        // Nor is a single file in there open.
        let mut inside = assignment(&dir);
        let file = inside.private.join("orchard.db");
        fs::write(&file, "private").unwrap();
        inside.files.push(file);
        let why = tool.prepare(&inside).unwrap_err().to_string();
        assert!(why.contains("must be apart"), "{:?}: {why}", tool.kind());
        refuse(&|a| a.readable.push(a.run.path().into()));
        refuse(&|a| a.model = Some("--dangerously-skip-permissions".into()));
        refuse(&|a| a.model = Some("x\" y".into()));
        refuse(&|a| a.mcp.tools.push("*".into()));
    }
}

/// Its flag for more folders takes nothing else. What its commands may read is another list.
#[test]
fn claude_code_gets_a_single_file_only_for_its_commands() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mise = root.join("mise");
    fs::write(&mise, "").unwrap();
    let mut assignment = assignment(&dir);
    assignment.files.push(mise.clone());
    let claude = claude();
    let args = claude.prepare(&assignment).unwrap().args;
    let added = |path: &Path| {
        let path = path.to_str().unwrap();
        args.windows(2).any(|two| two == ["--add-dir", path])
    };
    assert!(added(&assignment.readable[0]) && !added(&mise));
    let settings = fs::read(root.join("private/run-1/claude-settings.json")).unwrap();
    let settings: Value = serde_json::from_slice(&settings).unwrap();
    for list in ["allowRead", "denyWrite"] {
        let list = settings["sandbox"]["filesystem"][list].as_array().unwrap();
        assert!(list.contains(&mise.to_str().unwrap().into()), "{list:?}");
    }
}

/// The Host lists the tools once, and one of them can remove a file of its own until a worker
/// starts.
#[test]
fn a_file_of_a_tool_that_is_gone_is_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let gone = root.join("index.db-shm");
    // Whether it stands in what the tool is started with, or in a file that was written for it.
    let named = |launch: &Launch| {
        let grep = Command::new("/usr/bin/grep")
            .args(["-r", "-q", "index.db-shm"])
            .arg(root.join("private/run-1"))
            .status();
        let written = grep.unwrap().success();
        written || launch.args.iter().any(|arg| arg.contains("index.db-shm"))
    };
    for tool in tools() {
        let mut listed = assignment(&dir);
        fs::write(&gone, "").unwrap();
        listed.files.push(gone.clone());
        let launch = tool.prepare(&listed).unwrap();
        // The stand-in has no sandbox.
        assert_eq!(named(&launch), tool.kind() != Kind::StandIn);
        fs::remove_file(&gone).unwrap();
        let launch = tool.prepare(&listed).unwrap();
        assert!(!named(&launch), "{:?}", tool.kind());
        // A folder of a tool, or what a project names, must be there.
        let mut missing = assignment(&dir);
        missing.readable.push(gone.clone());
        let refused = tool.prepare(&missing);
        assert!(
            matches!(refused, Err(Error::Refused(_))),
            "{:?}",
            tool.kind()
        );
    }
}

#[test]
fn antigravity_refuses_a_project_that_could_run_code_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let tool = antigravity();
    let assignment = assignment(&dir);
    let make = |path: &str| {
        let path = assignment.folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "{}").unwrap();
    };
    make(".agents/skills/x/SKILL.md");
    make(".agents/rules/x.md");
    tool.prepare(&assignment).unwrap();
    for path in [
        ".agents/hooks.json",
        ".agents/mcp_config.json",
        "_agent/plugins/x/hooks.json",
        ".agents/plugins.json",
        ".gemini/config.json",
        ".agent",
    ] {
        make(path);
        let refused = tool.prepare(&assignment);
        assert!(matches!(refused, Err(Error::Refused(_))), "{path}");
        let top = path.split('/').next().unwrap();
        match path {
            ".agent" => fs::remove_file(assignment.folder.join(path)).unwrap(),
            _ if top == ".agents" => fs::remove_file(assignment.folder.join(path)).unwrap(),
            _ => fs::remove_dir_all(assignment.folder.join(top)).unwrap(),
        }
    }
    tool.prepare(&assignment).unwrap();
}

#[cfg_attr(on_a_mac_too, doc = "Links, and folders with two names")]
#[test]
fn a_link_out_of_the_project_is_refused_where_a_tool_reads_instructions() {
    let dir = tempfile::tempdir().unwrap();
    let assignment = assignment(&dir);
    let folder = &assignment.folder;
    let secret = dir.path().join("private/run-1/secret/token");
    for path in [".agents/skills/x", ".agents/rules", "deep/er", ".git"] {
        fs::create_dir_all(folder.join(path)).unwrap();
    }
    fs::write(folder.join("AGENTS.md"), "plain").unwrap();
    let claude = claude();
    let agy = antigravity();
    let refuses = |tool: &dyn Adapter| match tool.prepare(&assignment) {
        Ok(_) => false,
        Err(Error::Refused(why)) => why.contains("link"),
        Err(error) => panic!("{error}"),
    };
    let link = |to: &Path, path: &str| std::os::unix::fs::symlink(to, folder.join(path)).unwrap();
    let codex = Codex {
        program: "/usr/bin/true".into(),
        by_use: None,
    };
    let cases: [(&dyn Adapter, &[&str]); 3] = [
        (
            &codex,
            &[
                "AGENTS.override.md",
                "deep/agents.md",
                ".codex",
                ".agents/skills/y",
            ],
        ),
        (
            &claude,
            &[
                "CLAUDE.md",
                "claude.local.md",
                "deep/er/CLAUDE.md",
                "deep/AGENTS.md",
                ".claude",
            ],
        ),
        (
            &agy,
            &[
                "GEMINI.md",
                "deep/agents.md",
                ".agents/AGENTS.md",
                ".agents/rules/x.md",
                ".agents/skills/x/SKILL.md",
                ".agents/skills/y",
            ],
        ),
    ];
    for (tool, paths) in cases {
        assert!(!refuses(tool));
        for path in paths {
            link(&secret, path);
            assert!(refuses(tool), "{:?} {path}", tool.kind());
            fs::remove_file(folder.join(path)).unwrap();
        }
        // A folder in the project could hold the next link.
        fs::create_dir_all(folder.join("plain")).unwrap();
        for custom in [".claude", ".agents/skills"] {
            fs::create_dir_all(folder.join(custom)).unwrap();
            link(&folder.join("plain"), &format!("{custom}/more"));
        }
        assert!(
            refuses(tool),
            "{:?} follows a link to a folder",
            tool.kind()
        );
        fs::remove_dir_all(folder.join(".claude")).unwrap();
        fs::remove_file(folder.join(".agents/skills/more")).unwrap();
        // One file for several tools is common, and stays in the project.
        link(Path::new("AGENTS.md"), "CLAUDE.md");
        assert!(!refuses(tool), "{:?}", tool.kind());
        fs::remove_file(folder.join("CLAUDE.md")).unwrap();
        link(Path::new(".git/config"), "CLAUDE.md");
        fs::write(folder.join(".git/config"), "").unwrap();
        assert_eq!(refuses(tool), tool.kind() == orchard_runner::Kind::Claude);
        fs::remove_file(folder.join("CLAUDE.md")).unwrap();
    }
}

#[test]
fn antigravity_looks_at_the_owners_setup_again_before_a_start() {
    let dir = tempfile::tempdir().unwrap();
    let assignment = assignment(&dir);
    let none = "No MCP servers configured.";
    let allows = r#"{"permissions":{"allow":["command(*)"]}}"#;
    let cases = [
        ("servers", "mail  stdio", "[]", None),
        ("plugins", none, r#"[{"name":"x"}]"#, None),
        ("allows", none, "[]", Some(allows)),
        ("unreadable", none, "[]", Some("{ // a comment")),
        (
            "odd",
            none,
            "[]",
            Some(r#"{"permissions":{"allow":"command(*)"}}"#),
        ),
        ("odder", none, "[]", Some(r#"{"permissions":"all"}"#)),
        ("proxy", none, "[]", Some(r#"{"sandboxProxy":{"port":1}}"#)),
        ("payer", none, "[]", Some(r#"{"modelProvider":"gemini"}"#)),
        ("cloud", none, "[]", Some(r#"{"gcp":{"project":"x"}}"#)),
    ];
    for (name, servers, plugins, settings) in cases {
        let tool = antigravity_of(name, servers, plugins, settings);
        assert!(
            matches!(tool.prepare(&assignment), Err(Error::Refused(_))),
            "{name}"
        );
    }
    let harmless = r#"{"colorScheme":"dark","modelProvider":"",
        "permissions":{"allow":[],"deny":["command(rm)"]}}"#;
    antigravity_of("harmless", none, "[]", Some(harmless))
        .prepare(&assignment)
        .unwrap();
    let hooked = antigravity_of("hooked", none, "[]", None);
    fs::create_dir_all(hooked.home.join(".gemini/config")).unwrap();
    fs::write(hooked.home.join(".gemini/config/hooks.json"), "{}").unwrap();
    assert!(hooked.prepare(&assignment).is_err());
}

/// It starts a disabled one as well, also when it is only asked for its models.
#[test]
fn antigravity_is_not_ready_beside_any_server_of_the_owner() {
    let dir = tempfile::tempdir().unwrap();
    let assignment = assignment(&dir);
    let none = "No MCP servers configured.";
    let why_not = |tool: &Antigravity| tool.available().why_not.unwrap();
    let asked = |tool: &Antigravity| fs::read_to_string(tool.home.join("asked")).unwrap();
    let file = |tool: &Antigravity, text: &str| {
        fs::create_dir_all(tool.home.join(".gemini/config")).unwrap();
        fs::write(tool.home.join(".gemini/config/mcp_config.json"), text).unwrap();
    };
    // As agy 1.6.2 prints it.
    let head = "NAME       TYPE   STATUS    COMMAND/URL";
    let off =
        "one        stdio  disabled  /usr/bin/true\nweb        http   disabled  https://a.b/c";
    let tool = antigravity_of("disabled", &format!("{head}\n{off}"), "[]", None);
    let why = why_not(&tool);
    assert!(!why.passing);
    for part in [
        "of its own: one, web.",
        "a disabled one as well",
        "`agy mcp remove one`, `agy mcp remove web`",
        "your own",
    ] {
        assert!(why.text.contains(part), "{part}: {}", why.text);
    }
    assert_eq!(asked(&tool), "--version\nmcp list\n");
    let mixed = "two three  stdio  enabled   /usr/bin/true disabled";
    let tool = antigravity_of("mixed", &format!("{head}\n{off}\n{mixed}"), "[]", None);
    let why = why_not(&tool).text;
    assert!(why.contains("of its own: one, two three, web."), "{why}");
    let command = "`agy mcp remove` and the name two three";
    assert!(why.contains(command), "{why}");

    // Its own file counts too, also if it cannot be understood.
    let tool = antigravity_of("own-file", none, "[]", None);
    for text in ["", "{}", r#"{"mcpServers":{}}"#] {
        file(&tool, text);
        assert_eq!(why_not(&tool).text, "Antigravity could not list its models");
        tool.prepare(&assignment).unwrap();
    }
    assert!(asked(&tool).contains("\nmodels\n"));
    // Added after the last look, and found right before a start.
    file(
        &tool,
        r#"{"mcpServers":{"late":{"command":"x","disabled":true}}}"#,
    );
    let refused = tool.prepare(&assignment).unwrap_err().to_string();
    assert!(refused.contains("`agy mcp remove late`"), "{refused}");
    fs::remove_file(tool.home.join("asked")).unwrap();
    for text in ["{ // a comment", "[]", r#"{"mcpServers":[]}"#] {
        file(&tool, text);
        let why = why_not(&tool);
        assert!(why.text.contains("cannot read ~/.gemini/config"), "{text}");
        assert!(!why.passing);
        assert!(tool.prepare(&assignment).is_err());
    }
    assert!(!asked(&tool).contains("models"));

    let refused = |name: &str, list: &str| {
        let tool = antigravity_of(name, list, "[]", None);
        tool.prepare(&assignment).unwrap_err().to_string()
    };
    let understood = |list: &str| format!("{head}\n{off}\n{list}");
    for (name, list) in [
        ("nothing", String::new()),
        ("only-head", head.into()),
        ("other-head", format!("NAME TYPE COMMAND\n{off}")),
        ("no-head", off.into()),
        (
            "other-state",
            understood("new        stdio  paused    /usr/bin/true"),
        ),
        ("cut-off", understood("new        stdio  disab")),
        (
            "moved",
            understood("a longer name  stdio  disabled  /usr/bin/true"),
        ),
        (
            "no-name",
            understood("           stdio  disabled  /usr/bin/true"),
        ),
        (
            "none-and-more",
            format!("No MCP servers configured.\n{off}"),
        ),
    ] {
        let why = refused(name, &list);
        assert!(why.contains("does not understand"), "{name}: {why}");
    }
}

#[test]
fn any_denied_action_is_a_failure() {
    let mut reader = antigravity().reader();
    let result = br#"{"event":"result","result":{"status":"SUCCESS",
        "response":"I will check that file.","denied_actions":[{"action":"read_file"}]}}"#;
    reader.line(
        Stream::Out,
        &result.map(|b| if b == b'\n' { b' ' } else { b }),
    );
    assert_eq!(failure(reader.end(DONE)), Failure::PermissionDenied);
}

#[test]
fn a_finish_only_counts_if_the_tool_ended_well() {
    let finishes = [
        r#"{"type":"turn.completed"}"#,
        r#"{"type":"result","subtype":"success","is_error":false,"result":"Done"}"#,
        r#"{"event":"result","result":{"status":"SUCCESS","response":"done"}}"#,
        r#"{"kind":"finished","text":""}"#,
    ];
    for (tool, line) in tools().iter().zip(finishes) {
        for (code, signal) in [
            (Some(1), None),
            (Some(137), None),
            (None, Some(9)),
            (None, None),
        ] {
            let mut reader = tool.reader();
            reader.line(Stream::Out, line.as_bytes());
            let ending = reader.end(Exit { code, signal });
            assert_eq!(
                failure(ending),
                Failure::Unknown,
                "{:?} {code:?}",
                tool.kind()
            );
        }
        let mut reader = tool.reader();
        reader.line(Stream::Out, line.as_bytes());
        assert_eq!(reader.end(DONE), Ending::Finished, "{:?}", tool.kind());
    }
}

#[test]
fn the_reason_survives_what_a_tool_says_after_it() {
    for tool in &tools()[..3] {
        let mut reader = tool.reader();
        for line in ["Not logged in", "", "   ", "Shutting down"] {
            reader.line(Stream::Err, line.as_bytes());
        }
        let ending = reader.end(Exit {
            code: Some(1),
            signal: None,
        });
        assert_eq!(failure(ending), Failure::SignedOut, "{:?}", tool.kind());
    }
}

#[test]
fn an_error_claude_code_recovered_from_is_forgotten() {
    let mut reader = Claude::installed("").reader();
    for line in [
        r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":5}}"#,
        r#"{"type":"assistant","error":"rate_limit","message":{"content":[]}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Going on"}]}}"#,
        r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in"}"#,
    ] {
        reader.line(Stream::Out, line.as_bytes());
    }
    assert_eq!(failure(reader.end(DONE)), Failure::SignedOut);
    // A later short pause must not get the reset time of the old limit.
    for line in [
        r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":5}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Going on"}]}}"#,
        r#"{"type":"assistant","error":"rate_limit","message":{"content":[]}}"#,
        r#"{"type":"result","subtype":"success","is_error":true,"result":"Slow down"}"#,
    ] {
        reader.line(Stream::Out, line.as_bytes());
    }
    assert_eq!(failure(reader.end(DONE)), Failure::Connection);
}

/// Orchard can stop a run right after the tool named its limit, and before it said how it ended.
#[test]
fn a_limit_is_known_before_the_tool_says_how_it_ended() {
    let sample = |name: &str| {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/");
        fs::read_to_string(folder.to_owned() + name).unwrap()
    };
    let limit = |tool: &dyn Adapter, lines: &[&str]| {
        let mut reader = tool.reader();
        for line in lines {
            reader.line(Stream::Out, line.as_bytes());
        }
        reader.limit().map(failure)
    };
    let claude = Claude::installed("");
    let all = sample("claude-usage-limit.documentation.jsonl");
    let all: Vec<_> = all.lines().collect();
    let resets = Some(Reset::At(1_798_000_000));
    let reached = Some(Failure::UsageLimit { resets });
    assert_eq!(limit(&claude, &all[..2]), reached);
    // The event alone can be about a request that is then paid in another way.
    assert_eq!(limit(&claude, &all[..1]), None);
    let goes_on =
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Going on"}]}}"#;
    assert_eq!(limit(&claude, &[all[0], all[1], goes_on]), None);
    let pause = r#"{"type":"assistant","error":"rate_limit","message":{"content":[{"type":"text","text":"Slow down"}]}}"#;
    assert_eq!(limit(&claude, &[pause]), None, "a short pause");
    // Without a reset time its words can still say so.
    let by_its_words = limit(&claude, &all[1..2]);
    assert!(matches!(by_its_words, Some(Failure::UsageLimit { .. })));

    let codex = Codex::installed("");
    let all = sample("codex-usage-limit.capture.jsonl");
    let until_error = |line: &&str| !line.contains("turn.failed");
    let before: Vec<_> = all.lines().take_while(until_error).collect();
    let resets = Some(Reset::Said("at 11:08 PM".into()));
    let reached = Some(Failure::UsageLimit { resets });
    assert_eq!(limit(&codex, &before), reached);
    let goes_on = r#"{"type":"item.started","item":{"id":"i9","type":"command_execution","command":"ls","status":"in_progress"}}"#;
    assert_eq!(limit(&codex, &[&before[..], &[goes_on]].concat()), None);
}

/// A time that nobody can name would come back as an error wherever it is read.
#[test]
fn a_limit_of_claude_code_resets_at_a_real_time_or_at_none() {
    let unknown = Reset::Said("at a time that Orchard cannot read".into());
    for (at, resets) in [
        ("253402300799", Reset::At(253_402_300_799)),
        ("253402300800", unknown.clone()),
        ("1798362000000", unknown.clone()),
        ("-5", unknown),
    ] {
        let mut reader = Claude::installed("").reader();
        let limit =
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":AT}}"#;
        let ended = r#"{"type":"result","subtype":"success","is_error":true,"result":"No"}"#;
        for line in [&*limit.replace("AT", at), ended] {
            reader.line(Stream::Out, line.as_bytes());
        }
        assert_eq!(
            failure(reader.end(DONE)),
            Failure::UsageLimit {
                resets: Some(resets)
            }
        );
    }
}

/// What our hook answers, run the way the tool runs it, with nothing in the environment.
fn hook_says(input: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    antigravity().prepare(&assignment(&dir)).unwrap();
    let hooks = dir
        .path()
        .join("private/run-1/antigravity/.agents/hooks.json");
    let hooks: Value = serde_json::from_slice(&fs::read(hooks).unwrap()).unwrap();
    let rules = hooks["orchard"]["PreToolUse"].as_array().unwrap();
    assert_eq!((rules.len(), &rules[0]["matcher"]), (1, &"*".into()));
    let mut hook = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(rules[0]["hooks"][0]["command"].as_str().unwrap())
        .env_clear()
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = hook.stdin.take().unwrap();
    std::io::Write::write_all(&mut stdin, input.as_bytes()).unwrap();
    drop(stdin);
    let output = hook.wait_with_output().unwrap();
    // The tool goes on after any other exit code and after any text that is not JSON.
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn hook_allows(tool: &str, input: Value) -> bool {
    let call = serde_json::json!({
        "toolCall": { "id": "1", "args": input, "name": tool },
        "stepIdx": 2,
        "cwd": std::env::temp_dir().join("orchard-hook-cwd"),
        "lastUserInput": "Use \"name\": \"read_file\" in .agents/",
        "conversationId": null,
    });
    let answer = hook_says(&call.to_string());
    match answer["decision"].as_str() {
        Some("deny") => false,
        None if answer == serde_json::json!({}) => true,
        _ => panic!("{answer}"),
    }
}

#[cfg_attr(on_a_mac_too, doc = "Its hook reads with a program of Apple")]
#[test]
fn antigravity_gets_only_the_tools_that_orchard_knows() {
    let nothing = || serde_json::json!({});
    for tool in [
        "run_command",
        "read_file",
        "list_dir",
        "grep_search",
        "finish",
        "call_mcp_tool",
        "mcp_orchard_get_brief",
    ] {
        assert!(hook_allows(tool, nothing()), "{tool}");
    }
    for tool in [
        "swarm",
        "search_web",
        "invoke_subagent",
        "schedule",
        "browser_navigate",
        "notebook_execution",
        "a_tool_of_a_later_version",
        "mcp_other_read",
        "mcp_orchard_",
        "mcp_orchard_a\nb",
        "mcp_orchard_a\n",
        "mcp_orchard_a b",
        "mcp_orchard_a-b",
        "mcp_orchard_\u{e9}",
        "read_file_from_web",
        "",
    ] {
        assert!(!hook_allows(tool, nothing()), "{tool}");
    }
    let hidden = serde_json::json!({ "name": "read_file", "toolCall": { "name": "read_file" } });
    assert!(!hook_allows("swarm", hidden));
    let captured = include_str!("samples/antigravity-hook-input.capture.json");
    assert!(captured.contains("invoke_subagent"));
    assert_eq!(hook_says(captured)["decision"], "deny");
    let read = captured.replace("invoke_subagent", "read_file");
    assert_eq!(hook_says(&read), serde_json::json!({}));
    // It has to say no when it cannot tell, because the tool takes a failure for a yes.
    for input in [
        "",
        "{",
        "null",
        "{\"toolCall\":{}}",
        "{\"toolCall\":{\"name\":null}}",
    ] {
        assert_eq!(hook_says(input)["decision"], "deny", "{input}");
    }
}

#[cfg_attr(on_a_mac_too, doc = "Its hook reads with a program of Apple")]
#[test]
fn antigravity_writes_nothing_that_it_takes_setup_from_at_any_depth() {
    let write = |tool: &str, key: &str, path: &str| {
        let content = "x\u{0}\"\\\n";
        hook_allows(tool, serde_json::json!({ "Content": content, key: path }))
    };
    let long = serde_json::json!({ "Content": "x\n".repeat(500_000), "Path": "/work/x" });
    assert!(hook_allows("write_file", long));
    for path in [
        "/work/src/main.rs",
        "/work/a b/$(touch x)'\".txt",
        "/work/docs/agents/x.md",
        "/work/src/_agent_tools.py",
        "/work/AGENTS.md",
        "new.txt",
    ] {
        assert!(write("write_file", "Path", path), "{path}");
        assert!(write("edit_file", "Path", path), "{path}");
    }
    for path in [
        "/work/.agents/hooks.json",
        "/work/a/b/.agents/hooks.json",
        "/work/a/.AGENT/x",
        "/work/a/_agents/x",
        "/work/a/_agent",
        "/work/a/.agent\u{17f}/x",
        "/work/a/.Gemini/x",
        ".agents/x",
    ] {
        assert!(!write("write_file", "Path", path), "{path}");
        assert!(!write("edit_file", "Path", path), "{path}");
        assert!(!write("replace_file_content", "TargetFile", path), "{path}");
    }
    assert!(!write("write_file", "Elsewhere", "/work/x"));

    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().canonicalize().unwrap();
    fs::create_dir_all(work.join("deep/.agents/rules")).unwrap();
    fs::create_dir(work.join("plain")).unwrap();
    fs::write(work.join("file"), "").unwrap();
    for (link, target) in [
        ("rules", "deep/.agents/rules"),
        ("later", ".agents"),
        ("hooks", "deep/.agents/hooks.json"),
        ("harmless", "plain"),
        ("line\n", "deep/.agents/rules"),
        ("end\n", "deep/.agents/hooks.json"),
    ] {
        std::os::unix::fs::symlink(target, work.join(link)).unwrap();
    }
    let at = |path: &str| write("write_file", "Path", work.join(path).to_str().unwrap());
    assert!(at("harmless/new/x") && at("file") && at("new/er/x") && at("a..b/..c"));
    assert!(!at(&("x/".repeat(600) + "x")));
    for path in [
        "rules/x",
        "rules/new/x",
        "later/x",
        "hooks",
        "hooks/",
        "hooks//",
        "hooks/.",
        "plain//x",
        "plain/",
        "plain/../rules/x",
        "missing/../rules/x",
        "harmless/../rules/x",
        "line\n/x",
        "end\n",
        "new.txt\n",
    ] {
        assert!(!at(path), "{path}");
        let call = serde_json::json!({ "cwd": work, "toolCall": {
            "name": "write_file", "args": { "Path": path } } });
        assert_eq!(hook_says(&call.to_string())["decision"], "deny", "{path}");
    }
}

#[test]
fn what_leaves_through_a_tool_is_logged_in_full() {
    let long = "a secret ".repeat(3_000);
    let step = |name: &str, input: Value, error: Option<&str>| {
        serde_json::json!({ "event": "step_update", "step_update": {
            "state": "DONE", "step_type": "tool", "tool_name": name,
            "tool_info": { "name": name, "parameters": input,
                "error": error.map(|m| serde_json::json!({ "message": m })) },
        }})
    };
    let helper = serde_json::json!({ "Subagents": [{ "Role": "x", "Prompt": long }] });
    let cases = [
        step("search_web", serde_json::json!({ "query": long }), None),
        step(
            "search_web",
            serde_json::json!({ "query": long }),
            Some("denied"),
        ),
        step("invoke_subagent", helper, None),
        step(
            "a_tool_of_a_later_version",
            serde_json::json!({ "What": long }),
            None,
        ),
    ];
    for case in cases {
        let mut reader = antigravity().reader();
        let lines = reader.line(Stream::Out, case.to_string().as_bytes());
        assert!(
            lines
                .iter()
                .all(|line| line.text.chars().count() <= 4_000 && line.always)
        );
        let all: String = lines.iter().map(|line| line.text.as_str()).collect();
        assert!(all.contains(&long), "{}", &all[..200]);
        assert!(lines.iter().all(|line| line.kind == LineKind::Problem));
    }
}

#[test]
fn a_folder_that_a_tool_takes_its_setup_from_is_found_at_any_depth() {
    let dir = tempfile::tempdir().unwrap();
    let assignment = assignment(&dir);
    for path in [
        "packages/x/.agents/hooks.json",
        "deep/er/.gemini/config.json",
        "a/_AGENT/plugins/x",
    ] {
        let path = assignment.folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // An empty folder of the first kind is harmless.
        if path.ends_with(".agents/hooks.json") {
            antigravity().prepare(&assignment).unwrap();
        }
        fs::write(&path, "{}").unwrap();
        let refused = antigravity().prepare(&assignment);
        assert!(
            matches!(refused, Err(Error::Refused(_))),
            "{}",
            path.display()
        );
        let top = path
            .strip_prefix(&assignment.folder)
            .unwrap()
            .components()
            .next()
            .unwrap();
        fs::remove_dir_all(assignment.folder.join(top)).unwrap();
    }
}

#[cfg_attr(on_a_mac_too, doc = "Tools get the words of another sandbox")]
#[test]
fn claude_code_may_not_change_or_read_what_steers_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut assignment = assignment(&dir);
    let root = dir.path().canonicalize().unwrap();
    let claude = claude();
    let launch = claude.prepare(&assignment).unwrap();
    let settings = fs::read(root.join("private/run-1/claude-settings.json")).unwrap();
    let written = String::from_utf8_lossy(&settings).into_owned();
    let closed = format!(r#""denyWrite":["{}/private","#, root.display());
    assert!(written.contains(&closed), "{written}");
    let settings: Value = serde_json::from_slice(&settings).unwrap();
    let has = |list: &Value, text: String| list.as_array().unwrap().contains(&Value::from(text));
    let work = root.join("work");
    for name in [
        ".claude",
        ".CLAUDE",
        ".Claude",
        ".mcp.json",
        ".MCP.JSON",
        ".mcp.j\u{17f}on",
    ] {
        let rule = format!("Edit(/{}/{name}/**)", work.display());
        let file = format!("Edit(/{}/{name})", work.display());
        assert!(has(&settings["permissions"]["deny"], rule), "{name}");
        assert!(has(&settings["permissions"]["deny"], file), "{name}");
        let write = format!("{}/{name}", work.display());
        assert!(
            has(&settings["sandbox"]["filesystem"]["denyWrite"], write),
            "{name}"
        );
    }
    #[cfg(not(target_os = "linux"))]
    for path in [
        "/private/tmp",
        "/private/var/tmp",
        "/private/var/folders",
        "/dev/tty*",
    ] {
        let closed = &settings["sandbox"]["filesystem"]["denyRead"];
        assert!(has(closed, path.into()), "{path}");
    }
    // Its sandbox would open these again for writing.
    let closed = &settings["sandbox"]["filesystem"]["denyWrite"];
    #[cfg(target_os = "linux")]
    assert!(has(closed, "/tmp/claude".into()));
    #[cfg(not(target_os = "linux"))]
    for path in [
        "/private/tmp/claude".to_owned(),
        format!("/private/tmp/claude-{}", rustix::process::getuid().as_raw()),
    ] {
        assert!(has(closed, path.clone()), "{path}");
    }
    let is_named = |(name, _): &&(String, String)| name == "CLAUDE_CODE_TMPDIR";
    let temporary = &launch.env.iter().find(is_named).unwrap().1;
    assert_eq!(
        fs::canonicalize(temporary).unwrap(),
        assignment.scratch,
        "also by a short way"
    );
    // Its commands may use that way and never lead it elsewhere.
    let files = &settings["sandbox"]["filesystem"];
    assert!(has(&files["allowRead"], temporary.clone()));
    let write = json!([assignment.scratch]);
    assert_eq!(files["allowWrite"], write);

    // A project that a Lead may read can hold the same links as a worker's own folder.
    let project = root.join("project");
    fs::create_dir_all(project.join("deep")).unwrap();
    assignment.readable.push(project.clone());
    claude.prepare(&assignment).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", project.join("deep/CLAUDE.md")).unwrap();
    assert!(matches!(
        claude.prepare(&assignment),
        Err(Error::Refused(_))
    ));
}

fn all_lines(tool: &dyn Adapter, sample: &str) -> (Vec<LogLine>, Ending) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/samples")
        .join(sample);
    let mut reader = tool.reader();
    let mut lines = Vec::new();
    for line in fs::read_to_string(path).unwrap().lines() {
        lines.extend(reader.line(Stream::Out, line.as_bytes()));
    }
    (lines, reader.end(DONE))
}

fn read(tool: &dyn Adapter, sample: &str) -> (Vec<(LineKind, String)>, Ending) {
    let (lines, ending) = all_lines(tool, sample);
    let lines = lines.into_iter().map(|line| (line.kind, line.text));
    (lines.collect(), ending)
}

/// Each line in one: its kind, what is done and how that stands, and its text.
fn told(tool: &dyn Adapter, sample: &str) -> Vec<String> {
    let (lines, ending) = all_lines(tool, sample);
    assert_eq!(ending, Ending::Finished);
    let line = |LogLine {
                    kind,
                    text,
                    step,
                    path,
                    ..
                }: LogLine| {
        let step = step.map_or(String::new(), |s| format!(" {:?} {:?}", s.does, s.state));
        let path = path.map_or(String::new(), |path| format!(" {path}"));
        format!("{kind:?}{step}: {text}{path}")
    };
    lines.into_iter().map(line).collect()
}

/// The last thing that was said of a step, with all that was said before.
fn whole_step(tool: &dyn Adapter, sample: &str, id: &str) -> Value {
    let mut all = serde_json::Map::new();
    for line in all_lines(tool, sample).0 {
        if let Some(step) = line.step.filter(|step| step.id == id) {
            let Value::Object(step) = serde_json::to_value(*step).unwrap() else {
                unreachable!()
            };
            all.extend(step);
        }
    }
    Value::Object(all)
}

fn failure(ending: Ending) -> Failure {
    match ending {
        Ending::Failed { failure, .. } => failure,
        other => panic!("{other:?}"),
    }
}

#[test]
fn codex_output() {
    let codex = Codex::installed("");
    assert_eq!(
        told(&codex, "codex.documentation.jsonl"),
        [
            "Ran Thought Done: **Looking around**",
            "Ran Command Running: bash -lc ls",
            "Ran Command Done: bash -lc ls",
            "Ran Command Failed: cat /outside",
            "Orchard Call Done: orchard get_brief",
            "Orchard Call Failed: orchard save_progress",
            "Edited Edit Done: docs/a.md",
            "Said: Repo contains docs, sdk, and examples directories.",
        ]
    );
    let of = |id: &str| whole_step(&codex, "codex.documentation.jsonl", id);
    assert_eq!(of("item_1")["got"], "docs\nsdk\n");
    assert_eq!(of("item_2")["code"], 1);
    assert_eq!(of("item_3")["got"], "The brief");
    assert_eq!(of("item_4")["got"], "This run has ended");
    assert_eq!(of("item_5")["edits"][1]["path"], "docs/b.md");

    let (lines, ending) = read(&codex, "codex-finished.capture.jsonl");
    assert_eq!(ending, Ending::Finished);
    let kinds: Vec<_> = lines.iter().map(|(kind, _)| *kind).collect();
    use LineKind::{Edited, Orchard, Ran, Said};
    assert_eq!(
        kinds,
        [Said, Orchard, Orchard, Ran, Ran, Edited, Edited, Said]
    );
    assert_eq!(lines[1].1, "orchard get_brief");
    assert_eq!(lines[5].1, "/orchard-probe/work/b.txt");

    let (_, ending) = read(&codex, "codex-usage-limit.capture.jsonl");
    let resets = Some(Reset::Said("at 11:08 PM".into()));
    assert_eq!(failure(ending), Failure::UsageLimit { resets });
}

#[test]
fn claude_output() {
    let claude = Claude::installed("");
    assert_eq!(
        told(&claude, "claude.documentation.jsonl"),
        [
            "Said: I will read the brief.",
            "Orchard Call Running: orchard get_brief",
            "Orchard Call Done: orchard get_brief",
            "Edited Edit Running: /work/a.txt",
            "Ran Command Running: cat /outside",
            "Ran Command Failed: cat /outside",
            "Problem: Claude Code is trying again after an error: overloaded",
            "Said: Done.",
        ]
    );
    let of = |id: &str| whole_step(&claude, "claude.documentation.jsonl", id);
    assert_eq!(of("t1")["got"], "The brief");
    assert_eq!(of("t2")["edits"][0]["now"], "a");
    assert_eq!(of("t3")["got"], "cat: /outside: Operation not permitted");

    let (_, ending) = read(&claude, "claude-usage-limit.documentation.jsonl");
    let resets = Some(Reset::At(1_798_000_000));
    assert_eq!(failure(ending), Failure::UsageLimit { resets });

    let mut reader = claude.reader();
    let init = br#"{"type":"system","subtype":"init","mcp_servers":[{"name":"mail","status":"connected"}]}"#;
    let lines = reader.line(Stream::Out, init);
    assert!(lines[0].text.contains("mail"));
    assert_eq!(lines.len(), 2);
}

/// Helpers, commands in the background, a plan and words that come while they are written.
#[test]
fn what_claude_code_does_beside_its_words() {
    let claude = Claude::installed("");
    const SAMPLE: &str = "claude-steps.documentation.jsonl";
    let lines = told(&claude, SAMPLE);
    let of = |id: &str| whole_step(&claude, SAMPLE, id);
    for line in [
        "Ran Plan Running: Plan",
        "Ran Helper Running: Look for other places that use the cache",
        "Ran Helper Done: Look for other places that use the cache",
        "Ran Search Done: cache(",
        "Ran Read Done: read /work/src/export.ts",
        "Ran Command Failed: npm test",
        "Ran Call Done: orchard list_tasks",
    ] {
        let line = line.replace("Ran Call Done: orchard", "Orchard Call Done: orchard");
        assert!(lines.contains(&line), "{line} is not in {lines:#?}");
    }
    // The answer that a command has begun is not its end.
    let load: Vec<_> = (lines.iter())
        .filter(|line| line.contains("npm run load"))
        .collect();
    let states = ["Running", "Running", "Done"];
    assert_eq!(
        load,
        states
            .map(|state| format!("Ran Command {state}: npm run load -- --watch"))
            .each_ref()
    );
    assert_eq!(of("t3")["background"], true);
    assert_eq!(of("t4")["within"], "t2");
    assert!(of("t2")["got"].as_str().unwrap().starts_with("Two places"));
    assert_eq!(of("t7")["code"], 1);
    assert_eq!(of("t9")["plan"][2]["state"], "running");
    assert_eq!(of("t1")["plan"][2].get("state"), None);

    let words: String = (all_lines(&claude, SAMPLE).0.iter())
        .skip_while(|line| !line.text.starts_with("The export reads"))
        .take_while(|line| line.kind == LineKind::Said)
        .enumerate()
        .inspect(|(i, line)| assert_eq!(line.goes_on, *i > 0))
        .map(|(_, line)| line.text.clone())
        .collect();
    assert!(words.starts_with("The export reads every row **twice**:\n\n| Page"));
    assert!(words.ends_with("I change that now."));
    assert_eq!(words.matches("Calendar").count(), 1);
}

#[test]
fn what_codex_does_beside_its_words() {
    let codex = Codex::installed("");
    const SAMPLE: &str = "codex-steps.documentation.jsonl";
    let lines = told(&codex, SAMPLE);
    let helper =
        |state: &str| format!("Ran Helper {state}: Look for every place that uses the cache.");
    assert!(lines.contains(&helper("Running")) && lines.contains(&helper("Done")));
    assert!(lines.iter().any(|line| line.starts_with("Ran Search Done")));
    let of = |id: &str| whole_step(&codex, SAMPLE, id);
    assert_eq!(of("h1")["got"], "Only `src/list.ts` uses it.");
    assert_eq!(of("item_0")["plan"][1]["state"], "done");
    assert_eq!(of("item_2")["got"], "12 passed\n");
    let states = ["item_2", "item_6"].map(|id| of(id)["state"].clone());
    assert_eq!(states, ["done", "failed"]);
}

/// What each line of the tool says about the model, as the page is told.
fn models(tool: &dyn Adapter, lines: &[Value]) -> Vec<(String, Option<String>)> {
    let mut reader = tool.reader();
    let mut found = Vec::new();
    for line in lines {
        reader.line(Stream::Out, line.to_string().as_bytes());
        found.extend(reader.answered());
    }
    found
        .into_iter()
        .map(|Answered { model, instead_of }| (model, instead_of))
        .collect()
}

#[test]
fn claude_names_the_model_of_each_answer() {
    let claude = Claude::installed("");
    let start = |model: &str| json!({ "type": "system", "subtype": "init", "model": model });
    let answer = |model: &str| json!({ "type": "assistant", "message": { "model": model } });
    let said = |asked: &str, answers: &[&str]| {
        let answers = answers.iter().map(|model| answer(model));
        let lines: Vec<_> = [start(asked)].into_iter().chain(answers).collect();
        models(&claude, &lines)
    };
    let one = |model: &str| (model.to_owned(), None);
    // Once, however many answers there are. It writes a word about an error itself.
    let opus = "claude-opus-5-6";
    assert_eq!(said(opus, &[opus, "<synthetic>", opus]), [one(opus)]);
    assert_eq!(said(opus, &["<synthetic>"]), []);
    // The same one, by a longer name.
    assert_eq!(said("claude-opus-5-6[1m]", &[opus]), [one(opus)]);
    let dated = "claude-opus-5-6-20261101";
    assert_eq!(said(opus, &[dated]), [one(dated)]);
    let other = |model: &str| (model.to_owned(), Some(opus.to_owned()));
    let small = "claude-haiku-5-5";
    assert_eq!(said(opus, &[small]), [other(small)]);
    // Once the right one answered, another one works beside it. Also if it has a longer name.
    assert_eq!(said(opus, &[opus, small]), [one(opus), one(small)]);
    let long = "claude-opus-5-6[1m]";
    assert_eq!(
        said(long, &[opus, small, opus]),
        [opus, small, opus].map(one)
    );
    assert_eq!(said(opus, &[dated, small]), [dated, small].map(one));
    let near = "claude-opus-5-6-fast";
    assert_eq!(said(opus, &[near]), [other(near)]);
    // A helper is no model of the run, also if it answers first.
    let mut helped = answer(small);
    helped["parent_tool_use_id"] = "t1".into();
    let lines = [start(opus), helped.clone(), answer(opus), helped];
    assert_eq!(models(&claude, &lines), [one(opus)]);
    // No name at all, and none that a page could show.
    let long = "x".repeat(201);
    assert_eq!(said(opus, &["", "two words", &long]), []);
    assert_eq!(said("", &[small]), [one(small)]);
}

#[test]
fn codex_names_a_model_only_if_it_is_another_one() {
    let codex = Codex::installed("");
    let line = |kind: &str, field: &str, text: &str| json!({ "type": "item.completed", "item": { "type": kind, field: text } });
    let other = |said: &str| models(&codex, &[line("error", "message", said)]);
    let small = [("gpt-small".to_owned(), Some("gpt-large".to_owned()))];
    assert_eq!(other("model rerouted: gpt-large -> gpt-small"), small);
    assert_eq!(
        other("model rerouted: gpt-large -> gpt-small (busy)"),
        small
    );
    assert_eq!(other("Another warning"), []);
    // An agent can say the same words.
    let said = line(
        "agent_message",
        "text",
        "model rerouted: gpt-large -> gpt-small",
    );
    assert_eq!(models(&codex, &[said]), []);
}

#[test]
fn a_stand_in_names_the_model_that_it_plays() {
    let plays = |model: Option<&str>| StandIn {
        model: model.map(Into::into),
        program: "/orchard".into(),
        args: Vec::new(),
        script: "/script".into(),
    };
    let lines = [json!({}), json!({})];
    let opus = "claude-opus-5-6";
    assert_eq!(models(&plays(Some(opus)), &lines), [(opus.into(), None)]);
    assert_eq!(models(&plays(None), &lines), []);
    let last = orchard_runner::Conversation {
        id: Some("previous".into()),
        goes_on: true,
        home: "/conversation".into(),
    };
    let mut reader = plays(Some(opus)).reader();
    reader.line(Stream::Out, b"{}");
    assert_eq!(reader.asks_for().as_deref(), Some(opus));
    assert_eq!(reader.asks_for(), None);
    assert_eq!(plays(Some(opus)).model_of(&last), None);
    assert_eq!(plays(None).model_of(&last).as_deref(), Some("stand-in"));
}

#[test]
fn antigravity_output() {
    let tool = antigravity();
    let (lines, ending) = read(&tool, "antigravity.documentation.jsonl");
    assert_eq!(ending, Ending::Finished);
    assert_eq!(
        lines,
        [
            (LineKind::Said, "apple\n".into()),
            (LineKind::Ran, "echo hello_headless_demo".into())
        ]
    );

    let (lines, ending) = read(&tool, "antigravity-finished.capture.jsonl");
    assert_eq!(ending, Ending::Finished);
    assert_eq!(lines[0], (LineKind::Ran, "sh checks.sh".into()));
    assert_eq!(
        lines[2],
        (LineKind::Edited, "/orchard-probe/work/b.txt".into())
    );

    // The tool calls this a success, although it stopped at the first denied action.
    let (lines, ending) = read(&tool, "antigravity-denied.capture.jsonl");
    assert_eq!(failure(ending), Failure::PermissionDenied);
    assert_eq!(lines[0], (LineKind::Orchard, "orchard get_brief".into()));
    let denied = whole_step(&tool, "antigravity-denied.capture.jsonl", "7");
    assert_eq!(
        (&denied["does"], &denied["state"]),
        (&"read".into(), &"failed".into())
    );
    let why = denied["got"].as_str().unwrap();
    assert!(why.contains("user denied permission"), "{why}");

    // A hook of ours refused the search. The run goes on, and the query is in the log.
    let (lines, ending) = read(&tool, "antigravity-refused-tools.capture.jsonl");
    assert_eq!(ending, Ending::Finished);
    let refused = lines
        .iter()
        .find(|(_, text)| text.contains("search_web"))
        .unwrap();
    assert!(refused.0 == LineKind::Problem && refused.1.contains("pomelo season"));
    // It reports a helper agent as a kind of step of its own.
    let helper = lines.iter().find(|(_, text)| text.contains("helper"));
    let helper = helper.expect("The helper agent is not in the log");
    assert!(helper.0 == LineKind::Problem && helper.1.contains("say hello"));
    assert!(!lines.iter().any(|(_, text)| text.contains("ran a helper")));
    let mut reader = tool.reader();
    let step = |kind: &str, name: &str| {
        let info = serde_json::json!({ "step_type": kind, "tool_name": name, "state": "DONE" });
        serde_json::json!({ "event": "step_update", "step_update": info }).to_string()
    };
    for (kind, name) in [
        ("subagent", "invoke_subagent"),
        ("later_kind", "later_tool"),
    ] {
        let lines = reader.line(Stream::Out, step(kind, name).as_bytes());
        assert!(lines.iter().any(|line| line.always), "{kind}");
    }

    let (_, ending) = read(&tool, "antigravity-interrupted.capture.jsonl");
    assert_eq!(failure(ending), Failure::Unknown);
}

/// Every tool gives an error in words somewhere. Each gets the same sorting, and never says more than
/// "it looks like".
#[test]
fn failures_are_sorted_by_their_text() {
    let limit = |resets: Option<&str>| Failure::UsageLimit {
        resets: resets.map(|when| Reset::Said(when.into())),
    };
    let cases = [
        // "refused" is no refusal.
        ("Connection refused", Failure::Connection),
        ("Connection refused (os error 61)", Failure::Connection),
        (
            "Unable to connect to API (ECONNREFUSED)",
            Failure::Connection,
        ),
        ("Connection reset by peer", Failure::Connection),
        (
            "getaddrinfo ENOTFOUND api.example.test",
            Failure::Connection,
        ),
        (
            "error sending request for url (https://api.example.test/v1/responses)",
            Failure::Connection,
        ),
        ("stream disconnected before completion", Failure::Connection),
        ("API Error: 500 Internal server error", Failure::Connection),
        (
            "unexpected status 503 Service Unavailable",
            Failure::Connection,
        ),
        (
            "exceeded retry limit, last status: 429 Too Many Requests",
            Failure::Connection,
        ),
        (
            "Selected model is at capacity. Please try again.",
            Failure::Connection,
        ),
        ("Not logged in · Please run /login", Failure::SignedOut),
        ("unexpected status 401 Unauthorized", Failure::SignedOut),
        (
            "Your access token could not be refreshed. Please log out and sign in again.",
            Failure::SignedOut,
        ),
        (
            "The tool command was auto-denied",
            Failure::PermissionDenied,
        ),
        ("Your request was flagged", Failure::Refusal),
        (
            "This content was flagged for possible biological risk.",
            Failure::Refusal,
        ),
        (
            "This model's safeguards flagged this message.",
            Failure::Refusal,
        ),
        ("This appears to violate our Usage Policy", Failure::Refusal),
        (
            "You've hit your session limit · resets 3:45pm",
            limit(Some("3:45pm")),
        ),
        ("You've hit your limit", limit(None)),
        ("You've hit your Opus limit", limit(None)),
        ("You've hit your monthly spend limit", limit(None)),
        ("Usage limit reached (429 Too Many Requests)", limit(None)),
        ("individual quota reached", limit(None)),
        (
            "Quota exceeded. Check your plan and billing details.",
            limit(None),
        ),
        // These only sound like something above.
        ("Something new", Failure::Unknown),
        ("No space left on device (os error 28)", Failure::Unknown),
        ("Disk quota exceeded (os error 122)", Failure::Unknown),
        ("Permission denied", Failure::Unknown),
        ("Permission denied (os error 13)", Failure::Unknown),
        ("[Errno 13] Permission denied: '/work/a'", Failure::Unknown),
        ("/home/somebody/notes: Permission denied", Failure::Unknown),
        (
            "git@example.test: Permission denied (publickey).",
            Failure::Unknown,
        ),
        ("EACCES: permission denied, open 'a.txt'", Failure::Unknown),
        (
            "Resource temporarily unavailable (os error 35)",
            Failure::Unknown,
        ),
        ("The command timed out", Failure::Unknown),
        ("Could not read the design index", Failure::Unknown),
        ("407 Proxy Authentication Required", Failure::Unknown),
        ("MCP server notes: 401 Unauthorized", Failure::Unknown),
        ("MCP server notes: connection closed", Failure::Unknown),
        (
            "dial tcp 127.0.0.1:4100: connect: connection refused",
            Failure::Unknown,
        ),
        ("Your account was flagged", Failure::Unknown),
        (
            "error: 3 lines were flagged by the linter",
            Failure::Unknown,
        ),
        ("You hit your context window limit", Failure::Unknown),
        // An MCP server or a plugin has a sign-in and a connection of its own.
        (
            "OAuth refresh token was rejected: 401 Unauthorized",
            Failure::Unknown,
        ),
        (
            "Failed to refresh token for notes: please sign in again",
            Failure::Unknown,
        ),
        (
            "Failed to refresh token for notes: connection refused",
            Failure::Unknown,
        ),
        ("Failed to load plugins: 401 Unauthorized", Failure::Unknown),
        // Two reasons fit, so nobody knows. A lost connection is one of them.
        ("Unauthorized: usage limit reached", Failure::Unknown),
        (
            "Not logged in: error sending request for url (https://auth.example.test/oauth/token)",
            Failure::Unknown,
        ),
        ("Usage limit reached: connection refused", Failure::Unknown),
        (
            "Usage limit reached: dial tcp 127.0.0.1:4100: connection refused",
            Failure::Unknown,
        ),
        // Only the connection is the reason here. What it was for says nothing.
        (
            "Failed to refresh token: error sending request for url \
             (https://auth.example.test/oauth/token)",
            Failure::Connection,
        ),
        (
            "Failed to refresh token: Connection refused (os error 61)",
            Failure::Connection,
        ),
        (
            "failed to fetch usage limit: connection refused",
            Failure::Connection,
        ),
    ];
    type Fail = fn(&str) -> (Stream, String);
    let ways: [(&dyn Adapter, Fail); 6] = [
        (&Codex::installed(""), |said| {
            let event = serde_json::json!({ "type": "turn.failed", "error": { "message": said } });
            (Stream::Out, event.to_string())
        }),
        (&Codex::installed(""), |said| {
            let event = serde_json::json!({ "type": "error", "message": said });
            (Stream::Out, event.to_string())
        }),
        (&Claude::installed(""), |said| {
            let event = serde_json::json!({
                "type": "result", "subtype": "success", "is_error": true, "result": said,
            });
            (Stream::Out, event.to_string())
        }),
        (&Claude::installed(""), |said| (Stream::Err, said.into())),
        (&antigravity(), |said| {
            let result = serde_json::json!({ "status": "ERROR", "error": said });
            let event = serde_json::json!({ "event": "result", "result": result });
            (Stream::Out, event.to_string())
        }),
        (&antigravity(), |said| (Stream::Err, said.into())),
    ];
    for (tool, way) in ways {
        for (said, expected) in &cases {
            let mut reader = tool.reader();
            let (stream, line) = way(said);
            reader.line(stream, line.as_bytes());
            let ending = reader.end(DONE);
            let Ending::Failed {
                failure,
                sure,
                detail,
            } = ending
            else {
                panic!("{ending:?}");
            };
            let which = format!("{:?}: {said}", tool.kind());
            assert_eq!(&failure, expected, "{which}");
            assert!(!sure, "{which}");
            assert!(detail.contains(said), "{which}: {detail}");
        }
    }
}

#[test]
fn a_code_of_the_tool_counts_more_than_its_words() {
    let failed = |tool: &dyn Adapter, lines: &[Value]| {
        let mut reader = tool.reader();
        for line in lines {
            reader.line(Stream::Out, line.to_string().as_bytes());
        }
        match reader.end(DONE) {
            Ending::Failed { failure, sure, .. } => (failure, sure),
            other => panic!("{other:?}"),
        }
    };
    let claude = Claude::installed("");
    let limit = Failure::UsageLimit { resets: None };
    for (code, said, expected) in [
        (
            "authentication_failed",
            "Connection refused",
            (Failure::SignedOut, true),
        ),
        (
            "billing_error",
            "Credit balance is too low",
            (limit.clone(), true),
        ),
        ("overloaded", "Not logged in", (Failure::Connection, true)),
        ("server_error", "Oh no", (Failure::Connection, true)),
        // Whether that is a pause or a limit, only its words say.
        ("rate_limit", "Slow down", (Failure::Connection, false)),
        ("rate_limit", "You've hit your weekly limit", (limit, false)),
        // Signing in again would not help.
        (
            "oauth_org_not_allowed",
            "Please run /login",
            (Failure::Unknown, true),
        ),
        (
            "account_on_hold",
            "Please sign in",
            (Failure::Unknown, true),
        ),
        (
            "a_new_one",
            "Connection refused",
            (Failure::Connection, false),
        ),
    ] {
        let lines = [
            serde_json::json!({ "type": "assistant", "error": code, "message": { "content": [] } }),
            serde_json::json!({
                "type": "result", "subtype": "success", "is_error": true, "result": said,
            }),
        ];
        assert_eq!(failed(&claude, &lines), expected, "{code}");
    }
    // It can also mean that this account may not do it, and the tool says so itself.
    for said in [
        "Please run /login · API Error: 403 Forbidden",
        "Please run /login. If your sign-in is current, ask your admin about your access.",
    ] {
        let lines = [
            serde_json::json!({
                "type": "assistant", "error": "authentication_failed", "message": { "content": [] },
            }),
            serde_json::json!({
                "type": "result", "subtype": "success", "is_error": true, "result": said,
            }),
        ];
        assert_eq!(
            failed(&claude, &lines),
            (Failure::SignedOut, false),
            "{said}"
        );
    }
    let refusal = serde_json::json!({
        "type": "result", "subtype": "success", "is_error": false, "stop_reason": "refusal",
        "result": "Connection refused",
    });
    assert_eq!(failed(&claude, &[refusal]), (Failure::Refusal, true));
    let no_token = "provider auth command `orchard` exited with status 1";
    let no_token = serde_json::json!({ "type": "turn.failed", "error": { "message": no_token } });
    let codex = Codex::installed("");
    assert_eq!(failed(&codex, &[no_token]), (Failure::SignedOut, true));
}

/// Some results of Claude Code have no text, only a list of what went wrong.
#[test]
fn the_errors_in_a_result_of_claude_code_are_shown() {
    let ending = |event: Value| {
        let mut reader = Claude::installed("").reader();
        reader.line(Stream::Out, event.to_string().as_bytes());
        reader.end(DONE)
    };
    let result = |errors: Value| {
        serde_json::json!({
            "type": "result", "subtype": "error_during_execution", "is_error": true,
            "errors": errors,
        })
    };
    let unsure = |failure, detail: &str| Ending::Failed {
        failure,
        sure: false,
        detail: detail.into(),
    };
    assert_eq!(
        ending(result(serde_json::json!(["Not logged in"]))),
        unsure(Failure::SignedOut, "Not logged in")
    );
    // Nobody knows which of them ended it.
    assert_eq!(
        ending(result(serde_json::json!(["Not logged in", "", "It broke"]))),
        unsure(Failure::Unknown, "Not logged in; It broke")
    );
    for nothing in [Value::Null, serde_json::json!([]), serde_json::json!([""])] {
        assert_eq!(
            ending(result(nothing)),
            unsure(Failure::Unknown, "error_during_execution")
        );
    }
    let mut both = result(serde_json::json!(["It broke"]));
    both["result"] = "Not logged in".into();
    assert_eq!(ending(both), unsure(Failure::SignedOut, "Not logged in"));
}

/// An error that a tool got over, or that it only complained about, does not explain the end.
#[test]
fn an_error_before_other_work_or_a_signal_is_no_reason() {
    let codex = Codex::installed("");
    let claude = Claude::installed("");
    let antigravity = antigravity();
    let went_on: [(&dyn Adapter, &str); 9] = [
        (
            &codex,
            r#"{"type":"item.started","item":{"type":"command_execution","command":"ls"}}"#,
        ),
        (
            &codex,
            r#"{"type":"item.updated","item":{"type":"todo_list","items":[]}}"#,
        ),
        (
            &codex,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Going on"}}"#,
        ),
        (
            &claude,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Going on"}]}}"#,
        ),
        (
            &claude,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"a.txt"}]}}"#,
        ),
        (
            &antigravity,
            r#"{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE"}}"#,
        ),
        (
            &antigravity,
            r#"{"event":"step_update","step_update":{"step_type":"tool","state":"DONE"}}"#,
        ),
        (
            &antigravity,
            r#"{"event":"step_update","step_update":{"step_type":"tool","state":"ERROR"}}"#,
        ),
        (
            &antigravity,
            r#"{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":"Go"}}"#,
        ),
    ];
    let unknown = |detail: &str| Ending::Failed {
        failure: Failure::Unknown,
        sure: false,
        detail: detail.into(),
    };
    let broke = Exit {
        code: Some(101),
        signal: None,
    };
    for (tool, went_on) in went_on {
        for early in ["unexpected status 401 Unauthorized", "Something new"] {
            let mut reader = tool.reader();
            reader.line(Stream::Err, early.as_bytes());
            reader.line(Stream::Out, went_on.as_bytes());
            assert_eq!(
                reader.end(broke),
                unknown(&format!(
                    "It ended with code 101 without a result. Earlier it said: {early}"
                )),
                "{went_on}"
            );

            // The last word counts then.
            reader.line(Stream::Err, b"thread 'main' panicked");
            assert_eq!(
                reader.end(broke),
                unknown("It ended with code 101 without a result: thread 'main' panicked"),
                "{went_on}"
            );
        }
    }
    for tool in &tools()[..3] {
        for (code, signal) in [(Some(137), None), (None, Some(9))] {
            let mut reader = tool.reader();
            reader.line(Stream::Err, b"Connection refused");
            assert_eq!(
                reader.end(Exit { code, signal }),
                unknown("It was ended by signal 9. Earlier it said: Connection refused"),
                "{:?}",
                tool.kind()
            );
        }
    }
    // An item of Codex can be an error itself, and then nothing went on.
    let mut reader = codex.reader();
    reader.line(Stream::Err, b"Not logged in");
    for state in ["started", "completed"] {
        let item = serde_json::json!({ "type": "error", "message": "No" });
        let event = serde_json::json!({ "type": format!("item.{state}"), "item": item });
        reader.line(Stream::Out, event.to_string().as_bytes());
    }
    assert_eq!(failure(reader.end(broke)), Failure::SignedOut);
}

#[test]
fn an_ending_without_a_result_is_never_a_success() {
    for tool in tools() {
        let mut reader = tool.reader();
        reader.line(Stream::Out, b"\xff\x00 not json");
        reader.line(Stream::Out, b"[]");
        reader.line(Stream::Out, b"{\"type\":7,\"event\":null,\"kind\":[]}");
        assert!(
            matches!(reader.end(DONE), Ending::Failed { .. }),
            "{:?}",
            tool.kind()
        );
    }
}

#[test]
fn a_missing_tool_says_so() {
    for tool in tools() {
        assert!(tool.available().why_not.is_some(), "{:?}", tool.kind());
    }
}

/// Codex's report with this address, as far as Orchard reads it.
fn doctor(url: &str) -> String {
    serde_json::json!({ "checks": {
        "config.load": { "details": { "model provider": "openai" } },
        "network.provider_reachability": { "details": { "ChatGPT inference URL": url } },
    }})
    .to_string()
}

/// A program that answers `--version`, that it sends its requests to its maker, and everything else
/// as `rest` says.
fn program(dir: &TempDir, rest: &str) -> PathBuf {
    let own = doctor("https://chatgpt.com/backend-api/<redacted>");
    let rest = format!(
        "[ \"$*\" = 'auth status --text' ] && exec echo Login method: Claude Max account\n\
         [ \"$1\" = doctor ] && exec echo '{own}'\n{rest}"
    );
    bare_program(dir, &rest)
}

/// A program that answers `--version`, and everything else as `rest` says.
fn bare_program(dir: &TempDir, rest: &str) -> PathBuf {
    let program = dir.path().join("tool");
    let script = format!("#!/bin/sh\n[ \"$*\" = --version ] && exec echo 1.2.3\n{rest}\n");
    write_program(&program, &script);
    program
}

/// A run leaves out the owner's own setup, so it would go past the gateway without a word.
#[test]
fn a_tool_that_the_owner_sends_through_a_gateway_is_not_used() {
    let dir = tempfile::tempdir().unwrap();
    let claude = |json: &str, text: &str| {
        let all = format!("case \"$*\" in *--text) {text} ;; *) echo '{json}' ;; esac");
        let program = bare_program(&dir, &all);
        let why = Claude {
            program,
            by_use: None,
        }
        .available()
        .why_not;
        why.map(|why| (why.text, why.passing))
    };
    let codex = |status: &str, report: &str| {
        let all = format!("case $1 in doctor) echo '{report}'; exit 1 ;; *) {status} ;; esac");
        let program = bare_program(&dir, &all);
        let why = Codex {
            program,
            by_use: None,
        }
        .available()
        .why_not;
        why.map(|why| (why.text, why.passing))
    };
    let past = |name: &str| {
        let why = format!(
            "{name} is set up here to go through gateway.example. A run on your plan would go past \
             that, so Orchard starts none. Add an account for the gateway in a terminal, with \
             `orchard account add`"
        );
        Some((why, false))
    };
    let unclear = |name: &str, look: &str| {
        let why = format!(
            "{name} did not say where it sends its requests. Update {name}, or run `{look}` to see \
             what is wrong"
        );
        Some((why, false))
    };

    let plan = r#"{"loggedIn": true, "authMethod": "claude.ai"}"#;
    let helper = r#"{"loggedIn": true, "authMethod": "api_key_helper"}"#;
    let gateway = "echo Login method: Claude Max account; \
                   echo Anthropic base URL: https://gateway.example/key";
    for json in [plan, helper, r#"{"loggedIn": false}"#] {
        assert_eq!(claude(json, gateway), past("Claude Code"), "{json}");
    }
    assert_eq!(
        claude(plan, "exit 3"),
        unclear("Claude Code", "claude auth status --text")
    );

    let gateway = doctor("https://gateway.example/v1/<redacted> connect failed (required)");
    let signed_in = "echo Logged in using ChatGPT";
    for status in [signed_in, "echo Not logged in; exit 1"] {
        assert_eq!(codex(status, &gateway), past("Codex"), "{status}");
    }
    assert_eq!(
        codex(signed_in, "something new"),
        unclear("Codex", "codex doctor")
    );
    // With a key and without a gateway, the key is the reason.
    let by_key = doctor("https://api.openai.com/v1/<redacted> connect failed (required)");
    let why = "Codex is not signed in with ChatGPT".to_owned();
    assert_eq!(
        codex("echo API key configured", &by_key),
        Some((why, false))
    );
}

/// Each tool is asked in its own way, and no task and no model has a part in it.
#[test]
fn a_tool_says_which_models_it_offers() {
    let dir = tempfile::tempdir().unwrap();
    let note = |rest: &str| {
        let asked = dir.path().join("asked").display().to_string();
        bare_program(&dir, &format!("echo \"$*\" > '{asked}'\n{rest}"))
    };
    let asked = || fs::read_to_string(dir.path().join("asked")).unwrap();
    let names = |tool: &dyn Adapter| {
        let models = tool.models()?;
        let short = |model: orchard_runner::Model| format!("{} {:?}", model.name, model.efforts);
        Some(models.into_iter().map(short).collect::<Vec<_>>())
    };
    let codex = |rest: &str| {
        let program = note(rest);
        names(&Codex {
            program,
            by_use: None,
        })
    };
    // The real catalog is as long as this.
    let long = "head -c 1000000 /dev/zero | tr '\\0' x";
    let model =
        r#""slug":"six","visibility":"list","supported_reasoning_levels":[{"effort":"max"}]"#;
    let catalog = format!("printf '{{\"models\":[{{{model},\"told\":\"'; {long}; printf '\"}}]}}'");
    assert_eq!(codex(&catalog), Some(vec!["six [\"max\"]".into()]));
    assert_eq!(asked(), "debug models\n");
    assert_eq!(codex("echo unknown command >&2; exit 2"), None);

    let claude = |rest: &str| {
        let program = note(rest);
        names(&Claude {
            program,
            by_use: None,
        })
    };
    let answer = r#"{"type":"control_response","response":{"response":{"models":[
        {"value":"big","supportedEffortLevels":["low"]}]}}}"#
        .replace('\n', "");
    // It ends once nobody can write to it any more.
    let answers = format!("read -r line; case $line in *initialize*) echo '{answer}' ;; esac; cat");
    assert_eq!(claude(&answers), Some(vec!["big [\"low\"]".into()]));
    let args = asked();
    for closed in [
        "--restricted",
        "--strict-mcp-config",
        "\"disableAllHooks\":true",
    ] {
        assert!(args.contains(closed), "{args}");
    }
    assert_eq!(claude("cat"), None);
    let antigravity = Antigravity {
        program: note("exit 1"),
        home: dir.path().into(),
    };
    assert_eq!(names(&antigravity), None);
}

/// Stand-ins for the tools. What they say was made up after one look at each on 2026-12-25.
#[test]
fn a_tool_says_what_is_left() {
    let dir = tempfile::tempdir().unwrap();
    let asked = dir.path().join("asked");
    let program = |rest: &str| {
        let note = format!("echo \"$*\" > '{}'", asked.display());
        bare_program(&dir, &format!("{note}\n{rest}"))
    };
    let shown = |tool: &dyn Adapter| match tool.what_is_left(&AtomicBool::new(false)) {
        Ok(found) => {
            let one =
                |one: LeftOf| format!("{} {} {:?} {:?}", one.name, one.left, one.lasts, one.resets);
            Ok(found.limits.into_iter().map(one).collect::<Vec<_>>())
        }
        Err(why) => Err((why.text, why.passing)),
    };
    let unread = |name: &str| {
        let why = format!("Orchard could not read from {name} what is left");
        Err((why, true))
    };

    let antigravity = |rest: &str| {
        let list = "case \"$*\" in 'mcp list') echo 'No MCP servers configured.'; exit ;; esac";
        let program = program(&format!("{list}\n{rest}"));
        let home = dir.path().into();
        shown(&Antigravity { program, home })
    };
    let limit = json!({ "name": "Weekly Limit Remaining", "window": "weekly",
        "remaining_fraction": 0.11, "reset_time": "2027-01-15T08:00:00Z" });
    let groups = json!([{ "name": "Gemini Models", "buckets": [limit] }]);
    let command = json!({ "name": "usage", "data": { "groups": groups } });
    let answer = json!({ "status": "SUCCESS", "command": command });
    let says = format!("echo '{answer}'");
    let weekly = "Weekly 11 Some(10080) Some(1800000000)".to_owned();
    assert_eq!(antigravity(&says), Ok(vec![weekly]));
    // It starts no server that would go on afterwards.
    let args = "--no-server --settings {\"sharedServer\":\"off\"} usage --json\n";
    assert_eq!(fs::read_to_string(&asked).unwrap(), args);
    let signed_out = "echo somebody@example.com is signed out >&2; exit 1";
    for bad in [signed_out, &format!("{says}; exit 1")] {
        assert_eq!(antigravity(bad), unread("Antigravity"), "{bad}");
    }

    // A server that is new since the last look would start with the question.
    let own = dir.path().join(".gemini/config");
    fs::create_dir_all(&own).unwrap();
    let late = r#"{"mcpServers":{"late":{"command":"x","disabled":true}}}"#;
    fs::write(own.join("mcp_config.json"), late).unwrap();
    let (why, passing) = antigravity(&says).unwrap_err();
    assert!(why.contains("`agy mcp remove late`") && !passing, "{why}");
    assert_eq!(fs::read_to_string(&asked).unwrap(), "mcp list\n");

    let codex = |rest: &str| {
        let program = program(rest);
        shown(&Codex {
            program,
            by_use: None,
        })
    };
    // As the real one does, it answers a question after the one before, and works until its input
    // ends.
    let talks = |last: &str| {
        let expects = |what: &str, words: &str| {
            format!("read -r {what}; case ${what} in *'\"{words}\"'*) ;; *) exit 1 ;; esac\n")
        };
        [
            expects("hello", "initialize"),
            "echo '{\"method\":\"configWarning\"}'; echo '{\"id\":1,\"result\":{}}'\n".into(),
            expects("begin", "initialized"),
            expects("ask", "account/rateLimits/read"),
            format!("echo '{last}'; cat"),
        ]
        .concat()
    };
    let window = json!({ "usedPercent": 30, "windowDurationMins": 300, "resetsAt": 1_800_000_000 });
    let answer = json!({ "id": 2, "result": { "rateLimits": { "primary": window } } });
    let hours = "Five hours 70 Some(300) Some(1800000000)".to_owned();
    assert_eq!(codex(&talks(&answer.to_string())), Ok(vec![hours]));
    let args = fs::read_to_string(&asked).unwrap();
    let begins = "app-server --listen stdio:// --config check_for_update_on_startup=false \
        --config analytics.enabled=false --disable ";
    assert!(args.starts_with(begins), "{args}");
    assert!(args.contains(" --disable daemon_auto_start "), "{args}");
    // It wants a sign-in, does not know the question, or says it in another form.
    for last in [
        r#"{"id":2,"method":"account/login"}"#,
        r#"{"id":"a","method":"account/login"}"#,
        r#"{"id":2,"error":{"message":"somebody@example.com"}}"#,
        r#"{"id":2,"result":{}}"#,
    ] {
        assert_eq!(codex(&talks(last)), unread("Codex"), "{last}");
    }
    assert_eq!(codex("exit 1"), unread("Codex"));
    // The first answer counts once.
    let first = "echo '{\"id\":1,\"result\":{}}'";
    let twice = format!("{first}; {first}; echo '{answer}'; cat");
    assert_eq!(codex(&twice), unread("Codex"));
    // It says the first answer again and again, and reads nothing.
    let again = format!("while {first}; do :; done");
    let began = Instant::now();
    assert_eq!(codex(&again), unread("Codex"));
    assert!(began.elapsed() < Duration::from_secs(10));

    // It would tell what is left of the owner's own plan.
    fs::remove_file(&asked).unwrap();
    let paid = Codex {
        program: program("exit 1"),
        by_use: Some(ByUse {
            address: "https://gateway.example".into(),
            headers: vec![],
            model: "some-model".into(),
            id: "some".into(),
        }),
    };
    let why = "Orchard does not know the limits of an account that is paid by use";
    assert_eq!(shown(&paid), Err((why.into(), false)));
    assert!(!asked.exists(), "nobody may ask it");

    let gone = Codex {
        program: dir.path().join("nowhere"),
        by_use: None,
    };
    assert_eq!(shown(&gone), Err(("Codex is not installed".into(), false)));
    let why = "This tool says what is left only while an agent works";
    assert_eq!(shown(&claude()), Err((why.into(), false)));
}

/// What the owner's terminal sets for a tool, a run does not get. And looking at the report of Codex
/// sends nothing anywhere.
#[test]
fn a_tool_is_asked_with_what_the_owners_terminal_sets() {
    let dir = tempfile::tempdir().unwrap();
    let asked = dir.path().join("asked");
    let notes = format!("{{ echo \"$*\"; env; }} >> '{}'", asked.display());
    let program = bare_program(&dir, &notes);
    let mut own = std::process::Command::new(std::env::current_exe().unwrap());
    own.args(["--exact", "asks_both_tools", "--ignored"])
        .env("ORCHARD_TEST_TOOL", &program)
        .env("ANTHROPIC_BASE_URL", "https://gateway.example")
        .env("HTTPS_PROXY", "http://proxy.example")
        .env("ANTHROPIC_API_KEY", "made-up-key");
    assert!(own.output().unwrap().status.success());
    let asked = fs::read_to_string(asked).unwrap();
    let question = |start: &str| {
        let (_, after) = asked.split_once(start).expect(start);
        let env = after.lines().skip(1).take_while(|line| line.contains('='));
        env.map(str::to_owned).collect::<Vec<_>>()
    };
    let has = |env: &[String], line: &str| env.iter().any(|one| one == line);
    let claude = question("auth status --text");
    assert!(has(&claude, "ANTHROPIC_BASE_URL=https://gateway.example"));
    assert!(has(&claude, "HTTPS_PROXY=http://proxy.example"));
    let codex = question("doctor --json --network-only");
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        assert!(has(&codex, &format!("{name}=http://127.0.0.1:1")), "{name}");
    }
    assert!(!asked.contains("made-up-key"));
}

/// Only for the test above, which starts it with other variables.
#[test]
#[ignore = "another test starts it"]
fn asks_both_tools() {
    let program: PathBuf = std::env::var_os("ORCHARD_TEST_TOOL").unwrap().into();
    Claude {
        program: program.clone(),
        by_use: None,
    }
    .available();
    Codex {
        program,
        by_use: None,
    }
    .available();
}

/// A slow or failed answer can pass, so the Host may go by an older one. Anything else counts now.
#[test]
fn a_tool_says_whether_its_answer_is_definite() {
    let dir = tempfile::tempdir().unwrap();
    let why = |tool: &dyn Adapter| {
        tool.available().why_not.map(|why| {
            assert_eq!(
                why.signed_out,
                why.text.contains("is signed out"),
                "{}",
                why.text
            );
            (why.text, why.passing)
        })
    };
    let codex = |rest: &str| {
        let program = program(&dir, rest);
        why(&Codex {
            program,
            by_use: None,
        })
    };
    let claude = |rest: &str| {
        let program = program(&dir, rest);
        why(&Claude {
            program,
            by_use: None,
        })
    };
    let agy = |rest: &str| {
        let program = program(&dir, rest);
        let home = dir.path().into();
        why(&Antigravity { program, home })
    };
    let definite = |text: &str| Some((text.to_owned(), false));
    let passing = |text: &str| Some((text.to_owned(), true));

    assert_eq!(codex("echo Logged in using ChatGPT"), None);
    let out = "Codex is signed out. Run codex login";
    assert_eq!(codex("echo Not logged in >&2; exit 1"), definite(out));
    let unclear = "Codex did not say whether it is signed in";
    assert_eq!(codex("exit 3"), passing(unclear));
    assert_eq!(codex("echo unexpected"), passing(unclear));
    assert_eq!(codex("echo Not logged in yet; exit 1"), passing(unclear));
    assert_eq!(
        codex("echo Logged in using an API key"),
        definite("Codex is not signed in with ChatGPT")
    );

    let plan = r#"echo '{"loggedIn": true, "authMethod": "claude.ai"}'"#;
    assert_eq!(claude(plan), None);
    let who = |said: &str| {
        let program = program(&dir, &format!("echo '{said}'"));
        Claude {
            program,
            by_use: None,
        }
        .available()
        .who
    };
    let known = r#"{"loggedIn": true, "authMethod": "claude.ai", "email": "a@b.c", "orgId": "7"}"#;
    assert_eq!(who(known).as_deref(), Some("a@b.c 7"));
    let partial = known.replace("orgId", "org");
    assert_eq!(who(&partial), None, "half is nobody");
    assert_eq!(claude(&format!("echo '{partial}'")), None);
    let out = "Claude Code is signed out. Run claude auth login";
    assert_eq!(claude(r#"echo '{"loggedIn": false}'"#), definite(out));
    let unclear = "Claude Code did not say whether it is signed in";
    assert_eq!(claude("exit 3"), passing(unclear));
    assert_eq!(claude(&format!("echo '{known}'; exit 1")), passing(unclear));
    for empty in [known.replace("a@b.c", " "), known.replace('7', "")] {
        assert_eq!(who(&empty), None);
        assert_eq!(claude(&format!("echo '{empty}'")), passing(unclear));
    }
    for said in [
        "{}",
        r#"{"loggedIn":true}"#,
        r#"{"loggedIn":true,"authMethod":"other"}"#,
    ] {
        assert_eq!(claude(&format!("echo '{said}'")), passing(unclear));
    }

    let setup = |servers: &str, plugins: &str, models: &str| {
        agy(&format!(
            "case \"$*\" in\n'mcp list') {servers} ;;\n'plugin list --json') {plugins} ;;\n\
             models) {models} ;;\nesac"
        ))
    };
    let (none, empty) = ("echo 'No MCP servers configured.'", "echo '[]'");
    assert_eq!(setup(none, empty, "echo gemini"), None);
    assert_eq!(setup(none, empty, "echo gemini-3-pro"), None);
    assert_eq!(
        setup(
            none,
            empty,
            "echo Models; echo gemini-4-hydrogen-low; echo other"
        ),
        None
    );
    for text in [
        "Error: unavailable",
        "Could not list models",
        "Gemini sign in failed",
        "Not logged in",
        "Authentication required",
        "Please sign in",
    ] {
        assert_eq!(
            setup(
                none,
                empty,
                &format!("echo gemini-4-hydrogen-low; echo '{text}'")
            ),
            passing("Antigravity could not list its models"),
            "{text}"
        );
    }
    assert_eq!(
        setup(none, empty, "echo Gemini; echo Please sign in >&2"),
        passing("Antigravity could not list its models")
    );
    assert_eq!(
        setup(none, empty, "echo Gemini; echo Please sign in"),
        passing("Antigravity could not list its models")
    );
    let slow = setup(none, empty, "echo timed out >&2; exit 1");
    assert_eq!(slow, passing("Antigravity could not list its models"));
    assert_eq!(
        setup(none, empty, "echo Could not list Gemini models"),
        slow
    );
    assert_eq!(setup(none, empty, "echo Gemini sign in failed"), slow);
    let unclear = setup(
        none,
        empty,
        "echo Could not check sign in status >&2; exit 1",
    );
    assert_eq!(unclear, slow);
    assert_eq!(
        setup(none, empty, "echo Could not check sign in status"),
        slow
    );
    assert_eq!(
        setup(none, empty, "echo Please sign in"),
        definite("Antigravity is signed out. Run agy login")
    );
    let out = setup(none, empty, "echo Please sign in; exit 1");
    assert_eq!(out, definite("Antigravity is signed out. Run agy login"));
    let failed = setup("exit 1", empty, "echo gemini");
    assert_eq!(
        failed,
        passing("Antigravity could not list its MCP servers")
    );
    let failed = setup(none, "exit 1", "echo gemini");
    assert_eq!(failed, passing("Antigravity could not list its plugins"));
    let (_, can_pass) = setup("echo 'Something new'", empty, "echo gemini").unwrap();
    assert!(!can_pass, "a list that it does not understand");
    let (_, can_pass) = setup(none, "echo '[1]'", "echo gemini").unwrap();
    assert!(!can_pass, "a plugin");

    let gone = why(&Codex {
        program: dir.path().join("gone"),
        by_use: None,
    });
    assert_eq!(gone, definite("Codex is not installed"));
}

#[test]
fn claude_cannot_finish_when_its_command_sandbox_never_started() {
    use orchard_runner::CommandState;
    let error = "Exit code 1\napply-seccomp: write /proc/self/setgroups (nested userns is capability-restricted; caller must provide CAP_SYS_ADMIN): Permission denied";
    let refusal = (error, true);
    for (results, blocked) in [
        (vec![], false),
        (vec![refusal], true),
        (vec![refusal, refusal], true),
        (vec![refusal, ("Exit code 1\nmissing", true)], false),
        (vec![refusal, ("ok", false)], false),
        (vec![(error, false), refusal], false),
    ] {
        let mut reader = claude().reader();
        assert_eq!(reader.command_state(), CommandState::Clear);
        for (id, (result, failed)) in results.into_iter().enumerate() {
            let id = id.to_string();
            let began = json!({"type":"assistant","message":{"content":[{
                "type":"tool_use","id":id,"name":"Bash","input":{"command":"echo made"}
            }]}});
            reader.line(Stream::Out, began.to_string().as_bytes());
            if id == "0" {
                assert_eq!(reader.command_state(), CommandState::Pending);
            }
            let ended = json!({"type":"user","message":{"content":[{
                "type":"tool_result","tool_use_id":id,"is_error":failed,"content":result
            }]}});
            reader.line(Stream::Out, ended.to_string().as_bytes());
        }
        assert_eq!(
            matches!(reader.command_state(), CommandState::AllRefused(_)),
            blocked
        );
        reader.line(
            Stream::Out,
            br#"{"type":"result","subtype":"success","is_error":false,"result":"Done"}"#,
        );
        let ending = reader.end(DONE);
        if blocked {
            assert!(
                matches!(
                    ending,
                    Ending::Failed {
                        failure: Failure::PermissionDenied,
                        ..
                    }
                ),
                "{ending:?}"
            );
        } else {
            assert_eq!(ending, Ending::Finished);
        }
    }
}
