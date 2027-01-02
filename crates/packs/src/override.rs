//! Reads what is different for the owner at one artifact type. The format is in `contracts/artifact`. It has no
//! code, and what it means is in [`orchard_core::effective`].

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    artifact::{Choice, Condition, Limit, Of, Test, Value, Values, Who},
    effective::{Again, Misfit, OfAction, OfField, OfLater, Overlay, Override, misfits},
};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::{
    Checked, check_format, check_line, ensure,
    kind::{Kind, check_minutes, count, is_plain, value_of},
    object_of_this_format,
};

const LARGEST: usize = 64 * 1024;
const MOST_ACTIONS: usize = 32;
const MOST_PLACES: usize = 200;
const PLACE: usize = 300;
const PART: usize = 200;
const MOST_ALSO: usize = 4;
const MOST_ENDS: usize = 16;

/// Why an override does not fit, and where, such as `Line 4, defaults.actions.merge`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoFit {
    pub at: String,
    pub why: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OverrideFile {
    format: u32,
    #[serde(rename = "artifactType", alias = "kind")]
    kind: String,
    #[serde(default)]
    defaults: Option<OverlayFile>,
    #[serde(default)]
    places: Option<BTreeMap<String, OverlayFile>>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct OverlayFile {
    #[serde(default)]
    settings: BTreeMap<String, Json>,
    #[serde(default)]
    fields: BTreeMap<String, FieldFile>,
    #[serde(default)]
    actions: BTreeMap<String, ActionFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FieldFile {
    title: Option<String>,
    #[serde(default)]
    value_titles: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionFile {
    hide: Option<bool>,
    title: Option<String>,
    says: Option<String>,
    does: Option<String>,
    #[serde(default)]
    with: BTreeMap<String, Json>,
    #[serde(default)]
    starts: BTreeMap<String, Json>,
    later: Option<LaterFile>,
    who: Option<WhoFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LaterFile {
    part: Option<String>,
    also: Option<Vec<String>>,
    happened: Option<Vec<IfFile>>,
    failed: Option<Vec<IfFile>>,
    minutes: Option<u32>,
    flaky: Option<Vec<String>>,
    real: Option<Vec<String>>,
}

/// Only here a condition can be about a part, because no artifact type knows their names.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct IfFile {
    field: Option<String>,
    part: Option<String>,
    is: Option<Json>,
    at_least: Option<f64>,
    at_most: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WhoFile {
    may: MayFile,
    when: Option<String>,
    #[serde(default)]
    conditions: Vec<IfFile>,
    #[serde(default)]
    input: BTreeMap<String, LimitFile>,
    every_hours: Option<i64>,
    again: Option<AgainFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgainFile {
    tries: Option<u32>,
    minutes: Option<u32>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MayFile {
    Owner,
    Lead,
    Worker,
    ByItself,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LimitFile {
    is: Option<Json>,
    from: Option<String>,
    step: Option<f64>,
    at_least: Option<f64>,
    at_most: Option<f64>,
}

/// A text of the owner for this artifact type, if nothing in it is wrong now.
pub fn read_override(kind: &Kind, text: &str) -> Result<Override, Vec<NoFit>> {
    let over = parse_override(&kind.name, text)?;
    let all = rests(kind, &over);
    match all.is_empty() {
        true => Ok(over),
        false => {
            let lines = lines(text).unwrap_or_default();
            Err(all.into_iter().map(|one| at_line(&lines, one)).collect())
        }
    }
}

/// What does not fit its artifact type any more, such as after an update. It rests, and the others count.
pub fn rests(kind: &Kind, over: &Override) -> Vec<Misfit> {
    let mut all = misfits(kind.says(), over);
    if kind.place.is_none() && !over.places.is_empty() {
        let why = "This artifact type names no places, so nothing can be different for one.";
        all.push(Misfit {
            at: vec!["places".into()],
            why: why.into(),
        });
    }
    all
}

/// The same without a look at whether it fits. It was read before, and its artifact type can have changed. So
/// nothing here may depend on what is in the artifact type, or an update could make all of it unreadable.
pub fn parse_override(kind: &str, text: &str) -> Result<Override, Vec<NoFit>> {
    let whole = |why: String| {
        let at = why.rfind(" at line ").map(|at| &why[at + 4..]);
        let line = at.and_then(|at| at.split(' ').nth(1));
        vec![NoFit {
            at: line.map_or_else(|| "The text".into(), |line| format!("Line {line}")),
            why: why.clone(),
        }]
    };
    ensure(text.len() <= LARGEST, || "It is larger than 64 KiB".into()).map_err(whole)?;
    let file: OverrideFile =
        object_of_this_format(text).map_err(|why| whole(with_line(text, why)))?;
    let lines = lines(text).map_err(|one| vec![one])?;
    let mut wrong = Vec::new();
    let mut check = |at: &[&str], checked: Checked| {
        if let Err(why) = checked {
            let at = at.iter().map(|&key| key.into()).collect();
            wrong.push(Misfit { at, why });
        }
    };
    check(&["format"], check_format(file.format));
    check(
        &["artifactType"],
        ensure(file.kind == kind, || {
            format!("It is for another artifact type than `{kind}`")
        }),
    );
    check(
        &[],
        ensure(file.defaults.is_some() || file.places.is_some(), || {
            "It says nothing, neither in `defaults` nor in `places`".into()
        }),
    );
    let places = file.places.unwrap_or_default();
    check(
        &["places"],
        ensure(places.len() <= MOST_PLACES, || {
            format!("It has more than {MOST_PLACES} places")
        }),
    );
    let mut names = BTreeSet::new();
    let mut actions = BTreeSet::new();
    for (place, of) in &places {
        check(&["places", place], check_line("A place", place, PLACE));
        let is_new = names.insert(place.to_lowercase());
        check(
            &["places", place],
            ensure(is_new, || {
                "Another place differs from this one only in upper and lower case".into()
            }),
        );
        actions.extend(of.actions.keys().cloned());
    }
    actions.extend(
        file.defaults
            .iter()
            .flat_map(|of| of.actions.keys().cloned()),
    );
    check(
        &[],
        ensure(actions.len() <= MOST_ACTIONS, || {
            format!("It names more than {MOST_ACTIONS} actions")
        }),
    );
    let defaults = overlay(file.defaults.unwrap_or_default(), &["defaults"], &mut wrong);
    let places = places.into_iter().map(|(name, of)| {
        let read = overlay(of, &["places", &name], &mut wrong);
        (name, read)
    });
    let over = Override {
        places: places.collect(),
        defaults,
    };
    match wrong.is_empty() {
        true => Ok(over),
        false => Err(wrong.into_iter().map(|one| at_line(&lines, one)).collect()),
    }
}

fn overlay(file: OverlayFile, at: &[&str], wrong: &mut Vec<Misfit>) -> Overlay {
    let mut add = |keys: &[&str], why: String| {
        let at = at.iter().chain(keys);
        let at = at.map(|&key| key.into()).collect();
        wrong.push(Misfit { at, why });
    };
    let mut all = Overlay::default();
    for (name, value) in file.settings {
        match plain(&value) {
            Ok(value) => drop(all.settings.insert(name, value)),
            Err(why) => add(&["settings", &name], why),
        }
    }
    for (name, file) in file.fields {
        let titles = file.value_titles.values().chain(&file.title);
        if let Some(why) = titles
            .filter_map(|one| check_line("A title", one, 60).err())
            .next()
        {
            add(&["fields", &name], why);
        }
        let field = OfField {
            title: file.title,
            value_titles: file.value_titles,
        };
        all.fields.insert(name, field);
    }
    for (name, file) in file.actions {
        match action(&name, file) {
            Ok(action) => drop(all.actions.insert(name, action)),
            Err(why) => add(&["actions", &name], why),
        }
    }
    all
}

fn action(name: &str, file: ActionFile) -> Result<OfAction, String> {
    crate::extension::check_kind("The name of an action", name)?;
    if let Some(title) = &file.title {
        check_line("title", title, 60)?;
    }
    if let Some(says) = &file.says {
        check_line("says", says, 300)?;
    }
    let who = file.who.map(choice).transpose()?;
    Ok(OfAction {
        hide: file.hide,
        title: file.title,
        says: file.says,
        does: file.does,
        with: values(&file.with)?,
        starts: values(&file.starts)?,
        later: file.later.map(later).transpose()?.unwrap_or_default(),
        who,
    })
}

fn later(file: LaterFile) -> Result<OfLater, String> {
    let names = |what: &str, all: &Option<Vec<String>>, most: usize| {
        let all = all.iter().flatten();
        ensure(all.clone().count() <= most, || {
            format!("`{what}` has more than {most}")
        })?;
        all.clone()
            .try_for_each(|name| check_line(what, name, PART))
    };
    names("also", &file.also, MOST_ALSO)?;
    names("flaky", &file.flaky, MOST_ENDS)?;
    names("real", &file.real, MOST_ENDS)?;
    if let Some(part) = &file.part {
        check_line("part", part, PART)?;
    }
    file.minutes.map_or(Ok(()), check_minutes)?;
    let read = |what: &str, all: Option<Vec<IfFile>>| all.map(|all| ifs(what, all)).transpose();
    let read = OfLater {
        part: file.part,
        also: file.also,
        happened: read("happened", file.happened)?,
        failed: read("failed", file.failed)?,
        minutes: file.minutes,
        flaky: file.flaky,
        real: file.real,
    };
    ensure(read != OfLater::default(), || "`later` says nothing".into())?;
    Ok(read)
}

fn ifs(what: &str, given: Vec<IfFile>) -> Result<Vec<Condition>, String> {
    count(what, given.len(), 0, 12)?;
    let one = |one: IfFile| {
        let test = match (&one.is, one.at_least, one.at_most) {
            (Some(value), None, None) => Test::Is(plain(value)?),
            (None, Some(n), None) => Test::AtLeast(n),
            (None, None, Some(n)) => Test::AtMost(n),
            _ => {
                return Err(format!(
                    "{what} needs one of is, atLeast and atMost for each"
                ));
            }
        };
        let of = match (one.field, one.part) {
            (Some(field), None) => Of::Field(field),
            (None, Some(part)) => {
                check_line("part", &part, PART)?;
                Of::Part(part)
            }
            _ => return Err(format!("{what} needs either `field` or `part`")),
        };
        Ok(Condition { of, test })
    };
    given.into_iter().map(one).collect()
}

fn choice(file: WhoFile) -> Result<Choice, String> {
    let limits = file.input.into_iter().map(|(name, limit)| {
        let LimitFile {
            is,
            from,
            step,
            at_least,
            at_most,
        } = limit;
        let bounded = at_least.or(at_most).is_some();
        let limit = match (is, from, step) {
            (Some(is), None, None) if !bounded => Limit::Is(plain(&is)?),
            (None, Some(from), Some(step)) => Limit::Step {
                from,
                step,
                at_least,
                at_most,
            },
            (None, None, None) if bounded => Limit::Within { at_least, at_most },
            _ => return Err(format!("The limit of `{name}` makes no sense")),
        };
        Ok((name, limit))
    });
    let input = limits.collect::<Result<BTreeMap<_, _>, String>>()?;
    let who = match file.may {
        MayFile::Owner => Who::Owner,
        MayFile::Lead => Who::Lead,
        MayFile::Worker => Who::Worker,
        MayFile::ByItself => Who::ByItself,
    };
    let nothing = file.conditions.is_empty()
        && input.is_empty()
        && file.every_hours.is_none()
        && file.when.is_none()
        && file.again.is_none();
    ensure(who != Who::Owner || nothing, || {
        "The owner's own tap needs no conditions".into()
    })?;
    Ok(Choice {
        who,
        conditions: ifs("who", file.conditions)?,
        input,
        every_hours: file.every_hours,
        ready: file.when,
        again: file.again.map(|again| {
            let usual = Again::default();
            Again {
                tries: again.tries.unwrap_or(usual.tries),
                minutes: again.minutes.unwrap_or(usual.minutes),
            }
        }),
    })
}

fn plain(value: &Json) -> Result<Value, String> {
    let value = value_of(value).ok_or("A value is a text, a number, true or false")?;
    match &value {
        Value::Text(text) if !is_plain(text) => {
            Err("A value has characters that nobody can see".into())
        }
        _ => Ok(value),
    }
}

fn values(given: &BTreeMap<String, Json>) -> Result<Values, String> {
    let all = given.iter();
    all.map(|(name, value)| Ok((name.clone(), plain(value)?)))
        .collect()
}

/// serde says a line only for some mistakes, so it reads once more for the others.
fn with_line(text: &str, why: String) -> String {
    if why.contains(" at line ") {
        return why;
    }
    match serde_json::from_str::<OverrideFile>(text) {
        Err(error) if error.line() > 0 => {
            format!("{why} at line {} column {}", error.line(), error.column())
        }
        _ => why,
    }
}

/// Only these keys have one.
const LISTS: [&str; 6] = ["conditions", "also", "happened", "failed", "flaky", "real"];

/// The line of each key, by its keys from the outside to the inside.
type Lines = BTreeMap<Vec<String>, usize>;

fn at_line(lines: &Lines, misfit: Misfit) -> NoFit {
    let mut at = &*misfit.at;
    let line = loop {
        if let Some(line) = lines.get(at) {
            break Some(line);
        }
        match at.split_last() {
            Some((_, rest)) => at = rest,
            None => break None,
        }
    };
    let keys = misfit.at.join(", ");
    let why = misfit.why.trim_end_matches('.');
    NoFit {
        at: match (line, misfit.at.is_empty()) {
            (_, true) => "The text".into(),
            (Some(line), _) => format!("Line {line}, {keys}"),
            (None, _) => keys,
        },
        why: format!("{why}."),
    }
}

/// `text` is JSON. serde keeps the last of two equal keys and says nothing about it, so the owner would
/// say yes to a line that does not count.
fn lines(text: &str) -> Result<Lines, NoFit> {
    let mut all = Lines::new();
    // The key of each object and list, or its number in a list, and how many it has inside.
    let mut path: Vec<(String, usize)> = vec![];
    let mut key = None;
    let mut line = 1;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        match c {
            '\n' => line += 1,
            // serde would fill an object from a list.
            '[' if key.as_deref().is_none_or(|key| !LISTS.contains(&key)) => {
                return Err(NoFit {
                    at: format!("Line {line}"),
                    why: "A list has no place here.".into(),
                });
            }
            '{' | '[' => {
                let number = path.last_mut().map(|(_, inside)| {
                    *inside += 1;
                    inside.to_string()
                });
                let name = key.take().or(number);
                path.push((name.unwrap_or_default(), 0));
            }
            '}' | ']' => {
                path.pop();
                key = None;
            }
            ',' => key = None,
            '"' => {
                let mut one = serde_json::Deserializer::from_str(rest).into_iter::<String>();
                let read = one.next().and_then(Result::ok);
                let after = &rest[one.byte_offset()..];
                rest = after;
                if after.trim_start().starts_with(':') {
                    key = read;
                    let around = path.iter().skip(1).map(|(name, _)| name);
                    let at: Vec<_> = around.chain(&key).cloned().collect();
                    if let Some(before) = all.insert(at.clone(), line) {
                        return Err(NoFit {
                            at: format!("Line {line}, {}", at.join(", ")),
                            why: format!("It is in line {before} already."),
                        });
                    }
                }
                continue;
            }
            _ => {}
        }
        rest = &rest[c.len_utf8()..];
    }
    Ok(all)
}
