//! Reads the folder of an artifact type and puts questions to its program. The format is in
//! `contracts/artifact`. Everything that the program says is text of others.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};

pub use orchard_core::effective::Action as KindAction;
use orchard_core::{
    artifact::{
        ByShare, Condition, Contained, Contains, DraftOf, Entry, Event, Field, Followed, How,
        Input, Logs, Look, Measured, Measurement, OWN_EVENTS, Of, Reading, Signed, Test, Titled,
        Type, VERSION, Value, ValueTitles, Values, When, WhyFailed, check_input,
    },
    effective::{Later, MINUTES, OfKind, Part, PartState, Ready},
    merging::MergeOf,
    moment::{moment, moment_of},
    needs_person::{Action, Does},
    request_checks::ChecksOf,
};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use crate::{
    Checked, FORMAT, Invalid, Loaded, check_format, check_line, check_list, check_name,
    check_version, ensure,
    extension::{check_command, check_kind, command},
    files::{FINDER, Folder, GIT, names_left_out},
    is_unsafe, load_all, object_of_this_format,
    program::{Call, Log, Problem, Why, inert},
};

mod review;
pub use review::{State, Supports};

const FILE: &str = "artifact-type.json";
const OLD: &str = "kind.json";
const PANEL: &str = "panel.html";
const FILES: usize = 500;
const BYTES: usize = 8_000_000;
const LARGEST_PANEL: usize = 1_000_000;
const LARGEST_DATA: usize = 256 * 1024;
const MOST_ENTRIES: usize = 200;
/// How many checks that failed it tells about, and how much of each.
const MOST_FAILED: usize = 8;
const LONGEST_WHY: usize = 6_000;
/// The page and SQLite hold whole numbers exactly up to this one.
const EXACT: f64 = 9_007_199_254_740_991.0;
/// How many artifacts one question is about at most.
pub const MOST_ASKED: usize = 16;
/// How many parts it can be asked about at most, and how many runs of each it says.
pub const MOST_FOLLOWED: usize = 16;
/// How many changes one artifact can be asked about at most.
pub const MOST_CHANGES: usize = 16;
const MOST_RUNS: usize = 20;
/// Of the text of a log, in bytes. An agent reads all of it at once.
pub const MOST_LOGS: usize = 200_000;
/// How long a request goes without an answer if nobody says it, in minutes.
/// How long to wait for a program that was asked to end.
const PATIENCE: Duration = Duration::from_secs(2);

/// What the owner, rules and overrides call the way in which an artifact type creates an artifact.
pub const CREATE: &str = "create";
/// The same for the way in which it takes one away for good.
pub const END: &str = "end";

/// How many characters Orchard keeps.
const TITLE: usize = 300;
const NAME: usize = 200;
const SAYS: usize = 500;
const PLACE: usize = 300;
const TEXT: usize = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Good,
    Warn,
    Bad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
    Linked,
    Unlinked,
    PhaseStarted,
    ResultReady,
    ResultAccepted,
    TaskDone,
    TaskDropped,
}

impl Moment {
    pub const ALL: [Self; 7] = [
        Self::Linked,
        Self::Unlinked,
        Self::PhaseStarted,
        Self::ResultReady,
        Self::ResultAccepted,
        Self::TaskDone,
        Self::TaskDropped,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Linked => "linked",
            Self::Unlinked => "unlinked",
            Self::PhaseStarted => "phase_started",
            Self::ResultReady => "result_ready",
            Self::ResultAccepted => "result_accepted",
            Self::TaskDone => "task_done",
            Self::TaskDropped => "task_dropped",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Kind {
    pub service: Option<String>,
    pub supports: Option<Supports>,
    pub name: String,
    pub version: String,
    pub title: String,
    pub icon: Option<String>,
    pub description: String,
    /// As written. A part that starts with `./` is a file in its own folder.
    pub command: Vec<String>,
    pub time_limit: Duration,
    /// Between two looks.
    pub every: Duration,
    pub finds: Vec<Finds>,
    pub fields: Vec<Titled>,
    pub tones: BTreeMap<(String, String), Tone>,
    /// Name and title of each sort.
    pub entries: Vec<(String, String)>,
    pub events: Vec<KindEvent>,
    pub parts: Option<Parts>,
    /// It can say whether one contains a change that was made elsewhere.
    pub contains: bool,
    /// The program can compare the target again before either write.
    pub checks_comparison: bool,
    pub draft: Option<DraftOf>,
    /// It has automatic checks, and says so how they stand.
    pub checks: Option<ChecksOf>,
    /// How it tells what stands in the way of a merge.
    pub merge: Option<MergeOf>,
    /// Each is a number, and it can say how that was between two moments.
    pub measures: bool,
    /// Each is a log, and it can say what that has between two moments.
    pub logs: bool,
    /// How it gives something to a part of the people.
    pub share: Option<ByShare>,
    /// The way of one from its beginning to its end.
    pub steps: Vec<KindStep>,
    pub actions: Vec<KindAction>,
    pub asks_before: BTreeSet<String>,
    /// Opens a new one from a commit. It is not among the actions, because those need an artifact.
    pub creates: Option<KindAction>,
    /// Takes away for good what everyone has. It is not among the actions, because only a tap of the
    /// owner for exactly this one can do it.
    pub ends: Option<Ends>,
    /// It says for each artifact where that is, and the owner can want something else at one place.
    pub place: Option<PlaceOfKind>,
    /// What its program needs and only the owner knows, each with the value that counts otherwise.
    pub settings: Vec<(Input, Value)>,
    pub moments: BTreeSet<Moment>,
    pub reaches: Vec<String>,
    pub token: Option<Vec<String>>,
    pub has_panel: bool,
    folder: Folder,
    manifest: (&'static str, String),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finds {
    pub says: String,
    pub example: String,
    pub starts: Vec<String>,
}

/// How an artifact type takes one away for good.
#[derive(Clone, Debug)]
pub struct Ends {
    pub action: KindAction,
    /// The field with how often it is still read. Without it nobody can say.
    pub reads: Option<String>,
}

/// The artifact type can say how something stands that has a name of its own, such as one automatic check.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    pub title: String,
    /// How one can end, with the words for it.
    #[serde(default)]
    pub outcomes: ValueTitles,
}

/// One step on the way of an artifact, such as that a pull request is merged.
#[derive(Clone, Debug, PartialEq)]
pub struct KindStep {
    pub title: String,
    /// The field that says more about it.
    pub shows: Option<String>,
    /// It is reached once every condition of one of these holds.
    reached: Vec<Vec<Condition>>,
}

impl KindStep {
    fn holds(&self, now: &Values) -> bool {
        let all = |of: &Vec<Condition>| of.iter().all(|one| one.holds(now) == Some(true));
        self.reached.iter().any(all)
    }
}

/// A part that the program should look for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Follow {
    pub name: String,
    pub version: String,
    /// It only reports about a request that stands in for an action.
    pub own: bool,
}

/// One artifact of a look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToLook {
    /// Keep the source account exact even if the artifact type no longer advertises reviews.
    pub exact_account: bool,
    pub diff: Option<String>,
    pub id: String,
    /// Only for an artifact type with settings, and then all of them.
    pub settings: Values,
    /// Only for an artifact type with [`Parts`].
    pub follow: Vec<Follow>,
    /// Changes that were made elsewhere, such as commits. Only for an artifact type that can tell.
    pub contains: Vec<String>,
    /// The time that somebody wants to know the number of. Only for an artifact type that measures.
    pub measure: Option<(i64, i64)>,
    /// The time of which somebody wants to read the log. Only for an artifact type that has logs.
    pub logs: Option<(i64, i64)>,
    /// Somebody wants to read what the checks that failed said. Only for an artifact type with `checks`.
    pub why_failed: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceOfKind {
    /// Such as "Repository".
    pub title: String,
    pub example: String,
}

#[derive(Clone, Debug)]
pub struct KindEvent {
    pub role: Option<String>,
    pub event: Event,
    pub says: String,
    pub suggests: How,
}

pub fn load_kinds(folders: &[PathBuf]) -> Loaded<Kind> {
    load_all(folders, Kind::load, |kind| &kind.name)
}

/// Everything about one question that the artifact type does not choose.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    /// The whole environment. It needs a `PATH`.
    pub env: &'a [(String, String)],
    pub stop: &'a AtomicBool,
    /// Whether the program may still run, or why not. One question can start it several times, and
    /// this is called right before each.
    pub may_start: &'a (dyn Fn() -> Result<(), String> + Sync),
    /// Every text of the program goes through this first, so that no secret gets any further.
    pub hide: &'a (dyn Fn(&str) -> String + Sync),
}

fn without_secrets(line: Line, hide: &(dyn Fn(&str) -> String + Sync)) -> Line {
    fn clean(value: Json, hide: &(dyn Fn(&str) -> String + Sync)) -> Json {
        match value {
            Json::String(text) => Json::String(hide(&text)),
            Json::Array(all) => all.into_iter().map(|one| clean(one, hide)).collect(),
            Json::Object(all) => Json::Object(without_secrets(all, hide)),
            other => other,
        }
    }
    let line = line.into_iter();
    line.map(|(name, value)| (hide(&name), clean(value, hide)))
        .collect()
}

/// What names one artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub id: String,
    pub title: String,
    pub link: Option<String>,
    pub place: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Find {
    Found(Named),
    /// Why, for an owner whose text no artifact type knows.
    NotMine(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    Reading(Box<Look>),
    /// Nobody could read it. That says nothing about it. It can name a time before which nobody
    /// should ask again.
    Unknown(String, Option<String>),
    Denied(String, Option<String>),
    Gone(String),
}

/// A single fresh reading for the reviewed pull request. The target tip
/// guards this reading only. The Host compares the files from `from` to `head`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    pub repository: String,
    pub number: i64,
    pub base: String,
    pub tip: String,
    pub from: String,
    pub head: String,
    pub queue: bool,
}

/// One action on one artifact, as somebody allowed it.
#[derive(Clone, Debug)]
pub struct Act<'a> {
    pub artifact: &'a str,
    pub version: &'a str,
    pub action: &'a str,
    pub input: &'a Values,
    pub operation: &'a str,
    pub settings: &'a Values,
    /// It takes the work in, also if that is only a comment for a bot.
    pub merges: bool,
}

/// A new artifact out of a commit that Orchard has pushed already.
#[derive(Clone, Debug)]
pub struct Create<'a> {
    /// The host and the repository, such as `github.com/acme/site`.
    pub place: &'a str,
    pub commit: &'a str,
    pub branch: &'a str,
    pub base: &'a str,
    pub input: &'a Values,
    pub operation: &'a str,
    pub settings: &'a Values,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Acted {
    Did {
        says: String,
        /// It only asked for the change, and that comes later.
        asked: bool,
        version: Option<String>,
        made: Option<Named>,
        direct: bool,
        entry: Option<String>,
    },
    Refused(String),
    AccountChanged(String),
    /// Nothing happened, because somebody holds the merge at its source. No look may have seen that.
    Held(String, Option<String>),
    Unsure(String),
    /// Proof that it did not happen and cannot happen any more.
    DidNot(String),
}

#[derive(Clone, Debug)]
pub struct AtMoment<'a> {
    pub id: &'a str,
    pub moment: Moment,
    pub at: &'a str,
    /// ID and title.
    pub task: (&'a str, &'a str),
    pub phase: Option<(&'a str, &'a str)>,
    pub commit: Option<&'a str>,
    pub artifact: &'a str,
    pub version: &'a str,
    pub settings: &'a Values,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Proposed {
    pub action: String,
    pub input: Values,
    pub why: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct KindFile {
    #[serde(default, deserialize_with = "crate::not_null")]
    service: Option<String>,
    #[serde(default, deserialize_with = "crate::an_object")]
    supports: Option<Supports>,
    format: u32,
    name: String,
    version: String,
    title: String,
    icon: Option<String>,
    description: String,
    command: Vec<String>,
    time_limit_seconds: Option<u64>,
    every: Option<u64>,
    finds: Vec<Finds>,
    fields: Vec<FieldFile>,
    #[serde(default)]
    entries: Vec<EntryFile>,
    #[serde(default)]
    events: Vec<EventFile>,
    parts: Option<Parts>,
    #[serde(default)]
    contains: bool,
    #[serde(default)]
    comparison: bool,
    draft: Option<DraftFile>,
    checks: Option<ChecksFile>,
    merge: Option<MergeFile>,
    #[serde(default)]
    measures: bool,
    #[serde(default)]
    logs: bool,
    share: Option<ShareFile>,
    #[serde(default)]
    steps: Vec<StepFile>,
    #[serde(default)]
    actions: Vec<ActionFile>,
    creates: Option<CreatesFile>,
    ends: Option<EndsFile>,
    place: Option<PlaceOfKind>,
    #[serde(default)]
    settings: Vec<SettingFile>,
    #[serde(default)]
    moments: Vec<Moment>,
    reaches: Vec<String>,
    token: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftFile {
    field: String,
    ever: String,
    again: String,
    ends: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChecksFile {
    field: String,
    none: String,
    running: String,
    failed: String,
    stopped: String,
    not_run: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MergeFile {
    hold: String,
    held_by: String,
    #[serde(default)]
    under_way: Vec<ConditionFile>,
    unopposed: Vec<ConditionFile>,
    checked: Vec<ConditionFile>,
    #[serde(default)]
    no_checks: Vec<ConditionFile>,
    reviewed: Vec<ConditionFile>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TypeFile {
    Number,
    Choice,
    Time,
    YesNo,
    Text,
    LongText,
    Link,
}

impl From<TypeFile> for Type {
    fn from(of: TypeFile) -> Self {
        match of {
            TypeFile::Number => Self::Number,
            TypeFile::Choice => Self::Choice,
            TypeFile::Time => Self::Time,
            TypeFile::YesNo => Self::YesNo,
            TypeFile::Text => Self::Text,
            TypeFile::LongText => Self::LongText,
            TypeFile::Link => Self::Link,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FieldFile {
    name: String,
    title: String,
    #[serde(rename = "type")]
    of: TypeFile,
    #[serde(default)]
    values: Vec<String>,
    #[serde(default)]
    value_titles: ValueTitles,
    #[serde(default)]
    per_version: bool,
    #[serde(default)]
    tones: BTreeMap<String, Tone>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryFile {
    name: String,
    title: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventFile {
    #[serde(default, deserialize_with = "crate::not_null")]
    role: Option<String>,
    name: String,
    says: String,
    when: WhenFile,
    suggests: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepFile {
    title: String,
    shows: Option<String>,
    reached: Vec<Vec<ConditionFile>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WhenFile {
    field: Option<String>,
    changes: Option<bool>,
    becomes: Option<Json>,
    rises_to: Option<f64>,
    falls_to: Option<f64>,
    entry: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ActionFile {
    effect: Option<String>,
    name: String,
    title: String,
    says: String,
    input: Vec<InputFile>,
    changes: String,
    protects: String,
    risk: Option<String>,
    #[serde(default)]
    did_it: bool,
    #[serde(default)]
    asks_before: bool,
    seen_by_others: bool,
    can_be_undone: bool,
    #[serde(default)]
    suggests: Vec<ConditionFile>,
    #[serde(default)]
    always: Vec<ConditionFile>,
    #[serde(default)]
    possible_if: Vec<ConditionFile>,
    #[serde(default)]
    sets: Vec<String>,
    later: Option<LaterFile>,
    #[serde(default)]
    choices: Vec<ReadyFile>,
    #[serde(default)]
    can_ask: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LaterFile {
    happened: Vec<ConditionFile>,
    #[serde(default)]
    failed: Vec<ConditionFile>,
    minutes: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShareFile {
    field: String,
    set: SetFile,
    off: OffFile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetFile {
    #[serde(default, deserialize_with = "crate::not_null")]
    stage: Option<String>,
    action: String,
    input: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OffFile {
    when: Vec<ConditionFile>,
    action: String,
    input: Json,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadyFile {
    name: String,
    title: String,
    says: String,
    conditions: Vec<ConditionFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SettingFile {
    name: String,
    title: String,
    #[serde(rename = "type")]
    of: TypeFile,
    #[serde(default)]
    values: Vec<String>,
    #[serde(default)]
    value_titles: ValueTitles,
    at_least: Option<f64>,
    at_most: Option<f64>,
    value: Json,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreatesFile {
    #[serde(rename = "from")]
    _from: FromFile,
    title: String,
    says: String,
    input: Vec<InputFile>,
    changes: String,
    risk: Option<String>,
    seen_by_others: bool,
    can_be_undone: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EndsFile {
    title: String,
    says: String,
    changes: String,
    protects: String,
    risk: Option<String>,
    reads: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FromFile {
    Commit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InputFile {
    name: String,
    title: String,
    #[serde(rename = "type")]
    of: TypeFile,
    #[serde(default)]
    values: Vec<String>,
    #[serde(default)]
    value_titles: ValueTitles,
    at_least: Option<f64>,
    at_most: Option<f64>,
    #[serde(default)]
    optional: bool,
    starts_with: Option<String>,
    values_from: Option<String>,
    #[serde(default)]
    entries: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConditionFile {
    field: String,
    is: Option<Json>,
    at_least: Option<f64>,
    at_most: Option<f64>,
}

impl Kind {
    /// What the owner can change with an override, as it is without one.
    pub fn says(&self) -> OfKind<'_> {
        OfKind {
            actions: &self.actions,
            creates: self.creates.as_ref(),
            fields: &self.fields,
            settings: &self.settings,
        }
    }

    pub fn load(folder: &Path) -> Result<Self, Invalid> {
        let kind = Self::to_copy(folder)?;
        kind.has_no_git()?;
        Ok(kind)
    }

    /// The same for a folder that nothing runs in. A copy has only what the list of files shows.
    pub(crate) fn to_copy(folder: &Path) -> Result<Self, Invalid> {
        let folder = Folder::open(folder)?;
        let name = match (folder.holds(FILE)?, folder.holds(OLD)?) {
            (true, true) => {
                return Err(
                    folder.invalid("", "has both descriptions. Keep only artifact-type.json")
                );
            }
            (false, true) => OLD,
            _ => FILE,
        };
        let text = folder.text(name)?;
        let file: KindFile =
            object_of_this_format(&text).map_err(|why| folder.invalid(name, why))?;
        let kind = Self::of(file, folder.clone(), (name, text))
            .map_err(|why| folder.invalid(name, why))?;
        kind.program()?;
        Ok(kind)
    }

    fn of(
        file: KindFile,
        folder: Folder,
        manifest: (&'static str, String),
    ) -> Result<Self, String> {
        check_format(file.format)?;
        let (who, what) = file.name.split_once('/').unwrap_or(("", &file.name));
        check_name("name", who).and_then(|()| check_name("name", what)).map_err(|_| {
            "name must be who made it, a slash and what it is, in lowercase letters, digits and hyphens"
                .to_owned()
        })?;
        check_version(&file.version)?;
        check_line("title", &file.title, 60)?;
        file.icon
            .as_deref()
            .map_or(Ok(()), |icon| check_kind("icon", icon))?;
        check_line("description", &file.description, 1024)?;
        check_command(&file.command)?;
        ensure(
            !file.command.iter().any(|part| names_left_out(part)),
            || format!("command may not name {GIT} or {FINDER}"),
        )?;
        let limit = file.time_limit_seconds.unwrap_or(60);
        ensure((1..=300).contains(&limit), || {
            "timeLimitSeconds must be 1 to 300".into()
        })?;
        let every = file.every.unwrap_or(60);
        ensure((15..=86_400).contains(&every), || {
            "every must be 15 to 86400".into()
        })?;
        count("finds", file.finds.len(), 1, 8)?;
        for one in &file.finds {
            check_line("says", &one.says, 200)?;
            check_line("example", &one.example, 500)?;
            count("starts", one.starts.len(), 1, 16)?;
            for start in &one.starts {
                check_line("starts", start, 200)?;
            }
        }
        count("reaches", file.reaches.len(), 1, 16)?;
        for one in &file.reaches {
            check_line("reaches", one, 200)?;
        }
        if let Some(token) = &file.token {
            count("token", token.len(), 1, 16)?;
            for part in token {
                check_line("token", part, 200)?;
            }
        }
        count("fields", file.fields.len(), 1, 40)?;
        check_names("fields", file.fields.iter().map(|one| &one.name))?;
        let mut tones = BTreeMap::new();
        let mut fields = vec![];
        for one in file.fields {
            check_kind("fields", &one.name)?;
            ensure(one.name != VERSION, || {
                "version is in each artifact type already, so no field can have this name".into()
            })?;
            check_line("title", &one.title, 60)?;
            check_values(one.of, &one.values, &one.value_titles)?;
            ensure(!matches!(one.of, TypeFile::LongText), || {
                "only an input can be a long_text, because a long text in a reading is an entry"
                    .into()
            })?;
            for (value, tone) in one.tones {
                ensure(one.values.contains(&value), || {
                    "tones names something that is not one of the values".into()
                })?;
                tones.insert((one.name.clone(), value), tone);
            }
            fields.push(Titled {
                field: Field {
                    name: one.name,
                    of: one.of.into(),
                    per_version: one.per_version,
                },
                title: one.title,
                values: one.values,
                value_titles: one.value_titles,
            });
        }
        if let Some(service) = &file.service {
            check_line("service", service, 30)?;
            ensure(!service.to_ascii_lowercase().contains("orchard"), || {
                "service cannot contain Orchard".into()
            })?;
        }
        if let Some(supports) = &file.supports {
            supports.check(&fields)?;
        }
        count("entries", file.entries.len(), 0, 16)?;
        check_names("entries", file.entries.iter().map(|one| &one.name))?;
        for one in &file.entries {
            check_kind("entries", &one.name)?;
            check_line("title", &one.title, 60)?;
        }
        let entries: Vec<_> = file
            .entries
            .into_iter()
            .map(|one| (one.name, one.title))
            .collect();
        count("events", file.events.len(), 0, 40)?;
        check_names("events", file.events.iter().map(|one| &one.name))?;
        let events = file
            .events
            .into_iter()
            .map(|one| event(one, &fields, &entries));
        let events = events.collect::<Result<_, _>>()?;
        if let Some(parts) = &file.parts {
            check_line("title", &parts.title, 60)?;
            count("outcomes", parts.outcomes.len(), 0, 32)?;
            for (outcome, words) in &parts.outcomes {
                check_kind("outcomes", outcome)?;
                check_line("outcomes", words, 60)?;
            }
        }
        count("steps", file.steps.len(), 0, 8)?;
        let steps = file.steps.into_iter().map(|one| step(one, &fields));
        let steps = steps.collect::<Result<_, _>>()?;
        count("actions", file.actions.len(), 0, 16)?;
        check_names("actions", file.actions.iter().map(|one| &one.name))?;
        let asks_before: BTreeSet<String> = file
            .actions
            .iter()
            .filter(|a| a.asks_before)
            .map(|a| a.name.clone())
            .collect();
        let actions = file
            .actions
            .into_iter()
            .map(|one| action(one, &fields, &entries));
        let mut actions: Vec<KindAction> = actions.collect::<Result<_, _>>()?;
        if let Some(parts) = &file.parts {
            let ends: BTreeSet<_> = parts.outcomes.keys().cloned().collect();
            for one in &mut actions {
                one.parts = Some(ends.clone());
            }
        }
        let draft = file.draft.map(|one| draft(one, &fields, &actions));
        let draft = draft.transpose()?;
        let checks = file.checks.map(|one| checks(one, &fields)).transpose()?;
        let merge = file.merge.map(|one| merge(one, &fields)).transpose()?;
        // The owner can turn any of them into one that merges, such as a comment for a bot.
        let asks = |one: &KindAction| asks_before.contains(&one.name);
        ensure(merge.is_none() || actions.iter().all(asks), || {
            "an artifact type with merge needs asksBefore in every action, because somebody can put it on hold in \
             the last moment"
                .into()
        })?;
        ensure(
            file.share
                .as_ref()
                .is_none_or(|share| share.set.stage.is_none()),
            || "share.set.stage is reserved".into(),
        )?;
        if file.comparison {
            ensure(
                file.name == "orchard/pull-request"
                    && merge.is_some()
                    && draft.is_some()
                    && asks_before.contains("merge")
                    && asks_before.contains("make_ready"),
                || "comparison needs a pull request with merge and make_ready".into(),
            )?;
        }
        let share = file.share.map(|one| by_share(one, &fields, &actions));
        let share = share.transpose()?;
        let none = Values::new();
        let steps_of = |one: &ByShare| {
            [
                (one.set.clone(), none.clone()),
                (one.off.clone(), one.off_input.clone()),
            ]
        };
        for (step, says) in share.iter().flat_map(steps_of) {
            let action = actions.iter().find(|one| one.name == step);
            ensure(
                !action.is_some_and(|one| merges(&file.name, one, &says)),
                || {
                    format!(
                        "share cannot use {step}, because that counts as a merge and no schedule merges anything"
                    )
                },
            )?;
        }
        ensure(draft.is_none() || share.is_none(), || {
            "an artifact type cannot have both draft and share: a schedule moves a share by itself, and nothing \
             acts by itself at a draft"
                .into()
        })?;
        let taken = actions.iter().any(|one| one.name == CREATE);
        ensure(file.creates.is_none() || !taken, || {
            format!("an artifact type with creates cannot have an action with the name {CREATE}")
        })?;
        let creates = file.creates.map(creates).transpose()?;
        let taken = actions.iter().any(|one| one.name == END);
        ensure(file.ends.is_none() || !taken, || {
            format!("an artifact type with ends cannot have an action with the name {END}")
        })?;
        ensure(file.ends.is_none() || share.is_some(), || {
            "ends needs share, because only what everyone has can be taken away".into()
        })?;
        let ends = file.ends.map(|one| ends(one, &fields)).transpose()?;
        if let Some(place) = &file.place {
            check_line("title", &place.title, 60)?;
            check_line("example", &place.example, PLACE)?;
        }
        count("settings", file.settings.len(), 0, 16)?;
        check_names("settings", file.settings.iter().map(|one| &one.name))?;
        let settings = file.settings.into_iter().map(setting);
        let settings = settings.collect::<Result<_, _>>()?;
        let moments: BTreeSet<_> = file.moments.iter().copied().collect();
        ensure(moments.len() == file.moments.len(), || {
            "moments has one twice".into()
        })?;
        Ok(Self {
            service: file.service,
            supports: file.supports,
            name: file.name,
            version: file.version,
            title: file.title,
            icon: file.icon,
            description: file.description,
            command: file.command,
            time_limit: Duration::from_secs(limit),
            every: Duration::from_secs(every),
            finds: file.finds,
            fields,
            tones,
            entries,
            events,
            parts: file.parts,
            contains: file.contains,
            checks_comparison: file.comparison,
            draft,
            checks,
            merge,
            measures: file.measures,
            logs: file.logs,
            share,
            steps,
            asks_before,
            actions,
            creates,
            ends,
            place: file.place,
            settings,
            moments,
            reaches: file.reaches,
            token: file.token,
            manifest,
            has_panel: folder.file(PANEL).is_ok(),
            folder,
        })
    }

    pub fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// Everything in its folder, to tell whether that is still what the owner agreed to.
    pub fn files(&self) -> Result<Vec<(PathBuf, Vec<u8>)>, Invalid> {
        self.has_no_git()?;
        self.files_to_copy()
    }

    pub(crate) fn files_to_copy(&self) -> Result<Vec<(PathBuf, Vec<u8>)>, Invalid> {
        let files = self.folder.all(FILES, BYTES)?;
        // Never bind a command parsed from one description to the bytes of another.
        let mut descriptions = files
            .iter()
            .filter(|(path, _)| path == Path::new(FILE) || path == Path::new(OLD));
        let same = descriptions.next().is_some_and(|(path, bytes)| {
            path == Path::new(self.manifest.0)
                && std::str::from_utf8(bytes)
                    .is_ok_and(|text| text.replace("\r\n", "\n") == self.manifest.1)
        });
        if !same || descriptions.next().is_some() {
            return Err(self
                .folder
                .invalid("", "changed while being read. Try again"));
        }
        Ok(files)
    }

    /// What Git keeps is in no list of files, so nobody would see a change of it.
    fn has_no_git(&self) -> Result<(), Invalid> {
        match self.folder.holds(GIT)? {
            false => Ok(()),
            true => Err(self.folder.invalid(
                "",
                format!(
                    "has {GIT} at its top. Copy the files of the artifact type into a folder without it"
                ),
            )),
        }
    }

    /// Out of [`files`](Self::files), so it is the panel that was looked at with the rest.
    pub fn panel(files: &[(PathBuf, Vec<u8>)]) -> Option<&[u8]> {
        let panel = files.iter().find(|(place, _)| place == Path::new(PANEL));
        panel
            .map(|(_, bytes)| &**bytes)
            .filter(|bytes| bytes.len() <= LARGEST_PANEL)
    }

    /// Each step with whether it is reached. Nothing is left to do before the last one once that is.
    pub fn steps_at<'a>(&'a self, now: &'a Values) -> impl Iterator<Item = (&'a KindStep, bool)> {
        let over = self.steps.last().is_some_and(|last| last.holds(now));
        let steps = self.steps.iter();
        steps.map(move |one| (one, over || one.holds(now)))
    }

    pub fn action(&self, name: &str) -> Option<&KindAction> {
        self.actions.iter().find(|action| action.name == name)
    }

    /// The same, or how it opens a new one or takes one away. For words only: what this finds
    /// besides an action has a way of its own.
    pub fn described(&self, name: &str) -> Option<&KindAction> {
        let ends = self.ends.as_ref().map(|one| &one.action);
        let mut others = self.creates.iter().chain(ends);
        self.action(name)
            .or_else(|| others.find(|one| one.name == name))
    }

    pub fn event(&self, name: &str) -> Option<&KindEvent> {
        self.events.iter().find(|event| event.event.name == name)
    }

    /// The field that an event is about.
    pub fn field_of_event(&self, name: &str) -> Option<&Titled> {
        let (When::Changes(field)
        | When::Becomes(field, _)
        | When::RisesTo(field, _)
        | When::FallsTo(field, _)) = &self.event(name)?.event.when
        else {
            return None;
        };
        self.fields.iter().find(|one| one.field.name == *field)
    }

    /// Whether it wants to be asked about such a text.
    pub fn may_know(&self, text: &str) -> bool {
        let mut starts = self.finds.iter().flat_map(|one| &one.starts);
        starts.any(|start| text.starts_with(start.as_str()))
    }

    fn program(&self) -> Result<Vec<OsString>, Invalid> {
        command(&self.folder, &self.command)
    }

    pub fn find(&self, ask: Ask<'_>, text: &str) -> Result<Find, Problem> {
        let said = self.ask(ask, &json!({"question": "find", "text": text}))?;
        said.read(|lines| self.found(lines))
    }

    /// Exactly one answer for each of these. One that does not fit makes only that one unknown.
    pub fn look(&self, ask: Ask<'_>, all: &[ToLook]) -> Result<BTreeMap<String, Seen>, Problem> {
        self.look_and_note(ask, all, |_, _| {})
    }

    /// Report every reading of a requested entry, even if a second answer makes it ambiguous
    /// or some other line invalidates the batch. A hold in a complete reading still counts.
    pub fn look_and_note(
        &self,
        ask: Ask<'_>,
        all: &[ToLook],
        mut note: impl FnMut(&str, &Look),
    ) -> Result<BTreeMap<String, Seen>, Problem> {
        let asked = all.iter().map(|one| {
            let mut asked = json!({"id": one.id});
            self.tell(&mut asked, &one.settings);
            if !one.follow.is_empty() {
                let follow = one.follow.iter().map(|part| {
                    let mut asked = json!({"name": part.name, "version": part.version});
                    if part.own {
                        asked["own"] = json!(true);
                    }
                    asked
                });
                asked["follow"] = follow.collect();
            }
            if !one.contains.is_empty() {
                asked["contains"] = json!(one.contains);
            }
            if let Some((from, until)) = one.measure {
                asked["measure"] = json!({"from": moment(from), "until": moment(until)});
            }
            if let Some((from, until)) = one.logs {
                let (from, until) = (moment(from), moment(until));
                asked["logs"] = json!({"from": from, "until": until, "most": MOST_LOGS});
            }
            if let Some(version) = &one.diff {
                asked["diff"] = json!(version);
            }
            if one.why_failed {
                asked["whyFailed"] = json!(true);
            }
            asked
        });
        let asked: Vec<_> = asked.collect();
        let question = json!({"question": "look", "artifacts": asked});
        let said = self.collect_answers(ask, &question, None, |lines| {
            // A later failure cannot take back a hold that a complete reading reported.
            let _ = self.looked(all, lines, &mut note);
        })?;
        said.read(|lines| self.looked(all, lines, note))
    }

    /// Only an artifact type that has settings hears of them, so the others get the same lines as ever.
    fn tell(&self, line: &mut Json, settings: &Values) {
        if !self.settings.is_empty() {
            line["settings"] = to_json(settings);
        }
    }

    pub(crate) fn looked(
        &self,
        all: &[ToLook],
        lines: Vec<Line>,
        mut note: impl FnMut(&str, &Look),
    ) -> Result<BTreeMap<String, Seen>, String> {
        let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
        let mut unexpected = false;
        for mut line in lines {
            let id = line.remove("id");
            let asked = id
                .as_ref()
                .and_then(Json::as_str)
                .and_then(|id| all.iter().find(|one| one.id == id));
            let Some(asked) = asked else {
                unexpected = true;
                continue;
            };
            let one = self
                .seen(asked, line)
                .unwrap_or_else(|why| unknown(&refused(&why)));
            if let Seen::Reading(look) = &one {
                note(&asked.id, look);
            }
            let one = match seen.contains_key(&asked.id) {
                true => unknown("The program answered twice about it."),
                false => one,
            };
            seen.insert(asked.id.clone(), one);
        }
        if unexpected {
            return Err("it answered about something that nobody asked for".into());
        }
        for one in all {
            let missing = || unknown("The program said nothing about it.");
            seen.entry(one.id.clone()).or_insert_with(missing);
        }
        Ok(seen)
    }

    /// Read just the comparison for the signed-in owner. No action is requested.
    pub fn comparison(
        &self,
        ask: Ask<'_>,
        artifact: &str,
        version: &str,
        account: &str,
    ) -> Result<Comparison, Problem> {
        if !self.checks_comparison || account.is_empty() {
            return Err(Problem {
                why: Why::NotStarted("This program or account cannot check the comparison".into()),
                log: String::new(),
            });
        }
        let question = json!({"question":"comparison","artifact":{"id":artifact,"version":version},"account":account});
        self.ask(ask, &question)?.read(|lines| {
            let (answer, body) = one_answer(lines)?;
            if answer == "unknown" {
                return Err(text_of(Some(&body), "unknown")?.into());
            }
            ensure(answer == "comparison", || other(&answer))?;
            let read: Comparison =
                serde_json::from_value(body).map_err(|_| "No complete comparison.")?;
            let commit = |s: &str| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit());
            ensure(
                read.number > 0
                    && read.head == version
                    && commit(&read.head)
                    && commit(&read.tip)
                    && commit(&read.from)
                    && !read.base.is_empty()
                    && !read.repository.is_empty(),
                || "The comparison is incomplete or for another commit.".into(),
            )?;
            Ok(read)
        })
    }

    /// Everything that is no clear answer is unsure. Only a program that never started did nothing.
    pub fn act(&self, ask: Ask<'_>, act: &Act<'_>) -> (Acted, String) {
        self.act_checked(
            ask,
            act,
            None,
            &mut |_| Err("No permission to send.".into()),
        )
    }

    pub fn act_checked(
        &self,
        ask: Ask<'_>,
        act: &Act<'_>,
        account: Option<&str>,
        decide: &mut dyn FnMut(bool) -> Result<(), String>,
    ) -> (Acted, String) {
        let (acted, log, _) = self.act_observed(ask, act, account, None, decide);
        (acted, log)
    }

    /// Also says whether the program itself refused before the last question.
    /// Orchard stopping a program is no such refusal, even if both have the same words.
    pub fn act_observed(
        &self,
        ask: Ask<'_>,
        act: &Act<'_>,
        account: Option<&str>,
        comparison: Option<&Comparison>,
        decide: &mut dyn FnMut(bool) -> Result<(), String>,
    ) -> (Acted, String, bool) {
        let mut body = self.action_body(act, "act");
        if let Some(seen) = comparison {
            if !self.checks_comparison
                || account.is_none_or(str::is_empty)
                || seen.head != act.version
                || !matches!(act.action, "merge" | "make_ready")
                || !self.asks_before.contains(act.action)
            {
                return (
                    Acted::Refused(
                        "The program cannot check this comparison before sending.".into(),
                    ),
                    String::new(),
                    false,
                );
            }
            body["comparison"] = json!(seen);
        }
        // The others have no hold to look for.
        if act.merges && self.merge.is_some() {
            body["merges"] = json!(true);
        }
        if let Some(account) = account {
            body["account"] = json!(account);
        }
        if self.asks_before.contains(act.action) {
            let mut decision = None;
            let mut check = |send| {
                let answer = decide(send);
                if send || answer.is_err() {
                    decision = Some(answer.clone());
                }
                answer
            };
            let mut refused = false;
            let result = self.outcome(ask, &body, true, Some(&mut check), |lines| {
                let answer = self.acted_as(act.action, "act", lines)?;
                refused = matches!(answer, Acted::Refused(_));
                Ok(answer)
            });
            let by_program = refused && decision.as_ref().is_none_or(Result::is_ok);
            let (acted, log) = match decision {
                Some(Ok(())) if matches!(result.0, Acted::AccountChanged(_)) => (
                    Acted::Unsure(
                        "The program reported a changed account after permission.".into(),
                    ),
                    result.1,
                ),
                Some(Ok(())) => result,
                Some(Err(why)) => (Acted::Refused(why), result.1),
                None => {
                    let acted = match result.0 {
                        known
                        @ (Acted::Refused(_) | Acted::AccountChanged(_) | Acted::Held(..)) => known,
                        Acted::Unsure(why) => Acted::Refused(format!(
                            "{why} It had not asked for permission to send yet."
                        )),
                        Acted::Did { .. } | Acted::DidNot(_) => {
                            Acted::Refused("The program never asked for permission to send.".into())
                        }
                    };
                    (acted, result.1)
                }
            };
            return (acted, log, by_program);
        }
        let (acted, log) = self.outcome(ask, &body, true, None, |lines| {
            self.acted_as(act.action, "act", lines)
        });
        (acted, log, false)
    }

    /// Asks whether that operation happened. It changes nothing.
    pub fn did_it(&self, ask: Ask<'_>, act: &Act<'_>) -> (Acted, String) {
        self.outcome(
            ask,
            &self.action_body(act, "did_it"),
            false,
            None,
            |lines| self.acted_as(act.action, "did_it", lines),
        )
    }

    /// Takes this one away for good. The question has no action and no input, so nothing that can
    /// choose those ever asks it.
    pub fn end(&self, ask: Ask<'_>, act: &Act<'_>) -> (Acted, String) {
        let mut body = json!({
            "question": END,
            "artifact": {"id": act.artifact, "version": act.version},
            "operation": act.operation,
        });
        self.tell(&mut body, act.settings);
        self.outcome(ask, &body, true, None, |lines| {
            self.acted_as(END, "act", lines)
        })
    }

    fn action_body(&self, act: &Act<'_>, question: &str) -> Json {
        let mut body = json!({
            "question": question,
            "artifact": {"id": act.artifact, "version": act.version},
            "action": act.action,
            "input": to_json(act.input),
            "operation": act.operation,
        });
        self.tell(&mut body, act.settings);
        body
    }

    /// Whatever it says, only a look at the place itself tells whether there is one now.
    pub fn create(&self, ask: Ask<'_>, new: &Create<'_>) -> (Acted, String) {
        let mut body = json!({
            "question": CREATE,
            "place": new.place,
            "commit": {"id": new.commit, "branch": new.branch, "base": new.base},
            "input": to_json(new.input),
            "operation": new.operation,
        });
        self.tell(&mut body, new.settings);
        self.outcome(ask, &body, true, None, |lines| {
            self.created(new.place, lines)
        })
    }

    fn outcome(
        &self,
        ask: Ask<'_>,
        body: &Json,
        changes: bool,
        decide: Option<&mut dyn FnMut(bool) -> Result<(), String>>,
        read: impl FnOnce(Vec<Line>) -> Result<Acted, String>,
    ) -> (Acted, String) {
        let answered = self.ask_with(ask, body, decide).and_then(|said| {
            let log = said.log.clone();
            Ok((said.read(read)?, log))
        });
        answered.unwrap_or_else(|problem| {
            let why = problem.why.to_string();
            let acted = match problem.why {
                Why::NotStarted(_) if changes => Acted::Refused(why),
                _ => Acted::Unsure(why),
            };
            (acted, problem.log)
        })
    }

    pub fn at_moment(&self, ask: Ask<'_>, at: &AtMoment<'_>) -> Result<Vec<Proposed>, Problem> {
        let mut moment = json!({
            "id": at.id,
            "name": at.moment.name(),
            "at": at.at,
            "task": {"id": at.task.0, "title": at.task.1},
        });
        if let Some((id, name)) = at.phase {
            moment["phase"] = json!({"id": id, "name": name});
        }
        if let Some(commit) = at.commit {
            moment["commit"] = json!(commit);
        }
        let artifact = json!({"id": at.artifact, "version": at.version});
        let mut body = json!({"question": "moment", "moment": moment, "artifact": artifact});
        self.tell(&mut body, at.settings);
        let said = self.ask(ask, &body)?;
        said.read(|lines| self.proposals(lines))
    }

    pub(crate) fn proposals(&self, lines: Vec<Line>) -> Result<Vec<Proposed>, String> {
        let (answer, body) = one_answer(lines)?;
        ensure(answer == "proposals", || other(&answer))?;
        let all = body.as_array().filter(|all| all.len() <= 4);
        let all = all.ok_or("proposals must be a list of 4 at most")?;
        all.iter().map(|one| self.proposed(one)).collect()
    }

    fn proposed(&self, one: &Json) -> Result<Proposed, String> {
        let fields = fields_of(one, &["action", "input", "why"])?;
        let name = text_of(fields.get("action"), "action")?;
        let action = self
            .action(name)
            .ok_or("a proposal has an action that this artifact type does not have")?;
        let input = values_of(fields.get("input").unwrap_or(&Json::Null))?;
        check_input(&action.inputs, &input)?;
        let why = says(fields.get("why").unwrap_or(&Json::Null))?;
        Ok(Proposed {
            action: name.into(),
            input,
            why,
        })
    }

    /// Everything that it said before `done`, one object for each line.
    pub(crate) fn ask(&self, ask: Ask<'_>, question: &Json) -> Result<Answers, Problem> {
        self.ask_with(ask, question, None)
    }

    pub(crate) fn ask_with(
        &self,
        ask: Ask<'_>,
        question: &Json,
        decide: Option<&mut dyn FnMut(bool) -> Result<(), String>>,
    ) -> Result<Answers, Problem> {
        self.collect_answers(ask, question, decide, |_| {})
    }

    fn collect_answers(
        &self,
        ask: Ask<'_>,
        question: &Json,
        mut decide: Option<&mut dyn FnMut(bool) -> Result<(), String>>,
        incomplete: impl FnOnce(Vec<Line>),
    ) -> Result<Answers, Problem> {
        let mut log = Log::default();
        let mut lines = vec![];
        let mut done = false;
        let ran = self
            .program()
            .map_err(|why| Why::NotStarted(why.to_string()));
        let ran = ran.and_then(|program| {
            let mut whole = question.clone();
            whole["format"] = json!(FORMAT);
            let call = Call {
                wrapped: false,
                program,
                folder: self.folder.path(),
                input: whole.to_string() + "\n",
                env: ask.env,
                stop: ask.stop,
                limit: self.time_limit,
                patience: PATIENCE,
            };
            (ask.may_start)().map_err(Why::NotStarted)?;
            let (send, receive) = std::sync::mpsc::channel();
            let mut send = Some(send);
            let mut preparing = false;
            call.converse(&mut log, decide.is_some().then_some(receive), &mut |line| {
                ensure(!done, || "it wrote a line after done".into())?;
                let line: Map<String, Json> = serde_json::from_str(line)
                    .map_err(|_| "a line is no JSON object".to_owned())?;
                if line.contains_key("mayI") || line.contains_key("prepareMerge") {
                    let prepare = line.get("prepareMerge") == Some(&Json::Bool(true));
                    let allowed = prepare
                        && !preparing
                        && (question["merges"] == true || question["action"] == "merge");
                    ensure(
                        lines.is_empty()
                            && line.len() == 1
                            && (allowed || line.get("mayI") == Some(&Json::Bool(true))),
                        || "Invalid last question.".into(),
                    )?;
                    let check = decide.as_mut().ok_or("Unexpected last question.")?;
                    let reply = match check(!prepare) {
                        Ok(()) if prepare => json!({"ready":true}),
                        Ok(()) => json!({"yes":true}),
                        Err(why) => json!({"no":why}),
                    };
                    send.as_ref()
                        .ok_or("Unexpected last question.")?
                        .send(format!("{reply}\n"))
                        .map_err(|_| "The program closed its input.".to_owned())?;
                    if prepare && reply.get("ready").is_some() {
                        preparing = true;
                    } else {
                        decide = None;
                        send = None;
                    }
                    return Ok(());
                }
                match line.get("done") {
                    Some(Json::Bool(true)) if line.len() == 1 => done = true,
                    Some(_) => return Err("done has to stand alone and be true".into()),
                    None => lines.push(without_secrets(line, ask.hide)),
                }
                Ok(())
            })
        });
        let ran = ran.and_then(|()| {
            ensure(done, || "it never said it was done".into()).map_err(Why::Unfinished)
        });
        let log = (ask.hide)(&log.into_text());
        match ran {
            Ok(()) => Ok(Answers { lines, log }),
            Err(why) => {
                incomplete(lines);
                Err(Problem { why, log })
            }
        }
    }

    fn seen(&self, asked: &ToLook, mut line: Line) -> Result<Seen, String> {
        let denied = self.supports.is_some()
            && line.contains_key("unknown")
            && line.get("denied") == Some(&Json::Bool(true));
        if denied {
            line.remove("denied");
        }
        let not_before = match line.contains_key("unknown") {
            true => line.remove("notBefore").as_ref().map(time_of).transpose()?,
            false => None,
        };
        let mut line = line.into_iter();
        let (Some((answer, body)), None) = (line.next(), line.next()) else {
            return Err("an answer needs exactly one of reading, unknown and gone".into());
        };
        match &*answer {
            "reading" => Ok(Seen::Reading(Box::new(self.reading(asked, &body)?))),
            "unknown" if denied => Ok(Seen::Denied(says(&body)?, not_before)),
            "unknown" => Ok(Seen::Unknown(says(&body)?, not_before)),
            "gone" => Ok(Seen::Gone(says(&body)?)),
            _ => Err(other(&answer)),
        }
    }

    fn reading(&self, asked: &ToLook, body: &Json) -> Result<Look, String> {
        const KNOWN: [&str; 16] = [
            "details",
            "title",
            "link",
            "version",
            "changedAt",
            "fields",
            "entries",
            "more",
            "data",
            "actsAs",
            "place",
            "parts",
            "contains",
            "measured",
            "logs",
            "whyFailed",
        ];
        if self.supports.is_some() {
            ensure(
                json!({"id":asked.id,"reading":body}).to_string().len() <= LARGEST_DATA,
                || "answer exceeds 256 KiB".into(),
            )?;
        }
        let body = fields_of(body, &KNOWN)?;
        let version = line_of(body.get("version"), "version", 200)?;
        let given = body
            .get("fields")
            .and_then(Json::as_object)
            .ok_or("fields must be an object")?;
        let mut fields = Values::new();
        for (name, value) in given {
            let known = self.fields.iter().find(|one| one.field.name == *name);
            let known = known.ok_or_else(|| {
                format!(
                    "fields has{}, which artifact-type.json does not have",
                    crate::named(name, "")
                )
            })?;
            if !value.is_null() {
                if self.state_field() == Some(name)
                    && value
                        .as_str()
                        .is_some_and(|v| !known.values.iter().any(|x| x == v))
                {
                    continue;
                }
                let exact = self.supports.as_ref().and_then(|s| s.basis.as_ref()) == Some(name);
                let field = if exact {
                    Value::Text(line_of(Some(value), name, SAYS)?)
                } else {
                    field_value(known, value)?
                };
                fields.insert(name.clone(), field);
            }
        }
        let listed = body
            .get("entries")
            .map(|all| all.as_array().ok_or("entries must be a list"));
        let listed = listed.transpose()?.map_or(&[][..], |all| all);
        ensure(listed.len() <= MOST_ENTRIES, || {
            format!("entries has more than {MOST_ENTRIES}, so say only the newest ones and `more`")
        })?;
        let (mut entries, mut signed) = (vec![], vec![]);
        let mut ids = BTreeSet::new();
        let discussion_denied = body
            .get("details")
            .and_then(|d| d.pointer("/parts/discussion/status"))
            .is_some_and(|s| s == "denied");
        for one in listed {
            let (entry, by) = self.entry(one)?;
            ensure(ids.insert(entry.id.clone()), || {
                "two entries have the same ID".into()
            })?;
            if discussion_denied
                && !self.events.iter().any(|event| {
                    event.role.is_some()
                        && matches!(&event.event.when, When::Entry(sort) if sort == &entry.sort)
                })
            {
                continue;
            }
            entries.push(entry);
            signed.push(by);
        }
        let more = body
            .get("more")
            .map_or(Some(false), Json::as_bool)
            .ok_or("more must be true or false")?;
        let data = body.get("data").cloned().unwrap_or_else(|| json!({}));
        ensure(data.is_object(), || "data must be an object".into())?;
        let data = data.to_string();
        ensure(data.len() <= LARGEST_DATA, || {
            "data is larger than 256 KB".into()
        })?;
        let acts_as = body
            .get("actsAs")
            .map(|name| {
                if self.supports.is_some() || asked.exact_account {
                    line_of(Some(name), "actsAs", NAME)
                } else {
                    prose(name, "actsAs", NAME).map(|text| one_line(&text))
                }
            })
            .transpose()?;
        let parts = body.get("parts");
        let parts = parts
            .map(|parts| self.parts(&asked.follow, parts))
            .transpose()?;
        let look = Look {
            details: self.details(asked, &version, &fields, &ids, body.get("details"))?,
            title: one_line(&prose(
                body.get("title").unwrap_or(&Json::Null),
                "title",
                TITLE,
            )?),
            link: link_of(body.get("link"))?,
            place: self.place_of(body.get("place"))?,
            acts_as,
            reading: Reading {
                version,
                source_at: body.get("changedAt").map(changed_at).transpose()?,
                fields,
                entries,
                more,
            },
            signed,
            data,
            parts,
            contains: self.contained(&asked.contains, body.get("contains"))?,
            measured: (body.get("measured"))
                .map(|given| self.measured(asked.measure, given))
                .transpose()?,
            logs: (body.get("logs"))
                .map(|given| self.logs(asked.logs, given))
                .transpose()?,
            why_failed: self.why_failed(asked.why_failed, body.get("whyFailed"))?,
        };
        Ok(look.with_parts())
    }

    /// One answer for each that was asked, so a program that says nothing about one cannot tell.
    fn contained(
        &self,
        asked: &[String],
        given: Option<&Json>,
    ) -> Result<Option<Vec<Contained>>, String> {
        if !self.contains {
            let why = || "it has contains, and artifact-type.json does not say so".into();
            return ensure(given.is_none(), why).map(|()| None);
        }
        let given = given.map(|all| all.as_array().ok_or("contains must be a list"));
        let given = given.transpose()?.map_or(&[][..], |all| all);
        let mut answers = BTreeMap::new();
        for one in given {
            let one = fields_of(one, &["version", "is", "says", "link"])?;
            let version = line_of(one.get("version"), "version", 200)?;
            ensure(asked.contains(&version), || {
                "contains has a change that nobody asked about".into()
            })?;
            let is = Contains::named(text_of(one.get("is"), "is")?);
            let contained = Contained {
                version: version.clone(),
                is: is.ok_or("contains needs yes, no or cannot_tell")?,
                says: one_line(&says(one.get("says").unwrap_or(&Json::Null))?),
                link: beside_text(one.get("link"))?,
                last: None,
                asked: true,
            };
            ensure(answers.insert(version, contained).is_none(), || {
                "contains has the same change twice".into()
            })?;
        }
        let silent = |version: &String| {
            Contained::cannot_tell(version, "The program said nothing about it.")
        };
        let all = asked.iter();
        let all = all.map(|one| answers.remove(one).unwrap_or_else(|| silent(one)));
        Ok(Some(all.collect()))
    }

    /// The end of what each of them said. A program that cannot tell leaves it out.
    fn why_failed(
        &self,
        asked: bool,
        given: Option<&Json>,
    ) -> Result<Option<Vec<WhyFailed>>, String> {
        let Some(given) = given else {
            return Ok(asked.then(Vec::new));
        };
        ensure(self.checks.is_some(), || {
            "it has whyFailed, and artifact-type.json does not have checks".into()
        })?;
        ensure(asked, || "it has whyFailed, and nobody asked for it".into())?;
        let given = given.as_array().ok_or("whyFailed must be a list")?;
        ensure(given.len() <= MOST_FAILED, || {
            format!("whyFailed has more than {MOST_FAILED}")
        })?;
        // A check has the name that somebody gave it, and it is cleaned as in the field that `failed` names.
        let all = given.iter().map(|one| {
            let one = fields_of(one, &["name", "says"])?;
            let text =
                |name: &str, longest| prose(one.get(name).unwrap_or(&Json::Null), name, longest);
            Ok(WhyFailed {
                name: one_line(&text("name", SAYS)?),
                says: text("says", LONGEST_WHY)?,
            })
        });
        let mut all = all.collect::<Result<Vec<_>, String>>()?;
        // One that says nothing costs only itself. Else a name of somebody else's would hide the whole reading.
        all.retain(|one| !one.name.is_empty() && !one.says.is_empty());
        Ok(Some(all))
    }

    /// Nobody asked about another time, so an answer about one is none.
    fn measured(&self, asked: Option<(i64, i64)>, given: &Json) -> Result<Measurement, String> {
        ensure(self.measures, || {
            "it has measured, and artifact-type.json does not say measures".into()
        })?;
        let (first, last) = asked.ok_or("it has measured, and nobody asked for a time")?;
        if let Some(empty) = given.get("emptyUntil") {
            fields_of(given, &["emptyUntil"])?;
            let at = moment_of(&time_of(empty)?).ok_or("emptyUntil needs a real time")?;
            ensure(first < at && at <= last, || {
                "emptyUntil needs a line in the time that was asked for".into()
            })?;
            return Ok(Measurement::EmptyUntil(at));
        }
        let given = fields_of(given, &["highest", "lowest", "samples", "from", "until"])?;
        let one = |name: &str| {
            let value = given.get(name).and_then(number);
            value.ok_or_else(|| format!("measured needs the number {name}"))
        };
        let at = |name: &str| {
            let time = time_of(given.get(name).unwrap_or(&Json::Null))?;
            moment_of(&time).ok_or_else(|| format!("{name} is no day or hour that there is"))
        };
        let measured = Measured {
            highest: one("highest")?,
            lowest: one("lowest")?,
            samples: one("samples")?,
            from: at("from")?,
            until: at("until")?,
        };
        let is_in = first <= measured.from && measured.until <= last;
        ensure(is_in && measured.from <= measured.until, || {
            "measured needs from and until in the time that was asked for".into()
        })?;
        let fits = measured.lowest <= measured.highest && measured.samples >= 0.0;
        ensure(fits, || {
            "measured needs a lowest that is no more than its highest, and samples from 0".into()
        })?;
        Ok(Measurement::Values(measured))
    }

    fn logs(&self, asked: Option<(i64, i64)>, given: &Json) -> Result<Logs, String> {
        ensure(self.logs, || {
            "it has logs, and artifact-type.json does not say so".into()
        })?;
        asked.ok_or("it has logs, and nobody asked for a time")?;
        let given = fields_of(given, &["text", "whole"])?;
        let text = text_of(given.get("text"), "text")?;
        ensure(text.len() <= MOST_LOGS, || {
            format!("logs has more than {MOST_LOGS} bytes, so cut it and say that it is not whole")
        })?;
        let whole = given.get("whole").and_then(Json::as_bool);
        Ok(Logs {
            text: text.into(),
            whole: whole.ok_or("logs needs whole, true or false")?,
        })
    }

    fn parts(&self, follow: &[Follow], given: &Json) -> Result<Followed, String> {
        let known = self
            .parts
            .as_ref()
            .ok_or("artifact-type.json has no parts")?;
        let all = given.as_array().ok_or("parts must be a list")?;
        let (mut parts, mut runs) = (vec![], BTreeSet::new());
        for one in all {
            let one = fields_of(one, &["name", "version", "run", "state", "outcome", "link"])?;
            let state = text_of(one.get("state"), "state")?;
            let mut states = PartState::ALL.into_iter();
            let state = states.find(|one| one.name() == state && *one != PartState::Missing);
            let outcome = one.get("outcome");
            let outcome = outcome
                .map(|one| text_of(Some(one), "outcome"))
                .transpose()?;
            ensure(
                outcome.is_none_or(|one| known.outcomes.contains_key(one)),
                || "a part has an outcome that artifact-type.json does not have".into(),
            )?;
            let part = Part {
                name: line_of(one.get("name"), "name", 200)?,
                version: line_of(one.get("version"), "version", 200)?,
                run: line_of(one.get("run"), "run", 200)?,
                state: state.ok_or("a part must be running, passed, failed or skipped")?,
                outcome: outcome.map(Into::into),
                link: beside_text(one.get("link"))?,
            };
            let is_asked = |one: &Follow| one.name == part.name && one.version == part.version;
            ensure(follow.iter().any(is_asked), || {
                "parts has one that nobody asked about".into()
            })?;
            ensure(runs.insert((part.name.clone(), part.run.clone())), || {
                "parts has the same run twice".into()
            })?;
            parts.push(part);
        }
        let of = |one: &Follow| {
            let same = |part: &&Part| part.name == one.name && part.version == one.version;
            parts.iter().filter(same).count()
        };
        ensure(follow.iter().all(|one| of(one) <= MOST_RUNS), || {
            format!("parts has more than {MOST_RUNS} runs of one, so say only the newest ones")
        })?;
        let asked = follow.iter();
        Ok(Followed {
            asked: asked
                .map(|one| (one.name.clone(), one.version.clone()))
                .collect(),
            runs: parts,
        })
    }

    fn place_of(&self, value: Option<&Json>) -> Result<Option<String>, String> {
        ensure(value.is_none() || self.place.is_some(), || {
            "it has a place, and artifact-type.json says nothing about places".into()
        })?;
        value.map(|_| line_of(value, "place", PLACE)).transpose()
    }

    pub(crate) fn found(&self, lines: Vec<Line>) -> Result<Find, String> {
        let (answer, body) = one_answer(lines)?;
        match &*answer {
            "found" => Ok(Find::Found(self.named(&body)?)),
            "not_mine" => Ok(Find::NotMine(says(&body)?)),
            "failed" => Ok(Find::Failed(says(&body)?)),
            _ => Err(other(&answer)),
        }
    }

    /// `question` is `act` or `did_it`.
    pub(crate) fn acted_as(
        &self,
        action: &str,
        question: &str,
        lines: Vec<Line>,
    ) -> Result<Acted, String> {
        let (answer, body) = one_answer(lines)?;
        match (&*answer, question) {
            ("did", _) => {
                let act = self.action(action);
                if body.get("made").is_some()
                    && act.is_some_and(|one| {
                        one.effect == Some(orchard_core::effective::Effect::Comment)
                    })
                {
                    return Err("An action declared as a comment cannot return made. Declare a change if it creates something.".into());
                }
                self.did(
                    &body,
                    act.is_some_and(|one| one.later.is_some()),
                    question == "act",
                )
            }
            ("accountChanged", "act") if self.asks_before.contains(action) => {
                Ok(Acted::AccountChanged(says(&body)?))
            }
            ("held", "act") if self.merge.is_some() && self.action(action).is_some() => {
                if body.is_string() {
                    return Ok(Acted::Held(says(&body)?, None));
                }
                let held = fields_of(&body, &["says", "version"])?;
                let why = says(&body["says"])?;
                let version = line_of(held.get("version"), "version", 200)?;
                Ok(Acted::Held(why, Some(version)))
            }
            ("refused", "act") => Ok(Acted::Refused(says(&body)?)),
            ("did_not", "did_it") => Ok(Acted::DidNot(says(&body)?)),
            ("unsure", _) => Ok(Acted::Unsure(says(&body)?)),
            _ => Err(other(&answer)),
        }
    }

    /// What came of `create` at this place.
    pub(crate) fn created(&self, place: &str, mut lines: Vec<Line>) -> Result<Acted, String> {
        let made = lines
            .first_mut()
            .and_then(|line| line.get_mut("did")?.get_mut("made")?.as_object_mut());
        if let Some(made) = made {
            let at = made.remove("place");
            ensure(at.as_ref().and_then(Json::as_str) == Some(place), || {
                "it made something in another place".into()
            })?;
        }
        let acted = self.acted_as(CREATE, "act", lines)?;
        let named = !matches!(acted, Acted::Did { made: None, .. });
        ensure(named, || "it does not say what it made".into())?;
        Ok(acted)
    }

    fn did(&self, body: &Json, can_ask: bool, direct: bool) -> Result<Acted, String> {
        let body = fields_of(body, &["says", "asked", "version", "made", "entry"])?;
        let asked = match body.get("asked") {
            None => false,
            Some(Json::Bool(true)) if can_ask => true,
            Some(_) => return Err("asked has to be true, and its action needs later".into()),
        };
        let optional = |name: &str| {
            body.get(name)
                .map(|_| line_of(body.get(name), name, 200))
                .transpose()
        };
        Ok(Acted::Did {
            says: says(body.get("says").unwrap_or(&Json::Null))?,
            asked,
            version: optional("version")?,
            direct,
            made: body.get("made").map(|made| self.named(made)).transpose()?,
            entry: optional("entry")?,
        })
    }

    fn named(&self, body: &Json) -> Result<Named, String> {
        let body = fields_of(body, &["id", "title", "link", "place"])?;
        Ok(Named {
            id: line_of(body.get("id"), "id", 500)?,
            title: one_line(&prose(
                body.get("title").unwrap_or(&Json::Null),
                "title",
                TITLE,
            )?),
            link: link_of(body.get("link"))?,
            place: self.place_of(body.get("place"))?,
        })
    }

    fn entry(&self, one: &Json) -> Result<(Entry, Signed), String> {
        let one = fields_of(
            one,
            &[
                "id", "type", "by", "text", "at", "link", "about", "where", "replyTo", "for",
            ],
        )?;
        let sort = text_of(one.get("type"), "type")?;
        ensure(self.entries.iter().any(|(name, _)| name == sort), || {
            "an entry has a type that artifact-type.json does not have".into()
        })?;
        let by = one
            .get("by")
            .map(|by| fields_of(by, &["id", "name"]))
            .transpose()?;
        let by_id = by.and_then(|by| by.get("id"));
        let name = by
            .map(|by| prose(by.get("name").unwrap_or(&Json::Null), "name", NAME))
            .transpose()?;
        let entry = Entry {
            id: line_of(one.get("id"), "id", 200)?,
            sort: sort.into(),
            text: prose(one.get("text").unwrap_or(&Json::Null), "text", TEXT)?,
            about: one
                .get("about")
                .map(|_| line_of(one.get("about"), "about", 200))
                .transpose()?,
        };
        let signed = Signed {
            recipient: one
                .get("for")
                .map(|value| {
                    ensure(
                        self.events.iter().any(|event| {
                            event.role.is_some()
                                && matches!(&event.event.when,When::Entry(name) if name == sort)
                        }),
                        || "for needs a review request".into(),
                    )?;
                    review::subject(value)?;
                    Ok::<_, String>(value.to_string())
                })
                .transpose()?,
            by_id: by_id.map(|_| line_of(by_id, "by", 200)).transpose()?,
            by: name.map(|name| one_line(&name)),
            at: one.get("at").map(time_of).transpose()?,
            link: beside_text(one.get("link"))?,
            place: one
                .get("where")
                .map(|_| line_of(one.get("where"), "where", 300))
                .transpose()?,
            reply_to: one
                .get("replyTo")
                .map(|_| line_of(one.get("replyTo"), "replyTo", 200))
                .transpose()?,
        };
        Ok((entry, signed))
    }
}

pub(crate) type Line = Map<String, Json>;

pub(crate) struct Answers {
    pub lines: Vec<Line>,
    pub log: String,
}

impl Answers {
    fn read<T>(self, read: impl FnOnce(Vec<Line>) -> Result<T, String>) -> Result<T, Problem> {
        read(self.lines).map_err(|why| Problem {
            why: Why::BadReport(why),
            log: self.log,
        })
    }
}

/// For a question with one answer, which is an object with one field.
fn one_answer(lines: Vec<Line>) -> Result<(String, Json), String> {
    let mut all = lines.into_iter().flatten();
    match (all.next(), all.next()) {
        (Some(answer), None) => Ok(answer),
        (None, _) => Err("it gave no answer".into()),
        _ => Err("it gave more than one answer".into()),
    }
}

fn unknown(why: &str) -> Seen {
    Seen::Unknown(why.into(), None)
}

fn refused(why: &str) -> String {
    format!("The program said something about it that Orchard refuses: {why}.")
}

fn other(answer: &str) -> String {
    format!(
        "an answer{} does not fit this question",
        crate::named(answer, "")
    )
}

fn fields_of<'a>(value: &'a Json, known: &[&str]) -> Result<&'a Map<String, Json>, String> {
    let fields = value
        .as_object()
        .ok_or("a part of the answer must be an object")?;
    match fields.keys().find(|name| !known.contains(&name.as_str())) {
        Some(name) => Err(format!(
            "it has{}, which is not in the contract",
            match crate::named(name, "") {
                unnamed if unnamed.is_empty() => " a field".into(),
                named => named,
            }
        )),
        None => Ok(fields),
    }
}

fn text_of<'a>(value: Option<&'a Json>, field: &str) -> Result<&'a str, String> {
    value
        .and_then(Json::as_str)
        .ok_or_else(|| format!("{field} must be a text"))
}

/// Orchard compares these, so they stay exactly what they are.
fn line_of(value: Option<&Json>, field: &str, longest: usize) -> Result<String, String> {
    let text = text_of(value, field)?;
    check_line(field, text, longest)?;
    Ok(text.into())
}

/// Words of others, without what could hide in them, and cut if they are too long.
fn prose(value: &Json, field: &str, longest: usize) -> Result<String, String> {
    let text = inert(text_of(Some(value), field)?);
    Ok(match text.char_indices().nth(longest) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    })
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn says(value: &Json) -> Result<String, String> {
    let said = one_line(&prose(value, "the answer", SAYS)?);
    ensure(!said.is_empty(), || "an answer needs a sentence".into())?;
    Ok(said)
}

// A link beside a comment, run or deployment is just for display. Keep
// its words even when the address cannot be offered.
fn beside_text(value: Option<&Json>) -> Result<Option<String>, String> {
    let link = value.map(|v| text_of(Some(v), "link")).transpose()?;
    Ok(link.filter(|s| is_kind_link(s)).map(str::to_owned))
}

fn link_of(value: Option<&Json>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let link = text_of(Some(value), "link")?;
    ensure(is_kind_link(link), || {
        "link must start with http:// or https://".into()
    })?;
    Ok(Some(link.into()))
}

/// Whether a whole string from an artifact type may be offered as an outside address.
pub fn is_kind_link(link: &str) -> bool {
    let place = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"));
    let fits = place.is_some_and(|place| {
        let host = place
            .trim_start_matches('/')
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default();
        !place.is_empty()
            && !host.contains('%')
            && place.bytes().all(|b| (b'!'..=b'~').contains(&b))
    });
    fits && link.len() <= 2000
}

fn time_of(value: &Json) -> Result<String, String> {
    let time = text_of(Some(value), "a time")?;
    let shape = |(at, b): (usize, u8)| match at {
        4 | 7 => b == b'-',
        10 => b == b'T',
        13 | 16 => b == b':',
        _ => b.is_ascii_digit(),
    };
    let rest = time.get(19..).and_then(|rest| rest.strip_suffix('Z'));
    let rest = rest.is_some_and(|rest| {
        let digits = rest.strip_prefix('.');
        rest.is_empty()
            || digits.is_some_and(|d| {
                (1..=9).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit())
            })
    });
    ensure(rest && time.bytes().take(19).enumerate().all(shape), || {
        "a time must look like 2026-12-25T08:00:00Z".into()
    })?;
    Ok(time.into())
}

fn changed_at(value: &Json) -> Result<i64, String> {
    moment_of(&time_of(value)?).ok_or_else(|| "changedAt is no day or hour that there is".into())
}

fn field_value(field: &Titled, value: &Json) -> Result<Value, String> {
    let name = &field.field.name;
    let wrong = |what: &str| format!("{name} must be {what}");
    match field.field.of {
        Type::Number => number(value)
            .map(Value::Number)
            .ok_or_else(|| wrong("a number")),
        Type::YesNo => value
            .as_bool()
            .map(Value::YesNo)
            .ok_or_else(|| wrong("true or false")),
        Type::Time => time_of(value).map(Value::Text),
        Type::Link => Ok(Value::Text(link_of(Some(value))?.unwrap_or_default())),
        Type::Text | Type::LongText => Ok(Value::Text(one_line(&prose(value, name, SAYS)?))),
        Type::Choice => {
            let one = value
                .as_str()
                .filter(|one| field.values.iter().any(|value| value == one));
            one.map(|one| Value::Text(one.into()))
                .ok_or_else(|| wrong("one of its values"))
        }
    }
}

fn number(value: &Json) -> Option<f64> {
    value.as_f64().filter(|n| n.abs() <= EXACT)
}

/// A plain value, as it is in an input or a rule.
pub fn value_of(value: &Json) -> Option<Value> {
    match value {
        Json::Bool(yes) => Some(Value::YesNo(*yes)),
        Json::Number(_) => number(value).map(Value::Number),
        Json::String(text) => Some(Value::Text(text.clone())),
        _ => None,
    }
}

pub(crate) fn values_of(value: &Json) -> Result<Values, String> {
    let all = value.as_object().ok_or("input must be an object")?;
    let all = all
        .iter()
        .map(|(name, value)| Some((name.clone(), value_of(value)?)));
    all.collect::<Option<_>>()
        .ok_or_else(|| "an input must be a text, a number, true or false".into())
}

/// A whole number stays one, because a program in some languages tells 25 from 25.0.
#[allow(
    clippy::cast_possible_truncation,
    reason = "only for whole numbers that it holds exactly"
)]
pub fn json_of(value: &Value) -> Json {
    match value {
        Value::YesNo(yes) => json!(yes),
        Value::Number(n) if n.fract() == 0.0 && n.abs() <= EXACT => json!(*n as i64),
        Value::Number(n) => json!(n),
        Value::Text(text) => json!(text),
    }
}

pub fn to_json(values: &Values) -> Json {
    let all = values
        .iter()
        .map(|(name, value)| (name.clone(), json_of(value)));
    Json::Object(all.collect())
}

pub(crate) fn count(field: &str, is: usize, least: usize, most: usize) -> Checked {
    ensure((least..=most).contains(&is), || {
        format!("{field} needs {least} to {most} entries")
    })
}

fn check_names<'a>(field: &str, names: impl Iterator<Item = &'a String>) -> Checked {
    check_list(field, &names.cloned().collect::<Vec<_>>(), usize::MAX)
}

fn check_values(of: TypeFile, values: &[String], titles: &ValueTitles) -> Checked {
    for (value, title) in titles {
        ensure(values.contains(value), || {
            "valueTitles names something that is not one of the values".into()
        })?;
        check_line("valueTitles", title, 60)?;
    }
    if !matches!(of, TypeFile::Choice) {
        return ensure(values.is_empty(), || "only a choice has values".into());
    }
    count("values", values.len(), 2, 32)?;
    check_list("values", values, 32)?;
    values
        .iter()
        .try_for_each(|value| check_kind("values", value))
}

fn event(
    file: EventFile,
    fields: &[Titled],
    entries: &[(String, String)],
) -> Result<KindEvent, String> {
    check_kind("events", &file.name)?;
    ensure(!OWN_EVENTS.contains(&&*file.name), || {
        format!(
            "the event{} is one of Orchard's own",
            crate::named(&file.name, "")
        )
    })?;
    check_line("says", &file.says, 120)?;
    let of = |name: &str| fields.iter().find(|one| one.field.name == name);
    let is_number = |name: &str| of(name).is_some_and(|one| one.field.of == Type::Number);
    let when = match file.when {
        WhenFile {
            entry: Some(entry),
            field: None,
            changes: None,
            becomes: None,
            rises_to: None,
            falls_to: None,
        } => {
            ensure(entries.iter().any(|(name, _)| *name == entry), || {
                "an event names an entry that is not in entries".into()
            })?;
            When::Entry(entry)
        }
        WhenFile {
            field: Some(field),
            changes,
            becomes,
            rises_to,
            falls_to,
            entry: None,
        } => {
            ensure(field == VERSION || of(&field).is_some(), || {
                "an event names a field that is not in fields".into()
            })?;
            match (changes, becomes, rises_to, falls_to) {
                (Some(true), None, None, None) => When::Changes(field),
                (None, Some(value), None, None) => {
                    let known = of(&field).ok_or("version can only change")?;
                    let value = field_value(known, &value)?;
                    When::Becomes(field, value)
                }
                (None, None, Some(n), None) if is_number(&field) => When::RisesTo(field, n),
                (None, None, None, Some(n)) if is_number(&field) => When::FallsTo(field, n),
                _ => return Err(
                    "when needs one of changes, becomes, risesTo and fallsTo that fits its field"
                        .into(),
                ),
            }
        }
        _ => return Err("when needs a field or an entry".into()),
    };
    if let Some(role) = &file.role {
        ensure(
            role == "review_requested" && matches!(when, When::Entry(_)),
            || "review_requested needs an entry event".into(),
        )?;
    }
    Ok(KindEvent {
        role: file.role,
        event: Event {
            name: file.name,
            when,
        },
        says: file.says,
        suggests: How::named(&file.suggests).ok_or("suggests has to be observe, batch or wake")?,
    })
}

/// These three are Orchard's own form, so an artifact type cannot ask for more.
fn creates(file: CreatesFile) -> Result<KindAction, String> {
    let asks = file.input.iter().map(|one| (&*one.name, one.of.into()));
    let form = [
        ("title", Type::Text),
        ("text", Type::LongText),
        ("draft", Type::YesNo),
    ];
    ensure(asks.eq(form), || {
        "creates needs exactly the inputs title (text), text (long_text) and draft (yes_no)".into()
    })?;
    let as_action = ActionFile {
        effect: None,
        name: CREATE.into(),
        title: file.title,
        says: file.says,
        input: file.input,
        changes: file.changes,
        protects: "The commit that the owner accepted.".into(),
        risk: file.risk,
        did_it: false,
        asks_before: false,
        seen_by_others: file.seen_by_others,
        can_be_undone: file.can_be_undone,
        suggests: vec![],
        always: vec![],
        possible_if: vec![],
        sets: vec![],
        later: None,
        choices: vec![],
        can_ask: false,
    };
    action(as_action, &[], &[])
}

/// What nobody can undo has to be looked up after a lost answer, so `did_it` is no choice here.
fn ends(file: EndsFile, fields: &[Titled]) -> Result<Ends, String> {
    let field = |name: &String| fields.iter().find(|one| one.field.name == *name);
    let number = |name: &String| field(name).is_some_and(|one| one.field.of == Type::Number);
    ensure(file.reads.as_ref().is_none_or(number), || {
        "ends.reads needs a field of the type number".into()
    })?;
    let as_action = ActionFile {
        name: END.into(),
        effect: None,
        title: file.title,
        says: file.says,
        input: vec![],
        changes: file.changes,
        protects: file.protects,
        risk: file.risk,
        did_it: true,
        asks_before: false,
        seen_by_others: true,
        can_be_undone: false,
        suggests: vec![],
        always: vec![],
        possible_if: vec![],
        sets: vec![],
        later: None,
        choices: vec![],
        can_ask: false,
    };
    Ok(Ends {
        action: action(as_action, &[], &[])?,
        reads: file.reads,
    })
}

fn action(
    file: ActionFile,
    fields: &[Titled],
    entries: &[(String, String)],
) -> Result<KindAction, String> {
    check_kind("actions", &file.name)?;
    check_line("title", &file.title, 60)?;
    for (field, text) in [
        ("says", &file.says),
        ("changes", &file.changes),
        ("protects", &file.protects),
    ] {
        check_line(field, text, 300)?;
    }
    file.risk
        .as_deref()
        .map_or(Ok(()), |risk| check_line("risk", risk, 300))?;
    count("input", file.input.len(), 0, 12)?;
    check_names("input", file.input.iter().map(|one| &one.name))?;
    let mut inputs = vec![];
    for one in file.input {
        check_kind("input", &one.name)?;
        check_line("title", &one.title, 60)?;
        check_values(one.of, &one.values, &one.value_titles)?;
        let bounds = one.at_least.or(one.at_most).is_some();
        ensure(!bounds || matches!(one.of, TypeFile::Number), || {
            "only a number has atLeast and atMost".into()
        })?;
        if let Some(from) = &one.starts_with {
            let from = fields.iter().find(|field| field.field.name == *from);
            ensure(
                from.is_some_and(|from| from.field.of == one.of.into()),
                || "startsWith needs a field of the same type".into(),
            )?;
        }
        if let Some(from) = &one.values_from {
            let from = fields.iter().find(|field| field.field.name == *from);
            let is_text = from.is_some_and(|from| from.field.of == Type::Text);
            ensure(is_text && matches!(one.of, TypeFile::Choice), || {
                "valuesFrom needs an input of the type choice and a field of the type text".into()
            })?;
        }
        if !one.entries.is_empty() {
            let is_there = |sort: &String| entries.iter().any(|(name, _)| name == sort);
            let is_text = matches!(one.of, TypeFile::Text) && one.starts_with.is_none();
            ensure(is_text && one.entries.iter().all(is_there), || {
                "entries of an input needs the type text, no startsWith, and sorts of the artifact type's entries"
                    .into()
            })?;
            check_names("entries", one.entries.iter())?;
        }
        inputs.push(Input {
            name: one.name,
            title: one.title,
            of: one.of.into(),
            values: one.values,
            value_titles: one.value_titles,
            at_least: one.at_least,
            at_most: one.at_most,
            optional: one.optional,
            starts_with: one.starts_with,
            values_from: one.values_from,
            entries: one.entries,
        });
    }
    let suggests = conditions("suggests", file.suggests, fields)?;
    let always = conditions("always", file.always, fields)?;
    let possible_if = conditions("possibleIf", file.possible_if, fields)?;
    check_names("sets", file.sets.iter())?;
    let is_field = |name: &String| fields.iter().any(|field| field.field.name == *name);
    ensure(file.sets.iter().all(is_field), || {
        "sets names a field that is not in fields".into()
    })?;
    let later = file.later.map(|later| {
        let minutes = later.minutes.unwrap_or(MINUTES);
        check_minutes(minutes)?;
        count("happened", later.happened.len(), 1, 12)?;
        Ok::<_, String>(Later {
            part: None,
            also: vec![],
            happened: conditions("happened", later.happened, fields)?,
            instead: vec![],
            failed: conditions("failed", later.failed, fields)?,
            minutes,
            flaky: vec![],
            real: vec![],
        })
    });
    count("choices", file.choices.len(), 0, 4)?;
    check_names("choices", file.choices.iter().map(|one| &one.name))?;
    let choices = file.choices.into_iter().map(|one| {
        check_kind("choices", &one.name)?;
        check_line("title", &one.title, 60)?;
        check_line("says", &one.says, 300)?;
        count("conditions", one.conditions.len(), 1, 12)?;
        Ok(Ready {
            name: one.name,
            title: one.title,
            says: one.says,
            conditions: conditions("conditions", one.conditions, fields)?,
        })
    });
    let choices = choices.collect::<Result<_, String>>()?;
    use orchard_core::effective::Effect;
    Ok(KindAction {
        effect: file.effect.as_deref().map(|effect| match effect {
            "comment" => Effect::Comment,
            "merge" => Effect::Merge,
            _ => Effect::Change,
        }),
        name: file.name,
        title: file.title,
        says: file.says,
        inputs,
        changes: file.changes,
        protects: file.protects,
        risk: file.risk,
        did_it: file.did_it,
        seen_by_others: file.seen_by_others,
        can_be_undone: file.can_be_undone,
        suggests,
        always,
        possible_if,
        sets: file.sets,
        later: later.transpose()?,
        choices,
        can_ask: file.can_ask,
        parts: None,
    })
}

pub(crate) fn check_minutes(minutes: u32) -> Result<(), String> {
    ensure((1..=10_080).contains(&minutes), || {
        "minutes must be 1 to 10080".into()
    })
}

fn setting(file: SettingFile) -> Result<(Input, Value), String> {
    check_kind("settings", &file.name)?;
    check_line("title", &file.title, 60)?;
    check_values(file.of, &file.values, &file.value_titles)?;
    ensure(!matches!(file.of, TypeFile::LongText), || {
        "a setting cannot be a long_text".into()
    })?;
    let bounds = file.at_least.or(file.at_most).is_some();
    ensure(!bounds || matches!(file.of, TypeFile::Number), || {
        "only a number has atLeast and atMost".into()
    })?;
    let input = Input {
        title: file.title,
        of: file.of.into(),
        values: file.values,
        value_titles: file.value_titles,
        at_least: file.at_least,
        at_most: file.at_most,
        optional: false,
        starts_with: None,
        values_from: None,
        entries: vec![],
        name: file.name,
    };
    let value = value_of(&file.value).filter(|value| input.takes(value));
    let value = value.ok_or("the value of a setting is none that it can have")?;
    Ok((input, value))
}

fn draft(file: DraftFile, fields: &[Titled], actions: &[KindAction]) -> Result<DraftOf, String> {
    let is = |name: &String, of| {
        let mut fields = fields.iter().map(|one| &one.field);
        fields.any(|one| one.name == *name && one.of == of)
    };
    ensure(
        is(&file.field, Type::YesNo) && is(&file.ever, Type::YesNo),
        || "draft names a field that is not there, or that is no yes_no".into(),
    )?;
    ensure(file.ever != file.field, || {
        "draft names the same field for now and for ever".into()
    })?;
    ensure(is(&file.again, Type::Number), || {
        "draft.again names a field that is not there, or that is no number".into()
    })?;
    let ends = |one: &KindAction| one.name == file.ends && one.sets.contains(&file.field);
    ensure(actions.iter().any(ends), || {
        "draft names an action that is not there, or that does not set its field".into()
    })?;
    Ok(DraftOf {
        field: file.field,
        ever: file.ever,
        again: file.again,
        ends: file.ends,
    })
}

fn checks(file: ChecksFile, fields: &[Titled]) -> Result<ChecksOf, String> {
    let of = |name: &String| fields.iter().find(|one| one.field.name == *name);
    let is = |name: &String, kind| {
        of(name).is_some_and(|one| one.field.of == kind && one.field.per_version)
    };
    ensure(is(&file.field, Type::Choice), || {
        "checks.field names a field that is not there, or that is no choice with perVersion".into()
    })?;
    let has = |one: &Titled| one.values.contains(&file.none);
    ensure(of(&file.field).is_some_and(has), || {
        "checks.none is no value of that field".into()
    })?;
    ensure(is(&file.running, Type::Number), || {
        "checks.running names a field that is not there, or that is no number with perVersion"
            .into()
    })?;
    let names = [&file.failed, &file.stopped, &file.not_run];
    ensure(names.iter().all(|name| is(name, Type::Text)), || {
        "checks names a field that is not there, or that is no text with perVersion".into()
    })?;
    let apart: BTreeSet<_> = names.into_iter().collect();
    ensure(apart.len() == names.len(), || {
        "checks names the same field twice".into()
    })?;
    Ok(ChecksOf {
        field: file.field,
        none: file.none,
        running: file.running,
        failed: file.failed,
        stopped: file.stopped,
        not_run: file.not_run,
    })
}

fn merge(file: MergeFile, fields: &[Titled]) -> Result<MergeOf, String> {
    let has = |name: &String, of: &[Type]| {
        let mut fields = fields.iter().map(|one| &one.field);
        fields.any(|one| one.name == *name && of.contains(&one.of))
    };
    ensure(has(&file.hold, &[Type::YesNo]), || {
        "merge.hold names a field that is not there, or that is no yes_no".into()
    })?;
    ensure(has(&file.held_by, &[Type::Text, Type::LongText]), || {
        "merge.heldBy names a field that is not there, or that is no text".into()
    })?;
    // Without a condition everything would count as that.
    ensure(
        !file.unopposed.is_empty() && !file.checked.is_empty() && !file.reviewed.is_empty(),
        || "merge needs a condition in unopposed, one in checked and one in reviewed".into(),
    )?;
    // What an older version has would count for the newest one.
    let of_this_version = |what: &str, given| {
        let all = conditions(what, given, fields)?;
        let of_it = |one: &Condition| match &one.of {
            Of::Field(name) => {
                let mut fields = fields.iter().map(|one| &one.field);
                fields.any(|one| one.name == *name && one.per_version)
            }
            Of::Part(_) => true,
        };
        ensure(all.iter().all(of_it), || {
            format!(
                "{what} names a field without perVersion, so what an older version has would count"
            )
        })?;
        Ok::<_, String>(all)
    };
    Ok(MergeOf {
        hold: file.hold,
        held_by: file.held_by,
        under_way: conditions("merge.underWay", file.under_way, fields)?,
        unopposed: conditions("merge.unopposed", file.unopposed, fields)?,
        checked: of_this_version("merge.checked", file.checked)?,
        no_checks: of_this_version("merge.noChecks", file.no_checks)?,
        reviewed: of_this_version("merge.reviewed", file.reviewed)?,
    })
}

/// Whether this one counts as a merge as its artifact type has it and with these words, see [`Does::all`]. Turning a flag off is no
/// reason to look away here.
fn merges(kind: &str, action: &KindAction, says: &Values) -> bool {
    let none = Values::new();
    let does = Does {
        kind,
        name: &action.name,
        runs: &action.name,
        later: action.later.as_ref(),
        share: None,
        said: [&none, says],
    };
    does.all().contains(&Action::Merge)
}

/// Whoever turns off or gives a share has nothing else to say, so everything has to be here.
fn by_share(file: ShareFile, fields: &[Titled], actions: &[KindAction]) -> Result<ByShare, String> {
    let field = fields.iter().find(|one| one.field.name == file.field);
    ensure(
        field.is_some_and(|one| one.field.of == Type::Number),
        || "share needs a field of the type number".into(),
    )?;
    let find = |name: &str| {
        let action = actions.iter().find(|one| one.name == name);
        // One that only asks says nothing about when anybody gets it.
        action
            .filter(|one| one.later.is_none())
            .ok_or_else(|| "share needs an action that does it at once".to_owned())
    };
    let set = find(&file.set.action)?.inputs.iter();
    let set = set.clone().find(|input| input.name == file.set.input);
    ensure(set.is_some_and(|input| input.of == Type::Number), || {
        "share.set needs an input of the type number".into()
    })?;
    ensure(!file.off.when.is_empty(), || {
        "share.off.when has nothing in it".into()
    })?;
    let off_input = values_of(&file.off.input)?;
    check_input(&find(&file.off.action)?.inputs, &off_input)
        .map_err(|why| format!("share.off does not fit its action. {why}"))?;
    Ok(ByShare {
        field: file.field,
        set: file.set.action,
        input: file.set.input,
        off_if: conditions("share.off.when", file.off.when, fields)?,
        off: file.off.action,
        off_input,
    })
}

fn step(file: StepFile, fields: &[Titled]) -> Result<KindStep, String> {
    check_line("title", &file.title, 30)?;
    if let Some(shows) = &file.shows {
        let known = fields.iter().any(|one| one.field.name == *shows);
        ensure(known, || "shows names a field that is not there".into())?;
    }
    count("reached", file.reached.len(), 1, 4)?;
    let reached = file.reached.into_iter().map(|all| {
        ensure(!all.is_empty(), || "reached has an empty list".into())?;
        conditions("reached", all, fields)
    });
    Ok(KindStep {
        title: file.title,
        shows: file.shows,
        reached: reached.collect::<Result<_, _>>()?,
    })
}

fn conditions(
    what: &str,
    given: Vec<ConditionFile>,
    fields: &[Titled],
) -> Result<Vec<Condition>, String> {
    count(what, given.len(), 0, 12)?;
    let one = |one: ConditionFile| {
        let known = fields.iter().find(|field| field.field.name == one.field);
        let known = known.filter(|field| field.field.of.is_closed());
        let known = known.ok_or_else(|| {
            format!("{what} names a field that is not there, or that can hold words of others")
        })?;
        let test = match (one.is, one.at_least, one.at_most) {
            (Some(value), None, None) if known.field.of != Type::Time => {
                Test::Is(field_value(known, &value)?)
            }
            (None, Some(n), None) if known.field.of == Type::Number => Test::AtLeast(n),
            (None, None, Some(n)) if known.field.of == Type::Number => Test::AtMost(n),
            _ => {
                return Err(format!(
                    "{what} needs one of is, atLeast and atMost that fits its field"
                ));
            }
        };
        Ok(Condition {
            of: Of::Field(one.field),
            test,
        })
    };
    given.into_iter().map(one).collect()
}

/// A text that an agent or the owner wrote as an input. Nothing in it may hide.
pub fn is_plain(text: &str) -> bool {
    !text.contains(|c: char| is_unsafe(c) && c != '\n' && c != '\t')
}
