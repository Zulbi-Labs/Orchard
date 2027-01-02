//! Runs a program of somebody else once: one text in, lines out. An extension and an artifact type both go this
//! way.

use std::{
    collections::VecDeque,
    ffi::OsString,
    fmt,
    io::{Read, Write},
    path::Path,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    ensure,
    group::{Group, by_place},
    is_unsafe,
};

const MOST_OUTPUT: usize = 4 * 1024 * 1024;
const LONGEST_LOG: usize = 64 * 1024;
const TICK: Duration = Duration::from_millis(20);
/// How long output may stay open after the whole group was stopped.
const GRACE: Duration = Duration::from_secs(2);

/// The run says nothing about any item, whatever it printed before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub why: Why,
    /// The end of what it wrote to standard error. Untrusted text.
    pub log: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    NotStarted(String),
    /// The caller ended it.
    Stopped,
    TimeLimit(Duration),
    TooMuchOutput,
    BadReport(String),
    Crashed(String),
    /// It ended well but left something out.
    Unfinished(String),
    /// Something it started left the group and still holds its output.
    LeftRunning,
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted(why) => write!(f, "It could not start: {why}."),
            Self::Stopped => write!(f, "It was stopped before it finished."),
            Self::TimeLimit(limit) => write!(f, "It ran longer than {} seconds.", limit.as_secs()),
            Self::TooMuchOutput => write!(f, "It printed more than {MOST_OUTPUT} bytes."),
            Self::BadReport(why) => write!(f, "It said something that Orchard refuses: {why}."),
            Self::Crashed(how) => write!(f, "It failed with {how}."),
            Self::Unfinished(what) => write!(f, "It ended too early: {what}."),
            Self::LeftRunning => write!(f, "It left a process running that Orchard cannot stop."),
        }
    }
}

/// One run of a program.
pub(crate) struct Call<'a> {
    /// Program and arguments.
    pub program: Vec<OsString>,
    pub wrapped: bool,
    pub folder: &'a Path,
    /// What it reads.
    pub input: String,
    /// The whole environment. It needs a `PATH`.
    pub env: &'a [(String, String)],
    pub stop: &'a AtomicBool,
    pub limit: Duration,
    /// How long to wait for it once it was asked to end.
    pub patience: Duration,
}

impl Call<'_> {
    /// `line` hears each whole line without its end, and refuses one that it cannot use. Nothing counts
    /// before this returns well, because the program can still fail.
    pub fn run(
        self,
        log: &mut Log,
        line: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<(), Why> {
        self.converse(log, None, line)
    }

    pub fn converse(
        self,
        log: &mut Log,
        reply: Option<Receiver<String>>,
        line: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<(), Why> {
        let (mut group, output) = self.start(reply).map_err(Why::NotStarted)?;
        let mut lines = Lines {
            size: 0,
            partial: vec![],
            line,
        };
        let deadline = Instant::now() + self.limit;
        let mut early = None;
        while early.is_none() && !group.has_exited() {
            early = if self.stop.load(Ordering::Relaxed) {
                Some(Why::Stopped)
            } else if Instant::now() >= deadline {
                Some(Why::TimeLimit(self.limit))
            } else {
                match output.recv_timeout(TICK) {
                    Ok(chunk) => take(chunk, &mut lines, log).err(),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => {
                        thread::sleep(TICK);
                        None
                    }
                }
            };
        }
        // Only a run that has failed is asked to end, so only its log still counts.
        let ended = group.end(&mut || match output.recv_timeout(TICK) {
            Ok(Chunk::Log(bytes)) => log.add(&bytes),
            Ok(Chunk::Out(_)) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => thread::sleep(TICK),
        });
        let ending = match (early, ended) {
            (Some(why), _) => Err(why),
            (None, Ok(status)) if status.success() => Ok(()),
            (None, Ok(status)) => Err(Why::Crashed(status.to_string())),
            (None, Err(error)) => Err(Why::Crashed(error.to_string())),
        };
        drain(&output, ending, &mut lines, log)?;
        ensure(lines.partial.is_empty(), || {
            "its last line has no end".into()
        })
        .map_err(Why::Unfinished)
    }

    fn start(&self, reply: Option<Receiver<String>>) -> Result<(Group, Receiver<Chunk>), String> {
        ensure(cfg!(unix), || {
            "programs of others run only on macOS and Linux so far".into()
        })?;
        let program = &self.program;
        ensure(self.folder.is_dir(), || {
            format!("{} is not a folder", self.folder.display())
        })?;
        let path = self.env.iter().rev().find(|(name, _)| name == "PATH");
        let (_, path) = path.ok_or("the run sets no PATH")?;
        let path = search_path(path)?;
        let mut group = Group::start(
            by_place(&path, &program[0], self.wrapped)
                .args(&program[1..])
                .current_dir(self.folder)
                .env_clear()
                .envs(self.env.iter().map(|(name, value)| (name, value)))
                .env("PATH", path)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
            self.patience,
            self.wrapped,
        )
        .map_err(|error| format!("{}: {error}", program[0].to_string_lossy()))?;

        let (send, receive) = sync_channel(16);
        if let Some(out) = group.child.stdout.take() {
            forward(out, Chunk::Out, send.clone());
        }
        if let Some(err) = group.child.stderr.take() {
            forward(err, Chunk::Log, send);
        }
        if let Some(mut input) = group.child.stdin.take() {
            let text = self.input.clone();
            // A program that does not read its input must not block this one. What it then says is
            // checked like anything else.
            thread::spawn(move || {
                input.write_all(text.as_bytes())?;
                if let Some(reply) = reply {
                    for line in reply {
                        input.write_all(line.as_bytes())?;
                    }
                }
                Ok::<_, std::io::Error>(())
            });
        }
        Ok((group, receive))
    }
}

/// This `PATH` without entries relative to the working directory. Through one of those
/// the files under observation could supply the program.
pub(crate) fn search_path(path: &str) -> Result<String, String> {
    let absolute = path.split(':').filter(|entry| entry.starts_with('/'));
    let absolute: Vec<_> = absolute.collect();
    ensure(!absolute.is_empty(), || {
        "PATH has no absolute folder".into()
    })?;
    Ok(absolute.join(":"))
}

enum Chunk {
    Out(Vec<u8>),
    Log(Vec<u8>),
}

/// Ends when the output closes or nobody listens any more.
fn forward(
    mut from: impl Read + Send + 'static,
    wrap: fn(Vec<u8>) -> Chunk,
    to: SyncSender<Chunk>,
) {
    thread::spawn(move || {
        let mut buffer = [0; 8192];
        while let Ok(n @ 1..) = from.read(&mut buffer) {
            if to.send(wrap(buffer[..n].to_vec())).is_err() {
                break;
            }
        }
    });
}

fn take(chunk: Chunk, lines: &mut Lines<'_>, log: &mut Log) -> Result<(), Why> {
    match chunk {
        Chunk::Out(bytes) => lines.read(&bytes),
        Chunk::Log(bytes) => {
            log.add(&bytes);
            Ok(())
        }
    }
}

/// Read what was written before the group ended. Once the run has failed, only the log counts.
fn drain(
    output: &Receiver<Chunk>,
    mut result: Result<(), Why>,
    lines: &mut Lines<'_>,
    log: &mut Log,
) -> Result<(), Why> {
    let deadline = Instant::now() + GRACE;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match output.recv_timeout(left) {
            _ if left.is_zero() => return result.and(Err(Why::LeftRunning)),
            Ok(Chunk::Out(_)) if result.is_err() => {}
            Ok(chunk) => result = result.and(take(chunk, lines, log)),
            Err(RecvTimeoutError::Timeout) => return result.and(Err(Why::LeftRunning)),
            Err(RecvTimeoutError::Disconnected) => return result,
        }
    }
}

struct Lines<'a> {
    size: usize,
    /// The start of a line whose end has not arrived.
    partial: Vec<u8>,
    line: &'a mut dyn FnMut(&str) -> Result<(), String>,
}

impl Lines<'_> {
    fn read(&mut self, bytes: &[u8]) -> Result<(), Why> {
        self.size += bytes.len();
        if self.size > MOST_OUTPUT {
            return Err(Why::TooMuchOutput);
        }
        for piece in bytes.split_inclusive(|b| *b == b'\n') {
            self.partial.extend_from_slice(piece);
            if piece.ends_with(b"\n") {
                let line = std::mem::take(&mut self.partial);
                let text = std::str::from_utf8(&line).map_err(|error| error.to_string());
                text.and_then(|text| (self.line)(text))
                    .map_err(Why::BadReport)?;
            }
        }
        Ok(())
    }
}

/// The last part of what a program wrote to standard error.
#[derive(Default)]
pub(crate) struct Log(VecDeque<u8>);

impl Log {
    fn add(&mut self, bytes: &[u8]) {
        self.0.extend(bytes);
        let extra = self.0.len().saturating_sub(LONGEST_LOG);
        self.0.drain(..extra);
    }

    pub fn into_text(self) -> String {
        let bytes: Vec<u8> = self.0.into();
        inert(&String::from_utf8_lossy(&bytes))
    }
}

/// Cannot steer a terminal, and reads in the order it was written.
pub(crate) fn inert(text: &str) -> String {
    let keep = |c: &char| !is_unsafe(*c) || matches!(c, '\n' | '\t');
    text.chars().filter(keep).collect()
}
