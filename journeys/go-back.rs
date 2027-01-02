// Guards rights, data: an upgrade can be taken back without a loss
// Runs with: data
// In Orchard: no, A local port, and to start a sandbox for a project's checks
//! An upgrade changes the data for good, so Orchard keeps what was there before. The older Orchard is
//! this one here, with data that has a smaller number.

mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod switch;

use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use program::*;
use serde_json::{Value, json};
use switch::*;

const PART: &str = "Implement";

/// Each worker writes a file of its own, saves it and ends badly.
fn steps(name: &str) -> String {
    format!("write {name}.txt {name}\ncall save_progress {{\"note\": \"{name}\"}}\ncrash 3\n")
}

fn before(place: &Place) -> PathBuf {
    place.data().join("private/before")
}

fn copies(place: &Place) -> BTreeSet<String> {
    let all = fs::read_dir(before(place)).unwrap();
    all.map(|one| one.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn number(place: &Place) -> i64 {
    let number = place.rows("SELECT CAST(user_version AS TEXT) FROM pragma_user_version");
    number[0].parse().unwrap()
}

/// Makes the data older, and says which number it has then.
fn make_older(place: &Place) -> i64 {
    let older = number(place) - 1;
    place.rows(&format!("PRAGMA user_version = {older}"));
    older
}

fn save_of(orchard: &Orchard, task: &str) -> String {
    let task = orchard.task(task);
    text(&phase(&task, PART)["save"]["commit"]).into()
}

/// `orchard go-back` with these words, and this typed.
fn go_back(place: &Place, words: &[&str], typed: &str, die_at: &str) -> Output {
    let mut asked = Command::new(own(env!("CARGO_BIN_EXE_orchard")))
        .arg("go-back")
        .args(words)
        .arg("--data")
        .arg(place.data())
        .env("ORCHARD_DIE_AT", die_at)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // One that asks nothing can be over by now.
    let _ = asked.stdin.take().unwrap().write_all(typed.as_bytes());
    asked.wait_with_output().unwrap()
}

/// Goes back, and gives the folder with everything newer.
fn went_back(place: &Place, words: &[&str], typed: &str) -> PathBuf {
    let done = go_back(place, words, typed, "");
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    let why = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{said}{why}");
    let newest = newer(place).pop_last().unwrap();
    assert!(said.contains(newest.to_str().unwrap()), "{said}");
    newest
}

/// `orchard go-back` with this number in a terminal, and this typed.
fn in_a_terminal(place: &Place, number: i64, typed: &str) -> String {
    let pair = "import os, pty, subprocess, sys\n\
                ours, theirs = pty.openpty()\n\
                os.write(ours, sys.argv[1].encode() + b'\\n')\n\
                sys.exit(subprocess.run(sys.argv[2:], stdin=theirs).returncode)";
    let asked = Command::new("python3")
        .args(["-c", pair, typed])
        .arg(own(env!("CARGO_BIN_EXE_orchard")))
        .args(["go-back", &number.to_string(), "--data"])
        .arg(place.data())
        .output()
        .unwrap();
    let why = String::from_utf8_lossy(&asked.stderr);
    assert!(asked.status.success(), "{why}");
    String::from_utf8(asked.stdout).unwrap()
}

fn not_back(place: &Place, words: &[&str], typed: &str) -> String {
    let done = go_back(place, words, typed, "");
    assert!(!done.status.success());
    String::from_utf8(done.stderr).unwrap()
}

/// What Orchard tells the owner to run.
fn the_command(place: &Place) -> String {
    let data = place.data().canonicalize().unwrap();
    format!("orchard go-back --data {}", data.display())
}

fn newer(place: &Place) -> BTreeSet<PathBuf> {
    // No worker and no check may read what is in there.
    let all = fs::read_dir(place.data().join("private")).unwrap();
    let all = all.map(|one| one.unwrap().path().canonicalize().unwrap());
    all.filter(|path| {
        path.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("newer-")
    })
    .collect()
}

/// Starts it where it ends by itself.
fn ends(place: &Place, variable: (&str, &str)) -> Output {
    Command::new(own(env!("CARGO_BIN_EXE_orchard")))
        .args(["serve", "--port", "0", "--web", "/nowhere", "--data"])
        .arg(place.data())
        .env(variable.0, variable.1)
        .output()
        .unwrap()
}

#[cfg_attr(on_a_mac_too, doc = "Whole folders are moved by other calls")]
#[test]
fn after_an_upgrade_the_older_orchard_goes_on_from_where_it_was() {
    let place = Place::new();
    let newer = "write Newer.txt Newer\ncall save_progress {\"note\": \"Newer\"}\n\
                 write Unsaved.txt Unsaved\nhang\n";
    place.script("implement", &format!("{}== run 2\n{newer}", steps("Older")));
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.start_phase(&task, PART);
    orchard.until_status(&task, PART, "stopped");
    let older = save_of(&orchard, &task);
    orchard.stop();
    let number = make_older(&place);

    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{number}")].into());
    orchard.resume(&task, PART);
    let run = place.data().join("work/p3-2");
    orchard.until(&task, PART, |_| run.join("Unsaved.txt").exists());
    let newer = save_of(&orchard, &task);
    assert_ne!(newer, older);
    // The next run of the older Orchard gets the same name as the one that this leaves.
    orchard.signal("-KILL");
    orchard.died();
    assert!(run.join("Unsaved.txt").exists());

    // Nobody saw its agent end.
    let why = not_back(&place, &[], &format!("{number}\n"));
    assert!(
        why.contains("Implement of \"Quiet hours\", run p3-2\n"),
        "{why}"
    );
    let same = format!("{} --runs-may-go-on", the_command(&place));
    assert!(why.contains(&same), "{why}");
    assert_eq!(self::number(&place), number + 1);
    assert!(run.join("Unsaved.txt").exists());

    // The older Orchard knows only the first of these runs.
    let of_runs = [("plugin-notes", ""), ("tool-logs", ".log")];
    let private = |folder: &str| place.data().join("private").join(folder);
    for (folder, end) in of_runs {
        for run in ["p3-1", "p3-2"] {
            fs::create_dir_all(private(folder).join(format!("{run}{end}"))).unwrap();
        }
        fs::create_dir_all(private(folder).join("photos")).unwrap();
        fs::set_permissions(private(folder), fs::Permissions::from_mode(0o700)).unwrap();
    }
    // The folder stays the same one, because an older Orchard and its plugins may still use it.
    let which = || fs::metadata(private("plugin-notes")).unwrap().ino();
    let notes = which();

    let kept = went_back(&place, &["--runs-may-go-on"], &format!("{number}\n"));
    assert_eq!(which(), notes);
    for (folder, end) in of_runs {
        let is_there = |run: &str| private(folder).join(format!("{run}{end}")).exists();
        assert!(is_there("p3-1") && !is_there("p3-2"), "{folder}");
        assert!(private(folder).join("photos").exists(), "{folder}");
        let away = kept.join("private").join(folder);
        assert!(away.join(format!("p3-2{end}")).exists(), "{folder}");
        assert_eq!(fs::read_dir(away).unwrap().count(), 1, "{folder}");
    }
    assert_eq!(self::number(&place), number);
    assert!(kept.join("work/p3-2/Unsaved.txt").exists());
    let copy = fs::read_dir(kept.join("private/projects")).unwrap().next();
    let copy = copy.unwrap().unwrap().path();
    assert_eq!(git(&copy, &["cat-file", "-t", &newer]), "commit");

    let again = "write Again.txt Again\ncall save_progress {\"note\": \"Again\"}\n\
                 call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n";
    place.script("implement", &format!("{}== run 2\n{again}", steps("Older")));
    let orchard = Orchard::start(&place);
    assert_eq!(save_of(&orchard, &task), older);
    orchard.resume(&task, PART);
    let done = orchard.until_status(&task, PART, "result");
    let log = orchard.log_text(phase(&done, PART));
    assert!(!log.contains("no worker of this phase saved"), "{log}");
    orchard.until_checked(&task, PART);
    let accepted = orchard.accept(&task, PART, true);
    let branch = text(&phase(&accepted, PART)["branch"]).to_owned();
    let files = place.git(&["ls-tree", "--name-only", &branch]);
    let has = |name: &str| files.lines().any(|line| line == format!("{name}.txt"));
    assert!(has("Older") && has("Again"), "{files}");
    assert!(!has("Newer") && !has("Unsaved"), "{files}");
    orchard.stop();

    // A second time, from the upgrade that this start was.
    let second = went_back(&place, &[&number.to_string()], "");
    assert_ne!(second, kept);
    assert_eq!(self::newer(&place), [kept, second].into());
    let orchard = Orchard::start(&place);
    assert_eq!(save_of(&orchard, &task), older);
    orchard.stop();
}

/// Git cannot save what the next run of this phase leaves, so its folder has to be kept as it is. A folder
/// has the name that git needs for its lock. No git leaves that, so no start of Orchard takes it away.
fn lock_edits(place: &Place, implement: &Value, run: u32) -> PathBuf {
    let copy = fs::read_dir(place.data().join("private/projects")).unwrap();
    let copy = copy.map(|one| one.unwrap().path()).next().unwrap();
    let aside = copy.join("refs/orchard/aside").join(text(&implement["id"]));
    let lock = aside.join(format!("{run}.lock"));
    fs::create_dir_all(&lock).unwrap();
    lock
}

/// A run of `task` that ends without saving `file`, and the folder where the task says that this is.
fn keeps(orchard: &Orchard, place: &Place, task: &str, run: u32, file: &str) -> PathBuf {
    let lock = lock_edits(place, phase(&orchard.task(task), PART), run);
    let script = format!("write {file} {file}\ncrash 3\n");
    place.script("implement", &format!("== run {run}\n{script}"));
    match run {
        1 => orchard.start_phase(task, PART),
        _ => orchard.resume(task, PART),
    };
    orchard.until(task, PART, |one| {
        one["run"]["generation"] == run && one["run"]["kept"].is_string()
    });
    let kept = kept_by(orchard, task).pop().unwrap();
    assert_eq!(fs::read_to_string(kept.join(file)).unwrap().trim(), file);
    fs::remove_dir(lock).unwrap();
    kept
}

/// Every folder where this task says that unfinished work is, the oldest run first.
fn kept_by(orchard: &Orchard, task: &str) -> Vec<PathBuf> {
    let task = orchard.task(task);
    let one = phase(&task, PART);
    let earlier = one["history"].as_array().unwrap().iter();
    let mut runs: Vec<_> = earlier.chain([&one["run"]]).collect();
    runs.sort_by_key(|run| run["generation"].as_i64());
    let kept = runs.into_iter().filter_map(|run| run["kept"].as_str());
    kept.map(PathBuf::from).collect()
}

fn has(folder: &Path, file: &str) {
    let found = fs::read_to_string(folder.join(file)).map(|text| text.trim().to_owned());
    assert_eq!(found.ok().as_deref(), Some(file), "{}", folder.display());
}

/// What the owner sees who pastes this.
fn shell(line: &str) -> String {
    let done = Command::new("sh").args(["-c", line]).output().unwrap();
    let why = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{line}: {why}");
    String::from_utf8(done.stdout).unwrap()
}

/// The task says where the only copy of unfinished work is. That has to be true for the older Orchard
/// too, also after a second time, and although a newer run left something under the same name.
#[cfg_attr(on_a_mac_too, doc = "It moves a closed folder")]
#[test]
fn work_that_was_set_aside_before_the_upgrade_is_where_the_older_task_says() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    let older = keeps(&orchard, &place, &task, 1, "Older.txt");
    orchard.stop();
    // Moving a folder needs a right to the folder itself.
    fs::set_permissions(&older, fs::Permissions::from_mode(0o500)).unwrap();
    let number = make_older(&place);

    let orchard = Orchard::start(&place);
    let same = keeps(&orchard, &place, &task, 2, "Newer.txt");
    orchard.stop();
    let newer = went_back(&place, &[], &format!("{number}\n"));
    assert!(!same.exists());
    has(&newer.join("kept/p3-2"), "Newer.txt");

    let orchard = Orchard::start(&place);
    assert_eq!(kept_by(&orchard, &task), std::slice::from_ref(&older));
    has(&older, "Older.txt");
    let again = keeps(&orchard, &place, &task, 2, "Again.txt");
    assert_eq!(again, same);
    orchard.stop();
    make_older(&place);
    Orchard::start(&place).stop();
    let second = went_back(&place, &[], &format!("{number}\n"));
    assert_ne!(second, newer);
    let orchard = Orchard::start(&place);
    assert_eq!(kept_by(&orchard, &task), [older.clone(), again.clone()]);
    has(&older, "Older.txt");
    has(&again, "Again.txt");
    has(&newer.join("kept/p3-2"), "Newer.txt");
    orchard.stop();
}

/// Two copies mean different work under one name, and the first way back took one of them away.
#[test]
fn going_back_to_another_copy_brings_the_work_that_this_one_means() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    make_older(&place);
    let oldest = make_older(&place);
    let orchard = Orchard::start(&place);
    let kept = keeps(&orchard, &place, &task, 1, "First.txt");
    orchard.stop();
    let older = make_older(&place);
    assert_eq!(older, oldest + 1);
    Orchard::start(&place).stop();
    let first = went_back(&place, &[], &format!("{oldest}\n"));
    assert!(!kept.exists(), "this data has no such run");
    has(&first.join("kept/p3-1"), "First.txt");

    let orchard = Orchard::start(&place);
    assert_eq!(keeps(&orchard, &place, &task, 1, "Second.txt"), kept);
    orchard.stop();
    // The first one of that name is from yet another time.
    let decoy = place
        .data()
        .join("private/newer-2026-01-01-120000/kept/p3-1");
    fs::create_dir_all(&decoy).unwrap();
    fs::write(decoy.join("Decoy.txt"), "Decoy.txt").unwrap();
    let second = went_back(&place, &[], &format!("{older}\n"));
    has(&second.join("kept/p3-1"), "Second.txt");
    has(&decoy, "Decoy.txt");
    let orchard = Orchard::start(&place);
    assert_eq!(kept_by(&orchard, &task), std::slice::from_ref(&kept));
    has(&kept, "First.txt");
    orchard.stop();
}

#[test]
fn a_crash_while_going_back_loses_no_unfinished_work() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    let older = keeps(&orchard, &place, &task, 1, "Older.txt");
    orchard.stop();
    let number = make_older(&place).to_string();
    // What a run left whose folder was not looked at yet.
    let left = place.data().join("work/p3-1");
    fs::create_dir_all(&left).unwrap();
    fs::write(left.join("Left.txt"), "Left.txt").unwrap();
    let (same, mut steps) = (place.data().join("kept/p3-2"), 0);
    loop {
        Orchard::dies_at(&place, "data opened");
        fs::create_dir_all(&same).unwrap();
        fs::write(same.join("Newer.txt"), "Newer.txt").unwrap();
        let words = [&*number, "--runs-may-go-on"];
        let done = go_back(&place, &words, "", &format!("going back:{}", steps + 1));
        let is_over = done.status.success();
        if !is_over {
            steps += 1;
            went_back(&place, &[], "");
        }
        has(&older, "Older.txt");
        has(&left, "Left.txt");
        assert!(!same.exists(), "{steps}");
        let newest = newer(&place).pop_last().unwrap();
        has(&newest.join("kept/p3-2"), "Newer.txt");
        if is_over {
            break;
        }
    }
    assert!(steps > 6, "{steps}");
}

/// Nobody had looked at the folder of this run yet when the copy was made.
#[test]
fn what_a_run_left_without_an_end_is_found_after_going_back() {
    for since in ["nothing", "moved", "saved", "saved, no list"] {
        let place = Place::new();
        place.script("implement", "write Unsaved.txt Unsaved.txt\nhang\n");
        let orchard = Orchard::start(&place);
        let project = orchard.add_project(&place);
        let task = orchard.add_task(&project, "Quiet hours");
        orchard.start_phase(&task, PART);
        let work = place.data().join("work/p3-1");
        orchard.until(&task, PART, |_| work.join("Unsaved.txt").exists());
        let lock = lock_edits(&place, phase(&orchard.task(&task), PART), 1);
        if since != "moved" {
            fs::remove_dir(&lock).unwrap();
        }
        orchard.signal("-KILL");
        orchard.died();
        let number = make_older(&place);
        match since {
            "nothing" => Orchard::dies_at(&place, "data opened"),
            _ => Orchard::start(&place)
                .stop()
                .success()
                .then_some(())
                .unwrap(),
        }
        assert_eq!(work.exists(), since == "nothing");
        let _ = fs::remove_dir(&lock);
        if since == "saved, no list" {
            without_a_list(&place, number);
        }
        if since.starts_with("saved") {
            // Whoever did not read it to the end hears it again.
            let words = [&*number.to_string(), "--runs-may-go-on"];
            let told = go_back(&place, &words, "", "going back told");
            assert!(!told.status.success());
            is_saved(&String::from_utf8(told.stdout).unwrap(), "Unsaved.txt");
            let again = String::from_utf8(go_back(&place, &[], "", "").stdout).unwrap();
            is_saved(&again, "Unsaved.txt");
            let newest = newer(&place).pop_last().unwrap();
            let there = fs::read_to_string(newest.join("unfinished-work.txt")).unwrap();
            assert!(again.contains(&there), "{again}{there}");
            continue;
        }
        let said = says_going_back(&place, number);
        assert!(!said.contains("unfinished work"), "{since}: {said}");
        has(&work, "Unsaved.txt");
        // The older Orchard looks at it now, and keeps it for the owner.
        let orchard = Orchard::start(&place);
        if since == "nothing" {
            orchard.until(&task, PART, |one| one["run"]["setAside"]["files"] == 1);
        } else {
            // The copy has the lock too.
            orchard.until(&task, PART, |one| one["run"]["kept"].is_string());
            has(&kept_by(&orchard, &task)[0], "Unsaved.txt");
        }
        orchard.stop();
    }
}

/// As an Orchard from before 2026-12-27 left this copy.
fn without_a_list(place: &Place, number: i64) {
    let copy = before(place).join(format!("data-{number}"));
    fs::remove_file(copy.join("folders")).unwrap();
    let parts = fs::read_to_string(copy.join("parts")).unwrap();
    assert!(
        parts.contains("folders\n"),
        "nobody would see that it is gone"
    );
    fs::write(copy.join("parts"), parts.replace("folders\n", "")).unwrap();
}

fn says_going_back(place: &Place, number: i64) -> String {
    let words = [&*number.to_string(), "--runs-may-go-on"];
    let done = go_back(place, &words, "", "");
    assert!(done.status.success());
    String::from_utf8(done.stdout).unwrap()
}

/// The command says how to read edits that Git has, before anything about cleaning up.
fn is_saved(said: &str, file: &str) {
    let shows = said.lines().filter(|line| line.contains("  git -C "));
    // It is said for the data of now and for the older data.
    let shows: BTreeSet<_> = shows.collect();
    let [show] = *Vec::from_iter(shows) else {
        panic!("{said}")
    };
    assert!(shell(show).contains(&format!("+{file}")), "{said}");
    assert!(said.find(show) < said.find("What came after it"), "{said}");
}

/// Its folders can wait to be removed. Beside Orchard's data is the short way that Claude Code got to
/// one of them on a Mac.
#[cfg_attr(on_a_mac_too, doc = "Linux needs no short way")]
#[test]
fn going_back_leaves_no_way_that_leads_nowhere() {
    let place = Place::lasting();
    let given = claude_that_waits(&place);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    let older = make_older(&place);
    let (orchard, fail) = Orchard::start_and_fail_at(&place, "folders gone");
    orchard.tap("/api/accounts/claude/ask", &json!({}));
    let (path, mut body) = start(&orchard.task(&task), PART);
    orchard.choose(&mut body, "claude");
    orchard.tap(&path, &body);
    let working = orchard.until(&task, PART, |_| given.exists());
    let way = PathBuf::from(fs::read_to_string(&given).unwrap().trim());
    fs::write(&fail, "").unwrap();
    let run = phase(&working, PART);
    let stop = json!({ "generation": run["run"]["generation"] });
    orchard.tap(&format!("/api/phases/{}/stop", text(&run["id"])), &stop);
    orchard.until(&task, PART, |_| !fail.exists());
    assert!(orchard.stop().success());
    assert!(way.exists(), "its folders still wait");
    // Nobody can list the runs that wait. The next try goes on from there.
    let scratch = place.data().join("scratch");
    fs::set_permissions(&scratch, fs::Permissions::from_mode(0o300)).unwrap();
    let why = not_back(&place, &[], &format!("{older}\n"));
    fs::set_permissions(&scratch, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(why.contains("scratch"), "{why}");
    assert!(way.exists());
    went_back(&place, &[], "");
    assert!(fs::symlink_metadata(&way).is_err());
}

/// The Host dies while the first run of this phase works, and nobody has looked at its folder.
fn killed_at_work(orchard: Orchard, place: &Place, task: &str, file: &str) {
    place.script("implement", &format!("write {file} {file}\nhang\n"));
    orchard.start_phase(task, PART);
    let work = place.data().join("work/p3-1");
    orchard.until(task, PART, |_| work.join(file).exists());
    orchard.signal("-KILL");
    orchard.died();
}

/// The older Orchard would not know the agent, and would start another one beside it.
#[cfg_attr(on_a_mac_too, doc = "What still runs is found in another way")]
#[test]
fn nobody_goes_back_while_an_agent_of_the_newer_orchard_may_work() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    let older = make_older(&place);
    killed_at_work(Orchard::start(&place), &place, &task, "Mine.txt");

    let newer = number(&place);
    let why = not_back(&place, &[&older.to_string()], "");
    for part in [
        "Nothing was changed.",
        "Implement of \"Quiet hours\", run p3-1",
        "Start the newer Orchard once, so that it ends them, and stop it again.",
        "start no older program with this data",
    ] {
        assert!(why.contains(part), "{part:?} in {why}");
    }
    assert_eq!(number(&place), newer);
    has(&place.data().join("work/p3-1"), "Mine.txt");

    // The newer one ends it, and then nothing is in the way.
    let orchard = Orchard::start(&place);
    orchard.until(&task, PART, |one| one["run"]["setAside"]["files"] == 1);
    orchard.stop();
    went_back(&place, &[], &format!("{older}\n"));
    assert_eq!(number(&place), older);
}

/// Another run has the same name in data from before. That must not hide where the right work is.
#[test]
fn edits_that_the_newer_orchard_saved_are_named_beside_a_folder_with_the_same_name() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    let number = make_older(&place);
    let orchard = Orchard::start(&place);
    keeps(&orchard, &place, &task, 1, "Other.txt");
    orchard.stop();
    let first = went_back(&place, &[], &format!("{number}\n"));

    killed_at_work(Orchard::start(&place), &place, &task, "Mine.txt");
    make_older(&place);
    Orchard::start(&place).stop();
    let said = says_going_back(&place, number);
    is_saved(&said, "Mine.txt");
    let other = first.join("kept/p3-1");
    assert!(said.contains(other.to_str().unwrap()), "{said}");
    assert!(!said.contains(" && mv "), "that is another run's: {said}");

    // The older Orchard found nothing where the folder was. The next way back says it all the same.
    Orchard::start(&place).stop();
    make_older(&place);
    Orchard::start(&place).stop();
    is_saved(&says_going_back(&place, number), "Mine.txt");
}

/// An Orchard from before 2026-12-27 went back and took the folder away before anybody had looked at it.
/// So the older one wrote down that nothing was left.
#[test]
fn a_folder_that_an_earlier_way_back_took_from_work_is_named() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    killed_at_work(orchard, &place, &task, "Mine.txt");
    let away = place.data().join("private/newer-2026-12-26-120000/work");
    fs::create_dir_all(&away).unwrap();
    let away = away.canonicalize().unwrap().join("p3-1");
    fs::rename(place.data().join("work/p3-1"), &away).unwrap();
    Orchard::start(&place).stop();
    let looked = String::from_utf8(go_back(&place, &[], "\n", "").stdout).unwrap();
    assert!(looked.contains(away.to_str().unwrap()), "{looked}");

    let number = make_older(&place);
    Orchard::start(&place).stop();
    let said = says_going_back(&place, number);
    assert!(said.contains(away.to_str().unwrap()), "{said}");
    has(&away, "Mine.txt");
}

/// This copy has no list. The edits that it means are in Git, and another run has the place now.
#[test]
fn edits_in_git_are_named_although_another_run_has_the_place() {
    for is_kept in [false, true] {
        let place = Place::new();
        let orchard = Orchard::start(&place);
        let project = orchard.add_project(&place);
        let task = orchard.add_task(&project, "Quiet hours");
        orchard.stop();
        make_older(&place);
        let oldest = make_older(&place);
        killed_at_work(Orchard::start(&place), &place, &task, "Mine.txt");
        let older = make_older(&place);
        Orchard::start(&place).stop();
        without_a_list(&place, older);
        says_going_back(&place, oldest);

        let orchard = Orchard::start(&place);
        if is_kept {
            keeps(&orchard, &place, &task, 1, "Other.txt");
            orchard.stop();
        } else {
            killed_at_work(orchard, &place, &task, "Other.txt");
        }
        let said = says_going_back(&place, older);
        is_saved(&said, "Mine.txt");
        let other = place.data().canonicalize().unwrap();
        let other = other.join(["work/p3-1", "kept/p3-1"][usize::from(is_kept)]);
        has(&other, "Other.txt");
        let doubt = format!(
            "In {} is unfinished work of run p3-1, or of",
            other.display()
        );
        assert!(said.contains(&doubt), "{said}");
    }
}

/// The older of two copies had the folder at work, and the Orchard of that one saved it into Git.
#[test]
fn work_that_one_copy_kept_and_another_one_saved_is_named() {
    for is_same_second in [false, true] {
        let place = Place::new();
        let orchard = Orchard::start(&place);
        let project = orchard.add_project(&place);
        let task = orchard.add_task(&project, "Quiet hours");
        let lock = lock_edits(&place, phase(&orchard.task(&task), PART), 1);
        let lock = lock.strip_prefix(place.data()).unwrap();
        killed_at_work(orchard, &place, &task, "Mine.txt");
        make_older(&place);
        let oldest = make_older(&place);
        Orchard::start(&place).stop();
        has(&place.data().join("kept/p3-1"), "Mine.txt");
        let older = make_older(&place);
        Orchard::start(&place).stop();
        says_going_back(&place, oldest);
        has(&place.data().join("work/p3-1"), "Mine.txt");

        // The copy has the lock too.
        fs::remove_dir(place.data().join(lock)).unwrap();
        let orchard = Orchard::start(&place);
        orchard.until(&task, PART, |one| one["run"]["setAside"]["files"] == 1);
        orchard.stop();
        if is_same_second {
            another_went_back_in_every_second(&place);
            // Somebody's own backups know the edits by name, and do not have them.
            let saved = lock.with_extension("");
            let commit = fs::read_to_string(place.data().join(&saved)).unwrap();
            let saved = saved.strip_prefix("private/projects").unwrap();
            let earlier = newer(&place).pop_first().unwrap().join("private");
            let own = ["projects-old", "projects-1", "projects-02"].map(|name| earlier.join(name));
            for own in own
                .iter()
                .chain([&place.data().join("private/projects-old")])
            {
                let backup = own.join(saved);
                fs::create_dir_all(backup.parent().unwrap()).unwrap();
                fs::write(backup, &commit).unwrap();
            }
        }
        let said = says_going_back(&place, older);
        is_saved(&said, "Mine.txt");
        assert!(!said.contains("in no folder of newer data"), "{said}");
        if is_same_second {
            let second = newer(&place).into_iter();
            let second = second.filter(|one| one.join("private/projects-2").exists());
            assert_eq!(second.count(), 1, "{said}");
        }
    }
}

/// The next way back finds a folder with its name, whichever second it comes in.
fn another_went_back_in_every_second(place: &Place) {
    let make = "import os, sys, time\n\
                os.umask(0o077)\n\
                for n in range(300):\n    \
                    second = time.localtime(time.time() + n)\n    \
                    name = time.strftime('newer-%Y-%m-%d-%H%M%S', second)\n    \
                    os.makedirs(os.path.join(sys.argv[1], name, 'private/projects'), exist_ok=True)";
    let made = Command::new("python3")
        .args(["-c", make])
        .arg(place.data().join("private"))
        .status();
    assert!(made.unwrap().success());
}

/// Git had the edits already, and the Host died before the data said so.
#[test]
fn edits_that_git_has_and_the_older_data_does_not_know_are_named() {
    let place = Place::new();
    place.script("implement", "write Mine.txt Mine.txt\ncrash 3\n");
    let orchard = Orchard::start_and_die_at(&place, Some("aside kept"));
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.start_phase(&task, PART);
    orchard.died();
    let number = make_older(&place);
    Orchard::start(&place).stop();
    is_saved(&says_going_back(&place, number), "Mine.txt");
}

/// This copy has no list, and its run left nothing. What is there now is from a later run of that name.
#[test]
fn work_of_another_run_in_the_place_of_a_copy_without_a_list_is_named() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    make_older(&place);
    let oldest = make_older(&place);
    let orchard = Orchard::start(&place);
    place.script("implement", "crash 3\n");
    orchard.start_phase(&task, PART);
    orchard.until_status(&task, PART, "stopped");
    orchard.stop();
    let older = make_older(&place);
    Orchard::start(&place).stop();
    without_a_list(&place, older);
    let said = says_going_back(&place, oldest);
    assert!(!said.contains("unfinished work"), "{said}");
    let orchard = Orchard::start(&place);
    let kept = keeps(&orchard, &place, &task, 1, "Other.txt");
    orchard.stop();
    let said = says_going_back(&place, older);
    assert!(
        said.contains("or of another run with the same name"),
        "{said}"
    );
    assert!(said.contains(kept.to_str().unwrap()), "{said}");
}

/// Copies from before 2026-12-27 do not say which folders they mean, and going back took all away.
#[test]
fn the_command_names_work_that_an_earlier_way_back_took_away() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    let kept = keeps(&orchard, &place, &task, 1, "Older.txt");
    orchard.stop();
    let number = make_older(&place);
    let without_a_list = || without_a_list(&place, number);
    let back = || says_going_back(&place, number);

    // It is there, and no other one has its name.
    Orchard::start(&place).stop();
    without_a_list();
    let said = back();
    assert!(!said.contains("unfinished work"), "{said}");
    has(&kept, "Older.txt");

    // Now it is away, as the older program left it.
    Orchard::start(&place).stop();
    without_a_list();
    let away = place
        .data()
        .join("private/newer-2026-12-26-120000/kept/p3-1");
    fs::create_dir_all(away.parent().unwrap()).unwrap();
    fs::rename(&kept, &away).unwrap();
    let names = |said: &str| {
        let away = away.canonicalize().unwrap();
        let (kept, away) = (kept.display().to_string(), away.display().to_string());
        assert!(
            said.contains(&format!("is in {kept}, and it is not there.")),
            "{said}"
        );
        assert!(said.contains(&format!("\n  {away}\n")), "{said}");
        let first = said.find("Remove no folder named above").unwrap();
        assert!(
            said.find("What came after it").is_none_or(|at| first < at),
            "{said}"
        );
    };
    // Whoever only looks changes nothing.
    let looked = go_back(&place, &[], "\n", "");
    names(&String::from_utf8(looked.stdout).unwrap());
    let said = back();
    names(&said);
    assert!(!kept.exists() && away.exists());
    let puts = said
        .lines()
        .find_map(|line| line.split_once("is stopped: "));
    shell(puts.unwrap().1);
    has(&kept, "Older.txt");

    // Two have the name, and nobody noted which one it is.
    Orchard::start(&place).stop();
    without_a_list();
    fs::create_dir_all(&away).unwrap();
    let said = back();
    assert!(said.contains("or of another run with"), "{said}");
    has(&kept, "Older.txt");

    // The list says it surely.
    Orchard::start(&place).stop();
    let said = back();
    assert!(!said.contains("unfinished work"), "{said}");
    has(&kept, "Older.txt");

    // It is nowhere.
    Orchard::start(&place).stop();
    fs::remove_dir_all(&kept).unwrap();
    fs::remove_dir(&away).unwrap();
    let said = back();
    assert!(said.contains("in no folder of newer data either"), "{said}");
}

#[test]
fn an_upgrade_keeps_each_picture_and_never_reuses_its_number() {
    let place = Place::new();
    let image = include_bytes!("../crates/host/demo/agents/free-places-before.webp");
    fs::write(place.scripts().join("places.webp"), image).unwrap();
    place.script(
        "implement",
        r#"call get_brief {}
append quiet.txt Nothing rings.
call save_progress {"note": "Quiet"}
bring places.webp .orchard-proof/places.webp
call attach_evidence {"claim": "Places", "file": ".orchard-proof/places.webp"}
call finish_phase {"summary": "Quiet", "gaps": []}
finish
"#,
    );
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let add = |orchard: &Orchard, title: &str| {
        let task = orchard.add_task(&project, title);
        orchard.start_phase(&task, PART);
        orchard.until_status(&task, PART, "result");
        phase(&orchard.task(&task), PART)["evidence"][0]["file"]["id"]
            .as_i64()
            .unwrap()
    };
    let id = add(&orchard, "Places");
    let deleted = add(&orchard, "Yesterday");
    assert!(deleted > id);
    let url = format!("/api/evidence/{id}");
    assert_eq!(orchard.bytes(&url).1, image.as_slice());
    orchard.stop();

    // The previous table had the same columns and let SQLite reuse the last number.
    let schema = || {
        place
            .rows("SELECT sql FROM sqlite_master WHERE name='evidence_files'")
            .remove(0)
    };
    let old = schema().replace(" AUTOINCREMENT", "");
    place.rows("ALTER TABLE evidence_files RENAME TO saved_files");
    place.rows(&old);
    place.rows("INSERT INTO evidence_files SELECT * FROM saved_files");
    place.rows("DROP TABLE saved_files");
    place.rows(&format!("DELETE FROM evidence_files WHERE id={deleted}"));
    let older = make_older(&place);
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{older}")].into());
    assert_eq!(orchard.bytes(&url).1, image.as_slice());

    // Delete the highest number before any new file has been added on this version.
    place.rows("DELETE FROM evidence_files");
    let next = add(&orchard, "More places");
    assert!(next > id, "{id} was used again");
    assert!(next > deleted, "{deleted} was used again");
    assert!((1 << 40..1 << 53).contains(&next));
    orchard.stop();

    went_back(&place, &[], &format!("{older}\n"));
    assert_eq!(number(&place), older);
    assert_eq!(schema(), old);
    assert_eq!(
        place.rows("SELECT CAST(id AS TEXT) FROM evidence_files"),
        [id.to_string()]
    );
}

/// An Orchard before number 58 knows no snooze. What it had put away is settled after the update, and
/// is as it was after going back.
#[test]
fn a_thread_that_was_put_away_stays_so_through_an_update_and_back() {
    let place = Place::new();
    place.script(
        "thread",
        "call take_messages {}\ncall reply_to_owner {\"answers\": 1, \"text\": \"Yes.\"}\n\
         call finish {\"note\": \"Said so\"}\nfinish\n",
    );
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let begin = json!({ "text": "Is it?", "accountId": STAND_IN, "signedIn": STAND_IN });
    let id = text(&orchard.tap("/api/threads", &begin)["id"]).to_owned();
    let thread = |orchard: &Orchard| orchard.get(&format!("/api/threads/{id}"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let answered = loop {
        let now = thread(&orchard);
        if now["status"] == "idle" && now["isEnding"] == false {
            break now;
        }
        assert!(std::time::Instant::now() < deadline, "{now:#}");
        std::thread::sleep(std::time::Duration::from_millis(40));
    };
    let messages = format!("/api/threads/{id}/messages");
    assert!(orchard.get(&messages)[0]["receipt"].is_string());
    let away = format!("/api/threads/{id}/away");
    let put =
        json!({ "newest": answered["newest"], "generation": 1, "working": false, "away": true });
    orchard.tap(&away, &put);
    orchard.stop();
    let as_before = [
        "ALTER TABLE deliveries DROP COLUMN receipt",
        "ALTER TABLE lead_messages DROP COLUMN receipt",
        "ALTER TABLE thread_messages DROP COLUMN receipt",
        "DROP TRIGGER threads_away_update",
        "ALTER TABLE threads_away DROP COLUMN back",
        "ALTER TABLE threads_away DROP COLUMN until",
        "DROP TABLE wished_in",
    ];
    for change in as_before {
        place.rows(change);
    }
    let older = make_older(&place);

    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{older}")].into());
    let talk = orchard.get(&messages);
    assert_eq!(talk[0]["text"], "Is it?");
    assert!(talk[0].get("receipt").is_none());
    assert_eq!(thread(&orchard)["place"], "settled");
    let tomorrow = std::time::SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap()
        .as_millis()
        + 86_400_000;
    let mut snooze = put.clone();
    snooze["until"] = json!(u64::try_from(tomorrow).unwrap());
    assert_eq!(orchard.tap(&away, &snooze)["place"], "snoozed");
    orchard.stop();

    went_back(&place, &[], &format!("{older}\n"));
    assert_eq!(number(&place), older);
    for table in ["deliveries", "lead_messages", "thread_messages"] {
        let columns = format!("SELECT name FROM pragma_table_info('{table}') WHERE name='receipt'");
        assert!(place.rows(&columns).is_empty());
    }
    let kept = place.rows("SELECT id FROM threads_away");
    assert_eq!(kept, [&*id]);
    let columns = place.rows("SELECT name FROM pragma_table_info('threads_away')");
    assert!(!columns.contains(&"until".into()), "{columns:?}");
    let orchard = Orchard::start(&place);
    assert_eq!(thread(&orchard)["place"], "settled");
    orchard.stop();
}

/// Data from before number 52 does not say whom a run worked for. That counts again after every update,
/// also after one that was undone. So an answer to such a run is kept, and the owner continues it.
#[test]
fn after_going_back_and_updating_again_an_open_question_waits_for_the_owner() {
    let place = Place::new();
    place.script("implement", ASKS);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.start_phase(&task, PART);
    orchard.until_status(&task, PART, "asks");
    orchard.stop();
    place.rows("UPDATE runs SET signed_in=NULL RETURNING phase");
    let number = make_older(&place);
    place.script(
        "implement",
        "call take_messages {}\ncall finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n",
    );
    let answered = |orchard: &Orchard| {
        let (path, body) = answer_and_go_on(orchard, &orchard.task(&task));
        orchard.tap(&path, &body);
        let ended = |phase: &Value| phase["goesOn"]["holds"] == false;
        let shown = orchard.until(&task, PART, ended);
        assert_eq!(shown["requests"][0]["state"], "answered");
        std::thread::sleep(std::time::Duration::from_millis(600));
        let shown = orchard.task(&task);
        assert_eq!(phase(&shown, PART)["run"]["generation"], 1);
        assert_eq!(phase(&shown, PART)["status"], "continue");
    };

    let orchard = Orchard::start(&place);
    answered(&orchard);
    orchard.stop();
    went_back(&place, &[], &format!("{number}\n"));
    assert_eq!(self::number(&place), number);

    let orchard = Orchard::start(&place);
    let again = orchard.task(&task);
    assert_eq!(open_question(&again)["state"], "open", "as it was then");
    answered(&orchard);
    orchard.resume(&task, PART);
    orchard.until_status(&task, PART, "result");
    orchard.stop();
}

/// The copy still has a yes that the owner took back since, and one that was used since.
#[test]
fn going_back_brings_no_used_or_withdrawn_yes_back() {
    let place = Place::new();
    let does = "call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n";
    for script in ["implement", "verify"] {
        place.script(script, does);
    }
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let titles = ["Used", "Withdrawn"];
    let [used, withdrawn] = titles.map(|title| orchard.add_task(&project, title));
    for task in [&used, &withdrawn] {
        orchard.start_phase(task, PART);
        orchard.until_status(task, PART, "result");
        let (path, body) = by_itself(&orchard, &orchard.task(task), STAND_IN, &["Verify"]);
        orchard.tap(&path, &body);
    }
    orchard.stop();
    let number = make_older(&place);
    let open = || place.rows("SELECT task FROM beforehand WHERE ended IS NULL ORDER BY number");
    assert_eq!(open(), [used.clone(), withdrawn.clone()]);

    let orchard = Orchard::start(&place);
    let ask = json!({ "number": orchard.task(&withdrawn)["startsItself"]["number"] });
    orchard.tap(&format!("/api/tasks/{withdrawn}/ask-first"), &ask);
    orchard.accept(&used, PART, true);
    orchard.until_status(&used, "Verify", "result");
    orchard.stop();
    went_back(&place, &[], &format!("{number}\n"));
    assert_eq!(self::number(&place), number);
    assert_eq!(open(), [""; 0], "the older Orchard finds none either");

    let orchard = Orchard::start(&place);
    for task in [&used, &withdrawn] {
        assert_eq!(orchard.task(task)["startsItself"]["holds"], false);
        orchard.accept(task, PART, true);
    }
    // Only their own tap starts it. By then the Host has looked several times for what may start.
    std::thread::sleep(std::time::Duration::from_millis(900));
    for task in [&used, &withdrawn] {
        let shown = orchard.task(task);
        assert_eq!(phase(&shown, "Verify")["status"], "ready");
        assert_eq!(phase(&shown, "Verify")["run"], Value::Null);
    }
    orchard.start_phase(&withdrawn, "Verify");
    orchard.until_status(&withdrawn, "Verify", "result");
    orchard.stop();
}

/// Restore the two views as well. An upgrade must replace their old definitions before a
/// reader can belong to the task of its flag.
fn before_log_readers(place: &Place) {
    let view = |name| {
        place
            .rows(&format!(
                "SELECT sql FROM sqlite_schema WHERE name='{name}'"
            ))
            .remove(0)
    };
    // Before lines, the view already lacks review_task.
    let facts = view("phase_facts")
        .replace("p.rollout, ", "")
        .replace("p.review_task, ", "");
    place.rows(&format!("DROP VIEW phase_facts; {facts}"));
    place.rows(
        "DROP VIEW phase_owners;
        CREATE VIEW phase_owners AS
        SELECT p.space, p.id AS phase, coalesce(p.task, '') AS task,
            iif(p.task IS NULL, coalesce(p.project, t.id, ''), '') AS project
        FROM phases p LEFT JOIN threads t ON t.space = p.space AND t.phase = p.id",
    );
    for change in [
        "DROP TRIGGER logs_of_another_step",
        "DROP TRIGGER found_is_answered",
        "DROP TABLE log_readings",
        "DROP TABLE log_readers",
        "DROP TABLE logs_go_to",
        "ALTER TABLE phases DROP COLUMN review_task",
        "ALTER TABLE phases DROP COLUMN rollout",
        "ALTER TABLE rollouts DROP COLUMN found",
    ] {
        place.rows(change);
    }
}

#[test]
fn going_back_before_log_readers_restores_the_previous_views_and_data() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    let previous = make_older(&place);
    before_log_readers(&place);
    let schema = || {
        place.rows(
            "SELECT sql FROM sqlite_schema WHERE name IN
        ('phases','rollouts','log_readings','log_readers','logs_go_to','phase_owners','phase_facts')
        ORDER BY name",
        )
    };
    let old = schema();
    assert_eq!(old.len(), 4);
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{previous}")].into());
    let now = schema();
    assert_eq!(now.len(), 7);
    for view in ["phase_owners", "phase_facts"] {
        assert!(
            now.iter()
                .any(|sql| sql.starts_with(&format!("CREATE VIEW {view} "))
                    && sql.contains("p.rollout")
                    && sql.contains("p.review_task"))
        );
    }
    assert!(place.rows("SELECT provider FROM logs_go_to").is_empty());
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
    went_back(&place, &[], &format!("{previous}\n"));
    assert_eq!(schema(), old);
    assert_eq!(number(&place), previous);
    let orchard = start_older(&place);
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
}

fn before_lines(place: &Place) {
    place.in_database(async |db| {
        let old = concat!(
            "PRAGMA foreign_keys=OFF; PRAGMA legacy_alter_table=ON;",
            include_str!("one-change-each.sql"),
            "ALTER TABLE beforehand_phases DROP COLUMN request_stop;
             ALTER TABLE phases DROP COLUMN place; ALTER TABLE phases DROP COLUMN line;
             ALTER TABLE sendings DROP COLUMN line;
             ALTER TABLE create_wishes DROP COLUMN line;
             DROP TABLE lines;"
        );
        sqlx::raw_sql(old).execute(db).await.unwrap();
    });
}

#[test]
fn going_back_before_lines_restores_the_one_change_of_a_task() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Quiet hours");
    let original = orchard.task(&task);
    orchard.stop();
    let previous = make_older(&place);
    before_lines(&place);
    let schema = || {
        place.rows("SELECT sql FROM sqlite_schema WHERE name IN
        ('phases','sendings','create_wishes','lines','phase_facts','task_results','sent_once','one_wish','beforehand_phases')
        ORDER BY name")
    };
    let old = schema();
    assert_eq!(old.len(), 8);
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{previous}")].into());
    assert_eq!(schema().len(), 9);
    assert_eq!(
        place.rows("SELECT task FROM lines"),
        std::slice::from_ref(&task)
    );
    assert_eq!(orchard.task(&task)["phases"], original["phases"]);
    orchard.stop();
    went_back(&place, &[], &format!("{previous}\n"));
    assert_eq!(schema(), old);
    assert_eq!(number(&place), previous);
    let orchard = start_older(&place);
    assert_eq!(orchard.task(&task)["phases"], original["phases"]);
    orchard.stop();
}

mod before_holds;

fn before_holds(place: &Place) {
    before_lines(place);
    for change in before_holds::BEFORE_HOLDS {
        place.rows(change);
    }
}

#[test]
fn going_back_before_merge_holds_restores_the_original_actions_and_settings() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Quiet hours");
    let here = format!("/api/projects/{project}/needs-person");
    let kept = orchard.tap(&here, &json!({ "action": "merge" }));
    orchard.stop();
    let previous = make_older(&place);
    before_holds(&place);
    let schema = || {
        place.rows(
            "SELECT sql FROM sqlite_schema WHERE name IN
        ('needs_person','needs_person_once','needs_person_insert','needs_person_update',
        'actions_for_owner','artifact_actions','artifacts','same_changes','artifact_addresses',
        'artifacts_at_address','merge_failures','sending_results','sending_result_changed','drafts_insert') ORDER BY name",
        )
    };
    let old = schema();
    assert_eq!(old.len(), 8);
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{previous}")].into());
    assert_eq!(schema().len(), 14);
    assert_eq!(orchard.get(&here), kept);
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
    went_back(&place, &[], &format!("{previous}\n"));
    assert_eq!(schema(), old);
    assert_eq!(number(&place), previous);
    let orchard = start_older(&place);
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
}

/// The older Orchard knows about the approved start but cannot see the later setting.
#[test]
fn going_back_starts_nothing_that_was_kept_for_a_person() {
    let place = Place::new();
    let does = "call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n";
    for script in ["implement", "verify"] {
        place.script(script, does);
    }
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.start_phase(&task, PART);
    orchard.until_status(&task, PART, "result");
    let (path, body) = by_itself(&orchard, &orchard.task(&task), STAND_IN, &["Verify"]);
    orchard.tap(&path, &body);
    orchard.stop();
    let number = make_older(&place) - 1;
    place.rows(&format!("PRAGMA user_version = {number}"));
    before_holds(&place);
    before_log_readers(&place);
    for change in [
        "DROP TABLE needs_person",
        "DROP TABLE opening_needed_person",
        "DROP TRIGGER limits_revoke",
        "ALTER TABLE artifact_actions DROP COLUMN kept",
        "ALTER TABLE artifact_actions DROP COLUMN does",
        "ALTER TABLE beforehand_phases DROP COLUMN rested",
        "ALTER TABLE rollouts DROP COLUMN next_turn",
        "ALTER TABLE rollouts DROP COLUMN waited_for",
        "ALTER TABLE interrupts DROP COLUMN turn",
    ] {
        place.rows(change);
    }
    let schema = || {
        place.rows("SELECT sql FROM sqlite_schema WHERE type='table' AND name IN
        ('needs_person','opening_needed_person','artifact_actions','beforehand_phases','rollouts','interrupts')
        ORDER BY name")
    };
    let old = schema();
    assert_eq!(old.len(), 4);
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{number}")].into());
    assert_eq!(schema().len(), 6);
    let here = format!("/api/projects/{project}/needs-person");
    assert_eq!(orchard.get(&here)[0]["here"], Value::Null);
    let kept = orchard.tap(&here, &json!({ "action": "start" }));
    assert_eq!(kept[0]["here"]["number"], 1);
    orchard.accept(&task, PART, true);
    let says = "Starting an agent always needs a person in “";
    let rests = |task: &Value| {
        let stuck = task["startsItself"]["stuck"].as_str();
        stuck.is_some_and(|why| why.contains(says))
    };
    until("it says why it waits", || {
        let shown = orchard.task(&task);
        rests(&shown).then_some(shown)
    });
    std::thread::sleep(std::time::Duration::from_millis(900));
    assert_eq!(phase(&orchard.task(&task), "Verify")["status"], "ready");
    orchard.stop();
    went_back(&place, &[], &format!("{number}\n"));
    assert_eq!(schema(), old);

    let orchard = start_older(&place);
    orchard.accept(&task, PART, true);
    std::thread::sleep(std::time::Duration::from_millis(900));
    let shown = orchard.task(&task);
    assert_eq!(phase(&shown, "Verify")["run"], Value::Null);
    assert_eq!(shown["startsItself"]["holds"], false);
    orchard.stop();
}

/// The Orchard of before. With `ORCHARD_OLDER` it is really an older program, by its path.
fn start_older(place: &Place) -> Orchard {
    match std::env::var_os("ORCHARD_OLDER") {
        Some(program) => Orchard::start_build(Path::new(&program), place, None),
        None => Orchard::start(place),
    }
}

#[test]
fn review_terms_need_their_own_allow_and_going_back_restores_no_right() {
    let outside = Outside::new();
    let place = &outside.place;
    let file = outside.kind("artifact-type.json");
    let before = fs::read(&file).unwrap();
    let older = start_older(place);
    agree(&older);
    let old = shown(&older);
    assert!(old.get("supports").is_none());
    older.stop();
    let previous = if std::env::var_os("ORCHARD_OLDER").is_some() {
        number(place)
    } else {
        place.rows("DROP VIEW visible_artifact_news; DROP VIEW visible_artifact_entries");
        for column in [
            "artifacts DROP COLUMN review_account_since",
            "artifacts DROP COLUMN review_entries",
            "artifacts DROP COLUMN review_since",
            "artifacts DROP COLUMN access_denied",
            "artifacts DROP COLUMN details",
            "artifact_entries DROP COLUMN recipient",
            "artifact_news DROP COLUMN recipient",
            "artifact_actions DROP COLUMN permission",
            "kind_overrides DROP COLUMN grants_rest",
            "action_rules DROP COLUMN grants_rest",
        ] {
            place.rows(&format!("ALTER TABLE {column}"));
        }
        make_older(place)
    };
    let mut manifest: Value = serde_json::from_slice(&before).unwrap();
    manifest["supports"] = json!({"family":"change_request", "parts":["diff"]});
    fs::write(&file, manifest.to_string()).unwrap();
    let orchard = Orchard::start(place);
    let pending = shown(&orchard);
    assert!(pending.get("agreedAt").is_none());
    let path = format!("{KIND}/agree");
    for change in ["service", "supports"] {
        let shown_before = shown(&orchard);
        if change == "service" {
            manifest["service"] = json!("Example");
        } else {
            manifest["supports"]["parts"] = json!(["diff", "votes"]);
        }
        fs::write(&file, manifest.to_string()).unwrap();
        orchard.refused(&path, &json!({"shown":shown_before["shown"]}));
        assert!(shown(&orchard).get("agreedAt").is_none());
    }
    fs::write(&file, &before).unwrap();
    assert_eq!(shown(&orchard)["agreedAt"], old["agreedAt"]);
    fs::write(&file, manifest.to_string()).unwrap();
    agree(&orchard);
    orchard.stop();
    went_back(place, &[], &format!("{previous}\n"));
    assert_eq!(number(place), previous);
    assert!(
        place
            .rows("SELECT name FROM pragma_table_info('artifacts') WHERE name='details'")
            .is_empty()
    );
    let older = start_older(place);
    let kinds = older.get("/api/kinds");
    if std::env::var_os("ORCHARD_OLDER").is_some() {
        assert!(
            !kinds["attached"]
                .as_array()
                .unwrap()
                .iter()
                .any(|one| one["id"] == "example/switch-file")
        );
        assert!(!kinds["refused"].as_array().unwrap().is_empty());
    }
    fs::write(file, before).unwrap();
    assert!(shown(&older).get("agreedAt").is_none());
    agree(&older);
    older.stop();
}

/// What the owner allowed once goes on acting for ever. So a copy must not bring one back that they took
/// back since, and only the newer data knows which. All of these end, and the owner agrees again.
#[test]
fn going_back_lets_nothing_act_that_the_owner_only_allowed_before() {
    let outside = Outside::new();
    let place = &outside.place;
    let orchard = start_older(place);
    let project = orchard.add_project(place);
    let task = orchard.add_task(&project, "New menu");
    orchard.add_lead(&project);
    let lead = json!({ "accountId": STAND_IN, "startsItself": true });
    assert_eq!(shown_lead(&orchard)["startsItself"], true);
    agree(&orchard);
    let artifact = link(&orchard, &outside, "new-menu", &task);
    let rules = format!("/api/projects/{project}/rules");
    let rule = json!({
        "kindId": "example/switch-file", "action": "set_percent", "who": "by_itself",
        "conditions": [{ "field": "test", "is": "passed" }],
        "input": [{ "name": "percent", "is": 50 }],
        "shown": shown(&orchard)["shown"], "number": 0,
    });
    let there = orchard.tap(&rules, &rule);
    orchard.tap("/api/readers", &json!({ "name": "My notes" }));
    orchard.stop();
    let number = match std::env::var_os("ORCHARD_OLDER") {
        Some(_) => self::number(place),
        None => make_older(place),
    };
    assert!(number < orchard_store::VERSION);

    // The owner takes all of it back.
    let orchard = Orchard::start(place);
    let kind = shown(&orchard);
    let mut none = rule.clone();
    none.as_object_mut().unwrap().remove("who");
    none["number"] = there["rules"][0]["number"].clone();
    assert_eq!(orchard.tap(&rules, &none)["rules"], json!([]));
    let off = json!({ "startsItself": false, "was": lead });
    orchard.tap(&format!("/api/projects/{project}/lead"), &off);
    let reader = orchard.get("/api/readers")[0]["id"].clone();
    let path = format!("/api/readers/{}/take-back", text(&reader));
    orchard.tap(&path, &json!({}));
    orchard.tap(
        &format!("{KIND}/take-back"),
        &json!({ "at": kind["yesAt"] }),
    );
    orchard.stop();
    went_back(place, &[], &format!("{number}\n"));
    assert_eq!(self::number(place), number);

    let version = place.rows("SELECT version FROM artifacts").remove(0);
    outside.change("new-menu", |switch| {
        switch["test"] = json!({ "about": version, "says": "passed" });
    });
    let asked = outside.asked().len();
    // It is time for another look.
    place.sql("UPDATE artifacts SET asked_at=NULL, not_before=NULL");
    let orchard = start_older(place);
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert_eq!(outside.says("new-menu")["percent"], 10);
    assert_eq!(outside.asked().len(), asked, "its program ran");
    assert_eq!(orchard.get(&rules)["rules"], json!([]));
    assert_eq!(shown_lead(&orchard)["startsItself"], false);
    assert_eq!(orchard.get("/api/readers"), json!([]));
    let files = fs::read_dir(place.data().join("private/readers")).unwrap();
    assert_eq!(
        files.count(),
        0,
        "a tool that was taken away can read again"
    );

    // Agreeing to the artifact type again is no yes to the rule.
    agree(&orchard);
    look(&orchard, &artifact);
    std::thread::sleep(std::time::Duration::from_millis(900));
    assert_eq!(outside.says("new-menu")["percent"], 10);
    // The owner can allow each of them again.
    let mut again = rule;
    again["shown"] = shown(&orchard)["shown"].clone();
    orchard.tap(&rules, &again);
    if std::env::var_os("ORCHARD_OLDER").is_none() {
        allow_changes(&orchard, &artifact, &task);
    }
    look(&orchard, &artifact);
    until("acted", || {
        (outside.says("new-menu")["percent"] == 50).then_some(())
    });
    orchard.stop();
}

/// Orchard adds accepted work to the repository by itself, also later if something was in the way. The
/// owner can have taken their yes back in between, and the older Orchard would add it all the same.
#[test]
fn accepted_work_that_the_owner_took_back_since_does_not_arrive_after_going_back() {
    for since in ["reopened", "dropped", "unreadable", "nothing"] {
        let place = Place::new();
        let done = "call finish_phase {\"summary\": \"Done\", \"gaps\": []}\nfinish\n";
        place.script(
            "implement",
            &format!("== run 1\nwrite quiet.txt Hush\n{done}== run 2\nwrite quiet.txt Low\n{done}"),
        );
        place.script("verify", done);
        let orchard = start_older(&place);
        let project = orchard.add_project_with(&place, &json!([]));
        let task = orchard.add_task(&project, "Quiet hours");
        orchard.start_phase(&task, PART);
        let view = orchard.until_status(&task, PART, "result");
        let branch = text(&phase(&view, PART)["branch"]).to_owned();
        place.git(&["branch", &branch, "main"]);
        let implement = phase(&orchard.accept(&task, PART, true), PART).clone();
        assert_eq!(implement["delivery"]["state"], "failed", "{implement}");
        orchard.start_phase(&task, "Verify");
        orchard.until_status(&task, "Verify", "result");
        let view = orchard.accept(&task, "Verify", true);
        let verify = phase(&view, "Verify").clone();
        orchard.stop();
        let number = match std::env::var_os("ORCHARD_OLDER") {
            Some(_) => self::number(&place),
            None => make_older(&place),
        };

        let orchard = Orchard::start(&place);
        match since {
            "dropped" => {
                let body = dropping(&orchard.task(&task));
                orchard.tap(&format!("/api/tasks/{task}/drop"), &body);
            }
            "reopened" => {
                let reopen = json!({
                    "resultId": implement["result"]["id"], "publication": 1, "undoes": [verify["result"]["id"]], "closes": [],
                    "saves": [{ "phaseId": verify["id"], "number": verify["save"]["number"] }],
                    "note": "No, not like this.",
                });
                let path = format!("/api/phases/{}/reopen", text(&implement["id"]));
                orchard.tap(&path, &reopen);
            }
            _ => {}
        }
        orchard.stop();
        place.git(&["branch", "-D", &branch]);
        let arguments: &[&str] = match since {
            "unreadable" => {
                fs::write(place.data().join("private/orchard.db"), "nothing").unwrap();
                &["--runs-may-go-on"]
            }
            _ => &[],
        };
        went_back(&place, arguments, &format!("{number}\n"));

        let there = || place.git(&["for-each-ref", "--format=%(refname:short)", "refs/heads"]);
        let orchard = start_older(&place);
        if since == "nothing" {
            until("arrived", || there().contains(&branch).then_some(()));
            let view = orchard.task(&task);
            assert_eq!(phase(&view, PART)["status"], "done", "{view}");
            assert_eq!(phase(&view, "Verify")["status"], "done", "{view}");
            orchard.stop();
            continue;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert!(!there().contains(&branch), "{since}: it came by itself");
        let view = orchard.task(&task);
        assert_eq!(phase(&view, PART)["status"], "stopped", "{view}");
        // Verify looked at the work that the owner did not want.
        assert_eq!(phase(&view, "Verify")["status"], "blocked", "{view}");
        let inbox = orchard.get("/api/inbox").to_string();
        assert!(inbox.contains("You accepted this work"), "{inbox}");
        let (path, mut again) = resume(&view, PART);
        if number < 54 {
            // An older program with `ORCHARD_OLDER` still asked for this.
            again["reviewed"] = false.into();
        }
        orchard.tap(&path, &again);
        orchard.until(&task, PART, |one| {
            one["status"] == "result" && one["run"]["generation"] == 2
        });
        let view = orchard.accept(&task, PART, true);
        assert_eq!(
            phase(&view, PART)["delivery"]["state"],
            "delivered",
            "{view}"
        );
        assert_eq!(phase(&view, "Verify")["status"], "continue", "{view}");
        let file = format!("{branch}:quiet.txt");
        assert!(place.git(&["show", &file]).contains("Low"));
        orchard.stop();
    }
}

fn shown_lead(orchard: &Orchard) -> Value {
    orchard.get("/api/projects")[0]["lead"].clone()
}

/// A copy from before there was any of this has nothing to end.
#[test]
fn an_older_copy_without_approvals_goes_back_as_before() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    orchard.stop();
    place.rows("DROP TRIGGER limits_account");
    place.rows("DROP VIEW task_paces; DROP TABLE beforehand_phases; DROP TABLE beforehand");
    let number = make_older(&place);
    Orchard::start(&place).stop();
    went_back(&place, &[], &format!("{number}\n"));
    assert_eq!(self::number(&place), number);
    Orchard::start(&place).stop();
}

#[cfg_attr(on_a_mac_too, doc = "A terminal, and a lock")]
#[test]
fn going_back_changes_nothing_without_a_whole_copy_that_the_owner_names() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let why = not_back(&place, &["1"], "");
    assert!(why.contains("Another Orchard already runs"), "{why}");
    orchard.stop();
    let why = not_back(&place, &[], "");
    assert!(why.contains("There is no copy"), "{why}");

    fs::create_dir_all(place.data().join("private/projects")).unwrap();
    let older = make_older(&place);
    Orchard::start(&place).stop();
    let is_as_before = || {
        assert_eq!(number(&place), older + 1);
        assert_eq!(newer(&place), [].into());
        assert!(!place.data().join("private/going-back").exists());
    };
    let why = not_back(&place, &["1"], "");
    assert!(
        why.contains("There is no copy 1, so nothing was changed"),
        "{why}"
    );
    is_as_before();
    let missing = format!("{}\n", orchard_store::VERSION + 1);
    for typed in ["\n", &missing, "no\n"] {
        let left = go_back(&place, &[], typed, "");
        let said = String::from_utf8(left.stdout).unwrap();
        assert!(left.status.success(), "{said}");
        let data = place.data().canonicalize().unwrap();
        let shown = format!("the data in {}:\n  {older}", data.display());
        assert!(said.contains(&shown), "{said}");
        for asked_again in [
            "asks you again",
            "work that starts by itself, with its next tries",
            "the rules for what happens without asking you",
            "a Lead that starts by itself",
            "accounts that start work by themselves, and their budget",
            "people whose comments go to an agent",
            "plugins with their accounts",
            "connect each of them again",
            "is open again, with the phases after it, if you opened it again",
            "Checks that still waited do not run.",
            "A project that you paused",
        ] {
            assert!(said.contains(asked_again), "{asked_again}: {said}");
        }
        assert!(said.contains("Nothing was changed."), "{said}");
        is_as_before();
    }
    let said = in_a_terminal(&place, older, "no");
    assert!(said.contains(&format!("go back to {older}")), "{said}");
    assert!(said.contains("asks you again"), "{said}");
    assert!(said.contains("Nothing was changed."), "{said}");
    is_as_before();

    let copy = before(&place).join(format!("data-{older}/orchard.db"));
    let whole = fs::read(&copy).unwrap();
    let is_not_whole = || {
        let why = not_back(&place, &[&older.to_string()], "");
        assert!(
            why.contains("is no whole copy") && why.contains("nothing was changed"),
            "{why}"
        );
        is_as_before();
    };
    fs::write(&copy, &whole[..whole.len() / 2]).unwrap();
    is_not_whole();
    Orchard::start(&place).stop();
    fs::write(&copy, whole).unwrap();
    let (part, away) = (copy.with_file_name("projects"), place.path("away"));
    fs::rename(&part, &away).unwrap();
    is_not_whole();
    fs::rename(&away, &part).unwrap();
    let list = copy.with_file_name("parts");
    let parts = fs::read_to_string(&list).unwrap();
    assert!(parts.lines().any(|name| name == "projects"), "{parts}");
    fs::rename(&list, &away).unwrap();
    is_not_whole();
    fs::rename(&away, &list).unwrap();

    // The data is that old already.
    make_older(&place);
    let why = not_back(&place, &[&older.to_string()], "");
    assert!(why.contains("There is no copy"), "{why}");

    place.rows(&format!(
        "PRAGMA user_version = {}",
        orchard_store::VERSION + 1
    ));
    let why = not_back(&place, &[&older.to_string()], "");
    let data = place.data().canonicalize().unwrap();
    let whose = format!("/orchard' go-back --data {}", data.display());
    assert!(why.contains(&whose), "{why}");
    let why = String::from_utf8(ends(&place, ("ORCHARD_NOTHING", "")).stderr).unwrap();
    assert!(why.contains("with `go-back`"), "{why}");
}

/// Data that nobody can read is a reason to go back, and also hides what still works.
#[cfg_attr(on_a_mac_too, doc = "Rights of files and closed folders")]
#[test]
fn going_back_from_data_that_nobody_can_read_needs_a_word_and_says_when_it_is_half_done() {
    let place = Place::new();
    Orchard::start(&place).stop();
    let older = make_older(&place);
    Orchard::start(&place).stop();
    let database = place.data().join("private/orchard.db");
    fs::write(&database, "Nobody can read this.").unwrap();
    let word = older.to_string();
    let why = not_back(&place, &[&word], "");
    assert!(why.contains("Nobody can read in this data"), "{why}");
    let same = format!("{} {older} --runs-may-go-on", the_command(&place));
    assert!(why.contains(&same), "{why}");
    assert!(!place.data().join("private/going-back").exists());

    let words = [&*word, "--runs-may-go-on"];
    let broke_off = go_back(&place, &words, "", "going back:1");
    assert!(!broke_off.status.success());
    let step = place.data().join("private/going-back/newer");
    let mode = |mode| fs::set_permissions(&step, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o644);
    let why = not_back(&place, &[], "");
    assert!(
        why.contains("Going back has begun and is not finished."),
        "{why}"
    );
    assert!(why.contains("going-back/newer"), "{why}");
    assert!(why.contains(&the_command(&place)), "{why}");
    mode(0o600);
    let kept = went_back(&place, &[], "");
    assert_eq!(number(&place), older);
    let kept = fs::read_to_string(kept.join("private/orchard.db")).unwrap();
    assert_eq!(kept, "Nobody can read this.");
}

#[cfg_attr(on_a_mac_too, doc = "Whole folders are moved by other calls")]
#[test]
fn going_back_can_break_off_after_every_step() {
    let place = Place::new();
    Orchard::start(&place).stop();
    let older = make_older(&place).to_string();
    let mark = |all: &[&str], name: &str| {
        for folder in all {
            let folder = place.data().join(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(name), name).unwrap();
        }
    };
    let returns = ["private/projects", "private/notes"];
    mark(&returns, "older");
    let marks = [
        "work",
        "kept",
        "private/runs",
        "private/waits",
        "private/conversations",
        "private/projects",
        "private/notes",
    ];
    // Of a run that the older data does not know, beside folders that stay.
    let of_run = ["private/plugin-notes/p99-1", "private/tool-logs/p99-1.log"];
    let mut steps = 0;
    loop {
        Orchard::start(&place).stop();
        mark(&marks, "newer");
        mark(&of_run, "newer");
        let at = format!("going back:{}", steps + 1);
        let done = go_back(&place, &[&older], "", &at);
        let is_over = done.status.success();
        if !is_over {
            steps += 1;
            let said = ends(&place, ("ORCHARD_NOTHING", ""));
            let why = String::from_utf8_lossy(&said.stderr);
            assert!(why.contains(&the_command(&place)), "{at}: {why}");
            went_back(&place, &[], "");
        }
        assert_eq!(number(&place).to_string(), older, "{at}");
        let newest = newer(&place).pop_last().unwrap();
        for folder in marks.iter().chain(&of_run) {
            let mark = Path::new(folder).join("newer");
            assert!(!place.data().join(&mark).exists(), "{at}: {mark:?}");
            assert!(newest.join(&mark).exists(), "{at}: {mark:?}");
        }
        for folder in returns {
            let mark = place.data().join(folder).join("older");
            assert!(mark.exists(), "{at}: {mark:?}");
        }
        assert!(newest.join("private/orchard.db").exists(), "{at}");
        if is_over {
            break;
        }
    }
    assert_eq!(steps, 15);
}

#[cfg_attr(on_a_mac_too, doc = "Whole folders are moved by other calls")]
#[test]
fn a_kill_in_the_middle_costs_no_copy_and_only_the_last_three_stay() {
    let place = Place::new();
    Orchard::start(&place).stop();
    let number = make_older(&place);
    // The last ones are the owner's.
    let owned = [
        "data-1-keep",
        "data-3 copy",
        ".data-holiday.old",
        ".new.notes.old",
    ];
    for old in ["data-1", "data-2", "data-3"].iter().chain(&owned) {
        fs::create_dir_all(before(&place).join(old)).unwrap();
    }
    fs::set_permissions(before(&place), fs::Permissions::from_mode(0o700)).unwrap();
    // As the Host left it that died while it copied.
    fs::create_dir_all(before(&place).join("new/projects")).unwrap();
    // Or removed one.
    fs::create_dir_all(before(&place).join(".data-1.12-0.old/projects")).unwrap();
    fs::create_dir_all(before(&place).join(".new.12-1.old/projects")).unwrap();
    let made = format!("data-{number}");
    for _ in 0..2 {
        let said = ends(&place, ("ORCHARD_DIE_AT", "upgraded")).stdout;
        let said = String::from_utf8(said).unwrap();
        assert!(
            said.contains(&made) && said.contains(&the_command(&place)),
            "{said}"
        );
        assert_eq!(self::number(&place), number, "it was already upgraded");
        let all = ["data-1", "data-2", "data-3", &made].map(String::from);
        assert_eq!(
            copies(&place),
            all.into_iter().chain(owned.map(String::from)).collect()
        );
    }
    Orchard::start(&place).stop();
    assert_eq!(self::number(&place), number + 1);
    let left = ["data-2", "data-3", &made].map(String::from);
    assert_eq!(
        copies(&place),
        left.into_iter().chain(owned.map(String::from)).collect()
    );

    // Nothing is copied without an upgrade.
    fs::remove_dir_all(before(&place)).unwrap();
    Orchard::start(&place).stop();
    assert!(!before(&place).exists());
}

#[test]
fn without_a_copy_nothing_is_upgraded() {
    let place = Place::new();
    Orchard::start(&place).stop();
    let number = make_older(&place);
    fs::write(before(&place), "In the way").unwrap();
    let said = ends(&place, ("ORCHARD_NOTHING", ""));
    assert!(!said.status.success());
    let why = String::from_utf8_lossy(&said.stderr);
    assert!(why.contains("so nothing was changed"), "{why}");
    assert!(why.contains("is not a folder"), "{why}");
    assert_eq!(self::number(&place), number);

    fs::remove_file(before(&place)).unwrap();
    Orchard::start(&place).stop();
    assert_eq!(self::number(&place), number + 1);
}

#[test]
fn going_back_across_both_steps_restores_the_original_rules_and_sendings() {
    let place = Place::new();
    fs::create_dir_all(place.data()).unwrap();
    fs::set_permissions(place.data(), fs::Permissions::from_mode(0o700)).unwrap();
    place.new_database(include_str!("from-44.sql"));
    let named = "SELECT count(*) FROM pragma_table_info('tasks') WHERE name='number'";
    let names = "SELECT i.key || '-' || t.number FROM tasks t JOIN identities i
        ON i.space=t.space AND i.project=t.project ORDER BY t.rowid";
    let columns = || {
        let count = |table: &str, column: &str| {
            place
                .number(&format!(
                    "SELECT count(*) FROM pragma_table_info('{table}') WHERE name='{column}'"
                ))
                .unwrap()
        };
        (
            count("action_rules", "binds"),
            count("proposals", "message"),
        )
    };
    let sent = || place.rows("SELECT title || text FROM sendings");
    let before = sent();
    assert_eq!((number(&place), columns()), (44, (0, 0)));
    Orchard::start(&place).stop();
    assert_eq!(
        (number(&place), columns()),
        (orchard_store::VERSION, (1, 1))
    );
    assert_eq!(copies(&place), ["data-44".to_owned()].into());
    assert_eq!(place.rows(names), ["BEL-1", "BEL-2"]);
    let counts = || {
        place.rows(
            "SELECT 'rule' FROM action_rules WHERE ended_at IS NULL
            UNION ALL SELECT 'kind' FROM kind_yes WHERE ended_at IS NULL
            UNION ALL SELECT 'different' FROM kind_overrides WHERE ended_at IS NULL
            UNION ALL SELECT DISTINCT 'account' FROM accounts WHERE balanced=1",
        )
    };
    assert_eq!(counts(), ["rule", "kind", "different", "account"]);
    went_back(&place, &[], "44\n");
    assert_eq!((number(&place), columns()), (44, (0, 0)));
    assert_eq!(place.number(named), Some(0));
    assert_eq!(sent(), before);
    assert_eq!(counts(), [""; 0], "it would merge by itself again");
}

/// Before 61 the owner could mark no model. What they mark is the same in every browser, and goes with the
/// newer data if they go back.
#[test]
fn marked_models_are_kept_and_data_from_before_them_can_be_upgraded_and_restored() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    orchard.stop();
    place.rows("DROP TABLE favorites");
    let older = make_older(&place);

    let orchard = Orchard::start(&place);
    assert_eq!(number(&place), orchard_store::VERSION);
    assert_eq!(copies(&place), [format!("data-{older}")].into());
    let marks = || orchard.get("/api/favorites");
    assert_eq!(marks(), json!([]));
    let path = format!("/api/accounts/{STAND_IN}/favorite");
    let set = |id: &str, model: &str, on: bool| json!({"requestId": id, "model": model, "isFavorite": on});
    let of = |models: &[&str]| -> Value {
        let one = |model| json!({"accountId": STAND_IN, "model": model});
        models.iter().map(one).collect()
    };
    let (first, second) = (new_id(), new_id());
    orchard.tap(&path, &set(&first, "opus", true));
    orchard.tap(&path, &set(&new_id(), "gpt-6-sol", true));
    let twice = orchard.tap(&path, &set(&new_id(), "opus", true));
    assert_eq!(twice, of(&["opus", "gpt-6-sol"]), "each once, in order");
    orchard.tap(&path, &set(&second, "opus", false));
    // Its answer was lost, so it comes again after the owner took the mark away.
    assert_eq!(
        orchard.tap(&path, &set(&first, "opus", true)),
        of(&["gpt-6-sol"])
    );

    let (status, why) = orchard.refused(&path, &set(&new_id(), "--model", true));
    assert_eq!(status, 400, "{why}");
    let nobody = "/api/accounts/nobody/favorite";
    assert_eq!(
        orchard.refused(nobody, &set(&new_id(), "opus", true)).0,
        404
    );
    assert_eq!(marks(), of(&["gpt-6-sol"]));
    orchard.stop();

    // It is the owner's, and not a browser's: another start of Orchard still has it.
    let orchard = Orchard::start(&place);
    assert_eq!(orchard.get("/api/favorites"), of(&["gpt-6-sol"]));
    orchard.stop();

    went_back(&place, &[], &format!("{older}\n"));
    assert_eq!(number(&place), older);
    let table = "SELECT count(*) FROM sqlite_master WHERE name = 'favorites'";
    assert_eq!(place.number(table), Some(0));
    let orchard = Orchard::start(&place);
    assert_eq!(orchard.get("/api/favorites"), json!([]));
    orchard.stop();
}

/// Before this nobody could choose what follows at a limit, so everybody was asked, and that is what holds
/// for every account that was there. A yes from later does not come back with the older data.
#[test]
fn accounts_from_before_ask_at_a_limit_and_a_choice_goes_with_the_newer_data() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    orchard.allow_spending();
    orchard.stop();
    // Older data has none of this, so also nothing on another table that names these.
    place.rows("DROP TRIGGER limit_choices_end");
    place.rows("DROP TABLE after_limits");
    place.rows("DROP TABLE limit_choices");
    let older = make_older(&place);

    let orchard = Orchard::start(&place);
    assert_eq!(number(&place), orchard_store::VERSION);
    let choices = |orchard: &Orchard| -> Vec<Value> {
        let all = orchard.get("/api/accounts");
        let all = all.as_array().unwrap().iter();
        all.map(|one| one["atLimit"].clone()).collect()
    };
    let nothing = |orchard: &Orchard| {
        for one in choices(orchard) {
            assert_eq!((&one["number"], &one["holds"]), (&json!(0), &json!(false)));
        }
    };
    nothing(&orchard);
    let who = orchard.signed_in(STAND_IN);
    let then = json!({ "step": "reset", "accountId": STAND_IN, "signedIn": who, "theirs": who });
    let choice = json!({ "number": 0, "holds": false, "then": then });
    let path = format!("/api/accounts/{STAND_IN}/at-limit");
    assert_eq!(orchard.tap(&path, &choice)["atLimit"]["holds"], true);
    orchard.stop();

    went_back(&place, &[], &format!("{older}\n"));
    assert_eq!(number(&place), older);
    let orchard = Orchard::start(&place);
    nothing(&orchard);
    orchard.stop();
}

/// The table of the questions is made anew by an upgrade, so what it held has to be there after it, and again after the way back.
#[test]
fn a_question_stays_as_it_was_after_an_upgrade_and_after_going_back() {
    let place = Place::new();
    place.script("implement", ASKS);
    let orchard = Orchard::start(&place);
    let project = orchard.add_project(&place);
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.start_phase(&task, PART);
    let asked = orchard.until_status(&task, PART, "asks")["requests"].clone();
    orchard.stop();
    let table = "SELECT sql FROM sqlite_master WHERE name='requests'";
    let new = place.rows(table).remove(0);
    let old = new
        .replace(
            "    place INTEGER NOT NULL DEFAULT 1 CHECK (place BETWEEN 1 AND 5),\n",
            "",
        )
        .replace("generation, place)", "generation)");
    assert!(!old.contains("place"), "{old}");
    let columns =
        "SELECT group_concat(name) FROM pragma_table_info('requests') WHERE name<>'place'";
    let columns = place.rows(columns).remove(0);
    place.sql(&format!(
        "PRAGMA foreign_keys=OFF; PRAGMA legacy_alter_table=ON;
        ALTER TABLE requests RENAME TO newer; {old};
        INSERT INTO requests(rowid,{columns}) SELECT rowid,{columns} FROM newer;
        DROP TABLE newer;"
    ));
    let number = make_older(&place);

    let orchard = Orchard::start(&place);
    assert_eq!(place.rows(table), [&*new]);
    let asks = orchard.task(&task);
    assert_eq!(asks["requests"], asked);
    let (path, body) = answer(&asks, open_question(&asks));
    orchard.tap(&path, &body);
    let two = r#"call request_help {"kind": "clarification", "goal": "g", "situation": "s", "ask": "Which clock?", "blocking": true, "safeDefault": "Wait.", "moreQuestions": [{"kind": "clarification", "goal": "g", "situation": "s", "ask": "Which bell?", "blocking": true, "safeDefault": "Wait."}]}"#;
    place.script("implement", &format!("{two}\nfinish\n"));
    orchard.resume(&task, PART);
    let asks = orchard.until_status(&task, PART, "asks");
    assert_eq!(asks["requests"].as_array().unwrap().len(), 3);
    orchard.stop();

    went_back(&place, &[], &format!("{number}\n"));
    assert_eq!(self::number(&place), number);
    assert_eq!(place.rows(table), [old]);
    let orchard = Orchard::start(&place);
    assert_eq!(orchard.task(&task)["requests"], asked);
    orchard.stop();
}

#[test]
fn a_single_agent_approval_upgrades_and_going_back_restores_no_right() {
    let place = Place::new();
    let host = Orchard::start(&place);
    let project = host.add_project_with(&place, &json!([]));
    let task = host.add_task(&project, "Earlier approval");
    let (path, body) = by_itself(&host, &host.task(&task), STAND_IN, &[PART, "Verify"]);
    let approved = host.tap(&path, &body)["startsItself"].clone();
    host.stop();
    place.rows("DROP TRIGGER limits_account");
    for column in [
        "agent",
        "person",
        "model",
        "effort",
        "retired",
        "unidentified",
        "keep_model",
    ] {
        place.rows(&format!(
            "ALTER TABLE beforehand_phases DROP COLUMN {column}"
        ));
    }
    place.rows("ALTER TABLE beforehand DROP COLUMN lost_phase");
    place.rows("ALTER TABLE beforehand DROP COLUMN exact_models");
    place.rows("ALTER TABLE runs DROP COLUMN approved_by");
    let old = make_older(&place);
    let host = Orchard::start(&place);
    let upgraded = host.task(&task)["startsItself"].clone();
    assert!(
        place
            .rows("SELECT phase FROM runs WHERE approved_by IS NOT NULL")
            .is_empty()
    );
    assert!(
        place
            .rows("SELECT number FROM beforehand WHERE exact_models<>0")
            .is_empty()
    );
    for key in ["holds", "accountId", "phaseIds", "asks", "number"] {
        assert_eq!(upgraded[key], approved[key]);
    }
    assert!(upgraded.get("agents").is_none());
    host.stop();
    went_back(&place, &[], &format!("{old}\n"));
    assert_eq!(number(&place), old);
    assert!(
        place
            .rows("SELECT name FROM pragma_table_info('beforehand_phases') WHERE name='agent'")
            .is_empty()
    );
    assert!(
        place
            .rows("SELECT task FROM beforehand WHERE ended IS NULL")
            .is_empty()
    );
}

#[test]
fn one_question_for_earlier_publications_grants_only_the_choices_still_on_screen() {
    answer_earlier(true);
}

#[test]
fn leaving_all_earlier_publications_off_updates_the_other_device_too() {
    answer_earlier(false);
}

fn answer_earlier(grant_first: bool) {
    let outside = Outside::new();
    // The example normally proposes another action for each accepted phase.
    outside.rewrite("main.mjs", |script| {
        let proposal = script
            .lines()
            .find(|line| line.contains("say({ proposals:"))
            .unwrap();
        script.replace(proposal, "    say({ proposals: [] });")
    });
    let place = &outside.place;
    place.script("implement", "write menu.txt Lunch\ncall take_messages {}\ncall finish_phase {\"summary\":\"Lunch\",\"gaps\":[],\"handled\":\"$ids\"}\nfinish\n");
    let host = Orchard::start(place);
    let project = host.add_project(place);
    agree(&host);
    let mut links = vec![];
    for name in ["first", "second", "third", "closed", "elsewhere"] {
        outside.switch(name, 10, "Kim");
        let task = host.add_task(&project, name);
        let artifact = link(&host, &outside, name, &task);
        links.push(text(&artifact["links"][0]["id"]).to_owned());
        if name != "elsewhere" {
            host.start_phase(&task, "Implement");
            host.until_checked(&task, "Implement");
            host.accept(&task, "Implement", true);
        }
    }
    let rule = json!({
        "kindId":"example/switch-file", "action":"set_percent","who":"by_itself",
        "conditions":[{"field":"test","is":"passed"}],"input":[{"name":"percent","is":50}],
        "shown":shown(&host)["shown"],"number":0,
    });
    host.tap(&format!("/api/projects/{project}/rules"), &rule);
    host.stop();
    // The old record said "by us" even when it only matched by author and text.
    place.sql("INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
        parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,request_there,artifact,by_us,line)
        SELECT l.space,l.id,l.task,r.id,'github','github.com','shop/menu',0,'main','orchard/'||l.id,
        'base','save','owner',t.title,'','',1,'owner','sent','opened',t.number,
        iif(t.title='closed','closed','open'),'yes',l.artifact,1,p.line
        FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
        JOIN phases p ON p.space=l.space AND p.task=l.task
        JOIN results r ON r.space=l.space AND r.phase=p.id AND r.decision='accepted'");
    place.rows("ALTER TABLE sendings DROP COLUMN created");
    let old = make_older(place);
    let host = Orchard::start(place);
    let inbox = host.get("/api/inbox");
    let earlier = inbox["earlier"].as_array().unwrap();
    assert_eq!(earlier.len(), 3, "{inbox}");
    assert!(
        earlier
            .iter()
            .all(|one| one["change"] == true && one["comment"] == false)
    );
    assert_eq!(place.number("SELECT count(*) FROM link_access"), Some(0));
    let permissions: Vec<_> = inbox["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["kind"] == "action" && item.get("actionId").is_none())
        .collect();
    assert_eq!(permissions.len(), 2, "{inbox}");
    for permission in permissions {
        assert!(
            earlier
                .iter()
                .all(|one| one["artifactId"] != permission["artifactId"])
        );
    }
    host.stop();
    place.sql(&format!(
        "UPDATE sendings SET stood='closed' WHERE id='{}'",
        links[2]
    ));
    let host = Orchard::start(place);
    let cursor = || place.number("SELECT max(seq) FROM changes").unwrap();
    let was = cursor();
    let answers: Vec<_> = earlier.iter().map(|one|json!({"linkId":one["linkId"],"shown":one["shown"],"allow":grant_first && one["linkId"]!=links[1]})).collect();
    let body = json!({"links":answers,"requestId":new_id()});
    for _ in 0..2 {
        let answer = host.tap("/api/links/earlier", &body);
        assert_eq!(answer["skipped"], json!([links[2]]));
    }
    assert!(cursor() > was);
    let unchecked = earlier
        .iter()
        .find(|one| one["linkId"] == links[1])
        .unwrap();
    let page = host.get(&format!(
        "/api/artifacts/{}",
        text(&unchecked["artifactId"])
    ));
    assert_eq!(page["links"][0]["access"]["change"], false);
    let again = host.get("/api/inbox");
    assert!(
        again["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["kind"] != "action"
                || earlier.iter().all(|one| {
                    one["linkId"] == links[2] || one["artifactId"] != item["artifactId"]
                })),
        "{again}"
    );
    let versions = || place.rows("SELECT id||':'||number FROM artifact_links ORDER BY id");
    let before = versions();
    let another = json!({"links":answers,"requestId":new_id()});
    let answer = host.tap("/api/links/earlier", &another);
    let ids: Vec<_> = earlier.iter().map(|one| &one["linkId"]).collect();
    assert_eq!(answer["skipped"], json!(ids));
    assert_eq!(versions(), before);
    assert_eq!(
        place.rows("SELECT link||':'||action FROM link_access"),
        grant_first
            .then(|| format!("{}:change", links[0]))
            .into_iter()
            .collect::<Vec<_>>()
    );
    assert!(host.get("/api/inbox").get("earlier").is_none());
    host.stop();
    went_back(place, &[], &format!("{old}\n"));
    assert_eq!(number(place), old);
    assert_eq!(place.number("SELECT count(*) FROM link_access"), Some(0));
    assert_eq!(
        place.number("SELECT count(*) FROM pragma_table_info('sendings') WHERE name='created'"),
        Some(0)
    );
}

#[test]
fn going_back_restores_the_rollouts_from_before_missing_numbers() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    let previous = make_older(&place);
    place.rows("ALTER TABLE rollouts DROP COLUMN missing_since");
    let columns = || place.rows("SELECT name FROM pragma_table_info('rollouts') ORDER BY name");
    let old = columns();
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{previous}")].into());
    assert!(columns().iter().any(|name| name == "missing_since"));
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
    went_back(&place, &[], &format!("{previous}\n"));
    assert_eq!(number(&place), previous);
    assert_eq!(columns(), old);
}

#[test]
fn going_back_restores_the_rollouts_from_before_a_flag_named_its_changes() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    let previous = make_older(&place);
    place.rows("ALTER TABLE rollouts DROP COLUMN required_lines");
    let columns = || place.rows("SELECT name FROM pragma_table_info('rollouts') ORDER BY name");
    let old = columns();
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{previous}")].into());
    assert!(columns().iter().any(|name| name == "required_lines"));
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
    went_back(&place, &[], &format!("{previous}\n"));
    assert_eq!(number(&place), previous);
    assert_eq!(columns(), old);
}

#[test]
fn upgrading_to_named_flags_and_going_back_preserves_each_earlier_schema() {
    for previous in [104, 105, 106, 107] {
        let place = Place::new();
        let host = Orchard::start(&place);
        let project = host.add_project_with(&place, &json!([]));
        let task = host.add_task(&project, "Quiet hours");
        let current = number(&place);
        host.stop();
        place.rows("ALTER TABLE rollouts DROP COLUMN required_lines");
        if previous < 107 {
            for name in place.rows(
                "SELECT name FROM sqlite_master WHERE type='trigger' AND name GLOB 'merge_yes_*'",
            ) {
                place.rows(&format!("DROP TRIGGER {name}"));
            }
            place.rows("DROP TABLE merge_yes");
        }
        if previous < 106 {
            place.rows("DROP TABLE workflow_versions");
        }
        place.rows(&format!("PRAGMA user_version = {previous}"));
        let schema =
            || place.rows("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type,name");
        let before = schema();
        let host = Orchard::start(&place);
        assert_eq!(number(&place), current);
        assert_eq!(copies(&place), [format!("data-{previous}")].into());
        assert_eq!(host.task(&task)["id"], task);
        assert_eq!(place.rows("SELECT name FROM sqlite_master WHERE name IN ('merge_yes','workflow_versions') ORDER BY name"), ["merge_yes","workflow_versions"]);
        assert_eq!(
            place
                .rows("SELECT name FROM pragma_table_info('rollouts') WHERE name='required_lines'"),
            ["required_lines"]
        );
        host.stop();
        went_back(&place, &[], &format!("{previous}\n"));
        assert_eq!(number(&place), previous);
        assert_eq!(schema(), before);
        assert_eq!(place.rows("SELECT id FROM tasks"), [task]);
    }
}

#[test]
fn a_workflow_copy_never_rewrites_an_older_task() {
    let place = Place::new();
    let host = Orchard::start(&place);
    let project = host.add_project(&place);
    let task = host.draft_task(&project, "Older", BUILD_A_CHANGE, "## Outcome\n\nQuiet.");
    let kept = || {
        place.rows(&format!(
            "SELECT hex(snapshot) FROM tasks WHERE id='{task}'"
        ))
    };
    let before = kept();
    assert_eq!(before.len(), 1);
    host.stop();
    place.rows("DROP TABLE workflow_versions");
    let older = make_older(&place);
    let host = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{older}")].into());
    let supplied = host.fingerprint(BUILD_A_CHANGE);
    let saved = host.tap(
        "/api/workflow-copies/all",
        &json!({"base":supplied,"compared":supplied,"restore":supplied}),
    );
    let make = format!("/api/projects/{project}/tasks");
    let mut body = json!({"title":"Newer","outcome":"Quiet","workflow":BUILD_A_CHANGE,"design":"## Outcome\n\nQuiet.","fingerprint":supplied});
    assert_eq!(host.refused(&make, &body).0, 409);
    body["fingerprint"] = saved[0]["flow"]["fingerprint"].clone();
    host.tap(&make, &body);
    host.stop();
    let host = Orchard::start(&place);
    assert_eq!(kept(), before);
    assert_eq!(host.get("/api/workflow-copies"), saved);
    assert_eq!(
        place
            .rows("SELECT snapshot FROM tasks INTERSECT SELECT snapshot FROM workflow_versions")
            .len(),
        1
    );
    host.stop();
    went_back(&place, &[], &format!("{older}\n"));
    assert_eq!(kept(), before);
    assert_eq!(number(&place), older);
    assert!(
        place
            .rows("SELECT name FROM sqlite_master WHERE name='workflow_versions'")
            .is_empty()
    );
}

#[test]
fn going_back_before_flag_ends_restores_the_rollout_schema() {
    let place = Place::new();
    let orchard = Orchard::start(&place);
    let project = orchard.add_project_with(&place, &json!([]));
    let task = orchard.add_task(&project, "Quiet hours");
    orchard.stop();
    let today = number(&place);
    let previous = make_older(&place);
    for change in [
        "DROP TRIGGER only_the_owner_deletes",
        "DROP TRIGGER flag_ends_update",
        "DROP TABLE flag_deletes",
        "DROP TABLE flag_ends",
        "DROP TABLE flag_sources",
        "DROP TABLE deployment_kinds",
        "ALTER TABLE artifact_links DROP COLUMN deploy_after",
        "ALTER TABLE rollouts DROP COLUMN seen_look",
        "ALTER TABLE rollouts DROP COLUMN expects",
        "ALTER TABLE rollouts DROP COLUMN as_agreed",
    ] {
        place.rows(change);
    }
    let schema = || {
        place.rows(
            "SELECT sql FROM sqlite_schema WHERE name IN
            ('artifact_links','rollouts','flag_ends','flag_sources','deployment_kinds','flag_deletes','flag_ends_update','only_the_owner_deletes')
            ORDER BY name",
        )
    };
    let old = schema();
    assert_eq!(old.len(), 2);
    let orchard = Orchard::start(&place);
    assert_eq!(copies(&place), [format!("data-{previous}")].into());
    assert_eq!(number(&place), today);
    assert_eq!(schema().len(), 8);
    assert!(
        place
            .rows("SELECT as_agreed,seen_look,expects FROM rollouts")
            .is_empty()
    );
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
    went_back(&place, &[], &format!("{previous}\n"));
    assert_eq!(number(&place), previous);
    assert_eq!(schema(), old);
    let orchard = start_older(&place);
    assert_eq!(orchard.task(&task)["id"], task);
    orchard.stop();
}

#[test]
fn upgrading_each_step_from_task_limits_to_review_repairs_keeps_a_rollback_copy() {
    for previous in 113..=116 {
        let place = Place::new();
        let host = Orchard::start(&place);
        let project = host.add_project_with(&place, &json!([]));
        let task = host.add_task(&project, "Quiet hours");
        let current = number(&place);
        host.stop();
        place.rows(
            "DROP TABLE repair_rechecks; DROP TABLE review_repairs; DROP TABLE repair_rights",
        );
        place.rows("ALTER TABLE review_referrals DROP COLUMN waiting");
        if previous < 116 {
            place.rows(
                "DROP TRIGGER end_reviews_after_removing_a_writer;
                DROP TRIGGER reviews_of_another_version; DROP TRIGGER reviews_without_a_draft;
                DROP TRIGGER reviews_without_a_start; DROP TABLE review_referrals;
                DROP TABLE review_questions; DROP TABLE review_batches; DROP TABLE review_rights",
            );
            for view in ["phase_facts", "phase_owners"] {
                let old = place.rows(&format!(
                    "SELECT sql FROM sqlite_schema WHERE name='{view}'"
                ))[0]
                    .replace(", p.review_task", "");
                place.rows(&format!("DROP VIEW {view}; {old}"));
            }
            place.rows("ALTER TABLE phases DROP COLUMN review_task");
        }
        if previous < 115 {
            place.rows("DROP TABLE change_flags");
        }
        if previous < 114 {
            place.rows(
                "DROP TRIGGER limits_workflow; DROP TRIGGER limits_person;
                DROP TRIGGER limits_person_removed; DROP TRIGGER limits_sign_in;
                DROP TRIGGER limits_account; DROP TABLE task_limits",
            );
        }
        place.rows(&format!("PRAGMA user_version = {previous}"));
        let schema =
            || place.rows("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY type,name");
        let before = schema();
        let host = Orchard::start(&place);
        assert_eq!(number(&place), current);
        assert_eq!(copies(&place), [format!("data-{previous}")].into());
        assert_eq!(host.task(&task)["id"], task);
        assert_eq!(
            place.number(
                "SELECT count(*) FROM sqlite_schema WHERE name IN
            ('task_limits','change_flags','review_rights','review_batches','review_questions',
             'review_referrals','review_repairs','repair_rights','repair_rechecks')"
            ),
            Some(9)
        );
        assert_eq!(
            place.number(
                "SELECT count(*) FROM sqlite_schema WHERE name IN ('phase_facts','phase_owners')
              AND sql LIKE '%p.review_task%'"
            ),
            Some(2)
        );
        assert!(place.rows("PRAGMA foreign_key_check").is_empty());
        host.stop();
        let saved = went_back(&place, &[], &format!("{previous}\n"));
        assert!(saved.join("private/orchard.db").is_file());
        assert_eq!(number(&place), previous);
        assert_eq!(schema(), before);
        assert_eq!(place.rows("SELECT id FROM tasks"), [task]);
    }
}
