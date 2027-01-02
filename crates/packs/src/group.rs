//! One program and everything it starts, stopped together.

use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus},
    time::{Duration, Instant},
};

type Start = fn(&OsStr, &OsStr) -> Command;
type Spawn = fn(&mut Command) -> io::Result<Child>;
type Force = fn(&Child);
static GUARD: std::sync::OnceLock<(Start, Spawn, Force)> = std::sync::OnceLock::new();

/// Installed once by the Host before any artifact type, extension or check runs.
pub fn guard_programs(start: Start, spawn: Spawn, force: Force) {
    GUARD.set((start, spawn, force)).expect("only one Host");
}

pub(crate) struct Group {
    pub child: Child,
    force: Option<Force>,
    ended: bool,
    patience: Duration,
}

impl Group {
    /// `patience` is how long it gets to end after it was asked to.
    pub fn start(command: &mut Command, patience: Duration, wrapped: bool) -> io::Result<Self> {
        let guard = GUARD.get();
        if wrapped || guard.is_none() {
            own_group(command);
        }
        let child = match guard {
            Some((_, spawn, _)) => spawn(command)?,
            None => command.spawn()?,
        };
        Ok(Self {
            child,
            force: guard.filter(|_| !wrapped).map(|g| g.2),
            ended: false,
            patience,
        })
    }

    /// Stop whatever is left of the group, then collect the program's exit status. A program that
    /// still runs is asked first, because a wrapper may have to end processes that only it knows.
    /// `wait` is called again and again meanwhile. It has to read the output, or a program that
    /// writes would wait for a reader, and to take a moment if there is none.
    ///
    /// The order matters. Until its status is collected, no other process can get the
    /// program's ID, so this cannot stop a stranger.
    pub fn end(&mut self, wait: &mut dyn FnMut()) -> io::Result<ExitStatus> {
        if !self.ended {
            if !self.has_exited() {
                ask(&mut self.child);
                let end = Instant::now() + self.patience;
                while !self.has_exited() && Instant::now() < end {
                    wait();
                }
            }
            match self.force {
                Some(force) => force(&self.child),
                None => stop(&mut self.child),
            }
            self.ended = true;
        }
        self.child.wait()
    }

    /// True once the program itself ended. Does not collect its status.
    pub fn has_exited(&mut self) -> bool {
        has_exited(&mut self.child)
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        // Nobody holds the output any more, so writing to it fails instead of waiting.
        let _ = self.end(&mut || std::thread::sleep(Duration::from_millis(20)));
    }
}

/// Starts this program where the system would find it on `path`, whose folders are all absolute. If a
/// program gets another `PATH`, Rust starts it by its name only with a fork of the whole Host, which
/// takes many times as long:
/// <https://github.com/rust-lang/rust/blob/1.95.0/library/std/src/sys/process/unix/unix.rs>.
/// A script is left to the system, which looks on if its interpreter is missing and gives it to `sh` if
/// it names none.
#[cfg(unix)]
pub(crate) fn by_place(path: &str, program: &OsStr, wrapped: bool) -> Command {
    use rustix::fs::{Access, access};
    let is_name = Path::new(program).file_name() == Some(program);
    let mut places = path
        .split(':')
        .map(|folder| Path::new(folder).join(program));
    let runs = |place: &PathBuf| place.is_file() && access(place, Access::EXEC_OK).is_ok();
    let found = places
        .find(runs)
        .filter(|place| is_name && is_native(place));
    let place = found.as_deref().map_or(program, Path::as_os_str);
    if !wrapped && let Some((start, _, _)) = GUARD.get() {
        return start(place, program);
    }
    let mut command = Command::new(place);
    std::os::unix::process::CommandExt::arg0(&mut command, program);
    command
}

/// Whether it is a program of Linux or of a Mac, and no script.
#[cfg(unix)]
fn is_native(program: &Path) -> bool {
    use std::io::Read;
    let mut first = [0; 4];
    let read = std::fs::File::open(program).and_then(|mut file| file.read_exact(&mut first));
    let mac = [[0xcf, 0xfa, 0xed, 0xfe], [0xca, 0xfe, 0xba, 0xbe]];
    read.is_ok() && (first == *b"\x7fELF" || mac.contains(&first))
}

#[cfg(not(unix))]
pub(crate) fn by_place(_: &str, program: &OsStr, _: bool) -> Command {
    Command::new(program)
}

#[cfg(unix)]
fn own_group(command: &mut Command) {
    std::os::unix::process::CommandExt::process_group(command, 0);
}

#[cfg(unix)]
fn ask(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    let _ = kill_process_group(Pid::from_child(child), Signal::TERM);
}

#[cfg(unix)]
fn stop(child: &mut Child) {
    use rustix::process::{Pid, Signal, kill_process_group};
    // Fails if only the ended program is left, which is the usual case.
    let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
}

#[cfg(unix)]
fn has_exited(child: &mut Child) -> bool {
    use rustix::io::Errno;
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
    let look = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let found = waitid(WaitId::Pid(Pid::from_child(child)), look);
    !matches!(found, Ok(None) | Err(Errno::INTR))
}

// `run` refuses to start anything on other systems. These only have to compile.
#[cfg(not(unix))]
fn own_group(_: &mut Command) {}

#[cfg(not(unix))]
fn ask(_: &mut Child) {}

#[cfg(not(unix))]
fn stop(child: &mut Child) {
    let _ = child.kill();
}

#[cfg(not(unix))]
fn has_exited(child: &mut Child) -> bool {
    !matches!(child.try_wait(), Ok(None))
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

    #[test]
    #[cfg_attr(on_a_mac_too, doc = "A Mac has other programs to start")]
    fn a_program_is_found_where_the_system_would_find_it() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        // One without `it`, a folder of that name, a file that nobody may run, two that fit, and a script.
        for folder in ["none", "folder/it", "text", "first", "second", "script"] {
            fs::create_dir_all(at(folder)).unwrap();
        }
        for (file, mode) in [
            ("text/it", 0o644),
            ("first/it", 0o755),
            ("second/it", 0o755),
            ("script/it", 0o755),
        ] {
            let says = if file == "script/it" {
                "#!/gone\n"
            } else {
                "\x7fELF"
            };
            fs::write(at(file), says).unwrap();
            fs::set_permissions(at(file), fs::Permissions::from_mode(mode)).unwrap();
        }
        let all = ["none", "folder", "text", "first", "second"];
        let path = |folders: &[&str]| {
            let all: Vec<_> = folders
                .iter()
                .map(|one| at(one).display().to_string())
                .collect();
            all.join(":")
        };
        let found = |path: &str, program: &str| {
            by_place(path, program.as_ref(), false)
                .get_program()
                .to_owned()
        };
        assert_eq!(found(&path(&all), "it"), at("first/it"));
        assert_eq!(found(&path(&all[..3]), "it"), "it");
        assert_eq!(found(&path(&["script", "first"]), "it"), "it");
        // This is no name, so the system would not look on `PATH`.
        assert_eq!(found(&path(&["."]), "first/it"), "first/it");
    }
}
