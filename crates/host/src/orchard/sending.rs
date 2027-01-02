//! What a pull request for a finished task would send, everything that speaks against it, and the
//! two taps that send it. The runner does the sending. See decision 014.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
    fmt::Write as _,
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use orchard_core::{
    artifact::{Value, Values, shown as in_words},
    effective::{Effective, Place as At},
    loose_words::{Does, apart, in_text, in_title, seen},
    phase::Status,
    point::{Point, Stage},
};
use orchard_packs::{Acted, Create, Find};
use orchard_runner::{
    Commit, Found, Got, Held, Known as Arrives, OneCommit, Onto, Place, Programs, Request, Said,
    Sent, SignIn, Upstream, Words, author,
};
use orchard_store::{
    Arrived, CheckState, CheckView, Decided, FoundSending, GH, IN_LINE, LinkedSending, NewSending,
    OneChange, PhaseSummary, PhaseView, ProjectView, ResultView, RulesFor, SendingState,
    SendingView, Speaker, Stood, Tap, TaskView, There as Has, UpstreamView, Worked, within,
};
use tokio::{
    runtime::Handle,
    time::{Instant, sleep},
};

use super::{
    Orchard, Reply, SPACE,
    acting::operation,
    fault,
    fits::Sides,
    kinds::{self, AllKinds, Known},
    lock, may_create,
    merges::COMPARING,
    newer,
    owner::{Did, did, outdated, tap},
    review_text::named_place,
    runner,
    runs::now,
    show,
    upstream::Wants,
    who_may::{has_read, read_all},
};
use crate::guard::unless_cut_off;
use crate::types::{
    Becomes, FinishPullRequest, LeavePullRequest, NotPassed, Problem, PullRequest, Refusal,
    ResultDecision, SendPullRequest, SendingShown, Sends, SendsThen, StaysThere, Verdict,
    WishToSend,
};

/// Two windows can send the same change. A refusal or replay ends only its own attempt.
#[derive(Clone, Default)]
pub(super) struct Accepting(HashMap<String, usize>);

impl Accepting {
    pub(super) fn begin(&mut self, change: &str) {
        *self.0.entry(change.to_owned()).or_default() += 1;
    }

    pub(super) fn end(&mut self, change: &str) {
        let count = self.0.get_mut(change).expect("the attempt began");
        *count -= 1;
        if *count == 0 {
            self.0.remove(change);
        }
    }

    pub(super) fn contains(&self, change: &str) -> bool {
        self.0.contains_key(change)
    }
}

/// What Orchard writes below the words of somebody else, too.
pub(super) fn signed(credit: &str) -> String {
    format!("{credit}.\n")
}

/// How long something can still arrive after its answer was lost. GitHub ends its own work on a
/// question after ten seconds. A `gh` or a push that an ended Host left behind can wait for a
/// network much longer, so this is minutes and not seconds. The time of day can jump, so the Host
/// measures it by itself, and begins anew after a restart.
const SETTLES: Duration = Duration::from_secs(600);

/// GitHub takes no longer ones.
pub(super) const LONGEST_TITLE: usize = 256;
pub(super) const LONGEST_TEXT: usize = 65_536;

/// Where the owner's git keeps its settings.
const SETTINGS: [&str; 2] = ["HOME", "XDG_CONFIG_HOME"];

pub(super) fn blocked(why: impl Into<String>) -> Refusal {
    Refusal::new(Problem::Blocked, why)
}

const ALL: Has = Has {
    branch: Some(true),
    request: Some(true),
};

const OR_GH: &str = "GitHub's program gh can open it instead, if you choose that in the project's settings under \
                     “On GitHub” and look again at what would be sent.";

pub(super) fn place_of_kinds(host: &str, repository: &str) -> String {
    format!("{host}/{repository}")
}

/// Put together here, so that no answer from outside leads anybody elsewhere.
pub(super) fn address(host: &str, repository: &str, number: i64) -> String {
    format!("https://{host}/{repository}/pull/{number}")
}

/// Whose artifact a new pull request there becomes, and how that artifact type opens it, if it does.
pub(super) struct New {
    pub known: Arc<Known>,
    pub creates: Option<Effective>,
}

/// The one that the owner chose opens it, or the only artifact type that can, or `gh`. If the owner hid it at the
/// artifact type, nobody else does it by themselves: what they forbid there could be just that.
pub(super) fn becomes(all: &AllKinds, to: &UpstreamView) -> Reply<Option<New>> {
    let place = place_of_kinds(&to.host, &to.repository);
    let address = address(&to.host, &to.repository, 1);
    let new = |known: &Arc<Known>, creates| New {
        known: known.clone(),
        creates,
    };
    let knows = all.that_know(&address);
    match to.opens.as_deref() {
        Some(GH) => {}
        Some(kind) => {
            let known = all.usable(kind).map_err(|no| or_gh(&no.message))?;
            return Ok(Some(new(known, Some(opening(known, &place)?))));
        }
        None => {
            let mut can = knows
                .iter()
                .filter(|known| known.creates_in(&place).is_some());
            match (can.next(), can.next()) {
                (Some(one), None) => return Ok(Some(new(one, Some(opening(one, &place)?)))),
                (None, _) => {
                    let hidden = all.hides_create(&place, &address);
                    hidden.map_or(Ok(()), |why| Err(or_gh(&why)))?;
                }
                _ => {}
            }
        }
    }
    Ok(match &*knows {
        [one] => Some(new(one, None)),
        _ => None,
    })
}

fn or_gh(why: &str) -> Refusal {
    blocked(format!("{why} {OR_GH}"))
}

pub(super) fn current_request(task: &str, one: &orchard_store::ArtifactView) -> bool {
    one.kind == "orchard/pull-request" && one.why.is_none() && show::is_open_for(task, one)
}

pub(super) fn needs_merge(fields: &Values) -> bool {
    matches!(fields.get("merge"), Some(Value::Text(value)) if value == "ready")
        && !matches!(fields.get("checks"), Some(Value::Text(value)) if value == "failed" || value == "waiting")
        && !matches!(fields.get("changes_requested"), Some(Value::Number(n)) if *n > 0.)
        && ["draft", "in_queue", "auto_merge", "conflicts"]
            .iter()
            .all(|name| fields.get(*name) != Some(&Value::YesNo(true)))
}

/// How this artifact type opens one there now, or why it does not.
fn opening(known: &Known, place: &str) -> Reply<Effective> {
    known.opens_at(place).map_err(|why| or_gh(&why))
}

/// What the pull request is called. Its commit can have another first line.
pub(super) fn titled(what: &NewSending) -> &String {
    what.request_title.as_ref().unwrap_or(&what.title)
}

/// What is sent, as the artifact type gets it.
fn input_of(what: &NewSending) -> Values {
    Values::from([
        ("title".into(), Value::Text(titled(what).clone())),
        ("text".into(), Value::Text(what.text.clone())),
        ("draft".into(), Value::YesNo(what.draft)),
    ])
}

/// What an input is there, and whether the owner fixed that.
pub(super) fn begins<'a>(creates: Option<&'a Effective>, name: &str) -> Option<(&'a Value, bool)> {
    let creates = creates?;
    let mut fixed = creates.fixed.iter();
    let fixed = fixed.find(|(input, _)| input.name == name);
    let starts = creates.starts.get(name).map(|value| (value, false));
    fixed.map(|(_, value)| (value, true)).or(starts)
}

type Phase<'a> = (&'a str, &'a PhaseView, &'a ResultView);

/// Which yes of the owner a sending rests on.
#[derive(Clone, Copy)]
pub(super) enum Of<'a> {
    /// All of this change is accepted, or of the only one that the task has.
    Accepted(Option<&'a str>),
    /// As if they had accepted this result too.
    Accepting(&'a str),
    /// The approved design lets this result be a draft, whoever accepts it later.
    Draft(&'a str),
}

impl<'a> Of<'a> {
    pub(super) fn once(accepting: Option<&'a str>, change: Option<&'a str>) -> Self {
        accepting.map_or(Self::Accepted(change), Self::Accepting)
    }
}

// A designer can start at an older commit than the builder, or never start if the owner wrote
// the design. A retry must use the same base as the first send.
fn work_of(view: &OneChange) -> impl Iterator<Item = (&PhaseSummary, &PhaseView)> {
    view.summary
        .phases
        .iter()
        .zip(&view.phases)
        .filter(|(summary, phase)| summary.status != Status::LeftOut && !phase.designs)
}

/// A hand squash can leave no commit that identifies the lower work. Only the
/// owner's word for that result, still in force since the start, covers it.
fn began_on_word(view: &OneChange) -> bool {
    let Some(result) = view.below.as_ref().and_then(|line| line.result.as_ref()) else {
        return false;
    };
    let Some(at) = work_of(view).next().and_then(|(_, first)| first.base_since) else {
        return false;
    };
    view.summary
        .plan
        .words
        .iter()
        .rev()
        .filter(|word| {
            word.point == Point::Merged
                && &word.result == result
                && matches!(word.by, Speaker::Owner(_))
        })
        .take_while(|word| word.reached)
        .any(|word| word.at < at)
}

/// All the work of a change.
struct Span {
    /// Where it began.
    parent: Commit,
    files: Commit,
    /// It began on the work of another change of its task.
    on: On,
    /// How to recover if the accepted work below would go along after a hand squash.
    if_extra: Option<String>,
}

/// What `Span::parent` is, if a change stands on another one of its task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    /// A commit of the base branch.
    Base,
    /// The commit that a pull request of the other change got, by its number, and whether that is merged.
    /// What goes along is there already.
    Sent { number: i64, is_merged: bool },
}

impl On {
    /// What the pull request says about it. Orchard's own words.
    fn says(self) -> Option<String> {
        match self {
            Self::Sent {
                number,
                is_merged: false,
            } => Some(format!(
                "It stands on #{number}. Merge that one first. Until then this one shows its changes too."
            )),
            _ => None,
        }
    }
}

impl Span {
    /// Of a draft that went out already. The task can have other work since.
    fn of_draft(view: &OneChange, what: &NewSending) -> Reply<Self> {
        let first = work_of(view)
            .next()
            .and_then(|(_, phase)| phase.base.as_ref());
        let Some(parent) = first else {
            return Err(blocked(NO_START));
        };
        Ok(Self {
            parent: Commit::parse(parent)?,
            files: Commit::parse(&what.files)?,
            on: On::Base,
            if_extra: None,
        })
    }
}

const NO_START: &str = "Orchard does not know where this task started.";

/// A finished change of a task, as far as Orchard alone can tell.
struct Finished<'a> {
    span: Span,
    last: &'a ResultView,
    /// The phases with their results, and those of them that changed files.
    done: Vec<Phase<'a>>,
    worked: Vec<Phase<'a>>,
    /// The names of those that the owner went on without.
    without: Vec<&'a str>,
    /// How the checks stand on `files`.
    checks: &'a [CheckView],
}

impl<'a> Finished<'a> {
    fn of(view: &'a OneChange, of: Of<'_>) -> Reply<Self> {
        let plan = &view.summary.plan;
        if plan.stage == Stage::Dropped {
            return Err(blocked("This task was dropped. Take it up again first."));
        }
        if view.review.is_some() {
            return Err(blocked(
                "This task only reads what somebody else wrote, so nothing of it can be sent.",
            ));
        }
        let mut done = Vec::new();
        for (summary, phase) in work_of(view) {
            let result = summary.result.as_ref();
            let accepted = result.filter(|r| r.decision.as_ref().is_some_and(|d| d.accepted));
            let Some(result) = accepted else {
                return Err(blocked(format!(
                    "{} is not accepted yet. A pull request is for a {} whose phases are all \
                     accepted or left out.",
                    summary.name,
                    if view.of > 1 { "change" } else { "task" }
                )));
            };
            done.push((&*summary.name, phase, result));
        }
        let Some((_, first, _)) = done.first().copied() else {
            return Err(blocked("This task has no phases."));
        };
        let expected = match of {
            Of::Accepted(_) => view.line.result.as_deref(),
            Of::Accepting(result) | Of::Draft(result) => Some(result),
        };
        let Some((_, own, last)) = done
            .iter()
            .copied()
            .find(|(_, _, r)| !view.line.is_out && expected == Some(r.id.as_str()))
        else {
            return Err(outdated("What would be sent has changed."));
        };
        if plan.stage == Stage::Done || view.line.is_merged || plan.merged.contains(&last.id) {
            return Err(blocked(match view.of > 1 {
                true => "This change is merged already.",
                false => "This task is merged already.",
            }));
        }
        let Some(parent) = &first.base else {
            return Err(blocked(NO_START));
        };
        let worked = done.iter().copied();
        Ok(Self {
            span: Span {
                parent: Commit::parse(parent)?,
                files: Commit::parse(&last.commit)?,
                on: On::Base,
                if_extra: None,
            },
            last,
            worked: worked
                .filter(|(_, phase, result)| phase.base.as_ref() != Some(&result.commit))
                .collect(),
            done,
            without: show::without(&view.summary),
            checks: &own.checks,
        })
    }

    /// What the owner starts from. No word in it does anything on GitHub.
    fn text(&self, outcome: &str, made: &[Vec<Worked>], credit: &str) -> String {
        let mut text = format!("{}\n\n", outcome.trim());
        for ((name, _, result), made) in self.worked.iter().zip(made) {
            if self.worked.len() > 1 {
                let _ = writeln!(text, "## {name}\n");
            }
            // The last one may only tell what it changed in the work of those before it.
            let before = made.iter().filter(|w| w.generation != result.generation);
            let before: Vec<_> = before.filter_map(|w| w.summary.as_deref()).collect();
            if before.is_empty() {
                let _ = writeln!(text, "{}\n", result.summary.trim());
                continue;
            }
            text += "**In steps, the oldest first.** A later one can change what an earlier one says.\n\n";
            for summary in before.into_iter().chain([&*result.summary]) {
                let _ = writeln!(text, "- {}", summary.trim().replace('\n', "\n  "));
            }
            text += "\n";
        }
        // A phase that changed no file can still know what is missing.
        let mut told = BTreeSet::new();
        let gaps = self.done.iter().flat_map(|(_, _, result)| {
            // The owner accepted this review with what it found.
            let found = result.findings.iter().map(|one| match &one.place {
                None => one.text.clone(),
                Some((file, line)) => format!("{}: {}", named_place(file, *line), one.text),
            });
            found.chain(result.gaps.iter().cloned())
        });
        let gaps: Vec<_> = gaps.filter(|gap| told.insert(gap.clone())).collect();
        if !gaps.is_empty() {
            text += "**What is missing**\n\n";
            for gap in gaps {
                let _ = writeln!(text, "- {}", gap.trim().replace('\n', "\n  "));
            }
            text += "\n";
        }
        let tested = self.done.iter().filter_map(|(_, _, result)| {
            let note = result.decision.as_ref()?.note.trim();
            (!note.is_empty()).then_some(note)
        });
        for (n, note) in tested.enumerate() {
            if n == 0 {
                text += "**What the owner tested**\n\n";
            }
            let _ = writeln!(text, "{note}\n");
        }
        self.facts(&mut text);
        apart(&(text + &signed(credit)))
    }

    /// The same without a word of an agent, for one that the owner does not read before it is opened.
    fn plain(&self, outcome: &str, credit: &str, is_draft: bool) -> String {
        let mut text = format!("{}\n\n", outcome.trim());
        if self.worked.len() > 1 {
            text += "**Done in these phases**\n\n";
            for (name, ..) in &self.worked {
                let _ = writeln!(text, "- {name}");
            }
            text += "\n";
        }
        match is_draft {
            true => text += DRAFT_SAYS,
            false => self.facts(&mut text),
        }
        apart(&(text + &signed(credit)))
    }

    /// What Orchard itself knows of it.
    fn facts(&self, text: &mut String) {
        let checks = self.checks;
        if !self.without.is_empty() {
            let _ = writeln!(
                text,
                "**Not done:** {}. The owner went on without {}.\n",
                self.without.join(", "),
                if self.without.len() > 1 { "them" } else { "it" },
            );
        }
        if checks.is_empty() {
            *text += "No checks ran.\n\n";
        } else {
            *text += "**Checks when it was accepted**\n\n";
            for check in checks {
                let _ = writeln!(text, "- {}: {}", check.name, said(check.state));
            }
            *text += "\n";
        }
    }
}

/// This stays there when the work is accepted later, so it says when it was so.
const DRAFT_SAYS: &str = "**Orchard opened this as a draft before anybody accepted the work.** Its checks and \
                          its reviews can still change it.\n\n";

fn said(state: CheckState) -> &'static str {
    match state {
        CheckState::Pass => "passed",
        CheckState::Fail => "failed",
        CheckState::Waiting | CheckState::Skipped => "did not run",
        CheckState::Running | CheckState::Cancelled => "did not finish",
        CheckState::Unknown => "nobody knows",
    }
}

/// On one line, because it becomes the first one of the commit.
pub(super) fn one_line(title: &str) -> String {
    let words = title.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// What the first line of a later commit starts from: how the first worker since the last sending
/// began its summary, because those after it often tell only of a repair. The owner reads and
/// changes it before it is sent, and a word that would do something on GitHub is never proposed.
fn later_line(title: &str, finished: &Finished<'_>, made: &[Vec<Worked>]) -> String {
    let before = made.iter().flatten().filter_map(|w| w.summary.as_deref());
    let last = finished.worked.iter().map(|(.., result)| &*result.summary);
    let line = before.chain(last).find_map(short_line);
    let line = line.filter(|line| title_problem(line).is_none());
    line.unwrap_or_else(|| later(title))
}

fn later(title: &str) -> String {
    format!("{title}: later changes")
}

/// The first sentence of a text, as one line that git and GitHub show whole.
fn short_line(text: &str) -> Option<String> {
    const LONGEST: usize = 72;
    let text = apart(&seen(text));
    let line = text.lines().map(one_line).find(|line| !line.is_empty())?;
    // The sign of a heading, a list or a quote, but not the stars around a word.
    let line = match line.split_once(' ') {
        Some((sign, rest)) if sign.chars().all(|c| "#-*>".contains(c)) => rest,
        _ => &line,
    };
    let line = line.split(". ").next()?.trim_end_matches(['.', ':']);
    if line.chars().count() <= LONGEST {
        return Some(line.to_owned()).filter(|line| !line.is_empty());
    }
    let start: String = line.chars().take(LONGEST - 1).collect();
    let whole = start.rsplit_once(' ').map_or(&*start, |(words, _)| words);
    Some(format!("{whole}…"))
}

/// Whether the owner read all of this. What ended since and could have happened by itself is no change.
fn is_same(shown: &Sends, now: &Sends) -> bool {
    let (mut shown, now) = (shown.clone(), now);
    if let (Some(was), Some(is)) = (&mut shown.becomes, &now.becomes)
        && has_read(Some(&was.by_itself), &is.by_itself)
    {
        was.by_itself.clone_from(&is.by_itself);
    }
    shown == *now
}

/// Why this title cannot be sent. It becomes the message of a commit, where every word counts.
pub(super) fn title_problem(title: &str) -> Option<String> {
    if title.is_empty() || title != one_line(title) {
        return Some("The title has to be one line of plain text.".into());
    }
    if seen(title) != title {
        return Some(
            "The title has signs that nobody can see, and they can make it read as something else. \
             Take them out."
                .into(),
        );
    }
    let (word, does) = in_title(title)?;
    let does = would(does);
    Some(format!(
        "The title says \"{word}\", and GitHub {does}. Write it in another way."
    ))
}

fn would(does: Does) -> &'static str {
    match does {
        Does::Closes => "would close that issue",
        Does::Calls => "would call them",
        Does::Names => "would name somebody as an author",
        Does::SkipsChecks | Does::Hides => "would leave out the project's checks",
    }
}

/// Orchard takes no words of the owner apart, so the page has to say what they do.
fn text_does(text: &str) -> Option<String> {
    const MOST: usize = 5;
    let all = in_text(text);
    let more = all.len().saturating_sub(MOST);
    let more = (more > 0).then(|| format!("and {more} more would do something too"));
    let each = all.iter().take(MOST);
    let each = each.map(|(word, does)| format!("“{}” {}", one_line(word), would(*does)));
    let each: Vec<_> = each.chain(more).collect();
    (!each.is_empty()).then(|| format!("On GitHub, {}.", each.join(", ")))
}

pub(super) fn named(project: &ProjectView) -> Reply<&UpstreamView> {
    (project.upstream.as_ref()).ok_or_else(|| {
        blocked("This project has no place on GitHub yet. Name one in its settings.")
    })
}

pub(super) fn opened(one: orchard_runner::Opened) -> SendingState {
    SendingState::Opened {
        number: i64::try_from(one.number).unwrap_or(i64::MAX),
        as_sent: one.as_sent,
        draft: one.draft,
        stood: match one.stood {
            orchard_runner::Stood::Open => Stood::Open,
            orchard_runner::Stood::Closed => Stood::Closed,
            orchard_runner::Stood::Merged => Stood::Merged,
        },
        merged_as: one.merged_as.map(|commit| commit.as_str().into()),
        by_us: one.by_us,
        created: one.created,
    }
}

pub(super) fn new_sending(
    sends: &Sends,
    (title, request_title): (String, Option<String>),
    text: String,
    draft: bool,
) -> NewSending {
    let becomes = sends.becomes.clone();
    NewSending {
        result: sends.result_id.clone(),
        host: sends.host.clone(),
        repository: sends.repository.clone(),
        public: sends.public,
        internal: sends.internal,
        base: sends.base.clone(),
        branch: sends.branch.clone(),
        parent: sends.parent.clone(),
        author: sends.author.clone(),
        credit: sends.credit.clone(),
        title,
        request_title,
        text,
        files: String::new(),
        at: now() / 1000,
        commit: String::new(),
        onto: sends.onto,
        joined: sends.joined.clone(),
        stands_on: sends.stands_on.clone(),
        draft,
        chose: None,
        opens: (becomes.as_ref().filter(|one| one.opens)).map(|one| one.kind_id.clone()),
        shown: becomes.as_ref().and_then(|one| one.shown.clone()),
        confirms: becomes.map(|one| one.kind_id),
        operation: operation(),
    }
}

/// Whose name git would write in the owner's own folder.
pub(super) async fn author_of(project: &ProjectView) -> Reply<String> {
    let git = PathBuf::from(&project.git);
    let env = SETTINGS.iter();
    let env = env.filter_map(|name| Some(((*name).to_owned(), env::var(name).ok()?)));
    let env: Vec<_> = env.collect();
    runner(move || author(&git, &env)).await
}

/// Where the owner sent it, and who opens it there.
pub(super) fn went_to(what: &NewSending) -> UpstreamView {
    UpstreamView {
        host: what.host.clone(),
        repository: what.repository.clone(),
        branch: what.base.clone(),
        opens: what.chose.clone(),
    }
}

fn is_open(state: &SendingState) -> bool {
    matches!(
        state,
        SendingState::Opened {
            stood: Stood::Open,
            ..
        }
    )
}

fn in_minutes(left: Duration) -> String {
    match left.as_secs().div_ceil(60) {
        0 | 1 => "1 minute".into(),
        left => format!("{left} minutes"),
    }
}

fn half(why: String) -> SendingState {
    let seen = String::new();
    SendingState::Half { why, seen }
}

fn before(there: Has) -> Got {
    let known = |known| match known {
        Some(true) => Arrives::Yes,
        Some(false) => Arrives::No,
        None => Arrives::Maybe,
    };
    Got {
        branch: known(there.branch),
        request: known(there.request),
    }
}

fn stored(got: Got) -> Has {
    let known = |known| match known {
        Arrives::Yes => Some(true),
        Arrives::No => Some(false),
        Arrives::Maybe => None,
    };
    Has {
        branch: known(got.branch),
        request: known(got.request),
    }
}

/// A pull request that can be sent now.
pub(super) struct Ready {
    /// The head that the work includes, even when it came in with the base branch.
    pub stands_on: Option<String>,
    pub shown: PullRequest,
    pub files: Commit,
    pub chose: Option<String>,
    pub creates: Option<Effective>,
    /// What it starts from without a word of an agent. What the owner chose for the place comes first.
    pub title: String,
    pub plain: String,
    /// The changed files that GitHub can run, also those that are gone.
    pub programs: Vec<String>,
}

/// Waiting for a draft needs no tap. A closed pull request needs the owner and no further tries.
pub(super) fn waits_for_below(view: &OneChange) -> Result<bool, String> {
    let Some(below) = view.below.as_ref().filter(|one| !one.merge_settled) else {
        return Ok(false);
    };
    let state = below.sending.as_ref().map(|one| &one.state);
    match state {
        Some(SendingState::Opened {
            number,
            stood: Stood::Closed,
            ..
        }) => {
            let title = below.title.as_deref().unwrap_or("the change below");
            Err(format!(
                "This stands on “{title}”, and pull request #{number} of that one was closed. Open it again at GitHub, or change the design."
            ))
        }
        Some(SendingState::Opened { .. }) => Ok(false),
        _ => Ok(true),
    }
}

/// Of several changes of a task, one that is not there.
fn other_change(view: &TaskView) -> Refusal {
    let names = view.named().filter_map(|one| one.title.as_deref());
    let names: Vec<_> = names.collect();
    outdated(&format!(
        "This task has several changes, and this names none of them: {}.",
        names.join(", ")
    ))
}

/// What a pull request says that it is for. That of one change says of which task it is a part.
fn says_what(view: &OneChange) -> String {
    match view.of > 1 {
        true => format!(
            "One of {} changes of “{}”.\n\n{}",
            view.of,
            one_line(&seen(&view.summary.title)),
            view.outcome.trim()
        ),
        false => view.outcome.clone(),
    }
}

/// The place of a project, as it is now.
struct There<'a> {
    upstream: &'a UpstreamView,
    place: Upstream,
    sign_in: SignIn,
    said: Place,
    base: Commit,
    /// When that was read.
    read_at: i64,
    /// The commit goes on top of this one.
    parent: Commit,
    /// The start of the task, if the base branch came into the work after `parent`. GitHub has to
    /// know that.
    joined: Option<Commit>,
    /// Nobody can tell whether `base` still has all that was merged of this task.
    merged_unsure: bool,
    conflicts: Option<Vec<String>>,
    programs: Programs,
}

/// The one that was opened for this task before, as it stands now.
struct Earlier<'a> {
    id: &'a str,
    number: i64,
    what: &'a NewSending,
    accepted: Option<&'a str>,
    named: Option<&'a String>,
    artifact: Option<&'a String>,
    as_sent: bool,
    /// As it is now.
    draft: bool,
    stood: Stood,
    says: Words,
}

/// Where the work of `one` began. Another one can be below it, and that one's work is in it too.
fn began<'a>(all: &'a [Arrived], one: &'a NewSending) -> &'a str {
    if let Some(joined) = &one.joined {
        return joined;
    }
    let below = all.iter().find(|below| below.what.commit == one.parent);
    below.map_or(&one.parent, |below| began(all, &below.what))
}

/// What pull requests of a task got, the newest first, as git needs it.
pub(super) fn sent_before(all: &[Arrived]) -> Reply<Vec<Sent>> {
    let sent = all.iter().map(|one| {
        Ok(Sent {
            began: Commit::parse(began(all, &one.what))?,
            commit: Commit::parse(&one.what.commit)?,
            merged_as: one.merged_as.as_deref().map(Commit::parse).transpose()?,
        })
    });
    sent.collect()
}

impl Earlier<'_> {
    fn became(&self) -> &'static str {
        match self.stood {
            Stood::Open => "opened",
            Stood::Closed => "closed",
            Stood::Merged => "merged",
        }
    }

    /// Why nothing goes onto it that nobody accepted yet.
    fn takes_no_draft(&self) -> Option<String> {
        let Self { number, .. } = self;
        let why = match self.stood {
            Stood::Open if self.draft => return None,
            Stood::Open => "is no draft any more",
            Stood::Closed => "was closed",
            Stood::Merged => "was merged",
        };
        Some(format!(
            "Pull request #{number} {why}, so nothing more goes there before you accept it."
        ))
    }

    /// Why nothing can be sent after it.
    fn speaks_against(&self, result: &str, to: &UpstreamView) -> Option<String> {
        let Self { number, what, .. } = self;
        let (branch, repository) = (&what.branch, &what.repository);
        // A draft can be sent before there is an accepted result.
        let same = self.accepted == Some(result) || what.result == result;
        let same_place =
            (&what.host, repository, &what.base) == (&to.host, &to.repository, &to.branch);
        Some(match self.stood {
            Stood::Open if same => {
                format!("Pull request #{number} was opened for this result already.")
            }
            Stood::Merged if same && !self.as_sent => format!(
                "Pull request #{number} was merged after its branch changed. Check whether your work is in {}.",
                what.base
            ),
            Stood::Merged if same => format!(
                "Pull request #{number} was merged with this result, so there is nothing to send. \
                 If Orchard does not find your work in {}, say it by hand.",
                what.base
            ),
            Stood::Open if !self.as_sent => format!(
                "Somebody changed the branch {branch} at {repository}, for example with “Update \
                 branch”. This result does not have that, so Orchard sends nothing there. Close \
                 pull request #{number} at GitHub. Then Orchard can open a new one."
            ),
            Stood::Open if !same_place => format!(
                "Pull request #{number} at {repository} for {} is still open, and this project's \
                 work goes to {} at {} now. Merge or close it at GitHub first.",
                what.base, to.branch, to.repository
            ),
            _ => return None,
        })
    }
}

fn is_base(project: &ProjectView, branch: &str) -> bool {
    let theirs = project.upstream.as_ref();
    project.base == branch || theirs.is_some_and(|one| one.branch == branch)
}

impl Orchard {
    pub(super) async fn would_send(
        &self,
        task: &str,
        accepting: Option<&str>,
        change: Option<&str>,
    ) -> Reply<PullRequest> {
        let of = Of::once(accepting, change);
        Ok(self.ready_to_send(task, of).await?.shown)
    }

    /// The change that this is about, as it is once the owner accepted this result too.
    async fn view_once(&self, task: &str, of: Of<'_>) -> Reply<OneChange> {
        let mut view = self.task_view(task).await?;
        let result = match of {
            Of::Accepted(change) => return view.change(change).ok_or_else(|| other_change(&view)),
            Of::Accepting(result) | Of::Draft(result) => result,
        };
        let place = view.summary.phases.iter().position(|phase| {
            let own = phase.result.as_ref();
            let is_open = phase.status == Status::Result;
            let is_done = matches!(of, Of::Draft(_)) && phase.status == Status::Done;
            (is_open || is_done) && own.is_some_and(|own| own.id == result)
        });
        let Some(place) = place else {
            return Err(outdated("This result does not wait for you any more."));
        };
        if let Of::Draft(_) = of {
            // Those after it only read, and nothing of them is in what is sent.
            view.summary.phases.truncate(place + 1);
            view.phases.truncate(place + 1);
        }
        let phase = &mut view.summary.phases[place];
        phase.status = Status::Done;
        if let Some(own) = &mut phase.result {
            own.decision = Some(Decided {
                receipt: None,
                accepted: true,
                by: String::new(),
                at: String::new(),
                note: String::new(),
                lead_said: None,
                by_checks: false,
                not_run: None,
                despite_checks: false,
                rested_on: None,
            });
        }
        if view.summary.plan.stage == Stage::Open {
            view.summary.plan.stage = Stage::OnItsWay;
        }
        let change = view.change_of_result(result);
        change.ok_or_else(|| other_change(&view))
    }

    /// Everything that has to be so before anything is sent, for the first tap and for Finish.
    /// `opened` is all that pull requests of this task got, and `onto` what the open one has. Ask
    /// about that first: the base branch is read after it, so it has whatever was merged by then.
    async fn there<'a>(
        &self,
        project: &'a ProjectView,
        span: &Span,
        opened: &[Arrived],
        onto: Option<&Commit>,
    ) -> Reply<There<'a>> {
        let upstream = named(project)?;
        let place = self.place_of(upstream)?;
        let Some(sign_in) = self.sign_in_for(&upstream.host) else {
            return Err(blocked(
                "GitHub's program gh is not installed, so Orchard has no sign-in to send with.",
            ));
        };
        let (gh, of) = (sign_in.clone(), place.clone());
        let said = runner(move || gh.look_at(&of)).await?;
        let base = self.newest(project, upstream).await?;
        let read_at = self.asked(project).read_at.unwrap_or_else(now);
        let from = self.goes_on_from(project, upstream, span, &base, opened);
        let (from, merged_unsure) = from.await?;
        let parent = onto.unwrap_or(&from).clone();
        let copy = self.copy_of(&project.id).await?;
        let (start, below) = (span.parent.clone(), parent.clone());
        let to = span.files.clone();
        let (joined, programs) = runner(move || {
            let joined = (!copy.is_ancestor(&start, &below)?).then_some(start);
            let programs = copy.programs(joined.as_ref().unwrap_or(&below), &to)?;
            Ok((joined, programs))
        })
        .await?;
        let way = (&from, &parent);
        let came = joined.as_ref().filter(|_| onto.is_some());
        let conflicts = self.may_go_there(project, upstream, span, &base, way, came);
        let conflicts = conflicts.await?;
        let changed = [&programs.run[..], &programs.removed].concat();
        if !changed.is_empty() && said.takes_workflows == Some(false) {
            return Err(blocked(format!(
                "This task changed {}, and GitHub takes such files only from a sign-in that may \
                 change workflows. Yours in gh may not. To allow it, run gh auth refresh \
                 --hostname {} --scopes workflow in a terminal.",
                changed.join(", "),
                upstream.host
            )));
        }
        Ok(There {
            upstream,
            place,
            sign_in,
            said,
            base,
            read_at,
            parent,
            joined,
            merged_unsure,
            conflicts,
            programs,
        })
    }

    pub(super) async fn ready_to_send(&self, task: &str, of: Of<'_>) -> Reply<Ready> {
        let is_draft = matches!(of, Of::Draft(_));
        let mut view = self.view_once(task, of).await?;
        // Nothing outside is asked for an archived one.
        let project = self.project_view(&view.summary.project).await?;
        if let Some(one) = &view.line.sending
            && let SendingState::Half { .. } = one.state
        {
            // It can be there after all. Then nothing takes its place.
            self.look_at_sending(&view.summary.project, one).await?;
            view = self.view_once(task, of).await?;
        }
        let instead = view.line.sending.as_ref().map(show::sending);
        if let Some(one) = &view.line.sending {
            match one.state {
                SendingState::Half { .. } if one.there.request.is_none() => {
                    let left = in_minutes(self.can_arrive_for(one));
                    return Err(blocked(match one.what.onto {
                        Some(number) => format!(
                            "What you sent can still arrive in pull request #{number}. Finish it, \
                             or send it anew in {left}."
                        ),
                        None => format!(
                            "The pull request from before can still arrive, and a new one would be \
                             a second one. Finish it, or send it anew in {left}."
                        ),
                    }));
                }
                SendingState::Half { .. } | SendingState::Opened { .. } => {}
                SendingState::Sending => {
                    return Err(blocked("Orchard is sending this task's work right now."));
                }
            }
        }
        let to = named(&project)?;
        let mut finished = Finished::of(&view, of)?;
        let stands_on = self
            .goes_on_top(&view, &project, &mut finished.span)
            .await?;
        let earlier = match &view.line.sending {
            Some(one) => self.opened_before(one).await?,
            None => None,
        };
        let against = earlier.as_ref();
        let against = against.and_then(|one| one.speaks_against(&finished.last.id, to));
        if let Some(why) = against {
            return Err(blocked(why));
        }
        let takes_no_draft = earlier.as_ref().filter(|_| is_draft);
        if let Some(why) = takes_no_draft.and_then(Earlier::takes_no_draft) {
            return Err(blocked(why));
        }
        if let Some(one) = earlier.as_ref().filter(|one| one.stood != Stood::Open) {
            let here = (&*to.host, &*to.repository);
            if let Some(why) = self.older_is_open(one.id, None, here).await? {
                return Err(blocked(why));
            }
        }
        let (onto, over) = match earlier {
            Some(one) if one.stood == Stood::Open => (Some(one), None),
            over => (None, over),
        };
        let opened = self.store.opened_so_far(SPACE, &view.line.id).await?;
        let open = onto
            .as_ref()
            .map(|one| Commit::parse(&one.what.commit))
            .transpose()?;
        let there = self.there(&project, &finished.span, &opened, open.as_ref());
        let there = there.await?;
        let There {
            upstream,
            parent,
            joined,
            place,
            sign_in,
            ..
        } = &there;
        let copy = self.copy_of(&project.id).await?;
        let author = author_of(&project).await?;

        let branch = match &onto {
            Some(one) => one.what.branch.clone(),
            None => {
                // A name that one had is not used again, also if it is free. Otherwise the older
                // one would be found instead.
                let used = |name: &str| {
                    let mut all = opened.iter();
                    all.any(|Arrived { what, .. }| {
                        what.repository == upstream.repository && what.branch == name
                    })
                };
                let own = show::change_branch(&view.summary, &view.line.id);
                let other = show::other_name(&own, &finished.last.id);
                let mut names = vec![own.clone(), other.clone()];
                if !opened.is_empty() {
                    names.push(format!("{other}-{}", opened.len() + 1));
                }
                let (at, asked, sign_in) = (place.clone(), copy.clone(), sign_in.clone());
                let wanted = names.clone();
                let taken = runner(move || {
                    let names: Vec<_> = wanted.iter().map(String::as_str).collect();
                    asked.taken(&at, Some(&sign_in), &names)
                });
                let mut free = names.into_iter().zip(taken.await?);
                let free = free.find(|(name, taken)| !taken && !used(name));
                let Some((name, _)) = free else {
                    return Err(blocked(format!(
                        "{} has branches that leave no room for {own} and for {other}. \
                         Remove one of them there, or give it another name.",
                        upstream.repository
                    )));
                };
                name
            }
        };

        let new = (&*upstream.host, &*upstream.repository, &*branch);
        let leaves = view.line.sending.as_ref().map(|old| old.leaves(new));
        let leaves = show::left(&leaves.unwrap_or_default());
        let new = match &onto {
            Some(_) => None,
            None => becomes(&self.all_kinds().await?, upstream)?,
        };
        let becomes = match (&onto, &new) {
            (Some(one), _) => (self.counts_for(&view, one.what, one.named, one.artifact)).await?,
            (None, Some(New { known, creates })) => {
                let place = place_of_kinds(&upstream.host, &upstream.repository);
                Some(Becomes {
                    kind_id: known.kind.name.clone(),
                    title: known.kind.title.clone(),
                    opens: creates.is_some(),
                    shown: creates.as_ref().map(|one| known.shown(one)),
                    by_itself: (self.acts_then(
                        known,
                        vec![At::At(&place)],
                        RulesFor::Task(task, None),
                    ))
                    .await?,
                })
            }
            (None, None) => None,
        };
        let create = new.as_ref().and_then(|New { known, creates }| {
            let all = kinds::actions(known, creates.iter().cloned().collect());
            all.into_iter().next()
        });
        let creates = new.and_then(|one| one.creates);
        let to = finished.span.files.clone();
        let changes = self.compare(
            copy,
            finished.last.commit.clone(),
            joined.as_ref().unwrap_or(parent).as_str().into(),
            move |_| Ok(Some(to)),
        );
        let changes = changes.await?;

        // Who worked on what is below it already is named there.
        let mut below = opened.iter().map(|one| &one.what);
        let below = below.find(|one| one.commit == parent.as_str());
        let made = (self.made_by(&finished, below.map(|one| &*one.files))).await?;
        let credit = format!("Made with Orchard by {}", self.who_worked(&made).await?);
        // What they wrote for the one before is still theirs, as long as it is about the same. Of one that
        // a right of theirs sent they wrote nothing.
        let before = view
            .line
            .sending
            .as_ref()
            .filter(|old| old.allowed.is_none());
        let before = before
            .map(|old| &old.what)
            .filter(|old| old.result == finished.last.id && old.onto.is_some() == onto.is_some());
        let outcome = says_what(&view);
        let plain = match onto {
            // What is open keeps its text.
            Some(_) => String::new(),
            None => {
                let plain = finished.plain(&outcome, &credit, is_draft);
                let first = finished.span.on.says();
                first.map_or(plain.clone(), |says| format!("{says}\n\n{plain}"))
            }
        };
        let title = one_line(&seen(show::change_title(&view.summary, &view.line.id)));
        let (title, mut text) = match (before, &onto) {
            (Some(old), _) => (old.title.clone(), old.text.clone()),
            // Nobody reads the words of an agent before a draft goes out.
            (None, Some(_)) if is_draft => (later(&title), String::new()),
            // The two commits stand below each other there.
            (None, Some(_)) => (later_line(&title, &finished, &made), String::new()),
            (None, None) => (title, finished.text(&outcome, &made, &credit)),
        };
        let begins = |name| begins(creates.as_ref(), name);
        let title = match begins("title") {
            Some((Value::Text(own), fixed)) if fixed || before.is_none() => own.clone(),
            _ => title,
        };
        let is_fixed = match begins("text") {
            Some((Value::Text(own), fixed)) if fixed || before.is_none() => {
                text.clone_from(own);
                fixed
            }
            _ => false,
        };
        let over = over.filter(|_| !is_fixed);
        let over = over.filter(|one| one.what.repository == upstream.repository);
        let mut first = Vec::new();
        if let Some(one) = &over {
            let (number, became) = (one.number, one.became());
            first.push(format!("It comes after #{number}, which was {became}."));
        }
        first.extend(finished.span.on.says().filter(|_| !is_fixed));
        let after = |text: String| {
            let new = first.iter().rev().filter(|says| !text.contains(*says));
            new.fold(text.clone(), |text, says| format!("{says}\n\n{text}"))
        };
        let own = Words {
            title: title.clone(),
            text: after(text),
        };
        let own_draft = matches!(begins("draft"), Some((Value::YesNo(true), _)));
        let files = finished.span.files.as_str();
        let wish = match of {
            Of::Accepted(_) => self.wish_to_send(&view, &project, None).await?,
            Of::Accepting(_) => self.wish_to_send(&view, &project, Some(files)).await?,
            Of::Draft(_) => None,
        };
        let mut words = own.clone();
        let (mut draft, mut gave) = (own_draft, Vec::new());
        // Words of the owner stay, and what is open already keeps its text.
        let input = wish.iter().filter(|_| before.is_none());
        for (name, value) in input.flat_map(|wish| &wish.input) {
            match (&**name, value) {
                ("title", Value::Text(theirs)) => words.title.clone_from(theirs),
                ("text", Value::Text(theirs)) if onto.is_none() => {
                    words.text = after(format!("{theirs}\n\n{}", signed(&credit)));
                }
                ("draft", Value::YesNo(theirs)) if onto.is_none() => draft = *theirs,
                _ => continue,
            }
            gave.push(name.clone());
        }
        let Words { title, text } = words;
        let wish = wish.map(|wish| WishToSend {
            id: wish.id,
            by: may_create::by(wish.by),
            gave,
            why: Some(wish.why).filter(|why| !why.is_empty()),
            problem: Some(wish.problem).filter(|why| !why.is_empty()),
            own_title: own.title.clone(),
            own_text: own.text,
            own_draft,
        });
        self.still_the_same(&view, &project, of).await?;
        let Programs { run, removed } = there.programs.clone();
        let programs = [&run[..], &removed].concat();
        let unsure = !programs.is_empty() && there.said.takes_workflows.is_none();
        let chose = upstream.opens.clone();
        let shown = PullRequest {
            sends: Sends {
                result_id: finished.last.id.clone(),
                host: upstream.host.clone(),
                repository: upstream.repository.clone(),
                public: there.said.public,
                internal: there.said.internal,
                base: upstream.branch.clone(),
                branch,
                parent: parent.as_str().into(),
                author,
                programs: run,
                not_passed: (finished.checks.iter())
                    .filter(|check| check.state != CheckState::Pass)
                    .map(|check| NotPassed {
                        name: check.name.clone(),
                        state: show::check_state(check.state),
                    })
                    .collect(),
                credit: credit.clone(),
                onto: onto.as_ref().map(|one| one.number),
                joined: joined.as_ref().map(|one| one.as_str().into()),
                stands_on: (finished.span.on != On::Base)
                    .then(|| finished.span.parent.as_str().into()),
                becomes,
            },
            base_commit: there.base.as_str().into(),
            base_read_at: show::moment(there.read_at),
            conflicts: there.conflicts,
            changes,
            programs_unsure: unsure.then_some(true),
            merged_unsure: there.merged_unsure.then_some(true),
            text_does: text_does(&text),
            text,
            stays: onto.as_ref().map(|one| StaysThere {
                title: one.says.title.clone(),
                text: one.says.text.clone(),
            }),
            draft: draft.then_some(true),
            create,
            title_problem: title_problem(&title),
            title,
            wish,
            instead,
            leaves,
        };
        Ok(Ready {
            stands_on,
            title: own.title,
            plain,
            programs,
            shown,
            files: finished.span.files,
            chose,
            creates,
        })
    }

    /// Which choices of the owner count for what was sent as soon as it is there, if any do.
    pub(super) async fn counts_for(
        &self,
        view: &TaskView,
        what: &NewSending,
        named: Option<&String>,
        artifact: Option<&String>,
    ) -> Reply<Option<Becomes>> {
        let kind = match artifact {
            None => named.cloned(),
            Some(id) => {
                let links = self.store.news_of_task(SPACE, &view.summary.id).await?;
                let mut links = links.iter().map(|news| &news.link);
                match links.any(|link| link.artifact == *id && link.confirmed) {
                    true => (self.store.artifact(SPACE, id).await?).map(|one| one.artifact.kind),
                    false => None,
                }
            }
        };
        let all = self.all_kinds().await?;
        let Some(known) = kind.and_then(|kind| all.named(&kind)) else {
            return Ok(None);
        };
        let place = place_of_kinds(&what.host, &what.repository);
        let task = &*view.summary.id;
        let there = match artifact {
            Some(id) => self
                .store
                .artifact(SPACE, id)
                .await?
                .map(|there| there.artifact),
            None => None,
        };
        let by_itself = match &there {
            // Nothing acts at a draft, and the yes after it names what does then.
            None if what.draft => vec![],
            Some(there) if known.names_later(there) => vec![],
            None => {
                (self.acts_then(known, vec![At::At(&place)], RulesFor::Task(task, None))).await?
            }
            Some(there) => {
                let at = RulesFor::Task(task, Some(&there.id));
                (self.acts_then(known, known.places(&there.place), at)).await?
            }
        };
        Ok(Some(Becomes {
            kind_id: known.kind.name.clone(),
            title: known.kind.title.clone(),
            opens: false,
            shown: None,
            by_itself,
        }))
    }

    /// The owner sends what was on screen. The answer comes before anything has left.
    pub(super) async fn send(&self, owner: &str, task: &str, send: SendPullRequest) -> Reply<()> {
        let (request, instead) = (send.request_id.clone(), send.instead.clone());
        let result = send.sends.result_id.clone();
        let done = async {
            let new = self.prepare(owner, task, &send, None).await?;
            self.record(owner, task, send, new).await
        };
        let done = done.await;
        self.unless_sent_meanwhile(
            tap(owner, &request),
            task,
            Some(&result),
            instead.as_ref(),
            done,
        )
        .await
    }

    /// Whatever stopped this tap says little once another one sent the work of this task. `shown` is
    /// the one that was on screen, if there was any.
    async fn unless_sent_meanwhile(
        &self,
        tap: Tap<'_>,
        task: &str,
        result: Option<&str>,
        shown: Option<&SendingShown>,
        done: Reply<()>,
    ) -> Reply<()> {
        let Err(refusal) = done else { return Ok(()) };
        fault::point("send refused");
        // These are about the tap itself or about its project, and stay so whoever sent something.
        if refusal.error == Problem::Invalid || refusal.archived_project.is_some() {
            return Err(refusal);
        }
        let view = self.task_view(task).await;
        fault::point("send looked");
        // It came through on another way. The page asks again and hears that. Asked last, or it could
        // come through in between and count as another one.
        if self.store.was_made(tap).await.is_ok_and(|made| made) {
            return Err(refusal);
        }
        let change = view.ok().and_then(|view| match result {
            Some(result) => view.change_of_result(result),
            None => view.change_of_sending(&shown?.id),
        });
        let Some(now) = change.and_then(|one| one.line.sending) else {
            return Err(refusal);
        };
        if shown.is_some_and(|shown| (&shown.id, shown.tries) == (&now.id, now.tries)) {
            return Err(refusal);
        }
        let by_tap = self.store.is_by_tap(SPACE, task, (&now.id, now.tries));
        let Ok(by_tap) = by_tap.await else {
            return Err(refusal);
        };
        if refusal.error == Problem::Failed {
            eprintln!(
                "A tap failed after another one sent the same: {}",
                refusal.message
            );
        }
        Err(outdated(match by_tap {
            true => "Another tap sent this task's work already, so this one sent nothing.",
            false => {
                "Orchard sent this task's work already, as you allowed, so this tap sent nothing."
            }
        }))
    }

    /// One tap accepts a result and sends it. All of it is looked at before, so what changed refuses
    /// both. Once it is accepted, it stays so.
    pub(super) async fn accept_and_send(
        &self,
        owner: &str,
        (task, phase): (&str, &str),
        decision: ResultDecision,
        then: SendsThen,
    ) -> Reply<()> {
        let (request, instead) = (decision.request_id.second(), then.instead.clone());
        let result = decision.result_id.clone();
        let done = self.accept_then_send(owner, (task, phase), decision, then);
        let done = done.await;
        self.unless_sent_meanwhile(
            tap(owner, &request),
            task,
            Some(&result),
            instead.as_ref(),
            done,
        )
        .await
    }

    async fn accept_then_send(
        &self,
        owner: &str,
        (task, phase): (&str, &str),
        decision: ResultDecision,
        then: SendsThen,
    ) -> Reply<()> {
        let result = decision.result_id.clone();
        if decision.decision != Verdict::Accept || then.sends.result_id != result {
            let why = "Only the result that this accepts can be sent with it.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let choice = serde_json::to_string(&then).expect("publication fields have JSON values");
        let send = SendPullRequest {
            request_id: decision.request_id.second(),
            sends: then.sends,
            instead: then.instead,
            title: then.title,
            text: then.text,
            draft: then.draft,
            wish: then.wish,
        };
        let tap = tap(owner, &decision.request_id);
        let accepted = |why: Refusal| Refusal {
            message: format!(
                "The result is accepted. Nothing was sent yet: {}",
                why.message
            ),
            ..why
        };
        // A repeat of the tap goes on where the first one ended.
        let was_made = self.store.was_made(tap).await?;
        let new = match was_made {
            false => self.prepare(owner, task, &send, Some(&result)).await,
            true => (self.prepare(owner, task, &send, None).await).map_err(accepted),
        };
        let new = match new {
            // The same tap can have come through on another way in the meantime.
            Err(_) if !was_made && self.store.was_made(tap).await? => {
                (self.prepare(owner, task, &send, None).await).map_err(accepted)?
            }
            new => new?,
        };
        let (view, position) = self.phase_in_task(phase).await?;
        let change = view.summary.phases[position].line.clone();
        let change = change.unwrap_or_default();
        let (owner, task, phase) = (owner.to_owned(), task.to_owned(), phase.to_owned());
        self.to_the_end(|orchard| async move {
            // A right to open must not send it first, without the words that the owner saw.
            Arc::make_mut(&mut lock(&orchard.accepting)).begin(&change);
            let done = async {
                let how = super::owner::Acceptance::Send {
                    draft: send.draft.unwrap_or_default(),
                };
                orchard
                    .decide(&owner, &phase, decision, Some(&choice), how)
                    .await?;
                let sent = orchard.record(&owner, &task, send, new).await;
                sent.map_err(accepted)
            };
            let done = done.await;
            Arc::make_mut(&mut lock(&orchard.accepting)).end(&change);
            done
        })
        .await
    }

    /// What can be sent of the change that this accepted result is of.
    async fn ready_with(&self, task: &str, result: &str) -> Reply<Ready> {
        let change = self.task_view(task).await?.change_of_result(result);
        let change = change.ok_or_else(|| outdated("What would be sent has changed."))?;
        let of = Of::Accepted(Some(&change.line.id));
        self.ready_to_send(task, of).await
    }

    /// Looks at everything again that the owner had on screen. None if the same tap was made before.
    async fn prepare(
        &self,
        owner: &str,
        task: &str,
        send: &SendPullRequest,
        accepting: Option<&str>,
    ) -> Reply<Option<NewSending>> {
        let tap = tap(owner, &send.request_id);
        let old = send.instead.as_ref().map(|old| (&*old.id, old.tries));
        let instead = (old, send.wish.as_deref());
        let mut new = new_sending(
            &send.sends,
            (send.title.clone(), None),
            send.text.clone(),
            send.draft.unwrap_or_default(),
        );
        if self.store.was_made(tap).await? {
            // It only says whether that was the same one.
            did(self.store.send(tap, task, &new, instead).await?)?;
            return Ok(None);
        }
        let long = |text: &str, most: usize| text.chars().count() > most;
        let problem = title_problem(&send.title).or_else(|| {
            let why = match (
                long(&send.title, LONGEST_TITLE),
                long(&send.text, LONGEST_TEXT),
            ) {
                (true, _) => format!("The title can have {LONGEST_TITLE} characters at most."),
                (_, true) => format!("The text can have {LONGEST_TEXT} characters at most."),
                _ if new.onto.is_some() && !new.text.is_empty() => {
                    "The text of a pull request that is open stays as it is. Change it at GitHub."
                        .into()
                }
                _ if new.onto.is_some() && new.draft => {
                    "Only a pull request that this opens can be a draft.".into()
                }
                _ => return None,
            };
            Some(why)
        });
        if let Some(why) = problem {
            return Err(Refusal::new(Problem::Invalid, why));
        }
        fault::point("send asked");
        // All of this can take long, so no other tap waits for it. The store looks again.
        let ready = match accepting {
            Some(result) => self.ready_to_send(task, Of::Accepting(result)).await,
            None => self.ready_with(task, &send.sends.result_id).await,
        };
        let ready = ready.and_then(|ready| {
            let wish = ready.shown.wish.as_ref().map(|wish| &wish.id);
            let same = is_same(&send.sends, &ready.shown.sends)
                && ready.shown.instead == send.instead
                && wish == send.wish.as_ref();
            same.then_some(ready)
                .ok_or_else(|| outdated("What would be sent has changed."))
        });
        let ready = match ready {
            Ok(ready) => ready,
            // The same tap can have come through on another way in the meantime.
            Err(_) if self.store.was_made(tap).await? => {
                did(self.store.send(tap, task, &new, instead).await?)?;
                return Ok(None);
            }
            Err(refusal) => return Err(refusal),
        };
        let given = input_of(&new);
        let fixed = ready.creates.iter().flat_map(|one| &one.fixed);
        if let Some((input, value)) = { fixed }.find(|(input, value)| given[&input.name] != *value)
        {
            let value = in_words(value, &input.value_titles);
            let why = format!(
                "“{}” is always “{value}” there, as you chose it.",
                input.title
            );
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let project = self.task_view(task).await?.summary.project;
        new.stands_on = ready.stands_on;
        new.files = ready.files.as_str().into();
        new.chose = ready.chose;
        new.commit = self.commit_of(&project, &new).await?.as_str().into();
        fault::point("send ready");
        Ok(Some(new))
    }

    async fn record(
        &self,
        owner: &str,
        task: &str,
        send: SendPullRequest,
        new: Option<NewSending>,
    ) -> Reply<()> {
        let Some(new) = new else { return Ok(()) };
        let project = self.task_view(task).await?.summary.project;
        let (owner, task) = (owner.to_owned(), task.to_owned());
        self.to_the_end(|orchard| async move {
            let tap = self::tap(&owner, &send.request_id);
            let old = send.instead.as_ref().map(|old| (&*old.id, old.tries));
            let instead = (old, send.wish.as_deref());
            // All of this took a while, and the owner can have made another rule meanwhile.
            let _turn = orchard.owner_turn.lock().await;
            if let Some(shown) = &send.sends.becomes
                && !orchard.store.was_made(tap).await?
            {
                let view = orchard.task_view(&task).await?;
                let change = view.change_of_result(&new.result);
                let onto = change.as_ref().and_then(|one| one.line.sending.as_ref());
                let onto = onto.and_then(|one| one.artifact.as_ref());
                let onto = onto.filter(|_| new.onto.is_some());
                let now = orchard.counts_for(&view, &new, new.confirms.as_ref(), onto);
                let now = now.await?.map(|now| now.by_itself);
                read_all(Some(&shown.by_itself), &now.unwrap_or_default())?;
            }
            let sent = orchard.store.send(tap, &task, &new, instead).await?;
            if let Did::Now(one) = did(sent)? {
                fault::point("send recorded");
                orchard.go_on_sending(project, one);
            }
            Ok(())
        })
        .await
    }

    /// Goes on if the page that asked goes away. Between the record and the sending nothing may
    /// get lost, or the record would say for ever that Orchard is at it.
    async fn to_the_end<F>(&self, work: impl FnOnce(Self) -> F) -> Reply<()>
    where
        F: Future<Output = Reply<()>> + Send + 'static,
    {
        let failed = |_| Refusal::new(Problem::Failed, "Orchard could not finish this.");
        let (held, work) = (self.work.subscribe(), work(self.clone()));
        let work = tokio::spawn(async move {
            let done = work.await;
            drop(held);
            done
        });
        unless_cut_off(work).await.map_err(failed)?
    }

    /// The owner lets the one go on that did not get to the end.
    pub(super) async fn finish(
        &self,
        owner: &str,
        task: &str,
        finish: FinishPullRequest,
    ) -> Reply<()> {
        let (request, shown) = (finish.request_id.clone(), finish.shown.clone());
        let done = self.go_on_with(owner, task, finish).await;
        self.unless_sent_meanwhile(tap(owner, &request), task, None, Some(&shown), done)
            .await
    }

    async fn go_on_with(&self, owner: &str, task: &str, finish: FinishPullRequest) -> Reply<()> {
        let tap = tap(owner, &finish.request_id);
        let view = self.task_view(task).await?;
        if !self.store.was_made(tap).await? {
            let may = self.may_finish(&view, &finish.shown.id).await;
            // The same tap can have come through on another way in the meantime.
            if may.is_err() && !self.store.was_made(tap).await? {
                return may;
            }
        }
        fault::point("send ready");
        let (owner, task) = (owner.to_owned(), task.to_owned());
        let project = view.summary.project;
        self.to_the_end(|orchard| async move {
            let tap = self::tap(&owner, &finish.request_id);
            let shown = (&*finish.shown.id, finish.shown.tries);
            let _turn = orchard.owner_turn.lock().await;
            if !orchard.store.was_made(tap).await? {
                let view = orchard.task_view(&task).await?;
                let change = view.change_of_sending(shown.0);
                let now = match change.as_ref().and_then(|one| one.line.sending.as_ref()) {
                    Some(one) => {
                        let (named, artifact) = (one.named.as_ref(), one.artifact.as_ref());
                        (orchard.counts_for(&view, &one.what, named, artifact)).await?
                    }
                    None => None,
                };
                let now = now.map(|now| now.by_itself).unwrap_or_default();
                read_all(finish.by_itself.as_deref(), &now)?;
            }
            let sent = orchard.store.send_on(tap, &task, shown).await?;
            if let Did::Now(one) = did(sent)? {
                orchard.go_on_sending(project, one);
            }
            Ok(())
        })
        .await
    }

    /// The owner leaves the one as it is that did not get to the end.
    pub(super) async fn leave(
        &self,
        owner: &str,
        task: &str,
        leave: LeavePullRequest,
    ) -> Reply<()> {
        let tap = tap(owner, &leave.request_id);
        let view = self.task_view(task).await?;
        let was = view.change_of_sending(&leave.shown.id);
        let was = was.and_then(|one| one.line.sending);
        let says = was.as_ref().and_then(|one| show::sent(one, None).problem);
        if says.as_ref() != Some(&leave.problem) && !self.store.was_made(tap).await? {
            return Err(outdated("More is known about it now."));
        }
        let shown = (&*leave.shown.id, leave.shown.tries);
        let left = self.store.leave_sending(tap, task, shown, was.as_ref());
        did(left.await?)?;
        self.changed();
        Ok(())
    }

    pub(super) async fn may_finish(&self, view: &TaskView, shown: &str) -> Reply<()> {
        let project = self.project_view(&view.summary.project).await?;
        let change = view.change_of_sending(shown);
        let sent = (change.as_ref())
            .and_then(|view| Some((view, view.line.sending.as_ref()?)))
            .filter(|(_, one)| one.id == shown);
        let Some((view, one)) = sent else {
            return Err(outdated("This was replaced by another one."));
        };
        // Everything below is asked about the place that the project has now.
        let to = (&one.what.host, &one.what.repository, &one.what.base);
        let now = named(&project)?;
        if (&now.host, &now.repository, &now.branch) != to {
            return Err(outdated(
                "This project's work goes somewhere else now than when you sent this.",
            ));
        }
        self.may_ask_again(view, one).await?;
        self.opener(&view.summary.project, &one.what).await?;
        if let Some(why) = self.one_before_is_open(one).await? {
            return Err(blocked(why));
        }
        let parent = Commit::parse(&one.what.parent)?;
        let mut span = match one.of_design {
            true => Span::of_draft(view, &one.what)?,
            false => Finished::of(view, Of::Accepted(Some(&view.line.id)))?.span,
        };
        self.goes_on_top(view, &project, &mut span).await?;
        let opened = self.store.opened_so_far(SPACE, &view.line.id).await?;
        let onto = one.what.onto.map(|_| &parent);
        let there = self.there(&project, &span, &opened, onto).await?;
        // What came in is the same as long as the result is, and the store compares that.
        if there.parent != parent {
            return Err(outdated(&format!(
                "{} at {} does not have any more what this comes after.",
                now.branch, now.repository
            )));
        }
        let (what, said) = (&one.what, &there.said);
        let who = if said.public && !what.public {
            "Everybody"
        } else if said.internal && !what.internal && !what.public {
            "Everybody in the company that owns it"
        } else {
            return Ok(());
        };
        Err(blocked(format!(
            "{who} can read {} now, and that was not so when you sent this. Look at all of it \
             again and send it anew.",
            what.repository
        )))
    }

    /// GitHub itself refuses a second pull request to `gh`, but an artifact type can do anything with a second
    /// question. So it gets none while the first one can still have opened something.
    async fn may_ask_again(&self, view: &TaskView, one: &SendingView) -> Reply<()> {
        if one.what.opens.is_none() || one.there.request.is_some() {
            return Ok(());
        }
        self.look_at_sending(&view.summary.project, one).await?;
        let now = self.task_view(&view.summary.id).await?;
        let now = now
            .change_of_sending(&one.id)
            .and_then(|now| now.line.sending);
        let now = now.filter(|now| now.id == one.id);
        match now.map(|now| (now.state, now.there.request)) {
            Some((SendingState::Opened { number, .. }, _)) => Err(outdated(&format!(
                "It is there: pull request #{number}. Nothing more has to be sent."
            ))),
            Some((_, None)) => {
                let left = in_minutes(self.can_arrive_for(one));
                Err(blocked(format!(
                    "The pull request can still arrive, and asking again could open a second one. \
                     Orchard looks for it by itself. If it does not come, finish it in {left}."
                )))
            }
            _ => Ok(()),
        }
    }

    /// How long what was sent can still arrive, so that it turns out well without the owner. The first
    /// question about a try begins the time, so that nobody has to have seen its end.
    pub(super) fn can_arrive_for(&self, one: &SendingView) -> Duration {
        if !one.there.is_unsure() || fault::waited() {
            return Duration::ZERO;
        }
        let mut settling = lock(&self.settling);
        let known = settling
            .get(&one.id)
            .filter(|(tries, _)| *tries == one.tries);
        let since = known.map_or_else(Instant::now, |(_, since)| *since);
        settling.insert(one.id.clone(), (one.tries, since));
        SETTLES.saturating_sub(since.elapsed())
    }

    /// The one that was opened for the task last, with how it stands now. An old answer is not
    /// enough, because a pull request can be merged at any moment.
    async fn opened_before<'a>(&self, one: &'a SendingView) -> Reply<Option<Earlier<'a>>> {
        let (id, number, what, accepted, named, artifact) = match (&one.state, &one.before) {
            (SendingState::Opened { number, .. }, _) => (
                &one.id,
                *number,
                &one.what,
                &one.accepted,
                &one.named,
                &one.artifact,
            ),
            (_, Some(it)) => (
                &it.id,
                it.number,
                &it.what,
                &it.accepted,
                &it.named,
                &it.artifact,
            ),
            (_, None) => return Ok(None),
        };
        let request = self.request(what)?;
        let asked = u64::try_from(number).unwrap_or_default();
        let answer = runner(move || request.stands_and_says(asked)).await?;
        let (one, says) = answer.map_err(blocked)?;
        let state = opened(one);
        self.store.stands(SPACE, id, &state).await?;
        self.changed();
        let SendingState::Opened {
            as_sent,
            stood,
            draft,
            ..
        } = state
        else {
            return Ok(None);
        };
        Ok(Some(Earlier {
            accepted: accepted.as_deref(),
            id,
            number,
            what,
            named: named.as_ref(),
            artifact: artifact.as_ref(),
            as_sent,
            draft,
            stood,
            says,
        }))
    }

    /// Why nothing new can be opened for the task: the one before was closed, and somebody opened it
    /// again since. A later commit for one that is open has nothing to do with this.
    async fn one_before_is_open(&self, one: &SendingView) -> Reply<Option<String>> {
        let Some(before) = one.before.as_ref().filter(|_| one.what.onto.is_none()) else {
            return Ok(None);
        };
        let state = self.how_it_stands(&before.what, before.number).await?;
        let state = state.map_err(blocked)?;
        self.store.stands(SPACE, &before.id, &state).await?;
        if is_open(&state) {
            return Ok(Some(format!(
                "Pull request #{} at {} is open again, and this would be a second one for the same \
                 task. Close it at GitHub, or send this anew. Then it goes onto that one.",
                before.number, before.what.repository
            )));
        }
        let here = (&*one.what.host, &*one.what.repository);
        self.older_is_open(&one.id, Some(&before.id), here).await
    }

    /// The same for all that were closed before the last one, at the place where the new one goes.
    async fn older_is_open(
        &self,
        id: &str,
        last: Option<&str>,
        (host, repository): (&str, &str),
    ) -> Reply<Option<String>> {
        let others = self.store.others_opened(SPACE, id).await?.into_iter();
        let others = others.filter(|one| {
            last != Some(&*one.id) && (&*one.what.host, &*one.what.repository) == (host, repository)
        });
        for one in others {
            let state = self.how_it_stands(&one.what, one.number).await?;
            let state = state.map_err(blocked)?;
            self.store.stands(SPACE, &one.id, &state).await?;
            if is_open(&state) {
                return Ok(Some(format!(
                    "Pull request #{} at {repository} is open again, and a new one would be a \
                     second one for the same task. Close it at GitHub first.",
                    one.number
                )));
            }
        }
        Ok(None)
    }

    /// Asks what is there of one that is half there, and writes it down. It sends nothing. Two of
    /// these can overlap.
    async fn look_at_sending(&self, project: &str, one: &SendingView) -> Reply<()> {
        let SendingState::Half { seen, .. } = &one.state else {
            return Ok(());
        };
        let settled = self.can_arrive_for(one).is_zero();
        let got = before(one.there);
        let _held = self.hold_folders(project).await;
        let look = async {
            let (request, copy) = (self.request(&one.what)?, self.copy_of(project).await?);
            runner(move || copy.look(&request, got, settled)).await
        };
        let look = match look.await {
            Ok(look) => look,
            Err(refusal) => {
                if settled && one.there.is_unsure() {
                    self.still_unsure(one, &refusal.message).await?;
                }
                return Err(refusal);
            }
        };
        let (found, got, says) = (look.found, stored(look.got), look.says.unwrap_or_default());
        // GitHub can have taken all the time that this request has for its changes.
        if let Found::Ours(found) = found {
            let (about, state) = ((&*one.id, one.tries), opened(found));
            within(IN_LINE, self.store.sent(SPACE, about, &state, got)).await?;
            self.spawn(|orchard| async move { orchard.link_sent().await });
        } else if got == one.there && says == *seen {
            return Ok(());
        } else {
            if let Found::Elsewhere { number, .. } = found {
                let number = i64::try_from(number).unwrap_or_default();
                within(IN_LINE, self.store.found_elsewhere(SPACE, &one.id, number)).await?;
            }
            within(IN_LINE, self.store.looked(SPACE, one, got, &says)).await?;
        }
        self.changed();
        Ok(())
    }

    /// From now on it waits for the owner, who has to hear why nobody knows it still. Git says it a
    /// little different each time, so only the first reason is kept.
    async fn still_unsure(&self, one: &SendingView, why: &str) -> Reply<()> {
        if lock(&self.unsure).get(&one.id) == Some(&one.tries) {
            return Ok(());
        }
        if matches!(&one.state, SendingState::Half { seen, .. } if seen.is_empty()) {
            let kept = self.store.looked(SPACE, one, one.there, why);
            within(IN_LINE, kept).await?;
        }
        lock(&self.unsure).insert(one.id.clone(), one.tries);
        self.everything_changed();
        Ok(())
    }

    /// The ones that wait for the owner, each with its task. Of one that can still arrive, Orchard
    /// finds out by itself. After that a look that failed has to say that it is the owner's turn, so
    /// that nobody is called for something that the first look after a restart settles.
    pub(super) async fn half_sent(&self) -> Reply<Vec<(String, SendingView)>> {
        let mut all = self.store.half_sendings(SPACE).await?;
        let unsure = lock(&self.unsure).clone();
        // Orchard itself goes on with one that a right of theirs sent, once.
        all.retain(|(_, one)| !one.allowed.as_ref().is_some_and(|by| by.goes_on));
        all.retain(|(_, one)| {
            let settled = self.can_arrive_for(one).is_zero();
            !one.there.is_unsure() || settled && unsure.get(&one.id) == Some(&one.tries)
        });
        Ok(all)
    }

    /// For each change that is accepted and not merged: whether somebody is at it, or who has to be.
    pub(super) async fn after_the_yes(
        &self,
        known: &orchard_store::InboxView,
        linked: &kinds::Linked,
    ) -> Reply<BTreeMap<String, show::AfterYes>> {
        let accepted = |task: &&orchard_store::TaskSummary| {
            task.plan.dropped.is_none() && !task.plan.only_reads
        };
        let tasks = known.tasks.iter().filter(accepted);
        let changes = tasks.flat_map(|task| {
            let changes = task.plan.changes.iter();
            let changes = changes.map(move |change| (task, &change.id));
            changes.filter(|(task, change)| show::may_need_answer(task, change))
        });
        let changes: Vec<_> = changes.collect();
        let mut all = BTreeMap::new();
        if changes.is_empty() {
            return Ok(all);
        }
        let ids: Vec<_> = changes.iter().map(|(task, _)| &*task.id).collect();
        // An owner can accept and send between these reads. Compare snapshots by identity:
        // even a tap that began and ended while we read the store leaves a different Arc.
        let (accepting, sent) = loop {
            let accepting = Arc::clone(&lock(&self.accepting));
            fault::point("way read");
            let sent = self.store.sendings_of(SPACE, &ids).await?;
            if Arc::ptr_eq(&accepting, &lock(&self.accepting)) {
                break (accepting, sent);
            }
        };
        let projects = self.store.projects(SPACE).await?;
        let noes = self.store.noes_to_wishes(SPACE).await?;
        let requests: Vec<_> = linked.pull_requests().collect();
        let ids: Vec<_> = requests.iter().map(|one| one.id.as_str()).collect();
        let by_hand = self.store.linked_changes(SPACE, &ids).await?;
        for (task, change) in changes {
            // Review can be reopened after the inbox was read. Only ask about work that
            // was still accepted when we read what was sent.
            let Some(result) = sent.accepted.get(change).map(String::as_str) else {
                continue;
            };
            let mut last = sent.by_task.get(&task.id).into_iter().flatten();
            let last = last.find(|one| one.line == *change);
            let project = projects.iter().find(|one| one.id == task.project);
            // What another change sent takes this one no further.
            let own = sent.by_task.get(&task.id).into_iter().flatten();
            let own: Vec<_> = own.filter_map(|one| one.artifact.as_ref()).collect();
            let words = task.plan.words.iter().rev();
            let mut by_owner = words.filter(|word| {
                let about = (word.point, &*word.result) == (Point::Merged, result);
                about && matches!(word.by, Speaker::Owner(_))
            });
            let mut owner_merges = false;
            let mut linked_merge = None;
            for one in requests
                .iter()
                .copied()
                .filter(|one| current_request(&task.id, one) && needs_merge(&one.fields))
            {
                if by_hand.get(&one.id).map_or_else(
                    || task.plan.changes.len() == 1,
                    |lines| lines.contains(change),
                ) && let Some(known) = linked.known(&one.kind)
                    && known.may_run()
                    && let Some(action) = known.action_at(one, "merge")
                    && action.rests.is_none()
                    && known.impossible(one, &action).is_none()
                    && self
                        .store
                        .needs_owner_merge(
                            SPACE,
                            one,
                            &known.of_kind(one),
                            &action.fixed_at(Some(&one.version)),
                            now(),
                        )
                        .await?
                {
                    if last.and_then(|sent| sent.artifact.as_ref()) == Some(&one.id) {
                        owner_merges = true;
                    } else if let Some(Value::Number(number)) = one.fields.get("number") {
                        linked_merge = Some(*number as i64);
                    }
                }
            }
            let way = show::Way {
                owner_merges,
                linked_merge,
                has_place: project.is_some_and(|one| one.upstream.is_some()),
                said_no: noes.contains(change),
                opens_itself: accepting.contains(change)
                    || match (
                        project,
                        sent.due
                            .iter()
                            .find(|one| super::may_create::covers(one, change)),
                    ) {
                        (Some(project), Some(one)) => self.opening(one, project).await?.is_some(),
                        _ => false,
                    },
                has_other: requests.iter().any(|one| {
                    !own.contains(&&one.id)
                        && show::is_open_for(&task.id, one)
                        && by_hand.get(&one.id).map_or_else(
                            || task.plan.changes.len() == 1,
                            |lines| lines.contains(change),
                        )
                }),
                not_merged: by_owner.next().is_some_and(|word| !word.reached),
                looked: last
                    .zip(project)
                    .is_some_and(|(one, project)| self.was_searched_for(&one.id, project)),
            };
            let last = last.map(|one| show::LastSent {
                state: &one.state,
                // It can be another one since, and only that was searched.
                base: match project {
                    Some(project) if is_base(project, &one.what.base) => &one.what.base,
                    _ => "the project's base branch",
                },
                newest: one.accepted.as_deref() == Some(result),
                let_be: one.let_be,
            });
            all.insert(change.clone(), show::after_yes(last, way));
        }
        Ok(all)
    }

    /// After a stop or a lost answer nobody knows what is there. The page says it before the owner
    /// taps Finish.
    pub(super) async fn look_at_unsure_sendings(&self) {
        for task in self.store.unsure_sendings(SPACE).await.unwrap_or_default() {
            let Ok(view) = self.task_view(&task).await else {
                continue;
            };
            // The owner can archive its project while the one before is asked about.
            if !self.is_in_use(&view.summary.project).await {
                continue;
            }
            for one in view.lines.iter().filter_map(|line| line.sending.as_ref()) {
                // Nobody waits for it. The next look asks again.
                let _ = self.look_at_sending(&view.summary.project, one).await;
            }
        }
    }

    pub(super) async fn commit_of(&self, project: &str, what: &NewSending) -> Reply<Commit> {
        let one = OneCommit {
            parent: Commit::parse(&what.parent)?,
            joined: what.joined.as_deref().map(Commit::parse).transpose()?,
            files: Commit::parse(&what.files)?,
            author: what.author.clone(),
            at: what.at,
            title: what.title.clone(),
            credit: what.credit.clone(),
        };
        let copy = self.copy_of(project).await?;
        runner(move || copy.commit_to_send(&one)).await
    }

    pub(super) fn request(&self, what: &NewSending) -> Reply<Request> {
        let sign_in = self.sign_in_for(&what.host);
        Ok(Request {
            place: self.place_of(&went_to(what))?,
            sign_in: sign_in.ok_or_else(|| blocked("GitHub's program gh is not installed."))?,
            branch: what.branch.clone(),
            commit: Commit::parse(&what.commit)?,
            title: titled(what).clone(),
            text: what.text.clone(),
            draft: what.draft,
            onto: match what.onto {
                None => None,
                Some(number) => Some(Onto {
                    number: u64::try_from(number).unwrap_or_default(),
                    before: Commit::parse(&what.parent)?,
                }),
            },
        })
    }

    /// Sends what is written down, after the tap was answered.
    pub(super) fn go_on_sending(&self, project: String, one: SendingView) {
        self.changed();
        self.spawn(|orchard| async move {
            // Only what a right sends is bound to an account. For the owner's own tap `gh` and the artifact type
            // sign in as they do otherwise.
            let held = match &one.allowed {
                Some(_) => orchard.hold(&project, &one).await.map(Some),
                None => Ok(None),
            };
            let mut token = None;
            let brought = match held {
                Ok(held) => {
                    token.clone_from(&held);
                    orchard.bring(&project, &one, held).await
                }
                Err(refusal) => Err(refusal),
            };
            let (state, there) = match brought {
                Ok(done) => done,
                // Nothing of this try has left.
                Err(refusal) => {
                    let why = refusal.message;
                    (half(why), one.there)
                }
            };
            if let (Some(held), SendingState::Half { .. }) = (&token, &state)
                && let Err(refusal) = orchard.ends_without(held, &one).await
            {
                eprintln!(
                    "Nobody knows whether a token still works: {}",
                    refusal.message
                );
            }
            // GitHub or a program can repeat what it was given.
            let state = match state {
                SendingState::Half { why, .. } => half(orchard.tokens.hide(&why)),
                other => other,
            };
            fault::point("sending ended");
            orchard.keep_how_far(&one, &state, there).await;
            lock(&orchard.settling).insert(one.id.clone(), (one.tries, Instant::now()));
            orchard.changed();
            if let SendingState::Opened { .. } = state {
                fault::point("sending kept");
                orchard.link_sent().await;
                // The agent can have handed in the next commit for the draft meanwhile, and what stands on
                // this one can go out now.
                orchard.create_soon();
            }
        });
    }

    /// The artifact type that opens a new one and what its program needs to know, or `None` for `gh`. Refused if
    /// anything of that is not as the owner agreed to it any more.
    pub(super) async fn opener(
        &self,
        project: &str,
        what: &NewSending,
    ) -> Reply<Option<(Arc<Known>, Values)>> {
        if what.onto.is_some() {
            return Ok(None);
        }
        if named(&self.project_view(project).await?)?.opens != what.chose {
            return Err(outdated(
                "You chose somebody else to open pull requests since you sent this. Send it anew.",
            ));
        }
        let all = self.all_kinds().await?;
        let Some(kind) = &what.opens else {
            return becomes(&all, &went_to(what)).map(|_| None);
        };
        let known = all.usable(kind)?.clone();
        let place = place_of_kinds(&what.host, &what.repository);
        let now = opening(&known, &place)?;
        if what.shown.as_ref() != Some(&known.shown(&now)) {
            return Err(outdated(&format!(
                "How the artifact type {} opens it has changed since you sent this. Send it anew.",
                known.kind.title
            )));
        }
        let settings = known.settings_in(At::At(&place));
        Ok(Some((known, settings)))
    }

    /// Orchard has pushed the commit. The artifact type gets no more than where it is and what the owner wrote.
    async fn open_through(
        &self,
        known: &Arc<Known>,
        project: String,
        one: SendingView,
        held: Option<Held>,
    ) -> Said {
        let (orchard, host) = (self.clone(), Handle::current());
        let what = one.what.clone();
        let address = |number| address(&what.host, &what.repository, number);
        let (first, what) = (address(0), what.clone());
        let (host_there, token) = (what.host.clone(), held.clone());
        let with = token.as_ref().map(|held| (&*host_there, held));
        let ran = self.ask_kind_with(known, with, move |kind, ask| {
            let may = orchard.may_ask_for(&project, &one, held.as_ref());
            let settings = host.block_on(may).map_err(|no| no.message)?;
            let input = input_of(&what);
            let new = Create {
                place: &place_of_kinds(&what.host, &what.repository),
                commit: &what.commit,
                branch: &what.branch,
                base: &what.base,
                input: &input,
                operation: &what.operation,
                settings: &settings,
            };
            Ok::<_, String>(kind.create(ask, &new).0)
        });
        match ran.await {
            Ok(Ok(Acted::Did { made, .. })) => {
                let link = made.and_then(|one| one.link).unwrap_or_default();
                let start = first.trim_end_matches('0');
                let its = link
                    .get(..start.len())
                    .is_some_and(|it| it.eq_ignore_ascii_case(start));
                Said::Did(
                    link.get(start.len()..)
                        .filter(|_| its)
                        .and_then(|it| it.parse().ok()),
                )
            }
            Ok(Ok(Acted::Unsure(why))) => Said::Unsure(why),
            // Without an answer its program did not start.
            Ok(Ok(
                Acted::Refused(why)
                | Acted::AccountChanged(why)
                | Acted::Held(why, _)
                | Acted::DidNot(why),
            ))
            | Err(why) => Said::Refused(format!("{why} {OR_GH}")),
            Ok(Err(changed)) => Said::Refused(changed),
        }
    }

    /// The owner can only choose somebody who opens pull requests.
    pub(super) async fn can_open(&self, upstream: &UpstreamView) -> Reply<()> {
        let Some(kind) = upstream.opens.as_ref().filter(|one| *one != GH) else {
            return Ok(());
        };
        let all = self.all_kinds().await?;
        let place = place_of_kinds(&upstream.host, &upstream.repository);
        opening(all.usable(kind)?, &place).map(|_| ())
    }

    /// Makes each opened one an artifact of its task that is none yet. Only this is ever repeated for
    /// one that is open.
    pub(super) async fn link_sent(&self) {
        if let Err(refusal) = self.link_all_sent().await {
            eprintln!("An opened pull request was not linked: {}", refusal.message);
        }
    }

    async fn link_all_sent(&self) -> Reply<()> {
        let there = self.store.unlinked_sendings(SPACE).await?;
        if there.is_empty() {
            return Ok(());
        }
        let all = self.all_kinds().await?;
        for one in there {
            if self.is_closing() {
                break;
            }
            let address = address(&one.host, &one.repository, one.number);
            let mut kinds = all.that_know(&address);
            // Without its yes it stands still for a while. No other one takes its place.
            if let Some(named) = &one.confirms {
                kinds.retain(|known| known.kind.name == *named);
            }
            let known = lock(&self.linking).get(&one.id).copied();
            let (tries, last) = known.unwrap_or((0, Instant::now()));
            let pause = Duration::from_secs(60) * 2_u32.pow(tries.min(6));
            if kinds.is_empty() || tries > 0 && last.elapsed() < pause && !fault::waited() {
                continue;
            }
            let now = self.store.unlinked_sendings(SPACE).await?;
            if !now.iter().any(|now| now.id == one.id) {
                continue;
            }
            let place = place_of_kinds(&one.host, &one.repository);
            match (self.link_to_task(&kinds, &one.id, address, &place)).await? {
                true => lock(&self.linking).remove(&one.id),
                false => lock(&self.linking).insert(one.id, (tries + 1, Instant::now())),
            };
        }
        Ok(())
    }

    /// Whether one of these artifact types found it.
    async fn link_to_task(
        &self,
        kinds: &[&Arc<Known>],
        sending: &str,
        address: String,
        place: &str,
    ) -> Reply<bool> {
        for known in kinds {
            let asked = address.clone();
            let said = self.ask_kind(known, move |kind, ask| kind.find(ask, &asked));
            let Ok(Ok(Find::Found(one))) = said.await else {
                continue;
            };
            // Orchard looked at this address, and at nothing else that an artifact type may name.
            if !(one.link.as_ref()).is_some_and(|link| link.eq_ignore_ascii_case(&address)) {
                eprintln!(
                    "The artifact type {} found something else.",
                    known.kind.name
                );
                continue;
            }
            // What the owner sent named the rules of this place, whatever it is called since.
            let found = FoundSending {
                kind: &known.kind.name,
                theirs: &one.id,
                place: known.kind.place.as_ref().map(|_| place),
                title: &one.title,
                link: one.link.as_deref(),
            };
            fault::point("sending found");
            let linked = self.store.link_sending(SPACE, sending, found, now());
            match linked.await? {
                LinkedSending::Linked => {
                    self.changed();
                    self.look_soon.notify_one();
                }
                LinkedSending::Over => {}
                LinkedSending::Another => {
                    eprintln!(
                        "The artifact type {} says that {address} is {}, and that one has another address.",
                        known.kind.name, one.id
                    );
                    continue;
                }
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// Without this it would look as if Orchard were still at it, so it tries until the Host ends.
    async fn keep_how_far(&self, one: &SendingView, state: &SendingState, there: Has) -> bool {
        let about = (&*one.id, one.tries);
        while let Err(error) = self.store.sent(SPACE, about, state, there).await {
            eprintln!("How far a pull request came could not be written down: {error}");
            if self.is_closing() {
                return false;
            }
            sleep(Duration::from_secs(2)).await;
        }
        true
    }

    async fn bring(
        &self,
        project: &str,
        one: &SendingView,
        held: Option<Held>,
    ) -> Reply<(SendingState, Has)> {
        // The one that was made at the tap can be gone after a power cut. It is the same again.
        let commit = self.commit_of(project, &one.what).await?;
        if commit.as_str() != one.what.commit {
            return Err(Refusal::new(
                Problem::Failed,
                "Git made another commit than the one that you agreed to.",
            ));
        }
        let (mut request, copy) = (self.request(&one.what)?, self.copy_of(project).await?);
        if let Some(held) = &held {
            request.sign_in = held.sign_in.clone();
        }
        let opener = self.opener(project, &one.what).await?;
        let (asked, there, got) = (request.clone(), copy.clone(), before(one.there));
        let may_push = {
            let (orchard, one, host) = (self.clone(), one.clone(), Handle::current());
            let (project, held) = (project.to_owned(), held.clone());
            move || {
                let may = host.block_on(orchard.may_push(&project, &one, held.as_ref()));
                may.map_err(|refusal| refusal.message)
            }
        };
        match runner(move || Ok(there.bring(&asked, got, may_push))).await? {
            Ok(Some(found)) => return Ok((opened(found), ALL)),
            Err(left) => return Ok((half(left.why), stored(left.got))),
            Ok(None) => {}
        }
        // From here on there can be a pull request, whatever happens to Orchard.
        let mut there = Has {
            branch: Some(true),
            // An open one can have it already.
            request: one.there.request.filter(|_| one.what.onto.is_none()),
        };
        if !self.keep_how_far(one, &SendingState::Sending, there).await {
            return Ok((SendingState::Sending, there));
        }
        let open = self.one_before_is_open(one).await;
        if let Some(why) = open.unwrap_or_else(|refusal| Some(refusal.message)) {
            return Ok((half(why), there));
        }
        let got = before(there);
        let (orchard, one, host) = (self.clone(), one.clone(), Handle::current());
        let project = project.to_owned();
        let opening = match opener {
            None => {
                let may_open = move || {
                    // No right opens one with gh.
                    let may = host.block_on(orchard.may_ask_for(&project, &one, None));
                    may.map(drop).map_err(|refusal| refusal.message)
                };
                runner(move || Ok(copy.ask_for(&request, got, may_open))).await
            }
            Some((known, _)) => {
                runner(move || {
                    let open = || host.block_on(orchard.open_through(&known, project, one, held));
                    Ok(copy.ask_for_through(&request, got, open))
                })
                .await
            }
        };
        Ok(match opening {
            Ok(Ok(one)) => (opened(one), ALL),
            Ok(Err(left)) => (half(left.why), stored(left.got)),
            Err(refusal) => {
                there.request = None;
                (half(refusal.message), there)
            }
        })
    }

    /// The newest commit of the place's branch, read now. An old answer is not enough to send by.
    async fn newest(&self, project: &ProjectView, upstream: &UpstreamView) -> Reply<Commit> {
        self.ask_upstream(project, Wants::Anew).await;
        if let Some((_, why)) = self.asked(project).problem {
            return Err(blocked(why));
        }
        let known = self.known_upstream(project, upstream).await?;
        known.ok_or_else(|| blocked("The branch at GitHub was not read yet. Try again."))
    }

    /// Only when preparing a start or a sending. The merge of a different head shows
    /// ancestry, never acceptance or permission to merge.
    pub(super) async fn contains_merge(
        &self,
        project: &ProjectView,
        (sent, number): (&SendingView, i64),
        start: &str,
    ) -> Reply<()> {
        let to = named(project)?;
        let what = &sent.what;
        if (&what.host, &what.repository, &what.base) != (&to.host, &to.repository, &to.branch) {
            return Err(blocked(
                "The change below went to another project or branch.",
            ));
        }
        let request = self.request(&sent.what)?;
        let number = u64::try_from(number).unwrap_or_default();
        let answer = runner(move || request.merge_commit(number)).await;
        let Some(merge) = answer.ok().flatten() else {
            return Err(blocked(format!(
                "GitHub did not confirm the merge of #{number}. Try again."
            )));
        };
        let copy = self.copy_of(&project.id).await?;
        let start = Commit::parse(start)?;
        let has =
            runner(move || Ok(copy.contained(&[merge], &start)?.contains(&Some(true)))).await?;
        if !has {
            return Err(blocked(format!(
                "This start misses the merge of #{number}. Bring in the newest base branch."
            )));
        }
        Ok(())
    }

    /// A change that began on the accepted work of another one goes on top of the commit that was sent of
    /// that one. It has the same files, and nothing else of the task goes along then.
    async fn goes_on_top(
        &self,
        view: &OneChange,
        project: &ProjectView,
        span: &mut Span,
    ) -> Reply<Option<String>> {
        let to = named(project)?;
        let Some(below) = &view.below else {
            return Ok(None);
        };
        let waits = waits_for_below(view).map_err(blocked)?;
        let sent = self.store.opened_so_far(SPACE, &below.id).await?;
        let its = |what: &NewSending| {
            let start = span.parent.as_str();
            (&what.host, &what.repository, &what.base) == (&to.host, &to.repository, &to.branch)
                && (what.commit == start || what.files == start)
        };
        let title = below.title.as_deref().unwrap_or("the change below");
        // A later merge of a different head does not change what this was built on.
        // The right to merge it still depends on the head that was actually merged.
        if let Some(Arrived { what, .. }) = sent.iter().find(|one| its(&one.what)) {
            // Its newest one can be another pull request, and that one says how the change stands.
            let newest = below.sending.as_ref().map(|one| &one.state);
            let Some(SendingState::Opened { number, .. }) = newest else {
                return Err(blocked(format!(
                    "This stands on “{title}”, and Orchard does not know yet how that one was sent."
                )));
            };
            span.parent = Commit::parse(&what.commit)?;
            span.on = On::Sent {
                number: *number,
                is_merged: below.merge_settled,
            };
            return Ok(Some(what.commit.clone()));
        }
        if let Some(merge) = below.foreign_merge() {
            self.contains_merge(project, merge, span.parent.as_str())
                .await?;
            return Ok(None);
        }
        let first = view.summary.steps_of(&view.line.id).next();
        let first = first.map_or("the first phase", |phase| &phase.name);
        let bring_in =
            || format!("Reopen {first}, and bring in the newest base branch when you continue it.");
        // A later design can put work begun on an older base on top of this change.
        // Check what that start contained, independently of where the branch is now.
        if below.merge_settled {
            let mut commits = Vec::new();
            let sent = below.sending.as_ref();
            if let Some(one) = sent {
                commits.push(Commit::parse(&one.what.commit)?);
                if let SendingState::Opened {
                    merged_as: Some(commit),
                    ..
                } = &one.state
                {
                    commits.push(Commit::parse(commit)?);
                }
            }
            let sent_count = commits.len();
            if let Some(commit) = &view.below_commit {
                commits.push(Commit::parse(commit)?);
            }
            if !commits.is_empty() {
                let copy = self.copy_of(&project.id).await?;
                let start = span.parent.clone();
                let has = runner(move || copy.contained(&commits, &start)).await?;
                if has[..sent_count].contains(&Some(true)) {
                    return Ok(sent.map(|one| one.what.commit.clone()));
                }
                if has.contains(&Some(true)) {
                    if view.below_commit.as_deref() == Some(span.parent.as_str()) {
                        span.if_extra = Some(format!(
                            "This would send the work of “{title}” too. {}",
                            bring_in()
                        ));
                    }
                    return Ok(None);
                }
            }
            if began_on_word(view) {
                return Ok(None);
            }
        }
        Err(blocked(if waits {
            format!("This stands on “{title}”. Open the pull request of that one first.")
        } else if below.merge_settled {
            format!(
                "This stands on “{title}”, which was merged as something else than this was built on. \
                 {}",
                bring_in()
            )
        } else {
            format!(
                "This was built on earlier work of “{title}” than its pull request has. Once that one is \
                 merged, reopen {first} here and bring in the newest base branch when you continue it."
            )
        }))
    }

    /// The newest commit of all that were sent that the base branch has, or else where the task
    /// starts. That start can have it too, because it moves when a newer base branch comes in.
    /// Everything that comes later is not there yet. And whether nobody can
    /// tell if all of it is still there.
    async fn goes_on_from(
        &self,
        project: &ProjectView,
        upstream: &UpstreamView,
        span: &Span,
        base: &Commit,
        opened: &[Arrived],
    ) -> Reply<(Commit, bool)> {
        let sent = sent_before(opened)?;
        let start = span.parent.clone();
        if sent.is_empty() {
            return Ok((start, false));
        }
        let copy = self.copy_of(&project.id).await?;
        let limit = fault::patience().unwrap_or(COMPARING);
        let there = base.clone();
        let (from, gone) = runner(move || {
            let commits: Vec<_> = sent.iter().map(|one| one.commit.clone()).collect();
            let has = copy.contained(&commits, &there)?;
            let mut has = commits.into_iter().zip(has);
            let newest = has.find(|(_, has)| *has == Some(true));
            let from = match newest {
                Some((newest, _)) if !copy.is_ancestor(&newest, &start)? => newest,
                _ => start.clone(),
            };
            let gone = copy.taken_back(limit, &sent, &there, (&from, &start))?;
            Ok((from, gone))
        })
        .await?;
        if !gone.files.is_empty() {
            return Err(blocked(format!(
                "What you sent before was merged into {} at {}, and some of it is not there any \
                 more, because somebody took it back, in {}. This would only bring what came \
                 later. Reopen the first phase and bring in the newest base branch when you \
                 continue it. Then the next worker hears of it. Or make a new task.",
                upstream.branch,
                upstream.repository,
                newer::listed(&gone.files)
            )));
        }
        Ok((from, gone.unsure))
    }

    /// Whether nothing but this task's work would go along, and whether it is still needed. Then the
    /// files that do not fit together with `base`, or `None` if nobody knows. `from` is what `base`
    /// has of it, and `parent` what the pull request has. The same files can be needed there too, if
    /// what `came` in does not fit together with it.
    async fn may_go_there(
        &self,
        project: &ProjectView,
        upstream: &UpstreamView,
        span: &Span,
        base: &Commit,
        (from, parent): (&Commit, &Commit),
        came: Option<&Commit>,
    ) -> Reply<Option<Vec<String>>> {
        let copy = self.copy_of(&project.id).await?;
        let sides = Sides {
            // As GitHub brings them together. If the base branch has not got the commit of the change
            // below, all of its work would look as if somebody took that out.
            parent: (span.on == On::Base).then(|| from.clone()),
            files: span.files.clone(),
            there: base.clone(),
        };
        let (of, below, ends) = (sides.clone(), parent.clone(), from.clone());
        let (start, came) = (span.parent.clone(), came.cloned());
        let limit = fault::patience().unwrap_or(COMPARING);
        let (more, same, undone, in_history) = runner(move || {
            // What came later than the start is this task's own.
            let more = copy.more_than(&of.there, &start)?;
            let same = copy.same_files(&below, &of.files)?
                && !came.map_or(Ok(false), |came| copy.needs_to_say(limit, &below, &came))?;
            let undone = copy.same_files(&ends, &of.files)?;
            // Also if somebody took the work back since. Only the history tells.
            let in_history = copy.is_ancestor(&of.files, &of.there)?;
            Ok((more, same, undone, in_history))
        })
        .await?;
        if same {
            return Err(blocked(match *parent == span.parent {
                true => "This task changed no files, so there is nothing to send.",
                false => {
                    "This result has the same files as what you sent before, so there is nothing \
                     to send."
                }
            }));
        }
        if in_history {
            return Err(blocked(format!(
                "The history of {} at {} contains the commit of this task already, even if \
                 somebody took the work back there since. So Orchard does not send it again. To \
                 bring it back, accept a new result of this task, or make a new task.",
                upstream.branch, upstream.repository
            )));
        }
        let fits = self.fits(&project.id, sides).await;
        // One that takes everything back is still needed, because the open one has the old work.
        if !undone && fits.as_ref().is_some_and(|fits| fits.has_it) {
            return Err(blocked(format!(
                "{} at {} has this task's work already.",
                upstream.branch, upstream.repository
            )));
        }
        let commits = match more {
            _ if span.on != On::Base => return Ok(fits.map(|fits| fits.conflicts)),
            Some(0) => return Ok(fits.map(|fits| fits.conflicts)),
            None => {
                return Err(blocked(format!(
                    "The history of {} is cut off in your folder, so Orchard cannot tell what \
                     would go along. Run git fetch --unshallow there.",
                    project.name
                )));
            }
            Some(1) => "1 commit that is".to_owned(),
            Some(more) => format!("{more} commits that are"),
        };
        if let Some(why) = &span.if_extra {
            return Err(blocked(why.clone()));
        }
        let help = if project.base == upstream.branch {
            format!("Push your {} first.", project.base)
        } else {
            format!(
                "Bring your {} into {} there first.",
                project.base, upstream.branch
            )
        };
        Err(blocked(format!(
            "This task started from {commits} not in {} at {}, and would be sent too. {help}",
            upstream.branch, upstream.repository
        )))
    }

    /// All of this took a while. What is shown has to be about one moment.
    async fn still_the_same(
        &self,
        view: &OneChange,
        project: &ProjectView,
        of: Of<'_>,
    ) -> Reply<()> {
        let now = self.view_once(&view.summary.id, of).await?;
        let place = self.project_view(&project.id).await?;
        let is_draft = matches!(of, Of::Draft(_));
        let task = |view: &TaskView| {
            let phases = view.summary.phases.iter().zip(&view.phases);
            // A draft leaves while the checks run, so what they say changes nothing about it.
            let checks = |all: &[_]| if is_draft { vec![] } else { all.to_vec() };
            let phases = phases
                .map(|(phase, full)| (phase.status, phase.result.clone(), checks(&full.checks)));
            let title = view.summary.title.clone();
            (title, view.summary.plan.stage, phases.collect::<Vec<_>>())
        };
        let settings = |project: &ProjectView| (project.base.clone(), project.upstream.clone());
        if task(&now) == task(view)
            && now.below == view.below
            && began_on_word(&now) == began_on_word(view)
            && settings(&place) == settings(project)
        {
            return Ok(());
        }
        let why = "This task or its project changed a moment ago. Look again.";
        Err(Refusal::new(Problem::Outdated, why))
    }

    /// Whose work is in each phase that changed files, after `since` if the way leads over it.
    async fn made_by(
        &self,
        finished: &Finished<'_>,
        since: Option<&str>,
    ) -> Reply<Vec<Vec<Worked>>> {
        let mut all = Vec::new();
        for (_, phase, result) in &finished.worked {
            let made = self.store.made_by(SPACE, &phase.id, &result.commit, since);
            all.push(made.await?);
        }
        Ok(all)
    }

    /// The tools whose work this is. The name of an account of a plugin has the plugin's own words.
    async fn who_worked(&self, made: &[Vec<Worked>]) -> Reply<String> {
        let names = self.account_names().await?;
        let accounts = self.store.accounts(SPACE).await?;
        let mut who = Vec::new();
        for Worked { account, .. } in made.iter().flatten() {
            let own = !accounts
                .iter()
                .any(|one| one.id == *account && one.plugin.is_some());
            let name = names.get(account).filter(|_| own);
            let name = name.map_or("an agent", String::as_str);
            if !who.contains(&name) {
                who.push(name);
            }
        }
        Ok(who.join(" and "))
    }
}

#[test]
fn only_ready_work_waits_for_a_manual_merge() {
    let ready = Values::from([
        ("merge".into(), Value::Text("ready".into())),
        ("checks".into(), Value::Text("passed".into())),
    ]);
    assert!(needs_merge(&ready));
    for (field, value) in [
        ("merge", Value::Text("needs_update".into())),
        ("checks", Value::Text("failed".into())),
        ("checks", Value::Text("waiting".into())),
        ("changes_requested", Value::Number(1.)),
        ("draft", Value::YesNo(true)),
        ("conflicts", Value::YesNo(true)),
        ("auto_merge", Value::YesNo(true)),
        ("in_queue", Value::YesNo(true)),
    ] {
        let mut other = ready.clone();
        other.insert(field.into(), value);
        assert!(!needs_merge(&other), "{field}");
    }
}

#[test]
fn a_summary_becomes_one_short_line() {
    let long = "Bells ".repeat(20);
    let cut = format!("{}…", "Bells ".repeat(11).trim_end());
    for (text, line) in [
        (
            "\n## Alarms ring twice.\n\nMore.",
            Some("Alarms ring twice"),
        ),
        ("- **Louder** in v1.2. Or not.", Some("**Louder** in v1.2")),
        ("Fixes #12", Some("Fixes issue #12")),
        (&long, Some(&*cut)),
        (" \n", None),
    ] {
        assert_eq!(short_line(text).as_deref(), line, "{text}");
    }
}

/// Whether it was sent is known only to the record, and the next Host reads that.
#[tokio::test]
async fn a_sending_that_a_stop_cuts_off_has_not_failed() {
    let dir = tempfile::tempdir().unwrap();
    let orchard = super::runs::orchard_in(dir.path()).await;
    let host = tokio::runtime::Runtime::new().unwrap();
    let mut work = Box::pin(orchard.to_the_end(|_| std::future::pending()));
    {
        let _inside = host.enter();
        assert!(crate::guard::begun(work.as_mut()).is_pending());
    }
    host.shutdown_background();
    let told = tokio::time::timeout(Duration::from_millis(300), work).await;
    assert!(told.is_err(), "it said {told:?}");
}
