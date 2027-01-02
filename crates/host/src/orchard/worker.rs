//! What a run can do. A change writes the commit first, then everything about it in one
//! transaction of the store, then moves the branch.

use std::collections::BTreeMap;

use orchard_core::{
    RunFor,
    question::Refused,
    review::{Misfit, Scope, Word, outside},
};
use orchard_runner::{Commit, Misplaced};
use orchard_store::{
    self as store, Answered, Asked as AskedNow, Asking, Begun, Call, Choice, Designed, Finished,
    LeadAnswer, LeadSaid, LogKind, Made, Moved, Progress, Reported, Role as Holds, Saving,
    Standing, Wording, Worker as Holder,
};
use serde::{Deserialize, Serialize};

use super::{
    Orchard, Reply, SPACE, brief, drafts, fault, lists, optional,
    projects::check_how_to_try,
    runner,
    runs::{Answer, Why, left_out},
    show, threads,
};
use crate::{
    Tool,
    by_use::Token,
    desk::*,
    types::{
        Finding, HelpKind, HelpState, Id, NOT_ANSWERED, NOT_READ, Problem, Refusal, ReviewScope,
        ReviewWord, TaskStage, TaskSummary, Weight, With,
    },
};

const NO_SUCH_RESULT: &str = "No result with this ID waits for you, so nothing was accepted. Call \
    take_messages and use the `resultId` of one of the `results`.";

const NO_LIST: &str = "This phase is no review, so it has no list `findings`. Leave it out, and name what is \
    missing in `gaps`.";

const NO_DESIGN: &str = "There is no design that belongs to this brief yet. Save one with \
    write_design, then finish the step.";

/// How much a refusal repeats of the name of a file.
pub(super) const NAME: usize = 100;

/// The most news that a Lead gets at once.
const LEAD_NEWS: i64 = 30;
/// How much of its conversation with the owner a Lead gets beside what waits for an answer.
const LEAD_TALK: i64 = 20;
/// How many tasks of its project a Lead gets at once, those that are open and those that are finished.
pub(super) const PLAN_OPEN: usize = 100;
pub(super) const PLAN_FINISHED: usize = 30;
/// How many lists of new tasks beside those that are open.
const PLAN_DECIDED: i64 = 10;

/// What a save answers beside what the store knows.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Extra {
    left_out: Vec<String>,
}

impl Extra {
    pub fn of(made: &Made) -> Vec<String> {
        let extra: Self = serde_json::from_str(&made.extra).unwrap_or_default();
        extra.left_out
    }
}

fn planned(task: TaskSummary, flag: Option<String>) -> PlannedTask {
    let phases = task.phases.into_iter().map(|phase| PlannedPhase {
        name: phase.name,
        status: phase.status,
    });
    PlannedTask {
        id: task.id,
        title: task.title,
        workflow: task.workflow,
        stage: task.stage,
        phases: phases.collect(),
        waits: task.waits,
        flag,
        initiative: task.initiative_id,
    }
}

fn offered(kept: super::brief::Kept) -> OfferedWorkflow {
    let workflow = kept.workflow;
    let parts = optional::offered(&workflow);
    let phases = workflow.steps.into_iter().map(|step| OfferedPhase {
        ask_me: step.ask_me,
        name: step.name,
        purpose: step.purpose,
    });
    OfferedWorkflow {
        fingerprint: super::workflows::label(&kept.text).map(|_| kept.fingerprint),
        id: workflow.id,
        name: workflow.name,
        description: workflow.description,
        design_template: workflow.design_template,
        brief_template: workflow.brief_template,
        phases: phases.collect(),
        optional: parts,
    }
}

/// A commit that exists and that the store does not know yet.
pub(super) struct Written {
    pub standing: Standing,
    commit: String,
    pub left_out: Vec<String>,
    handled: Vec<i64>,
}

impl Written {
    pub fn saving<'a>(&'a self, note: &'a str) -> Saving<'a> {
        Saving {
            after: self.standing.after,
            files: &self.commit,
            note,
            handled: &self.handled,
        }
    }

    /// Nothing is new since this worker's own last save.
    fn is_old(&self) -> bool {
        let same = self.commit == self.standing.files && self.handled.is_empty();
        self.standing.has_saved && same
    }
}

pub(super) fn holder(worker: &Worker) -> Holder {
    Holder {
        space: worker.space.clone(),
        phase: worker.phase.clone(),
        generation: worker.generation,
    }
}

fn role(holds: Holds) -> Role {
    match holds {
        Holds::Phase => Role::Worker,
        Holds::Design => Role::Designer,
        Holds::DesignReview => Role::DesignReviewer,
        Holds::Lead => Role::Lead,
        Holds::Thread => Role::Thread,
        Holds::Logs => Role::Logs,
        Holds::ReviewRequest => Role::ReviewRequest,
    }
}

/// The project of a worker or a Lead. An agent of a thread has no tool that needs one.
pub(super) fn project_of(standing: &Standing) -> Reply<&str> {
    let project = standing.is_for.project();
    project.ok_or_else(|| super::nothing_here("project"))
}

pub(super) fn over() -> Refusal {
    Refusal::new(
        Problem::SignedOut,
        "This run has ended, so nothing was changed. End your turn.",
    )
}

fn refuse(problem: Problem, why: &str) -> Refusal {
    Refusal::new(problem, why)
}

pub(super) fn not_saved(progress: &Progress) -> Refusal {
    match progress {
        Progress::Fenced => over(),
        Progress::OutOfOrder => refuse(
            Problem::Outdated,
            "Another save came first. Nothing was changed. Try again.",
        ),
        Progress::NotHanded => refuse(
            Problem::Invalid,
            "A message in `handled` is not one you were handed. Nothing was saved. Call \
             take_messages and use its IDs.",
        ),
        Progress::Unread => refuse(
            Problem::Outdated,
            &format!(
                "{NOT_READ} Nothing was proposed, and your run goes on. Call take_messages, do \
                 what the message needs, and then finish."
            ),
        ),
        Progress::OwnerWaits => refuse(
            Problem::Blocked,
            &format!(
                "{NOT_ANSWERED} Call take_messages if you have not read it, answer with \
                 reply_to_owner, and then finish."
            ),
        ),
        Progress::WrongRole => refuse(Problem::Forbidden, "This run cannot do that."),
        Progress::Saved(_) => refuse(Problem::Failed, "Orchard could not tell what it saved."),
    }
}

/// No sentence here may tempt a worker to leave out a gap.
fn does_not_fit(misfit: Misfit) -> Refusal {
    let why = match misfit {
        Misfit::Missing => {
            "This phase is the independent review, and `review` is missing. Add `clear` if \
             nothing has to be repaired before going on. Otherwise add `findings`, and put each \
             one into the list `findings`."
        }
        Misfit::NoReview => "This phase is not the independent review. Leave `review` out.",
        Misfit::ClearWithGaps => {
            "`clear` goes only with empty `gaps` and without a finding that is more than `small`. If \
             something has to be repaired before going on, or could not be checked, keep it and say \
             `findings`."
        }
        Misfit::FindingsWithoutText => {
            "The word `findings` needs one that is more than `small` in the list `findings`, or in \
             `gaps` something that you could not check. A `small` one alone goes with `clear`."
        }
        Misfit::NoScope => {
            "Nobody asked this phase whether a change stayed inside an approved design. Leave `scope` \
             and `outside` out."
        }
        Misfit::InsideWithParts => {
            "`scope` says `inside`, and `outside` names a part that is not. If a part is outside the \
             approved design, keep it and say `outside`."
        }
        Misfit::OutsideWithoutParts => {
            "`scope` says `outside`. Name each part that the approved design does not ask for in the \
             list `outside`."
        }
        Misfit::PartsWithoutScope => {
            "`outside` names parts, and `scope` is missing. Add `outside` as its word."
        }
    };
    not_proposed(why)
}

fn not_proposed(why: &str) -> Refusal {
    let rest = "Then call finish_phase again. Nothing was proposed, and your run goes on.";
    refuse(Problem::Invalid, &format!("{why} {rest}"))
}

fn no_such_finding(answered: &[store::FindingAnswer], at: usize, from: &str) -> Refusal {
    let one = &answered[at];
    let (nth, finding, review) = (at + 1, one.finding, one_name(&one.review));
    let why = format!(
        "Entry {nth} of `answered` names finding {finding} of the review {review}, which is not there or is \
         named twice. {from}, and try again."
    );
    refuse(Problem::Invalid, &why)
}

/// The name of a file as one word of a sentence, however long it is and whatever stands in it.
fn one_name(file: &str) -> String {
    let start: String = file.chars().take(NAME).collect();
    let more = if start.len() < file.len() { "…" } else { "" };
    format!("{start:?}{more}")
}

fn found(one: Finding) -> orchard_store::Finding {
    orchard_store::Finding {
        weight: match one.weight {
            Weight::Blocks => orchard_store::Weight::Blocks,
            Weight::Matters => orchard_store::Weight::Matters,
            Weight::Small => orchard_store::Weight::Small,
        },
        place: one.place.map(|place| (place.file, place.line)),
        text: one.text,
        evidence: one.evidence,
    }
}

/// Something about a call that is there although the store just said it was made.
pub(super) fn lost() -> Refusal {
    refuse(
        Problem::Failed,
        "Orchard made the change but lost its answer.",
    )
}

fn saved(made: &Made) -> Reply<Saved> {
    let (save, commit) = made.save.clone().ok_or_else(lost)?;
    Ok(Saved {
        save,
        commit,
        left_out: Extra::of(made),
    })
}

fn asked(made: &Made) -> Reply<Asked> {
    Ok(Asked {
        request_id: made.request.clone().ok_or_else(lost)?,
        with: if made.with_lead {
            With::Lead
        } else {
            With::Owner
        },
        left_out: Extra::of(made),
    })
}

fn proposed(made: &Made) -> Reply<Proposed> {
    let (_, commit) = made.save.clone().ok_or_else(lost)?;
    Ok(Proposed {
        result_id: made.result.clone().ok_or_else(lost)?,
        commit,
        left_out: Extra::of(made),
    })
}

fn attached(made: &Made) -> Reply<Attached> {
    let (_, commit) = made.save.clone().ok_or_else(lost)?;
    Ok(Attached { commit })
}

fn settled(made: &Made) -> Reply<Settled> {
    let answered = made.tool == Tool::AnswerQuestion.name();
    Ok(Settled {
        request_id: made.request.clone().ok_or_else(lost)?,
        state: if answered {
            HelpState::Answered
        } else {
            HelpState::Open
        },
        with: if answered { With::Lead } else { With::Owner },
    })
}

fn kept(made: &Made) -> Reply<FeedbackKept> {
    let feedback_id = made.feedback.clone().ok_or_else(lost)?;
    Ok(FeedbackKept { feedback_id })
}

/// The answer a call got, made again from what the store knows.
fn answer(made: &Made) -> Reply<serde_json::Value> {
    fn json<T: Serialize>(answer: &T) -> serde_json::Value {
        serde_json::to_value(answer).expect("an answer is JSON")
    }
    Ok(match &*made.tool {
        "save_progress" | "finish" => json(&saved(made)?),
        "request_help" => json(&asked(made)?),
        "wait_for" => json(&super::agents_outside::waits(made)?),
        "finish_phase" => json(&proposed(made)?),
        "attach_evidence" => json(&attached(made)?),
        "answer_question" | "pass_up" => json(&settled(made)?),
        "submit_feedback" => json(&kept(made)?),
        _ => return Err(lost()),
    })
}

impl Orchard {
    pub(super) async fn made(&self, worker: &Holder, call: &str) -> Reply<Option<Made>> {
        Ok(self.store.made(worker, call).await?)
    }

    /// What a call just made. The store wrote it down together with the change.
    pub(super) async fn just_made(&self, worker: &Holder, call: &str) -> Reply<Made> {
        self.made(worker, call).await?.ok_or_else(lost)
    }

    /// `Some` if this call did its work before.
    pub(super) async fn begin_call(
        &self,
        worker: &Holder,
        call: &str,
        tool: Tool,
        left_out: Vec<String>,
    ) -> Reply<Option<Made>> {
        let named = Call {
            id: call,
            tool: tool.name(),
        };
        let extra = serde_json::to_string(&Extra { left_out }).expect("a list of words is JSON");
        match self.store.begin_call(worker, named, &extra).await? {
            Begun::New => Ok(None),
            Begun::Before(made) => Ok(Some(made)),
            Begun::Fenced => Err(over()),
        }
    }

    /// The first step of a save.
    pub(super) async fn write(
        &self,
        worker: &Holder,
        note: &str,
        handled: &[Id],
    ) -> Reply<Written> {
        let standing = self.standing(worker).await?;
        let handled = self.unhandled(worker, handled).await?;
        // A read-only phase keeps its files as they are, and so does a thread. Edits are set aside
        // at the end. A Lead saves its notes.
        if !matches!(standing.is_for, RunFor::Lead { .. }) && standing.read_only {
            return Ok(Written {
                commit: standing.files.clone(),
                standing,
                left_out: vec![],
                handled,
            });
        }
        let copy = self.copy_for(&standing).await?;
        let last = Commit::parse(&standing.files)?;
        let (folder, note) = (self.places.work(worker), note.to_owned());
        let written = runner(move || copy.write_save(&folder, &last, &note)).await?;
        fault::point("save written");
        Ok(Written {
            standing,
            commit: written.commit.as_str().into(),
            left_out: left_out(&written.left_out),
            handled,
        })
    }

    /// Refuses if this run asked for an answer that came in parts and did not get all of them.
    fn has_read(&self, worker: &Holder, tool: Tool) -> Reply<()> {
        let left = self.live.left(worker, tool);
        let Some(next) = left.first() else {
            return Ok(());
        };
        let name = tool.name();
        Err(Refusal::new(
            Problem::Invalid,
            format!(
                "You have not read all of {name}, so nothing was saved. Call {name} with `part`: \
                 {next}, and go on until the last part. Then try this again."
            ),
        ))
    }

    /// Whoever never got its brief worked without the design, and one that read only a part of it may
    /// have missed something.
    pub(super) fn may_end(&self, worker: &Holder) -> Reply<()> {
        if self.live.never_got(worker, Tool::GetBrief) {
            return Err(refuse(
                Problem::Invalid,
                "You never got your brief, so nothing was saved. Call get_brief, read all of it, \
                 and compare your work with it. Then try this again.",
            ));
        }
        self.has_read(worker, Tool::GetBrief)?;
        self.has_read(worker, Tool::TakeMessages)
    }

    /// The deliveries behind the IDs a model names, without those it handled before. A Lead may
    /// name a question by its own ID.
    async fn unhandled(&self, worker: &Holder, named: &[Id]) -> Reply<Vec<i64>> {
        if named.is_empty() {
            return Ok(vec![]);
        }
        self.has_read(worker, Tool::TakeMessages)?;
        let handed = self.store.handling(worker).await?;
        let mut handled = Vec::new();
        for name in named {
            let mut known = false;
            for one in &handed {
                if show::message_id(one.delivery) == *name || one.question.as_ref() == Some(name) {
                    known = true;
                    if !one.done && !handled.contains(&one.delivery) {
                        handled.push(one.delivery);
                    }
                }
            }
            if !known {
                return Err(Refusal::new(
                    Problem::Invalid,
                    format!(
                        "You were not handed a message {name}. Nothing was saved. Call \
                         take_messages and use its IDs."
                    ),
                ));
            }
        }
        Ok(handled)
    }

    /// What follows a recorded save. Nothing here can undo it, so a problem goes into the log.
    pub(super) async fn after_save(&self, worker: &Holder, written: &Written) {
        fault::point("save recorded");
        let moved = self.move_branch(&worker.phase, &written.commit).await;
        fault::point("branch moved");
        let mut lines = Vec::new();
        for name in &written.left_out {
            lines.push(format!("This save does not hold {name}"));
        }
        if let Err(refusal) = moved {
            lines.push(refusal.message);
        }
        let lines: Vec<_> = (lines.iter())
            .map(|line| (LogKind::Problem, &**line))
            .collect();
        self.write_down(worker, &lines).await;
        self.changed();
        if let RunFor::Task { project, .. } = &written.standing.is_for {
            self.check(project);
        }
    }

    /// Refuses findings at a place that the reviewed commit does not have, so that each one on the
    /// page leads somewhere.
    async fn has_places(
        &self,
        project: &str,
        commit: &str,
        findings: &[orchard_store::Finding],
    ) -> Reply<()> {
        let listed = findings.iter().enumerate();
        let (which, places): (Vec<_>, Vec<_>) = listed
            .filter_map(|(at, one)| Some((at + 1, one.place.clone()?)))
            .unzip();
        if places.is_empty() {
            return Ok(());
        }
        let (copy, commit) = (self.copy_of(project).await?, Commit::parse(commit)?);
        let asked = places.clone();
        let wrong = runner(move || copy.misplaced(&commit, &asked)).await?;
        let Some((at, why)) = wrong else {
            return Ok(());
        };
        let (number, file) = (which[at], one_name(&places[at].0));
        let why = match why {
            Misplaced::NoFile => format!(
                "names the file {file}, which the reviewed commit does not have. Write its real path \
                 from the top of the repository, as `git ls-files -z` gives it, without git's quotes \
                 and escapes. If the pull request removed it, or its name cannot be written, leave \
                 out `place` and name it in `text`."
            ),
            Misplaced::Ends(lines) => format!(
                "names a line that is not there: at the reviewed commit {file} ends at line {lines}. \
                 Count in the whole file, not in the difference. If the pull request removed the \
                 line, leave out `place` and name it in `text`."
            ),
            Misplaced::TooLarge => format!(
                "names a line of {file}, which is too large to count its lines. Leave out `line`, and \
                 say in `text` where it is."
            ),
        };
        Err(not_proposed(&format!("Finding {number} {why}")))
    }

    /// Whatever the agent still does no longer counts, so it may only finish its last words.
    pub(super) fn over(&self, worker: &Holder, project: &str) {
        self.live.end(worker, Why::SaidAll);
        self.changed();
        let project = project.to_owned();
        self.spawn(|orchard| async move { orchard.wake_lead(&project).await });
    }

    async fn asking(&self, standing: &Standing, help: RequestHelp) -> Reply<Asking> {
        let task = standing.is_for.task().unwrap_or_default();
        let current = brief::subject_revision(standing.designs, standing.publication);
        if let Some(named) = help.subject_revision.as_ref().filter(|r| **r != current) {
            let part = if standing.designs { "brief" } else { "design" };
            return Err(Refusal::new(
                Problem::Outdated,
                format!(
                    "`subjectRevision` is {named}, but you work from {current}. Nothing was \
                     asked. Call get_brief again. Copy `{part}.subjectRevision` if the question \
                     still applies."
                ),
            ));
        }
        let section = match &help.design_ref {
            Some(named) => {
                let (what, text) = match standing.designs {
                    true => {
                        let brief = self.accepted_brief(&self.task_view(task).await?).await?;
                        ("accepted brief", brief.map(|brief| brief.text))
                    }
                    false => {
                        let design = self.approved_design(task).await?;
                        ("approved design", design.map(|design| design.text))
                    }
                };
                let section = text.and_then(|text| brief::section(&text, &named.artifact_ref));
                Some(section.ok_or_else(|| {
                    Refusal::new(
                        Problem::Invalid,
                        format!(
                            "The {what} has no section {}. Nothing was asked. Put the words of a \
                             heading in `artifactRef`, joined by hyphens.",
                            named.artifact_ref
                        ),
                    )
                })?)
            }
            None => None,
        };
        let mut attempts = help.attempts;
        if !help.evidence_refs.is_empty() {
            attempts.push(format!("Evidence: {}", help.evidence_refs.join(", ")));
        }
        Ok(Asking {
            kind: show::asked_kind(help.kind),
            blocking: help.blocking,
            requested_scope: help.requested_scope,
            section,
            wording: Wording {
                goal: help.goal,
                situation: help.situation,
                ask: help.ask,
                safe_default: help.safe_default,
                recommendation: help.recommendation,
                can_continue: help.can_continue,
                attempts,
                options: choices(help.options),
            },
        })
    }

    /// The option that an answer chose, as its question offered it.
    async fn offered(
        &self,
        question: &str,
        chosen: &orchard_core::delivery::Chosen,
    ) -> Reply<Option<crate::desk::Chosen>> {
        let Some(response) = &chosen.response else {
            return Ok(None);
        };
        let wordings = self.store.wordings(SPACE, question).await?;
        let label = wordings
            .into_iter()
            .find(|worded| worded.number == chosen.wording)
            .and_then(|worded| {
                let position = worded.responses.iter().position(|id| id == response)?;
                worded.wording.options.into_iter().nth(position)
            });
        let (label, consequence) = label.ok_or_else(|| super::nothing_here("option"))?;
        Ok(Some(crate::desk::Chosen {
            response_id: response.clone(),
            wording: chosen.wording,
            label,
            consequence,
        }))
    }

    /// The questions behind a Lead's messages, with the approval each is about.
    async fn questions(&self, worker: &Holder) -> Reply<Vec<Question>> {
        let around = self.around(None).await?;
        let mut questions: Vec<Question> = Vec::new();
        for handed in self.store.handling(worker).await? {
            let Some(id) = handed.question.filter(|_| !handed.done) else {
                continue;
            };
            // The owner can take one and give it back, and then two messages are about it.
            if questions.iter().any(|one| one.request.id == id) {
                continue;
            }
            let Some(request) = self.store.request(SPACE, &id).await? else {
                continue;
            };
            // Someone else may have settled it since it was handed over.
            let shown = show::request(&request, &around);
            if shown.state != HelpState::Open || shown.with != With::Lead {
                continue;
            }
            let task = self.task_view(&request.task).await?;
            // While an agent designs, nothing is approved, and the accepted brief is all that there is.
            let (design, brief) = match self.design_of(&task).await? {
                Some(design) => (Some(design), None),
                None => (None, self.accepted_brief(&task).await?),
            };
            if design.is_some() || brief.is_some() {
                let has = |one: &Question| one.request.task_id == shown.task_id;
                let known = questions.iter().any(has);
                questions.push(Question {
                    request: shown,
                    design: design.filter(|_| !known),
                    brief: brief.filter(|_| !known),
                    origin: task.drafted_by.as_deref().map(brief::origin),
                });
            }
        }
        Ok(questions)
    }
}

/// A design has to say yes or no to each part that its workflow leaves open, or the owner would have to
/// decide on one of which nobody told them anything.
fn advised(parts: &[store::Optional], advice: &[store::Advice]) -> Reply<()> {
    let is = |says: &store::Advice, one: &store::Optional| {
        (says.part, &says.name) == (one.part, &one.name)
    };
    let no = |name: &str, why: &str| {
        let name = one_name(name);
        let message =
            format!("`advice` {why} {name}. Nothing was saved. Correct it and try again.");
        Err(refuse(Problem::Invalid, &message))
    };
    for says in advice {
        if !parts.iter().any(|one| is(says, one)) {
            return no(&says.name, "names what the workflow does not leave open:");
        }
    }
    for one in parts {
        match advice.iter().filter(|says| is(says, one)).count() {
            1 => {}
            0 => return no(&one.name, "says nothing about"),
            _ => return no(&one.name, "says more than once whether it wants"),
        }
    }
    Ok(())
}

fn choices(options: Vec<crate::desk::Choice>) -> Vec<(String, String)> {
    let options = options.into_iter();
    options.map(|one| (one.label, one.consequence)).collect()
}

/// Why a Lead's answer was refused, with what to do instead.
fn lead_refused(why: Refused) -> Refusal {
    let (problem, why) = match why {
        Refused::OwnerDecides => (
            Problem::Forbidden,
            "Only the owner can settle this question. Use pass_up.",
        ),
        Refused::NotWithLead | Refused::Closed | Refused::Answered => (
            Problem::Outdated,
            "This question is not yours any more. Go on with the next one.",
        ),
        Refused::Reworded | Refused::DesignChanged => (
            Problem::Outdated,
            "This question changed. Call take_messages and read it again.",
        ),
        Refused::NotOffered => (
            Problem::Invalid,
            "The question has no such option. Use one of its response IDs, or leave out \
             `responseId`.",
        ),
        Refused::NoteNeeded => (Problem::Invalid, "Say in `note` what your answer is."),
        Refused::BasisNeeded => (
            Problem::Invalid,
            "Name in `basis` what already says this. If nothing does, use pass_up.",
        ),
    };
    refuse(problem, why)
}

impl WorkerDesk for Orchard {
    async fn admitted(&self, token_hash: &str) -> Reply<Option<Worker>> {
        let found = self.store.admitted(token_hash).await?;
        Ok(found.map(|(worker, holds)| Worker {
            space: worker.space,
            phase: worker.phase,
            generation: worker.generation,
            role: role(holds),
        }))
    }

    async fn receipt(&self, token_hash: &str, call: &str) -> Reply<Option<Receipt>> {
        let found = self.store.once_admitted(token_hash).await?;
        let Some((worker, role)) = found.map(|(worker, holds)| (worker, role(holds))) else {
            return Ok(None);
        };
        if role == Role::ReviewRequest {
            return self.assessment_receipt(&worker).await;
        }
        if role == Role::Logs {
            return self.said_before(&worker).await;
        }
        let Some(made) = self.made(&worker, call).await? else {
            return Ok(None);
        };
        Ok(Some(Receipt {
            role,
            answer: answer(&made)?,
            tool: made.tool,
        }))
    }

    async fn list_tools(&self, worker: &Worker) -> Reply<()> {
        self.live.asked_for_tools(&holder(worker));
        Ok(())
    }

    async fn reach(&self, worker: &Worker) -> Reply<()> {
        let worker = holder(worker);
        // Also if the database does not take it, because then the call is refused and not missing.
        self.live.called(&worker);
        self.store.reach(&worker).await?;
        Ok(())
    }

    async fn before_result(&self, worker: &Worker) -> Reply<()> {
        self.check_commands(&holder(worker)).await
    }

    async fn fresh_token(&self, worker: &Worker) -> Reply<Token> {
        let worker = holder(worker);
        let account = self.standing(&worker).await?.account;
        let token = self.token_for(&account).await;
        if let Err(refusal) = &token {
            // The tool only says that it was refused.
            self.say_once(&worker, &refusal.message).await;
        }
        // The command can take a minute, and the run can be over by now.
        if !self.store.is_active(&worker).await? {
            return Err(over());
        }
        token
    }

    async fn part_of(
        &self,
        worker: &Worker,
        tool: Tool,
        text: Option<&str>,
        part: usize,
    ) -> Reply<AnswerPart> {
        let again = format!("Call {} again without `part`.", tool.name());
        let holder = holder(worker);
        let why = match self.live.answer(&holder, tool, text, part) {
            Answer::Part { text, of } => {
                if tool == Tool::GetBrief && self.live.left(&holder, tool).is_empty() {
                    self.store.read_its_brief(&holder).await?;
                    fault::point("brief given");
                }
                return Ok(AnswerPart { text, part, of });
            }
            Answer::NoSuch { of } => format!("There is no part {part}. The last one is {of}."),
            Answer::Changed => format!(
                "This changed since you read part 1, so the parts do not belong together any \
                 more. Forget the ones you have. {again}"
            ),
            Answer::NotHere => format!("Orchard keeps no parts of this for you. {again}"),
        };
        Err(Refusal::new(Problem::Invalid, why))
    }

    async fn brief(&self, worker: &Worker, part: usize) -> Reply<Brief> {
        let worker = holder(worker);
        let only_news = self.live.gets_only_news(&worker, part);
        self.write_brief(&worker, only_news).await
    }

    async fn take_messages(&self, worker: &Worker) -> Reply<Digest> {
        let holder = holder(worker);
        let account = self.account_of(&holder).await?;
        let policy = self.tools.policy(&account);
        let Some(batch) = self.store.lease(&holder, policy).await? else {
            return Err(over());
        };
        if worker.role == Role::Lead {
            let news = self.store.news_for_lead(&holder, LEAD_NEWS).await?;
            let (news, news_left_out) = news.ok_or_else(over)?;
            let talk = self.store.talk_for_lead(&holder, LEAD_TALK).await?;
            let talk = talk.ok_or_else(over)?;
            return Ok(Digest {
                messages: vec![],
                questions: self.questions(&holder).await?,
                artifacts: vec![],
                results: self.results_to_read(&holder, &batch).await?,
                news: news.into_iter().map(show::news).collect(),
                news_left_out,
                conversation: talk.lines.into_iter().map(show::talk_line).collect(),
                conversation_left_out: talk.left_out,
                conversation_more: talk.more,
                threads: talk.threads.into_iter().map(threads::to_read).collect(),
                drafts: talk.drafts.into_iter().map(drafts::to_read).collect(),
            });
        }
        if worker.role == Role::Thread {
            return self.whole_talk(&holder).await?.ok_or_else(over);
        }
        let standing = self.standing(&holder).await?;
        let task = self.task_view(standing.is_for.task().unwrap_or_default());
        let task = task.await?;
        let phase = task.phases.iter().find(|phase| phase.id == holder.phase);
        let phase = phase.ok_or_else(|| super::nothing_here("phase"))?;
        let mut messages = Vec::new();
        for waiting in (phase.waiting.iter()).filter(|m| batch.ids.contains(&m.id)) {
            let mut message = show::message(waiting, phase.designs);
            if !waiting.output.is_empty() {
                message.text += &format!("\n\nThe end of its output:\n{}", waiting.output);
            }
            if batch.outdated.contains(&waiting.id) {
                message.text += "\n\nThis was said about an earlier approval, so it decides \
                                 nothing now. If it still matters, ask again.";
            }
            let line = batch.messages.iter().find(|line| line.id == waiting.id);
            let chosen = match line.and_then(|line| Some((line, line.chosen.as_ref()?))) {
                Some((line, chosen)) => self.offered(&line.about, chosen).await?,
                None => None,
            };
            messages.push(Handed { message, chosen });
        }
        Ok(Digest {
            messages,
            questions: vec![],
            artifacts: self.changes_for(&batch.news).await?,
            results: vec![],
            news: vec![],
            news_left_out: 0,
            conversation: vec![],
            conversation_left_out: 0,
            conversation_more: 0,
            threads: vec![],
            drafts: vec![],
        })
    }

    async fn read_plan(&self, worker: &Worker) -> Reply<ProjectPlan> {
        let standing = self.standing(&holder(worker)).await?;
        let project = project_of(&standing)?;
        let tasks = self.store.task_lines(SPACE, Some(project)).await?;
        let flags = tasks
            .iter()
            .filter_map(|task| Some((&*task.id, task.flag.clone()?)));
        let mut flags: BTreeMap<_, _> = flags.collect();
        let (mut finished, mut open): (Vec<_>, Vec<_>) = (tasks.iter().map(show::summary))
            .partition(|task| matches!(task.stage, TaskStage::Done | TaskStage::Dropped));
        let tasks_left_out = open.len().saturating_sub(PLAN_OPEN) as i64;
        let finished_left_out = finished.len().saturating_sub(PLAN_FINISHED) as i64;
        open.truncate(PLAN_OPEN);
        finished.truncate(PLAN_FINISHED);
        let initiatives = self.store.initiatives(SPACE).await?;
        let flows = self.workflows().await?;
        let accounts = self.store.accounts(SPACE).await?;
        let lists = self.store.proposals(SPACE, project, PLAN_DECIDED).await?;
        Ok(ProjectPlan {
            lists: (lists.into_iter())
                .map(|view| SentList {
                    proposal: view.number,
                    message: view.message.as_ref().map(|(number, _)| *number),
                    state: lists::state(&view),
                    left_out: view.left_out().into_iter().map(str::to_owned).collect(),
                    why: view.list.why,
                    titles: (view.list.tasks.into_iter())
                        .map(|line| line.title)
                        .collect(),
                })
                .collect(),
            tasks: (open.into_iter())
                .map(|task| {
                    let flag = flags.remove(&*task.id);
                    planned(task, flag)
                })
                .collect(),
            tasks_left_out,
            finished: (finished.into_iter())
                .map(|task| FinishedTask {
                    id: task.id,
                    title: task.title,
                    stage: task.stage,
                })
                .collect(),
            finished_left_out,
            initiatives: (initiatives.into_iter())
                .filter(|one| one.project == project && one.confirmed.is_none())
                .map(|one| PlannedInitiative {
                    id: one.id,
                    name: one.name,
                    goal: one.goal,
                    reached_when: one.reached_when,
                    wanted_by: one.wanted_by,
                })
                .collect(),
            workflows: flows.all(project).into_iter().map(offered).collect(),
            // Nothing starts any more on an account whose agents a plugin started.
            accounts: (accounts.into_iter())
                .filter(|one| one.plugin.is_none())
                .map(|one| OfferedAccount {
                    id: one.id,
                    name: one.name,
                })
                .collect(),
        })
    }

    async fn propose_tasks(
        &self,
        worker: &Worker,
        call: &str,
        list: ProposeTasks,
    ) -> Reply<ListProposed> {
        let lead = holder(worker);
        let standing = self.standing(&lead).await?;
        let project = project_of(&standing)?;
        // The list keeps the call itself, so there is nothing to begin.
        if let Some(proposal) = self.store.proposed_before(&lead, call).await? {
            return Ok(ListProposed { proposal });
        }
        let flows = self.workflows().await?;
        let workflows = lists::workflows(&list, project, &flows);
        let message = list.message;
        let list = lists::list(list, &workflows)?;
        let proposed = (self.store.propose(&lead, call, message, &list, &workflows)).await?;
        let proposal = match proposed {
            store::Proposed::Open(number) => number,
            store::Proposed::WorkflowChanged => {
                return Err(lists::nothing_kept(
                    "The workflow changed. Read the plan again and send a new list.",
                ));
            }
            store::Proposed::Empty => return Err(lists::nothing_kept("This list has no task.")),
            store::Proposed::ForWhat => {
                let why = "Say in `message` which message of the owner this list is for, by its n in \
                           take_messages, so that it takes the place of no other list.";
                return Err(lists::nothing_kept(why));
            }
            store::Proposed::NoSuchMessage(n) => {
                let why = format!("No message of the owner that you got has the number {n}.");
                return Err(lists::nothing_kept(&why));
            }
            store::Proposed::Misfit(why) => {
                let standing = self.standing(&lead).await?;
                let tasks = self.store.task_lines(SPACE, None).await?;
                let tasks = lists::known_to_lead(project_of(&standing)?, tasks);
                return Err(lists::not_proposed(&why, &list, &workflows, &tasks));
            }
            store::Proposed::Fenced | store::Proposed::WrongRole => return Err(over()),
        };
        self.changed();
        Ok(ListProposed { proposal })
    }

    async fn save_progress(&self, worker: &Worker, call: &str, save: SaveProgress) -> Reply<Saved> {
        let worker = holder(worker);
        if let Some(made) = self.made(&worker, call).await? {
            return saved(&made);
        }
        let written = self.write(&worker, &save.note, &save.handled).await?;
        let left_out = written.left_out.clone();
        let begun = self.begin_call(&worker, call, Tool::SaveProgress, left_out);
        if let Some(made) = begun.await? {
            return saved(&made);
        }
        if written.is_old() {
            let number = written.standing.after;
            self.store.repeat_save(&worker, call, number).await?;
        } else {
            let progress = self.store.save(&worker, written.saving(&save.note)).await?;
            if !matches!(progress, Progress::Saved(_)) {
                return Err(not_saved(&progress));
            }
            self.after_save(&worker, &written).await;
        }
        saved(&self.just_made(&worker, call).await?)
    }

    async fn submit_feedback(
        &self,
        worker: &Worker,
        call: &str,
        feedback: SubmitFeedback,
    ) -> Reply<FeedbackKept> {
        let worker = holder(worker);
        let begun = self.begin_call(&worker, call, Tool::SubmitFeedback, vec![]);
        if let Some(made) = begun.await? {
            return kept(&made);
        }
        let content = serde_json::to_string(&feedback).expect("feedback is JSON");
        match self.store.keep_feedback(&worker, call, &content).await? {
            Reported::Kept(_) => {}
            Reported::Fenced => return Err(over()),
            Reported::WrongRole => return Err(not_saved(&Progress::WrongRole)),
            Reported::TooMany => {
                let why =
                    "This run has sent as much feedback as one run may. Go on with your work.";
                return Err(refuse(Problem::Blocked, why));
            }
        }
        kept(&self.just_made(&worker, call).await?)
    }

    async fn request_help(&self, worker: &Worker, call: &str, help: RequestHelp) -> Reply<Asked> {
        let worker = holder(worker);
        if let Some(made) = self.made(&worker, call).await? {
            return asked(&made);
        }
        let note = match help.kind {
            _ if !help.more_questions.is_empty() => "Saved with several questions.",
            HelpKind::Failure => "Saved with a report of a failure.",
            _ => "Saved with a question.",
        };
        let standing = self.standing(&worker).await?;
        let mut help = help;
        let more = std::mem::take(&mut help.more_questions);
        let mut asking = Vec::new();
        for one in std::iter::once(help).chain(more) {
            asking.push(self.asking(&standing, one).await?);
        }
        let written = self.write(&worker, note, &[]).await?;
        let left_out = written.left_out.clone();
        let begun = self.begin_call(&worker, call, Tool::RequestHelp, left_out);
        if let Some(made) = begun.await? {
            return asked(&made);
        }
        let policy = self.lead_policy(project_of(&standing)?).await?;
        let ask = (self.store).ask(&worker, written.saving(note), &asking, policy);
        if let AskedNow::NotSaved(progress) = ask.await? {
            return Err(not_saved(&progress));
        }
        fault::point("asked");
        self.after_save(&worker, &written).await;
        // Before anything else can fail, because the run is over in any case.
        self.over(&worker, project_of(&standing)?);
        let made = self.just_made(&worker, call).await?;
        asked(&made)
    }

    async fn write_design(&self, worker: &Worker, design: WriteDesign) -> Reply<DesignKept> {
        let worker = holder(worker);
        self.may_end(&worker)?;
        let standing = self.standing(&worker).await?;
        let view = self.task_view(standing.is_for.task().unwrap_or_default());
        let snapshot = brief::snapshot(&view.await?)?;
        let advice = lists::advice(design.advice);
        advised(&optional::parts(&snapshot.workflow), &advice)?;
        let answered: Vec<_> = design.answered.into_iter().map(show::answered).collect();
        let kept = (self.store)
            .write_design(&worker, design.after, &design.text, &advice, &answered)
            .await?;
        let revision = match kept {
            Designed::Saved(revision) | Designed::Already(revision) => revision,
            Designed::Fenced => return Err(over()),
            Designed::NotForThis => return Err(not_saved(&Progress::WrongRole)),
            Designed::NoSuchFinding(at) => {
                let from =
                    "Nothing was saved. Copy both from `review` in `designSoFar` of get_brief";
                return Err(no_such_finding(&answered, at, from));
            }
            Designed::Unread => {
                return Err(refuse(
                    Problem::Outdated,
                    "A message came for you that you have not read. Nothing was saved, and your run \
                     goes on. Call take_messages, take it into the design, and then try again.",
                ));
            }
            Designed::Outdated(newest) => {
                return Err(refuse(
                    Problem::Outdated,
                    &format!(
                        "The newest revision is {newest} now, and yours is written on top of {}. \
                         Nothing was saved. Call get_brief again, take over what is new there, and \
                         then try again.",
                        design.after
                    ),
                ));
            }
        };
        fault::point("design saved");
        self.changed();
        Ok(DesignKept {
            revision,
            newest: revision,
        })
    }

    async fn attach_evidence(
        &self,
        worker: &Worker,
        call: &str,
        evidence: AttachEvidence,
    ) -> Reply<Attached> {
        let worker = holder(worker);
        let begun = self.begin_call(&worker, call, Tool::AttachEvidence, vec![]);
        if let Some(made) = begun.await? {
            return attached(&made);
        }
        self.keep_evidence(&worker, evidence).await?;
        self.changed();
        // The same evidence again adds nothing, so nothing was written down for this call.
        if self.made(&worker, call).await?.is_none() {
            let standing = self.standing(&worker).await?;
            self.store
                .repeat_save(&worker, call, standing.after)
                .await?;
        }
        attached(&self.just_made(&worker, call).await?)
    }

    async fn finish_phase(
        &self,
        worker: &Worker,
        call: &str,
        finish: FinishPhase,
    ) -> Reply<Proposed> {
        let worker = holder(worker);
        if let Some(made) = self.made(&worker, call).await? {
            return proposed(&made);
        }
        self.may_end(&worker)?;
        let note = "Proposed as the result.";
        let written = self.write(&worker, note, &finish.handled).await?;
        // The store asks again. Here nobody first repairs a place in a list that they may not have.
        let has_list = written.standing.review || written.standing.before.is_some();
        if !finish.findings.is_empty() && !has_list {
            return Err(not_proposed(NO_LIST));
        }
        let has_scope = written.standing.review
            && !written.standing.designs
            && written.standing.before.is_none();
        if (finish.scope.is_some() || !finish.outside.is_empty()) && !has_scope {
            return Err(does_not_fit(Misfit::NoScope));
        }
        self.is_solved(
            &worker.phase,
            project_of(&written.standing)?,
            &written.commit,
        )
        .await?;
        let findings: Vec<_> = finish.findings.into_iter().map(found).collect();
        self.has_places(project_of(&written.standing)?, &written.commit, &findings)
            .await?;
        let answered: Vec<_> = finish.answered.into_iter().map(show::answered).collect();
        let how_to_try = finish.how_to_try.map(show::stored_how_to_try);
        if let Some(how) = &how_to_try {
            check_how_to_try(how)?;
        }
        let left_out = written.left_out.clone();
        let begun = self.begin_call(&worker, call, Tool::FinishPhase, left_out);
        if let Some(made) = begun.await? {
            return proposed(&made);
        }
        let saving = written.saving(note);
        let word = finish.review.map(|word| match word {
            ReviewWord::Clear => Word::Clear,
            ReviewWord::Findings => Word::Findings,
        });
        let scope = finish.scope.map_or(Scope::Unknown, |scope| match scope {
            ReviewScope::Inside => Scope::Inside,
            ReviewScope::Outside => Scope::Outside,
            ReviewScope::Unknown => Scope::Unknown,
        });
        let outside = outside(scope, finish.outside).map_err(does_not_fit)?;
        let (summary, gaps) = (&finish.summary, &finish.gaps);
        let finished = (self.store)
            .finish_review(
                &worker,
                saving,
                summary,
                gaps,
                word,
                outside.as_deref(),
                &findings,
                how_to_try.as_ref(),
                &answered,
            )
            .await?;
        match finished {
            Finished::NotSaved(progress) => return Err(not_saved(&progress)),
            Finished::Misfit(misfit) => return Err(does_not_fit(misfit)),
            Finished::NoList => return Err(not_proposed(NO_LIST)),
            Finished::NoDesign => return Err(not_proposed(NO_DESIGN)),
            Finished::NoSuchFinding(at) => {
                let from = "Nothing was proposed, and your run goes on. Copy both from `findings` of \
                            get_brief, and leave `answered` out if it has none";
                return Err(no_such_finding(&answered, at, from));
            }
            Finished::Proposed(_) | Finished::Already(_) => {}
        }
        fault::point("finished");
        self.after_save(&worker, &written).await;
        // Before anything else can fail, because the run is over in any case.
        self.over(&worker, project_of(&written.standing)?);
        // The approved design can let this be opened as a draft.
        self.create_soon();
        let made = self.just_made(&worker, call).await?;
        proposed(&made)
    }

    async fn answer_question(
        &self,
        worker: &Worker,
        call: &str,
        answer: AnswerQuestion,
    ) -> Reply<Settled> {
        let worker = holder(worker);
        self.has_read(&worker, Tool::TakeMessages)?;
        let begun = self.begin_call(&worker, call, Tool::AnswerQuestion, vec![]);
        if let Some(made) = begun.await? {
            return settled(&made);
        }
        let id = &answer.request_id;
        let request = self.store.request(SPACE, id).await?;
        let request = request.ok_or_else(|| super::nothing_here("question"))?;
        let choice = Choice {
            request: id,
            version: answer.version,
            publication: request.publication,
            wording: request.worded.number,
            response: answer.response_id.as_deref(),
            note: &answer.note,
        };
        let policy = self.tools.policy(&self.account_of(&worker).await?);
        match (self.store.interpret(&worker, choice, &answer.basis, policy)).await? {
            Answered::Recorded(_) => {}
            Answered::Already(_) => {
                return Ok(Settled {
                    request_id: answer.request_id,
                    state: HelpState::Answered,
                    with: With::Lead,
                });
            }
            Answered::Refused(why) => return Err(lead_refused(why)),
            Answered::PhaseDone => {
                return Err(refuse(
                    Problem::Outdated,
                    "The phase is accepted, so nobody would read this. Go on with the next one.",
                ));
            }
            Answered::Missing => return Err(super::nothing_here("question")),
            Answered::Fenced => return Err(over()),
        }
        fault::point("lead answered");
        self.changed();
        settled(&self.just_made(&worker, call).await?)
    }

    async fn pass_up(&self, worker: &Worker, call: &str, pass: PassUp) -> Reply<Settled> {
        let worker = holder(worker);
        self.has_read(&worker, Tool::TakeMessages)?;
        let begun = self.begin_call(&worker, call, Tool::PassUp, vec![]);
        if let Some(made) = begun.await? {
            return settled(&made);
        }
        let id = &pass.request_id;
        let request = self.store.request(SPACE, id).await?;
        let request = request.ok_or_else(|| super::nothing_here("question"))?;
        let before = request.worded.wording;
        let reworded = pass.reworded.map(|new| Wording {
            goal: new.goal,
            situation: new.situation,
            ask: new.ask,
            safe_default: new.safe_default,
            recommendation: new.recommendation,
            options: choices(new.options),
            // What the worker did and can do is not the Lead's to change.
            can_continue: before.can_continue,
            attempts: before.attempts,
        });
        let note = pass.note.unwrap_or_default();
        let moved = (self.store).pass_up(&worker, id, pass.version, &note, reworded.as_ref());
        match moved.await? {
            Moved::Done(_) => {}
            Moved::Outdated => return Err(lead_refused(Refused::NotWithLead)),
            Moved::Missing => return Err(super::nothing_here("question")),
            Moved::Fenced => return Err(over()),
        }
        self.changed();
        match self.made(&worker, call).await? {
            Some(made) => settled(&made),
            // An earlier call passed it up in the same words.
            None => Ok(Settled {
                request_id: pass.request_id,
                state: HelpState::Open,
                with: With::Owner,
            }),
        }
    }

    async fn read_artifact(&self, worker: &Worker, read: ReadArtifact) -> Reply<ArtifactToRead> {
        self.read_outside(worker, read).await
    }

    async fn link_outside(&self, worker: &Worker, link: LinkOutside) -> Reply<ArtifactToRead> {
        self.link_for(worker, link).await
    }

    async fn wait_for(&self, worker: &Worker, call: &str, wait: WaitFor) -> Reply<Waits> {
        self.wait_outside(worker, call, wait).await
    }

    async fn propose_action(
        &self,
        worker: &Worker,
        call: &str,
        wanted: ProposeAction,
    ) -> Reply<ActionProposed> {
        self.propose_outside(worker, call, wanted).await
    }

    async fn create_artifact(
        &self,
        worker: &Worker,
        call: &str,
        wanted: CreateArtifact,
    ) -> Reply<CreateAnswer> {
        self.wish_for(worker, call, wanted).await
    }

    async fn read_result(&self, worker: &Worker, read: ReadResult) -> Reply<ResultPart> {
        let worker = holder(worker);
        let Some((pieces, of)) = self.live.read(&worker, &read.result_id, read.part) else {
            return Err(refuse(Problem::NotFound, NO_SUCH_RESULT));
        };
        let pieces = pieces.ok_or_else(|| {
            let why = format!(
                "This result has no part {}. The last one is {of}.",
                read.part
            );
            Refusal::new(Problem::Invalid, why)
        })?;
        Ok(ResultPart {
            result_id: read.result_id,
            part: read.part,
            of,
            pieces,
        })
    }

    async fn answer_result(
        &self,
        worker: &Worker,
        _: &str,
        answer: AnswerResult,
    ) -> Reply<ResultAnswered> {
        // The store keeps who answered what, and the same answer again gives the same.
        let worker = holder(worker);
        let policy = self.tools.policy(&self.account_of(&worker).await?);
        let (id, reason) = (&answer.result_id, &answer.reason);
        let repair = answer.repair.as_deref().unwrap_or_default();
        let accepts = answer.answer == LeadWord::Accept;
        if accepts && !repair.trim().is_empty() {
            let why = "You accept this result and also name something to repair, so nothing was \
                       accepted. Say leave_to_owner if the worker should change something. If \
                       not, accept it without `repair`.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        if accepts && let Some(why) = self.has_not_read(&worker, id).await? {
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let said = match accepts {
            true => (self.store.accept_as_lead(&worker, id, reason, policy)).await?,
            false => {
                (self
                    .store
                    .hand_up_result(&worker, id, reason, repair, policy))
                .await?
            }
        };
        let mut accepted = accepts;
        let because = match said {
            LeadAnswer::AcceptedAlready => {
                accepted = true;
                let stands = "You accepted this already, and that stands. If you doubt it now, \
                              tell the owner: with reply_to_owner if a message of theirs waits, \
                              and with submit_feedback if not.";
                Some(stands.into())
            }
            LeadAnswer::Done if accepts => {
                fault::point("lead accepted");
                self.forget_soon.notify_one();
                self.give_result(id).await;
                None
            }
            LeadAnswer::Done => None,
            LeadAnswer::OwnerHasIt(why) => {
                accepted = false;
                let itself = "The owner did something about it themselves.";
                Some(if why.is_empty() { itself.into() } else { why })
            }
            LeadAnswer::Missing => {
                return Err(refuse(Problem::NotFound, NO_SUCH_RESULT));
            }
            LeadAnswer::NoReason => {
                let why = "Say in `reason` what your answer rests on. Nothing was accepted.";
                return Err(refuse(Problem::Invalid, why));
            }
            LeadAnswer::Fenced => return Err(over()),
        };
        self.changed();
        if accepted {
            self.create_soon();
        }
        Ok(ResultAnswered {
            result_id: answer.result_id,
            accepted,
            with: if accepted { With::Lead } else { With::Owner },
            because,
        })
    }

    async fn reply_to_owner(
        &self,
        worker: &Worker,
        call: &str,
        reply: ReplyToOwner,
    ) -> Reply<Replied> {
        // The message keeps the call itself, so there is nothing to begin.
        let worker = holder(worker);
        if let Err(missing) = self.has_read(&worker, Tool::TakeMessages) {
            // A retry of an earlier answer need not read a later delivery.
            return self
                .store
                .prior_reply(&worker, call)
                .await?
                .map(|message| Replied { message })
                .ok_or(missing);
        }
        let said = self
            .store
            .reply_to_owner(&worker, call, reply.answers, &reply.text);
        let message = match said.await? {
            LeadSaid::Kept(message) => message,
            LeadSaid::Fenced => return Err(over()),
            LeadSaid::NotAsked => {
                return Err(refuse(
                    Problem::Blocked,
                    "`answers` names no message of the owner that waits. Nothing was sent. Call \
                     take_messages and use the `n` of the last one you answer. If a question of a \
                     worker needs the owner, use pass_up.",
                ));
            }
            LeadSaid::TooMany => {
                return Err(refuse(
                    Problem::Blocked,
                    "This run wrote to the owner as often as one run may. Finish now.",
                ));
            }
        };
        self.changed();
        Ok(Replied { message })
    }

    async fn assess_review(
        &self,
        worker: &Worker,
        assessment: AssessReview,
    ) -> Reply<ReviewAssessed> {
        self.assess_requests(&holder(worker), assessment).await
    }

    async fn answer_logs(&self, worker: &Worker, answer: AnswerLogs) -> Reply<LogsAnswered> {
        self.says_of_logs(&holder(worker), answer).await
    }

    async fn finish(&self, worker: &Worker, call: &str, finish: Finish) -> Reply<Saved> {
        let worker = holder(worker);
        if let Some(made) = self.made(&worker, call).await? {
            return saved(&made);
        }
        self.may_end(&worker)?;
        let written = self.write(&worker, &finish.note, &finish.handled).await?;
        let left_out = written.left_out.clone();
        let begun = self.begin_call(&worker, call, Tool::Finish, left_out);
        if let Some(made) = begun.await? {
            return saved(&made);
        }
        let saving = written.saving(&finish.note);
        let progress = self.store.finish_lead(&worker, saving).await?;
        if !matches!(progress, Progress::Saved(_)) {
            return Err(not_saved(&progress));
        }
        self.after_save(&worker, &written).await;
        let made = self.just_made(&worker, call).await?;
        self.live.end(&worker, Why::SaidAll);
        self.changed();
        saved(&made)
    }
}
