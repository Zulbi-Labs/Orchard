//! Reads packs and extensions from folders the caller names, and runs an extension.
//!
//! A pack only distributes text. An extension is a program with no authority: it reports, and
//! the Host decides what a report means. The formats are in `contracts/pack` and
//! `contracts/extension`. A bundle, in `contracts/bundle`, brings such parts from a private folder.
//! Only its packs are used so far.

mod bundle;
mod check;
mod copy;
mod extension;
mod files;
mod group;
pub use group::guard_programs;
mod kind;
mod open;
pub mod outside;
mod r#override;
mod pack;
mod program;
mod run;

pub use bundle::{Bundle, Later, Part, load_bundle, load_bundles};
pub use check::{Fits, Misfit, check_kind_of_artifact};
pub use extension::{Extension, Item, Request, load_extensions};
pub use kind::{
    Act, Acted, Ask, AtMoment, CREATE, Comparison, Create, END, Find, Finds, Follow, Kind,
    KindAction, KindEvent, MOST_ASKED, MOST_CHANGES, MOST_FOLLOWED, Moment, Named, Parts,
    PlaceOfKind, Proposed, Seen, State, Supports, ToLook, Tone, is_kind_link, is_plain, json_of,
    load_kinds, to_json, value_of,
};
pub use r#override::{NoFit, parse_override, read_override, rests};
pub use pack::copy as workflow_copy;
pub use pack::{
    Accept, Decides, Design, Need, Pack, Skill, Snapshot, Step, Workflow, load_packs, load_places,
};
pub use program::{Problem, Why};
pub use run::{CHECK_CHANGED, Job, Observation, Report};

use std::{
    collections::BTreeSet,
    fmt,
    marker::PhantomData,
    path::{Path, PathBuf},
};

use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, IntoDeserializer, MapAccess, Visitor, value::MapAccessDeserializer},
};

use files::MISSING;

/// Why a folder was refused, for the person who wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    pub path: PathBuf,
    pub why: String,
}

impl Invalid {
    /// It is shown in a terminal and on the page as Orchard's own words. So a reason repeats
    /// nothing of a file except through `quote`. The rest here is for what slips through.
    fn new(path: &Path, why: &str) -> Self {
        let why = visible(why);
        Self {
            path: path.into(),
            why: match why.char_indices().nth(LONGEST_REASON) {
                Some((end, _)) => format!("{}…", &why[..end]),
                None => why,
            },
        }
    }
}

const LONGEST_REASON: usize = 399;

/// A name from a file, for a reason. Whatever could be read as a sentence is not repeated. `also`
/// are characters that such a name can have beside letters, digits, `_` and `-`.
fn quote(name: &str, also: &str) -> String {
    match named(name, also) {
        quoted if quoted.is_empty() => "a name that is not repeated here".into(),
        quoted => quoted.trim_start().into(),
    }
}

/// The same with a space before it, or nothing at all.
fn named(name: &str, also: &str) -> String {
    let fits = |c: char| c.is_ascii_alphanumeric() || "_-".contains(c) || also.contains(c);
    match !name.is_empty() && name.len() <= 64 && name.chars().all(fits) {
        true => format!(" '{name}'"),
        false => String::new(),
    }
}

/// Text for a terminal, with every character spelled out that could steer it or stay unseen.
pub fn visible(text: &str) -> String {
    let shown = |c: char| match is_unsafe(c) {
        true => c.escape_unicode().to_string(),
        false => c.into(),
    };
    text.chars().map(shown).collect()
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = visible(&self.path.to_string_lossy());
        write!(f, "{path}: {}", self.why)
    }
}

impl std::error::Error for Invalid {}

/// One bad folder does not take the others down. It is refused as a whole.
#[derive(Debug)]
pub struct Loaded<T> {
    pub ready: Vec<T>,
    pub refused: Vec<Invalid>,
}

/// If two folders claim one name, the first keeps it. The caller's order decides. Each refusal has
/// the folder as its path and one sentence that names the file inside it.
fn load_all<T>(
    folders: &[PathBuf],
    load: impl Fn(&std::path::Path) -> Result<T, Invalid>,
    name: impl Fn(&T) -> &str,
) -> Loaded<T> {
    let (mut ready, mut refused) = (Vec::new(), Vec::new());
    for folder in &distinct(folders) {
        match load(folder) {
            Err(error) => refused.push(match error.path == *folder {
                true => unopened(folder, &error.why),
                false => Invalid::new(&real(folder), &sentence(&real(folder), &error)),
            }),
            Ok(new) if ready.iter().any(|old| name(old) == name(&new)) => {
                let name = name(&new);
                let why =
                    format!("Another folder already provides '{name}'. Leave one of them out.");
                refused.push(Invalid::new(&real(folder), &why));
            }
            Ok(new) => ready.push(new),
        }
    }
    Loaded { ready, refused }
}

fn real(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder).unwrap_or_else(|_| folder.into())
}

/// Each folder once, whatever way leads to it.
fn distinct(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    let new = folders.iter().filter(|folder| seen.insert(real(folder)));
    new.cloned().collect()
}

fn unopened(folder: &Path, why: &str) -> Invalid {
    let why = match why {
        MISSING => "There is no such folder.".into(),
        why => format!("The folder cannot be opened: {why}."),
    };
    Invalid::new(folder, &why)
}

fn sentence(folder: &Path, error: &Invalid) -> String {
    let path = error.path.strip_prefix(folder);
    let path = path.unwrap_or(&error.path).display().to_string();
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./".contains(c);
    if path.len() > 200 || !path.chars().all(plain) {
        // Its reason can hold the name too.
        return "It names a file that is missing or does not fit, by a name that is not repeated \
                here."
            .into();
    }
    match &*error.why {
        MISSING => format!("{path} is missing."),
        why => unfit(&path, why),
    }
}

/// An unknown field is the one mistake that may be no mistake.
fn unfit(path: &str, why: &str) -> String {
    let has = match why.strip_prefix(UNKNOWN_FIELD) {
        Some("") => "a field that".into(),
        Some(name) => format!("the field{name}, which"),
        None => return format!("{path} does not fit: {}.", why.trim_end_matches('.')),
    };
    format!(
        "{path} has {has} this Orchard does not know. It is a mistake, or it needs a newer Orchard."
    )
}

const UNKNOWN_FIELD: &str = "unknown field";

type Checked = Result<(), String>;

const FORMAT: u32 = 1;

fn object<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    // serde would also fill a struct from a list.
    if !text.trim_start().starts_with('{') {
        return Err("must be one JSON object".into());
    }
    serde_json::from_str(text).map_err(|error| misread(&error))
}

/// What serde says, without the words of the file that it repeats. What it expected comes last and
/// is always Orchard's.
fn misread(error: &serde_json::Error) -> String {
    let said = error.to_string();
    let expected = said.rfind(", expected ").map_or("", |at| &said[at..]);
    let starts = |with: &str| said.starts_with(with);
    if let Some(rest) = said.strip_prefix("unknown field `") {
        let name = rest.rfind("`, expected ").map_or("", |end| &rest[..end]);
        return format!("{UNKNOWN_FIELD}{}", named(name, ""));
    }
    if starts("unknown variant ") {
        return format!("a word is not known here{expected}");
    }
    if starts("invalid ") && error.is_data() {
        return format!("a value is not of the right kind{expected}");
    }
    match error.is_data() && !starts("missing field ") && !starts("duplicate field ") {
        true => "it does not have the right form".into(),
        // These only name a field that Orchard knows, or where the text is not JSON.
        false => said,
    }
}

/// Looks at the format first. Otherwise a newer file would be called broken instead of newer.
fn object_of_this_format<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    #[derive(Deserialize)]
    struct Newer {
        format: u32,
    }
    if let Ok(file) = object::<Newer>(text) {
        check_format(file.format)?;
    }
    object(text)
}

/// An optional field is left out or has a value. serde would also take an explicit null.
fn not_null<'de, D, T>(field: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(field).map(Some)
}

/// Only written with names. serde would also fill a struct from a list, in the order of its fields.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(field: D) -> Result<Self, D::Error> {
        struct Named<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
            type Value = T;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map))
            }
        }
        field.deserialize_map(Named(PhantomData)).map(Self)
    }
}

/// One of a few words. serde would also take `{"word": null}`.
struct Word<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Word<T> {
    fn deserialize<D: Deserializer<'de>>(field: D) -> Result<Self, D::Error> {
        let word = String::deserialize(field)?;
        T::deserialize(word.into_deserializer()).map(Self)
    }
}

fn an_object<'de, D, T>(field: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Object::deserialize(field).map(|found| Some(found.0))
}

fn objects<'de, D, T>(field: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let found = Vec::<Object<T>>::deserialize(field)?;
    Ok(found.into_iter().map(|one| one.0).collect())
}

fn a_word<'de, D, T>(field: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Word::deserialize(field).map(|found| found.0)
}

fn words<'de, D, T>(field: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let found = Vec::<Word<T>>::deserialize(field)?;
    Ok(Some(found.into_iter().map(|one| one.0).collect()))
}

fn check_format(format: u32) -> Checked {
    ensure(format == FORMAT, || {
        format!("format {format} is not supported, use {FORMAT}")
    })
}

/// Lowercase letters, digits and hyphens. A name is also a folder, so this keeps it from
/// being a path.
fn check_name(field: &str, name: &str) -> Checked {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    let fits = name.len() <= 64 && name.starts_with(|c: char| c.is_ascii_lowercase());
    ensure(fits && name.bytes().all(allowed), || {
        let name = named(name, ".");
        format!("{field}{name} must be 1 to 64 lowercase letters, digits or hyphens")
    })
}

fn check_version(version: &str) -> Checked {
    let number = |part: &str| {
        (1..=5).contains(&part.len())
            && part.bytes().all(|b| b.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'))
    };
    let parts: Vec<_> = version.split('.').collect();
    ensure(parts.len() == 3 && parts.into_iter().all(number), || {
        let version = named(version, ".");
        format!("version{version} must look like 1.2.3")
    })
}

/// One line of text for a person or a worker.
fn check_line(field: &str, text: &str, longest: usize) -> Checked {
    ensure(!text.trim().is_empty(), || format!("{field} is empty"))?;
    ensure(text.chars().count() <= longest, || {
        format!("{field} is longer than {longest} characters")
    })?;
    ensure(text.trim() == text, || {
        format!("{field} starts or ends with a space")
    })?;
    ensure(!text.contains(is_unsafe), || {
        format!(
            "{field} has a line break, a control character, a hidden character or a direction mark"
        )
    })
}

/// Can make text look like something it is not, steer a terminal or tell an agent what its owner
/// cannot see. The list is the one of `web/src/text/inert.ts`, and of every pattern for text in
/// `contracts`. A test compares them. Joiners are missing, because emoji and some scripts need them.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}'
        )
        || matches!(
            c,
            '\u{17b4}' | '\u{17b5}' | '\u{180e}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}'
        )
        || matches!(
            c,
            '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
        )
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{fff9}'..='\u{fffb}')
        || matches!(c, '\u{e0000}'..='\u{e0fff}')
}

/// Nobody should have to tell two names apart by their capitals.
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn check_list(field: &str, list: &[String], most: usize) -> Checked {
    ensure(list.len() <= most, || {
        format!("{field} has more than {most} entries")
    })?;
    let mut seen = BTreeSet::new();
    match list.iter().find(|entry| !seen.insert(entry.to_lowercase())) {
        Some(twice) => Err(format!("{field} lists {} twice", quote(twice, "/"))),
        None => Ok(()),
    }
}

fn ensure(holds: bool, why: impl FnOnce() -> String) -> Checked {
    if holds { Ok(()) } else { Err(why()) }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use serde_json::Value;

    use super::is_unsafe;

    /// The characters between the brackets of a pattern: single ones, and ranges with a hyphen.
    fn class(pattern: &str) -> Vec<(u32, u32)> {
        let mut rest = pattern;
        let mut next = || {
            let code = if let Some(braced) = rest.strip_prefix("\\u{") {
                let (code, after) = braced.split_once('}').unwrap();
                rest = after;
                u32::from_str_radix(code, 16).unwrap()
            } else if let Some(plain) = rest.strip_prefix("\\u") {
                rest = &plain[4..];
                u32::from_str_radix(&plain[..4], 16).unwrap()
            } else {
                let one = rest.chars().next()?;
                rest = &rest[one.len_utf8()..];
                one as u32
            };
            let hyphen = rest.starts_with('-');
            rest = rest.strip_prefix('-').unwrap_or(rest);
            Some((code, hyphen))
        };
        let mut found = Vec::new();
        while let Some((from, hyphen)) = next() {
            let to = if hyphen { next().unwrap().0 } else { from };
            found.push((from, to));
        }
        found
    }

    fn same(what: &str, class: &[(u32, u32)], also: &[char]) {
        for c in '\0'..=char::MAX {
            let listed = class
                .iter()
                .any(|(from, to)| (*from..=*to).contains(&(c as u32)));
            assert_eq!(listed || also.contains(&c), is_unsafe(c), "{what}: {c:?}");
        }
    }

    /// Whatever the page marks for the owner may not reach an agent unseen.
    #[test]
    fn the_page_and_the_schemas_list_the_same_hidden_characters() {
        let page = include_str!("../../../web/src/text/inert.ts");
        let (_, list) = page.split_once("const HIDDEN = new RegExp(").unwrap();
        let (list, _) = list.split_once("\"gu\"").unwrap();
        let list: String = list.split('"').skip(1).step_by(2).collect();
        let list = list.replace("\\\\", "\\");
        let list = list.strip_prefix('[').unwrap().strip_suffix(']').unwrap();
        // The page turns these into line breaks or shows them as what they are.
        same(
            "inert.ts",
            &class(list),
            &['\t', '\n', '\u{2028}', '\u{2029}'],
        );

        let (mut looked_at, mut lists) = (0, BTreeSet::new());
        let contracts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts");
        for folder in fs::read_dir(contracts).unwrap() {
            let files = fs::read_dir(folder.unwrap().path()).into_iter().flatten();
            for file in files.map(|file| file.unwrap().path()) {
                if !file.to_string_lossy().ends_with(".schema.json") {
                    continue;
                }
                let schema = fs::read_to_string(&file).unwrap();
                let schema: Value = serde_json::from_str(&schema).unwrap();
                let text = schema["$defs"]["text"]["pattern"].as_str();
                if let Some((_, list)) = text.and_then(|text| text.split_once("[^\\u0000-")) {
                    lists.insert(format!("\\u0000-{}", list.strip_suffix("]+$").unwrap()));
                    looked_at += 1;
                }
            }
        }
        assert!(looked_at >= 10, "{looked_at}");
        let [list] = &Vec::from_iter(lists)[..] else {
            panic!("the schemas do not agree with each other");
        };
        same("the schemas", &class(list), &[]);
    }
}
