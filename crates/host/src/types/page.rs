//! Writes the contract as TypeScript for `pnpm --dir web contract`.

use std::{collections::BTreeSet, env, fs, io::Write};

use ts_rs::{Config, TS};

use super::*;

#[path = "../../../store/src/threads/limit.rs"]
mod limit;

const TOP: &str = "\
// Written from crates/host/src/types.rs. Do not edit it here. The top of crates/host/src/types/page.rs
// says how to write it again.
";

/// One type: its name, and how the file declares it.
pub(super) type Declared = (String, String);

pub(super) fn declared<T: TS>(cfg: &Config) -> Declared {
    let docs = T::docs().unwrap_or_default();
    (T::name(cfg), laid_out(&docs, &T::decl(cfg)))
}

/// Text in the page. What it may contain is checked when it arrives.
impl TS for RequestId {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(cfg: &Config) -> String {
        String::name(cfg)
    }

    fn inline(cfg: &Config) -> String {
        String::inline(cfg)
    }
}

impl TS for Scalar {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &Config) -> String {
        "string | number | boolean".into()
    }

    fn inline(cfg: &Config) -> String {
        Self::name(cfg)
    }
}

/// `ts-rs` puts all fields on one line. Here each one gets its own, so a change is easy to read.
fn laid_out(docs: &str, declaration: &str) -> String {
    let mut lines = comment(docs);
    let mut rest = format!("export {declaration}");
    while !rest.is_empty() {
        let after = rest.split_off(rest.find("/**").unwrap_or(rest.len()));
        for code in rest.split_inclusive(['{', ',']).map(str::trim) {
            match code {
                "" => {}
                _ if code.starts_with("export ") || code == "};" => lines.push(code.into()),
                field => lines.push(format!("  {field}")),
            }
        }
        let (docs, after) = after.split_once("*/").unwrap_or_default();
        lines.extend(comment(docs).iter().map(|line| format!("  {line}")));
        rest = after.into();
    }
    lines.join("\n") + "\n"
}

fn comment(docs: &str) -> Vec<String> {
    let text = docs.trim().trim_start_matches("/**");
    let text = text.trim_end_matches("*/");
    let lines = text.lines().map(|line| line.trim().trim_start_matches('*'));
    let lines: Vec<_> = lines.map(str::trim).filter(|l| !l.is_empty()).collect();
    match lines.as_slice() {
        [] => vec![],
        [line] => vec![format!("/** {line} */")],
        _ => format!("/**\n * {}\n */", lines.join("\n * "))
            .lines()
            .map(String::from)
            .collect(),
    }
}

/// The types once more, as something that a page can ask while it runs: the words of each state, and
/// the fields that hold another type. A page checks its types when it is built, and a newer Host
/// can say words that were not there then.
fn known(all: &str) -> String {
    let mut known = vec![];
    let mut fields = vec![];
    let mut name = "";
    for line in all.lines() {
        if let Some(rest) = line.strip_prefix("export type ") {
            let (of, is) = rest.split_once(" = ").unwrap();
            name = of;
            if is.starts_with('"') {
                let words = is.trim_end_matches(';').replace(" | ", ", ");
                known.push(format!("  {name}: [{words}],"));
            }
        } else if line == "};" {
            let held = std::mem::take(&mut fields).join(", ");
            if !held.is_empty() {
                known.push(format!("  {name}: {{ {held} }},"));
            }
        } else if let Some((field, of)) = line.strip_prefix("  ").and_then(|l| l.split_once(": "))
            && field.starts_with(|c: char| c.is_ascii_lowercase())
        {
            let of = of.trim_end_matches(',').trim_start_matches("Array<");
            let (field, of) = (field.trim_end_matches('?'), of.trim_end_matches('>'));
            if of.starts_with(|c: char| c.is_ascii_uppercase()) {
                fields.push(format!("{field}: \"{of}\""));
            }
        }
    }
    let known = known.join("\n");
    format!(
        "/** The words of each state, and what holds one. For `known.ts`. */\n\
         export const KNOWN: {{ readonly [type: string]: readonly string[] | {{ readonly [field: string]: string }} }} = \
         {{\n{known}\n}};\n"
    )
}

/// A `0` or an empty value means no to whoever sets it, so the check must not write then.
fn may_write(asked: Option<&str>) -> bool {
    asked == Some("1")
}

#[test]
fn only_a_1_writes_the_types() {
    assert!(may_write(Some("1")));
    for asked in [None, Some(""), Some("0"), Some("true"), Some("11")] {
        assert!(!may_write(asked), "{asked:?}");
    }
}

#[test]
fn the_page_has_the_types_of_the_host() {
    let text = typescript();
    if may_write(env::var("ORCHARD_WRITE_TYPES").ok().as_deref()) {
        // Make Cargo notice source changes even when a checkout preserved old modification times.
        assert_eq!(
            option_env!("ORCHARD_TYPES_INPUT"),
            env::var("ORCHARD_TYPES_INPUT").ok().as_deref()
        );
        let file = env::var_os("ORCHARD_TYPES_OUTPUT").expect("Run pnpm --dir web contract");
        fs::File::create_new(&file)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), text);
    }
}

pub(crate) fn typescript() -> String {
    let cfg = Config::new().with_large_int("number");
    let mut all = [
        words(&cfg),
        sent(&cfg),
        received(&cfg),
        artifacts::all(&cfg),
        rollouts::written(&cfg),
    ]
    .concat();
    all.push(declared::<About>(&cfg));
    all.push(declared::<EditedStep>(&cfg));
    all.push(declared::<CheckCommand>(&cfg));
    all.push(declared::<AcceptBy>(&cfg));
    all.push(declared::<Again>(&cfg));
    all.push(declared::<Agent>(&cfg));
    all.push(declared::<Asks>(&cfg));
    all.push(declared::<Condition>(&cfg));
    all.push(declared::<InputLimit>(&cfg));
    all.push(declared::<InputValue>(&cfg));
    all.push(declared::<Wanted>(&cfg));
    all.push(declared::<HowToTry>(&cfg));
    all.push(declared::<ProjectIdentity>(&cfg));
    all.push(declared::<Chart>(&cfg));
    all.push(declared::<StartsShown>(&cfg));
    all.push(declared::<PaidByUse>(&cfg));
    all.push(declared::<AwaitedFlag>(&cfg));
    all.push(declared::<VersionOf>(&cfg));
    all.push(declared::<AcceptanceAction>(&cfg));
    all.push(declared::<AcceptanceFact>(&cfg));
    all.push(declared::<Sends>(&cfg));
    all.push(declared::<NotPassed>(&cfg));
    all.push(declared::<Becomes>(&cfg));
    all.push(declared::<ActsThen>(&cfg));
    all.push(declared::<SendingShown>(&cfg));
    all.sort();
    let all: Vec<_> = all.into_iter().map(|(_, text)| text).collect();
    let limits = [
        ("LONGEST_TITLE", LONGEST_TITLE),
        ("LONGEST_DESIGN", LONGEST_DESIGN),
        ("LONGEST_MESSAGE", LONGEST_MESSAGE),
    ];
    let limits = limits.map(|(name, most)| format!("export const {name} = {most};\n"));
    let note =
        "/** What the Host refuses is longer than this, by `length`. Say it before the tap. */";
    let for_lead = format!(
        "/** A Lead gets no more characters of all threads together. The oldest messages are missing then. */\n\
         export const LONGEST_FOR_LEAD = {};\n",
        limit::FOR_LEAD
    );
    let refusals = [("NOT_READ", NOT_READ), ("NOT_ANSWERED", NOT_ANSWERED)];
    let refusals = refusals.map(|(name, says)| format!("export const {name} = {says:?};\n"));
    let refusals = format!(
        "/** An agent that wants to end too early gets an answer that begins like this, and goes on. */\n{}",
        refusals.concat()
    );
    let (limits, all) = (limits.concat(), all.join("\n"));
    let known = known(&all);
    format!(
        "{TOP}\n{note}\n{limits}\n{for_lead}\n{refusals}\nexport const RUNS_EVERYWHERE = {RUNS_EVERYWHERE:?};\n\n{all}\n{known}"
    )
}

/// The page holds whole numbers exactly up to this one, 2^53 - 1.
const EXACT: u64 = (1 << 53) - 1;

/// Orchard, git or GitHub counts these, one step at a time. With a step in every microsecond that
/// takes 285 years.
const COUNTED: &str = "acceptUnder accepted added after approval asks attempt choice commits confirmation design draft drafts earlier ended everyHours \
    files finding generation gone had holdsUp id later leftRuns mark merged message more n newest news now number numbers of onlyHere onto openTasks \
    others override pace pause plan proposal publication pullRequest questions reading removed revision round rule run save setting \
    stayed steering takenBy tasks tries triesUsed unseen used version withdraw wording wordings working yes";

/// An agent can write any number here, so its contract has the bound.
const WRITTEN: &str = "line";

/// The program of an artifact type can say any number here. A reading with a larger one is refused, as
/// `contracts/artifact/answer.schema.json` has it.
const OUTSIDE: &str = "again atLeast atMost is step value was";

/// A conversation count fits in four bytes, including threads omitted from the reading.
/// The runner and the rule of the pace hold these in one or four bytes, and the store the last one in four. A design
/// with a larger `most` is refused. Review permission allows at most 10 starts and 3 rounds.
const SMALL: &str = "code conversationCount even left minutes most percent rounds starts";

/// The Host counts up to 12 changes with 12 steps each, even if every step reviews
/// and all three retries run (line::MOST, pack::MOST_STEPS and tries::MOST).
const APPROVAL: &str = "changes reviewers reviewRuns runs";

/// The Host counts only the checks and votes of one reading, at most 200 of each.
const REVIEW: &str = "failed stopped waiting running passed opposed approved";

/// Of a file that a worker attached. `evidence_file.rs` refuses a larger one before it is kept.
const SHOWN: &str = "height size width";

/// Sizes on the disk. `storage.rs` ends them at [`EXACT`].
const BYTES: &str = "bytes free reserve whole";

/// A moment in milliseconds, which the page sends. The Host refuses one that is more than a year away.
const MOMENT: &str = "until";

/// The same by this computer's clock, one higher at most for each session that began since. `door.rs` makes it.
const BEGAN: &str = "began";

/// A moment in milliseconds on the store's one clock, which never runs more than one step for each write
/// ahead of the time.
const CLOCK: &str = "since";

/// A new number that belongs in neither, such as one of bytes that a tool reports, needs a bound
/// where it comes in, or goes to the page as text.
#[test]
fn no_number_loses_digits_in_the_page() {
    let microseconds_in_a_year = 365 * 24 * 60 * 60 * 1_000_000;
    assert_eq!(EXACT / microseconds_in_a_year, 285);
    assert_eq!(
        EXACT / (microseconds_in_a_year / 1000),
        285_616,
        "years for a clock in milliseconds"
    );

    let types = typescript();
    let is_number = |of: &str| {
        let mut words = of.split(|c: char| !c.is_alphanumeric());
        words.any(|word| word == "number")
    };
    let lines = types.lines().map(str::trim);
    let fields = lines.filter(|line| !line.starts_with(['/', '*']) && !line.contains(": ["));
    let numbers: BTreeSet<_> = fields
        .filter_map(|line| line.split_once(": "))
        .filter(|(_, of)| is_number(of))
        .map(|(name, _)| name.trim_end_matches('?'))
        .collect();
    let outside = OUTSIDE.split_whitespace();
    let known = (COUNTED.split_whitespace())
        .chain(SMALL.split_whitespace())
        .chain(REVIEW.split_whitespace())
        .chain(APPROVAL.split_whitespace())
        .chain(SHOWN.split_whitespace())
        .chain(BYTES.split_whitespace())
        .chain([WRITTEN, MOMENT, CLOCK, BEGAN])
        .chain(outside)
        .collect();
    assert_eq!(numbers, known, "what keeps a new one below {EXACT}?");

    let contract = include_str!("../../../../contracts/worker-tools/finish_phase.schema.json");
    let contract: serde_json::Value = serde_json::from_str(contract).unwrap();
    let found = "/properties/findings/items/properties/place/properties/line/maximum";
    assert_eq!(contract.pointer(found), Some(&EXACT.into()));
    let answer = include_str!("../../../../contracts/artifact/answer.schema.json");
    let answer: serde_json::Value = serde_json::from_str(answer).unwrap();
    let value = "/oneOf/3/properties/reading/properties/fields/additionalProperties/maximum";
    assert_eq!(answer.pointer(value), Some(&EXACT.into()));
}
