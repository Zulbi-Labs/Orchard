//! Plays the recorded cases of an artifact type against its program, for `orchard check-artifact-type`. The case is all
//! that the program can reach of the outside, as far as it keeps to `ORCHARD_OUTSIDE`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::atomic::AtomicBool,
};

use orchard_core::{
    artifact::{
        ARRIVED, Contained, Contains, Event, Field, GONE, Known, LEFT, Values, check_entries,
        check_input,
    },
    moment::moment_of,
};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use crate::{
    Invalid, ensure,
    kind::{
        Acted, Ask, CREATE, END, Find, Follow, Kind, Line, MOST_ASKED, MOST_CHANGES, MOST_FOLLOWED,
        MOST_LOGS, Moment, Seen, ToLook, values_of,
    },
    outside::{Exchange, Outside},
    program::inert,
};

const CASES: &str = "cases";
const BIN: &str = "cases/bin";
/// What a program gets as its token, if it wants one.
const TOKEN: &str = "a-recorded-token";
const SHOWN: usize = 2_000;

/// An artifact type that passed, and how many steps its cases had.
#[derive(Debug)]
pub struct Fits {
    pub kind: Kind,
    pub cases: usize,
    pub steps: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Misfit {
    /// The file, and the step if there is one.
    pub place: String,
    pub why: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    why: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Step {
    #[serde(default)]
    files: Map<String, Json>,
    #[serde(default)]
    outside: Vec<Exchange>,
    ask: Json,
    answers: Vec<Line>,
    #[serde(default)]
    events: Vec<String>,
    #[serde(default)]
    files_after: Map<String, Json>,
}

/// The same as in `question.schema.json`, so nobody records a question that Orchard never asks.
#[derive(Deserialize)]
#[serde(tag = "question", rename_all = "snake_case", deny_unknown_fields)]
enum Question {
    Find {
        #[allow(dead_code, reason = "only has to be there")]
        text: String,
    },
    Look {
        artifacts: Vec<Asked>,
    },
    Act(Action),
    DidIt(Action),
    End {
        artifact: At,
        operation: String,
        settings: Option<Json>,
    },
    Create {
        place: String,
        #[allow(dead_code, reason = "only has to be there")]
        commit: Commit,
        input: Json,
        #[allow(dead_code, reason = "only has to be there")]
        operation: String,
        settings: Option<Json>,
    },
    Moment {
        moment: AtMoment,
        artifact: At,
        settings: Option<Json>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    #[serde(default, deserialize_with = "crate::not_null")]
    diff: Option<String>,
    id: String,
    settings: Option<Json>,
    #[serde(default)]
    follow: Vec<Followed>,
    #[serde(default)]
    contains: Vec<String>,
    measure: Option<Between>,
    logs: Option<Read>,
    #[serde(default, rename = "whyFailed")]
    why_failed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Between {
    from: String,
    until: String,
}

impl Between {
    fn moments(&self) -> Result<(i64, i64), String> {
        moments("measure", &self.from, &self.until)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    from: String,
    until: String,
    most: usize,
}

impl Read {
    fn moments(&self) -> Result<(i64, i64), String> {
        ensure(self.most == MOST_LOGS, || {
            format!("logs needs {MOST_LOGS} as most, because Orchard always asks for that")
        })?;
        moments("logs", &self.from, &self.until)
    }
}

fn moments(name: &str, from: &str, until: &str) -> Result<(i64, i64), String> {
    let both = moment_of(from).zip(moment_of(until));
    let both = both.filter(|(from, until)| from <= until);
    both.ok_or_else(|| format!("{name} needs from and until, in this order"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Followed {
    name: String,
    version: String,
    #[serde(default)]
    own: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "only has to be there")]
struct At {
    id: String,
    version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "only has to be there")]
struct Commit {
    id: String,
    branch: String,
    base: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "some only have to be there")]
struct Action {
    artifact: At,
    action: String,
    input: Json,
    operation: String,
    account: Option<String>,
    settings: Option<Json>,
    #[serde(default)]
    merges: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "some only have to be there")]
struct AtMoment {
    id: String,
    name: Moment,
    at: String,
    task: Json,
    phase: Option<Json>,
    commit: Option<String>,
}

/// `work` is an empty folder for the files of the cases. `path` is the `PATH` in which the program
/// finds what it needs.
pub fn check_kind_of_artifact(folder: &Path, work: &Path, path: &str) -> Result<Fits, Vec<Misfit>> {
    let refused = |error: &Invalid| {
        let place = error.path.strip_prefix(folder).unwrap_or(&error.path);
        vec![misfit(place.display(), error.why.clone())]
    };
    let kind = Kind::load(folder).map_err(|error| refused(&error))?;
    let files = kind.files().map_err(|error| refused(&error))?;
    let mut wrong = vec![];
    if kind.has_panel && Kind::panel(&files).is_none() {
        wrong.push(misfit("panel.html", "is larger than 1 MB"));
    }
    let cases = files.iter().filter(|(place, _)| {
        place.parent() == Some(Path::new(CASES)) && place.extension().is_some_and(|e| e == "json")
    });
    let mut shown = Shown::default();
    let (mut count, mut steps) = (0, 0);
    for (number, (place, bytes)) in cases.enumerate() {
        count += 1;
        let place = place.display();
        let case: Case = match serde_json::from_slice(bytes) {
            Ok(case) => case,
            Err(error) => {
                wrong.push(misfit(place, format!("is no case: {error}")));
                continue;
            }
        };
        if case.why.trim().is_empty() || !(1..=20).contains(&case.steps.len()) {
            wrong.push(misfit(place, "needs why and 1 to 20 steps"));
            continue;
        }
        steps += case.steps.len();
        let play = Play::new(&kind, &work.join(number.to_string()), path);
        let mut play = match play {
            Ok(play) => play,
            Err(error) => {
                wrong.push(misfit(
                    place,
                    format!("has no folder for its files: {error}"),
                ));
                continue;
            }
        };
        for (at, step) in case.steps.into_iter().enumerate() {
            // The next steps stand on this one, so they would only fail as well.
            if let Err(why) = play.step(step, &mut shown) {
                wrong.push(misfit(format!("{place}, step {}", at + 1), why));
                break;
            }
        }
    }
    if wrong.is_empty() {
        wrong = shown.missing(&kind);
    }
    match wrong.is_empty() {
        true => Ok(Fits {
            kind,
            cases: count,
            steps,
        }),
        false => Err(wrong),
    }
}

fn misfit(place: impl ToString, why: impl Into<String>) -> Misfit {
    Misfit {
        place: place.to_string(),
        why: why.into(),
    }
}

/// What the cases have shown so far.
#[derive(Default)]
struct Shown {
    found: bool,
    reading: bool,
    unknown: bool,
    events: BTreeSet<String>,
    parts: bool,
    contains: BTreeSet<&'static str>,
    measured: bool,
    not_measured: bool,
    logs: bool,
    not_whole: bool,
    no_logs: bool,
    why_failed: bool,
    did: BTreeSet<String>,
    asked: BTreeSet<String>,
    refused: BTreeSet<String>,
    did_it: BTreeSet<String>,
    did_not: BTreeSet<String>,
    moments: BTreeSet<Moment>,
}

impl Shown {
    fn missing(&self, kind: &Kind) -> Vec<Misfit> {
        let mut missing = vec![];
        let mut need = |there: bool, what: String| {
            if !there {
                missing.push(misfit(CASES, format!("No case shows {what}.")));
            }
        };
        need(self.found, "how `find` finds one".into());
        need(self.reading, "a reading".into());
        need(self.unknown, "an `unknown`, when nobody can read it".into());
        for event in &kind.events {
            let name = &event.event.name;
            need(self.events.contains(name), format!("the event {name}"));
        }
        if kind.parts.is_some() {
            need(self.parts, "a part that it was asked about".into());
        }
        if kind.contains {
            for is in Contains::ALL.map(Contains::name) {
                let what = format!("a change with the answer {is} in `contains`");
                need(self.contains.contains(is), what);
            }
            for name in [ARRIVED, LEFT] {
                need(self.events.contains(name), format!("the event {name}"));
            }
        }
        if kind.measures {
            need(self.measured, "how a number was in a time".into());
            let not = "a time of which it knows no number, without `measured`";
            need(self.not_measured, not.into());
        }
        if kind.logs {
            need(self.logs, "the whole log of a time".into());
            need(self.not_whole, "a log that is not whole".into());
            let not = "a time of which it knows no log, without `logs`";
            need(self.no_logs, not.into());
        }
        if kind.checks.is_some() {
            let what = "what a check that failed said, in `whyFailed`";
            need(self.why_failed, what.into());
        }
        for action in &kind.actions {
            let name = &action.name;
            if action.later.is_some() {
                need(self.asked.contains(name), format!("that {name} only asked"));
            }
            need(self.did.contains(name), format!("that {name} did it"));
            let refused = format!("that {name} is refused for an older version");
            need(self.refused.contains(name), refused);
            if action.did_it {
                let did = format!("`did_it` for {name} after it happened");
                need(self.did_it.contains(name), did);
                let did_not = format!("`did_it` for {name} without a trace of it");
                need(self.did_not.contains(name), did_not);
            }
        }
        if kind.creates.is_some() {
            need(self.did.contains(CREATE), "that `create` did it".into());
            let refused = "that `create` is refused for a place that is not there";
            need(self.refused.contains(CREATE), refused.into());
        }
        if kind.ends.is_some() {
            need(self.did.contains(END), "that `end` did it".into());
            let refused = "that `end` is refused for an older version";
            need(self.refused.contains(END), refused.into());
            let did = "`did_it` for `end` after it happened";
            need(self.did_it.contains(END), did.into());
            let did_not = "`did_it` for `end` without a trace of it";
            need(self.did_not.contains(END), did_not.into());
        }
        for moment in &kind.moments {
            need(
                self.moments.contains(moment),
                format!("the moment {}", moment.name()),
            );
        }
        missing
    }
}

struct Play<'a> {
    /// Only the very next step, without changing any file, can ask about this exact deletion.
    ended: Option<(String, String, String)>,
    kind: &'a Kind,
    /// Where the files of the case are.
    folder: PathBuf,
    env: Vec<(String, String)>,
    fields: Vec<Field>,
    events: Vec<Event>,
    /// Of each artifact, and whether it is gone.
    known: BTreeMap<String, (Option<Known>, bool)>,
    /// What each was said to contain in the last reading.
    contains: BTreeMap<String, Vec<Contained>>,
    /// The entries of each artifact that were read and are not known to be gone, with their sorts.
    entries: BTreeMap<String, BTreeMap<String, String>>,
}

impl<'a> Play<'a> {
    fn new(kind: &'a Kind, work: &Path, path: &str) -> io::Result<Self> {
        for folder in ["files", "home", "tmp"] {
            fs::create_dir_all(work.join(folder))?;
        }
        let work = work.canonicalize()?;
        let place = |name: &str| work.join(name).display().to_string();
        let own = kind.folder().join(BIN);
        let env = [
            ("PATH", format!("{}:{path}", own.display())),
            ("HOME", place("home")),
            ("TMPDIR", place("tmp")),
            ("LANG", "C.UTF-8".into()),
        ];
        let mut env = env.map(|(name, value)| (name.to_owned(), value)).to_vec();
        if kind.token.is_some() {
            env.push(("ORCHARD_TOKEN".into(), TOKEN.into()));
        }
        Ok(Self {
            ended: None,
            kind,
            folder: work.join("files"),
            env,
            fields: kind.fields.iter().map(|one| one.field.clone()).collect(),
            events: kind.events.iter().map(|one| one.event.clone()).collect(),
            known: BTreeMap::new(),
            contains: BTreeMap::new(),
            entries: BTreeMap::new(),
        })
    }

    fn step(&mut self, step: Step, shown: &mut Shown) -> Result<(), String> {
        let here = self.folder.display().to_string();
        if !step.files.is_empty() {
            self.ended = None;
        }
        for (name, content) in step.files {
            let place = self.place(&name)?;
            let written = match filled(content, &here) {
                Json::Null => fs::remove_file(place),
                Json::String(text) => write(&place, &text),
                other => write(&place, &format!("{other:#}\n")),
            };
            written.map_err(|error| format!("cannot write {name}: {error}"))?;
        }
        let ask = filled(step.ask, &here);
        let question: Question = serde_json::from_value(ask.clone())
            .map_err(|error| format!("ask is no question of Orchard: {error}"))?;
        self.check(&question)?;
        let expected: Vec<Json> = step.answers.into_iter().map(Json::Object).collect();
        let expected: Vec<Json> = expected.into_iter().map(|one| filled(one, &here)).collect();

        let recorded = step.outside.into_iter().map(|one| one.filled(&here));
        let outside = Outside::open(recorded.collect())
            .map_err(|error| format!("nothing can listen on this computer: {error}"))?;
        let mut env = self.env.clone();
        env.push(("ORCHARD_OUTSIDE".into(), outside.address()));
        let stop = AtomicBool::new(false);
        let asks = ask["question"] == "act"
            && ask["action"]
                .as_str()
                .is_some_and(|name| self.kind.asks_before.contains(name));
        let mut granted = false;
        let mut yes = |send| {
            granted = send;
            Ok(())
        };
        let said = self.kind.ask_with(
            Ask {
                env: &env,
                stop: &stop,
                may_start: &|| Ok(()),
                hide: &|text| text.into(),
            },
            &ask,
            if asks { Some(&mut yes) } else { None },
        );
        // Often the reason for what the program says, so this comes first.
        let differs = outside.close();
        let log = |log: &str| match log.trim() {
            "" => String::new(),
            log => format!("\nIt wrote to standard error:\n{}", short(log)),
        };
        if !differs.is_empty() {
            let own = said.as_ref().err().map(|problem| log(&problem.log));
            return Err(differs.join("\n") + &own.unwrap_or_default());
        }
        let said = said.map_err(|problem| format!("{}{}", problem.why, log(&problem.log)))?;
        let lines: Vec<Json> = said.lines.iter().cloned().map(Json::Object).collect();
        if asks && !granted && lines.iter().any(|line| line.get("did").is_some()) {
            return Err("The action reported success without asking for permission.".into());
        }
        if !same_lines(&expected, &lines) {
            return Err(differ("answers", &json!(expected), &json!(lines)) + &log(&said.log));
        }
        let mut events = self.read(&question, said.lines, shown)?;
        let mut named = step.events;
        events.sort();
        named.sort();
        if events != named {
            return Err(differ("events", &json!(named), &json!(events)));
        }
        shown.events.extend(events);
        for (name, content) in step.files_after {
            let place = self.place(&name)?;
            let is = match fs::read_to_string(&place) {
                Ok(text) => Some(text),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(format!("cannot read {name}: {error}")),
            };
            let wanted = filled(content, &here);
            let is = match (&wanted, is) {
                (_, None) => Json::Null,
                (Json::String(_) | Json::Null, Some(text)) => text.into(),
                (_, Some(text)) => serde_json::from_str(&text).unwrap_or(Json::String(text)),
            };
            if !same(&wanted, &is) {
                return Err(differ(&format!("the file {name}"), &wanted, &is));
            }
        }
        Ok(())
    }

    fn place(&self, name: &str) -> Result<PathBuf, String> {
        let mut parts = Path::new(name).components();
        let inside = !name.is_empty() && parts.all(|part| matches!(part, Component::Normal(_)));
        ensure(inside, || {
            format!("the file {name} must stay inside the folder")
        })?;
        Ok(self.folder.join(name))
    }

    /// Whoever has settings gets all of them each time, and nobody else gets any.
    fn has_settings(&self, given: Option<&Json>) -> Result<(), String> {
        let settings: Vec<_> = (self.kind.settings.iter())
            .map(|(input, _)| input.clone())
            .collect();
        ensure(given.is_some() != settings.is_empty(), || {
            "ask has to have settings if artifact-type.json does, and only then".into()
        })?;
        given.map_or(Ok(()), |given| check_input(&settings, &values_of(given)?))
    }

    fn check(&self, question: &Question) -> Result<(), String> {
        match question {
            Question::Look { artifacts } => {
                for one in artifacts {
                    self.has_settings(one.settings.as_ref())?;
                    if let Some(version) = &one.diff {
                        crate::check_line("diff", version, 200)?;
                        ensure(self.kind.supports_part("diff"), || {
                            "diff needs a declaration".into()
                        })?;
                    }
                }
                let mut ids = BTreeSet::new();
                let fits = (1..=MOST_ASKED).contains(&artifacts.len())
                    && artifacts.iter().all(|one| ids.insert(&one.id));
                ensure(fits, || {
                    format!("ask needs 1 to {MOST_ASKED} different artifacts")
                })?;
                let most = artifacts.iter().map(|one| one.follow.len()).max();
                let can = self.kind.parts.is_some() || most == Some(0);
                ensure(can && most <= Some(MOST_FOLLOWED), || {
                    format!(
                        "follow needs parts in artifact-type.json, and has {MOST_FOLLOWED} at most"
                    )
                })?;
                for one in artifacts.iter().filter(|one| !one.contains.is_empty()) {
                    let different: BTreeSet<_> = one.contains.iter().collect();
                    let count = one.contains.len();
                    let fits = different.len() == count && count <= MOST_CHANGES;
                    ensure(self.kind.contains && fits, || {
                        let most = format!("{MOST_CHANGES} different ones at most");
                        format!("contains needs contains in artifact-type.json, and has {most}")
                    })?;
                }
                for asked in artifacts.iter().filter_map(|one| one.measure.as_ref()) {
                    asked.moments()?;
                    ensure(self.kind.measures, || {
                        "measure needs measures in artifact-type.json".into()
                    })?;
                }
                for asked in artifacts.iter().filter_map(|one| one.logs.as_ref()) {
                    asked.moments()?;
                    ensure(self.kind.logs, || {
                        "logs needs logs in artifact-type.json".into()
                    })?;
                }
                let why = artifacts.iter().any(|one| one.why_failed);
                ensure(!why || self.kind.checks.is_some(), || {
                    "whyFailed needs checks in artifact-type.json".into()
                })?;
                Ok(())
            }
            Question::Act(act) | Question::DidIt(act) => {
                self.has_settings(act.settings.as_ref())?;
                // Only the question whether it happened names it as an action.
                let ends = self.kind.ends.as_ref().map(|one| &one.action);
                let ends = ends
                    .filter(|one| matches!(question, Question::DidIt(_)) && one.name == act.action);
                let action = self.kind.action(&act.action).or(ends);
                let action =
                    action.ok_or("ask has an action that artifact-type.json does not have")?;
                let can = !matches!(question, Question::DidIt(_)) || action.did_it;
                ensure(can, || {
                    "artifact-type.json does not say didIt for this action".into()
                })?;
                let hears_account = matches!(question, Question::Act(_))
                    && self.kind.asks_before.contains(&act.action);
                ensure(act.account.is_none() || hears_account, || {
                    "only act hears of the account, and only if artifact-type.json says asksBefore"
                        .into()
                })?;
                let hears_merge = matches!(question, Question::Act(_)) && self.kind.merge.is_some();
                ensure(!act.merges || hears_merge, || {
                    "only act hears that it merges, and only if artifact-type.json has merge".into()
                })?;
                let input = values_of(&act.input)?;
                check_input(&action.inputs, &input)?;
                match question {
                    Question::Act(_) => self.names_entries(&act.artifact.id, &act.action, &input),
                    // By then it can be gone.
                    _ => Ok(()),
                }
            }
            Question::End { settings, .. } => {
                self.has_settings(settings.as_ref())?;
                ensure(self.kind.ends.is_some(), || {
                    "artifact-type.json has no ends".into()
                })
            }
            Question::Create {
                input, settings, ..
            } => {
                self.has_settings(settings.as_ref())?;
                let creates = self.kind.creates.as_ref();
                let creates = creates.ok_or("artifact-type.json has no creates")?;
                check_input(&creates.inputs, &values_of(input)?)
            }
            Question::Moment {
                moment, settings, ..
            } => {
                self.has_settings(settings.as_ref())?;
                let asked = self.kind.moments.contains(&moment.name);
                ensure(asked, || {
                    "ask has a moment that artifact-type.json does not have".into()
                })
            }
            Question::Find { .. } => Ok(()),
        }
    }

    /// As the Host does before an action, once the case has read this artifact.
    fn names_entries(&self, artifact: &str, action: &str, input: &Values) -> Result<(), String> {
        let (Some(there), Some(action)) = (self.entries.get(artifact), self.kind.action(action))
        else {
            return Ok(());
        };
        let sort_of = |id: &str| there.get(id).map(String::as_str);
        check_entries(&action.inputs, input, sort_of)
    }

    /// Reads the answers as the Host does, and gives the events that come of them.
    fn read(
        &mut self,
        question: &Question,
        lines: Vec<Line>,
        shown: &mut Shown,
    ) -> Result<Vec<String>, String> {
        let ended = self.ended.take();
        let refused = |why: String| format!("Orchard refuses the answer: {why}.");
        match question {
            Question::Find { .. } => {
                shown.found |= matches!(self.kind.found(lines).map_err(refused)?, Find::Found(_));
            }
            Question::Act(act) => {
                let name = act.action.clone();
                match self.kind.acted_as(&name, "act", lines).map_err(refused)? {
                    Acted::Did { asked, .. } => {
                        if asked {
                            shown.asked.insert(name.clone());
                        }
                        shown.did.insert(name)
                    }
                    Acted::AccountChanged(_) | Acted::Refused(_) => shown.refused.insert(name),
                    // It says nothing about an older version.
                    Acted::Held(..) | Acted::Unsure(_) | Acted::DidNot(_) => false,
                };
            }
            Question::DidIt(act) => {
                let name = act.action.clone();
                match self
                    .kind
                    .acted_as(&name, "did_it", lines)
                    .map_err(refused)?
                {
                    Acted::Did { .. } => shown.did_it.insert(name),
                    // A case can prove a deletion even when its source keeps no receipt.
                    Acted::Unsure(_)
                        if name == END
                            && ended.as_ref().is_some_and(|(id, version, operation)| {
                                *id == act.artifact.id
                                    && *version == act.artifact.version
                                    && *operation == act.operation
                            }) =>
                    {
                        shown.did_it.insert(name)
                    }
                    // Without proof an unsure one is the right answer.
                    Acted::DidNot(_) | Acted::Unsure(_) => shown.did_not.insert(name),
                    Acted::AccountChanged(_) | Acted::Refused(_) | Acted::Held(..) => false,
                };
            }
            Question::End {
                artifact,
                operation,
                ..
            } => {
                match self.kind.acted_as(END, "act", lines).map_err(refused)? {
                    Acted::Did { .. } => {
                        self.ended = Some((
                            artifact.id.clone(),
                            artifact.version.clone(),
                            operation.clone(),
                        ));
                        shown.did.insert(END.into())
                    }
                    Acted::Refused(_) => shown.refused.insert(END.into()),
                    Acted::AccountChanged(_)
                    | Acted::Unsure(_)
                    | Acted::DidNot(_)
                    | Acted::Held(..) => false,
                };
            }
            Question::Create { place, .. } => {
                match self.kind.created(place, lines).map_err(refused)? {
                    Acted::Did { .. } => shown.did.insert(CREATE.into()),
                    Acted::AccountChanged(_) | Acted::Refused(_) => {
                        shown.refused.insert(CREATE.into())
                    }
                    Acted::Held(..) | Acted::Unsure(_) | Acted::DidNot(_) => false,
                };
            }
            Question::Moment {
                moment, artifact, ..
            } => {
                for one in self.kind.proposals(lines).map_err(refused)? {
                    self.names_entries(&artifact.id, &one.action, &one.input)
                        .map_err(refused)?;
                }
                shown.moments.insert(moment.name);
            }
            Question::Look { artifacts } => return self.look(artifacts, lines, shown),
        }
        Ok(vec![])
    }

    fn look(
        &mut self,
        artifacts: &[Asked],
        lines: Vec<Line>,
        shown: &mut Shown,
    ) -> Result<Vec<String>, String> {
        let all: Vec<_> = artifacts
            .iter()
            .map(|one| ToLook {
                id: one.id.clone(),
                // They were in the question already.
                settings: Values::new(),
                follow: one
                    .follow
                    .iter()
                    .map(|part| Follow {
                        name: part.name.clone(),
                        version: part.version.clone(),
                        own: part.own,
                    })
                    .collect(),
                contains: one.contains.clone(),
                measure: one.measure.as_ref().and_then(|one| one.moments().ok()),
                logs: one.logs.as_ref().and_then(|one| one.moments().ok()),
                exact_account: false,
                diff: one.diff.clone(),
                why_failed: one.why_failed,
            })
            .collect();
        // The Host makes an unknown of an answer that it cannot use. Here that is a mistake.
        let unknown = lines.iter().filter(|line| line.contains_key("unknown"));
        let unknown = unknown.count();
        let seen = self.kind.looked(&all, lines, |_, _| {})?;
        let mut events = vec![];
        let mut unread = vec![];
        for (id, seen) in seen {
            if artifacts
                .iter()
                .any(|one| one.id == id && one.diff.is_some())
            {
                if let Seen::Unknown(why, _) | Seen::Denied(why, _) = seen {
                    unread.push(why);
                }
                continue;
            }
            let (known, gone) = self.known.entry(id.clone()).or_default();
            match seen {
                Seen::Reading(mut look) => {
                    if (known.as_ref()).is_some_and(|known| known.may_be_after(&look.reading)) {
                        continue;
                    }
                    let asked = artifacts.iter().find(|one| one.id == id);
                    if asked.is_some_and(|one| one.measure.is_some()) {
                        shown.measured |= look.measured.is_some();
                        shown.not_measured |= look.measured.is_none();
                    }
                    if asked.is_some_and(|one| one.logs.is_some()) {
                        let whole = look.logs.take().map(|logs| logs.whole);
                        shown.logs |= whole == Some(true);
                        shown.not_whole |= whole == Some(false);
                        shown.no_logs |= whole.is_none();
                    }
                    shown.why_failed |= look.why_failed.iter().any(|all| !all.is_empty());
                    let mut contains = look.contains.take().unwrap_or_default();
                    shown
                        .contains
                        .extend(contains.iter().map(|one| one.is.name()));
                    let before = self.contains.entry(id.clone()).or_default();
                    let turned = Contained::turned(before, &mut contains);
                    *before = contains;
                    // The first reading is the state.
                    if known.is_some() {
                        events.extend(turned.into_iter().map(|one| one.event));
                    }
                    let there = self.entries.entry(id).or_default();
                    if !look.reading.more {
                        there.clear();
                    }
                    let entries = look.reading.entries.iter();
                    there.extend(entries.map(|one| (one.id.clone(), one.sort.clone())));
                    shown.reading = true;
                    shown.parts |= look.parts.is_some_and(|parts| !parts.runs.is_empty());
                    let before = known.as_ref();
                    let (next, news) =
                        Known::compare(before, false, &self.fields, &self.events, &look.reading);
                    (*known, *gone) = (Some(next), false);
                    events.extend(news.into_iter().map(|one| one.event));
                }
                Seen::Unknown(why, _) | Seen::Denied(why, _) => unread.push(why),
                Seen::Gone(_) => {
                    if !std::mem::replace(gone, true) {
                        events.push(GONE.into());
                    }
                }
            }
        }
        ensure(unread.len() == unknown, || unread.join(" "))?;
        shown.unknown |= unknown > 0;
        Ok(events)
    }
}

fn write(place: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = place.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(place, text)
}

/// With the folder in every text, also in the names of fields.
pub(crate) fn filled(value: Json, folder: &str) -> Json {
    let text = |text: String| text.replace("{folder}", folder);
    match value {
        Json::String(own) => text(own).into(),
        Json::Array(all) => all.into_iter().map(|one| filled(one, folder)).collect(),
        Json::Object(all) => {
            let all = all.into_iter();
            Json::Object(
                all.map(|(name, one)| (text(name), filled(one, folder)))
                    .collect(),
            )
        }
        other => other,
    }
}

/// 25 and 25.0 are one number in JSON.
pub(crate) fn same(one: &Json, other: &Json) -> bool {
    match (one, other) {
        (Json::Number(a), Json::Number(b)) => a == b || a.as_f64() == b.as_f64(),
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Json::Object(a), Json::Object(b)) => {
            let mut all = a.iter();
            a.len() == b.len() && all.all(|(name, a)| b.get(name).is_some_and(|b| same(a, b)))
        }
        _ => one == other,
    }
}

fn same_lines(expected: &[Json], lines: &[Json]) -> bool {
    let mut left: Vec<_> = lines.iter().collect();
    let mut all = expected.iter();
    expected.len() == lines.len()
        && all.all(|one| {
            let at = left.iter().position(|line| same(one, line));
            at.map(|at| left.swap_remove(at)).is_some()
        })
}

fn differ(what: &str, expected: &Json, is: &Json) -> String {
    let [expected, is] = [expected, is].map(|value| short(&value.to_string()));
    format!("{what} differ.\nThe case says: {expected}\nThere is:      {is}")
}

pub(crate) fn short(text: &str) -> String {
    let text = inert(text);
    match text.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}
