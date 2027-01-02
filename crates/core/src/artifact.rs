//! What is news about an artifact, and who may act on it. `contracts/artifact` has the words.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use crate::{
    effective::{Again, Part, PartState},
    merging::Merging,
    request::{Last, Unmet, unmet},
    wait::and,
};

/// What Orchard says itself about each artifact. No artifact type can have an event of this name.
pub const GONE: &str = "gone";
/// There may be entries that nobody read.
pub const GAP: &str = "gap";
/// How a request ended. It is one if an action only asks for something, see [`crate::request`].
pub const HAPPENED: &str = "request.happened";
pub const FAILED: &str = "request.failed";
pub const NO_ANSWER: &str = "request.no_answer";
/// It contains a change of the task now, or not any more, see [`Contained`].
pub const ARRIVED: &str = "change.arrived";
pub const LEFT: &str = "change.left";
pub const OWN_EVENTS: [&str; 7] = [GONE, GAP, HAPPENED, FAILED, NO_ANSWER, ARRIVED, LEFT];
/// Those that only an artifact type with an action that asks for something can have, in words.
pub const OF_REQUESTS: [(&str, &str); 3] = [
    (HAPPENED, "What was asked for here has happened"),
    (FAILED, "What was asked for here has failed"),
    (NO_ANSWER, "Nobody answered in time what was asked for here"),
];

/// Those that only an artifact type that can tell it can have, in words.
pub const OF_CHANGES: [(&str, &str); 2] = [
    (ARRIVED, "It contains the change of this task now"),
    (LEFT, "It does not contain the change of this task any more"),
];

/// Each reading has it, so a rule can name it like a field.
pub const VERSION: &str = "version";

/// How many actions in a row the owner's choices allow at one artifact without a tap of the owner.
pub const IN_A_ROW: i64 = 10;

/// How many characters an input can have. A longer one is refused and never cut.
const LINE: usize = 2_000;
const LONG_TEXT: usize = 16_000;

/// In milliseconds.
const QUIET: i64 = 30_000;
const LONGEST: i64 = 5 * 60_000;
const HOUR: i64 = 60 * 60_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    YesNo(bool),
    Number(f64),
    /// Also a choice, a time and a link.
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Number,
    Choice,
    Time,
    YesNo,
    /// One line.
    Text,
    /// Only of an input, such as a comment.
    LongText,
    Link,
}

impl Type {
    /// It can hold no words of others, so it goes to an agent as a fact.
    pub fn is_closed(self) -> bool {
        !matches!(self, Self::Text | Self::LongText | Self::Link)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub of: Type,
    pub per_version: bool,
}

/// How a task gets an event of an artifact that is linked to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// It is on the page and goes to nobody.
    Observe,
    /// It goes along with the next messages of the task's agent.
    Batch,
    /// It also ends a wait.
    Wake,
}

impl How {
    pub const ALL: [Self; 3] = [Self::Observe, Self::Batch, Self::Wake];

    pub fn name(self) -> &'static str {
        match self {
            Self::Observe => "observe",
            Self::Batch => "batch",
            Self::Wake => "wake",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|how| how.name() == name)
    }

    /// For one of [`OWN_EVENTS`], which no artifact type suggests.
    pub fn of_own(event: &str) -> Option<Self> {
        match event {
            GONE | FAILED | LEFT => Some(Self::Wake),
            GAP | NO_ANSWER | ARRIVED => Some(Self::Batch),
            HAPPENED => Some(Self::Observe),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    Changes(String),
    Becomes(String, Value),
    RisesTo(String, f64),
    FallsTo(String, f64),
    Entry(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: String,
    pub when: When,
}

pub type Values = BTreeMap<String, Value>;

pub fn check_state(
    fields: &[Titled],
    field: &str,
    terminal: &[String],
    again: Option<&str>,
) -> Result<(), String> {
    let named = |name: &str| fields.iter().find(|one| one.field.name == name);
    let state = named(field)
        .filter(|one| one.field.of == Type::Choice)
        .ok_or("state must name a choice")?;
    if terminal.iter().any(|value| !state.values.contains(value)) {
        return Err("final must name values of the state choice".into());
    }
    if again.is_some_and(|name| named(name).is_none_or(|one| one.field.of != Type::Number)) {
        return Err("again must name a number".into());
    }
    Ok(())
}

pub fn check_review<'a>(
    again: Option<&Value>,
    targets: impl Iterator<Item = &'a str>,
    discussion: impl Iterator<Item = &'a str>,
    entries: &BTreeSet<String>,
) -> Result<(), String> {
    if again.is_some_and(|v| !is_number(v, |n| n >= 0. && n.fract() == 0.)) {
        return Err("again must be a nonnegative integer".into());
    }
    let mut ids = BTreeSet::new();
    for id in targets {
        if !ids.insert(id) {
            return Err("two targets have the same ID".into());
        }
    }
    for entry in discussion {
        if !entries.contains(entry) {
            return Err("discussion names a missing entry".into());
        }
    }
    Ok(())
}

/// What a look said. A field that nobody knows now is not there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub version: String,
    /// When its source last changed it, in milliseconds, if the source says so.
    pub source_at: Option<i64>,
    pub fields: Values,
    pub entries: Vec<Entry>,
    /// There are older entries than these.
    pub more: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: String,
    pub sort: String,
    pub text: String,
    /// The version that it is about.
    pub about: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// Validated display evidence as JSON, separate from rules and panel input.
    pub details: Option<String>,
    pub title: String,
    pub link: Option<String>,
    /// Where it is, such as its repository, if its artifact type has places.
    pub place: Option<String>,
    pub acts_as: Option<String>,
    /// What counts for news.
    pub reading: Reading,
    /// Who wrote each of its entries, in the same order.
    pub signed: Vec<Signed>,
    /// For the panel, as JSON.
    pub data: String,
    /// `None` if nobody asked about a part, or its program could not tell.
    pub parts: Option<Followed>,
    /// Exactly what was asked, in that order. `None` if its artifact type cannot tell.
    pub contains: Option<Vec<Contained>>,
    /// `None` if nobody asked, or its source knows nothing about that time.
    pub measured: Option<Measurement>,
    /// The same for the text of a log.
    pub logs: Option<Logs>,
    /// What each check that failed on this version said last. `None` if nobody asked.
    pub why_failed: Option<Vec<WhyFailed>>,
}

/// What a log says between two moments. Strangers can have written any of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logs {
    pub text: String,
    /// Nothing of that time is missing, as its source says it.
    pub whole: bool,
}

/// The words of a check, which come from outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhyFailed {
    pub name: String,
    pub says: String,
}

/// A quiet source can confirm it is still reporting without supplying a value for a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measurement {
    Values(Measured),
    EmptyUntil(i64),
}

/// How a number was between two moments, as its source says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    /// The highest and the lowest of everything that is known in that time.
    pub highest: f64,
    pub lowest: f64,
    /// How much was measured, such as requests.
    pub samples: f64,
    /// The last part of that time in which nothing is missing.
    pub from: i64,
    pub until: i64,
}

/// How an artifact type gives something to a part of the people, and to nobody.
#[derive(Clone, Debug, PartialEq)]
pub struct ByShare {
    /// The field with the share in percent.
    pub field: String,
    /// The action that sets a share, and its input for that.
    pub set: String,
    pub input: String,
    /// Nobody has it if all of these hold, whatever the field says.
    pub off_if: Vec<Condition>,
    pub off: String,
    pub off_input: Values,
}

impl ByShare {
    pub fn is_off(&self, fields: &Values) -> Option<bool> {
        let holds: Vec<_> = self.off_if.iter().map(|one| one.holds(fields)).collect();
        if holds.contains(&Some(false)) {
            return Some(false);
        }
        (!holds.contains(&None)).then_some(true)
    }

    /// In percent. `None` if nobody knows it.
    pub fn now(&self, fields: &Values) -> Option<f64> {
        if self.is_off(fields)? {
            return Some(0.0);
        }
        match fields.get(&self.field) {
            Some(Value::Number(share)) => Some(*share),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contains {
    Yes,
    No,
    /// Whoever acts on a yes treats it like a no.
    CannotTell,
}

impl Contains {
    pub const ALL: [Self; 3] = [Self::Yes, Self::No, Self::CannotTell];

    pub fn name(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::CannotTell => "cannot_tell",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.name() == name)
    }
}

/// Whether an artifact contains a change that was made elsewhere, such as the commit of a merge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contained {
    /// The change, as its source names it.
    pub version: String,
    pub is: Contains,
    /// What the answer rests on, in the words of the artifact type.
    pub says: String,
    pub link: Option<String>,
    /// The last yes or no that anybody could give. News compares with that.
    pub last: Option<bool>,
    /// Whether the last look asked about it. A look asks about a few only.
    pub asked: bool,
}

impl Contained {
    pub fn cannot_tell(version: &str, says: &str) -> Self {
        Self {
            version: version.into(),
            is: Contains::CannotTell,
            says: says.into(),
            link: None,
            last: None,
            asked: true,
        }
    }

    /// Takes over what was known before, and says what turned. A no is news only after a yes.
    pub fn turned(before: &[Self], now: &mut [Self]) -> Vec<News> {
        let mut news = vec![];
        for one in now {
            let known = before.iter().find(|known| known.version == one.version);
            let last = known.and_then(|known| known.last);
            let event = match (one.is, last) {
                (Contains::Yes, None | Some(false)) => Some(ARRIVED),
                (Contains::No, Some(true)) => Some(LEFT),
                _ => None,
            };
            one.last = match one.is {
                Contains::Yes => Some(true),
                Contains::No => Some(false),
                Contains::CannotTell => last,
            };
            news.extend(event.map(|event| News {
                is: Some(Value::Text(one.version.clone())),
                closed: is_identifier(&one.version),
                ..News::own(event)
            }));
        }
        news
    }

    /// What counts if the last look could not read the artifact. An older yes is none.
    #[must_use]
    pub fn unread(mut self) -> Self {
        let before = match self.last {
            Some(true) => " The last answer was yes.",
            Some(false) => " The last answer was no.",
            None => "",
        };
        self.is = Contains::CannotTell;
        self.says = format!("The last look could not read it.{before}");
        self.link = None;
        self
    }
}

/// What is known about parts, and about which ones somebody asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Followed {
    /// Name and version.
    pub asked: Vec<(String, String)>,
    /// The newest one of each name first.
    pub runs: Vec<Part>,
}

impl Look {
    /// Puts the state of each part among its values, so that a condition can name it. Only an answer
    /// about exactly this version says that one is missing.
    #[must_use]
    pub fn with_parts(mut self) -> Self {
        let Some(Followed { asked, runs }) = &self.parts else {
            return self;
        };
        let version = &self.reading.version;
        for (name, _) in asked.iter().filter(|(_, of)| of == version) {
            let mut runs = runs.iter();
            let newest = runs.find(|p| p.name == *name && p.version == *version);
            let state = newest.map_or(PartState::Missing, |part| part.state);
            let key = Of::Part(name.clone()).key().into_owned();
            let state = Value::Text(state.name().into());
            self.reading.fields.insert(key, state);
        }
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Signed {
    /// Verified person or team as JSON. Never derived from text.
    pub recipient: Option<String>,
    /// The account, as the source knows it. Without one nobody knows who wrote it.
    pub by_id: Option<String>,
    pub by: Option<String>,
    pub at: Option<String>,
    pub link: Option<String>,
    /// Where in the artifact it stands, such as a file and a line.
    pub place: Option<String>,
    /// The entry that it answers.
    pub reply_to: Option<String>,
}

/// What Orchard remembers for the next comparison.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub version: String,
    /// See [`Reading::source_at`].
    pub source_at: Option<i64>,
    /// The last value of each field that anybody knew.
    pub fields: Values,
    /// The text of every entry that was ever read.
    pub entries: BTreeMap<String, String>,
    /// The last reading had no entry, and said that there are more.
    pub none_of_more: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub event: String,
    /// Nothing in it can be words of others.
    pub closed: bool,
    pub was: Option<Value>,
    pub is: Option<Value>,
    pub entry: Option<OfEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfEntry {
    pub id: String,
    pub edited: bool,
    /// It is about another version than the one that is there now. It wakes nobody.
    pub older: bool,
}

impl Known {
    /// Whether its source may now say how it was before this. A push back to an earlier version is a new
    /// change with a later time. A source that never gave a time is believed, as nothing puts it in order.
    pub fn may_be_after(&self, now: &Reading) -> bool {
        match (self.source_at, now.source_at) {
            (Some(last), Some(at)) => at < last || at == last && now.version != self.version,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// The next one to remember, and what is different. Without one before, the reading is only the
    /// state. `anew` says the same because the files of the artifact type changed. Its entries stay known.
    pub fn compare(
        before: Option<&Self>,
        anew: bool,
        fields: &[Field],
        events: &[Event],
        now: &Reading,
    ) -> (Self, Vec<News>) {
        let compared = before.filter(|_| !anew);
        let of_old = |name: &str| compared.and_then(|known| known.fields.get(name));
        let moved = before.is_some_and(|known| known.version != now.version);
        let mut next = Self {
            version: now.version.clone(),
            source_at: now.source_at,
            fields: Values::new(),
            entries: before
                .map(|known| known.entries.clone())
                .unwrap_or_default(),
            none_of_more: now.more && now.entries.is_empty(),
        };
        for field in fields {
            let old = of_old(&field.name).filter(|_| !(moved && field.per_version));
            if let Some(value) = now.fields.get(&field.name).or(old) {
                next.fields.insert(field.name.clone(), value.clone());
            }
        }
        for entry in &now.entries {
            next.entries.insert(entry.id.clone(), entry.text.clone());
        }
        let Some(known) = compared else {
            return (next, vec![]);
        };
        let last = |name: &str| -> Option<Value> {
            if name == VERSION {
                return Some(Value::Text(known.version.clone()));
            }
            let field = fields.iter().find(|field| field.name == name)?;
            let forgotten = moved && field.per_version;
            known.fields.get(name).filter(|_| !forgotten).cloned()
        };
        let present = |name: &str| match name {
            VERSION => Some(Value::Text(now.version.clone())),
            name => now.fields.get(name).cloned(),
        };
        let mut news = vec![];
        for event in events {
            let fires = |name: &str, is: &dyn Fn(&Value) -> bool| {
                let (was, value) = (last(name), present(name)?);
                (is(&value) && !was.as_ref().is_some_and(is)).then(|| News {
                    event: event.name.clone(),
                    closed: is_closed(fields, name, &value),
                    was,
                    is: Some(value),
                    entry: None,
                })
            };
            let one = match &event.when {
                When::Changes(name) => {
                    // Without a last known one there is nothing that it could be different from.
                    let was = last(name);
                    let other = |value: &Value| was.as_ref().is_some_and(|was| was != value);
                    fires(name, &other)
                }
                When::Becomes(name, wanted) => fires(name, &|value| value == wanted),
                When::RisesTo(name, from) => fires(name, &|value| is_number(value, |n| n >= *from)),
                When::FallsTo(name, to) => fires(name, &|value| is_number(value, |n| n <= *to)),
                When::Entry(sort) => {
                    let of_sort = now.entries.iter().filter(|entry| entry.sort == *sort);
                    news.extend(of_sort.filter_map(|entry| {
                        let text = known.entries.get(&entry.id);
                        (text != Some(&entry.text)).then(|| News {
                            event: event.name.clone(),
                            closed: false,
                            was: None,
                            is: None,
                            entry: Some(OfEntry {
                                id: entry.id.clone(),
                                edited: text.is_some(),
                                older: (entry.about.as_ref()).is_some_and(|v| *v != now.version),
                            }),
                        })
                    }));
                    None
                }
            };
            news.extend(one);
        }
        let is_known = |entry: &Entry| known.entries.contains_key(&entry.id);
        // The next look at the same tells nothing new.
        let is_told = next.none_of_more && known.none_of_more;
        if now.more && !is_told && !now.entries.iter().any(is_known) {
            news.push(News::own(GAP));
        }
        (next, news)
    }
}

impl News {
    pub fn own(event: &str) -> Self {
        Self {
            event: event.into(),
            closed: true,
            was: None,
            is: None,
            entry: None,
        }
    }
}

fn is_number(value: &Value, is: impl Fn(f64) -> bool) -> bool {
    matches!(value, Value::Number(n) if is(*n))
}

fn is_closed(fields: &[Field], name: &str, value: &Value) -> bool {
    match (name, value) {
        (VERSION, Value::Text(version)) => is_identifier(version),
        _ => (fields.iter()).any(|field| field.name == name && field.of.is_closed()),
    }
}

/// Such as a commit. Anything else could be a sentence.
fn is_identifier(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
}

/// When a wait ends for news that came at these times, in milliseconds. It gets quiet first, and
/// steady news cannot put it off for ever, nor past the latest moment of the wait itself.
pub fn ends_at(first: i64, last: i64, until: i64) -> i64 {
    (last + QUIET).min(first + LONGEST).min(until)
}

/// Whether that moment is there. It is never further away than the quiet time, unless the clock was
/// set back, and then nobody knows how long it has been.
pub fn has_ended(ends_at: i64, now: i64) -> bool {
    ends_at <= now || ends_at > now + QUIET
}

/// What a condition compares. The state of a part stands among the values of a reading, under a name
/// that no field can have.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Of {
    Field(String),
    /// By its exact name, such as the one of a check.
    Part(String),
}

impl Of {
    const PART: &str = "part ";

    /// Its name among the values of a reading.
    pub fn key(&self) -> Cow<'_, str> {
        match self {
            Self::Field(name) => name.into(),
            Self::Part(name) => format!("{}{name}", Self::PART).into(),
        }
    }

    pub fn at(key: &str) -> Self {
        match key.strip_prefix(Self::PART) {
            Some(name) => Self::Part(name.into()),
            None => Self::Field(key.into()),
        }
    }

    /// What stands for itself where a field has a title.
    fn name(&self) -> &str {
        match self {
            Self::Field(name) | Self::Part(name) => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub of: Of,
    pub test: Test,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Test {
    Is(Value),
    AtLeast(f64),
    AtMost(f64),
}

impl Condition {
    pub fn fits(&self, fields: &[Titled]) -> Result<(), String> {
        if let Of::Part(name) = &self.of {
            let states = PartState::ALL.map(PartState::name);
            return match &self.test {
                Test::Is(Value::Text(state)) if states.contains(&&**state) => Ok(()),
                _ => Err(format!(
                    "“{name}” is missing, running, passed, failed or skipped, and nothing else."
                )),
            };
        }
        let field = titled(fields, &self.of);
        let Some(one) = field.filter(|one| one.field.of.is_closed()) else {
            return Err(format!("{} cannot be a condition.", self.of.name()));
        };
        let fits = match (one.field.of, &self.test) {
            (Type::Number, Test::AtLeast(_) | Test::AtMost(_) | Test::Is(Value::Number(_))) => true,
            (Type::YesNo, Test::Is(Value::YesNo(_))) => true,
            (Type::Choice, Test::Is(Value::Text(value))) => one.values.contains(value),
            _ => false,
        };
        match fits {
            true => Ok(()),
            false => Err(format!("{} cannot be compared with this.", one.title)),
        }
    }

    /// `None` if nobody knows it now. That is no yes.
    pub fn holds(&self, now: &Values) -> Option<bool> {
        let value = now.get(&*self.of.key())?;
        Some(match &self.test {
            Test::Is(wanted) => value == wanted,
            Test::AtLeast(least) => is_number(value, |n| n >= *least),
            Test::AtMost(most) => is_number(value, |n| n <= *most),
        })
    }
}

/// What the owner lets one input be.
#[derive(Clone, Debug, PartialEq)]
pub enum Limit {
    Is(Value),
    /// The field plus this, but not past the bounds.
    Step {
        from: String,
        step: f64,
        at_least: Option<f64>,
        at_most: Option<f64>,
    },
    Within {
        at_least: Option<f64>,
        at_most: Option<f64>,
    },
    /// Whatever the agent writes, such as the text of a comment.
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Owner,
    Lead,
    Worker,
    ByItself,
}

/// Who may trigger one action without asking, as the owner chose it.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub who: Who,
    pub conditions: Vec<Condition>,
    pub input: BTreeMap<String, Limit>,
    pub every_hours: Option<i64>,
    /// The name of the ready-made choice that the conditions came with.
    pub ready: Option<String>,
    /// How often a request that failed is tried again. Only by itself.
    pub again: Option<Again>,
}

/// Who wants the action now. The owner's own tap does not come here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    Lead,
    Worker,
    /// The conditions are looked at after each reading.
    Orchard,
}

/// How an artifact type says that one of its artifacts is a draft. Orchard remembers less than the place itself: it
/// can lose an answer, forget a project or look too late. So the artifact type says all of this in each reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftOf {
    /// It is `true` for a draft.
    pub field: String,
    /// It is `true` for a draft, and for one that was a draft at any time.
    pub ever: String,
    /// How often it was made a draft again.
    pub again: String,
    /// The action that makes it no draft any more.
    pub ends: String,
}

/// Whether something is or was a draft. A rule acts only where it is [`Drafted::No`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drafted {
    /// It never was one, or the owner said yes to exactly what is there.
    #[default]
    No,
    /// Its artifact type can tell, and did not say all of it, or what it says cannot be. That is no "no".
    Unknown,
    /// It is a pull request, and its artifact type says nothing about drafts. No yes helps there, because nobody
    /// would notice when it ends.
    Untold,
    Still,
    /// It is none any more, and the owner did not say yes to what is there.
    Unapproved,
}

/// What Orchard itself keeps about that.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DraftKept {
    /// It knew it as a draft at any time. Only a second line behind what the artifact type says.
    pub was: bool,
    /// The owner said yes to this version, and it was made a draft no more often since.
    pub yes: bool,
    /// That yes is there, but it may not count yet or not for now: the action that it came with is at work,
    /// or another commit is on its way. It already named what acts, so nothing else will.
    pub given: bool,
    /// The highest number that was ever read for [`DraftOf::again`].
    pub again: i64,
    /// Its link is the address of a pull request, see [`is_pull_request`].
    pub pull_request: bool,
}

impl Drafted {
    pub fn of(kind: Option<&DraftOf>, now: &Values, kept: DraftKept) -> Self {
        let was = match kind {
            None if kept.pull_request => return Self::Untold,
            None => kept.was,
            Some(kind) => {
                let is = |field: &String| match now.get(field) {
                    Some(Value::YesNo(is)) => Some(*is),
                    _ => None,
                };
                if is(&kind.field) == Some(true) {
                    return Self::Still;
                }
                let known = (is(&kind.field), is(&kind.ever), kind.times_again(now));
                let (Some(false), Some(ever), Some(again)) = known else {
                    return Self::Unknown;
                };
                if again < kept.again || again > 0 && !ever {
                    return Self::Unknown;
                }
                kept.was || ever
            }
        };
        match was && !kept.yes {
            true => Self::Unapproved,
            false => Self::No,
        }
    }
}

impl DraftOf {
    /// `None` if the reading does not say it, or if that is no number of times.
    pub fn times_again(&self, now: &Values) -> Option<i64> {
        match now.get(&self.again) {
            Some(Value::Number(n)) if n.fract() == 0.0 && (0.0..1e9).contains(n) => Some(*n as i64),
            _ => None,
        }
    }
}

/// Whether this is the address of a pull request, at GitHub itself or a server of a company. Its API has
/// another word for it.
pub fn is_pull_request(link: &str) -> bool {
    let link = link.split(['?', '#']).next().unwrap_or_default();
    let Some((_, path)) = link.split_once("://") else {
        return false;
    };
    let parts: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
    // Before it are at least the server, the owner and the repository.
    let mut pairs = parts.windows(2).skip(3);
    pairs.any(|pair| {
        let is_pull = ["pull", "pulls"]
            .iter()
            .any(|one| pair[0].eq_ignore_ascii_case(one));
        is_pull && pair[1].bytes().all(|byte| byte.is_ascii_digit())
    })
}

/// Everything besides the reading that decides it, from Orchard's own records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// The owner linked it or confirmed the link.
    pub confirmed: bool,
    /// The action ends a draft, so from then on everything else can act.
    pub ends_draft: bool,
    pub drafted: Drafted,
    /// What speaks against it, if this merges.
    pub merging: Merging,
    pub paused: bool,
    /// The files of its artifact type changed since the owner chose.
    pub rests: bool,
    /// Nobody knows for sure where it is, and where it could be the owner changed this action. That holds
    /// however new the choice is.
    pub unplaced: bool,
    /// This action ran for this version already, whatever came of it.
    pub acted_on_version: bool,
    /// It ran here before, and no field that the choice names is different since then.
    pub same_grounds: bool,
    /// How long ago it ran last without a tap, in milliseconds.
    pub last_ago: Option<i64>,
    /// Actions here since the last tap of the owner.
    pub in_a_row: i64,
    /// The program stopped before a merge. True if only the owner can retry it.
    pub interrupted: Option<bool>,
    /// How the last request for this action went. `None` if there was none, or if it only does things.
    pub last: Option<Last>,
    /// A run of its part is at work.
    pub at_work: bool,
}

impl Standing {
    /// By itself this would be a further try for the same content.
    pub fn is_next_try(&self) -> bool {
        self.last
            .is_some_and(|last| last.failed && last.same_version)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum No {
    /// The owner kept this choice, or gave it to somebody else.
    NotTheirs,
    NotConfirmed,
    /// Only the owner's own tap ends a draft, also where none is.
    OnlyOwner,
    /// Nothing acts at a draft, nor at one that was a draft before the owner's yes to what is there.
    Draft(Drafted),
    /// It would merge, and that needs more than the rule, or somebody holds it.
    Merging(Merging),
    Paused,
    Rests,
    Unplaced,
    /// This one does not hold, or nobody knows.
    Condition(usize),
    Input(String),
    /// It ran for this version, or for the same values of the fields that it names.
    Already,
    TooSoon,
    TooOften,
    /// The step leads nowhere any more.
    NothingLeft,
    /// It failed, and the pause before the next try is not over.
    Pause,
    /// It failed, and was asked for as often as the owner allows, or another try makes no sense.
    NoMoreTries,
    /// Somebody else started a run of what it would ask for.
    AtWork,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecidedBy {
    Person,
    Itself,
}

// Home asks for the next step on this version. At design approval the
// owner also needs to see what another reading can let loose later.
#[derive(Clone, Copy)]
enum Ends {
    Owner,
    AnotherReading,
    Wait,
}

macro_rules! reasons {
    ($name:ident; $($reason:ident => $how:ident, $when:literal);+ $(;)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($reason),+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$reason),+];

            fn ends(self) -> Ends {
                match self {
                    $(Self::$reason => Ends::$how),+
                }
            }

            pub fn decided_by(self) -> DecidedBy {
                match self.ends() {
                    Ends::Owner => DecidedBy::Person,
                    Ends::AnotherReading | Ends::Wait => DecidedBy::Itself,
                }
            }

            pub fn ends_when(self) -> &'static str {
                match self {
                    $(Self::$reason => $when),+
                }
            }
        }
    };
}

reasons! {
    Reason;
    AsksFirst => Owner, "you allow the rule to act by itself";
    Access => Owner, "you confirm the link and grant access";
    ProjectLimit => Owner, "you lift the limit";
    Draft => Owner, "you confirm what may run after the draft";
    Changed => Owner, "you confirm the changed action";
    TooOften => Owner, "you act here or change the rule";
    Held => Owner, "you lift your hold";
    Out => Owner, "you approve a design that names the change";
    Opposed => Owner, "you accept the work in Orchard";
    TakenBack => Owner, "you accept the work again";
    Question => AnotherReading, "there is a new version";
    Already => AnotherReading, "the version or what the rule checks changes again";
    NoMoreTries => AnotherReading, "there is a new version";
    DifferentWork => AnotherReading, "the checked commit is back";
    ReviewInOrchard => AnotherReading, "the review in Orchard is clear";
    Acceptance => AnotherReading, "the work is accepted";
    Unlisted => AnotherReading, "Orchard sees a change since you let the rules act";
    Moved => Owner, "you confirm the new place";
    Unplaced => AnotherReading, "Orchard knows where it is";
    OtherCard => Wait, "the hold on the other card no longer applies";
    SourceHold => Wait, "nobody holds it at GitHub";
    SourceObjection => Wait, "the objection at GitHub is cleared";
    Unreadable => Wait, "Orchard can read it again";
    Possible => Wait, "the action is possible";
    Paused => Wait, "the project goes on";
    Condition => Wait, "the rule’s conditions hold";
    Time => Wait, "the rule’s interval has passed";
    Retry => Wait, "its next try is due";
    AtWork => Wait, "the current run ends";
    Checks => Wait, "the checks pass";
    Review => Wait, "a reviewer approves";
    Push => Wait, "Orchard knows what reached GitHub";
    Lower => Wait, "the change below is merged";
}

// A schedule can increase before the entire task runs. Neither of the
// other waits grants a right to remove the flag or to delete it.
reasons! {
    FlagWait;
    Increase => Wait, "the changes the flag needs are merged and live";
    Everyone => Wait, "everyone has the agreed variant and every change is merged and live";
    End => Wait, "every change is merged and live and the last step has passed its checks and time";
}

impl Reason {
    pub fn waits_on_this_version(self) -> bool {
        matches!(self.ends(), Ends::Wait)
    }
}

#[derive(Default, Debug)]
pub struct Decision {
    pub reasons: Vec<Reason>,
}

impl Decision {
    pub fn add(&mut self, when: bool, why: Reason) {
        if when && !self.reasons.contains(&why) {
            self.reasons.push(why);
        }
    }

    /// A warning only. A real dispatch requires an empty list.
    pub fn armed(&self) -> bool {
        self.reasons
            .iter()
            .all(|why| why.decided_by() == DecidedBy::Itself)
    }

    pub fn at_action<'a>(
        &mut self,
        action: &'a crate::effective::Effective,
        now: &Values,
    ) -> Option<&'a Condition> {
        self.add(
            action.rests.is_some() && !action.may_differ,
            Reason::Changed,
        );
        self.add(action.may_differ, Reason::Unplaced);
        let unmet = action.impossible(now);
        self.add(unmet.is_some(), Reason::Possible);
        unmet
    }

    pub fn at_source(
        &mut self,
        kind: &crate::merging::MergeOf,
        now: &Values,
        here: crate::merging::InOrchard,
    ) {
        for why in Merging::reasons(Some(kind), now, here) {
            match why {
                Merging::Held => {
                    self.add(here.held, Reason::Held);
                    self.add(here.held_on_other_card, Reason::OtherCard);
                    self.add(
                        here.held_at_source || kind.held(now) == crate::merging::HeldThere::Yes,
                        Reason::SourceHold,
                    );
                }
                Merging::Opposed => {
                    self.add(here.opposed, Reason::Opposed);
                    let against = kind
                        .unopposed
                        .iter()
                        .any(|test| test.holds(now) == Some(false));
                    self.add(against, Reason::SourceObjection);
                    self.add(!here.opposed && !against, Reason::Unreadable);
                }
                Merging::OnAnother if here.place == crate::merging::Place::Unread => {
                    self.add(true, Reason::Unreadable);
                }
                other => self.merge(other),
            }
        }
    }

    pub(crate) fn record(&mut self, no: No, unplaced: bool, input: Option<&Limit>) {
        use Reason::*;
        let why = match no {
            No::NotTheirs => AsksFirst,
            No::NotConfirmed => Access,
            No::OnlyOwner | No::Draft(Drafted::Still | Drafted::Untold | Drafted::Unapproved) => {
                Draft
            }
            No::Draft(Drafted::No) => return,
            No::Draft(Drafted::Unknown) => Unreadable,
            No::Merging(why) => {
                self.merge(why);
                return;
            }
            No::Paused => Paused,
            No::Rests if !unplaced => Changed,
            No::Rests | No::Unplaced => Unplaced,
            No::Condition(_) => Condition,
            No::Input(_) if matches!(input, Some(Limit::Step { .. })) => Unreadable,
            No::Input(_) => AsksFirst,
            No::Already | No::NothingLeft => Already,
            No::TooSoon => Time,
            No::TooOften => TooOften,
            No::Pause => Retry,
            No::NoMoreTries => NoMoreTries,
            No::AtWork => AtWork,
        };
        self.add(true, why);
    }

    pub fn merge(&mut self, why: Merging) {
        use Reason::*;
        self.add(
            true,
            match why {
                Merging::Free => return,
                Merging::Held => Held,
                Merging::HoldUnknown => Unreadable,
                Merging::OnOpen => Lower,
                Merging::Out => Out,
                Merging::Opposed => Opposed,
                Merging::OnAnother | Merging::Replaced => DifferentWork,
                Merging::Unchecked => Checks,
                Merging::Unreviewed => ReviewInOrchard,
                Merging::NeedsApproval => Review,
                Merging::TakenBack => TakenBack,
                Merging::Unaccepted => Acceptance,
                Merging::Sending => Push,
            },
        );
    }
}

impl Choice {
    /// A number or a fixed value leaves no words for an agent to supply.
    pub fn leaves_open(&self) -> bool {
        self.input.values().any(|limit| *limit == Limit::Open)
    }

    /// What the owner said for it already, whoever does it and whatever is known by then.
    pub fn says_already(&self) -> Values {
        let is = |(name, limit): (&String, &Limit)| match limit {
            Limit::Is(value) => Some((name.clone(), value.clone())),
            _ => None,
        };
        self.input.iter().filter_map(is).collect()
    }

    pub fn after_wait(&self, standing: Standing, now: &Values) -> bool {
        self.decision(standing, now, None)
            .reasons
            .into_iter()
            .all(Reason::waits_on_this_version)
    }

    pub fn decision(&self, standing: Standing, now: &Values, part: Option<&str>) -> Decision {
        let mut decision = Decision::default();
        let Err(all) = self.examine(Asker::Orchard, &Values::new(), now, standing, part) else {
            return decision;
        };
        for no in all {
            let input = if let No::Input(name) = &no {
                self.input.get(name)
            } else {
                None
            };
            decision.record(no, standing.unplaced, input);
        }
        decision
    }

    /// The exact input that may go now. `wants` is what an agent asked for. By itself there is none.
    /// `part` is the one that tells how its request went.
    pub fn allows(
        &self,
        asker: Asker,
        wants: &Values,
        now: &Values,
        standing: Standing,
        part: Option<&str>,
    ) -> Result<Values, No> {
        self.examine(asker, wants, now, standing, part)
            .map_err(|all| all.into_iter().next().expect("a refusal has a reason"))
    }

    fn examine(
        &self,
        asker: Asker,
        wants: &Values,
        now: &Values,
        standing: Standing,
        part: Option<&str>,
    ) -> Result<Values, Vec<No>> {
        let mut reasons = Vec::new();
        let theirs = matches!(
            (self.who, asker),
            (Who::Lead, Asker::Lead)
                | (Who::Worker, Asker::Worker)
                | (Who::ByItself, Asker::Orchard)
        );
        let by_itself = asker == Asker::Orchard;
        let soonest = self.every_hours.map(|hours| hours * HOUR);
        let too_soon = soonest
            .zip(standing.last_ago)
            .is_some_and(|(s, ago)| ago < s);
        let once_more = by_itself && standing.is_next_try();
        let failed = standing.last.is_some_and(|last| last.failed);
        let same_grounds = standing.same_grounds && !failed && !self.goes_on();
        let already = !once_more && (standing.acted_on_version || same_grounds);
        let next_in = standing.last.and_then(|last| last.next_in);
        let limit = self.again.unwrap_or_default().tries;
        let tried = (standing.last)
            .is_some_and(|last| last.failed && last.same_version && last.tries >= limit);
        let no_more = match by_itself {
            true => once_more && next_in.is_none(),
            false => tried,
        };
        // What the first ask made of its own part says nothing about the next one.
        let is_its_own = |of: &Of| matches!(of, Of::Part(name) if Some(&**name) == part);
        let is_unmet = |condition: &Condition| {
            condition.holds(now) != Some(true) && !(once_more && is_its_own(&condition.of))
        };
        // Nobody waits for a try that cannot come any more, whatever else is in its way.
        if theirs && once_more && next_in == Some(0) {
            let real = |one: &Condition| is_unmet(one) && unmet(one, now) == Unmet::Real;
            if let Some(at) = self.conditions.iter().position(real) {
                reasons.push(No::Condition(at));
            }
        }
        let no = [
            (!theirs, No::NotTheirs),
            (!standing.confirmed, No::NotConfirmed),
            (standing.ends_draft, No::OnlyOwner),
            (standing.drafted != Drafted::No, No::Draft(standing.drafted)),
            (
                standing.merging != Merging::Free,
                No::Merging(standing.merging),
            ),
            (standing.paused, No::Paused),
            (standing.unplaced, No::Unplaced),
            (standing.rests, No::Rests),
            (standing.interrupted == Some(true), No::NoMoreTries),
            (standing.interrupted == Some(false), No::Pause),
            (by_itself && already, No::Already),
            (too_soon, No::TooSoon),
            (standing.in_a_row >= IN_A_ROW, No::TooOften),
            (no_more, No::NoMoreTries),
            (once_more && next_in > Some(0), No::Pause),
            (standing.at_work, No::AtWork),
        ];
        reasons.extend(no.into_iter().filter_map(|(is, why)| is.then_some(why)));
        for (at, condition) in self.conditions.iter().enumerate() {
            if is_unmet(condition) && !reasons.contains(&No::Condition(at)) {
                reasons.push(No::Condition(at));
            }
        }
        if by_itself {
            let input = self.own_input(now, &mut reasons);
            return if reasons.is_empty() {
                Ok(input)
            } else {
                Err(reasons)
            };
        }
        // One that is left out can mean more than any value that the owner allowed.
        let limited = self
            .input
            .iter()
            .filter(|(_, limit)| **limit != Limit::Open);
        let outside = limited
            .map(|(name, _)| name)
            .chain(wants.keys())
            .find(|name| {
                let given = self.input.get(*name).zip(wants.get(*name));
                !given.is_some_and(|(limit, value)| limit.fits(value, now))
            });
        if let Some(name) = outside {
            reasons.push(No::Input(name.clone()));
        }
        if reasons.is_empty() {
            Ok(wants.clone())
        } else {
            Err(reasons)
        }
    }

    /// Only steps go on from what they made themselves, and only after their hours.
    pub fn goes_on(&self) -> bool {
        let mut limits = self.input.values();
        self.every_hours.is_some() && limits.any(|limit| matches!(limit, Limit::Step { .. }))
    }

    /// What the choice rests on in this reading.
    pub fn grounds(&self, fields: &[Field], now: &Reading) -> Grounds {
        let steps = self.input.values().filter_map(|limit| match limit {
            Limit::Step { from, .. } => Some(from.into()),
            _ => None,
        });
        let named = self.conditions.iter().map(|condition| condition.of.key());
        Grounds::of(named.chain(steps), fields, now)
    }

    fn own_input(&self, now: &Values, reasons: &mut Vec<No>) -> Values {
        let mut input = Values::new();
        for (name, limit) in &self.input {
            let value = match limit {
                Limit::Is(value) => value.clone(),
                Limit::Step { from, .. } => {
                    let Some(Value::Number(from)) = now.get(from) else {
                        reasons.push(No::Input(name.clone()));
                        continue;
                    };
                    let next = limit.steps_to(*from);
                    if next == *from {
                        reasons.push(No::NothingLeft);
                        continue;
                    }
                    Value::Number(next)
                }
                Limit::Within { .. } | Limit::Open => {
                    reasons.push(No::Input(name.clone()));
                    continue;
                }
            };
            input.insert(name.clone(), value);
        }
        input
    }
}

/// The known values of the fields that a choice names, with the version for those that are about one
/// version. Another version alone is no other ground.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grounds(pub BTreeMap<String, (Value, Option<String>)>);

impl Grounds {
    /// What these are now, each by its [key](Of::key).
    pub fn of<'a>(
        keys: impl Iterator<Item = Cow<'a, str>>,
        fields: &[Field],
        now: &Reading,
    ) -> Self {
        let known = keys.filter_map(|key| {
            let per_version = match Of::at(&key) {
                Of::Part(_) => true,
                Of::Field(name) => fields.iter().find(|field| field.name == name)?.per_version,
            };
            let version = per_version.then(|| now.version.clone());
            let value = now.fields.get(&*key)?.clone();
            Some((key.into_owned(), (value, version)))
        });
        Self(known.collect())
    }

    /// Everything that a choice could name.
    pub fn of_all(fields: &[Field], now: &Reading) -> Self {
        Self::of(now.fields.keys().map(Into::into), fields, now)
    }

    /// Whether one of them is another one now. A field that nobody knows now says nothing.
    pub fn differ_from(&self, before: &Self) -> bool {
        let mut all = self.0.iter();
        all.any(|(name, value)| before.0.get(name) != Some(value))
    }

    /// Without those that are another value now. They stay a new reason, also if the value comes back.
    pub fn still_so(&self, now: &Self) -> Self {
        let mut all = self.0.clone();
        all.retain(|name, value| now.0.get(name).is_none_or(|now| now == value));
        Self(all)
    }

    /// What counts from now on, with the first reading after the action ran. What the action itself
    /// changed is no reason to run it again.
    pub fn after_own(&self, now: &Self, made: Option<&str>) -> Self {
        let mut all = self.0.clone();
        for (name, (value, version)) in &now.0 {
            if version
                .as_deref()
                .is_none_or(|version| Some(version) == made)
            {
                all.insert(name.clone(), (value.clone(), version.clone()));
            }
        }
        Self(all)
    }
}

impl Limit {
    fn steps_to(&self, from: f64) -> f64 {
        let Self::Step {
            step,
            at_least,
            at_most,
            ..
        } = self
        else {
            return from;
        };
        // A bound that is passed already takes nothing back.
        let next = from + step;
        if *step >= 0.0 {
            next.min(at_most.unwrap_or(next).max(from))
        } else {
            next.max(at_least.unwrap_or(next).min(from))
        }
    }

    fn fits(&self, value: &Value, now: &Values) -> bool {
        match self {
            Self::Open => true,
            Self::Is(only) => value == only,
            Self::Within { at_least, at_most } => is_number(value, |n| {
                at_least.is_none_or(|least| n >= least) && at_most.is_none_or(|most| n <= most)
            }),
            Self::Step { from, .. } => {
                let Some(Value::Number(from)) = now.get(from) else {
                    return false;
                };
                let to = self.steps_to(*from);
                is_number(value, |n| {
                    (from.min(to)..=from.max(to)).contains(&n) && n != *from
                })
            }
        }
    }
}

/// The words of the artifact type for the values of a choice.
pub type ValueTitles = BTreeMap<String, String>;

/// One input of an action, as its artifact type describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub name: String,
    pub title: String,
    pub of: Type,
    pub values: Vec<String>,
    /// How to say a value. One that is not here stands for itself.
    pub value_titles: ValueTitles,
    pub at_least: Option<f64>,
    pub at_most: Option<f64>,
    pub optional: bool,
    /// The field whose value its form begins with. What the owner sends counts.
    pub starts_with: Option<String>,
    /// The field that names those of the values that its source takes now, with commas.
    pub values_from: Option<String>,
    /// If there are any, it is the ID of an entry of one of these sorts.
    pub entries: Vec<String>,
}

impl Input {
    /// A value in an approved schedule, with the type of this input.
    pub fn schedule_value(&self, text: &str) -> Option<Value> {
        let value = match self.of {
            Type::Number => Value::Number(text.parse().ok().filter(|n: &f64| n.is_finite())?),
            Type::YesNo => Value::YesNo(match text {
                "yes" => true,
                "no" => false,
                _ => return None,
            }),
            _ => Value::Text(text.into()),
        };
        self.takes(&value).then_some(value)
    }

    pub fn takes(&self, value: &Value) -> bool {
        match (self.of, value) {
            (Type::Number, Value::Number(n)) => {
                self.at_least.is_none_or(|least| *n >= least)
                    && self.at_most.is_none_or(|most| *n <= most)
            }
            (Type::Choice, Value::Text(one)) => self.values.contains(one),
            (Type::YesNo, Value::YesNo(_)) => true,
            (Type::Text, Value::Text(text)) => {
                text.chars().count() <= LINE && !text.contains(['\n', '\r'])
            }
            (Type::LongText, Value::Text(text)) => text.chars().count() <= LONG_TEXT,
            (Type::Link | Type::Time, Value::Text(text)) => text.chars().count() <= LINE,
            _ => false,
        }
    }
}

/// Whether these are all the inputs of an action, each with a value that it takes. The error names
/// the first that is not.
pub fn check_input(inputs: &[Input], given: &Values) -> Result<(), String> {
    let known: BTreeSet<_> = inputs.iter().map(|input| &input.name).collect();
    if let Some(other) = given.keys().find(|name| !known.contains(name)) {
        return Err(format!("It has no input {other}."));
    }
    for input in inputs {
        match given.get(&input.name) {
            None if input.optional => {}
            None => return Err(format!("{} is missing.", input.title)),
            Some(value) if input.takes(value) => {}
            Some(_) => return Err(format!("{} cannot be this value.", input.title)),
        }
    }
    Ok(())
}

/// Whether each input that names an entry names one that `sort_of` knows, with one of the sorts that it
/// takes. The error names the first that does not.
pub fn check_entries<'a>(
    inputs: &[Input],
    given: &Values,
    sort_of: impl Fn(&str) -> Option<&'a str>,
) -> Result<(), String> {
    for input in inputs.iter().filter(|input| !input.entries.is_empty()) {
        let names = |value: &Value| match value {
            Value::Text(id) => {
                sort_of(id).is_some_and(|sort| input.entries.iter().any(|one| one == sort))
            }
            _ => false,
        };
        if given.get(&input.name).is_some_and(|value| !names(value)) {
            return Err(format!(
                "{} names nothing that Orchard has read, or something that is gone.",
                input.title
            ));
        }
    }
    Ok(())
}

/// A field with its title and the values of a choice, for words and for what the owner saves.
#[derive(Clone, Debug, PartialEq)]
pub struct Titled {
    pub field: Field,
    pub title: String,
    pub values: Vec<String>,
    pub value_titles: ValueTitles,
}

fn titled<'a>(fields: &'a [Titled], of: &Of) -> Option<&'a Titled> {
    let mut fields = fields.iter();
    fields.find(|one| matches!(of, Of::Field(name) if *name == one.field.name))
}

/// Whether a choice of the owner fits the action. The error is one sentence.
pub fn check_choice(choice: &Choice, inputs: &[Input], fields: &[Titled]) -> Result<(), String> {
    if choice
        .every_hours
        .is_some_and(|hours| !(1..=8760).contains(&hours))
    {
        return Err("The hours have to be 1 to 8760.".into());
    }
    if choice.who == Who::ByItself && choice.conditions.is_empty() {
        return Err("Nothing happens by itself without a condition.".into());
    }
    for condition in &choice.conditions {
        condition.fits(fields)?;
    }
    if let Some(other) = (choice.input.keys()).find(|n| !inputs.iter().any(|i| i.name == **n)) {
        return Err(format!("It has no input {other}."));
    }
    for input in inputs {
        let Some(limit) = choice.input.get(&input.name) else {
            if input.optional {
                continue;
            }
            return Err(format!("Say what {} may be.", input.title));
        };
        let fits = match limit {
            Limit::Is(value) => input.takes(value),
            Limit::Step { from, step, .. } => {
                let from = fields.iter().find(|one| one.field.name == *from);
                input.of == Type::Number
                    && *step != 0.0
                    && from.is_some_and(|one| one.field.of == Type::Number)
            }
            Limit::Within { .. } => input.of == Type::Number && choice.who != Who::ByItself,
            Limit::Open => choice.who != Who::ByItself,
        };
        if !fits {
            return Err(format!("{} cannot have this limit.", input.title));
        }
    }
    match choice.again {
        None => Ok(()),
        Some(_) if choice.who != Who::ByItself => {
            Err("Only what happens by itself is tried again.".into())
        }
        Some(again) if !(1..=10).contains(&again.tries) => {
            Err("The tries have to be 1 to 10.".into())
        }
        Some(again) if !(1..=1440).contains(&again.minutes) => {
            Err("The minutes have to be 1 to 1440.".into())
        }
        Some(_) => Ok(()),
    }
}

/// Where a choice counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach<'a> {
    Everywhere,
    /// Such as a repository, as its artifact type says it.
    Place(&'a str),
    Project,
    Task,
    Artifact,
}

/// The whole choice in one or two sentences, for the page and for the record of each action. While the
/// owner still chooses, the page writes the same ones itself: `ruleSaid` in `web/src/ui/kinds.ts`.
pub fn says(
    choice: &Choice,
    reach: Reach<'_>,
    action: &str,
    inputs: &[Input],
    fields: &[Titled],
) -> String {
    let place = match reach {
        Reach::Project => String::new(),
        Reach::Everywhere => " everywhere".into(),
        Reach::Place(place) => format!(" for {place}"),
        Reach::Task => " for this task".into(),
        Reach::Artifact => " for this one".into(),
    };
    let limits = inputs.iter().filter_map(|input| {
        let limit = choice.input.get(&input.name)?;
        Some(limit_says(limit, input, fields))
    });
    let limits = and(&limits.collect::<Vec<_>>());
    let conditions = choice.conditions.iter();
    let conditions = conditions.map(|one| condition_says(one, fields));
    let conditions = and(&conditions.collect::<Vec<_>>());
    let every = match choice.every_hours {
        None => String::new(),
        Some(1) => ", at most every hour".into(),
        Some(hours) => format!(", at most every {hours} hours"),
    };
    let who = match (choice.who, reach) {
        (Who::Owner, _) => return format!("“{action}” waits for you each time{place}."),
        (Who::ByItself, _) => {
            let with = match &*limits {
                "" => String::new(),
                limits => format!(", with {limits},"),
            };
            return format!(
                "Orchard does “{action}” by itself{place}{with} as soon as {conditions}. It does it \
                 for exactly the version that it checked, and once for each version{every}.{}",
                choice.again.map_or_else(String::new, again_says)
            );
        }
        (Who::Lead, _) => "The Lead",
        (Who::Worker, Reach::Task | Reach::Artifact) => "The worker",
        (Who::Worker, _) => "The worker of a linked task",
    };
    let mut all = format!("{who} may do “{action}”{place} without asking you");
    if !limits.is_empty() {
        all += &format!(", with {limits}");
    }
    if !conditions.is_empty() {
        all += &format!(", if {conditions}");
    }
    format!("{all}{every}. Otherwise it is a draft for you.")
}

/// Only for what asks for something, because only that can fail later.
fn again_says(again: Again) -> String {
    let minutes = match again.minutes {
        1 => "a minute".into(),
        minutes => format!("{minutes} minutes"),
    };
    match again.tries {
        1 => " If that fails, it does not try again.".into(),
        2 => format!(" If that fails, it tries once more after {minutes}."),
        tries => format!(
            " If that fails, it tries again after {minutes} and then after longer pauses, {tries} \
             times in all."
        ),
    }
}

fn limit_says(limit: &Limit, input: &Input, fields: &[Titled]) -> String {
    let title = &input.title;
    let bounds = |least: &Option<f64>, most: &Option<f64>| {
        let least = least.map(|n| format!("at least {n}"));
        let most = most.map(|n| format!("at most {n}"));
        and(&least.into_iter().chain(most).collect::<Vec<_>>())
    };
    match limit {
        Limit::Is(value) => {
            let value = in_words(value, input.of, &input.value_titles);
            format!("“{value}” as “{title}”")
        }
        Limit::Open => format!("any “{title}”"),
        Limit::Within { at_least, at_most } => match &*bounds(at_least, at_most) {
            "" => format!("any “{title}”"),
            bounds => format!("“{title}” {bounds}"),
        },
        Limit::Step {
            from,
            step,
            at_least,
            at_most,
        } => {
            let field = fields.iter().find(|one| one.field.name == *from);
            let from = field.map_or(from, |one| &one.title);
            let word = if *step < 0.0 { "below" } else { "above" };
            let first = format!("“{title}” {} {word} “{from}”", step.abs());
            match &*bounds(at_least, at_most) {
                "" => first,
                bounds => format!("{first}, {bounds}"),
            }
        }
    }
}

/// Such as “Test” is “passed”.
pub fn condition_says(condition: &Condition, fields: &[Titled]) -> String {
    let Needs { title, needs, .. } = needs(condition, fields, &Values::new());
    format!("“{title}” is {needs}")
}

/// One condition in words, and what is there now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needs {
    pub title: String,
    pub needs: String,
    /// `None` if nobody knows it now.
    pub is: Option<String>,
}

pub fn needs(condition: &Condition, fields: &[Titled], now: &Values) -> Needs {
    let field = titled(fields, &condition.of);
    let says = |value: &Value| match field {
        Some(one) => in_words(value, one.field.of, &one.value_titles),
        None => shown(value, &ValueTitles::new()),
    };
    Needs {
        title: field.map_or_else(|| condition.of.name().into(), |one| one.title.clone()),
        needs: match &condition.test {
            Test::Is(Value::Number(n)) => n.to_string(),
            Test::Is(value) => format!("“{}”", says(value)),
            Test::AtLeast(n) => format!("at least {n}"),
            Test::AtMost(n) => format!("at most {n}"),
        },
        is: now.get(&*condition.of.key()).map(says),
    }
}

/// As the page shows it between quotes: a choice without words of its own has no underscores.
fn in_words(value: &Value, of: Type, titles: &ValueTitles) -> String {
    match value {
        Value::Text(text) if of == Type::Choice && !titles.contains_key(text) => {
            text.replace('_', " ")
        }
        _ => shown(value, titles),
    }
}

/// A value in words. Whatever is stored, compared or sent keeps the value itself.
pub fn shown(value: &Value, titles: &ValueTitles) -> String {
    match value {
        Value::YesNo(true) => "yes".into(),
        Value::YesNo(false) => "no".into(),
        Value::Number(n) => n.to_string(),
        Value::Text(text) => titles.get(text).unwrap_or(text).clone(),
    }
}

/// The same in the middle of a sentence. The artifact type may have written "As one commit" for a list.
fn within(value: &Value, titles: &ValueTitles) -> String {
    let said = shown(value, titles);
    let is_title = matches!(value, Value::Text(text) if titles.contains_key(text));
    let mut letters = said.chars();
    match letters.next() {
        Some(first)
            if is_title
                && first.is_uppercase()
                && !letters.next().is_some_and(char::is_uppercase) =>
        {
            first.to_lowercase().chain(said.chars().skip(1)).collect()
        }
        _ => said,
    }
}

/// `{name}` in a sentence of the artifact type stands for that input. An optional one that is not there is a
/// dash.
pub fn filled(sentence: &str, inputs: &[Input], given: &Values) -> String {
    let mut text = String::new();
    let mut rest = sentence;
    // One pass, so what an input says is never filled in again.
    while let Some((before, after)) = rest.split_once('{') {
        text += before;
        let named = after.split_once('}').and_then(|(name, after)| {
            let input = inputs.iter().find(|input| input.name == name)?;
            Some((input, after))
        });
        match named {
            Some((input, after)) => {
                let words = if text.is_empty() { shown } else { within };
                let value = given.get(&input.name);
                text += &value.map_or_else(|| "–".into(), |v| words(v, &input.value_titles));
                rest = after;
            }
            None => {
                text.push('{');
                rest = after;
            }
        }
    }
    text + rest
}

#[cfg(test)]
mod tests;
