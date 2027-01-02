mod antigravity;
mod claude;
mod codex;
mod conversation;
mod gateway;
mod left;
mod models;
mod probe;
mod stand_in;
mod steers;
mod usage;
pub use usage::Usage;

use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub use antigravity::{Antigravity, tool_log_says_why};
pub use claude::Claude;
pub use codex::Codex;
use conversation::remove_named;
pub use conversation::{Conversation, is_an_id};
pub use left::{LeftOf, LimitReading, WhatIsLeft};
pub use models::{Answered, Model, is_a_model};
pub use probe::{Answer, run_to_end, told_to_stop};
pub(crate) use probe::{answer, ask_with as asked};
use serde::{Deserialize, Serialize};
pub use stand_in::StandIn;
pub use steers::steers;

use crate::{
    error::{Result, refused},
    private::RunFolder,
    run::Launch,
    sandbox::{real, still_there},
    step::{Does, Step, StepState, short},
    text::{folded, one_line},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    StandIn,
    Codex,
    Antigravity,
    Claude,
}

impl Kind {
    /// The command with which the owner signs in to it.
    pub fn sign_in(self) -> Option<&'static str> {
        match self {
            Self::StandIn => None,
            Self::Codex => Some("codex login"),
            Self::Antigravity => Some("agy login"),
            Self::Claude => Some("claude auth login"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandCheck {
    #[default]
    Ready,
    /// The installed tool can differ from the program used for the test.
    Refused,
    Unknown,
    Missing(&'static str),
}

/// One agent tool. It only describes how to start the tool and how to read it. It never starts
/// or repeats a run: the Host does that, and the tool does its own retries.
pub trait Adapter: Send + Sync {
    fn kind(&self) -> Kind;
    /// Asks the tool itself. Takes up to half a minute and makes no model call.
    fn available(&self) -> Availability;
    /// A local test of what the command sandbox needs, without asking a model.
    fn commands(&self) -> CommandCheck {
        CommandCheck::Ready
    }
    /// Asks the tool which models it offers. Takes up to some seconds and makes no model call.
    /// `None` if it does not say.
    fn models(&self) -> Option<Vec<Model>> {
        None
    }
    /// Asks the tool what is left of the limits of its account. Takes up to half a minute and makes no
    /// model call. Only for an account that is ready, because one that is signed out could open a
    /// browser. Once `stop` is set, it ends the tool and gives any answer.
    fn what_is_left(&self, _stop: &AtomicBool) -> std::result::Result<WhatIsLeft, WhyNot> {
        let why = "This tool says what is left only while an agent works";
        Err(WhyNot::definite(why))
    }
    fn prepare(&self, assignment: &Assignment) -> Result<Launch>;
    fn reader(&self) -> Box<dyn Reader>;
    /// The same run in the way in which the tool also hears the owner while it works. It has to be as closed
    /// as with [`Adapter::prepare`], or the answer is no. Takes a second or two, over a minute if the tool
    /// hangs, and makes no model call.
    fn talks(&self, _: &Assignment) -> Result<Talks> {
        Ok(Talks::No(self.why_deaf().unwrap_or(DEAF).into()))
    }
    /// Why no run of this tool hears the owner while it works, in plain words without a full stop at the
    /// end. `None` if each run says it itself.
    fn why_deaf(&self) -> Option<&'static str> {
        Some(DEAF)
    }
    /// Whether it can go on with a conversation of an earlier run. That is proven for each tool, with
    /// the folder, the sandbox and the token of the new run.
    fn goes_on(&self) -> bool {
        false
    }
    /// Whether a new conversation gets the ID that Orchard gives it. Otherwise the tool says its own,
    /// see [`Reader::conversation`].
    fn takes_an_id(&self) -> bool {
        false
    }
    /// Who is signed in, asked now, for a tool that knows more of it than [`Availability::who`]. Takes up
    /// to half a minute and makes no model call.
    fn person(&self) -> Person {
        Person::NoMore
    }
    /// The model to ask for if this conversation goes on and the owner chose none, if the tool keeps
    /// that. Makes no model call.
    fn model_of(&self, _: &Conversation) -> Option<String> {
        None
    }
    /// Removes a conversation of which no run is left, also one that is gone already. `folder` is where
    /// its first run worked, for one whose ID nobody heard. [`Conversation::home`] is the Host's to remove.
    fn forget(&self, _: &Conversation, _folder: &Path) -> Result<()> {
        Ok(())
    }
    /// A command inside the sandbox that this tool puts around the worker's commands, started
    /// without a model. `None` if the tool has no way to do that.
    fn inside(&self, _: &Assignment, _: &Path, _: &[String]) -> Result<Option<Launch>> {
        Ok(None)
    }
}

const DEAF: &str = "Orchard cannot give words to this tool while it works yet";

pub enum Talks {
    Yes(Launch, Box<dyn Reader>),
    /// Why, in plain words without a full stop at the end. The usual way still works.
    No(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Availability {
    pub version: Option<String>,
    /// Why it cannot be used. `None` means it can.
    pub why_not: Option<WhyNot>,
    /// Who is signed in, if the tool says so. This is personal: never keep, show or log it.
    pub who: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhyNot {
    /// In plain words, without a full stop at the end.
    pub text: String,
    /// The tool was slow or failed and said nothing definite, so asking again can help.
    pub passing: bool,
    /// A definite sign-out invalidates approvals even for tools that never identify the user.
    pub signed_out: bool,
}

impl WhyNot {
    fn signed_out(text: impl Into<String>) -> Self {
        Self {
            signed_out: true,
            ..Self::definite(text)
        }
    }

    fn definite(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            signed_out: false,
            passing: false,
        }
    }

    fn passing(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            signed_out: false,
            passing: true,
        }
    }

    /// `name` did not tell its version.
    fn no_version(program: &Path, name: &str) -> Self {
        if program.is_file() {
            Self::slow(name)
        } else {
            Self::definite(format!("{name} is not installed"))
        }
    }

    /// `name` answered in another form, or not at all.
    fn not_left(name: &str) -> Self {
        Self::passing(format!("Orchard could not read from {name} what is left"))
    }

    fn slow(name: &str) -> Self {
        Self::passing(format!("{name} is too slow at the moment"))
    }
}

/// For how many seconds an agent waits for the answer to one call. `orchard mcp` has to answer
/// earlier in every case, also with "not yet". Otherwise the agent takes a call for lost that still
/// happens. By itself Codex waits for 1 minute, Antigravity for 3 and Claude Code for hours.
pub const LONGEST_CALL: u64 = 15 * 60;

/// How many characters of an answer from Orchard an agent gets whole. By itself Codex cuts the middle
/// out of 40,000 bytes, and Claude Code puts 50,000 characters into a file. More than this cannot be
/// asked of Claude Code.
pub const LONGEST_ANSWER: usize = 500_000;

/// The program that offers Orchard's tools over MCP, such as `orchard mcp --token-file <path>`.
/// Its arguments can be read by other programs, so the token itself must not be in them.
#[derive(Debug, Clone)]
pub struct McpCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// The name of every tool it offers this worker. One that is missing here may not reach it.
    pub tools: Vec<String>,
}

/// Such as `orchard token --run <path>`. Other programs can read the arguments, so they hold no
/// secret.
#[derive(Debug, Clone)]
pub struct TokenCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// An account that is paid by use. The tool then runs without the owner's own setup and sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByUse {
    /// Of a gateway, or of the tool's maker.
    pub address: String,
    /// What it wants with each request besides the token. No secrets.
    pub headers: Vec<(String, String)>,
    /// As it is called there, if the owner chose none for the run. The tool sends no other name than
    /// the one of the run, also for work on the side.
    pub model: String,
    /// Another one for another command, address, header or list of models.
    pub id: String,
}

#[derive(Debug, Clone)]
pub struct Assignment {
    /// The worker's own copy of the project, or a Lead's notes. The only place it may change.
    pub folder: PathBuf,
    /// Temporary files. Outside the folder and outside Orchard's private folder.
    pub scratch: PathBuf,
    /// Orchard's private folder. No command of the worker may read it.
    pub private: PathBuf,
    pub run: RunFolder,
    /// Goes up with every worker of the phase. Only the stand-in looks at it.
    pub generation: u64,
    /// Also readable: the folders of a [`crate::Toolbox`], or the project for a Lead. All of them
    /// must be there.
    pub readable: Vec<PathBuf>,
    /// The `files` of a [`crate::Toolbox`]. One that is gone by now is left out.
    pub files: Vec<PathBuf>,
    /// The whole task, never a single model prompt.
    pub task: String,
    pub mcp: McpCommand,
    /// It reads what somebody else may have written for it, so it gets the tools of `mcp` and none of its
    /// own that reaches further: no shell and no file. The README says what Codex keeps.
    pub only_orchard: bool,
    /// What the tool keeps of this run. With `None` it keeps nothing.
    pub conversation: Option<Conversation>,
    /// Prints a fresh token for this run and nothing else. Only for an account that is paid by use.
    pub token: Option<TokenCommand>,
    /// What the owner chose, in the tool's words. The tool takes its own default when absent, and an
    /// account that is paid by use the first model of its list.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// `PATH` for the tool and its commands, and what their programs need besides, both from a
    /// [`crate::Toolbox`].
    pub path: String,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Person {
    /// [`Availability::who`] says all that there is.
    NoMore,
    /// It did not answer this time, or in a form that nobody knows.
    Unknown,
    /// As personal as [`Availability::who`].
    Is(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Out,
    Err,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineKind {
    Said,
    Ran,
    Edited,
    Orchard,
    Problem,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub kind: LineKind,
    pub text: String,
    /// The file or folder that the text is about. It is shown after it.
    pub path: Option<String>,
    /// Kept even when the log is full, because it says what left this computer.
    pub always: bool,
    /// These words go on where the line before of the same kind stopped, without anything between.
    pub goes_on: bool,
    /// What a tool did here, if this is about one.
    pub step: Option<Box<Step>>,
}

impl LogLine {
    pub fn new(kind: LineKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            path: None,
            always: false,
            goes_on: false,
            step: None,
        }
    }

    /// As people read it. Paths in `folder`, the worker's own, are short. Nothing else changes, so
    /// a command or a search is shown as it was.
    pub(crate) fn shown(&self, folder: &Path) -> String {
        let short = |path: &str| short(path, folder);
        if let Some(step) = self.step.as_ref().filter(|step| step.edits.len() > 1) {
            let files: Vec<_> = step.edits.iter().map(|edit| short(&edit.path)).collect();
            return files.join(", ");
        }
        match &self.path {
            Some(path) => format!("{} {}", self.text, short(path)),
            None if self.kind == LineKind::Edited => short(&self.text),
            None => self.text.clone(),
        }
    }

    pub fn must_see(text: impl Into<String>) -> Self {
        Self {
            always: true,
            ..Self::new(LineKind::Problem, text)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}

/// How a run ended. `Finished` says that the agent ended its turn, not that the work is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    Finished,
    Stopped,
    Failed {
        failure: Failure,
        /// The tool gave a code for it. Otherwise only its words sound like it.
        sure: bool,
        /// The tool's own words, if it said any.
        detail: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    UsageLimit {
        resets: Option<Reset>,
    },
    SignedOut,
    PermissionDenied,
    Refusal,
    /// The connection or the provider failed, after the tool's own retries.
    Connection,
    /// The tool's own settings changed between Orchard's look and its start, so no agent began. This says
    /// nothing against the conversation, and the next try looks again.
    Changed,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reset {
    /// Seconds since 1970, UTC.
    At(i64),
    /// The tool's own words, such as "at 11:08 PM". The day and time zone are not certain.
    Said(String),
}

impl Reset {
    /// It is a limit also if the number is no time between 1970 and the year 9999, such as
    /// milliseconds.
    fn at(seconds: i64) -> Self {
        match seconds {
            1..=253_402_300_799 => Self::At(seconds),
            _ => Self::Said("at a time that Orchard cannot read".into()),
        }
    }
}

/// What the agent got from one of Orchard's tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub tool: String,
    pub text: String,
}

/// The owner's, for an agent at work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerWords {
    /// Of the message. The tool repeats it.
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Steered {
    pub id: String,
    pub became: Became,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Became {
    /// The tool said that the agent has them.
    Got,
    /// It is certain that the agent never gets them, for this reason in plain words.
    Refused(String),
}

/// What the tool has reported about running commands in this run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommandState {
    /// No commands, or at least one got past the sandbox.
    #[default]
    Clear,
    Pending,
    AllRefused(&'static str),
}

/// Turns one tool's output into log lines and an ending. Lines arrive without their line break.
pub trait Reader: Send {
    fn usage(&self) -> Usage {
        Usage::default()
    }
    fn command_state(&self) -> CommandState {
        CommandState::Clear
    }

    fn line(&mut self, stream: Stream, line: &[u8]) -> Vec<LogLine>;
    /// The model that the last line named, if that is news. Only what the tool itself says counts.
    fn answered(&mut self) -> Option<Answered> {
        None
    }
    /// The ID of the conversation that the last line named, if that is news.
    fn conversation(&mut self) -> Option<String> {
        None
    }
    /// The model that the tool says it asks for, in its own words, if that is news. Whichever answers is
    /// in [`Reader::answered`].
    fn asks_for(&mut self) -> Option<String> {
        None
    }
    /// What one of Orchard's tools answered, if this line of its own says that such a call went well. As
    /// the tool printed it, so whoever compares it knows whether it arrived whole.
    fn heard(&self, line: &LogLine) -> Option<Heard> {
        let step = line.step.as_ref()?;
        let went_well = step.does == Does::Call && step.state == StepState::Done;
        let tool = line.text.strip_prefix("orchard ")?;
        Some(Heard {
            tool: tool.into(),
            text: step.got.clone()?,
        })
        .filter(|_| went_well && line.kind == LineKind::Orchard)
    }
    /// The owner's words for the agent at work. What becomes of them is in [`Reader::steered`].
    fn steer(&mut self, _: OwnerWords) {}
    /// What to say to the tool now, for a launch that [`Launch::talks`]. Asked often.
    fn says(&mut self) -> Vec<u8> {
        vec![]
    }
    /// Whether the tool needs to hear nothing more, so that it can end.
    fn has_said_all(&self) -> bool {
        true
    }
    /// What became of words since the last time. "Got" only if the tool itself repeated them.
    fn steered(&mut self) -> Vec<Steered> {
        vec![]
    }
    /// A line of the output was too long, so the reader never gets it.
    fn missed(&mut self) {}
    /// Whether the last line said that the tool replaced a part of the conversation with a summary.
    fn shortened(&mut self) -> bool {
        false
    }
    /// Whether it is certain that no model was asked for anything. A line that the reader does not know
    /// makes it uncertain. A reader that cannot tell says no.
    fn did_nothing(&self) -> bool {
        false
    }
    /// What is news besides the output. It is asked often, and a last time with `over` when nothing
    /// of the run is left, or nobody knows.
    fn besides(&mut self, _over: bool) -> Vec<LogLine> {
        vec![]
    }
    /// The usage limit that the tool named, if it did nothing after that. For a run that Orchard stopped
    /// before the tool said how it ended.
    fn limit(&self) -> Option<Ending> {
        None
    }
    /// Called once, after the last line. If Orchard stopped the run, only a usage limit counts.
    fn end(&mut self, exit: Exit) -> Ending;
}

impl Ending {
    /// The tool gave a code for it.
    fn failed(failure: Failure, detail: &str) -> Self {
        Self::Failed {
            failure,
            sure: true,
            detail: one_line(detail, 300),
        }
    }

    /// Only the words say what it was.
    fn said(detail: &str) -> Self {
        Self::unsure(failure(detail), detail)
    }

    fn unsure(failure: Failure, detail: &str) -> Self {
        Self::Failed {
            failure,
            sure: false,
            detail: one_line(detail, 300),
        }
    }

    /// For a tool that ended without saying how.
    pub(crate) fn unexplained(exit: Exit, last_error: &str) -> Self {
        let detail = match last_error.is_empty() {
            true => how(exit),
            false => format!("{}: {last_error}", how(exit)),
        };
        Self::unsure(Failure::Unknown, &detail)
    }
}

fn by_a_signal(exit: Exit) -> bool {
    exit.signal.is_some() || matches!(exit.code, Some(129..=159))
}

fn how(exit: Exit) -> String {
    match (exit.code, exit.signal) {
        // The guard reports a signal as 128 and its number.
        (Some(code @ 129..=159), _) => format!("It was ended by signal {}", code - 128),
        (Some(code), _) => format!("It ended with code {code} without a result"),
        (None, Some(signal)) => format!("It was ended by signal {signal}"),
        (None, None) => "It ended without a result".into(),
    }
}

/// What a tool said about its own trouble, for a run that ends without a clear result.
#[derive(Default)]
struct Trouble {
    line: String,
    /// The tool went on working after it, so it does not explain the end.
    over: bool,
}

impl Trouble {
    /// Keeps the last line that explains something. Tools say more after the real reason.
    fn note(&mut self, line: &[u8]) {
        let line = String::from_utf8_lossy(line);
        let line = line.trim();
        let explains = |text: &str| failure(text) != Failure::Unknown;
        if !line.is_empty() && (self.over || explains(line) || !explains(&self.line)) {
            (self.line, self.over) = (line.into(), false);
        }
    }

    fn went_on(&mut self) {
        self.over = true;
    }

    /// See [`Reader::limit`].
    fn limit(&self) -> Option<Ending> {
        let is_limit = !self.over && matches!(failure(&self.line), Failure::UsageLimit { .. });
        is_limit.then(|| Ending::said(&self.line))
    }

    /// The ending of a run. A finish counts only if the tool then also ended well.
    fn end(&self, result: Option<Ending>, exit: Exit) -> Ending {
        // A signal came from somebody else, whatever the tool had complained about before.
        let earlier = !self.line.is_empty() && (self.over || by_a_signal(exit));
        let explains = failure(&self.line) != Failure::Unknown;
        match result {
            Some(Ending::Finished) if exit.code == Some(0) => Ending::Finished,
            Some(ending @ Ending::Failed { .. }) => ending,
            _ if earlier => {
                let detail = format!("{}. Earlier it said: {}", how(exit), self.line);
                Ending::unsure(Failure::Unknown, &detail)
            }
            None if explains => Ending::said(&self.line),
            _ => Ending::unexplained(exit, &self.line),
        }
    }
}

/// Sorts a tool's error text. Only used where the tool gives no error code of its own. A wrong
/// reason sends the owner the wrong way, so a text that fits none or more than one is `Unknown`.
/// The owner reads the text itself in any case, so a sentence that is missing here costs little.
fn failure(text: &str) -> Failure {
    let lower = text.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|words| has(&lower, words));
    // These have a sign-in, limits and a connection of their own. Codex and Antigravity say the
    // last two only of MCP servers.
    if says(&[
        "mcp",
        "plugin",
        "plugins",
        "oauth refresh token",
        "refresh token for",
    ]) {
        return Failure::Unknown;
    }

    let limit = says(&["usage limit"]) && says(&["hit", "reached", "exceeded"])
        || says(&[
            "hit your limit",
            "session limit",
            "weekly limit",
            "opus limit",
            "sonnet limit",
            "spend limit",
            "out of credits",
            "quota reached",
            "exceeded your current quota",
        ])
        || says(&["quota exceeded"]) && !says(&["disk", "disc", "storage"]);
    let signed_out = !says(&["proxy"])
        && says(&[
            "not logged in",
            "not signed in",
            "please sign in",
            "please log in",
            "sign in again",
            "log in again",
            "please run /login",
            "codex login",
            "claude auth login",
            "agy login",
            "authentication required",
            "unauthorized",
            "token expired",
        ]);
    // Not "permission denied": that is nearly always a file.
    let not_allowed = says(&["auto-denied", "permission check failed"]);
    let refusal = says(&[
        "model refused",
        "refused to answer",
        "content policy",
        "usage policy",
        "content filter",
        "content_filter",
        "request was flagged",
        "request has been flagged",
        "content was flagged",
        "flagged this message",
    ]);
    // A tool can also report a limit with these.
    let too_many = says(&[
        "too many requests",
        "rate limit reached",
        "rate limit exceeded",
        "rate_limit_exceeded",
    ]);
    // Something on this computer did not answer, such as a part of the tool.
    let here = ["127.0.0.1", "localhost", "::1"]
        .iter()
        .any(|here| lower.contains(here));

    let mut fits = [
        (
            limit,
            Failure::UsageLimit {
                resets: reset(text),
            },
        ),
        (signed_out, Failure::SignedOut),
        (not_allowed, Failure::PermissionDenied),
        (refusal, Failure::Refusal),
        (
            says(NO_ANSWER) || too_many && !limit,
            match here {
                true => Failure::Unknown,
                false => Failure::Connection,
            },
        ),
    ]
    .into_iter()
    .filter_map(|(fits, failure)| fits.then_some(failure));
    match (fits.next(), fits.next()) {
        (Some(only), None) => only,
        _ => Failure::Unknown,
    }
}

/// The provider could not be reached, or was too busy.
const NO_ANSWER: &[&str] = &[
    "connection refused",
    "connection reset",
    "connection closed",
    "connection error",
    "connection failed",
    "connection lost",
    "connection was lost",
    "connection timed out",
    "connection timeout",
    "request timed out",
    "econnrefused",
    "econnreset",
    "etimedout",
    "enotfound",
    "eai_again",
    "failed to lookup address",
    "could not resolve host",
    "no such host",
    "nodename nor servname",
    "error sending request",
    "stream disconnected",
    "dial tcp",
    "network error",
    "network is unreachable",
    "internal server error",
    "bad gateway",
    "gateway timeout",
    "service unavailable",
    "service is currently unavailable",
    "overloaded",
    "at capacity",
    "high load",
    "high demand",
];

/// Whole words only: "sign in" is not in "design index".
fn has(text: &str, words: &str) -> bool {
    text.match_indices(words).any(|(at, _)| {
        let (before, after) = (&text[..at], &text[at + words.len()..]);
        !before.ends_with(char::is_alphanumeric) && !after.starts_with(char::is_alphanumeric)
    })
}

/// "… try again at 11:08 PM." and "… · resets 3:45pm".
fn reset(text: &str) -> Option<Reset> {
    let lower = text.to_ascii_lowercase();
    let start = ["try again ", "resets ", "reset "]
        .iter()
        .find_map(|word| lower.find(word).map(|at| at + word.len()))?;
    let rest = text.get(start..)?;
    let end = rest.find(". ").unwrap_or(rest.len());
    let said = one_line(rest[..end].trim_end_matches('.'), 60);
    (!said.is_empty()).then_some(Reset::Said(said))
}

/// The environment of an agent tool. Everything else the Host has stays out, API keys included:
/// a key found there would quietly change who pays.
fn environment(assignment: &Assignment, own: &[&str]) -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = ["HOME", "USER", "LOGNAME"]
        .iter()
        .chain(own)
        .filter_map(|key| Some(((*key).to_owned(), env::var(key).ok()?)))
        .collect();
    list.push(("LANG".into(), "en_US.UTF-8".into()));
    list.push(("PATH".into(), assignment.path.clone()));
    list.push(("TMPDIR".into(), text(&assignment.scratch)));
    list.extend(for_commands(assignment));
    list
}

/// What the worker's commands need. Neither the owner's git settings nor those of Homebrew's git
/// can be read in a sandbox, and git stops without this.
fn for_commands(assignment: &Assignment) -> impl Iterator<Item = (String, String)> {
    let git = [
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
    ];
    let git = git.map(|(key, value)| (key.to_owned(), value.to_owned()));
    git.into_iter().chain(assignment.env.iter().cloned())
}

/// The same assignment with only what is there now, and all of it in `readable`. Paths go into
/// settings and arguments as text, so an unusual one is refused up front.
fn check(assignment: &Assignment) -> Result<Assignment> {
    let mut assignment = assignment.clone();
    let files = std::mem::take(&mut assignment.files);
    let paths = [&assignment.folder, &assignment.scratch].into_iter();
    let paths = paths.chain(&assignment.readable);
    let paths = paths.chain([&assignment.private, &assignment.mcp.program]);
    for path in paths.clone().chain(&files) {
        let plain = path.to_str().is_some_and(|p| !p.chars().any(unusual));
        if !plain || !path.is_absolute() {
            return refused("A path for a worker must be absolute and hold no special characters");
        }
    }
    for path in paths {
        real(path)?;
    }
    // Looked at only once, because one can go at any moment.
    assignment.readable.extend(still_there(&files)?);
    let own = [&assignment.folder, &assignment.scratch];
    let private = &assignment.private;
    let overlaps = |p: &&PathBuf| p.starts_with(private) || private.starts_with(p);
    if own
        .into_iter()
        .chain(&assignment.readable)
        .any(|p| overlaps(&p))
    {
        return refused("A worker's folders and Orchard's private folder must be apart");
    }
    let word = |name: &String| name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !assignment.mcp.tools.iter().all(word) {
        return refused("That is not a tool name");
    }
    let chosen = [&assignment.model, &assignment.effort]
        .into_iter()
        .flatten();
    if !chosen.into_iter().all(|name| is_a_model(name)) {
        return refused("That is not a model name");
    }
    Ok(assignment)
}

/// A tool reads its instructions itself, outside its sandbox, and hands them to the model. This
/// refuses a link there that leads out of the project, because it could lead to any file of the
/// owner. `names` are files, or folders with such files, in lower case.
fn instructions_stay_inside(folder: &Path, names: &[&str]) -> Result<()> {
    fn walk(root: &Path, at: &Path, names: &[&str], all: bool) -> Result<()> {
        for entry in fs::read_dir(at)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = folded(&entry.file_name());
            if name == ".git" {
                continue;
            }
            let matters = all || names.contains(&&*name);
            if kind.is_dir() {
                walk(root, &entry.path(), names, matters)?;
            } else if matters && kind.is_symlink() {
                let end = fs::canonicalize(entry.path()).ok();
                let inside = end.is_some_and(|end| {
                    // A folder could hold the next link, so only a file will do.
                    end.starts_with(root) && !end.starts_with(root.join(".git")) && end.is_file()
                });
                if !inside {
                    let path = entry.path();
                    let path = path.strip_prefix(root).unwrap_or(&path).display();
                    return refused(format!(
                        "{path} is a link to a folder or out of the project. The tool would read \
                         what is there, outside its sandbox."
                    ));
                }
            }
        }
        Ok(())
    }
    walk(folder, folder, names, false)
}

/// Characters that mean something in one of the tools' rules.
fn unusual(c: char) -> bool {
    c.is_control() || "*?[]{}()\"'\\,".contains(c)
}

/// Only for paths that passed [`check`] or that Orchard named.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A tool that can reach further than the worker's folder, with everything it was given, however
/// long that is.
fn reached_out(what: &str, given: &serde_json::Value) -> Vec<LogLine> {
    let mut parts = vec![what.to_owned()];
    fn texts(value: &serde_json::Value, parts: &mut Vec<String>) {
        match value {
            serde_json::Value::String(text) => parts.push(text.clone()),
            serde_json::Value::Array(list) => list.iter().for_each(|v| texts(v, parts)),
            serde_json::Value::Object(map) => map.values().for_each(|v| texts(v, parts)),
            _ => {}
        }
    }
    texts(given, &mut parts);
    let all: Vec<char> = parts.join("\n").chars().collect();
    let pieces = all.chunks(crate::run::LONGEST_TEXT);
    pieces
        .map(|piece| LogLine::must_see(piece.iter().collect::<String>()))
        .collect()
}

/// Whether the disk takes `.GIT` for `.git` in a folder. A fresh copy has no `.GIT` of its own. If
/// nobody can tell, the answer is yes, because that closes more.
fn takes_any_case(folder: &Path) -> bool {
    let file = |name| fs::symlink_metadata(folder.join(name));
    let not_there = |error: std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
    file(".git").is_err() || !file(".GIT").is_err_and(not_there)
}

/// Every way to write a name that the disk takes for the same one.
fn spellings(name: &str) -> Vec<String> {
    name.chars().fold(vec![String::new()], |all, c| {
        let mut same = vec![c, c.to_ascii_uppercase()];
        // Old ways to write two letters, which count as the same.
        same.extend(match c {
            's' => Some('\u{17f}'),
            'k' => Some('\u{212a}'),
            _ => None,
        });
        same.dedup();
        let with = |c: char| all.iter().map(move |start| format!("{start}{c}"));
        same.into_iter().flat_map(with).collect()
    })
}

/// The program's full path if it is on this `PATH`, or the bare name, which then does not exist.
fn installed(name: &str, path: &str) -> PathBuf {
    env::split_paths(path)
        .map(|dir| dir.join(name))
        .find(|program| program.is_file())
        .unwrap_or_else(|| name.into())
}

/// pnpm makes no link but a small script, and its last line names what it starts.
fn started_by(program: &Path) -> Option<PathBuf> {
    let mut text = String::new();
    let file = fs::File::open(program).ok()?;
    file.take(64 * 1024).read_to_string(&mut text).ok()?;
    let target = text.lines().last()?.strip_prefix("# cmd-shim-target=")?;
    fs::canonicalize(target).ok()
}

/// Text at a path inside a JSON value, or nothing.
fn at<'a>(value: &'a serde_json::Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(|v| v.as_str())
        .unwrap_or("")
}

/// What a tool was given or gave back, as it came. Nothing at all is not worth keeping.
fn whole(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => (!text.is_empty()).then(|| text.clone()),
        serde_json::Value::Object(map) if map.is_empty() => None,
        value => Some(value.to_string()),
    }
}

/// The answer of a tool over MCP, whose texts stand in a list. What is no text is named.
fn answer_in(content: &serde_json::Value) -> Option<String> {
    let Some(parts) = content.as_array() else {
        return whole(content);
    };
    let texts: Vec<_> = (parts.iter())
        .map(|part| match at(part, "/type") {
            "text" => at(part, "/text").to_owned(),
            "" => part.to_string(),
            kind => format!("({kind})"),
        })
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

/// An MCP tool, as `server tool`. Orchard's own ones have a kind of their own.
fn called(step: Step, server: &str, tool: &str) -> LogLine {
    let kind = match server {
        "orchard" => LineKind::Orchard,
        _ => LineKind::Ran,
    };
    step.line_of(kind, format!("{server} {tool}"))
}
