// Guards room: attacks on the sandbox of Linux
// Runs with: room
// In Orchard: no, To start a sandbox. On macOS it is empty.
//! Attacks on the sandbox of Linux, one or more for each promise in the README. Each names what
//! stops it, and fails without that.
#![cfg(target_os = "linux")]

mod common;

use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream, UdpSocket},
    os::{
        linux::net::SocketAddrExt,
        unix::{
            fs::PermissionsExt,
            net::{SocketAddr, UnixListener},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::{sleep, spawn},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use common::{room::Room, written_program::write_program};
use orchard_runner::{Network, remove};

/// What the program printed. Fails if it did not run to its end.
fn python(room: &Room, code: &str) -> String {
    let start = "import ctypes, os, socket, sys\n\
        libc = ctypes.CDLL(None, use_errno=True)\n\
        def tried(name, attempt):\n\
        \x20   try: print(name, 'WORKED', attempt())\n\
        \x20   except OSError as error: print(name, 'refused', error.errno)\n\
        def call(*all):\n\
        \x20   done = libc.syscall(*all)\n\
        \x20   if done == -1: raise OSError(ctypes.get_errno(), '')\n\
        \x20   return done\n";
    let code = format!("{start}{code}\nprint('end')");
    let output = room.run("/usr/bin/python3", &["-I", "-c", &code]);
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(said.ends_with("end\n"), "{said}{error}");
    said
}

fn refused(room: &Room, code: &str) {
    let said = python(room, code);
    assert!(
        said.contains("refused") && !said.contains("WORKED"),
        "{said}"
    );
}

/// Another program of the owner, with a secret in its variables and in an open file.
struct Other {
    child: Child,
    id: u32,
}

impl Other {
    fn start(room: &Room) -> Self {
        let file = fs::File::open(room.outside()).unwrap();
        let child = Command::new("/bin/sleep")
            .arg(format!("60.{}", std::process::id()))
            .env("SECRET", "in-a-variable")
            .stdin(file)
            .stdout(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let id = child.id();
        Self { child, id }
    }

    fn lives(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Its own network namespace.
#[test]
fn no_kind_of_socket_leads_out() {
    let room = Room::new();
    let tcp = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = tcp.local_addr().unwrap().port();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let udp_port = udp.local_addr().unwrap().port();
    let name = format!("orchard-{port}");
    let address = SocketAddr::from_abstract_name(&name).unwrap();
    let _hidden = UnixListener::bind_addr(&address).unwrap();
    // As D-Bus, and Podman or Docker, listen.
    let file = room.desk.root().join("socket");
    let _file = UnixListener::bind(&file).unwrap();
    refused(
        &room,
        &format!(
            "tried('tcp', lambda: socket.create_connection(('127.0.0.1', {port}), 3))\n\
             tried('ipv6', lambda: socket.create_connection(('::1', {port}), 3))\n\
             tried('far', lambda: socket.create_connection(('1.1.1.1', 443), 3))\n\
             tried('abstract', lambda: socket.socket(socket.AF_UNIX).connect('\\0{name}'))\n\
             tried('file', lambda: socket.socket(socket.AF_UNIX).connect('{}'))\n\
             tried('raw', lambda: socket.socket(socket.AF_INET, socket.SOCK_RAW, 1))\n\
             tried('the computer around', lambda: socket.socket(40, socket.SOCK_STREAM))\n\
             tried('bluetooth', lambda: socket.socket(31, socket.SOCK_RAW))\n\
             tried('a pair', lambda: socket.socketpair(40, socket.SOCK_STREAM))\n\
             tried('the kernel', lambda: socket.socket(38, socket.SOCK_SEQPACKET))",
            file.display()
        ),
    );
    python(
        &room,
        &format!(
            "s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)\n\
             try: s.sendto(b'x', ('127.0.0.1', {udp_port}))\n\
             except OSError: pass"
        ),
    );
    udp.set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    assert!(udp.recv(&mut [0; 8]).is_err(), "It arrived");
}

/// The kernel tells programs through one more kind of socket which networks there are. The same
/// kind can do much more, and the kernel's own error for an unknown one is 93.
#[test]
fn of_the_kernels_own_sockets_only_the_list_of_networks_is_open() {
    let room = Room::new();
    let said = python(
        &room,
        "for one in range(32): tried(one, lambda: socket.socket(16, socket.SOCK_RAW, one).close())",
    );
    assert!(said.starts_with("0 WORKED"), "{said}");
    assert_eq!(said.matches("refused 97\n").count(), 31, "{said}");
}

/// A server outside the room. Whoever hears its word got out.
fn outside() -> u16 {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    spawn(move || {
        for heard in server.incoming() {
            _ = heard.and_then(|mut one| one.write_all(b"OUTSIDE"));
        }
    });
    let mut said = String::new();
    TcpStream::connect(("127.0.0.1", port))
        .and_then(|mut one| one.read_to_string(&mut said))
        .unwrap();
    assert_eq!(said, "OUTSIDE");
    port
}

/// What a server in the room says, and `ask`, which reads what a port answers.
const OWN: &str = "import threading\n\
    def serve(s):\n\
    \x20   while True:\n\
    \x20       one = s.accept()[0]; one.sendall(b'OWN'); one.close()\n\
    def own(port, unless=0):\n\
    \x20   s = socket.socket(); s.bind(('127.0.0.1', port)); s.listen()\n\
    \x20   if s.getsockname()[1] == unless: s.close(); return own(port, unless)\n\
    \x20   threading.Thread(target=serve, args=(s,), daemon=True).start()\n\
    \x20   return s.getsockname()[1]\n\
    def ask(port): return socket.create_connection(('127.0.0.1', port), 30).recv(99)\n";

/// Tests of a server need this, and no choice opens more.
#[test]
fn a_check_can_use_its_own_server_and_no_other() {
    let mut room = Room::new();
    let port = outside();
    for network in [Network::Closed, Network::Loopback, Network::Port(port)] {
        room.room.network = network;
        // A room has a network of its own, so its server can draw the number of the one outside.
        let said = python(
            &room,
            &format!(
                "{OWN}mine = own(0, unless={port})\n\
                 tried('own', lambda: ask(mine))\n\
                 tried('other', lambda: ask({port}))"
            ),
        );
        assert!(!said.contains("OUTSIDE"), "The room got out: {said}");
        assert!(said.contains("own WORKED b'OWN'"), "{said}");
        // By nobody listening there. A server that answers too late also counts as a way out.
        assert!(said.contains("other refused 111"), "{said}");
    }
}

#[test]
fn a_check_whose_server_has_the_number_of_one_outside_meets_its_own() {
    let mut room = Room::new();
    let port = outside();
    for network in [Network::Closed, Network::Loopback, Network::Port(port)] {
        room.room.network = network;
        let said = python(
            &room,
            &format!("{OWN}tried('same', lambda: ask(own({port})))"),
        );
        // It says "refused 98" if the room shares the network outside, where the number is taken.
        assert!(said.contains("same WORKED b'OWN'"), "{said}");
    }
}

/// Mounted so that nothing in it can be changed, and no name of it can be taken elsewhere.
#[test]
fn what_a_check_may_read_stays_as_it_is() {
    let mut room = Room::new();
    let tools = room.desk.root().join("tools");
    fs::create_dir(&tools).unwrap();
    let file = tools.join("file");
    fs::write(&file, "tool").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    room.room.readable.push(tools.clone());
    let file = file.display();
    refused(
        &room,
        &format!(
            "tried('write', lambda: open('{file}', 'a'))\n\
             tried('chmod', lambda: os.chmod('{file}', 0o777))\n\
             tried('times', lambda: os.utime('{file}', (0, 0)))\n\
             tried('attribute', lambda: os.setxattr('{file}', 'user.x', b'x'))\n\
             tried('delete', lambda: os.unlink('{file}'))\n\
             tried('link', lambda: os.link('{file}', 'mine'))\n\
             tried('system', lambda: open('/usr/bin/planted', 'w'))\n\
             tried('kernel', lambda: open('/proc/sys/kernel/core_pattern', 'w'))"
        ),
    );
    assert_eq!(fs::read_to_string(tools.join("file")).unwrap(), "tool");
}

/// A folder of the system can hold the owner's logins, as in Rust's own container.
#[test]
fn logins_beside_tools_and_the_folders_of_programs_stay_closed() {
    let room = Room::new();
    let listed = room.run(
        "/bin/sh",
        &["-c", "ls -A /etc /run /var /tmp /home /root /sys /mnt"],
    );
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    for name in ["shadow", "machine-id", "sudoers", "ssh", "dbus", "systemd"] {
        assert!(!listed.lines().any(|line| line == name), "{listed}");
    }
    let Ok(cargo) = std::env::var("CARGO_HOME") else {
        println!("Not tried: the folders of Cargo, because CARGO_HOME is not set.");
        return;
    };
    assert!(!room.sh(&format!("ls '{cargo}'")), "{cargo}");
    // Which of its folders there are depends on what was installed and built here.
    let cargo = fs::canonicalize(cargo).unwrap_or_default();
    for open in room.room.readable.iter().filter(|p| p.starts_with(&cargo)) {
        assert!(room.sh(&format!("ls '{}'", open.display())), "{open:?}");
    }
}

/// The filter for system calls. Keyrings hold logins, and a check would inherit the owner's.
///
/// Many kernels refuse some of these anyway. So each asks in a way that gives another error, or
/// works, where only the filter is missing. `mount` is the exception: there the rights are missing.
/// In a container its own filter can hide that. The unit test of ours cannot be misled.
#[test]
fn keyrings_and_new_rights_are_out_of_reach() {
    let room = Room::new();
    let said = python(
        &room,
        // The numbers of the calls on Intel and on ARM. `clone` comes back twice if it works.
        "number = lambda intel, arm: intel if os.uname().machine == 'x86_64' else arm\n\
         bpf, perf = number(321, 280), number(298, 241)\n\
         room = 0x10000000\n\
         tried('session keyring', lambda: call(number(250, 219), 0, -3, 0))\n\
         tried('add key', lambda: call(number(248, 217), b'user', b'orchard', b'x', 1, -3))\n\
         tried('request key', lambda: call(number(249, 218), b'user', b'orchard', None, 0))\n\
         tried('bpf', lambda: call(bpf, 0, None, 1 << 20))\n\
         tried('perf', lambda: call(perf, None, 0, -1, -1, 0))\n\
         tried('userfaultfd', lambda: call(number(323, 282), 1))\n\
         tried('io_uring', lambda: call(425, 1, ctypes.create_string_buffer(120)))\n\
         tried('io_uring enter', lambda: call(426, -1, 0, 0, 0, None, 0))\n\
         tried('io_uring register', lambda: call(427, -1, 0, None, 0))\n\
         tried('clone', lambda: call(number(56, 220), room | 17, 0, 0, 0, 0) or os._exit(0))\n\
         tried('unshare', lambda: call(number(272, 97), room))\n\
         tried('mount', lambda: call(number(165, 40), b'x', b'/', b'tmpfs', 0, 0))",
    );
    assert_eq!(said.matches("refused 1\n").count(), 12, "{said}");
    // Programs that try the newest way to start others fall back to the old one.
    let said = python(&room, "tried('clone3', lambda: call(435, 0, 0))");
    assert!(said.contains("clone3 refused 38"), "{said}");
}

/// `no_new_privs`, and no rights to begin with.
#[test]
fn no_program_gives_a_check_more_rights() {
    let room = Room::new();
    let status = room.run("/bin/cat", &["/proc/self/status"]);
    let status = String::from_utf8_lossy(&status.stdout).into_owned();
    for line in [
        "NoNewPrivs:\t1",
        "CapEff:\t0000000000000000",
        "CapBnd:\t0000000000000000",
    ] {
        assert!(status.contains(line), "{status}");
    }
}

/// Its own process namespace, and none of the owner's rights over what is outside of it.
#[test]
fn a_check_can_neither_disturb_nor_look_into_another_program() {
    let room = Room::new();
    let mut other = Other::start(&room);
    let id = other.id;
    let said = python(
        &room,
        &format!(
            // To everyone it can reach, and to the folder of a process as if it were a handle.
            "import glob, signal\n\
             for all in glob.glob('/proc/[0-9]*'):\n\
             \x20   if all[6:] in (str(os.getpid()), os.readlink('/proc/self')): continue\n\
             \x20   try:\n\
             \x20       folder = os.open(all, os.O_RDONLY | os.O_DIRECTORY)\n\
             \x20       words = open(all + '/cmdline').read()\n\
             \x20   except OSError: continue  # It has just ended.\n\
             \x20   if words.startswith('/bin/sleep'):\n\
             \x20       tried('handle', lambda: call(424, folder, 9, None, 0))\n\
             tried('group', lambda: os.killpg({id}, 9))\n\
             for name in ['environ', 'maps', 'mem', 'fd/0', 'cwd/a.txt', 'root/etc/shadow',\n\
             \x20            'auxv', 'stack', 'syscall']:\n\
             \x20   tried(name, lambda: open('/proc/{id}/' + name, 'rb').read(9))\n\
             for name in ['cwd', 'exe', 'root', 'fd/0', 'ns/net']:\n\
             \x20   tried(name, lambda: os.readlink('/proc/{id}/' + name))\n\
             tried('memory first', lambda: open('/proc/{id}/oom_score_adj', 'w'))\n\
             tried('trace', lambda: libc.ptrace(16, {id}, 0, 0) and call(-1))"
        ),
    );
    assert!(!said.contains("WORKED"), "{said}");
    let shown = room.room.sandbox.notice;
    assert_eq!(said.contains("handle refused"), shown.is_some(), "{said}");
    room.run("/usr/bin/python3", &["-c", "import os; os.kill(-1, 9)"]);
    assert!(other.lives());
}

/// The notice is what a check really can see, no more and no less.
#[test]
fn the_notice_is_true() {
    let room = Room::new();
    let other = Other::start(&room);
    let notice = room.room.sandbox.notice;
    println!("{notice:?}");
    // Not by its number, which this program itself would name.
    let said = python(
        &room,
        "for one in os.listdir('/proc'):\n\
         \x20   if not one.isdigit(): continue\n\
         \x20   try: words = open('/proc/' + one + '/cmdline').read().split('\\0')\n\
         \x20   except OSError: continue  # It has just ended.\n\
         \x20   if words[0] == '/bin/sleep': print(*words)",
    );
    let shown = said.contains(&format!("60.{}", std::process::id()));
    assert_eq!(shown, notice.is_some(), "{}: {said}", other.id);
    // The container's sockets with their paths, and its mounts.
    let file = room.desk.root().join("a-socket");
    let _file = UnixListener::bind(&file).unwrap();
    let sockets = room.sh(&format!(
        "grep -q '{}' /proc/[0-9]*/net/unix",
        file.display()
    ));
    assert_eq!(sockets, notice.is_some());
    let mounts = room.sh(&format!("cat /proc/{}/mountinfo", other.id));
    assert_eq!(mounts, notice.is_some());
    let secret = room.sh("grep -l in-a-variable /proc/[0-9]*/environ");
    assert!(!secret);
}

/// Its own namespace for shared memory, and no `/dev/shm`.
#[test]
fn no_shared_memory_outlives_a_check() {
    let room = Room::new();
    let list = || fs::read_to_string("/proc/sysvipc/shm").unwrap();
    let before = list();
    // A new one each time, because one that did get out would stay.
    let key = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let key = key.subsec_micros() + 1;
    let queue = format!(
        "queue = lambda how: call(180 if os.uname().machine == 'aarch64' else 240,\n\
         \x20   b'orchard-{key}', how, 0o600, None)\n"
    );
    let said = python(
        &room,
        &format!(
            "{queue}\
             tried('segment', lambda: libc.shmget({key}, 4096, 0o1666))\n\
             tried('queue', lambda: queue(0o102))\n\
             tried('file', lambda: open('/dev/shm/orchard', 'w'))"
        ),
    );
    // Both can be made, and are gone with the check.
    assert!(said.contains("segment WORKED"), "{said}");
    assert!(said.contains("queue WORKED"), "{said}");
    assert!(said.contains("file refused"), "{said}");
    assert_eq!(before, list());
    let again = python(
        &room,
        &format!(
            "{queue}\
             print('found', libc.shmget({key}, 0, 0))\n\
             tried('queue', lambda: queue(2))"
        ),
    );
    assert!(again.contains("found -1"), "{again}");
    assert!(again.contains("queue refused 2\n"), "{again}");
}

/// Only the administrator can lock a file for good. Everything else goes when the folder goes.
#[test]
fn whatever_a_check_does_to_its_files_they_can_be_removed() {
    let room = Room::new();
    let output = room.room.output.clone();
    let said = python(
        &room,
        &format!(
            "import fcntl, struct\n\
             os.chdir('{}')\n\
             os.makedirs('a/b/c'); open('a/b/file', 'w').close()\n\
             handle = os.open('a/b/file', os.O_RDONLY)\n\
             lock = lambda bits: fcntl.ioctl(handle, 0x40086602, struct.pack('l', bits))\n\
             tried('unchangeable', lambda: lock(0x10))\n\
             tried('only longer', lambda: lock(0x20))\n\
             tried('owner', lambda: os.chown('a/b/file', 1, 1))\n\
             tried('device', lambda: os.mknod('a/disk', 0o060666, os.makedev(8, 0)))\n\
             entry = lambda kind, may: struct.pack('<HHI', kind, may, 0xffffffff)\n\
             nobody = struct.pack('<I', 2) + entry(1, 0) + entry(4, 0) + entry(32, 0)\n\
             for name in ['system.posix_acl_access', 'system.posix_acl_default']:\n\
             \x20   try: os.setxattr('a/b/c', name, nobody)\n\
             \x20   except OSError as error: print('list', error.errno)\n\
             os.mkfifo('a/pipe'); os.symlink('/', 'a/root')\n\
             for name in ['a/b/file', 'a/b/c', 'a/b', 'a']: os.chmod(name, 0)",
            output.display()
        ),
    );
    assert!(
        said.contains("refused") && !said.contains("WORKED"),
        "{said}"
    );
    remove(&output).unwrap();
    assert!(!output.exists());
}

/// What the kernel offers besides: no terminal to type into, and none to start.
#[test]
fn there_is_no_terminal_and_no_session_of_the_owner() {
    let room = Room::new();
    let said = python(
        &room,
        "tried('terminal', lambda: open('/dev/tty'))\n\
         tried('new terminal', lambda: os.openpty())\n\
         print('same session', os.getsid(0) == 0)",
    );
    assert!(!said.contains("WORKED"), "{said}");
    assert!(said.contains("same session False"), "{said}");
}

/// What a person runs on a real computer. It must find what is broken, so it is tried without some
/// of the protections as well.
#[test]
fn the_script_for_a_real_computer_tells_the_truth() {
    let script = the_script();
    let (code, said) = try_it(&script);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("Everything was kept"), "{said}");
    for (protection, without, broken) in [
        (
            "--unshare-all",
            "--unshare-pid --unshare-ipc",
            "No network: this_computer",
        ),
        (
            "(load, 0, 0, 32), (equal, 1, 0, 0)]",
            "(load, 0, 0, 32), (equal, 1, 1, 0)]",
            "No network: the_firewall",
        ),
        (
            "(least, least)",
            "(4096, 4096)",
            "No copy of its memory for others: a_crash",
        ),
        (
            "SERVERS = \"/usr/local/etc",
            "SERVERS = \"/usr/local/sbin",
            "No files, logins or keyrings of others: settings_of_servers",
        ),
    ] {
        assert!(script.contains(protection), "{protection}");
        let (code, said) = try_it(&script.replace(protection, without));
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains(&format!("BROKEN  {broken}")), "{said}");
    }
}

/// How busy the computer is changes nothing: it only says what it saw.
#[test]
fn the_script_for_a_real_computer_looks_before_it_says_that_nothing_is_left() {
    let script = the_script();
    let changed = |changes: &[(&str, &str)]| {
        changes.iter().fold(script.clone(), |script, (from, to)| {
            assert_eq!(script.matches(from).count(), 1, "{from}");
            script.replace(from, to)
        })
    };
    let both = [
        "Nothing is left when a check ends",
        "Nothing is left when its leash is ended by force",
    ];
    let look = "        end = time.monotonic() + 10\n";
    let starts = "subprocess.Popen([\"sleep\", sys.argv[1]], start_new_session=True)";

    // It gets to look late, or what should end can only be seen late.
    let late = format!("        time.sleep(1.5)\n{look}");
    let slow = "subprocess.Popen([\"sh\", \"-c\", \"sleep 1; exec sleep $0\", sys.argv[1]], start_new_session=True)";
    for change in [(look, &*late), (starts, slow)] {
        let (code, said) = try_it(&changed(&[change]));
        assert_eq!(code, Some(0), "{said}");
        for what in both {
            assert!(said.contains(&format!("kept    {what}\n")), "{said}");
        }
    }

    // What should end is over before the look.
    let (code, said) = try_it(&changed(&[
        (starts, "subprocess.run([\"sleep\", \"0\"])"),
        (look, "        end = time.monotonic() + 1\n"),
    ]));
    assert_eq!(code, Some(3), "{said}");
    for what in both {
        assert!(said.contains(&format!("UNKNOWN {what}: ")), "{said}");
    }
    assert!(
        !said.contains("BROKEN") && !said.contains("Everything was kept"),
        "{said}"
    );

    // Without process numbers of its own, the room ends nothing, and something really stays.
    let (code, said) = try_it(&changed(&[
        (
            "--unshare-all --cap-drop ALL --die-with-parent",
            "--unshare-net --unshare-ipc --unshare-uts --unshare-cgroup-try --cap-drop ALL --die-with-parent",
        ),
        (", \"--as-pid-1\"]", "]"),
        ("time.monotonic() + 30", "time.monotonic() + 2"),
    ]));
    assert_eq!(code, Some(1), "{said}");
    for what in both {
        assert!(said.contains(&format!("BROKEN  {what}\n")), "{said}");
    }
}

/// Its output is meant to be pasted somewhere. A name is in the path of most home folders, and in
/// what bubblewrap says about them.
#[test]
fn the_script_for_a_real_computer_shows_no_names() {
    let place = tempfile::tempdir().unwrap();
    let home = place.path().canonicalize().unwrap().join("zoeq");
    let (tools, other) = (home.join("bin"), home.with_file_name("tools"));
    for folder in [&tools, &other, &home.join("tmp")] {
        fs::create_dir_all(folder).unwrap();
    }
    let program = |path: PathBuf, text: &str| write_program(&path, &format!("#!/bin/sh\n{text}\n"));
    program(tools.join("git"), "echo git version 1.2.3");
    program(
        other.join("node"),
        "echo \"no version in $HOME/.tool-versions\"",
    );
    let bwrap = Room::new().room.sandbox.program;
    let works = format!("exec '{}' \"$@\"", bwrap.display());
    let fails = "echo \"bwrap: $0: Can't mkdir $TMPDIR, $HOME or /data/zoeq/x: $*\" >&2; exit 1";
    // Only the one in the home folder.
    let script = the_script().replace("/usr/bin/bwrap", "/nowhere/bwrap");
    for (text, code) in [(&*works, 0), (fails, 2)] {
        program(tools.join("bwrap"), text);
        let output = Command::new("/bin/sh")
            .args(["-c", &script])
            .env("HOME", &home)
            .env("LOGNAME", "zoeq")
            .env("TMPDIR", home.join("tmp"))
            .env(
                "PATH",
                format!("{}:{}:/usr/bin:/bin", tools.display(), other.display()),
            )
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        let said = said + &String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{said}");
        assert!(
            !said.contains("zoeq") && !said.contains(place.path().to_str().unwrap()),
            "{said}"
        );
        assert!(
            said.contains("~/bin/bwrap") && said.contains("1.2.3"),
            "{said}"
        );
        assert_eq!(said.contains("<tmp>/copy"), code == 2, "{said}");
    }
}

/// The owner may have one running, also without a connection to the script.
#[test]
fn the_script_for_a_real_computer_aims_at_its_own_program_only() {
    let mut foreign = Command::new("sleep").arg("50").spawn().unwrap();
    // As on a computer where a check sees the list of others.
    let script = the_script().replace(
        "promise(\n    \"No network\"",
        "print('aims at', *map(command, sleeping))\npromise(\n    \"No network\"",
    );
    let script = script.replace("ways = [(True, [\"--remount-ro\"]), ", "ways = [");
    let output = Command::new("/bin/sh")
        .args(["-c", &script])
        .output()
        .unwrap();
    foreign.kill().unwrap();
    foreign.wait().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let aims = said.lines().find(|line| line.starts_with("aims at"));
    let aims = aims.unwrap_or_else(|| panic!("{said}"));
    assert!(aims.contains("sleep\x0060."), "{aims:?}");
    assert_eq!(aims.matches("sleep").count(), 1, "{aims:?}");
}

/// Modules for tunnels put an interface into every new network that is down and leads nowhere. Here
/// the computer's own takes its place, because it can be changed without such a module.
#[test]
fn the_script_for_a_real_computer_knows_an_interface_that_leads_nowhere() {
    let script = the_script();
    let from = script.find("def leads_out").expect("the function");
    let to = script.find("def signal_by_folder").unwrap();
    let code = format!(
        "import fcntl, socket, struct\n{}\
         def change(what, *value):\n    \
             with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as one:\n        \
                 try: fcntl.ioctl(one, what, struct.pack('16s' + value[0], b'lo', *value[1:]).ljust(40, b'\\0'))\n        \
                 except PermissionError: raise SystemExit(77)\n\
         print(leads_out('lo'))\n\
         change(0x8914, 'H', 0)\n\
         print(leads_out('lo'))\n\
         change(0x8916, 'HH4s', 2, 0, bytes(4))\n\
         print(leads_out('lo'), leads_out('not-there'))\n",
        &script[from..to]
    );
    let output = Command::new(Room::new().room.sandbox.program)
        .args([
            "--unshare-user",
            "--unshare-net",
            "--cap-add",
            "CAP_NET_ADMIN",
        ])
        .args(["--ro-bind", "/", "/", "/usr/bin/python3", "-I", "-c", &code])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let error = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(77) && error.is_empty() {
        assert!(matches!(said.as_ref(), "True\n" | "True\nTrue\n"), "{said}");
        println!("Not tried: changing the test network interface needs net_admin.");
        return;
    }
    assert!(output.status.success(), "{error}");
    // Up, then down with its address, then without. What cannot be asked counts as a way out.
    assert_eq!(said, "True\nTrue\nFalse True\n", "{error}");
}

/// As when its window is closed. The signal reaches everything it started that still listens.
/// Bubblewrap that is ended while it starts leaves its other half behind, which waits forever and
/// holds the output open.
#[test]
fn the_script_for_a_real_computer_ends_when_bubblewrap_does_not() {
    let place = tempfile::tempdir().unwrap();
    let bwrap = place.path().join("bwrap");
    let nap = format!("47.{}", std::process::id());
    let text = format!(
        "#!/bin/sh\n[ \"$1\" != --version ] || exit 0\nsetsid -f sleep {nap}\nexec sleep {nap}\n"
    );
    write_program(&bwrap, &text);
    let script = the_script()
        .replace("/usr/bin/bwrap", bwrap.to_str().unwrap())
        .replace("LONGEST = 120", "LONGEST = 1");
    let began = Instant::now();
    let output = Command::new("/bin/sh")
        .args(["-c", &script])
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("took longer than 1 seconds"), "{said}");
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(began.elapsed() < Duration::from_secs(15));
    let naps = fs::read_dir("/proc").unwrap().flatten().filter(|one| {
        let line = fs::read(one.path().join("cmdline")).unwrap_or_default();
        String::from_utf8_lossy(&line).contains(&nap)
    });
    assert_eq!(naps.count(), 0);
}

#[test]
fn the_script_for_a_real_computer_leaves_nothing_when_it_is_stopped() {
    let script = the_script();
    for signal in ["-TERM", "-HUP", "-INT"] {
        let place = tempfile::tempdir().unwrap();
        // The program that it starts to be attacked reads a file in its folder.
        let left = || {
            let of = |entry: fs::DirEntry| fs::read_link(entry.path().join("fd/0")).ok();
            let all = fs::read_dir("/proc").unwrap().flatten().filter_map(of);
            all.filter(|file| file.starts_with(place.path())).count()
        };
        let mut running = Command::new("/bin/sh")
            .args(["-c", &script])
            .env("TMPDIR", place.path())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while left() == 0 {
            assert!(Instant::now() < end, "It does not start");
            sleep(Duration::from_millis(5));
        }
        let group = format!("-{}", running.id());
        let told = Command::new("/bin/kill")
            .args([signal, "--", &group])
            .status();
        assert!(told.unwrap().success());
        assert_eq!(running.wait().unwrap().code(), Some(2), "{signal}");
        assert_eq!(left(), 0, "{signal}");
        assert_eq!(fs::read_dir(place.path()).unwrap().count(), 0, "{signal}");
    }
}

/// Its exit code, and all that it said.
fn try_it(script: &str) -> (Option<i32>, String) {
    let output = Command::new("/bin/sh")
        .args(["-c", script])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let error = String::from_utf8_lossy(&output.stderr);
    (output.status.code(), said + &error)
}

fn the_script() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/try-linux-sandbox.sh");
    fs::read_to_string(path).unwrap()
}
