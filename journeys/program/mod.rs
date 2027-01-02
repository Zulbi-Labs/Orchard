//! The real `orchard` program with a project of its own, and an owner who taps over HTTP.
//! Agents are stand-ins: real processes that follow a script.
#![allow(dead_code)] // Each journey uses its own part of this.

#[cfg(target_os = "linux")]
#[path = "../../crates/runner/tests/common/alone.rs"]
pub mod alone;
#[path = "../lasting.rs"]
mod lasting;
#[path = "../../crates/runner/tests/common/own_program.rs"]
mod own_program;
#[cfg(target_os = "macos")]
#[path = "../../crates/runner/tests/common/protection.rs"]
pub mod protection;
#[path = "../../crates/runner/tests/common/written_program.rs"]
pub mod written_program;

use std::{
    collections::BTreeMap,
    env,
    ffi::OsStr,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::sleep,
    time::{Duration, Instant},
};

use orchard_runner::{Toolbox, room::FULL};
pub use own_program::own;
use serde_json::{Value, json};
use tempfile::TempDir;
pub use written_program::write_program;

pub const STAND_IN: &str = "stand-in";
const PATIENCE: Duration = Duration::from_secs(30);

/// Limits of the Host that no test here is about. One that is starts it with [`REAL_LIMITS`].
pub const LIMITS: &str = "look around=1000|last words=6000|last calls=1000|\
    stop again=1000|look for what is left=1000|look again at github=100";
/// A large disk with much room, however full the one of this computer is, in millions of bytes.
const DISK: &str = "500000 1000000";
/// The Host as an owner has it.
pub const REAL_LIMITS: Option<(&str, &str)> = Some(("ORCHARD_LIMITS", ""));

/// Three steps, and no agent designs first.
pub const SMALL_CHANGE: &str = "engineering/small-change";
/// An agent designs with the owner before the same three steps.
pub const BUILD_A_CHANGE: &str = "engineering/build-a-change";

pub const DESIGN: &str = "## Outcome\n\nAt night nothing rings.\n\n## Acceptance\n\n- Between 22 \
    and 7 nothing rings.\n- An alarm still does.\n\n## Approach\n\nCheck the clock before ringing unless it is an alarm.\n\n\
    ## Scope\n\nNew cases live beside the code.\n";

pub const TWO_CHANGES: &str = "## Outcome\n\nAt night nothing rings.\n\n\
## Approach\n\nCheck the time before ringing.\n\n## Scope\n\nChange the clock and its page.\n\n\
## Acceptance\n\n- An alarm still rings.\n\n## Changes\n\n\
```change\nname: data\ntitle: Quiet hours in the data\nstands on: nothing\n```\n\n\
```change\nname: page\ntitle: Quiet hours on the page\nstands on: data\n```\n";

/// A review that found nothing, and nothing outside the design.
pub const CLEAR: &str = r#"
call take_messages {}
call finish_phase {"summary": "Done", "gaps": [], "review": "clear", "scope": "inside", "handled": "$ids"}
finish
"#;

/// A folder with the owner's repository, scripts for the stand-ins and Orchard's data.
pub struct Place {
    dir: TempDir,
}

impl Place {
    pub fn new() -> Self {
        Self::at(tempfile::tempdir().unwrap())
    }

    /// Where Orchard also starts real tools, or programs that take their place.
    pub fn lasting() -> Self {
        Self::at(lasting::lasting_folder(""))
    }

    pub fn at(dir: TempDir) -> Self {
        let place = Self { dir };
        fs::create_dir_all(place.repo()).unwrap();
        fs::create_dir_all(place.scripts()).unwrap();
        place.script("default", "crash 3");
        place.script("review", CLEAR);
        let repo = place.repo();
        fs::write(repo.join("README.md"), "Bells\n").unwrap();
        fs::write(repo.join("todo.sh"), "! grep -r TODO --include='*.txt' .\n").unwrap();
        fs::write(repo.join(".gitignore"), "build/\n").unwrap();
        place.git(&["init", "--quiet", "--initial-branch=main"]);
        place.git(&["add", "."]);
        place.git(&["commit", "--quiet", "--message=Bells"]);
        place.make_it_lived_in();
        place
    }

    /// Everything that Orchard must leave alone: another branch checked out, changes staged and
    /// not, a stash, a setting and hooks that would tell if anything ran them.
    fn make_it_lived_in(&self) {
        let repo = self.repo();
        self.git(&["tag", "v1"]);
        self.git(&["checkout", "--quiet", "-b", "own-work"]);
        fs::write(repo.join("README.md"), "Bells and stashed whistles\n").unwrap();
        self.git(&["stash", "--quiet"]);
        fs::write(repo.join("staged.md"), "Staged\n").unwrap();
        self.git(&["add", "staged.md"]);
        fs::write(repo.join("README.md"), "Bells and whistles\n").unwrap();
        fs::write(repo.join("untracked.md"), "Untracked\n").unwrap();
        self.git(&["config", "core.fsmonitor", "touch hook-ran"]);
        for hook in [
            "reference-transaction",
            "post-update",
            "update",
            "pre-receive",
        ] {
            let path = repo.join(".git/hooks").join(hook);
            write_program(&path, &format!("#!/bin/sh\ntouch {:?}\n", self.hook_ran()));
        }
    }

    fn hook_ran(&self) -> PathBuf {
        self.path("hook-ran")
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }

    pub fn repo(&self) -> PathBuf {
        self.path("repo")
    }

    /// Each folder in here is attached as a bundle.
    pub fn bundles(&self) -> PathBuf {
        self.path("bundles")
    }

    pub fn data(&self) -> PathBuf {
        self.path("data")
    }

    pub fn scripts(&self) -> PathBuf {
        self.path("scripts")
    }

    /// What every agent of a phase does, such as `implement`, or `<task>.implement`.
    pub fn script(&self, name: &str, steps: &str) {
        fs::write(self.scripts().join(format!("{name}.txt")), steps).unwrap();
    }

    /// A stand-in for a real program, beside the scripts of the agents.
    pub fn program_in_scripts(&self, name: &str, script: &str) {
        write_program(&self.scripts().join(name), script);
    }

    /// Orchard's git runs this part of a shell script first. `$git` is the real one.
    pub fn before_git(&self, script: &str) {
        let path = path();
        let mut real = env::split_paths(&path).map(|folder| folder.join("git"));
        let real = real.find(|git| git.is_file()).unwrap();
        fs::create_dir_all(self.path("tools")).unwrap();
        let all = format!(
            "#!/bin/sh\ngit={}\n{script}\nexec $git \"$@\"\n",
            real.display()
        );
        write_program(&self.path("tools/git"), &all);
    }

    /// Git in the owner's repository, as the owner would use it.
    pub fn git(&self, args: &[&str]) -> String {
        git(&self.repo(), args)
    }

    /// The owner's branch and unfinished changes stay as they are.
    pub fn add_to_main(&self, name: &str, text: &str) {
        let index = self.path("another-index");
        let file = self.path("another-file");
        fs::write(&file, text).unwrap();
        let blob = self.git(&["hash-object", "-w", file.to_str().unwrap()]);
        let entry = format!("\n100644 blob {}\t{name}\n", blob.trim());
        let tree = self.git(&["ls-tree", "main"]).trim_end().to_owned() + &entry;
        fs::write(&index, tree).unwrap();
        let made = Command::new("git")
            .arg("mktree")
            .current_dir(self.repo())
            .stdin(fs::File::open(&index).unwrap())
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let tree = String::from_utf8(made.stdout).unwrap();
        let commit = self.git(&["commit-tree", "-p", "main", "-m", name, tree.trim()]);
        self.git(&["update-ref", "refs/heads/main", commit.trim()]);
        // One of the hooks that only Orchard must not run.
        let _ = fs::remove_file(self.hook_ran());
    }

    /// Every file of the owner's repository with its rights and content, except what Orchard may
    /// add: its own branches and the objects they need.
    pub fn untouched_part(&self) -> BTreeMap<PathBuf, (u32, Vec<u8>)> {
        assert!(!self.hook_ran().exists(), "a hook of the owner ran");
        let mut files = BTreeMap::new();
        let mut folders = vec![self.repo()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                let about = fs::symlink_metadata(&path).unwrap();
                let name = path.strip_prefix(self.repo()).unwrap().to_owned();
                if name.starts_with(".git/refs/heads/orchard")
                    || name.starts_with(".git/logs/refs/heads/orchard")
                {
                    continue;
                }
                if about.is_dir() {
                    folders.push(path);
                } else {
                    let mode = about.permissions().mode();
                    files.insert(name, (mode, fs::read(&path).unwrap()));
                }
            }
        }
        files
    }

    /// Nothing that was there is gone or different, and new files are only git objects.
    pub fn assert_untouched(&self, before: &BTreeMap<PathBuf, (u32, Vec<u8>)>) {
        let after = self.untouched_part();
        for (name, content) in before {
            assert_eq!(after.get(name), Some(content), "{} changed", name.display());
        }
        for name in after.keys().filter(|name| !before.contains_key(*name)) {
            assert!(
                name.starts_with(".git/objects"),
                "{} is new",
                name.display()
            );
        }
    }

    /// Processes that have to do with this place, other than those in `known`.
    pub fn processes(&self, known: &[u32]) -> Vec<String> {
        let place = self
            .path("")
            .to_string_lossy()
            .trim_end_matches('/')
            .to_owned();
        let ps = Command::new("/bin/ps")
            .args(["-A", "-o", "pid=,stat=,command="])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&ps.stdout).into_owned();
        let lines = text.lines().map(str::trim).filter(|line| {
            let mut words = line.split_whitespace();
            let pid = words.next().and_then(|pid| pid.parse().ok()).unwrap_or(0);
            let ended = words.next().is_some_and(|stat| stat.starts_with('Z'));
            line.contains(&place) && !ended && !known.contains(&pid)
        });
        lines.map(str::to_owned).collect()
    }

    /// For [`Orchard::start_with`]. The second is the file with its standard error.
    pub fn program_that_writes_down_what_it_says(&self) -> (PathBuf, PathBuf) {
        let (real, says) = (own(env!("CARGO_BIN_EXE_orchard")), self.path("says"));
        let program = self.path("orchard-that-writes-down-what-it-says");
        let script = format!(
            "#!/bin/sh\nexec '{}' \"$@\" 2>'{}'\n",
            real.display(),
            says.display()
        );
        write_program(&program, &script);
        (program, says)
    }

    /// Changes Orchard's database while no Host runs, to make time pass.
    pub fn sql(&self, change: &str) {
        self.in_database(async |database| {
            let done = sqlx::query(change).execute(database).await.unwrap();
            assert!(done.rows_affected() > 0);
        });
    }

    /// Says that this commit of this task was merged. No result and no pull request is there for it.
    pub fn merged(&self, task: &str, commit: &str) {
        self.in_database(async |database| {
            let merged = format!(
                "PRAGMA foreign_keys=OFF;
                INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,files,
                    author,title,text,credit,at,sent_by,commit_id,state,request_there,number,stood,merged_as,line)
                VALUES((SELECT space FROM tasks LIMIT 1),'{commit}','{task}','r','github','github.com',
                    'cafe/shop',0,'main','b','p','[]','Kim','A','','',1,'Kim','w','opened','yes',1,
                    'merged','{commit}','{task}-1')"
            );
            sqlx::raw_sql(&merged).execute(database).await.unwrap();
        });
    }

    /// The data of an older program, before Orchard starts here.
    pub fn new_database(&self, dump: &str) {
        let private = self.data().join("private");
        fs::create_dir(&private).unwrap();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
        let folder = self.path("").display().to_string();
        let dump = dump.replace("{place}", folder.trim_end_matches('/'));

        fs::write(self.data().join("private/orchard.db"), "").unwrap();
        self.in_database(async |database| {
            sqlx::raw_sql(&dump).execute(database).await.unwrap();
        });
    }

    /// One number from Orchard's database, for what no page shows.
    pub fn number(&self, question: &str) -> Option<i64> {
        self.in_database(async |database| {
            let asked = sqlx::query_scalar(question);
            asked.fetch_one(database).await.unwrap()
        })
    }

    /// Writes for that long and lets nobody else write, as on a very busy computer. `begun` hears
    /// when it starts.
    pub fn write_for(&self, time: Duration, begun: &std::sync::mpsc::Sender<()>) {
        self.in_database(async |database| {
            sqlx::query("BEGIN IMMEDIATE")
                .execute(&mut *database)
                .await
                .unwrap();
            begun.send(()).unwrap();
            sleep(time);
            sqlx::query("ROLLBACK").execute(database).await.unwrap();
        });
    }

    /// What the database says, one text for each row.
    pub fn rows(&self, question: &str) -> Vec<String> {
        self.in_database(async |database| {
            let rows = sqlx::query_scalar(question).fetch_all(database);
            rows.await.unwrap()
        })
    }

    pub(crate) fn in_database<T>(
        &self,
        work: impl AsyncFnOnce(&mut sqlx::SqliteConnection) -> T,
    ) -> T {
        use sqlx::{ConnectOptions, Connection};
        let database = self.data().join("private/orchard.db");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let options = sqlx::sqlite::SqliteConnectOptions::new().filename(database);
            let mut database = options.connect().await.unwrap();
            let done = work(&mut database).await;
            database.close().await.unwrap();
            done
        })
    }
}

pub fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=Drew", "-c", "user.email=drew@example.com"])
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {error}");
    String::from_utf8(output.stdout).unwrap().trim().into()
}

/// Only what checks need, so that no real agent tool is found.
pub fn path() -> String {
    let all = env::var("PATH").unwrap();
    let node = env::split_paths(&all).find(|folder| folder.join("node").is_file());
    let node = node.expect("run-checks needs node");
    for agent in ["codex", "agy", "claude"] {
        assert!(!node.join(agent).exists(), "node's folder also has {agent}");
    }
    format!("{}:/usr/bin:/bin", node.display())
}

/// The same for programs with a `HOME` of their own. Apple's shim for git would note each of these in
/// the cache of whoever runs this test. A toolbox has the real git before it.
pub fn path_for_another_home() -> String {
    Toolbox::new(&path(), &env::home_dir().unwrap()).path
}

/// A running Orchard with a signed-in owner.
pub struct Orchard {
    program: Child,
    name: String,
    cookie: String,
    page_key: String,
    /// Where a demo makes its folder.
    _temporary: Option<TempDir>,
}

impl Drop for Orchard {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

/// Holds the program at its points. The next one that comes to one of them waits, beside those that
/// already do. [`Hold::go_on`] lets all of them go.
pub struct Hold {
    file: PathBuf,
    here: PathBuf,
}

impl Hold {
    /// What `ORCHARD_HOLD_AT` has to say for it.
    pub fn at(place: &Place, points: &str) -> (String, Self) {
        let (file, here) = (place.path("hold"), place.path("hold.here"));
        (format!("{points}={}", file.display()), Self { file, here })
    }

    pub fn on(&self) {
        fs::write(&self.file, "").unwrap();
    }

    pub fn until_there(&self) {
        let began = Instant::now();
        while !self.is_there() {
            assert!(began.elapsed().as_secs() < 30, "nobody came to the point");
            sleep(Duration::from_millis(20));
        }
    }

    pub fn is_there(&self) -> bool {
        fs::read_dir(&self.here).is_ok_and(|mut all| all.next().is_some())
    }

    /// Nobody came since it was put on.
    pub fn is_wanted(&self) -> bool {
        self.file.exists()
    }

    pub fn go_on(&self) {
        assert!(self.is_there(), "nobody waits");
        // All at once, and away before the next one comes.
        let gone = self.file.with_extension("gone");
        fs::rename(&self.here, &gone).unwrap();
        fs::remove_dir_all(gone).unwrap();
    }
}

/// A made-up `codex` that is signed in, and what changes how it answers.
pub fn made_up_codex(place: &Place) -> impl Fn(&str) + use<> {
    let says = made_up(place, "codex");
    says("echo Logged in using ChatGPT");
    says
}

/// A played tool stays signed in even when it cannot give Orchard its list of models.
pub fn readable_models(place: &Place) -> impl Fn(bool) + use<> {
    made_up_codex(place)(
        r#"here=$(dirname "$0")
        case $1 in
            debug) cat "$here/models";;
            exec) echo "$@" >> "$here/started";;
            *) echo Logged in using ChatGPT;;
        esac"#,
    );
    let file = place.path("tools/models");
    move |readable| {
        let list = r#"{"models":[{"slug":"six","visibility":"list"}]}"#;
        fs::write(&file, if readable { list } else { "try later" }).unwrap();
    }
}

/// What Codex reports of its settings, as far as Orchard reads it.
const TO_ITS_MAKER: &str = r#"{"checks": {
    "config.load": {"details": {"model provider": "openai"}},
    "network.provider_reachability": {"details": {
        "ChatGPT inference URL": "https://chatgpt.com/backend-api/<redacted> connect failed"
    }}
}}"#;

/// A made-up tool that tells its version, and what changes how it answers everything else.
///
/// It sends its requests to its maker, in the words of the real tools.
///
/// The last line is pnpm's. On Linux no Claude Code starts if Orchard cannot tell its program.
pub fn made_up(place: &Place, name: &str) -> impl Fn(&str) + use<> {
    let tools = place.path("tools");
    fs::create_dir_all(&tools).unwrap();
    let tool = tools.join(name);
    let script = format!(
        "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n\
         [ \"$*\" = --version ] && exec echo {name} 1.2.3\n\
         [ \"$*\" = 'auth status --text' ] && exec echo Login method: Claude Max account\n\
         [ \"$1\" = doctor ] && exec echo '{TO_ITS_MAKER}'\n\
         . \"$(dirname \"$0\")/{name}-says\"\n\
         # cmd-shim-target=/usr/bin/true\n"
    );
    write_program(&tool, &script);
    let line = tools.join(format!("{name}-says"));
    move |says: &str| fs::write(&line, says).unwrap()
}

/// An account that is paid by use, as `orchard account add` writes it. Its own tests are beside it,
/// because it needs a terminal. The Host reads it when it starts.
pub fn keep_account(place: &Place, program: &str, address: &str, script: &str) {
    let private = place.data().join("private");
    fs::create_dir_all(&private).unwrap();
    for folder in [place.data(), private.clone()] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let accounts = json!([{
        "name": "Work",
        "program": program,
        "address": address,
        "models": ["main.models.opus", "main.models.small"],
        "headers": { "x-mode": "coding", "x-team": "bells" },
        "command": ["sh", "-c", script],
        "place": if address.contains("127.0.0.1") { "this_computer" } else { "outside" },
    }]);
    let file = private.join("accounts.json");
    fs::write(&file, accounts.to_string()).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
}

/// A made-up Claude Code that works until it is ended. It writes the folder for temporary files that it
/// was given into the file that this names.
pub fn claude_that_waits(place: &Place) -> PathBuf {
    let given = place.path("given");
    made_up(place, "claude")(&format!(
        "case \"$*\" in *--mcp-config*) echo \"$CLAUDE_CODE_TMPDIR\" > '{0}.new'
           mv '{0}.new' '{0}'; exec sleep 600 ;; esac\n\
         echo '{{\"loggedIn\": true, \"authMethod\": \"claude.ai\", \"email\": \"a@example.invalid\"}}'",
        given.display()
    ));
    given
}

/// `of-t3`, of a plugin whose name says nothing about its product. No Host may be there.
pub fn has_an_account_of_a_plugin(place: &Place) {
    let add = r#"INSERT INTO plugins (space, id, folder, name, agreed, agreed_at)
            VALUES ('home', 'mine-1', '/gone/mine', 'mine', '{}', '2026-12-20T09:00:00.000Z');
        INSERT INTO accounts (space, id, name, kind) VALUES ('home', 'of-t3', 'Codex there', 'codex');
        INSERT INTO plugin_accounts (space, account, plugin, theirs, pays, reach, shown, confirmed_at)
            VALUES ('home', 'of-t3', 'mine-1', 'x', '', '', '{"name": "Codex", "product": "T3 Code"}',
                '2026-12-20T09:00:00.000Z')"#;
    place.in_database(async |database| {
        sqlx::raw_sql(add).execute(database).await.unwrap();
    });
}

/// What the Orchard of then kept with a run on `of-t3`: the hash of when the owner confirmed that account, a
/// space, and what they read.
const WORKED_FOR: &str = "c1984a899dc1cb38dc57a4df0358deb794cecacca1e41c2a443e3f95ab0fcd4f";

/// Turns every run at work into one whose agent that plugin started, as the last Orchard that had plugins left
/// it. No Host may be there.
pub fn give_to_a_plugin(place: &Place) {
    has_an_account_of_a_plugin(place);
    let give = format!(
        "INSERT INTO plugin_runs (space, phase, generation, plugin, run, go_at)
            SELECT space, phase, generation, 'mine-1', phase || '-' || generation, started_at
            FROM runs JOIN workers USING (space, phase, generation) WHERE state = 'active';
        UPDATE runs SET process_group = NULL, process_started = NULL, account = 'of-t3',
                signed_in = '{WORKED_FOR}'
            WHERE EXISTS (SELECT 1 FROM plugin_runs p WHERE p.phase = runs.phase
                AND p.generation = runs.generation);
        PRAGMA user_version = 75"
    );
    place.in_database(async |database| {
        sqlx::raw_sql(&give).execute(database).await.unwrap();
    });
}

pub fn new_id() -> String {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let own = std::process::id();
    format!("tap-{own}-{}", LAST.fetch_add(1, Ordering::Relaxed))
}

impl Orchard {
    pub fn port(&self) -> u16 {
        self.name.rsplit(':').next().unwrap().parse().unwrap()
    }

    pub fn start(place: &Place) -> Self {
        Self::start_and_die_at(place, None)
    }

    /// `point` names a place in the program where it kills itself with SIGKILL.
    pub fn start_and_die_at(place: &Place, point: Option<&str>) -> Self {
        Self::start_as(place, point.map(|point| ("ORCHARD_DIE_AT", point)))
    }

    /// The same, for a point that it can reach before it says its link.
    pub fn dies_at(place: &Place, point: &str) {
        Self::dies_with(place, &[("ORCHARD_DIE_AT", point)]);
    }

    pub fn dies_with(place: &Place, variables: &[(&str, &str)]) {
        let program = own(env!("CARGO_BIN_EXE_orchard"));
        let mut command = Self::command(&program, place, variables);
        wait_for_death(&mut command.stdout(Stdio::null()).spawn().unwrap());
    }

    /// What it says when it does not start.
    pub fn refuses(place: &Place, variables: &[(&str, &str)]) -> String {
        let program = own(env!("CARGO_BIN_EXE_orchard"));
        let mut command = Self::command(&program, place, variables);
        let mut started = command.stderr(Stdio::piped()).spawn().unwrap();
        let deadline = Instant::now() + PATIENCE;
        while started.try_wait().unwrap().is_none() {
            if Instant::now() >= deadline {
                let _ = started.kill();
                panic!("it goes on: {:?}", started.wait_with_output().unwrap());
            }
            sleep(Duration::from_millis(20));
        }
        let ended = started.wait_with_output().unwrap();
        assert_eq!(ended.status.code(), Some(1), "{ended:?}");
        String::from_utf8(ended.stderr).unwrap()
    }

    /// What a tool said about itself is old at once.
    pub fn start_with_old_answers(place: &Place) -> Self {
        Self::start_as(place, Some(("ORCHARD_ANSWERS_AGE", "1")))
    }

    /// Waits at one of these points, with `|` between them, once [`Hold::on`] says so.
    pub fn start_and_hold_at(place: &Place, points: &str) -> (Self, Hold) {
        let (at, hold) = Hold::at(place, points);
        (Self::start_as(place, Some(("ORCHARD_HOLD_AT", &at))), hold)
    }

    /// Fails at one of these points, with `|` between them, once for each time that the file which
    /// this gives is there.
    pub fn start_and_fail_at(place: &Place, points: &str) -> (Self, PathBuf) {
        let file = place.path("fail");
        let at = format!("{points}={}", file.display());
        let started = Self::start_as(place, Some(("ORCHARD_FAIL_AT", &at)));
        (started, file)
    }

    /// With one more variable.
    pub fn start_as(place: &Place, variable: Option<(&str, &str)>) -> Self {
        Self::start_build(&own(env!("CARGO_BIN_EXE_orchard")), place, variable)
    }

    /// Another copy of the program, wherever it is.
    pub fn start_build(program: &Path, place: &Place, variable: Option<(&str, &str)>) -> Self {
        Self::start_with(program, place, variable.as_slice())
    }

    pub fn start_with(program: &Path, place: &Place, variables: &[(&str, &str)]) -> Self {
        Self::started(Self::command(program, place, variables))
    }

    fn command(program: &Path, place: &Place, variables: &[(&str, &str)]) -> Command {
        let (data, scripts) = (place.data(), place.scripts());
        let packs = place.path("packs");
        let mut own = vec![
            "--data".as_ref(),
            data.as_os_str(),
            "--stand-in".as_ref(),
            scripts.as_os_str(),
        ];
        // Packs of the owner's own, if a case wrote any.
        if packs.is_dir() {
            own.extend(["--packs".as_ref(), packs.as_os_str()]);
        }
        // And private bundles, each in a folder of its own.
        let bundles = fs::read_dir(place.bundles()).into_iter().flatten();
        let mut bundles: Vec<_> = bundles.map(|entry| entry.unwrap().path()).collect();
        bundles.sort();
        for bundle in &bundles {
            own.extend(["--bundle".as_ref(), bundle.as_os_str()]);
        }
        // Programs that take the place of real ones.
        let tools = place.path("tools");
        let rest = match variables.iter().any(|(name, _)| *name == "HOME") {
            true => path_for_another_home(),
            false => path(),
        };
        let path = format!("{}:{rest}", tools.display());
        Self::serve(program, &own, variables, &path)
    }

    /// A made-up project in a folder of its own, for a first look.
    ///
    /// It removes what other demos left behind. So it gets a temporary folder of its own, or a fault
    /// in that would reach the demos of everybody who works on this computer.
    pub fn demo() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        let mut demo = Self::demo_in(temporary.path());
        demo._temporary = Some(temporary);
        demo
    }

    pub fn demo_in(temporary: &Path) -> Self {
        Self::demo_with(temporary, None)
    }

    pub fn demo_with(temporary: &Path, hold: Option<&str>) -> Self {
        let program = own(env!("CARGO_BIN_EXE_orchard"));
        let mut variables = vec![("TMPDIR", temporary.to_str().unwrap())];
        if let Some(at) = hold {
            variables.push(("ORCHARD_HOLD_AT", at));
        }
        Self::started(Self::serve(
            &program,
            &["--demo".as_ref()],
            &variables,
            &path(),
        ))
    }

    fn serve(program: &Path, more: &[&OsStr], variables: &[(&str, &str)], path: &str) -> Command {
        let mut command = Command::new(program);
        command
            .args(["serve", "--port", "0", "--print-link", "--web", "/nowhere"])
            .args(more)
            .env_clear()
            // Linux usually has no `TMPDIR`, and an empty one names no folder.
            .envs(
                ["HOME", "TMPDIR"]
                    .iter()
                    .filter_map(|name| Some((name, env::var_os(name)?))),
            )
            .env("PATH", path)
            .env("USER", "Drew")
            .env("ORCHARD_LIMITS", LIMITS)
            .env("ORCHARD_DISK", DISK)
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        command.envs(variables.iter().copied());
        command
    }

    fn started(mut command: Command) -> Self {
        let mut program = command.spawn().unwrap();
        let mut lines = BufReader::new(program.stdout.take().unwrap()).lines();
        let mut before = Vec::new();
        let link = lines.find_map(|line| {
            let line = line.unwrap();
            let link = line.strip_prefix("Sign in: http://").map(str::to_owned);
            before.push(line);
            link
        });
        // What it said on standard error is among the output of the tests.
        let link = link.unwrap_or_else(|| {
            let end = Instant::now() + Duration::from_secs(5);
            let ended = loop {
                match program.try_wait().unwrap() {
                    Some(ended) => break ended.to_string(),
                    None if Instant::now() < end => sleep(Duration::from_millis(50)),
                    None => {
                        program.kill().unwrap();
                        break "not by itself, it only said nothing more".into();
                    }
                }
            };
            panic!("Orchard ended without a link: {ended}. It had said: {before:?}")
        });
        let (name, code) = link.split_once("/#code=").unwrap();
        std::thread::spawn(move || lines.for_each(drop));
        let mut orchard = Self {
            program,
            name: name.into(),
            cookie: String::new(),
            page_key: String::new(),
            _temporary: None,
        };
        let (status, head, session) = orchard
            .ask("POST", "/api/session", Some(&json!({ "code": code })))
            .unwrap();
        assert_eq!(status, 200, "{session}");
        let cookie = head.lines().find_map(|line| {
            let (name, value) = line.split_once(": ")?;
            name.eq_ignore_ascii_case("set-cookie").then_some(value)
        });
        orchard.cookie = cookie.unwrap().split(';').next().unwrap().into();
        orchard.page_key = session["pageKey"].as_str().unwrap().into();
        orchard
    }

    pub fn id(&self) -> u32 {
        self.program.id()
    }

    /// Everything that an open page is told from now on, as long as somebody listens.
    pub fn events(&self) -> mpsc::Receiver<String> {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port())).unwrap();
        let (name, cookie, key) = (&self.name, &self.cookie, &self.page_key);
        let request = format!(
            "GET /api/events HTTP/1.1\r\nHost: {name}\r\nSec-Fetch-Site: same-origin\r\n\
             Cookie: {cookie}\r\nX-Orchard-Page-Key: {key}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
        let first = lines.next().unwrap();
        assert!(first.contains("200"), "{first}");
        lines.find(String::is_empty).unwrap();
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || lines.try_for_each(|line| tell.send(line)));
        told
    }

    /// `None` if the Host died before it answered.
    fn ask(&self, method: &str, path: &str, body: Option<&Value>) -> Option<(u16, String, Value)> {
        let (head, body) = self.send(method, path, body)?;
        let status = head.split(' ').nth(1)?.parse().ok()?;
        Some((status, head, serde_json::from_slice(&body).ok()?))
    }

    /// What is no JSON, such as a picture, with everything that stands above it.
    pub fn bytes(&self, path: &str) -> (String, Vec<u8>) {
        self.send("GET", path, None).expect("Orchard answers")
    }

    /// What pages are told from now on, until nothing came for too long. The first says to load everything.
    pub fn news(&self) -> impl Iterator<Item = Value> {
        let stream = self.request("GET", "/api/events", None);
        let lines = BufReader::new(stream.expect("Orchard answers")).lines();
        let began = Instant::now();
        // It also says now and then that it is still there.
        let lines = lines.map_while(move |line| line.ok().filter(|_| began.elapsed() < PATIENCE));
        lines.filter_map(|line| serde_json::from_str(line.strip_prefix("data: ")?).ok())
    }

    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Option<(String, Vec<u8>)> {
        let mut stream = self.request(method, path, body)?;
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).ok()?;
        let end = answer.windows(4).position(|four| four == b"\r\n\r\n")? + 4;
        let body = answer.split_off(end);
        Some((String::from_utf8(answer).unwrap(), body))
    }

    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> Option<TcpStream> {
        let body = body.map(Value::to_string).unwrap_or_default();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port())).ok()?;
        // A Mac refuses this if the Host has died since the line above.
        stream.set_read_timeout(Some(PATIENCE)).ok()?;
        let name = &self.name;
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {name}\r\nOrigin: http://{name}\r\n\
             Sec-Fetch-Site: same-origin\r\nContent-Type: application/json\r\n\
             Cookie: {}\r\nX-Orchard-Page-Key: {}\r\nConnection: close\r\n\
             Content-Length: {}\r\n\r\n{body}",
            self.cookie,
            self.page_key,
            body.len()
        );
        stream.write_all(request.as_bytes()).ok()?;
        Some(stream)
    }

    pub fn try_get(&self, path: &str) -> Option<(u16, Value)> {
        let (status, _, answer) = self.ask("GET", path, None)?;
        Some((status, answer))
    }

    pub fn get(&self, path: &str) -> Value {
        let (status, _, answer) = self.ask("GET", path, None).expect("Orchard answers");
        assert_eq!(status, 200, "GET {path}: {answer}");
        answer
    }

    /// One tap, which may be refused or never answered.
    pub fn try_tap(&self, path: &str, body: &Value) -> Option<(u16, Value)> {
        let mut body = body.clone();
        if body.get("requestId").is_none() {
            body["requestId"] = new_id().into();
        }
        let (status, _, answer) = self.ask("POST", path, Some(&body))?;
        Some((status, answer))
    }

    pub fn tap(&self, path: &str, body: &Value) -> Value {
        let (status, answer) = self.try_tap(path, body).expect("Orchard answers");
        assert_eq!(status, 200, "POST {path} {body}: {answer}");
        answer
    }

    pub fn refused(&self, path: &str, body: &Value) -> (u16, String) {
        let (status, answer) = self.try_tap(path, body).expect("Orchard answers");
        assert_ne!(status, 200, "POST {path} {body}");
        (status, answer["message"].as_str().unwrap().into())
    }

    /// The project with one check that passes without a TODO, and another.
    pub fn add_project(&self, place: &Place) -> String {
        let checks = json!([
            { "name": "No TODO", "command": ["sh", "todo.sh"] },
            { "name": "Has a README", "command": ["test", "-s", "README.md"] },
        ]);
        self.add_project_with(place, &checks)
    }

    pub fn add_project_with(&self, place: &Place, checks: &Value) -> String {
        let project = json!({
            "name": "Bells",
            "repo": place.repo(),
            "git": place.repo().join(".git"),
            "base": "main",
            "checks": checks,
        });
        let project = self.tap("/api/projects", &project);
        project["id"].as_str().unwrap().into()
    }

    /// The mark of who is signed in there, as the page reads it. Null if the tool does not say.
    pub fn signed_in(&self, account: &str) -> Value {
        let known = self.get("/api/accounts");
        let mut known = known.as_array().unwrap().iter();
        known.find(|one| one["id"] == account).unwrap()["signedIn"].clone()
    }

    /// The same start on another account, for whoever is signed in there now.
    pub fn choose(&self, body: &mut Value, account: &str) {
        body["accountId"] = account.into();
        body["signedIn"] = self.signed_in(account);
    }

    pub fn allow_spending(&self) {
        self.tap(
            "/api/accounts/stand-in/budget",
            &json!({ "budget": "no_limit", "was": "not_set", "later": true }),
        );
    }

    /// `Project.startsFrom` of the project of this task, as a page has it now.
    pub fn starts_from(&self, task: &Value) -> Value {
        let projects = self.get("/api/projects");
        let mut projects = projects.as_array().unwrap().iter();
        let project = projects.find(|one| one["id"] == task["projectId"]);
        let mark = project.unwrap()["startsFrom"].clone();
        assert!(mark.is_string(), "{project:#?}");
        mark
    }

    /// A Lead on the stand-in that may start by itself.
    pub fn add_lead(&self, project: &str) {
        self.allow_spending();
        self.tap(
            &format!("/api/projects/{project}/lead"),
            &json!({ "accountId": STAND_IN, "startsItself": true }),
        );
    }

    /// What the page shows of a workflow before a task is made from it.
    pub fn fingerprint(&self, workflow: &str) -> Value {
        let packs = self.get("/api/packs");
        let flows = packs.as_array().unwrap().iter();
        let mut flows = flows.flat_map(|pack| pack["workflows"].as_array().unwrap());
        flows.find(|flow| flow["id"] == workflow).unwrap()["fingerprint"].clone()
    }

    /// An approved task.
    pub fn add_task(&self, project: &str, title: &str) -> String {
        self.add_task_with(project, title, SMALL_CHANGE)
    }

    pub fn add_task_with(&self, project: &str, title: &str, workflow: &str) -> String {
        self.add_task_of(project, title, workflow, DESIGN)
    }

    pub fn add_task_of(&self, project: &str, title: &str, workflow: &str, design: &str) -> String {
        let id = self.draft_task(project, title, workflow, design);
        let approval = json!({
            "revision": 1, "newest": 1, "publication": 0, "plan": 0, "closes": [], "stops": [],
            "outdates": [],
        });
        let task = self.tap(&format!("/api/tasks/{id}/approve"), &approval);
        assert_eq!(task["phaseDetails"][0]["status"], "ready");
        id
    }

    /// One whose design nobody approved yet.
    pub fn draft_task(&self, project: &str, title: &str, workflow: &str, design: &str) -> String {
        let task = json!({
            "title": title,
            "outcome": "At night nothing rings.",
            "workflow": workflow,
            "fingerprint": self.fingerprint(workflow),
            "design": design,
        });
        let task = self.tap(&format!("/api/projects/{project}/tasks"), &task);
        assert_eq!(task["phaseDetails"][0]["status"], "blocked");
        text(&task["id"]).into()
    }

    pub fn action_row(&self, task: &str, action: &str) -> Value {
        let page = self.task(task);
        let rows = &page["limits"]["rows"];
        rows.as_array()
            .unwrap()
            .iter()
            .find(|r| r["action"] == action)
            .unwrap_or_else(|| panic!("{action}: {rows}"))
            .clone()
    }

    pub fn task(&self, task: &str) -> Value {
        self.get(&format!("/api/tasks/{task}"))
    }

    /// Waits until a phase is as described, and returns the whole task.
    pub fn until(&self, task: &str, name: &str, is: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let task = self.task(task);
            let phase = phase(&task, name);
            if is(phase) {
                return task;
            }
            assert!(
                Instant::now() < deadline,
                "{name} is {phase:#}\n{:#}",
                self.log(phase)
            );
            sleep(Duration::from_millis(40));
        }
    }

    pub fn until_status(&self, task: &str, name: &str, status: &str) -> Value {
        self.until(task, name, |phase| {
            // A run that is over still has to be cleaned up before the next one can start.
            let settled = phase.get("handoffBlocked").is_none();
            phase["status"] == status && (status == "working" || settled)
        })
    }

    /// Waits until every check on the current save has ended.
    pub fn until_checked(&self, task: &str, name: &str) -> Value {
        self.until(task, name, |phase| {
            !phase["checks"].as_array().unwrap().is_empty() && checks_ended(phase)
        })
    }

    pub fn log(&self, phase: &Value) -> Value {
        self.get(&format!("/api/phases/{}/log", text(&phase["id"])))
    }

    /// Everything a phase's log says, as one text.
    pub fn log_text(&self, phase: &Value) -> String {
        let lines = self.log(phase);
        let lines = lines.as_array().unwrap().iter();
        lines
            .map(|line| text(&line["text"]).to_owned() + "\n")
            .collect()
    }

    /// As on the page, once it is known which commit it starts at.
    fn start_when_known(&self, task: &str, name: &str) -> (String, Value) {
        let task = self.until(task, name, |phase| phase["baseCommit"].is_string());
        start(&task, name)
    }

    pub fn start_phase(&self, task: &str, name: &str) -> Value {
        let (path, body) = self.start_when_known(task, name);
        self.tap(&path, &body)
    }

    pub fn resume(&self, task: &str, name: &str) -> Value {
        let task = self.task(task);
        let (path, body) = resume(&task, name);
        self.tap(&path, &body)
    }

    /// Waits for the checks first. One that ends in between makes the tap outdated.
    pub fn accept(&self, task: &str, name: &str, despite_checks: bool) -> Value {
        let task = self.until(task, name, checks_ended);
        let (path, mut body) = decide(&task, name, "accept");
        body["despiteChecks"] = despite_checks.into();
        self.tap(&path, &body)
    }

    // During setup only, retry the same decision if the Host is still reading the repository.
    // A different base, an unknown outcome or any other refusal must still fail the journey.
    fn start_for_setup(&self, task: &str, name: &str) {
        let (path, body) = self.start_when_known(task, name);
        let deadline = Instant::now() + PATIENCE;
        loop {
            let (status, answer) = self.try_tap(&path, &body).expect("Orchard answers");
            let reading = status == 422
                && answer["error"] == "blocked"
                && answer["message"].as_str().is_some_and(|message| {
                    message.starts_with("The repository of ")
                        && message.ends_with("Nothing was started. Orchard goes on reading it. Try again in a moment.")
                });
            if !reading || Instant::now() >= deadline {
                assert_eq!(status, 200, "POST {path} {body}: {answer}");
                return;
            }
        }
    }

    /// Runs and accepts each phase that is left. The scripts have to finish.
    pub fn accept_all(&self, task: &str) -> Value {
        let phases = self.task(task)["phases"].clone();
        for phase in phases.as_array().unwrap() {
            if phase["status"] != "done" {
                let name = text(&phase["name"]);
                self.start_for_setup(task, name);
                self.until_status(task, name, "result");
                self.accept(task, name, true);
            }
        }
        self.task(task)
    }

    pub fn signal(&self, signal: &str) {
        let id = self.id().to_string();
        let sent = Command::new("/bin/kill").args([signal, &id]).status();
        assert!(sent.unwrap().success());
    }

    /// Asks it to stop, as Ctrl-C does.
    pub fn stop(self) -> ExitStatus {
        self.stop_with("-INT")
    }

    pub fn stop_with(self, signal: &str) -> ExitStatus {
        self.signal(signal);
        self.ended()
    }

    pub fn has_ended(&mut self) -> bool {
        self.program.try_wait().unwrap().is_some()
    }

    /// Once somebody has asked it to stop.
    pub fn ended(mut self) -> ExitStatus {
        self.program.wait().unwrap()
    }

    /// It dies by itself, maybe before anybody can sign in.
    pub fn dies(place: &Place, variables: &[(&str, &str)]) {
        let program = own(env!("CARGO_BIN_EXE_orchard"));
        let mut command = Self::command(&program, place, variables);
        wait_for_death(&mut command.stdout(Stdio::null()).spawn().unwrap());
    }

    /// It stopped answering, which only SIGKILL explains.
    pub fn died(mut self) {
        wait_for_death(&mut self.program);
    }
}

fn wait_for_death(program: &mut Child) {
    let deadline = Instant::now() + PATIENCE;
    while program.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = program.kill();
            panic!("it runs but does not answer");
        }
        sleep(Duration::from_millis(20));
    }
    let ended = program.wait().unwrap();
    assert_eq!(ended.signal(), Some(9), "{ended}");
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("{value} is text"))
}

pub fn phase<'a>(task: &'a Value, name: &str) -> &'a Value {
    let phases = task["phaseDetails"].as_array().unwrap();
    phases.iter().find(|phase| phase["name"] == name).unwrap()
}

pub fn checks_ended(phase: &Value) -> bool {
    let mut checks = phase["checks"].as_array().unwrap().iter();
    checks.all(|check| check["state"] != "waiting" && check["state"] != "running")
}

pub fn before(task: &Value) -> Value {
    let known = task.get("startsBefore").cloned();
    known.unwrap_or_else(|| json!({ "number": 0, "holds": false }))
}

/// What a tap sends that lets phases start by themselves on `account`.
pub fn by_itself(
    orchard: &Orchard,
    task: &Value,
    account: &str,
    names: &[&str],
) -> (String, Value) {
    let approval = approval(task);
    let mut body = json!({
        "accountId": account, "phases": seen_phases(task, names), "requestId": new_id(),
        "before": before(task),
        "signedIn": orchard.signed_in(account), "startsFrom": orchard.starts_from(task),
    });
    for part in ["publication", "newest", "plan"] {
        body[part] = approval[part].clone();
    }
    let path = format!("/api/tasks/{}/start-by-itself", text(&task["id"]));
    (path, body)
}

/// The question a phase waits with.
pub fn open_question(task: &Value) -> &Value {
    let requests = task["requests"].as_array().unwrap();
    let mut open = requests.iter().filter(|request| request["state"] == "open");
    let question = open.next().expect("a question is open");
    assert!(open.next().is_none(), "one question at a time");
    question
}

/// Asks something that only the owner decides.
pub const ASKS: &str = r#"
call request_help {"kind": "decision", "goal": "g", "situation": "s", "ask": "Which one?", "subjectRevision": "publication-1", "designRef": {"artifactRef": "scope", "revision": "publication-1"}, "recommendation": "The first", "options": [{"label": "The first", "consequence": "It is quick."}, {"label": "The second", "consequence": "It lasts."}], "blocking": true, "safeDefault": "Wait."}
finish
"#;

/// “Answer and continue”, with the first option.
pub fn answer_and_go_on(orchard: &Orchard, task: &Value) -> (String, Value) {
    let (path, mut body) = answer(task, open_question(task));
    body["requestId"] = new_id().into();
    body["continues"] = goes_on(orchard, task, "Implement");
    (path, body)
}

/// The same phase goes on with the tap that this is a part of.
pub fn goes_on(orchard: &Orchard, task: &Value, name: &str) -> Value {
    let phase = phase(task, name);
    let mut on = json!({
        "accountId": phase["run"]["accountId"], "signedIn": STAND_IN,
        "plan": task["plan"]["version"], "newest": task["design"]["latest"]["number"],
        "startsFrom": orchard.starts_from(task),
    });
    if let Some(without) = phase.get("startsWithout") {
        on["without"] = without["says"].clone();
    }
    on
}

/// These phases with their newest generation, as a yes to more than one start sends them.
pub fn seen_phases(task: &Value, names: &[&str]) -> Vec<Value> {
    let seen = |name: &&str| {
        let phase = phase(task, name);
        let generation = phase["run"]["generation"].as_i64().unwrap_or(0);
        json!({ "phaseId": phase["id"], "generation": generation })
    };
    names.iter().map(seen).collect()
}

/// Who gets the owner's words now, for a note or an answer.
pub fn receiver(phase: &Value) -> Value {
    let mut receiver = json!({
        "generation": phase["run"]["generation"].as_i64().unwrap_or(0),
        "working": phase["status"] == "working",
    });
    if phase["status"] == "result" {
        receiver["outdates"] = phase["result"]["id"].clone();
    }
    receiver
}

/// The number of the yes that a worker of this phase works from. An older Orchard knew only approvals.
fn yes(task: &Value, phase: &Value) -> Value {
    let yes = phase.get("yes");
    yes.unwrap_or(&task["design"]["publication"]["number"])
        .clone()
}

/// A note as the page sends it, with the approval and the worker on screen.
pub fn note(task: &Value, name: &str, words: &str) -> (String, Value) {
    let phase = phase(task, name);
    let mut note = receiver(phase);
    note["text"] = words.into();
    note["publication"] = yes(task, phase);
    (format!("/api/phases/{}/notes", text(&phase["id"])), note)
}

/// How a tap on Start would look, with everything that is on screen.
pub fn start(task: &Value, name: &str) -> (String, Value) {
    let phase = phase(task, name);
    let mut body = json!({
        "accountId": STAND_IN,
        "signedIn": STAND_IN,
        "publication": yes(task, phase),
        "plan": task["plan"]["version"],
        "generation": phase["run"]["generation"].as_i64().unwrap_or(0),
        "baseCommit": phase["baseCommit"],
        "earlier": phase["earlier"],
        "waiting": waiting(phase),
    });
    if phase["designs"] == true && phase["review"] == true {
        body["design"] = seen_design(task)["revision"].clone();
    }
    (format!("/api/phases/{}/start", text(&phase["id"])), body)
}

/// Dropping a task, with everything on screen that it ends.
pub fn dropping(task: &Value) -> Value {
    let approval = approval(task);
    let mut body = json!({
        "publication": approval["publication"], "stops": approval["stops"],
        "waitedForBy": task["waitedForBy"],
    });
    if let Some(result) = accepted(task) {
        body["resultId"] = result.into();
    }
    body
}

/// The accepted result of the last phase that was not left out.
pub fn accepted(task: &Value) -> Option<&str> {
    let mut phases = task["phaseDetails"].as_array()?.iter().rev();
    let last = phases.find(|phase| phase["status"] != "left_out")?;
    let done = last["status"] == "done";
    last["result"]["id"].as_str().filter(|_| done)
}

/// Completing an initiative, with the warning that is on screen.
pub fn completing(initiative: &Value) -> Value {
    let warning = &initiative["warning"];
    let states = |list: &Value| {
        let tasks = list.as_array().unwrap().iter();
        let seen = |task: &Value| json!({ "taskId": task["taskId"], "state": task["state"] });
        tasks.map(seen).collect::<Vec<_>>()
    };
    json!({
        "version": initiative["version"], "results": warning["results"],
        "open": states(&warning["open"]), "unchecked": states(&warning["unchecked"]),
        "waitedForBy": warning["waitedForBy"],
    })
}

/// The messages on screen that the next worker gets.
pub fn waiting(phase: &Value) -> Vec<&Value> {
    let waiting = phase["waiting"].as_array().unwrap().iter();
    waiting.map(|message| &message["id"]).collect()
}

/// The task as if it had only this change, counted from 0. So every tap is made as for any other task.
pub fn of(task: &Value, change: usize) -> Value {
    let mine = task["changes"][change]["phaseIds"].as_array().unwrap();
    let mut one = task.clone();
    let phases = one["phaseDetails"].as_array_mut().unwrap();
    phases.retain(|phase| mine.contains(&phase["id"]));
    for name in ["afterAcceptance", "afterEnding"] {
        if let Some(value) = task["changes"][change].get(name) {
            one[name] = value.clone();
        }
    }
    one
}

/// What the page sends back about the changes that it showed.
pub fn read_changes(task: &Value) -> Value {
    let names = &task["namesChanges"];
    let named = names["changes"].as_array().unwrap().iter();
    let named =
        named.map(|one| json!({ "name": one["name"], "id": one["id"], "merged": one["merged"] }));
    let out = names["out"].as_array().unwrap().iter();
    let out = out.map(|one| {
        let mut seen = json!({ "id": one["id"], "pullRequest": one["pullRequest"] });
        if let Some(unfinished) = one.get("unfinished") {
            seen["unfinished"] = unfinished.clone();
        }
        seen
    });
    json!({ "named": named.collect::<Vec<_>>(), "out": out.collect::<Vec<_>>(), "leftOut": [] })
}

/// The newest design on screen, with the review that says the most about it.
pub fn seen_design(task: &Value) -> Value {
    let versions = task["designing"]["versions"].as_array();
    let Some((newest, all)) = versions.and_then(|all| Some((all.last()?, all))) else {
        return Value::Null;
    };
    let mut seen = json!({ "revision": newest["revision"] });
    let mut before = all.iter().rev();
    if let Some(one) =
        before.find(|one| one.get("review").is_some() && one["accepted"] == newest["accepted"])
    {
        seen["review"] = one["review"]["resultId"].clone();
    }
    seen
}

/// The approval of the newest revision, with everything on screen that it ends.
pub fn approval(task: &Value) -> Value {
    let phases = task["phaseDetails"].as_array().unwrap();
    let working = phases.iter().filter(|phase| phase["status"] == "working");
    let results = phases.iter().filter(|phase| phase["status"] == "result");
    let open = task["requests"].as_array().unwrap().iter();
    let open = open.filter(|request| request["state"] == "open");
    let mut body = json!({
        "revision": task["design"]["latest"]["number"],
        "newest": task["design"]["latest"]["number"],
        "publication": task["design"]["publication"]["number"].as_i64().unwrap_or(0),
        "plan": task["plan"]["version"],
        "closes": open.map(|r| json!({ "id": r["id"], "version": r["version"] }))
            .collect::<Vec<_>>(),
        "stops": working
            .map(|p| json!({ "phaseId": p["id"], "generation": p["run"]["generation"] }))
            .collect::<Vec<_>>(),
        "outdates": results.map(|p| &p["result"]["id"]).collect::<Vec<_>>(),
    });
    let links: Vec<_> = task["artifacts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let mut proposal = one.get("proposal")?.clone();
            proposal["linkId"] = one["linkId"].clone();
            Some(proposal)
        })
        .collect();
    if !links.is_empty() {
        body["access"] = links.into();
    }
    if task.get("leftOut").is_some() {
        body["leftOut"] = task["leftOut"]["id"].clone();
    }
    if let Some(review) = seen_design(task)["review"].as_str() {
        body["review"] = review.into();
    }
    if let Some(accepted) = task["designing"]["accepted"]["number"].as_i64() {
        body["accepted"] = accepted.into();
    }
    body
}

pub fn approval_preview(host: &Orchard, task: &str, body: &Value) -> Value {
    let rollouts: Vec<_> = body["rollouts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|one| &one["reader"])
        .collect();
    let choices = json!({"revision":body["revision"], "access":body.get("access").cloned().unwrap_or(json!([])),
        "optional":body.get("optional").cloned().unwrap_or(json!([])), "rollouts":rollouts});
    let query: String = choices
        .to_string()
        .bytes()
        .map(|b| format!("%{b:02x}"))
        .collect();
    host.get(&format!("/api/tasks/{task}/approval-plan?choices={query}"))
}

/// The same by an owner who wants no review of the design, while none is complete.
pub fn without_review(task: &Value) -> Value {
    assert!(task["designing"]["needsReview"].is_string(), "{task:#}");
    let mut body = approval(task);
    body["withoutReview"] = true.into();
    body
}

/// The yes to the newest brief, with everything on screen that it ends. Nothing starts by itself.
pub fn accepting(task: &Value) -> (String, Value) {
    let seen = approval(task);
    let designing = &task["designing"];
    let body = json!({
        "revision": designing["brief"]["number"], "newest": seen["newest"],
        "accepted": designing["accepted"]["number"].as_i64().unwrap_or(0), "plan": seen["plan"],
        "closes": seen["closes"], "stops": seen["stops"], "undoes": designing["undoes"],
    });
    (
        format!("/api/tasks/{}/accept-brief", text(&task["id"])),
        body,
    )
}

/// What an approval or a yes to a brief carries, so that this step starts by itself.
pub fn starts_itself(orchard: &Orchard, task: &Value, name: &str) -> Value {
    json!({
        "accountId": STAND_IN, "signedIn": orchard.signed_in(STAND_IN), "before": before(task),
        "phases": seen_phases(task, &[name]), "startsFrom": orchard.starts_from(task),
    })
}

pub fn resume(task: &Value, name: &str) -> (String, Value) {
    let phase = phase(task, name);
    let (_, mut body) = start(task, name);
    body["save"] = phase["save"]["number"].as_i64().unwrap_or(0).into();
    if let Some(aside) = phase["run"]["setAside"]["ref"].as_str() {
        body["setAside"] = aside.into();
    }
    (format!("/api/phases/{}/continue", text(&phase["id"])), body)
}

/// The tap that adds the accepted commit as a branch: by the name in `branch`, or in `otherName`.
pub fn retry(task: &Value, name: &str) -> (String, Value) {
    let phase = phase(task, "Implement");
    let body = json!({ "resultId": phase["result"]["id"], "branch": phase["delivery"][name] });
    (format!("/api/phases/{}/branch", text(&phase["id"])), body)
}

pub fn seen_checks(phase: &Value) -> Vec<Value> {
    let checks = phase["checks"].as_array().unwrap().iter();
    let seen = |check: &Value| json!({ "name": check["name"], "state": check["state"], "attempt": check["attempt"] });
    checks.map(seen).collect()
}

pub fn effects(task: &Value, choice: &str) -> Value {
    Value::Array(
        task["afterAcceptance"][choice]
            .as_array()
            .into_iter()
            .flatten()
            .map(|one| one["fact"].clone())
            .collect(),
    )
}

pub fn decide(task: &Value, name: &str, decision: &str) -> (String, Value) {
    let phase = phase(task, name);
    let task = task["changes"]
        .as_array()
        .and_then(|changes| {
            changes.iter().find(|line| {
                line["phaseIds"]
                    .as_array()
                    .is_some_and(|ids| ids.contains(&phase["id"]))
            })
        })
        .unwrap_or(task);
    let body = json!({
        "resultId": phase["result"]["id"],
        "commit": phase["result"]["commit"],
        "publication": phase["result"]["publication"],
        "checks": seen_checks(phase),
        "finishes": task["afterAcceptance"]["endsWith"] == phase["result"]["id"],
        "effects": effects(task, if decision == "only_accept" { "onlyAccept" } else { decision }),
        "decision": decision,
    });
    (format!("/api/phases/{}/result", text(&phase["id"])), body)
}

/// The first option of a task's question.
pub fn answer(task: &Value, question: &Value) -> (String, Value) {
    let phases = task["phaseDetails"].as_array().unwrap();
    let asks = phases.iter().find(|p| p["id"] == question["phaseId"]);
    let mut body = receiver(asks.unwrap());
    body["version"] = question["version"].clone();
    body["publication"] = question["publication"].clone();
    body["responseId"] = question["options"][0]["responseId"].clone();
    let id = text(&question["id"]);
    (format!("/api/requests/{id}/answer"), body)
}

/// Calls a tool as the agent of a phase's newest worker would. The agent itself hangs.
pub fn call(place: &Place, phase: &Value, tool: &str, given: &Value) -> Result<Value, String> {
    let told = told(place, phase, tool, given)?;
    Ok(serde_json::from_str(told.rsplit_once("\n\n").unwrap().0).unwrap())
}

/// The same with the words that the agent reads.
pub fn told(place: &Place, phase: &Value, tool: &str, given: &Value) -> Result<String, String> {
    told_as(place, phase, tool, given, &new_id())
}

pub fn told_as(
    place: &Place,
    phase: &Value,
    tool: &str,
    given: &Value,
    call: &str,
) -> Result<String, String> {
    let (id, generation) = (text(&phase["id"]), &phase["run"]["generation"]);
    let run = format!("private/runs/{id}-{generation}");
    let path = place.data().join(run).join("secret/token");
    let began = Instant::now();
    while !path.is_file() {
        assert!(began.elapsed().as_secs() < 20, "no run");
        sleep(Duration::from_millis(30));
    }
    let run = orchard_host::RunFile::read(&path).unwrap();
    tool_reply(&run, "worker", tool, given, call)
}

pub fn reader_needs(reader: &Value) -> Value {
    let path = Path::new(text(&reader["command"][3]));
    let run = orchard_host::RunFile::read(path).unwrap();
    let said = tool_reply(&run, "reader", "what_needs_me", &json!({}), &new_id()).unwrap();
    serde_json::from_str(said.rsplit_once("\n\n").unwrap().0).unwrap()
}

fn tool_reply(
    run: &orchard_host::RunFile,
    who: &str,
    tool: &str,
    given: &Value,
    call: &str,
) -> Result<String, String> {
    let (host, token, body) = (run.host, &run.token, given.to_string());
    let request = format!(
        "POST /{who}/tools/{tool} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\n\
         X-Orchard-Call: {call}\r\nX-Orchard-Nonce: 0123456789abcdef\r\n\
         Content-Type: application/json\r\nConnection: close\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect(host).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (_, answer) = answer.split_once("\r\n\r\n").unwrap();
    let answer: Value = serde_json::from_str(answer).unwrap();
    match answer["text"].as_str() {
        Some(told) => Ok(told.into()),
        None => Err(text(&answer["message"]).into()),
    }
}

/// Nobody can end a run that never got its brief, and everyone can once it did. Its agent has to hang,
/// because the stand-in gets the brief by itself.
pub fn ends_only_with_its_brief(place: &Place, run: &Value, tool: &str, given: &Value) {
    let refused = call(place, run, tool, given).unwrap_err();
    let why = "You never got your brief, so nothing was saved. Call get_brief";
    assert!(refused.starts_with(why), "{refused}");
    call(place, run, "get_brief", &json!({})).unwrap();
    call(place, run, tool, given).unwrap();
}

/// More than a log can hold. Then it goes on, hands in a save and ends badly.
pub const WRITES_TOO_MUCH: &str = "flood 1100 4000\nsay After the flood.\n\
    call save_progress {\"note\": \"Still at work\"}\ncrash 3";

pub fn log_is_full_and_has_the_end(place: &Place) {
    let of = |what: &str| {
        place.rows(&format!(
            "SELECT CAST(n AS TEXT) FROM log_lines WHERE {what}"
        ))
    };
    let full: Vec<_> = of(&format!("text = '{}'", FULL.replace('\'', "''")));
    assert_eq!(full.len(), 1, "it is said once");
    assert!(of("text LIKE '%After the flood%'").is_empty());
    let end = "text = (SELECT detail FROM runs WHERE detail <> '')";
    assert_eq!(of(end).len(), 1, "why it ended is said all the same");
    let size = "SELECT CAST(sum(length(CAST(text AS BLOB))) AS TEXT) FROM log_lines";
    let size: usize = place.rows(size)[0].parse().unwrap();
    assert!((3_800_000..4_010_000).contains(&size), "{size}");
}

/// A pack of the owner's own whose workflow leaves the rollout to them.
pub fn with_a_rollout(place: &Place) {
    let own = place.path("packs/own");
    let workflow = own.join("workflows/ship");
    fs::create_dir_all(&workflow).unwrap();
    let pack = json!({ "format": 1, "name": "own", "version": "1.0.0", "description": "Mine.",
        "skills": [], "workflows": ["ship"] });
    fs::write(own.join("pack.json"), pack.to_string()).unwrap();
    let step = |name: &str, reads: bool| {
        json!({ "name": name, "purpose": format!("Do {name}."), "readOnly": reads,
            "skills": [], "proof": "It names what it rests on." })
    };
    let mut logs = step("Check the logs", true);
    logs["optional"] = "When a mistake would only show in the logs.".into();
    // Only this one leaves something out, so it has to be found by its place among all steps.
    let mut report = step("Write it down", false);
    report["earlierResults"] = json!(["Implement"]);
    let phases = json!([
        { "name": "Build", "steps": [step("Implement", false)] },
        { "name": "Rollout", "optional": "When members get the change behind a feature flag.",
          "steps": [step("Switch it on", false), logs] },
        { "name": "Report", "steps": [report] },
    ]);
    let ship = json!({ "version": "1.0.0", "name": "Ship", "description": "Build it and hand it out.",
        "phases": phases });
    fs::write(workflow.join("workflow.json"), ship.to_string()).unwrap();
    let design = "# Change\n\n## Outcome\n\n## Scope\n\n## Acceptance\n";
    fs::write(workflow.join("design.md"), design).unwrap();
}

/// A new task with that workflow.
pub fn may_leave_out(orchard: &Orchard, design: &str) -> Value {
    json!({ "title": "Quiet hours", "outcome": "At night nothing rings.", "workflow": "own/ship",
        "fingerprint": orchard.fingerprint("own/ship"), "design": design })
}

/// One choice for each part that it leaves to the owner.
pub fn switched(rollout: bool, logs: bool) -> Value {
    json!([
        { "part": "phase", "name": "Rollout", "on": rollout },
        { "part": "step", "name": "Check the logs", "on": logs },
    ])
}
