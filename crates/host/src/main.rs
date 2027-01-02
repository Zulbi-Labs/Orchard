use std::{
    env, fmt,
    io::{self, BufRead, IsTerminal, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

use orchard_host::{
    Door, Files, Host, Limits, RunFile, Settings,
    bridge::{self, Speaks},
    by_use,
    data::DataFolder,
    link,
    orchard::{
        Demo, Options, Orchard, PREVIEW_PORTS,
        go_back::{self, Astray, GoBack, Kept},
    },
    own_name, own_parts,
    types::Refusal,
};
use orchard_packs::{Misfit, check_kind_of_artifact};
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// The files that `orchard serve` may have open, if the system allows that. The usual limit is often
/// 1024, or 256 on a Mac, and runs share half of it for their connections. A much higher one makes
/// some programs slow, and those that Orchard starts get the same.
const OPEN_FILES: u64 = 8192;

/// How long agents and checks may take to stop when Orchard does.
const LAST_WORK: Duration = Duration::from_secs(20);

/// A word of `orchard go-back`.
const RUNS_MAY_GO_ON: &str = "--runs-may-go-on";

const USAGE: &str = "\
Usage:
  orchard serve [--demo] [--port 4777] [--data <folder>] [--web <folder>] [--packs <folder>]
                [--bundle <folder>] [--print-link]
      Run Orchard on this computer. The terminal shows a link to sign in.
      --demo         shows the projects of a made-up company with work in every state. No model
                     is asked, and everything is gone afterwards.
      --port 0       takes any free port
      --data         keeps everything here instead of the usual private folder
      --web          serves this build of the client
      --packs        also reads this pack, or every pack in this folder. Can be repeated.
      --bundle       uses this private bundle. Can be repeated. None of its programs run yet.
      --print-link   shows the link even if the output is not a terminal

  orchard link [--data <folder>] [--print-link]
      Show a new link to sign in to the Orchard that already runs, for example as a service.
      Only for the person who runs it.

  orchard go-back [<number>] [--data <folder>] [--runs-may-go-on]
      Put the data back as it was before a newer Orchard changed it, for the older one. Stop
      Orchard first. Shows the copies and asks which one, or takes its number. What was done since
      then goes into a folder of its own.
      --runs-may-go-on   goes back although agents of the newer one may still work

  orchard check-bundle <folder>
      Say whether a private bundle fits this Orchard. Changes and starts nothing.

  orchard check-artifact-type <folder>
      Say whether an artifact type fits this Orchard, and play its recorded cases. Starts its
      program, but needs no running Orchard, no account and no network.

  orchard mcp --run <file>
      Offer the tools of one run to a model over MCP. Orchard starts this itself.

  orchard mcp --reader <file>
      Let a tool read over MCP what needs the owner and how each project stands. Orchard's page
      gives the whole line for a tool. If the owner allows it there, it also leaves drafts.

  orchard token --run <file>
      Print a fresh token for one run, if its account is paid by use. Agent tools start this.

  orchard --help
  orchard --version";

fn usage() -> String {
    let own = "  orchard mcp --run";
    USAGE.replacen(own, &format!("{}\n{own}", by_use::USAGE), 1)
}

fn asks_for_help(word: &str) -> bool {
    matches!(word, "help" | "--help" | "-h")
}

fn main() -> ExitCode {
    let mut args = env::args().skip(1).peekable();
    let command = args.next().map(|word| {
        if word == "check-kind" {
            eprintln!("Use orchard check-artifact-type instead of orchard check-kind.");
            "check-artifact-type".into()
        } else {
            word
        }
    });
    // Only for the commands that people type. The others pass on what follows as it is.
    let help = matches!(
        command.as_deref(),
        Some(
            "serve"
                | "link"
                | "go-back"
                | "account"
                | "check-bundle"
                | "check-artifact-type"
                | "mcp"
                | "token"
        )
    ) && args.peek().is_some_and(|word| asks_for_help(word));
    let outcome = match command.as_deref() {
        _ if help => {
            println!("{}", usage());
            Ok(())
        }
        Some("serve") => Serve::from_args(args).and_then(serve),
        Some("link") => another_link(args),
        Some("go-back") => go_back(args),
        Some("account") => account(args),
        Some("check-bundle") => check_bundle(args),
        Some("check-artifact-type") => check_kind(args),
        Some("mcp") => mcp(args),
        Some("token") => token(args),
        // Orchard starts these itself.
        Some("guard-own") => return orchard_runner::guard::own::main(),
        Some("guard") => return orchard_runner::guard::main(&args.collect::<Vec<_>>()),
        Some("stand-in") => return orchard_runner::stand_in::main(),
        Some(orchard_runner::limits::LIMITED) => {
            return orchard_runner::limits::main(&args.collect::<Vec<_>>());
        }
        Some("room") => return orchard_runner::in_room::main(&args.collect::<Vec<_>>()),
        Some("leash") => return orchard_runner::leash::main(&args.collect::<Vec<_>>()),
        Some(word) if asks_for_help(word) => {
            println!("{}", usage());
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("orchard {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(Stop::Usage("Say what to do.".into())),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => {
            eprintln!("{stop}");
            ExitCode::from(if matches!(stop, Stop::Usage(_)) { 2 } else { 1 })
        }
    }
}

enum Stop {
    Usage(String),
    Failed(String),
    /// About a link alone. Orchard itself may run.
    NoLink(String),
    /// About an account alone.
    Account(String),
    NotBack(String),
    /// Why, and the command that ends it.
    HalfBack(String, String),
    /// About a bundle alone. Orchard itself can run.
    Misfit(String),
    /// About an artifact type alone.
    KindMisfit(Vec<Misfit>),
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(why) => write!(f, "{why}\n\n{}", usage()),
            Self::Failed(why) => write!(f, "Orchard cannot run. {why}"),
            Self::NoLink(why) => write!(f, "There is no link. {why}"),
            Self::Account(why) => f.write_str(why),
            Self::NotBack(why) => write!(f, "Orchard did not go back. {why}"),
            Self::HalfBack(why, again) => write!(
                f,
                "Going back has begun and is not finished. {why} Remove the cause and run this \
                 again: {again}"
            ),
            Self::Misfit(why) => write!(f, "The bundle does not fit. {why}"),
            Self::KindMisfit(all) => {
                f.write_str("The artifact type does not fit.")?;
                let mut each = all.iter();
                each.try_for_each(|one| write!(f, "\n\n{}: {}", one.place, one.why))
            }
        }
    }
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

struct Serve {
    port: u16,
    data: Option<PathBuf>,
    web: Option<PathBuf>,
    print_link: bool,
    packs: Vec<PathBuf>,
    bundles: Vec<PathBuf>,
    demo: bool,
    /// Scripts for a stand-in, for tests.
    stand_in: Option<PathBuf>,
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Failed(refusal.message)
    }
}

impl Serve {
    fn from_args(mut args: impl Iterator<Item = String>) -> Result<Self, Stop> {
        let mut serve = Self {
            port: orchard_host::PORT,
            data: DataFolder::standard(),
            web: None,
            print_link: false,
            packs: vec![],
            bundles: vec![],
            demo: false,
            stand_in: None,
        };
        let mut keeps = false;
        while let Some(flag) = args.next() {
            let mut value = || {
                let missing = Stop::Usage(format!("{flag} needs a value."));
                args.next().ok_or(missing)
            };
            match flag.as_str() {
                "--port" => serve.port = port(&value()?)?,
                "--data" => {
                    keeps = true;
                    serve.data = Some(value()?.into());
                }
                "--packs" => serve.packs.push(value()?.into()),
                "--bundle" => serve.bundles.push(value()?.into()),
                "--runner" | "--room-proxy" => {
                    let why = format!(
                        "{flag} was for plugins, and Orchard starts agents only by itself now. Leave \
                         {flag} out, with what stands behind it."
                    );
                    return Err(Stop::Usage(why));
                }
                "--demo" => serve.demo = true,
                "--stand-in" => serve.stand_in = Some(value()?.into()),
                "--web" => serve.web = Some(value()?.into()),
                "--print-link" => serve.print_link = true,
                _ => return Err(unknown(&flag)),
            }
        }
        if serve.demo && (keeps || serve.stand_in.is_some()) {
            let why = "--demo has its own folder and agents, which are gone afterwards.";
            return Err(Stop::Usage(why.into()));
        }
        Ok(serve)
    }
}

/// Only its name is repeated. What stands behind that can be a password, and a service writes this
/// into a log.
fn unknown(flag: &str) -> Stop {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-';
    let name = flag.split(|c| !is_name(c)).next().unwrap_or_default();
    let hint = match flag.contains('=') {
        true => " A value follows its flag after a space, without `=`.",
        false => "",
    };
    Stop::Usage(match name.starts_with('-') {
        true => format!("Orchard does not know {name}.{hint}"),
        false => format!("There is a word too much.{hint}"),
    })
}

/// Browsers leave port 80 out of the address, and the Host compares the address exactly. The others
/// belong to pages that an agent wrote.
fn port(text: &str) -> Result<u16, Stop> {
    let port = text
        .parse()
        .ok()
        .filter(|port| *port != 80 && !PREVIEW_PORTS.contains(port));
    port.ok_or_else(|| Stop::Usage(format!("{text} is not a port Orchard can use.")))
}

/// Never lowers the limit. If the system refuses, Orchard runs with the one it has.
fn open_more_files() {
    let limit = getrlimit(Resource::Nofile);
    let most = limit.maximum.unwrap_or(u64::MAX).min(OPEN_FILES);
    if limit.current.is_some_and(|now| now < most) {
        let more = Rlimit {
            current: Some(most),
            ..limit
        };
        let _ = setrlimit(Resource::Nofile, more);
    }
}

fn serve(mut serve: Serve) -> Result<(), Stop> {
    orchard_runner::guard::own::install()?;
    open_more_files();
    let path = env::var("PATH").unwrap_or_default();
    let demo = serve.demo.then(|| Demo::new(&path)).transpose()?;
    if let Some(demo) = &demo {
        serve.data = Some(demo.data());
        serve.stand_in = Some(demo.scripts());
    }
    let place = serve.data.as_ref().ok_or_else(|| {
        Stop::Usage("There is no home folder, so say where to keep data with --data.".into())
    })?;
    let data = DataFolder::open(place)?;
    data.guards_programs()?;
    orchard_packs::guard_programs(
        orchard_runner::guard::own::named,
        orchard_runner::guard::own::spawn,
        orchard_runner::guard::own::force,
    );
    let runtime = tokio::runtime::Runtime::new()?;
    let outcome = runtime.block_on(host(&serve, &data, path, demo.as_ref()));
    runtime.shutdown_timeout(Duration::from_secs(1));
    match data.end_programs() {
        Ok(None) => {}
        Ok(Some(who)) => eprintln!(
            "Something that Orchard started has not ended yet ({who}). It was told to, and the next \
             start waits for it."
        ),
        Err(error) => eprintln!("{error}"),
    }
    data.keep_until_exit();
    outcome
}

async fn host(
    serve: &Serve,
    data: &DataFolder,
    path: String,
    demo: Option<&Demo>,
) -> Result<(), Stop> {
    let files = match &serve.web {
        Some(folder) => Files::read(folder),
        None => Files::standard(),
    };
    let key = data.host_key()?;
    data.forget_links();
    let owner = match demo {
        Some(_) => "Robin Hale".into(),
        None => env::var("USER").unwrap_or_else(|_| "Owner".into()),
    };
    let settings = Settings {
        port: serve.port,
        owner: owner.clone(),
        files: files?,
        limits: Limits::default(),
        key: key.clone(),
        demo: demo.is_some(),
    };
    let program = env::current_exe()?.canonicalize()?;
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2);
    let own = own_parts::beside(&program, built.unwrap_or_else(|| Path::new("/")));
    let (own, from_elsewhere) = own.map_err(Stop::Failed)?;
    let mut packs = vec![own.join("packs")];
    packs.extend_from_slice(&serve.packs);
    let options = Options {
        data: data.path().into(),
        program,
        packs,
        bundles: serve.bundles.clone(),
        own_pack: own.join("packs/orchard"),
        run_checks: own.join("extensions/run-checks"),
        own_kinds: demo.map_or_else(|| own.join("artifact-types"), Demo::own_kinds),
        path,
        stand_in: serve.stand_in.clone(),
        demo: demo.map(|demo| demo.folder().into()),
    };
    let stop = told_to_stop()?;
    let orchard = Orchard::open(options).await?;
    // This process holds the folder, so nothing of an earlier Host can write there any more.
    orchard.repair().await?;
    let host = Host::bind(settings, Arc::new(orchard.clone())).await?;
    orchard.begin(&host, key).await?;
    println!("Orchard runs at http://{}", own_name(host.port()));
    println!("{}", orchard.about_checks().await);
    let filled = match demo {
        Some(demo) => {
            println!(
                "This is a demo. Its projects are in {}",
                demo.folder().display()
            );
            Some(orchard.play_demo(demo, &owner))
        }
        None => {
            println!("It keeps its data in {}", data.path().display());
            None
        }
    };
    if let Some(told) = from_elsewhere {
        println!("{told}");
    }
    let by_command = data.accept_links(&host.door(), host.port());
    if let Err(error) = &by_command {
        eprintln!(
            "`orchard link` does not work until the next start, because Orchard cannot write into \
             its private folder: {error}"
        );
    }
    orchard.tell_attached();
    if serve.print_link || io::stdout().is_terminal() {
        let (door, port) = (host.door(), host.port());
        match filled {
            None => offer_links(door, port),
            // A half empty page would jump until its agents are done.
            Some(filled) => {
                println!(
                    "Its projects are being filled with work. The link comes in about half a minute."
                );
                tokio::spawn(async move {
                    let _ = filled.await;
                    offer_links(door, port);
                });
            }
        }
    } else {
        let own = Some(data.path()) != DataFolder::standard().as_deref();
        let own = own.then(|| format!(" --data {}", quoted(data.path())));
        let start = "Start Orchard in a terminal, or with --print-link if only you can read this.";
        let how = match by_command {
            Ok(true) => format!(
                "For a link, run this in a terminal: {} link{}",
                quoted(&env::current_exe()?),
                own.unwrap_or_default()
            ),
            Ok(false) => format!(
                "Its data is in a temporary folder, so `orchard link` gives none either. {start}"
            ),
            Err(_) => start.into(),
        };
        eprintln!(
            "The sign-in link is not shown, because this output is not a terminal and others may \
             read it. {how}"
        );
    }
    let answered = host
        .run(async {
            stop.await;
            data.forget_links();
            orchard.hurry();
        })
        .await;
    if !orchard.close(LAST_WORK).await || !answered {
        eprintln!(
            "Orchard stopped before everything in progress was finished. It looks after the rest \
             when it starts again."
        );
    }
    Ok(())
}

/// For a shell, as one word.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

/// Ready when someone presses Ctrl-C or closes the terminal, or the system asks Orchard to end.
#[cfg(unix)]
fn told_to_stop() -> io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
            _ = hangup.recv() => {}
        }
    })
}

#[cfg(not(unix))]
fn told_to_stop() -> io::Result<impl Future<Output = ()>> {
    Ok(async {
        let _ = tokio::signal::ctrl_c().await;
    })
}

/// Shows a link now and another one for each Enter. Nothing else ever contains a code.
fn offer_links(door: Arc<Door>, port: u16) {
    show_link(&door, port);
    let mut wrong = door.wrong_codes();
    tokio::spawn(async move {
        let mut tell_at = 5;
        while wrong.changed().await.is_ok() {
            let count = *wrong.borrow_and_update();
            if count >= tell_at {
                tell_at = count * 10;
                println!(
                    "\nOrchard got {count} wrong sign-in codes. Your link still works. If this was \
                     not you, another program on this computer is trying."
                );
            }
        }
    });
    std::thread::spawn(move || {
        for _ in io::stdin().lock().lines().map_while(Result::ok) {
            show_link(&door, port);
        }
    });
}

fn show_link(door: &Door, port: u16) {
    print_link(port, &door.new_code());
    println!("It works once, for 10 minutes. Press Enter for a new link.");
}

fn print_link(port: u16, code: &str) {
    println!("\nSign in: http://{}/#code={code}", own_name(port));
}

fn another_link(mut args: impl Iterator<Item = String>) -> Result<(), Stop> {
    let mut data = DataFolder::standard();
    let mut may_show = io::stdout().is_terminal();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--data" => {
                let missing = || Stop::Usage("--data needs a value.".into());
                data = Some(args.next().ok_or_else(missing)?.into());
            }
            "--print-link" => may_show = true,
            _ => return Err(unknown(&flag)),
        }
    }
    let data = data.ok_or_else(|| Stop::Usage("There is no home folder, so say --data.".into()))?;
    if !may_show {
        return Err(Stop::NoLink(
            "This output is not a terminal, and whoever reads it could sign in. With ssh, add -t. \
             If only you can read it, add --print-link."
                .into(),
        ));
    }
    let (port, code) = link::ask(&data).map_err(|error| Stop::NoLink(error.to_string()))?;
    print_link(port, &code);
    println!("It works once, for 10 minutes.");
    Ok(())
}

/// Only with a copy that the owner names, here or before.
fn go_back(mut args: impl Iterator<Item = String>) -> Result<(), Stop> {
    let mut data = DataFolder::standard();
    let (mut number, mut runs_may_go_on) = (None, false);
    while let Some(word) = args.next() {
        match word.as_str() {
            "--data" => {
                let missing = || Stop::Usage("--data needs a value.".into());
                data = Some(args.next().ok_or_else(missing)?.into());
            }
            RUNS_MAY_GO_ON => runs_may_go_on = true,
            _ if word.starts_with('-') || number.is_some() => {
                return Err(Stop::Usage(format!("Orchard does not know {word} here.")));
            }
            _ => {
                let why = format!("{word} is no number of a copy.");
                number = Some(word.parse().map_err(|_| Stop::Usage(why))?);
            }
        }
    }
    let data = data.ok_or_else(|| Stop::Usage("There is no home folder, so say --data.".into()))?;
    let not_back = |refusal: Refusal| Stop::NotBack(refusal.message);
    let there = GoBack::open(&data).map_err(not_back)?;
    let again = go_back::command(&env::current_exe()?, there.data());
    let runtime = tokio::runtime::Runtime::new()?;
    if there.is_half_done() {
        println!("It broke off before. Orchard ends that now.");
    } else {
        say_what_is_astray(&runtime.block_on(there.missing()));
        let copies = runtime.block_on(there.copies()).map_err(not_back)?;
        if copies.is_empty() {
            let why = "There is no copy from before an upgrade of this data.";
            return Err(Stop::NotBack(why.into()));
        }
        let all_the_same = match number {
            Some(number) => format!("{again} {number} {RUNS_MAY_GO_ON}"),
            None => format!("{again} {RUNS_MAY_GO_ON}"),
        };
        let runs = runtime.block_on(there.may_go_on());
        say_what_runs(runs, runs_may_go_on, &all_the_same)?;
        println!(
            "Copies from before an upgrade of the data in {}:",
            there.data().display()
        );
        for copy in &copies {
            println!("  {:<4} made {}", copy.number, copy.made);
        }
        let Some(number) = which_copy(&copies, number)? else {
            println!("Nothing was changed.");
            return Ok(());
        };
        runtime.block_on(there.decide(number)).map_err(not_back)?;
    }
    let half = |refusal: Refusal| Stop::HalfBack(refusal.message, again.clone());
    let (newer, astray) = runtime.block_on(there.finish()).map_err(half)?;
    println!("Your data is as it was before that upgrade.");
    say_what_is_astray(&astray);
    println!(
        "What came after it is in {}. Nothing else has what the runs of the newer Orchard saved or left \
         there, so keep it as long as you may need any of that.\n\
         Now go back to the older Orchard, because this one would change the data again: `git \
         reflog` in its folder shows which commit you had. Check that one out, build it and start \
         it.\n\
         {AGREE_AGAIN}",
        newer.display()
    );
    io::stdout().flush()?;
    runtime.block_on(there.end()).map_err(half)?;
    Ok(())
}

/// Before anything that an owner can take for leave to clean up.
fn say_what_is_astray(astray: &[Astray]) {
    if astray.is_empty() {
        return;
    }
    for one in astray {
        println!("{one}");
    }
    println!("Remove no folder named above, and none around it, before you have that work.");
}

const AGREE_AGAIN: &str = "\
Nothing that you allowed to happen by itself goes along, because only the newer data knows what you \
took back since. The older Orchard asks you again, as far as it has these:
  - work that starts by itself, with its next tries
  - the rules for what happens without asking you, and who accepts a result
  - a Lead that starts by itself
  - accounts that start work by themselves, and their budget
  - people whose comments go to an agent
  - artifact types, with what you set differently there, and plugins with their accounts
  - connected tools: connect each of them again
  - flags that open step by step. Whoever has one keeps it, and nobody watches its numbers or turns it off \
until you say yes to it again. Look at each open flag now
Checks that still waited do not run. Accepted work whose branch is not in your repository yet is \
open again, with the phases after it, if you opened it again, dropped it or put its project away \
since, or if the newer data cannot be read.
All else is as it was then. A project that you paused or put away since is not, and an account that \
you removed since is there again. Look at these before you start work.";

/// Two agents would work on the same phase if one of the newer Orchard's still did.
fn say_what_runs(
    runs: Option<Vec<String>>,
    may_go_on: bool,
    all_the_same: &str,
) -> Result<(), Stop> {
    let (which, advice) = match runs {
        Some(runs) if runs.is_empty() => return Ok(()),
        Some(runs) => (
            format!(
                "These runs may still work, and the older Orchard will not know that:\n  {}",
                runs.join("\n  ")
            ),
            "Start the newer Orchard once, so that it ends them, and stop it again. One that waits \
             for room on the disk goes on waiting there, so stop that one yourself. If its Agents \
             and plans page asks you to look for an agent, do that first. If the newer Orchard cannot do that any more, end their agents yourself. Until then, \
             start no older program with this data: one that can still read it can count such a run as \
             stopped, and start a second agent beside the first.",
        ),
        None => (
            "Nobody can read in this data which runs may still work, and the older Orchard will \
             not know them."
                .into(),
            "Look for agents that still work, and end them yourself.",
        ),
    };
    if may_go_on {
        println!("{which}\nA phase can get a second agent beside one that still works.");
        return Ok(());
    }
    Err(Stop::NotBack(format!(
        "Nothing was changed. {which}\n{advice} Then this goes back all the same: {all_the_same}"
    )))
}

/// Says what going back means, and asks. `None` if the owner leaves everything as it is.
fn which_copy(copies: &[Kept], number: Option<i64>) -> Result<Option<i64>, Stop> {
    let is_there = |number: &i64| copies.iter().any(|copy| copy.number == *number);
    if let Some(number) = number.filter(|number| !is_there(number)) {
        let why = format!("There is no copy {number}, so nothing was changed.");
        return Err(Stop::NotBack(why));
    }
    println!(
        "What you did after that goes into a folder of its own, and the older Orchard does not \
         know it.\n\
         {AGREE_AGAIN}"
    );
    let ask = |what: &str| {
        print!("{what}, or nothing to leave everything as it is: ");
        io::stdout().flush()?;
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        Ok::<_, Stop>(line.trim().to_owned())
    };
    match number {
        // Whoever wrote it into a script has nobody to ask.
        Some(number) if !io::stdin().is_terminal() => Ok(Some(number)),
        Some(number) => {
            let typed = ask(&format!("Type yes to go back to {number}"))?;
            Ok((typed == "yes").then_some(number))
        }
        None => {
            let typed = ask("Type the number of the copy to go back to")?;
            Ok(typed.parse().ok().filter(is_there))
        }
    }
}

/// Orchard runs the command of such an account as the owner, so a person says yes to it.
fn account(args: impl Iterator<Item = String>) -> Result<(), Stop> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        let why = "`orchard account` asks you before it saves, so run it in a terminal.";
        return Err(Stop::Account(why.into()));
    }
    let (mut answers, mut out) = (io::stdin().lock(), io::stdout().lock());
    let standard = DataFolder::standard();
    let told = by_use::run(
        args,
        standard.as_deref(),
        by_use::Setup::of,
        |server| orchard_runner::Reach::within(Duration::from_secs(10), server),
        orchard_runner::told_to_stop,
        &mut answers,
        &mut out,
    );
    told.map_err(|told| match told {
        by_use::Told::Usage(why) => Stop::Usage(why),
        by_use::Told::Failed(why) => Stop::Account(why),
    })
}

/// The same rules as at the start, for the tests of a private repository.
fn check_bundle(mut args: impl Iterator<Item = String>) -> Result<(), Stop> {
    let (Some(folder), None) = (args.next(), args.next()) else {
        return Err(Stop::Usage(
            "`orchard check-bundle` needs the folder of one bundle.".into(),
        ));
    };
    let bundle =
        orchard_packs::load_bundle(folder.as_ref()).map_err(|refused| Stop::Misfit(refused.why))?;
    println!("{} {} fits this Orchard.", bundle.name, bundle.version);
    Ok(())
}

fn check_kind(mut args: impl Iterator<Item = String>) -> Result<(), Stop> {
    let (Some(folder), None) = (args.next(), args.next()) else {
        let why = "`orchard check-artifact-type` needs the folder of one artifact type.";
        return Err(Stop::Usage(why.into()));
    };
    let mut number = [0; 8];
    getrandom::fill(&mut number).map_err(|error| Stop::Failed(error.to_string()))?;
    let source = std::path::Path::new(&folder);
    if source.join("kind.json").exists() {
        eprintln!("Rename kind.json to artifact-type.json.");
    }
    if source.parent().is_some_and(|root| root.ends_with("kinds")) {
        eprintln!("Move this folder from kinds to artifact-types.");
    }
    let name = format!("orchard-artifact-type-{:016x}", u64::from_ne_bytes(number));
    let work = env::temp_dir().join(name);
    let mut private = std::fs::DirBuilder::new();
    private.mode(0o700).create(&work)?;
    let path = env::var("PATH").unwrap_or_default();
    let checked = check_kind_of_artifact(folder.as_ref(), &work, &path);
    std::fs::remove_dir_all(&work)?;
    let fits = checked.map_err(Stop::KindMisfit)?;
    let (kind, cases, steps) = (fits.kind, fits.cases, fits.steps);
    println!(
        "{} {} fits this Orchard. Its {steps} recorded steps in {cases} cases say the same as its \
         program.",
        kind.name, kind.version
    );
    println!("It says that it reaches this, and Orchard cannot see more than that:");
    for one in &kind.reaches {
        println!("- {one}");
    }
    Ok(())
}

fn run_file(command: &str, mut args: impl Iterator<Item = String>) -> Result<RunFile, Stop> {
    let (Some("--run"), Some(path), None) = (args.next().as_deref(), args.next(), args.next())
    else {
        return Err(Stop::Usage(format!(
            "`orchard {command}` needs --run and the file of the run."
        )));
    };
    RunFile::read(path.as_ref())
        .map_err(|error| Stop::Failed(format!("The run file {path} cannot be used: {error}")))
}

/// Whoever reads the output takes all of it for the token.
fn token(args: impl Iterator<Item = String>) -> Result<(), Stop> {
    let run = run_file("token", args)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let token = runtime.block_on(by_use::token_of(run));
    println!("{}", token.map_err(Stop::Account)?);
    Ok(())
}

fn mcp(args: impl Iterator<Item = String>) -> Result<(), Stop> {
    let mut args = args.peekable();
    let speaks = match args.next_if(|word| word == "--reader") {
        Some(_) => match (args.next(), args.next()) {
            // The file is read with every call, so its model can hear what is wrong with it.
            (Some(file), None) => Speaks::Reader(file.into()),
            _ => {
                let why = "`orchard mcp --reader` needs one file, as Orchard's page shows it.";
                return Err(Stop::Usage(why.into()));
            }
        },
        None => Speaks::Run(run_file("mcp", args)?),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let outcome = runtime.block_on(bridge::run(speaks));
    // Reading standard input cannot be interrupted, so do not wait for it.
    runtime.shutdown_background();
    Ok(outcome?)
}
