//! A list of new tasks that the Lead proposes and the owner accepts with one tap, without those that
//! they leave out, or not at all. The contract is in `contracts/proposal`.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    AccountKind, RoutePolicy,
    line::named as changes,
    point::{Point, Reading},
    priority::Priority,
    rollout::named as schedules,
    wait::{Other, Step, Wait, check},
};
use serde::{Deserialize, Serialize};
use sqlx::{Error, Result, SqliteConnection};

use crate::{
    Store, Worker,
    beforehand::{ByItself, Had, StartsShown, add, with_request_checks, with_tries},
    board::{Board, Look, New, settle},
    briefs,
    checks::ProjectCheck,
    commands::{Refusal, Tap, Tapped, Touches},
    draft_rights::{self, DraftRight},
    drafts::{self, GivenDraft, design_of, given_for},
    home::rank,
    initiatives::Found,
    leads::may_act,
    optional::{self, Advice, Choice, Optional, Part, is_each, is_on},
    pauses::{PauseShown, is_same},
    projects::{Agent, agent_of, kind_name, kind_named, starts_from},
    tasks::{NewPhase, NewTask, insert, publish},
    threads::{became, begins, was_given},
    values::{from_json, json, point_name, point_named, step_name, step_named},
    waits::{By, NewWait, Plan, Planned, set},
    workers::Asks,
};

/// What the Lead sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    pub why: String,
    pub tasks: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ask_me: Vec<String>,
    /// Its name inside the list.
    pub key: String,
    pub title: String,
    pub outcome: String,
    /// As the project's settings name it.
    pub workflow: String,
    pub initiative: Option<String>,
    pub flag: Option<String>,
    /// The thread that it comes from. A list from before there were threads names none.
    #[serde(default)]
    pub thread: Option<String>,
    /// By its name. A list from before there were priorities says none.
    #[serde(default)]
    pub priority: Option<String>,
    pub waits: Vec<LineWait>,
    /// As the owner reads it. In what the Lead sends it is empty if `draft` stands for it.
    pub design: String,
    /// The text is a brief, and an agent designs from it. A list from before there was that says nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_brief: bool,
    /// The text is exactly that of this draft. The Lead names only its number, so it cannot word it
    /// anew without the owner seeing that.
    #[serde(default)]
    pub draft: Option<i64>,
    /// The tap approves the design too, or accepts the brief. Otherwise it stays a draft.
    pub accept: bool,
    pub starts: Option<Suggested>,
    /// What its design recommends for each optional part of the workflow. A list from before there were
    /// any says nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub optional: Vec<Advice>,
}

/// Which phases start by themselves, and where the Lead suggests that.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggested {
    /// Step name to the account and model the Lead suggests.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agents: BTreeMap<String, (String, String)>,
    pub account: String,
    /// By name.
    pub phases: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "KeptWait", into = "KeptWait")]
pub struct LineWait {
    pub step: Step,
    pub on: On,
    pub until: Point,
    pub why: String,
}

/// The other task of a wait.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum On {
    /// One that exists, by its ID.
    Task(String),
    /// Another line of the list, by its key.
    New(String),
}

#[derive(Serialize, Deserialize)]
struct KeptWait {
    step: String,
    on: On,
    until: String,
    why: String,
}

impl From<LineWait> for KeptWait {
    fn from(wait: LineWait) -> Self {
        Self {
            step: step_name(wait.step),
            on: wait.on,
            until: point_name(wait.until).into(),
            why: wait.why,
        }
    }
}

impl TryFrom<KeptWait> for LineWait {
    type Error = Error;

    fn try_from(wait: KeptWait) -> Result<Self> {
        Ok(Self {
            step: step_named(&wait.step)?,
            on: wait.on,
            until: point_named(&wait.until)?,
            why: wait.why,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackOrigin {
    Orchard,
    Folder,
    Bundle,
}

/// A workflow as it was when the list was made. Its tasks get exactly this one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    /// Absent on lists saved before the source was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<PackOrigin>,
    /// What a person reads.
    pub name: String,
    /// The whole of it as JSON.
    pub snapshot: String,
    pub phases: Vec<WorkflowPhase>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub optional: Vec<Optional>,
}

/// See [`NewPhase`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowPhase {
    pub name: String,
    /// A list from before there were phases of several steps says nothing of these three.
    #[serde(default)]
    pub part_of: Option<String>,
    #[serde(default)]
    pub shares_agent: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
    #[serde(default)]
    pub designs: bool,
    pub purpose: String,
    pub proof: String,
    pub read_only: bool,
    /// A list from before a review had to end with a word says nothing of it.
    #[serde(default)]
    pub review: bool,
    pub skills: Vec<String>,
}

/// Why a list cannot be, or can no longer be, with the line that it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misfit {
    /// Its key.
    pub line: String,
    pub why: Unfit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// Another line has the same key.
    SameKey,
    NoSuchWorkflow,
    /// An agent designs in its workflow, and the line brought a design of its own.
    NeedsBrief,
    /// Nobody designs in its workflow, and the line brought only a brief.
    NeedsDesign,
    /// It should start by itself, and comes only after the approval of a design that is not there yet.
    StartsLater(String),
    /// The workflow has no phase with this name.
    NoSuchPhase(String),
    /// Nothing with this name is optional in the workflow.
    NoSuchOptional(Part, String),
    /// Its design says more than once whether it wants this one.
    AdvisedTwice(Part, String),
    /// Its design does not say whether it wants this one.
    NotAdvised(Part, String),
    /// It should start by itself, and its design does not want it.
    StartsOff(String),
    NoSuchAccount,
    /// There is none with this ID in the project.
    NoSuchInitiative,
    InitiativeComplete(String),
    /// No Lead of this project got a draft with this number.
    NoSuchDraft(i64),
    /// The tool that wrote this draft wrote no design.
    DraftWithoutDesign(i64),
    /// The run that made the list got no message of this thread.
    NotGiven(String),
    /// It waits for this task, which the owner dropped.
    Dropped(String),
    EmptyTitle,
    EmptyFlag,
    /// Its design cannot be approved with the list, because designing still waits for this task.
    DesignWaits(On),
    /// Its brief would need a second tap of the owner, and nothing is in the way of the first one.
    BeginsWithList,
    Wait(orchard_core::wait::Refused<On>),
    /// The tap does not approve its design, or the list names no phase for its start.
    CannotStart,
    /// It waits for this line, which the owner leaves out.
    LeftOut(On),
    /// The account that the owner chose does not allow it now.
    Start(Refusal),
}

/// What came of a Lead's list.
#[derive(Debug, PartialEq, Eq)]
pub enum Proposed {
    WorkflowChanged,
    /// Its number. It took the place of an earlier one for the same message that was open.
    Open(i64),
    /// It has no tasks, so it takes the place of nothing.
    Empty,
    Misfit(Misfit),
    /// The run read what the owner wrote, and the list does not say which message it is for.
    ForWhat,
    /// The number names no message of the owner that a Lead of this project has read.
    NoSuchMessage(i64),
    Fenced,
    /// Only a project's Lead proposes.
    WrongRole,
}

/// Why nothing was created. The list stays open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAccepted {
    Misfit(Misfit),
    /// This workflow is another one now, or gone.
    WorkflowChanged(String),
    /// The project's checks are others now.
    ChecksChanged,
    /// The owner leaves out a line with this key, which the list does not have.
    NoSuchLine(String),
    /// The owner leaves out every line. Then they decline the list.
    NothingLeft,
}

/// What the owner's tap says, as it was on screen.
#[derive(Clone, Copy, Debug)]
pub struct Accept<'a> {
    pub limits: &'a [String],
    pub number: i64,
    /// The keys of the lines that become no task. No other line may wait for one of them.
    pub leaves: &'a BTreeSet<&'a str>,
    /// The account of each line that starts by itself, by its key. The others ask the owner first.
    pub starts: &'a BTreeMap<&'a str, &'a str>,
    /// What the workers of these lines ask their tool for, by the key of the line. Without one it
    /// takes its own default.
    pub asks: &'a BTreeMap<&'a str, Asks>,
    /// Each step is named as in the workflow until the task exists.
    pub agents: &'a BTreeMap<&'a str, Vec<crate::StepAgent>>,
    /// Each of these accounts once. So two lines cannot name different people for the same one.
    pub accounts: &'a BTreeMap<&'a str, StartsOn<'a>>,
    /// See [`ProposalView::base`].
    pub base: &'a str,
    /// As [`ByItself::tries`], for each line that starts by itself.
    pub tries: i64,
    /// The line and step names at the tick, in the order shown. Empty without a tick.
    pub checks_accept: &'a [(&'a str, &'a str)],
    /// As [`ByItself::request_checks`], for each of them.
    pub request_checks: bool,
    /// As [`ByItself::starts_from`]. The base branch alone does not say where that is outside.
    pub starts_from: &'a str,
    /// See [`ProposalView::flags`].
    pub flags: &'a BTreeMap<String, Option<String>>,
    /// The project's agent on screen, if the page let a line start with the usual one. Inside it is
    /// `None` if the project had none.
    pub usual: Option<Option<&'a Agent>>,
    /// The number of the pause on screen. Without one the page saw none. It counts only if something
    /// starts.
    pub pause: Option<i64>,
    /// As in [`crate::Approve::drafts`], for each task whose design this approves.
    pub drafts: Option<DraftRight<'a>>,
    /// For each line whose design the tap approves and whose workflow has any: one for each optional
    /// part, by the key of the line.
    pub optional: &'a BTreeMap<&'a str, Vec<Choice>>,
}

/// An account on which lines start by themselves.
#[derive(Clone, Copy, Debug)]
pub struct StartsOn<'a> {
    /// As it was on screen.
    pub kind: AccountKind,
    /// The Host's policy for the account.
    pub policy: RoutePolicy,
    /// See [`ByItself::signed_in`].
    pub signed_in: Option<&'a str>,
}

/// One that the owner can decide about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenList {
    pub project: String,
    /// See [`ProposalView::message`], by its number.
    pub message: Option<i64>,
    pub number: i64,
    pub at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposalView {
    pub limits: BTreeMap<String, crate::TaskLimits>,
    pub lead_may_accept: BTreeMap<String, Vec<String>>,
    pub number: i64,
    pub project: String,
    /// The message of the owner that it is for, by its number and in their words. Only a newer list
    /// for the same one takes its place.
    pub message: Option<(i64, String)>,
    /// The account that the Lead ran on, and that run.
    pub account: String,
    pub run: Worker,
    pub at: String,
    pub list: List,
    /// Each by what the lines call it.
    pub workflows: BTreeMap<String, Workflow>,
    /// The checks that test each line whose design the tap approves.
    pub checks: Vec<ProjectCheck>,
    /// The project's base branch as it is now.
    pub base: String,
    /// The flag, as it is now, of each task that exists and whose flag a line waits for. By ID.
    pub flags: BTreeMap<String, Option<String>>,
    /// The drafts of connected tools that this list can be made of. See [`GivenDraft`].
    pub drafts: Vec<GivenDraft>,
    /// How each thread begins that a line names, by its ID.
    pub threads: BTreeMap<String, String>,
    /// For each wait of a line, in its order, whether it holds nothing back any more. While the list is
    /// open, that is also a design that the same tap approves. By the key of the line.
    pub reached: BTreeMap<String, Vec<bool>>,
    /// `None` while it is open.
    pub decision: Option<Decision>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub accepted: bool,
    /// The role, and what allowed it.
    pub decided_by: String,
    pub permission: String,
    pub who: String,
    pub at: String,
    /// The account of each line that starts by itself.
    pub starts: BTreeMap<String, String>,
    /// Exceptions on the first approval, by line and step name.
    pub agents: BTreeMap<String, BTreeMap<String, Agent>>,
    /// The task that each line became. One of an accepted list that is not here was left out.
    pub tasks: BTreeMap<String, String>,
    /// What the same tap chose for the optional parts of each line.
    pub optional: BTreeMap<String, Vec<Choice>>,
}

impl ProposalView {
    /// The titles of the lines that the owner left out when they accepted the list.
    pub fn left_out(&self) -> Vec<&str> {
        let accepted = self.decision.as_ref().filter(|decision| decision.accepted);
        let Some(Decision { tasks, .. }) = accepted else {
            return vec![];
        };
        let left = self.list.tasks.iter();
        let left = left.filter(|line| !tasks.contains_key(&line.key));
        left.map(|line| &*line.title).collect()
    }

    /// The phases that start by themselves if the owner lets this line start: those that the Lead
    /// named, or else all of them, as when the owner approves the design on the task's page. Never one
    /// that `chosen` leaves off. `None` if accepting the list does not approve its design. Approving
    /// that stays a tap of its own.
    pub fn may_start(&self, line: &Line, chosen: &[Choice]) -> Option<Vec<String>> {
        if !line.accept {
            return None;
        }
        let workflow = self.workflows.get(&line.workflow)?;
        let named = |phase: &&WorkflowPhase| match &line.starts {
            Some(starts) => starts.phases.contains(&phase.name),
            None => true,
        };
        // The yes to a brief starts nothing that comes after the design.
        let phases = workflow.phases.iter().filter(named);
        let phases = phases.filter(|phase| phase.designs == line.is_brief);
        let phases = phases.filter(|phase| is_on(chosen, &phase.name, phase.part_of.as_deref()));
        Some(phases.map(|phase| phase.name.clone()).collect())
    }
}

async fn proposal_receipt(
    tx: &mut SqliteConnection,
    lead: &Worker,
    call: &str,
) -> Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT number FROM proposals WHERE space=? AND phase=? AND generation=? AND call=?",
    )
    .bind(&lead.space)
    .bind(&lead.phase)
    .bind(lead.generation)
    .bind(call)
    .fetch_optional(tx)
    .await
}

impl Store {
    /// A retry in this run reads only its own receipt, even when today's workflows differ.
    pub async fn proposed_before(&self, lead: &Worker, call: &str) -> Result<Option<i64>> {
        proposal_receipt(&mut *self.0.acquire().await?, lead, call).await
    }

    /// The Lead proposes a list for its project. It takes the place of the open one for the same
    /// `message` of the owner, which can be from before this run. A run that read what the owner
    /// wrote has to name one, or a second wish could erase the first. No task exists until the owner
    /// accepts it. `workflows` has at least each one that the list names. The same call again
    /// proposes nothing new.
    pub async fn propose(
        &self,
        lead: &Worker,
        call: &str,
        message: Option<i64>,
        list: &List,
        workflows: &BTreeMap<String, Workflow>,
    ) -> Result<Proposed> {
        let Worker {
            space,
            phase,
            generation,
        } = lead;
        let mut tx = self.write().await?;
        let project: Option<String> = sqlx::query_scalar(
            "SELECT project FROM phases WHERE space=? AND id=? AND task IS NULL
            AND project IS NOT NULL",
        )
        .bind(space)
        .bind(phase)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(project) = project else {
            return Ok(Proposed::WrongRole);
        };
        if !may_act(&mut tx, lead).await? {
            tx.commit().await?;
            return Ok(Proposed::Fenced);
        }
        let before = proposal_receipt(&mut tx, lead, call).await?;
        if let Some(before) = before {
            return Ok(Proposed::Open(before));
        }
        if list.tasks.is_empty() {
            return Ok(Proposed::Empty);
        }
        let (reads, known): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM lead_messages WHERE space=?1 AND phase=?2
                AND generation=?3 AND speaker='owner'),
            EXISTS (SELECT 1 FROM lead_messages WHERE seq=?4 AND space=?1 AND project=?5
                AND speaker='owner' AND generation IS NOT NULL)",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .bind(message)
        .bind(&project)
        .fetch_one(&mut *tx)
        .await?;
        match message {
            Some(message) if !known => return Ok(Proposed::NoSuchMessage(message)),
            None if reads => return Ok(Proposed::ForWhat),
            _ => {}
        }
        let list = &match with_drafts(&mut tx, space, &project, list).await? {
            Ok(list) => list,
            Err(misfit) => return Ok(Proposed::Misfit(misfit)),
        };
        if let Err(misfit) = fits(&mut tx, lead, &project, list, workflows).await? {
            return Ok(Proposed::Misfit(misfit));
        }
        for line in &list.tasks {
            if !crate::workflow_versions::still_current(
                &mut tx,
                space,
                &project,
                &line.workflow,
                &workflows[&line.workflow].snapshot,
            )
            .await?
            {
                return Ok(Proposed::WorkflowChanged);
            }
        }
        // Only here: a list from before this rule can still be accepted as the owner read it.
        let reached = reached_of(&mut tx, space, list, None).await?;
        let needless = list.tasks.iter().find(|line| {
            let is_free = line.draft.is_none() && reached[&line.key].iter().all(|reached| *reached);
            line.is_brief && !line.accept && is_free
        });
        if let Some(line) = needless {
            let line = line.key.clone();
            let why = Unfit::BeginsWithList;
            return Ok(Proposed::Misfit(Misfit { line, why }));
        }
        let named: BTreeSet<_> = list.tasks.iter().map(|line| &line.workflow).collect();
        let named = workflows.iter().filter(|(name, _)| named.contains(name));
        let number = sqlx::query_scalar(
            "INSERT INTO proposals(space,project,phase,generation,call,account,list,workflows,
                checks,message)
            SELECT r.space, j.id, r.phase, r.generation, ?1, r.account, ?2, ?3, j.checks, ?8
            FROM runs r JOIN projects j ON j.space=r.space AND j.id=?4
            WHERE r.space=?5 AND r.phase=?6 AND r.generation=?7 RETURNING number",
        )
        .bind(call)
        .bind(json(list))
        .bind(json(&named.collect::<BTreeMap<_, _>>()))
        .bind(&project)
        .bind(space)
        .bind(phase)
        .bind(generation)
        .bind(message)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Proposed::Open(number))
    }

    /// The owner accepts exactly this list without the lines that they leave out. All of the others are
    /// created, or none. `workflows` are the snapshots of today. Nothing starts here. Gives the task of
    /// each line.
    pub async fn accept_proposal(
        &self,
        tap: Tap<'_>,
        accept: Accept<'_>,
        workflows: &BTreeMap<String, String>,
    ) -> Result<std::result::Result<Tapped<BTreeMap<String, String>>, NotAccepted>> {
        let space = tap.space;
        let Accept {
            limits,
            number,
            leaves,
            starts,
            asks,
            agents,
            accounts,
            base,
            starts_from: from,
            flags,
            usual,
            pause,
            tries,
            checks_accept,
            request_checks,
            drafts,
            optional,
        } = accept;
        let kinds = accounts.iter().map(|(id, on)| (id, kind_name(on.kind)));
        let kinds: BTreeMap<_, _> = kinds.collect();
        let what = json(&("accept list", number, starts, kinds, base, flags));
        let mut what = json(&(what, asks, from));
        if !limits.is_empty() {
            what.push_str(&json(limits));
        }
        if !agents.is_empty() {
            let named: Vec<_> = agents
                .iter()
                .flat_map(|(key, choices)| {
                    choices.iter().map(move |a| {
                        (
                            *key,
                            &a.phase,
                            &a.account,
                            &a.signed_in,
                            &a.asks,
                            a.same_model,
                        )
                    })
                })
                .collect();
            what = json(&(what, named));
        }
        // Without one a tap is stored as it always was, so that it can come again after an update.
        let what = match usual {
            Some(agent) => json(&(what, agent)),
            None => what,
        };
        let what = match pause {
            Some(number) => json(&(what, "pause", number)),
            None => what,
        };
        let what = match leaves.is_empty() {
            true => what,
            false => json(&(what, "leaves", leaves)),
        };
        let what = with_tries(what, tries);
        let what = if !checks_accept.is_empty() {
            json(&(what, "checks accept", checks_accept))
        } else {
            what
        };
        let what = with_request_checks(what, request_checks) + &draft_rights::told(drafts);
        let chosen: BTreeMap<_, _> = (optional.iter())
            .map(|(key, chosen)| (*key, optional::chosen(chosen)))
            .collect();
        let what = match chosen.is_empty() {
            true => what,
            false => json(&(what, chosen)),
        };
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(Ok(earlier.into()));
        }
        let shown = match open(&mut tx, space, number).await? {
            Ok(shown) => shown,
            Err(refusal) => return Ok(Ok(refusal.into())),
        };
        let from_now = starts_from(&mut tx, space, &shown.project).await?;
        if (&*shown.base, from_now.as_deref(), &shown.flags) != (base, Some(from), flags)
            || !are_as_shown(&mut tx, space, accounts).await?
        {
            return Ok(Ok(Refusal::Outdated.into()));
        }
        if let Some(usual) = usual
            && agent_of(&mut tx, space, &shown.project).await?.as_ref() != usual
        {
            return Ok(Ok(Refusal::Outdated.into()));
        }
        let pause = pause.unwrap_or(0);
        if !starts.is_empty() && !is_same(&mut tx, space, &shown.project, pause).await? {
            return Ok(Ok(Refusal::Outdated.into()));
        }
        if shown
            .list
            .tasks
            .iter()
            .filter_map(|l| shown.limits.get(&l.key)?.shown.as_ref())
            .ne(limits.iter())
        {
            return Ok(Ok(Refusal::Outdated.into()));
        }
        let list = &match shown.list.without(leaves) {
            Ok(list) => list,
            Err(why) => return Ok(Err(why)),
        };
        for line in &list.tasks {
            let id = &line.workflow;
            let then = &shown.workflows[id].snapshot;
            if workflows.get(id) != Some(then)
                || !crate::workflow_versions::still_current(
                    &mut tx,
                    tap.space,
                    &shown.project,
                    id,
                    then,
                )
                .await?
            {
                return Ok(Err(NotAccepted::WorkflowChanged(id.clone())));
            }
        }
        let checks: String =
            sqlx::query_scalar("SELECT checks FROM projects WHERE space=? AND id=?")
                .bind(space)
                .bind(&shown.project)
                .fetch_one(&mut *tx)
                .await?;
        if from_json::<Vec<ProjectCheck>>(&checks)? != shown.checks {
            return Ok(Err(NotAccepted::ChecksChanged));
        }
        let misfit = |line: &str, why| {
            let line = line.to_owned();
            Ok(Err(NotAccepted::Misfit(Misfit { line, why })))
        };
        if let Err(why) = fits(&mut tx, &shown.run, &shown.project, list, &shown.workflows).await? {
            return Ok(Err(NotAccepted::Misfit(why)));
        }
        let none = Vec::new();
        let chosen = |line: &Line| optional.get(&*line.key).unwrap_or(&none);
        let is_chosen = |line: &Line| {
            let parts = shown.workflows[&line.workflow].optional.iter();
            // With a brief there is nothing to choose, because nobody has designed anything yet.
            let parts = parts.filter(|_| line.accept && !line.is_brief);
            let reviews = shown.workflows[&line.workflow]
                .phases
                .iter()
                .filter(|step| step.parallel);
            let groups =
                reviews.filter_map(|step| Some((step.part_of.as_deref()?, step.name.as_str())));
            is_each(chosen(line), parts.map(|one| (one.part, &*one.name)))
                && optional::keeps_reviews(chosen(line), groups)
        };
        let is_line = |key: &str| list.tasks.iter().any(|line| line.key == key);
        if !list.tasks.iter().all(is_chosen) || !optional.keys().all(|key| is_line(key)) {
            return Ok(Ok(Refusal::Outdated.into()));
        }
        let may_start = |line: &Line| {
            let phases = shown.may_start(line, chosen(line))?;
            (!phases.is_empty()).then(|| (line.key.clone(), phases))
        };
        let may_start: BTreeMap<_, _> = list.tasks.iter().filter_map(may_start).collect();
        if let Some(key) = starts.keys().find(|key| !may_start.contains_key(**key)) {
            return misfit(key, Unfit::CannotStart);
        }

        if !checks_accept.is_empty() {
            let mut expected = vec![];
            for line in &list.tasks {
                if !starts.contains_key(&*line.key)
                    || shown.lead_may_accept.contains_key(&line.workflow)
                {
                    continue;
                }
                let starts = &may_start[&line.key];
                let active = shown.workflows[&line.workflow]
                    .phases
                    .iter()
                    .filter(|p| is_on(chosen(line), &p.name, p.part_of.as_deref()))
                    .collect::<Vec<_>>();
                for pair in active.windows(2) {
                    let step = pair[0];
                    if starts.contains(&step.name)
                        && orchard_core::accept::checks_may_accept(orchard_core::accept::Step {
                            is_review: step.review,
                            designs: step.designs,
                            next_follows: starts.contains(&pair[1].name),
                        })
                    {
                        expected.push((&*line.key, &*step.name));
                    }
                }
            }
            if shown.checks.is_empty() || expected != checks_accept {
                return Ok(Ok(Refusal::Outdated.into()));
            }
        }

        // Its links come after its task, and the owner reads there what Orchard will do.
        let flag = list.tasks.iter().filter(|line| line.accept);
        // The yes to a brief moves nothing. Its design comes later, with a yes of its own.
        let mut flag = flag.filter(|line| !line.is_brief && schedules(&line.design) != Ok(vec![]));
        if let Some(line) = flag.next() {
            let title = &line.title;
            let why = format!(
                "The brief of “{title}” has a schedule for a flag. So it cannot be approved with a list, \
                 but only on the page of its task."
            );
            return Ok(Ok(Refusal::Schedule(why).into()));
        }

        if list.tasks.iter().any(|line| {
            line.accept && !line.is_brief && orchard_core::behind::named(&line.design) != Ok(vec![])
        }) {
            return Ok(Ok(Refusal::Schedule(
                "Approve the change behind a flag on its task.".into(),
            )
            .into()));
        }

        // The same for several changes: the owner reads there what becomes of each.
        let several = list
            .tasks
            .iter()
            .filter(|line| line.accept && !line.is_brief);
        let mut several = several.filter(|line| changes(&line.design) != Ok(vec![]));
        if let Some(line) = several.next() {
            let title = &line.title;
            let why = format!(
                "The brief of “{title}” names its changes. So it cannot be approved with a list, but \
                 only on the page of its task."
            );
            return Ok(Ok(Refusal::Changes(why).into()));
        }

        decide(&mut tx, tap, number, true, &json(starts)).await?;
        let mut tasks = BTreeMap::new();
        let mut phases = BTreeMap::new();
        for line in &list.tasks {
            let (id, its) = create(&mut tx, space, &shown, line).await?;
            if !line.ask_me.is_empty() {
                sqlx::query(
                    "INSERT INTO task_limits(space,task,workflow,asks) VALUES(?,?,'[]',?)
                    ON CONFLICT(space,task) DO UPDATE SET asks=excluded.asks",
                )
                .bind(space)
                .bind(&id)
                .bind(json(&line.ask_me))
                .execute(&mut *tx)
                .await?;
            }
            tasks.insert(line.key.clone(), id);
            phases.insert(&line.key, its);
        }
        // Every flag first, because a wait can be for the flag of a later line.
        for with_waits in [false, true] {
            for line in &list.tasks {
                plan(&mut tx, space, line, &tasks, with_waits).await?;
            }
        }
        for line in list.tasks.iter().filter(|line| line.accept) {
            let task = &tasks[&line.key];
            if line.is_brief {
                briefs::accept(&mut tx, tap, task, 1, 1).await?;
            } else {
                publish(&mut tx, tap, task, 1, 1, chosen(line)).await?;
                if let Some(right) = drafts {
                    draft_rights::give(&mut tx, tap, task, right).await?;
                }
            }
        }
        let all: Vec<_> = (list.tasks.iter()).map(|line| &*tasks[&line.key]).collect();
        settle(&mut tx, space, &all, New::default()).await?;
        for line in &list.tasks {
            let task = &tasks[&line.key];
            sqlx::query(
                "INSERT INTO proposal_tasks(space,number,line,task,publication)
                VALUES (?,?,?,?,?)",
            )
            .bind(space)
            .bind(number)
            .bind(&line.key)
            .bind(task)
            .bind((line.accept && !line.is_brief).then_some(1))
            .execute(&mut *tx)
            .await?;
            let (Some(account), Some(what)) = (starts.get(&*line.key), may_start.get(&line.key))
            else {
                continue;
            };
            let Some(on) = accounts.get(account) else {
                return misfit(&line.key, Unfit::Start(Refusal::Missing));
            };
            let names = shown.workflows[&line.workflow].phases.iter();
            let mut choices = agents.get(&*line.key).cloned().unwrap_or_default();
            for choice in &mut choices {
                let Some(at) = names
                    .clone()
                    .position(|p| p.name == choice.phase && what.contains(&p.name))
                else {
                    return misfit(&line.key, Unfit::Start(Refusal::Outdated));
                };
                choice.phase.clone_from(&phases[&line.key][at]);
            }
            let of = names.zip(&phases[&line.key]);
            let of = of.filter(|(phase, _)| what.contains(&phase.name));
            let of: Vec<_> = of.map(|(_, id)| (id.clone(), 0)).collect();
            let by_itself = ByItself {
                agents: &choices,
                account,
                phases: &of,
                policy: on.policy,
                signed_in: on.signed_in,
                before: StartsShown::default(),
                asks: asks.get(&*line.key).unwrap_or(&Asks::NOTHING),
                pause: PauseShown::default(),
                keep: false,
                starts_from: from,
                tries,
                checks_accept: checks_accept
                    .iter()
                    .any(|(key, _)| *key == line.key)
                    .then_some(&shown.checks),
                request_checks,
            };
            if let Err(why) = add(&mut tx, tap, task, by_itself, Had::Nobody).await? {
                return misfit(&line.key, Unfit::Start(why));
            }
        }
        let project = Some(&*shown.project);
        tap.record(&mut tx, &what, &number.to_string(), project)
            .await?;
        tx.commit().await?;
        Ok(Ok(Tapped::Done(tasks)))
    }

    /// The owner does not want this list. It creates nothing.
    pub async fn decline_proposal(&self, tap: Tap<'_>, number: i64) -> Result<Tapped<()>> {
        let what = json(&("decline list", number));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let shown = match open(&mut tx, tap.space, number).await? {
            Ok(shown) => shown,
            Err(refusal) => return Ok(refusal.into()),
        };
        decide(&mut tx, tap, number, false, "{}").await?;
        let project = Some(&*shown.project);
        tap.record(&mut tx, &what, &number.to_string(), project)
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// One of them, also one that was decided or that a newer one replaced.
    pub async fn proposal(&self, space: &str, number: i64) -> Result<Option<ProposalView>> {
        read(&mut *self.0.begin().await?, space, number).await
    }

    /// Those of a project that are open, oldest first, and then the last ones that the owner decided
    /// about, newest first. One that a newer one replaced is not there.
    pub async fn proposals(
        &self,
        space: &str,
        project: &str,
        decided: i64,
    ) -> Result<Vec<ProposalView>> {
        let mut tx = self.0.begin().await?;
        let numbers: Vec<i64> = sqlx::query_scalar(
            "WITH newest AS (SELECT max(number) AS number FROM proposals
                WHERE space=?1 AND project=?2 GROUP BY message),
            last AS (SELECT d.number, row_number() OVER (ORDER BY d.rowid DESC) AS place
                FROM proposal_decisions d JOIN newest USING(number) WHERE d.space=?1)
            SELECT number FROM newest LEFT JOIN last USING(number)
            WHERE place IS NULL OR place<=?3 ORDER BY place NULLS FIRST, number",
        )
        .bind(space)
        .bind(project)
        .bind(decided)
        .fetch_all(&mut *tx)
        .await?;
        let mut views = Vec::new();
        for number in numbers {
            views.extend(read(&mut tx, space, number).await?);
        }
        Ok(views)
    }

    /// Each one that is open, oldest first.
    pub async fn open_proposals(&self, space: &str) -> Result<Vec<OpenList>> {
        // SQLite takes the other columns from the row with the highest number.
        let open: Vec<(String, Option<i64>, i64, String)> = sqlx::query_as(
            "SELECT project, message, max(number) AS newest, at FROM proposals WHERE space=?1
            GROUP BY project, message
            HAVING newest NOT IN (SELECT number FROM proposal_decisions WHERE space=?1)
            AND project NOT IN (SELECT project FROM archived_projects WHERE space=?1)
            ORDER BY newest",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let open = open
            .into_iter()
            .map(|(project, message, number, at)| OpenList {
                project,
                message,
                number,
                at,
            });
        Ok(open.collect())
    }
}

/// The one that the owner decides about, or why they cannot.
async fn open(
    tx: &mut SqliteConnection,
    space: &str,
    number: i64,
) -> Result<std::result::Result<ProposalView, Refusal>> {
    let Some(shown) = read(tx, space, number).await? else {
        return Ok(Err(Refusal::Missing));
    };
    if let Some(why) = Touches::Project(&shown.project).refused(tx, space).await? {
        return Ok(Err(why));
    }
    let newest: i64 = sqlx::query_scalar(
        "SELECT max(number) FROM proposals WHERE space=? AND project=? AND message IS ?",
    )
    .bind(space)
    .bind(&shown.project)
    .bind(shown.message.as_ref().map(|(number, _)| *number))
    .fetch_one(tx)
    .await?;
    Ok(match newest == number && shown.decision.is_none() {
        true => Ok(shown),
        false => Err(Refusal::Outdated),
    })
}

/// Whether each account still has the tool that the owner saw. One that is gone has its own words.
async fn are_as_shown(
    tx: &mut SqliteConnection,
    space: &str,
    accounts: &BTreeMap<&str, StartsOn<'_>>,
) -> Result<bool> {
    for (id, on) in accounts {
        let kind: Option<String> =
            sqlx::query_scalar("SELECT kind FROM accounts WHERE space=? AND id=?")
                .bind(space)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        if kind.is_some_and(|kind| kind_named(&kind) != on.kind) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// See [`ProposalView::flags`].
async fn flags_of(
    tx: &mut SqliteConnection,
    space: &str,
    list: &List,
) -> Result<BTreeMap<String, Option<String>>> {
    let mut flags = BTreeMap::new();
    for wait in list.tasks.iter().flat_map(|line| &line.waits) {
        let On::Task(id) = &wait.on else { continue };
        if wait.until < Point::FlagSome {
            continue;
        }
        let flag = sqlx::query_scalar("SELECT flag FROM plans WHERE space=? AND task=?")
            .bind(space)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        flags.insert(id.clone(), flag);
    }
    Ok(flags)
}

/// See [`ProposalView::reached`].
async fn reached_of(
    tx: &mut SqliteConnection,
    space: &str,
    list: &List,
    decision: Option<&Decision>,
) -> Result<BTreeMap<String, Vec<bool>>> {
    let board = Board::read(tx, space).await?;
    let words = board.words();
    let look = board.look(&words);
    let is_reached = |wait: &LineWait| match (&wait.on, decision) {
        (On::New(key), Some(decision)) => {
            let task = decision.tasks.get(key);
            task.is_some_and(|task| has_reached(&look, task, wait.until))
        }
        _ => list.reaches(&look, wait),
    };
    let lines = list.tasks.iter().map(|line| {
        let waits = line.waits.iter().map(is_reached);
        (line.key.clone(), waits.collect())
    });
    Ok(lines.collect())
}

fn has_reached(look: &Look<'_>, task: &str, until: Point) -> bool {
    let task = look.find(task);
    task.is_some_and(|task| task.reads(until) == Reading::Reached)
}

async fn read(tx: &mut SqliteConnection, space: &str, number: i64) -> Result<Option<ProposalView>> {
    type Row = (
        String,
        String,
        i64,
        String,
        String,
        String,
        String,
        String,
        String,
        Option<i64>,
        Option<String>,
    );
    let row: Option<Row> = sqlx::query_as(
        "SELECT l.project,l.phase,l.generation,l.account,l.at,l.list,l.workflows,l.checks,j.base,
            m.seq,m.says
        FROM proposals l JOIN projects j ON j.space=l.space AND j.id=l.project
        LEFT JOIN lead_messages m ON m.seq=l.message
        WHERE l.space=? AND l.number=?",
    )
    .bind(space)
    .bind(number)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let (project, phase, generation, account, at, list, workflows, checks, base, message, says) =
        row;
    let list: List = from_json(&list)?;
    let flags = flags_of(tx, space, &list).await?;
    type Decided = (bool, String, String, String, String, String);
    let decided: Option<Decided> = sqlx::query_as(
        "SELECT accepted,decided_by,permission,who,at,starts FROM proposal_decisions
        WHERE space=? AND number=?",
    )
    .bind(space)
    .bind(number)
    .fetch_optional(&mut *tx)
    .await?;
    let decision = match decided {
        None => None,
        Some((accepted, decided_by, permission, who, at, starts)) => {
            let tasks: Vec<(String, String)> =
                sqlx::query_as("SELECT line,task FROM proposal_tasks WHERE space=? AND number=?")
                    .bind(space)
                    .bind(number)
                    .fetch_all(&mut *tx)
                    .await?;
            let starts: BTreeMap<String, String> = from_json(&starts)?;
            let mut agents = BTreeMap::<_, BTreeMap<_, _>>::new();
            if !starts.is_empty() {
                // A line in starts got its first approval in the same transaction, even if it
                // has since been withdrawn. A later choice belongs only on the task.
                type Named = (String, String, String, Option<String>, Option<String>);
                let choices: Vec<Named> = sqlx::query_as(
                    "SELECT t.line,p.name,s.agent,s.model,s.effort FROM proposal_tasks t
                     JOIN beforehand_phases s ON s.space=t.space AND s.number=(
                       SELECT min(b.number) FROM beforehand b WHERE b.space=t.space AND b.task=t.task)
                     JOIN phases p ON p.space=t.space AND p.id=s.phase
                     WHERE t.space=? AND t.number=? AND s.agent IS NOT NULL",
                ).bind(space).bind(number).fetch_all(&mut *tx).await?;
                for (line, name, account, model, effort) in choices {
                    if starts.contains_key(&line) {
                        agents.entry(line).or_default().insert(
                            name,
                            Agent {
                                account,
                                asks: Asks { model, effort },
                            },
                        );
                    }
                }
            }
            Some(Decision {
                agents,
                accepted,
                decided_by,
                permission,
                who,
                at,
                starts,
                tasks: tasks.into_iter().collect(),
                optional: optional::of_list(tx, space, number).await?,
            })
        }
    };
    let reached = reached_of(tx, space, &list, decision.as_ref()).await?;
    let drafts = given_for(tx, space, number).await?;
    let mut threads = BTreeMap::new();
    for thread in list.tasks.iter().filter_map(|line| line.thread.as_ref()) {
        if let Some(begins) = begins(tx, space, thread).await? {
            threads.insert(thread.clone(), begins);
        }
    }
    let workflows: BTreeMap<String, Workflow> = from_json(&workflows)?;
    let mut lead_may_accept = BTreeMap::new();
    for (id, flow) in &workflows {
        if let Some(names) =
            crate::who_accepts::at_proposal(tx, space, &project, &flow.snapshot).await?
        {
            lead_may_accept.insert(id.clone(), names);
        }
    }
    let mut limits = BTreeMap::new();
    for line in &list.tasks {
        let Some(flow) = workflows.get(&line.workflow) else {
            continue;
        };
        let shared: Option<i64> = sqlx::query_scalar(
            "SELECT max(revision) FROM workflow_versions WHERE space=? AND workflow=? AND scope=''",
        )
        .bind(space)
        .bind(&line.workflow)
        .fetch_one(&mut *tx)
        .await?;
        let identity = json(&(number, line, &flow.snapshot, shared));
        let rules = crate::TaskLimits {
            workflow: crate::task_limits::workflow_limits(tx, space, &flow.snapshot).await?,
            asks: line.ask_me.clone(),
            ..Default::default()
        };
        limits.insert(
            line.key.clone(),
            crate::task_limits::comparison(
                tx,
                space,
                &project,
                line.initiative.as_deref(),
                &identity,
                rules,
            )
            .await?,
        );
    }
    let space = space.to_owned();
    Ok(Some(ProposalView {
        limits,
        lead_may_accept,
        number,
        project,
        message: message.zip(says),
        account,
        run: Worker {
            space,
            phase,
            generation,
        },
        at,
        list,
        workflows,
        checks: from_json(&checks)?,
        base,
        flags,
        drafts,
        threads,
        reached,
        decision,
    }))
}

/// The role and the permission come from here and never from a request. Only a tap of the owner gets
/// this far.
async fn decide(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    number: i64,
    accepted: bool,
    starts: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO proposal_decisions(space,number,accepted,decided_by,permission,who,starts)
        VALUES (?,?,?,'owner','own_tap',?,?)",
    )
    .bind(tap.space)
    .bind(number)
    .bind(accepted)
    .bind(tap.owner)
    .bind(starts)
    .execute(tx)
    .await?;
    Ok(())
}

/// The task of one line and its phases. Its design is by the Lead.
async fn create(
    tx: &mut SqliteConnection,
    space: &str,
    shown: &ProposalView,
    line: &Line,
) -> Result<(String, Vec<String>)> {
    let workflow = &shown.workflows[&line.workflow];
    let phases = workflow.phases.iter().map(|phase| NewPhase {
        name: &phase.name,
        purpose: &phase.purpose,
        proof: &phase.proof,
        read_only: phase.read_only,
        review: phase.review,
        part_of: phase.part_of.as_deref(),
        shares_agent: phase.shares_agent,
        parallel: phase.parallel,
        designs: phase.designs,
        skills: &phase.skills,
    });
    let new = NewTask {
        project: &shown.project,
        title: &line.title,
        outcome: &line.outcome,
        design: &line.design,
        workflow: &workflow.name,
        snapshot: &workflow.snapshot,
        phases: &phases.collect::<Vec<_>>(),
        initiative: line.initiative.as_deref(),
        optional: &workflow.optional,
        advice: &line.optional,
    };
    let made = insert(tx, space, &shown.account, new).await?;
    if let Some(thread) = &line.thread {
        became(tx, space, thread, &made.0).await?;
    }
    if let Some(draft) = line.draft {
        drafts::became(tx, space, draft, &made.0).await?;
    }
    let priority = line.priority.as_deref().and_then(Priority::named);
    if priority.is_some() {
        rank(tx, space, &made.0, &shown.project, priority).await?;
    }
    Ok(made)
}

/// The flag and the waits of one line, as if the owner had set them on its new task.
async fn plan(
    tx: &mut SqliteConnection,
    space: &str,
    line: &Line,
    tasks: &BTreeMap<String, String>,
    with_waits: bool,
) -> Result<()> {
    let waits = line.waits.iter().filter(|_| with_waits);
    let waits = waits.map(|wait| NewWait {
        step: wait.step,
        on: match &wait.on {
            On::Task(id) => id,
            On::New(key) => &tasks[key],
        },
        until: wait.until,
        why: &wait.why,
    });
    let task = &tasks[&line.key];
    let version = sqlx::query_scalar("SELECT version FROM plans WHERE space=? AND task=?")
        .bind(space)
        .bind(task)
        .fetch_one(&mut *tx)
        .await?;
    let plan = Plan {
        version,
        flag: line.flag.as_deref(),
        waits: &waits.collect::<Vec<_>>(),
    };
    match set(tx, space, task, plan, By::Owner).await? {
        Planned::Set(_) => Ok(()),
        // The whole list was looked at in this transaction.
        other => Err(Error::Protocol(format!(
            "{} does not fit: {other:?}",
            line.key
        ))),
    }
}

/// The list with the design of each draft that a line names, word for word.
async fn with_drafts(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    list: &List,
) -> Result<std::result::Result<List, Misfit>> {
    let mut list = list.clone();
    for line in &mut list.tasks {
        let Some(draft) = line.draft else { continue };
        let why = match design_of(tx, space, project, draft).await? {
            None => Unfit::NoSuchDraft(draft),
            Some(design) if design.is_empty() => Unfit::DraftWithoutDesign(draft),
            Some(design) => {
                line.design = design;
                continue;
            }
        };
        let line = line.key.clone();
        return Ok(Err(Misfit { line, why }));
    }
    Ok(Ok(list))
}

/// Whether all of these tasks could be created now. It is asked when the Lead proposes them and again
/// in the owner's tap.
async fn fits(
    tx: &mut SqliteConnection,
    lead: &Worker,
    project: &str,
    list: &List,
    workflows: &BTreeMap<String, Workflow>,
) -> Result<std::result::Result<(), Misfit>> {
    let space = &*lead.space;
    let board = Board::read(tx, space).await?;
    let words = board.words();
    let look = board.look(&words);
    let before = board.tasks.iter().map(|known| {
        let waits = known.list().into_iter().map(|wait| Wait {
            step: wait.step,
            on: On::Task(wait.on),
            until: wait.until,
        });
        (On::Task(known.id.clone()), waits.collect())
    });
    let mut all: BTreeMap<On, Vec<Wait<On>>> = before.collect();
    let mut lines = BTreeMap::new();
    for line in &list.tasks {
        if lines.insert(&*line.key, line).is_some() {
            return Ok(line.unfit(Unfit::SameKey));
        }
        let waits = line.waits.iter().map(|wait| Wait {
            step: wait.step,
            on: wait.on.clone(),
            until: wait.until,
        });
        all.insert(On::New(line.key.clone()), waits.collect());
    }
    for line in &list.tasks {
        if line.title.trim().is_empty() {
            return Ok(line.unfit(Unfit::EmptyTitle));
        }
        let workflow = workflows.get(&line.workflow);
        let Some(workflow) = workflow.filter(|workflow| !workflow.phases.is_empty()) else {
            return Ok(line.unfit(Unfit::NoSuchWorkflow));
        };
        for (i, rule) in line.ask_me.iter().enumerate() {
            let Some((action, step)) = rule.split_once(':') else {
                return Ok(line.unfit(Unfit::NoSuchPhase(rule.clone())));
            };
            if !workflow.phases.iter().any(|p| p.name == step)
                || line.ask_me[..i].contains(rule)
                || !orchard_core::needs_person::Action::TASK
                    .iter()
                    .any(|a| a.name() == action)
            {
                return Ok(line.unfit(Unfit::NoSuchPhase(rule.clone())));
            }
        }
        let designs = workflow.phases.iter().any(|phase| phase.designs);
        if designs != line.is_brief {
            return Ok(line.unfit(match designs {
                true => Unfit::NeedsBrief,
                false => Unfit::NeedsDesign,
            }));
        }
        if let Err(why) = is_advised(line, workflow) {
            return Ok(line.unfit(why));
        }
        if let Some(id) = &line.initiative {
            let found = Found::read(tx, space, id).await?;
            match found.filter(|found| found.project == project) {
                None => return Ok(line.unfit(Unfit::NoSuchInitiative)),
                Some(found) if found.confirmed => {
                    return Ok(line.unfit(Unfit::InitiativeComplete(found.name)));
                }
                Some(_) => {}
            }
        }
        if (line.flag.as_ref()).is_some_and(|flag| flag.trim().is_empty()) {
            return Ok(line.unfit(Unfit::EmptyFlag));
        }
        if let Some(thread) = &line.thread
            && !was_given(tx, lead, thread).await?
        {
            return Ok(line.unfit(Unfit::NotGiven(thread.clone())));
        }
        let dropped = line.waits.iter().find_map(|wait| match &wait.on {
            On::Task(id) => board.find(id).filter(|other| other.dropped.is_some()),
            On::New(_) => None,
        });
        if let Some(other) = dropped {
            return Ok(line.unfit(Unfit::Dropped(other.id.clone())));
        }
        let find = |on: &On| {
            let has_flag = match on {
                On::Task(id) => board.find(id)?.flag.is_some(),
                On::New(key) => lines.get(&**key)?.flag.is_some(),
            };
            Some(Other { has_flag })
        };
        let own = On::New(line.key.clone());
        let phases = u32::try_from(workflow.phases.len()).expect("a workflow is short");
        let designs = |on: &On| match on {
            On::Task(id) => board.designs(id),
            On::New(key) => {
                let flow = lines
                    .get(&**key)
                    .and_then(|new| workflows.get(&new.workflow));
                let phases = flow.into_iter().flat_map(|flow| &flow.phases);
                phases.map(|phase| u32::from(phase.designs)).sum()
            }
        };
        if let Err(why) = check(&own, phases, &all[&own], &all, designs, find) {
            return Ok(line.unfit(Unfit::Wait(why)));
        }
        let mut designing = (line.waits.iter()).filter(|wait| wait.step == Step::Designing);
        if line.accept
            && !line.is_brief
            && let Some(wait) = designing.find(|wait| !list.reaches(&look, wait))
        {
            return Ok(line.unfit(Unfit::DesignWaits(wait.on.clone())));
        }
        let Some(starts) = &line.starts else { continue };
        if !line.accept || starts.phases.is_empty() {
            return Ok(line.unfit(Unfit::CannotStart));
        }
        let has = |name: &String| workflow.phases.iter().any(|phase| phase.name == *name);
        if let Some(name) = starts.phases.iter().find(|name| !has(name)) {
            return Ok(line.unfit(Unfit::NoSuchPhase(name.clone())));
        }
        let mut named = workflow
            .phases
            .iter()
            .filter(|phase| starts.phases.contains(&phase.name));
        if let Some(phase) = named.find(|phase| phase.designs != line.is_brief) {
            return Ok(line.unfit(Unfit::StartsLater(phase.name.clone())));
        }
        let advised = line.advised();
        let is_off = |phase: &&WorkflowPhase| {
            starts.phases.contains(&phase.name)
                && !is_on(&advised, &phase.name, phase.part_of.as_deref())
        };
        if let Some(phase) = workflow.phases.iter().find(is_off) {
            return Ok(line.unfit(Unfit::StartsOff(phase.name.clone())));
        }
        // The Lead is told of no account whose agents a plugin started, because nothing starts there.
        let is_there: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM accounts a WHERE space=? AND id=? AND NOT EXISTS (
                SELECT 1 FROM plugin_accounts p WHERE p.space=a.space AND p.account=a.id))",
        )
        .bind(space)
        .bind(&starts.account)
        .fetch_one(&mut *tx)
        .await?;
        if !is_there {
            return Ok(line.unfit(Unfit::NoSuchAccount));
        }
    }
    Ok(Ok(()))
}

impl List {
    /// The list with only the lines that the owner takes. A line keeps every wait that the owner read, so
    /// one that waits for a line that is left out does not fit.
    fn without(&self, leaves: &BTreeSet<&str>) -> std::result::Result<Self, NotAccepted> {
        let has = |key: &str| self.tasks.iter().any(|line| line.key == key);
        if let Some(key) = leaves.iter().find(|key| !has(key)) {
            return Err(NotAccepted::NoSuchLine((*key).into()));
        }
        let mut list = self.clone();
        list.tasks.retain(|line| !leaves.contains(&*line.key));
        if list.tasks.is_empty() {
            return Err(NotAccepted::NothingLeft);
        }
        for line in &list.tasks {
            let mut waits = line.waits.iter();
            let left = |on: &On| matches!(on, On::New(key) if leaves.contains(&**key));
            if let Some(wait) = waits.find(|wait| left(&wait.on)) {
                let why = line.unfit(Unfit::LeftOut(wait.on.clone()));
                return why.map(|()| list.clone()).map_err(NotAccepted::Misfit);
            }
        }
        Ok(list)
    }

    /// Whether this wait of a list that is open holds nothing back after the tap.
    fn reaches(&self, look: &Look<'_>, wait: &LineWait) -> bool {
        match &wait.on {
            On::Task(id) => has_reached(look, id, wait.until),
            // The same tap approves it.
            On::New(key) => {
                let mut lines = self.tasks.iter();
                wait.until == Point::DesignApproved
                    && lines.any(|line| line.key == *key && line.accept && !line.is_brief)
            }
        }
    }
}

/// The design says yes or no to each optional part of its workflow, and names no other.
fn is_advised(line: &Line, workflow: &Workflow) -> std::result::Result<(), Unfit> {
    let mut said = BTreeSet::new();
    for one in &line.optional {
        let is_it = |other: &Optional| (other.part, &other.name) == (one.part, &one.name);
        if !workflow.optional.iter().any(is_it) {
            return Err(Unfit::NoSuchOptional(one.part, one.name.clone()));
        }
        if !said.insert((one.part, &one.name)) {
            return Err(Unfit::AdvisedTwice(one.part, one.name.clone()));
        }
    }
    // The agent that designs says it later.
    let mut all = workflow.optional.iter().filter(|_| !line.is_brief);
    match all.find(|one| !said.contains(&(one.part, &one.name))) {
        Some(one) => Err(Unfit::NotAdvised(one.part, one.name.clone())),
        None => Ok(()),
    }
}

impl Line {
    /// What its design recommends, as if the owner followed all of it.
    pub fn advised(&self) -> Vec<Choice> {
        let advice = self.optional.iter();
        let choices = advice.map(|one| Choice {
            part: one.part,
            name: one.name.clone(),
            on: one.on,
        });
        choices.collect()
    }

    fn unfit(&self, why: Unfit) -> std::result::Result<(), Misfit> {
        Err(Misfit {
            line: self.key.clone(),
            why,
        })
    }
}
