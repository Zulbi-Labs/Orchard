use std::{
    borrow::Cow,
    io::{ErrorKind, Read, Write},
    os::{
        fd::{AsFd, BorrowedFd},
        unix::process::ExitStatusExt,
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
    process::{Pid, Signal, test_kill_process_group},
};
use serde::{Deserialize, Serialize};

#[cfg(not(target_os = "linux"))]
use crate::hidden::Traces;
use crate::{
    adapter::{
        Answered, Became, CommandState, Ending, Exit, Failure, Heard, LineKind, LogLine,
        OwnerWords, Reader, Steered, Stream,
    },
    error::{Result, failed},
    group::{Recorded, Stopped, Table, Tree, has_ended, is_stopped, spawning},
    guard::agent_ended,
    mouth::Mouth,
    room::{Fits, Room},
    step::short,
    text::plain,
};

/// A longer line of output is skipped, and the log says so.
const LONGEST_LINE: usize = 16 * 1024 * 1024;
/// How often at most it is said that the tool still writes something.
const SIGNS: Duration = Duration::from_secs(5);
pub(crate) const LONGEST_TEXT: usize = 4_000;
const TICK: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 50_000_000,
};
/// How often to look for processes that leave the group.
const LOOK: Duration = Duration::from_secs(2);
/// Once the agent has ended, output is read until none arrives for this long. Something that got
/// away could hold it open and keep writing, so there is an end to that too.
const QUIET: Duration = Duration::from_secs(1);
const DRAIN: Duration = Duration::from_secs(30);
const LEFTOVER_GRACE: Duration = Duration::from_secs(2);
/// How long a guard may take to end what an agent left. The run counts as over then, and the Host
/// says that something still runs.
const OVERDUE: Duration = Duration::from_secs(10);
/// How many looks in a row may find that somebody made the guard stand still.
const STARVED: u32 = 3;

/// The environment is exactly what is listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub folder: PathBuf,
    /// A file to read as input. Without one there is no input.
    pub stdin: Option<PathBuf>,
    /// `stdin` is a named pipe, see `RunFolder::pipe`. The Host writes to it as long as the
    /// tool works, and its end is the end of the input.
    #[serde(default)]
    pub talks: bool,
}

/// How to run [`crate::guard::main`], such as `orchard guard`. The path of its record is added.
/// It must soon lead a group of its own, as that one does.
#[derive(Debug, Clone)]
pub struct GuardCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug)]
pub enum Event {
    Line(LogLine),
    /// The tool wrote something, also if none of it becomes a line or the log is full.
    Sign,
    Answered(Answered),
    /// The tool keeps what this agent says and hears under this ID.
    Conversation(String),
    /// The model that the tool asks for, as it said itself.
    AsksFor(String),
    /// Orchard's own tools gave the agent this, and its tool printed it.
    Heard(Heard),
    /// What became of the owner's words that went to the agent at work, see [`Run::steer`].
    Steered(Steered),
    /// The tool made room in the conversation, so the agent may have lost anything of it.
    Shortened,
    /// Always the last event, and always sent.
    Ended(Ended),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub usage: crate::Usage,
    pub ending: Ending,
    /// It ended by itself, and it is certain that no model answered: everything that it wrote arrived
    /// here, and says so.
    pub did_nothing: bool,
    pub stopped: Stopped,
}

/// How long a guard may take until it leads its own group, also on a busy computer.
const LEADS: Duration = Duration::from_secs(10);

/// Waits until this child leads a group of its own. False if it ended before or takes too long.
fn leads(child: u32) -> bool {
    let end = Instant::now() + LEADS;
    let id = Pid::from_raw(child.cast_signed());
    loop {
        // Its number is still its own, so nobody else can lead a group with it.
        if id.is_some_and(|id| test_kill_process_group(id).is_ok()) {
            return true;
        }
        if has_ended(child).unwrap_or(true) || Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(1));
    }
}

/// A guard that has started nothing yet. Dropping this ends it.
pub struct Waiting {
    shared: Arc<Shared>,
    /// `None` once the watcher has them.
    guard: Option<(Child, ChildStdin)>,
    recorded: Recorded,
    record: PathBuf,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some((mut child, stdin)) = self.guard.take() {
            // Without go it ends by itself. This is quicker, and nothing was started yet.
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Waiting {
    /// `record` is where the guard writes down that something may still run, such as
    /// [`crate::RunFolder::guard_record`].
    pub fn start(guard: &GuardCommand, record: &Path) -> Result<Self> {
        let mut command = Command::new(&guard.program);
        command
            .args(&guard.args)
            .arg(record)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = spawning(&mut command)?;
        let group = child.id();
        // Until then its group is that of the Host, and nobody may end that one.
        let started = if leads(group) {
            Table::read().map(|t| t.started(group).map(str::to_owned))
        } else {
            Ok(None)
        };
        match (child.stdin.take(), started) {
            (Some(stdin), Ok(Some(started))) => {
                let recorded = Recorded { group, started };
                #[cfg(target_os = "linux")]
                crate::below::remember_guard(&recorded);
                Ok(Self {
                    shared: Arc::default(),
                    guard: Some((child, stdin)),
                    recorded,
                    record: record.to_owned(),
                })
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                failed("The guard process did not start")
            }
        }
    }

    /// Store this before calling [`Waiting::go`].
    pub fn recorded(&self) -> &Recorded {
        &self.recorded
    }

    /// Register this before releasing the guard. The first call can arrive as soon as it starts.
    pub fn command_reports(&self) -> CommandReports {
        CommandReports(self.shared.clone())
    }

    /// Starts the program. Events arrive until [`Event::Ended`].
    pub fn go(
        mut self,
        launch: &Launch,
        reader: Box<dyn Reader>,
    ) -> Result<(Run, Receiver<Event>)> {
        let mut line = serde_json::to_vec(launch)
            .or_else(|_| failed("Every path and argument must be plain text"))?;
        line.push(b'\n');
        // Before the guard looks for it. Without anybody who writes there the input has ended.
        let way_in = launch.stdin.as_ref().filter(|_| launch.talks);
        let mouth = way_in.map(|path| Mouth::open(path)).transpose()?;
        let Some((child, mut stdin)) = self.guard.take() else {
            return failed("The guard has started something already");
        };
        if let Err(error) = stdin.write_all(&line) {
            self.guard = Some((child, stdin));
            return Err(error.into());
        }
        let (events, received) = channel();
        let shared = self.shared.clone();
        lock(&shared.state).listens = mouth.is_some();
        let run = Run {
            shared: Arc::clone(&shared),
            recorded: self.recorded.clone(),
        };
        let watcher = Watcher {
            tree: Tree::new(self.recorded.group),
            recorded: self.recorded.clone(),
            record: self.record.clone(),
            child,
            stdin,
            mouth,
            log: Log::new(reader, events, launch.folder.clone()),
            shared,
            #[cfg(not(target_os = "linux"))]
            traces: Traces {
                folder: launch.folder.clone(),
                scratch: temporary(launch),
            },
        };
        thread::spawn(move || watcher.watch());
        Ok((run, received))
    }
}

/// A started agent. Dropping this asks it to stop.
pub struct Run {
    shared: Arc<Shared>,
    recorded: Recorded,
}

#[derive(Default)]
struct Shared {
    state: Mutex<Progress>,
    changed: Condvar,
}

#[derive(Default)]
struct Progress {
    requested: u64,
    checked: u64,
    commands: CommandState,
    stop: Option<Duration>,
    ended: Option<Stopped>,
    /// Whether words still get to the tool.
    listens: bool,
    words: Vec<OwnerWords>,
}

/// A way to ask the reader without keeping the process alive.
#[derive(Clone)]
pub struct CommandReports(Arc<Shared>);

impl CommandReports {
    /// Wait for the reader to catch up with stdout *after* the hand-in arrived.
    pub fn check(&self, timeout: Duration) -> CommandState {
        let mut state = lock(&self.0.state);
        state.requested += 1;
        let ticket = state.requested;
        let (state, _) = self
            .0
            .changed
            .wait_timeout_while(state, timeout, |state| {
                state.checked < ticket && state.ended.is_none()
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.checked >= ticket || state.ended.is_some() {
            state.commands
        } else {
            CommandState::Pending
        }
    }
}

impl Progress {
    fn takes(&self) -> bool {
        self.listens && self.stop.is_none() && self.ended.is_none()
    }
}

impl Run {
    pub fn recorded(&self) -> &Recorded {
        &self.recorded
    }

    /// Gives the owner's words to the agent at work. False if this run takes none, or none any more: then
    /// nothing of them went out. Otherwise [`Event::Steered`] says what became of them. If the run ends
    /// before that, nobody knows.
    pub fn steer(&self, words: OwnerWords) -> bool {
        let mut state = lock(&self.shared.state);
        let takes = state.takes();
        if takes {
            state.words.push(words);
        }
        takes
    }

    /// Whether [`Run::steer`] would take words now. An agent can go on for a while after it hears nothing more.
    pub fn takes_words(&self) -> bool {
        lock(&self.shared.state).takes()
    }

    /// Forces it after `grace`. Only a confirmed stop means that nothing of the group is left.
    pub fn stop(&self, grace: Duration) -> Stopped {
        let mut state = self.ask(grace);
        loop {
            if let Some(stopped) = &state.ended {
                return stopped.clone();
            }
            let waited = self.shared.changed.wait(state);
            state = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn ask(&self, grace: Duration) -> std::sync::MutexGuard<'_, Progress> {
        let mut state = lock(&self.shared.state);
        state.stop.get_or_insert(grace);
        state
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        drop(self.ask(Duration::from_secs(5)));
    }
}

fn lock(state: &Mutex<Progress>) -> std::sync::MutexGuard<'_, Progress> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One thread reads, waits and stops, so these cannot get in each other's way.
struct Watcher {
    child: Child,
    /// Held open: the guard takes its end as the end of the Host.
    #[cfg_attr(not(target_os = "linux"), expect(dead_code))]
    stdin: ChildStdin,
    /// `None` if nothing is said to this tool while it works, or nothing any more.
    mouth: Option<Mouth>,
    recorded: Recorded,
    record: PathBuf,
    tree: Tree,
    log: Log,
    shared: Arc<Shared>,
    #[cfg(not(target_os = "linux"))]
    traces: Traces,
}

#[cfg(not(target_os = "linux"))]
fn temporary(launch: &Launch) -> Option<PathBuf> {
    let mut env = launch.env.iter();
    let one = env.find(|(name, _)| name == "TMPDIR")?;
    Some(PathBuf::from(&one.1))
}

impl Watcher {
    fn watch(mut self) {
        let mut out = Pipe::new(self.child.stdout.take(), Stream::Out);
        let mut err = Pipe::new(self.child.stderr.take(), Stream::Err);
        let mut looked = Instant::now();
        let guard = self.child.id();
        let mut stood_still = 0;
        let mut ended = false;
        let mut asked = None;
        let mut agent: Option<(u8, Instant)> = None;
        let overdue = |agent: Option<(u8, Instant)>| {
            agent.is_some_and(|(_, ended): (u8, Instant)| ended.elapsed() >= OVERDUE)
        };
        while !ended
            && asked.is_none()
            && !self.log.overrun
            && !overdue(agent)
            && stood_still < STARVED
        {
            self.talk();
            pump(&mut out, &mut err, &mut self.log);
            self.log.besides(false);
            if looked.elapsed() >= LOOK {
                // Missing one look only delays noticing a process that left the group. On Linux the
                // guard finds those itself, but if it is killed, only what was seen here before
                // surely belongs to the run.
                let _ = self.tree.look();
                // An agent can stop its guard, which could then never tell that the agent ended.
                stood_still = if is_stopped(guard) {
                    stood_still + 1
                } else {
                    0
                };
                self.recorded.guard().signal(Signal::CONT);
                let ended = || agent_ended(&self.record).map(|code| (code, Instant::now()));
                agent = agent.or_else(ended);
                looked = Instant::now();
            }
            // If nobody knows, the stop below says so.
            ended = has_ended(guard).unwrap_or(true);
            let mut state = lock(&self.shared.state);
            asked = state.stop;
            // Hold the same lock as check: every request we answer predates this empty pipe.
            if state.requested != state.checked && out.caught_up() {
                let commands = self.log.reader.command_state();
                if commands != CommandState::Pending {
                    state.commands = commands;
                    state.checked = state.requested;
                    self.shared.changed.notify_all();
                }
            }
        }
        // Whoever asks from now on hears that nothing goes out any more.
        self.hears_no_more();
        // Whatever the agent left running goes too, so the next worker has the folder alone.
        let stopped = self.stop(asked.unwrap_or(LEFTOVER_GRACE), &mut out, &mut err);
        // Only now, because until then nobody else can get its number.
        let exit = self.child.try_wait().ok().flatten();
        let began = Instant::now();
        let mut last = began;
        while !(out.done() && err.done()) && last.elapsed() < QUIET && began.elapsed() < DRAIN {
            if pump(&mut out, &mut err, &mut self.log) {
                last = Instant::now();
            }
        }
        out.finish(&mut self.log);
        err.finish(&mut self.log);
        self.log.steered();
        self.log.besides(true);

        let exit = Exit {
            code: match exit {
                Some(exit) => exit.code(),
                None => agent.map(|(code, _)| code.into()),
            },
            signal: exit.and_then(|e| e.signal()),
        };
        // After a signal its last words may be missing. The guard tells of one by a code above 128.
        let did_nothing = asked.is_none()
            && !self.log.overrun
            && stood_still < STARVED
            && heard_all(&out, &err, &self.log)
            && exit.code.is_some_and(|code| code <= 128)
            && self.log.reader.did_nothing();
        let ending = match asked {
            _ if self.log.overrun => Ending::Failed {
                failure: Failure::Unknown,
                sure: false,
                detail: "It sent out more than the log can hold, so Orchard stopped it".into(),
            },
            // The tool can have said so right before the stop. Whoever starts next has to know of the limit.
            Some(_) => {
                let named = self.log.reader.limit();
                match self.log.reader.end(exit) {
                    limit @ Ending::Failed {
                        failure: Failure::UsageLimit { .. },
                        ..
                    } => limit,
                    _ => named.unwrap_or(Ending::Stopped),
                }
            }
            None => self.log.reader.end(exit),
        };
        {
            let mut state = lock(&self.shared.state);
            state.commands = self.log.reader.command_state();
            state.ended = Some(stopped.clone());
        }
        self.shared.changed.notify_all();
        self.log.send(Event::Ended(Ended {
            usage: self.log.reader.usage(),
            ending,
            did_nothing,
            stopped,
        }));
        let Self { mut child, log, .. } = self;
        drop(log);
        // A guard that is not done yet ends later, and only its Host can collect it.
        let _ = child.wait();
    }

    /// What was not passed on yet surely never gets there.
    fn hears_no_more(&mut self) {
        let mut state = lock(&self.shared.state);
        state.listens = false;
        for OwnerWords { id, .. } in std::mem::take(&mut state.words) {
            let why = "The agent ended before they went out".into();
            let became = Became::Refused(why);
            self.log.send(Event::Steered(Steered { id, became }));
        }
        drop(state);
        self.mouth = None;
    }

    /// Says to the tool what its reader wants to say, and the owner's words. Never waits for the tool.
    fn talk(&mut self) {
        let Some(mouth) = &mut self.mouth else { return };
        let mut state = lock(&self.shared.state);
        for words in std::mem::take(&mut state.words) {
            self.log.reader.steer(words);
        }
        mouth.say(&self.log.reader.says());
        let is_over = self.log.reader.has_said_all() && mouth.is_done() || mouth.is_broken;
        if is_over {
            // Together with the look at the words, so that none is taken that nobody passes on.
            state.listens = false;
            self.mouth = None;
        }
        drop(state);
        self.log.steered();
    }

    fn stop(&mut self, grace: Duration, out: &mut Pipe, err: &mut Pipe) -> Stopped {
        let log = &mut self.log;
        // Reading goes on meanwhile: a program can hang on a full pipe while it tries to end.
        let mut read = || {
            pump(out, err, log);
        };
        #[cfg(target_os = "linux")]
        let stopped = {
            let guard = self.child.id();
            // Fails if the guard has just ended, which shows below.
            let _ = self
                .stdin
                .write_all(format!("{}\n", grace.as_millis()).as_bytes());
            let ended = || has_ended(guard);
            let stop = |read: &mut dyn FnMut()| self.tree.stop(grace, read);
            crate::below::finish(&self.recorded, &self.record, grace, &mut read, ended, stop)
        };
        #[cfg(not(target_os = "linux"))]
        let stopped = match self.tree.stop(grace, &mut read) {
            Ok(stopped) if stopped.confirmed => {
                let (tree, unsure) = (&mut self.tree, &mut vec![]);
                let (stopped, near) = (self.traces).stop(tree, &self.recorded, unsure, &mut read);
                if let Some(near) = near {
                    self.log.warn(&near);
                }
                stopped
            }
            stopped => stopped,
        };
        stopped.unwrap_or_else(|_| Stopped {
            confirmed: false,
            left: vec![self.recorded.group],
            known: self.tree.outside(),
        })
    }
}

/// Nothing was dropped, and nothing can still be in a pipe.
fn heard_all(out: &Pipe, err: &Pipe, log: &Log) -> bool {
    out.done() && err.done() && !log.lost
}

/// Waits a moment for output and takes what is there, without ever blocking on one pipe.
/// Returns whether there was any.
fn pump(out: &mut Pipe, err: &mut Pipe, log: &mut Log) -> bool {
    let ready = {
        let fds = [out.fd(), err.fd()];
        let mut polled: Vec<PollFd<'_>> = fds
            .iter()
            .flatten()
            .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN))
            .collect();
        if polled.is_empty() {
            thread::sleep(Duration::from_millis(50));
        }
        match poll(&mut polled, Some(&TICK)) {
            Ok(_) | Err(Errno::INTR) => {}
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
        let mut flags = polled.iter().map(|p| !p.revents().is_empty());
        fds.map(|fd| fd.is_some() && flags.next().unwrap_or(false))
    };
    for (pipe, ready) in [out, err].into_iter().zip(ready) {
        if ready {
            pipe.read(log);
        }
    }
    ready.contains(&true)
}

struct Pipe {
    from: Option<Source>,
    stream: Stream,
    line: Vec<u8>,
    skipped: usize,
}

enum Source {
    Out(std::process::ChildStdout),
    Err(std::process::ChildStderr),
}

impl Pipe {
    fn new(from: Option<impl Into<Source>>, stream: Stream) -> Self {
        Self {
            from: from.map(Into::into),
            stream,
            line: Vec::new(),
            skipped: 0,
        }
    }

    fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.from.as_ref().map(|from| match from {
            Source::Out(out) => out.as_fd(),
            Source::Err(err) => err.as_fd(),
        })
    }

    fn done(&self) -> bool {
        self.from.is_none()
    }

    fn caught_up(&self) -> bool {
        if !self.line.is_empty() || self.skipped != 0 {
            return false;
        }
        let Some(fd) = self.fd() else { return true };
        let mut fds = [PollFd::from_borrowed_fd(fd, PollFlags::IN)];
        poll(&mut fds, Some(&Timespec::default())) == Ok(0)
    }

    fn read(&mut self, log: &mut Log) {
        let mut buffer = [0; 64 * 1024];
        let read = match &mut self.from {
            Some(Source::Out(out)) => out.read(&mut buffer),
            Some(Source::Err(err)) => err.read(&mut buffer),
            None => return,
        };
        match read {
            Ok(0) => self.from = None,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => {
                log.lost = true;
                self.from = None;
            }
            Ok(n) => self.take(&buffer[..n], log),
        }
    }

    fn take(&mut self, mut bytes: &[u8], log: &mut Log) {
        while let Some(end) = bytes.iter().position(|b| *b == b'\n') {
            self.add(&bytes[..end]);
            self.finish(log);
            bytes = &bytes[end + 1..];
        }
        self.add(bytes);
    }

    fn add(&mut self, bytes: &[u8]) {
        if self.skipped > 0 || self.line.len() + bytes.len() > LONGEST_LINE {
            self.skipped += self.line.len() + bytes.len();
            self.line.clear();
        } else {
            self.line.extend_from_slice(bytes);
        }
    }

    fn finish(&mut self, log: &mut Log) {
        let line = std::mem::take(&mut self.line);
        match std::mem::take(&mut self.skipped) {
            0 if line.is_empty() => {}
            0 => log.read(self.stream, &line),
            n => {
                log.lost = true;
                if self.stream == Stream::Out {
                    log.reader.missed();
                }
                let skipped = format!("A line of {n} bytes was skipped");
                log.write(LineKind::Problem, &skipped);
            }
        }
    }
}

impl From<std::process::ChildStdout> for Source {
    fn from(out: std::process::ChildStdout) -> Self {
        Self::Out(out)
    }
}

impl From<std::process::ChildStderr> for Source {
    fn from(err: std::process::ChildStderr) -> Self {
        Self::Err(err)
    }
}

struct Log {
    reader: Box<dyn Reader>,
    events: Sender<Event>,
    /// The worker's own.
    folder: PathBuf,
    room: Room,
    overrun: bool,
    /// The reader never saw some of the output.
    lost: bool,
    signed: Option<Instant>,
}

/// Longer than any token that Orchard takes.
const LONGEST_WORD: usize = 20_000;

/// The part of a long text for one line, and the rest for the next ones. It ends between two words,
/// because the Host knows a token only by its beginning: the second half of one would stay
/// readable. A longer word than any token loses its end.
fn piece(text: &str) -> (Cow<'_, str>, &str) {
    let Some((most, _)) = text.char_indices().nth(LONGEST_TEXT) else {
        return (text.into(), "");
    };
    let begins = |(at, c): (usize, char)| at + c.len_utf8();
    let mut blanks = text[..most].char_indices().rev();
    if let Some(end) = blanks.find(|(_, c)| c.is_whitespace()).map(begins) {
        let (piece, rest) = text.split_at(end);
        return (piece.into(), rest);
    }
    let mut blanks = text.char_indices();
    let end = blanks.find(|(_, c)| c.is_whitespace()).map(begins);
    let (word, rest) = text.split_at(end.unwrap_or(text.len()));
    let piece = match word.char_indices().nth(LONGEST_WORD) {
        Some((most, _)) => format!("{}…", &word[..most]).into(),
        None => word.into(),
    };
    (piece, rest)
}

impl Log {
    fn new(reader: Box<dyn Reader>, events: Sender<Event>, folder: PathBuf) -> Self {
        Self {
            reader,
            events,
            folder,
            room: Room::default(),
            overrun: false,
            lost: false,
            signed: None,
        }
    }

    fn read(&mut self, stream: Stream, line: &[u8]) {
        if self.signed.is_none_or(|at| at.elapsed() >= SIGNS) {
            self.signed = Some(Instant::now());
            self.send(Event::Sign);
        }
        let lines = self.reader.line(stream, line);
        if let Some(answered) = self.reader.answered() {
            self.send(Event::Answered(answered));
        }
        if let Some(id) = self.reader.conversation() {
            self.send(Event::Conversation(id));
        }
        if let Some(model) = self.reader.asks_for() {
            self.send(Event::AsksFor(model));
        }
        for heard in lines.iter().filter_map(|line| self.reader.heard(line)) {
            self.send(Event::Heard(heard));
        }
        if self.reader.shortened() {
            self.send(Event::Shortened);
        }
        self.take(lines);
        self.steered();
    }

    fn steered(&mut self) {
        // Taken apart from the lines, because a refusal can come without any.
        for one in self.reader.steered() {
            self.send(Event::Steered(one));
        }
    }

    fn besides(&mut self, over: bool) {
        let lines = self.reader.besides(over);
        self.take(lines);
    }

    fn take(&mut self, lines: Vec<LogLine>) {
        for line in lines {
            if !line.always {
                let text = line.shown(&self.folder);
                self.put(LogLine { text, ..line });
            } else {
                let text = plain(line.text.as_bytes(), LONGEST_TEXT);
                match self.room.take(&text, true) {
                    Fits::Yes => self.send(Event::Line(LogLine { text, ..line })),
                    Fits::Last(said) => {
                        self.overrun = true;
                        self.send(Event::Line(said));
                    }
                    Fits::No => {}
                }
            }
        }
    }

    fn write(&mut self, kind: LineKind, text: &str) {
        self.put(LogLine::new(kind, text));
    }

    /// Orchard's own word about what the owner has to look at. A full log still takes it.
    #[cfg(not(target_os = "linux"))]
    fn warn(&mut self, text: &str) {
        let room = std::mem::take(&mut self.room);
        self.write(LineKind::Problem, text);
        self.room = room;
    }

    /// A long text goes on in the next line. That of a step is cut, because the step has all of it.
    fn put(&mut self, mut line: LogLine) {
        // The blanks at its end are of no use to a reader. Those between two parts of a text begin the second one.
        line.text.truncate(line.text.trim_end().len());
        if let Some(step) = &mut line.step {
            step.tidy(|path| short(path, &self.folder));
            let size = step.size();
            if !self.room.takes_step(size) {
                step.emptied();
            }
            line.text = plain(line.text.as_bytes(), LONGEST_TEXT);
            return self.fit(line);
        }
        let text = plain(line.text.as_bytes(), usize::MAX - 1);
        let mut rest = &*text;
        while !rest.is_empty() {
            let (piece, more) = piece(rest);
            self.fit(LogLine {
                text: piece.into(),
                goes_on: line.goes_on || rest.len() < text.len(),
                ..line.clone()
            });
            rest = more;
        }
    }

    fn fit(&mut self, line: LogLine) {
        if line.text.is_empty() {
            return;
        }
        match self.room.take(&line.text, false) {
            Fits::Yes => self.send(Event::Line(line)),
            Fits::Last(said) => self.send(Event::Line(said)),
            Fits::No => {}
        }
    }

    fn send(&self, event: Event) {
        // The Host may have stopped listening. The agent is watched all the same.
        let _ = self.events.send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::Exit;

    /// Knows no line of the tool, as with text that is not complete yet.
    struct Mute;

    impl Reader for Mute {
        fn line(&mut self, _: Stream, _: &[u8]) -> Vec<LogLine> {
            vec![]
        }
        fn end(&mut self, _: Exit) -> Ending {
            Ending::Finished
        }
    }

    #[test]
    fn a_long_text_is_cut_between_two_words_and_nothing_of_it_is_lost() {
        let word = "gewürzte-Äpfel ";
        let text = word.repeat(LONGEST_TEXT / word.chars().count() * 2);
        let (mut rest, mut pieces) = (text.as_str(), vec![]);
        while !rest.is_empty() {
            let (first, then) = piece(rest);
            assert!(first.chars().count() <= LONGEST_TEXT && first.ends_with(' '));
            pieces.push(first);
            rest = then;
        }
        assert!((2..=3).contains(&pieces.len()), "as few as can be");
        assert_eq!(pieces.concat(), text);
        // The Host finds a token only in one piece.
        let token = "t".repeat(16 * 1024);
        let said = format!("{} {token}\nIt failed.", "a".repeat(100));
        let (first, rest) = piece(&said);
        assert_eq!((first.len(), piece(rest).0.trim_end()), (101, &*token));
        let endless = format!("{} It failed.", "a".repeat(LONGEST_WORD + 5));
        let (first, rest) = piece(&endless);
        assert!(first.chars().count() == LONGEST_WORD + 1 && first.ends_with('…'));
        assert_eq!(rest, "It failed.");
    }

    #[test]
    fn a_line_keeps_the_blanks_at_its_beginning_and_loses_those_at_its_end() {
        let (send, events) = std::sync::mpsc::channel();
        let mut log = Log::new(Box::new(Mute), send, PathBuf::new());
        let mut told = |text: &str, goes_on| {
            log.put(LogLine {
                goes_on,
                ..LogLine::new(LineKind::Said, text)
            });
            let of = |event| match event {
                Event::Line(line) => Some(line.text),
                _ => None,
            };
            events.try_iter().filter_map(of).collect::<Vec<_>>()
        };
        assert_eq!(told("  gateway 403 \n", false), ["  gateway 403"]);
        assert_eq!(told("\n\nand more ", true), ["\n\nand more"]);
        assert_eq!(told(" \n", false), [""; 0]);
        assert_eq!(told(" \n", true), [""; 0]);
    }

    /// Whoever starts another agent has to know that nothing was missed.
    #[test]
    fn whatever_the_reader_never_saw_is_known_to_be_lost() {
        let pipe = |from: std::fs::File| {
            let from = std::process::ChildStdout::from(std::os::fd::OwnedFd::from(from));
            Pipe::new(Some(from), Stream::Out)
        };
        let after = |out: &mut Pipe, reads: usize| {
            let (send, _events) = std::sync::mpsc::channel();
            let mut log = Log::new(Box::new(Mute), send, PathBuf::new());
            let err = Pipe::new(None::<Source>, Stream::Err);
            (0..reads).for_each(|_| out.read(&mut log));
            out.finish(&mut log);
            heard_all(out, &err, &log)
        };
        let file = || {
            let mut file = tempfile::tempfile().unwrap();
            file.write_all(b"It failed.\n").unwrap();
            std::io::Seek::rewind(&mut file).unwrap();
            file
        };
        assert!(after(&mut pipe(file()), 2));
        assert!(!after(&mut pipe(file()), 1), "there may be more");
        // Nobody can read a folder.
        let folder = std::fs::File::open("/").unwrap();
        let mut broken = pipe(folder);
        assert!(!after(&mut broken, 2));
        assert!(broken.done());
        let mut long = pipe(file());
        long.add(&vec![b'x'; LONGEST_LINE + 1]);
        assert!(!after(&mut long, 2));
    }

    #[test]
    fn a_tool_gives_signs_without_a_line_and_with_a_full_log_but_not_too_many() {
        let (send, events) = std::sync::mpsc::channel();
        let mut log = Log::new(Box::new(Mute), send, PathBuf::new());
        log.room = Room::with(0, 0, true);
        let signs = |log: &mut Log| {
            log.read(Stream::Out, b"...");
            events
                .try_iter()
                .filter(|e| matches!(e, Event::Sign))
                .count()
        };
        assert_eq!(signs(&mut log), 1);
        assert_eq!(signs(&mut log), 0, "a moment later");
        log.signed = Instant::now().checked_sub(SIGNS);
        assert_eq!(signs(&mut log), 1);
    }
}
