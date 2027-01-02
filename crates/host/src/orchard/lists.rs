//! The Lead's list of new tasks, between `contracts/proposal` and the store.

use std::collections::BTreeMap;

use orchard_core::{
    point::Point as Reached,
    wait::{Step, Wait},
};
use orchard_packs::{Snapshot, visible};
use orchard_store::{
    Advice, GivenDraft, Line, LineWait, List, Misfit, NotAccepted, On, Part, ProposalView,
    Suggested, TaskLine, Unfit, Workflow, WorkflowPhase,
};

use super::{brief, optional, owner::refused, plans, show};
use crate::{
    desk::{ProposeTasks, ProposedOptional, ProposedTask, ProposedWait, Reply},
    types::{
        self, AwaitedFlag, Problem, Proposal, ProposalDecision, ProposalDraft, ProposalLine,
        ProposalStarts, ProposalState, ProposalWait, ProposalWorkflow, Refusal, StepKind,
        SuggestedModel,
    },
};

/// By what the lines call each.
pub type Workflows = BTreeMap<String, Workflow>;

pub fn nothing_kept(why: &str) -> Refusal {
    let message = format!("{why} Nothing was proposed.");
    Refusal::new(Problem::Blocked, message)
}

/// Those that the list names, as they are now. One that Orchard does not have is left out.
pub fn workflows(
    list: &ProposeTasks,
    project: &str,
    flows: &super::workflows::Workflows,
) -> Workflows {
    let named = list.tasks.iter().filter_map(|line| {
        let id = &line.workflow;
        let kept = flows.resolve(project, id)?;
        let parts = optional::parts(&kept.workflow);
        let phases = kept.workflow.steps.into_iter().map(|step| WorkflowPhase {
            review: step.is_review(),
            shares_agent: step.shares_agent(),
            parallel: step.parallel == Some(true),
            designs: step.is_design(),
            name: step.name,
            part_of: step.phase,
            purpose: step.purpose,
            proof: step.proof,
            read_only: step.read_only,
            skills: step.skills,
        });
        let workflow = Workflow {
            origin: Some(kept.origin),
            name: kept.workflow.name,
            snapshot: kept.text,
            phases: phases.collect(),
            optional: parts,
        };
        Some((id.clone(), workflow))
    });
    named.collect()
}

pub fn list(list: ProposeTasks, workflows: &Workflows) -> Reply<List> {
    let tasks = list.tasks.into_iter().map(|task| line(task, workflows));
    Ok(List {
        why: list.why.trim().into(),
        tasks: tasks.collect::<Reply<_>>()?,
    })
}

fn line(task: ProposedTask, workflows: &Workflows) -> Reply<Line> {
    // Orchard's own sentences name the task by it, so it cannot add a line or hide something there.
    let title = task.title.split_whitespace().collect::<Vec<_>>();
    let title = visible(&title.join(" "));
    let Some(workflow) = workflows.get(&task.workflow) else {
        let why = format!(
            "“{title}” names the workflow {}, which Orchard does not have. read_plan has them all.",
            task.workflow
        );
        return Err(nothing_kept(&why));
    };
    let expected = super::workflows::label(&workflow.snapshot)
        .map(|_| crate::secret::hash(&workflow.snapshot));
    if task.fingerprint != expected {
        return Err(nothing_kept(
            "The workflow changed. Call read_plan and send a new list with its fingerprint.",
        ));
    }
    let waits = task
        .waits
        .into_iter()
        .map(|one| wait(one, &title, workflow));
    let (is_brief, text, draft, accept, optional) = match (task.design, task.brief) {
        (Some(design), None) => (
            false,
            design.text,
            design.draft,
            design.accept,
            design.optional,
        ),
        (None, Some(brief)) => (true, brief.text, brief.draft, brief.accept, vec![]),
        _ => {
            let why = format!("“{title}” needs either a `design` or a `brief`.");
            return Err(nothing_kept(&why));
        }
    };
    let mut agents = std::collections::BTreeMap::new();
    if let Some(starts) = &task.starts {
        for agent in &starts.agents {
            let phase = workflow.phases.iter().find(|p| p.name == agent.step);
            if !starts.phases.contains(&agent.step)
                || phase.is_none()
                || !orchard_runner::is_a_model(&agent.model)
                || agents
                    .insert(
                        agent.step.clone(),
                        (agent.account.clone(), agent.model.clone()),
                    )
                    .is_some()
            {
                return Err(nothing_kept(
                    "Name each suggested agent once, for a step that starts.",
                ));
            }
        }
        if !agents.is_empty() {
            let saved: Snapshot = serde_json::from_str(&workflow.snapshot)
                .map_err(|_| nothing_kept("Read the workflow again."))?;
            let defaults = saved
                .workflow
                .steps
                .iter()
                .filter_map(|step| Some((step.name.as_str(), step.model.as_deref()?)));
            keep_exceptions(&mut agents, &starts.account, defaults)?;
        }
        for a in workflow.phases.iter().filter(|p| p.shares_agent) {
            if let Some(choice) = agents.get(&a.name)
                && workflow.phases.iter().any(|b| {
                    b.shares_agent
                        && b.part_of == a.part_of
                        && agents.get(&b.name).is_some_and(|other| other != choice)
                })
            {
                return Err(nothing_kept(
                    "Suggest one agent for steps that share a conversation.",
                ));
            }
        }
    }
    let mut ask_me = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for limit in task.ask_me {
        if !workflow.phases.iter().any(|p| p.name == limit.step)
            || !seen.insert(limit.step.clone())
            || limit.actions.is_empty()
        {
            return Err(nothing_kept(
                "Name an existing step once and the actions that need a person.",
            ));
        }
        orchard_core::needs_person::check_actions(&limit.step, &limit.actions)
            .map_err(|why| nothing_kept(&why))?;
        ask_me.extend(
            limit
                .actions
                .into_iter()
                .map(|a| format!("{a}:{}", limit.step)),
        );
    }
    let line = Line {
        ask_me,
        waits: waits.collect::<Reply<_>>()?,
        key: task.key,
        title,
        outcome: task.outcome.trim().into(),
        workflow: task.workflow,
        initiative: task.initiative,
        flag: task.flag,
        thread: task.thread,
        priority: task
            .priority
            .map(|one| show::by_priority(one).name().into()),
        // The store fills in the text of a draft, which the Lead cannot change.
        design: text.unwrap_or_default(),
        is_brief,
        draft,
        accept,
        optional: advice(optional),
        starts: task.starts.map(|starts| Suggested {
            agents,
            account: starts.account,
            phases: starts.phases,
        }),
    };
    check_plan(&line, workflows).map_err(|why| nothing_kept(&why))?;
    Ok(line)
}

pub fn check_plan(line: &Line, workflows: &Workflows) -> Result<(), String> {
    if !line.accept || line.is_brief || line.workflow != brief::SMALL_CHANGE {
        return Ok(());
    }
    let snapshot = workflows
        .get(&line.workflow)
        .and_then(|one| serde_json::from_str::<Snapshot>(&one.snapshot).ok())
        .ok_or("Orchard cannot read the workflow.")?;
    brief::check_plan(
        &snapshot.workflow.design_template,
        &line.design,
        line.draft.is_some(),
    )
    .map_err(|why| format!("“{}” — {why}", line.title))
}

fn wait(wait: ProposedWait, title: &str, workflow: &Workflow) -> Reply<LineWait> {
    let step = match (wait.step, &wait.phase) {
        (None, _) => Step::Phase(1),
        (Some(StepKind::Designing), _) => Step::Designing,
        (Some(StepKind::Merging), _) => Step::Merging,
        (Some(StepKind::Phase), name) => {
            let name = name.as_deref().unwrap_or_default();
            let place = workflow.phases.iter().position(|phase| phase.name == name);
            let place = place.and_then(|place| u32::try_from(place + 1).ok());
            Step::Phase(place.ok_or_else(|| nothing_kept(&no_such_phase(title, name)))?)
        }
    };
    let on = match (wait.on, wait.on_new) {
        (Some(id), None) => On::Task(id),
        (None, Some(key)) => On::New(key),
        // The contract refused these already.
        _ => return Err(nothing_kept("A wait has either `on` or `onNew`.")),
    };
    Ok(LineWait {
        step,
        on,
        until: wait.until.map_or(Reached::Merged, plans::point),
        why: wait.why.trim().into(),
    })
}

fn no_such_phase(title: &str, name: &str) -> String {
    format!("The workflow of “{title}” has no phase with the name {name}.")
}

/// What a Lead may know of these tasks. It can wait for one of another project, but does not learn how
/// that is called.
pub fn known_to_lead(project: &str, mut tasks: Vec<TaskLine>) -> Vec<TaskLine> {
    for task in tasks.iter_mut().filter(|task| task.project != project) {
        task.title = task.id.clone();
        task.phases.clear();
    }
    tasks
}

/// Why the store did not take the list, for the Lead.
pub fn not_proposed(why: &Misfit, list: &List, all: &Workflows, tasks: &[TaskLine]) -> Refusal {
    let names = Names {
        list,
        workflows: all,
        tasks,
    };
    nothing_kept(&misfit(why, &names))
}

/// Why the owner's tap created nothing.
pub fn not_accepted(why: &NotAccepted, view: &ProposalView, tasks: &[TaskLine]) -> Refusal {
    let again = "since the Lead made this list. Ask it for a new one.";
    let words = match why {
        NotAccepted::Misfit(why) => misfit(why, &Names::of(view, tasks)),
        NotAccepted::WorkflowChanged(id) => {
            let name = view.workflows.get(id).map_or(id, |one| &one.name);
            format!("The workflow {name} has changed {again}")
        }
        NotAccepted::ChecksChanged => format!("The checks of this project have changed {again}"),
        NotAccepted::NoSuchLine(_) => {
            "This list has no such task, so it cannot be left out.".into()
        }
        NotAccepted::NothingLeft => {
            "Every task of the list is left out. Take one back, or decline the list.".into()
        }
    };
    Refusal::new(Problem::Blocked, format!("Nothing was created. {words}"))
}

pub fn state(view: &ProposalView) -> ProposalState {
    match &view.decision {
        None => ProposalState::Open,
        Some(decision) if decision.accepted => ProposalState::Accepted,
        Some(_) => ProposalState::Declined,
    }
}

pub fn shown(view: ProposalView, tasks: &[TaskLine]) -> Proposal {
    let names = Names::of(&view, tasks);
    let lines = view.list.tasks.iter();
    let tasks = lines.map(|line| names.line(line, &view)).collect();
    Proposal {
        number: view.number,
        tasks,
        state: state(&view),
        project_id: view.project,
        message: view.message.map(|(n, text)| types::ListFor { n, text }),
        drafts: (view.drafts.into_iter())
            .map(|GivenDraft { draft, earlier }| ProposalDraft {
                number: draft.number,
                tool: draft.tool,
                title: draft.title,
                outcome: draft.outcome,
                earlier,
                design: Some(draft.design).filter(|design| !design.is_empty()),
            })
            .collect(),
        account_id: view.account,
        at: view.at,
        why: view.list.why,
        checks: view.checks.iter().map(show::check_command).collect(),
        base: view.base,
        flags: (view.flags.into_iter())
            .map(|(task_id, flag)| AwaitedFlag { task_id, flag })
            .collect(),
        decision: view.decision.map(|decision| ProposalDecision {
            by: decision.who,
            role: decision.decided_by,
            permission: decision.permission,
            at: decision.at,
        }),
    }
}

fn workflow(id: &str, view: &ProposalView) -> ProposalWorkflow {
    let kept = view.workflows.get(id);
    let phases = kept.map_or(&[][..], |one| &one.phases).iter();
    let parts = kept.map_or(&[][..], |one| &one.optional);
    let is_optional =
        |phase: &WorkflowPhase| optional::is_optional(parts, &phase.name, phase.part_of.as_deref());
    let phases = phases.map(|phase| types::WorkflowPhase {
        actions: None,
        name: phase.name.clone(),
        purpose: phase.purpose.clone(),
        proof: phase.proof.clone(),
        read_only: phase.read_only,
        skills: phase.skills.clone(),
        part_of: phase.part_of.clone(),
        shares_agent: phase.shares_agent.then_some(true),
        parallel: phase.parallel.then_some(true),
        designs: phase.designs.then_some(true),
        review: phase.review.then_some(true),
        optional: is_optional(phase).then_some(true),
        // A list keeps nothing of it.
        accept: None,
    });
    ProposalWorkflow {
        version: kept.and_then(|w| super::workflows::label(&w.snapshot)),
        stale: None,
        lead_by_hand: view.lead_may_accept.get(id).cloned(),
        checks_together: kept
            .filter(|_| !view.lead_may_accept.contains_key(id))
            .map(|one| {
                show::together(
                    one.phases
                        .iter()
                        .map(|step| (&step.name, step.review, step.designs)),
                )
            }),
        id: id.into(),
        name: kept.map_or(id, |one| &one.name).into(),
        // The ID begins with it.
        pack: id.split('/').next().unwrap_or(id).into(),
        phases: phases.collect(),
        pack_from: kept.and_then(|one| one.origin).map(show::pack_from),
    }
}

/// What the lines and the tasks beside them are called.
struct Names<'a> {
    list: &'a List,
    workflows: &'a Workflows,
    /// Those that exist.
    tasks: &'a [TaskLine],
}

impl<'a> Names<'a> {
    fn of(view: &'a ProposalView, tasks: &'a [TaskLine]) -> Self {
        Self {
            list: &view.list,
            workflows: &view.workflows,
            tasks,
        }
    }

    fn find(&self, key: &str) -> Option<&'a Line> {
        self.list.tasks.iter().find(|line| line.key == key)
    }

    fn title(&self, on: &On) -> &'a str {
        match on {
            On::Task(id) => plans::title_of(self.tasks, id),
            On::New(key) => self.find(key).map_or("", |line| &line.title),
        }
    }

    fn phase(&self, on: &On, place: u32) -> &'a str {
        let key = match on {
            On::Task(id) => return plans::phase_of(self.tasks, id, place),
            On::New(key) => key,
        };
        let workflow = self
            .find(key)
            .and_then(|line| self.workflows.get(&line.workflow));
        let phase = workflow.and_then(|one| one.phases.get(place as usize - 1));
        phase.map_or("A phase", |phase| &phase.name)
    }

    fn line(&self, line: &Line, view: &ProposalView) -> ProposalLine {
        let own = On::New(line.key.clone());
        let reached = view.reached.get(&line.key).into_iter().flatten();
        let waits = line.waits.iter().zip(reached).map(|(wait, reached)| {
            let step = plans::step_name(wait.step, |place| self.phase(&own, place));
            let kept = Wait {
                step: wait.step,
                on: wait.on.clone(),
                until: wait.until,
            };
            let (on, on_new) = match &wait.on {
                On::Task(id) => (Some(id.clone()), None),
                On::New(key) => (None, Some(key.clone())),
            };
            let mut says = plans::says(step, &kept, |on| self.title(on));
            says += match (reached, &wait.on, &view.decision) {
                (false, ..) => "",
                (true, On::New(_), None) => " The same tap approves it.",
                (true, ..) => " That is so already.",
            };
            ProposalWait {
                says,
                why: wait.why.clone(),
                reached: *reached,
                until: show::point(wait.until),
                on,
                on_new,
            }
        });
        let became = view.decision.as_ref().filter(|decision| decision.accepted);
        let chosen = match became {
            None => line.advised(),
            Some(decision) => (decision.optional.get(&line.key).cloned()).unwrap_or_default(),
        };
        let starts = view.may_start(line, &chosen).and_then(|phases| {
            let account = match became {
                None => line.starts.as_ref().map(|starts| &starts.account),
                Some(decision) => Some(decision.starts.get(&line.key)?),
            };
            let snapshot = view
                .workflows
                .get(&line.workflow)
                .and_then(|w| serde_json::from_str::<Snapshot>(&w.snapshot).ok());
            let suggested_models = if became.is_none() {
                let mut suggestions = snapshot
                    .as_ref()
                    .and_then(|s| models(&s.workflow))
                    .unwrap_or_default();
                if let Some(starts) = &line.starts {
                    for (step, (account, model)) in &starts.agents {
                        suggestions.retain(|s| &s.step != step);
                        suggestions.push(SuggestedModel {
                            step: step.clone(),
                            account_id: Some(account.clone()),
                            model: model.clone(),
                        });
                    }
                }
                (!suggestions.is_empty()).then_some(suggestions)
            } else {
                None
            };
            Some(ProposalStarts {
                agents: became.and_then(|d| d.agents.get(&line.key)).map(|choices| {
                    choices
                        .iter()
                        .map(|(step, agent)| types::PlannedAgent {
                            same: None,
                            phase_id: step.clone(),
                            account_id: agent.account.clone(),
                            asks: super::asks::shown(&agent.asks),
                        })
                        .collect()
                }),
                suggested_models,
                account_id: account.cloned(),
                phases,
            })
        });
        let parts = self.workflows.get(&line.workflow);
        let parts = parts.map_or(&[][..], |one| &one.optional);
        let workflow = workflow(&line.workflow, view);
        ProposalLine {
            limits: view.limits.get(&line.key).map(|rules| {
                super::needs_person::comparison(
                    rules,
                    workflow.phases.iter().map(|p| p.name.as_str()),
                )
            }),
            waits: waits.collect(),
            key: line.key.clone(),
            title: line.title.clone(),
            outcome: line.outcome.clone(),
            // The agent that designs recommends something first.
            optional: match line.is_brief {
                true => None,
                false => optional::of(
                    parts,
                    &workflow.phases,
                    &line.optional,
                    // While the list is open nobody has chosen anything.
                    became.map_or(&[], |_| &chosen),
                ),
            },
            workflow,
            untouched: (self.workflows.get(&line.workflow))
                .and_then(|one| serde_json::from_str::<Snapshot>(&one.snapshot).ok())
                .and_then(|snapshot| show::untouched(&snapshot.workflow, &line.design, false)),
            design: line.design.clone(),
            draft: line.draft,
            approves: line.accept,
            is_brief: line.is_brief.then_some(true),
            initiative_id: line.initiative.clone(),
            flag: line.flag.clone(),
            priority: (line.priority.as_deref())
                .and_then(orchard_core::priority::Priority::named)
                .map(show::priority),
            came_from: line.thread.as_ref().and_then(|thread| {
                Some(types::CameFrom {
                    thread_id: thread.clone(),
                    begins: view.threads.get(thread)?.clone(),
                })
            }),
            starts,
            task_id: became.and_then(|decision| decision.tasks.get(&line.key).cloned()),
        }
    }
}

/// What an agent recommends, as one line that the owner reads beside the switch.
pub fn advice(says: Vec<ProposedOptional>) -> Vec<Advice> {
    let says = says.into_iter().map(|one| Advice {
        part: optional::by_part(one.part),
        name: one.name,
        on: one.on,
        why: visible(&one.why.split_whitespace().collect::<Vec<_>>().join(" ")),
    });
    says.collect()
}

/// What does not fit, in a sentence.
fn misfit(why: &Misfit, names: &Names) -> String {
    let own = On::New(why.line.clone());
    let its = names.title(&own);
    match &why.why {
        Unfit::SameKey => format!("Two tasks of this list have the key {}.", why.line),
        Unfit::NoSuchWorkflow => format!("“{its}” names a workflow that Orchard does not have."),
        Unfit::NeedsBrief => format!(
            "An agent designs “{its}” with the owner. Send a `brief` with what is wanted and why, along \
             `briefTemplate` of its workflow, and no `design`."
        ),
        Unfit::NeedsDesign => format!(
            "Nobody designs “{its}” later. Send its whole `design`, or take a workflow with \
             `briefTemplate`."
        ),
        Unfit::StartsLater(name) => format!(
            "“{its}” cannot start {name} by itself, because that comes after the owner approved a \
             design. Name only phases that design, or leave `starts` out."
        ),
        Unfit::NoSuchPhase(name) => no_such_phase(its, name),
        Unfit::NoSuchOptional(part, name) => format!(
            "The brief of “{its}” says something about the optional {} {name}, which its workflow \
             does not have.",
            called(*part)
        ),
        Unfit::AdvisedTwice(part, name) => format!(
            "The brief of “{its}” says twice whether it wants the {} {name}.",
            called(*part)
        ),
        Unfit::NotAdvised(part, name) => format!(
            "The brief of “{its}” does not say whether it wants the {} {name}. The workflow leaves \
             that open. Say yes or no for it in `design.optional`, with a reason.",
            called(*part)
        ),
        Unfit::StartsOff(name) => {
            format!("“{its}” should start {name} by itself, but its brief does not want that one.")
        }
        Unfit::NoSuchAccount => format!("“{its}” names an account that Orchard does not have."),
        Unfit::NoSuchInitiative => {
            format!("“{its}” names an initiative that this project does not have.")
        }
        Unfit::InitiativeComplete(name) => {
            format!("“{its}” cannot go into “{name}”, because that initiative is complete.")
        }
        Unfit::NotGiven(thread) => format!(
            "“{its}” names the thread {thread}, and you got none of its messages. Use the \
             `threadId` of one that has `messages` in take_messages, or leave `thread` out."
        ),
        Unfit::NoSuchDraft(draft) => format!(
            "“{its}” names the draft {draft}, which the owner did not give you. take_messages has the \
             number of each in `drafts`."
        ),
        Unfit::DraftWithoutDesign(draft) => format!(
            "“{its}” wants the text of draft {draft}, and that has none. Write one in `text`."
        ),
        Unfit::Dropped(id) => format!(
            "“{its}” waits for “{}”, which was dropped.",
            plans::title_of(names.tasks, id)
        ),
        Unfit::EmptyTitle => format!("The task {} of this list has no title.", why.line),
        Unfit::DesignWaits(on) => format!(
            "The brief of “{its}” cannot be approved with this list, because writing it still \
             waits for “{}”. It has to stay a draft.",
            names.title(on)
        ),
        Unfit::BeginsWithList => format!(
            "The owner's yes to this list lets an agent design “{its}”, so nobody asks them a second time. \
             Send its `brief` with `accept` true. It stays a draft only if it is one from the owner's \
             tools, or if the task still waits for another one."
        ),
        Unfit::EmptyFlag => format!("The flag of “{its}” has no name."),
        Unfit::Wait(orchard_core::wait::Refused::NoSuchTask(On::New(key))) => {
            format!("“{its}” waits for {key}, which is no key of this list.")
        }
        Unfit::Wait(orchard_core::wait::Refused::NoSuchTask(On::Task(id))) => {
            format!("“{its}” waits for the task {id}, which does not exist.")
        }
        Unfit::Wait(why) => {
            let (title, phase) = (|on: &On| names.title(on), |on: &On, at| names.phase(on, at));
            let words = plans::refused(why, &own, title, phase);
            format!("The waits of “{its}” do not fit. {words}")
        }
        Unfit::CannotStart => format!(
            "“{its}” cannot start by itself, because the list does not have its brief approved \
             or names no phase."
        ),
        Unfit::LeftOut(on) => format!(
            "“{its}” waits for “{}”, which you leave out. Leave out both, or neither.",
            names.title(on)
        ),
        Unfit::Start(why) => cannot_start(its, &refused(why.clone())),
    }
}

fn called(part: Part) -> &'static str {
    match part {
        Part::Phase => "phase",
        Part::Step => "step",
    }
}

/// The owner can repair the reason, or let this line ask first.
pub fn cannot_start(title: &str, why: &Refusal) -> String {
    format!(
        "“{title}” cannot start by itself. {} Or choose “Ask me first” for it.",
        why.message
    )
}

pub(super) fn models(workflow: &orchard_packs::Workflow) -> Option<Vec<SuggestedModel>> {
    let models: Vec<_> = workflow
        .steps
        .iter()
        .filter_map(|s| {
            Some(SuggestedModel {
                step: s.name.clone(),
                model: s.model.clone()?,
                account_id: None,
            })
        })
        .collect();
    (!models.is_empty()).then_some(models)
}

fn keep_exceptions<'a>(
    agents: &mut BTreeMap<String, (String, String)>,
    task: &str,
    workflow: impl Iterator<Item = (&'a str, &'a str)>,
) -> Reply<()> {
    for (step, model) in workflow {
        if agents
            .get(step)
            .is_some_and(|(account, name)| account == task && name == model)
        {
            agents.remove(step);
        }
    }
    if agents.len() > 12 {
        return Err(nothing_kept(
            "At most 12 steps can differ from the workflow. Leave out the other suggestions.",
        ));
    }
    Ok(())
}

#[test]
fn only_choices_different_from_the_workflow_count_toward_the_limit() {
    let mut agents: BTreeMap<_, _> = (0..13)
        .map(|id| (id.to_string(), ("one".into(), "model".into())))
        .collect();
    for (account, name) in [("two", "model"), ("one", "other")] {
        let why = keep_exceptions(&mut agents, account, [("0", name)].into_iter()).unwrap_err();
        assert!(why.message.contains("At most 12 steps"));
    }
    keep_exceptions(&mut agents, "one", [("0", "model")].into_iter()).unwrap();
    assert_eq!(agents.len(), 12);
    assert!(!agents.contains_key("0"));
}
