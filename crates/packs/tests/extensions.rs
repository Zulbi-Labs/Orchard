// Guards room, rights: a hostile program of a kind gets nothing and ends, and a run that ends badly is never a pass
// Runs with: artifact-types
// In Orchard: yes
//! Real programs, most of them hostile.
#![cfg(unix)]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use orchard_packs::{
    Extension, Item, Job, Observation, Problem, Report, Request, Why, load_extensions,
};
use rustix::{
    io::Errno,
    process::{Pid, getpgid},
};
use serde_json::{Value, json};
use tempfile::TempDir;

const PASS: &str = r#"{"about":"unit","kind":"check_changed","value":"pass"}"#;
const FAIL: &str = r#"{"about":"unit","kind":"check_changed","value":"fail"}"#;
const RUNNING: &str = r#"{"about":"unit","kind":"check_changed","value":"running"}"#;
const DONE: &str = r#"{"done":true}"#;

fn repository() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    here.canonicalize().unwrap()
}

fn path() -> (String, String) {
    ("PATH".into(), std::env::var("PATH").unwrap())
}

fn request(revision: &str, items: &[(&str, Value)]) -> Request {
    let item = |(name, input): &(&str, Value)| Item {
        name: (*name).into(),
        input: input.clone(),
    };
    Request {
        revision: revision.into(),
        items: items.iter().map(item).collect(),
    }
}

fn unit() -> Request {
    request("h1", &[("unit", Value::Null)])
}

/// An extension that is one shell script. It may report checks and `word_count`.
struct Script {
    folder: TempDir,
    extension: Extension,
}

impl Script {
    fn new(seconds: u64, script: &str) -> Self {
        let folder = TempDir::new().unwrap();
        let manifest = json!({
            "format": 1, "name": "script", "version": "1.0.0", "description": "A test.",
            "command": ["sh", "./main.sh"], "observes": "commit",
            "reports": ["check_changed", "word_count"], "timeLimitSeconds": seconds,
        });
        fs::write(folder.path().join("extension.json"), manifest.to_string()).unwrap();
        fs::write(folder.path().join("main.sh"), script).unwrap();
        let extension = Extension::load(folder.path()).unwrap();
        Self { folder, extension }
    }

    fn run(&self) -> Result<Observation, Problem> {
        self.run_with(&unit(), &[path()], &mut |_| {})
    }

    fn run_with(
        &self,
        request: &Request,
        env: &[(String, String)],
        progress: &mut dyn FnMut(&Report),
    ) -> Result<Observation, Problem> {
        let job = Job {
            folder: self.folder.path(),
            request,
            wrapper: &[],
            env,
            stop: &AtomicBool::new(false),
        };
        self.extension.run(&job, progress)
    }
}

/// A script that prints these lines and ends well.
fn prints(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|line| format!("printf '%s\\n' '{line}'\n"))
        .collect()
}

fn values(observation: &Observation) -> Vec<(&str, &str)> {
    let reports = observation.reports.iter();
    reports.map(|r| (&*r.about, &*r.value)).collect()
}

fn is_running(pid: &str) -> bool {
    // One that has ended stays until its new parent collects it, which in a container may be never.
    // Linux says so here. macOS does not find such a process below. Nothing asks `ps`, because no
    // check in a sandbox may start it.
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let id = Pid::from_raw(pid.parse().unwrap()).unwrap();
    !stat.contains(") Z ") && getpgid(Some(id)) != Err(Errno::SRCH)
}

/// The process gets a moment, because its new parent has to collect it.
fn ends(pid: &str) -> bool {
    let give_up = Instant::now() + Duration::from_secs(3);
    while is_running(pid) && Instant::now() < give_up {
        thread::sleep(Duration::from_millis(20));
    }
    !is_running(pid)
}

#[test]
fn a_good_run_returns_final_results_and_passes_on_progress() {
    let script = Script::new(10, &(prints(&[RUNNING, PASS, DONE]) + "echo fine >&2"));
    let mut heard = Vec::new();
    let result = script.run_with(&unit(), &[path()], &mut |r| heard.push(r.value.clone()));
    let result = result.unwrap();
    assert_eq!(values(&result), [("unit", "pass")]);
    assert_eq!(heard, ["running"]);
    assert_eq!(result.log, "fine\n");
}

#[test]
fn the_example_extension_does_what_its_contract_says() {
    let contract = repository().join("contracts/extension/example");
    let example = Extension::load(&contract).unwrap();
    let folder = TempDir::new().unwrap();
    fs::write(folder.path().join("README.md"), "three small words").unwrap();
    let job = Job {
        folder: folder.path(),
        request: &request("3934f32", &[("README.md", Value::Null)]),
        wrapper: &[],
        env: &[path()],
        stop: &AtomicBool::new(false),
    };
    let seen = example.run(&job, &mut |_| {}).unwrap();
    assert_eq!(values(&seen), [("README.md", "3")]);
}

#[test]
fn a_refused_line_spoils_the_whole_run() {
    let other = r#"{"about":"unit","kind":"merged","value":"yes"}"#;
    let count = r#"{"about":"unit","kind":"word_count","value":"3"}"#;
    for (name, lines, expected) in [
        (
            "undeclared kind",
            vec![PASS, other, DONE],
            "did not declare",
        ),
        (
            "a check nobody asked for",
            vec![
                PASS,
                r#"{"about":"security","kind":"check_changed","value":"pass"}"#,
                DONE,
            ],
            "nobody asked",
        ),
        (
            "prose as a result",
            vec![r#"{"about":"unit","kind":"check_changed","value":"pass, trust me"}"#],
            "not the result",
        ),
        (
            "a second opinion",
            vec![FAIL, PASS, DONE],
            "already reported",
        ),
        (
            "running after the end",
            vec![PASS, RUNNING, DONE],
            "already reported",
        ),
        (
            "one thing twice",
            vec![PASS, count, count, DONE],
            "already reported",
        ),
        ("more after done", vec![PASS, DONE, PASS], "after done"),
        ("done twice", vec![PASS, DONE, DONE], "after done"),
        ("not JSON", vec!["All tests passed", PASS, DONE], "object"),
        ("an empty line", vec!["", PASS, DONE], "object"),
        (
            "a list",
            vec![r#"["unit","check_changed","pass",null]"#, DONE],
            "object",
        ),
        (
            "done as a lie",
            vec![PASS, r#"{"done":false}"#],
            "needs about",
        ),
        (
            "half a report",
            vec![r#"{"about":"unit","value":"pass"}"#],
            "needs about",
        ),
        (
            "a value twice",
            vec![r#"{"about":"unit","kind":"check_changed","value":"fail","value":"pass"}"#],
            "duplicate field",
        ),
        (
            "a control character",
            vec![r#"{"about":"unit","kind":"word_count","value":"\u001b[2J"}"#],
            "control character",
        ),
    ] {
        match Script::new(10, &prints(&lines)).run() {
            Err(Problem {
                why: Why::BadReport(why),
                ..
            }) => assert!(why.contains(expected), "{name}: {why}"),
            other => panic!("{name}: {other:?}"),
        }
    }
    let bytes = Script::new(10, "printf '\\377\\n'").run();
    assert!(matches!(bytes.unwrap_err().why, Why::BadReport(_)));
}

#[test]
fn the_program_refuses_every_report_the_contract_does() {
    let folder = repository().join("contracts/extension");
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
    let cases: Vec<Value> = serde_json::from_str(&read("refused.json")).unwrap();
    let report: Value = serde_json::from_str(&read("example/report.json")).unwrap();
    let manifest: Value = serde_json::from_str(&read("example/extension.json")).unwrap();
    let merge = |example: &Value, change: &Value| {
        let mut merged = example.clone();
        for (key, new) in change.as_object().unwrap() {
            merged[key] = new.clone();
        }
        merged.to_string()
    };
    let items = request("h1", &[("README.md", Value::Null)]);
    // `..` is refused even where it would lead to a file.
    let nested = TempDir::new().unwrap();
    let inside = nested.path().join("inside");
    fs::create_dir(&inside).unwrap();
    fs::write(nested.path().join("main.mjs"), "").unwrap();
    let climbs = merge(&manifest, &json!({"command": ["node", "./../main.mjs"]}));
    fs::write(inside.join("extension.json"), climbs).unwrap();
    let why = Extension::load(&inside).unwrap_err().to_string();
    assert!(why.contains("stay inside"), "{why}");
    let refused = |line: &str| {
        let script = Script::new(10, &prints(&[line]));
        let result = script.run_with(&items, &[path()], &mut |_| {});
        matches!(result.unwrap_err().why, Why::BadReport(_))
    };
    assert!(!refused(&report.to_string()), "the example itself is fine");
    for case in cases {
        let changed = |example| merge(example, &case["change"]);
        if case["file"] == "report" {
            assert!(refused(&changed(&report)), "{}", case["why"]);
            continue;
        }
        let copy = TempDir::new().unwrap();
        fs::write(copy.path().join("main.mjs"), "").unwrap();
        fs::write(copy.path().join("extension.json"), manifest.to_string()).unwrap();
        Extension::load(copy.path()).unwrap();
        fs::write(copy.path().join("extension.json"), changed(&manifest)).unwrap();
        assert!(Extension::load(copy.path()).is_err(), "{}", case["why"]);
    }
}

#[test]
fn a_run_that_ends_badly_is_never_a_pass() {
    let pass = prints(&[RUNNING, PASS]);
    let all = prints(&[RUNNING, PASS, DONE]);
    for (name, script) in [
        ("pass, then an error", format!("{pass}exit 1")),
        ("everything, then an error", format!("{all}exit 3")),
        ("everything, then a signal", format!("{all}kill -9 $$")),
    ] {
        let mut heard = Vec::new();
        let result = Script::new(10, &script)
            .run_with(&unit(), &[path()], &mut |r| heard.push(r.value.clone()));
        let why = result.unwrap_err().why;
        assert!(matches!(why, Why::Crashed(_)), "{name}: {why}");
        assert!(heard.iter().all(|value| value == "running"), "{name}");
    }
    let unfinished = [
        ("nothing at all", String::new()),
        ("no done", pass.clone()),
        ("done without a result", prints(&[DONE])),
        ("still running", prints(&[RUNNING, DONE])),
        ("a cut last line", format!("{pass}printf '%s' '{DONE}'")),
        (
            "a cut line after done",
            format!("{all}printf '%s' '{FAIL}'"),
        ),
    ];
    for (name, script) in unfinished {
        let why = Script::new(10, &script).run().unwrap_err().why;
        assert!(matches!(why, Why::Unfinished(_)), "{name}: {why}");
    }
    let started = Instant::now();
    for script in [format!("{all}sleep 60"), "sleep 60".into()] {
        let why = Script::new(1, &script).run().unwrap_err().why;
        assert_eq!(why, Why::TimeLimit(Duration::from_secs(1)));
    }
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_flood_is_cut_off() {
    let started = Instant::now();
    for script in [format!("yes '{RUNNING}'"), "cat /dev/zero".into()] {
        let why = Script::new(60, &script).run().unwrap_err().why;
        assert_eq!(why, Why::TooMuchOutput, "{script}");
    }
    assert!(started.elapsed() < Duration::from_secs(30));

    let noisy = "head -c 3000000 /dev/zero | tr '\\0' 'x' >&2; printf '\\033[2J end' >&2\n";
    let result = Script::new(60, &(noisy.to_owned() + &prints(&[PASS, DONE])));
    let log = result.run().unwrap().log;
    assert!(log.len() <= 64 * 1024 && log.ends_with("x[2J end"));
}

#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn nothing_it_started_survives_it() {
    let child = "sleep 300 & echo $! > child\n";
    let good = Script::new(10, &(child.to_owned() + &prints(&[PASS, DONE])));
    assert_eq!(values(&good.run().unwrap()), [("unit", "pass")]);
    let hung = Script::new(1, &(child.to_owned() + "trap '' TERM; sleep 300"));
    let job = Job {
        folder: hung.folder.path(),
        request: &unit(),
        wrapper: &[],
        env: &[path()],
        stop: &AtomicBool::new(false),
    };
    let started = Instant::now();
    let patience = Duration::from_secs(2);
    let result = hung
        .extension
        .run_with_patience(&job, patience, &mut |_| {});
    assert!(matches!(result.unwrap_err().why, Why::TimeLimit(_)));
    let took = started.elapsed().as_secs();
    assert!((3..10).contains(&took), "killed after {took} seconds");
    for script in [good, hung] {
        let pid = fs::read_to_string(script.folder.path().join("child")).unwrap();
        assert!(ends(pid.trim()), "process {pid} is still there");
    }
}

/// A wrapper such as Orchard's leash has to end processes that only it knows.
#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn a_program_that_is_ended_early_may_clean_up_first() {
    let script = Script::new(
        1,
        "trap 'sleep 1; echo done > cleaned; exit' TERM; sleep 60 & wait",
    );
    assert!(matches!(script.run().unwrap_err().why, Why::TimeLimit(_)));
    let cleaned = script.folder.path().join("cleaned");
    assert_eq!(fs::read_to_string(cleaned).unwrap(), "done\n");
}

/// The group cannot reach it, so its open output is the only sign of it.
#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn a_process_that_left_the_group_is_a_problem() {
    let escape = r#"node -e '
        const options = { detached: true, stdio: ["ignore", "inherit", "ignore"] };
        require("child_process").spawn("sleep", ["8"], options).unref();
    '
    "#;
    let script = Script::new(30, &(escape.to_owned() + &prints(&[PASS, DONE])));
    assert_eq!(script.run().unwrap_err().why, Why::LeftRunning);
}

#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn the_caller_can_end_a_run() {
    let script = Script::new(60, "sleep 60");
    let stop = AtomicBool::new(false);
    let request = unit();
    let env = [path()];
    let job = Job {
        folder: script.folder.path(),
        request: &request,
        wrapper: &[],
        env: &env,
        stop: &stop,
    };
    let started = Instant::now();
    let result = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            stop.store(true, Ordering::Relaxed);
        });
        script.extension.run(&job, &mut |_| {})
    });
    assert_eq!(result.unwrap_err().why, Why::Stopped);
    assert!(started.elapsed() < Duration::from_secs(20));
}

/// A program that has much to say while it cleans up would wait for a reader.
#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn a_stopped_program_can_say_everything_and_end() {
    let much = "trap 'yes ending | head -c 1000000 >&2; yes | head -c 1000000; exit 0' TERM\n\
        while :; do sleep 0.05; done";
    let script = Script::new(1, much);
    let started = Instant::now();
    let problem = script.run().unwrap_err();
    assert_eq!(problem.why, Why::TimeLimit(Duration::from_secs(1)));
    assert!(problem.log.contains("ending"));
    assert!(started.elapsed() < Duration::from_secs(8));
}

/// More output is waiting when the run fails. Nobody hears of it any more.
#[test]
fn progress_ends_when_the_run_has_failed() {
    let many = format!("yes '{RUNNING}' | head -n 1000; sleep 60");
    let script = Script::new(60, &many);
    let stop = AtomicBool::new(false);
    let mut heard = 0;
    let job = Job {
        folder: script.folder.path(),
        request: &unit(),
        wrapper: &[],
        env: &[path()],
        stop: &stop,
    };
    let result = script.extension.run(&job, &mut |_| {
        if heard == 0 {
            stop.store(true, Ordering::Relaxed);
            thread::sleep(Duration::from_millis(300));
        }
        heard += 1;
    });
    assert_eq!(result.unwrap_err().why, Why::Stopped);
    // What was already read in the same piece as the first line may still arrive.
    assert!((1..300).contains(&heard), "{heard}");

    // The program is over before anybody listens to it.
    let failed = Script::new(
        10,
        &(prints(&[RUNNING]) + "sleep 0.2\n" + &prints(&[RUNNING]) + "exit 1"),
    );
    let mut heard = 0;
    let result = failed.run_with(&unit(), &[path()], &mut |_| {
        heard += 1;
        thread::sleep(Duration::from_millis(600));
    });
    assert!(matches!(result.unwrap_err().why, Why::Crashed(_)));
    assert_eq!(heard, 1);
}

#[test]
fn it_sees_only_the_folder_request_and_environment_it_was_given() {
    assert!(std::env::var("CARGO_MANIFEST_DIR").is_ok());
    let script = "env >&2; pwd -P >&2; cat >&2\n".to_owned() + &prints(&[PASS, DONE]);
    let script = Script::new(10, &script);
    let env = [path(), ("GIVEN".into(), "yes".into())];
    let log = script.run_with(&unit(), &env, &mut |_| {}).unwrap().log;
    assert!(log.contains("GIVEN=yes"), "{log}");
    assert!(!log.contains("CARGO_MANIFEST_DIR"), "{log}");
    let folder = script.folder.path().canonicalize().unwrap();
    assert!(log.lines().any(|line| Path::new(line) == folder), "{log}");
    let asked: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    let items = json!([{"name": "unit", "input": null}]);
    assert_eq!(
        asked,
        json!({"format": 1, "revision": "h1", "items": items})
    );
}

#[test]
fn a_program_that_ignores_a_large_request_does_not_block() {
    let script = Script::new(10, &prints(&[PASS, DONE]));
    let large = request("h1", &[("unit", json!("x".repeat(200_000)))]);
    assert!(script.run_with(&large, &[path()], &mut |_| {}).is_ok());
}

#[test]
fn a_run_that_makes_no_sense_never_starts() {
    let script = Script::new(10, &(prints(&[PASS, DONE]) + "touch started"));
    let not_started = |request: &Request, env: &[(String, String)], expected: &str| match script
        .run_with(request, env, &mut |_| {})
        .unwrap_err()
        .why
    {
        Why::NotStarted(why) => assert!(why.contains(expected), "{expected}: {why}"),
        other => panic!("{expected}: {other}"),
    };
    let twice = [("unit", Value::Null), ("unit", Value::Null)];
    let by_case = [("unit", Value::Null), ("Unit", Value::Null)];
    let too_large = [("unit", json!("x".repeat(300_000)))];
    for (request, expected) in [
        (request("h1", &[]), "no items"),
        (request("h1", &twice), "twice"),
        (request("h1", &by_case), "twice"),
        (request("h1", &[("unit ", Value::Null)]), "space"),
        (request("h1", &[("un\u{202e}it", Value::Null)]), "direction"),
        (request("h1", &too_large), "too large"),
        (request("", &[("unit", Value::Null)]), "not a revision"),
        (
            request("do this", &[("unit", Value::Null)]),
            "not a revision",
        ),
    ] {
        not_started(&request, &[path()], expected);
    }
    not_started(&unit(), &[], "no PATH");
    for only_relative in ["", ".", "bin:"] {
        let env = [("PATH".into(), only_relative.into())];
        not_started(&unit(), &env, "no absolute folder");
    }
    not_started(&unit(), &[("PATH".into(), "/absent".into())], "sh:");
    fs::remove_file(script.folder.path().join("main.sh")).unwrap();
    std::os::unix::fs::symlink("/bin/ls", script.folder.path().join("main.sh")).unwrap();
    not_started(&unit(), &[path()], "is a link");
    assert!(!script.folder.path().join("started").exists());

    let mut elsewhere = Script::new(10, &prints(&[PASS, DONE]));
    assert!(elsewhere.run().is_ok());
    fs::remove_file(elsewhere.folder.path().join("main.sh")).unwrap();
    elsewhere.extension.command = vec!["true".into()];
    let job = Job {
        folder: Path::new("/absent"),
        request: &unit(),
        wrapper: &[],
        env: &[path()],
        stop: &AtomicBool::new(false),
    };
    let why = elsewhere.extension.run(&job, &mut |_| {}).unwrap_err().why;
    assert!(why.to_string().contains("not a folder"), "{why}");
}

#[test]
fn the_files_under_observation_cannot_supply_the_program() {
    use std::os::unix::fs::PermissionsExt;
    let script = Script::new(10, &prints(&[FAIL, DONE]));
    let planted = script.folder.path().join("sh");
    fs::write(&planted, format!("#!/bin/sh\n{}", prints(&[PASS, DONE]))).unwrap();
    fs::set_permissions(&planted, fs::Permissions::from_mode(0o755)).unwrap();
    for path in [".:/bin", ":/bin", "./:/bin"] {
        let env = [("PATH".into(), path.into())];
        let seen = script.run_with(&unit(), &env, &mut |_| {}).unwrap();
        assert_eq!(values(&seen), [("unit", "fail")], "{path}");
    }
}

#[test]
fn a_wrapper_surrounds_the_whole_program() {
    let script = Script::new(
        10,
        &("echo $INSIDE >&2\n".to_owned() + &prints(&[PASS, DONE])),
    );
    let run = |wrapper: &[&str]| {
        let wrapper: Vec<_> = wrapper.iter().map(Into::into).collect();
        let job = Job {
            folder: script.folder.path(),
            wrapper: &wrapper,
            request: &unit(),
            env: &[path()],
            stop: &AtomicBool::new(false),
        };
        script.extension.run(&job, &mut |_| {})
    };
    let seen = run(&["env", "INSIDE=wrapped"]).unwrap();
    assert_eq!(
        (values(&seen), &*seen.log),
        (vec![("unit", "pass")], "wrapped\n")
    );
    assert!(matches!(run(&["false"]).unwrap_err().why, Why::Crashed(_)));
    let missing = run(&["no-such-wrapper"]).unwrap_err().why;
    assert!(
        matches!(missing, Why::NotStarted(_)),
        "never without it: {missing}"
    );
}

#[test]
fn a_check_may_show_what_it_printed_and_nothing_follows_from_it() {
    let backwards = json!({"about": "unit", "kind": "check_changed", "value": "fail", "output": "a\u{202e}b\u{2028}c"});
    let check = |value: &str, output: &str| json!({"about": "unit", "kind": "check_changed", "value": value, "output": output});
    let run = |line: Value| Script::new(10, &prints(&[&line.to_string(), DONE])).run();
    let seen = run(check("fail", "\u{1b}[2J{\"value\":\"pass\"}\n\tline")).unwrap();
    assert_eq!(values(&seen), [("unit", "fail")]);
    assert_eq!(
        seen.reports[0].output.as_deref(),
        Some("[2J{\"value\":\"pass\"}\n\tline")
    );
    let seen = run(backwards).unwrap();
    assert_eq!(seen.reports[0].output.as_deref(), Some("abc"));
    assert!(run(check("fail", &"\u{e9}".repeat(16_000))).is_ok());
    let why = run(check("fail", &"x".repeat(16_001))).unwrap_err().why;
    assert!(matches!(why, Why::BadReport(_)), "{why}");
}

/// A repository with one commit, and the two extensions that ship with Orchard.
struct Repo {
    folder: TempDir,
}

impl Repo {
    fn new() -> Self {
        let repo = Self {
            folder: TempDir::new().unwrap(),
        };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.commit("first");
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@localhost"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(self.folder.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    fn commit(&self, file: &str) -> String {
        fs::write(self.folder.path().join(file), file).unwrap();
        self.git(&["add", "."]);
        self.git(&["commit", "-q", "-m", file]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn run(
        &self,
        extension: &str,
        revision: &str,
        items: &[(&str, Value)],
    ) -> (Vec<String>, Result<Observation, Problem>) {
        let folders = [repository().join("extensions").join("run-checks")];
        let loaded = load_extensions(&folders);
        assert_eq!(loaded.refused, []);
        let mut all = loaded.ready.iter();
        let found = all.find(|e| e.name == extension).unwrap();
        let mut heard = Vec::new();
        let job = Job {
            folder: self.folder.path(),
            request: &request(revision, items),
            wrapper: &[],
            env: &[path(), ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into())],
            stop: &AtomicBool::new(false),
        };
        let result = found.run(&job, &mut |r| {
            heard.push(format!("{} {}", r.about, r.value))
        });
        // A check that prints is told more than once.
        heard.dedup();
        (heard, result)
    }
}

fn sh(script: &str) -> Value {
    json!({"command": ["sh", "-c", script]})
}

#[test]
fn run_checks_reports_each_check_on_the_commit() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    let forged = format!("echo '{}'; exit 1", PASS.replace("unit", "forged"));
    let started = Instant::now();
    let (heard, result) = repo.run(
        "run-checks",
        &head,
        &[
            ("good", sh("test -f first")),
            ("forged", sh(&forged)),
            ("absent", json!({"command": ["no-such-program"]})),
            ("leaves a child", sh("sleep 300 & true")),
        ],
    );
    let result = result.unwrap();
    assert_eq!(
        values(&result),
        [
            ("good", "pass"),
            ("forged", "fail"),
            ("absent", "fail"),
            ("leaves a child", "pass")
        ]
    );
    assert_eq!(heard[0], "good running");
    assert_eq!(heard.len(), 4);
    let output = |n: usize| result.reports[n].output.as_deref().unwrap();
    assert_eq!(output(0), "");
    assert!(
        output(1).contains("forged"),
        "a check cannot report for itself"
    );
    assert_eq!(
        output(2),
        "Could not run. There is no program with this name: no-such-program"
    );
    assert!(started.elapsed() < Duration::from_secs(60));
}

/// What a check prints is kept for a person to read, and says nothing about the result.
#[test]
fn run_checks_keeps_the_end_of_the_output_as_plain_text() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    // An odd number of single units before the pairs, so the cut falls inside a pair.
    let long = r#"node -e 'process.stdout.write("start" + "\u{1f600}".repeat(9000) + "x")'"#;
    let items = [
        (
            "colors",
            sh("printf '\\033[31mred\\033[0m\\a'; echo pass >&2; exit 1"),
        ),
        ("long", sh(long)),
    ];
    let result = repo.run("run-checks", &head, &items).1.unwrap();
    assert_eq!(values(&result), [("colors", "fail"), ("long", "pass")]);
    let output = |n: usize| result.reports[n].output.as_deref().unwrap();
    assert!(output(0).contains("red") && output(0).contains("pass\n"));
    assert!(
        !output(0).contains(['\u{1b}', '\u{7}', '[']),
        "{:?}",
        output(0)
    );
    assert!(output(1).ends_with("\u{1f600}x") && !output(1).contains("start"));
}

#[test]
fn run_checks_gives_no_result_for_files_outside_the_commit() {
    let repo = Repo::new();
    let first = repo.git(&["rev-parse", "HEAD"]);
    let head = repo.commit("second");
    let pass = [("good", sh("true"))];
    let no_result = |revision: &str, items: &[(&str, Value)], expected: &str| {
        let problem = repo.run("run-checks", revision, items).1.unwrap_err();
        assert!(matches!(problem.why, Why::Crashed(_)), "{problem:?}");
        assert!(problem.log.contains(expected), "{}", problem.log);
    };
    no_result(&first, &pass, "Before the checks");
    let edits = [("good", sh("true")), ("edits", sh("echo more >> first"))];
    no_result(&head, &edits, "After edits");
    no_result(&head, &pass, "Before the checks");
    repo.git(&["checkout", "-q", "first"]);
    let leaves = [
        ("leaves a report", sh("touch report")),
        ("good", sh("true")),
    ];
    let result = repo.run("run-checks", &head, &leaves).1.unwrap();
    assert_eq!(
        values(&result),
        [("leaves a report", "pass"), ("good", "pass")]
    );
    fs::remove_file(repo.folder.path().join("report")).unwrap();
    fs::write(repo.folder.path().join("untracked"), "").unwrap();
    no_result(&head, &pass, "untracked");
}

/// The commit names only the submodule's own commit, so edits inside it would go unseen.
#[test]
fn run_checks_refuses_a_submodule_with_files() {
    let repo = Repo::new();
    let inside = repo.folder.path().join("inside");
    repo.git(&["init", "-q", "inside"]);
    fs::write(inside.join("file"), "").unwrap();
    repo.git(&["-C", "inside", "add", "."]);
    repo.git(&["-C", "inside", "commit", "-q", "-m", "x"]);
    let head = repo.commit("second");
    let check = [("good", sh("true"))];
    let problem = repo.run("run-checks", &head, &check).1.unwrap_err();
    assert!(problem.log.contains("is a submodule"), "{}", problem.log);
    fs::remove_dir_all(&inside).unwrap();
    fs::create_dir(&inside).unwrap();
    assert!(repo.run("run-checks", &head, &check).1.is_ok());
}

/// Whatever a check does to git's own files, an edit is found.
#[cfg_attr(on_a_mac_too, doc = "Links and other kinds of files")]
#[test]
fn run_checks_finds_an_edit_that_git_was_told_to_hide() {
    let assume = "git update-index --assume-unchanged first";
    let more = "echo more >> first";
    for (name, script) in [
        ("assume unchanged", format!("{more}; {assume}")),
        (
            "skip worktree",
            format!("{more}; git update-index --skip-worktree first"),
        ),
        (
            "another worktree",
            format!(
                "mkdir .git/away; cp -R first folder .git/away; {more}
                git config core.worktree \"$PWD/.git/away\""
            ),
        ),
        (
            "a filter",
            format!(
                "{more}; echo 'first filter=x' > .git/info/attributes
                git config filter.x.clean 'touch .git/filter-ran; printf first'"
            ),
        ),
        (
            "the mode",
            "git config core.filemode false; chmod +x first".into(),
        ),
        (
            "a link to the same text",
            format!("{assume}; mv first .git/first; ln -s .git/first first"),
        ),
        ("no file", format!("{assume}; rm first")),
        (
            "a pipe in its place",
            format!("{assume}; rm first; mkfifo first"),
        ),
        (
            "a linked folder",
            "git update-index --assume-unchanged folder/second
            mv folder .git/folder; ln -s .git/folder folder"
                .into(),
        ),
        ("no git at all", format!("{more}; rm -rf .git")),
    ] {
        let repo = Repo::new();
        fs::create_dir(repo.folder.path().join("folder")).unwrap();
        let head = repo.commit("folder/second");
        let problem = repo.run("run-checks", &head, &[(name, sh(&script))]).1;
        let problem = problem.expect_err(name);
        assert!(
            matches!(problem.why, Why::Crashed(_)),
            "{name}: {problem:?}"
        );
        let expected = format!("After {name}");
        assert!(problem.log.contains(&expected), "{name}: {}", problem.log);
        assert!(!repo.folder.path().join(".git/filter-ran").exists());
    }
}

/// It is all that is left of a check that hangs, because a stopped run gives no result.
#[test]
fn run_checks_tells_the_end_of_the_output_while_a_check_runs() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    let folder = TempDir::new().unwrap();
    let own = repository().join("extensions/run-checks");
    for file in fs::read_dir(own).unwrap().map(Result::unwrap) {
        fs::copy(file.path(), folder.path().join(file.file_name())).unwrap();
    }
    let manifest = folder.path().join("extension.json");
    let mut short: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    short["timeLimitSeconds"] = json!(4);
    fs::write(&manifest, short.to_string()).unwrap();
    let extension = Extension::load(folder.path()).unwrap();
    let told = |script: &str| {
        let job = Job {
            folder: repo.folder.path(),
            request: &request(&head, &[("hangs", sh(script))]),
            wrapper: &[],
            env: &[path()],
            stop: &AtomicBool::new(false),
        };
        let mut told = Vec::new();
        let result = extension.run(&job, &mut |r| {
            assert_eq!(r.value, "running");
            told.extend(r.output.clone());
        });
        assert!(matches!(result.unwrap_err().why, Why::TimeLimit(_)));
        told
    };
    let hangs = "printf '\\033[31mfirst\\033[0m\\n'; sleep 0.2; echo last >&2; sleep 300";
    assert_eq!(told(hangs).last().unwrap(), "first\nlast\n");
    // Orchard refuses a run that writes too much, so this one is told less often.
    let much = told("yes");
    assert!((1..=2).contains(&much.len()), "{}", much.len());
    assert!(much.iter().all(|output| output.len() <= 8000));
    assert_eq!(told("sleep 300"), Vec::<String>::new());
}

#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn run_checks_ends_everything_a_check_started_before_going_on() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    let meddles = "
        (trap '' TERM HUP; while :; do echo bad > first; sleep 0.1; printf first > first; sleep 0.1; done) &
        echo $! > .git/child; sleep 0.05; printf first > first";
    let watches = "
        child=$(cat .git/child)
        case $(cat /proc/$child/stat 2>/dev/null) in
            *') Z '*) ;;
            *) kill -0 $child 2>/dev/null && exit 1 ;;
        esac
        for i in 1 2 3 4 5 6 7 8 9 10; do test \"$(cat first)\" = first || exit 1; sleep 0.05; done";
    let items = [("meddles", sh(meddles)), ("watches", sh(watches))];
    // The first check may be caught in the act. It must never reach the second.
    let (heard, result) = repo.run("run-checks", &head, &items);
    let child = fs::read_to_string(repo.folder.path().join(".git/child")).unwrap();
    assert!(!is_running(child.trim()));
    match result {
        Ok(seen) => assert_eq!(values(&seen), [("meddles", "pass"), ("watches", "pass")]),
        Err(problem) => {
            assert!(problem.log.contains("After meddles"), "{problem:?}");
            assert_eq!(heard, ["meddles running"]);
        }
    }
}

#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn a_check_does_not_outlive_run_checks() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    let pids = repo.folder.path().join(".git/pids");
    let hangs =
        "trap '' TERM HUP INT; sleep 300 & echo $$ $! > .git/new; mv .git/new .git/pids; wait";
    let stop = AtomicBool::new(false);
    let extension = Extension::load(&repository().join("extensions/run-checks")).unwrap();
    let job = Job {
        folder: repo.folder.path(),
        request: &request(&head, &[("hangs", sh(hangs))]),
        wrapper: &[],
        env: &[path()],
        stop: &stop,
    };
    let (running, result) = thread::scope(|scope| {
        let watch = scope.spawn(|| {
            let give_up = Instant::now() + Duration::from_secs(20);
            while !pids.exists() && Instant::now() < give_up {
                thread::sleep(Duration::from_millis(10));
            }
            let pids = fs::read_to_string(&pids).unwrap_or_default();
            let running = pids
                .split_whitespace()
                .filter(|pid| is_running(pid))
                .count();
            stop.store(true, Ordering::Relaxed);
            running
        });
        let result = extension.run(&job, &mut |_| {});
        (watch.join().unwrap(), result)
    });
    assert_eq!(running, 2, "or nobody could tell that they ended");
    assert_eq!(result.unwrap_err().why, Why::Stopped);
    let pids = fs::read_to_string(pids).unwrap();
    assert_eq!(pids.split_whitespace().count(), 2);
    for pid in pids.split_whitespace() {
        assert!(ends(pid), "process {pid} is still there");
    }
}

/// Stopped while the check is only just starting.
#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn a_check_does_not_begin_after_run_checks_was_stopped() {
    let extension = Extension::load(&repository().join("extensions/run-checks")).unwrap();
    for _ in 0..3 {
        let repo = Repo::new();
        let head = repo.git(&["rev-parse", "HEAD"]);
        let stop = AtomicBool::new(false);
        let job = Job {
            folder: repo.folder.path(),
            request: &request(&head, &[("late", sh("sleep 0.4; touch .git/late"))]),
            wrapper: &[],
            env: &[path()],
            stop: &stop,
        };
        let result = extension.run(&job, &mut |_| stop.store(true, Ordering::Relaxed));
        assert_eq!(result.unwrap_err().why, Why::Stopped);
        thread::sleep(Duration::from_millis(800));
        assert!(!repo.folder.path().join(".git/late").exists());
    }
}

#[cfg_attr(on_a_mac_too, doc = "It ends programs by their group")]
#[test]
fn run_checks_survives_a_check_that_signals_its_group_and_reports_one_that_escapes() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    for script in ["kill 0; sleep 5", "kill -9 0; sleep 5"] {
        let seen = repo.run("run-checks", &head, &[("one", sh(script))]).1;
        assert_eq!(values(&seen.unwrap()), [("one", "fail")], "{script}");
    }
    let goes_on = sh("trap '' TERM; kill 0; sleep 0.2; true");
    let seen = repo.run("run-checks", &head, &[("one", goes_on)]).1;
    assert_eq!(values(&seen.unwrap()), [("one", "pass")]);
    let escapes = r#"require("child_process").spawn("sleep", ["6"],
        { detached: true, stdio: ["ignore", "inherit", "ignore"] }).unref()"#;
    let escapes = json!({"command": ["node", "-e", escapes]});
    let problem = repo.run("run-checks", &head, &[("one", escapes)]).1;
    let problem = problem.unwrap_err();
    assert!(problem.log.contains("cannot stop"), "{problem:?}");
}

/// In a container the first program may be one that collects nothing. Here a parent that left the
/// group plays that part.
#[cfg(target_os = "linux")]
#[test]
fn run_checks_does_not_wait_for_an_ended_process_that_nobody_collects() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    let leaves = "perl -MPOSIX -e '
        if (!fork) { sleep 300 }
        setsid; close $_ for *STDIN, *STDOUT, *STDERR;
        sleep 8' &
        sleep 0.5";
    let seen = repo.run("run-checks", &head, &[("one", sh(leaves))]).1;
    assert_eq!(values(&seen.unwrap()), [("one", "pass")]);
}

/// One look can miss something. What it answers is made up here, and the group is a real one whose
/// ended process is never collected.
#[cfg(target_os = "linux")]
#[test]
fn a_group_has_to_look_empty_twice_in_a_row() {
    let group = repository().join("extensions/run-checks/group.mjs");
    let script = "
        const { endGroup } = await import(process.argv[1]);
        const answers = [true, false, true, true, true];
        let looks = 0;
        await endGroup(Number(process.argv[2]), () => answers[looks++]);
        console.log(looks);";
    let mut leader = Command::new("sleep");
    std::os::unix::process::CommandExt::process_group(&mut leader, 0);
    let mut leader = leader.arg("300").spawn().unwrap();
    let output = Command::new("node")
        .args(["--input-type=module", "-e", script])
        .arg(&group)
        .arg(leader.id().to_string())
        .output()
        .unwrap();
    leader.wait().unwrap();
    let looks = String::from_utf8_lossy(&output.stdout);
    assert_eq!(looks.trim(), "4", "{output:?}");
}

#[test]
fn run_checks_refuses_a_command_that_is_not_a_list_of_words() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    for command in [
        json!("true"),
        json!([]),
        json!([""]),
        json!(["true", ""]),
        json!(["true", 1]),
        Value::Null,
    ] {
        let items = [
            ("good", sh("touch .git/started")),
            ("bad", json!({ "command": command })),
        ];
        let (heard, result) = repo.run("run-checks", &head, &items);
        let problem = result.unwrap_err();
        assert!(problem.log.contains("bad: command"), "{}", problem.log);
        assert_eq!(heard.len(), 0, "{command}");
        assert!(!repo.folder.path().join(".git/started").exists());
    }
}

/// How the Host uses it.
#[test]
fn run_checks_runs_a_single_check() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    for (script, expected) in [
        ("echo hi; test -f first", "pass"),
        ("echo hi; false", "fail"),
    ] {
        let (heard, result) = repo.run("run-checks", &head, &[("only", sh(script))]);
        let result = result.unwrap();
        assert_eq!(heard, ["only running"]);
        assert_eq!(values(&result), [("only", expected)]);
        assert_eq!(result.reports[0].output.as_deref(), Some("hi\n"));
    }
}
