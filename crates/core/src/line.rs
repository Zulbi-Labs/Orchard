//! The changes of a task, each with a pull request of its own. The design names them, and approving it
//! approves their list. See decision 024.

use std::collections::BTreeSet;

use crate::block;

#[cfg(test)]
mod tests;

/// More than this, and nobody reads the list as a whole.
const MOST: usize = 12;
const LONGEST_NAME: usize = 40;
const LONGEST_TITLE: usize = 120;
/// What stands for a change that begins on the project's branch.
const NOTHING: &str = "nothing";

const NAME: &str = "name";
const TITLE: &str = "title";
const STANDS_ON: &str = "stands on";

const CHANGE: block::Sort = block::Sort {
    begins: "```change",
    is: "A change",
    no_end: "The block of a change does not end.",
    looks_like_one: |line, words| {
        let mut words = words.unwrap_or_default().split_whitespace();
        let is_it = |word: &str| {
            let word = word.trim_matches(|c: char| !c.is_alphanumeric());
            word.eq_ignore_ascii_case("change") || word.eq_ignore_ascii_case("changes")
        };
        let on = line.strip_prefix(STANDS_ON).map(str::trim_start);
        let on = on.and_then(|on| on.strip_prefix(':')).map(str::trim);
        words.next().is_some_and(is_it) || on.is_some_and(is_name)
    },
};

/// One change as the design names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// By which another version of the design finds it again.
    pub name: String,
    pub title: String,
    /// The name of the one that has to be merged before it. `None` if it begins on the project's branch.
    pub stands_on: Option<String>,
}

/// Every change that a design names, in the order in which they are built. Empty if it names none, so
/// all of its work is one change. The error says in words what is wrong, and such a design cannot be
/// approved.
pub fn named(design: &str) -> Result<Vec<Change>, String> {
    let mut all: Vec<Change> = Vec::new();
    for text in block::all(design, &CHANGE)? {
        let one = Change::read(&text)?;
        if all.iter().any(|other| other.name == one.name) {
            return Err(format!("There are two changes “{}”.", one.name));
        }
        if let Some(on) = &one.stands_on
            && !all.iter().any(|other| other.name == *on)
        {
            return Err(format!(
                "The change “{}” stands on “{on}”, and no change above it has that name.",
                one.name
            ));
        }
        all.push(one);
    }
    if all.len() > MOST {
        return Err(format!(
            "A task has {MOST} changes at most, not {}.",
            all.len()
        ));
    }
    Ok(all)
}

/// It becomes a part of a branch and of a sentence.
pub(crate) fn is_name(text: &str) -> bool {
    let known = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    text.len() <= LONGEST_NAME
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && !text.ends_with('-')
        && !text.contains("--")
        && text.chars().all(known)
}

impl Change {
    /// Reads the lines between the two marks.
    fn read(block: &str) -> Result<Self, String> {
        let mut lines: Vec<(&str, &str)> = Vec::new();
        for line in block.lines().filter(|line| !line.trim().is_empty()) {
            let (name, value) = line
                .split_once(':')
                .ok_or_else(|| format!("“{}” is no line of a change.", line.trim()))?;
            let (name, value) = (name.trim(), value.trim());
            if ![NAME, TITLE, STANDS_ON].contains(&name) {
                return Err(format!("A change has no line “{name}”."));
            }
            if lines.iter().any(|(one, _)| *one == name) {
                return Err(format!("“{name}” is there twice in one change."));
            }
            lines.push((name, value));
        }
        let one = |name: &str| {
            let found = lines.iter().find(|(one, _)| *one == name);
            found
                .map(|(_, value)| *value)
                .filter(|value| !value.is_empty())
        };
        let name = one(NAME).ok_or_else(|| format!("A change does not say “{NAME}”."))?;
        let missing = |line: &str| format!("The change “{name}” does not say “{line}”.");
        if !is_name(name) || name == NOTHING {
            return Err(format!(
                "“{name}” is no name of a change. It is such as “alarms-in-the-data”: small letters, digits and single hyphens, {LONGEST_NAME} at most."
            ));
        }
        let title = one(TITLE).ok_or_else(|| missing(TITLE))?;
        if title.chars().count() > LONGEST_TITLE {
            return Err(format!(
                "The title of the change “{name}” is longer than {LONGEST_TITLE} characters."
            ));
        }
        let on = one(STANDS_ON).ok_or_else(|| missing(STANDS_ON))?;
        Ok(Self {
            name: name.into(),
            title: title.into(),
            stands_on: Some(on).filter(|on| *on != NOTHING).map(Into::into),
        })
    }
}

/// A change that the task has already, for [`becomes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Had<'a> {
    pub id: &'a str,
    /// `None` if no design named it.
    pub name: Option<&'a str>,
    pub is_merged: bool,
    /// An earlier version of the design took it out.
    pub is_out: bool,
}

/// What an approval makes of the changes of a task.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Becomes<'a> {
    /// The line of each change that the design names, in its order. `None` is a new one. Empty if the
    /// design names none, and then the task keeps the one that it has.
    pub lines: Vec<Option<&'a str>>,
    /// Nobody works on these any more. What is open for them stays open.
    pub out: Vec<&'a str>,
    /// The one that no design named before and that the first change goes on with.
    pub goes_on: Option<&'a str>,
}

/// What this list makes of the changes that are there. The name decides which one stays the same.
/// Nothing that is merged is taken out: it happened, whether a design still names it or not.
pub fn becomes<'a>(named: &[Change], had: &[Had<'a>]) -> Result<Becomes<'a>, String> {
    if named.is_empty() {
        let still = had.iter().filter(|one| !one.is_out).count();
        // Nobody could say which of them the work is for.
        return if still > 1 {
            Err(format!(
                "This task has {still} changes, and the design names none. Name each that is still to do."
            ))
        } else {
            Ok(Becomes::default())
        };
    }
    let mut lines: Vec<Option<&str>> = named
        .iter()
        .map(|one| (had.iter().find(|had| had.name == Some(&one.name))).map(|had| had.id))
        .collect();
    // It is what the task was so far, and its work is not thrown away because it gets a name.
    let nameless = had
        .iter()
        .find(|one| one.name.is_none() && !one.is_merged && !one.is_out);
    let goes_on = nameless.filter(|_| lines[0].is_none()).map(|one| one.id);
    if goes_on.is_some() {
        lines[0] = goes_on;
    }
    let kept: BTreeSet<&str> = lines.iter().flatten().copied().collect();
    let out = had
        .iter()
        .filter(|one| !one.is_merged && !one.is_out && !kept.contains(one.id));
    Ok(Becomes {
        out: out.map(|one| one.id).collect(),
        lines,
        goes_on,
    })
}
