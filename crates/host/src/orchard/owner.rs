//! What the signed-in owner sees and does.
//!
//! The store compares what was on screen and makes the change. What it does not compare yet is
//! compared here first, and `owner_turn` keeps other changes of the owner out in between.

mod approval;
mod review_permissions;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Instant,
};

use futures_util::{StreamExt, stream};
use orchard_core::{Budget as Spending, RunFor, identity, phase::Blocker, question::Refused};
use orchard_packs::workflow_copy::BUILD;
use orchard_runner::{Becomes, Commit, is_a_model};
use orchard_store::{
    self as store, Accept, Allows, Began, ByItself, Choice, Completing, Decide, Dropping, First,
    LeadSetting, LeadShown, NeedsAt, NewPhase, Order, OwnWords, PauseShown, Plan, ProjectView,
    Ranks, Receiver, Refusal as No, RestsAt, RolloutsOf, Running, Says, SeenArchiving, Settings,
    Shown, StartsByItself, StartsOn, TakingUp, TalkShown, Tap, Tapped, TaskView, Undoes, Word,
};

use super::{
    Orchard, Reply, SPACE,
    accounts::{Ask, pace_at},
    asks::{self, For},
    blocking, brief, bundles,
    drafts::with_draft,
    fault,
    first::{StartedBy, told},
    found, interrupts, lists, lock,
    may_create::Drafts,
    merges::Attempt,
    newer::Together,
    nothing_here, optional, places, plans,
    projects::{
        check_how_to_try, check_new, checked_identity, is_without_git, real_folder, repository_of,
    },
    reviews, runner,
    runs::{Why, now},
    show::{self, Around, Copied},
    steering::steers,
};
use crate::{
    desk::{LogPart, OwnerDesk, ShownFile},
    types::*,
};

#[derive(Clone, Copy)]
pub(super) enum Acceptance {
    Plain,
    Ending,
    Approving(i64),
    Only,
    Send { draft: bool },
}

impl AfterAcceptance {
    /// A leave-out tap already names its result in Rest. An approval can finish
    /// several changes, including one with no flag or action to identify it.
    fn for_approval(mut self, result: &store::FinishedStep) -> Self {
        if self.accept.is_empty() {
            self.accept.push(AcceptanceEffect {
                says: "Finishes this change.".into(),
                rules: None,
                fact: AcceptanceFact {
                    kind: AcceptanceKind::Finish,
                    target: result.id.clone(),
                    later: false,
                    then: vec![],
                },
            });
        }
        self
    }

    pub(super) fn facts(&self, choice: Acceptance) -> Vec<AcceptanceFact> {
        let list = match choice {
            Acceptance::Plain | Acceptance::Ending | Acceptance::Approving(_) => &self.accept,
            Acceptance::Only => &self.only_accept,
            Acceptance::Send { draft: true } => &self.send_draft,
            Acceptance::Send { draft: false } => &self.send,
        };
        list.iter().map(|one| one.fact.clone()).collect()
    }
}

fn earlier_result(view: &store::OneChange) -> Option<store::FinishedStep> {
    if view.summary.line().only_reads {
        return None;
    }
    view.line
        .ending
        .as_ref()
        .filter(|step| Some(&step.id) != view.line.result.as_ref())
        .cloned()
}

fn final_result(view: &store::OneChange) -> Option<store::FinishedStep> {
    use orchard_core::phase::Status;
    if view.summary.line().only_reads {
        return None;
    }
    let steps = view.summary.phases.iter().filter(|p| !p.designs);
    let waiting = steps.clone().find(|p| p.status == Status::Result)?;
    orchard_core::accept::finishes(
        &waiting.id,
        steps.map(|p| {
            (
                p.id.as_str(),
                matches!(p.status, Status::Done | Status::LeftOut),
            )
        }),
    )
    .then_some(waiting.result.as_ref()?)
    .map(|r| store::FinishedStep {
        id: r.id.clone(),
        commit: r.commit.clone(),
    })
}

fn effect_prefix(view: &store::OneChange, result: &store::FinishedStep) -> String {
    match &view.line.name {
        Some(_) => format!("{}@{}:", view.line.id, result.id),
        None => String::new(),
    }
}

impl Acceptance {
    pub(super) fn result(self, view: &store::OneChange) -> Option<store::FinishedStep> {
        match self {
            Self::Ending | Self::Approving(_) => earlier_result(view),
            _ => final_result(view),
        }
    }

    fn revision(self) -> Option<i64> {
        match self {
            Self::Approving(revision) => Some(revision),
            _ => None,
        }
    }
}

fn after_acceptance(
    view: &store::OneChange,
    result: &store::FinishedStep,
    project: &ProjectView,
    (opening, then): (Option<AcceptanceKind>, Vec<super::who_may::Following>),
    mut merges: Vec<AcceptanceEffect>,
) -> AfterAcceptance {
    let sent = view.line.sending.as_ref().map(|one| show::sent(one, None));
    let sent = sent.as_ref();
    let open = sent.filter(|s| s.state == SendingState::Opened && s.stands == Some(Stands::Open));
    let onto = open.and_then(|s| s.number);
    let sending = sent.is_some_and(|s| s.state == SendingState::Sending);
    let has_work = view
        .line
        .sending
        .as_ref()
        .is_some_and(|s| s.of_design && s.accepted.is_none())
        && sent
            .is_some_and(|s| s.work == result.commit && (sending || open.is_some() && !s.changed));
    let nothing = if sending {
        "The draft is on its way."
    } else if has_work && sent.is_some_and(|s| s.draft) {
        "The draft on GitHub has this work already. Accepting sends nothing."
    } else if open.is_some() {
        "The pull request stays open."
    } else if project.upstream.is_none() {
        "Merge the change yourself after accepting."
    } else {
        "Accepting sends nothing."
    };
    let prefix = effect_prefix(view, result);
    for merge in &mut merges {
        merge.fact.target.insert_str(0, &prefix);
    }
    let mut accept = merges.clone();
    let mut send = merges.clone();
    let mut send_draft = merges.clone();
    if let Some(to) = &project.upstream {
        let mut target = match onto {
            Some(n) => format!("{}/{}#{n}@{}", to.host, to.repository, result.commit),
            None => format!(
                "{}/{}/{}@{}",
                to.host, to.repository, to.branch, result.commit
            ),
        };
        target.insert_str(0, &prefix);
        let add = |n| format!("Adds this work to #{n} in {}", to.repository);
        let effect = |kind: AcceptanceKind| {
            let later = matches!(kind, AcceptanceKind::Open | AcceptanceKind::Draft)
                && project.pause.now.is_some();
            let (kind, mut says) = if let Some(n) = onto {
                (AcceptanceKind::Add, add(n))
            } else {
                let what = match kind {
                    AcceptanceKind::Draft | AcceptanceKind::SendDraft => "a draft",
                    _ => "a pull request",
                };
                (
                    kind,
                    format!(
                        "Can open {what} for {} in {}",
                        view.summary.short_name, to.repository
                    ),
                )
            };
            if later {
                says.push_str(" when the project goes on");
            }
            let then = if matches!(kind, AcceptanceKind::Open | AcceptanceKind::Send) {
                then.clone()
            } else {
                vec![]
            };
            if !then.is_empty() {
                says.push_str(" and ");
                says.push_str(&super::who_may::following_words(&then));
            }
            says.push('.');
            let rules: Vec<_> = then
                .iter()
                .filter_map(|action| action.rule.clone())
                .collect();
            AcceptanceEffect {
                rules: (!rules.is_empty()).then_some(rules),
                fact: AcceptanceFact {
                    kind,
                    target: target.clone(),
                    later,
                    then: then.into_iter().map(|one| one.fact).collect(),
                },
                says,
            }
        };
        if let Some(kind) = opening {
            accept.push(effect(kind));
        }
        send.push(effect(AcceptanceKind::Send));
        send_draft.push(effect(AcceptanceKind::SendDraft));
    }
    AfterAcceptance {
        ends_with: Some(result.id.clone()),
        accept,
        only_accept: merges,
        send,
        send_draft,
        nothing: nothing.into(),
        has_work,
    }
}

/// The most lines of a log in one answer. The client asks for the rest.
const LOG_LINES: i64 = 500;
/// The most news in one answer.
const NEWS: i64 = 100;
/// The most messages between the owner and a Lead in one answer.
const TALK: i64 = 100;
/// The most lists of new tasks beside those that are open, so that a tap shows what it did.
const DECIDED: i64 = 3;
/// The most branches of a repository to choose from.
const MOST_BRANCHES: usize = 1000;

pub(super) enum Did<T> {
    Now(T),
    /// This tap did it before, and it was about this.
    Before(String),
}

impl<T> Did<T> {
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Did<U> {
        match self {
            Self::Now(done) => Did::Now(change(done)),
            Self::Before(about) => Did::Before(about),
        }
    }
}

fn agents<'a>(
    account: &'a str,
    steps: Option<&'a [StepAgent]>,
    phases: Option<usize>,
) -> impl Iterator<Item = &'a str> {
    let steps = steps.unwrap_or_default();
    let usual = (phases != Some(steps.len())).then_some(account);
    usual
        .into_iter()
        .chain(steps.iter().map(|s| s.account_id.as_str()))
}

pub(super) fn readers(read: &[ReadPlan]) -> impl Iterator<Item = &str> {
    read.iter()
        .filter_map(|r| Some(r.reader.as_ref()?.account_id.as_str()))
}

pub(super) fn tap<'a>(owner: &'a str, request: &'a RequestId) -> Tap<'a> {
    Tap::new(SPACE, owner, request.as_str())
}

pub(super) fn did<T>(tapped: Tapped<T>) -> Reply<Did<T>> {
    match tapped {
        Tapped::Done(done) => Ok(Did::Now(done)),
        Tapped::Repeat(about) => Ok(Did::Before(about)),
        Tapped::Refused(why) => Err(refused(why)),
    }
}

pub fn outdated(what: &str) -> Refusal {
    Refusal::new(Problem::Outdated, format!("{what} Look at it again."))
}

/// The owner archived this project, so nothing in it can be read or changed.
pub(super) fn archived(project: &str) -> Refusal {
    Refusal {
        archived_project: Some(project.into()),
        ..refused(No::ProjectArchived)
    }
}

/// One request ID stands for one tap.
pub fn sent_before() -> Refusal {
    let why = "This was already sent with something else in it. Reload the page and try again.";
    Refusal::new(Problem::Invalid, why)
}

pub(super) fn refused(why: No) -> Refusal {
    let (problem, words) = match why {
        No::Conflict => return sent_before(),
        No::Missing => return nothing_here("thing any more, or it does not belong here"),
        No::SignedOut => (
            Problem::Outdated,
            "An account signed out. Check who is signed in and try again.",
        ),
        No::EffectsChanged => (Problem::Outdated, "This changed. Look again."),
        No::Outdated => return outdated("This has changed since the page showed it."),
        No::NoteNeeded => (
            Problem::Invalid,
            "Write a note, so the next worker knows why.",
        ),
        No::AlreadyGiven => (
            Problem::Outdated,
            "An agent got this message or can have got it, so it stays as it is. Write another one.",
        ),
        No::ThreadBegins => (
            Problem::Invalid,
            "The thread begins with this message, so it stays. You can change it.",
        ),
        No::Held => (
            Problem::Blocked,
            "Somebody holds this merge, so nothing was merged. Take the hold away first.",
        ),
        No::HoldUnknown => (
            Problem::Blocked,
            "Nobody can tell now whether somebody holds this merge, so nothing was merged. Look at it again.",
        ),
        No::BelowNotMerged(title) => {
            return Refusal::new(Problem::Blocked, super::holds::merge_below(&title));
        }
        No::StillUnsure => (
            Problem::Blocked,
            "Nobody knows whether this happened before. Say so first, or try it again there.",
        ),
        No::AlreadyAsked(at) => {
            let words = format!(
                "This was asked for already, at {}. Wait for what comes of it.",
                show::moment(at)
            );
            return Refusal::new(Problem::Blocked, words);
        }
        No::AtWork(link) => {
            let link = link.map_or_else(String::new, |link| format!(" It is at {link}."));
            let words = format!(
                "What this would ask for is at work already, and nobody asked for that here. Wait \
                 until it has ended.{link}"
            );
            return Refusal::new(Problem::Blocked, words);
        }
        No::PartsUnknown => (
            Problem::Blocked,
            "Nobody can tell now what is at work there, so the outcome could be the one of an \
             earlier run. Look again, and try it then.",
        ),
        No::BeingSent => (
            Problem::Blocked,
            "A later commit is on its way to this pull request. Wait until it is there.",
        ),
        No::AskedFor => (
            Problem::Blocked,
            "Something was asked for at this pull request that changes it as a whole, such as its \
             merge. Wait for what comes of it, or say there how it went.",
        ),
        No::DoneMeanwhile => return outdated("This was done meanwhile."),
        No::PhaseDone => (
            Problem::Blocked,
            "This phase is accepted. Reopen it first if something has to change.",
        ),
        No::PhaseLeftOut => (
            Problem::Blocked,
            "You went on without this phase. Bring it back first.",
        ),
        No::AlreadySent => (
            Problem::Blocked,
            "This work was sent without these phases, or can have been, so they cannot be brought \
             back.",
        ),
        No::AlreadyMerged => (
            Problem::Blocked,
            "This work is merged, so the phases that it went on without cannot be brought back. \
             What is still to do needs another task.",
        ),
        No::PhaseBlocked(Blocker::NotApproved) => (
            Problem::Blocked,
            "What this phase works from is not approved yet. Approve that first.",
        ),
        No::NoDesign => (
            Problem::Blocked,
            "This is the brief. An agent designs in this task first, or you write the design yourself.",
        ),
        No::NotReviewed => (
            Problem::Blocked,
            "No review of this design is complete. Have it reviewed, or approve it without a review.",
        ),
        No::PhaseBlocked(Blocker::PreviousPhase) => {
            (Problem::Blocked, "Accept the phase before this one first.")
        }
        No::PhaseBlocked(Blocker::OtherTask) => {
            (Problem::Blocked, "This phase still waits for another task.")
        }
        No::PhaseBlocked(Blocker::ReadAgain) => (
            Problem::Blocked,
            "Another brief that this one builds on has changed. Read this one again first.",
        ),
        No::PhaseBlocked(Blocker::MergeUnconfirmed) => {
            (Problem::Blocked, super::show::MERGE_UNCONFIRMED)
        }
        No::PhaseBlocked(Blocker::ChangeBelow) => (
            Problem::Blocked,
            "The change that this one stands on has to be accepted first.",
        ),
        No::PhaseBlocked(Blocker::OtherChange) => (
            Problem::Blocked,
            "The agent of this task works on another change now. One comes after the other.",
        ),
        No::Answer(why) => return not_answered(why),
        No::Handoff(why) => (Problem::Blocked, show::blocked(why)),
        No::AtLimit => (
            Problem::Blocked,
            "Its account has reached its limit for now, so it could not go on. It still works, and \
             nothing was sent. Queue your words instead.",
        ),
        No::SomebodyElse => (
            Problem::Blocked,
            "Another person is signed in to its account now than when it began, or nobody can say who. So \
             it could not go on. It still works, and nothing was sent. Queue your words instead.",
        ),
        No::NothingToGoOn => (
            Problem::Blocked,
            "It has only begun, or its thread is too long to go on. So it still works, and \
             nothing was sent. Queue your words, or try this again in a moment.",
        ),
        No::ChecksNotPassed => (
            Problem::Blocked,
            "Not every check has passed. Say that you accept it anyway, or wait.",
        ),
        No::ReviewKeepsChecks => (
            Problem::Blocked,
            "Which checks run on this pull request was chosen when its review started. For others, \
             start another review.",
        ),
        No::NotForLeads => (
            Problem::Blocked,
            "This question comes from the review of somebody else's copy, so no Lead reads it. \
             Answer it yourself.",
        ),
        No::LaterPhaseRunning => (
            Problem::Blocked,
            "A later phase is running. Stop it first, because its work would start over.",
        ),
        No::NoLead => (Problem::Blocked, "This project has no Lead."),
        No::Dropped => (
            Problem::Blocked,
            "This task was dropped. Take it up again first.",
        ),
        No::ProjectArchived => (
            Problem::Blocked,
            "You archived this project. Bring it back first.",
        ),
        No::StillRuns => (
            Problem::Busy,
            "Something of this project is still stopping, so nothing was deleted. Try again in a \
             moment.",
        ),
        No::EditsNotKept => (
            Problem::Busy,
            "Orchard still keeps what a worker left unsaved, so nothing was deleted. Try again in a \
             moment.",
        ),
        No::WaitedFor(title) => {
            let words = format!(
                "“{title}” in another project waits for a task in this one. Take that wait away \
                 first. Nothing was deleted."
            );
            return Refusal::new(Problem::Blocked, words);
        }
        No::KeyTaken { key, by, now } => {
            let words = match (by, now) {
                (Some(name), true) => format!("“{name}” has the key {key}. Choose another one."),
                (Some(name), false) => format!(
                    "“{name}” had the key {key} before, and its old links still use it. Choose \
                     another one."
                ),
                (None, _) => format!(
                    "A project that you deleted had the key {key}. An old link must not lead to \
                     another task, so choose another one."
                ),
            };
            return Refusal::new(Problem::Blocked, words);
        }
        No::ArchiveBlocked { half_sent, flags } => {
            let mut why = match (half_sent.first(), flags.first()) {
                (Some(request), _) => Refusal::new(
                    Problem::Blocked,
                    format!(
                        "The pull request of “{}” did not get to its end. Finish it or leave it as it is first.",
                        request.title
                    ),
                ),
                (_, Some(flag)) => refused(No::FlagIsOpen(flag.flag.clone())),
                _ => return outdated("Something in this project changed meanwhile."),
            };
            why.archive_blocked = Some(show::archive_blocked(half_sent, flags));
            return why;
        }
        No::HasStarted(phase) => {
            let words = format!("{phase} has already started. Stop it there.");
            return Refusal::new(Problem::Blocked, words);
        }
        No::TooManyTries => (
            Problem::Invalid,
            "Orchard sends work back 3 times at most. Choose a smaller number.",
        ),
        No::NobodyNamed => (
            Problem::Blocked,
            "This tool does not say who is signed in at the moment. So nothing can start by itself \
             on it, only with a tap on Start.",
        ),
        No::Schedule(why) | No::Changes(why) => return Refusal::new(Problem::Invalid, why),
        No::FlagIsOpen(title) => {
            let words = format!(
                "Orchard still watches the flag “{title}”, and somebody can have it. Turn it off or \
                 move it yourself first, on the page of its task."
            );
            return Refusal::new(Problem::Blocked, words);
        }
        No::InitiativeComplete(name) => {
            let words = format!("“{name}” is complete. Open it again first.");
            return Refusal::new(Problem::Blocked, words);
        }
    };
    Refusal::new(problem, words)
}

fn not_answered(why: Refused) -> Refusal {
    let (problem, words) = match why {
        Refused::Closed => (
            Problem::Outdated,
            "This question is closed, because its brief was approved again.",
        ),
        Refused::Answered => (Problem::Outdated, "This question is answered already."),
        Refused::Reworded => (
            Problem::Outdated,
            "This question changed since the page showed it. Read it again.",
        ),
        Refused::DesignChanged => (
            Problem::Outdated,
            "The brief was approved again since this was asked. Read the question again.",
        ),
        Refused::NotOffered => (
            Problem::Invalid,
            "This question does not offer that answer.",
        ),
        Refused::NoteNeeded => (Problem::Invalid, "Write what your answer is."),
        Refused::OwnerDecides | Refused::NotWithLead | Refused::BasisNeeded => {
            (Problem::Forbidden, "This answer is not possible here.")
        }
    };
    Refusal::new(problem, words)
}

fn seen(requests: Vec<SeenRequest>) -> Vec<(String, i64)> {
    let requests = requests.into_iter();
    requests.map(|seen| (seen.id, seen.version)).collect()
}

fn approved_checks(
    on: Option<bool>,
    shown: Option<Vec<CheckCommand>>,
) -> Reply<Option<Vec<store::ProjectCheck>>> {
    match (on, shown) {
        (Some(true), Some(checks)) => Ok(Some(show::stored_checks(checks))),
        (Some(true), None) => Err(outdated("Read the checks again before approving.")),
        _ => Ok(None),
    }
}

fn seen_checks(checks: Vec<SeenCheck>) -> Vec<store::CheckShown> {
    let checks = checks.into_iter();
    checks
        .map(|check| (check.name, show::shown_check(check.state), check.attempt))
        .collect()
}

/// What the page knew about the pause of the project. Only a tap about a task has its number too.
pub(super) fn pause_shown(pause: Option<i64>, pace: Option<i64>) -> PauseShown {
    PauseShown {
        number: pause.unwrap_or(0),
        pace: pace.unwrap_or(0),
    }
}

pub(super) fn starts_shown(shown: &StartsShown) -> store::StartsShown {
    store::StartsShown {
        number: shown.number,
        holds: shown.holds,
    }
}

fn goes_on<'a>(on: &'a Continues, asks: &'a store::Asks) -> store::GoesOn<'a> {
    store::GoesOn {
        account: &on.account_id,
        asks,
        plan: on.plan,
        newest: on.newest,
        pause: pause_shown(on.pause, on.pace),
        without: on.without.as_deref(),
        starts_from: &on.starts_from,
    }
}

struct Selections {
    first: Vec<store::FindingChosen>,
    others: Vec<(String, Vec<store::FindingChosen>)>,
}

fn sends<'a>(
    findings: Option<&'a SendFindings>,
    chosen: &'a Selections,
    continues: Option<&'a Continues>,
    asks: &'a store::Asks,
) -> Option<store::Sends<'a>> {
    (findings.is_some() || continues.is_some()).then(|| store::Sends {
        findings: findings.map(|sent| (&*sent.review_id, chosen.first.as_slice())),
        others: &chosen.others,
        round: findings.and_then(|sent| sent.round),
        goes_on: continues.map(|on| goes_on(on, asks)),
    })
}

fn workers(shown: &[SeenWorker]) -> Vec<(String, i64)> {
    let shown = shown.iter();
    shown.map(|w| (w.phase_id.clone(), w.generation)).collect()
}

fn messages(shown: &[Id]) -> Reply<Vec<i64>> {
    let why = "The page named a message that Orchard does not know.";
    show::deliveries(shown).ok_or_else(|| Refusal::new(Problem::Invalid, why))
}

fn opens(shown: &Option<SeenInitiative>) -> Option<(&str, i64)> {
    shown.as_ref().map(|one| (&*one.id, one.version))
}

pub(super) fn new_phase(step: &orchard_packs::Step) -> NewPhase<'_> {
    NewPhase {
        name: &step.name,
        part_of: step.phase.as_deref(),
        shares_agent: step.shares_agent(),
        parallel: step.parallel == Some(true),
        designs: step.is_design(),
        purpose: &step.purpose,
        proof: &step.proof,
        read_only: step.read_only,
        review: step.is_review(),
        skills: &step.skills,
    }
}

pub(super) fn needs_words(what: &str, text: &str) -> Reply<()> {
    if text.trim().is_empty() {
        let message = format!("{what} is empty.");
        return Err(Refusal::new(Problem::Invalid, message));
    }
    Ok(())
}

/// Counts as a browser does, so that the page can say the same before the tap.
pub(super) fn fits(what: &str, text: &str, most: usize) -> Reply<()> {
    let long = text.encode_utf16().count();
    if long <= most {
        return Ok(());
    }
    let message = format!("{what} has {long} characters. At most {most} are possible.");
    Err(Refusal::new(Problem::Invalid, message))
}

/// A design from before there was an end can still be corrected, but not grow.
fn most_for(now: &str) -> usize {
    LONGEST_DESIGN.max(now.encode_utf16().count())
}

/// The results the owner saw have to be exactly those that the worker will be told about.
fn same_earlier(view: &TaskView, position: usize, shown: &[Id]) -> Reply<()> {
    same_results(&told(view, position)?, shown)
}

fn same_results(told: &BTreeSet<Id>, shown: &[Id]) -> Reply<()> {
    if *told == shown.iter().cloned().collect() {
        return Ok(());
    }
    Err(outdated("An earlier phase has another result now."))
}

impl Orchard {
    pub(super) async fn around(&self, project: Option<&ProjectView>) -> Reply<Around> {
        let head = match project {
            Some(project) => self.head(project).await,
            None => None,
        };
        let waits = self.store.news_waits(SPACE, None).await?;
        let mut stuck = self.current_stuck().await?;
        let (accounts, limits) = self.accounts_with_waits().await?;
        for (phase, (_, account)) in &limits.sign_ins {
            if let Some(why) = self.tools.why_not(account) {
                stuck.insert(
                    phase.clone(),
                    show::StartWait {
                        why,
                        project_limit: false,
                    },
                );
            }
        }
        Ok(Around {
            limits,
            accounts: accounts.into_iter().map(|one| (one.id, one.name)).collect(),
            head,
            running: project.and_then(|project| self.running_check(&project.id)),
            owed: self.store.owed(SPACE).await?,
            given: (self.store.given_branches(SPACE).await?)
                .into_iter()
                .collect(),
            kept: self.kept_folders().await?,
            last_signs: self.live.last_signs(),
            hears: self.live.all_hear(),
            products: self.products.clone(),
            no_room: self.live.waiting(),
            checks_wait: project.and_then(|project| self.checks_wait(&project.id)),
            stuck,
            news_waits: (waits.into_iter())
                .map(|wait| (wait.phase.clone(), wait))
                .collect(),
            news: self.store.news_for_owner_except(SPACE, show::QUIET).await?,
            actions: self.store.open_actions(SPACE).await?,
            rollouts: {
                let mut all = self.store.rollouts(SPACE).await?;
                all.extend(self.store.rollouts_left_behind(SPACE).await?);
                all
            },
            ends: self.ends_for_owner().await?,
            outside: self.titles_of_artifacts().await?,
            chosen: Vec::new(),
            by_lead: BTreeMap::new(),
            without: BTreeMap::new(),
            unasked: self.unasked(),
            panels: self.panels.clone(),
            copied: project.map(|project| Copied {
                repo: project.repo.clone().into(),
                copy: self.places.project(&project.id),
            }),
        })
    }

    fn summaries(&self, tasks: &[store::TaskLine]) -> Vec<TaskSummary> {
        let no_room = self.live.waiting();
        let tasks = tasks.iter().map(show::summary);
        tasks.map(|task| show::with_room(task, &no_room)).collect()
    }

    /// Ends the runs that the store has cut off, because the owner ended what they are for. The same
    /// tap again ends all that are cut off and still here. If the first one broke off in between,
    /// no other tap could end them. `recorded` is the point where a test breaks it off.
    pub(super) async fn end_cut_off(
        &self,
        done: Did<Vec<store::Worker>>,
        recorded: &str,
        why: Why,
    ) -> Reply<()> {
        let cut_off = match done {
            Did::Now(cut_off) => {
                fault::point(recorded);
                if fault::fails(recorded) {
                    return Err(Refusal::new(Problem::Failed, "A test wants this to fail."));
                }
                cut_off
            }
            Did::Before(_) => self.store.still_cut_off(SPACE).await?,
        };
        for worker in &cut_off {
            self.halt(worker, why);
        }
        Ok(())
    }

    /// The owner starts work and knew this pause, or none. In a paused project it is about one task
    /// or the Lead only, so they have to have read that. The store compares it again.
    pub(super) async fn same_pause(&self, project: &str, shown: Option<i64>) -> Reply<()> {
        let now = self.project_view(project).await?.pause.open();
        if now == shown.unwrap_or(0) {
            return Ok(());
        }
        Err(outdated(if now == 0 {
            "The project is not paused any more."
        } else {
            "The project is paused now."
        }))
    }

    pub(super) async fn full_task(&self, task: &str) -> Reply<Task> {
        // Many actions return this view. Keeping it inline in each one overflows
        // a debug worker's stack when the demo plays several actions together.
        Box::pin(self.read_full_task(task)).await
    }

    async fn read_full_task(&self, task: &str) -> Reply<Task> {
        let view = self.task_view(task).await?;
        let project = self.project_view(&view.summary.project).await?;
        let mut around = self.around(Some(&project)).await?;
        around.chosen = self.store.chosen_before(SPACE, task).await?;
        around.by_lead = self.store.lead_may_accept(SPACE, task).await?;
        around.without = self.all_without(&view, &project, &around).await?;
        let mut shown = show::task(&view, &around);
        if brief::snapshot(&view).is_ok_and(|s| s.workflow.id == BUILD)
            && self
                .store
                .newer_workflow_copy(SPACE, &view.summary.project, BUILD, &view.snapshot)
                .await?
        {
            shown
                .workflow_version
                .get_or_insert_with(|| "Supplied version".into())
                .push_str(" (newer copy saved)");
        }
        let mut grants = super::needs_person::Grants::default();
        self.show_review_repairs(&view, &mut shown, &mut grants)
            .await?;
        let kept = self.store.kept_at_task(SPACE, task).await?;
        shown.kept = kept.iter().map(super::needs_person::kept).collect();
        let mut shown = self.with_named_changes(shown, &view).await?;
        shown.rules_rest = self.rules_rest(RestsAt::Task(task)).await?.pop();
        let shown = self.with_rollouts(shown, &mut grants).await?;
        let mut shown = self.with_artifacts(shown, &mut grants).await?;
        if let Ok(snapshot) = brief::snapshot(&view) {
            let rules = self.store.task_limits(SPACE, task).await?;
            if shown.design.publication.is_some() {
                self.opening_on_task(&project, &view, &mut grants).await?;
            }
            shown.limits = Some(super::needs_person::on_task(
                &rules,
                &snapshot.workflow,
                &shown,
                grants,
            ));
        }
        self.show_approval_effects(task, &view, &project, &mut shown)
            .await?;
        Ok(shown)
    }

    /// What only the Host can say about one change, because the store knows no artifact types.
    async fn finish_facts(
        &self,
        view: &store::OneChange,
        project: &ProjectView,
        facts: &mut ChangeFacts,
    ) -> Reply<()> {
        if let (Some(sent), Some(one)) = (&mut facts.pull_request, &view.line.sending) {
            if sent.state == SendingState::Half {
                let (named, artifact) = (one.named.as_ref(), one.artifact.as_ref());
                let becomes = self.counts_for(view, &one.what, named, artifact).await?;
                sent.becomes = becomes.map(|becomes| crate::types::Becomes {
                    opens: one.what.opens.is_some(),
                    ..becomes
                });
            }
            sent.before_yes = one.of_design && view.line.result.is_none();
        }
        facts.wish = self.wish_on_page(view, project).await?;
        facts.said_no = self.no_on_page(&view.line.id, &project.id).await?;
        let task = &view.summary.id;
        if !view.line.is_out
            && (view.line.rest.is_some() || !view.optional.is_empty())
            && let Some(result) = earlier_result(view)
        {
            let due = self.store.on_acceptance(SPACE, task, &result.id).await?;
            let openings = self.openings(task, project, due.as_ref()).await?;
            let merges = self.consequences(view, &result, None).await?;
            let after = after_acceptance(view, &result, project, openings, merges);
            if !view.optional.is_empty() && after.accept.is_empty() {
                facts.after_approval = Some(Box::new(after.clone().for_approval(&result)));
            }
            facts.after_ending = Some(Box::new(after));
        }
        if let Some(result) = final_result(view) {
            let due = self.store.on_acceptance(SPACE, task, &result.id).await?;
            let openings = self.openings(task, project, due.as_ref()).await?;
            if let Some(wish) = &mut facts.wish
                && wish.state == WishState::Waits
            {
                wish.allowed = due
                    .as_ref()
                    .filter(|_| openings.0.is_some())
                    .is_some_and(|one| one.wish.as_ref() == Some(&wish.id))
                    .then_some(true);
            }
            let merges = self.consequences(view, &result, None).await?;
            facts.after_acceptance = Some(Box::new(after_acceptance(
                view, &result, project, openings, merges,
            )));
        }
        Ok(())
    }

    fn show_project(&self, view: &ProjectView) -> Project {
        let prepared = self.places.prepared(&view.id);
        let (unseen, running) = (self.never_seen(view), self.running_check(&view.id));
        let asked = self.asked(view);
        let mut shown = show::project(view, &asked, &prepared, unseen, running);
        if let Some(lead) = &mut shown.lead
            && lead.starts_itself
            && lead.detail.is_none()
        {
            lead.detail = match lock(&self.lead_model_waits).get(&view.id) {
                Some(super::beforehand::WaitReason::Project { .. }) => {
                    view.usage.limits.warning().map(|why| why.to_string())
                }
                Some(super::beforehand::WaitReason::Other(why)) => Some(why.clone()),
                None => None,
            };
        }
        if let (Some(lead), Some(shown)) = (&view.lead, &mut shown.lead)
            && let Some(run) = &mut shown.run
            && run.ending.is_none()
        {
            run.hears = self.live.hears(&lead.phase, run.generation);
        }
        shown
    }

    async fn rank(&self, owner: &str, of: Ranks<'_>, set: SetPriority) -> Reply<()> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &set.request_id);
        let [new, was] = [set.priority, set.was].map(|one| one.map(show::by_priority));
        did(self.store.set_priority(tap, of, new, was).await?)?;
        self.changed();
        Ok(())
    }

    async fn full_project(&self, project: &str) -> Reply<Project> {
        let view = self.project_view(project).await?;
        Ok(self.show_project(&view))
    }

    /// The task of a phase. Nothing here is about one that has none.
    pub(super) async fn task_of(&self, phase: &str) -> Reply<String> {
        let place = self.store.place(SPACE, phase).await?;
        match place {
            Some(RunFor::Task { task, .. }) => Ok(task),
            Some(
                RunFor::Lead { .. }
                | RunFor::Thread
                | RunFor::Logs { .. }
                | RunFor::ReviewRequest { .. },
            )
            | None => Err(nothing_here("phase")),
        }
    }

    /// The same with the phase's place among the others.
    pub(super) async fn phase_in_task(&self, phase: &str) -> Reply<(TaskView, usize)> {
        let view = self.task_view(&self.task_of(phase).await?).await?;
        let position = view.phases.iter().position(|p| p.id == phase);
        let position = position.ok_or_else(|| nothing_here("phase"))?;
        // Says so if the owner archived it.
        self.project_view(&view.summary.project).await?;
        Ok((view, position))
    }

    /// The receipt selects the endings on this tap. Only the Host chooses the sources
    /// to read. The transaction below compares the entire list, including any omission.
    async fn read_before_finishing(
        &self,
        view: &TaskView,
        choice: Acceptance,
        seen: Option<&[AcceptanceFact]>,
    ) -> Reply<()> {
        let mut pending: Vec<_> = seen
            .unwrap_or_default()
            .iter()
            .filter(|fact| fact.kind == AcceptanceKind::Exposure)
            .collect();
        if pending.is_empty() {
            return Ok(());
        }
        let mut flags = BTreeSet::new();
        for line in &view.lines {
            let Some(one) = view.change(Some(&line.id)) else {
                continue;
            };
            let Some(result) = choice.result(&one) else {
                continue;
            };
            let prefix = format!("{}{}@", effect_prefix(&one, &result), result.id);
            let Some(at) = pending
                .iter()
                .position(|fact| fact.target.starts_with(&prefix))
            else {
                continue;
            };
            let Some((_, binding)) = self.binding_for(&one, choice.revision()).await? else {
                continue;
            };
            pending.swap_remove(at);
            if let Some(id) = self.store.flag_to_read(SPACE, &binding).await? {
                flags.insert(id);
            }
        }
        if !pending.is_empty() {
            return Err(refused(store::Refusal::EffectsChanged));
        }
        if !flags.is_empty() {
            let all = self.all_kinds().await?;
            for id in flags {
                // A failed reading is also an answer to show. No look while holding the writer.
                let _ = self.look_now(&all, &id).await;
            }
        }
        Ok(())
    }

    /// Everything that a tap on a result does here. Whatever it sends comes after this.
    async fn ending_agrees(
        &self,
        task: &str,
        endings: Vec<(String, Option<store::ToCreate>)>,
        choice: Acceptance,
        seen: &[AcceptanceFact],
    ) -> bool {
        let mut all = vec![];
        for (id, due) in endings {
            let Ok((true, list)) = self.effects_now(task, &id, due, choice).await else {
                return false;
            };
            all.extend(list);
        }
        all == seen
    }

    async fn effects_now(
        &self,
        task: &str,
        id: &str,
        due: Option<store::ToCreate>,
        choice: Acceptance,
    ) -> Reply<(bool, Vec<AcceptanceFact>)> {
        let view = self.task_view(task).await?;
        let Some(view) = view.change_of_result(id).or_else(|| {
            choice.revision()?;
            let line = view
                .lines
                .iter()
                .find(|line| line.is_out && line.ending.as_ref().is_some_and(|end| end.id == id))?;
            view.change(Some(&line.id))
        }) else {
            return Ok((false, vec![]));
        };
        let candidate = choice.result(&view);
        let Some(result) = candidate.filter(|result| result.id == id) else {
            return Ok((false, vec![]));
        };
        let project = self.project_view(&view.summary.project).await?;
        let openings = self.openings(task, &project, due.as_ref()).await?;
        let merges = self.consequences(&view, &result, choice.revision()).await?;
        let after = after_acceptance(&view, &result, &project, openings, merges);
        let after = match choice {
            Acceptance::Approving(_) => after.for_approval(&result),
            _ => after,
        };
        Ok((true, after.facts(choice)))
    }

    pub(super) async fn decide(
        &self,
        owner: &str,
        phase: &str,
        decision: ResultDecision,
        pending: Option<&str>,
        choice: Acceptance,
    ) -> Reply<()> {
        let account = decision.continues.as_ref().map(|on| on.account_id.as_str());
        let sign_ins = self.store.sign_ins(SPACE, account.as_slice()).await?;
        let tap = tap(owner, &decision.request_id).checking(&sign_ins);
        let tap = decision
            .continues
            .as_ref()
            .map_or(tap, |on| tap.starting(&on.warning));
        let (view, position) = self.phase_in_task(phase).await?;
        let result = view.summary.phases[position].result.as_ref();
        let own = result.is_some_and(|result| result.id == decision.result_id);
        if !own && !self.store.was_made(tap).await? {
            return Err(outdated("This phase has another result now."));
        }
        let checks = seen_checks(decision.checks);
        let despite_checks = decision.despite_checks.unwrap_or(false);
        let verdict = match decision.decision {
            Verdict::Accept => store::Verdict::Accept { despite_checks },
            Verdict::OnlyAccept => store::Verdict::OnlyAccept { despite_checks },
            Verdict::SendBack => store::Verdict::SendBack,
        };
        if own && decision.decision != Verdict::SendBack && !self.store.was_made(tap).await? {
            self.read_before_finishing(&view, choice, decision.effects.as_deref())
                .await?;
        }
        let mut touched = None;
        if own
            && decision.decision != Verdict::SendBack
            && let Some(base) = &view.phases[position].base
            && base != &decision.commit
            && let Some(result) =
                result.filter(|result| result.commit == decision.commit && result.looked.is_none())
        {
            let ran = self
                .store
                .checks_on_result(SPACE, phase, &result.commit)
                .await?;
            fault::point("owner compares files");
            let read = self.touched(&view.summary.project, base, &result.commit, &ran);
            touched = Some(
                read.await
                    .unwrap_or_else(|_| orchard_core::touched::Touched::unknown()),
            );
        }
        let turn = self.owner_turn.lock().await;
        if !self.store.was_made(tap).await? {
            let (now, at) = self.phase_in_task(phase).await?;
            let same = now.summary.phases[at]
                .result
                .as_ref()
                .zip(result)
                .is_some_and(|(new, old)| {
                    new.id == old.id
                        && new.generation == old.generation
                        && new.commit == old.commit
                        && new.publication == old.publication
                        && new.revision == old.revision
                });
            if !same || now.phases[at].base != view.phases[position].base {
                return Err(outdated("This phase has another result now."));
            }
        }
        let decide = Decide {
            touched: touched.as_ref(),
            result: &decision.result_id,
            commit: &decision.commit,
            publication: decision.publication,
            checks: &checks,
            verdict,
            note: decision.note.as_deref().unwrap_or_default(),
        };
        let (findings, continues) = (decision.findings.as_ref(), decision.continues.as_ref());
        let (chosen, asks) = self.sent(tap, findings, continues).await?;
        let done = match (sends(findings, &chosen, continues, &asks), pending) {
            (None, None) if decision.decision == Verdict::SendBack => {
                self.store.decide(tap, decide).await?
            }
            (None, _) => {
                // Older pages knew only ordered steps. No missing answer may finish a group.
                let together = view.change_reviews.iter().any(|review| {
                    review.result == decision.result_id && !review.reviewers.is_empty()
                });
                let seen = decision.effects.unwrap_or_default();
                let list = serde_json::to_string(&seen).expect("acceptance facts are JSON");
                self.store
                    .decide_after(tap, decide, pending, &list, |due| async {
                        Box::pin(self.effects_now(
                            &view.summary.id,
                            &decision.result_id,
                            due,
                            choice,
                        ))
                        .await
                        .is_ok_and(|(finishes, now)| {
                            now == seen
                                && decision
                                    .finishes
                                    .map_or(!together || !finishes, |shown| shown == finishes)
                        })
                    })
                    .await?
            }
            (Some(back), None) => self.store.send_back_with(tap, decide, back).await?,
            (Some(_), Some(_)) => return Err(outdated("Only an accepted result can be sent.")),
        };
        did(done)?;
        drop(turn);
        if decision.decision != Verdict::SendBack {
            fault::point("accept recorded");
            self.forget_soon.notify_one();
            // Before anyone hears of it, because the page then says that the branch is there.
            self.give_result(&decision.result_id).await;
        }
        self.changed();
        Ok(())
    }

    /// What goes with a tap that sends a result back or opens its phase again.
    async fn sent(
        &self,
        tap: Tap<'_>,
        findings: Option<&SendFindings>,
        continues: Option<&Continues>,
    ) -> Reply<(Selections, store::Asks)> {
        if let Some(on) = continues
            && !self.store.was_made(tap).await?
        {
            self.can_go_on(on).await?;
        }
        let chosen = findings.iter().flat_map(|sent| &sent.chosen).cloned();
        let asks = continues.and_then(|on| on.asks.as_ref());
        let others = findings
            .and_then(|one| one.others.as_deref())
            .unwrap_or_default();
        let choices = Selections {
            first: chosen.map(show::chosen).collect(),
            others: others
                .iter()
                .map(|one| {
                    (
                        one.review_id.clone(),
                        one.chosen.iter().cloned().map(show::chosen).collect(),
                    )
                })
                .collect(),
        };
        Ok((choices, asks::asked(asks)))
    }

    /// Whatever is only in the way for now lets the words wait. On an account of a plugin nothing starts ever
    /// again, so there it would be for good.
    async fn can_go_on(&self, on: &Continues) -> Reply<()> {
        let all = self.accounts_on_current_plans().await?;
        if all
            .iter()
            .any(|one| one.id == on.account_id && one.plugin.is_some())
        {
            self.usable(&on.account_id).await?;
        }
        self.same_person(&on.account_id, &on.signed_in)
    }

    async fn request_view(&self, request: &str) -> Reply<store::RequestView> {
        let request = self.store.request(SPACE, request).await?;
        request.ok_or_else(|| nothing_here("question"))
    }

    async fn talk_of(&self, project: &str, part: LogPart) -> Reply<Vec<LeadMessage>> {
        let talk = match part.after {
            Some(after) => (self.store).talk_after(SPACE, project, after, TALK).await?,
            None => {
                (self.store)
                    .talk_before(SPACE, project, part.before, TALK)
                    .await?
            }
        };
        Ok(talk.into_iter().map(show::talk).collect())
    }

    /// The Lead gets exactly the words that the owner read above their message.
    async fn is_still(&self, project: &str, about: &About) -> Reply<()> {
        let task = self.full_task(&about.task_id).await?;
        if task.summary.project_id == project
            && show::says_about(&task, about).as_ref() == Some(&about.says)
        {
            return Ok(());
        }
        Err(outdated("What your message is about changed."))
    }

    pub(super) async fn lead_phase(&self, project: &str) -> Reply<String> {
        let lead = self.project_view(project).await?.lead;
        Ok(lead.ok_or_else(|| nothing_here("Lead"))?.phase)
    }

    /// What a start needs to know anew. Each can take as long as an owner waits, so they go on side
    /// by side, and before any lock.
    async fn look_and_ask(&self, view: &TaskView, account: &str) -> Reply<Attempt> {
        let attempt = self.attempt(view, StartedBy::Tap);
        let (looked, asked) = tokio::join!(
            self.look_before_start(view, &attempt),
            self.ask_before_start(account)
        );
        looked.and(asked).map(|()| attempt)
    }

    /// Why this account cannot start anything, before anything else is tried.
    pub(super) async fn usable(&self, account: &str) -> Reply<store::AccountView> {
        self.usable_for(account, None).await
    }

    pub(super) async fn usable_for(
        &self,
        account: &str,
        seen: Option<&str>,
    ) -> Reply<store::AccountView> {
        let view = self.account(account).await?;
        self.tools.can_try(account, seen)?;
        Ok(view)
    }

    pub(super) async fn account_on_page(&self, id: &str) -> Reply<Account> {
        let all = self.accounts_on_current_plans().await?;
        let found = all.iter().find(|account| account.id == id);
        Ok(self
            .tools
            .show(found.ok_or_else(|| nothing_here("account"))?, &all))
    }

    pub(super) fn order<'a>(
        &self,
        account: &'a store::AccountView,
        publication: i64,
        plan: i64,
        asks: &'a store::Asks,
    ) -> Order<'a> {
        Order {
            account: &account.id,
            publication,
            plan,
            // Only a tap that starts something compares it.
            pause: PauseShown::default(),
            policy: self.tools.policy(account),
            reach: self.tools.reach(account),
            asks,
        }
    }

    /// Two projects on one branch would take each other's work for their own.
    pub(super) async fn not_connected_yet(&self, git: &str, base: &str) -> Reply<()> {
        let gone = self.store.archived_projects(SPACE).await?;
        if let Some(gone) = gone.iter().find(|p| p.git == git && p.base == base) {
            let why = format!(
                "You archived the project {}, which uses this branch of it. Bring it back instead.",
                gone.name
            );
            return Err(Refusal {
                archived_project: Some(gone.id.clone()),
                ..Refusal::new(Problem::Invalid, why)
            });
        }
        let known = self.store.projects(SPACE).await?;
        match known.iter().find(|p| p.git == git && p.base == base) {
            None => Ok(()),
            Some(same) => Err(Refusal::new(
                Problem::Invalid,
                format!("The project {} already uses this branch of it.", same.name),
            )),
        }
    }

    pub(super) async fn log_of(&self, phase: &str, part: LogPart) -> Reply<Vec<LogLine>> {
        let lines = match part.after {
            Some(after) => self.store.log_after(SPACE, phase, after, LOG_LINES).await?,
            None => {
                let before = self.store.log_before(SPACE, phase, part.before, LOG_LINES);
                before.await?
            }
        };
        Ok(lines.into_iter().map(show::log_line).collect())
    }

    async fn step_of(&self, phase: &str, n: i64) -> Reply<AgentStep> {
        let step = self.store.whole_step(SPACE, phase, n).await?;
        (step.and_then(|step| show::step(&step, false))).ok_or_else(|| nothing_here("step"))
    }

    pub(super) async fn compare(
        &self,
        copy: orchard_runner::Project,
        of: String,
        from: String,
        to: impl FnOnce(&orchard_runner::Project) -> orchard_runner::Result<Option<Commit>>
        + Send
        + 'static,
    ) -> Reply<Changes> {
        let changes = runner(move || {
            let from = Commit::parse(&from)?;
            let Some(to) = to(&copy)? else {
                return Ok(None);
            };
            let changes = copy.changes(&from, &to)?;
            Ok(Some((from, to, changes)))
        });
        let (from, to, changes) = changes.await?.ok_or_else(|| nothing_here("edits"))?;
        let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        let becomes = |kind| match kind {
            Becomes::Program => FileKind::Program,
            Becomes::Ordinary => FileKind::Ordinary,
            Becomes::Link => FileKind::Link,
        };
        let more = changes.more.into_iter().map(|file| ChangedName {
            path: file.path,
            added: count(file.added),
            removed: count(file.removed),
            becomes: file.becomes.map(becomes),
        });
        let files = changes.files.into_iter().map(|file| FileChange {
            path: file.path,
            added: count(file.added),
            removed: count(file.removed),
            patch: file.patch,
            becomes: file.becomes.map(becomes),
        });
        Ok(Changes {
            of,
            from: from.as_str().into(),
            to: to.as_str().into(),
            files: files.collect(),
            more: more.collect(),
        })
    }
}

impl OwnerDesk for Orchard {
    async fn kinds(&self) -> Reply<Kinds> {
        self.show_kinds().await
    }

    async fn bring_kind(&self, _: &str, new: BringKind) -> Reply<Kinds> {
        self.copy_kind(new).await
    }

    async fn take_out_kind(&self, owner: &str, kind: &str, out: TakeOutKind) -> Reply<Kinds> {
        self.take_out(owner, kind, out).await
    }

    async fn agree_to_kind(&self, owner: &str, kind: &str, agree: AgreeToKind) -> Reply<Kinds> {
        self.agree_to_files(owner, kind, agree).await
    }

    async fn take_back_kind(&self, owner: &str, kind: &str, back: TakeBackKind) -> Reply<Kinds> {
        self.take_back_files(owner, kind, back).await
    }

    async fn look_at_override(
        &self,
        _: &str,
        kind: &str,
        look: LookAtOverride,
    ) -> Reply<OverrideLook> {
        self.would_change(kind, look.text.as_deref()).await
    }

    async fn set_override(&self, owner: &str, kind: &str, new: SetOverride) -> Reply<Kinds> {
        self.change_kind(owner, kind, new).await
    }

    async fn remove_override(
        &self,
        owner: &str,
        kind: &str,
        remove: RemoveOverride,
    ) -> Reply<Kinds> {
        self.change_nothing(owner, kind, remove).await
    }

    async fn choose_person(&self, owner: &str, kind: &str, new: ChoosePerson) -> Reply<Kinds> {
        self.choose(owner, kind, new).await
    }

    async fn artifacts(&self) -> Reply<Vec<ArtifactSummary>> {
        self.show_artifacts().await
    }

    async fn find_artifact(&self, text: &str) -> Reply<Found> {
        self.find(&self.all_kinds().await?, text).await
    }

    async fn would_act(
        &self,
        task: &str,
        kind: &str,
        theirs: &str,
        place: &str,
    ) -> Reply<WouldAct> {
        let place = Some(place).filter(|place| !place.is_empty());
        self.task_view(task).await?;
        let all = self.all_kinds().await?;
        let known = all.usable(kind)?;
        let (would, _) = self.rules_once_linked(known, (theirs, place), task).await?;
        Ok(would)
    }

    async fn artifact(&self, artifact: &str) -> Reply<Artifact> {
        self.show_artifact(&self.all_kinds().await?, artifact).await
    }

    async fn link_artifact(&self, owner: &str, new: LinkArtifact) -> Reply<Artifact> {
        self.link(owner, new).await
    }

    async fn see_news(&self, _owner: &str, artifact: &str, see: SeeNews) -> Reply<Artifact> {
        if self.store.see_news(SPACE, artifact, see.newest).await? {
            self.changed();
        }
        self.show_artifact(&self.all_kinds().await?, artifact).await
    }

    async fn look_at_rule(
        &self,
        _owner: &str,
        artifact: &str,
        look: LookAtRule,
    ) -> Reply<RuleLook> {
        self.preview_rule(artifact, look).await
    }

    async fn look_again(&self, _owner: &str, artifact: &str, _look: LookAgain) -> Reply<Artifact> {
        let all = self.all_kinds().await?;
        self.look_now(&all, artifact).await?;
        self.rules_soon(artifact);
        self.show_artifact(&all, artifact).await
    }

    async fn confirm_place(
        &self,
        owner: &str,
        artifact: &str,
        confirm: ConfirmPlace,
    ) -> Reply<Artifact> {
        self.is_there(owner, artifact, confirm).await
    }

    async fn yes_after_draft(
        &self,
        owner: &str,
        artifact: &str,
        yes: YesAfterDraft,
    ) -> Reply<Artifact> {
        self.say_yes_after_draft(owner, artifact, yes).await
    }

    async fn merge_review(&self, artifact: &str) -> Reply<MergeReview> {
        self.open_merge(artifact).await
    }

    async fn decide_changes(
        &self,
        owner: &str,
        task: &str,
        yes: DecideChanges,
    ) -> Reply<ChangeDecisions> {
        self.decide_list(owner, task, yes).await
    }

    async fn confirm_merge(
        &self,
        owner: &str,
        artifact: &str,
        yes: ConfirmMerge,
    ) -> Reply<Artifact> {
        self.accept_and_merge(owner, artifact, yes).await
    }

    async fn withdraw_merge(
        &self,
        owner: &str,
        artifact: &str,
        end: WithdrawMerge,
    ) -> Reply<Artifact> {
        self.take_back_merge(owner, artifact, end).await
    }

    async fn hold_merge(&self, owner: &str, artifact: &str, new: HoldMerge) -> Reply<Artifact> {
        self.hold_by_owner(owner, artifact, new).await
    }

    async fn end_hold(&self, owner: &str, artifact: &str, end: EndHold) -> Reply<Artifact> {
        self.end_hold_by_owner(owner, artifact, end).await
    }

    async fn let_move(&self, owner: &str, task: &str, new: LetMove) -> Reply<Task> {
        self.let_move_by_owner(owner, task, new).await
    }

    async fn let_logs_go(&self, owner: &str, task: &str, new: LetLogsGo) -> Reply<Task> {
        self.let_logs_go_by_owner(owner, task, &new).await
    }

    async fn move_rollout(&self, owner: &str, rollout: &str, new: MoveRollout) -> Reply<Task> {
        self.move_by_owner(owner, rollout, new).await
    }

    async fn end_flag(&self, owner: &str, rollout: &str, new: EndFlag) -> Reply<Task> {
        self.end_by_owner(owner, rollout, new).await
    }

    async fn act(&self, owner: &str, artifact: &str, new: ActOnArtifact) -> Reply<ArtifactAction> {
        self.act_for_owner(owner, artifact, new).await
    }

    async fn decline_action(
        &self,
        owner: &str,
        id: &str,
        no: DeclineAction,
    ) -> Reply<ArtifactAction> {
        self.decline(owner, id, no).await
    }

    async fn settle_action(
        &self,
        owner: &str,
        id: &str,
        said: SettleAction,
    ) -> Reply<ArtifactAction> {
        self.say_happened(owner, id, said).await
    }

    async fn change_link(&self, owner: &str, link: &str, new: ChangeLink) -> Reply<Artifact> {
        self.set_link(owner, link, new).await
    }

    async fn allow_earlier(&self, owner: &str, new: AllowEarlier) -> Reply<AccessResult> {
        let turn = self.owner_turn.lock().await;
        let kinds = self.linked().await?.for_access();
        let answers: Vec<_> = new
            .links
            .into_iter()
            .map(|one| store::AccessAnswer {
                link: one.link_id,
                shown: one.shown,
                allow: one.allow,
            })
            .collect();
        let reply = did(self
            .store
            .allow_earlier(tap(owner, &new.request_id), &answers, &kinds, now())
            .await?)?;
        drop(turn);
        let skipped = match reply {
            Did::Before(about) => serde_json::from_str(&about)
                .map_err(|_| outdated("The earlier answer is missing."))?,
            Did::Now(skipped) => {
                self.changed();
                for answer in answers
                    .iter()
                    .filter(|a| a.allow && !skipped.contains(&a.link))
                {
                    if let Ok(id) = self.store.artifact_of_link(SPACE, &answer.link).await {
                        self.rules_soon(&id);
                    }
                }
                skipped
            }
        };
        Ok(AccessResult { skipped })
    }

    async fn set_task_access(
        &self,
        owner: &str,
        link: &str,
        set: SetTaskAccess,
    ) -> Reply<Artifact> {
        self.allow_at_link(owner, link, set).await
    }

    async fn unlink(&self, owner: &str, link: &str, un: Unlink) -> Reply<Artifact> {
        self.end_link(owner, link, un).await
    }

    async fn handle_news(&self, owner: &str, link: &str, handle: HandleNews) -> Reply<Artifact> {
        self.handle(owner, link, handle).await
    }

    async fn rules(&self, project: &str) -> Reply<Rules> {
        self.show_rules(project).await
    }

    async fn set_rule(&self, owner: &str, project: &str, new: SetRule) -> Reply<Rules> {
        self.keep_rule(owner, project, new).await
    }

    async fn end_rules(&self, owner: &str, project: &str, end: EndRules) -> Reply<Rules> {
        self.stop_rules(owner, project, end).await
    }

    async fn may_create(&self, project: &str) -> Reply<MayCreate> {
        self.show_may_create(project).await
    }

    async fn may_draft(&self, task: &str) -> Reply<MayDraft> {
        let view = self.task_view(task).await?;
        self.show_may_draft(&view.summary.project, Some(&view))
            .await
    }

    async fn may_draft_list(&self, project: &str) -> Reply<MayDraft> {
        self.show_may_draft(project, None).await
    }

    async fn set_may_create(
        &self,
        owner: &str,
        project: &str,
        set: SetMayCreate,
    ) -> Reply<MayCreate> {
        self.keep_may_create(owner, project, set).await
    }

    async fn panel(&self, address: &str) -> Reply<String> {
        let gone = || Refusal::new(Problem::NotFound, "This panel is not there any more.");
        let of = self.panels.kind_at(address).ok_or_else(gone)?;
        let file = match super::evidence::page_named(&of) {
            Some(page) => self.evidence_page(page).await?,
            None => self.panel_of(&of).await?,
        };
        String::from_utf8(file).map_err(|_| gone())
    }

    async fn evidence_file(&self, file: i64) -> Reply<ShownFile> {
        self.shown_file(file).await
    }

    async fn inbox(&self) -> Reply<Inbox> {
        Ok(self.needs().await?.1)
    }

    async fn sort_inbox(&self, owner: &str, sort: SortInbox) -> Reply<Inbox> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &sort.request_id);
        did(self
            .store
            .sort_home(tap, show::by_sorted(sort.sorted))
            .await?)?;
        self.changed();
        self.inbox().await
    }

    async fn look_at_answers(&self, owner: &str, looked: LookedAt) -> Reply<Inbox> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &looked.request_id);
        did(self.store.look_at_answers(tap, &looked.questions).await?)?;
        self.changed();
        self.inbox().await
    }

    async fn projects(&self) -> Reply<Vec<Project>> {
        let mut projects = Vec::new();
        for view in self.store.projects(SPACE).await? {
            projects.push(self.show_project(&view));
        }
        Ok(projects)
    }

    async fn feedback(&self, project: &str) -> Reply<Vec<Feedback>> {
        self.project_view(project).await?;
        let around = self.around(None).await?;
        let given = self.store.feedback(SPACE, project).await?.into_iter();
        Ok(given
            .filter_map(|one| show::feedback(one, &around))
            .collect())
    }

    async fn pausing(&self, project: &str) -> Reply<Pausing> {
        let view = self.project_view(project).await?;
        let running = self.store.running_in(SPACE, project).await?;
        let (mut starts, mut goes_on) = (vec![], vec![]);
        let tasks = self.store.task_lines(SPACE, Some(project)).await?;
        let (mut sendings, mut actions, mut stopped) = (vec![], vec![], vec![]);
        if view.pause.now.is_some() {
            for one in self.store.starts_when_it_goes_on(SPACE, project).await? {
                let account = self.account(&one.account).await?;
                let why = self.why_not_right_then(&one, &account).await?;
                starts.push((one, why));
            }
            for one in self.store.continues_when_it_goes_on(SPACE, project).await? {
                let account = self.account(&one.account).await?;
                let why = self
                    .after_news(&one, &account, true)
                    .await
                    .err()
                    .map(|why| why.message);
                goes_on.push((one, false, why));
            }
            for one in self.store.goes_on_after_pause(SPACE, project).await? {
                let account = self.account(&one.account).await?;
                let why = self
                    .after_reset(&one, &account, true)
                    .await
                    .err()
                    .map(|why| why.message);
                let why = match one.waits {
                    true => {
                        let at = self.store.clock(one.at).await?;
                        Some(format!(
                            "The limit of {} has to reset first, so not before {at}.",
                            account.name
                        ))
                    }
                    false => why,
                };
                let then = store::ToContinue {
                    signed_in: one.known.onto,
                    task: one.task,
                    phase: one.phase,
                    generation: one.generation,
                    account: one.account,
                    asks: one.asks,
                    limited: false,
                    needs: None,
                    paused: true,
                    away: false,
                };
                goes_on.push((then, true, why));
            }
            let shown = starts
                .iter()
                .map(|(one, _)| one.phase.as_str())
                .chain(goes_on.iter().map(|(one, _, _)| one.phase.as_str()))
                .collect();
            (sendings, actions, stopped) = self.after_pause(&view, &tasks, &shown).await?;
        }
        let mut now = show::pausing(&view.pause, running, starts, goes_on, sendings, &tasks);
        now.actions = (!actions.is_empty()).then_some(actions);
        now.stopped_repairs = (!stopped.is_empty()).then_some(stopped);
        let waits = self.live.did_not_begin();
        for one in &mut now.running {
            let is_it = |(phase, generation): &(String, i64)| {
                (phase, *generation) == (&one.phase_id, one.generation)
            };
            one.waits = waits.iter().any(is_it).then_some(true);
        }
        Ok(now)
    }

    async fn needs_person_in_space(&self) -> Reply<Vec<NeedsPerson>> {
        self.show_needs_person(NeedsAt::Space).await
    }

    async fn needs_person_in_project(&self, project: &str) -> Reply<Vec<NeedsPerson>> {
        self.show_needs_person(NeedsAt::Project(project)).await
    }

    async fn needs_person_in_initiative(&self, initiative: &str) -> Reply<Vec<NeedsPerson>> {
        self.show_needs_person(NeedsAt::Initiative(initiative))
            .await
    }

    async fn would_go_on(&self, number: &str) -> Reply<Vec<WouldGoOn>> {
        self.show_goes_on_without(number).await
    }

    async fn allowing(&self, account: &str) -> Reply<Allowing> {
        // As it is after that tap.
        let account = store::AccountView {
            budget: Spending::NoLimit,
            ..self.account(account).await?
        };
        let (mut starts, mut goes_on) = (vec![], vec![]);
        for one in self.store.starts_when_allowed(SPACE, &account.id).await? {
            let why = self.why_not_right_then(&one, &account).await?;
            starts.push((one, why));
        }
        let continues = (self.store).continues_when_allowed(SPACE, &account.id, &now);
        let continues = continues.await?;
        let later = continues.is_some();
        for one in continues.unwrap_or_default() {
            let why = self
                .after_news(&one, &account, true)
                .await
                .err()
                .map(|why| why.message);
            goes_on.push((one, false, why));
        }
        let tasks = self.store.task_lines(SPACE, None).await?;
        let (starts, goes_on) = show::then(starts, goes_on, &tasks);
        Ok(Allowing {
            starts,
            goes_on,
            later,
        })
    }

    async fn archiving(&self, project: &str) -> Reply<Archiving> {
        self.project_view(project).await?;
        let now = self.store.archiving(SPACE, project).await?;
        let tasks = self.store.task_lines(SPACE, Some(project)).await?;
        Ok(show::archiving(now, &tasks))
    }

    async fn archived_projects(&self) -> Reply<Vec<ArchivedProject>> {
        let archived = self.store.archived_projects(SPACE).await?;
        let looks = stream::iter(archived).map(|one| async move {
            let only_here = one.only_here(&self.on_branches(&one).await);
            show::archived_project(one, only_here)
        });
        let mut listed: Vec<_> = looks.buffer_unordered(4).collect().await;
        listed.sort_by_key(|one| std::cmp::Reverse(one.pause));
        Ok(listed)
    }

    async fn project_tasks(&self, project: &str) -> Reply<Vec<TaskSummary>> {
        self.project_view(project).await?;
        let tasks = self.store.task_lines(SPACE, Some(project)).await?;
        Ok(self.summaries(&tasks))
    }

    async fn tasks(&self) -> Reply<Vec<TaskSummary>> {
        let mut tasks = self.store.task_lines(SPACE, None).await?;
        tasks.retain(|task| !task.archived);
        Ok(self.summaries(&tasks))
    }

    async fn approval_plan(
        &self,
        task: &str,
        off: &str,
        choices: Option<&str>,
    ) -> Reply<ApprovalPlan> {
        self.plan_approval(task, off, choices).await
    }

    async fn task(&self, task: &str) -> Reply<Task> {
        self.full_task(task).await
    }

    async fn task_named(&self, name: &str) -> Reply<FoundTask> {
        let found = match identity::task_name(name) {
            Some((key, number)) => self.store.task_called(SPACE, &key, number).await?,
            None => None,
        };
        let task_id = found.ok_or_else(|| nothing_here("task with this name"))?;
        Ok(FoundTask { task_id })
    }

    async fn initiatives(&self) -> Reply<Vec<InitiativeSummary>> {
        let all = self.store.initiatives(SPACE).await?;
        Ok(all.iter().map(show::initiative_line).collect())
    }

    async fn initiative(&self, initiative: &str) -> Reply<Initiative> {
        let found = self.store.initiative(SPACE, initiative).await?;
        let found = found.ok_or_else(|| nothing_here("initiative"))?;
        self.project_view(&found.project).await?;
        Ok(Initiative {
            rules_rest: self.rules_rest(RestsAt::Initiative(initiative)).await?,
            ..show::initiative(&found)
        })
    }

    async fn news(&self, part: LogPart) -> Reply<Vec<NewsLine>> {
        let news = match part.after {
            Some(after) => self.store.news_after(SPACE, after, NEWS).await?,
            None => self.store.news_before(SPACE, part.before, NEWS).await?,
        };
        Ok(news.into_iter().map(show::news).collect())
    }

    async fn design_revision(&self, task: &str, revision: i64) -> Reply<DesignRevision> {
        let text = self.store.revision(SPACE, task, revision).await?;
        Ok(DesignRevision {
            number: revision,
            text: text.ok_or_else(|| nothing_here("revision"))?,
        })
    }

    async fn phase_log(&self, phase: &str, part: LogPart) -> Reply<Vec<LogLine>> {
        self.task_of(phase).await?;
        self.log_of(phase, part).await
    }

    async fn phase_step(&self, phase: &str, n: i64) -> Reply<AgentStep> {
        self.task_of(phase).await?;
        self.step_of(phase, n).await
    }

    async fn changes(&self, phase: &str, of: &str, since: Option<&str>) -> Reply<Changes> {
        let task = self.task_view(&self.task_of(phase).await?).await?;
        // Only what this phase made can be looked at, whatever else is in Orchard's copy.
        let from = self.store.compared_with(SPACE, phase, of).await?;
        let from = from.ok_or_else(|| nothing_here("edits"))?;
        let from = match since {
            Some(since) => {
                let all = task.summary.phases.iter().filter(|one| one.id == phase);
                let mut tries = all.flat_map(|one| &one.tries.all);
                // From the commit of a review the page finds where the lines are now that it named. It can
                // still show one that has been followed by another since.
                let (store, id) = (&self.store, &task.summary.id);
                let known = tries.any(|one| one.from == since && one.to.as_deref() == Some(of))
                    || store.was_reviewed(SPACE, id, since).await?;
                known
                    .then(|| since.to_owned())
                    .ok_or_else(|| nothing_here("try"))?
            }
            None => from,
        };
        let copy = self.copy_of(&task.summary.project).await?;
        let from = match &task.review {
            // The reviewer's folder was not exactly the commit, and that was not its own edit.
            Some(review) if of.starts_with("refs/") => {
                let (copy, files, before) = (copy.clone(), from, review.base.clone());
                let start =
                    move || copy.as_before(&Commit::parse(&files)?, &Commit::parse(&before)?);
                runner(start).await?.as_str().into()
            }
            Some(review) => review.base.clone(),
            None => from,
        };
        let (asked, of, phase) = (of.to_owned(), of.to_owned(), places::name(phase)?);
        self.compare(copy, asked, from, move |copy| {
            let run = of.strip_prefix("refs/").and_then(|r| r.rsplit('/').next());
            match run.and_then(|run| run.parse().ok()) {
                Some(run) => copy.aside(&phase, run),
                None => Commit::parse(&of).map(Some),
            }
        })
        .await
    }

    async fn newer_base(&self, phase: &str, of: &str, save: i64) -> Reply<WouldBring> {
        self.would_bring(phase, of, save).await
    }

    async fn could_wait(&self, task: &str) -> Reply<CouldWait> {
        let could = self.store.could_wait(SPACE, task).await?;
        let could = could.ok_or_else(|| nothing_here("task"))?;
        let tasks = self.store.task_lines(SPACE, None).await?;
        let own = tasks.iter().find(|one| one.id == task);
        let own = own.ok_or_else(|| nothing_here("task"))?;
        Ok(plans::could_wait(could, own, &tasks))
    }

    async fn review_text(&self, task: &str) -> Reply<ReviewText> {
        self.text_of_review(task).await
    }

    async fn pull_request(
        &self,
        task: &str,
        accepting: Option<&str>,
        change: Option<&str>,
    ) -> Reply<PullRequest> {
        self.would_send(task, accepting, change).await
    }

    async fn lead_log(&self, project: &str, part: LogPart) -> Reply<Vec<LogLine>> {
        self.log_of(&self.lead_phase(project).await?, part).await
    }

    async fn lead_step(&self, project: &str, n: i64) -> Reply<AgentStep> {
        self.step_of(&self.lead_phase(project).await?, n).await
    }

    async fn lead_talk(&self, project: &str, part: LogPart) -> Reply<Vec<LeadMessage>> {
        self.project_view(project).await?;
        self.talk_of(project, part).await
    }

    async fn lead_notes(&self, project: &str) -> Reply<Changes> {
        let phase = self.lead_phase(project).await?;
        let empty = self.empty_notes(project).await?;
        let last = self.store.latest_save(SPACE, &phase).await?;
        let last = last.map_or_else(|| empty.clone(), |(_, commit)| commit);
        let notes = self.notes_of(project).await?;
        self.compare(notes, last.clone(), empty, move |_| {
            Commit::parse(&last).map(Some)
        })
        .await
    }

    async fn accounts(&self) -> Reply<Vec<Account>> {
        // The answers of a moment ago will do. New ones reach the page as a change.
        self.ask_tools(Ask::Often);
        let (accounts, mut waits) = self.accounts_with_waits().await?;
        let shown = accounts.iter().map(|a| {
            let mut shown = self.tools.show(a, &accounts);
            shown.waiting_at_limit = waits
                .by_account
                .remove(&a.id)
                .map(|all| all.into_iter().map(super::limits::waiting).collect());
            shown
        });
        Ok(shown.collect())
    }

    async fn favorites(&self) -> Reply<Vec<Favorite>> {
        let all = self.store.favorites(SPACE).await?;
        let shown = |one: store::Favorite| Favorite {
            account_id: one.account,
            model: one.model,
        };
        Ok(all.into_iter().map(shown).collect())
    }

    async fn step_plan(&self, choice: StepChoice) -> Reply<StepPlan> {
        self.resolve_step(&choice).await
    }

    async fn models(&self, account: &str) -> Reply<Models> {
        self.account(account).await?;
        let (orchard, account) = (self.clone(), account.to_owned());
        blocking(move || orchard.tools.models(&account)).await
    }

    async fn what_is_left(&self, account: &str) -> Reply<WhatIsLeft> {
        self.account(account).await?;
        let unknown = |why: &str| WhatIsLeft {
            limits: vec![],
            more: false,
            reading: false,
            read_at: None,
            why: Some(why.into()),
        };
        let now = self.store.now().await?;
        let known = match self.tools.left(account, &now) {
            Ok(known) => known,
            Err(why) => return Ok(unknown(&why)),
        };
        if let Some(begins) = known.begins {
            self.begin_to_read_left(account, begins, now);
        }
        let mut shown = WhatIsLeft {
            limits: vec![],
            more: false,
            reading: known.is_reading,
            read_at: None,
            why: None,
        };
        let Some(read) = known.last else {
            return Ok(shown);
        };
        let source = read.source(account);
        shown.read_at = Some(read.at);
        match read.found {
            Err(why) => {
                shown.why = Some(super::sentence(&why.text));
                // It never says this, so there was no reading.
                shown.read_at = shown.read_at.filter(|_| why.passing);
            }
            Ok(found) => {
                shown.more = found.more;
                let now = super::runs::now() / 1000;
                let when = |at: i64| show::moment(at * 1000);
                let amount = |n: serde_json::Number| {
                    let text = n.to_string();
                    text.strip_suffix(".0").unwrap_or(&text).to_owned()
                };
                for (index, row) in found.rows.into_iter().enumerate() {
                    let window = found.limits.get(index);
                    let pace = window.and_then(|one| pace_at(one, read.read, now));
                    shown.limits.push(LeftOf {
                        key: Some(crate::secret::hash(&format!("{source}/{}", row.key))),
                        name: row.name,
                        of: row.of,
                        used: row.used.map(amount),
                        total: row.total.map(amount),
                        unit: row.unit,
                        left: window.map(|one| one.left),
                        used_up: window.map(|one| one.used_up),
                        resets: row.resets.map(when),
                        pace: pace.map(|pace| Pace {
                            is: show::pace(pace.is),
                            even: pace.even,
                            runs_out: pace.runs_out.map(when),
                        }),
                    });
                }
            }
        }
        Ok(shown)
    }

    async fn packs(&self) -> Reply<Vec<Pack>> {
        let (own, packs) = self.all_packs().await?;
        Ok(packs
            .iter()
            .map(|(pack, origin)| show::pack(pack, *origin, &own))
            .collect())
    }

    async fn skill_text(&self, pack: &str, skill: &str) -> Reply<SkillText> {
        let (_, packs) = self.all_packs().await?;
        let mut packs = packs
            .into_iter()
            .map(|(p, _)| p)
            .filter(|one| one.name == pack);
        let mut skills = packs.next().into_iter().flat_map(|one| one.skills);
        let found = skills.find(|one| one.name == skill);
        let found = found.ok_or_else(|| nothing_here("skill"))?;
        Ok(SkillText { text: found.text })
    }

    async fn bundles(&self) -> Reply<Bundles> {
        let orchard = self.clone();
        let (alone, bundles) = blocking(move || orchard.attached()).await?;
        Ok(bundles::shown(alone.refused, bundles))
    }

    async fn left_runs(&self) -> Reply<Vec<LeftRun>> {
        self.show_left_runs().await
    }

    async fn workflow_copies(&self) -> Reply<Vec<WorkflowCopy>> {
        self.workflows().await?.copies()
    }

    async fn save_workflow(
        &self,
        owner: &str,
        scope: &str,
        save: SaveWorkflow,
    ) -> Reply<Vec<WorkflowCopy>> {
        self.save_copy(owner, scope, save).await
    }

    async fn workflow_uses(&self) -> Reply<Vec<WorkflowUse>> {
        let in_use = self.store.workflows_in_use(SPACE).await?;
        let flows = self.workflows().await?;
        let review = reviews::kept(&flows.own);
        let mut uses = BTreeMap::new();
        for (project, text, tasks) in in_use {
            let read = serde_json::from_str::<serde_json::Value>(&text).ok();
            let Some(id) = read.as_ref().and_then(|it| it["workflow"]["id"].as_str()) else {
                continue;
            };
            let used = uses.entry(id.to_owned()).or_insert_with(|| WorkflowUse {
                workflow: id.into(),
                tasks: 0,
                earlier: 0,
            });
            used.tasks += tasks;
            if review.as_ref().is_none_or(|r| r.text != text)
                && flows
                    .resolve(&project, id)
                    .is_none_or(|now| now.text != text)
            {
                used.earlier += tasks;
            }
        }
        Ok(uses.into_values().collect())
    }

    async fn repository(&self, folder: &str) -> Reply<Repository> {
        let folder = folder.to_owned();
        let look = move || {
            let real = real_folder(&folder).map_err(|why| match is_without_git(&folder) {
                true => Refusal::new(Problem::NotFound, why.message),
                false => why,
            })?;
            let found = repository_of(&real)?;
            let branches = found.branches(MOST_BRANCHES);
            Ok::<_, Refusal>((found, branches, found::fits(&real)))
        };
        let (found, branches, (checks, how_to_try)) = blocking(look).await??;
        Ok(Repository {
            git: found.git.to_string_lossy().into_owned(),
            inside: found.inside,
            branches,
            branch: found.branch,
            commit: found.commit.map(|commit| commit.as_str().to_owned()),
            checks,
            how_to_try,
        })
    }

    async fn folders(&self, at: Option<String>) -> Reply<Folders> {
        let at = match at {
            Some(at) if !Path::new(&at).is_absolute() => {
                let why = "Enter the full path of the folder, starting with \"/\".";
                return Err(Refusal::new(Problem::Invalid, why));
            }
            Some(at) => PathBuf::from(at),
            None => self.beside_projects().await?,
        };
        self.not_in_a_demo(&at)?;
        blocking(move || found::folders(at)).await?
    }

    async fn new_folder(&self, name: &str) -> Reply<NewFolder> {
        self.free_folder(name).await
    }

    async fn begin_with_lead(&self, owner: &str, new: BeginWithLead) -> Reply<Begun> {
        self.begin_with_lead(owner, new).await
    }

    async fn create_folder(&self, owner: &str, new: CreateFolder) -> Reply<Project> {
        let id = self.empty_project(owner, new).await?;
        self.full_project(&id).await
    }

    async fn add_project(&self, owner: &str, new: NewProject) -> Reply<Project> {
        let tap = tap(owner, &new.request_id);
        let checkout = Checkout {
            git: new.git,
            base: new.base,
            checks: new.checks,
            how_to_try: new.how_to_try,
        };
        let ready = self
            .prepare_checkout(tap, &new.name, &new.repo, checkout)
            .await?;
        let _turn = self.owner_turn.lock().await;
        if !self.store.was_made(tap).await? {
            self.confirm_checkout(&new.repo, &ready).await?;
        }
        let project = ready.project(&new.name);
        let id = match did(self.store.create_project(tap, project).await?)? {
            Did::Now(id) | Did::Before(id) => id,
        };
        self.changed();
        self.full_project(&id).await
    }

    async fn rename_project(
        &self,
        owner: &str,
        project: &str,
        change: RenameProject,
    ) -> Reply<Project> {
        check_new(&change.name, &[])?;
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &change.request_id);
        did(self
            .store
            .rename_project(tap, project, change.name.trim(), &change.was)
            .await?)?;
        self.changed();
        self.full_project(project).await
    }

    async fn change_project(
        &self,
        owner: &str,
        project: &str,
        change: ChangeProject,
    ) -> Reply<Project> {
        let tap = tap(owner, &change.request_id);
        check_new(&change.name, &change.checks)?;
        let (name, base) = (change.name.trim(), change.base.trim());
        if !self.store.was_made(tap).await? {
            let view = self.project_view(project).await?;
            if base != view.base {
                self.not_connected_yet(&view.git, base).await?;
                // This can take long, so no other tap waits for it.
                let (repo, git) = (view.repo.into(), view.git.into());
                self.try_repository(repo, git, base.into()).await?;
            }
        }
        let _turn = self.owner_turn.lock().await;
        if !self.store.was_made(tap).await? {
            let view = self.project_view(project).await?;
            if base != view.base {
                self.not_connected_yet(&view.git, base).await?;
            }
        }
        let (checks, had) = (
            show::stored_checks(change.checks),
            show::stored_checks(change.was.checks),
        );
        let new = Settings {
            name,
            base,
            checks: &checks,
        };
        let was = Settings {
            name: &change.was.name,
            base: &change.was.base,
            checks: &had,
        };
        did(self.store.change_project(tap, project, new, was).await?)?;
        self.forget_head(project);
        self.changed();
        self.full_project(project).await
    }

    async fn set_identity(&self, owner: &str, project: &str, set: SetIdentity) -> Reply<Project> {
        let new = checked_identity(&set.identity)?;
        let was = show::stored_identity(&set.was);
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &set.request_id);
        did(self.store.set_identity(tap, project, &new, &was).await?)?;
        self.changed();
        self.full_project(project).await
    }

    async fn set_how_to_try(&self, owner: &str, project: &str, set: SetHowToTry) -> Reply<Project> {
        let new = set.how_to_try.map(show::stored_how_to_try);
        if let Some(new) = &new {
            check_how_to_try(new)?;
        }
        let was = set.was.map(show::stored_how_to_try);
        let _turn = self.owner_turn.lock().await;
        let set = self.store.set_how_to_try(
            tap(owner, &set.request_id),
            project,
            new.as_ref(),
            was.as_ref(),
        );
        did(set.await?)?;
        self.changed();
        self.full_project(project).await
    }

    async fn who_accepts(&self, project: &str) -> Reply<WhoAccepts> {
        self.show_accepts(project).await
    }

    async fn set_accepts(&self, owner: &str, project: &str, set: SetAccepts) -> Reply<WhoAccepts> {
        self.set_who_accepts(owner, project, set).await
    }

    async fn take_back_accepts(
        &self,
        owner: &str,
        project: &str,
        back: TakeBackAccepts,
    ) -> Reply<WhoAccepts> {
        self.take_back_who_accepts(owner, project, back).await
    }

    async fn set_upstream(&self, owner: &str, project: &str, set: SetUpstream) -> Reply<Project> {
        let tap = tap(owner, &set.request_id);
        let stored = |at: UpstreamAt| store::UpstreamView {
            host: at.host.trim().to_lowercase(),
            repository: at.repository.trim().into(),
            branch: at.branch.trim().into(),
            opens: at.opens,
        };
        let (new, was) = (set.upstream.map(stored), set.was.map(stored));
        if let Some(new) = &new
            && !self.store.was_made(tap).await?
        {
            self.project_view(project).await?;
            self.can_open(new).await?;
            // This can take long, so no other tap waits for it.
            let read = self.read_upstream(project, new).await;
            read.map_err(|refusal| Refusal::new(Problem::Invalid, refusal.message))?;
        }
        let _turn = self.owner_turn.lock().await;
        let set = self
            .store
            .set_upstream(tap, project, new.as_ref(), was.as_ref());
        did(set.await?)?;
        self.forget_head(project);
        self.changed();
        let view = self.project_view(project).await?;
        self.ask_upstream_now(&view).await;
        // Says right away if it does not fit to the branch in the folder.
        self.head(&view).await;
        self.full_project(project).await
    }

    async fn pause(&self, owner: &str, project: &str, pause: PauseProject) -> Reply<Project> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &pause.request_id);
        let stops = pause.stops.as_deref().map(workers);
        let shown = workers(pause.waits.as_deref().unwrap_or_default());
        let waits = self.live.did_not_begin();
        let running = match &stops {
            Some(stops) => Running::Stop(stops),
            None => Running::MayFinishBut {
                waits: &waits,
                shown: &shown,
            },
        };
        let done = self.store.pause(tap, project, pause.newest, running);
        let done = match done.await? {
            Tapped::Refused(No::Outdated) => {
                return Err(outdated(
                    "The pause or the workers that would stop have changed.",
                ));
            }
            done => did(done)?,
        };
        self.end_cut_off(done, "pause recorded", Why::Paused)
            .await?;
        self.changed();
        self.full_project(project).await
    }

    async fn go_on(&self, owner: &str, project: &str, on: GoOn) -> Reply<Project> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &on.request_id);
        let starts = on.starts.into_iter();
        let starts: Vec<_> = starts.map(|one| (one.phase_id, one.approval)).collect();
        match self.store.go_on(tap, project, on.pause, &starts).await? {
            Tapped::Refused(No::Outdated) => {
                self.same_pause(project, Some(on.pause)).await?;
                return Err(outdated("What would start now has changed."));
            }
            done => did(done)?,
        };
        self.changed();
        self.create_soon();
        for artifact in self.store.stopped_actions(SPACE, project).await? {
            // A reservation made before the pause can still be awaiting its last
            // check. Only after that turn ends can a fresh reading replace it.
            self.spawn(|orchard| async move {
                drop(orchard.artifacts.turn(&artifact).await);
                orchard.act_by_rules(&[artifact]).await;
            });
        }
        // Nothing was asked in the pause.
        self.asks_anew_soon().await?;
        self.full_project(project).await
    }

    async fn keep_in_space(&self, owner: &str, keep: AlwaysNeedsPerson) -> Reply<Vec<NeedsPerson>> {
        self.keep_for_person(owner, NeedsAt::Space, keep).await
    }

    async fn keep_in_project(
        &self,
        owner: &str,
        project: &str,
        keep: AlwaysNeedsPerson,
    ) -> Reply<Vec<NeedsPerson>> {
        self.keep_for_person(owner, NeedsAt::Project(project), keep)
            .await
    }

    async fn keep_in_initiative(
        &self,
        owner: &str,
        initiative: &str,
        keep: AlwaysNeedsPerson,
    ) -> Reply<Vec<NeedsPerson>> {
        self.keep_for_person(owner, NeedsAt::Initiative(initiative), keep)
            .await
    }

    async fn end_keep_in_space(&self, owner: &str, no: NeedsNoPerson) -> Reply<Vec<NeedsPerson>> {
        self.keep_no_more(owner, NeedsAt::Space, no).await
    }

    async fn end_keep_in_project(
        &self,
        owner: &str,
        project: &str,
        no: NeedsNoPerson,
    ) -> Reply<Vec<NeedsPerson>> {
        self.keep_no_more(owner, NeedsAt::Project(project), no)
            .await
    }

    async fn end_keep_in_initiative(
        &self,
        owner: &str,
        initiative: &str,
        no: NeedsNoPerson,
    ) -> Reply<Vec<NeedsPerson>> {
        self.keep_no_more(owner, NeedsAt::Initiative(initiative), no)
            .await
    }

    async fn archive_project(
        &self,
        owner: &str,
        project: &str,
        archive: ArchiveProject,
    ) -> Reply<Vec<ArchivedProject>> {
        let tap = tap(owner, &archive.request_id);
        self.look_who_has(tap, RolloutsOf::Project(project)).await?;
        let _turn = self.owner_turn.lock().await;
        let stops = archive.stops.into_iter();
        let stops: Vec<_> = stops.map(|one| (one.phase_id, one.generation)).collect();
        let requests = archive.pull_requests.into_iter();
        let requests: Vec<_> = requests.map(|one| (one.task_id, one.number)).collect();
        let seen = SeenArchiving {
            newest: archive.newest,
            stops: &stops,
            open_tasks: archive.open_tasks,
            pull_requests: &requests,
            waited_for_by: &archive.waited_for_by,
        };
        let done = match self.store.archive_project(tap, project, seen).await? {
            Tapped::Refused(No::Outdated) => {
                return Err(outdated("Something in this project changed meanwhile."));
            }
            done => did(done)?,
        };
        if matches!(done, Did::Now(_)) {
            self.archive_preview(project);
        }
        self.end_cut_off(done, "archive recorded", Why::Archived)
            .await?;
        // A check notices it by itself, and starts over when the project is back.
        self.stop_trials(project);
        self.changed();
        drop(_turn);
        self.archived_projects().await
    }

    async fn bring_project_back(
        &self,
        owner: &str,
        project: &str,
        back: BringProjectBack,
    ) -> Reply<Project> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &back.request_id);
        let done = self.store.bring_project_back(tap, project, back.pause);
        match done.await? {
            Tapped::Refused(No::Outdated) => {
                return Err(outdated(
                    "This project is back, or was archived again since.",
                ));
            }
            done => did(done)?,
        };
        self.forget_head(project);
        self.changed();
        self.check(project);
        let id = project.to_owned();
        self.spawn(|orchard| async move { orchard.give_accepted(&id).await });
        self.full_project(project).await
    }

    async fn delete_project(
        &self,
        owner: &str,
        project: &str,
        delete: DeleteProject,
    ) -> Reply<Vec<ArchivedProject>> {
        let tap = tap(owner, &delete.request_id);
        self.look_who_has(tap, RolloutsOf::Deleted(project)).await?;
        let _turn = self.owner_turn.lock().await;
        // Until the folders are gone nobody looks there, and whoever comes later finds no project.
        let _alone = self.alone_with(project).await?;
        if self.uses_its_folders(project) {
            return Err(refused(No::StillRuns));
        }
        // A worker can fail to keep its edits and leave the live list between here and the
        // transaction. Every phase we leave to a worker must still block this deletion.
        let ending = self.live.phases();
        self.keep_what_is_left(project, &ending).await?;
        fault::point("deletion checked edits");
        let name = delete.name.trim();
        let archived = self.store.archived_projects(SPACE).await?;
        let on_branches = match archived.iter().find(|one| one.id == project) {
            Some(one) => self.on_branches(one).await,
            None => BTreeSet::new(),
        };
        let deleting = store::Deleting {
            on_branches,
            ending: &ending,
        };
        let done = (self.store).delete_project(
            tap,
            project,
            delete.pause,
            name,
            delete.only_here,
            deleting,
        );
        match done.await? {
            Tapped::Refused(No::Outdated) => {
                return Err(outdated(
                    "This is not the name of the project, or something changed since. Nothing was \
                     deleted. Look at it again.",
                ));
            }
            Tapped::Refused(No::FlagIsOpen(title)) => {
                let words = format!(
                    "Somebody can have the flag “{title}”, and nobody would hear of it any more. Bring the \
                     project back, and turn the flag off or move it yourself, on the page of its task. \
                     Nothing was deleted."
                );
                return Err(Refusal::new(Problem::Blocked, words));
            }
            done => did(done)?,
        };
        fault::point("project deleted");
        self.forget_head(project);
        self.changed();
        // What cannot be removed now is tried again when Orchard starts. The project is gone anyway.
        self.remove_deleted().await;
        drop(_alone);
        drop(_turn);
        self.archived_projects().await
    }

    async fn choose_task(&self, owner: &str, task: &str, choose: InPause) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &choose.request_id);
        let shown = PauseShown {
            number: choose.pause,
            pace: choose.pace,
        };
        did(self.store.choose_task(tap, task, shown).await?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn hold_task(&self, owner: &str, task: &str, hold: InPause) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &hold.request_id);
        let shown = PauseShown {
            number: hold.pause,
            pace: hold.pace,
        };
        let waits = self.live.did_not_begin();
        let seen = workers(hold.waits.as_deref().unwrap_or_default());
        let done = self
            .store
            .hold_task(tap, task, shown, &waits, &seen)
            .await?;
        self.end_cut_off(did(done)?, "hold recorded", Why::Paused)
            .await?;
        self.changed();
        self.full_task(task).await
    }

    async fn renew_checks(&self, owner: &str, task: &str, renew: RenewChecks) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &renew.request_id);
        let (checks, was) = (
            show::stored_checks(renew.checks),
            show::stored_checks(renew.was),
        );
        did(self
            .store
            .renew_checks(tap, task, &checks, &was, renew.accept_under)
            .await?)?;
        self.changed();
        self.check(&self.task_view(task).await?.summary.project);
        self.full_task(task).await
    }

    async fn trials(&self, project: &str) -> Reply<Vec<Trial>> {
        self.project_view(project).await?;
        Ok(self.trials_of(project))
    }

    async fn downloads(&self, project: &str) -> Reply<Downloads> {
        self.downloads_of(&self.project_view(project).await?).await
    }

    async fn incoming(&self, project: &str, link: &str) -> Reply<Incoming> {
        self.read_incoming(&self.project_view(project).await?, link)
            .await
    }

    async fn try_check(&self, _: &str, project: &str, body: TryCheck) -> Reply<Vec<Trial>> {
        check_new("A trial", std::slice::from_ref(&body.check))?;
        // Nobody archives the project in between.
        let _turn = self.owner_turn.lock().await;
        self.project_view(project).await?;
        self.begin_trial(project, body)?;
        Ok(self.trials_of(project))
    }

    async fn stop_trial(&self, _: &str, project: &str, stop: StopTrial) -> Reply<Vec<Trial>> {
        Self::stop_trial(self, project, &stop.trial_id)?;
        Ok(self.trials_of(project))
    }

    async fn storage(&self) -> Reply<Storage> {
        Ok(self.storage_now())
    }

    async fn clear_storage(&self, _: &str, clear: ClearStorage) -> Reply<Storage> {
        self.begin_to_clear(clear).await?;
        Ok(self.storage_now())
    }

    async fn previews(&self) -> Reply<Vec<Preview>> {
        Ok(self.all_previews())
    }

    async fn start_preview(
        &self,
        _: &str,
        phase: &str,
        start: StartPreview,
    ) -> Reply<Vec<Preview>> {
        self.begin_preview(phase, start).await?;
        Ok(self.all_previews())
    }

    async fn stop_preview(&self, _: &str, stop: StopPreview) -> Reply<Vec<Preview>> {
        self.end_preview(&stop.preview_id)?;
        Ok(self.all_previews())
    }

    async fn set_project_limit(
        &self,
        owner: &str,
        project: &str,
        set: SetProjectLimit,
    ) -> Reply<Project> {
        let _turn = self.owner_turn.lock().await;
        let field = match set.field {
            LimitField::Tasks => store::ProjectLimit::Tasks,
            LimitField::Tokens => store::ProjectLimit::Tokens,
            LimitField::Review => store::ProjectLimit::Review,
        };
        let tap = tap(owner, &set.request_id);
        did(self
            .store
            .set_project_limit(tap, project, field, set.value, set.was)
            .await?)?;
        self.changed();
        self.full_project(project).await
    }

    async fn set_agent(&self, owner: &str, project: &str, set: SetAgent) -> Reply<Project> {
        let tap = tap(owner, &set.request_id);
        let (new, was) = (set.agent.map(asks::agent), set.was.map(asks::agent));
        if let Some(new) = &new
            && !self.store.was_made(tap).await?
        {
            let account = self.account(&new.account).await?;
            self.can_ask(&account, &new.asks, For::Tap).await?;
        }
        let _turn = self.owner_turn.lock().await;
        let set = (self.store).choose_agent(tap, project, new.as_ref(), was.as_ref());
        did(set.await?)?;
        self.changed();
        self.full_project(project).await
    }

    async fn set_lead(&self, owner: &str, project: &str, set: SetLead) -> Reply<Project> {
        let account = set.account_id.as_deref().filter(|_| set.starts_itself);
        let sign_ins = self.store.sign_ins(SPACE, account.as_slice()).await?;
        let tap = tap(owner, &set.request_id).checking(&sign_ins);
        let asks = asks::asked(set.asks.as_ref());
        let name = match set.account_id.as_deref() {
            Some(account) if set.starts_itself && !self.store.was_made(tap).await? => {
                self.confirm_sign_in(tap, account).await?
            }
            _ => None,
        };
        let new = set.account_id.as_deref().map(|account| LeadSetting {
            known_as: name.as_deref(),
            account,
            starts_itself: set.starts_itself,
            asks: &asks,
        });
        match new {
            Some(new) if new.starts_itself && !self.store.was_made(tap).await? => {
                self.can_ask_later(tap, new.account, &asks).await?;
            }
            Some(new) if !self.store.was_made(tap).await? => {
                let account = self.account(new.account).await?;
                self.can_ask(&account, &asks, For::Tap).await?;
            }
            _ => {}
        }
        let _turn = self.owner_turn.lock().await;
        let asked = set.was.as_ref().and_then(|shown| shown.asks.as_ref());
        let asked = asks::asked(asked);
        let was = set.was.as_ref().map(|shown| LeadSetting {
            known_as: None,
            account: &shown.account_id,
            starts_itself: shown.starts_itself,
            asks: &asked,
        });
        let done = (self.store).choose_lead(tap, project, new, was, set.working);
        let done = did(done.await?)?.map(|fenced| fenced.into_iter().collect());
        self.end_cut_off(done, "Lead changed", Why::LeadChanged)
            .await?;
        self.changed();
        self.full_project(project).await
    }

    async fn stop_lead(&self, owner: &str, project: &str, stop: Stop) -> Reply<Project> {
        let _turn = self.owner_turn.lock().await;
        let phase = self.lead_phase(project).await?;
        let tap = tap(owner, &stop.request_id);
        let done = did(self.store.stop(tap, &phase, stop.generation).await?)?;
        self.end_cut_off(done.map(|one| vec![one]), "stop recorded", Why::Owner)
            .await?;
        self.full_project(project).await
    }

    async fn refresh_lead(
        &self,
        owner: &str,
        project: &str,
        refresh: RefreshLead,
    ) -> Reply<Vec<LeadMessage>> {
        let _turn = self.owner_turn.lock().await;
        self.lead_phase(project).await?;
        let tap = tap(owner, &refresh.request_id);
        let shown = TalkShown {
            generation: refresh.generation,
            working: refresh.working,
            newest: refresh.newest,
            mark: refresh.mark.unwrap_or(0),
        };
        let done = did(self.store.refresh_lead(tap, project, shown).await?)?;
        let stopped = done.map(|worker| worker.into_iter().collect());
        self.end_cut_off(stopped, "refresh recorded", Why::Owner)
            .await?;
        self.changed();
        self.talk_of(project, LogPart::default()).await
    }

    async fn write_to_lead(
        &self,
        owner: &str,
        project: &str,
        write: WriteToLead,
    ) -> Reply<Vec<LeadMessage>> {
        let says = with_draft(write.text.as_deref(), write.draft);
        if let Some(says) = says {
            needs_words("The message", says)?;
            fits("The message", says.trim(), LONGEST_MESSAGE)?;
        } else if write.thread.is_some() {
            let why = "Say what the Lead should do with the thread.";
            return Err(Refusal::new(Problem::Invalid, why));
        } else if write.about.is_some() {
            let why = "Say what the Lead should know or do about that.";
            return Err(Refusal::new(Problem::Invalid, why));
        } else if write.initiative.is_some() || write.new_initiative.is_some() {
            let why = "Say what the Lead should do in the initiative.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let aim = plans::new_aim(&write.new_initiative, &write.initiative)?;
        let account = (!write.working).then_some(write.account_id.as_str());
        let sign_ins = self.store.sign_ins(SPACE, account.as_slice()).await?;
        let interrupts = write.interrupt == Some(true);
        let tap = tap(owner, &write.request_id)
            .checking(&sign_ins)
            .when_starting(!write.working || interrupts, &write.warning);
        if interrupts && says.is_none() {
            return Err(interrupts::without_words());
        }
        let steers = steers(write.steer, write.interrupt, write.working, says.is_some())?;
        // One that was made gets its answer, also if the project has no Lead since.
        let is_new = !self.store.was_made(tap).await?;
        let interrupted = match interrupts && is_new {
            true => Some(self.lead_phase(project).await?),
            false => None,
        };
        if let Some(phase) = &interrupted {
            self.can_interrupt(tap, phase).await?;
        }
        let steered = match steers && is_new {
            true => Some(self.lead_phase(project).await?),
            false => None,
        };
        if let Some(phase) = &steered {
            self.can_steer(tap, phase, write.generation).await?;
        }
        // A Lead at work gets the message whatever its tool says now. Nothing starts.
        if !write.working && !self.store.was_made(tap).await? {
            self.ask_before_start(&write.account_id).await?;
            self.lead_can_ask(project).await?;
        }
        let _turn = self.owner_turn.lock().await;
        let account = if write.working || self.store.was_made(tap).await? {
            self.account(&write.account_id).await?
        } else {
            let account = self.usable(&write.account_id).await?;
            self.same_pause(project, write.pause).await?;
            self.same_person(&account.id, &write.signed_in)?;
            fault::point("person compared");
            account
        };
        if let Some(about) = &write.about
            && !self.store.was_made(tap).await?
        {
            self.is_still(project, about).await?;
        }
        let base = self.empty_notes(project).await?;
        let shown = TalkShown {
            generation: write.generation,
            working: write.working,
            newest: write.newest,
            mark: write.mark.unwrap_or(0),
        };
        let about = write.about.map(show::kept_about);
        let word = says.map(|says| Word {
            about: about.as_ref(),
            says,
            thread: write.thread.as_ref().map(|up_to| store::UpTo {
                thread: &up_to.thread_id,
                newest: up_to.newest,
            }),
            initiative: write.initiative.as_deref(),
            aim,
            draft: write.draft,
        });
        // What the Lead asks its tool for is its own setting, which the store reads.
        let order = Order {
            pause: pause_shown(write.pause, None),
            ..self.order(&account, 0, 0, &store::Asks::NOTHING)
        };
        if let (true, Some(word)) = (interrupts, word) {
            let now = match &interrupted {
                Some(phase) => self.pays_now(phase).await?,
                None => interrupts::Pays::nobody(),
            };
            let done = (self.store).interrupt_lead(tap, project, word, shown, order, now.now());
            self.end_interrupted(did(done.await?)?).await?;
        } else {
            let wrote = (self.store).write_to_lead(tap, project, word, shown, &base, order);
            let wrote = did(wrote.await?)?;
            if let (Some(phase), Did::Now(None)) = (&steered, &wrote) {
                self.tell_agent(tap, phase, write.generation);
            }
            if let Did::Now(Some(handed)) = wrote {
                fault::point("lead started");
                self.launch(handed.worker, account.id, write.signed_in);
            }
        }
        self.changed();
        if write.draft.is_some() {
            // It waits no more, and that belongs to no project.
            self.everything_changed();
        }
        self.talk_of(project, LogPart::default()).await
    }

    async fn change_words_to_lead(
        &self,
        owner: &str,
        project: &str,
        change: ChangeWords,
    ) -> Reply<Vec<LeadMessage>> {
        self.change_words(owner, OwnWords::Lead(project), &change)
            .await?;
        self.talk_of(project, LogPart::default()).await
    }

    async fn interrupt_lead(
        &self,
        owner: &str,
        project: &str,
        with: InterruptWith,
    ) -> Reply<Vec<LeadMessage>> {
        self.interrupt_with(owner, OwnWords::Lead(project), &with)
            .await?;
        self.talk_of(project, LogPart::default()).await
    }

    async fn proposals(&self, project: &str) -> Reply<Vec<Proposal>> {
        self.project_view(project).await?;
        let lists = self.store.proposals(SPACE, project, DECIDED).await?;
        if lists.is_empty() {
            return Ok(vec![]);
        }
        let tasks = self.store.task_lines(SPACE, None).await?;
        let lists = lists.into_iter();
        let flows = self.workflows().await?;
        Ok(lists
            .map(|one| {
                let mut shown = lists::shown(one.clone(), &tasks);
                if one.decision.is_none() {
                    for line in &mut shown.tasks {
                        let id = &line.workflow.id;
                        line.workflow.stale = flows.stale(project, id, &one.workflows[id].snapshot);
                    }
                }
                shown
            })
            .collect())
    }

    async fn accept_proposal(
        &self,
        owner: &str,
        project: &str,
        accept: AcceptProposal,
    ) -> Reply<Vec<Proposal>> {
        let accounts = accept
            .starts
            .iter()
            .flat_map(|s| {
                agents(
                    &s.account_id,
                    s.agents.as_deref(),
                    s.choices.as_ref().map(Vec::len),
                )
            })
            .collect::<Vec<_>>();
        let sign_ins = self.store.sign_ins(SPACE, &accounts).await?;
        let tap = tap(owner, &accept.request_id).checking(&sign_ins);
        // This can ask a tool, so it comes before the lock. What it says comes in its turn.
        let mut asks = BTreeMap::new();
        let mut agents = BTreeMap::new();
        let proposed = if accept
            .starts
            .iter()
            .any(|s| s.choices.is_some() || s.agents.is_some())
            && !self.store.was_made(tap).await?
        {
            Some(self.proposal_of(project, accept.proposal).await?)
        } else {
            None
        };
        for one in &accept.starts {
            if let Some(view) = &proposed {
                let line = view
                    .list
                    .tasks
                    .iter()
                    .find(|line| line.key == one.key)
                    .ok_or_else(|| refused(store::Refusal::Outdated))?;
                let optional = accept
                    .optional
                    .iter()
                    .flatten()
                    .find(|o| o.key == one.key)
                    .map(|o| optional::chosen(o.chosen.clone()))
                    .unwrap_or_default();
                let phases = view.may_start(line, &optional).unwrap_or_default();
                self.check_plan(
                    tap,
                    one.choices.as_deref(),
                    &phases,
                    (&one.account_id, one.asks.as_ref()),
                    one.agents.as_deref(),
                )
                .await?;
            }
            self.can_ask_steps(tap, one.agents.as_deref()).await?;
            let what = super::step_plan::task_asks(
                false,
                one.asks.as_ref(),
                one.choices.as_deref(),
                one.agents.as_deref(),
            );
            let can = self.can_ask_later(tap, &one.account_id, &what).await;
            asks.insert(&*one.key, (what, can));
        }
        // The same tap again only shows what it did.
        let made = self.store.was_made(tap).await?;
        let about = (project, None);
        let (drafts, _turn) = (self.drafts_of(made, about, accept.drafts.as_ref())).await?;
        let made = made || self.store.was_made(tap).await?;
        let view = self.proposal_of(project, accept.proposal).await?;
        if !made {
            // Or the owner would first repair an account for a list that is over.
            let open = self.store.open_proposals(SPACE).await?;
            if !open.iter().any(|one| one.number == view.number) {
                return Err(refused(store::Refusal::Outdated));
            }
        }
        let leaves = accept.leaves.iter().flatten().map(String::as_str);
        let leaves: BTreeSet<_> = leaves.collect();
        if !made {
            for line in &view.list.tasks {
                if leaves.contains(line.key.as_str()) || line.workflow != brief::SMALL_CHANGE {
                    continue;
                }
                // A copy without the draft number loses its origin even if approval waits.
                if line.draft.is_none()
                    && self
                        .store
                        .matches_given_draft(SPACE, project, &line.design)
                        .await?
                {
                    let why = format!(
                        "Ask the Lead to name the draft for “{}” or write a new plan.",
                        line.title
                    );
                    return Err(Refusal::new(Problem::Blocked, why));
                }
                lists::check_plan(line, &view.workflows)
                    .map_err(|why| Refusal::new(Problem::Blocked, why))?;
            }
        }
        let mut chosen = Vec::new();
        for one in &accept.starts {
            let mut lines = view.list.tasks.iter();
            let Some(line) = lines.find(|line| line.key == one.key) else {
                let why = "This list has no such task, so nothing of it can start.";
                return Err(Refusal::new(Problem::Invalid, why));
            };
            if leaves.contains(&*one.key) {
                let why = "A task that you leave out cannot start.";
                return Err(Refusal::new(Problem::Invalid, why));
            }
            let account = self.account(&one.account_id).await?;
            if !made {
                if one.choices.as_ref().is_none_or(|steps| {
                    steps.len() != one.agents.as_deref().unwrap_or_default().len()
                }) {
                    self.same_person(&account.id, &one.signed_in)?;
                }
                if let Some((_, Err(why))) = asks.get(&*one.key) {
                    let why = lists::cannot_start(&line.title, why);
                    let why = format!("Nothing was created. {why}");
                    return Err(Refusal::new(Problem::Blocked, why));
                }
            }
            let policy = self.tools.policy(&account);
            if let Some(steps) = &one.agents {
                agents.insert(
                    one.key.as_str(),
                    self.step_agents(tap, Some(steps), one.choices.as_deref())
                        .await?,
                );
            }
            chosen.push((one, policy));
        }
        let mut accounts = BTreeMap::new();
        for (one, policy) in &chosen {
            let on = StartsOn {
                kind: show::kind(one.kind),
                policy: *policy,
                signed_in: one.signed_in.as_deref(),
            };
            let same = accounts.entry(&*one.account_id).or_insert(on);
            if (same.kind, same.signed_in) != (on.kind, on.signed_in) {
                return Err(refused(store::Refusal::Outdated));
            }
        }
        let starts = accept.starts.iter();
        let starts = starts.map(|one| (&*one.key, &*one.account_id));
        let starts: BTreeMap<_, _> = starts.collect();
        if starts.len() != accept.starts.len() {
            let why = "A task of the list is named twice.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let asks = asks.into_iter().map(|(line, (what, _))| (line, what));
        let asks = asks.filter(|(_, what)| *what != store::Asks::NOTHING);
        let flows = self.workflows().await?;
        if !made {
            for line in &view.list.tasks {
                if !leaves.contains(line.key.as_str())
                    && let Some(why) = flows.stale(
                        project,
                        &line.workflow,
                        &view.workflows[&line.workflow].snapshot,
                    )
                {
                    return Err(Refusal::new(
                        Problem::Blocked,
                        format!("Nothing was created. {why}"),
                    ));
                }
            }
        }
        let today = view.workflows.keys().filter_map(|id| {
            let kept = flows.resolve(project, id)?;
            Some((id.clone(), kept.text))
        });
        let today = today.collect();
        let flags = accept.flags.into_iter();
        let flags = flags.map(|one| (one.task_id, one.flag)).collect();
        let usual = accept.usual.map(|usual| usual.agent.map(asks::agent));
        let lines = accept.optional.unwrap_or_default();
        let chosen: BTreeMap<_, _> = (lines.iter())
            .map(|line| (&*line.key, optional::chosen(line.chosen.clone())))
            .collect();
        if chosen.len() != lines.len() {
            let why = "A task of the list is named twice.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let screen = Accept {
            limits: accept.limits.as_deref().unwrap_or_default(),
            agents: &agents,
            number: accept.proposal,
            leaves: &leaves,
            starts: &starts,
            asks: &asks.collect(),
            accounts: &accounts,
            base: &accept.base,
            starts_from: &accept.starts_from,
            flags: &flags,
            usual: usual.as_ref().map(Option::as_ref),
            pause: accept.pause,
            tries: accept.tries.unwrap_or(0),
            checks_accept: &accept
                .checks_accept
                .iter()
                .flatten()
                .map(|one| (&*one.key, &*one.step))
                .collect::<Vec<_>>(),
            request_checks: accept.request_checks == Some(true),
            drafts: drafts.as_ref().map(Drafts::right),
            optional: &chosen,
        };
        let accepted = self.store.accept_proposal(tap, screen, &today);
        match accepted.await? {
            Ok(tapped) => did(tapped)?,
            Err(why) => {
                let tasks = self.store.task_lines(SPACE, None).await?;
                return Err(lists::not_accepted(&why, &view, &tasks));
            }
        };
        self.changed();
        self.proposals(project).await
    }

    async fn decline_proposal(
        &self,
        owner: &str,
        project: &str,
        decline: DeclineProposal,
    ) -> Reply<Vec<Proposal>> {
        let _turn = self.owner_turn.lock().await;
        self.proposal_of(project, decline.proposal).await?;
        let tap = tap(owner, &decline.request_id);
        did(self.store.decline_proposal(tap, decline.proposal).await?)?;
        self.changed();
        self.proposals(project).await
    }

    async fn add_task(&self, owner: &str, project: &str, new: NewTask) -> Reply<Task> {
        needs_words("The title", &new.title)?;
        needs_words("The outcome", &new.outcome)?;
        needs_words("The brief", &new.design)?;
        fits("The title", new.title.trim(), LONGEST_TITLE)?;
        fits("The brief", &new.design, LONGEST_DESIGN)?;
        let began = match (new.draft, &new.thread) {
            (None, None) => None,
            (Some(draft), None) => Some(Began::Draft(draft)),
            (None, Some(thread)) => Some(Began::Thread(thread)),
            (Some(_), Some(_)) => {
                let why = "A task begins with a draft or with a thread, not with both.";
                return Err(Refusal::new(Problem::Invalid, why));
            }
        };
        let tap = tap(owner, &new.request_id);
        let sent = store::NewTask {
            project,
            title: new.title.trim(),
            outcome: new.outcome.trim(),
            design: &new.design,
            workflow: &new.workflow,
            snapshot: "",
            phases: &[],
            initiative: new.initiative.as_deref(),
            optional: &[],
            advice: &[],
        };
        // Before the packs are read: whatever became of the workflow since, this tap made its task.
        if let Some(made) = self.store.made_task(tap, sent, began).await? {
            let (Did::Now(id) | Did::Before(id)) = did(made)?;
            return self.full_task(&id).await;
        }
        let kept = self.workflows().await?.resolve(project, &new.workflow);
        let kept = kept.ok_or_else(|| nothing_here("workflow"))?;
        if kept.fingerprint != new.fingerprint {
            return Err(outdated("The pack of this workflow has changed."));
        }
        let workflow = &kept.workflow;
        // A direct import erases the draft when it makes the task. A Lead’s list keeps it.
        if workflow.id == brief::SMALL_CHANGE
            && let Some(number) = new.draft
            && let Some((draft, None)) = self.store.draft(SPACE, number).await?
            && draft.design.trim().lines().eq(new.design.trim().lines())
        {
            return Err(Refusal::new(Problem::Blocked, brief::IMPORTED));
        }
        let phases: Vec<_> = (workflow.steps.iter()).map(new_phase).collect();
        let parts = optional::parts(workflow);
        let task = store::NewTask {
            workflow: &workflow.name,
            snapshot: &kept.text,
            phases: &phases,
            optional: &parts,
            ..sent
        };
        let _turn = self.owner_turn.lock().await;
        let done = self.store.create_task(tap, task, began);
        let id = match did(done.await?)? {
            Did::Now(id) | Did::Before(id) => id,
        };
        self.changed();
        if new.draft.is_some() {
            // It waits no more, and that belongs to no task.
            self.everything_changed();
        }
        self.full_task(&id).await
    }

    async fn start_review(&self, owner: &str, project: &str, new: StartReview) -> Reply<Task> {
        let id = self.begin_review(owner, project, new).await?;
        self.full_task(&id).await
    }

    async fn edit_design(&self, owner: &str, task: &str, new: NewRevision) -> Reply<Task> {
        let is_design = new.is_design == Some(true);
        let what = if is_design { "The design" } else { "The brief" };
        needs_words(what, &new.text)?;
        let _turn = self.owner_turn.lock().await;
        let now = self.task_view(task).await?.text;
        fits(what, &new.text, most_for(&now))?;
        let tap = tap(owner, &new.request_id);
        let done = match is_design {
            true => {
                self.store
                    .revise_design(tap, task, &new.text, new.after, new.accepted.unwrap_or(0))
                    .await?
            }
            false => self.store.revise(tap, task, &new.text, new.after).await?,
        };
        did(done)?;
        self.changed();
        self.full_task(task).await
    }

    async fn accept_brief(&self, owner: &str, task: &str, accept: AcceptBrief) -> Reply<Task> {
        let accounts = accept
            .starts_itself
            .iter()
            .flat_map(|s| agents(&s.account_id, s.agents.as_deref(), Some(s.phases.len())))
            .collect::<Vec<_>>();
        let sign_ins = self.store.sign_ins(SPACE, &accounts).await?;
        let tap = tap(owner, &accept.request_id).checking(&sign_ins);
        if let Some(text) = &accept.text {
            needs_words("The brief", text)?;
            let now = self.task_view(task).await?.brief.unwrap_or_default();
            fits("The brief", text, most_for(&now))?;
        }
        let starts = accept.starts_itself.as_ref();
        let asks = starts.map_or(store::Asks::NOTHING, |s| {
            super::step_plan::task_asks(
                s.keep == Some(true),
                s.asks.as_ref(),
                s.choices.as_deref(),
                s.agents.as_deref(),
            )
        });
        let steps = starts.and_then(|s| s.agents.as_deref());
        self.can_ask_steps(tap, steps).await?;
        if let Some(starts) = starts {
            let phases: Vec<_> = starts.phases.iter().map(|p| p.phase_id.clone()).collect();
            self.check_plan(
                tap,
                starts.choices.as_deref(),
                &phases,
                (&starts.account_id, starts.asks.as_ref()),
                steps,
            )
            .await?;
            self.can_ask_later(tap, &starts.account_id, &asks).await?;
        }
        let _turn = self.owner_turn.lock().await;
        let (closes, stops) = (seen(accept.closes), workers(&accept.stops));
        let agents = self
            .step_agents(tap, steps, starts.and_then(|s| s.choices.as_deref()))
            .await?;
        let phases = starts.map_or_else(Vec::new, |starts| workers(&starts.phases));
        let checks = approved_checks(
            starts.and_then(|s| s.checks_accept),
            starts.and_then(|s| s.checks_shown.clone()),
        )?;
        let shown = store::AcceptBrief {
            limits: accept.limits.as_deref(),
            revision: accept.revision,
            text: accept.text.as_deref(),
            newest: accept.newest,
            accepted: accept.accepted,
            plan: accept.plan,
            closes: &closes,
            stops: &stops,
            undoes: &accept.undoes,
            starts: self
                .with_the_yes(tap, starts, &agents, checks.as_deref(), &phases, &asks)
                .await?,
        };
        let done = did(self.store.accept_brief(tap, task, shown).await?)?;
        let done = done.map(|published| published.fenced);
        self.end_cut_off(done, "brief recorded", Why::NewBrief)
            .await?;
        self.changed();
        self.full_task(task).await
    }

    async fn approve(&self, owner: &str, task: &str, approval: Approval) -> Reply<Task> {
        self.approve_design(owner, task, approval).await
    }

    async fn start_by_itself(&self, owner: &str, task: &str, new: StartByItself) -> Reply<Task> {
        let accounts = agents(
            &new.account_id,
            new.agents.as_deref(),
            Some(new.phases.len()),
        )
        .collect::<Vec<_>>();
        let sign_ins = self.store.sign_ins(SPACE, &accounts).await?;
        let tap = tap(owner, &new.request_id).checking(&sign_ins);
        let (account, phases) = (&new.account_id, workers(&new.phases));
        let ids: Vec<_> = new.phases.iter().map(|p| p.phase_id.clone()).collect();
        self.check_plan(
            tap,
            new.choices.as_deref(),
            &ids,
            (account, new.asks.as_ref()),
            new.agents.as_deref(),
        )
        .await?;
        self.can_ask_steps(tap, new.agents.as_deref()).await?;
        let asks = super::step_plan::task_asks(
            new.keep == Some(true),
            new.asks.as_ref(),
            new.choices.as_deref(),
            new.agents.as_deref(),
        );
        self.can_ask_later(tap, account, &asks).await?;
        let _turn = self.owner_turn.lock().await;
        let agents = self
            .step_agents(tap, new.agents.as_deref(), new.choices.as_deref())
            .await?;
        let starts = self.by_itself(
            tap,
            account,
            &new.signed_in,
            &asks,
            agents.len() < phases.len(),
        );
        let checks = approved_checks(new.checks_accept, new.checks_shown.clone())?;
        let shown = StartsByItself {
            starts: ByItself {
                keep: new.keep == Some(true),
                agents: &agents,
                phases: &phases,
                before: starts_shown(&new.before),
                pause: pause_shown(new.pause, new.pace),
                starts_from: &new.starts_from,
                tries: new.tries.unwrap_or(0),
                checks_accept: checks.as_deref(),
                request_checks: new.request_checks == Some(true),
                ..starts.await?
            },
            publication: new.publication,
            newest: new.newest,
            plan: new.plan,
        };
        did(self.store.start_by_itself(tap, task, shown).await?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn leave_repair(&self, owner: &str, task: &str, leave: LeaveRepair) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &leave.request_id);
        did(self
            .store
            .leave_repair(tap, task, &leave.result_id, leave.generation, leave.save)
            .await?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn end_drafts(&self, owner: &str, task: &str, end: EndDrafts) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &end.request_id);
        if end.reviews_only == Some(true) {
            did(self.store.end_review_reads(tap, task, end.number).await?)?;
        } else {
            did(self.store.end_drafts(tap, task, end.number).await?)?;
        }
        self.changed();
        self.full_task(task).await
    }

    async fn ask_first(&self, owner: &str, task: &str, ask: AskFirst) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &ask.request_id);
        did(self.store.ask_first(tap, task, ask.number).await?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn ask_at_limit(&self, owner: &str, phase: &str, ask: AskAtLimit) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let task = self.task_of(phase).await?;
        let tap = tap(owner, &ask.request_id);
        let done = self.store.ask_after_limit(tap, phase, ask.generation);
        did(done.await?)?;
        self.changed();
        self.full_task(&task).await
    }

    async fn start(&self, owner: &str, phase: &str, start: Start) -> Reply<Task> {
        let sign_ins = self.store.sign_ins(SPACE, &[&start.account_id]).await?;
        let tap = tap(owner, &start.request_id)
            .checking(&sign_ins)
            .starting(&start.warning);
        let asks = asks::asked(start.asks.as_ref());
        let head = if self.store.was_made(tap).await? {
            None
        } else {
            let by = StartedBy::Tap;
            let head = self.look_before_first(phase, &start.account_id, by).await?;
            let account = self.account(&start.account_id).await?;
            self.check_tap(phase, &account, &asks, &start.signed_in)
                .await?;
            head
        };
        let _turn = self.owner_turn.lock().await;
        let (task, account) = if self.store.was_made(tap).await? {
            let task = self.task_of(phase).await?;
            (task, self.account(&start.account_id).await?)
        } else {
            let ready = self
                .ready_to_start(
                    phase,
                    &start.account_id,
                    head,
                    start.command_warning.as_deref(),
                )
                .await?;
            let project = &ready.view.summary.project;
            self.same_pause(project, start.pause).await?;
            self.same_person(&start.account_id, &start.signed_in)?;
            if start.generation != 0 {
                return Err(outdated("This phase has had a worker."));
            }
            // The owner saw both beside the button.
            if ready.base != start.base_commit {
                return Err(outdated("The commit this would start from has changed."));
            }
            same_results(&ready.earlier, &start.earlier)?;
            (ready.view.summary.id, ready.account)
        };
        let order = Order {
            pause: pause_shown(start.pause, start.pace),
            policy: self
                .tools
                .policy_for(&account, start.command_warning.as_deref()),
            ..self.order(&account, start.publication, start.plan, &asks)
        };
        let waiting = messages(&start.waiting)?;
        let first = First {
            base: &start.base_commit,
            earlier: &start.earlier,
            waiting: &waiting,
            keep: start.keep == Some(true),
            design: start.design,
        };
        let done = self.store.start_first(tap, phase, first, order).await;
        if let Did::Now(handed) = did(done?)? {
            self.launch_with(
                handed.worker,
                account.id,
                start.signed_in,
                None,
                start.command_warning,
            );
        }
        self.full_task(&task).await
    }

    async fn resume(&self, owner: &str, phase: &str, resume: Continue) -> Reply<Task> {
        let sign_ins = self.store.sign_ins(SPACE, &[&resume.account_id]).await?;
        let tap = tap(owner, &resume.request_id)
            .checking(&sign_ins)
            .starting(&resume.warning);
        let asks = asks::asked(resume.asks.as_ref());
        let together = if self.store.was_made(tap).await? {
            None
        } else {
            let (view, position) = self.phase_in_task(phase).await?;
            let attempt = self.look_and_ask(&view, &resume.account_id).await?;
            let account = self.account(&resume.account_id).await?;
            self.check_tap(phase, &account, &asks, &resume.signed_in)
                .await?;
            self.bring_together(&view, position, &resume, &attempt)
                .await?
        };
        let _turn = self.owner_turn.lock().await;
        let (view, position) = self.phase_in_task(phase).await?;
        let account = if self.store.was_made(tap).await? {
            self.account(&resume.account_id).await?
        } else {
            same_earlier(&view, position, &resume.earlier)?;
            let project = &view.summary.project;
            self.same_pause(project, resume.pause).await?;
            let account = self
                .usable_for(&resume.account_id, resume.command_warning.as_deref())
                .await?;
            self.same_person(&account.id, &resume.signed_in)?;
            account
        };
        let waiting = messages(&resume.waiting)?;
        let shown = Shown {
            generation: resume.generation,
            base: &resume.base_commit,
            save: resume.save,
            set_aside: resume.set_aside.as_deref(),
            earlier: &resume.earlier,
            waiting: &waiting,
            newer: resume.newer_base.as_deref(),
            joins: together.as_ref().map(Together::joins),
            design: resume.design,
        };
        let order = Order {
            pause: pause_shown(resume.pause, resume.pace),
            policy: self
                .tools
                .policy_for(&account, resume.command_warning.as_deref()),
            ..self.order(&account, resume.publication, resume.plan, &asks)
        };
        if let Did::Now(handed) = did(self.store.resume(tap, phase, shown, order).await?)? {
            if let Some(together) = &together {
                self.after_bringing(&handed.worker, together, &view.summary.project)
                    .await;
            }
            self.launch_with(
                handed.worker,
                account.id,
                resume.signed_in,
                None,
                resume.command_warning,
            );
        }
        self.full_task(&view.summary.id).await
    }

    async fn stop(&self, owner: &str, phase: &str, stop: Stop) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let task = self.task_of(phase).await?;
        let tap = tap(owner, &stop.request_id);
        let done = did(self.store.stop(tap, phase, stop.generation).await?)?;
        self.end_cut_off(done.map(|one| vec![one]), "stop recorded", Why::Owner)
            .await?;
        self.full_task(&task).await
    }

    async fn add_note(&self, owner: &str, phase: &str, note: Note) -> Reply<Task> {
        let interrupts = note.interrupt == Some(true);
        let tap = tap(owner, &note.request_id).when_starting(interrupts, &note.warning);
        if interrupts {
            self.can_interrupt(tap, phase).await?;
        }
        let steered = steers(note.steer, note.interrupt, note.working, true)?;
        if steered {
            self.can_steer(tap, phase, note.generation).await?;
        }
        let _turn = self.owner_turn.lock().await;
        let task = self.task_of(phase).await?;
        let receiver = Receiver {
            generation: note.generation,
            working: note.working,
            outdates: note.outdates.as_deref(),
        };
        let (text, publication) = (&*note.text, note.publication);
        if interrupts {
            let now = self.pays_now(phase).await?;
            let done = (self.store).interrupt_with_note(
                tap,
                phase,
                text,
                publication,
                receiver,
                now.now(),
            );
            self.end_interrupted(did(done.await?)?).await?;
        } else {
            let done = self.store.note(tap, phase, text, publication, receiver);
            if let (true, Did::Now(_)) = (steered, did(done.await?)?) {
                self.tell_agent(tap, phase, note.generation);
            }
        }
        self.changed();
        self.full_task(&task).await
    }

    async fn change_note(&self, owner: &str, phase: &str, change: ChangeNote) -> Reply<Task> {
        let task = self.task_of(phase).await?;
        let ChangeNote {
            request_id,
            message,
            was,
            text,
            publication,
        } = change;
        let of = OwnWords::Note { phase, publication };
        let change = ChangeWords {
            request_id,
            message,
            was,
            text,
        };
        self.change_words(owner, of, &change).await?;
        self.full_task(&task).await
    }

    async fn interrupt_phase(
        &self,
        owner: &str,
        phase: &str,
        with: InterruptWithNote,
    ) -> Reply<Task> {
        let task = self.task_of(phase).await?;
        let InterruptWithNote {
            warning,
            request_id,
            message,
            was,
            generation,
            publication,
        } = with;
        let of = OwnWords::Note { phase, publication };
        let with = InterruptWith {
            warning,
            request_id,
            message,
            was,
            generation,
        };
        self.interrupt_with(owner, of, &with).await?;
        self.full_task(&task).await
    }

    async fn take_result(&self, owner: &str, phase: &str, take: TakeResult) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &take.request_id);
        let (view, position) = self.phase_in_task(phase).await?;
        let result = view.summary.phases[position].result.as_ref();
        let own = result.is_some_and(|result| result.id == take.result_id);
        if !own && !self.store.was_made(tap).await? {
            return Err(outdated("This phase has another result now."));
        }
        did(self.store.take_result(tap, &take.result_id).await?)?;
        self.changed();
        self.full_task(&view.summary.id).await
    }

    async fn decide_result(
        &self,
        owner: &str,
        phase: &str,
        mut decision: ResultDecision,
    ) -> Reply<Task> {
        let task = self.task_of(phase).await?;
        if decision.decision == Verdict::OnlyAccept
            && (decision.sends.is_some() || decision.continues.is_some())
        {
            return Err(Refusal::new(
                Problem::Invalid,
                "Only accept cannot send or continue.",
            ));
        }
        let done = match decision.sends.take() {
            None => {
                let choice = if decision.decision == Verdict::OnlyAccept {
                    Acceptance::Only
                } else {
                    Acceptance::Plain
                };
                self.decide(owner, phase, decision, None, choice).await
            }
            Some(then) => (self.accept_and_send(owner, (&task, phase), decision, then)).await,
        };
        // Only now, or a right to open could send it before the owner's own words are on record.
        done?;
        self.create_soon();
        self.full_task(&task).await
    }

    async fn reopen(&self, owner: &str, phase: &str, reopen: Reopen) -> Reply<Task> {
        let account = reopen.continues.as_ref().map(|on| on.account_id.as_str());
        let sign_ins = self.store.sign_ins(SPACE, account.as_slice()).await?;
        let tap = tap(owner, &reopen.request_id).checking(&sign_ins);
        let tap = reopen
            .continues
            .as_ref()
            .map_or(tap, |on| tap.starting(&on.warning));
        let _turn = self.owner_turn.lock().await;
        let task = self.task_of(phase).await?;
        let saves = reopen.saves.into_iter();
        let undoes = Undoes {
            publication: reopen.publication,
            results: &reopen.undoes,
            closes: &seen(reopen.closes),
            saves: &saves.map(|s| (s.phase_id, s.number)).collect::<Vec<_>>(),
            opens: opens(&reopen.opens),
            left_out: reopen.left_out.as_deref(),
            design: (reopen.design.as_ref()).map(|one| (one.revision, one.review.as_deref())),
        };
        let (findings, continues) = (reopen.findings.as_ref(), reopen.continues.as_ref());
        let (chosen, asks) = self.sent(tap, findings, continues).await?;
        let sends = sends(findings, &chosen, continues, &asks).unwrap_or_default();
        let done = (self.store).reopen_with(tap, &reopen.result_id, undoes, &reopen.note, sends);
        did(done.await?)?;
        self.changed();
        if let Some(opened) = &reopen.opens {
            self.rules_ask_soon(RestsAt::Initiative(&opened.id)).await?;
        }
        self.full_task(&task).await
    }

    async fn add_branch(&self, owner: &str, phase: &str, add: AddBranch) -> Reply<Task> {
        let (view, position) = self.phase_in_task(phase).await?;
        let result = view.summary.phases[position].result.as_ref();
        let own = show::branch_name(&view.summary, position);
        let other = add.branch == show::other_name(&own, &add.result_id);
        let shown = result.is_some_and(|r| r.id == add.result_id);
        let tap = tap(owner, &add.request_id);
        let usual = show::usual(&view.summary, position, &self.around(None).await?);
        let offered = shown && (other || add.branch == usual);
        if !offered && !self.store.was_made(tap).await? {
            return Err(Refusal::new(
                Problem::Outdated,
                "This is not the accepted result any more, or its branch has another name.",
            ));
        }
        let _turn = self.turn_to_give(&view.summary.project).await;
        self.look_for(&add.result_id, &add.branch).await?;
        let retry = self.store.retry_branch(tap, &add.result_id, &add.branch);
        if matches!(did(retry.await?)?, Did::Now(())) {
            self.give(&add.result_id).await;
        }
        self.changed();
        self.full_task(&view.summary.id).await
    }

    async fn run_checks(&self, owner: &str, phase: &str, checks: RunChecks) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let task = self.task_of(phase).await?;
        let tap = tap(owner, &checks.request_id);
        let shown = seen_checks(checks.checks);
        let done = (self.store).rerun_checks(tap, phase, &checks.commit, &shown);
        did(done.await?)?;
        self.changed();
        self.check(&self.task_view(&task).await?.summary.project);
        self.full_task(&task).await
    }

    /// Nothing about it is stored before the check has ended. If Orchard ends first, the check
    /// starts over, so the owner sees it running again.
    async fn stop_check(&self, _: &str, phase: &str, stop: StopCheck) -> Reply<Task> {
        if !self.stops(phase, &stop).await? && !self.stops(phase, &stop).await? {
            return Err(outdated("This check does not run at this moment."));
        }
        self.full_task(&self.task_of(phase).await?).await
    }

    async fn answer(&self, owner: &str, request: &str, answer: Answer) -> Reply<Task> {
        let account = answer.continues.as_ref().map(|on| on.account_id.as_str());
        let sign_ins = self.store.sign_ins(SPACE, account.as_slice()).await?;
        let tap = tap(owner, &answer.request_id).checking(&sign_ins);
        let tap = answer
            .continues
            .as_ref()
            .map_or(tap, |on| tap.starting(&on.warning));
        let _turn = self.owner_turn.lock().await;
        let view = self.request_view(request).await?;
        let mut choices = vec![Choice {
            request,
            version: answer.version,
            publication: answer.publication,
            wording: answer.wording.unwrap_or(view.worded.number),
            response: answer.response_id.as_deref(),
            note: answer.note.as_deref().unwrap_or_default(),
        }];
        for one in answer.more.iter().flatten() {
            let wording = match one.wording {
                Some(wording) => wording,
                None => self.request_view(&one.question_id).await?.worded.number,
            };
            choices.push(Choice {
                request: &one.question_id,
                version: one.version,
                publication: one.publication,
                wording,
                response: one.response_id.as_deref(),
                note: one.note.as_deref().unwrap_or_default(),
            });
        }
        let receiver = Receiver {
            generation: answer.generation,
            working: answer.working,
            outdates: answer.outdates.as_deref(),
        };
        let done = match &answer.continues {
            None => self.store.answer(tap, &choices, receiver).await?,
            Some(on) => {
                if !self.store.was_made(tap).await? {
                    self.can_go_on(on).await?;
                }
                let asks = asks::asked(on.asks.as_ref());
                (self.store)
                    .answer_and_go_on(tap, &choices, receiver, goes_on(on, &asks))
                    .await?
            }
        };
        did(done)?;
        fault::point("answer recorded");
        self.changed();
        self.full_task(&view.task).await
    }

    async fn take(&self, owner: &str, request: &str, take: Take) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let view = self.request_view(request).await?;
        let tap = tap(owner, &take.request_id);
        did(self.store.take(tap, request, take.version).await?)?;
        self.changed();
        self.full_task(&view.task).await
    }

    async fn ask_lead(&self, owner: &str, request: &str, ask: AskLead) -> Reply<Task> {
        let account = (!ask.working).then_some(ask.account_id.as_str());
        let sign_ins = self.store.sign_ins(SPACE, account.as_slice()).await?;
        let tap = tap(owner, &ask.request_id)
            .checking(&sign_ins)
            .when_starting(!ask.working, &ask.warning);
        // A tap that comes again starts nothing, so nobody has to be ready for it.
        if !self.store.was_made(tap).await? {
            self.ask_before_start(&ask.account_id).await?;
            if !ask.working {
                let project = self.request_view(request).await?.project;
                self.lead_can_ask(&project).await?;
            }
        }
        let _turn = self.owner_turn.lock().await;
        let view = self.request_view(request).await?;
        let account = if self.store.was_made(tap).await? {
            self.account(&ask.account_id).await?
        } else {
            let account = self.usable(&ask.account_id).await?;
            // A Lead at work goes on for whoever started it.
            if !ask.working {
                self.same_pause(&view.project, ask.pause).await?;
                self.same_person(&account.id, &ask.signed_in)?;
                fault::point("person compared");
            }
            account
        };
        let base = self.empty_notes(&view.project).await?;
        let shown = LeadShown {
            generation: ask.generation,
            working: ask.working,
            waiting: &messages(&ask.waiting)?,
        };
        let order = Order {
            pause: pause_shown(ask.pause, None),
            ..self.order(&account, 0, 0, &store::Asks::NOTHING)
        };
        let asked = (self.store).ask_lead(tap, request, ask.version, shown, &base, order);
        let asked = did(asked.await?)?;
        if let Did::Now(Some(handed)) = asked {
            fault::point("lead started");
            self.launch(handed.worker, account.id, ask.signed_in);
        }
        self.changed();
        self.full_task(&view.task).await
    }

    async fn set_budget(&self, owner: &str, account: &str, set: SetBudget) -> Reply<Account> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &set.request_id);
        let budget = match set.budget {
            BudgetChoice::NotSet => Spending::NotSet,
            BudgetChoice::NoLimit => Spending::NoLimit,
        };
        let was = show::spending(set.was);
        let starts = set.starts.unwrap_or_default().into_iter();
        let starts: Vec<_> = starts.map(|one| (one.phase_id, one.approval)).collect();
        let done = match budget {
            Spending::NoLimit => {
                let goes_on = set.goes_on.unwrap_or_default().into_iter();
                let goes_on: Vec<_> = goes_on.map(|one| (one.phase_id, one.generation)).collect();
                let allows = Allows {
                    starts: &starts,
                    goes_on: &goes_on,
                    later: set.later.unwrap_or(false),
                };
                self.store.allow(tap, account, was, allows, &now).await?
            }
            _ => self.store.set_budget(tap, account, budget, was).await?,
        };
        if matches!(done, Tapped::Refused(No::Outdated))
            && self.account(account).await?.budget == was
        {
            return Err(outdated("What would start now has changed."));
        }
        did(done)?;
        self.changed();
        self.account_on_page(account).await
    }

    async fn set_favorite(
        &self,
        owner: &str,
        account: &str,
        set: SetFavorite,
    ) -> Reply<Vec<Favorite>> {
        if !is_a_model(&set.model) {
            let why = format!("{:?} cannot be the name of a model.", set.model);
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let tap = tap(owner, &set.request_id);
        let done = self
            .store
            .set_favorite(tap, account, &set.model, set.is_favorite);
        did(done.await?)?;
        self.changed();
        self.favorites().await
    }

    async fn set_starts(&self, owner: &str, account: &str, set: SetStarts) -> Reply<Account> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &set.request_id);
        let view = self.account(account).await?;
        if self.tools.by_use(account).is_none() {
            let why = format!(
                "{} is not paid by use, so you cannot choose this for it.",
                view.name
            );
            return Err(Refusal::new(Problem::Blocked, why));
        }
        let PaidByUse { mark, number } = set.by_use;
        let shown = store::PaidByUse { mark, number };
        let may = set.starts == Starts::Balanced;
        did(self.store.set_starts(tap, account, may, &shown).await?)?;
        self.changed();
        self.account_on_page(account).await
    }

    async fn set_at_limit(&self, owner: &str, account: &str, set: SetAtLimit) -> Reply<Account> {
        self.choose_at_limit(owner, account, set).await?;
        self.account_on_page(account).await
    }

    async fn set_keeps(&self, owner: &str, account: &str, set: SetKeeps) -> Reply<Account> {
        self.keep_a_rest(owner, account, set).await?;
        self.account_on_page(account).await
    }

    async fn looked(&self, owner: &str, phase: &str, looked: Looked) -> Reply<Vec<LeftRun>> {
        self.looked_for(owner, phase, looked).await
    }

    async fn threads(&self) -> Reply<Vec<Thread>> {
        self.all_threads().await
    }

    async fn thread(&self, thread: &str) -> Reply<Thread> {
        self.show_thread(thread).await
    }

    async fn thread_talk(&self, thread: &str, part: LogPart) -> Reply<Vec<ThreadMessage>> {
        self.talk_in(thread, part).await
    }

    async fn thread_log(&self, thread: &str, part: LogPart) -> Reply<Vec<LogLine>> {
        self.log_in(thread, part).await
    }

    async fn thread_step(&self, thread: &str, n: i64) -> Reply<AgentStep> {
        self.step_of(&self.thread_view(thread).await?.phase, n)
            .await
    }

    async fn start_thread(&self, owner: &str, start: StartThread) -> Reply<Thread> {
        self.begin_thread(owner, start).await
    }

    async fn write_in_thread(
        &self,
        owner: &str,
        thread: &str,
        write: WriteInThread,
    ) -> Reply<Thread> {
        self.write_there(owner, thread, write).await
    }

    async fn stop_thread(&self, owner: &str, thread: &str, stop: Stop) -> Reply<Thread> {
        self.stop_there(owner, thread, stop).await
    }

    async fn change_words_in_thread(
        &self,
        owner: &str,
        thread: &str,
        change: ChangeWords,
    ) -> Reply<Thread> {
        self.change_words(owner, OwnWords::Thread(thread), &change)
            .await?;
        self.show_thread(thread).await
    }

    async fn interrupt_thread(
        &self,
        owner: &str,
        thread: &str,
        with: InterruptWith,
    ) -> Reply<Thread> {
        self.interrupt_with(owner, OwnWords::Thread(thread), &with)
            .await?;
        self.show_thread(thread).await
    }

    async fn see_thread(&self, _: &str, thread: &str, see: SeeThread) -> Reply<Thread> {
        self.see_there(thread, &see).await
    }

    async fn put_away(&self, owner: &str, thread: &str, put: PutAway) -> Reply<Thread> {
        self.put_there(owner, thread, put).await
    }

    async fn readers(&self) -> Reply<Vec<Reader>> {
        self.show_readers().await
    }

    async fn allow_reader(&self, owner: &str, allow: AllowReader) -> Reply<Vec<Reader>> {
        self.let_read(owner, &allow).await
    }

    async fn drafts(&self) -> Reply<Vec<Draft>> {
        self.show_drafts().await
    }

    async fn draft(&self, draft: &str) -> Reply<Draft> {
        self.show_draft(draft).await
    }

    async fn let_draft(&self, owner: &str, reader: &str, set: LetDraft) -> Reply<Vec<Reader>> {
        self.let_leave(owner, reader, &set).await
    }

    async fn opened_draft(
        &self,
        owner: &str,
        draft: &str,
        opened: OpenedDraft,
    ) -> Reply<Vec<Draft>> {
        self.has_opened(owner, draft, &opened).await
    }

    async fn throw_away_draft(
        &self,
        owner: &str,
        draft: &str,
        throw: ThrowAwayDraft,
    ) -> Reply<Vec<Draft>> {
        self.throw_away(owner, draft, &throw).await
    }

    async fn take_back_reader(
        &self,
        owner: &str,
        reader: &str,
        take: TakeBackReader,
    ) -> Reply<Vec<Reader>> {
        self.take_back(owner, reader, &take).await
    }

    async fn ask_tool(&self, _: &str, account: &str, _: AskTool) -> Reply<ToolAnswer> {
        let (view, at) = (self.account(account).await?, self.store.now().await?);
        let called = Instant::now();
        self.ask_in_time(account).await;
        let (orchard, id) = (self.clone(), account.to_owned());
        blocking(move || orchard.tools.owner_asked(&id)).await?;
        lock(&self.asked_in_vain).retain(|_, wait| wait.account != account);
        // What was left is not known any more, and the store cannot tell that.
        self.everything_changed();
        self.maybe_free.notify_one();
        Ok(ToolAnswer {
            account: self
                .tools
                .show(&view, &self.accounts_on_current_plans().await?),
            at,
            answered: self.tools.answered_since(account, called),
        })
    }

    async fn add_initiative(
        &self,
        owner: &str,
        project: &str,
        new: NewInitiative,
    ) -> Reply<Initiative> {
        let aim = plans::aim(&new.name, &new.goal, &new.reached_when, &new.wanted_by)?;
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &new.request_id);
        let made = self.store.create_initiative(tap, project, aim).await?;
        let (Did::Now(id) | Did::Before(id)) = did(made)?;
        self.changed();
        self.initiative(&id).await
    }

    async fn change_initiative(
        &self,
        owner: &str,
        id: &str,
        new: ChangeInitiative,
    ) -> Reply<Initiative> {
        let aim = plans::aim(&new.name, &new.goal, &new.reached_when, &new.wanted_by)?;
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &new.request_id);
        did((self.store.change_initiative(tap, id, new.version, aim)).await?)?;
        self.changed();
        self.initiative(id).await
    }

    async fn complete(&self, owner: &str, id: &str, complete: Complete) -> Reply<Initiative> {
        let tap = tap(owner, &complete.request_id);
        self.look_who_has(tap, RolloutsOf::Initiative(id)).await?;
        let _turn = self.owner_turn.lock().await;
        let shown = Completing {
            version: complete.version,
            results: &complete.results,
            open: &plans::seen(complete.open)?,
            unchecked: &plans::seen(complete.unchecked)?,
            waited_for_by: &complete.waited_for_by,
        };
        let done = did(self.store.complete(tap, id, shown).await?)?;
        self.end_cut_off(done, "complete recorded", Why::Dropped)
            .await?;
        self.changed();
        self.initiative(id).await
    }

    async fn open_initiative(
        &self,
        owner: &str,
        id: &str,
        open: OpenInitiative,
    ) -> Reply<Initiative> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &open.request_id);
        did(self.store.open_initiative(tap, id, open.version).await?)?;
        self.changed();
        self.rules_ask_soon(RestsAt::Initiative(id)).await?;
        self.initiative(id).await
    }

    async fn let_rules_act_for_all(
        &self,
        owner: &str,
        id: &str,
        rests: LetRulesAct,
    ) -> Reply<Initiative> {
        self.let_act(owner, RestsAt::Initiative(id), rests).await?;
        self.initiative(id).await
    }

    async fn move_task(&self, owner: &str, task: &str, to: MoveTask) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &to.request_id);
        let (was, to) = (to.was.as_deref(), to.initiative_id.as_deref());
        did(self.store.move_task(tap, task, was, to).await?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn set_project_priority(
        &self,
        owner: &str,
        project: &str,
        set: SetPriority,
    ) -> Reply<Project> {
        self.rank(owner, Ranks::Project(project), set).await?;
        self.full_project(project).await
    }

    async fn set_initiative_priority(
        &self,
        owner: &str,
        initiative: &str,
        set: SetPriority,
    ) -> Reply<Initiative> {
        self.rank(owner, Ranks::Initiative(initiative), set).await?;
        self.initiative(initiative).await
    }

    async fn set_task_priority(&self, owner: &str, task: &str, set: SetPriority) -> Reply<Task> {
        self.rank(owner, Ranks::Task(task), set).await?;
        self.full_task(task).await
    }

    async fn set_plan(&self, owner: &str, task: &str, set: SetPlan) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tasks = self.store.task_lines(SPACE, None).await?;
        let own = tasks.iter().find(|one| one.id == task);
        let own = own.ok_or_else(|| nothing_here("task"))?;
        let plan = Plan {
            version: set.version,
            flag: plans::flag(&set.flag)?,
            waits: &plans::waits(own, &set.waits)?,
        };
        let tap = tap(owner, &set.request_id);
        let set = self.store.set_plan(tap, task, plan).await?;
        did(set.map_err(|why| plans::impossible(&why, own, &tasks))?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn say_point(&self, owner: &str, task: &str, say: SayPoint) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &say.request_id);
        let says = Says {
            result: Some(&say.result_id),
            flag: say.flag.as_deref(),
            newest: say.newest,
            point: plans::point(say.point),
            reached: say.reached,
            note: say.note.as_deref().unwrap_or_default(),
        };
        let said = self.store.say(tap, task, says).await?;
        did(said.map_err(plans::not_theirs)?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn drop_task(&self, owner: &str, task: &str, drop: DropTask) -> Reply<Task> {
        let tap = tap(owner, &drop.request_id);
        self.look_who_has(tap, RolloutsOf::Task(task)).await?;
        let _turn = self.owner_turn.lock().await;
        let stops = drop.stops.into_iter();
        let shown = Dropping {
            publication: drop.publication,
            result: drop.result_id.as_deref(),
            stops: &stops
                .map(|w| (w.phase_id, w.generation))
                .collect::<Vec<_>>(),
            waited_for_by: &drop.waited_for_by,
            note: drop.note.as_deref().unwrap_or_default(),
        };
        let done = did(self.store.drop_task(tap, task, shown).await?)?;
        self.forget_soon.notify_one();
        self.end_cut_off(done, "drop recorded", Why::Dropped)
            .await?;
        self.changed();
        self.full_task(task).await
    }

    async fn send_pull_request(
        &self,
        owner: &str,
        task: &str,
        send: SendPullRequest,
    ) -> Reply<Task> {
        self.send(owner, task, send).await?;
        self.full_task(task).await
    }

    async fn finish_pull_request(
        &self,
        owner: &str,
        task: &str,
        finish: FinishPullRequest,
    ) -> Reply<Task> {
        self.finish(owner, task, finish).await?;
        self.full_task(task).await
    }

    async fn leave_pull_request(
        &self,
        owner: &str,
        task: &str,
        leave: LeavePullRequest,
    ) -> Reply<Task> {
        self.leave(owner, task, leave).await?;
        self.full_task(task).await
    }

    async fn decline_wish(&self, owner: &str, task: &str, no: DeclineWish) -> Reply<Task> {
        self.decline_a_wish(owner, task, no).await?;
        self.full_task(task).await
    }

    async fn put_wish_away(&self, owner: &str, task: &str, away: PutWishAway) -> Reply<Task> {
        self.put_a_wish_away(owner, task, away).await?;
        self.full_task(task).await
    }

    async fn let_rule_count(&self, owner: &str, task: &str, again: LetRuleCount) -> Reply<Task> {
        self.let_the_rule_count(owner, task, again).await?;
        self.full_task(task).await
    }

    async fn leave_out(&self, owner: &str, task: &str, leave: LeaveOut) -> Reply<Task> {
        let tap = tap(owner, &leave.request_id);
        if !self.store.was_made(tap).await? {
            let view = self.task_view(task).await?;
            self.read_before_finishing(&view, Acceptance::Ending, leave.effects.as_deref())
                .await?;
        }
        let _turn = self.owner_turn.lock().await;
        let shown = store::Rest {
            publication: leave.rest.publication,
            result: leave.rest.result_id,
            phases: leave.rest.phase_ids,
            last: leave.rest.last,
        };
        let seen = leave.effects.unwrap_or_default();
        let list = serde_json::to_string(&seen).expect("acceptance facts are JSON");
        let done = did(self
            .store
            .leave_out_after(tap, task, &shown, &list, |ending| {
                Box::pin(self.ending_agrees(
                    task,
                    ending.into_iter().collect(),
                    Acceptance::Ending,
                    &seen,
                ))
            })
            .await?)?;
        self.forget_soon.notify_one();
        self.changed();
        if matches!(done, Did::Now(_)) {
            self.create_soon();
        }
        self.full_task(task).await
    }

    async fn bring_back(&self, owner: &str, task: &str, bring: BringBack) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &bring.request_id);
        let links = self.approval_links(bring.access).await?;
        did(self
            .store
            .bring_back_with_links(tap, task, &bring.left_out, &links)
            .await?)?;
        self.changed();
        self.full_task(task).await
    }

    async fn take_up(&self, owner: &str, task: &str, up: TakeUpTask) -> Reply<Task> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &up.request_id);
        let shown = TakingUp {
            publication: up.publication,
            result: up.result_id.as_deref(),
            opens: opens(&up.opens),
        };
        did(self.store.take_up(tap, task, shown).await?)?;
        self.changed();
        self.check(&self.task_view(task).await?.summary.project);
        self.rules_ask_soon(RestsAt::Task(task)).await?;
        if let Some(opened) = &up.opens {
            self.rules_ask_soon(RestsAt::Initiative(&opened.id)).await?;
        }
        self.full_task(task).await
    }

    async fn let_rules_act(&self, owner: &str, task: &str, rests: LetRulesAct) -> Reply<Task> {
        self.let_act(owner, RestsAt::Task(task), rests).await?;
        self.full_task(task).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_has_an_end_and_an_older_longer_one_can_still_be_corrected() {
        let long = "a".repeat(LONGEST_DESIGN);
        assert!(fits("The brief", &long, most_for("")).is_ok());
        let longer = format!("{long}bc");
        let refusal = fits("The brief", &longer, most_for(&long)).unwrap_err();
        assert_eq!(
            refusal.message,
            "The brief has 100002 characters. At most 100000 are possible."
        );
        let older = format!("{long}bcd");
        assert!(fits("The brief", &longer, most_for(&older)).is_ok());
        assert!(fits("The brief", &older, most_for(&longer)).is_err());
        // One sign, but two for a browser.
        assert!(fits("The title", "\u{1f600}", 1).is_err());
    }
}
