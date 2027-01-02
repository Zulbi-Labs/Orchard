//! What the store knows, in the words of the contract. Nothing here decides anything.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub(super) use orchard_core::moment::moment;
use orchard_core::{
    AccountKind as Plan, Budget as Spending,
    accept::Need,
    beforehand::Ended,
    delivery::{CHECK_CHANGED, DECISION, DESIGN, INTERPRETATION, QUESTION},
    document,
    handoff::Blocked,
    identity::ICONS,
    initiative::Standing,
    limit::Step as After,
    pace,
    phase::{Blocker, Status},
    point::{Point as Reached, Reading, Stage},
    priority::{self, Turn, held_up},
    question::{Kind, State},
    request_checks::Stands as OfRequest,
    review::{Scope, Word as Says},
    tries::{Next, No, capital},
    wait::{Step, accepted},
};
use orchard_packs as packs;
use orchard_store::{self as store, NextAfterLimit};

use super::{
    Reply, asks, brief, checks::Now, flag_ends::EndAsks, left_by_plugins::of_plugin, limits,
    merges::StartsWithout, newer, optional, quoted, rollouts, upstream::Asked,
};
use crate::{
    desk::{AnsweredFinding, HandedThread, TalkLine},
    panel::Panels,
    types::*,
};

pub struct StartWait {
    pub why: String,
    pub project_limit: bool,
}

/// What a view needs beside the store's answer.
pub struct Around {
    /// The name of each account, by ID.
    pub accounts: BTreeMap<String, String>,
    pub limits: store::LimitWaits,
    /// The commit that new work in the project starts from, or why there is none. Empty if nobody
    /// asked, or it takes long.
    pub head: Option<Reply<String>>,
    /// Accepted branches that did not get to their repository yet.
    pub owed: Vec<store::Owed>,
    /// The branches that got the last accepted work of a phase, by phase.
    pub given: BTreeMap<String, String>,
    /// What the owner chose before for phases of these names.
    pub chosen: Vec<store::ChosenBefore>,
    /// The phases whose results the Lead may accept, with what has to hold first.
    pub by_lead: BTreeMap<String, Vec<Need>>,
    /// The check that runs in the project now.
    pub running: Option<Now>,
    /// Folders that were moved aside as they were, by phase and generation.
    pub kept: BTreeMap<(String, i64), String>,
    /// When the tool of each worker last wrote anything, by phase and generation.
    pub last_signs: BTreeMap<(String, i64), i64>,
    /// What the runs of now hear of the owner.
    pub hears: BTreeMap<(String, i64), Hears>,
    /// See [`super::left_by_plugins::products`].
    pub products: BTreeMap<String, String>,
    /// Why a worker waits for room on the disk, by its phase.
    pub no_room: BTreeMap<String, String>,
    /// The same for the checks of the project.
    pub checks_wait: Option<String>,
    /// Why a phase that should start by itself does not, by phase.
    pub stuck: BTreeMap<String, StartWait>,
    /// The wait of the last run of a phase for something outside, by phase.
    pub news_waits: BTreeMap<String, store::NewsWaitView>,
    /// News of artifacts that the owner has to look at.
    pub news: Vec<store::ForOwner>,
    /// Actions on artifacts that wait for the owner.
    pub actions: Vec<store::ActionView>,
    /// The flags that Orchard moves.
    pub rollouts: Vec<store::RolloutView>,
    /// Those that everyone has and that still have to go.
    pub ends: Vec<EndAsks>,
    /// The title of each artifact, by ID.
    pub outside: BTreeMap<String, String>,
    /// What a phase would start without, by phase.
    pub without: BTreeMap<String, StartsWithout>,
    /// Why nobody knows how a pull request stands now, by the ID of the record.
    pub unasked: BTreeMap<String, String>,
    /// Where the pages of evidence are.
    pub panels: Panels,
    pub copied: Option<Copied>,
}

/// The owner's folder of a project, and Orchard's own copy of its repository.
pub struct Copied {
    pub repo: PathBuf,
    pub copy: PathBuf,
}

impl Copied {
    /// Branches, files and settings of the owner stay as they are. Git would run their own hook for
    /// a checkout in the new folder, and that could start what the agent wrote, such as with an
    /// installation. So it runs none from a folder of hooks. Hooks and filters that the owner's
    /// settings name by a command still run, as for every checkout, because without the filters the
    /// files could be different ones. Later commands inside that folder do run hooks, and with a
    /// relative `core.hooksPath` those are the agent's. Removing the folder looks for changes in it,
    /// so it needs the same switches.
    fn test_it(&self, commit: &str) -> TestIt {
        let mut folder = self.repo.clone().into_os_string();
        folder.push(format!("-try-{}", commit.get(..7).unwrap_or(commit)));
        let git = format!("git -C {}", quoted(self.repo.as_os_str()));
        let quiet = format!("{git} -c core.hooksPath=/dev/null -c core.fsmonitor=false");
        let (copy, new) = (quoted(self.copy.as_os_str()), quoted(&folder));
        TestIt {
            take: format!(
                "{git} fetch --quiet --no-tags --no-recurse-submodules --no-write-fetch-head \
                 {copy} {commit} && {quiet} worktree add --detach {new} \
                 {commit} || echo '{NOT_TAKEN}'"
            ),
            remove: format!("{quiet} worktree remove {new}"),
            folder: folder.to_string_lossy().into(),
        }
    }
}

/// Git says why in the line above, but not what to do.
const NOT_TAKEN: &str = "No folder was made. If git does not find the commit, Orchard does not have \
                         it any more. Look at the task in Orchard again.";

impl Around {
    fn starts_at(&self) -> Option<&String> {
        self.head.as_ref()?.as_ref().ok()
    }

    fn account(&self, id: &str) -> String {
        self.accounts.get(id).cloned().unwrap_or_else(|| id.into())
    }

    fn held_by_limit(&self, phase: &store::PhaseSummary) -> Option<String> {
        let account = self.limits.held_start(phase)?;
        Some(reached_limit(&self.account(account)))
    }

    fn approved_wait(&self, task: &store::TaskSummary, id: &str) -> Option<String> {
        task.phases
            .iter()
            .find(|phase| phase.id == id)
            .and_then(|phase| self.held_by_limit(phase))
            .or_else(|| self.stuck(id))
    }

    fn stuck(&self, phase: &str) -> Option<String> {
        self.stuck.get(phase).map(|wait| wait.why.clone())
    }
}

/// The branch that a phase's accepted work goes to, unless the owner chooses another name.
pub fn usual(task: &store::TaskSummary, position: usize, around: &Around) -> String {
    let given = around.given.get(&task.phases[position].id);
    given.map_or_else(|| branch_name(task, position), Clone::clone)
}

/// The branch that Orchard added the accepted work of a phase as, or is going to.
fn holder(task: &store::TaskSummary, position: usize, around: &Around) -> String {
    let phase = &task.phases[position].id;
    let owed = around.owed.iter().find(|owed| owed.phase == *phase);
    let chosen = owed.and_then(|owed| owed.chosen.clone());
    chosen.unwrap_or_else(|| usual(task, position, around))
}

pub fn by_priority(priority: Priority) -> priority::Priority {
    match priority {
        Priority::Low => priority::Priority::Low,
        Priority::Normal => priority::Priority::Normal,
        Priority::High => priority::Priority::High,
        Priority::Urgent => priority::Priority::Urgent,
    }
}

pub fn priority(priority: priority::Priority) -> Priority {
    match priority {
        priority::Priority::Low => Priority::Low,
        priority::Priority::Normal => Priority::Normal,
        priority::Priority::High => Priority::High,
        priority::Priority::Urgent => Priority::Urgent,
    }
}

fn ranked(ranked: priority::Ranked) -> Ranked {
    Ranked {
        level: priority(ranked.priority),
        from: match ranked.by {
            priority::SaidBy::Own => PriorityFrom::Own,
            priority::SaidBy::Initiative => PriorityFrom::Initiative,
            priority::SaidBy::Project => PriorityFrom::Project,
            priority::SaidBy::Nobody => PriorityFrom::Nobody,
        },
    }
}

pub fn by_sorted(sorted: Sorted) -> priority::Sorted {
    match sorted {
        Sorted::Blocking => priority::Sorted::Blocking,
        Sorted::Priority => priority::Sorted::Priority,
        Sorted::Oldest => priority::Sorted::Oldest,
    }
}

fn sorted(sorted: priority::Sorted) -> Sorted {
    match sorted {
        priority::Sorted::Blocking => Sorted::Blocking,
        priority::Sorted::Priority => Sorted::Priority,
        priority::Sorted::Oldest => Sorted::Oldest,
    }
}

fn some(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.into())
}

pub fn status(status: Status) -> PhaseStatus {
    match status {
        Status::Blocked(_) => PhaseStatus::Blocked,
        Status::Ready => PhaseStatus::Ready,
        Status::Working => PhaseStatus::Working,
        Status::Asks => PhaseStatus::Asks,
        Status::Stopped => PhaseStatus::Stopped,
        Status::Continue => PhaseStatus::Continue,
        Status::Waits => PhaseStatus::Waits,
        Status::Result => PhaseStatus::Result,
        Status::Done => PhaseStatus::Done,
        Status::LeftOut => PhaseStatus::LeftOut,
    }
}

pub fn summary(task: &store::TaskLine) -> TaskSummary {
    let several = task.changes.len() > 1;
    let phases = task.phases.iter().map(|phase| PhaseLine {
        id: phase.id.clone(),
        change_id: phase.line.clone().filter(|_| several),
        name: phase.name.clone(),
        status: status(phase.status),
        no_room: None,
    });
    TaskSummary {
        id: task.id.clone(),
        short_name: task.short_name.clone(),
        project_id: task.project.clone(),
        title: task.title.clone(),
        workflow: task.workflow.clone(),
        updated_at: task.updated_at.clone(),
        phases: phases.collect(),
        stage: match task.stage {
            Stage::Open => TaskStage::Open,
            Stage::OnItsWay => TaskStage::OnItsWay,
            Stage::Done => TaskStage::Done,
            Stage::Dropped => TaskStage::Dropped,
        },
        waits: (task.waits.iter())
            .map(|(on, until, says)| WaitLine {
                on: on.clone(),
                until: point(*until),
                says: says.clone(),
            })
            .collect(),
        followed: task.followed.clone(),
        waited_for_by: task.waited_for_by.clone(),
        only_reads: task.only_reads,
        priority: ranked(task.ranked),
        changes_merged: several.then(|| ChangesMerged {
            merged: task.changes.iter().filter(|one| one.is_merged).count(),
            of: task.changes.len(),
        }),
        initiative_id: task.initiative.clone(),
        agent: task.agent.clone(),
    }
}

/// Only a check that counts and does not run now. The commit is the one of the newest save.
fn waits_for_room<'a>(
    check: &store::CheckView,
    commit: &str,
    around: &'a Around,
) -> Option<&'a String> {
    let is_open = matches!(
        check.state,
        store::CheckState::Waiting | store::CheckState::Running
    );
    let running = around.running.as_ref();
    let runs = running.is_some_and(|now| now.is(commit, &check.name, check.attempt));
    around
        .checks_wait
        .as_ref()
        .filter(|_| is_open && check.counts && !runs)
}

/// Names what waits for room. A phase whose worker handed its result in needs none.
pub fn with_room(mut task: TaskSummary, no_room: &BTreeMap<String, String>) -> TaskSummary {
    let working = task.phases.iter_mut();
    for phase in working.filter(|phase| phase.status == PhaseStatus::Working) {
        phase.no_room = no_room.get(&phase.id).cloned();
    }
    task
}

fn task_plan(task: &store::TaskSummary) -> TaskPlan {
    let plan = &task.plan;
    let steps = task.steps();
    let waits = plan.waits.iter().map(|one| {
        let (step, phase) = match one.wait.step {
            Step::Designing => (StepKind::Designing, None),
            // Also one that is off, or the next change of the waits would lose it.
            Step::Phase(number) => {
                let name = steps[number as usize - 1];
                (StepKind::Phase, Some(name.into()))
            }
            Step::Merging => (StepKind::Merging, None),
        };
        Wait {
            on: one.wait.on.clone(),
            step,
            until: point(one.wait.until),
            reads: match one.reads {
                Reading::Reached => PointRead::Reached,
                Reading::NotYet => PointRead::NotYet,
                Reading::Unknown => PointRead::Unknown,
                Reading::Dropped => PointRead::Dropped,
                Reading::NoFlag => PointRead::NoFlag,
            },
            why: one.why.clone(),
            by_owner: one.by_owner,
            not_in_base: one.not_in_base,
            phase,
            says: one.says.clone(),
        }
    });
    let words = plan.words.iter().map(|word| {
        let (by, name) = match &word.by {
            store::Speaker::Repository => (SaidBy::Repository, None),
            store::Speaker::Connector(name) => (SaidBy::Connector, Some(name.clone())),
            store::Speaker::Owner(name) => (SaidBy::Owner, Some(name.clone())),
        };
        Word {
            number: word.at,
            by,
            point: point(word.point),
            reached: word.reached,
            result_id: word.result.clone(),
            at: moment(word.at),
            read_at: moment(word.read_at),
            fresh: word.fresh,
            proof: word.proof.clone(),
            name,
            flag: word.flag.clone(),
            on_for: word.on_for.clone(),
        }
    });
    TaskPlan {
        version: plan.version,
        flag_by_owner: plan.flag_by_owner,
        waits: waits.collect(),
        words: words.collect(),
        merged: plan.merged.clone(),
        flag: plan.flag.clone(),
        says: plan.says.clone(),
        done_at: plan.done.map(moment),
        dropped: plan.dropped.as_ref().map(|dropped| DroppedTask {
            at: moment(dropped.at),
            by: dropped.by.clone(),
            note: some(&dropped.note),
        }),
    }
}

pub fn point(point: Reached) -> Point {
    match point {
        Reached::DesignApproved => Point::DesignApproved,
        Reached::Accepted => Point::Accepted,
        Reached::Merged => Point::Merged,
        Reached::FlagSome => Point::FlagSome,
        Reached::FlagEveryone => Point::FlagEveryone,
        Reached::Done => Point::Done,
    }
}

pub fn initiative_line(view: &store::InitiativeView) -> InitiativeSummary {
    let running = view.running.iter().map(|worker| RunningWorker {
        phase_id: worker.phase.clone(),
        generation: worker.generation,
    });
    InitiativeSummary {
        id: view.id.clone(),
        priority: ranked(view.ranked),
        project_id: view.project.clone(),
        name: view.name.clone(),
        goal: view.goal.clone(),
        reached_when: view.reached_when.clone(),
        version: view.version,
        state: match view.standing {
            Standing::Empty => InitiativeState::Empty,
            Standing::UnderWay => InitiativeState::UnderWay,
            Standing::Asks => InitiativeState::Asks,
            Standing::OpenAgain => InitiativeState::OpenAgain,
            Standing::Completing => InitiativeState::Completing,
            Standing::Completed => InitiativeState::Completed,
        },
        tasks: view.tasks.clone(),
        running: running.collect(),
        wanted_by: view.wanted_by.clone(),
        confirmed_at: view.confirmed.as_ref().map(|(at, _)| moment(*at)),
        confirmed_by: view.confirmed.as_ref().map(|(_, by)| by.clone()),
    }
}

pub fn initiative(view: &store::InitiativeView) -> Initiative {
    let told = |all: &BTreeMap<String, store::Told>| {
        // In the order of the tasks, and not of their IDs as text.
        let tasks = view.tasks.iter();
        let told = tasks.filter_map(|id| Some((id, all.get(id)?)));
        told.map(|(id, told)| WarnedTask {
            task_id: id.clone(),
            state: told.state.clone(),
            says: told.says.clone(),
        })
        .collect()
    };
    let warning = view.warning.clone();
    let warning = warning.expect("the store works it out for a single one");
    Initiative {
        summary: initiative_line(view),
        warning: CompletionWarning {
            results: warning.results,
            open: told(&warning.open),
            unchecked: told(&warning.unchecked),
            waited_for_by: warning.waited_for_by,
        },
        rules_rest: vec![],
    }
}

pub fn news(news: store::NewsView) -> NewsLine {
    NewsLine {
        n: news.seq,
        at: moment(news.at),
        text: news.says,
        tasks: news.tasks,
    }
}

/// The same for an agent, without the first line of a thread: it would look like the owner's words.
pub fn talk_line(message: store::TalkView) -> TalkLine {
    let told = talk(message);
    TalkLine {
        n: told.n,
        from: told.from,
        by: told.by,
        at: told.at,
        text: told.text,
        state: told.state,
        thread: told.thread.map(|with| HandedThread {
            thread_id: with.thread_id,
            newest: with.newest,
        }),
        about: told.about,
        initiative: told.initiative.map(|wished| wished.initiative_id),
        draft: told.draft.map(|draft| draft.number),
    }
}

fn fate(fate: store::Fate) -> Fate {
    Fate {
        state: match fate.state {
            store::FateState::Waits => FateState::Waits,
            store::FateState::Got => FateState::Got,
            store::FateState::Read => FateState::Read,
            store::FateState::Unsure => FateState::Unsure,
            store::FateState::MayWork => FateState::MayWork,
            store::FateState::Unknown => FateState::Unknown,
            store::FateState::TakenBack => FateState::TakenBack,
        },
        may_change: fate.may_change,
        may_take_back: fate.may_take_back,
        at: fate.at,
    }
}

/// What a message about this is said to be about, in the words of the page's `about.ts`. `None` if the
/// task has no such thing. No Lead gets the words of a review of somebody else's copy.
pub fn says_about(task: &Task, about: &About) -> Option<String> {
    let id = about.id.as_ref();
    let others = (task.review.as_ref()).is_some_and(|review| review.whose == Whose::OthersCopy);
    if others && about.kind != AboutKind::Task {
        return None;
    }
    match about.kind {
        AboutKind::Task => id
            .is_none()
            .then(|| format!("Task: {}", task.summary.title)),
        AboutKind::Question => {
            let one = task.requests.iter().find(|one| Some(&one.id) == id)?;
            Some(format!("Question: {}", one.ask))
        }
        AboutKind::Result => {
            let is = |phase: &&Phase| phase.result.as_ref().map(|result| &result.id) == id;
            let phase = task
                .phase_details
                .iter()
                .filter(|_| id.is_some())
                .find(is)?;
            Some(format!("Result of {}: {}", phase.name, task.summary.title))
        }
        AboutKind::Artifact => {
            let mut linked = task.artifacts.iter().map(|one| &one.artifact);
            let one = linked.find(|one| Some(&one.id) == id)?;
            Some(format!("{}: {}", one.kind, one.title))
        }
    }
}

pub fn kept_about(about: About) -> store::MessageAbout {
    store::MessageAbout {
        kind: match about.kind {
            AboutKind::Task => store::AboutKind::Task,
            AboutKind::Question => store::AboutKind::Question,
            AboutKind::Result => store::AboutKind::Result,
            AboutKind::Artifact => store::AboutKind::Artifact,
        },
        task: about.task_id,
        thing: about.id,
        says: about.says,
    }
}

fn mark(mark: store::Mark) -> LeadMark {
    let lead = |lead: store::MarkedLead| {
        let asks = store::Asks {
            model: lead.model,
            effort: lead.effort,
        };
        Agent {
            account_id: lead.account,
            asks: asks::shown(&asks),
        }
    };
    LeadMark {
        n: mark.number,
        at: mark.at,
        what: match mark.what {
            store::MarkKind::Refreshed => MarkKind::Refreshed,
            store::MarkKind::Changed => MarkKind::Changed,
        },
        was: mark.was.map(lead),
        now: mark.now.map(lead),
        ended: mark.ended,
    }
}

pub fn talk(message: store::TalkView) -> LeadMessage {
    LeadMessage {
        receipt: message.receipt,
        n: message.seq,
        from: match message.state {
            Some(_) => With::Owner,
            None => With::Lead,
        },
        by: message.by,
        at: message.at,
        text: message.says,
        state: message.state.map(|state| match state {
            store::TalkState::Waits => TalkState::Waits,
            store::TalkState::WithLead => TalkState::WithLead,
            store::TalkState::Answered => TalkState::Answered,
        }),
        fate: message.fate.map(fate),
        thread: message.thread.map(|with| WithThread {
            thread_id: with.thread,
            begins: with.begins,
            newest: with.newest,
        }),
        about: message.about.map(|about| About {
            kind: match about.kind {
                store::AboutKind::Task => AboutKind::Task,
                store::AboutKind::Question => AboutKind::Question,
                store::AboutKind::Result => AboutKind::Result,
                store::AboutKind::Artifact => AboutKind::Artifact,
            },
            task_id: about.task,
            id: about.thing,
            says: about.says,
        }),
        marks: message.marks.into_iter().map(mark).collect(),
        initiative: message.initiative.map(|wished| WishedIn {
            initiative_id: wished.initiative,
            name: wished.name,
        }),
        draft: message.draft.map(|draft| WithDraft {
            number: draft.number,
            title: draft.title,
            tool: draft.tool,
        }),
        ran: message.ran.map(|ran| Ran {
            asks: asks::shown(&ran.asks),
            models: (!ran.models.is_empty()).then(|| models(&ran.models)),
        }),
    }
}

fn models(all: &[store::Named]) -> Vec<Model> {
    let models = all.iter().map(|one| Model {
        name: one.model.clone(),
        answered: one.answered,
    });
    models.collect()
}

pub(super) fn together<'a>(steps: impl Iterator<Item = (&'a String, bool, bool)>) -> Vec<String> {
    use orchard_core::accept::{Step, checks_may_accept};
    let can = steps.filter(|&(_, is_review, designs)| {
        checks_may_accept(Step {
            is_review,
            designs,
            next_follows: true,
        })
    });
    can.map(|(name, _, _)| name.clone()).collect()
}

pub fn task(view: &store::TaskView, around: &Around) -> Task {
    let design = &view.summary;
    let revisions = view.revisions.iter().map(|revision| RevisionLine {
        number: revision.number,
        author: revision.author.clone(),
        at: revision.at.clone(),
    });
    let snapshot = brief::snapshot(view);
    let (change, changes) = match &view.lines[..] {
        [] => (ChangeFacts::default(), None),
        [only] => (change_facts(only, around), None),
        several => {
            let changes = several.iter().map(|one| task_change(view, one, around));
            (ChangeFacts::default(), Some(changes.collect()))
        }
    };
    Task {
        limits: None,
        workflow_version: super::workflows::label(&view.snapshot),
        change,
        changes,
        // Only who asks the store what the newest design names can tell.
        names_changes: None,
        behind: None,
        checks_choice: view.checks_choice,
        checks_under: view.checks_choice.map(|_| view.checks_under.clone()),
        lead_by_hand: view.lead_by_hand(),
        checks_together: snapshot
            .as_ref()
            .ok()
            .filter(|_| view.lead_may_accept.is_none())
            .map(|one| {
                together(
                    one.workflow
                        .steps
                        .iter()
                        .map(|step| (&step.name, step.is_review(), step.is_design())),
                )
            }),
        summary: with_room(summary(&design.line()), &around.no_room),
        outcome: view.outcome.clone(),
        design: Design {
            // A task has one design, so they share an ID.
            id: design.id.clone(),
            title: design.title.clone(),
            revisions: revisions.collect(),
            latest: DesignRevision {
                number: design.revision,
                text: view.text.clone(),
            },
            publication: design.publication.as_ref().map(|publication| Publication {
                number: publication.number,
                revision: publication.revision,
                by: publication.by.clone(),
                at: publication.at.clone(),
            }),
            edit: view.edit.as_ref().map(|edit| DesignEdit {
                protected_sections: edit.protected.clone(),
                other_sections: edit.other.clone(),
                closes: view.closes.clone(),
            }),
            // Orchard writes the design of a review itself, and that template is meant as it stands.
            untouched: (snapshot.as_ref().ok())
                .filter(|_| view.review.is_none())
                .and_then(|snapshot| {
                    let designed = design
                        .designing
                        .as_ref()
                        .and_then(|now| now.versions.last());
                    let is_design = designed.is_some_and(|one| one.revision == design.revision);
                    untouched(&snapshot.workflow, &view.text, is_design)
                }),
        },
        artifacts: vec![],
        rollouts: vec![],
        rollout_plans: None,
        takes_out: vec![],
        phase_details: (0..view.phases.len())
            .map(|position| phase(view, position, snapshot.as_ref().ok(), around))
            .collect(),
        requests: (design.requests.iter())
            .map(|request| self::request(request, around))
            .collect(),
        plan: task_plan(design),
        kept: vec![],
        starts_itself: design.plan.starts.as_ref().map(|one| StartsItself {
            upcoming: (!one.agents.is_empty()).then(|| {
                one.upcoming
                    .iter()
                    .map(|step| StepPlan {
                        phase_id: step.phase.clone(),
                        source: if step.again { "retry" } else { "approved" }.into(),
                        account_id: step.agent.account.clone(),
                        asks: asks::shown(&step.agent.asks),
                        may_spend: step.may_spend,
                        missing: None,
                        needs_full_name: None,
                        blocked: around.approved_wait(design, &step.phase),
                    })
                    .collect()
            }),
            agents: (!one.agents.is_empty()).then(|| {
                one.agents
                    .iter()
                    .map(|(phase, a)| PlannedAgent {
                        same: one.same_models.contains(phase).then_some(true),
                        phase_id: phase.clone(),
                        account_id: a.account.clone(),
                        asks: asks::shown(&a.asks),
                    })
                    .collect()
            }),
            number: one.number,
            account_id: one.account.clone(),
            phase_ids: one.phases.clone(),
            asks: asks::shown(&one.asks),
            by: one.by.clone(),
            at: moment(one.at),
            holds: one.ended.is_none(),
            tries: one.tries,
            tries_used: one.used,
            says: one.says.clone(),
            stuck: (design.phases.iter())
                .filter(|phase| phase.tries.is_due() || one.phases.contains(&phase.id))
                .filter(|_| one.ended.is_none())
                .find_map(|phase| around.approved_wait(design, &phase.id)),
        }),
        pace: design.plan.pace,
        drafted_by: view.drafted_by.clone(),
        came_from: view.came_from.as_ref().map(|from| CameFrom {
            thread_id: from.thread.clone(),
            begins: from.begins.clone(),
        }),
        starts_before: Some(design.plan.starts_shown)
            .filter(|shown| shown.number > 0)
            .map(|shown| StartsShown {
                number: shown.number,
                holds: shown.holds,
            }),
        merge_history: None,
        rules_rest: None,
        drafts: None,
        review_repairs: None,
        review: view.review.as_ref().map(super::reviews::shown),
        designing: design.designing.as_ref().map(|now| {
            let template = snapshot.as_ref().ok();
            let template = template.map(|one| one.workflow.design_template.clone());
            designing(view, now, template.unwrap_or_default())
        }),
        optional: optional::of_task(view, snapshot.as_ref().ok()),
        off_steps: optional::off(design),
        suggested_models: snapshot
            .as_ref()
            .ok()
            .and_then(|s| super::lists::models(&s.workflow)),
        change_reviews: (!view.change_reviews.is_empty())
            .then(|| view.change_reviews.iter().map(change_review).collect()),
    }
}

fn change_facts(line: &store::LineView, around: &Around) -> ChangeFacts {
    let sent = line.sending.as_ref();
    ChangeFacts {
        accepted_result: line.result.clone(),
        pull_request: sent.map(|one| self::sent(one, around.unasked.get(&one.id))),
        left_out: line.left_out.as_ref().map(|one| LeftOut {
            id: one.id.clone(),
            phase_ids: one.rest.phases.clone(),
            by: one.by.clone(),
            at: moment(one.at),
            sent: one.sent,
        }),
        rest: line.rest.as_ref().map(|rest| Rest {
            publication: rest.publication,
            result_id: rest.result.clone(),
            phase_ids: rest.phases.clone(),
            last: rest.last.clone(),
        }),
        // Only who knows the artifact types can tell whether it is out of date.
        wish: None,
        merging: None,
        after_acceptance: None,
        after_ending: None,
        after_approval: None,
        said_no: None,
    }
}

fn task_change(view: &store::TaskView, line: &store::LineView, around: &Around) -> TaskChange {
    let titled = |line: &store::LineView| line.title.clone().unwrap_or_else(|| "Change".into());
    let below = line.stands_on.as_deref().and_then(|on| view.line(on));
    let (state, says) = how_it_stands(
        &view.summary,
        line,
        below.map(|below| (below, titled(below))),
    );
    TaskChange {
        id: line.id.clone(),
        title: titled(line),
        stage: match state {
            ChangeState::Merged => TaskStage::Done,
            ChangeState::Accepted => TaskStage::OnItsWay,
            _ => TaskStage::Open,
        },
        state,
        says,
        phase_ids: (view.summary.steps_of(&line.id))
            .map(|phase| phase.id.clone())
            .collect(),
        facts: change_facts(line, around),
        stands_on: line.stands_on.clone(),
        out: line.is_out.then_some(true),
    }
}

pub(super) const MERGE_UNCONFIRMED: &str = "Waiting to confirm the merge on the base branch.";

/// Where one of several changes stands, and what it waits for.
fn how_it_stands(
    task: &store::TaskSummary,
    line: &store::LineView,
    below: Option<(&store::LineView, String)>,
) -> (ChangeState, String) {
    let open = super::lines::open_number(line);
    if line.is_merged {
        return (ChangeState::Merged, "Merged.".into());
    }
    if line.is_out {
        let mut says = "Not in the design any more. Nobody works on it.".to_owned();
        let stays = line.sending.as_ref().and_then(|one| one.state.stays());
        if let Some(stays) = stays.map(super::lines::stays_outside) {
            says = format!("{says} {stays}");
        }
        return (ChangeState::Out, says);
    }
    if line.result.is_some() {
        let mut says = match open {
            Some(number) => format!("Accepted. Pull request #{number} is open."),
            None => "Accepted, and not merged.".into(),
        };
        if let Some((below, title)) = below.filter(|(below, _)| !below.is_merged) {
            if below.merge_settled {
                says += &format!(" Work on “{title}” is open again.");
            } else {
                says += &format!(" “{title}” has to be merged before it.");
            }
        }
        return (ChangeState::Accepted, says);
    }
    let mut steps = task.steps_of(&line.id);
    let next = steps.find(|phase| !matches!(phase.status, Status::Done | Status::LeftOut));
    let Some(next) = next else {
        return (ChangeState::Waits, "Waits for its turn.".into());
    };
    let name = &next.name;
    match next.status {
        Status::Working | Status::Waits => {
            (ChangeState::Working, format!("{name} is being worked on."))
        }
        Status::Blocked(Blocker::NotApproved) => {
            (ChangeState::Waits, "The design is not approved.".into())
        }
        Status::Blocked(why) => {
            let says = match (why, below) {
                (Blocker::ChangeBelow, Some((_, title))) => {
                    format!("Waits until “{title}” is accepted.")
                }
                (Blocker::MergeUnconfirmed, _) => MERGE_UNCONFIRMED.into(),
                (Blocker::OtherChange, _) => {
                    let first = task.plan.changes.iter().find(|other| {
                        !other.is_merged
                            && other.result.is_none()
                            && task
                                .steps_of(&other.id)
                                .find(|step| !matches!(step.status, Status::Done | Status::LeftOut))
                                .is_some_and(|step| {
                                    step.status == Status::Blocked(Blocker::OtherChange)
                                })
                    });
                    if first.is_some_and(|other| other.id == line.id) {
                        "Next, once the agent is free.".into()
                    } else {
                        "Waits for the agent.".into()
                    }
                }
                _ => (task.plan.says.clone()).unwrap_or_else(|| "Waits for its turn.".into()),
            };
            (ChangeState::Waits, says)
        }
        Status::Ready => (ChangeState::Yours, format!("{name} can start.")),
        Status::Result => (ChangeState::Yours, format!("{name} has a result.")),
        Status::Asks => (ChangeState::Yours, format!("{name} has a question.")),
        Status::Stopped | Status::Continue => {
            (ChangeState::Yours, format!("{name} is not finished."))
        }
        Status::Done | Status::LeftOut => unreachable!("those are passed over above"),
    }
}

fn designing(view: &store::TaskView, now: &store::Designing, template: String) -> Designing {
    let of = |(phase, generation): &(String, i64)| RunOfTask {
        phase_id: phase.clone(),
        generation: *generation,
        model: None,
    };
    let versions = now.versions.iter().map(|one| DesignVersion {
        revision: one.revision,
        by: one.by.clone(),
        at: one.at.clone(),
        accepted: one.publication,
        for_brief: (now.accepted.as_ref()).is_some_and(|yes| yes.number == one.publication),
        reviews: one.reviews.iter().map(of).collect(),
        wrote: one.wrote.as_ref().map(of),
        review: (view.design_reviews.iter())
            .find(|review| review.revision == one.revision)
            .map(design_review),
    });
    let done = view.summary.phases.iter();
    let done = done.filter(|phase| phase.designs && phase.status == Status::Done);
    Designing {
        brief: DesignRevision {
            number: now.brief,
            text: view.brief.clone().unwrap_or_default(),
        },
        versions: versions.collect(),
        undoes: done.map(|phase| phase.id.clone()).collect(),
        template,
        accepted: now.accepted.as_ref().map(|yes| Publication {
            number: yes.number,
            revision: yes.revision,
            by: yes.by.clone(),
            at: yes.at.clone(),
        }),
        design: (now.versions.last().zip(view.design.as_ref())).map(|(one, text)| DesignRevision {
            number: one.revision,
            text: text.clone(),
        }),
        review_again: view.summary.review_again().map(|phase| phase.id.clone()),
        needs_review: view.summary.needs_review().map(|phase| phase.id.clone()),
    }
}

/// `is_design` is false for a brief, also where that is the only text of a task.
pub fn untouched(workflow: &packs::Workflow, text: &str, is_design: bool) -> Option<Untouched> {
    let brief = workflow.brief_template.as_ref().filter(|_| !is_design);
    let left = document::untouched(brief.unwrap_or(&workflow.design_template), text)?;
    Some(Untouched {
        sections: left.sections,
        all: left.all,
    })
}

/// The names of the phases that the owner went on without.
pub fn without(task: &store::TaskSummary) -> Vec<&str> {
    left_out_names(task.phases.iter())
}

/// The same for one change.
fn without_of<'a>(task: &'a store::TaskSummary, change: &str) -> Vec<&'a str> {
    left_out_names(task.steps_of(change))
}

fn left_out_names<'a>(left: impl Iterator<Item = &'a store::PhaseSummary>) -> Vec<&'a str> {
    let left = left.filter(|phase| phase.status == Status::LeftOut);
    left.map(|phase| &*phase.name).collect()
}

pub fn sending(one: &store::SendingView) -> SendingShown {
    SendingShown {
        id: one.id.clone(),
        tries: one.tries,
    }
}

pub fn left(all: &[store::LeftBranch]) -> Vec<LeftBranch> {
    let shown = |one: &store::LeftBranch| LeftBranch {
        host: one.host.clone(),
        repository: one.repository.clone(),
        branch: one.branch.clone(),
    };
    all.iter().map(shown).collect()
}

/// What a program says about its failure has no full stop.
fn ended(why: &str) -> String {
    let end = if why.ends_with(['.', '!', '?', '…']) {
        ""
    } else {
        "."
    };
    format!("{why}{end}")
}

pub fn sent(one: &store::SendingView, unasked: Option<&String>) -> SentPullRequest {
    let what = &one.what;
    let (state, number, problem) = match &one.state {
        store::SendingState::Sending => (SendingState::Sending, None, None),
        store::SendingState::Opened {
            number,
            as_sent,
            draft,
            by_us,
            ..
        } => {
            let changed = (!as_sent).then(|| {
                format!(
                    "Somebody changed {} there. So #{number} has something else than what you \
                     sent.",
                    what.branch
                )
            });
            let other = (what.onto.is_none() && *draft != what.draft).then(|| {
                let (was, sent) = match draft {
                    true => ("a draft", "you did not send it as one"),
                    false => ("no draft", "you sent it as one"),
                };
                format!("It was {was} when Orchard first saw it, and {sent}.")
            });
            let unasked =
                unasked.map(|why| format!("Orchard cannot ask how it stands now. {}", ended(why)));
            let theirs = (!by_us).then(|| {
                "Somebody else may have opened it, so look at it first. What you allowed counts for \
                 it only once you say that it belongs here."
                    .to_owned()
            });
            let says = changed.into_iter().chain(other).chain(theirs);
            let says: Vec<_> = says.chain(unasked).collect();
            let says = (!says.is_empty()).then(|| says.join(" "));
            (SendingState::Opened, Some(*number), says)
        }
        store::SendingState::Half { why, seen } => {
            let (there, base) = (&what.repository, &what.base);
            let has = match (one.there.branch, one.there.request) {
                (Some(false), _) if what.onto.is_some() => format!(
                    "Nothing of it is at {there}. The pull request has only what you sent before."
                ),
                (Some(true), Some(_)) if what.onto.is_some() => format!(
                    "The later commit was sent to {there}, and the pull request does not have it."
                ),
                (Some(true), None) if what.onto.is_some() => format!(
                    "The later commit was sent to {there}. Nobody knows whether the pull request \
                     has it."
                ),
                (None, _) if what.onto.is_some() => {
                    format!("Nobody knows whether the later commit arrived at {there}.")
                }
                (Some(false), Some(_)) => format!("Nothing of it is at {there}."),
                (Some(true), Some(_)) => format!(
                    "The branch was sent to {there}, and no pull request for {base} has this \
                     commit."
                ),
                (Some(true), None) => format!(
                    "The branch was sent to {there}. Nobody knows whether the pull request was \
                     opened."
                ),
                (None, Some(_)) => format!(
                    "Nobody knows whether the branch arrived at {there}. There is no pull request \
                     yet."
                ),
                (_, None) => format!("Nobody knows whether anything of it is at {there}."),
            };
            let first = ended(why);
            // The look after a try can find the same as the try.
            let news = (!seen.is_empty() && !why.contains(&**seen)).then_some(&**seen);
            let says: Vec<_> = [Some(&*first), news, Some(&*has)]
                .into_iter()
                .flatten()
                .collect();
            (SendingState::Half, None, Some(says.join(" ")))
        }
    };
    SentPullRequest {
        shown: sending(one),
        state,
        result_id: what.result.clone(),
        holds_accepted: one.accepted.is_some(),
        changed: matches!(
            &one.state,
            store::SendingState::Opened { as_sent: false, .. }
        ),
        stands: match &one.state {
            store::SendingState::Opened { stood, .. } => Some(match stood {
                store::Stood::Open => Stands::Open,
                store::Stood::Closed => Stands::Closed,
                store::Stood::Merged => Stands::Merged,
            }),
            _ => None,
        },
        address: (number.or(what.onto))
            .map(|number| super::sending::address(&what.host, &what.repository, number)),
        number: number.or(what.onto),
        onto: what.onto.is_some(),
        draft: what.draft,
        // Only who knows the whole task can tell.
        before_yes: false,
        work: what.files.clone(),
        // Only who knows the artifact types can tell.
        not_linked: false,
        artifact_id: one.artifact.clone(),
        becomes: None,
        host: what.host.clone(),
        repository: what.repository.clone(),
        base: what.base.clone(),
        branch: what.branch.clone(),
        commit: what.commit.clone(),
        title: super::sending::titled(what).clone(),
        allowed_by: one.allowed.as_ref().map(|by| by.says.clone()),
        wish: one.allowed.as_ref().and_then(|by| by.wish.clone()),
        sent_at: moment(what.at * 1000),
        let_be: one.let_be,
        left: left(&one.left),
        problem,
    }
}

/// Where the work on a phase started, or would start now.
pub fn base(view: &store::TaskView, position: usize, around: &Around) -> Option<String> {
    let known = view.phases[position].base.clone();
    known.or_else(|| {
        around
            .starts_at()
            .filter(|_| view.begins(position))
            .cloned()
    })
}

fn phase(
    view: &store::TaskView,
    position: usize,
    snapshot: Option<&packs::Snapshot>,
    around: &Around,
) -> Phase {
    let (line, full) = (&view.summary.phases[position], &view.phases[position]);
    let ask = around.limits.ask(line);
    // The steps that design changed nothing, so where they began says nothing about the work.
    let first = (0..=position).rfind(|at| view.begins(*at));
    let first = first.and_then(|first| view.phases[first].base.as_ref());
    let mut runs = full.runs.iter().map(|one| Run {
        kept: around.kept.get(&(line.id.clone(), one.generation)).cloned(),
        last_sign: (around.last_signs.get(&(line.id.clone(), one.generation)))
            .filter(|_| one.ending.is_none())
            .map(|at| moment(*at)),
        hears: (around.hears.get(&(line.id.clone(), one.generation)))
            .filter(|_| one.ending.is_none())
            .cloned(),
        ..run(one)
    });
    let base_commit = base(view, position, around);
    // As long as the change below is open, this one is on top of that and not of the base branch.
    let is_on_open = newer::below(view, position).is_some_and(|below| !below.merge_settled);
    let commit = full.save.as_ref().map(|save| &save.commit);
    let chosen: Vec<_> = (around.chosen.iter())
        .filter(|before| before.phase == line.name)
        .filter_map(|before| {
            Some(ChosenBefore {
                account_id: before.account.clone(),
                asks: asks::shown(&before.asks)?,
            })
        })
        .collect();
    Phase {
        waits_for: None,
        id: line.id.clone(),
        task_id: view.summary.id.clone(),
        name: line.name.clone(),
        purpose: full.purpose.clone(),
        proof: full.proof.clone(),
        read_only: full.read_only,
        yes: view.yes_for(position),
        designs: full.designs.then_some(true),
        review: full.review.then_some(true),
        status: status(line.status),
        blocked_by: match line.status {
            Status::Blocked(why) => Some(match why {
                Blocker::NotApproved if full.designs => "The brief is not sent yet.".into(),
                Blocker::NotApproved if view.summary.designing.is_some() => {
                    "The design is not approved yet.".into()
                }
                Blocker::NotApproved => "The brief is not approved yet.".into(),
                Blocker::PreviousPhase => {
                    let before = position.saturating_sub(1);
                    let name = &view.summary.phases[before].name;
                    format!("{name} has to be accepted first.")
                }
                // Whatever holds a phase back holds the step that the task is at.
                Blocker::OtherTask => (view.summary.plan.says.clone())
                    .unwrap_or_else(|| "It still waits for another task.".into()),
                Blocker::ReadAgain => {
                    "Another brief that this one builds on has changed. Read this one again.".into()
                }
                Blocker::MergeUnconfirmed => MERGE_UNCONFIRMED.into(),
                Blocker::ChangeBelow => {
                    let below = line.line.as_deref().and_then(|own| view.line(own));
                    let below = below.and_then(|own| view.line(own.stands_on.as_deref()?));
                    match below.and_then(|below| below.title.as_ref()) {
                        Some(title) => format!("“{title}” has to be accepted first."),
                        None => "The change that it stands on has to be accepted first.".into(),
                    }
                }
                Blocker::OtherChange => {
                    let mut works = view.summary.phases.iter();
                    let other = works.find(|phase| phase.status == Status::Working);
                    match other.and_then(|phase| view.summary.one_of_several(phase)?.title.as_ref())
                    {
                        Some(title) => format!("The agent works on “{title}” now."),
                        None => "The agent works on another change of this task now.".into(),
                    }
                }
            }),
            _ => None,
        },
        lead_accepts_if: (around.by_lead.get(&line.id))
            .map(|needs| needs.iter().map(|need| accept_need(*need)).collect()),
        starts_without: around.without.get(&line.id).map(StartsWithout::shown),
        branch: (!full.read_only && !full.runs.is_empty())
            .then(|| holder(&view.summary, position, around)),
        // A review is about its own commit, wherever the project is by now.
        base_moved: first
            .zip(around.starts_at())
            .filter(|_| view.review.is_none() && !is_on_open)
            .is_some_and(|(first, head)| base_commit.is_some() && first != head),
        base_problem: (around.head.as_ref())
            .filter(|_| view.begins(position) && base_commit.is_none())
            .and_then(|head| Some(head.as_ref().err()?.message.clone())),
        newer_base: (around.starts_at())
            .filter(|head| first != Some(head) && view.review.is_none())
            .filter(|_| newer::can_get(view, position))
            .cloned(),
        base_commit,
        went_ahead: full.went_ahead,
        goes_on: goes_on(&view.summary, &line.id).map(|one| GoesOn {
            number: one.number,
            account_id: one.account.clone(),
            holds: one.ended.is_none(),
            says: match (one.ended, &one.waiting) {
                (Some(why), _) => goes_no_more(why),
                (_, Some(why)) => why.clone(),
                _ if view.summary.plan.held => "It goes on once the project does.".into(),
                _ => format!("It goes on with {}.", around.account(&one.account)),
            },
            stuck: one
                .waiting
                .clone()
                .or_else(|| around.stuck(&line.id))
                .filter(|_| one.ended.is_none()),
        }),
        after_limit: (line.after_limit.as_ref())
            .map(|one| limits::after(one, around.stuck(&line.id))),
        asks_at: match ask {
            Some(store::AskAfterLimit::At(at)) => Some(moment(at * 1000)),
            _ => None,
        },
        limit_is_over: (ask == Some(store::AskAfterLimit::Over)).then_some(true),
        tries: tries(line),
        run: runs.next().map(|mut run| {
            if let Some(interrupt) = &mut run.interrupted
                && interrupt.goes_on
                && let Some(wait) = around.stuck.get(&line.id)
            {
                interrupt.why = Some(wait.why.clone());
                interrupt.project_limit = wait.project_limit.then_some(true);
            }
            run
        }),
        history: runs.collect(),
        save: full.save.as_ref().map(|save| Save {
            number: save.number,
            commit: save.commit.clone(),
            note: save.note.clone(),
            at: save.at.clone(),
        }),
        checks: full
            .checks
            .iter()
            .zip(commit.into_iter().cycle())
            .map(|(check, commit)| (check, commit, waits_for_room(check, commit, around)))
            .map(|(check, commit, no_room)| Check {
                name: check.name.clone(),
                state: match no_room {
                    Some(_) => CheckState::Waiting,
                    None => check_state(check.state),
                },
                commit: commit.clone(),
                attempt: check.attempt,
                started_at: (around.running.as_ref())
                    .filter(|now| check.counts && now.is(commit, &check.name, check.attempt))
                    .map(|now| now.since.clone()),
                output: no_room.cloned().or_else(|| some(&check.output)),
            })
            .collect(),
        evidence: full
            .evidence
            .iter()
            .map(|one| super::evidence::shown(one, &around.panels))
            .collect(),
        result: line.result.as_ref().map(|one| PhaseResult {
            test_it: (around.copied.as_ref())
                .filter(|_| one.decision.is_none() && !full.read_only)
                .filter(|_| full.base.as_ref() != Some(&one.commit))
                .map(|copied| copied.test_it(&one.commit)),
            steered: (one.steered.as_ref()).map(|one| steered(one, &around.products)),
            checks_first: line.checks_first.then_some(true),
            request_checks: request_checks(line).or_else(|| {
                let decision = one.decision.as_ref()?;
                let names = decision.not_run.as_deref()?;
                Some(RequestChecks {
                    says: orchard_core::request_checks::did_not_run(names, decision.by_checks),
                    passed: None,
                })
            }),
            ..result(one)
        }),
        delivery: (line.status == Status::Done && !full.read_only)
            .then(|| delivery(&view.summary, position, around)),
        // Nothing starts from a workflow that cannot be read.
        earlier: (snapshot.into_iter())
            .flat_map(|snapshot| brief::told_about(view, position, snapshot))
            .map(|(.., result)| result.id.clone())
            .collect(),
        chosen_before: Some(chosen).filter(|chosen| !chosen.is_empty()),
        waiting: (full.waiting.iter())
            .filter(|one| !(one.kind == CHECK_CHANGED && one.text == "pass"))
            .map(|one| for_owner(one, line.designs))
            .collect(),
        taken_up: (full.taken_up.iter())
            .map(|one| for_owner(one, line.designs))
            .collect(),
        part_of: full.part_of.clone(),
        shares_agent: full.shares_agent.then_some(true),
        same_agent: full.same_agent.clone().map(|one| RunOfTask {
            phase_id: one.phase,
            generation: one.generation,
            model: one.model,
        }),
        handoff_blocked: full.blocked.map(|why| blocked(why).into()),
    }
}

fn tries(phase: &store::PhaseSummary) -> Option<Tries> {
    let tries = &phase.tries;
    let next = next_try(phase);
    if tries.all.is_empty() && next.is_none() {
        return None;
    }
    let all = tries.all.iter().map(|one| Try {
        n: one.n,
        of: one.of,
        generation: one.generation,
        at: one.at.clone(),
        because: capital(&one.no.words()),
        failed: match &one.no {
            No::NoResult => vec![],
            No::Checks(failed) => {
                let failed = failed.iter().map(|one| FailedCheck {
                    name: one.name.clone(),
                    attempt: one.attempt,
                    output: one.output.clone(),
                });
                failed.collect()
            }
        },
        from: one.from.clone(),
        to: one.to.clone(),
        summary: one.summary.clone(),
    });
    Some(Tries {
        all: all.collect(),
        now: tries.open().map(|one| one.generation),
        next: next.map(|(is, says)| NextTry { is, says }),
    })
}

fn next_try(phase: &store::PhaseSummary) -> Option<(TryStep, String)> {
    let tries = &phase.tries;
    if let Some(reason) = &tries.waiting {
        return Some((TryStep::Owner, reason.clone()));
    }
    let (n, of) = (tries.used + 1, tries.allowed);
    match &tries.next {
        Next::Later => {
            if let Some(why) = phase.request_place_rest {
                return Some((TryStep::Later, why.into()));
            }
            let (why, subject) = if phase.confirming_request_checks {
                (CONFIRMING, "a check")
            } else {
                ("Its checks have not all ended.", "one")
            };
            Some((
                TryStep::Later,
                format!(
                    "{why} If {subject} fails, Orchard sends the work back by itself. \
                     That would be try {n} of {of}."
                ),
            ))
        }
        Next::Again(no) => Some((
            TryStep::Again,
            format!(
                "{}. Orchard sends the work back by itself, for try {n} of {of}.",
                capital(&no.words())
            ),
        )),
        Next::Owner(why, no) => Some((TryStep::Owner, why.words(no, of))),
        Next::Nothing => {
            let stopped = matches!(phase.status, Status::Stopped | Status::Continue);
            let one = tries.open().filter(|_| stopped)?;
            Some((
                TryStep::Interrupted,
                format!(
                    "Try {} of {} was interrupted. If you continue it, that is still the same try.",
                    one.n, one.of
                ),
            ))
        }
    }
}

fn delivery(task: &store::TaskSummary, position: usize, around: &Around) -> Delivery {
    let phase = &task.phases[position].id;
    let owed = around.owed.iter().find(|owed| owed.phase == *phase);
    let why = owed.and_then(|owed| some(&owed.problem));
    let branch = holder(task, position, around);
    let other_name = owed.filter(|_| why.is_some()).map(|owed| {
        let other = other_name(&branch_name(task, position), &owed.result);
        match other == branch {
            true => usual(task, position, around),
            false => other,
        }
    });
    Delivery {
        state: match (owed, &why) {
            (None, _) => DeliveryState::Delivered,
            (Some(_), None) => DeliveryState::Waiting,
            (Some(_), Some(_)) => DeliveryState::Failed,
        },
        branch,
        why,
        other_name,
    }
}

pub fn run(run: &store::RunView) -> Run {
    Run {
        generation: run.generation,
        account_id: run.account.clone(),
        signed_in: run.signed_in.clone(),
        agent: run.agent.and_then(orchard_core::same_agent::Agent::says),
        started_at: run.started_at.clone(),
        own_logins: run.own_logins,
        last_sign: None,
        hears: None,
        ended_at: run.ended_at.clone(),
        ending: run.ending.map(|ending| match ending {
            store::Ending::Finished => Ending::Finished,
            store::Ending::Asked => Ending::Asked,
            store::Ending::Stopped => Ending::Stopped,
            store::Ending::Failed => Ending::Failed,
            store::Ending::Lost => Ending::Lost,
        }),
        at_limit: (run.ending == Some(store::Ending::Failed) && run.limited_until.is_some())
            .then_some(true),
        detail: some(&run.detail),
        publication: run.publication,
        revision: run.revision,
        asks: asks::shown(&run.asks),
        set_aside: run.set_aside.as_ref().map(|aside| SetAside {
            reference: aside.reference.clone(),
            files: aside.files,
            goes_along: (run.edits_to == Some(store::EditsTo::Next)).then_some(true),
            taken_by: match run.edits_to {
                Some(store::EditsTo::Run(next)) => Some(next),
                _ => None,
            },
        }),
        kept: None,
        interrupted: run.interrupt.as_ref().map(interrupted),
        closing: (run.ended_at.is_some() && !run.settled).then_some(true),
        models: run.models.as_deref().map(models),
    }
}

fn interrupted(what: &store::InterruptView) -> Interrupted {
    match what {
        store::InterruptView::GoesOn => Interrupted {
            project_limit: None,
            goes_on: true,
            why: None,
        },
        store::InterruptView::Over(over, says) => Interrupted {
            project_limit: None,
            goes_on: false,
            why: Some(not_gone_on(*over, says)),
        },
    }
}

/// Why nothing goes on because of an interrupt. The page adds that the words wait.
fn not_gone_on(over: store::Over, says: &str) -> String {
    use store::Over;
    let why = match over {
        Over::Stopped => "You stopped it.",
        Over::Paused => "The project was paused.",
        Over::Dropped => "The task was dropped.",
        Over::NewDesign => "You said yes to another version.",
        Over::LeadChanged => "The Lead of the project was changed.",
        Over::Refreshed => "You refreshed the Lead.",
        Over::Changed => "What it worked from has changed.",
        Over::Overtaken => "Another run began first.",
        Over::TakenBack => "You took your words back.",
        Over::Limit => "Its account has reached its limit.",
        Over::SignedIn => "Another person is signed in to its account now, or nobody can say who.",
        Over::NotConfirmed => "It is not confirmed that it ended.",
        Over::TooLate => "It waited too long.",
        Over::Edits => "What it had not saved is not all there.",
        Over::NotSame => "The same agent could not go on.",
        Over::Refused if says.is_empty() => "Its account cannot be used now.",
        Over::Refused => says,
        Over::GoneBack => "Orchard went back to older data.",
    };
    why.into()
}

fn result(result: &store::ResultView) -> PhaseResult {
    let (tests, files): (Vec<_>, Vec<_>) = result
        .looked
        .iter()
        .flat_map(|look| &look.tests)
        .cloned()
        .partition(|name| orchard_core::touched::test_file(name));
    PhaseResult {
        id: result.id.clone(),
        commit: result.commit.clone(),
        publication: result.publication,
        revision: result.revision,
        summary: result.summary.clone(),
        gaps: result.gaps.clone(),
        at: result.at.clone(),
        decision: result.decision.as_ref().map(|decision| Decided {
            receipt: decision.receipt.clone(),
            kind: if decision.accepted {
                ResultVerdict::Accepted
            } else {
                ResultVerdict::SentBack
            },
            by: decision.by.clone(),
            at: decision.at.clone(),
            note: some(&decision.note),
            lead_said: decision.lead_said.clone(),
            by_checks: decision.by_checks.then(|| ByChecks {
                tests: tests.clone(),
            }),
            checks: decision.rested_on.as_ref().map(|then| {
                let checks = then.checks.iter();
                let checks = checks.map(|(name, state, attempt)| CheckThen {
                    name: name.clone(),
                    state: check_state(*state),
                    attempt: *attempt,
                });
                checks.collect()
            }),
            setting: (decision.rested_on.as_ref()).and_then(|then| then.setting),
            reviews: decision.rested_on.as_ref().map(|then| {
                let reviews = then.reviews.iter();
                let reviews = reviews.map(|(id, word)| ReviewThen {
                    result_id: id.clone(),
                    word: review_word(*word),
                });
                reviews.collect()
            }),
        }),
        offer: result.offer.as_ref().map(|offer| LeadOffer {
            with: match offer.with_lead {
                true => With::Lead,
                false => With::Owner,
            },
            because: some(&offer.because),
            note: some(&offer.note),
            repair: some(&offer.repair),
        }),
        checks_first: None,
        request_checks: None,
        checks_left: result
            .looked
            .as_ref()
            .and_then(|looked| looked.because.clone()),
        check_uncertain: result
            .looked
            .as_ref()
            .and_then(|one| one.uncertain.then_some(true)),
        files_incomplete: result
            .looked
            .as_ref()
            .and_then(|one| one.incomplete.then_some(true)),
        checks_touched: (!files.is_empty()).then_some(files),
        tests_touched: (!tests.is_empty()
            && !result.decision.as_ref().is_some_and(|one| one.by_checks))
        .then_some(tests),
        test_it: None,
        steered: None,
        findings: (!result.findings.is_empty())
            .then(|| result.findings.iter().map(finding).collect()),
        review: result.review.map(|word| Reviewed {
            word: review_word(word),
            generation: result.generation,
            scope: result.scope.map(review_scope),
        }),
        outside: (!result.outside.is_empty()).then(|| {
            let claims = result.outside.iter().map(|one| OutsideClaim {
                result_id: one.result.clone(),
                phase_id: one.phase.clone(),
                generation: one.generation,
                parts: one.parts.clone(),
            });
            claims.collect()
        }),
    }
}

const CONFIRMING: &str = "Orchard looks once more before it goes on.";

fn request_checks(phase: &store::PhaseSummary) -> Option<RequestChecks> {
    Some(RequestChecks {
        says: if let Some(why) = phase.request_place_rest {
            why.into()
        } else if phase.confirming_request_checks {
            format!("The checks of the pull request passed. {CONFIRMING}")
        } else {
            phase.request_checks.words()?
        },
        passed: (phase.request_checks == OfRequest::Passed).then_some(true),
    })
}

fn steered(one: &store::Steered, products: &BTreeMap<String, String>) -> Steered {
    Steered {
        word: match one.wrote {
            store::Wrote::Yes => SteeredWord::Yes,
            store::Wrote::Unknown => SteeredWord::Unknown,
        },
        products: named(&one.plugins, products),
        plugins: one.plugins.clone(),
    }
}

/// The names of these plugins' products, each once.
pub fn named(plugins: &[String], products: &BTreeMap<String, String>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for plugin in plugins {
        let known = products.get(plugin).cloned();
        let name = known.unwrap_or_else(|| of_plugin(plugin));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

pub fn became(one: &store::FindingAnswer) -> FindingBecame {
    match one.became {
        store::FindingBecame::Repaired => FindingBecame::Repaired,
        store::FindingBecame::NotFollowed => FindingBecame::NotFollowed,
        store::FindingBecame::Answered => FindingBecame::Answered,
    }
}

pub fn answered(one: AnsweredFinding) -> store::FindingAnswer {
    store::FindingAnswer {
        review: one.review,
        finding: one.finding,
        became: match one.became {
            FindingBecame::Repaired => store::FindingBecame::Repaired,
            FindingBecame::NotFollowed => store::FindingBecame::NotFollowed,
            FindingBecame::Answered => store::FindingBecame::Answered,
        },
        why: one.why.trim().into(),
    }
}

pub fn choice(one: store::FindingChoice) -> FindingChoice {
    match one {
        store::FindingChoice::Follow => FindingChoice::Follow,
        store::FindingChoice::SetAside => FindingChoice::SetAside,
        store::FindingChoice::Ask => FindingChoice::Ask,
    }
}

pub fn chosen(one: FindingChosen) -> store::FindingChosen {
    store::FindingChosen {
        finding: one.finding,
        choice: match one.choice {
            FindingChoice::Follow => store::FindingChoice::Follow,
            FindingChoice::SetAside => store::FindingChoice::SetAside,
            FindingChoice::Ask => store::FindingChoice::Ask,
        },
        words: one.words,
    }
}

fn change_review(one: &store::ChangeReview) -> ChangeReview {
    let findings = one.findings.iter().map(|one| ChangeFinding {
        found: finding(&one.found),
        chosen: one.chosen.as_ref().map(|chosen| FindingChosen {
            finding: chosen.finding,
            choice: choice(chosen.choice),
            words: chosen.words.clone(),
        }),
        answer: one.answer.as_ref().map(|(answer, commit)| ChangeAnswer {
            became: became(answer),
            why: answer.why.clone(),
            commit: commit.clone(),
        }),
    });
    ChangeReview {
        reviewer_ids: (!one.reviewers.is_empty()).then(|| one.reviewers.clone()),
        complete: (!one.reviewers.is_empty()).then_some(one.complete),
        round: one.round,
        phase_id: one.phase.clone(),
        result_id: one.result.clone(),
        commit: one.commit.clone(),
        account_id: one.by.clone(),
        generation: one.generation,
        at: one.at.clone(),
        // The store takes no review without one.
        word: one.word.map_or(ReviewWord::Findings, review_word),
        scope: review_scope(one.scope),
        outside: one.outside.clone(),
        summary: one.summary.clone(),
        gaps: one.gaps.clone(),
        findings: findings.collect(),
        made_by: one.of.clone(),
    }
}

fn design_review(one: &store::DesignReview) -> DesignReview {
    let findings = one.findings.iter();
    let findings = findings.map(|(found, answer)| DesignFinding {
        found: finding(found),
        answer: answer.as_ref().map(|(answer, revision)| FindingAnswer {
            became: became(answer),
            why: answer.why.clone(),
            revision: *revision,
        }),
    });
    DesignReview {
        result_id: one.result.clone(),
        account_id: one.by.clone(),
        at: one.at.clone(),
        // The store takes no review without one.
        word: one.word.map_or(ReviewWord::Findings, review_word),
        summary: one.summary.clone(),
        gaps: one.gaps.clone(),
        findings: findings.collect(),
    }
}

pub fn finding(one: &store::Finding) -> Finding {
    Finding {
        weight: match one.weight {
            store::Weight::Blocks => Weight::Blocks,
            store::Weight::Matters => Weight::Matters,
            store::Weight::Small => Weight::Small,
        },
        text: one.text.clone(),
        evidence: one.evidence.clone(),
        place: (one.place.as_ref()).map(|(file, line)| FoundAt {
            file: file.clone(),
            line: *line,
        }),
    }
}

/// The ID a worker and the owner see for a delivery.
pub fn message_id(delivery: i64) -> String {
    format!("m{delivery}")
}

/// The deliveries that these messages on the page are.
pub fn deliveries(shown: &[Id]) -> Option<Vec<i64>> {
    let number = |id: &Id| id.strip_prefix('m')?.parse().ok();
    shown.iter().map(number).collect()
}

const OUTDATED: &str = "Said before the current approval, or before earlier work was reopened. \
    Where it differs, the approved design counts.";
/// The same for whoever designs. Nothing is approved while they work.
const OUTDATED_FOR_DESIGN: &str = "Said before the owner accepted the current brief, or before earlier \
    work was reopened. Where it differs, that brief counts.";

/// What an agent reads. `designs`: its step does, so what it works from is the accepted brief.
pub fn message(message: &store::MessageView, designs: bool) -> Message {
    let mut text = message.text.clone();
    // Two options may have the same label.
    if !message.consequence.is_empty() {
        text += &format!("\n\nWhat it means: {}", message.consequence);
    }
    let (kind, text) = match &*message.kind {
        DECISION => (
            MessageKind::Decision,
            format!("{}\n\n{text}", message.about),
        ),
        INTERPRETATION => (
            MessageKind::Interpretation,
            format!("{}\n\n{text}", message.about),
        ),
        CHECK_CHANGED => {
            let commit = message.commit.get(..12).unwrap_or(&message.commit);
            let text = format!("{}: {text}, on commit {commit}", message.about);
            (MessageKind::Check, text)
        }
        DESIGN => (
            MessageKind::Design,
            match (designs, message.outdated) {
                (true, false) => format!(
                    "The owner accepted another brief. Yes number {text} is the current one. No design is \
                     approved by that."
                ),
                (true, true) => format!(
                    "The owner accepted another brief with yes number {text}, and a newer one since. Only \
                     the newest counts. No design is approved by that."
                ),
                (false, false) => {
                    format!(
                        "The owner approved another version. Approval {text} is the current one."
                    )
                }
                (false, true) => format!(
                    "The owner approved another version with approval {text}, and a newer one since. Only \
                     the newest counts."
                ),
            },
        ),
        QUESTION => (MessageKind::Question, text.clone()),
        _ if message.outdated => {
            let counts = if designs {
                OUTDATED_FOR_DESIGN
            } else {
                OUTDATED
            };
            (MessageKind::Note, format!("{text}\n\n{counts}"))
        }
        _ => (MessageKind::Note, text.clone()),
    };
    Message {
        receipt: None,
        id: message_id(message.id),
        kind,
        text,
        at: message.at.clone(),
        check: None,
        fate: None,
        first: None,
        outdated: None,
        has_it: None,
    }
}

/// The same for the owner's page, where a check says how it ended without a commit in front, and a note
/// has only the owner's own words, with what became of it.
fn for_owner(message: &store::MessageView, designs: bool) -> Message {
    let check = (message.kind == CHECK_CHANGED).then(|| CheckNews {
        name: message.about.clone(),
        state: check_state(store::CheckState::named(&message.text)),
        commit: message.commit.clone(),
        output: message.output.clone(),
    });
    Message {
        check,
        fate: message.fate.clone().map(fate),
        first: message.first.map(message_id),
        receipt: message.receipt.clone(),
        // The news of a yes says that itself.
        outdated: (message.outdated && message.kind != DESIGN).then_some(true),
        has_it: message.has_it.then_some(true),
        ..self::message(
            &store::MessageView {
                outdated: message.outdated && message.kind == DESIGN,
                ..message.clone()
            },
            designs,
        )
    }
}

fn review_scope(scope: Scope) -> ReviewScope {
    match scope {
        Scope::Inside => ReviewScope::Inside,
        Scope::Outside => ReviewScope::Outside,
        Scope::Unknown => ReviewScope::Unknown,
    }
}

fn review_word(word: Says) -> ReviewWord {
    match word {
        Says::Clear => ReviewWord::Clear,
        Says::Findings => ReviewWord::Findings,
    }
}

pub fn check_state(state: store::CheckState) -> CheckState {
    match state {
        store::CheckState::Waiting => CheckState::Waiting,
        store::CheckState::Running => CheckState::Running,
        store::CheckState::Pass => CheckState::Pass,
        store::CheckState::Fail => CheckState::Fail,
        store::CheckState::Cancelled => CheckState::Cancelled,
        store::CheckState::Skipped => CheckState::Skipped,
        store::CheckState::Unknown => CheckState::Unknown,
    }
}

pub fn shown_check(state: CheckState) -> store::CheckState {
    match state {
        CheckState::Waiting => store::CheckState::Waiting,
        CheckState::Running => store::CheckState::Running,
        CheckState::Pass => store::CheckState::Pass,
        CheckState::Fail => store::CheckState::Fail,
        CheckState::Cancelled => store::CheckState::Cancelled,
        CheckState::Skipped => store::CheckState::Skipped,
        CheckState::Unknown => store::CheckState::Unknown,
    }
}

const KINDS: [(HelpKind, Kind); 6] = [
    (HelpKind::Clarification, Kind::Clarification),
    (HelpKind::Decision, Kind::Decision),
    (HelpKind::Permission, Kind::Permission),
    (HelpKind::Dependency, Kind::Dependency),
    (HelpKind::Environment, Kind::Environment),
    (HelpKind::Failure, Kind::Failure),
];

pub fn asked_kind(kind: HelpKind) -> Kind {
    let found = KINDS.iter().find(|(asked, _)| *asked == kind);
    found.expect("every kind is listed").1
}

fn help_kind(kind: Kind) -> HelpKind {
    let found = KINDS.iter().find(|(_, asked)| *asked == kind);
    found.expect("every kind is listed").0
}

pub fn request(request: &store::RequestView, around: &Around) -> HelpRequest {
    let worded = &request.worded;
    // Without a chosen option, the note is what they said, and the label only stands for it.
    let said = |receipt: &store::Receipt| match receipt.response {
        None if !receipt.note.is_empty() => (receipt.note.clone(), None),
        _ => (receipt.label.clone(), some(&receipt.note)),
    };
    let consequence = |response: &String| {
        let offered = [Some(worded), request.original.as_ref()];
        let mut options = offered.into_iter().flatten().flat_map(options);
        let chosen = options.find(|option| option.response_id == *response)?;
        Some(chosen.consequence)
    };
    let answer = |receipt: &store::Receipt| Answered {
        kind: if receipt.decision {
            AnswerKind::Decision
        } else {
            AnswerKind::Interpretation
        },
        label: said(receipt).0,
        wording: receipt.wording,
        by: if receipt.decision {
            receipt.by.clone()
        } else {
            "Lead".into()
        },
        at: receipt.at.clone(),
        response_id: receipt.response.clone(),
        consequence: receipt.response.as_ref().and_then(consequence),
        note: said(receipt).1,
        basis: some(&receipt.basis),
    };
    let given = request
        .decision
        .as_ref()
        .or(request.interpretation.as_ref());
    let corrected = (request.decision.as_ref()).and(request.interpretation.as_ref());
    HelpRequest {
        id: request.id.clone(),
        task_id: request.task.clone(),
        phase_id: request.phase.clone(),
        generation: request.generation,
        state: match request.state {
            State::Open => HelpState::Open,
            State::Interpreted | State::Decided => HelpState::Answered,
            State::Closed => HelpState::Closed,
        },
        with: if request.with_lead {
            With::Lead
        } else {
            With::Owner
        },
        lead_note: request.lead_note.clone().filter(|note| !note.is_empty()),
        owner_because: request.owner_because.clone(),
        requested_scope: request.requested_scope.clone(),
        publication: request.publication,
        revision: request.revision,
        account: around.account(&request.account),
        asked_at: request.asked_at.clone(),
        answer: given.map(answer),
        corrected: corrected.map(|lead| Corrected {
            label: said(lead).0,
            at: lead.at.clone(),
            note: said(lead).1,
        }),
        closed_because: request.closed_by.map(|_| {
            "Your next yes closed it. If it still matters, the next worker asks again.".into()
        }),
        original: request.original.as_ref().map(|own| Original {
            goal: own.wording.goal.clone(),
            situation: own.wording.situation.clone(),
            ask: own.wording.ask.clone(),
            safe_default: own.wording.safe_default.clone(),
            attempts: own.wording.attempts.clone(),
            options: options(own),
            recommendation: own.wording.recommendation.clone(),
        }),
        kind: help_kind(request.kind),
        version: request.version,
        wordings: worded.number,
        goal: worded.wording.goal.clone(),
        situation: worded.wording.situation.clone(),
        ask: worded.wording.ask.clone(),
        blocking: request.blocking,
        safe_default: worded.wording.safe_default.clone(),
        attempts: worded.wording.attempts.clone(),
        options: options(worded),
        recommendation: worded.wording.recommendation.clone(),
    }
}

fn options(worded: &store::Worded) -> Vec<HelpOption> {
    let options = worded.wording.options.iter().zip(&worded.responses);
    let options = options.map(|((label, consequence), id)| HelpOption {
        response_id: id.clone(),
        label: label.clone(),
        consequence: consequence.clone(),
    });
    options.collect()
}

/// `None` if the worker's words are not in the form of the contract.
pub fn feedback(given: store::FeedbackView, around: &Around) -> Option<Feedback> {
    let said: crate::desk::SubmitFeedback = serde_json::from_str(&given.content).ok()?;
    let of_task = given.task.is_some();
    Some(Feedback {
        id: given.id,
        expected: said.expected,
        observed: said.observed,
        impact: said.impact,
        reproduction: said.reproduction,
        hypothesis: said.hypothesis,
        account: around.account(&given.account),
        at: given.at,
        task_id: given.task,
        task_title: given.task_title,
        phase_id: of_task.then_some(given.phase),
        phase_name: of_task.then_some(given.phase_name),
    })
}

/// `more` says that this is without its long texts.
pub fn step(json: &str, more: bool) -> Option<AgentStep> {
    use orchard_runner::{Does, Step, StepState};
    let step: Step = serde_json::from_str(json).ok()?;
    let state = |state| match state {
        StepState::Running => AgentStepState::Running,
        StepState::Done => AgentStepState::Done,
        StepState::Failed => AgentStepState::Failed,
    };
    let edits = step.edits.into_iter().map(|edit| AgentEdit {
        path: edit.path,
        was: edit.was,
        now: edit.now,
    });
    let plan = step.plan.into_iter().map(|todo| AgentTodo {
        text: todo.text,
        state: todo.state.map(state),
    });
    Some(AgentStep {
        id: step.id,
        does: match step.does {
            Does::Command => AgentDoes::Command,
            Does::Read => AgentDoes::Read,
            Does::Edit => AgentDoes::Edit,
            Does::Search => AgentDoes::Search,
            Does::Call => AgentDoes::Call,
            Does::Plan => AgentDoes::Plan,
            Does::Helper => AgentDoes::Helper,
            Does::Thought => AgentDoes::Thought,
            Does::Other => AgentDoes::Other,
        },
        state: state(step.state),
        within: step.within,
        background: step.background.then_some(true),
        code: step.code,
        given: step.given,
        got: step.got,
        edits: Some(edits.collect()).filter(|edits: &Vec<_>| !edits.is_empty()),
        plan: Some(plan.collect()).filter(|plan: &Vec<_>| !plan.is_empty()),
        cut: step.cut.then_some(true),
        more: more.then_some(true),
    })
}

pub fn log_line(line: store::LogLine) -> LogLine {
    LogLine {
        n: line.n,
        run: line.generation,
        at: line.at,
        kind: log_kind(line.kind),
        text: line.text,
        goes_on: line.goes_on.then_some(true),
        step: line.step.and_then(|json| step(&json, line.more)),
    }
}

fn log_kind(kind: store::LogKind) -> LogKind {
    match kind {
        store::LogKind::Said => LogKind::Said,
        store::LogKind::Ran => LogKind::Ran,
        store::LogKind::Edited => LogKind::Edited,
        store::LogKind::Orchard => LogKind::Orchard,
        store::LogKind::Room => LogKind::Room,
        store::LogKind::Problem => LogKind::Problem,
    }
}

/// How much of a step the inbox has. The log has all of it.
const STEP: usize = 200;

fn latest_step(step: &store::Step) -> LatestStep {
    let mut lines = step.text.lines().map(str::trim);
    let line = lines.find(|line| !line.is_empty()).unwrap_or_default();
    let mut text: String = line.chars().take(STEP).collect();
    if text.len() < line.len() {
        text.push('…');
    }
    LatestStep {
        kind: log_kind(step.kind),
        text,
        at: step.at.clone(),
    }
}

pub fn check_command(check: &store::ProjectCheck) -> CheckCommand {
    CheckCommand {
        name: check.name.clone(),
        command: check.command.clone(),
        loopback: check.loopback.then_some(true),
    }
}

pub fn stored_check(check: CheckCommand) -> store::ProjectCheck {
    store::ProjectCheck {
        name: check.name,
        command: check.command,
        loopback: check.loopback.unwrap_or(false),
    }
}

pub fn stored_checks(checks: Vec<CheckCommand>) -> Vec<store::ProjectCheck> {
    checks.into_iter().map(stored_check).collect()
}

/// The same whether it comes from the form or from the screen before it.
pub fn stored_how_to_try(how: HowToTry) -> store::HowToTry {
    store::HowToTry {
        command: how.command,
        opens: how.opens.trim().into(),
        note: how.note.unwrap_or_default().trim().into(),
    }
}

fn how_to_try(how: &store::HowToTry) -> HowToTry {
    HowToTry {
        command: how.command.clone(),
        opens: how.opens.clone(),
        note: Some(how.note.clone()).filter(|note| !note.is_empty()),
    }
}

fn upstream(of: &store::UpstreamView, asked: &Asked) -> Upstream {
    Upstream {
        host: of.host.clone(),
        repository: of.repository.clone(),
        branch: of.branch.clone(),
        opens: of.opens.clone(),
        read_at: asked.read_at.map(moment),
        problem: (asked.problem.as_ref())
            .map(|(_, why)| why.clone())
            .or_else(|| asked.apart.clone()),
        problem_since: asked.problem.as_ref().map(|(since, _)| moment(*since)),
    }
}

/// The store keeps the name of the icon as the page has it.
fn identity(kept: &store::Identity) -> ProjectIdentity {
    let icon = ProjectIcon::ALL.iter().copied();
    let icon = icon.zip(ICONS).find(|(_, name)| *name == kept.icon);
    ProjectIdentity {
        icon: icon.map_or(ProjectIcon::Folder, |(icon, _)| icon),
        emoji: kept.emoji.clone(),
        color: kept.color.clone(),
        key: kept.key.clone(),
    }
}

pub fn stored_identity(shown: &ProjectIdentity) -> store::Identity {
    store::Identity {
        icon: ICONS[shown.icon as usize].into(),
        emoji: shown.emoji.clone(),
        color: shown.color.clone(),
        key: shown.key.clone(),
    }
}

#[test]
fn the_page_and_the_store_mean_the_same_icon() {
    let names: Vec<_> = (ProjectIcon::ALL.iter())
        .map(|icon| serde_json::to_value(icon).unwrap())
        .collect();
    assert_eq!(names, ICONS);
}

fn project_limits(usage: &store::ProjectUsage) -> Option<ProjectLimits> {
    let limits = &usage.limits;
    if usage.ended == 0
        && limits.running.is_empty()
        && limits.tasks.is_none()
        && limits.tokens.is_none()
    {
        return None;
    }
    let readings = usage
        .readings
        .iter()
        .map(|one| RunReading {
            phase_id: one.phase.clone(),
            name: one.name.clone(),
            generation: one.generation,
            title: one.title.clone(),
            tokens: one.tokens.map(|n| n.to_string()),
        })
        .collect();
    Some(ProjectLimits {
        running: limits.running.iter().cloned().collect(),
        ended: usage.ended,
        used: limits.used.to_string(),
        readings,
        tasks: limits.tasks,
        tokens: limits.tokens,
        warning: limits.warning().map(|why| why.to_string()),
        full: limits.full().map(|why| why.to_string()),
        review: (limits.warning() == Some(orchard_core::project_limits::Wait::Unknown))
            .then_some(limits.missing),
        charge: usage.charge_micros.map(|n| {
            let amount = format!("{}.{:06}", n / 1_000_000, n % 1_000_000);
            let trimmed = amount.trim_end_matches('0');
            amount[..trimmed.len().max(amount.len() - 4)].to_string()
        }),
    })
}

pub fn project(
    project: &store::ProjectView,
    asked: &Asked,
    prepared: &Path,
    unseen: Vec<String>,
    running: Option<Now>,
) -> Project {
    let checks = |checks: &[store::ProjectCheck]| checks.iter().map(check_command).collect();
    let older = project.older.iter().map(|older| OlderChecks {
        task_id: older.task.clone(),
        title: older.title.clone(),
        checks: checks(&older.checks),
    });
    let older: Vec<_> = older.collect();
    Project {
        limits: project_limits(&project.usage),
        id: project.id.clone(),
        name: project.name.clone(),
        identity: identity(&project.identity),
        earlier_keys: project.earlier_keys.clone(),
        priority: ranked(project.ranked),
        repo: project.repo.clone(),
        git: project.git.clone(),
        base: project.base.clone(),
        upstream: project.upstream.as_ref().map(|of| upstream(of, asked)),
        checks: checks(&project.checks),
        how_to_try: project.how_to_try.as_ref().map(how_to_try),
        proposed_to_try: (project.proposed_to_try.as_ref()).map(|one| ProposedToTry {
            how_to_try: how_to_try(&one.how),
            task_id: one.task.clone(),
            title: one.title.clone(),
        }),
        prepared: prepared.to_str().map(Into::into),
        open_tasks: project.open_tasks,
        older_checks: Some(older).filter(|older| !older.is_empty()),
        paused: project.pause.now.as_ref().map(|now| Paused {
            number: project.pause.number,
            at: moment(now.at),
            by: now.by.clone(),
            goes_on: now.goes_on.clone(),
        }),
        unseen_checks: Some(unseen).filter(|unseen| !unseen.is_empty()),
        running_check: running.map(|now| RunningCheck {
            name: now.name,
            task_id: now.task.0,
            title: now.task.1,
            started_at: now.since,
        }),
        starts_from: project.starts_from(),
        agent: project.agent.as_ref().map(|agent| Agent {
            account_id: agent.account.clone(),
            asks: asks::shown(&agent.asks),
        }),
        lead: project.lead.as_ref().map(|lead| Lead {
            account_id: lead.account.clone(),
            starts_itself: lead.starts_itself,
            sign_in_notice: lead.sign_in_notice.map(str::to_owned),
            asks: asks::shown(&lead.asks),
            status: match lead.status {
                store::LeadStatus::Idle => LeadStatus::Idle,
                store::LeadStatus::Working => LeadStatus::Working,
                store::LeadStatus::Stopped => LeadStatus::Stopped,
            },
            is_ending: lead.is_ending,
            had: lead.had,
            waiting: (lead.waiting.iter())
                .map(|one| message(one, false))
                .collect(),
            run: lead.run.as_ref().map(run),
            detail: lead.skip.map(|skip| skip.words().into()),
        }),
    }
}

pub(super) fn title_of(tasks: &[store::TaskLine], id: &str) -> String {
    let task = tasks.iter().find(|task| task.id == id);
    task.map(|task| task.title.clone()).unwrap_or_default()
}

/// `tasks` has all that they can be of.
pub fn at_work(
    running: Vec<store::AtWork>,
    tasks: &[store::TaskLine],
    threads: &[store::ThreadView],
) -> Vec<RunsNow> {
    let running = running.into_iter().map(|one| {
        let thread = threads.iter().find(|thread| thread.phase == one.phase);
        let title = one.task.as_deref().map(|id| title_of(tasks, id));
        RunsNow {
            title: title.or_else(|| thread.map(|thread| thread.begins.clone())),
            phase_id: one.phase,
            generation: one.generation,
            name: thread.map_or(one.name, |_| "Thread".into()),
            project_id: one.project,
            task_id: one.task,
            thread_id: thread.map(|thread| thread.id.clone()),
            waits: None,
        }
    });
    running.collect()
}

pub fn archive_blocked(
    half_sent: Vec<store::UnfinishedRequest>,
    flags: Vec<store::WatchedFlag>,
) -> ArchiveBlocked {
    ArchiveBlocked {
        half_sent: half_sent
            .into_iter()
            .map(|one| UnfinishedRequest {
                task_id: one.task,
                title: one.title,
                shown: SendingShown {
                    id: one.id,
                    tries: one.tries,
                },
                state: if one.sending {
                    SendingState::Sending
                } else {
                    SendingState::Half
                },
            })
            .collect(),
        flags: flags
            .into_iter()
            .map(|one| WatchedFlag {
                task_id: one.task,
                title: one.title,
                id: one.id,
                artifact_id: one.artifact,
                flag: one.flag,
                revision: one.turn,
                shown: one.shown,
                share: one.share,
            })
            .collect(),
    }
}

/// `tasks` are all of the project.
pub fn archiving(now: store::Archiving, tasks: &[store::TaskLine]) -> Archiving {
    let ArchiveBlocked { half_sent, flags } = archive_blocked(now.half_sent, now.flags);
    let title = |(task_id, title)| TaskTitle { task_id, title };
    let requests = now.pull_requests.into_iter().map(|one| OpenRequest {
        url: super::reviews::link(&one.host, &one.repository, &one.number.to_string()),
        task_id: one.task,
        title: one.title,
        number: one.number,
    });
    Archiving {
        newest: now.newest,
        running: at_work(now.running, tasks, &[]),
        open_tasks: now.open_tasks,
        pull_requests: requests.collect(),
        waited_for_by: now.waited_for_by.into_iter().map(title).collect(),
        half_sent,
        flags,
    }
}

pub fn archived_project(one: store::ArchivedProject, only_here: i64) -> ArchivedProject {
    ArchivedProject {
        id: one.id,
        name: one.name,
        identity: identity(&one.identity),
        earlier_keys: one.earlier_keys,
        repo: one.repo,
        base: one.base,
        open_tasks: one.open_tasks,
        tasks: one.tasks,
        only_here,
        pause: one.pause,
        at: moment(one.at),
        by: one.by,
    }
}

/// What starts and what goes on once the owner lets it, each with the reason if that is not at once.
/// The second says of each whether it ended at a limit.
type Starting = Vec<(store::ToStart, Option<String>)>;
type GoingOn = Vec<(store::ToContinue, bool, Option<String>)>;

/// `tasks` are all of the project.
pub fn pausing(
    pause: &store::PauseView,
    running: Vec<store::AtWork>,
    starts: Starting,
    goes_on: GoingOn,
    sendings: Vec<store::SendingView>,
    tasks: &[store::TaskLine],
) -> Pausing {
    let (starts, goes_on) = then(starts, goes_on, tasks);
    Pausing {
        newest: pause.number,
        running: at_work(running, tasks, &[]),
        starts,
        goes_on,
        actions: None,
        stopped_repairs: None,
        sendings: (!sendings.is_empty()).then(|| {
            sendings
                .into_iter()
                .map(|one| SendingThen {
                    shown: sending(&one),
                    title: title_of(tasks, &one.task),
                    task_id: one.task,
                    repository: one.what.repository,
                    branch: one.what.branch,
                    onto: one.what.onto,
                })
                .collect()
        }),
    }
}

pub fn then(
    starts: Starting,
    goes_on: GoingOn,
    tasks: &[store::TaskLine],
) -> (Vec<StartsThen>, Vec<GoesOnThen>) {
    let title = |id: &str| title_of(tasks, id);
    let name = |id: &str| {
        let mut phases = tasks.iter().flat_map(|task| &task.phases);
        let phase = phases.find(|phase| phase.id == id);
        phase.map(|phase| phase.name.clone()).unwrap_or_default()
    };
    let starts = starts.into_iter().map(|(one, detail)| StartsThen {
        title: title(&one.task),
        task_id: one.task,
        name: name(&one.phase),
        phase_id: one.phase,
        account_id: one.account,
        approval: one.approval,
        at: moment(one.at),
        detail: detail.or_else(|| {
            one.after_files
                .then(|| "Starts if the files need no decision from you.".into())
        }),
    });
    let goes_on = goes_on
        .into_iter()
        .map(|(one, after_limit, detail)| GoesOnThen {
            title: title(&one.task),
            task_id: one.task,
            name: name(&one.phase),
            phase_id: one.phase,
            generation: one.generation,
            account_id: one.account,
            after_limit: after_limit.then_some(true),
            detail,
        });
    (starts.collect(), goes_on.collect())
}

pub fn model(model: orchard_runner::Model) -> OfferedModel {
    let title = Some(model.title).filter(|title| !title.is_empty() && *title != model.name);
    OfferedModel {
        name: model.name,
        title,
        stands_for: model.stands_for,
        efforts: Some(model.efforts),
        is_default: model.is_default.then_some(true),
    }
}

pub fn budget(budget: Spending) -> Budget {
    match budget {
        Spending::NotSet => Budget::NotSet,
        Spending::NoLimit => Budget::NoLimit,
        Spending::Left => Budget::Left,
        Spending::Spent => Budget::Spent,
    }
}

pub fn spending(budget: Budget) -> Spending {
    match budget {
        Budget::NotSet => Spending::NotSet,
        Budget::NoLimit => Spending::NoLimit,
        Budget::Left => Spending::Left,
        Budget::Spent => Spending::Spent,
    }
}

pub fn pace(is: pace::Is) -> PaceIs {
    match is {
        pace::Is::Under => PaceIs::Under,
        pace::Is::On => PaceIs::On,
        pace::Is::Over => PaceIs::Over,
    }
}

pub fn plan(kind: Plan) -> AccountKind {
    match kind {
        Plan::StandIn => AccountKind::StandIn,
        Plan::Codex => AccountKind::Codex,
        Plan::Antigravity => AccountKind::Antigravity,
        Plan::Claude => AccountKind::Claude,
    }
}

/// The same the other way round.
pub fn kind(shown: AccountKind) -> Plan {
    match shown {
        AccountKind::StandIn => Plan::StandIn,
        AccountKind::Codex => Plan::Codex,
        AccountKind::Antigravity => Plan::Antigravity,
        AccountKind::Claude => Plan::Claude,
    }
}

pub fn accept_need(need: Need) -> AcceptNeed {
    match need {
        Need::ChecksPassed => AcceptNeed::ChecksPassed,
        Need::IndependentReview => AcceptNeed::IndependentReview,
    }
}

fn suggested(accept: &packs::Accept) -> Option<SuggestedAccept> {
    let needs = accept.needs.iter().flatten();
    let needs = needs.map(|need| match need {
        packs::Need::ChecksPassed => AcceptNeed::ChecksPassed,
        packs::Need::IndependentReview => AcceptNeed::IndependentReview,
    });
    Some(SuggestedAccept {
        by: match accept.decides {
            packs::Decides::Owner => return None,
            packs::Decides::LeadWhenSure => SuggestedWho::LeadWhenSure,
            packs::Decides::Lead => SuggestedWho::Lead,
        },
        needs: needs.collect(),
    })
}

pub fn workflow_step(step: &packs::Step) -> WorkflowPhase {
    WorkflowPhase {
        actions: Some(super::needs_person::workflow_actions(step)),
        name: step.name.clone(),
        purpose: step.purpose.clone(),
        proof: step.proof.clone(),
        read_only: step.read_only,
        skills: step.skills.clone(),
        part_of: step.phase.clone(),
        shares_agent: step.shares_agent().then_some(true),
        parallel: step.parallel,
        designs: step.is_design().then_some(true),
        review: step.review,
        optional: (step.optional.is_some()
            || step.phase_optional.is_some()
            || step.parallel == Some(true))
        .then_some(true),
        accept: step.accept.as_ref().and_then(suggested),
    }
}

pub fn pack_from(origin: orchard_store::PackOrigin) -> PackFrom {
    use orchard_store::PackOrigin;
    match origin {
        PackOrigin::Orchard => PackFrom::Orchard,
        PackOrigin::Bundle => PackFrom::Bundle,
        PackOrigin::Folder => PackFrom::Folder,
    }
}

pub fn pack(pack: &packs::Pack, origin: orchard_store::PackOrigin, own: &packs::Pack) -> Pack {
    let skills = pack.skills.iter().map(|skill| Skill {
        name: skill.name.clone(),
        description: skill.description.clone(),
    });
    let workflows = pack.workflows.iter().map(|workflow| {
        let kept =
            brief::kept(pack, &workflow.id, own, origin).expect("the pack has its own workflows");
        flow(workflow, kept.fingerprint)
    });
    Pack {
        from: pack_from(origin),
        folder: pack.folder.display().to_string(),
        name: pack.name.clone(),
        version: pack.version.clone(),
        description: pack.description.clone(),
        skills: skills.collect(),
        workflows: workflows.collect(),
    }
}

pub(super) fn flow(workflow: &packs::Workflow, fingerprint: String) -> Workflow {
    let phases: Vec<_> = workflow.steps.iter().map(workflow_step).collect();
    Workflow {
        id: workflow.id.clone(),
        name: workflow.name.clone(),
        version: workflow.version.clone(),
        description: workflow.description.clone(),
        fingerprint,
        design_template: workflow.design_template.clone(),
        brief_template: workflow.brief_template.clone(),
        optional: optional::of(&optional::parts(workflow), &phases, &[], &[]),
        phases,
    }
}
pub fn blocked(why: Blocked) -> &'static str {
    match why {
        Blocked::Denied => "This account cannot be used now.",
        Blocked::NotStopped => {
            "Orchard has not confirmed yet that the last worker stopped. If this takes longer than \
             a minute, the end of its log says what may still run. End that, or restart your \
             computer."
        }
        Blocked::EditsNotKept => "Orchard is still keeping the last worker's unfinished edits.",
        Blocked::OtherPhaseRuns => {
            "The agent of another phase of this task may still be working, so nothing starts here \
             before that is settled. The log of that phase says why, unless you left the phase out \
             since. If nobody can prove that it has ended, you can accept that once for its account, \
             on the Agents and plans page. If its start broke off, look there for what to do about \
             that one run."
        }
        Blocked::AskOwner => "This needs your tap.",
        Blocked::Paused => "The project is paused.",
        Blocked::NeedsPerson => "You chose that starting an agent always needs a person here.",
    }
}

/// A word for a branch or a file: lowercase letters, digits and hyphens, at most `most`.
pub fn slug(text: &str, most: usize) -> String {
    let mut slug = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= most {
            break;
        }
    }
    slug.trim_end_matches('-').into()
}

/// The two parts of a phase's branch. The task's ID comes first, because titles repeat.
pub fn branch_parts(task: &store::TaskSummary, position: usize) -> (String, String) {
    // Also those that are off, or a branch would have another name once the owner switches one on.
    let number = task.phases[position].number as usize;
    let phase = phase_parts(task.steps().into_iter()).swap_remove(number - 1);
    let phase = match task.phases[position].line.as_ref() {
        Some(line) => match own_name(task, line) {
            Some(name) => format!("{name}-{phase}"),
            None => phase,
        },
        None => phase,
    };
    (task_part(&task.id, &task.title), phase)
}

fn task_part(id: &str, title: &str) -> String {
    let title = slug(title, 40);
    if title.is_empty() {
        id.into()
    } else {
        format!("{id}-{title}")
    }
}

/// Two names can look the same without their signs. Then all of them get their position too.
fn phase_parts<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut names: Vec<_> = names.map(|name| slug(name, 40)).collect();
    for name in names.iter_mut().filter(|name| name.is_empty()) {
        *name = "phase".into();
    }
    let alone = names.iter().collect::<BTreeSet<_>>().len() == names.len();
    if !alone {
        for (position, name) in (1..).zip(&mut names) {
            *name = format!("{name}-{position}");
        }
    }
    names
}

/// The phase's own branch.
pub fn branch_name(task: &store::TaskSummary, position: usize) -> String {
    let (task, phase) = branch_parts(task, position);
    format!("orchard/{task}-{phase}")
}

/// What tells the branches of this change from those of the others. The first one needs no word, because a
/// task has it before any design names its changes, and by then it can have branches.
fn own_name<'a>(task: &'a store::TaskSummary, line: &str) -> Option<&'a str> {
    let mut all = task.plan.changes.iter();
    let one = all.find(|one| one.id == line && line != format!("{}-1", task.id))?;
    one.name.as_deref()
}

/// The branch of a whole change, for its pull request.
pub fn change_branch(task: &store::TaskSummary, line: &str) -> String {
    let task_part = task_part(&task.id, &task.title);
    match own_name(task, line) {
        Some(name) => format!("orchard/{task_part}-{name}"),
        None => format!("orchard/{task_part}"),
    }
}

/// The title of a change, or that of the task if it has only this one.
pub fn change_title<'a>(task: &'a store::TaskSummary, line: &str) -> &'a str {
    let one = task.change_of_several(line);
    one.and_then(|one| one.title.as_deref())
        .unwrap_or(&task.title)
}

/// The name that the runner's `Branch::beside` makes.
pub fn other_name(branch: &str, result: &str) -> String {
    format!("{}-{result}", branch.replace('/', "-"))
}

// A successful check is history. A merge decision comes from current state, even after dismissal.
pub(super) const QUIET: &[(&str, &str)] = &[
    ("orchard/pull-request", "checks_passed"),
    ("orchard/pull-request", "checks_passed_some_skipped"),
    ("orchard/pull-request", "ready_to_merge"),
];

/// Everything that waits for the owner or goes on without them, in no order yet. Nothing about a
/// task that was dropped, but for a flag that nobody watches.
pub fn inbox(
    known: &store::InboxView,
    around: &Around,
    half_sent: &[(String, store::SendingView)],
    wishes: &[store::WishView],
    after: &BTreeMap<Id, AfterYes>,
) -> Vec<InboxItem> {
    let tasks = (known.tasks.iter()).filter(|task| task.plan.dropped.is_none());
    let mut items: Vec<_> = (tasks.clone())
        .flat_map(|task| about(task, &known.tasks, around))
        .collect();
    let dropped = (known.tasks.iter()).filter(|task| task.plan.dropped.is_some());
    items.extend(dropped.flat_map(|task| {
        let flags = around.rollouts.iter().filter(|one| one.task == task.id);
        flags.filter_map(|one| Some(flag_asks(task, one, rollouts::asks_although_dropped(one)?)))
    }));
    for one in &around.rollouts {
        let task = known.put_away.iter().find(|task| task.id == one.task);
        let detail = task.and_then(|task| {
            let names = (task.title.as_str(), task.project_name.as_str());
            let is_dropped = task.plan.dropped.is_some();
            rollouts::asks_although_put_away(one, &around.outside, names, is_dropped)
        });
        items.extend(
            task.zip(detail)
                .map(|(task, detail)| flag_asks(task, one, detail)),
        );
    }
    // What they looked at stands with its task.
    items.retain(|item| {
        let request = item.request_id.as_ref();
        item.kind != InboxKind::LeadAnswered
            || request.is_none_or(|request| !known.looked_at.contains(request))
    });
    for item in items
        .iter_mut()
        .filter(|item| item.kind == InboxKind::Working)
    {
        let phase = item.phase_id.as_ref();
        item.step = phase
            .and_then(|phase| known.steps.get(phase))
            .map(latest_step);
    }
    for given in around.owed.iter().filter(|given| !given.problem.is_empty()) {
        let Some(task) = tasks.clone().find(|task| task.id == given.task) else {
            continue;
        };
        let phase = task.phases.iter().find(|phase| phase.id == given.phase);
        items.push(InboxItem {
            id: format!("{}:branch", given.result),
            section: Section::NeedsYou,
            kind: InboxKind::Branch,
            detail: given.problem.clone(),
            phase_id: Some(given.phase.clone()),
            at: phase
                .and_then(accepted_at)
                .unwrap_or(&task.updated_at)
                .into(),
            ..item_of(task, phase.and_then(|phase| phase.line.as_ref()))
        });
    }
    for (id, one) in half_sent {
        let task = tasks.clone().find(|task| task.id == *id);
        let Some(task) = task.filter(|task| may_go_on(task, &one.line)) else {
            continue;
        };
        items.push(InboxItem {
            // Another try that ends like this one is news.
            id: format!("{}:{}", one.id, one.tries),
            section: Section::NeedsYou,
            kind: InboxKind::PullRequest,
            detail: sent(one, None).problem.unwrap_or_default(),
            at: moment(one.what.at * 1000),
            ..item_of(task, Some(&one.line))
        });
    }
    for wish in wishes {
        let task = tasks.clone().find(|task| task.id == wish.task);
        let Some(task) = task.filter(|task| may_go_on(task, &wish.line)) else {
            continue;
        };
        items.push(InboxItem {
            id: wish.id.clone(),
            section: Section::NeedsYou,
            kind: InboxKind::Wish,
            detail: wish.problem.clone(),
            why: some(&wish.why),
            at: moment(wish.at),
            ..item_of(task, Some(&wish.line))
        });
    }
    let changes = tasks.flat_map(|task| task.plan.changes.iter().map(move |one| (task, &one.id)));
    for (task, change) in changes {
        let Some(after) = (after.get(change)).filter(|_| may_need_answer(task, change)) else {
            continue;
        };
        let base = item_of(task, Some(change));
        // One line for each decision. What stopped halfway or was asked for says more.
        let asks = |item: &InboxItem| {
            use InboxKind::{Branch, PullRequest, Wish};
            (&item.task_id, &item.change_id) == (&task.id, &base.change_id)
                && matches!(item.kind, Branch | PullRequest | Wish)
        };
        if items.iter().any(asks) {
            continue;
        }
        let at = task.steps_of(change).rev().find_map(accepted_at);
        let of = base.change_id.as_ref().unwrap_or(&task.id);
        let new = |id: &str, section, kind, detail: &str| InboxItem {
            id: format!("{of}:{id}"),
            section,
            kind,
            detail: detail.into(),
            at: at.unwrap_or(&task.updated_at).into(),
            ..base.clone()
        };
        items.push(match after {
            AfterYes::Opens => new(
                "to-open",
                Section::NeedsYou,
                InboxKind::ToOpen,
                &format!(
                    "It is {}. Its pull request waits for you to open it.",
                    accepted(&without_of(task, change))
                ),
            ),
            AfterYes::Adds => new(
                "to-open",
                Section::NeedsYou,
                InboxKind::ToOpen,
                "What you accepted last is not in its pull request yet.",
            ),
            AfterYes::Merge(number) => new(
                "to-merge",
                Section::NeedsYou,
                InboxKind::ToMerge,
                &format!("Pull request #{number} is ready for you to merge."),
            ),
            AfterYes::Settles { number, base } => new(
                "to-settle",
                Section::NeedsYou,
                InboxKind::ToSettle,
                &format!(
                    "#{number} was merged at GitHub, but Orchard does not find this work in {base}. \
                     Say whether it is in."
                ),
            ),
            AfterYes::Rests => new(
                "rests",
                Section::Waiting,
                InboxKind::Waiting,
                "It is accepted and not merged, and nobody works on it.",
            ),
            AfterYes::GoesOn => continue,
        });
    }
    items
}

/// What comes after the owner accepted all of a task, until it is merged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AfterYes {
    /// Only the owner's tap opens its pull request.
    Opens,
    /// It is open without what was accepted since, and only their tap adds that.
    Adds,
    /// The pull request has the latest work and waits for the owner to merge it.
    Merge(i64),
    /// Somebody is at it, here or at GitHub.
    GoesOn,
    /// GitHub says that it is merged and Orchard does not find it, so only the owner can say whether
    /// this work is in. `base` is the branch, or words for it.
    Settles { number: i64, base: String },
    /// The owner said no to a pull request or that it is not merged, or there is no place for one.
    Rests,
}

/// What is known about the way of accepted work to the project's branch.
#[derive(Clone, Copy, Debug, Default)]
pub struct Way {
    pub owner_merges: bool,
    /// A confirmed pull request opened outside Orchard has no sending record.
    pub linked_merge: Option<i64>,
    /// The project names a place for pull requests.
    pub has_place: bool,
    pub said_no: bool,
    /// A right of the owner opens it without a tap, or their tap is just being written down.
    pub opens_itself: bool,
    /// A pull request that Orchard did not open is open, see [`is_open_for`].
    pub has_other: bool,
    /// The owner said that what they accepted last is not merged.
    pub not_merged: bool,
    /// Orchard looked for the work itself since GitHub said that it is merged.
    pub looked: bool,
}

/// Whether this pull request takes the task further: the owner knows that it belongs there, and it was
/// open when somebody last read it. Any agent can link one, and that must not silence what asks.
pub fn is_open_for(task: &str, one: &store::ArtifactView) -> bool {
    use orchard_core::artifact::Value;
    let open = |value: &Value| matches!(value, Value::Text(is) if is == "open");
    let state = one.fields.get("state");
    !one.gone
        && state.is_some_and(open)
        && (one.links.iter()).any(|link| link.confirmed && link.task == task)
}

/// What was sent last for a task.
#[derive(Clone, Copy, Debug)]
pub struct LastSent<'a> {
    pub state: &'a store::SendingState,
    pub base: &'a str,
    /// It has what was accepted last.
    pub newest: bool,
    /// See [`store::SendingView::let_be`].
    pub let_be: bool,
}

pub fn after_yes(sent: Option<LastSent<'_>>, way: Way) -> AfterYes {
    match (own_request(sent, way), way.linked_merge) {
        (AfterYes::GoesOn | AfterYes::Rests, Some(number)) => AfterYes::Merge(number),
        (own, _) => own,
    }
}

fn own_request(sent: Option<LastSent<'_>>, way: Way) -> AfterYes {
    use store::{SendingState, Stood};
    if way.opens_itself {
        return AfterYes::GoesOn;
    }
    let rests = match way.has_other {
        true => AfterYes::GoesOn,
        false => AfterYes::Rests,
    };
    let opens = match way.has_place && !way.said_no && !way.has_other {
        true => AfterYes::Opens,
        false => rests.clone(),
    };
    let Some(sent) = sent else {
        return opens;
    };
    match sent.state {
        SendingState::Sending => AfterYes::GoesOn,
        SendingState::Opened {
            stood: Stood::Open,
            number,
            ..
        } => match sent.newest {
            true if way.owner_merges => AfterYes::Merge(*number),
            true => AfterYes::GoesOn,
            false => AfterYes::Adds,
        },
        SendingState::Opened { .. } if !sent.newest => opens,
        SendingState::Opened {
            stood: Stood::Merged,
            number,
            ..
        } if !way.not_merged => match way.looked {
            // It says so before Orchard read the branch, and mostly the work is there.
            false => AfterYes::GoesOn,
            true => AfterYes::Settles {
                number: *number,
                base: sent.base.into(),
            },
        },
        SendingState::Opened { .. } => rests,
        // Before the owner left it as it is, it asks for itself.
        SendingState::Half { .. } if sent.let_be => rests,
        SendingState::Half { .. } => AfterYes::GoesOn,
    }
}

/// Something that would ask the owner.
enum Asks<'a> {
    Task(&'a store::TaskSummary, InboxKind),
    /// It belongs to no task.
    Project(&'a str),
}

/// The only place that says whether something may ask now. Needs you, its number, the notifications
/// and the mark beside the project all show what is left after this, so they count alike.
fn may_ask(what: Asks, paused: &[String]) -> bool {
    match what {
        // Half of it is outside of this computer already, or people have it.
        Asks::Task(_, InboxKind::PullRequest | InboxKind::Rollout) => true,
        Asks::Task(task, _) => !task.plan.held,
        Asks::Project(project) => !paused.iter().any(|id| id == project),
    }
}

/// What waits for the owner beside the tasks and initiatives.
pub struct More {
    /// Each project, and since when its message waits.
    pub leads: Vec<(Id, String)>,
    pub proposals: Vec<store::OpenList>,
    pub drafts: Vec<store::DraftView>,
    pub left_runs: usize,
    pub threads: Vec<store::ThreadView>,
    /// The artifact types that stand still until the owner agreed again.
    pub kinds: Vec<Id>,
}

/// Everything that needs the owner. What a paused project would ask is only counted.
pub fn needs(known: &store::InboxView, mut items: Vec<InboxItem>, mut more: More) -> Inbox {
    let mut waits: BTreeMap<Id, WaitsThere> = BTreeMap::new();
    let mut waits_in = |project: &str, questions: Option<i64>| {
        let there = waits.entry(project.into()).or_insert_with(|| WaitsThere {
            project_id: project.into(),
            questions: 0,
            others: 0,
        });
        match questions {
            Some(questions) => there.questions += questions,
            None => there.others += 1,
        }
    };
    let mut may = |project: &str| {
        let may = may_ask(Asks::Project(project), &known.paused);
        if !may {
            waits_in(project, None);
        }
        may
    };
    let asking: Vec<_> = (known.asking.iter())
        .filter(|one| may(&one.project))
        .collect();
    more.leads.retain(|(project, _)| may(project));
    more.proposals.retain(|one| may(&one.project));
    more.drafts.retain(|draft| may(&draft.project));
    for item in &mut items {
        let task = known.tasks.iter().find(|task| task.id == item.task_id);
        let Some(task) = task.filter(|_| item.section == Section::NeedsYou) else {
            continue;
        };
        if !may_ask(Asks::Task(task, item.kind), &known.paused) {
            item.section = Section::Paused;
            let question = item.kind == InboxKind::Question;
            waits_in(&task.project, question.then(|| item.questions.unwrap_or(1)));
        }
    }
    let weights = Turns::of(known);
    // Two of the same weight keep an order that is the same at each look.
    items.sort_by(|a, b| {
        let [one, other] = [a, b].map(|item| weights.of_item(item));
        (known.sorted.compare(one, other)).then_with(|| a.id.cmp(&b.id))
    });
    Inbox {
        lines: lines(known, &weights, &items, &asking, &more),
        sorted: sorted(known.sorted),
        items,
        asks: asking.iter().map(|one| one.id.clone()).collect(),
        left_runs: count(more.left_runs),
        kinds: more.kinds,
        leads: more.leads.into_iter().map(|(project, _)| project).collect(),
        proposals: (more.proposals.into_iter())
            .map(|one| ListWaits {
                project_id: one.project,
                message: one.message,
            })
            .collect(),
        threads: more.threads.into_iter().map(|one| one.id).collect(),
        drafts: more.drafts.iter().map(|draft| draft.number).collect(),
        paused: waits.into_values().collect(),
        earlier: None,
    }
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// What the place of each item in the list rests on.
struct Turns<'a> {
    held_up: BTreeMap<&'a str, usize>,
    tasks: BTreeMap<&'a str, priority::Priority>,
}

impl<'a> Turns<'a> {
    /// A task that is done or dropped holds up nothing, and neither does a point that is reached.
    fn of(known: &'a store::InboxView) -> Self {
        let open = known.tasks.iter();
        let open = open.filter(|task| matches!(task.plan.stage, Stage::Open | Stage::OnItsWay));
        let waits = open.flat_map(|task| {
            let waits = task.plan.waits.iter();
            waits
                .filter(|one| one.reads != Reading::Reached)
                .map(|one| (&*task.id, &*one.wait.on))
        });
        let tasks = known.tasks.iter();
        Self {
            held_up: held_up(waits),
            tasks: tasks
                .map(|task| (&*task.id, task.ranked.priority))
                .collect(),
        }
    }

    fn of_item<'b>(&self, item: &'b InboxItem) -> Turn<'b> {
        let task = &*item.task_id;
        Turn {
            holds_up: self.held_up.get(task).copied().unwrap_or(0),
            priority: self.tasks.get(task).copied().unwrap_or_default(),
            since: Some(&item.at),
        }
    }
}

/// Everything that needs the owner and is not held by a pause, in the order that they chose.
fn lines(
    known: &store::InboxView,
    weights: &Turns<'_>,
    items: &[InboxItem],
    asking: &[&store::AskingInitiative],
    more: &More,
) -> Vec<InboxLine> {
    let line = |of, id: &str, weight: Turn<'_>| InboxLine {
        of,
        id: id.into(),
        priority: priority(weight.priority),
        holds_up: count(weight.holds_up),
        message: None,
        since: weight.since.map(Into::into),
    };
    let in_project = |project: &str| Turn {
        priority: known
            .projects
            .get(project)
            .copied()
            .unwrap_or_default()
            .priority,
        ..Turn::default()
    };
    let mut lines = Vec::new();
    for item in items
        .iter()
        .filter(|item| item.section == Section::NeedsYou)
    {
        lines.push(line(LineOf::Item, &item.id, weights.of_item(item)));
    }
    for one in asking {
        let since = one.since.map(moment);
        let weight = Turn {
            priority: one.ranked.priority,
            since: since.as_deref(),
            ..Turn::default()
        };
        lines.push(line(LineOf::Initiative, &one.id, weight));
    }
    for one in &more.proposals {
        let weight = Turn {
            since: Some(&one.at),
            ..in_project(&one.project)
        };
        lines.push(InboxLine {
            message: one.message,
            ..line(LineOf::List, &one.project, weight)
        });
    }
    for (project, since) in &more.leads {
        let weight = Turn {
            since: Some(since),
            ..in_project(project)
        };
        lines.push(line(LineOf::Lead, project, weight));
    }
    for draft in &more.drafts {
        let weight = Turn {
            since: Some(&draft.at),
            ..in_project(&draft.project)
        };
        lines.push(line(LineOf::Draft, &draft.number.to_string(), weight));
    }
    for one in &more.threads {
        let weight = Turn {
            since: one.waits.as_deref(),
            ..Turn::default()
        };
        lines.push(line(LineOf::Thread, &one.id, weight));
    }
    lines.sort_by(|a, b| {
        let [one, other] = [a, b].map(|line| Turn {
            holds_up: usize::try_from(line.holds_up).unwrap_or(0),
            priority: by_priority(line.priority),
            since: line.since.as_deref(),
        });
        known.sorted.compare(one, other)
    });
    lines
}

/// A merge with another head can still need an answer about the work the owner accepted.
pub fn may_need_answer(task: &store::TaskSummary, change: &str) -> bool {
    may_go_on(task, change)
        || !matches!(task.plan.stage, Stage::Done | Stage::Dropped)
            && task
                .plan
                .changes
                .iter()
                .any(|one| one.id == change && one.needs_settling)
}

/// All of this change is accepted, and nobody saw it merged. Otherwise there is nothing to send any more.
pub fn may_go_on(task: &store::TaskSummary, change: &str) -> bool {
    !matches!(task.plan.stage, Stage::Done | Stage::Dropped)
        && task
            .plan
            .changes
            .iter()
            .any(|one| one.id == change && one.result.is_some() && !one.is_merged)
}

/// How much of it waits for the owner, and since when. Once the task is over, nothing is left to
/// decide about what happens outside, except for failures and rollbacks.
fn asks_for(news: &store::ForOwner, stage: Stage) -> Option<(i64, i64)> {
    match stage {
        Stage::Done | Stage::Dropped => news.after_task,
        Stage::Open | Stage::OnItsWay => Some((news.many, news.since)),
    }
}

/// The name of a step. Each change of a task has the same ones, so with several it says whose it is.
pub fn step_name(task: &store::TaskSummary, phase: &store::PhaseSummary) -> String {
    let one = task.one_of_several(phase);
    match one.and_then(|one| one.title.as_ref()) {
        Some(title) => format!("{} of “{title}”", phase.name),
        None => phase.name.clone(),
    }
}

/// About one change of a task. It names that one only if there are more.
fn item_of(task: &store::TaskSummary, change: Option<&String>) -> InboxItem {
    let one = change.and_then(|change| task.change_of_several(change));
    let title = one.and_then(|one| one.title.as_ref());
    InboxItem {
        change_id: one.map(|one| one.id.clone()),
        title: match title {
            Some(title) => format!("{title}: {}", task.title),
            None => task.title.clone(),
        },
        ..item(task)
    }
}

pub(super) fn item(task: &store::TaskSummary) -> InboxItem {
    InboxItem {
        id: task.id.clone(),
        section: Section::Settled,
        kind: InboxKind::Done,
        title: task.title.clone(),
        detail: String::new(),
        task_id: task.id.clone(),
        project: task.project_name.clone(),
        at: task.updated_at.clone(),
        phase_id: None,
        request_id: None,
        artifact_id: None,
        action_id: None,
        change_id: None,
        questions: None,
        unreviewed: None,
        why: None,
        step: None,
        is_design: None,
    }
}

/// Whether the owner wrote the newest design themselves, and nobody told its agent anything since. Then
/// nobody waits for that agent, however it stands.
fn does_without(task: &store::TaskSummary, phase: &store::PhaseSummary) -> bool {
    let written = task.designing.as_ref().and_then(store::Designing::current);
    let by_owner = written.filter(|(_, one)| one.wrote.is_none());
    let interrupt = phase.run.as_ref().and_then(|run| run.interrupt.as_ref());
    let goes_on = interrupt == Some(&store::InterruptView::GoesOn) || is_about_to(task, &phase.id);
    phase.designs
        && by_owner.is_some_and(|(_, one)| {
            rests(phase.status, goes_on, phase.told_last.as_deref(), &one.at)
        })
}

/// `goes_on`: it starts by itself in a moment, so nobody is asked anyway, or has to know why it cannot.
fn rests(status: Status, goes_on: bool, told: Option<&str>, written: &str) -> bool {
    let waits = matches!(status, Status::Ready | Status::Continue | Status::Stopped);
    waits && !goes_on && told.is_none_or(|told| told < written)
}

/// The two yeses of a task in which an agent designs, each only while it is the owner's turn.
fn about_design(task: &store::TaskSummary, now: &store::Designing) -> Vec<InboxItem> {
    let mut items = Vec::new();
    let approved = task.publication.as_ref().map(|one| one.revision);
    let accepted = now.accepted.as_ref();
    let has_yes = accepted.is_some_and(|yes| yes.revision == now.brief);
    if approved.is_none() && !has_yes {
        let brief = now.brief;
        let newest = task.revision == brief;
        items.push(InboxItem {
            id: format!("{}:brief", task.id),
            section: Section::NeedsYou,
            kind: InboxKind::AcceptBrief,
            detail: match accepted {
                None => {
                    format!("Brief r{brief} is ready to read. No agent designs before you send it.")
                }
                Some(old) => {
                    format!(
                        "Brief r{brief} is not sent. The design follows r{}.",
                        old.revision
                    )
                }
            },
            at: if newest {
                task.revised_at.clone()
            } else {
                task.updated_at.clone()
            },
            ..item(task)
        });
    }
    let steps = task.phases.iter().filter(|phase| phase.designs);
    let all_done = steps.clone().all(|phase| phase.status == Status::Done);
    let Some((n, newest)) = now.current() else {
        return items;
    };
    // While its agent or a reviewer is still at it, there is nothing to decide. What the owner wrote
    // needs neither.
    let can_wait = task.review_again().is_some();
    let unreviewed = match task.is_unreviewed() {
        true => Some(Unreviewed::Changed),
        false => task.needs_review().map(|_| Unreviewed::Never),
    };
    if approved == Some(newest.revision) || !(all_done || can_wait || newest.wrote.is_none()) {
        return items;
    }
    items.push(InboxItem {
        id: format!("{}:design", task.id),
        section: Section::NeedsYou,
        kind: InboxKind::ApproveDesign,
        unreviewed,
        is_design: Some(true),
        detail: match approved {
            None if unreviewed == Some(Unreviewed::Changed) => format!(
                "Design v{n} is ready to read. It changed since its review. Nothing is built before you \
                 approve it."
            ),
            None if unreviewed == Some(Unreviewed::Never) => format!(
                "Design v{n} is ready to read. No review of it is complete. Nothing is built before you \
                 approve it."
            ),
            None => {
                format!("Design v{n} is ready to read. Nothing is built before you approve it.")
            }
            Some(old) => match now.versions.iter().position(|one| one.revision == old) {
                Some(before) => format!(
                    "Design v{n} is not approved. Work continues on v{}.",
                    before + 1
                ),
                None => format!("Design v{n} is not approved."),
            },
        },
        at: newest.at.clone(),
        ..item(task)
    });
    items
}

fn flag_asks(task: &store::TaskSummary, one: &store::RolloutView, detail: String) -> InboxItem {
    InboxItem {
        id: format!("{}:rollout:{}", task.id, one.id),
        section: Section::NeedsYou,
        kind: InboxKind::Rollout,
        title: match (one.flag_title == task.title, one.unwatched) {
            (true, false) => "Its flag stands still".into(),
            (false, false) => format!("The flag {} stands still", one.flag_title),
            (true, true) => "Nobody watches its flag".into(),
            (false, true) => format!("Nobody watches the flag {}", one.flag_title),
        },
        detail,
        at: moment(match &one.ended {
            Some((.., ended)) => *ended,
            None => one.stands.as_ref().map_or(one.set_at, |(_, since)| *since),
        }),
        ..item(task)
    }
}

fn flag_ends(task: &store::TaskSummary, one: &EndAsks) -> InboxItem {
    let title = super::flag_ends::named_flag(&one.rollout);
    let ended = one.rollout.ended.as_ref();
    InboxItem {
        title: format!("The end of the flag {title} waits for you"),
        at: moment(ended.map_or(one.rollout.set_at, |(.., at)| *at)),
        ..flag_asks(task, &one.rollout, one.detail.clone())
    }
}

fn about(task: &store::TaskSummary, all: &[store::TaskSummary], around: &Around) -> Vec<InboxItem> {
    let approved = task.publication.as_ref().map(|p| p.revision);
    let mut items = Vec::new();
    if let Some(now) = &task.designing {
        items.extend(about_design(task, now));
    } else if approved != Some(task.revision) {
        items.push(InboxItem {
            id: format!("{}:design", task.id),
            section: Section::NeedsYou,
            kind: InboxKind::ApproveDesign,
            detail: match approved {
                None => format!(
                    "r{} is ready to read. No work can start before you approve it.",
                    task.revision
                ),
                Some(old) => format!(
                    "r{} is not approved. Work continues on r{old}.",
                    task.revision
                ),
            },
            at: task.revised_at.clone(),
            ..item(task)
        });
    }
    for position in 0..task.phases.len() {
        items.extend(phase_item(task, position, all, around));
    }
    let mut moves = rollouts::own_actions(&around.rollouts);
    let ends = around.ends.iter().filter(|one| one.rollout.task == task.id);
    moves.extend(ends.clone().filter_map(|one| one.own_action.as_deref()));
    let mine = |one: &&store::ActionView| {
        one.for_task.as_ref() == Some(&task.id) && !moves.contains(&*one.id)
    };
    for one in around.actions.iter().filter(mine) {
        // The row names the task too, and often both are called the same.
        let same = one.of == task.title;
        let title = &one.words.title;
        items.push(InboxItem {
            id: format!("{}:action:{}", task.id, one.id),
            section: Section::NeedsYou,
            kind: InboxKind::Action,
            title: if same { title } else { &one.of }.clone(),
            detail: match one.state {
                _ if one.merge_stopped => {
                    "Merge not sent. The program stopped three times. You can try again.".into()
                }
                store::ActionState::Unsure if same => "Nobody knows whether this happened.".into(),
                store::ActionState::Unsure => {
                    format!("Nobody knows whether this happened: {title}")
                }
                store::ActionState::Asked
                | store::ActionState::Refused
                | store::ActionState::DidNot => {
                    use orchard_core::request::{State, Why};
                    let request = one.request.as_ref();
                    let is = request.and_then(|request| request.state);
                    let why = request.and_then(|request| request.why);
                    let what = if same {
                        "This"
                    } else {
                        &format!("“{title}”")
                    };
                    match (is, why) {
                        (Some(State::Failed), _) => {
                            format!("{what} failed, and there is no try left.")
                        }
                        (_, Some(Why::Unknown)) => {
                            format!("{what} was asked for, and nobody can tell what became of it.")
                        }
                        _ => format!("{what} was asked for, and nobody answered in time."),
                    }
                }
                _ if same => "This waits for your yes.".into(),
                _ => format!("{title}?"),
            },
            why: one
                .why
                .clone()
                .filter(|_| one.state == store::ActionState::Asks),
            artifact_id: Some(one.artifact.clone()),
            action_id: Some(one.id.clone()),
            at: moment(one.ended_at.unwrap_or(one.at)),
            ..item(task)
        });
    }
    for one in around.rollouts.iter().filter(|one| one.task == task.id) {
        items.extend(
            rollouts::asks_owner(one, &around.outside).map(|detail| flag_asks(task, one, detail)),
        );
    }
    items.extend(ends.filter(|one| one.asks).map(|one| flag_ends(task, one)));
    for news in around.news.iter().filter(|news| news.task == task.id) {
        let Some((many, since)) = asks_for(news, task.plan.stage) else {
            continue;
        };
        items.push(InboxItem {
            id: format!("{}:news:{}", task.id, news.artifact),
            section: Section::NeedsYou,
            kind: InboxKind::News,
            title: match news.title == task.title {
                true => "News from outside".into(),
                false => format!("News about {}", news.title),
            },
            detail: match many {
                1 => "One piece of news waits for you.".into(),
                many => format!("{many} pieces of news wait for you."),
            },
            artifact_id: Some(news.artifact.clone()),
            at: moment(since),
            ..item(task)
        });
    }
    let lead = task
        .requests
        .iter()
        .filter(|r| r.state == State::Interpreted);
    items.extend(lead.filter_map(|request| {
        let answer = request.interpretation.as_ref()?;
        Some(InboxItem {
            id: format!("{}:answered", request.id),
            kind: InboxKind::LeadAnswered,
            title: request.worded.wording.ask.clone(),
            detail: match &answer.response {
                None if !answer.note.is_empty() => answer.note.clone(),
                _ => answer.label.clone(),
            },
            phase_id: Some(request.phase.clone()),
            request_id: Some(request.id.clone()),
            at: answer.at.clone(),
            ..item(task)
        })
    }));
    if let Some((_, why)) = task.missed_replies.last_key_value() {
        items.push(InboxItem {
            detail: why.clone(),
            ..item(task)
        });
    } else if matches!(task.plan.stage, Stage::OnItsWay | Stage::Done) {
        let without = without(task);
        items.push(InboxItem {
            detail: if without.is_empty() {
                "Every phase is accepted.".into()
            } else {
                format!("It is {}.", accepted(&without))
            },
            ..item(task)
        });
    }
    items
}

fn accepted_at(phase: &store::PhaseSummary) -> Option<&str> {
    let decision = phase.result.as_ref()?.decision.as_ref()?;
    decision.accepted.then_some(&*decision.at)
}

/// When a task came to this point, as far as something says that.
fn reached_at(task: &store::TaskSummary, point: Reached) -> Option<String> {
    let approved = task.publication.as_ref().map(|one| one.at.clone());
    let accepted = task.phases.iter().rev().find_map(accepted_at);
    let words = task.plan.words.iter();
    let words = words.filter(|word| word.reached && word.point <= point);
    [
        approved,
        accepted
            .filter(|_| point >= Reached::Accepted)
            .map(Into::into),
        words.map(|word| moment(word.at)).max(),
    ]
    .into_iter()
    .max()
    .flatten()
}

/// Since when it can start: the last of what it waited for. The task itself changes more often.
fn ready_since(
    task: &store::TaskSummary,
    position: usize,
    all: &[store::TaskSummary],
) -> Option<String> {
    let before = task.phases[..position].iter().rev().find_map(accepted_at);
    let waits = task.plan.waits.iter().filter_map(|one| {
        let other = all.iter().find(|other| other.id == one.wait.on)?;
        reached_at(other, one.wait.until)
    });
    let yes = match (&task.designing, task.phases[position].designs) {
        (Some(now), true) => now.accepted.as_ref().map(|one| one.at.clone()),
        _ => task.publication.as_ref().map(|one| one.at.clone()),
    };
    waits.chain(yes).chain(before.map(Into::into)).max()
}

/// What the owner's answer lets go on, if nothing started since.
fn goes_on<'a>(task: &'a store::TaskSummary, phase: &str) -> Option<&'a store::GoesOnView> {
    let mut all = task.plan.goes_on.iter();
    all.find(|(id, _)| id == phase).map(|(_, one)| one)
}

fn goes_no_more(why: Ended) -> String {
    format!(
        "It does not go on by itself any more, because {}.",
        why.words()
    )
}

fn goes_on_after_limit(task: &store::TaskSummary, phase: &str) -> bool {
    let after = task.phases.iter().find(|one| one.id == phase);
    let after = after.and_then(|one| one.after_limit.as_ref());
    after.is_some_and(|one| matches!(one.next, NextAfterLimit::GoesOn(_)))
}

/// What a phase waits for that goes on after a limit, or what the owner does there.
fn after_limit(one: &store::AfterLimitView, held: bool, around: &Around) -> String {
    let name = around.account(&one.account);
    match (one.next, one.step) {
        (NextAfterLimit::Asks(why), _) => limits::why_asks(why),
        (NextAfterLimit::Taps, _) => match &one.needs {
            Some(needs) => needs.says(),
            None => format!("{name}, your backup, waits for your tap."),
        },
        (NextAfterLimit::GoesOn(_), _) if held => {
            format!("It goes on by itself with {name}, once the project goes on.")
        }
        (NextAfterLimit::GoesOn(_), After::Reset) => {
            format!("It goes on by itself when the limit of {name} resets.")
        }
        (NextAfterLimit::GoesOn(_), After::Lighter | After::Backup) => {
            format!("It goes on by itself with {name}.")
        }
    }
}

/// Whether the owner said already that this phase starts or goes on by itself.
fn is_about_to(task: &store::TaskSummary, phase: &Id) -> bool {
    let holds = |ended: Option<Ended>| ended.is_none();
    let mut phases = task.phases.iter();
    let goes_back = phases.any(|one| one.id == *phase && one.tries.is_due());
    if goes_back || goes_on_after_limit(task, phase) {
        return true;
    }
    goes_on(task, phase).is_some_and(|one| holds(one.ended))
        || (task.plan.starts.as_ref())
            .is_some_and(|one| holds(one.ended) && one.phases.contains(phase))
}

pub(super) fn reached_limit(name: &str) -> String {
    format!("{name} has reached its limit for now.")
}

fn phase_item(
    task: &store::TaskSummary,
    position: usize,
    all: &[store::TaskSummary],
    around: &Around,
) -> Option<InboxItem> {
    let phase = &task.phases[position];
    // The yes to the design waits instead, and says so.
    let review_waits = (task.review_again()).is_some_and(|review| review.id == phase.id);
    if review_waits || does_without(task, phase) {
        return None;
    }
    let run = phase.run.as_ref();
    let base = InboxItem {
        id: phase.id.clone(),
        section: Section::NeedsYou,
        title: format!("{}: {}", step_name(task, phase), task.title),
        phase_id: Some(phase.id.clone()),
        ..item_of(task, phase.line.as_ref())
    };
    if let Some(reason) = phase.repair_stop
        && phase.status != Status::Asks
    {
        return Some(InboxItem {
            kind: InboxKind::Stopped,
            detail: reason.into(),
            at: run.and_then(|r| r.ended_at.clone()).unwrap_or(base.at),
            ..base
        });
    }
    let ended = run.map(|run| run.detail.clone()).filter(|d| !d.is_empty());
    let not_gone_on = run.and_then(|run| match run.interrupt.as_ref()? {
        store::InterruptView::Over(over, says) => Some(format!(
            "You interrupted it, and it did not go on. {}",
            not_gone_on(*over, says)
        )),
        store::InterruptView::GoesOn => None,
    });
    let left = not_gone_on
        .clone()
        .or(ended)
        .unwrap_or_else(|| "It ended without a result.".into());
    if let Some(limit) = around.held_by_limit(phase)
        && is_about_to(task, &phase.id)
    {
        let detail = match phase.status {
            Status::Result => format!("A result is ready. {limit}"),
            _ => limit,
        };
        return Some(InboxItem {
            section: Section::Waiting,
            kind: InboxKind::Waiting,
            detail,
            at: run.and_then(|run| run.ended_at.clone()).unwrap_or(base.at),
            ..base
        });
    }
    // Orchard looks at it before the owner has to, unless it cannot go on.
    if let Next::Later | Next::Again(_) = &phase.tries.next
        && (!phase.tries.is_due() || around.stuck(&phase.id).is_none())
    {
        let result = phase.result.as_ref().map(|result| result.at.clone());
        let ended = run.and_then(|run| run.ended_at.clone());
        let held = task.plan.held && phase.tries.is_due();
        return Some(InboxItem {
            section: match held {
                true => Section::Waiting,
                false => Section::Working,
            },
            kind: InboxKind::Waiting,
            detail: match (&phase.tries.next, held) {
                (Next::Again(no), true) => format!(
                    "{}. The work goes back by itself once the project goes on.",
                    capital(&no.words())
                ),
                (Next::Again(no), false) => {
                    format!("{}. The work goes back by itself.", capital(&no.words()))
                }
                (Next::Later, _) if let Some(why) = phase.request_place_rest => why.into(),
                (Next::Later, _) if phase.confirming_request_checks => CONFIRMING.into(),
                _ => "Its checks run.".into(),
            },
            at: ended.max(result).unwrap_or(base.at),
            ..base
        });
    }
    let interrupt = run.and_then(|run| run.interrupt.as_ref());
    if let Some(store::InterruptView::GoesOn) = interrupt {
        return Some(InboxItem {
            section: Section::Working,
            kind: InboxKind::Waiting,
            detail: around.stuck(&phase.id).unwrap_or_else(|| {
                "You interrupted it. It goes on with your words as soon as its end is confirmed."
                    .into()
            }),
            at: run.and_then(|run| run.ended_at.clone()).unwrap_or(base.at),
            ..base
        });
    }
    if phase.checks_first {
        let result = phase.result.as_ref()?;
        return Some(InboxItem {
            section: match task.plan.held {
                true => Section::Waiting,
                false => Section::Working,
            },
            kind: InboxKind::Waiting,
            detail: match task.plan.held {
                _ if let Some(why) = phase.request_place_rest => why.into(),
                true => "Orchard looks at its checks once the project goes on.".into(),
                false if phase.confirming_request_checks => CONFIRMING.into(),
                false => "Orchard looks at its checks first.".into(),
            },
            at: result.at.clone(),
            ..base
        });
    }
    let after = phase.after_limit.as_ref();
    if let Some(after) = after.filter(|_| goes_on_after_limit(task, &phase.id))
        && around.stuck(&phase.id).is_none()
    {
        return Some(InboxItem {
            section: Section::Waiting,
            kind: InboxKind::Waiting,
            detail: after_limit(after, task.plan.held, around),
            at: run.and_then(|run| run.ended_at.clone()).unwrap_or(base.at),
            ..base
        });
    }
    let ask = around.limits.ask(phase);
    if let Some(store::AskAfterLimit::At(_)) = ask
        && let Some(run) = run
    {
        let name = around.account(&run.account);
        return Some(InboxItem {
            section: Section::Waiting,
            kind: InboxKind::Waiting,
            detail: format!("{name} is at its limit. Orchard asks you after the reset."),
            at: run.ended_at.clone().unwrap_or(base.at),
            ..base
        });
    }
    let what = |after| after_limit(after, task.plan.held, around);
    // What to do about a limit stands in what follows, and not in what the tool said about it.
    let left = match run {
        Some(run) if ask == Some(store::AskAfterLimit::Over) => format!(
            "The limit of {} no longer applies. {}",
            around.account(&run.account),
            after.map_or("Continue when you want.".into(), what)
        ),
        Some(run) if after.is_some() => format!(
            "{} is at its limit. {}",
            around.account(&run.account),
            after.map(what).unwrap_or_default()
        ),
        _ => left,
    };
    let asks = next_try(phase).filter(|(is, _)| *is == TryStep::Owner);
    let asks = asks.map(|(_, says)| says);
    let can = matches!(
        phase.status,
        Status::Ready | Status::Continue | Status::Stopped | Status::Waits | Status::Result
    );
    // It is about to go on. If it cannot, the owner has to know.
    let waiting = goes_on(task, &phase.id)
        .filter(|one| one.ended.is_none())
        .and_then(|one| one.waiting.as_ref())
        .or(phase.tries.waiting.as_ref())
        .or_else(|| {
            task.plan
                .starts
                .as_ref()
                .filter(|one| one.waiting && one.phases.contains(&phase.id))
                .map(|one| {
                    around
                        .stuck
                        .get(&phase.id)
                        .filter(|_| around.limits.sign_ins.contains_key(&phase.id))
                        .map_or(&one.says, |wait| &wait.why)
                })
        });
    let stuck = match can && (waiting.is_some() || is_about_to(task, &phase.id)) {
        true => Some(waiting.cloned().or_else(|| around.stuck(&phase.id))?),
        false => None,
    };
    Some(match phase.status {
        Status::Blocked(_) | Status::Done | Status::LeftOut => return None,
        Status::Asks => {
            let asked = task.requests.iter();
            let open: Vec<_> = asked
                .filter(|r| r.phase == phase.id && r.state == State::Open)
                .collect();
            // What the Lead still looks at hides nothing that waits for the owner.
            let with_lead = open.iter().all(|r| r.with_lead);
            let mut its = open.iter().filter(|r| r.with_lead == with_lead);
            let request = its.next()?;
            let more = i64::try_from(its.count()).unwrap_or(i64::MAX - 1);
            InboxItem {
                kind: InboxKind::Question,
                section: if with_lead {
                    Section::Waiting
                } else {
                    Section::NeedsYou
                },
                title: request.worded.wording.ask.clone(),
                detail: task.title.clone(),
                request_id: Some(request.id.clone()),
                questions: (more > 0).then_some(more + 1),
                at: request.asked_at.clone(),
                ..base
            }
        }
        Status::Result => {
            let result = phase.result.as_ref()?;
            InboxItem {
                kind: InboxKind::Result,
                section: match &result.offer {
                    Some(offer) if offer.with_lead && waiting.is_none() => Section::Waiting,
                    _ => Section::NeedsYou,
                },
                detail: stuck.or(asks).unwrap_or_else(|| result.summary.clone()),
                at: result.at.clone(),
                ..base
            }
        }
        Status::Stopped => InboxItem {
            kind: InboxKind::Stopped,
            detail: stuck.or(asks).unwrap_or(left),
            at: run.and_then(|r| r.ended_at.clone()).unwrap_or(base.at),
            ..base
        },
        Status::Continue => {
            let over = around.news_waits.get(&phase.id);
            let why = over.and_then(|wait| wait.why.clone());
            let ended = goes_on(task, &phase.id).and_then(|one| one.ended);
            InboxItem {
                kind: InboxKind::Continue,
                detail: stuck
                    .or(ended.map(goes_no_more))
                    .or(not_gone_on)
                    .or(why)
                    .or(asks)
                    .or_else(|| around.stuck(&phase.id))
                    .unwrap_or_else(|| "Something waits for the next worker.".into()),
                // What came while the last worker was there waits only since it ended.
                at: (phase.told_at.clone())
                    .or_else(|| over.and_then(|wait| wait.ended).map(moment))
                    .max(run.and_then(|run| run.ended_at.clone()))
                    .unwrap_or(base.at),
                ..base
            }
        }
        Status::Waits => InboxItem {
            section: Section::Waiting,
            kind: InboxKind::Waiting,
            detail: "Its agent waits for news of something outside.".into(),
            at: (around.news_waits.get(&phase.id)).map_or(base.at, |wait| moment(wait.since)),
            ..base
        },
        Status::Ready => {
            let ready = match (&task.designing, phase.designs) {
                (Some(now), true) => {
                    format!("Brief r{} is sent.", now.accepted.as_ref()?.revision)
                }
                (Some(_), false) => "The design is approved.".into(),
                (None, _) => {
                    format!(
                        "Brief r{} is approved.",
                        task.publication.as_ref()?.revision
                    )
                }
            };
            let ended = task.plan.starts.as_ref().filter(|one| one.ended.is_some());
            let detail = stuck
                .or_else(|| ended.map(|one| one.says.clone()))
                .unwrap_or(ready);
            InboxItem {
                kind: InboxKind::Start,
                detail,
                at: ready_since(task, position, all).unwrap_or(base.at),
                ..base
            }
        }
        Status::Working => {
            let run = run?;
            InboxItem {
                section: Section::Working,
                kind: InboxKind::Working,
                detail: match phase.tries.open() {
                    _ if around.no_room.contains_key(&phase.id) => {
                        around.no_room[&phase.id].clone()
                    }
                    Some(one) => {
                        format!("Try {} of {}: {}", one.n, one.of, capital(&one.no.words()))
                    }
                    None => format!("On {}", around.account(&run.account)),
                },
                at: run.started_at.clone(),
                ..base
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_work_waits_for_the_owner_only_if_nobody_else_goes_on_with_it() {
        use store::{SendingState, Stood};
        let there = Way {
            has_place: true,
            looked: true,
            ..Way::default()
        };
        let merged = |as_sent| SendingState::Opened {
            number: 7,
            as_sent,
            draft: false,
            stood: Stood::Merged,
            merged_as: None,
            by_us: true,
            created: false,
        };
        let opened = |stood| SendingState::Opened {
            number: 7,
            as_sent: true,
            draft: false,
            stood,
            merged_as: None,
            by_us: true,
            created: false,
        };
        let half = || SendingState::Half {
            why: String::new(),
            seen: String::new(),
        };
        let says_with = |state: SendingState, let_be, newest, way| {
            let sent = LastSent {
                state: &state,
                base: "main",
                newest,
                let_be,
            };
            after_yes(Some(sent), way)
        };
        let says = |state, let_be, newest| says_with(state, let_be, newest, there);
        assert_eq!(after_yes(None, there), AfterYes::Opens);
        assert_eq!(
            after_yes(
                None,
                Way {
                    has_other: true,
                    linked_merge: Some(7),
                    ..there
                }
            ),
            AfterYes::Merge(7)
        );
        let ready = Way {
            owner_merges: true,
            ..there
        };
        let linked = Way {
            linked_merge: Some(8),
            has_other: true,
            ..ready
        };
        assert_eq!(
            says_with(opened(Stood::Open), false, false, linked),
            AfterYes::Adds
        );
        assert_eq!(
            says_with(merged(true), false, true, linked),
            AfterYes::Settles {
                number: 7,
                base: "main".into()
            }
        );
        assert_eq!(
            says_with(opened(Stood::Open), false, true, linked),
            AfterYes::Merge(7)
        );
        assert_eq!(
            says_with(opened(Stood::Open), false, true, ready),
            AfterYes::Merge(7)
        );
        assert_eq!(
            says_with(opened(Stood::Open), false, false, ready),
            AfterYes::Adds
        );
        assert_ne!(
            says_with(opened(Stood::Merged), false, true, ready),
            AfterYes::Merge(7)
        );
        assert_eq!(says(opened(Stood::Open), false, false), AfterYes::Adds);
        // What was accepted since is in none that is over, however that ended.
        for stood in [Stood::Merged, Stood::Closed] {
            assert_eq!(says(opened(stood), false, false), AfterYes::Opens);
            let nowhere = says_with(opened(stood), false, false, Way::default());
            assert_eq!(nowhere, AfterYes::Rests);
            let way = Way {
                has_other: true,
                ..there
            };
            let another = says_with(opened(stood), false, false, way);
            assert_eq!(another, AfterYes::GoesOn);
        }
        for (state, let_be) in [
            (SendingState::Sending, false),
            (opened(Stood::Open), false),
            (half(), false),
        ] {
            assert_eq!(says(state, let_be, true), AfterYes::GoesOn);
        }
        assert_eq!(says(opened(Stood::Closed), false, true), AfterYes::Rests);
        assert_eq!(says(half(), true, true), AfterYes::Rests);

        // Merged with something else in it, so nobody but the owner can say whether the work is in.
        let settles = AfterYes::Settles {
            number: 7,
            base: "main".into(),
        };
        assert_eq!(says(merged(false), false, true), settles);
        // Somebody took it over in one of their own.
        let another = Way {
            has_other: true,
            ..there
        };
        for (state, let_be) in [(opened(Stood::Closed), false), (half(), true)] {
            let after = says_with(state, let_be, true, another);
            assert_eq!(after, AfterYes::GoesOn);
        }
        let not_yet = Way {
            looked: false,
            ..there
        };
        let said = Way {
            not_merged: true,
            ..there
        };
        for (as_sent, way, then) in [
            (false, not_yet, AfterYes::GoesOn),
            (true, not_yet, AfterYes::GoesOn),
            (true, there, settles),
            (false, said, AfterYes::Rests),
            (true, said, AfterYes::Rests),
        ] {
            assert_eq!(says_with(merged(as_sent), false, true, way), then);
        }
        for (way, then) in [
            (Way::default(), AfterYes::Rests),
            (
                Way {
                    said_no: true,
                    ..there
                },
                AfterYes::Rests,
            ),
            (
                Way {
                    opens_itself: true,
                    ..there
                },
                AfterYes::GoesOn,
            ),
            (
                Way {
                    has_other: true,
                    ..there
                },
                AfterYes::GoesOn,
            ),
        ] {
            assert_eq!(after_yes(None, way), then, "{way:?}");
        }
    }

    #[test]
    fn an_agent_that_the_owner_did_without_rests_unless_it_goes_on_or_hears_more() {
        let (early, written, late) = ("2026-12-29T07:00", "2026-12-29T07:05", "2026-12-29T07:10");
        for status in [Status::Ready, Status::Continue, Status::Stopped] {
            assert!(rests(status, false, None, written));
            assert!(rests(status, false, Some(early), written));
            assert!(!rests(status, false, Some(late), written));
            // The owner interrupted it, and it goes on in a moment.
            assert!(!rests(status, true, Some(early), written));
        }
        for status in [Status::Asks, Status::Working, Status::Done] {
            assert!(!rests(status, false, None, written));
        }
    }

    fn unread() -> store::ArtifactView {
        store::ArtifactView {
            id: "a".into(),
            kind: "acme/pull".into(),
            held_at_source: false,
            theirs: "7".into(),
            title: "Pull request".into(),
            link: None,
            acts_as: None,
            reading: 1,
            version: String::new(),
            fields: BTreeMap::new(),
            more: false,
            data: String::new(),
            digest: String::new(),
            changed_at: 0,
            read_at: None,
            asked_at: None,
            not_before: None,
            gone: false,
            why: None,
            why_since: None,
            began_again: None,
            unseen: 0,
            place: orchard_core::effective::Where::default(),
            asks: 0,
            links: vec![],
            draft: orchard_core::artifact::DraftKept::default(),
            contains: None,
        }
    }

    #[test]
    fn a_linked_pull_request_goes_on_only_if_it_is_open_and_the_owner_knows_it() {
        use orchard_core::artifact::Value;
        let one = |state: &str, confirmed, gone| store::ArtifactView {
            fields: [("state".to_owned(), Value::Text(state.into()))].into(),
            gone,
            links: vec![store::LinkView {
                id: "l".into(),
                artifact: "a".into(),
                task: "t".into(),
                role: String::new(),
                wants: vec![],
                phase: None,
                by: store::LinkedBy::Agent,
                confirmed,
                made_by: None,
                number: 1,
                at: 0,
            }],
            ..unread()
        };
        assert!(is_open_for("t", &one("open", true, false)));
        assert!(!is_open_for("another", &one("open", true, false)));
        for (state, confirmed, gone) in [
            ("open", false, false),
            ("closed", true, false),
            ("merged", true, false),
            ("open", true, true),
        ] {
            assert!(!is_open_for("t", &one(state, confirmed, gone)), "{state}");
        }
        let never = store::ArtifactView {
            fields: BTreeMap::new(),
            ..one("open", true, false)
        };
        assert!(!is_open_for("t", &never), "nobody read it yet");
    }

    #[test]
    fn only_failures_and_rollbacks_still_ask_after_the_task_ends() {
        let news = |after_task| store::ForOwner {
            task: "t".into(),
            artifact: "a".into(),
            title: "A pull request".into(),
            many: 3,
            since: 10,
            after_task,
        };
        for stage in [Stage::Done, Stage::Dropped] {
            assert_eq!(asks_for(&news(None), stage), None);
            assert_eq!(asks_for(&news(Some((1, 20))), stage), Some((1, 20)));
        }
        // An accepted task whose pull request was closed without a merge is still on its way.
        for stage in [Stage::Open, Stage::OnItsWay] {
            assert_eq!(asks_for(&news(None), stage), Some((3, 10)));
        }
    }

    #[test]
    fn a_step_is_the_first_line_of_what_was_said() {
        let of = |text: &str| {
            latest_step(&store::Step {
                kind: store::LogKind::Said,
                text: text.into(),
                at: String::new(),
            })
            .text
        };
        assert_eq!(of("\n  I look.\nThen I write."), "I look.");
        assert_eq!(of(" \n"), "");
        assert_eq!(of(&"ä".repeat(STEP)), "ä".repeat(STEP));
        assert_eq!(of(&"ä".repeat(STEP + 1)), "ä".repeat(STEP) + "…");
    }

    #[test]
    fn a_workflow_says_whom_it_suggests_only_if_that_is_not_the_owner() {
        let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../contracts/pack/example");
        let mut example = packs::Pack::load(Path::new(example)).unwrap();
        example.workflows[0].steps[1]
            .accept
            .as_mut()
            .unwrap()
            .decides = packs::Decides::Owner;
        let shown = pack(&example, orchard_store::PackOrigin::Folder, &example);
        let phases = &shown.workflows[0].phases;
        let expected = SuggestedAccept {
            by: SuggestedWho::LeadWhenSure,
            needs: vec![AcceptNeed::ChecksPassed],
        };
        assert_eq!(phases[0].accept, Some(expected));
        assert_eq!((phases[1].review, &phases[1].accept), (Some(true), &None));
    }

    #[test]
    fn the_page_gets_how_a_check_ended_and_an_agent_the_commit_too() {
        let ended = store::MessageView {
            id: 1,
            kind: CHECK_CHANGED.into(),
            about: "Accessibility".into(),
            text: "fail".into(),
            consequence: String::new(),
            commit: "cd7405edda1234".into(),
            output: "2 fields without a label".into(),
            outdated: false,
            author: "orchard".into(),
            at: String::new(),
            fate: None,
            first: None,
            receipt: None,
            has_it: false,
        };
        let agent = message(&ended, false);
        assert_eq!(agent.text, "Accessibility: fail, on commit cd7405edda12");
        assert_eq!(agent.check, None);
        let check = for_owner(&ended, false).check.unwrap();
        assert_eq!(
            (&*check.name, check.state),
            ("Accessibility", CheckState::Fail)
        );
        assert_eq!(check.commit, "cd7405edda1234");
        assert_eq!(check.output, "2 fields without a label");
    }

    #[test]
    fn an_old_note_says_what_counts_where_it_differs() {
        let old = |outdated| store::MessageView {
            id: 1,
            kind: "note".into(),
            about: String::new(),
            text: "Ring twice.".into(),
            consequence: String::new(),
            commit: String::new(),
            output: String::new(),
            outdated,
            author: "Drew".into(),
            at: String::new(),
            fate: None,
            first: None,
            receipt: None,
            has_it: false,
        };
        let note = |outdated| message(&old(outdated), false).text;
        assert_eq!(note(false), "Ring twice.");
        assert!(note(true).starts_with("Ring twice.\n\nSaid before the current approval"));
        assert!(note(true).ends_with("the approved design counts."));
        let for_design = message(&old(true), true).text;
        assert!(for_design.ends_with("that brief counts."), "{for_design}");
        // Another yes is one to a design only for whoever builds.
        let another = store::MessageView {
            kind: DESIGN.into(),
            text: "2".into(),
            ..old(false)
        };
        let [builder, designer] = [false, true].map(|designs| message(&another, designs).text);
        assert!(builder.ends_with("Approval 2 is the current one."));
        assert!(designer.starts_with("The owner accepted another brief. Yes number 2"));
        assert!(designer.ends_with("No design is approved by that."));
        // Of two that nobody took yet, only the newest is the one that counts.
        let followed = store::MessageView {
            outdated: true,
            ..another
        };
        for designs in [false, true] {
            let old = message(&followed, designs).text;
            assert!(old.contains("and a newer one since. Only the newest counts."));
            assert!(!old.contains("current"), "{old}");
            let shown = for_owner(&followed, designs);
            assert_eq!((shown.text, shown.outdated), (old, None));
        }
        // The owner reads their own words, so a page can compare them, and beside them that they are old.
        let shown = for_owner(&old(true), false);
        assert_eq!((&*shown.text, shown.outdated), ("Ring twice.", Some(true)));
    }

    #[test]
    fn a_moment_is_written_as_the_contract_says() {
        for (at, expected) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (1_709_251_199_999, "2024-02-29T23:59:59.999Z"),
            (1_709_251_200_000, "2024-03-01T00:00:00.000Z"),
            (1_798_675_200_007, "2026-12-31T00:00:00.007Z"),
            (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
        ] {
            assert_eq!(moment(at), expected);
        }
    }

    #[test]
    fn a_title_becomes_a_branch_that_git_and_the_disk_take() {
        for (title, expected) in [
            ("Quiet hours", "t4-quiet-hours"),
            ("  Ünïcode & more!  ", "t4-n-code-more"),
            ("日本語", "t4"),
        ] {
            assert_eq!(task_part("t4", title), expected);
        }
        let long = task_part("t4", &"word ".repeat(40));
        assert!(long.len() < 60 && !long.ends_with('-'), "{long:?}");
    }

    #[test]
    fn no_two_phases_of_a_task_share_a_branch() {
        let parts = |names: &[&str]| phase_parts(names.iter().copied());
        assert_eq!(parts(&["Build", "???"]), ["build", "phase"]);
        let alike = parts(&["Build!", "Build 2", "Build?", "建てる", "見る"]);
        let expected = ["build-1", "build-2-2", "build-3", "phase-4", "phase-5"];
        assert_eq!(alike, expected);
        let long = "word ".repeat(40);
        let [one, two] = &parts(&[&long, &format!("{long}!")])[..] else {
            panic!("two names")
        };
        assert_ne!(one, two);
    }
}
