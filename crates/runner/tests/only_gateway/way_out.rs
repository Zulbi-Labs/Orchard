// Guards room, leaves: a held program gets to its gateway only, and holds up nobody else
//! The way out of a program that is held to its gateway: tried from inside, with servers of this test
//! as all that is outside.

use std::{
    io,
    net::{SocketAddr, ToSocketAddrs},
    os::fd::AsRawFd,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{TryRecvError, channel},
    },
};

use serde_json::{Value, json};

use super::*;

fn is_alone_in_a_network(test: &str, own: &str, hosts: &Path) -> bool {
    if !own.is_empty() && !common::alone::inside() {
        check_host();
    }
    common::alone::is_alone_in_a_network(test, own, hosts)
}

const SECOND: Duration = Duration::from_secs(1);

/// What every program here starts with. `ask` is what a program does that knows proxies.
const ASKS: &str = r#"
import errno, json, os, socket, subprocess, sys, time
NOBODY = (errno.ECONNREFUSED, errno.ENETUNREACH, errno.EHOSTUNREACH, errno.EADDRNOTAVAIL)
PROXY = ("127.0.0.1", int(os.environ["HTTPS_PROXY"].rsplit(":", 1)[1]))
def open_to(line, first=b""):
    one = socket.create_connection(PROXY, 10)
    one.settimeout(15)
    one.sendall(line.encode() + b"\r\n\r\n" + first)
    head = b""
    while not head.endswith(b"\r\n\r\n"):
        try: more = one.recv(1)
        except ConnectionResetError: more = b""
        if not more: break
        head += more
    return one, head.split(b"\r\n")[0].decode()[9:12]
def ask(server): return open_to("CONNECT " + server + " HTTP/1.1")[1]
def says(server):
    one, code = open_to("CONNECT " + server + " HTTP/1.1", b"hello")
    one.shutdown(socket.SHUT_WR)
    return code + " " + b"".join(iter(lambda: one.recv(99), b"")).decode()
def connect(to):
    """Not to the port that this run asks through, which can have any number, and not to itself, which the system
    allows on a free port. No one else can be at either."""
    one = socket.create_connection(to, 3)
    if one.getpeername() in (PROXY, one.getsockname()): return one.close()
    return one
def direct(to):
    try: one = connect(to)
    except OSError as why: return "closed" if why.errno in NOBODY else f"no answer: {why}"
    if not one: return "closed"
    with one:
        try:
            one.sendall(b"hello"); one.shutdown(socket.SHUT_WR)
            return b"".join(iter(lambda: one.recv(99), b"")).decode()
        except OSError as why: return f"reached, and then {why}"
"#;

/// Says its name and what it got. It counts who came.
struct Server {
    port: u16,
    came: Arc<AtomicUsize>,
}

impl Server {
    fn new(name: &'static str) -> Self {
        Self::at(TcpListener::bind("127.0.0.1:0").unwrap(), name)
    }

    fn at(listener: TcpListener, name: &'static str) -> Self {
        let port = listener.local_addr().unwrap().port();
        let came = Arc::new(AtomicUsize::new(0));
        let counts = Arc::clone(&came);
        thread::spawn(move || {
            for one in listener.incoming().flatten() {
                counts.fetch_add(1, Ordering::SeqCst);
                thread::spawn(move || greet(one, name));
            }
        });
        Self { port, came }
    }

    fn came(&self) -> usize {
        self.came.load(Ordering::SeqCst)
    }

    /// Spelled so that a program gets there only by asking, and by no port of its own.
    fn name(&self) -> String {
        format!("127.1:{}", self.port)
    }
}

/// Whoever says `never` keeps the connection, and nothing more is read from it.
fn greet(mut one: TcpStream, name: &str) {
    let mut got = [0; 5];
    if one.read_exact(&mut got).is_err() {
        return;
    }
    if got == *b"never" {
        thread::sleep(120 * SECOND);
    }
    let got = String::from_utf8_lossy(&got).into_owned();
    let _ = one.write_all(format!("{name} got {got}").as_bytes());
}

const HERE: Reach = Reach::ThisComputer;

fn tries(
    stage: &Stage,
    server: &str,
    reach: Reach,
    program: &str,
) -> Result<(Run, Receiver<Event>)> {
    stage.start_by(server, Route::Direct(reach), &format!("{ASKS}\n{program}"))
}

fn play(stage: &Stage, server: &str, reach: Reach, program: &str) -> (Run, Receiver<Event>) {
    tries(stage, server, reach, program).unwrap()
}

/// The first line of the program, and all of Orchard's.
fn told(events: &Receiver<Event>) -> (Value, Vec<String>) {
    let (mut lines, end) = ended(events);
    assert_eq!(end.ending, Ending::Finished, "{lines:?}");
    assert!(end.stopped.confirmed);
    let own = lines.iter().position(|line| line.starts_with(['{', '[']));
    let own = own.unwrap_or_else(|| panic!("{lines:?}"));
    (serde_json::from_str(&lines.remove(own)).unwrap(), lines)
}

/// What a program of its own hears from this server.
fn hears(server: &str, reach: Reach, program: &str) -> Value {
    let stage = Stage::new();
    let (_run, events) = play(&stage, server, reach, program);
    told(&events).0
}

/// A file that a program made in its folder.
fn made(stage: &Stage, name: &str) -> PathBuf {
    stage.root.join("work").join(name)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + 15 * SECOND;
    while !done() {
        assert!(Instant::now() < end, "waited too long: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// How many threads or open files this process has.
fn count(what: &str) -> usize {
    fs::read_dir(format!("/proc/self/{what}")).unwrap().count()
}

/// They hold a file open for as long as this process lives.
fn take_the_programs() {
    let _ = (command(env!("CARGO_BIN_EXE_orchard-guard")), helper());
}

#[test]
fn only_the_plain_name_that_was_confirmed_leads_to_the_server() {
    let named = Server::new("named");
    let port = named.port;
    let program = format!(
        r#"
second = "{CONNECTS}\nfor port in (OWN, {port}): print(tells(port))"
second = subprocess.run("bwrap --unshare-all --ro-bind / / --proc /proc --dev /dev /usr/bin/python3 -I -c".split()
    + [second.replace("OWN", str(PROXY[1]))], capture_output=True, text=True)
print(json.dumps({{
    "named": [says("localhost:{port}"), direct(("127.0.0.1", {port})), direct(("localhost", {port}))],
    "not confirmed": [ask(one) for one in ("127.0.0.1:{port}", "127.1:{port}", "LOCALHOST:{port}",
        "localhost.:{port}", "localhost:0{port}", "[::1]:{port}", "169.254.169.254:80",
        "secret-text.evil.example:443", "localhost")],
    "something else": [open_to("GET http://localhost:{port}/ HTTP/1.1")[1], open_to("POST localhost:{port} HTTP/1.1")[1],
        open_to("CONNECT localhost:{port} x HTTP/1.1")[1], open_to("CONNECT  HTTP/1.1")[1], open_to("x" * 9000)[1]],
    "a second room": second.stdout.splitlines(),
}}), flush=True)
"#
    );
    let stage = Stage::new();
    let (_run, events) = play(&stage, &format!("localhost:{port}"), HERE, &program);
    let (said, lines) = told(&events);
    let answer = "named got hello";
    assert_eq!(
        said["named"],
        json!([format!("200 {answer}"), answer, answer])
    );
    assert_eq!(said["not confirmed"], json!(vec!["403"; 9]), "{said}");
    let odd = json!(["405", "405", "405", "405", ""]);
    assert_eq!(said["something else"], odd);
    assert_eq!(said["a second room"], json!(["closed", "closed"]), "{said}");
    assert_eq!(named.came(), 3);

    let has = |part: &str| lines.iter().filter(|line| line.contains(part)).count();
    assert_eq!(has("5 bytes sent, 15 received"), 3, "{lines:?}");
    assert_eq!(has("did not confirm: secret-text.evil.example:443"), 1);
    assert_eq!(has("without encryption"), 1);
    assert_eq!(has("was longer than 8 KB"), 1);
    // `localhost` has no port.
    assert_eq!(has("and a port: 1. Orchard refused"), 1);
}

#[test]
fn a_gateway_that_leads_elsewhere_by_now_is_not_connected() {
    let moved = Server::new("moved");
    for (server, reach, was) in [
        ("127.0.0.2", Reach::Outside, "a server on the internet"),
        ("127.3", Reach::OwnNetwork, "a server in your own network"),
    ] {
        let (stage, server) = (Stage::new(), format!("{server}:{}", moved.port));
        let asks = format!("print(json.dumps([ask('{server}')]))");
        let (_run, events) = play(&stage, &server, reach, &asks);
        let (said, lines) = told(&events);
        assert_eq!(said, json!(["403"]));
        let line = format!(
            "You confirmed {server} as {was}. It leads elsewhere now, so Orchard did not connect."
        );
        assert!(lines.contains(&line), "{lines:?}");
    }
    assert_eq!(moved.came(), 0);
}

/// Whoever closes only their own side still waits for the answer, however long the server takes.
///
/// The end of the question has to be there while Orchard still holds a part of it that the server does not take. How
/// much that needs differs with each connection, and on a busy computer Orchard can also stop for a while before the way
/// is full. So each server reads nothing until its sender says so, and that waits until the program's own list of
/// connections has shown the case for the whole pause. If it ends before that, the sender tries once more.
///
/// Those get their answer as soon as all is read. So one more hands over a short question at once, and its server lets
/// the pause go by before it answers.
#[test]
fn a_server_that_pauses_gets_all_of_a_question_that_has_ended() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let name = format!("localhost:{}", listener.local_addr().unwrap().port());
    let stage = Stage::new();
    let home = stage.root.join("work");
    thread::spawn(move || {
        for mut one in listener.incoming().flatten() {
            let home = home.clone();
            thread::spawn(move || {
                let mut number = [0; 8];
                one.read_exact(&mut number).unwrap();
                let answers_late = number == *b"00000000";
                let may_read = home.join(str::from_utf8(&number).unwrap());
                while !answers_late && !may_read.exists() && home.exists() {
                    thread::sleep(Duration::from_millis(50));
                }
                let got = io::copy(&mut one, &mut io::sink()).unwrap_or(0);
                if answers_late {
                    thread::sleep(Duration::from_secs(15));
                }
                let _ = one.write_all(format!("{}", 8 + got).as_bytes());
            });
        }
    });
    let program = format!(
        r#"
import array, fcntl, itertools, threading
PAUSE, gives_up, numbers = 15, time.monotonic() + 150, itertools.count(1)
MOST = 16 << 20 # Far above what fits. Only an Orchard that throws the rest away or keeps all of it takes so much.
fresh, last_look = threading.Condition(), (0, {{}})
def on_the_way(one):
    left = array.array("i", [0]); fcntl.ioctl(one, 0x5411, left); return left[0]
def looks():
    "What Orchard did not read yet of each, and whether its end is there too. The system needs some milliseconds for it."
    global last_look
    here = f":{{PROXY[1]:04X}}"
    while True:
        began, all_held = time.monotonic(), {{}}
        for line in open("/proc/net/tcp"):
            _, to, by, state, queues, *_ = line.split()
            if to.endswith(here): all_held[by[-4:]] = int(queues.split(":")[1], 16), state == "08"
        with fresh: last_look = began, all_held; fresh.notify_all()
        time.sleep(.02)
def held(one):
    "From a look that began after this was asked."
    asked = time.monotonic()
    with fresh:
        if not fresh.wait_for(lambda: last_look[0] >= asked, 30): raise OSError("nobody looks any more")
        return last_look[1].get(f"{{one.getsockname()[1]:04X}}", (0, False))
def rests(one, is_done):
    "False once it is done, and true if nothing changes for a second before that. That is only a guess."
    before = None
    while not is_done():
        now = on_the_way(one), held(one)
        if now != before: before, since, nap = now, time.monotonic(), .002
        elif time.monotonic() > since + 1: return True
        time.sleep(nap); nap = .02
    return False
def fills(one, number, more):
    one.sendall(number.encode()); sent = len(number)
    while sent < MOST and (not rests(one, lambda: held(one)[0] == 0) or sent == len(number)):
        one.sendall(bytes(65536)); sent += 65536
    fits = 0
    while not rests(one, lambda: on_the_way(one) == 0) and fits < more:
        one.sendall(bytes(16384)); sent += 16384; fits += 1
    one.shutdown(socket.SHUT_WR)
    return sent, fits
def stands(one):
    "Whether it is the case for the whole pause. The end counts as one byte."
    if rests(one, lambda: on_the_way(one) == 0 and held(one)[1]): return False
    end = time.monotonic() + PAUSE
    while time.monotonic() < end:
        if held(one)[0] < 2: return False
        time.sleep(.1)
    return held(one)[0] >= 2
back = []
def tries(more):
    is_case = False
    while not is_case and time.monotonic() < gives_up:
        number, sent = f"{{next(numbers):08}}", 0
        try:
            one = open_to("CONNECT {name} HTTP/1.1")[0]
            sent, fits = fills(one, number, more)
            is_case = stands(one)
            open(number, "w").close()
            one.settimeout(40); got = int(one.recv(99) or 0); one.close()
            more = max(fits - 1, 0)
        except (OSError, ValueError) as why: got = str(why)[:80]
        back.append([sent, got, is_case])
        if sent != got: return
late = []
def waits():
    question, began = b"00000000" + bytes(1000), time.monotonic()
    try:
        one = open_to("CONNECT {name} HTTP/1.1")[0]
        one.sendall(question); began = time.monotonic(); one.shutdown(socket.SHUT_WR)
        one.settimeout(40); got = int(one.recv(99) or 0); one.close()
    except (OSError, ValueError) as why: got = str(why)[:80]
    late.extend([len(question), got, time.monotonic() - began >= PAUSE])
threading.Thread(target=looks, daemon=True).start()
all_of_them = [threading.Thread(target=tries, args=(step,)) for step in range(1, 41)] + [threading.Thread(target=waits)]
for one in all_of_them: one.start()
for one in all_of_them:
    while one.is_alive(): print("Not over yet", flush=True); one.join(5)
wrong = [one for one in back if one[0] != one[1]]
# Orchard splits a longer line than 4,000 characters.
print(json.dumps({{"cases": sum(one[2] for one in back), "tries": len(back), "wrong": len(wrong), "late": late, "such as": wrong[:20]}}), flush=True)
"#
    );
    let (_run, events) = play(&stage, &name, HERE, &program);
    let said = told(&events).0;
    assert_eq!(said["wrong"], 0, "sent, and what the server got: {said}");
    assert_eq!(said["cases"], 40, "not all of them got there: {said}");
    let late = json!([1008, 1008, true]);
    assert_eq!(said["late"], late, "sent, got, and waited for: {said}");
}

/// The address that this computer has in its own network, if it is in one.
fn own_address() -> Option<String> {
    let asks = UdpSocket::bind("0.0.0.0:0").ok()?;
    // This sends nothing.
    asks.connect("192.0.2.1:9").ok()?;
    Some(asks.local_addr().ok()?.ip().to_string())
}

#[test]
fn orchard_itself_is_never_the_gateway() {
    let host = Server::at(TcpListener::bind("0.0.0.0:0").unwrap(), "the Host");
    let port = host.port;
    let own = own_address().unwrap_or_else(|| "127.0.0.3".into());
    for name in ["localhost", "127.0.0.1", "127.1", &own] {
        let mut stage = Stage::new();
        stage.host = port;
        let server = format!("{name}:{port}");
        let why = tries(&stage, &server, HERE, "print(1)").err().unwrap();
        assert!(why.to_string().contains("is Orchard itself"), "{why}");
        // Confirmed as something else, it leads nowhere.
        let program = format!(
            "print(json.dumps([ask('{server}'), ask('127.0.0.1:{port}'), \
             ask('orchard.localhost:{port}'), direct(('127.0.0.1', {port}))]))"
        );
        let (_run, events) = play(&stage, &server, Reach::OwnNetwork, &program);
        // Its own tools are all that a program finds at this number.
        let expected = json!(["403", "403", "403", "tools"]);
        assert_eq!(told(&events).0, expected, "{name}");
    }
    assert_eq!(host.came(), 0);
}

/// One that reads nothing, and more connections than a run can have, hold up only themselves.
#[test]
fn a_program_that_floods_the_way_out_holds_up_only_itself() {
    if !is_alone("way_out::a_program_that_floods_the_way_out_holds_up_only_itself") {
        return;
    }
    // Enough for the most that a run may ever have.
    may_open(4096);
    let (server, quiet) = (Server::new("a server"), Server::new("quiet"));
    let flood = Stage::new();
    let program = format!(
        r#"
server = "{}"
stuck, code = open_to("CONNECT " + server + " HTTP/1.1", b"never")
stuck.settimeout(1)
sent = 0
try:
    while True: sent += stuck.send(b"x" * 65536)
except OSError: pass
beside = says(server)
# Some never finish their question, the others never say anything after it.
held = []
for n in range(150):
    try:
        one = socket.create_connection(PROXY, 5); held.append(one)
        one.sendall(f"CONNECT {{server}} HTTP/1.1\r\n".encode() + (b"\r\n" if n % 2 else b""))
    except OSError: pass
def is_closed(one):
    one.setblocking(False)
    try: return one.recv(1, socket.MSG_PEEK) == b""
    except BlockingIOError: return False
    except OSError: return True
end = time.time() + 5
while (closed := sum(map(is_closed, held))) < 51 and time.time() < end: time.sleep(0.05)
open("full", "w").close()
while not os.path.exists("go"): time.sleep(0.01)
tools = direct(("127.0.0.1", {HOST}))
for one in held + [stuck]: one.close()
end = time.time() + 10
while (again := says(server)[:3]) != "200" and time.time() < end: time.sleep(0.05)
print(json.dumps({{"stuck": code, "sent": sent > 100000, "beside": beside, "closed": closed, "tools": tools, "again": again}}), flush=True)
"#,
        server.name()
    );
    let (_run, events) = play(&flood, &server.name(), HERE, &program);
    until("it is full", || made(&flood, "full").exists());
    // Another run, meanwhile.
    let began = Instant::now();
    let asks = format!("print(json.dumps([says('{}')]))", quiet.name());
    let heard = hears(&quiet.name(), HERE, &asks);
    assert_eq!(heard, json!(["200 quiet got hello"]));
    assert!(began.elapsed() < 5 * SECOND, "{:?}", began.elapsed());
    fs::write(made(&flood, "go"), "").unwrap();
    let (said, lines) = told(&events);
    let closed = said["closed"].as_u64().unwrap();
    // The stuck one has a place too.
    assert!((51..=52).contains(&closed), "{said}");
    assert_eq!(said["stuck"], "200");
    assert_eq!(said["sent"], true);
    assert_eq!(said["beside"], "200 a server got hello");
    assert_eq!(said["tools"], "tools");
    assert_eq!(said["again"], "200");
    let full = lines
        .iter()
        .filter(|line| line.contains("already had 100 connections"));
    assert_eq!(full.count(), 1, "{lines:?}");
}

/// The system of a program that left in order forgets the connection after a while, and tells nobody.
/// Then its place is free, and a slow server still gets all of the upload.
#[test]
fn the_place_of_a_program_that_left_is_free_again_and_its_upload_goes_on() {
    // Linux remembers how earlier connections to an address went, and by that gave this one a buffer
    // that takes all of the upload at once. A new network remembers nothing.
    let dir = tempfile::tempdir().unwrap();
    let hosts = dir.path().join("hosts");
    fs::write(&hosts, "127.0.0.1 localhost\n").unwrap();
    let test = "way_out::the_place_of_a_program_that_left_is_free_again_and_its_upload_goes_on";
    if !is_alone_in_a_network(test, "", &hosts) {
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let stage = Stage::new();
    let name = format!("127.1:{}", listener.local_addr().unwrap().port());
    let sizes = [3_200_000, 5, 2_000_000];
    // It forgets after one second here, instead of 60.
    let program = format!(
        "for size in {sizes:?}:\n    one, _ = open_to('CONNECT {name} HTTP/1.1')\n    \
         one.setsockopt(socket.IPPROTO_TCP, socket.TCP_LINGER2, 1)\n    \
         one.sendall(b'7' * size)\n    one.close()\ntime.sleep(90)"
    );
    let (both_free, waits) = channel();
    let servers = thread::spawn(move || {
        let mut one = listener.accept().unwrap().0;
        // These neither read nor answer, and stay open until the end.
        let _silent = [listener.accept().unwrap(), listener.accept().unwrap()];
        let mut all = 0;
        while waits.try_recv() == Err(TryRecvError::Empty) {
            all += one.read(&mut [0; 1_000]).unwrap() as u64;
            thread::sleep(Duration::from_millis(100));
        }
        all + io::copy(&mut one, &mut io::sink()).unwrap()
    });
    let (_run, events) = play(&stage, &name, HERE, &program);
    let mut free = vec![];
    while free.len() < sizes.len() {
        match events
            .recv_timeout(40 * SECOND)
            .expect("a place stays taken")
        {
            Event::Line(line) if line.text.starts_with("Connected to") => free.push(line.text),
            Event::Ended(_) => panic!("{free:?}"),
            _ => {}
        }
        if free.len() == 2 {
            let _ = both_free.send(());
        }
    }
    let sent =
        |place: usize, size| free[place].ends_with(&format!(" {size} bytes sent, 0 received"));
    assert!(sent(0, 5) || sent(1, 5), "{free:?}");
    assert!(sent(0, sizes[2]) || sent(1, sizes[2]), "{free:?}");
    assert!(sent(2, sizes[0]), "{free:?}");
    assert_eq!(servers.join().unwrap(), sizes[0]);
}

/// Also if a little more of it comes again and again.
#[test]
fn a_question_that_never_ends_is_cut_off() {
    let program = r#"
silent, slow = [socket.create_connection(PROXY, 5) for _ in range(2)]
began = time.time()
slow.sendall(b"CONNECT ")
def ended(one):
    one.settimeout(0.5)
    try: return one.recv(1) == b""
    except TimeoutError: return False
    except OSError: return True
while time.time() - began < 9:
    slow.sendall(b"a")
    if ended(slow): break
early = time.time() - began
while time.time() - began < 14 and not (ended(silent) and ended(slow)): pass
print(json.dumps([early >= 9, ended(silent), ended(slow)]), flush=True)
"#;
    let stage = Stage::new();
    let (_run, events) = play(&stage, "127.1:4430", HERE, program);
    let (said, lines) = told(&events);
    assert_eq!(said, json!([true, true, true]));
    let cut = |line: &&String| line.contains("was not complete after 10 seconds");
    // Two were cut off, and that is said once.
    assert_eq!(lines.iter().filter(cut).count(), 1, "{lines:?}");
}

#[test]
fn nobody_can_fill_the_log_with_names_or_connections() {
    let server = Server::new("a server");
    let (stage, name) = (Stage::new(), server.name());
    let program = format!(
        "for n in range(60): ask(f'{{n}}.evil.example:443')\n\
         for bad in ('name:secret@a.example:443', 'a.\\x1b[31mb:443', 'https://a.example'): ask(bad)\n\
         for n in range(230): says('{name}')\n\
         print('[]', flush=True)"
    );
    let (_run, events) = play(&stage, &name, HERE, &program);
    let (_, lines) = told(&events);
    let count = |part: &str| lines.iter().filter(|line| line.contains(part)).count();
    assert_eq!(count("did not confirm: "), 20);
    assert_eq!(count(" 0.evil.example:443"), 1);
    assert_eq!(count("secret") + count("a.example") + count("[31"), 0);
    assert_eq!(count("and a port: 3. Orchard refused"), 1, "{lines:?}");
    assert_eq!(count("Orchard names no more"), 1);
    assert_eq!(count("Connected to"), 200);
    let sum = format!("In all 230 connections to {name}, 1150 bytes sent, 4140 received");
    assert_eq!(count(&sum), 1, "{:?}", lines.last());
}

/// A device at home or at work can have an address of the internet too.
#[test]
fn what_is_on_the_same_cable_is_no_server_on_the_internet() {
    let dir = tempfile::tempdir().unwrap();
    let hosts = dir.path().join("hosts");
    let names = "127.0.0.1 localhost\n8.9.9.2 four.example\n8.9.9.1 own.example\n\
                 2a00:1:2:3::2 six.example\n2a00:1:2:3::1 own-six.example\n";
    fs::write(&hosts, names).unwrap();
    let test = "way_out::what_is_on_the_same_cable_is_no_server_on_the_internet";
    if !is_alone_in_a_network(test, "8.9.9.1/24 2a00:1:2:3::1/64", &hosts) {
        return;
    }
    // The loopback has the whole network, so this test can also be the other device.
    let near = Server::at(TcpListener::bind("8.9.9.2:0").unwrap(), "near");
    let names = ["four", "six", "own", "own-six"];
    let all = names.map(|name| format!("{name}.example:{}", near.port));
    let asked = |reach| {
        let hears = |name| hears(name, reach, &format!("print(json.dumps([ask('{name}')]))"));
        let all: Vec<_> = all.iter().map(|name| hears(name)[0].clone()).collect();
        json!(all)
    };
    assert_eq!(asked(Reach::Outside), json!(vec!["403"; 4]));
    assert_eq!(near.came(), 0);
    // 502 says that it may go there, and that nobody listens.
    assert_eq!(
        asked(Reach::OwnNetwork),
        json!(["200", "502", "403", "403"])
    );
    assert_eq!(
        asked(Reach::ThisComputer),
        json!(["403", "403", "502", "502"])
    );
    assert_eq!(near.came(), 1);
}

/// It listens, but its line is full, so the system answers nobody who comes now.
fn silent(address: &str) -> (std::os::fd::OwnedFd, Vec<TcpStream>) {
    use rustix::net::{AddressFamily, SocketType, bind, listen, socket, sockopt};
    let to: SocketAddr = address.parse().unwrap();
    let one = socket(AddressFamily::INET, SocketType::STREAM, None).unwrap();
    sockopt::set_socket_reuseaddr(&one, true).unwrap();
    bind(&one, &to).unwrap();
    listen(&one, 0).unwrap();
    let wait = Duration::from_millis(300);
    let came: Vec<_> = (0..5)
        .map_while(|_| TcpStream::connect_timeout(&to, wait).ok())
        .collect();
    assert!(came.len() < 5, "it is not silent");
    (one, came)
}

#[test]
fn a_silent_address_leaves_time_for_the_next_one_and_the_end_gives_it_up() {
    let dir = tempfile::tempdir().unwrap();
    let hosts = dir.path().join("hosts");
    let names = "8.9.9.4 many.example\n8.9.9.3 many.example\n8.9.9.2 many.example\n\
                 8.9.9.3 silent.example\n";
    fs::write(&hosts, names).unwrap();
    let test = "way_out::a_silent_address_leaves_time_for_the_next_one_and_the_end_gives_it_up";
    if !is_alone_in_a_network(test, "8.9.9.1/24", &hosts) {
        return;
    }
    let addresses = ("many.example", 0).to_socket_addrs().unwrap();
    let addresses: Vec<_> = addresses.map(|one| one.ip().to_string()).collect();
    assert_eq!(addresses.len(), 3);
    let speaks = Server::at(TcpListener::bind((&*addresses[2], 0)).unwrap(), "the third");
    let port = speaks.port;
    let _silent = [0, 1].map(|n| silent(&format!("{}:{port}", addresses[n])));
    take_the_programs();
    let before = (count("task"), count("fd"));
    let many = format!("many.example:{port}");
    let began = Instant::now();
    // Two thirds of the 20 seconds are for the silent ones.
    let asks = format!("print(json.dumps([says('{many}')]))");
    let heard = hears(&many, Reach::OwnNetwork, &asks);
    assert_eq!(heard, json!(["200 the third got hello"]));
    assert!(began.elapsed() < 25 * SECOND, "{:?}", began.elapsed());

    let (stage, never) = (Stage::new(), format!("silent.example:{port}"));
    let program = format!(
        "one = socket.create_connection(PROXY)\n\
         one.sendall(b'CONNECT {never} HTTP/1.1\\r\\n\\r\\n')\n\
         open('lives', 'w').close()\ntime.sleep(60)"
    );
    let (run, events) = play(&stage, &never, Reach::OwnNetwork, &program);
    until("it asked", || made(&stage, "lives").exists());
    // Now it waits for one that never answers.
    thread::sleep(Duration::from_millis(300));
    let began = Instant::now();
    assert!(run.stop(Duration::from_millis(100)).confirmed);
    ended(&events);
    drop((run, events));
    until("the Host is as before", || {
        (count("task"), count("fd")) == before
    });
    assert!(began.elapsed() < 3 * SECOND, "{:?}", began.elapsed());
}

/// A list of names that is a pipe. Whoever opens it waits until somebody writes into it.
fn never_answers() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let hosts = dir.path().join("hosts");
    let made = Command::new("mkfifo").arg(&hosts).status().unwrap();
    assert!(made.success());
    (dir, hosts)
}

/// Nothing can interrupt the system while it looks for a name.
#[test]
fn names_that_nobody_finds_hold_up_neither_the_end_nor_another_run() {
    let (_dir, hosts) = never_answers();
    let test = "way_out::names_that_nobody_finds_hold_up_neither_the_end_nor_another_run";
    if !is_alone_in_a_network(test, "8.9.9.1/24", &hosts) {
        return;
    }
    let quiet = Server::new("quiet");
    take_the_programs();
    let before = count("task");
    let stage = Stage::new();
    let program = "held = [socket.create_connection(PROXY) for _ in range(20)]\n\
                   for one in held: one.sendall(b'CONNECT never.example:443 HTTP/1.1\\r\\n\\r\\n')\n\
                   open('lives', 'w').close()\ntime.sleep(60)";
    let (run, events) = play(&stage, "never.example:443", Reach::Outside, program);
    until("it asked", || made(&stage, "lives").exists());
    until("the system looks for them", || count("task") >= before + 28);
    let began = Instant::now();
    assert!(run.stop(Duration::from_millis(100)).confirmed);
    ended(&events);
    drop((run, events));
    // Only what the system itself still does is left.
    until("the rest has ended", || count("task") <= before + 8);
    assert!(began.elapsed() < 3 * SECOND, "{:?}", began.elapsed());
    let asks = format!("print(json.dumps([says('{}')]))", quiet.name());
    let heard = hears(&quiet.name(), HERE, &asks);
    assert_eq!(heard, json!(["200 quiet got hello"]));
}

#[test]
fn names_that_nobody_finds_do_not_pile_up_from_run_to_run() {
    let (_dir, hosts) = never_answers();
    let test = "way_out::names_that_nobody_finds_do_not_pile_up_from_run_to_run";
    if !is_alone_in_a_network(test, "8.9.9.1/24", &hosts) {
        return;
    }
    may_open(64);
    take_the_programs();
    let before = count("task");
    let program = "held = [socket.create_connection(PROXY) for _ in range(8)]\n\
         for one in held:\n    try: one.sendall(b'CONNECT never.example:443 HTTP/1.1\\r\\n\\r\\n')\n    \
         except OSError: pass\n\
         time.sleep(0.5)";
    let mut said = vec![];
    for _ in 0..12 {
        let stage = Stage::new();
        let mut started = None;
        // The one before gives back its files a moment after its end.
        until("there is always place for a run", || {
            started = tries(&stage, "never.example:443", Reach::Outside, program).ok();
            started.is_some()
        });
        let (_run, events) = started.unwrap();
        said.extend(ended(&events).0);
    }
    // Of the 32 for all runs, 12 are for a run itself and 2 for a connection. Each has 2 of these.
    // Without a limit, 24 threads would wait now.
    until("only the searches are left", || {
        count("task") <= before + 18
    });
    assert!(count("task") > before + 8, "nothing outlasted its run");
    let refused = |line: &String| line.contains("did not look for never.example:443");
    assert!(said.iter().any(refused), "{said:?}");
}

/// The Host needs open files too, whatever all runs together want.
#[test]
fn all_runs_together_leave_half_of_the_files_to_the_host() {
    if !is_alone("way_out::all_runs_together_leave_half_of_the_files_to_the_host") {
        return;
    }
    let server = Server::new("a server");
    let name = server.name();
    may_open(240);
    // Half of it is 120. Each run has 2 for its door, 2 ports and 8 connections to the tools, and
    // 7 connections of its own, which take 2 each. So the fifth has 4 left, and the sixth nothing.
    let holds = "held = []\n\
        for _ in range(20):\n    one = socket.create_connection(PROXY); held.append(one)\n\
        def is_open(one):\n    one.setblocking(False)\n    \
        try: return one.recv(1) != b''\n    except BlockingIOError: return True\n    \
        except OSError: return False\n\
        while sum(map(is_open, held)) > OWN: time.sleep(0.01)\n\
        time.sleep(0.1)\nprint(json.dumps(sum(map(is_open, held))), flush=True)\n\
        open('full', 'w').close()\n\
        while not os.path.exists('go'): time.sleep(0.01)";
    let mut full = vec![];
    // Quickly, because one that asks for nothing gives its place back after 10 seconds.
    for own in [7, 7, 7, 7, 2] {
        let (stage, program) = (Stage::new(), holds.replace("OWN", &own.to_string()));
        // The files of its try are given back a moment after that, and until then there can be too few.
        let mut started = None;
        until("its try gave the files back", || {
            started = tries(&stage, &name, HERE, &program).ok();
            started.is_some()
        });
        let (run, events) = started.unwrap();
        until("it has its own", || made(&stage, "full").exists());
        full.push((stage, run, events));
    }
    let (sixth, starts) = (Stage::new(), "open('lives', 'w').close()");
    let why = tries(&sixth, &name, HERE, starts)
        .err()
        .unwrap()
        .to_string();
    assert!(why.contains("as many open files as they may"), "{why}");
    assert!(!made(&sixth, "lives").exists());
    // The Host still can.
    let more: Vec<_> = (0..60)
        .map(|_| fs::File::open("/dev/null").unwrap())
        .collect();
    drop(more);
    let had: Vec<_> = (full.iter())
        .map(|(stage, _, events)| {
            fs::write(made(stage, "go"), "").unwrap();
            let (lines, _) = ended(events);
            let says = |what: &str| lines.iter().any(|line| line.contains(what));
            let number = lines.iter().find_map(|line| line.parse::<usize>().ok());
            let (own, all) = (
                says("already had 7"),
                says("All runs together had too many"),
            );
            (number.unwrap(), own, all)
        })
        .collect();
    let its_own = (7, true, false);
    let the_rest = (2, false, true);
    assert_eq!(had, [its_own, its_own, its_own, its_own, the_rest]);
    // And then there is place again.
    drop(full);
    let seventh = Stage::new();
    let program = format!("print(json.dumps([says('{name}')]))");
    until("there is place again", || {
        let started = tries(&seventh, &name, HERE, &program);
        started.is_ok_and(|(_run, events)| told(&events).0 == json!(["200 a server got hello"]))
    });
}

/// However it ends, with the open connections and with what would open new ones.
#[test]
fn the_way_out_ends_with_the_run() {
    if !is_alone("way_out::the_way_out_ends_with_the_run") {
        return;
    }
    take_the_programs();
    for how in ["killed", "stopped", "dropped"] {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let before = (count("task"), count("fd"));
        let (stage, name) = (Stage::new(), format!("localhost:{port}"));
        let program = format!(
            "one, code = open_to('CONNECT {name} HTTP/1.1')\n\
             again = socket.create_connection(('127.0.0.1', {port}))\n\
             open('lives', 'w').close()\ntime.sleep(60)"
        );
        let (run, events) = play(&stage, &name, HERE, &program);
        let mut held: Vec<_> = (0..2).map(|_| server.accept().unwrap().0).collect();
        until("it lives", || made(&stage, "lives").exists());
        match how {
            "killed" => kill(&run),
            "stopped" => assert!(run.stop(Duration::from_millis(100)).confirmed),
            _ => drop(run),
        }
        for one in &mut held {
            one.set_read_timeout(Some(10 * SECOND)).unwrap();
            // Its end, or that it was cut off.
            assert!(!matches!(one.read(&mut [0]), Ok(1..)), "{how}");
        }
        let (lines, _) = ended(&events);
        let listed = lines.iter().filter(|line| line.starts_with("Connected to"));
        assert_eq!(listed.count(), 2, "{how}: {lines:?}");
        drop((held, events));
        // Not a thread and not an open file of it stays with the Host.
        until("the Host is as before", || {
            (count("task"), count("fd")) == before
        });
    }
}

/// A server that is slow finds out that the rest is missing, and does not take what it has for all of it.
#[test]
fn an_upload_that_the_end_of_the_run_cuts_off_does_not_look_whole() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let (stage, name) = (
        Stage::new(),
        format!("127.1:{}", server.local_addr().unwrap().port()),
    );
    // Much more than all buffers in between take.
    let program = format!(
        "one, _ = open_to('CONNECT {name} HTTP/1.1')\none.settimeout(60)\none.sendall(b'7' * 200_000_000)"
    );
    let (run, events) = play(&stage, &name, HERE, &program);
    let mut one = server.accept().unwrap().0;
    one.set_read_timeout(Some(10 * SECOND)).unwrap();
    one.peek(&mut [0]).unwrap();
    drop(run);
    ended(&events);
    let end = io::copy(&mut one, &mut io::sink());
    let why = end.expect_err("it looks whole").kind();
    assert_eq!(why, io::ErrorKind::ConnectionReset);
}

/// Whoever is first at the socket gets nothing from the run, and then no program starts.
#[test]
fn nothing_starts_if_its_ports_went_elsewhere() {
    let starts = "open('lives', 'w').close()";
    let mut stage = Stage::new();
    // The room itself comes too late.
    stage.helper = GuardCommand {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            LATE.into(),
            helper().program.display().to_string(),
        ],
    };
    let folder = stage.root.join("private/p1-1/door");
    let (_run, events) = play(&stage, "127.1:4430", HERE, starts);
    // The path itself can be too long for a socket.
    let held = fs::File::open(&folder).unwrap();
    let short = format!("/proc/self/fd/{}/out", held.as_raw_fd());
    drop(UnixStream::connect(short).unwrap());
    let (lines, end) = ended(&events);
    let part = "did not hand over its ports: it is not in a network of its own";
    assert!(lines.iter().any(|line| line.contains(part)), "{lines:?}");
    assert!(matches!(end.ending, Ending::Failed { .. }), "{end:?}");
    assert!(!made(&stage, "lives").exists());

    // Something else is there already.
    let stage = Stage::new();
    let folder = stage.root.join("private/p1-1/door");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("out"), "").unwrap();
    let why = tries(&stage, "127.1:4430", HERE, starts).err().unwrap();
    assert!(why.to_string().contains("in use"), "{why}");
    assert!(!made(&stage, "lives").exists());
}
