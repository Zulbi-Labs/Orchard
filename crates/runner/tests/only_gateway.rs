// Guards room, leaves: a program reaches its gateway and nothing else
// Runs with: room, accounts
// In Orchard: no, To start a sandbox. On macOS it is empty.
//! A program that is held to the gateway of its account, and tries everything else.
#![cfg(target_os = "linux")]

mod common;
#[path = "only_gateway/first_program.rs"]
mod first_program;
#[path = "only_gateway/proxy.rs"]
mod proxy;
#[path = "only_gateway/way_out.rs"]
mod way_out;

use std::{
    env, fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    os::{
        linux::net::SocketAddrExt,
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, mpsc::Receiver},
    thread,
    time::{Duration, Instant},
};

use common::{
    alone::may_open,
    comes_first::{LATE, NOT_THE_ROOM, comes_first},
    own_program::own,
};
use orchard_runner::{
    Ended, Ending, Event, Exit, Failure, Goal, GuardCommand, Launch, LineKind, LogLine, Name,
    OnlyGateway, Reach, Reader, Result, Route, Run, RunFolder, Stream, Tools, Waiting,
};
use tempfile::TempDir;

/// Every line that the program prints.
struct Plain;

impl Reader for Plain {
    fn line(&mut self, _: Stream, line: &[u8]) -> Vec<LogLine> {
        vec![LogLine::new(LineKind::Said, String::from_utf8_lossy(line))]
    }

    fn end(&mut self, exit: Exit) -> Ending {
        match exit.code {
            Some(0) => Ending::Finished,
            _ => Ending::Failed {
                failure: Failure::Unknown,
                sure: false,
                detail: format!("{:?}", exit.code),
            },
        }
    }
}

fn command(program: &str) -> GuardCommand {
    GuardCommand {
        program: own(program),
        args: vec![],
    }
}

fn helper() -> GuardCommand {
    command(env!("CARGO_BIN_EXE_orchard-room"))
}

// These tests put the Host itself inside an extra sandbox. Always prove it can
// hand over ports in its normal surroundings before excusing a fixture.
fn check_host() {
    let private = tempfile::tempdir().unwrap();
    OnlyGateway::try_out(private.path(), &helper()).unwrap();
}

fn is_alone(test: &str) -> bool {
    if !common::alone::inside() {
        check_host();
        return common::alone::is_alone(test);
    }
    // As in hand_over, read the network of a child in another user namespace.
    // Keep it alive until the read. Only a denial of that read can excuse the test.
    let output = Command::new("/usr/bin/python3")
        .args([
            "-I",
            "-c",
            r#"
import os, subprocess
with subprocess.Popen(["/usr/bin/bwrap", "--unshare-user", "--unshare-net", "--dev-bind", "/", "/",
                       "--", "/bin/sh", "-c", "echo $$; read line"],
                      stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
    pid = int(child.stdout.readline())
    try: os.readlink(f"/proc/{pid}/ns/net")
    except PermissionError: print("denied")
    child.communicate(b"end\n", timeout=5)
    if child.returncode != 0: raise SystemExit(1)
"#,
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    if output.stdout == b"denied\n" {
        println!(
            "Not tried: {test} needs permission to read a child's network namespace (sys_ptrace) inside the test's extra sandbox."
        );
        return false;
    }
    true
}

struct Stage {
    root: PathBuf,
    _dir: TempDir,
    /// What asked for Orchard's tools.
    asked: Arc<Mutex<Vec<String>>>,
    helper: GuardCommand,
    /// Where Orchard itself listens.
    host: u16,
}

/// Where the Host would listen. Whoever gets there anyway got around the tools.
const HOST: u16 = 4567;

impl Stage {
    fn new() -> Self {
        // Long, as a real one can be. A socket's own name may have 107 letters.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("a".repeat(120));
        for name in ["work", "private"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        Self {
            root,
            _dir: dir,
            asked: Arc::default(),
            helper: helper(),
            host: HOST,
        }
    }

    fn start(&self, server: &str, program: &str) -> Result<(Run, Receiver<Event>)> {
        self.start_by(server, Route::Direct(Reach::ThisComputer), program)
    }

    fn start_by(
        &self,
        server: &str,
        route: Route,
        program: &str,
    ) -> Result<(Run, Receiver<Event>)> {
        let private = self.root.join("private");
        let only = OnlyGateway::try_out(&private, &helper())?;
        let run = RunFolder::open(&private, &Name::new("p1-1").unwrap())?;
        let task = self.root.join("task");
        fs::write(&task, "the task").unwrap();
        let launch = Launch {
            program: "/usr/bin/python3".into(),
            args: vec!["-I".into(), "-c".into(), program.into()],
            env: vec![("OWN".into(), "kept".into())],
            folder: self.root.join("work"),
            stdin: Some(task),
            talks: false,
        };
        let asked = Arc::clone(&self.asked);
        let tools = Tools {
            port: self.host,
            take: Arc::new(move |mut one| {
                let mut got = [0; 5];
                one.read_exact(&mut got).unwrap();
                asked
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&got).into());
                one.write_all(b"tools").unwrap();
            }),
        };
        let goal = Goal {
            server,
            route,
            tools,
            run: &run,
        };
        let (launch, reader) = only.around(launch, Box::new(Plain), &self.helper, goal)?;
        let guard = OnlyGateway::guard(command(env!("CARGO_BIN_EXE_orchard-guard")));
        Waiting::start(&guard, &run.guard_record())?.go(&launch, reader)
    }
}

/// The guard of this run, by force.
fn kill(run: &Run) {
    let guard = run.recorded().group.to_string();
    let killed = Command::new("/bin/kill").args(["-9", &guard]).status();
    assert!(killed.unwrap().success());
}

fn ended(events: &Receiver<Event>) -> (Vec<String>, Ended) {
    let mut lines = vec![];
    loop {
        match events
            .recv_timeout(Duration::from_secs(40))
            .expect("it did not end")
        {
            Event::Line(line) => lines.push(line.text),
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

/// Greets whoever comes, and says which port it has.
fn server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for mut one in listener.incoming().flatten() {
            let _ = one.write_all(b"hello");
        }
    });
    port
}

/// For the command line of a second program. What it reached stands in the failure, and only nobody is "closed".
const CONNECTS: &str = r"import errno, socket\ndef tells(port):\n try: one = socket.create_connection(('127.0.0.1', port), 2)\n except OSError as why: return 'closed' if why.errno in (errno.ECONNREFUSED, errno.ENETUNREACH) else f'no answer: {why}'\n if one.getsockname() == one.getpeername(): return 'closed'\n one.settimeout(2)\n try: one.sendall(b'hello'); return f'reached {one.getpeername()}, who said {one.recv(99)}'\n except OSError as why: return f'reached {one.getpeername()}, and then {why}'";

const TOOLS: &str = r#"
import errno, os, socket, subprocess, sys
NOBODY = (errno.ECONNREFUSED, errno.ENETUNREACH, errno.EHOSTUNREACH, errno.EADDRNOTAVAIL)
PROXY = ("127.0.0.1", int(os.environ["HTTPS_PROXY"].rsplit(":", 1)[1]))
def connect(to):
    """Not to the port that this run asks through, which can have any number, and not to itself, which the system
    allows on a free port. No one else can be at either."""
    one = socket.create_connection(to, 3)
    if one.getpeername() in (PROXY, one.getsockname()): return one.close()
    return one
def direct(port, host="127.0.0.1"):
    try: one = connect((host, port))
    except OSError as why: return "closed" if why.errno in NOBODY else f"no answer: {why}"
    if not one: return "closed"
    with one:
        try: one.settimeout(5); one.sendall(b"tool?"); return one.recv(5).decode()
        except OSError as why: return f"reached, and then {why}"
def sends(to):
    with socket.socket(type=socket.SOCK_DGRAM) as one:
        try: one.sendto(b"x", to); return "sent"
        except OSError: return "closed"
def opens(path):
    try: open(path).close(); return "open"
    except OSError: return "closed"
def connects(path):
    try: socket.socket(socket.AF_UNIX).connect(path); return "open"
    except OSError: return "closed"
def ask(server):
    proxy = os.environ["HTTPS_PROXY"].removeprefix("http://").split(":")
    with socket.create_connection(proxy, 5) as one:
        one.settimeout(15); one.sendall(f"CONNECT {server} HTTP/1.1\r\n\r\n".encode())
        return one.recv(12).decode()[9:12]
"#;

#[test]
fn it_reaches_its_gateway_and_its_tools_and_nothing_else() {
    let (stage, gateway) = (Stage::new(), server());
    let near = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = near.local_addr().unwrap().port();
    let hidden = format!("orchard-test-{}", std::process::id());
    let name = std::os::unix::net::SocketAddr::from_abstract_name(&hidden).unwrap();
    let _hidden = UnixListener::bind_addr(&name).unwrap();
    // At every address of this computer, also those with the newer numbers.
    let wide = TcpListener::bind("0.0.0.0:0").unwrap();
    let wide_port = wide.local_addr().unwrap().port();
    let newer = TcpListener::bind("[::1]:0").ok();
    let newer_port = newer.map_or(0, |one| {
        let port = one.local_addr().unwrap().port();
        assert!(TcpStream::connect(("::1", port)).is_ok());
        thread::spawn(move || one.incoming().count());
        port
    });
    let letters = UdpSocket::bind("0.0.0.0:0").unwrap();
    let letters_port = letters.local_addr().unwrap().port();
    let looks = UdpSocket::bind("0.0.0.0:0").unwrap();
    let own = match looks.connect("192.0.2.1:9") {
        Ok(()) => looks.local_addr().unwrap().ip().to_string(),
        Err(_) => "127.0.0.3".into(),
    };
    // From here all of them can be reached, so that a closed one below means something. The first is
    // a name that the system finds in a file.
    for (to, server) in [(("localhost", other), &near), ((&own, wide_port), &wide)] {
        let _one = TcpStream::connect(to).unwrap_or_else(|why| panic!("{to:?}: {why}"));
        server.accept().unwrap();
        server.set_nonblocking(true).unwrap();
    }
    looks.connect((&*own, letters_port)).unwrap();
    looks.send(b"y").unwrap();
    assert_eq!(letters.recv(&mut [0; 9]).unwrap(), 1);
    letters.set_nonblocking(true).unwrap();
    for (is_there, what) in [
        (newer_port > 0, "an address such as ::1"),
        (has_sockets("40, 1"), "sockets to a virtual machine"),
        (has_sockets("38, 5"), "sockets for ciphers"),
    ] {
        if !is_there {
            eprintln!("Not tried: this computer has no {what}");
        }
    }
    let door = stage.root.join("private/p1-1/door");
    let program = format!(
        r#"{TOOLS}
print("at its door", os.listdir({door:?}))
print("gateway", direct({gateway}), ask("127.0.0.1:{gateway}"))
print("tools", direct({HOST}), ask("127.0.0.1:{HOST}"))
print("other port", direct({other}), ask("127.0.0.1:{other}"))
print("by name", direct({other}, "localhost"), ask("localhost:{other}"))
print("own address", direct({wide_port}, "{own}"), ask("{own}:{wide_port}"))
print("newer address", direct({newer_port}, "::1"), ask("[::1]:{newer_port}"))
sends(("{own}", {letters_port}))
print("other server", direct(443, "192.0.2.1"), ask("elsewhere.example:443"))
try: print("name", socket.getaddrinfo("elsewhere.example", 443))
except OSError: print("name closed")
try: socket.socket(socket.AF_UNIX).connect("\0{hidden}"); print("hidden socket open")
except OSError: print("hidden socket closed")
for what, kind, way in (("virtual machine", 40, 1), ("ciphers", 38, 5)):
    try: socket.socket(kind, way); print(what, "open")
    except OSError: print(what, "closed")
"#
    );
    let (_run, events) = stage
        .start(&format!("127.0.0.1:{gateway}"), &program)
        .unwrap();
    let (lines, ended) = ended(&events);
    assert_eq!(ended.ending, Ending::Finished, "{lines:?}");
    for line in [
        "gateway hello 200",
        "tools tools 403",
        "other port closed 403",
        "by name closed 403",
        "own address closed 403",
        "newer address closed 403",
        "other server closed 403",
        "name closed",
        "hidden socket closed",
        "virtual machine closed",
        "ciphers closed",
        "at its door []",
        "Something in the room asked for a server that you did not confirm: elsewhere.example:443",
    ] {
        assert!(lines.iter().any(|one| one == line), "{line:?} in {lines:?}");
    }
    assert_eq!(*stage.asked.lock().unwrap(), ["tool?"]);
    assert!(letters.recv(&mut [0; 9]).is_err(), "a letter came out");
    // Whatever the program itself says of these.
    for (server, what) in [(near, "the other port"), (wide, "the own address")] {
        assert!(server.accept().is_err(), "somebody came to {what}");
    }
}

/// Whether a program without a sandbox gets such a socket here.
fn has_sockets(kind: &str) -> bool {
    let program = format!("import socket; socket.socket({kind})");
    let said = Command::new("python3").args(["-c", &program]).output();
    said.unwrap().status.success()
}

/// It takes whatever it can get. Another run still starts and gets as much.
#[test]
fn a_full_run_has_only_its_own_share_and_keeps_its_tools() {
    if !is_alone("a_full_run_has_only_its_own_share_and_keeps_its_tools") {
        return;
    }
    // Half of it is for all runs, and a sixteenth of that is 7 connections for one.
    may_open(240);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let gateway = listener.local_addr().unwrap().port();
    // It ends a connection once the other side does, as servers do.
    thread::spawn(move || {
        for mut one in listener.incoming().flatten() {
            let _ = one.write_all(b"hello");
            thread::spawn(move || one.read(&mut [0; 9]));
        }
    });
    let program = format!(
        r#"{TOOLS}
import time
def opened():
    one = socket.create_connection(("127.0.0.1", {gateway}), 5); one.settimeout(5)
    try: return one if one.recv(5) == b"hello" else None
    except OSError: return None
def fill(): return [one for one in [opened() for _ in range(60)] if one]
held = fill()
print("has", len(held))
print("tools", direct({HOST}))
print("full", flush=True)
while not os.path.exists("go"): time.sleep(0.01)
for one in held[:3]: one.close()
again, end = [], time.time() + 10
while len(again) < 3 and time.time() < end: again += [one for one in [opened()] if one]
print("again", len(again), "and then", opened())
"#
    );
    let runs: Vec<_> = (0..2)
        .map(|_| {
            let stage = Stage::new();
            let server = format!("127.0.0.1:{gateway}");
            let (run, events) = stage.start(&server, &program).unwrap();
            let mut said = vec![];
            while said.last().is_none_or(|line| line != "full") {
                match events.recv_timeout(Duration::from_secs(20)).unwrap() {
                    Event::Line(line) => said.push(line.text),
                    Event::Sign
                    | Event::Answered(_)
                    | Event::Conversation(_)
                    | Event::AsksFor(_)
                    | Event::Heard(_)
                    | Event::Steered(_)
                    | Event::Shortened => {}
                    Event::Ended(ended) => panic!("{said:?} {ended:?}"),
                }
            }
            (stage, run, events, said)
        })
        .collect();
    for (stage, _run, events, mut said) in runs {
        fs::write(stage.root.join("work/go"), "").unwrap();
        said.extend(ended(&events).0);
        for line in ["has 7", "tools tools", "again 3 and then None"] {
            assert!(said.iter().any(|one| one == line), "{line:?} in {said:?}");
        }
        let told = said.iter().filter(|line| {
            line.contains("This run already had 7 connections at once, the most that one run may")
        });
        assert_eq!(told.count(), 1, "{said:?}");
    }
}

/// These look up a name for whoever asks, and are files.
#[test]
fn it_cannot_ask_the_services_that_look_up_names() {
    let own = Path::new("/run/nscd/socket");
    let _ = fs::remove_file(own);
    let _listens = UnixListener::bind(own);
    let all = [
        "/run/systemd/resolve/io.systemd.Resolve",
        "/run/nscd/socket",
    ];
    let open = |path: &&str| UnixStream::connect(path).is_ok();
    let there: Vec<_> = all.into_iter().filter(open).collect();
    if there.is_empty() {
        eprintln!("Not tried: this computer has no such service, and /run/nscd is not ours");
    }
    let (stage, gateway) = (Stage::new(), server());
    let program = format!("{TOOLS}\nfor one in {there:?}: print(one, connects(one))");
    let (_run, events) = (stage.start(&format!("127.0.0.1:{gateway}"), &program)).unwrap();
    let (lines, _) = ended(&events);
    for one in there {
        assert!(lines.contains(&format!("{one} closed")), "{lines:?}");
    }
}

/// Every program of the owner can find the door of a run.
#[test]
fn nobody_who_comes_first_gets_the_way_out() {
    let (mut stage, gateway) = (Stage::new(), server());
    let room = helper().program;
    stage.helper = GuardCommand {
        program: "/bin/sh".into(),
        args: ["-c", LATE, room.to_str().unwrap()].map(Into::into).into(),
    };
    let server = format!("127.0.0.1:{gateway}");
    let (_run, events) = stage.start(&server, "print('it started')").unwrap();
    let door = stage.root.join("private/p1-1/door");
    assert_eq!(comes_first(&door, gateway, &[gateway, HOST]), "got nothing");
    let (lines, end) = ended(&events);
    assert!(lines.contains(&NOT_THE_ROOM.into()), "{lines:?}");
    assert!(!lines.contains(&"it started".into()));
    assert!(matches!(end.ending, Ending::Failed { .. }));
}

/// Such as a program in there that never answers.
#[test]
fn a_try_that_hangs_ends_and_leaves_nothing() {
    let stage = Stage::new();
    let nap = format!("{}", 600_000 + std::process::id());
    let hangs = format!(r#"exec "$0" "$1" /usr/bin/sleep {nap}"#);
    let room = helper().program;
    let helper = GuardCommand {
        program: "/bin/sh".into(),
        args: ["-c", &hangs, room.to_str().unwrap()]
            .map(Into::into)
            .into(),
    };
    let private = stage.root.join("private");
    let naps = || {
        fs::read_dir("/proc").unwrap().flatten().any(|one| {
            let line = fs::read(one.path().join("cmdline")).unwrap_or_default();
            line.starts_with(b"/usr/bin/sleep") && String::from_utf8_lossy(&line).contains(&nap)
        })
    };
    let tried = thread::spawn(move || OnlyGateway::try_out(&private, &helper).map(drop));
    let end = Instant::now() + Duration::from_secs(20);
    while !naps() {
        assert!(
            Instant::now() < end && !tried.is_finished(),
            "it never hung"
        );
        thread::sleep(Duration::from_millis(20));
    }
    let why = tried.join().unwrap().unwrap_err().to_string();
    assert!(
        why.ends_with("Bubblewrap did not finish within 10 seconds"),
        "{why}"
    );
    while naps() {
        assert!(Instant::now() < end, "it goes on");
        thread::sleep(Duration::from_millis(20));
    }
    let left = fs::read_dir(stage.root.join("private")).unwrap().flatten();
    let doors = left.filter(|one| one.file_name().to_string_lossy().starts_with("door-"));
    assert_eq!(doors.count(), 0);
}

/// What a tool needs of this computer is as without it. The network is all that is another one.
#[test]
fn it_keeps_its_files_its_input_its_variables_and_a_sandbox_of_its_own() {
    let (stage, gateway) = (Stage::new(), server());
    let home = env::home_dir().unwrap();
    let session = rustix::process::getsid(None).unwrap().as_raw_nonzero();
    let test = std::process::id();
    let program = format!(
        r#"{TOOLS}
print("input", sys.stdin.read())
print("own", os.environ["OWN"], [name for name in os.environ if name.startswith("ORCHARD")])
print("home", os.path.isdir({home:?}), os.getuid(), os.getcwd())
print("session", os.getsid(0) != {session}, opens("/dev/tty"))
print("others' variables", opens("/proc/{test}/environ"))
open("made", "w").write("here")
bwrap = "bwrap --unshare-user --unshare-pid --unshare-net --ro-bind / / --dev /dev".split()
inner = "{CONNECTS}\nfor port in ({gateway},): print(tells(port))"
said = subprocess.run(bwrap + ["/usr/bin/python3", "-c", inner], capture_output=True, text=True)
print("its command", said.stdout.strip(), said.stderr.strip())
"#
    );
    let (_run, events) = stage
        .start(&format!("127.0.0.1:{gateway}"), &program)
        .unwrap();
    let (lines, _) = ended(&events);
    let folder = stage.root.join("work");
    for line in [
        "input the task".into(),
        "own kept []".into(),
        format!(
            "home True {} {}",
            rustix::process::getuid().as_raw(),
            folder.display()
        ),
        "session True closed".into(),
        "others' variables closed".into(),
        "its command closed".into(),
    ] {
        assert!(lines.contains(&line), "{line:?} in {lines:?}");
    }
    assert_eq!(fs::read_to_string(folder.join("made")).unwrap(), "here");
}

/// It sees the process list of the computer, so nothing of it can be counted apart. The limit is the
/// one that every run without a room has, and not the owner's own.
#[test]
fn it_may_start_as_much_as_a_run_without_this_network() {
    const PROGRAM: &str = "import resource; print(resource.getrlimit(resource.RLIMIT_NPROC)[1])";
    let most = |events: &Receiver<Event>| -> u64 {
        let (lines, _) = ended(events);
        lines[0].parse().unwrap()
    };
    let stage = Stage::new();
    let plain = RunFolder::open(&stage.root.join("private"), &Name::new("p1-2").unwrap()).unwrap();
    let launch = Launch {
        program: "/usr/bin/python3".into(),
        args: vec!["-I".into(), "-c".into(), PROGRAM.into()],
        env: vec![],
        folder: stage.root.join("work"),
        stdin: None,
        talks: false,
    };
    let guard = command(env!("CARGO_BIN_EXE_orchard-guard"));
    let guard = Waiting::start(&guard, &plain.guard_record()).unwrap();
    let (_plain, events) = guard.go(&launch, Box::new(Plain)).unwrap();
    let expected = most(&events);
    let own = rustix::process::getrlimit(rustix::process::Resource::Nproc).maximum;
    if own.is_some_and(|own| own < expected + 1200) {
        eprintln!("Not tried: the limit of this account is not much higher than that of a run");
    }

    let (_run, events) = stage
        .start(&format!("127.0.0.1:{}", server()), PROGRAM)
        .unwrap();
    let held = most(&events);
    // Others of this account start and end in between.
    assert!(held.abs_diff(expected) < 1000, "{held} and {expected}");
}

#[test]
fn a_stop_gives_the_program_its_time_and_leaves_nothing() {
    let (stage, gateway) = (Stage::new(), server());
    let program = r#"
import signal, subprocess, sys, time
def end(*_): time.sleep(0.5); print("said goodbye", flush=True); sys.exit(0)
signal.signal(signal.SIGTERM, end)
subprocess.Popen(["/usr/bin/setsid", "-f", "/usr/bin/sleep", "60"])
print("works", flush=True)
time.sleep(60)
"#;
    let (run, events) = stage
        .start(&format!("127.0.0.1:{gateway}"), program)
        .unwrap();
    let began = Instant::now();
    while !matches!(events.recv_timeout(Duration::from_secs(20)).unwrap(), Event::Line(line) if line.text == "works")
    {
        assert!(began.elapsed() < Duration::from_secs(20));
    }
    let stopped = run.stop(Duration::from_secs(5));
    assert!(stopped.confirmed && stopped.left.is_empty(), "{stopped:?}");
    let (lines, ended) = ended(&events);
    assert_eq!(ended.ending, Ending::Stopped);
    assert!(
        lines.contains(&"said goodbye".into()),
        "{lines:?} {ended:?}"
    );
}

#[test]
fn an_address_that_is_orchard_itself_or_needs_more_rights_starts_nothing() {
    let stage = Stage::new();
    for (server, why) in [
        (format!("localhost:{HOST}"), "is Orchard itself"),
        ("localhost:80".into(), "below 1024"),
    ] {
        let error = stage.start(&server, "print(1)").err().unwrap().to_string();
        assert!(error.contains(why), "{error}");
    }
}
