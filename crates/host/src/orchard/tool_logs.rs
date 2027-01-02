//! What a tool wrote about a run for its own makers. It is kept for a while if the run ended
//! without a result or a question, because the run's log may not say why. It lies in the private
//! folder, so no command of a worker or a check reads it.
//!
//! Only the kinds of lines that can say why are kept, see [`tool_log_says_why`]. They hold no
//! prompt and no file's content in the logs seen so far, but nothing promises that. From them go
//! addresses, the rest of the line after words like `token=`, and the owner's home folder. Names of the
//! project's folders and files can remain, and so can a secret that nothing announces.

use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use orchard_core::{
    RunFor,
    room::{HALF_PACKS, Kept, TOOL_LOGS},
};
use orchard_runner::{halves, tool_log_says_why};
use orchard_store::{LogKind, Worker};
use rustix::fs::OFlags;

use super::{Orchard, Reply, SPACE, blocking, disk_room::ago, places};

/// How the tool was set up is at the start, and what went wrong at the end.
const START: usize = 128 * 1024;
const END: usize = 384 * 1024;
const LEFT_OUT: &str = "[Orchard left out the middle.]\n";
/// What follows a word that ends like this is taken out.
const SECRET: [&str; 9] = [
    "authorization",
    "bearer",
    "cookie",
    "credential",
    "key",
    "password",
    "secret",
    "signature",
    "token",
];

impl Orchard {
    /// Call it before the run's private folder goes. A log that cannot be kept stops nothing.
    pub(super) async fn keep_tool_log(&self, worker: &Worker) -> Reply<()> {
        // It can hold what a log says, and nothing of that is kept.
        if matches!(
            self.standing(worker).await?.is_for,
            RunFor::Logs { .. } | RunFor::ReviewRequest { .. }
        ) {
            return Ok(());
        }
        if self.store.ended_well(worker).await? {
            let known = self.known_tool_logs(Some(worker)).await;
            let worker = worker.clone();
            return blocking(move || forget_older(&known, &worker)).await;
        }
        let folder = self.places.tool_logs();
        let name = places::run_name(worker);
        let from = (self.places.runs().join(&name)).join(orchard_runner::TOOL_LOG);
        let to = folder.join(format!("{name}.log"));
        let (half, new) = (to.with_extension("new"), to.clone());
        let ready = blocking(move || prepare(&from, &new)).await?;
        let kept = match ready {
            Ok(false) => return Ok(()),
            Ok(true) => {
                // Said first: after a crash in between it is said again, but never not at all.
                let line = format!(
                    "What the tool's own log says about this is kept for up to 7 days in {}.",
                    to.display()
                );
                self.write_down(worker, &[(LogKind::Orchard, &line)]).await;
                blocking(move || fs::rename(half, to)).await?
            }
            Err(error) => Err(error),
        };
        if let Err(error) = kept {
            eprintln!("The tool's own log of {name} is lost: {error}");
        }
        Ok(())
    }

    /// Only of runs that the store knows. Any other one is the owner's, whatever it is called.
    async fn known_tool_logs(&self, before: Option<&Worker>) -> Vec<Log> {
        let folder = self.places.tool_logs();
        let mut known = Vec::new();
        let logs = blocking(move || logs(&folder)).await;
        for log in logs.ok().flatten().unwrap_or_default() {
            if before.is_some_and(|worker| !log.earlier_than(worker)) {
                continue;
            }
            match self.store.standing(&log.worker).await {
                Ok(Some(_)) => known.push(log),
                Ok(None) if before.is_some() => places::say_that_it_stays(&log.file),
                Ok(None) => {}
                Err(error) => eprintln!(
                    "Nobody can tell whose {} is, so it stays: {error}",
                    log.file.display()
                ),
            }
        }
        known
    }

    pub(super) async fn forget_old_tool_logs(&self) {
        let known = self.known_tool_logs(None).await;
        let _ = blocking(move || forget_since(known, SystemTime::now())).await;
    }

    /// What lies among the logs and is of no run that there ever was. `not_removed` are of a deleted
    /// project. Whatever is uncertain is not in it: that is no reason not to start.
    pub(super) async fn strange_tool_logs(&self, not_removed: &[Worker]) -> Vec<PathBuf> {
        let (folder, places) = (self.places.tool_logs(), self.places.clone());
        let found = blocking(move || {
            let all = places.inside(&folder);
            let mut logs = logs(&folder)?;
            logs.extend(halves(&folder).into_iter().filter_map(|half| {
                Some(Log {
                    worker: log_worker(&half.of)?,
                    file: half.place,
                })
            }));
            Some((all, logs))
        });
        let Some((all, logs)) = found.await.ok().flatten() else {
            return vec![];
        };
        let mut strange = Vec::new();
        for one in all {
            let log = logs.iter().find(|log| log.file == one);
            let is_ours = match log {
                Some(log) if not_removed.contains(&log.worker) => true,
                Some(log) => match self.store.standing(&log.worker).await {
                    Ok(standing) => standing.is_some(),
                    Err(error) => {
                        eprintln!("Nobody can tell whose {} is: {error}", one.display());
                        true
                    }
                },
                None => false,
            };
            if !is_ours {
                strange.push(one);
            }
        }
        strange
    }
}

/// Writes `to` with the extension `new`. False if there is nothing new to keep.
fn prepare(from: &Path, to: &Path) -> io::Result<bool> {
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let flags = flags.bits().cast_signed();
    let file = OpenOptions::new().read(true).custom_flags(flags).open(from);
    let file = match file {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        file => file?,
    };
    if !file.metadata()?.is_file() || to.exists() {
        return Ok(false);
    }
    let home = env::home_dir().unwrap_or_default();
    let text = that_say_why(&shortened(file)?, &home.to_string_lossy());
    if text.is_empty() {
        return Ok(false);
    }
    crate::data::private_folder(to.parent().unwrap_or(to))?;
    let mut half = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(to.with_extension("new"))?;
    half.write_all(text.as_bytes())?;
    Ok(true)
}

/// The lines that can say why the run failed, each with what belongs to it.
fn that_say_why(log: &str, home: &str) -> String {
    let (mut kept, mut keep) = (String::new(), false);
    for line in log.split_inclusive('\n') {
        keep = line == LEFT_OUT || tool_log_says_why(line).unwrap_or(keep);
        if keep {
            kept.push_str(&without_addresses(&without_secrets(line)));
        }
    }
    match home.trim_end_matches('/') {
        "" => kept,
        home => kept.replace(home, "~"),
    }
}

/// Only whole lines, so that no half of an address or a secret is left. Of a longer line than
/// these limits nothing stays.
fn shortened(mut file: File) -> io::Result<String> {
    let length = file.metadata()?.len();
    let mut all = Vec::new();
    if length <= (START + END) as u64 {
        file.take((START + END) as u64).read_to_end(&mut all)?;
        return Ok(String::from_utf8_lossy(&all).into_owned());
    }
    all.resize(START, 0);
    file.read_exact(&mut all)?;
    all.truncate(all.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1));
    all.extend(LEFT_OUT.as_bytes());
    file.seek(SeekFrom::Start(length - END as u64))?;
    let mut end = Vec::new();
    file.take(END as u64).read_to_end(&mut end)?;
    let whole = end
        .iter()
        .position(|b| *b == b'\n')
        .map_or(end.len(), |at| at + 1);
    all.extend(&end[whole..]);
    Ok(String::from_utf8_lossy(&all).into_owned())
}

/// The tools write the address of the account that is signed in, also in links and in JSON.
fn without_addresses(line: &str) -> String {
    let in_name = |c: char| c.is_alphanumeric() || "._+-%'\\".contains(c);
    let in_host = |c: char| c.is_alphanumeric() || ".-".contains(c);
    let is_host = |host: &str| {
        let mut ends = host.split('.').skip(1);
        ends.any(|end| end.chars().take_while(|c| c.is_alphabetic()).count() > 1)
    };
    let (mut clean, mut done, mut at) = (String::with_capacity(line.len()), 0, 0);
    while let Some(next) = line[at..].find(['@', '%', '\\']) {
        let sign = at + next;
        let signs = ["@", "%40", "\\u0040"];
        let Some(long) = signs.iter().find(|one| line[sign..].starts_with(**one)) else {
            at = sign + 1;
            continue;
        };
        at = sign + long.len();
        let host = &line[at..];
        let host = &host[..host.find(|c| !in_host(c)).unwrap_or(host.len())];
        if !is_host(host) {
            continue;
        }
        let before = &line[done..sign];
        let rest = before.trim_end_matches(in_name);
        if rest.len() < before.len() {
            clean.push_str(rest);
            clean.push_str("[address]");
            at += host.len();
            done = at;
        }
    }
    clean + &line[done..]
}

/// After `Bearer`, `token=`, `"api_key": ` and the like nothing of the line stays. Where a secret
/// ends depends on who wrote it down, so this does not guess.
fn without_secrets(line: &str) -> String {
    let in_word = |c: char| c.is_ascii_alphanumeric() || "_-".contains(c);
    let mut at = 0;
    while let Some(start) = line[at..].find(in_word) {
        let word = &line[at + start..];
        let word = &word[..word.find(|c| !in_word(c)).unwrap_or(word.len())];
        at += start + word.len();
        let lower = word.to_ascii_lowercase();
        if !SECRET.iter().any(|end| lower.ends_with(end)) {
            continue;
        }
        let after = line[at..].trim_start_matches([' ', '"', '\'', '\\']);
        let signs = [":", "=", "%3D", "%3d", "%3A", "%3a"];
        let is_given = signs.iter().any(|sign| after.starts_with(sign));
        if is_given || (lower == "bearer" && line[at..].starts_with(' ')) {
            let end = if line.ends_with('\n') { "\n" } else { "" };
            return format!("{} [secret]{end}", &line[..at]);
        }
    }
    line.into()
}

struct Log {
    file: PathBuf,
    worker: Worker,
}

impl Log {
    fn earlier_than(&self, worker: &Worker) -> bool {
        self.worker.phase == worker.phase && self.worker.generation < worker.generation
    }
}

fn log_worker(name: &str) -> Option<Worker> {
    let run = name.strip_suffix(".log").or(name.strip_suffix(".new"))?;
    let (phase, generation) = places::run_named(run)?;
    places::numbered(&phase, 'p').then(|| Worker {
        space: SPACE.into(),
        phase,
        generation,
    })
}

/// The logs in there, by exactly the names that they get. Nothing else is ours to remove. `None` if this is no
/// folder to look into.
fn logs(folder: &Path) -> Option<Vec<Log>> {
    if !folder.exists() {
        return Some(vec![]);
    }
    // The same look as before writing, so that a link leads nowhere.
    if let Err(error) = crate::data::private_folder(folder) {
        eprintln!("Old logs of tools stay: {error}");
        return None;
    }
    let log = |file: PathBuf| {
        let worker = log_worker(places::name_of(&file))?;
        Some(Log { file, worker })
    };
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    Some(entries.filter_map(|entry| log(entry.path())).collect())
}

/// A later worker of the phase ended well, so nobody needs to know why these did not.
fn forget_older(known: &[Log], worker: &Worker) {
    for log in known.iter().filter(|log| log.earlier_than(worker)) {
        forget(&log.file);
    }
}

fn forget_since(logs: Vec<Log>, now: SystemTime) {
    let all: Vec<_> = logs
        .into_iter()
        .filter_map(|Log { file: log, .. }| {
            let about = fs::symlink_metadata(&log).ok()?;
            let unused = ago(about.modified().ok()?, now);
            // One without its last name is still being written, or was left by a crash.
            let is_new = log.extension().is_some_and(|end| end == "new");
            let kept = Kept {
                bytes: about.len(),
                unused,
                stays: is_new && unused < HALF_PACKS,
            };
            Some((log, kept))
        })
        .collect();
    let kept: Vec<_> = all.iter().map(|(_, kept)| *kept).collect();
    for at in TOOL_LOGS.over(&kept) {
        forget(&all[at].0);
    }
}

fn forget(log: &Path) {
    if let Err(error) = fs::remove_file(log) {
        eprintln!("{} is still there: {error}", log.display());
    }
}

#[cfg(test)]
mod tests {
    use std::{
        os::unix::fs::{PermissionsExt, symlink},
        time::Duration,
    };

    use super::*;

    const PREFIX: &str = "E1223 13:09:27.030751  1 a.go:4] ";

    #[test]
    fn a_kept_log_is_short_and_private_and_a_link_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("tool.log");
        let (to, half) = (
            dir.path().join("logs/p1-1.log"),
            dir.path().join("logs/p1-1.new"),
        );
        assert!(!prepare(&from, &to).unwrap(), "the tool wrote none");
        fs::write(&from, "I1223 13:09:27.030751  1 a.go:4] all is well\n").unwrap();
        assert!(!prepare(&from, &to).unwrap(), "nothing says why");
        let line = format!("{PREFIX}no answer for kim@example.com\n");
        fs::write(
            &from,
            format!("{PREFIX}first\n{}last\n", line.repeat(20_000)),
        )
        .unwrap();
        assert!(prepare(&from, &to).unwrap());
        let kept = fs::read_to_string(&half).unwrap();
        assert!(kept.len() <= START + END + 100, "{}", kept.len());
        assert!(kept.contains("first\n") && kept.ends_with("last\n"));
        assert!(kept.contains(LEFT_OUT) && !kept.contains("example.com"));
        let rights = fs::metadata(&half).unwrap().permissions().mode();
        assert_eq!(rights & 0o777, 0o600);
        assert!(prepare(&from, &to).unwrap(), "again after a crash");
        fs::rename(&half, &to).unwrap();
        assert!(!prepare(&from, &to).unwrap(), "said once");

        let link = dir.path().join("link");
        symlink(&from, &link).unwrap();
        assert!(prepare(&link, &dir.path().join("logs/p1-2.log")).is_err());
    }

    #[test]
    fn only_lines_that_say_why_stay_and_name_no_account_or_secret() {
        let clean = |line: &str| {
            let log = format!("I1223 13:09:27.030751  1 b.go:7] left out\n too\n{PREFIX}{line}");
            that_say_why(&log, "/Users/kim").replacen(PREFIX, "", 1)
        };
        for (line, kept) in [
            ("email=kim.lee+a@mail.example.com, a", "email=[address], a"),
            ("kim%40example.com_x", "[address]_x"),
            ("kim\\u0040example.com2", "[address]"),
            ("(kim@example.com.)", "([address])"),
            ("openssl@3/x @a.bc go@1.22.3", "openssl@3/x @a.bc go@1.22.3"),
            ("Bearer ab.c-1/2= x\n", "Bearer [secret]\n"),
            ("a token: Bearer abc", "a token [secret]"),
            ("?x=1&access_token=ab&y", "?x=1&access_token [secret]"),
            ("access_token%3Dabc", "access_token [secret]"),
            (
                r#"{"x": 1, "apiKey": "a \" b"}"#,
                r#"{"x": 1, "apiKey [secret]"#,
            ),
            (r#"{\"token\":\"c\\\"d\""#, r#"{\"token [secret]"#),
            ("loaded token, expiry=2026", "loaded token, expiry=2026"),
            ("in /Users/kim/x\n  more", "in ~/x\n  more"),
        ] {
            assert_eq!(clean(line), kept);
        }
        // One look at each sign, however many there are.
        clean(&"%40".repeat(170_000));
        clean(&"token ".repeat(80_000));
    }

    #[test]
    fn a_log_goes_after_a_week_or_when_a_later_worker_ends_well() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("logs");
        crate::data::private_folder(&folder).unwrap();
        let there = || {
            let entries = fs::read_dir(&folder).unwrap();
            let names = entries.map(|one| one.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        };
        for name in [
            "p1-1.log",
            "p1-2.new",
            "p1-4.log",
            "p11-1.log",
            "p1-1.txt",
            "p1-01.log",
        ] {
            fs::write(folder.join(name), "x").unwrap();
        }
        let worker = Worker {
            space: "home".into(),
            phase: "p1".into(),
            generation: 3,
        };
        forget_older(&logs(&folder).unwrap(), &worker);
        assert_eq!(there(), ["p1-01.log", "p1-1.txt", "p1-4.log", "p11-1.log"]);
        let day = Duration::from_secs(24 * 60 * 60);
        forget_since(
            logs(&folder).unwrap_or_default(),
            SystemTime::now() + 6 * day,
        );
        assert_eq!(there().len(), 4);
        let link = dir.path().join("link");
        symlink(&folder, &link).unwrap();
        forget_since(logs(&link).unwrap_or_default(), SystemTime::now() + 7 * day);
        assert_eq!(there().len(), 4, "a link leads nowhere");
        forget_since(
            logs(&folder).unwrap_or_default(),
            SystemTime::now() + 7 * day,
        );
        assert_eq!(there(), ["p1-01.log", "p1-1.txt"]);

        // Together they take no more than their limit, and the oldest go first.
        let large = TOOL_LOGS.bytes / 2;
        for (name, days) in [("p2-1.log", 2), ("p2-2.log", 3), ("p2-3.log", 1)] {
            let log = File::create(folder.join(name)).unwrap();
            log.set_len(large).unwrap();
            log.set_modified(SystemTime::now() - days * day).unwrap();
        }
        forget_since(logs(&folder).unwrap_or_default(), SystemTime::now());
        assert_eq!(there(), ["p1-01.log", "p1-1.txt", "p2-1.log", "p2-3.log"]);
        // One that is being written gets its name only a moment later, so another one goes for it.
        let later = SystemTime::now() + day;
        for (name, size) in [("p2-3.log", large), ("p2-4.new", 1), ("p2-5.log", large)] {
            let log = File::create(folder.join(name)).unwrap();
            log.set_len(size).unwrap();
        }
        let set = |name: &str, at| {
            let log = File::options().write(true).open(folder.join(name));
            log.unwrap().set_modified(at).unwrap();
        };
        fs::remove_file(folder.join("p2-1.log")).unwrap();
        set("p2-4.new", later - day / 2);
        set("p2-3.log", later - day / 3);
        set("p2-5.log", later - day / 4);
        forget_since(logs(&folder).unwrap_or_default(), later);
        assert_eq!(there(), ["p1-01.log", "p1-1.txt", "p2-4.new", "p2-5.log"]);
        // After a week a crash has left it.
        forget_since(logs(&folder).unwrap_or_default(), later + 7 * day);
        assert_eq!(there(), ["p1-01.log", "p1-1.txt"]);
    }
}
