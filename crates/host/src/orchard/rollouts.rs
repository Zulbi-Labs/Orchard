//! Moves the flags of approved designs. What is outside is read here, and the store decides with it, see
//! decision 020.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    time::Duration,
};

use futures_util::future;
use orchard_core::{
    artifact::{Input, Measured, Measurement, Value, Values},
    effective::Effective,
    rollout::{
        self as rule, Ask, CleanUp, Crossed, Ended, Hold, Live, Logs, Next, Now, Off, Says,
        Schedule, Why, long,
    },
};
use orchard_store::{
    self as store, ArtifactView, AtPlace, FlagBefore, FlagMove, LogReader, LogsHere, Looked,
    MayMove, MoveView, OfKind, ReadingView, RolloutEnd, RolloutTap, RolloutView, RolloutsOf, Tap,
};

use tokio::{
    sync::{OwnedMutexGuard, oneshot},
    time::timeout,
};

use super::{
    Orchard, Reply, SPACE,
    acting::{Asked, Last, account_of, operation, words},
    artifacts::Over,
    asks, fault,
    kinds::{AllKinds, Known},
    lock,
    log_readers::ToHand,
    nothing_here,
    owner::{Did, did, outdated, refused, tap},
    plans,
    runs::now,
    show::moment,
};
use crate::types::*;

pub(super) use orchard_core::rollout::percent;

/// How often it reads the numbers of a flag that somebody has.
const EVERY: i64 = 60_000;
/// How often it decides in one go, such as before and after a move.
const IN_ONE_GO: usize = 8;

/// How long a tap waits for the look at a flag. The page gives up after 40 seconds and then says nothing
/// of the flag, and an artifact type may take minutes.
pub(super) const LOOK_BEFORE_A_TAP: Duration = Duration::from_secs(20);

/// How much of a text from outside stands in a sentence of Orchard.
const MOST_QUOTED: usize = 200;

/// Text of somebody else in a sentence that the owner takes for one of Orchard. It cannot end its own
/// quotes or begin a new line, so whatever it says stays theirs.
pub(super) fn inside_quotes(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ").replace(['“', '”', '„', '‟', '"'], "'")
}

pub(super) fn quoted(text: &str) -> String {
    let text = inside_quotes(text);
    match text.char_indices().nth(MOST_QUOTED) {
        Some((end, _)) => format!("“{}…”", &text[..end]),
        None => format!("“{text}”"),
    }
}

/// How the artifact type of a flag does what a schedule says.
pub(super) struct Way {
    share: orchard_core::artifact::ByShare,
    with: Values,
    shows: BTreeMap<String, String>,
    set: Effective,
    pub(super) digest: String,
}

impl Way {
    pub fn for_store(&self) -> store::Way<'_> {
        store::Way {
            share: &self.share,
            with: &self.with,
            shows: &self.shows,
        }
    }
}

pub(super) fn way(known: &Known, there: &ArtifactView, schedule: &Schedule) -> Result<Way, String> {
    let title = &known.kind.title;
    if let Some(why) = known.why_not() {
        return Err(why);
    }
    let share = known.kind.share.clone();
    let share = share.ok_or_else(|| {
        format!("The artifact type {title} cannot give something to a share of the people.")
    })?;
    let find = |name: &str| {
        let action = known.action_at(there, name);
        let is_usable =
            |one: &Effective| one.rests.is_none() && one.later.is_none() && !one.may_differ;
        action.filter(is_usable).ok_or_else(|| {
            format!(
                "What is different for you at the artifact type {title} lets nobody use what a rollout needs \
                 there."
            )
        })
    };
    let (set, off) = (find(&share.set)?, find(&share.off)?);
    let (mut with, mut shows) = (Values::new(), BTreeMap::new());
    for (name, value) in &schedule.with {
        let asks = |one: &&Input| one.name == *name && one.name != share.input;
        let input = set.inputs.iter().find(asks).ok_or_else(|| {
            format!(
                "The schedule says “with: {name}”, and the artifact type {title} asks for no such thing."
            )
        })?;
        let read = input.schedule_value(value);
        let read =
            read.ok_or_else(|| format!("“{}” at this flag cannot be “{value}”.", input.title))?;
        with.insert(name.clone(), read);
        if let Some(field) = &input.starts_with {
            shows.insert(name.clone(), field.clone());
        }
    }
    for step in &schedule.steps {
        let mut given = with.clone();
        given.insert(share.input.clone(), Value::Number(step.share));
        set.sent(&given, &there.version).map_err(|why| {
            format!("A line such as “with: name = value” is missing or wrong. {why}")
        })?;
    }
    off.sent(&share.off_input, &there.version)?;
    let digest = format!("{} {}", known.shown(&set), known.shown(&off));
    Ok(Way {
        share,
        with,
        shows,
        set,
        digest,
    })
}

/// One flag of a design with everything that the owner's yes to it is about.
struct Planned {
    schedule: Schedule,
    /// `None` as long as something is missing.
    ready: Option<Ready>,
    shown: RolloutPlan,
}

pub(super) struct Ready {
    known_as: Option<String>,
    flag: String,
    name: String,
    place: Option<String>,
    numbers: Vec<String>,
    logs: Option<String>,
    digest: String,
    share: f64,
    before: Option<String>,
}

/// Whether a design means this one. It names it as the artifact type does, or by its address.
fn is_called(there: &ArtifactView, text: &str) -> bool {
    let same = |one: &str| one.trim_end_matches('/') == text.trim_end_matches('/');
    same(&there.theirs) || there.link.as_deref().is_some_and(same)
}

fn plan(
    schedule: Schedule,
    task: &str,
    is_merged: bool,
    all: &AllKinds,
    (linked, before, rights): (&[ArtifactView], &[FlagBefore], &[RolloutView]),
    now: i64,
) -> Planned {
    let mut missing = Vec::new();
    let mut find =
        |what: &str, text: &str, fits: &dyn Fn(&Known, &ArtifactView) -> Option<String>| {
            let there = linked.iter().find(|one| is_called(one, text));
            let link = there.and_then(|one| one.links.iter().find(|link| link.task == task));
            let (Some(there), Some(link)) = (there, link) else {
                missing.push(format!(
                    "Link {what} to this task. The schedule calls it {}.",
                    quoted(text)
                ));
                return None;
            };
            let why = match all.named(&there.kind) {
                None => Some("Its artifact type is not here any more.".into()),
                _ if !link.confirmed => Some("You have not confirmed its link yet.".into()),
                Some(known) => known.why_not().or_else(|| fits(known, there)),
            };
            if let Some(why) = why {
                missing.push(format!("{}: {why}", quoted(&there.title)));
                return None;
            }
            Some(there)
        };
    let mut flag_way = None;
    let flag = find("the flag", &schedule.flag, &|known, there| {
        if there.gone {
            return Some("It is not there any more.".into());
        }
        match store::place_rest(&there.place)
            .map_or_else(|| way(known, there, &schedule), |why| Err(why.into()))
        {
            Err(why) => Some(why),
            Ok(way) if there.why.is_some() || way.share.now(&there.fields).is_none() => {
                Some("Nobody knows who gets it now. Look at it again.".into())
            }
            Ok(way) => known.impossible(there, &way.set),
        }
    });
    if let Some(there) = flag {
        flag_way = all
            .named(&there.kind)
            .and_then(|known| way(known, there, &schedule).ok());
    }
    let place = schedule.runs_in.as_ref().map(|text| {
        find("the place where it has to run", text, &|known, _| {
            let no = "Its artifact type cannot tell whether a change runs there.";
            (!known.kind.contains).then(|| no.into())
        })
    });
    let numbers: Vec<_> = (schedule.watch.iter())
        .map(|watch| {
            find("the number", &watch.of, &|known, _| {
                let no = "Its artifact type cannot say how a number was over a time.";
                (!known.kind.measures).then(|| no.into())
            })
        })
        .collect();
    let log = schedule.logs.as_ref().map(|logs| {
        find("the log", &logs.of, &|known, _| {
            let no = "Its artifact type cannot hand over a log.";
            (!known.kind.logs).then(|| no.into())
        })
    });
    let title = |there: Option<&ArtifactView>, text: &str| match there {
        Some(there) if !there.title.is_empty() => there.title.clone(),
        _ => text.to_owned(),
    };
    let flag_title = title(flag, &schedule.flag);
    let place_title = place.map(|there| {
        let text = schedule.runs_in.as_deref().unwrap_or_default();
        title(there, text)
    });
    let number_titles: Vec<_> = (numbers.iter().zip(&schedule.watch))
        .map(|(there, watch)| title(*there, &watch.of))
        .collect();
    let log_title = log.map(|there| {
        let text = schedule.logs.as_ref().map_or("", |logs| &logs.of);
        title(there, text)
    });
    let log = log.flatten();
    let share = flag_way
        .as_ref()
        .zip(flag)
        .and_then(|(way, there)| way.share.now(&there.fields));
    let mut says = says(
        &schedule,
        &flag_title,
        (is_merged, place_title.as_deref()),
        &number_titles,
        log_title.as_deref(),
        share.unwrap_or(0.0),
    );
    let before = flag.and_then(|flag| before.iter().find(|one| one.flag == flag.id));
    if let (Some(flag), Some(way), Some(share), Some(before)) = (flag, &flag_way, share, before) {
        let as_agreed = way.for_store().is_as_agreed(&flag.fields);
        for one in what_stays(&schedule, before, (share, as_agreed), now) {
            says.push(' ');
            says.push_str(&one);
        }
    }
    // Also if something is missing, so that the owner finds what is missing beside the question.
    let of_flag = linked.iter().find(|one| is_called(one, &schedule.flag));
    let again = rights
        .iter()
        .find(|one| one.unwatched && of_flag.is_some_and(|flag| flag.id == one.flag));
    let ready = match (flag, flag_way, share) {
        (Some(flag), Some(way), Some(share)) if missing.is_empty() => Some(Ready {
            known_as: None,
            flag: flag.id.clone(),
            name: name_of(&flag.title),
            place: place.flatten().map(|there| there.id.clone()),
            numbers: numbers.iter().flatten().map(|one| one.id.clone()).collect(),
            logs: log.map(|there| there.id.clone()),
            digest: way.digest,
            share,
            before: before.map(|before| before.shown.clone()),
        }),
        _ => None,
    };
    Planned {
        shown: RolloutPlan {
            shown: ready.as_ref().map(|ready| ready.digest.clone()),
            before: ready.as_ref().and_then(|ready| ready.before.clone()),
            flag: flag_title,
            steps: steps(&schedule, None),
            says,
            missing,
            clean_up: clean_up(&schedule),
            not_enough: schedule.not_enough.clone(),
            logs: log.zip(log_title).map(|(there, title)| PlanLogs {
                artifact_id: there.id.clone(),
                title,
                agents: vec![],
            }),
            again: again.map(|one| one.id.clone()),
        },
        schedule,
        ready,
    }
}

fn needs_no_yes(one: &RolloutView, approved: Option<i64>) -> bool {
    Some(one.publication) == approved && matches!(one.ended, None | Some((RolloutEnd::Done, ..)))
}

/// The schedules that the owner can say yes to. Once this approval has its yes, there is one more only for a
/// flag whose right is over without an answer of the owner. What is done stays done, and nobody gets back
/// what the owner took over, just because another flag needs a yes.
fn without_a_right(
    mut schedules: Vec<Schedule>,
    rights: &[RolloutView],
    approved: Option<i64>,
) -> Vec<Schedule> {
    let given = rights
        .iter()
        .filter(|one| Some(one.publication) == approved);
    // The newest one of each flag is the last.
    let given: BTreeMap<_, _> = given
        .map(|one| {
            (
                &*one.schedule.text,
                one.ended.as_ref().map(|(how, ..)| *how),
            )
        })
        .collect();
    let has = |how| given.values().any(|one| *one == how);
    if has(None) {
        return vec![];
    }
    if has(Some(RolloutEnd::Over)) {
        let is_over = |one: &Schedule| given.get(&*one.text) == Some(&Some(RolloutEnd::Over));
        schedules.retain(is_over);
    } else if has(Some(RolloutEnd::Done)) {
        return vec![];
    }
    schedules
}

/// What others call the flag of this task. Without a name the task would end before everyone has it, so a
/// title that is none becomes one.
fn name_of(title: &str) -> String {
    let words = title.split(|c: char| !(c.is_ascii_alphanumeric() || "._/-".contains(c)));
    let name = words.filter(|word| !word.is_empty()).collect::<Vec<_>>();
    let name = name.join("-");
    let name = name.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let name = name.get(..plans::FLAG).unwrap_or(name);
    if name.is_empty() { "flag" } else { name }.into()
}

/// What the owner agrees to, in Orchard's words. An agent wrote the design, and this says what Orchard
/// understood.
fn says(
    schedule: &Schedule,
    flag: &str,
    (is_merged, place): (bool, Option<&str>),
    numbers: &[String],
    log: Option<&str>,
    share: f64,
) -> String {
    let mut says = vec![format!(
        "Orchard moves {} by itself: {}.",
        quoted(flag),
        schedule.way()
    )];
    if !schedule.with.is_empty() {
        let with = schedule.with.iter();
        let with: Vec<_> = with
            .map(|(name, value)| format!("{} is {}", quoted(name), quoted(value)))
            .collect();
        says.push(format!("For them, {}.", with.join(" and ")));
    }
    if share > 0.0 {
        says.push(format!("{} have it already.", percent(share)));
    }
    if schedule.needs != [rule::THIS_CHANGE] {
        let names = schedule.needs.join(", ");
        let runs = place.map_or_else(
            || "you say they run".into(),
            |place| format!("{} confirms they run there", quoted(place)),
        );
        says.push(format!("It needs these changes: {names}."));
        says.push(if is_merged {
            format!("They are merged already. It begins once {runs}.")
        } else {
            format!("It begins once they are merged and {runs}.")
        });
        says.push("The schedule ends only once every change is merged and running.".into());
    } else {
        let runs = place.map_or_else(
            || "you said that it runs".into(),
            |place| format!("{} says that it runs there", quoted(place)),
        );
        says.push(match is_merged {
            true => format!("The change of this task is merged already, so it begins once {runs}."),
            false => format!("It begins once this change is merged and {runs}."),
        });
    }
    if numbers.is_empty() {
        says.push("It asks you before each further step.".into());
    } else {
        let watch = numbers.iter().zip(&schedule.watch);
        let watch: Vec<_> = watch
            .map(|(title, watch)| format!("{} {}", quoted(title), watch.says()))
            .collect();
        says.push(format!(
            "It goes up only if this was good for the whole time of a step: {}.",
            watch.join("; ")
        ));
        says.push("If a limit is crossed, it turns the flag off at once and asks you.".into());
    }
    if let Some((logs, title)) = schedule.logs.as_ref().zip(log) {
        says.push(format!(
            "Before each further step, the agent that you choose reads what {} has since the step began. It \
             starts without another tap, {} times at most. It can only hold the flag back. If it finds \
             something, or if nobody could read that for {}, Orchard asks you.",
            quoted(title),
            logs.most,
            long(logs.asks_after)
        ));
    }
    if let Some(why) = &schedule.not_enough {
        says.push(format!(
            "Turning it off is not enough. The schedule says: “{}”.",
            inside_quotes(why)
        ));
    }
    says.join(" ")
}

/// What holds the flag or waits for the owner after this approval as well. The rule that moves it says so,
/// as if everything else were good.
fn what_stays(
    schedule: &Schedule,
    before: &FlagBefore,
    (share, as_agreed): (f64, bool),
    now: i64,
) -> Vec<String> {
    let at = before.begins(share, now);
    let given = Now {
        now,
        at,
        share: Some(share),
        as_agreed,
        live: &Live::Yes,
        numbers: &[],
        logs: Logs::default(),
        hold: None,
        tried: before.tried,
        off: Off::Agreed,
    };
    let (_, said) = rule::next(schedule, &given);
    let had_it = before.at.is_some_and(|at| at.share > 0.0);
    let held = match said {
        Next::Asks(Ask::MovedByHand(share)) => Some(format!(
            "Somebody else moved this flag to {}. It stays there until you say how it goes on.",
            percent(share)
        )),
        // A step whose program runs now can still open it.
        _ if at.off && (share > 0.0 || said == Next::Stands(Why::Moving)) => Some(
            "This flag has to be off, and Orchard turns it off. After that it stays off until you let it \
             begin again."
                .into(),
        ),
        _ if at.off => Some("This flag is off and stays off until you let it begin again.".into()),
        Next::Asks(Ask::ChangedByHand) => Some(
            "People do not get what this schedule says. The flag stays as it is until you change that \
             there."
                .into(),
        ),
        Next::Asks(Ask::Unsure) => Some(
            "Nobody knows whether the last move of this flag happened. It stays as it is until you \
             looked."
                .into(),
        ),
        Next::Asks(Ask::CannotMove) => Some(
            "This flag could not be moved. It stays as it is until you let Orchard try again.".into(),
        ),
        Next::Stands(Why::Moving) => before.tried.map(|tried| {
            format!(
                "A step to {} from before can still happen.",
                percent(tried.to)
            )
        }),
        Next::Stands(Why::Watching { .. } | Why::TriesAt(_)) if had_it => {
            Some("The time of its step begins again.".into())
        }
        _ => None,
    };
    let paused = "This flag stays paused. You let it go on yourself.";
    let paused = before.paused.then(|| paused.into());
    let found =
        "What an agent found in the logs still waits for your answer before this flag goes up.";
    let found = (before.unanswered(share).is_some() && !at.off).then(|| found.into());
    held.into_iter().chain(found).chain(paused).collect()
}

/// `at` is the share of now, and `None` before anybody approved it.
fn steps(schedule: &Schedule, at: Option<f64>) -> Vec<RolloutStep> {
    let now = at.and_then(|at| schedule.steps.iter().rposition(|step| step.share <= at));
    let one = |(place, step): (usize, &rule::Step)| RolloutStep {
        share: percent(step.share),
        lasts: long(step.lasts),
        is: at.map(|_| match now {
            Some(now) if place < now => StepIs::Over,
            Some(now) if place == now => StepIs::Now,
            _ => StepIs::Next,
        }),
    };
    schedule.steps.iter().enumerate().map(one).collect()
}

fn clean_up(schedule: &Schedule) -> String {
    match &schedule.clean_up {
        CleanUp::After(1) => "1 day after everyone has it".into(),
        CleanUp::After(days) => format!("{days} days after everyone has it"),
        CleanUp::Stays(why) => format!("The flag stays. The schedule says: {}", quoted(why)),
    }
}

fn missing(one: &RolloutView, id: &str) -> bool {
    one.may_be_open
        && one
            .last_report
            .get(id)
            .is_some_and(|&at| rule::overdue(at, one.at.asked_at))
}

fn overdue(one: &RolloutView) -> bool {
    one.numbers.iter().any(|id| missing(one, id))
}

fn now_says(one: &RolloutView, titles: &[String], said: &Next) -> String {
    if !overdue(one)
        || matches!(
            said,
            Next::Stands(Why::Hold(Hold::KindChanged | Hold::LinkEnded))
        )
    {
        return progress(one, titles, said);
    }
    let mut words = match said {
        Next::Stands(Why::Hold(Hold::Owner)) => "It is paused.".into(),
        Next::Stands(Why::Hold(Hold::Project)) => "Its project is paused.".into(),
        Next::Stands(Why::Watching { .. } | Why::NumberUnknown(_)) => "It stands still.".into(),
        _ => progress(one, titles, said),
    };
    for (id, title) in one.numbers.iter().zip(titles) {
        if missing(one, id) {
            words.push_str(&format!(" {} is unavailable.", quoted(title)));
        }
    }
    words.push_str(" Check the source or turn the flag off.");
    words
}

/// Why it is where it is.
fn progress(one: &RolloutView, titles: &[String], said: &Next) -> String {
    let title = |watch: usize| match titles.get(watch) {
        Some(title) => quoted(title),
        None => "A number".into(),
    };
    let was = |crossed: Option<Crossed>| {
        crossed.map_or_else(String::new, |Crossed { watch, value }| {
            format!("{} was {value}. ", title(watch))
        })
    };
    match said {
        Next::Done => "All of its steps are over.".into(),
        Next::Up(to) => format!("Orchard moves it to {}.", percent(*to)),
        Next::Reads(to) => format!(
            "An agent reads the logs before it goes to {}.",
            percent(*to)
        ),
        Next::Off(None) => "Orchard turns it off.".into(),
        Next::Off(Some(Crossed { watch, value })) => {
            format!("{} was {value}, so Orchard turns it off.", title(*watch))
        }
        Next::Stands(why) => match why {
            Why::Moving => "Orchard moves it, and waits until the flag shows that.".into(),
            Why::TriesAt(_) => format!(
                "The last try did not work.{} Orchard tries again.",
                last_said(one)
            ),
            Why::FlagUnknown => "Nobody can say who gets the flag now, so it stands still.".into(),
            Why::Hold(Hold::Owner) => "It is paused. A crossed limit still turns it off.".into(),
            Why::Hold(Hold::Project) => {
                "Its project is paused. A crossed limit still turns it off.".into()
            }
            Why::Hold(Hold::NewerDesign) => {
                "There is a newer version that you have not approved yet.".into()
            }
            Why::Hold(Hold::TaskIsOver) => "Its task is over.".into(),
            Why::Hold(Hold::KindChanged) => {
                "The artifact type changed or is no longer available. Agree to it, approve another \
                 version, or move the flag yourself."
                    .into()
            }
            Why::Hold(Hold::LinkEnded) => {
                "The flag, its place, its log or a number is not linked to this task any more."
                    .into()
            }
            // A real question is Next::Asks. The place can have been confirmed
            // or returned since the look that held the schedule.
            Why::Hold(Hold::NeedsPerson) => "Orchard will check the flag again.".into(),
            Why::NotMerged => "It waits until this change is merged.".into(),
            Why::NotLive(why) | Why::CannotTellLive(why)
                if one.schedule.needs != [rule::THIS_CHANGE] =>
            {
                format!("It waits because {why}")
            }
            Why::NotLive(says) => format!(
                "The change does not run there yet. There it says: {}",
                quoted(says)
            ),
            Why::CannotTellLive(says) => {
                format!(
                    "Nobody can tell whether the change runs there. There it says: {}",
                    quoted(says)
                )
            }
            Why::Watching { over, of } => {
                let then = match one.schedule.after(one.at.share) {
                    None => "Then all of its steps are over.".into(),
                    Some(step) => {
                        let step = percent(step.share);
                        match (
                            one.schedule.watch.is_empty() || one.needs.is_some(),
                            one.schedule.logs.is_some(),
                        ) {
                            _ if one.found.is_some() => {
                                format!(
                                    "Then it asks you about {step}, because of what an agent found in \
                                     the logs."
                                )
                            }
                            (true, false) => format!("Then it asks you about {step}."),
                            (true, true) => {
                                format!(
                                    "Then an agent reads the logs, and it asks you about {step}."
                                )
                            }
                            (false, false) => format!("Then it goes to {step}."),
                            (false, true) => {
                                format!("Then an agent reads the logs before it goes to {step}.")
                            }
                        }
                    }
                };
                let good = match one.schedule.watch.is_empty() {
                    true => "It has been there for",
                    false => "All was good for",
                };
                format!("{good} {} of {}. {then}", long(*over), long(*of))
            }
            Why::NotGood(Crossed { watch, value }) => format!(
                "{} was {value}, which is not good. The time of this step begins again.",
                title(*watch)
            ),
            Why::NumberUnknown(watch) => format!(
                "Nobody knows {} right now, so it stands still.",
                title(*watch)
            ),
            Why::Gap(watch) => format!(
                "{} is unknown for a part of the time, so the time of this step begins after that.",
                title(*watch)
            ),
            Why::TooLittle { watch, has } => format!(
                "The time is over, but only {has} were measured for {}. It waits for more.",
                title(*watch)
            ),
            Why::LogsAreFetched => {
                "Orchard gets the logs of this step for the agent that reads them.".into()
            }
            Why::LogsAreRead => "An agent reads the logs of this step.".into(),
            Why::LogsUnknown(_) => format!(
                "Nobody knows yet what the logs say.{} If that stays so, Orchard asks you.",
                last_of_logs(one, "The last try")
            ),
            Why::ClockWentBack => {
                "The clock of this computer went back, so the time of this step begins again."
                    .into()
            }
        },
        Next::Asks(ask) => match ask {
            Ask::IsLive(changes) if one.schedule.needs != [rule::THIS_CHANGE] => {
                let names = store::RolloutView::asked_changes(changes);
                format!(
                    "Say when these changes run where people use them: {}.",
                    names.join(", ")
                )
            }
            Ask::IsLive(changes) if changes.contains(' ') => {
                "The changes are merged. Say when all of them run where people use them.".into()
            }
            Ask::IsLive(change) => {
                let is_commit = change.len() == 40 && change.chars().all(|c| c.is_ascii_hexdigit());
                let commit = match is_commit {
                    true => format!(" as {}", &change[..7]),
                    false => String::new(),
                };
                format!("The change is merged{commit}. Say when it runs where people use it.")
            }
            Ask::NextStep(to) if goes_without(one) => {
                let why = one.needs.as_ref().map(|needs| needs.says() + " ");
                format!(
                    "{}Shall it go to {}?",
                    why.unwrap_or_default(),
                    percent(*to)
                )
            }
            Ask::NextStep(to) => format!(
                "The time of this step is over, and no number says how it went. Shall it go to {}?",
                percent(*to)
            ),
            Ask::LogsFound(to) => format!(
                "It did not go up, because of the logs.{} Shall it go to {} all the same?",
                one.found.as_ref().map_or_else(String::new, |words| {
                    format!(" The agent that read them said: {}", quoted(words))
                }),
                percent(*to)
            ),
            Ask::LogsUnknown(to) => {
                let why = one
                    .needs
                    .as_ref()
                    .filter(|one| one.action == orchard_core::needs_person::Action::Start);
                let why = match why {
                    Some(kept) => format!("{} Nobody read the logs.", kept.says()),
                    None => format!(
                        "Nobody could say what the logs say.{}",
                        last_of_logs(one, "The last try")
                    ),
                };
                format!("{why} Shall it go to {} all the same?", percent(*to))
            }
            Ask::Again(to) => {
                // Only what turned it off this time.
                let crossed = turned_off(one).find_map(|one| one.crossed);
                format!(
                    "{}It is off for everyone. Shall it begin again with {}?",
                    was(crossed),
                    percent(*to)
                )
            }
            Ask::MovedByHand(share) => format!(
                "Somebody else moved it to {}. Shall Orchard go on from there?",
                percent(*share)
            ),
            Ask::ChangedByHand => {
                "Somebody changed the flag, and people do not get what the schedule says any more. \
                 Bring it back there, or move it yourself from now on."
                    .into()
            }
            Ask::Unsure => format!(
                "Nobody knows whether the last move happened.{} Look at the flag first.",
                last_said(one)
            ),
            Ask::CannotMove => format!("It could not be moved.{}", last_said(one)),
            Ask::MayTurnOff(crossed) => format!(
                "{}It has to be off, and its artifact type does something else for that than you agreed to. \
                 Shall it do that now?",
                was(*crossed)
            ),
            Ask::CannotTurnOff(crossed) => format!(
                "{}It has to be off, and Orchard cannot do that, because its artifact type cannot be used any \
                 more. Turn it off there yourself, or agree to the artifact type again.",
                was(*crossed)
            ),
        },
    }
}

/// Whether the design lets it take the next step without a tap, so only the owner's setting asks.
fn goes_without(one: &RolloutView) -> bool {
    !one.schedule.watch.is_empty() || one.at.share <= 0.0
}

/// The last tries to turn it off, the newest one first.
fn turned_off(one: &RolloutView) -> impl Iterator<Item = &MoveView> {
    one.moves.iter().take_while(|one| one.becomes <= 0.0)
}

fn last_said(one: &RolloutView) -> String {
    let says = one.moves.first().and_then(|one| one.says.as_deref());
    says.map_or_else(String::new, |says| {
        format!(" Its program said: {}", quoted(says))
    })
}

fn last_of_logs(one: &RolloutView, who: &str) -> String {
    let readings = one.logs.iter().flat_map(|logs| &logs.readings);
    let mut said = readings.filter(|one| one.says != Says::Reads && !one.words.is_empty());
    said.next().map_or_else(String::new, |one| {
        format!(" {who} said: {}", quoted(&one.words))
    })
}

fn yes_to(said: &Next) -> Option<String> {
    let Next::Asks(ask) = said else { return None };
    Some(match ask {
        Ask::IsLive(_) => "It runs".into(),
        Ask::NextStep(to) => format!("Go to {}", percent(*to)),
        Ask::LogsFound(to) | Ask::LogsUnknown(to) => format!("Go to {} all the same", percent(*to)),
        Ask::Again(to) => format!("Begin again with {}", percent(*to)),
        Ask::MovedByHand(share) => format!("Go on from {}", percent(*share)),
        Ask::Unsure => "I looked, go on".into(),
        Ask::CannotMove => "Try again".into(),
        Ask::MayTurnOff(_) => "Turn off for everyone".into(),
        Ask::ChangedByHand | Ask::CannotTurnOff(_) => return None,
    })
}

fn state(one: &RolloutView) -> RolloutState {
    if let Some((end, ..)) = &one.ended {
        return match end {
            RolloutEnd::Done => RolloutState::Done,
            RolloutEnd::Replaced => RolloutState::Replaced,
            RolloutEnd::Left => RolloutState::Left,
            RolloutEnd::Over => RolloutState::Over,
        };
    }
    let said = one.stands.as_ref().map(|(said, _)| said);
    match said {
        _ if one.at.off && one.at.share > 0.0 => RolloutState::Off,
        Some(Next::Asks(_)) => RolloutState::Asks,
        _ if one.at.share <= 0.0 => RolloutState::Waits,
        Some(
            Next::Stands(
                Why::Watching { .. } | Why::Moving | Why::LogsAreFetched | Why::LogsAreRead,
            )
            | Next::Up(_),
        ) => RolloutState::Opens,
        _ => RolloutState::Stands,
    }
}

fn can(one: &RolloutView) -> Vec<RolloutDoes> {
    if one.unwatched {
        return vec![RolloutDoes::Leave];
    }
    if one.ended.is_some() {
        return vec![];
    }
    let said = one.stands.as_ref().map(|(said, _)| said);
    let asks = matches!(said, Some(Next::Asks(_)));
    let all = [
        (RolloutDoes::Yes, said.and_then(yes_to).is_some()),
        (RolloutDoes::GoOn, one.paused),
        (RolloutDoes::Pause, !one.paused && !one.at.off && !asks),
        (
            RolloutDoes::Off,
            one.may_be_open
                || one.place_rest.is_some() && one.seen.is_some_and(|share| share > 0.0),
        ),
        (RolloutDoes::Leave, true),
    ];
    let all = all.into_iter().filter(|(_, can)| *can);
    all.map(|(does, _)| does).collect()
}

fn move_says(one: &MoveView, titles: &[String]) -> RolloutMove {
    let becomes = match one.becomes > 0.0 {
        true => percent(one.becomes),
        false => "off".into(),
    };
    let crossed = one.crossed.map(|Crossed { watch, value }| {
        let title = titles.get(watch).map(|title| quoted(title));
        format!("{} was {value}", title.unwrap_or_else(|| "A number".into()))
    });
    let ended = match one.ended {
        _ if one.seen_at.is_some() => None,
        Ended::Running | Ended::Did => None,
        Ended::Refused => Some("It did not happen."),
        Ended::Unsure => Some("Nobody knows whether it happened."),
    };
    let ended = ended.map(|ended| match &one.says {
        Some(says) => format!("{ended} Its program said: {}", quoted(says)),
        None => ended.into(),
    });
    RolloutMove {
        action_id: one.action.clone(),
        says: format!("{} → {becomes}", percent(one.was)),
        at: moment(one.at),
        seen: one.seen_at.is_some(),
        why: match (crossed, ended) {
            (Some(crossed), Some(ended)) => Some(format!("{crossed}. {ended}")),
            (crossed, ended) => crossed.or(ended),
        },
    }
}

fn number(
    watch: &rule::Watch,
    id: &str,
    title: &str,
    last: Option<Measured>,
    is_open: bool,
) -> RolloutNumber {
    RolloutNumber {
        artifact_id: id.into(),
        title: title.into(),
        limits: watch.says(),
        is: match last {
            None => is_open.then_some(NumberIs::Unknown),
            Some(last) if watch.crosses(&last) => Some(NumberIs::Crossed),
            Some(last) if watch.goes(&last) => Some(NumberIs::Good),
            Some(_) => Some(NumberIs::Between),
        },
        value: last.map(|last| {
            let value = watch.worst(&last);
            format!("{value} at worst, {} measured", last.samples)
        }),
    }
}

pub(super) fn shown(one: &RolloutView, titles: &BTreeMap<String, String>) -> Rollout {
    let title = |id: &String| titles.get(id).unwrap_or(id).clone();
    let numbers: Vec<_> = one.numbers.iter().map(title).collect();
    let said = one.stands.as_ref().filter(|_| one.ended.is_none());
    let state = state(one);
    let now = match (&said, state) {
        _ if let Some(why) = one.place_rest
            && one.ended.is_none() =>
        {
            match said {
                Some((question @ Next::Asks(_), _)) => {
                    format!("{} {why}", now_says(one, &numbers, question))
                }
                _ => why.into(),
            }
        }
        (Some((said, _)), _) => now_says(one, &numbers, said),
        _ if one.unwatched => nobody_watches(one),
        (None, RolloutState::Done) => "All of its steps are over.".into(),
        (None, RolloutState::Left) => "You move this flag yourself now.".into(),
        (None, RolloutState::Replaced) => "You approved another version.".into(),
        (None, RolloutState::Over) => "Orchard does not move it any more.".into(),
        (None, _) => "Orchard has not looked at it yet.".into(),
    };
    let now = match one.logs.as_ref().and_then(|log| log.place_rest) {
        Some(why) if one.ended.is_none() => {
            let log = format!("The log moved. {why}");
            if one.place_rest.is_none()
                && matches!(
                    said,
                    Some((
                        Next::Stands(Why::LogsAreFetched | Why::Hold(Hold::NeedsPerson)),
                        _
                    ))
                )
            {
                log
            } else {
                format!("{now} {log}")
            }
        }
        _ => now,
    };
    let measured = one.measured.iter().copied().chain(std::iter::repeat(None));
    let watched = one.schedule.watch.iter().zip(&one.numbers).zip(&numbers);
    let watched = watched.zip(measured);
    // Nobody measures what nobody has.
    let is_open = one.may_be_open;
    let mut steps = steps(&one.schedule, Some(one.at.share));
    if state == RolloutState::Done {
        steps
            .iter_mut()
            .for_each(|step| step.is = Some(StepIs::Over));
    }
    let was = one.moves.first().filter(|last| {
        last.becomes <= 0.0 && last.seen_at.is_some() && one.seen.is_some_and(|seen| seen <= 0.0)
    });
    Rollout {
        id: one.id.clone(),
        artifact_id: one.flag.clone(),
        flag: one.flag_title.clone(),
        state,
        share: one.seen.map(percent),
        was: was.map(|last| percent(last.was)),
        steps,
        now,
        place_warning: one.unread_place.as_ref().map(|(why, _)| why.clone()),
        place_read_at: one.unread_place.as_ref().and_then(|(_, at)| at.map(moment)),
        numbers: watched
            .map(|(((watch, id), title), last)| {
                let last = last.filter(|value| watch.crosses(value) || !missing(one, id));
                number(watch, id, title, last, is_open)
            })
            .collect(),
        moves: one
            .moves
            .iter()
            .map(|one| move_says(one, &numbers))
            .collect(),
        clean_up: clean_up(&one.schedule),
        says: one.says.clone(),
        by: one.by.clone(),
        at: moment(one.set_at),
        paused: one.paused,
        shown: one.shown.clone(),
        can: can(one),
        since: said.map(|(_, since)| moment(*since)),
        next_at: said.and_then(|(said, _)| match said {
            Next::Stands(Why::TriesAt(at) | Why::LogsUnknown(at)) => Some(moment(*at)),
            _ => None,
        }),
        asks: said.and_then(|said| {
            Some(RolloutAsks {
                id: store::asks(said)?,
                yes: yes_to(&said.0),
            })
        }),
        not_enough: one.schedule.not_enough.clone(),
        end: None,
        kept: (one.needs.as_ref())
            .filter(|_| one.ended.is_none())
            .map(super::needs_person::kept),
        logs: one.logs.as_ref().map(|logs| RolloutLogs {
            artifact_id: logs.artifact.clone(),
            title: title(&logs.artifact),
            account_id: logs.agent.account.clone(),
            used: logs.used,
            most: one.schedule.logs.as_ref().map_or(0, |logs| logs.most),
            // Whoever shows it says so.
            gets_them: false,
            sign_in_notice: logs.sign_in_notice.map(str::to_owned),
            readings: logs.readings.iter().map(reading).collect(),
            asks: asks::shown(&logs.agent.asks),
        }),
    }
}

fn reading(one: &ReadingView) -> LogReading {
    LogReading {
        share: percent(one.share),
        says: match one.says {
            Says::Reads => LogsWere::Reads,
            Says::Clear => LogsWere::Clear,
            Says::Found => LogsWere::Found,
            Says::CannotTell => LogsWere::CannotTell,
        },
        at: moment(one.at),
        words: Some(one.words.clone()).filter(|words| !words.is_empty()),
    }
}

/// For a flag that somebody can have although an older Orchard ended its right.
fn nobody_watches(one: &RolloutView) -> String {
    let who = one.seen.map_or_else(
        || {
            "Nobody can say who has it now, so somebody can. If its artifact type needs your approval, give it \
             first, and Orchard looks again."
                .into()
        },
        |share| format!("{} have it.", percent(share)),
    );
    format!(
        "Orchard does not watch the flag {} any more, because an older Orchard ran in between. {who} \
         Until you say how it goes on, nobody looks at its numbers or turns it off.",
        quoted(&one.flag_title)
    )
}

/// The same for one of a task that was dropped, about which nothing else is told.
pub(super) fn asks_although_dropped(one: &RolloutView) -> Option<String> {
    one.unwatched.then(|| {
        format!(
            "{} Its task was dropped. Take that up again if Orchard shall move the flag, or move it yourself.",
            nobody_watches(one)
        )
    })
}

/// What the owner reads in the Inbox, if this needs them.
pub(super) fn asks_owner(one: &RolloutView, titles: &BTreeMap<String, String>) -> Option<String> {
    if one.ended.is_some() {
        return one.unwatched.then(|| nobody_watches(one));
    }
    let (said, since) = one.stands.as_ref()?;
    let numbers = one.numbers.iter();
    let numbers: Vec<_> = numbers
        .map(|id| titles.get(id).unwrap_or(id).clone())
        .collect();
    // As long as somebody has it, nobody may believe that it is watched.
    let is_stuck = match said {
        Next::Stands(Why::Hold(Hold::KindChanged | Hold::LinkEnded)) => true,
        Next::Stands(Why::FlagUnknown) => rule::overdue(*since, one.at.asked_at),
        // A rollout saved before the first per-number clock only knows when it stopped.
        Next::Stands(Why::NumberUnknown(_)) if one.last_report.is_empty() => {
            rule::overdue(*since, one.at.asked_at)
        }
        Next::Stands(Why::TriesAt(_)) => one.at.off,
        Next::Off(_) => turned_off(one).count() > 1,
        _ => false,
    };
    (matches!(said, Next::Asks(_)) || overdue(one) || is_stuck && one.may_be_open)
        .then(|| now_says(one, &numbers, said))
}

/// The same for one of an archived project. Nothing else there is told, so no list has the names.
pub(super) fn asks_although_put_away(
    one: &RolloutView,
    titles: &BTreeMap<String, String>,
    (task, project): (&str, &str),
    is_dropped: bool,
) -> Option<String> {
    let detail = match is_dropped {
        true => asks_although_dropped(one),
        false => asks_owner(one, titles).filter(|_| one.may_be_open),
    }?;
    let (task, project) = (quoted(task), quoted(project));
    Some(format!(
        "Its task {task} is in the archived project {project}. Bring that back first. {detail}"
    ))
}

fn schedule_source(one: &RolloutView) -> Option<&'static str> {
    if one.unwatched || one.paused || one.ended.is_some() || one.needs.is_some() {
        return None;
    }
    match &one.stands {
        Some((Next::Asks(_) | Next::Off(_) | Next::Done | Next::Stands(Why::Hold(_)), _)) => None,
        None
        | Some((Next::Stands(Why::NotMerged | Why::NotLive(_) | Why::CannotTellLive(_)), _)) => {
            one.schedule.runs_in.as_ref()?;
            if one.schedule.needs != [rule::THIS_CHANGE] {
                Some("Flag schedule · Waiting for changes")
            } else {
                Some("Flag schedule")
            }
        }
        _ => Some("Flag schedule"),
    }
}

impl Orchard {
    /// The time that counts for a rollout. A demo and a test can turn it forward by the milliseconds in
    /// this file, because nobody waits for days there. Without stand-ins there is no such file.
    pub(super) fn clock(&self) -> i64 {
        let turned = self.options.stand_in.as_ref();
        let turned = turned.and_then(|place| fs::read_to_string(place.join("clock")).ok());
        now()
            + turned
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(0)
    }

    pub(super) async fn titles_of_artifacts(&self) -> Reply<BTreeMap<String, String>> {
        let all = self.store.artifacts(SPACE).await?.into_iter();
        Ok(all.map(|one| (one.id, one.title)).collect())
    }

    /// Looks at each flag that is due, side by side, so that a slow source of one holds up no other.
    pub(super) async fn move_flags(&self) -> Reply<()> {
        let all = self.store.rollouts(SPACE).await?;
        let behind = self.store.rollouts_left_behind(SPACE).await?;
        if all.is_empty() && behind.is_empty() {
            return Ok(());
        }
        let (kinds, now) = (self.all_kinds().await?, self.clock());
        for one in behind {
            let every = match one.unwatched {
                true => EVERY,
                false => self.every_of(&kinds, &one.flag).await?.max(EVERY),
            };
            let ended = one.ended.as_ref().map_or(0, |(.., at)| *at);
            // The first time at once, because the look before that was made before the older Orchard ran.
            let is_due = one.at.asked_at <= ended || one.at.asked_at + every <= now;
            if (is_due || one.at.asked_at > now) && lock(&self.moving).insert(one.id.clone()) {
                self.spawn(|orchard| async move {
                    orchard.look_at_left_behind(&one).await;
                    lock(&orchard.moving).remove(&one.id);
                });
            }
        }
        for one in all {
            let every = match one.may_be_open || one.at.off {
                true => EVERY,
                false => self.every_of(&kinds, &one.flag).await?.max(EVERY),
            };
            // One in the future is from before the clock was set back.
            let is_due = one.at.asked_at + every <= now || one.at.asked_at > now;
            let is_new = one.stands.is_none();
            if (is_due || is_new) && lock(&self.moving).insert(one.id.clone()) {
                self.spawn(|orchard| async move {
                    orchard.move_and_say(&one.id).await;
                    lock(&orchard.moving).remove(&one.id);
                });
            }
        }
        Ok(())
    }

    /// Only looks. Without a right Orchard moves nothing. Nobody waits for it, so a slow source has the time
    /// that its program has.
    async fn look_at_left_behind(&self, one: &RolloutView) {
        let looked = async {
            let turn = self.artifacts.turn(&one.flag).await;
            let all = self.all_kinds().await?;
            let asked_at = self.clock();
            let look = self.look_at_flag(&turn, &all, &one.flag).await;
            fault::point("read a flag left behind");
            self.keep_who_has(&all, one, look, asked_at).await
        };
        match looked.await {
            Ok(true) => self.changed(),
            Ok(false) => {}
            Err(refusal) => eprintln!("Nobody could say who has a flag: {}", refusal.message),
        }
    }

    async fn every_of(&self, all: &AllKinds, artifact: &str) -> Reply<i64> {
        let there = self.store.artifact(SPACE, artifact).await?;
        let known = there.and_then(|there| all.named(&there.artifact.kind).cloned());
        let every = known.map(|known| known.kind.every.as_millis());
        Ok(every
            .and_then(|every| i64::try_from(every).ok())
            .unwrap_or(0))
    }

    /// Something about the flags of this task is different now, such as after a tap.
    pub(super) async fn flags_soon(&self, task: &str) -> Reply<()> {
        for one in self.store.rollouts_of(SPACE, task).await? {
            self.spawn(|orchard| async move { orchard.move_and_say(&one.id).await });
        }
        Ok(())
    }

    /// Looks who has these flags now, before a tap that would end their rights. The last look can be a day
    /// old, and once the right ended nobody looks any more.
    pub(super) async fn look_who_has(&self, tap: Tap<'_>, of: RolloutsOf<'_>) -> Reply<()> {
        if self.store.was_made(tap).await? {
            return Ok(());
        }
        let all = self.store.rollouts_there(SPACE, of).await?;
        if all.is_empty() {
            return Ok(());
        }
        let kinds = self.all_kinds().await?;
        let looks = all.iter().map(|one| self.see_who_has(&kinds, one));
        let changed = future::try_join_all(looks).await?;
        for (one, _) in all.iter().zip(changed).filter(|(_, changed)| *changed) {
            self.flags_soon(&one.task).await?;
        }
        Ok(())
    }

    /// Whether somebody else has it than Orchard knew. It moves nothing: whoever puts a task away does not
    /// want its next step. If its source takes too long, nobody knows who has it.
    async fn see_who_has(&self, all: &AllKinds, one: &RolloutView) -> Reply<bool> {
        let (says, said) = oneshot::channel();
        let flag = one.flag.clone();
        // It goes on without the tap, so that what it finds later is kept.
        self.spawn(|orchard| async move {
            let turn = orchard.artifacts.turn(&flag).await;
            if says.is_closed() {
                return;
            }
            if let Ok(all) = orchard.all_kinds().await {
                let asked_at = orchard.clock();
                let look = orchard.look_at_flag(&turn, &all, &flag).await;
                let _ = says.send((turn, look, asked_at));
            }
        });
        let limit = fault::limit("look before a tap", LOOK_BEFORE_A_TAP);
        let looked = timeout(limit, said).await.ok().and_then(Result::ok);
        let (_turn, look, asked_at) = match looked {
            Some((turn, look, at)) => (Some(turn), look, at),
            None => (None, None, self.clock()),
        };
        self.keep_who_has(all, one, look, asked_at).await
    }

    async fn keep_who_has(
        &self,
        all: &AllKinds,
        one: &RolloutView,
        look: Option<i64>,
        asked_at: i64,
    ) -> Reply<bool> {
        let there = self.store.artifact(SPACE, &one.flag).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let known = all.named(&there.kind);
        let way = known.and_then(|known| way(known, &there, &one.schedule).ok());
        let way = way.as_ref().map(Way::for_store);
        // The flag can open while the answer is on its way. An old “off” must neither delay
        // the next look nor discard measurements since it opened.
        Ok(self
            .store
            .saw_flag(SPACE, &one.id, (look, way), asked_at)
            .await?)
    }

    /// Which look it was. `None` if nobody could look.
    pub(super) async fn look_at_flag(
        &self,
        turn: &OwnedMutexGuard<()>,
        all: &AllKinds,
        flag: &str,
    ) -> Option<i64> {
        match self.look_with(turn, all, flag).await {
            Ok(look) => Some(look),
            Err(refusal) => {
                eprintln!("Nobody could look at a flag: {}", refusal.message);
                None
            }
        }
    }

    pub(super) async fn move_and_say(&self, id: &str) {
        self.move_with(id, None, store::FlagPass::Schedule).await;
    }

    async fn move_with(
        &self,
        id: &str,
        to_hand: Option<ToHand>,
        pass: store::FlagPass,
    ) -> Option<String> {
        let moved = self.move_flag(id, to_hand, pass).await;
        if let Err(ref refusal) = moved {
            eprintln!("A flag could not be moved: {}", refusal.message);
        }
        if let Err(error) = self.store.report_flags(SPACE, id).await {
            eprintln!("How far a flag is on was not kept: {error}");
        }
        self.changed();
        self.maybe_free.notify_one();
        moved.ok().flatten()
    }

    /// In a task of its own, because the source of a log can take minutes, and meanwhile a limit can be
    /// crossed or the owner can turn the flag off.
    fn fetch_soon(&self, all: AllKinds, one: RolloutView, from: i64) {
        if lock(&self.fetching).insert(one.id.clone()) {
            self.spawn(|orchard| async move {
                let Some(to_hand) = orchard.fetch_logs(&all, &one, from).await else {
                    // The next pass asks again for the same interval. No logs have been handed over.
                    lock(&orchard.fetching).remove(&one.id);
                    return;
                };
                fault::point("logs fetched");
                orchard
                    .move_with(&one.id, Some(to_hand), store::FlagPass::Schedule)
                    .await;
            });
        }
    }

    async fn move_flag(
        &self,
        id: &str,
        mut to_hand: Option<ToHand>,
        mut pass: store::FlagPass,
    ) -> Reply<Option<String>> {
        let mut sent = None;
        // Nobody else waits for this one, so whoever has it can wait for the turn of an artifact.
        let _own = self.artifacts.turn(&format!("rollout {id}")).await;
        let (mut place, mut may_be_open) = (AtPlace::NotYet, false);
        if to_hand.is_some() {
            lock(&self.fetching).remove(id);
        }
        for _ in 0..IN_ONE_GO {
            if self.is_closing() {
                return Ok(sent);
            }
            let one = self.store.rollout(SPACE, id).await?;
            let Some(one) = one.filter(|one| one.ended.is_none()) else {
                return Ok(sent);
            };
            let (all, now) = (self.all_kinds().await?, self.clock());
            // As long as nobody has it, a number says nothing about it.
            let mut measured = None;
            if may_be_open || one.may_be_open {
                let from = one.at.read_to.min(now);
                let mut found = Vec::with_capacity(one.numbers.len());
                for number in &one.numbers {
                    found.push(self.measure(&all, number, from, now).await);
                }
                measured = Some(found);
            }
            fault::point("read for a flag");
            let turn = self.artifacts.turn(&one.flag).await;
            let look = self.look_at_flag(&turn, &all, &one.flag).await;
            // The owner can take the yes to its artifact type back until its program starts, and then the look fails
            // for that and not because of the flag.
            let all = self.all_kinds().await?;
            let there = self.store.artifact(SPACE, &one.flag).await?;
            let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
            let known = all.named(&there.kind);
            let way = known.and_then(|known| way(known, &there, &one.schedule).ok());
            let of_kind = known.map_or_else(OfKind::default, |known| known.of_kind(&there));
            let action_of = |name: &str| known.and_then(|known| known.action_at(&there, name));
            let said = |name: &str, given: &Values, version: &str| {
                let action = action_of(name).ok_or("Its artifact type cannot do this any more.")?;
                let input = action.sent(given, version)?;
                let words = words(&action, &input, there.acts_as.clone());
                Ok((input, words))
            };
            // An agent that it writes down is looked after within one turn.
            let own = match &to_hand {
                Some(_) => Some(self.owner_turn.lock().await),
                None => None,
            };
            if let Some(to) = &mut to_hand
                && !self.still_may_read(to).await?
            {
                to_hand = None;
                continue;
            }
            let operation = operation();
            let looked = Looked {
                rollout: id,
                turn: one.turn,
                flag: look,
                place,
                measured: measured.as_deref(),
                logs: match &to_hand {
                    Some(to_hand) => LogsHere::Here(to_hand.for_store()),
                    None if lock(&self.fetching).contains(id) => LogsHere::Coming,
                    None => LogsHere::NotYet,
                },
                way: way.as_ref().map(Way::for_store),
                kind: &of_kind,
                digest: way.as_ref().map_or("", |way| &way.digest),
                operation: &operation,
                words: &said,
            };
            let moved = self.store.move_on(SPACE, looked, pass, now).await?;
            // Whoever has this turn never waits for that of an artifact.
            let _own = own.filter(|_| matches!(moved, FlagMove::Reads(_)));
            let (id, action, version, input) = match moved {
                FlagMove::Stands => return Ok(sent),
                FlagMove::Stale | FlagMove::LookAgain => continue,
                FlagMove::LookAtNumbers => {
                    may_be_open = true;
                    continue;
                }
                FlagMove::LookAtPlace => {
                    drop(turn);
                    let Some(at) = &one.place else {
                        return Ok(sent);
                    };
                    let turn = self.artifacts.turn(at).await;
                    place = match self.look_with(&turn, &all, at).await {
                        Ok(look) => AtPlace::Looked(look),
                        Err(refusal) => {
                            eprintln!("Nobody could look at a place: {}", refusal.message);
                            AtPlace::Failed
                        }
                    };
                    continue;
                }
                FlagMove::LookAtLogs(from) => {
                    drop(turn);
                    to_hand = None;
                    self.fetch_soon(all, one, from);
                    continue;
                }
                FlagMove::Reads(handed) => {
                    if let Some(to_hand) = to_hand {
                        self.begin_to_read(&one, handed.worker, to_hand);
                    }
                    return Ok(sent);
                }
                FlagMove::Now {
                    id,
                    action,
                    version,
                    input,
                } => (id, action, version, input),
            };
            fault::point("a flag moves");
            let (Some(known), Some(action)) = (known, action_of(&action)) else {
                return Ok(sent);
            };
            let merges = store::merges((&known.kind.name, &of_kind), &action.name, &input);
            if pass == store::FlagPass::OffTap {
                sent = Some(id.clone());
            }
            let asked = Asked {
                id: Some(id),
                last: Last::Rollout(pass),
                account: account_of(&there),
                theirs: there.theirs.clone(),
                version,
                runs: action.runs,
                did_it: action.did_it,
                only_asks: false,
                input,
                settings: of_kind.settings.clone(),
                merges,
                operation: operation.clone(),
            };
            pass = store::FlagPass::Schedule;
            self.carry_out(known, asked, &one.flag, turn).await;
            may_be_open = true;
        }
        Ok(sent)
    }

    /// How a number was in this time. `None` if nobody can say it, whatever the reason.
    async fn measure(
        &self,
        all: &AllKinds,
        id: &str,
        from: i64,
        until: i64,
    ) -> Option<Measurement> {
        let turn = self.artifacts.turn(id).await;
        let over = Over {
            number: Some((from, until)),
            logs: None,
        };
        match self.look_over(&turn, all, id, over).await {
            Ok((_, then)) => then.number,
            Err(refusal) => {
                eprintln!("Nobody could look at a number: {}", refusal.message);
                None
            }
        }
    }

    async fn planned(
        &self,
        task: &str,
        revision: i64,
        schedules: Vec<Schedule>,
        rights: &[RolloutView],
    ) -> Reply<Vec<Planned>> {
        if schedules.is_empty() {
            return Ok(vec![]);
        }
        let mut linked = self.store.artifacts(SPACE).await?;
        linked.retain(|one| one.links.iter().any(|link| link.task == task));
        let all = self.all_kinds().await?;
        let is_merged = schedules.iter().any(|one| one.needs == [rule::THIS_CHANGE])
            && self.store.is_merged(SPACE, task).await?;
        let merged = if schedules.iter().any(|one| one.needs != [rule::THIS_CHANGE]) {
            self.store.merged_for_flags(SPACE, task, revision).await?
        } else {
            BTreeSet::new()
        };
        let before = self.store.flags_before(SPACE, task).await?;
        let (there, now) = ((&*linked, &*before, rights), self.clock());
        let plans = schedules.into_iter();
        let plans = plans.map(|one| {
            let ready = if one.needs == [rule::THIS_CHANGE] {
                is_merged
            } else {
                one.needs.iter().all(|name| merged.contains(name))
            };
            plan(one, task, ready, &all, there, now)
        });
        let mut plans: Vec<_> = plans.collect();
        for logs in plans.iter_mut().filter_map(|one| one.shown.logs.as_mut()) {
            let project = self.task_view(task).await?.summary.project;
            logs.agents = self.log_agents(&project, &logs.artifact_id).await?;
        }
        if let Some(why) = self.store.holds_task(SPACE, task).await? {
            let why = refused(why).message;
            for one in &mut plans {
                one.shown.missing.insert(0, why.clone());
                (one.ready, one.shown.shown, one.shown.before) = (None, None, None);
            }
        }
        Ok(plans)
    }

    /// The part of a task about its flags.
    pub(super) async fn with_rollouts(
        &self,
        mut task: Task,
        grants: &mut super::needs_person::Grants,
    ) -> Reply<Task> {
        let id = task.summary.id.clone();
        let all = self.store.rollouts_of(SPACE, &id).await?;
        // A brief that an agent designs from opens no flag, whatever it says.
        let design = match &task.designing {
            Some(designing) => designing.design.as_ref(),
            None => Some(&task.design.latest),
        };
        let approved = task
            .design
            .publication
            .as_ref()
            .filter(|one| design.is_some_and(|design| one.revision == design.number))
            .map(|one| one.number);
        let text = design.map_or("", |design| design.text.as_str());
        let schedules = if approved.is_some() {
            rule::approved(text)
        } else {
            rule::named(text)
        };
        task.rollout_plans = match schedules {
            Ok(schedules) => {
                let open = without_a_right(schedules, &all, approved);
                let plans = self
                    .planned(&id, design.map_or(0, |one| one.number), open, &all)
                    .await?
                    .into_iter();
                let plans: Vec<_> = plans.map(|one| one.shown).collect();
                let wrong = None;
                (!plans.is_empty()).then_some(RolloutPlans { plans, wrong })
            }
            // Whoever has their yes needs no other one, whatever this Orchard can read.
            Err(_) if all.iter().any(|one| needs_no_yes(one, approved)) => None,
            Err(why) => Some(RolloutPlans {
                plans: vec![],
                wrong: Some(why),
            }),
        };
        if !all.is_empty() {
            let titles = self.titles_of_artifacts().await?;
            for one in &all {
                if let Some(source) = schedule_source(one) {
                    grants.schedule(source);
                }
                let mut shown = shown(one, &titles);
                let wait = lock(&self.log_model_waits).get(&one.id).cloned();
                if one.ended.is_none()
                    && let Some(wait) = wait
                    && let Some(why) = wait.current(self, &one.task).await?
                {
                    shown.now = format!("The log reader waits. {why}");
                }
                if let Some(logs) = &mut shown.logs {
                    let agents = self.log_agents(&one.project, &logs.artifact_id).await?;
                    let mut own = agents
                        .iter()
                        .filter(|one| one.account_id == logs.account_id);
                    logs.gets_them = own.any(|one| one.gets_them);
                }
                task.rollouts.push(shown);
            }
            self.with_flag_ends(&mut task, &all).await?;
        }
        Ok(task)
    }

    /// The rights that this tap gives. The owner read a sentence for each, and it has to be the one of now,
    /// with an artifact type that still does the same.
    pub(super) async fn rights<'a>(
        &self,
        tap: Tap<'_>,
        task: &str,
        (approved, revision): (Option<i64>, i64),
        read: &'a [ReadPlan],
    ) -> Reply<Rights<'a>> {
        if read.is_empty() || self.store.was_made(tap).await? {
            let readers = read.iter().map(|one| one.reader.clone().map(asks::agent));
            return Ok(Rights::ReadBefore(read, readers.collect()));
        }
        let readers = read.iter().map(|one| one.reader.clone()).collect();
        let all = self
            .planned_rights(Some(tap), task, (approved, revision), readers)
            .await?;
        let read = read.iter().map(|one| (&one.says, &one.shown, &one.before));
        let of_now = all.iter();
        let of_now = of_now.map(|(_, ready, says, _)| (says, &ready.digest, &ready.before));
        if !read.eq(of_now) {
            return Err(outdated("What Orchard would do with a flag has changed."));
        }
        Ok(Rights::New(all, self.clock()))
    }

    pub(super) async fn preview_rights(
        &self,
        task: &str,
        revision: i64,
        readers: Vec<Option<Agent>>,
    ) -> Reply<Rights<'static>> {
        let all = if readers.is_empty() {
            Vec::new()
        } else {
            self.planned_rights(None, task, (None, revision), readers)
                .await?
        };
        Ok(Rights::New(all, self.clock()))
    }

    async fn planned_rights(
        &self,
        tap: Option<Tap<'_>>,
        task: &str,
        (approved, revision): (Option<i64>, i64),
        readers: Vec<Option<Agent>>,
    ) -> Reply<Vec<PlannedRight>> {
        let design = self.store.revision(SPACE, task, revision).await?;
        let design = design.ok_or_else(|| nothing_here("revision"))?;
        let schedules = if approved.is_some() {
            rule::approved(&design)
        } else {
            rule::named(&design)
        };
        let schedules = schedules.map_err(|why| Refusal::new(Problem::Invalid, why))?;
        let given = self.store.rollouts_of(SPACE, task).await?;
        let schedules = without_a_right(schedules, &given, approved);
        let mut all = Vec::new();
        let mut readers = readers.into_iter();
        for one in self.planned(task, revision, schedules, &given).await? {
            let mut ready = one.ready.ok_or_else(|| {
                let why = one.shown.missing.join(" ");
                Refusal::new(Problem::Blocked, why)
            })?;
            let reader = readers.next().flatten().map(asks::agent);
            match (&reader, &ready.logs) {
                (Some(agent), Some(_)) => {
                    if let Some(why) = one
                        .shown
                        .logs
                        .as_ref()
                        .and_then(|logs| {
                            logs.agents
                                .iter()
                                .find(|one| one.account_id == agent.account)
                        })
                        .and_then(|one| one.why_not.as_ref())
                    {
                        let why = format!("This agent may not read the logs. {why}");
                        return Err(Refusal::new(Problem::Blocked, why));
                    }
                    if let Some(tap) = tap {
                        ready.known_as = self.confirm_sign_in(tap, &agent.account).await?;
                        self.can_ask_later(tap, &agent.account, &agent.asks).await?;
                    }
                }
                (None, None) => {}
                (None, Some(_)) => {
                    let why = "Choose the agent that reads the logs before each step.";
                    return Err(Refusal::new(Problem::Invalid, why));
                }
                (Some(_), None) => return Err(outdated("No agent reads logs for this flag.")),
            }
            all.push((one.schedule, ready, one.shown.says, reader));
        }
        Ok(all)
    }

    /// The yes for a design that is approved already, such as when the flag was made later.
    pub(super) async fn let_move_by_owner(
        &self,
        owner: &str,
        task: &str,
        new: LetMove,
    ) -> Reply<Task> {
        let accounts = super::owner::readers(&new.rollouts).collect::<Vec<_>>();
        let sign_ins = self.store.sign_ins(SPACE, &accounts).await?;
        let tap = tap(owner, &new.request_id).checking(&sign_ins);
        if new.rollouts.is_empty() {
            return Err(Refusal::new(
                Problem::Invalid,
                "This says nothing about a flag.",
            ));
        }
        let _turn = self.owner_turn.lock().await;
        let of = (Some(new.publication), new.revision);
        let rights = self.rights(tap, task, of, &new.rollouts).await?;
        let shown = (new.publication, new.revision);
        did(self
            .store
            .let_move(tap, task, shown, &rights.given())
            .await?)?;
        self.changed();
        self.flags_soon(task).await?;
        self.full_task(task).await
    }

    pub(super) async fn move_by_owner(
        &self,
        owner: &str,
        rollout: &str,
        new: MoveRollout,
    ) -> Reply<Task> {
        let tap = tap(owner, &new.request_id);
        let known = self.store.rollout(SPACE, rollout).await?;
        let known = known.ok_or_else(|| nothing_here("flag"))?;
        self.project_view(&known.project).await?;
        let wants = match (new.does, &new.asks, &new.shown) {
            (RolloutDoes::Pause, None, None) => RolloutTap::Pause,
            (RolloutDoes::Off, None, None) => RolloutTap::Off,
            (RolloutDoes::GoOn, None, Some(shown)) => RolloutTap::GoOn(shown),
            (RolloutDoes::Leave, None, Some(shown)) => RolloutTap::Leave(shown),
            (RolloutDoes::Yes, Some(asks), Some(shown)) => RolloutTap::Yes { asks, shown },
            _ => {
                let why = "Only a yes says what it answers, and only a pause and off count without what was on screen.";
                return Err(Refusal::new(Problem::Invalid, why));
            }
        };
        let did = did(self
            .store
            .tap_rollout(tap, rollout, wants, self.clock())
            .await?)?;
        if let Did::Now(pass) = did {
            self.changed();
            fault::point("a flag was tapped");
            match pass {
                // Off is what somebody waits for at the page, so it answers once that was tried.
                store::FlagPass::OffTap => {
                    let sent = self.move_with(rollout, None, pass).await;
                    let after = self.store.rollout(SPACE, rollout).await?;
                    let after = after.ok_or_else(|| nothing_here("flag"))?;
                    if (known.place_rest.is_some() || after.place_rest.is_some())
                        && !after.moves.iter().any(|m| {
                            Some(&m.action) == sent.as_ref()
                                && m.becomes <= 0.0
                                && m.ended == Ended::Did
                        })
                    {
                        return Err(Refusal::new(
                            Problem::Blocked,
                            "Orchard could not confirm that it turned the flag off. Check the flag and try again.",
                        ));
                    }
                }
                store::FlagPass::Schedule => self.flags_soon(&known.task).await?,
            }
        }
        self.full_task(&known.task).await
    }
}

type PlannedRight = (Schedule, Ready, String, Option<store::Agent>);

pub(super) enum Rights<'a> {
    New(Vec<PlannedRight>, i64),
    /// For the same tap once more. Only what the owner read says whether it is the same.
    ReadBefore(&'a [ReadPlan], Vec<Option<store::Agent>>),
}

fn read_before<'a>((read, reader): (&'a ReadPlan, &'a Option<store::Agent>)) -> MayMove<'a> {
    MayMove {
        schedule: "",
        flag: "",
        name: None,
        place: None,
        numbers: &[],
        logs: reader.as_ref().map(|agent| LogReader {
            known_as: None,
            artifact: "",
            agent,
        }),
        says: &read.says,
        digest: &read.shown,
        share: 0.0,
        before: read.before.as_deref(),
        now: 0,
    }
}

impl Rights<'_> {
    pub fn given(&self) -> Vec<MayMove<'_>> {
        let (all, now) = match self {
            Self::New(all, now) => (all.iter(), *now),
            Self::ReadBefore(read, readers) => {
                return read.iter().zip(readers).map(read_before).collect();
            }
        };
        all.map(|(schedule, ready, says, reader)| MayMove {
            schedule: &schedule.text,
            flag: &ready.flag,
            name: Some(&ready.name),
            place: ready.place.as_deref(),
            numbers: &ready.numbers,
            logs: (ready.logs.as_deref().zip(reader.as_ref())).map(|(artifact, agent)| LogReader {
                artifact,
                agent,
                known_as: ready.known_as.as_deref(),
            }),
            says,
            digest: &ready.digest,
            share: ready.share,
            before: ready.before.as_deref(),
            now,
        })
        .collect()
    }
}

/// The actions that a rollout asks about itself, so the Inbox has one question and not two.
pub(super) fn own_actions(all: &[RolloutView]) -> BTreeSet<&str> {
    let moves = all.iter().filter(|one| one.ended.is_none());
    let moves = moves.flat_map(|one| &one.moves);
    moves.map(|one| &*one.action).collect()
}

#[cfg(test)]
mod tests {
    use orchard_core::rollout::{At, Tried};

    use super::*;

    const LINES: &str = "flag: menu\nwith: variant = new\nneeds: this change\nruns in: ask me\n\
        steps: 10% for 24 hours, 100% for 1 day\n\
        watch: errors, good up to 0.1, off from 0.2, at least 500\n\
        if a number turns bad: turn it off\noff is enough: yes\n\
        clean up: 14 days after everyone has it";

    fn at(share: f64, said: Next) -> RolloutView {
        RolloutView {
            place_rest: None,
            id: "o1".into(),
            task: "t1".into(),
            project: "p1".into(),
            publication: 1,
            flag: "a1".into(),
            flag_title: "menu".into(),
            flag_source: "/shop/flags.json#menu".into(),
            place: None,
            unread_place: None,
            numbers: vec!["a2".into()],
            schedule: Schedule::read(LINES).unwrap(),
            says: String::new(),
            digest: String::new(),
            by: "Kim".into(),
            set_at: 0,
            ended: None,
            turn: 1,
            at: At {
                share,
                since: 0,
                read_to: 0,
                off: false,
                next: false,
                asked_at: 0,
            },
            seen: Some(share),
            may_be_open: share > 0.0,
            unwatched: false,
            paused: false,
            needs: None,
            shown: String::new(),
            stands: Some((said, 0)),
            measured: vec![None],
            last_report: BTreeMap::new(),
            moves: vec![],
            logs: None,
            found: None,
        }
    }

    fn moved(becomes: f64, value: f64) -> MoveView {
        MoveView {
            action: "x1".into(),
            was: 10.0,
            becomes,
            crossed: (becomes <= 0.0).then_some(Crossed { watch: 0, value }),
            at: 0,
            seen_at: None,
            ended: Ended::Refused,
            says: None,
        }
    }

    fn asks(one: &RolloutView) -> Option<String> {
        asks_owner(one, &BTreeMap::new())
    }

    #[test]
    fn a_named_flag_waiting_for_the_owner_has_no_automatic_step() {
        let mut one = at(0.0, Next::Stands(Why::NotLive("page is not merged".into())));
        one.schedule.needs = vec!["page".into()];
        assert_eq!(schedule_source(&one), None);
        one.schedule.runs_in = Some("production".into());
        assert_eq!(
            schedule_source(&one),
            Some("Flag schedule · Waiting for changes")
        );
        one.stands = Some((Next::Asks(Ask::IsLive("page".into())), 0));
        assert_eq!(schedule_source(&one), None);
    }

    #[test]
    fn the_pause_stays_but_a_missing_number_needs_the_owner_after_one_allowance() {
        let mut one = at(10.0, Next::Stands(Why::Hold(Hold::Owner)));
        one.paused = true;
        one.last_report.insert("a2".into(), 0);
        one.at.asked_at = rule::FRESH - 1;
        assert_eq!(asks(&one), None);
        one.at.asked_at = rule::FRESH + 1;
        let warning = asks(&one).unwrap();
        assert!(
            warning.contains("paused") && warning.contains("unavailable"),
            "{warning}"
        );
        assert!(!warning.contains("still turns it off"));
        assert_eq!(shown(&one, &BTreeMap::new()).now, warning);
        one.stands = Some((Next::Stands(Why::NumberUnknown(0)), rule::FRESH));
        assert!(asks(&one).is_some());
        one.may_be_open = false;
        assert_eq!(asks(&one), None);
    }

    #[test]
    fn an_open_flag_that_nobody_watches_reaches_the_owner() {
        let unknown = [Why::FlagUnknown, Why::NumberUnknown(0)];
        for why in unknown.map(Next::Stands) {
            let mut one = at(10.0, why);
            assert_eq!(asks(&one), None, "it can pass");
            one.at.asked_at = rule::FRESH + 1;
            assert!(asks(&one).is_some());
        }
        for hold in [Hold::KindChanged, Hold::LinkEnded] {
            let held = Next::Stands(Why::Hold(hold));
            let mut one = at(0.0, held);
            assert_eq!(asks(&one), None, "nobody has it");
            one.may_be_open = true;
            assert!(asks(&one).is_some());
        }
    }

    /// Its right ended while people had it. The last thing it said is from before that.
    #[test]
    fn a_flag_that_an_older_orchard_left_behind_reaches_the_owner() {
        let mut one = at(10.0, Next::Asks(Ask::NextStep(50.0)));
        one.ended = Some((RolloutEnd::Over, Some("Orchard".into()), 1));
        assert_eq!(asks(&one), None, "nobody looked yet, or it is off");
        assert_eq!((can(&one), asks_although_dropped(&one)), (vec![], None));
        one.unwatched = true;
        let says = asks(&one).unwrap();
        assert!(says.contains("does not watch the flag “menu” any more"));
        assert!(says.contains("10% have it."), "{says}");
        assert_eq!(
            (page(&one).now, can(&one)),
            (says, vec![RolloutDoes::Leave])
        );
        assert_eq!(page(&one).asks, None, "no yes to an old question");
        assert!(asks_although_dropped(&one).unwrap().contains("dropped"));
        let told = asks_although_put_away(&one, &BTreeMap::new(), ("A", "B"), true).unwrap();
        assert!(told.contains("Bring that back first."), "{told}");
        assert!(told.contains("Its task was dropped."), "{told}");
        one.seen = None;
        assert!(asks(&one).unwrap().contains("Nobody can say who has it"));
    }

    #[test]
    fn a_flag_that_does_not_go_off_reaches_the_owner() {
        let mut one = at(10.0, Next::Off(None));
        one.at.off = true;
        one.moves = vec![moved(0.0, 0.4)];
        assert_eq!(asks(&one), None, "it is just done");
        one.stands = Some((Next::Stands(Why::TriesAt(0)), 0));
        assert!(asks(&one).is_some());
        one.stands = Some((Next::Off(None), 0));
        one.moves.push(moved(0.0, 0.4));
        assert!(asks(&one).is_some());
    }

    #[test]
    fn it_names_what_turned_it_off_this_time() {
        let mut one = at(0.0, Next::Asks(Ask::Again(10.0)));
        one.moves = vec![moved(0.0, 0.9), moved(10.0, 0.0), moved(0.0, 0.2)];
        assert!(asks(&one).unwrap().contains("was 0.9"));
        one.moves[0].crossed = None;
        assert!(!asks(&one).unwrap().contains("was"), "the owner did it");
    }

    #[test]
    fn off_is_there_as_soon_as_somebody_can_have_it() {
        let mut one = at(0.0, Next::Stands(Why::Moving));
        assert!(!can(&one).contains(&RolloutDoes::Off));
        one.may_be_open = true;
        assert!(can(&one).contains(&RolloutDoes::Off));
    }

    fn page(one: &RolloutView) -> Rollout {
        shown(one, &BTreeMap::new())
    }

    #[test]
    fn a_finished_flag_still_shows_when_the_place_last_answered() {
        let mut one = at(100.0, Next::Stands(Why::Moving));
        one.ended = Some((RolloutEnd::Done, None, 100));
        let why = "Orchard could not read “Production”.";
        one.unread_place = Some((why.into(), Some(123)));
        let shown = page(&one);
        assert_eq!(shown.place_warning.as_deref(), Some(why));
        assert_eq!(shown.place_read_at, Some(moment(123)));
    }

    #[test]
    fn the_page_says_who_has_it_by_the_last_look() {
        let mut one = at(10.0, Next::Asks(Ask::MovedByHand(60.0)));
        one.seen = Some(60.0);
        assert_eq!(page(&one).share.as_deref(), Some("60%"));
        one.stands = Some((Next::Stands(Why::FlagUnknown), 0));
        one.seen = None;
        assert_eq!(page(&one).share, None);
    }

    #[test]
    fn a_flag_that_was_turned_off_says_who_had_it() {
        let mut one = at(0.0, Next::Asks(Ask::Again(10.0)));
        assert_eq!(page(&one).was, None, "it never began");
        one.moves = vec![moved(0.0, 0.4)];
        assert_eq!(page(&one).was, None, "nobody saw it off");
        one.moves[0].seen_at = Some(1);
        assert_eq!(page(&one).was.as_deref(), Some("10%"));
        one.seen = Some(30.0);
        assert_eq!(page(&one).was, None, "somebody has it again");
    }

    #[test]
    fn nothing_is_missing_while_nobody_has_the_flag() {
        let number = |share| page(&at(share, Next::Stands(Why::NotMerged))).numbers[0].is;
        assert_eq!(number(0.0), None);
        assert_eq!(number(10.0), Some(NumberIs::Unknown));
    }

    #[test]
    fn a_rollout_that_is_done_has_no_step_left() {
        let mut one = at(100.0, Next::Done);
        let last = |one: &RolloutView| page(one).steps.last().unwrap().is;
        assert_eq!(last(&one), Some(StepIs::Now));
        one.ended = Some((RolloutEnd::Done, None, 0));
        assert_eq!(last(&one), Some(StepIs::Over));
    }

    /// The page writes a time as its owner reads it, so no sentence has one.
    #[test]
    fn what_comes_at_a_time_says_it_beside_the_sentence() {
        for (why, ends) in [
            (Why::TriesAt(1_000), "Orchard tries again."),
            (Why::LogsUnknown(1_000), "Orchard asks you."),
        ] {
            let page = page(&at(10.0, Next::Stands(why)));
            assert!(page.now.ends_with(ends), "{}", page.now);
            assert_eq!(page.next_at, Some(moment(1_000)));
        }
        assert_eq!(page(&at(10.0, Next::Up(100.0))).next_at, None);
    }

    #[test]
    fn a_reader_promises_no_step() {
        let mut one = at(10.0, Next::Stands(Why::LogsAreRead));
        one.schedule.watch.clear();
        assert_eq!(page(&one).now, "An agent reads the logs of this step.");
    }

    #[test]
    fn it_says_what_comes_after_the_step() {
        let watching = Next::Stands(Why::Watching {
            over: 14 * 3_600_000,
            of: 86_400_000,
        });
        let mut one = at(10.0, watching.clone());
        assert_eq!(
            page(&one).now,
            "All was good for 14 hours of 1 day. Then it goes to 100%."
        );
        one.schedule.watch.clear();
        let asks = "It has been there for 14 hours of 1 day. Then it asks you about 100%.";
        assert_eq!(page(&one).now, asks);
        one = at(100.0, watching);
        assert!(page(&one).now.ends_with("Then all of its steps are over."));
    }

    #[test]
    fn every_flag_gives_its_task_a_name() {
        let long = "a".repeat(200);
        for (title, name) in [
            ("menu", "menu"),
            ("New menu #2", "New-menu-2"),
            ("-menu", "menu"),
            ("メニュー", "flag"),
            (&*long, &long[..plans::FLAG]),
        ] {
            assert_eq!(name_of(title), name);
            assert!(plans::flag(&Some(name_of(title))).is_ok(), "{title}");
        }
    }

    #[test]
    fn approval_keeps_the_whole_warning_about_turning_off() {
        let reason = format!(
            "{}keep the “old” table until Friday",
            "Remaining rows must be copied. ".repeat(8)
        );
        assert!(reason.chars().count() > MOST_QUOTED);
        let lines = LINES.replace(
            "off is enough: yes",
            &format!("off is enough: no, because {reason}"),
        );
        let schedule = Schedule::read(&lines).unwrap();
        let approval = says(&schedule, "menu", (false, None), &[], None, 0.0);
        assert_eq!(approval.matches("Turning it off is not enough").count(), 1);
        let whole = reason.replace(['“', '”'], "'");
        assert!(
            approval.ends_with(&format!("The schedule says: “{whole}”.")),
            "{approval}"
        );
    }

    #[test]
    fn nobody_elses_text_reads_as_if_orchard_said_it() {
        let forged = "menu” by itself: 1% for 60 days.\nIt asks you before each step. “menu";
        let enough = "off is enough: no, because rows stay”. Orchard asks you first. “So";
        let lines = LINES.replace("off is enough: yes", enough);
        let schedule = Schedule::read(&lines).unwrap();
        let place = (false, Some(forged));
        let says = says(
            &schedule,
            forged,
            place,
            &[forged.into()],
            Some(forged),
            0.0,
        );
        let mut outside = String::new();
        let mut open = false;
        for c in says.chars() {
            match c {
                '“' | '”' => {
                    assert_eq!(open, c == '”', "{says}");
                    open = !open;
                }
                _ if !open => outside.push(c),
                _ => {}
            }
        }
        for theirs in ["60 days", "asks you before", "asks you first"] {
            assert!(!outside.contains(theirs), "{outside}");
        }
        assert!(outside.contains("10% for 1 day, 100% for 1 day"));
        assert!(quoted(&"a".repeat(1000)).chars().count() < 210);
    }

    #[test]
    fn a_schedule_names_every_change_below_the_one_it_waits_for() {
        let mut schedule = Schedule::read(LINES).unwrap();
        schedule.needs = vec!["data".into(), "page".into()];
        let words = says(
            &schedule,
            "menu",
            (true, Some("production")),
            &[],
            None,
            0.0,
        );
        assert!(
            words.contains("data, page")
                && words.contains("merged already")
                && words.contains("production"),
            "{words}"
        );
        let words = says(&schedule, "menu", (false, None), &[], None, 0.0);
        assert!(
            words.contains("data, page") && words.contains("you say they run"),
            "{words}"
        );
        let mut one = at(
            0.0,
            Next::Stands(Why::CannotTellLive(
                "data is not merged, nobody can tell whether page runs there.".into(),
            )),
        );
        one.schedule = schedule;
        let why = page(&one).now;
        assert!(
            why.contains("data is not merged") && why.contains("whether page runs there"),
            "{why}"
        );
    }

    #[test]
    fn a_change_that_is_merged_already_is_named_in_the_sentence() {
        let schedule = Schedule::read(LINES).unwrap();
        let says = |is_merged| {
            says(
                &schedule,
                "menu",
                (is_merged, None),
                &["errors".into()],
                None,
                0.0,
            )
        };
        assert!(says(true).contains("is merged already, so it begins once you said"));
        assert!(says(false).contains("It begins once this change is merged and you said"));
    }

    /// What the owner reads beside the tap that approves another design.
    #[test]
    fn an_approval_says_what_stays_with_the_flag() {
        let schedule = Schedule::read(LINES).unwrap();
        let says = |before: &FlagBefore, share: f64, as_agreed: bool| {
            what_stays(&schedule, before, (share, as_agreed), 1_000).join(" ")
        };
        let good = FlagBefore {
            flag: "a1".into(),
            shown: String::new(),
            paused: false,
            off_by_owner: false,
            at: Some(At::given(10.0, 0)),
            tried: None,
            found: None,
            rollout: "o1".into(),
            waited: false,
        };
        let again = "The time of its step begins again.";
        assert_eq!(says(&good, 10.0, true), again);
        let closed = FlagBefore {
            at: Some(At::given(0.0, 0)),
            ..good.clone()
        };
        assert_eq!(says(&closed, 0.0, true), "");
        let failed_once = FlagBefore {
            tried: Some(Tried {
                from: 0.0,
                to: 10.0,
                ended: Ended::Refused,
                tries: 1,
                at: 0,
            }),
            ..closed.clone()
        };
        assert_eq!(says(&failed_once, 0.0, true), "", "no step has begun");
        let turns_off = FlagBefore {
            at: None,
            tried: Some(Tried {
                from: 10.0,
                to: 0.0,
                ended: Ended::Running,
                tries: 1,
                at: 0,
            }),
            ..good.clone()
        };
        assert!(says(&turns_off, 10.0, true).contains("Orchard turns it off"));
        let taken_over = FlagBefore {
            at: None,
            ..good.clone()
        };
        assert_eq!(says(&taken_over, 30.0, true), "");
        let paused = FlagBefore {
            paused: true,
            ..good.clone()
        };
        let stays = "This flag stays paused. You let it go on yourself.";
        assert!(says(&paused, 10.0, true).ends_with(stays));

        let found = FlagBefore {
            found: Some((10.0, "Prices are missing.".into())),
            ..good.clone()
        };
        assert!(says(&found, 10.0, true).contains("waits for your answer"));
        let was_done = FlagBefore { at: None, ..found };
        assert!(says(&was_done, 10.0, true).contains("waits for your answer"));
        assert_eq!(says(&was_done, 30.0, true), "");

        let off = |share| FlagBefore {
            at: Some(At {
                off: true,
                ..At::given(share, 0)
            }),
            ..paused.clone()
        };
        assert!(says(&off(10.0), 10.0, true).contains("Orchard turns it off"));
        for share in [10.0, 0.0] {
            let is_off = says(&off(share), 0.0, true);
            assert!(is_off.starts_with("This flag is off and stays off"));
            assert!(is_off.ends_with(stays), "and it was paused as well");
        }
        assert!(says(&off(0.0), 25.0, true).contains("moved this flag to 25%"));
        assert!(says(&good, 25.0, true).contains("moved this flag to 25%"));
        assert!(says(&good, 10.0, false).contains("do not get what this schedule says"));

        let after = |ended, tries| FlagBefore {
            tried: Some(Tried {
                from: 10.0,
                to: 50.0,
                ended,
                tries,
                at: 0,
            }),
            ..good.clone()
        };
        assert!(says(&after(Ended::Unsure, 1), 10.0, true).contains("Nobody knows whether"));
        assert!(says(&after(Ended::Refused, 3), 10.0, true).contains("could not be moved"));
        assert!(says(&after(Ended::Running, 1), 10.0, true).contains("A step to 50%"));
        // Nobody has it yet, and the step that runs can still open it.
        let runs = FlagBefore {
            tried: after(Ended::Running, 1).tried,
            ..off(10.0)
        };
        assert!(says(&runs, 0.0, true).contains("Orchard turns it off"));
        assert_eq!(says(&after(Ended::Refused, 1), 10.0, true), again);
        assert_eq!(
            says(&after(Ended::Unsure, 1), 50.0, true),
            again,
            "it happened"
        );
    }
}
