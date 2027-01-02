//! A flag that opens step by step, by the schedule that the owner approved with the design. Orchard
//! moves it and nobody else, see decision 020. Everything here gets the time and what was read as a
//! value.

use std::collections::BTreeSet;

use crate::{
    artifact::{Measured, Measurement},
    block, line,
};

const HOUR: i64 = 60 * 60_000;
const MOST_STEPS: usize = 10;
/// In percent. A smaller share is too close to none at all.
const SMALLEST: f64 = 0.01;
const MOST_WATCHED: usize = 5;
const LONGEST_STEP: i64 = 60 * 24 * HOUR;
const LONGEST_WAIT: i64 = 7 * 24 * HOUR;
/// How far a number may be behind. Older than that, nobody knows how it is now.
pub const FRESH: i64 = 15 * 60_000;
/// Clocks are corrected a little all the time. More than this backwards, and nobody knows how long a
/// step was.
const CORRECTED: i64 = 60_000;
/// How long a source may go on showing the share from before.
const SHOWS: i64 = 5 * 60_000;
/// How long a word that the logs are clear lets a flag go up. What came after it nobody read.
pub const LOGS_COUNT: i64 = HOUR;
const MOST_READS: i64 = 50;
/// How often going up is tried before the owner has to look.
pub const MOST_TRIES: i64 = 3;

/// What stands for a source that is the owner.
const ASK_ME: &str = "ask me";
/// The unnamed change, or all changes for an approval from before schedules could name them.
pub const THIS_CHANGE: &str = "this change";

#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    /// The lines of the block, as the owner approved them.
    pub text: String,
    /// As the design names it, such as the path of a file and a name in it.
    pub flag: String,
    /// What its artifact type has to know besides the share, such as which variant people get.
    pub with: Vec<(String, String)>,
    /// The changes that have to run before it opens.
    pub needs: Vec<String>,
    /// Where they have to run. `None` if the owner says it.
    pub runs_in: Option<String>,
    /// In percent, each more than the one before.
    pub steps: Vec<Step>,
    /// Empty if the owner decides after each step.
    pub watch: Vec<Watch>,
    /// What an agent reads before each step after the first.
    pub logs: Option<ReadsLogs>,
    /// What else has to happen, if turning it off is not enough.
    pub not_enough: Option<String>,
    pub clean_up: CleanUp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub share: f64,
    /// In milliseconds.
    pub lasts: i64,
}

/// The log that an agent reads before each step after the first. An agent wrote the design, so it never
/// says who reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadsLogs {
    pub of: String,
    /// How often an agent may start for it, over all steps.
    pub most: i64,
    /// How long nobody may know what the log says until the owner is asked, in milliseconds.
    pub asks_after: i64,
}

/// One number, and what it has to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub of: String,
    pub worse: Worse,
    /// Good up to this one, or from it on. It counts itself.
    pub good: f64,
    /// Off from this one on, or below it.
    pub off: f64,
    /// How much data a step needs.
    pub least: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worse {
    Higher,
    Lower,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CleanUp {
    /// This many days after everyone has it.
    After(i64),
    /// It is there for good, with the reason.
    Stays(String),
}

/// Every flag that a design names. The error says in words what is missing, and such a design cannot be
/// approved.
pub fn named(design: &str) -> Result<Vec<Schedule>, String> {
    resolve(design, false)
}

/// Reads a design whose existing approval can still say "this change" for several changes.
/// That always means the whole task, even when the design omitted a change already merged.
pub fn approved(design: &str) -> Result<Vec<Schedule>, String> {
    resolve(design, true)
}

fn resolve(design: &str, approved: bool) -> Result<Vec<Schedule>, String> {
    let mut schedules = blocks_of(design)?;
    if schedules.is_empty() {
        return Ok(schedules);
    }
    let changes = line::named(design)?;
    for schedule in &mut schedules {
        if schedule.needs == [THIS_CHANGE] && (approved || changes.len() <= 1) {
            continue;
        }
        let mut wanted: BTreeSet<_> = schedule.needs.iter().map(String::as_str).collect();
        if let Some(name) = wanted
            .iter()
            .find(|name| !changes.iter().any(|one| one.name == **name))
        {
            let names: Vec<_> = changes.iter().map(|one| one.name.as_str()).collect();
            let choices = if names.is_empty() {
                THIS_CHANGE.into()
            } else {
                names.join(", ")
            };
            return Err(format!(
                "The schedule of “{}” cannot use “{name}”. Choose from {choices}.",
                schedule.flag
            ));
        }
        // Each change stands only on one above it, so one walk back reaches every prerequisite.
        let mut needs = Vec::new();
        for change in changes.iter().rev() {
            if wanted.contains(change.name.as_str()) {
                needs.push(change.name.clone());
                if let Some(on) = &change.stands_on {
                    wanted.insert(on);
                }
            }
        }
        needs.reverse();
        schedule.needs = needs;
    }
    Ok(schedules)
}

fn blocks_of(design: &str) -> Result<Vec<Schedule>, String> {
    let blocks = block::all(design, &SCHEDULE)?;
    let all: Vec<Schedule> = blocks
        .iter()
        .map(|block| Schedule::read(block))
        .collect::<Result<_, _>>()?;
    let mut flags = BTreeSet::new();
    match all.iter().find(|one| !flags.insert(&*one.flag)) {
        Some(twice) => Err(format!("There are two schedules for “{}”.", twice.flag)),
        None => Ok(all),
    }
}

const SCHEDULE: block::Sort = block::Sort {
    begins: "```rollout",
    is: "A schedule",
    no_end: "The schedule for a flag does not end.",
    looks_like_one: |line, words| {
        let has_steps = |text: &str| steps(text.trim()).is_ok();
        let words = words.unwrap_or_default().to_lowercase();
        let mut words = words.split(|c: char| !c.is_alphanumeric());
        words.any(|word| word == "rollout") || line.strip_prefix("steps:").is_some_and(has_steps)
    },
};

const FLAG: &str = "flag";
const WITH: &str = "with";
const NEEDS: &str = "needs";
const RUNS_IN: &str = "runs in";
const STEPS: &str = "steps";
const WATCH: &str = "watch";
const LOGS: &str = "logs";
const IF_BAD: &str = "if a number turns bad";
const ENOUGH: &str = "off is enough";
const CLEAN_UP: &str = "clean up";
const LINES: [&str; 10] = [
    FLAG, WITH, NEEDS, RUNS_IN, STEPS, WATCH, LOGS, IF_BAD, ENOUGH, CLEAN_UP,
];

impl Schedule {
    /// Reads the lines between the two marks.
    pub fn read(block: &str) -> Result<Self, String> {
        let mut lines: Vec<(&str, &str)> = Vec::new();
        for line in block.lines().filter(|line| !line.trim().is_empty()) {
            let (name, value) = line
                .split_once(':')
                .ok_or_else(|| format!("“{}” is no line of a schedule.", line.trim()))?;
            let (name, value) = (name.trim(), value.trim());
            let known = LINES.into_iter().find(|known| *known == name);
            let known = known.ok_or_else(|| format!("A schedule has no line “{name}”."))?;
            if ![WITH, WATCH].contains(&known) && lines.iter().any(|(one, _)| *one == known) {
                return Err(format!("“{known}” is there twice in one schedule."));
            }
            lines.push((known, value));
        }
        let flag = lines.iter().find(|(name, _)| *name == FLAG);
        let flag = flag.map_or("", |(_, value)| *value);
        let about = match flag {
            "" => "a flag".into(),
            flag => format!("“{flag}”"),
        };
        let all = |name: &str| -> Vec<&str> {
            let of = lines.iter().filter(|(one, _)| *one == name);
            of.map(|(_, value)| *value).collect()
        };
        let one = |name: &str| match all(name).first() {
            Some(value) if !value.is_empty() => Ok(*value),
            _ => Err(format!("The schedule of {about} does not say “{name}”.")),
        };
        let wrong = |why: String| format!("The schedule of {about}: {why}");

        one(FLAG)?;
        let with = all(WITH).into_iter().map(|pair| {
            let (name, value) = pair.split_once('=').ok_or_else(|| {
                wrong(format!(
                    "“{WITH}” needs a name, = and a value, not “{pair}”."
                ))
            })?;
            Ok((name.trim().to_owned(), value.trim().to_owned()))
        });
        let with: Vec<_> = with.collect::<Result<_, String>>()?;
        let names: BTreeSet<_> = with.iter().map(|(name, _)| name).collect();
        if names.len() != with.len() {
            return Err(wrong(format!("“{WITH}” names the same thing twice.")));
        }
        let needs: Vec<_> = one(NEEDS)?.split(',').map(str::trim).collect();
        if needs != [THIS_CHANGE] {
            let mut seen = BTreeSet::new();
            for name in &needs {
                if !line::is_name(name) || *name == "nothing" || !seen.insert(name) {
                    return Err(wrong(format!(
                        "“{NEEDS}” takes each change name once, separated by commas. Check “{name}”."
                    )));
                }
            }
        }
        let runs_in = Some(one(RUNS_IN)?).filter(|value| *value != ASK_ME);
        let steps = steps(one(STEPS)?).map_err(wrong)?;
        one(WATCH)?;
        let watch = match &all(WATCH)[..] {
            [ASK_ME] => vec![],
            all => (all.iter().map(|one| watched(one)))
                .collect::<Result<Vec<_>, _>>()
                .map_err(wrong)?,
        };
        let different: BTreeSet<_> = watch.iter().map(|one| &one.of).collect();
        if watch.len() > MOST_WATCHED || different.len() != watch.len() {
            return Err(wrong(format!(
                "it can watch {MOST_WATCHED} different numbers at most."
            )));
        }
        let logs = match all(LOGS).first() {
            Some(line) => Some(reads_logs(line, steps.len()).map_err(wrong)?),
            None => None,
        };
        if one(IF_BAD)? != "turn it off" {
            return Err(wrong(format!("“{IF_BAD}” can only be “turn it off”.")));
        }
        let not_enough = match one(ENOUGH)? {
            "yes" => None,
            said => Some(reason(said, "no").ok_or_else(|| {
                wrong(format!(
                    "“{ENOUGH}” is “yes”, or “no, because …” with what else has to happen."
                ))
            })?),
        };
        let clean_up = clean_up(one(CLEAN_UP)?).map_err(wrong)?;
        let ends_with_all = steps.last().is_some_and(|step| is(step.share, 100.0));
        if matches!(clean_up, CleanUp::After(_)) && !ends_with_all {
            return Err(wrong(
                "its last step has to be 100%, or it can never be cleaned up.".into(),
            ));
        }
        Ok(Self {
            text: block.into(),
            flag: flag.into(),
            with,
            needs: needs.into_iter().map(String::from).collect(),
            runs_in: runs_in.map(Into::into),
            steps,
            watch,
            logs,
            not_enough,
            clean_up,
        })
    }

    /// Even a good reading cannot replace a tap for an unwatched step after the first.
    pub fn needs_tap(&self, share: f64, kept: bool) -> bool {
        kept || (share > SAME && self.watch.is_empty())
    }

    /// The first step that is more than this.
    pub fn after(&self, share: f64) -> Option<Step> {
        let mut steps = self.steps.iter();
        steps.find(|step| step.share > share + SAME).copied()
    }

    /// How long it stays at a share before the next step. One in between lasts as long as the step
    /// before it.
    fn lasts(&self, share: f64) -> i64 {
        let mut steps = self.steps.iter().rev();
        let step = steps.find(|step| step.share <= share + SAME);
        step.or(self.steps.first()).map_or(0, |step| step.lasts)
    }

    /// The way that it goes, such as "10% for 1 day, 50% for 2 days, 100% for 1 day".
    pub fn way(&self) -> String {
        let steps = self.steps.iter();
        let steps = steps.map(|step| format!("{} for {}", percent(step.share), long(step.lasts)));
        steps.collect::<Vec<_>>().join(", ")
    }
}

impl Watch {
    /// Such as "good up to 0.1, off from 0.2".
    pub fn says(&self) -> String {
        let least = match self.least {
            0.0 => String::new(),
            least => format!(", with {least} measured at least"),
        };
        match self.worse {
            Worse::Higher => format!("good up to {}, off from {}{least}", self.good, self.off),
            Worse::Lower => format!("good from {}, off below {}{least}", self.good, self.off),
        }
    }

    pub fn worst(&self, measured: &Measured) -> f64 {
        match self.worse {
            Worse::Higher => measured.highest,
            Worse::Lower => measured.lowest,
        }
    }

    pub fn crosses(&self, measured: &Measured) -> bool {
        self.is_crossed(self.worst(measured))
    }

    pub fn goes(&self, measured: &Measured) -> bool {
        self.is_good(self.worst(measured))
    }

    fn is_crossed(&self, value: f64) -> bool {
        match self.worse {
            Worse::Higher => value >= self.off,
            Worse::Lower => value < self.off,
        }
    }

    fn is_good(&self, value: f64) -> bool {
        match self.worse {
            Worse::Higher => value <= self.good,
            Worse::Lower => value >= self.good,
        }
    }
}

fn steps(text: &str) -> Result<Vec<Step>, String> {
    let mut all: Vec<Step> = Vec::new();
    for one in text.split(',').map(str::trim) {
        let step = one.split_once("% for ").and_then(|(share, lasts)| {
            Some(Step {
                share: number(share)?,
                lasts: time(lasts)?,
            })
        });
        let step = step.ok_or_else(|| {
            format!("“{one}” is no step. One is such as “10% for 24 hours” or “50% for 2 days”.")
        })?;
        if !(step.share > 0.0 && step.share <= 100.0) {
            return Err(format!("{}% is no share of all people.", step.share));
        }
        if step.share < SMALLEST {
            return Err(format!(
                "{}% is too little, a step has {SMALLEST}% at least.",
                step.share
            ));
        }
        if !(HOUR..=LONGEST_STEP).contains(&step.lasts) {
            return Err(format!("“{one}” has to last 1 hour to 60 days."));
        }
        if all
            .last()
            .is_some_and(|last| last.share + SAME >= step.share)
        {
            return Err("each step has to be more than the one before.".into());
        }
        all.push(step);
    }
    match all.len() {
        1..=MOST_STEPS => Ok(all),
        _ => Err(format!("it can have {MOST_STEPS} steps at most.")),
    }
}

fn watched(text: &str) -> Result<Watch, String> {
    let wrong = || {
        format!(
            "“{text}” does not say a number and its limits, such as “…, good up to 0.1, off from \
             0.2, at least 500” or “…, good from 99.5, off below 99, at least 500”."
        )
    };
    let (rest, least) = text.rsplit_once(", at least ").ok_or_else(wrong)?;
    let (rest, off) = rest.rsplit_once(", off ").ok_or_else(wrong)?;
    let (of, good) = rest.rsplit_once(", good ").ok_or_else(wrong)?;
    let (worse, good, off) = match (good.strip_prefix("up to "), off.strip_prefix("from ")) {
        (Some(good), Some(off)) => (Worse::Higher, good, off),
        _ => {
            let good = good.strip_prefix("from ").ok_or_else(wrong)?;
            let off = off.strip_prefix("below ").ok_or_else(wrong)?;
            (Worse::Lower, good, off)
        }
    };
    let read = |text: &str| number(text).ok_or_else(wrong);
    let watch = Watch {
        of: of.trim().into(),
        worse,
        good: read(good)?,
        off: read(off)?,
        least: read(least)?,
    };
    if watch.of.is_empty() || watch.least < 0.0 {
        return Err(wrong());
    }
    if watch.is_crossed(watch.good) {
        return Err(format!(
            "“{}” would be good and too bad at once with {}.",
            watch.of, watch.good
        ));
    }
    Ok(watch)
}

fn reads_logs(text: &str, steps: usize) -> Result<ReadsLogs, String> {
    let wrong = || {
        format!(
            "“{text}” does not say a log and who hears of it, such as “…, at most 6 reads, ask me \
             after 2 hours”."
        )
    };
    let (rest, after) = text.rsplit_once(", ask me after ").ok_or_else(wrong)?;
    let (of, most) = rest.rsplit_once(", at most ").ok_or_else(wrong)?;
    let most = most.strip_suffix(" reads").ok_or_else(wrong)?;
    let logs = ReadsLogs {
        of: of.trim().into(),
        most: most.parse().map_err(|_| wrong())?,
        asks_after: time(after.trim()).ok_or_else(wrong)?,
    };
    if logs.of.is_empty() {
        return Err(wrong());
    }
    if !(HOUR..=LONGEST_WAIT).contains(&logs.asks_after) {
        return Err("it asks you 1 hour to 7 days after nobody could read the logs.".into());
    }
    let least = i64::try_from(steps).unwrap_or(i64::MAX) - 1;
    if least == 0 {
        return Err("nobody reads logs, because no step comes after the first.".into());
    }
    if !(least..=MOST_READS).contains(&logs.most) {
        return Err(format!(
            "it reads logs {least} to {MOST_READS} times, once at least before each step after the \
             first."
        ));
    }
    Ok(logs)
}

fn clean_up(text: &str) -> Result<CleanUp, String> {
    let days = text.strip_suffix(" after everyone has it");
    let days = days.and_then(|days| days.split_once(' '));
    let days = days.filter(|(_, unit)| ["day", "days"].contains(unit));
    let days = days.and_then(|(days, _)| days.parse().ok());
    match (days, reason(text, "stays")) {
        (Some(days @ 1..=365), _) => Ok(CleanUp::After(days)),
        (None, Some(why)) => Ok(CleanUp::Stays(why)),
        _ => Err(format!(
            "“{CLEAN_UP}” is such as “14 days after everyone has it”, or “stays, because …”."
        )),
    }
}

/// What stands behind such as "no, because".
fn reason(text: &str, word: &str) -> Option<String> {
    let why = text.strip_prefix(word)?.strip_prefix(", because ")?.trim();
    (!why.is_empty()).then(|| why.into())
}

fn time(text: &str) -> Option<i64> {
    let (many, unit) = text.split_once(' ')?;
    let many: i64 = many.parse().ok()?;
    let unit = match unit {
        "hour" | "hours" => HOUR,
        "day" | "days" => 24 * HOUR,
        _ => return None,
    };
    many.checked_mul(unit)
}

fn number(text: &str) -> Option<f64> {
    let is_plain = |c: char| c.is_ascii_digit() || c == '.' || c == '-';
    let number: f64 = text.trim().parse().ok()?;
    (number.is_finite() && text.trim().chars().all(is_plain)).then_some(number)
}

const SAME: f64 = 1e-6;

/// Whether two shares are the same. A source can round one a little.
pub fn is(one: f64, other: f64) -> bool {
    (one - other).abs() <= SAME
}

pub fn percent(share: f64) -> String {
    format!("{share}%")
}

/// Such as "36 hours" or "2 days".
pub fn long(lasts: i64) -> String {
    let hours = lasts / HOUR;
    let (many, unit) = match hours {
        ..24 => (hours, "hour"),
        _ if hours % 24 == 0 => (hours / 24, "day"),
        _ => (hours, "hour"),
    };
    match (hours, many) {
        (..1, _) => "less than an hour".into(),
        (_, 1) => format!("1 {unit}"),
        _ => format!("{many} {unit}s"),
    }
}

/// Where a rollout is, as the store keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    /// What Orchard gave last and saw there, and 0 before the first step.
    pub share: f64,
    /// Since when the time of this step counts.
    pub since: i64,
    /// Up to when every number was compared with the limit that turns the flag off. Before
    /// [`At::since`] if the step began before the numbers of the one before it were all read.
    pub read_to: i64,
    /// It has to be off, or is, and only the owner lets it go up again.
    pub off: bool,
    /// The owner let the next step come.
    pub next: bool,
    /// When this rule was asked last.
    pub asked_at: i64,
}

impl At {
    /// Before the first look, for a flag that has this share.
    pub fn given(share: f64, now: i64) -> Self {
        Self {
            share,
            since: now,
            read_to: now,
            off: false,
            next: false,
            asked_at: now,
        }
    }

    /// Where the flag is once another design was approved for it. An approval answers nothing that the
    /// flag asks, so what somebody gave by hand is still not what Orchard gave, and off stays off.
    pub fn approved_again(self, now: i64) -> Self {
        Self {
            since: now,
            read_to: self.read_to.min(now),
            next: false,
            asked_at: now,
            ..self
        }
    }
}

/// Whether the changes that the flag needs run where they have to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    NotMerged,
    /// There is no deployment reading that can settle a missing merge confirmation.
    MergeUnknown {
        why: String,
        /// Only a lost confirmation warrants a warning. Both cases wait.
        lost_confirmation: bool,
    },
    /// With what the source says.
    Not(String),
    /// Also if nobody looked.
    CannotTell(String),
    /// No source can tell. This is what the owner is asked about, with a space between several changes.
    OwnerSays(String),
    Yes,
}

/// Why it goes nowhere, whatever the numbers say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Owner,
    Project,
    NewerDesign,
    /// The task was dropped, or its initiative or project is over.
    TaskIsOver,
    /// Another version of the artifact type can do something else with the same words.
    KindChanged,
    LinkEnded,
    /// The owner said that a person always opens flags here. So it does not stand still: it goes on
    /// looking, and asks them before each step.
    NeedsPerson,
}

/// The last move, until a reading says what came of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tried {
    pub from: f64,
    pub to: f64,
    pub ended: Ended,
    /// How many went wrong one after the other, with this one.
    pub tries: i64,
    pub at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Running,
    Did,
    Refused,
    /// Nobody knows.
    Unsure,
}

/// What is known of the logs of this step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Logs {
    /// An agent found something at this share, and the owner did not answer yet. It holds the flag also if
    /// the time of the step begins again or another design names no log any more.
    pub found: bool,
    /// Only one for this share and this time, because any other says nothing about them.
    pub last: Option<Read>,
    /// Since when only the logs keep it from going up. `None` if that begins now.
    pub waits_since: Option<i64>,
    /// How often an agent may still start for them.
    pub left: i64,
}

/// One try to hear what the logs say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub says: Says,
    /// Up to when the logs were read.
    pub until: i64,
    /// Since when it stands like this.
    pub at: i64,
    /// How many said nothing one after the other, with this one.
    pub tries: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    /// An agent reads them now.
    Reads,
    Clear,
    Found,
    /// Also if no agent could start, it gave no answer, or a part of the logs is missing.
    CannotTell,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now<'a> {
    pub now: i64,
    pub at: At,
    /// Read after everything that Orchard did itself. `None` if nobody could.
    pub share: Option<f64>,
    /// Everything besides the share is as the design says, such as the variant. No as well if it can be read
    /// and has no share any more. Yes if nobody can read it.
    pub as_agreed: bool,
    pub live: &'a Live,
    /// One for each that the schedule watches, asked for the time since [`At::read_to`].
    pub numbers: &'a [Option<Measured>],
    pub hold: Option<Hold>,
    pub tried: Option<Tried>,
    pub off: Off,
    /// Counts only for a design that names a log.
    pub logs: Logs,
}

/// Whether Orchard may turn the flag off by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// It does what the owner agreed to, or the owner said off since.
    Agreed,
    /// The artifact type does something else for it now.
    Changed,
    /// The artifact type is gone, has no yes any more, or cannot do it.
    Impossible,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Stands(Why),
    /// Only the owner can say how it goes on.
    Asks(Ask),
    /// An agent reads the logs first, and then it can go to this step.
    Reads(f64),
    /// The next step, and nothing else.
    Up(f64),
    /// With what crossed its limit, if that is why.
    Off(Option<Crossed>),
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossed {
    /// Its place among those that the schedule watches.
    pub watch: usize,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// Its program runs now.
    Moving,
    /// It went wrong, and the next try comes at this time.
    TriesAt(i64),
    FlagUnknown,
    Hold(Hold),
    NotMerged,
    NotLive(String),
    CannotTellLive(String),
    /// Everything is good, and this much of the time is over.
    Watching {
        over: i64,
        of: i64,
    },
    /// This one was not good, so the time began again.
    NotGood(Crossed),
    /// Nobody knows this one now.
    NumberUnknown(usize),
    /// Nobody knows how this one was for a while, so the time began again.
    Gap(usize),
    TooLittle {
        watch: usize,
        has: f64,
    },
    ClockWentBack,
    /// Orchard gets the logs for the agent that reads them.
    LogsAreFetched,
    /// An agent reads the logs right now.
    LogsAreRead,
    /// Nobody knows yet what the logs say. The owner is asked at this time.
    LogsUnknown(i64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Whether this merged change runs where it has to.
    IsLive(String),
    /// The time of the step is over, and the design names no number or a person has to open it.
    NextStep(f64),
    /// An agent found something in the logs, and this would be the next step.
    LogsFound(f64),
    /// Nobody could say for too long what the logs say, and this would be the next step.
    LogsUnknown(f64),
    /// It is off, and going up again begins with this step.
    Again(f64),
    /// Somebody moved it. This is its share now.
    MovedByHand(f64),
    /// Somebody changed what people get. Its share is as it was, or it has none any more.
    ChangedByHand,
    /// Orchard cannot find out whether it did it.
    Unsure,
    /// It could not move it several times.
    CannotMove,
    /// It has to be off, and what turns it off is another thing than the owner agreed to.
    MayTurnOff(Option<Crossed>),
    /// It has to be off, and nothing of its artifact type can do that any more.
    CannotTurnOff(Option<Crossed>),
}

/// The most that people can have now. If nobody can read the flag, that is also what the last move would
/// have given, unless it is sure that it did nothing.
pub fn open_at_most(share: Option<f64>, at: &At, tried: Option<&Tried>) -> f64 {
    let tried = tried.filter(|tried| tried.ended != Ended::Refused);
    share.unwrap_or_else(|| tried.map_or(at.share, |tried| at.share.max(tried.to)))
}

/// Whether the numbers say something about the flag.
pub fn may_be_open(share: Option<f64>, at: &At, tried: Option<&Tried>) -> bool {
    open_at_most(share, at, tried) > SAME
}

/// Whether a number has been unavailable longer than its allowance.
pub fn overdue(since: i64, now: i64) -> bool {
    now.saturating_sub(since) > FRESH
}

/// Silence starts when the flag can first be open or at the last report, including a
/// report of no traffic. An older answer or a change of step cannot restart the allowance.
pub fn last_report(previous: Option<i64>, report: Option<Measurement>, now: i64) -> i64 {
    let since = previous.unwrap_or(now);
    let heard = match report {
        Some(Measurement::Values(value)) => value.until,
        Some(Measurement::EmptyUntil(at)) => at,
        None => since,
    };
    heard.max(since).min(now)
}

/// Where the rollout is then, and what comes next. Whoever keeps the first does it in one step with
/// writing down the second.
pub fn next(schedule: &Schedule, given: &Now<'_>) -> (At, Next) {
    let Now { now, tried, .. } = *given;
    let mut at = given.at;
    let went_back = given.at.asked_at - now > CORRECTED;
    at.asked_at = now;
    // A yes in spite of the logs is about those that the owner heard of, and not about new ones.
    let next_again = |at: At| at.next && schedule.logs.is_none();
    if went_back {
        at.since = now;
        at.read_to = at.read_to.min(now);
        at.next = next_again(at);
    }
    let begins_again = |at: At| At {
        since: now,
        read_to: read_to(schedule, given, at),
        next: next_again(at),
        ..at
    };
    if tried.is_some_and(|tried| tried.ended == Ended::Running) {
        return (at, Next::Stands(Why::Moving));
    }
    let most = open_at_most(given.share, &at, tried.as_ref());
    // It stays wrong until it was seen off, also if somebody opened it by hand after that.
    let turns_off = at.off && at.share > SAME;
    let crossed = crossed(schedule, given.numbers);
    if crossed.is_some() && most > SAME && !turns_off {
        at.off = true;
        at.share = at.share.max(most);
        return (at, turn_off(given, crossed));
    }
    if turns_off && given.share.is_none_or(|share| share > SAME) {
        return (at, turn_off(given, crossed));
    }
    let Some(share) = given.share else {
        return match given.hold {
            _ if !given.as_agreed => (begins_again(at), Next::Asks(Ask::ChangedByHand)),
            // Nobody can read it because of this, so it does not pass by itself.
            Some(hold @ (Hold::KindChanged | Hold::LinkEnded)) => {
                (at, Next::Stands(Why::Hold(hold)))
            }
            _ => (at, Next::Stands(Why::FlagUnknown)),
        };
    };
    if share <= SAME && (at.off || at.share <= SAME) {
        // Nobody has it, so what was measured until now says nothing about it.
        at = At {
            share: 0.0,
            since: now,
            read_to: now,
            ..at
        };
    }
    if at.off && share <= SAME {
        let first = schedule.steps.first().map_or(0.0, |step| step.share);
        return (at, Next::Asks(Ask::Again(first)));
    }
    if let Some(tried) = tried {
        if is(share, tried.to) {
            at = At {
                share: tried.to,
                since: now,
                read_to: read_to(schedule, given, at),
                next: false,
                ..at
            };
        } else if is(share, tried.from) {
            match tried.ended {
                // A source can take a moment until it shows what was done.
                Ended::Did if (0..SHOWS).contains(&(now - tried.at)) => {
                    return (at, Next::Stands(Why::Moving));
                }
                Ended::Unsure | Ended::Did => return (at, Next::Asks(Ask::Unsure)),
                _ if tried.tries >= MOST_TRIES => return (at, Next::Asks(Ask::CannotMove)),
                _ if now < tries_at(&tried) && !went_back => {
                    return (at, Next::Stands(Why::TriesAt(tries_at(&tried))));
                }
                _ => {}
            }
        }
    }
    let asks_first = given.hold == Some(Hold::NeedsPerson);
    // What stands still has no time that counts. A crossed limit was looked at above.
    let ask = match () {
        () if at.off || !is(share, at.share) => Some(Next::Asks(Ask::MovedByHand(share))),
        () if !given.as_agreed && share > SAME => Some(Next::Asks(Ask::ChangedByHand)),
        () => (given.hold.filter(|_| !asks_first)).map(|hold| Next::Stands(Why::Hold(hold))),
    };
    let ask = ask.or_else(|| match given.live {
        Live::Yes => None,
        Live::NotMerged => Some(Next::Stands(Why::NotMerged)),
        Live::Not(says) => Some(Next::Stands(Why::NotLive(says.clone()))),
        Live::MergeUnknown { .. } if schedule.needs == [THIS_CHANGE] => {
            Some(Next::Stands(Why::NotMerged))
        }
        Live::MergeUnknown { why: says, .. } | Live::CannotTell(says) => {
            Some(Next::Stands(Why::CannotTellLive(says.clone())))
        }
        Live::OwnerSays(change) => Some(Next::Asks(Ask::IsLive(change.clone()))),
    });
    if let Some(ask) = ask {
        return (begins_again(at), ask);
    }
    if at.share <= SAME {
        return after_checks(schedule, given, at);
    }
    if went_back {
        return (at, Next::Stands(Why::ClockWentBack));
    }
    let (at, over) = match time_over(schedule, given, at) {
        Ok(found) => found,
        Err((mut at, why)) => {
            // A yes was for how it was then.
            at.next &= !(asks_first && matches!(why, Why::NotGood(_) | Why::Gap(_)));
            return (at, Next::Stands(why));
        }
    };
    let of = schedule.lasts(at.share);
    if over < of {
        return (at, Next::Stands(Why::Watching { over, of }));
    }
    let few = schedule.watch.iter().zip(given.numbers).enumerate();
    let mut few = few.filter_map(|(watch, (wanted, had))| {
        let has = (*had)?.samples;
        (has < wanted.least).then_some(Why::TooLittle { watch, has })
    });
    if let Some(few) = few.next() {
        return (at, Next::Stands(few));
    }
    after_checks(schedule, given, at)
}

/// What can clear without a tap, before the next increase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitFor {
    Checks,
    Merge,
    Release,
    Flag,
    Move,
    Retry,
    Logs,
}

pub struct AfterPause {
    pub to: f64,
    pub moves: bool,
    pub reads: bool,
    pub waits: WaitFor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseStop {
    Owner,
    Ended,
    Unchecked,
}

impl Why {
    pub(crate) fn after_pause(&self) -> Result<WaitFor, PauseStop> {
        Ok(match self {
            Why::Hold(Hold::Owner | Hold::Project | Hold::NewerDesign) => {
                return Err(PauseStop::Owner);
            }
            Why::Hold(Hold::TaskIsOver | Hold::LinkEnded) => return Err(PauseStop::Ended),
            Why::Hold(Hold::KindChanged) => return Err(PauseStop::Unchecked),
            Why::Hold(Hold::NeedsPerson) => WaitFor::Checks,
            Why::NotMerged => WaitFor::Merge,
            Why::NotLive(_) | Why::CannotTellLive(_) => WaitFor::Release,
            Why::FlagUnknown => WaitFor::Flag,
            Why::Moving => WaitFor::Move,
            Why::TriesAt(_) => WaitFor::Retry,
            Why::LogsAreRead | Why::LogsAreFetched | Why::LogsUnknown(_) => WaitFor::Logs,
            Why::Watching { .. }
            | Why::TooLittle { .. }
            | Why::NumberUnknown(_)
            | Why::Gap(_)
            | Why::NotGood(_)
            | Why::ClockWentBack => WaitFor::Checks,
        })
    }
}

/// A forecast only. A retry or an unread flag can mask an independent hold in
/// `next`, so check that hold before looking past a temporary wait.
pub fn after_pause(
    schedule: &Schedule,
    given: &Now<'_>,
    live_confirmed: bool,
) -> Result<AfterPause, PauseStop> {
    let (at, outcome) = next(schedule, given);
    if let Some(hold) = given.hold {
        Why::Hold(hold).after_pause()?;
    }
    if at.off || matches!(given.live, Live::OwnerSays(_)) {
        return Err(PauseStop::Owner);
    }
    let to = schedule.after(at.share).ok_or(PauseStop::Ended)?.share;
    // A missing merge reading can hide a release the owner already confirmed.
    if schedule.runs_in.is_none() && !matches!(given.live, Live::Yes) {
        return Err(if live_confirmed {
            PauseStop::Unchecked
        } else {
            PauseStop::Owner
        });
    }
    let waits = match outcome {
        Next::Asks(why) => return Err(ask_after_pause(why)),
        Next::Done | Next::Off(_) => return Err(PauseStop::Ended),
        Next::Up(_) | Next::Reads(_) => WaitFor::Checks,
        Next::Stands(why) => why.after_pause()?,
    };
    // Apply the same step and log permissions even if the rollout stopped
    // before it reached them. A reader already running need not start again.
    let automatic = !schedule.needs_tap(at.share, given.hold == Some(Hold::NeedsPerson));
    let (moves, reads) = match after_checks(schedule, given, at).1 {
        Next::Up(_) => (true, false),
        Next::Reads(_) => (automatic, true),
        Next::Stands(Why::LogsAreRead) if automatic => (true, false),
        Next::Stands(Why::LogsUnknown(_)) if given.logs.left > 0 => (automatic, true),
        Next::Stands(Why::LogsAreRead | Why::LogsUnknown(_)) => return Err(PauseStop::Owner),
        Next::Stands(why) => {
            why.after_pause()?;
            return Err(PauseStop::Unchecked);
        }
        Next::Asks(why) => return Err(ask_after_pause(why)),
        Next::Off(_) | Next::Done => return Err(PauseStop::Ended),
    };
    Ok(AfterPause {
        to,
        moves,
        reads,
        waits,
    })
}

fn ask_after_pause(why: Ask) -> PauseStop {
    match why {
        Ask::IsLive(_)
        | Ask::NextStep(_)
        | Ask::LogsFound(_)
        | Ask::Again(_)
        | Ask::MayTurnOff(_)
        | Ask::CannotTurnOff(_) => PauseStop::Owner,
        // A subsequent observation can clear these without another tap.
        Ask::LogsUnknown(_)
        | Ask::CannotMove
        | Ask::Unsure
        | Ask::MovedByHand(_)
        | Ask::ChangedByHand => PauseStop::Unchecked,
    }
}

fn after_checks(schedule: &Schedule, given: &Now<'_>, at: At) -> (At, Next) {
    let asks_first = given.hold == Some(Hold::NeedsPerson);
    let needs_tap = schedule.needs_tap(at.share, asks_first);
    let up = |at: At, share| match needs_tap && !at.next {
        true => (at, Next::Asks(Ask::NextStep(share))),
        false => (at, Next::Up(share)),
    };
    if at.share <= SAME {
        let first = schedule.steps.first().map_or(0.0, |step| step.share);
        return up(at, first);
    }
    let step = schedule.after(at.share);
    if let Some(step) = step.filter(|_| given.logs.found && !at.next) {
        return (at, Next::Asks(Ask::LogsFound(step.share)));
    }
    if let (Some(step), Some(logs)) = (step, &schedule.logs)
        && !at.next
        && let Some(said) = unread(logs, given, step.share, needs_tap)
    {
        return (at, said);
    }
    match step {
        None => (at, Next::Done),
        Some(step) => up(at, step.share),
    }
}

/// What has to happen before it can go up, as far as the logs say. Only a clear word is none of that.
fn unread(logs: &ReadsLogs, given: &Now<'_>, to: f64, needs_tap: bool) -> Option<Next> {
    let (now, last) = (given.now, given.logs.last);
    match last {
        Some(read) if read.says == Says::Reads => return Some(Next::Stands(Why::LogsAreRead)),
        Some(read) if read.says == Says::Found => return Some(Next::Asks(Ask::LogsFound(to))),
        // Waiting for a tap must not spend another read. Only an automatic step needs a fresh one.
        Some(read)
            if read.says == Says::Clear
                && (needs_tap || (0..=LOGS_COUNT).contains(&(now - read.until))) =>
        {
            return None;
        }
        _ => {}
    }
    let asks_at = given.logs.waits_since.unwrap_or(now) + logs.asks_after;
    if now >= asks_at {
        return Some(Next::Asks(Ask::LogsUnknown(to)));
    }
    let failed = last.filter(|read| read.says == Says::CannotTell);
    let again_at = failed.map_or(now, |read| read.at + pause(read.tries));
    Some(match given.logs.left > 0 && now >= again_at {
        true => Next::Reads(to),
        false => Next::Stands(Why::LogsUnknown(asks_at)),
    })
}

/// How much of the time was good, or why it begins again.
fn time_over(schedule: &Schedule, given: &Now<'_>, at: At) -> Result<(At, i64), (At, Why)> {
    let now = given.now;
    if schedule.watch.is_empty() {
        return Ok((at, now - at.since));
    }
    // What was not read before the step began can still cross a limit. For the step itself it says
    // nothing, so the next look asks only from its beginning.
    let catches_up = at.read_to < at.since;
    let of = schedule.lasts(at.share);
    let mut until = now;
    let mut begins = (at.since, 0);
    for (watch, wanted) in schedule.watch.iter().enumerate() {
        let measured = given.numbers.get(watch).copied().flatten();
        let Some(measured) = measured.filter(|one| now - one.until <= FRESH) else {
            // The step has just begun, and many sources know their first value only a little later. No
            // step is that short.
            return match now - at.since <= FRESH {
                true => Ok((at, 0)),
                false => Err((at, Why::NumberUnknown(watch))),
            };
        };
        let value = wanted.worst(&measured);
        if !catches_up && !wanted.is_good(value) {
            let at = At {
                since: now,
                read_to: read_to(schedule, given, at),
                next: at.next && schedule.logs.is_none(),
                ..at
            };
            return Err((at, Why::NotGood(Crossed { watch, value })));
        }
        until = until.min(measured.until);
        if measured.from > begins.0 {
            begins = (measured.from, watch);
        }
    }
    if catches_up {
        let read_to = read_to(schedule, given, at).min(at.since);
        return Err((At { read_to, ..at }, Why::Watching { over: 0, of }));
    }
    let (since, watch) = begins;
    let gap = since - at.since;
    let over = (until - since).max(0);
    if gap == 0 {
        return Ok((at, over));
    }
    let at = At {
        since,
        read_to: since,
        next: at.next && schedule.logs.is_none(),
        ..at
    };
    // Many sources only know their first value a little later. The numbers are about the time before
    // that as well, so only those of the next look can let it go up.
    let over = over.min(of);
    match gap > FRESH {
        true => Err((at, Why::Gap(watch))),
        false => Err((at, Why::Watching { over, of })),
    }
}

/// Everything up to there was compared. If somebody does not know a number, the next look asks for the
/// same time again.
fn read_to(schedule: &Schedule, given: &Now<'_>, at: At) -> i64 {
    let mut to = given.now;
    for watch in 0..schedule.watch.len() {
        match given.numbers.get(watch).copied().flatten() {
            Some(measured) => to = to.min(measured.until),
            None => return at.read_to,
        }
    }
    to.max(at.read_to)
}

fn crossed(schedule: &Schedule, numbers: &[Option<Measured>]) -> Option<Crossed> {
    let all = schedule.watch.iter().zip(numbers).enumerate();
    let mut all = all.filter_map(|(watch, (wanted, measured))| {
        let value = wanted.worst(measured.as_ref()?);
        (wanted.is_crossed(value)).then_some(Crossed { watch, value })
    });
    all.next()
}

/// Off twice is off, so this needs no proof that the last try did nothing.
fn turn_off(given: &Now<'_>, crossed: Option<Crossed>) -> Next {
    match given.off {
        Off::Agreed => {}
        Off::Changed => return Next::Asks(Ask::MayTurnOff(crossed)),
        Off::Impossible => return Next::Asks(Ask::CannotTurnOff(crossed)),
    }
    let waits = given.tried.filter(|tried| tried.to <= SAME);
    let at = waits.as_ref().map_or(given.now, tries_at);
    // A pause that is longer than any of ours is from a clock that went back.
    match at > given.now && at - given.now <= LONGEST_PAUSE {
        true => Next::Stands(Why::TriesAt(at)),
        false => Next::Off(crossed),
    }
}

const LONGEST_PAUSE: i64 = HOUR;

fn tries_at(tried: &Tried) -> i64 {
    tried.at + pause(tried.tries)
}

fn pause(tries: i64) -> i64 {
    match tries {
        ..=1 => 60_000,
        2 => 5 * 60_000,
        3 => 15 * 60_000,
        _ => LONGEST_PAUSE,
    }
}

#[cfg(test)]
mod tests;
