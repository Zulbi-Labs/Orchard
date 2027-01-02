// Guards room, leaves, data: a program ends with its run, also if the Host is killed, and its token is private
// Runs with: room
// In Orchard: no, `ps`, which needs rights that no program in a sandbox gets
//! Real processes and real kills. The program that plays the Host is this test file itself,
//! started again with a role, so that it can be killed at each point.
#![cfg_attr(on_a_mac_too, doc = "Processes are found and ended in another way")]

mod common;

use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::Receiver,
    thread::sleep,
    time::{Duration, Instant},
};

use common::{
    few_processes,
    own_program::{self, own},
};
use orchard_runner::{
    Adapter, Assignment, Codex, Ended, Ending, Event, Exit, Failure, GuardCommand, Launch,
    LineKind, LogLine, McpCommand, Name, Recorded, Run, RunFolder, Seen, StandIn, State, Stream,
    Waiting, room::FULL, stop_guarded, stop_recorded,
};
use tempfile::TempDir;

#[cfg(target_os = "linux")]
#[path = "process/below.rs"]
mod below;
#[cfg(target_os = "macos")]
#[path = "process/hidden.rs"]
mod hidden;
#[path = "process/words.rs"]
mod words;

const SECOND: Duration = Duration::from_secs(1);

fn guard() -> GuardCommand {
    GuardCommand {
        program: own(env!("CARGO_BIN_EXE_orchard-guard")),
        args: Vec::new(),
    }
}

/// The checks need Node anyway, so it can play Orchard's MCP server here.
fn node() -> PathBuf {
    env::split_paths(&env::var_os("PATH").unwrap())
        .map(|dir| dir.join("node"))
        .find_map(|program| program.canonicalize().ok())
        .expect("Node is needed")
}

struct Stage {
    dir: TempDir,
}

impl Stage {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }

    fn prepare(&self, script: &str) -> (StandIn, Launch) {
        self.prepare_run(script, 1)
    }

    fn prepare_run(&self, script: &str, generation: u64) -> (StandIn, Launch) {
        let assignment = self.assignment(generation);
        fs::write(self.path("script"), script).unwrap();
        let adapter = StandIn {
            model: None,
            program: own(env!("CARGO_BIN_EXE_orchard-stand-in")),
            args: Vec::new(),
            script: self.path("script"),
        };
        let launch = adapter.prepare(&assignment).unwrap();
        (adapter, launch)
    }

    fn assignment(&self, generation: u64) -> Assignment {
        for name in ["work", "scratch", "private"] {
            fs::create_dir_all(self.path(name)).unwrap();
        }
        let private = self.path("private");
        let run = RunFolder::open(&private, &Name::new("run-1").unwrap()).unwrap();
        let token = run.write_token("a-secret-token").unwrap();
        Assignment {
            folder: self.path("work"),
            scratch: self.path("scratch"),
            private,
            run,
            generation,
            readable: Vec::new(),
            files: Vec::new(),
            task: "The task".into(),
            mcp: McpCommand {
                program: node(),
                args: [
                    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/orchard-mcp.mjs"),
                    token.to_str().unwrap(),
                    self.path("asked").to_str().unwrap(),
                ]
                .map(Into::into)
                .into(),
                tools: Vec::new(),
            },
            only_orchard: false,
            conversation: None,
            token: None,
            model: None,
            effort: None,
            path: "/usr/bin:/bin".into(),
            env: Vec::new(),
        }
    }

    fn start(&self, script: &str) -> (Run, Receiver<Event>) {
        let (adapter, launch) = self.prepare(script);
        let waiting = Waiting::start(&guard(), &self.path("guard")).unwrap();
        waiting.go(&launch, adapter.reader()).unwrap()
    }
}

fn rest(events: &Receiver<Event>) -> (Vec<(LineKind, String)>, Ended) {
    let mut lines = Vec::new();
    loop {
        match events.recv_timeout(20 * SECOND).expect("No ending arrived") {
            Event::Line(line) => lines.push((line.kind, line.text)),
            Event::Sign
            | Event::Answered(_)
            | Event::Conversation(_)
            | Event::AsksFor(_)
            | Event::Heard(_)
            | Event::Steered(_)
            | Event::Shortened => {}
            Event::Ended(ended) => return (lines, ended),
        }
    }
}

fn until(events: &Receiver<Event>, text: &str) {
    if let Err(ended) = reaches(events, text) {
        panic!("Ended early: {ended:?}");
    }
}

/// Or how it ended before that.
fn reaches(events: &Receiver<Event>, text: &str) -> Result<(), Box<Ended>> {
    loop {
        match events
            .recv_timeout(20 * SECOND)
            .expect("The line did not arrive")
        {
            Event::Line(line) if line.text.contains(text) => return Ok(()),
            Event::Line(_)
            | Event::Sign
            | Event::Answered(_)
            | Event::Conversation(_)
            | Event::AsksFor(_)
            | Event::Heard(_)
            | Event::Steered(_)
            | Event::Shortened => {}
            Event::Ended(ended) => return Err(Box::new(ended)),
        }
    }
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + 15 * SECOND;
    while !done() {
        assert!(Instant::now() < end, "Waited too long: {what}");
        sleep(Duration::from_millis(30));
    }
}

/// A program that no other test, and no other copy of these tests, starts.
fn nap(seconds: u32) -> String {
    format!("/bin/sleep {seconds}.{}", std::process::id())
}

/// Whether exactly this command runs somewhere.
fn alive(command: &str) -> bool {
    let output = Command::new("/bin/ps")
        .args(["-A", "-o", "stat=,command="])
        .output();
    String::from_utf8_lossy(&output.unwrap().stdout)
        .lines()
        .filter_map(|l| l.trim().split_once(char::is_whitespace))
        .any(|(stat, running)| !stat.starts_with('Z') && running.trim() == command)
}

/// When a process started, in the words that Orchard records.
#[cfg(target_os = "linux")]
fn started(pid: u32) -> String {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    // The name in brackets can hold spaces.
    let (_, facts) = stat.rsplit_once(')').unwrap();
    let ticks = facts.split_whitespace().nth(19).unwrap();
    format!("{ticks} {}", boot.trim())
}

#[cfg(not(target_os = "linux"))]
fn started(pid: u32) -> String {
    let output = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .env_clear()
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .output()
        .unwrap();
    let started = String::from_utf8(output.stdout).unwrap();
    started.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_finished_run_reports_what_it_did() {
    let stage = Stage::new();
    let (_run, events) = stage.start("say Hello\nwrite a.txt text\nrun ls\nfinish");
    let (lines, ended) = rest(&events);
    assert_eq!(
        lines,
        [
            (LineKind::Said, "Hello".into()),
            (LineKind::Edited, "a.txt".into()),
            (LineKind::Ran, "ls\nEnded with code 0".into()),
        ]
    );
    assert_eq!(ended.ending, Ending::Finished);
    assert!(ended.stopped.confirmed);
    assert_eq!(
        fs::read_to_string(stage.path("work/a.txt")).unwrap(),
        "text\n"
    );
}

/// Runs one of the scripts for the demo and returns its log, ending and tool calls.
fn play(stage: &Stage, script: &str, generation: u64) -> (Vec<(LineKind, String)>, Ended, String) {
    let _ = fs::remove_file(stage.path("asked"));
    let (adapter, launch) = stage.prepare_run(script, generation);
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    let (lines, ended) = rest(&events);
    (
        lines,
        ended,
        fs::read_to_string(stage.path("asked")).unwrap(),
    )
}

#[test]
fn the_demo_scripts_speak_to_orchard() {
    let stage = Stage::new();
    let (lines, ended, asked) = play(&stage, include_str!("../scripts/finish.txt"), 1);
    assert_eq!(ended.ending, Ending::Finished, "{lines:?}");
    assert!(asked.starts_with("token a-secret-token\nget_brief {}\n"));
    assert!(asked.contains(r#""handled":["m1","m2"]"#), "{asked}");
    assert!(asked.contains("finish_phase"));
    assert!(lines.iter().any(|(kind, _)| *kind == LineKind::Edited));

    let ask = include_str!("../scripts/ask.txt");
    let (_, ended, asked) = play(&stage, ask, 1);
    assert_eq!(ended.ending, Ending::Finished);
    assert!(asked.contains("request_help") && !asked.contains("finish_phase"));
    let (_, ended, asked) = play(&stage, ask, 3);
    assert_eq!(ended.ending, Ending::Finished);
    assert!(asked.contains("finish_phase") && !asked.contains("request_help"));

    let (_, ended, _) = play(&stage, include_str!("../scripts/crash.txt"), 1);
    assert!(format!("{:?}", ended.ending).contains("code 9"));
    assert!(stage.path("work/unfinished.md").exists());
}

#[test]
fn the_hanging_demo_can_only_be_forced() {
    let stage = Stage::new();
    let (run, events) = stage.start(include_str!("../scripts/hang.txt"));
    until(&events, "not answer any more");
    assert!(run.stop(SECOND).confirmed);
}

/// No phase ends without the brief, so a script need not say it. Its log stays as it reads.
#[test]
fn a_script_that_never_gets_the_brief_gets_it_unseen_and_once() {
    let stage = Stage::new();
    let script = "call take_messages {}\ncall save_progress {}\nfinish";
    let (lines, _, asked) = play(&stage, script, 1);
    let asked: Vec<_> = asked.lines().skip(1).collect();
    let first = ["get_brief {}", "take_messages {}", "save_progress {}"];
    assert_eq!(asked, first);
    assert!(
        lines
            .iter()
            .all(|(_, line)| !line.starts_with("orchard get_brief"))
    );
}

#[test]
fn an_unknown_tool_or_step_shows_as_a_problem() {
    let stage = Stage::new();
    let (lines, ended, _) = play(&stage, "call approve {}\ndance", 1);
    assert!(lines.contains(&(LineKind::Problem, "orchard approve: no such tool".into())));
    assert!(format!("{:?}", ended.ending).contains("unknown step: dance"));
}

#[test]
fn the_environment_is_only_what_is_listed() {
    let stage = Stage::new();
    let (adapter, mut launch) = stage.prepare("");
    launch.program = "/bin/sh".into();
    launch.args = vec!["-c".into(), "env > seen".into()];
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    rest(&events);
    let seen = fs::read_to_string(stage.path("work/seen")).unwrap();
    let mut names: Vec<&str> = seen.lines().filter_map(|l| l.split('=').next()).collect();
    names.retain(|n| !["PWD", "SHLVL", "_", "OLDPWD", "__CF_USER_TEXT_ENCODING"].contains(n));
    let allowed = [
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "PATH",
        "TMPDIR",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_NOSYSTEM",
    ];
    assert!(names.contains(&"PATH"));
    assert!(names.iter().all(|n| allowed.contains(n)), "{names:?}");
}

#[test]
fn an_agent_and_everything_below_it_has_limits() {
    let stage = Stage::new();
    let (adapter, mut launch) = stage.prepare("");
    launch.program = "/bin/sh".into();
    // The shell of Debian and Ubuntu calls the number of processes `-p`.
    let script = "ulimit -u > /dev/null 2>&1 && most=-u || most=-p
        all() { ulimit -S -f; ulimit -H -f; ulimit -S $most; ulimit -H $most; }
        all > seen
        sh -c \"ulimit -f; ulimit $most\" >> seen
        ulimit -f unlimited && echo x > raised";
    launch.args = vec!["-c".into(), script.into()];
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    rest(&events);
    let seen = fs::read_to_string(stage.path("work/seen")).unwrap();
    let limits: Vec<u64> = seen.lines().map(|l| l.parse().unwrap()).collect();
    let [file, processes] = [limits[0], limits[2]];
    assert_eq!(
        limits,
        [file, file, processes, processes, file, processes],
        "soft and hard, then below"
    );
    // The old bash of macOS counts in larger blocks than other shells.
    let block = if cfg!(target_os = "macos") { 1024 } else { 512 };
    assert_eq!(file * block, 8 << 30);
    // One in a shell where the letter means something else is a small number.
    assert!((1_000..20_000).contains(&processes), "{processes}");
    assert!(!stage.path("work/raised").exists());
}

/// Otherwise Linux can end Orchard for the memory that an agent took.
#[cfg(target_os = "linux")]
#[test]
fn an_agent_and_everything_below_it_end_before_orchard() {
    let stage = Stage::new();
    let (adapter, mut launch) = stage.prepare("");
    launch.program = "/bin/sh".into();
    let script = "cat /proc/$PPID/oom_score_adj /proc/self/oom_score_adj > seen
        sh -c 'cat /proc/self/oom_score_adj' >> seen";
    launch.args = vec!["-c".into(), script.into()];
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    rest(&events);
    let own = fs::read_to_string("/proc/self/oom_score_adj").unwrap();
    let own: i32 = own.trim().parse().unwrap();
    let sooner = (own + 500).min(1000);
    let seen = fs::read_to_string(stage.path("work/seen")).unwrap();
    let seen: Vec<i32> = seen.lines().map(|line| line.parse().unwrap()).collect();
    assert_eq!(
        seen,
        [own, sooner, sooner],
        "the guard, the agent, then below"
    );
}

/// For tests that count or fill the processes of this account, each of which can be a process of its own.
fn counted() -> fs::File {
    let turn =
        fs::File::create(Path::new(env!("CARGO_TARGET_TMPDIR")).join("counted.lock")).unwrap();
    turn.lock().unwrap();
    turn
}

/// A guard that already has the owner's own limits.
fn limited_guard(limits: &str) -> GuardCommand {
    GuardCommand {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            format!("{limits} && exec \"$0\" \"$1\""),
            guard().program.to_str().unwrap().into(),
        ],
    }
}

/// Returns what an agent with the owner's own limits says about the largest file, or how the run
/// ended.
fn with_own_limits(stage: &Stage, limits: &str) -> (String, Ended) {
    let (adapter, mut launch) = stage.prepare("");
    launch.program = "/bin/sh".into();
    let done = r#"echo '{"kind":"finished","text":""}'"#;
    let script = format!("(ulimit -S -f; ulimit -H -f) > seen; {done}");
    launch.args = vec!["-c".into(), script];
    let waiting = Waiting::start(&limited_guard(limits), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    let (_, ended) = rest(&events);
    let seen = fs::read_to_string(stage.path("work/seen")).unwrap_or_default();
    (seen, ended)
}

#[test]
fn an_own_limit_is_never_loosened() {
    for own in ["ulimit -f 5000", "ulimit -S -f 5000"] {
        let stage = Stage::new();
        let (seen, ended) = with_own_limits(&stage, own);
        assert_eq!(ended.ending, Ending::Finished, "{own}");
        assert_eq!(seen, "5000\n5000\n", "{own}");
    }
}

#[test]
fn too_few_processes_for_an_agent_are_told_plainly() {
    let _alone = counted();
    let (_, ended) = with_own_limits(&Stage::new(), &few_processes());
    let ending = format!("{:?}", ended.ending);
    assert!(ending.contains("too few processes are left"), "{ending}");
}

#[test]
fn a_crash_is_told_apart_from_a_finish() {
    let stage = Stage::new();
    let (_run, events) = stage.start("say Working\ncrash 7");
    let (_, ended) = rest(&events);
    let Ending::Failed {
        failure, detail, ..
    } = ended.ending
    else {
        panic!("{:?}", ended.ending)
    };
    assert_eq!(failure, Failure::Unknown);
    assert!(detail.contains("code 7"), "{detail}");
    assert!(ended.stopped.confirmed);
}

#[test]
fn a_program_that_does_not_exist_is_a_failure() {
    let stage = Stage::new();
    let (adapter, mut launch) = stage.prepare("");
    launch.program = "/does/not/exist".into();
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    let (_, ended) = rest(&events);
    assert!(format!("{:?}", ended.ending).contains("cannot start /does/not/exist"));
}

#[test]
fn a_hanging_agent_that_ignores_signals_is_forced() {
    let stage = Stage::new();
    let (run, events) = stage.start(&format!("ignore-signals\nleave {}\nhang", nap(7101)));
    until(&events, "left running");
    assert!(alive(&nap(7101)));
    let began = Instant::now();
    let stopped = run.stop(SECOND);
    assert!(stopped.confirmed, "{stopped:?}");
    assert!(
        began.elapsed() >= SECOND,
        "It was forced without being asked first"
    );
    assert!(began.elapsed() < 8 * SECOND);
    let (_, ended) = rest(&events);
    assert_eq!((ended.ending, ended.stopped), (Ending::Stopped, stopped));
    assert_eq!(run.recorded().state().unwrap(), State::Gone);
    assert!(!alive(&nap(7101)));
    assert_eq!(run.stop(SECOND), run.stop(SECOND));
}

#[test]
fn a_leftover_that_holds_the_output_open_goes_with_the_agent() {
    let stage = Stage::new();
    let (_run, events) = stage.start(&format!("leave {}\nsay Bye\nfinish", nap(7202)));
    let began = Instant::now();
    let (_, ended) = rest(&events);
    assert_eq!(ended.ending, Ending::Finished);
    assert!(ended.stopped.confirmed);
    assert!(began.elapsed() < 8 * SECOND);
    assert!(!alive(&nap(7202)));
}

#[test]
fn a_command_in_a_group_of_its_own_is_found_too() {
    let stage = Stage::new();
    let (adapter, mut launch) = stage.prepare("");
    // Job control gives a background command its own group, as agent tools do.
    launch.program = "/bin/bash".into();
    let started = r#"echo '{"kind":"said","text":"started"}'"#;
    let script = format!("set -m; {} & {started}; wait", nap(7303));
    launch.args = vec!["-c".into(), script];
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    until(&events, "started");
    // The shell goes on once it has a second process, which becomes the command only after that.
    wait_for("the command", || alive(&nap(7303)));
    assert!(run.stop(SECOND).confirmed);
    assert!(!alive(&nap(7303)));
}

/// Another agent may start in its place only then.
#[test]
fn nobody_calls_a_run_idle_whose_words_were_lost() {
    let stage = Stage::new();
    let (_run, events) = stage.start("crash 3");
    assert!(rest(&events).1.did_nothing);
    let (_run, events) = stage.start("garbage 17000000\ncrash 3");
    let (lines, ended) = rest(&events);
    assert!(lines.iter().any(|(_, text)| text.contains("was skipped")));
    assert!(!ended.did_nothing, "{lines:?}");
}

#[test]
fn a_flood_and_garbage_are_bounded_and_the_ending_is_still_found() {
    let stage = Stage::new();
    let (_run, events) = stage.start("garbage 20000000\nsay \nflood 60000\nfinish");
    let (lines, ended) = rest(&events);
    assert_eq!(ended.ending, Ending::Finished);
    // Very short lines have an end too, long before 4 MB of text.
    assert!((30_000..40_000).contains(&lines.len()), "{}", lines.len());
    assert!(lines[0].1.contains("bytes was skipped"), "{}", lines[0].1);
    assert_eq!(*lines.last().unwrap(), (LineKind::Orchard, FULL.into()));
}

/// A worker could fill the log first and reach out afterwards.
#[test]
fn a_full_log_still_takes_what_must_be_seen() {
    struct Pushy;
    impl orchard_runner::Reader for Pushy {
        fn line(&mut self, _: Stream, line: &[u8]) -> Vec<LogLine> {
            let text = String::from_utf8_lossy(line);
            vec![match text.contains("secret") {
                true => LogLine::must_see(text),
                false => LogLine::new(LineKind::Said, text),
            }]
        }
        fn end(&mut self, _: Exit) -> Ending {
            Ending::Finished
        }
    }
    let stage = Stage::new();
    let (_, launch) = stage.prepare("flood 1100 4000\nsay secret\nfinish");
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, Box::new(Pushy)).unwrap();
    let (lines, _) = rest(&events);
    let [.., full, last] = &lines[..] else {
        panic!("{lines:?}")
    };
    assert_eq!(full.1, FULL);
    assert!(last.1.contains("secret"));
    // Each of the 1,100 is a bit longer than one line, so it goes on in a second one.
    assert!(lines.len() < 2_000, "{}", lines.len());

    // That has an end too, and so has the run then, because nobody would see the rest.
    let script = "say secret\n".repeat(2_100) + "hang";
    let (_, launch) = stage.prepare(&script);
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, Box::new(Pushy)).unwrap();
    let (lines, ended) = rest(&events);
    assert_eq!(lines.len(), 2_001);
    assert!(lines[2_000].1.contains("not shown"), "{:?}", lines[2_000]);
    let detail = format!("{:?}", ended.ending);
    assert!(detail.contains("more than the log can hold"), "{detail}");
    assert!(ended.stopped.confirmed);
}

#[test]
fn nothing_starts_without_go() {
    let stage = Stage::new();
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let recorded = waiting.recorded().clone();
    assert_eq!(recorded.state().unwrap(), State::Running);
    drop(waiting);
    wait_for("the guard ends", || {
        recorded.state().unwrap() == State::Gone
    });
}

#[test]
fn an_ended_guard_is_collected() {
    let stage = Stage::new();
    let missing = Launch {
        program: "/".into(),
        args: Vec::new(),
        env: Vec::new(),
        folder: "/".into(),
        stdin: None,
        talks: false,
    };
    for go in [false, true] {
        let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
        let guard = waiting.recorded().group.to_string();
        if go {
            // The guard is gone before it hears anything, so saying go fails.
            Command::new("/bin/kill")
                .args(["-9", &guard])
                .status()
                .unwrap();
            let recorded = waiting.recorded().clone();
            wait_for("the guard ends", || {
                recorded.state().unwrap() == State::Gone
            });
            let reader = Codex::installed("").reader();
            assert!(waiting.go(&missing, reader).is_err());
        } else {
            drop(waiting);
        }
        // Also not as a zombie, which would keep its number until the Host ends.
        let output = Command::new("/bin/ps")
            .args(["-p", &guard, "-o", "stat="])
            .output();
        assert_eq!(
            String::from_utf8_lossy(&output.unwrap().stdout),
            "",
            "go: {go}"
        );
    }
}

#[test]
fn a_long_last_answer_is_read_to_its_end() {
    let stage = Stage::new();
    let (adapter, mut launch) = stage.prepare("");
    // Leaves right after its last words, with a reader that is slower than it is.
    launch.program = node();
    let script = "const s = 'x'.repeat(4e6);\
        process.stdout.write(JSON.stringify({kind:'said',text:s})+'\\n');\
        for (let i = 0; i < 40; i++) process.stdout.write('y'.repeat(1e6)+'\\n');\
        process.stdout.write(JSON.stringify({kind:'finished',text:''})+'\\n');";
    launch.args = vec!["-e".into(), script.into()];
    let waiting = Waiting::start(&guard(), &stage.path("guard")).unwrap();
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    let (lines, ended) = rest(&events);
    assert_eq!(ended.ending, Ending::Finished);
    assert_eq!(lines[0].0, LineKind::Said, "A long line was skipped");
}

#[test]
fn a_number_in_another_group_is_not_ours() {
    let mut stranger = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    let pid = stranger.id();
    // Same number, same start, but it does not lead a group of its own.
    let recorded = Recorded {
        group: pid,
        started: started(pid),
    };
    assert_eq!(recorded.state().unwrap(), State::Reused);
    stop_recorded(&recorded, &[], SECOND).unwrap();
    assert!(
        stranger.try_wait().unwrap().is_none(),
        "A stranger was stopped"
    );
    stranger.kill().unwrap();
    stranger.wait().unwrap();
}

#[test]
fn a_reused_number_is_never_stopped() {
    let mut stranger = Command::new("/bin/sleep")
        .arg("7404")
        .process_group(0)
        .spawn()
        .unwrap();
    let recorded = Recorded {
        group: stranger.id(),
        started: "Mon Jan 1 00:00:00 2024".into(),
    };
    assert_eq!(recorded.state().unwrap(), State::Reused);
    assert!(stop_recorded(&recorded, &[], SECOND).unwrap().confirmed);
    assert!(
        stranger.try_wait().unwrap().is_none(),
        "A stranger was stopped"
    );
    stranger.kill().unwrap();
    stranger.wait().unwrap();
}

/// It leaves the group when it is asked to stop, and its parent ends at the same moment.
#[test]
fn one_that_leaves_the_group_at_the_stop_is_stopped_too() {
    let leaves = "use POSIX; $SIG{TERM} = sub { setsid; exec @ARGV }; $| = 1; print qq($$\\n); \
                  sleep 1 while 1;";
    let nap = nap(7519);
    let mut leader = Command::new("/bin/sh")
        .args(["-c", &format!("perl -e '{leaves}' {nap} & wait")])
        .process_group(0)
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(leader.stdout.take().unwrap());
    let mut id = String::new();
    out.read_line(&mut id).unwrap();
    let recorded = Recorded {
        group: leader.id(),
        started: started(leader.id()),
    };
    // Collected at once, as the system does it after a restart of the Host.
    let reaper = std::thread::spawn(move || leader.wait());
    let stopped = stop_recorded(&recorded, &[], SECOND).unwrap();
    let still = alive(&nap);
    if still {
        // Started while TERM was being handled, so it does not get that signal.
        let _ = Command::new("/bin/kill")
            .args(["-KILL", id.trim()])
            .status();
    }
    assert!(
        stopped.confirmed && !still,
        "{stopped:?}, still there: {still}"
    );
    reaper.join().unwrap().unwrap();
}

#[test]
fn a_group_without_its_guard_is_left_for_a_person() {
    let mut leader = Command::new("/bin/sh")
        .args(["-c", &format!("{} & echo ready; read x", nap(7505))])
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(leader.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    // The shell can say so before its child has become the command.
    wait_for("the command", || alive(&nap(7505)));
    let recorded = Recorded {
        group: leader.id(),
        started: "unknown".into(),
    };
    leader.kill().unwrap();
    leader.wait().unwrap();
    assert_eq!(recorded.state().unwrap(), State::Unsure);
    let stopped = stop_recorded(&recorded, &[], SECOND).unwrap();
    assert!(!stopped.confirmed);
    assert_eq!(stopped.left.len(), 1);
    assert!(alive(&nap(7505)));
    Command::new("/bin/kill")
        .arg(stopped.left[0].to_string())
        .status()
        .unwrap();
}

#[test]
fn what_an_earlier_try_saw_is_stopped_although_the_group_is_gone() {
    // Reaped by a thread, so it does not count as still there.
    let mut away = Command::new("/bin/sleep")
        .arg(nap(7506).trim_start_matches("/bin/sleep "))
        .stdout(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    let id = away.id();
    let reaper = std::thread::spawn(move || away.wait());
    let gone = Recorded {
        group: 0x3fff_fff0,
        started: "long ago".into(),
    };
    let seen = |started: &str| Seen {
        id,
        started: started.into(),
    };
    // The same number with another start belongs to someone else.
    let other = stop_recorded(&gone, &[seen("long ago")], SECOND).unwrap();
    assert!(other.confirmed);
    assert!(alive(&nap(7506)));
    let stopped = stop_recorded(&gone, &[seen(&started(id))], SECOND).unwrap();
    assert!(stopped.confirmed);
    assert!(!alive(&nap(7506)));
    reaper.join().unwrap().unwrap();
}

/// The Host may die between the end of an agent and its own look at what is left. Nobody could
/// recognize a group without its guard after that, so the guard ends last.
#[test]
fn the_guard_outlives_what_an_agent_left_running() {
    let stage = Stage::new();
    let stubborn = stage.path("stubborn.sh");
    let endless = "trap '' TERM\necho > ready\nwhile :; do /bin/sleep 0.1; done\n";
    fs::write(&stubborn, endless).unwrap();
    let stubborn = format!("/bin/sh {}", stubborn.display());
    let nap = nap(7507);
    // It finishes once both were seen, so nobody has to look fast.
    let seen = stage.path("seen.sh");
    fs::write(&seen, "until [ -e seen ]; do /bin/sleep 0.05; done\n").unwrap();
    let seen = format!("run /bin/sh {}", seen.display());
    let script = format!("leave {nap}\nleave {stubborn}\n{seen}\nfinish\n");
    let (_, launch) = stage.prepare(&script);
    let mut guard = Command::new(guard().program)
        .arg(stage.path("guard"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Held open, because this Host only looks away.
    let mut stdin = guard.stdin.take().unwrap();
    let launch = serde_json::to_string(&launch).unwrap() + "\n";
    stdin.write_all(launch.as_bytes()).unwrap();
    wait_for("both leftovers", || {
        stage.path("work/ready").exists() && alive(&nap) && alive(&stubborn)
    });
    fs::write(stage.path("work/seen"), "").unwrap();
    let ended = guard.wait().unwrap();
    assert!(!alive(&nap) && !alive(&stubborn));
    assert_eq!(ended.code(), Some(0), "the agent's own code");
}

/// Not a test. The Host in the tests below, which kill it.
#[test]
#[ignore = "started by other tests"]
fn host_role() {
    let Ok(role) = env::var("HOST_ROLE") else {
        return;
    };
    let launch: Launch = serde_json::from_str(&env::var("HOST_LAUNCH").unwrap()).unwrap();
    let record = PathBuf::from(env::var("HOST_RECORD").unwrap());
    let waiting = Waiting::start(&guard(), &record.with_extension("guard")).unwrap();
    let recorded = serde_json::to_string(waiting.recorded()).unwrap();
    fs::write(record.with_extension("new"), recorded).unwrap();
    fs::rename(record.with_extension("new"), &record).unwrap();
    if role == "terminal" {
        // Otherwise the test would prove nothing.
        fs::File::open("/dev/tty").expect("this Host has a terminal");
    }
    if role == "before-go" {
        sleep(60 * SECOND);
    }
    let adapter = StandIn {
        model: None,
        program: "/".into(),
        args: Vec::new(),
        script: "/".into(),
    };
    let (_run, events) = waiting.go(&launch, adapter.reader()).unwrap();
    for _ in events {}
    sleep(60 * SECOND);
}

struct Host {
    child: Child,
    recorded: Recorded,
}

impl Host {
    fn start(role: &str, launch: &Launch, record: &Path) -> Self {
        Self::by(
            &mut Command::new(env::current_exe().unwrap()),
            role,
            launch,
            record,
        )
    }

    /// In a terminal of its own, as the owner starts Orchard.
    fn in_terminal(launch: &Launch, record: &Path) -> Self {
        let own = env::current_exe().unwrap();
        let own = own.to_str().unwrap();
        let mut script = Command::new("/usr/bin/script");
        if cfg!(target_os = "macos") {
            script.args(["-q", "/dev/null", own]);
        } else {
            // All that follows are arguments of `sh`.
            let line = format!("exec '{own}' host_role --exact --ignored --nocapture");
            script.args(["-q", "-c", &line, "/dev/null"]);
        }
        Self::by(script.stdin(Stdio::null()), "terminal", launch, record)
    }

    fn by(host: &mut Command, role: &str, launch: &Launch, record: &Path) -> Self {
        if role != "terminal" || cfg!(target_os = "macos") {
            host.args(["host_role", "--exact", "--ignored", "--nocapture"]);
        }
        let child = host
            .env("HOST_ROLE", role)
            .env("HOST_LAUNCH", serde_json::to_string(launch).unwrap())
            .env("HOST_RECORD", record)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        wait_for("the Host records the guard", || record.exists());
        let recorded = serde_json::from_slice(&fs::read(record).unwrap()).unwrap();
        Self { child, recorded }
    }

    /// The hardest way to die: nothing of the Host's own can run.
    fn kill(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

impl Drop for Host {
    /// A test that fails leaves nothing.
    fn drop(&mut self) {
        let _ = (self.child.kill(), self.child.wait());
    }
}

/// A program in the terminal of the owner could type a command there. It ends all the same if the
/// terminal goes.
#[test]
fn an_agent_has_no_terminal_and_ends_with_the_one_of_its_host() {
    let stage = Stage::new();
    let (_, mut launch) = stage.prepare("");
    let tries = "(exec 3<>/dev/tty) 2>/dev/null && echo open >new || echo closed >new
        mv new terminal; exec /bin/sleep 60";
    launch.program = "/bin/sh".into();
    launch.args = vec!["-c".into(), tries.into()];
    let mut host = Host::in_terminal(&launch, &stage.path("record"));
    let said = stage.path("work/terminal");
    wait_for("the agent looks for a terminal", || said.exists());
    assert_eq!(fs::read_to_string(said).unwrap(), "closed\n");
    assert_eq!(host.recorded.state().unwrap(), State::Running);
    host.kill();
    wait_for("the group ends", || {
        host.recorded.state().unwrap() == State::Gone
    });
}

#[test]
fn a_host_killed_before_go_starts_nothing() {
    let stage = Stage::new();
    let (_, launch) = stage.prepare("write started.txt x\nhang");
    let mut host = Host::start("before-go", &launch, &stage.path("record"));
    host.kill();
    wait_for("the guard ends", || {
        host.recorded.state().unwrap() == State::Gone
    });
    assert!(!stage.path("work/started.txt").exists());
}

#[test]
fn a_host_that_dies_while_saying_go_starts_nothing() {
    let stage = Stage::new();
    let (_, launch) = stage.prepare("write started.txt x\nfinish");
    let line = serde_json::to_string(&launch).unwrap();
    // The whole message without its end, and half of it.
    for sent in [&line[..], &line[..line.len() / 2]] {
        let mut child = Command::new(guard().program)
            .arg(stage.path("guard"))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(sent.as_bytes()).unwrap();
        drop(stdin);
        assert!(child.wait().unwrap().success());
        assert!(!stage.path("work/started.txt").exists());
    }
}

#[test]
fn a_host_killed_while_an_agent_works_takes_the_agent_with_it() {
    let stage = Stage::new();
    let (_, launch) = stage.prepare(&format!("leave {}\nwrite started.txt x\nhang", nap(7606)));
    let mut host = Host::start("run", &launch, &stage.path("record"));
    wait_for("the agent starts", || {
        stage.path("work/started.txt").exists()
    });
    assert_eq!(host.recorded.state().unwrap(), State::Running);
    host.kill();
    wait_for("the group ends", || {
        host.recorded.state().unwrap() == State::Gone
    });
    assert!(!alive(&nap(7606)));
}

#[test]
fn a_host_killed_with_a_stubborn_agent_still_ends_it() {
    let stage = Stage::new();
    let (_, launch) = stage.prepare("ignore-signals\nwrite started.txt x\nhang");
    let mut host = Host::start("run", &launch, &stage.path("record"));
    wait_for("the agent starts", || {
        stage.path("work/started.txt").exists()
    });
    host.kill();
    let record = stage.path("record.guard");
    let stopped = stop_guarded(&host.recorded, &record, &[], SECOND).unwrap();
    assert!(stopped.confirmed, "{stopped:?}");
    assert_eq!(host.recorded.state().unwrap(), State::Gone);
}

#[test]
fn a_dropped_run_is_stopped() {
    let stage = Stage::new();
    let (run, events) = stage.start("say Here\nhang");
    until(&events, "Here");
    let recorded = run.recorded().clone();
    drop((run, events));
    wait_for("the group ends", || {
        recorded.state().unwrap() == State::Gone
    });
}

#[test]
fn the_token_is_private_and_nowhere_else() {
    use std::os::unix::fs::PermissionsExt;
    let stage = Stage::new();
    let run = RunFolder::open(&stage.path("private"), &Name::new("run-9").unwrap()).unwrap();
    let token = run.write_token("a-secret-token").unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&token), 0o600);
    for folder in [token.parent().unwrap(), run.path(), &stage.path("private")] {
        assert_eq!(mode(folder), 0o700);
    }
    run.write_token("another").unwrap();
    assert_eq!(fs::read_to_string(&token).unwrap(), "another");
}

/// Cargo removes a program and puts it there again while other tests start it.
#[test]
fn a_test_keeps_its_program_when_cargo_replaces_it() {
    // Where Cargo puts its programs. A link cannot lead to another file system, as `/tmp` can be.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let program = dir.path().join("a-tool");
    let there = |text: &str| {
        fs::write(dir.path().join("new"), text).unwrap();
        fs::rename(dir.path().join("new"), &program).unwrap();
    };
    let mine = std::thread::scope(|scope| {
        scope.spawn(|| {
            sleep(SECOND / 5);
            there("mine");
        });
        own(program.to_str().unwrap())
    });
    fs::remove_file(&program).unwrap();
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
    there("of another build");
    assert_eq!(own(program.to_str().unwrap()), mine);
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");

    // What a test that ended left goes away. What another still uses stays.
    let all = dir.path().join("all");
    let (ended, lock) = own_program::folder(&all).unwrap();
    drop(lock);
    let (used, _lock) = own_program::folder(&all).unwrap();
    assert!(!ended.exists());
    let (_, _another) = own_program::folder(&all).unwrap();
    assert!(used.exists());
}

/// Other threads start programs all the time meanwhile, and each of them has open what this process
/// has open, until it runs. A long `PATH` makes that last, and a long text makes the writing last.
#[test]
#[cfg(target_os = "linux")]
fn a_program_that_a_test_wrote_starts_also_while_others_start() {
    use std::sync::atomic::{AtomicBool, Ordering};

    use common::written_program::write_program;

    /// Also if this test fails, or the others would go on for ever.
    struct Enough<'a>(&'a AtomicBool);
    impl Drop for Enough<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("program");
    let text = format!("#!/bin/sh\nexit 0\n{}", "#".repeat(4 << 20));
    let path = "/none:".repeat(15_000) + "/usr/bin:/bin";
    let enough = AtomicBool::new(false);
    std::thread::scope(|all| {
        let _enough = Enough(&enough);
        for _ in 0..4 {
            all.spawn(|| {
                while !enough.load(Ordering::Relaxed) {
                    let started = Command::new("true").env("PATH", &path).status();
                    assert!(started.unwrap().success());
                }
            });
        }
        for _ in 0..20 {
            write_program(&program, &text);
            let started = Command::new(&program).status();
            assert!(started.expect("it starts").success());
        }
    });
}
