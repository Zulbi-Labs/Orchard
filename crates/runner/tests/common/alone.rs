//! For a test about a guard that somebody killed. Orchard then waits for every process that may be
//! left of the run, and cannot tell it from others that began later, such as another test's or a
//! new terminal of the owner. So the test runs once more where it sees only processes of its own.

use std::{
    env,
    path::Path,
    process::{Command, Stdio},
};

use orchard_runner::Sandbox;

const INSIDE: &str = "ORCHARD_TEST_ALONE";

pub fn inside() -> bool {
    env::var_os(INSIDE).is_some()
}

/// Whether this is the inner one, which does the work. The outer one has seen it pass then, and
/// has nothing left to do. `test` is the full name. Everything that the inner one left ends with it.
pub fn is_alone(test: &str) -> bool {
    if inside() {
        return true;
    }
    run_alone(test, |bwrap| Command::new(bwrap));
    false
}

/// The same in a network of its own, where nothing leads outside. This computer has these addresses
/// there, and finds names only in the file `hosts`.
#[cfg(target_os = "linux")]
#[allow(dead_code, reason = "each test is a crate of its own")]
pub fn is_alone_in_a_network(test: &str, own: &str, hosts: &Path) -> bool {
    if inside() {
        return true;
    }
    let only_files = hosts.with_extension("only");
    std::fs::write(&only_files, "hosts: files\n").unwrap();
    run_alone(test, |bwrap| {
        let mut command = Command::new(bwrap);
        command
            .args(["--unshare-user", "--uid", "0", "--unshare-net"])
            // The second lets the inner one have a user of its own.
            .args(["--cap-add", "CAP_NET_ADMIN", "--cap-add", "CAP_SETFCAP"])
            .arg("--die-with-parent")
            .args(["--dev-bind", "/", "/", "--bind"])
            .args([hosts, "/etc/hosts".as_ref(), "--ro-bind".as_ref()])
            .args([only_files.as_path(), "/etc/nsswitch.conf".as_ref()])
            .args(["--", "/usr/bin/python3", "-I", "-c", GIVE_ADDRESSES, own])
            .arg(bwrap)
            // And then as nobody special again.
            .args(["--uid", &rustix::process::getuid().as_raw().to_string()]);
        command
    });
    false
}

/// This process, so that all rooms together may have half as many.
#[cfg(target_os = "linux")]
#[allow(dead_code, reason = "each test is a crate of its own")]
pub fn may_open(files: u64) {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let limit = Rlimit {
        current: Some(files),
        ..getrlimit(Resource::Nofile)
    };
    setrlimit(Resource::Nofile, limit).unwrap();
}

/// Gives the loopback more addresses, each with the size of its network, and then starts the rest.
#[cfg(target_os = "linux")]
const GIVE_ADDRESSES: &str = r#"
import fcntl, os, socket, struct, sys
def change(*args):
    try: fcntl.ioctl(*args)
    except PermissionError: raise SystemExit("fixture needs net_admin")
four, six = (socket.socket(family, socket.SOCK_DGRAM) for family in (socket.AF_INET, socket.AF_INET6))
lo = socket.if_nametoindex("lo")
for n, one in enumerate(sys.argv[1].split()):
    address, bits = one.split("/")
    if ":" in address:
        change(six, 0x8916, socket.inet_pton(socket.AF_INET6, address) + struct.pack("Ii", int(bits), lo))
        continue
    mask = socket.inet_ntoa(struct.pack("!I", 0xffffffff << 32 - int(bits) & 0xffffffff))
    for call, value in (0x8916, address), (0x891c, mask):
        name = f"lo:{n + 1}".encode()
        change(four, call, struct.pack("16sHH4s8x", name, socket.AF_INET, 0, socket.inet_aton(value)))
os.execv(sys.argv[2], sys.argv[2:])
"#;

/// `with` begins the command that starts bubblewrap, whose path it gets.
fn run_alone(test: &str, with: impl FnOnce(&Path) -> Command) {
    let private = tempfile::tempdir().unwrap();
    let sandbox = Sandbox::try_out(private.path()).unwrap();
    let output = with(&sandbox.program)
        .args(["--unshare-user", "--unshare-pid", "--die-with-parent"])
        .args(["--dev-bind", "/", "/", "--proc", "/proc", "--"])
        .arg(env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(INSIDE, "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let why = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(1) && said.is_empty() && why.trim() == "fixture needs net_admin"
    {
        println!(
            "Not tried: {test} needs permission to give the test network addresses (net_admin)."
        );
        return;
    }
    // A wrong name would pass too, with no test at all.
    let passed = output.status.success() && said.contains("test result: ok. 1 passed");
    assert!(passed, "{said}\n{why}");
    // Or nobody would hear of it. The name of the test can stand before it in the same line.
    for line in said.lines().chain(why.lines()) {
        if let Some(at) = line.find("Not tried: ") {
            println!("{}", &line[at..]);
        }
    }
}
