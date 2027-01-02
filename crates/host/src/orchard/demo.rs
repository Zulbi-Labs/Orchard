//! `orchard serve --demo`: the software of Ridgeline, a made-up chain of climbing gyms, with work in
//! every state. All of it lies in one temporary folder, and no model is asked. What there is to see
//! stands in `crates/host/demo`: `story.json` has the projects and their tasks, and `agents` has what
//! each agent says and does. [`story`] plays them.

mod story;

use std::{
    fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{data, secret};
use story::story;

/// Everything in `crates/host/demo`.
mod files {
    include!(concat!(env!("OUT_DIR"), "/demo.rs"));
}

/// An artifact type as it is in this repository.
macro_rules! kind {
    ($name:literal: $($file:literal)*) => {
        &[$(($file, include_bytes!(concat!("../../../../artifact-types/", $name, "/", $file)))),*]
    };
}

type Files = &'static [(&'static str, &'static [u8])];
const FLAG_FILE: Files = kind!("flag-file": "artifact-type.json" "main.py" "file.py" "panel.html");
/// The real one, but the module that talks to GitHub is the demo's.
const PULL_REQUEST: Files = kind!("pull-request": "artifact-type.json" "main.mjs" "look.mjs" "evidence.mjs" "checks.mjs" "labels.mjs" "act.mjs" "create.mjs" "panel.html");
/// These are real, but `demo.mjs` stands before them. It begins the small server of the artifact type's own tests.
const JIRA: Files = kind!("jira-ticket": "artifact-type.json" "main.mjs" "look.mjs" "act.mjs" "jira.mjs" "words.mjs" "stand-in.mjs" "panel.html");
const SLACK: Files = kind!("slack-thread": "artifact-type.json" "main.mjs" "look.mjs" "act.mjs" "slack.mjs" "words.mjs" "stand-in.mjs" "panel.html");
const NUMBER_FILE: Files = kind!("number-file": "artifact-type.json" "main.mjs");
const DEPLOYMENT: Files = kind!("deployment": "artifact-type.json" "main.mjs" "look.mjs" "runs.mjs" "github.mjs" "stand-in.mjs");
/// Slack names a conversation after the moment of its first message, so the demo has to choose it.
const BEGAN: &str = "slack-began";
/// What is different in two of Ridgeline's repositories.
const OVERRIDES: &str = include_str!("../../demo/overrides/pull-request.json");
/// Two people were asked for a review there, and one of them only commented. So the demo's owner waits
/// for both, and the stand-in for GitHub reads from this file that it is so.
const REVIEWED: &str = "https://github.com/ridgeline/doors/pull/44";
const REVIEWERS_COUNT: &str = "reviewers-count";

const HOST: &str = "github.com";
/// A pull request from a copy of somebody else, which is there from the beginning.
const THEIRS: (&str, &str) = ("ridgeline-web", "refs/pull/205/head");

/// What the name of a demo's folder begins with, before some digits by chance.
const NAME: &str = "orchard-demo-";
const DIGITS: usize = 8;

/// Where the demo lives. Dropping it removes everything, unless it was made to stay.
pub struct Demo {
    folder: PathBuf,
    stays: bool,
}

impl Demo {
    /// Makes the folder with the sample projects. `path` is where to find Git. Demos that were
    /// killed could not remove theirs, so this does it.
    pub fn new(path: &str) -> io::Result<Self> {
        let temporary = std::env::temp_dir().canonicalize()?;
        remove_left_behind(&temporary)?;
        let name = format!("{NAME}{}", &secret::random::<DIGITS>()[..DIGITS]);
        Self::make(temporary.join(name), false, path)
    }

    /// The same in a new folder, where it stays. For tests that start from what the demo did.
    pub fn at(folder: &Path, path: &str) -> io::Result<Self> {
        if folder.exists() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let folder = std::path::absolute(folder)?;
        let (parent, name) = (folder.parent(), folder.file_name());
        let (Some(parent), Some(name)) = (parent, name) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        Self::make(parent.canonicalize()?.join(name), true, path)
    }

    fn make(folder: PathBuf, stays: bool, path: &str) -> io::Result<Self> {
        let demo = Self { folder, stays };
        // The computer's folder for temporary files may be open to everyone.
        data::private_folder(&demo.folder)?;
        unpack("agents/", &demo.scripts())?;
        unpack("gh/", &demo.scripts())?;
        let gh = demo.scripts().join("gh");
        fs::set_permissions(gh, fs::Permissions::from_mode(0o700))?;
        let [
            pull_request,
            flag_file,
            jira,
            slack,
            deployment,
            number_file,
        ] = demo.kinds();
        write(&flag_file, FLAG_FILE.iter().copied())?;
        for (folder, files, own, outside) in [
            (pull_request, PULL_REQUEST, "github/", "GitHub"),
            (jira, JIRA, "jira/", "Jira"),
            (slack, SLACK, "slack/", "Slack"),
            (deployment, DEPLOYMENT, "deployment/", "GitHub"),
            (number_file, NUMBER_FILE, "numbers/", "what a gym measures"),
        ] {
            write(&folder, files.iter().copied())?;
            unpack(own, &folder)?;
            without_sign_in(&folder, outside)?;
        }
        let began = SystemTime::now() - Duration::from_hours(3);
        let began = began.duration_since(UNIX_EPOCH).unwrap_or_default();
        fs::write(
            demo.folder.join(BEGAN),
            format!("{}.000100", began.as_secs()),
        )?;
        unpack("flags/", &demo.folder.join("flags"))?;
        let git = Git { path };
        for project in &story().projects {
            demo.make_project(&git, project)?;
        }
        Ok(demo)
    }

    /// The owner's folder of a project and its place at the demo's GitHub.
    fn make_project(&self, git: &Git<'_>, project: &story::Project) -> io::Result<()> {
        let own = self.repository(&project.name);
        unpack(&format!("{}/", project.files), &own)?;
        git.run(&own, &["init", "--quiet", "--initial-branch=main"])?;
        git.run(&own, &["add", "."])?;
        git.run(&own, &["commit", "--quiet", "--message", &project.says])?;
        // A pull request carries the name in here, so the owner's own never gets into a demo.
        git.run(&own, &["config", "user.name", "you"])?;
        git.run(&own, &["config", "user.email", "you@example.com"])?;

        let there = format!("upstreams/{HOST}/{}.git", project.repository);
        let there = self.scripts().join(there);
        let named = |path: &Path| path.to_string_lossy().into_owned();
        let (from, to) = (named(&own), named(&there));
        git.run(&self.folder, &["clone", "--quiet", "--bare", &from, &to])?;
        let (theirs, branch) = THEIRS;
        if project.name != theirs {
            return Ok(());
        }
        let sam = self.folder.join("sam");
        git.run(&self.folder, &["clone", "--quiet", &to, &named(&sam)])?;
        unpack("theirs/", &sam)?;
        git.run(&sam, &["add", "."])?;
        git.run(&sam, &["commit", "--quiet", "--message=Prices"])?;
        let push = format!("HEAD:{branch}");
        git.run(&sam, &["push", "--quiet", "origin", &push])?;
        fs::remove_dir_all(sam)
    }

    /// All of the demo.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn data(&self) -> PathBuf {
        self.folder.join("data")
    }

    /// The only artifact types in a demo.
    pub fn own_kinds(&self) -> PathBuf {
        self.folder.join("artifact-types")
    }

    fn kinds(&self) -> [PathBuf; 6] {
        [
            "pull-request",
            "flag-file",
            "jira-ticket",
            "slack-thread",
            "deployment",
            "number-file",
        ]
        .map(|kind| self.own_kinds().join(kind))
    }

    /// The owner's folder of the project with this name.
    pub fn repository(&self, project: &str) -> PathBuf {
        self.folder.join(project)
    }

    pub fn scripts(&self) -> PathBuf {
        self.folder.join("scripts")
    }
}

impl Drop for Demo {
    fn drop(&mut self) {
        if !self.stays {
            let _ = orchard_runner::remove(&self.folder);
        }
    }
}

/// Removes the folders of demos that surely run no more. One that shows no proof stays, because an
/// ordinary Host can have its data under a similar name.
fn remove_left_behind(temporary: &Path) -> io::Result<()> {
    let is_demo = |folder: &Path| {
        let name = folder.file_name().and_then(|name| name.to_str());
        let digits = name.and_then(|name| name.strip_prefix(NAME));
        let by_chance = |digits: &str| {
            digits.len() == DIGITS
                && digits
                    .bytes()
                    .all(|one| matches!(one, b'0'..=b'9' | b'a'..=b'f'))
        };
        digits.is_some_and(by_chance)
            && ["ridgeline-web", "scripts"]
                .iter()
                .all(|own| folder.join(own).is_dir())
    };
    for entry in fs::read_dir(temporary)? {
        let Ok(folder) = entry.map(|entry| entry.path()) else {
            continue;
        };
        if is_demo(&folder)
            && let Some(_lock) = data::hold_left_behind(&folder)
        {
            let _ = orchard_runner::remove(&folder);
        }
    }
    Ok(())
}

/// Git without the settings of whoever starts the demo.
struct Git<'a> {
    path: &'a str,
}

impl Git<'_> {
    fn run(&self, folder: &Path, args: &[&str]) -> io::Result<()> {
        let done = orchard_runner::guard::own::command("git")
            .args([
                "-c",
                "user.name=Ridgeline",
                "-c",
                "user.email=ridgeline@example.com",
            ])
            .args(args)
            .current_dir(folder)
            .env_clear()
            .env("PATH", self.path)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(Stdio::null())
            .status()?;
        match done.success() {
            true => Ok(()),
            false => Err(io::Error::other("git could not make the demo's repository")),
        }
    }
}

/// What the demo has in this folder of its files.
fn unpack(from: &str, folder: &Path) -> io::Result<()> {
    let files = files::FILES.iter();
    write(
        folder,
        files.filter_map(|(name, bytes)| Some((name.strip_prefix(from)?, *bytes))),
    )
}

fn write<'a>(folder: &Path, files: impl Iterator<Item = (&'a str, &'a [u8])>) -> io::Result<()> {
    for (name, bytes) in files {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap_or(folder))?;
        fs::write(path, bytes)?;
    }
    Ok(())
}

/// Nobody needs a sign-in for a demo, and nobody's real one may go into it.
fn without_sign_in(folder: &Path, outside: &str) -> io::Result<()> {
    let manifest = folder.join("artifact-type.json");
    let mut kind: serde_json::Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    kind.as_object_mut().map(|kind| kind.remove("token"));
    // Replacing the real service changes the files, so these examples need their own declarations.
    let name = kind["name"].as_str().unwrap_or_default().to_owned();
    let actions = kind
        .get_mut("actions")
        .and_then(serde_json::Value::as_array_mut);
    for action in actions.into_iter().flatten() {
        let effect = match (name.as_str(), action["name"].as_str()) {
            ("orchard/pull-request", Some("merge")) => "merge",
            ("orchard/pull-request", Some("comment" | "answer"))
            | ("orchard/jira-ticket", Some("comment"))
            | ("orchard/slack-thread", Some("answer")) => "comment",
            _ => continue,
        };
        action["effect"] = effect.into();
    }
    if kind["name"] == "orchard/pull-request" {
        // Show the played checks finishing before the minute that confirms their answer.
        kind["every"] = 15.into();
    }
    if folder.join("demo.mjs").exists() {
        kind["command"] = serde_json::json!(["node", "./demo.mjs"]);
        kind["finds"][0]["says"] = "Its link".into();
    }
    kind["reaches"] = serde_json::json!([format!(
        "In this demo it asks nobody outside. Files of the demo stand in for {outside}, and it reads \
         and writes only those."
    )]);
    fs::write(manifest, kind.to_string())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::{Value, json};

    use super::{story::Story, *};
    use crate::orchard::show::slug;

    fn ask(folder: &Path, program: &[&str], question: &Value) -> Value {
        let mut child = std::process::Command::new(program[0])
            .args(&program[1..])
            .current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        writeln!(input, "{question}").unwrap();
        // Some artifact types ask once more before they write. Here they always may.
        let kind = std::fs::read_to_string(folder.join("artifact-type.json")).unwrap_or_default();
        if question["question"] == "act" && kind.contains("asksBefore") {
            writeln!(input, "{}", json!({ "yes": true })).unwrap();
        }
        drop(input);
        let said = child.wait_with_output().unwrap().stdout;
        let said = said.strip_prefix(b"{\"mayI\":true}\n").unwrap_or(&said);
        let first = said.split(|byte| *byte == b'\n').next().unwrap();
        serde_json::from_slice(first).unwrap()
    }

    /// While one waits, the owner can write to it, and then Orchard refuses its end until it read that.
    #[test]
    fn a_worker_that_waits_reads_its_messages_before_it_finishes() {
        let mut waiting = 0;
        for (name, bytes) in files::FILES {
            let text = std::str::from_utf8(bytes).unwrap_or_default();
            let is_script = name.ends_with(".txt");
            for run in text.split("\n== run ").filter(|_| is_script) {
                let Some((_, end)) = run.rsplit_once("\nwait ") else {
                    continue;
                };
                waiting += 1;
                let mut steps = end.lines();
                for step in [
                    "from-here",
                    "call take_messages {}",
                    "if messages say I read your message.",
                    "if messages call save_progress {",
                    "call finish_phase {",
                    "again refused",
                    "finish",
                ] {
                    let found = steps.any(|line| line.starts_with(step));
                    assert!(found, "{name} does not {step} after its last wait");
                }
            }
        }
        assert_eq!(waiting, 2);
    }

    /// The demo has its own part in one of them, so a change of the artifact type could leave it behind.
    /// A task without a script of its own would get the one that builds nothing, and nobody would notice.
    #[test]
    fn the_story_fits_together() {
        let story = story();
        let has = |file: &str| files::FILES.iter().any(|(name, _)| *name == file);
        let titles: Vec<_> = story.titles().collect();
        for title in &titles {
            let script = format!("agents/{}.implement.txt", slug(title, 60));
            assert!(has(&script), "{script}");
            assert_eq!(titles.iter().filter(|one| one == &title).count(), 1);
        }
        for awaited in story.awaited() {
            assert!(titles.contains(&awaited), "{awaited}");
        }
        let scripts = files::FILES
            .iter()
            .filter(|(name, _)| name.ends_with(".txt"));
        for (name, bytes) in scripts {
            let text = std::str::from_utf8(bytes).unwrap();
            // Only the page says that this is a demo.
            for word in ["stand-in", "a script", "demo"] {
                let mut lines = text.lines().filter(|line| !line.starts_with('#'));
                let said = lines.find(|line| line.to_lowercase().contains(word));
                assert_eq!(
                    said.filter(|line| !line.starts_with("run ")),
                    None,
                    "{name}"
                );
            }
            // Orchard refuses both, and then the demo is never ready: gaps in a clear review, and a list of
            // findings from a phase that is no review.
            let own = !name.contains("review");
            assert!(!(own && text.contains("\"findings\": [")), "{name}");
            let mut clear = text
                .lines()
                .filter(|line| line.contains("\"review\": \"clear\""));
            assert!(clear.all(|line| line.contains("\"gaps\": []")), "{name}");
            for shown in text.lines().filter_map(|line| line.strip_prefix("bring ")) {
                let (own, _) = shown.split_once(' ').unwrap();
                assert!(has(&format!("agents/{own}")), "{name}: {own}");
            }
            for patch in text.lines().filter_map(|line| line.strip_prefix("apply ")) {
                for one in patch.split(' ') {
                    assert!(has(&format!("agents/{one}.patch")), "{name}: {one}");
                }
            }
        }
    }

    #[test]
    fn every_kind_of_the_demo_answers() {
        let temporary = tempfile::tempdir().unwrap();
        let path = std::env::var("PATH").unwrap();
        let demo = Demo::at(&temporary.path().join("demo"), &path).unwrap();
        let loaded = orchard_packs::load_kinds(&demo.kinds());
        assert_eq!(
            (loaded.ready.len(), loaded.refused.len()),
            (6, 0),
            "{:?}",
            loaded.refused
        );
        let files = || loaded.ready.iter().map(|kind| kind.files().unwrap().len());
        let before: Vec<_> = files().collect();
        let kind = loaded
            .ready
            .iter()
            .find(|kind| kind.name == "orchard/pull-request");
        let kind = kind.unwrap();
        assert_eq!(kind.every, Duration::from_secs(15));
        orchard_packs::read_override(kind, OVERRIDES).unwrap();
        use orchard_core::effective::Effect;
        assert_eq!(kind.action("merge").unwrap().effect, Some(Effect::Merge));
        assert_eq!(
            kind.action("comment").unwrap().effect,
            Some(Effect::Comment)
        );

        let [pull, flag, jira, slack, deployment, number] = demo.kinds();
        let node = &["node", "main.mjs"];
        let labels = json!({ "hold_labels": "hold" });
        let find =
            json!({ "question": "find", "text": "https://github.com/ridgeline/web/pull/205" });
        let id = ask(&pull, node, &find)["found"]["id"].clone();
        let first = ask(
            &pull,
            node,
            &json!({ "question": "look", "artifacts": [{ "id": id, "settings": labels }] }),
        );
        let reading = &first["reading"];
        let basis = &reading["fields"]["base_revision"];
        assert!(basis.as_str().is_some_and(|s| s.len() == 40), "{first}");
        let diff = json!({ "question": "look", "artifacts": [{ "id": id, "settings": labels, "diff": reading["version"] }] });
        let compared = ask(&pull, node, &diff);
        assert_eq!(compared["reading"]["fields"]["base_revision"], *basis);
        let patches = &compared["reading"]["details"]["parts"]["diff"];
        assert_eq!(patches["status"], "complete", "{compared}");
        assert!(
            patches["items"][0]["patch"]
                .as_str()
                .is_some_and(|s| s.starts_with("@@ "))
        );
        // Orchard opens this one once its task is that far, and then two people and a bot write there.
        let open = json!({
            "title": "Send a reminder the evening before a class", "body": "", "head": "main",
            "base": "main",
        });
        let gh = demo.scripts().join("gh.mjs");
        let gh = [
            "node",
            gh.to_str().unwrap(),
            "api",
            "--method",
            "POST",
            "--input",
            "-",
        ];
        let send =
            |place: &str, open: &Value| ask(&demo.scripts(), &[&gh[..], &[place]].concat(), open);
        let opened = send("repos/ridgeline/web/pulls", &open);
        let other = json!({ "title": "Other", "body": "", "head": "main", "base": "main" });
        // Several send at once in a demo, and none may write over what another one wrote.
        let numbers: std::collections::BTreeSet<_> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| send("repos/ridgeline/payments/pulls", &other)))
                .collect();
            all.into_iter()
                .map(|one| one.join().unwrap()["number"].as_i64())
                .collect()
        });
        assert_eq!(numbers.len(), 4, "{numbers:?}");
        let find = json!({ "question": "find", "text": opened["html_url"] });
        let id = ask(&pull, node, &find)["found"]["id"].clone();
        let look = json!({ "question": "look", "artifacts": [{ "id": id, "settings": labels }] });
        let reading = ask(&pull, node, &look)["reading"].clone();
        let fields = &reading["fields"];
        let now = [&fields["checks"], &fields["review"]];
        assert_eq!(now, ["failed", "changes_requested"], "{reading}");
        let answer = json!({
            "question": "act", "action": "answer", "operation": "one",
            "artifact": { "id": id, "version": reading["version"] },
            "input": { "comment": "line-9001", "text": "Yes, at 18:00." },
        });
        let did = ask(&pull, node, &answer);
        assert_eq!(did["did"]["says"], "The answer is there.", "{did}");
        let after = ask(&pull, node, &look)["reading"]["fields"].clone();
        let now = [&after["approvals"], &after["open_conversations"]];
        assert_eq!(now, [&json!(1), &json!(0)], "{after}");

        // At the door readers a bot merges, and its job says how that went: once only the machines failed, once
        // the content did.
        for (number, ends) in [(41, &["timed_out", ""][..]), (42, &["failure"])] {
            let link = format!("https://github.com/ridgeline/doors/pull/{number}");
            let id = ask(&pull, node, &json!({ "question": "find", "text": link }))["found"]["id"]
                .clone();
            let look = |follow: Value| {
                let look = json!({ "question": "look", "artifacts": [{ "id": id, "follow": follow, "settings": labels }] });
                ask(&pull, node, &look)["reading"].clone()
            };
            let before = look(json!([]));
            assert_eq!(before["place"], "github.com/ridgeline/doors", "{before}");
            assert_eq!(before["fields"]["checks_ended_well"], true, "{before}");
            assert_eq!(before["fields"]["base_revision"], Value::Null);
            assert_eq!(before["fields"]["files"], Value::Null);
            assert_eq!(before["data"]["files"], json!([]));
            let part =
                json!([{ "name": "doors/merge", "version": before["version"], "own": true }]);
            for (nth, ended) in ends.iter().enumerate() {
                let merge = json!({
                    "question": "act", "action": "comment", "operation": format!("try-{nth}"),
                    "artifact": { "id": id, "version": before["version"] },
                    "input": { "text": "/merge" },
                });
                let did = ask(&pull, node, &merge);
                assert_eq!(did["did"]["says"], "The comment is there.", "{did}");
                let runs = look(part.clone());
                assert_eq!(runs["parts"][0]["state"], "running", "{runs}");
                let now = look(part.clone());
                if ended.is_empty() {
                    assert_eq!(now["parts"][0]["state"], "passed", "{now}");
                    assert_eq!(now["fields"]["state"], "merged", "{now}");
                } else {
                    assert_eq!(now["parts"][0]["outcome"], *ended, "{now}");
                    // The job is no check of the content, or GitHub's "unstable" would end every try.
                    assert_eq!(now["fields"]["merge"], "ready", "{now}");
                }
            }
        }

        // At the third a job is missing until somebody asks for it. At the fourth somebody only commented,
        // and approves a while after the demo's owner chose to wait for both.
        let look = |number: u32| {
            let link = format!("https://github.com/ridgeline/doors/pull/{number}");
            let find = json!({ "question": "find", "text": link });
            let id = ask(&pull, node, &find)["found"]["id"].clone();
            let look =
                json!({ "question": "look", "artifacts": [{ "id": id, "settings": labels }] });
            (id, ask(&pull, node, &look)["reading"].clone())
        };
        let (id, missing) = look(43);
        let now = |reading: &Value| {
            let fields = &reading["fields"];
            ["checks", "merge", "asked_without_approval"].map(|name| fields[name].clone())
        };
        let left = |n: i32| json!(n);
        assert_eq!(
            now(&missing),
            [json!("waiting"), json!("not_allowed_yet"), left(0)]
        );
        let start = json!({
            "question": "act", "action": "comment", "operation": "ci",
            "artifact": { "id": id, "version": missing["version"] },
            "input": { "text": "/ci run" },
        });
        ask(&pull, node, &start);
        assert_eq!(now(&look(43).1)[0], "waiting");
        assert_eq!(now(&look(43).1), [json!("passed"), json!("ready"), left(0)]);
        assert_eq!(now(&look(44).1)[0], "waiting");
        let count = fs::File::create(demo.folder().join(REVIEWERS_COUNT)).unwrap();
        assert_eq!(now(&look(44).1), [json!("passed"), json!("ready"), left(1)]);
        let earlier = std::time::SystemTime::now() - Duration::from_secs(60);
        count.set_modified(earlier).unwrap();
        assert_eq!(now(&look(44).1)[2], left(0));

        let python = &["python3", "-B", "main.py"];
        let flags = demo.folder().join("flags/flags.json#free-places");
        let find = json!({ "question": "find", "text": flags });
        let id = ask(&flag, python, &find)["found"]["id"].clone();
        let look = json!({ "question": "look", "artifacts": [{ "id": id }] });
        let reading = ask(&flag, python, &look)["reading"].clone();
        let fields = &reading["fields"];
        assert_eq!(fields["variant"], "shown", "{reading}");
        assert_eq!(fields["percent"], 15.0, "{reading}");

        // Start at an actual five-minute boundary of the gym's clock. The program chooses
        // that clock when it writes the first line, after this test has started.
        let id = demo.folder().join("flags/failed-bookings.jsonl");
        let mut look = json!({ "question": "look",
            "artifacts": [{ "id": id, "settings": { "seconds_apart": 300 } }] });
        let meter = &["node", "demo.mjs"];
        let first = ask(&number, meter, &look);
        let at = first["reading"]["fields"]["at"].as_str().unwrap();
        let start = orchard_core::moment::moment_of(at).unwrap();
        let time = orchard_core::moment::moment;
        fs::write(demo.scripts().join("clock"), "86400000").unwrap();
        let until = time(start + 86_400_000);
        look["artifacts"][0]["measure"] = json!({ "from": at, "until": until });
        let reading = ask(&number, meter, &look)["reading"].clone();
        assert_eq!(reading["measured"]["highest"], 0.03, "{reading}");
        assert_eq!(reading["measured"]["samples"], 288 * 40, "{reading}");
        assert_eq!(reading["measured"]["until"], until, "{reading}");

        // With a start just inside the first interval it is still measured but earns no requests.
        look["artifacts"][0]["measure"]["from"] = json!(time(start + 1));
        let partial = ask(&number, meter, &look)["reading"].clone();
        assert_eq!(partial["measured"]["highest"], 0.03, "{partial}");
        assert_eq!(partial["measured"]["samples"], 287 * 40, "{partial}");

        // What the owner does in one question is still there in the next.
        let conversation = Story::named(demo.folder(), "{conversation}");
        let program = &["node", "demo.mjs"];
        for (folder, link, action, input) in [
            (
                &jira,
                "https://ridgeline.atlassian.net/browse/WEB-142",
                "comment",
                json!({ "text": "Soon." }),
            ),
            (&slack, &*conversation, "answer", json!({ "text": "Soon." })),
        ] {
            let id = ask(
                folder,
                program,
                &json!({ "question": "find", "text": link }),
            )["found"]["id"]
                .clone();
            let look = json!({ "question": "look", "artifacts": [{ "id": id, "settings": { "blocked_by": "is blocked by" } }] });
            let before = ask(folder, program, &look)["reading"].clone();
            assert_eq!(before["actsAs"].as_str().map(|_| ()), Some(()), "{before}");
            let act = json!({
                "question": "act", "action": action, "operation": "one", "input": input,
                "settings": { "blocked_by": "is blocked by" }, "artifact": { "id": id, "version": before["version"] },
            });
            let did = ask(folder, program, &act);
            assert!(did["did"].is_object(), "{did}");
            let after = ask(folder, program, &look)["reading"].to_string();
            assert!(
                after.contains("Soon.") && !before.to_string().contains("Soon."),
                "{after}"
            );
        }

        // The page is live with what is on its main branch, and the payments still wait for a later merge.
        let head = |repository: &str| {
            let there = format!("upstreams/{HOST}/ridgeline/{repository}.git");
            let there = demo.scripts().join(there);
            let head = std::process::Command::new("git")
                .args(["--git-dir", there.to_str().unwrap(), "rev-parse", "main"])
                .output();
            String::from_utf8(head.unwrap().stdout)
                .unwrap()
                .trim()
                .to_owned()
        };
        for repository in ["web", "payments"] {
            let link = format!("https://github.com/ridgeline/{repository}/deployments/production");
            let find = json!({ "question": "find", "text": link });
            let id = ask(&deployment, program, &find)["found"]["id"].clone();
            let commits = [head(repository), "0".repeat(40)];
            let look =
                json!({ "question": "look", "artifacts": [{ "id": id, "contains": commits }] });
            let reading = ask(&deployment, program, &look)["reading"].clone();
            assert_eq!(reading["fields"]["state"], "runs", "{reading}");
            let is = [0, 1].map(|at| reading["contains"][at]["is"].clone());
            assert_eq!(is, ["yes", "cannot_tell"], "{reading}");
        }
        assert!(loaded.ready.iter().all(|kind| kind.token.is_none()));
        // A new file there would take the owner's yes away.
        assert_eq!(files().collect::<Vec<_>>(), before);
    }
}
