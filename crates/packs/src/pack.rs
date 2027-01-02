pub mod copy;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use orchard_core::document::{PROTECTED, protected_name};
use serde::{Deserialize, Serialize, de::IgnoredAny};

use crate::{
    Checked, Invalid, Loaded, UNKNOWN_FIELD, a_word, an_object, check_format, check_line,
    check_list, check_name, check_version, distinct, ensure,
    files::{Folder, MISSING},
    load_all, not_null, object, objects, quote, real, same_name, unopened, words,
};

/// Every design has these first ones of the protected sections.
const REQUIRED: usize = 3;
/// A brief has only the outcome. How one sees that it is reached is for the design to say.
const REQUIRED_IN_BRIEF: usize = 1;

const MOST_SKILLS: usize = 64;
const MOST_WORKFLOWS: usize = 32;
/// In all phases together.
const MOST_STEPS: usize = 12;
/// One sentence on when an optional phase or step is worth having.
const LONGEST_WHEN: usize = 200;

/// Text that is ready to hand out. Later changes on disk do not reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pack {
    /// The real path.
    pub folder: PathBuf,
    pub name: String,
    pub version: String,
    pub description: String,
    pub skills: Vec<Skill>,
    pub workflows: Vec<Workflow>,
    lead_skill: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// The whole `SKILL.md`.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workflow {
    /// Pack and folder, such as `engineering/build-a-change`.
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub design_template: String,
    /// What the text of a new task begins as if an agent designs it. Then `design_template` is for
    /// that agent.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub brief_template: Option<String>,
    /// Who should approve the design. Like [`Step::accept`], only a suggestion.
    #[serde(
        default,
        deserialize_with = "an_object",
        skip_serializing_if = "Option::is_none"
    )]
    pub design: Option<Design>,
    /// In the order of the work, whatever phase each belongs to. Tasks from before there were phases
    /// call it this way too.
    #[serde(rename = "phases")]
    pub steps: Vec<Step>,
}

/// Who says yes or no where work waits for that. See decision 012.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decides {
    Owner,
    /// The Lead, and the owner as soon as Orchard sees a reason for doubt.
    LeadWhenSure,
    Lead,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    #[serde(deserialize_with = "a_word")]
    pub decides: Decides,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accept {
    #[serde(deserialize_with = "a_word")]
    pub decides: Decides,
    /// What has to hold before the Lead may accept. `None` only if the owner decides.
    #[serde(
        default,
        deserialize_with = "words",
        skip_serializing_if = "Option::is_none"
    )]
    pub needs: Option<Vec<Need>>,
}

/// Always for exactly the commit of the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Need {
    ChecksPassed,
    IndependentReview,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ask_me: Vec<String>,
    pub name: String,
    /// The phase that it belongs to. `None` in a workflow that is a flat list, where each step has an
    /// agent of its own. Only a snapshot has it. A file puts the step inside its phase.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub phase: Option<String>,
    /// Off until the owner switches it on for a task. This says when it is worth having.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub optional: Option<String>,
    /// The same for its whole phase. Like `phase`, only a snapshot has it.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub phase_optional: Option<String>,
    /// Set to true for each step of the phase in which an agent designs. Like `phase`, only a snapshot
    /// has it. See decision 022.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub designs: Option<bool>,
    /// Members of one such phase all read the same accepted commit.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub parallel: Option<bool>,
    /// Set to true for a step in the middle of a phase that the agent of the phase must not do.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub own_agent: Option<bool>,
    /// A suggestion only. Accounts are local to the owner.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub model: Option<String>,
    pub purpose: String,
    pub read_only: bool,
    pub skills: Vec<String>,
    /// What has to be shown before the step can end.
    pub proof: String,
    /// The earlier steps whose results its worker gets. `None` means all of them.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub earlier_results: Option<Vec<String>>,
    /// Set to true for the independent review of what earlier steps changed.
    #[serde(
        default,
        deserialize_with = "not_null",
        skip_serializing_if = "Option::is_none"
    )]
    pub review: Option<bool>,
    /// Who should accept its result. It never counts by itself: the owner has to choose it for
    /// a project.
    #[serde(
        default,
        deserialize_with = "an_object",
        skip_serializing_if = "Option::is_none"
    )]
    pub accept: Option<Accept>,
}

impl Step {
    pub fn is_review(&self) -> bool {
        self.review == Some(true)
    }

    /// True if it comes before there is an approved design, because it is what makes one.
    pub fn is_design(&self) -> bool {
        self.designs == Some(true)
    }

    /// True if the agent of its phase does it, in the conversation of that phase.
    pub fn shares_agent(&self) -> bool {
        self.phase.is_some() && !self.is_review() && self.own_agent != Some(true)
    }

    /// True if no choice of the owner can leave this one out and keep `other`.
    fn is_on_with(&self, other: &Self) -> bool {
        self.optional.is_none() && (self.phase_optional.is_none() || self.phase == other.phase)
    }
}

/// Everything a task needs from a workflow. Save it with the task and never look at the pack
/// again, so a new version of the pack cannot change work that has begun.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub pack: String,
    pub pack_version: String,
    pub workflow: Workflow,
    /// The skills its steps name, with their text.
    pub skills: Vec<Skill>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PackFile {
    format: u32,
    name: String,
    version: String,
    description: String,
    skills: Vec<String>,
    workflows: Vec<String>,
    #[serde(default, deserialize_with = "not_null")]
    lead_skill: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound = "E: Deserialize<'de>")]
struct WorkflowFile<E> {
    version: String,
    name: String,
    description: String,
    #[serde(default, deserialize_with = "an_object")]
    design: Option<Design>,
    #[serde(deserialize_with = "objects")]
    phases: Vec<E>,
}

/// Only shows which of the two forms an entry has.
#[derive(Deserialize)]
struct EitherForm {
    #[serde(default, deserialize_with = "not_null")]
    steps: Option<IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PhaseFile {
    name: String,
    #[serde(default, deserialize_with = "not_null")]
    optional: Option<String>,
    #[serde(default, deserialize_with = "not_null")]
    designs: Option<bool>,
    #[serde(default, deserialize_with = "not_null")]
    parallel: Option<bool>,
    #[serde(deserialize_with = "objects")]
    steps: Vec<Step>,
}

pub fn load_packs(folders: &[PathBuf]) -> Loaded<Pack> {
    load_all(folders, Pack::load, |pack| &pack.name)
}

/// Each place is a pack, or a folder that holds packs. One without any is refused too, because
/// somebody expects something of it.
pub fn load_places(places: &[PathBuf]) -> Loaded<Pack> {
    let (mut folders, mut refused) = (Vec::new(), Vec::new());
    for place in distinct(places) {
        match packs_in(&place) {
            Ok(found) => folders.extend(found),
            Err(invalid) => refused.push(invalid),
        }
    }
    let mut loaded = load_packs(&folders);
    loaded.refused.splice(0..0, refused);
    loaded
}

fn packs_in(place: &Path) -> Result<Vec<PathBuf>, Invalid> {
    // One that cannot be read stays, so that it is refused.
    let is_pack = |folder: &PathBuf| match fs::symlink_metadata(folder.join("pack.json")) {
        Err(error) => !matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        ),
        Ok(_) => true,
    };
    if is_pack(&place.into()) {
        return Ok(vec![place.into()]);
    }
    let inside = fs::read_dir(place).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => unopened(place, MISSING),
        _ => unopened(place, &error.to_string()),
    })?;
    let inside = inside.map(|entry| entry.map(|entry| entry.path()));
    let inside = inside.collect::<Result<Vec<_>, _>>();
    let mut inside = inside.map_err(|error| unopened(place, &error.to_string()))?;
    inside.retain(is_pack);
    inside.sort();
    if inside.is_empty() {
        let why = "There is no pack.json in it, nor in a folder inside it. Give a pack, or the \
                   folder that holds your packs.";
        return Err(Invalid::new(&real(place), why));
    }
    Ok(inside)
}

impl Pack {
    pub fn load(folder: &Path) -> Result<Self, Invalid> {
        Self::read(&Folder::open(folder)?)
    }

    pub(crate) fn read(folder: &Folder) -> Result<Self, Invalid> {
        let text = folder.text("pack.json")?;
        let file: PackFile = object(&text)
            .and_then(|file| check_pack(&file).map(|()| file))
            .map_err(|why| folder.invalid("pack.json", why))?;
        let skills = file.skills.iter().map(|name| load_skill(folder, name));
        let skills = skills.collect::<Result<Vec<_>, _>>()?;
        let mut workflows: Vec<Workflow> = Vec::new();
        for id in &file.workflows {
            let new = load_workflow(folder, &file, id)?;
            if workflows.iter().any(|old| same_name(&old.name, &new.name)) {
                let why = "another workflow already has the same name";
                return Err(folder.invalid(&format!("workflows/{id}"), why));
            }
            workflows.push(new);
        }
        Ok(Self {
            folder: folder.path().into(),
            name: file.name,
            version: file.version,
            description: file.description,
            skills,
            workflows,
            lead_skill: file.lead_skill,
        })
    }

    /// `None` if this pack has no such workflow.
    pub fn snapshot(&self, workflow: &str) -> Option<Snapshot> {
        let workflow = self.workflows.iter().find(|w| w.id == workflow)?;
        let named = |skill: &&Skill| {
            let mut steps = workflow.steps.iter();
            steps.any(|step| step.skills.contains(&skill.name))
        };
        Some(Snapshot {
            pack: self.name.clone(),
            pack_version: self.version.clone(),
            workflow: workflow.clone(),
            skills: self.skills.iter().filter(named).cloned().collect(),
        })
    }

    /// The skill meant for a project's Lead. Naming one gives the Lead nothing but text.
    pub fn lead_skill(&self) -> Option<&Skill> {
        let name = self.lead_skill.as_ref()?;
        self.skills.iter().find(|skill| skill.name == *name)
    }
}

fn check_pack(file: &PackFile) -> Checked {
    check_format(file.format)?;
    check_name("name", &file.name)?;
    check_version(&file.version)?;
    check_line("description", &file.description, 1024)?;
    check_list("skills", &file.skills, MOST_SKILLS)?;
    check_list("workflows", &file.workflows, MOST_WORKFLOWS)?;
    for name in &file.skills {
        check_name("skill", name)?;
    }
    for name in &file.workflows {
        check_name("workflow", name)?;
    }
    match &file.lead_skill {
        Some(lead) => ensure(file.skills.contains(lead), || {
            format!(
                "leadSkill is {}, which is not one of this pack's skills",
                quote(lead, "")
            )
        }),
        None => Ok(()),
    }
}

fn load_skill(folder: &Folder, name: &str) -> Result<Skill, Invalid> {
    let path = format!("skills/{name}/SKILL.md");
    let text = folder.text(&path)?;
    folder.holds_only(&format!("skills/{name}"), &["SKILL.md"])?;
    let invalid = |why: String| folder.invalid(&path, why);
    let (found, description) = front_matter(&text).ok_or_else(|| {
        let why = "needs a name, a quoted one-line description and instructions";
        invalid(why.into())
    })?;
    ensure(found == name, || {
        format!("is named {} in a folder named '{name}'", quote(found, ""))
    })
    .and_then(|()| check_line("description", &description, 1024))
    .map_err(invalid)?;
    Ok(Skill {
        name: name.into(),
        description,
        text,
    })
}

fn front_matter(text: &str) -> Option<(&str, String)> {
    let (name, rest) = text
        .strip_prefix("---\nname: ")?
        .split_once("\ndescription: ")?;
    let (description, body) = rest.split_once("\n---\n")?;
    let description = serde_json::from_str(description).ok()?;
    (!body.trim().is_empty()).then_some((name, description))
}

fn load_workflow(folder: &Folder, pack: &PackFile, name: &str) -> Result<Workflow, Invalid> {
    let inside = format!("workflows/{name}");
    let recipe = format!("{inside}/workflow.json");
    let (file, steps) = read_workflow(&folder.text(&recipe)?, &pack.skills)
        .map_err(|why| folder.invalid(&recipe, why))?;
    let designs = steps.iter().any(Step::is_design);
    let files: &[_] = match designs {
        true => &["workflow.json", "brief.md", "design.md"],
        false => &["workflow.json", "design.md"],
    };
    folder.holds_only(&inside, files)?;
    let template = |name: &str, required| {
        let path = format!("{inside}/{name}");
        let text = folder.text(&path)?;
        check_text(&text, required).map_err(|why| folder.invalid(&path, why))?;
        Ok(text)
    };
    let design_template = template("design.md", REQUIRED)?;
    let brief_template = designs
        .then(|| template("brief.md", REQUIRED_IN_BRIEF))
        .transpose()?;
    Ok(Workflow {
        id: format!("{}/{name}", pack.name),
        version: file.version,
        name: file.name,
        description: file.description,
        design_template,
        brief_template,
        design: file.design,
        steps,
    })
}

/// The file, and the steps of all its phases.
fn read_workflow(
    text: &str,
    skills: &[String],
) -> Result<(WorkflowFile<EitherForm>, Vec<Step>), String> {
    let file: WorkflowFile<EitherForm> = object(text)?;
    let grouped = file.phases.iter().filter(|one| one.steps.is_some()).count();
    let (steps, places) = match grouped {
        0 => {
            let steps = object::<WorkflowFile<Step>>(text)?.phases;
            steps.iter().try_for_each(not_named)?;
            // A flat list calls its steps phases, as it always did.
            let places = (1..=steps.len()).map(|number| format!("phase {number}"));
            (steps, places.collect())
        }
        all if all == file.phases.len() => {
            in_order(object::<WorkflowFile<PhaseFile>>(text)?.phases)?
        }
        _ => {
            return Err(
                "phases mixes entries with steps and entries without. Give each its steps, or \
                        none"
                    .into(),
            );
        }
    };
    check_workflow(&file, &steps, &places, skills)?;
    Ok((file, steps))
}

/// The steps of all phases, and what the reasons call each.
fn in_order(phases: Vec<PhaseFile>) -> Result<(Vec<Step>, Vec<String>), String> {
    let names: Vec<_> = phases.iter().map(|phase| phase.name.clone()).collect();
    check_list("phases", &names, MOST_STEPS)?;
    check_design_phase(&phases)?;
    let (mut steps, mut places) = (Vec::new(), Vec::new());
    for (phase, number) in phases.into_iter().zip(1..) {
        check_line(&format!("name of phase {number}"), &phase.name, 60)?;
        if let Some(when) = &phase.optional {
            check_line(&format!("optional of phase {number}"), when, LONGEST_WHEN)?;
        }
        check_phase(&phase).map_err(|why| format!("phase {number} {why}"))?;
        for (step, at) in phase.steps.into_iter().zip(1..) {
            not_named(&step)?;
            places.push(format!("step {at} of phase {number}"));
            steps.push(Step {
                phase: Some(phase.name.clone()),
                phase_optional: phase.optional.clone(),
                designs: phase.designs,
                parallel: phase.parallel,
                ..step
            });
        }
    }
    Ok((steps, places))
}

/// The phase in which an agent designs comes before everything that needs a design, and changes
/// nothing. See decision 022.
fn check_design_phase(phases: &[PhaseFile]) -> Checked {
    for (phase, number) in phases.iter().zip(1..) {
        ensure(phase.designs != Some(false), || {
            format!("designs of phase {number} is false. Leave it out")
        })?;
        if phase.designs.is_none() {
            continue;
        }
        let no = |why: &str| Err(format!("phase {number} has designs, {why}"));
        if number != 1 {
            return no("so it has to be the first one");
        }
        let always = |phase: &PhaseFile| {
            phase.optional.is_none() && phase.steps.iter().any(|step| step.optional.is_none())
        };
        if !phases[1..].iter().any(always) {
            return no(
                "so it needs a phase after it that the design is for and that is not optional",
            );
        }
        if phase.optional.is_some() || phase.steps.iter().any(|step| step.optional.is_some()) {
            return no("so neither it nor a step in it can be optional");
        }
        if phase.steps.iter().any(|step| !step.read_only) {
            return no("so each of its steps has to be readOnly");
        }
        if phase.steps.first().is_some_and(Step::is_review) {
            return no("so its first step writes the design and cannot be a review");
        }
        if phase.steps.iter().filter(|step| step.is_review()).count() > 1 {
            return no("so at most one of its steps can be a review");
        }
        if phase.steps.iter().any(|step| step.accept.is_some()) {
            return no("and nobody accepts its steps, so leave accept out of them");
        }
    }
    Ok(())
}

/// Only a snapshot says at the step where it belongs.
fn not_named(step: &Step) -> Checked {
    ensure(step.parallel.is_none(), || {
        format!("{UNKNOWN_FIELD} 'parallel'")
    })?;
    ensure(step.designs.is_none(), || {
        format!("{UNKNOWN_FIELD} 'designs'")
    })?;
    ensure(step.phase.is_none(), || format!("{UNKNOWN_FIELD} 'phase'"))?;
    ensure(step.phase_optional.is_none(), || {
        format!("{UNKNOWN_FIELD} 'phaseOptional'")
    })
}

/// Who does a step has to be clear from the file alone.
fn check_phase(phase: &PhaseFile) -> Checked {
    let steps = &phase.steps;
    if let Some(parallel) = phase.parallel {
        ensure(
            parallel
                && (2..=4).contains(&steps.len())
                && phase.optional.is_none()
                && phase.designs.is_none()
                && steps.iter().all(|step| {
                    step.read_only
                        && step.is_review()
                        && step.optional.is_none()
                        && step.own_agent.is_none()
                }),
            || {
                "needs two to four readOnly reviews for parallel, without optional, designs or ownAgent".into()
            },
        )?;
        let names: BTreeSet<_> = steps.iter().map(|s| &s.name).collect();
        return ensure(
            steps
                .iter()
                .flat_map(|step| step.earlier_results.iter().flatten())
                .all(|name| !names.contains(name)),
            || "has earlierResults naming a parallel reviewer of the same phase".into(),
        );
    }
    let Some(first) = steps.first() else {
        return Err("has no steps".into());
    };
    ensure(first.own_agent.is_none(), || {
        "begins with a step that has ownAgent. Its first step begins the agent of the phase anyway"
            .into()
    })?;
    ensure(!first.is_review() || steps.len() == 1, || {
        "begins with a review, and nobody goes on from a review. Give the review a phase of its own"
            .into()
    })?;
    ensure(
        !(steps.iter()).any(|step| step.is_review() && step.own_agent.is_some()),
        || {
            "has ownAgent on a review. A review always has an agent of its own, so leave it out"
                .into()
        },
    )?;
    ensure(steps.iter().any(|step| step.optional.is_none()), || {
        "has only optional steps, so it could be on with nothing to do. Give the phase optional, or \
         leave it out of one step"
            .into()
    })
}

fn check_workflow(
    file: &WorkflowFile<EitherForm>,
    steps: &[Step],
    places: &[String],
    skills: &[String],
) -> Checked {
    check_version(&file.version)?;
    check_line("name", &file.name, 60)?;
    check_line("description", &file.description, 1024)?;
    ensure(!steps.is_empty(), || "phases is empty".into())?;
    let names: Vec<_> = steps.iter().map(|step| step.name.clone()).collect();
    let all = match steps[0].phase {
        Some(_) => "steps of all phases",
        None => "phases",
    };
    check_list(all, &names, MOST_STEPS)?;
    let stays = |step: &Step| step.optional.is_none() && step.phase_optional.is_none();
    ensure(steps.iter().any(stays), || {
        "phases has only optional ones, so a task could be left with nothing to do".into()
    })?;
    // What the agent of the phase has done or was told, by place.
    let mut known = BTreeSet::new();
    for (position, step) in steps.iter().enumerate() {
        orchard_core::needs_person::check_actions(&step.name, &step.ask_me)?;
        let place = &places[position];
        check_line(&format!("name of {place}"), &step.name, 60)?;
        let field = |field| format!("{field} of {place}");
        check_line(&field("purpose"), &step.purpose, 2000)?;
        check_line(&field("proof"), &step.proof, 1000)?;
        if let Some(when) = &step.optional {
            check_line(&field("optional"), when, LONGEST_WHEN)?;
        }
        check_list(&field("skills"), &step.skills, MOST_SKILLS)?;
        if let Some(missing) = step.skills.iter().find(|s| !skills.contains(s)) {
            let field = field("skills");
            return Err(format!(
                "{field} holds {}, which this pack does not list",
                quote(missing, "")
            ));
        }
        if let Some(model) = &step.model {
            check_line(&field("model"), model, 128)?;
            ensure(
                !step.shares_agent()
                    || steps[..position].iter().all(|other| {
                        !other.shares_agent()
                            || other.phase != step.phase
                            || other.model.as_ref().is_none_or(|m| m == model)
                    }),
                || format!("{} differs within one conversation", field("model")),
            )?;
        }
        let earlier = field("earlierResults");
        let wanted = step.earlier_results.as_deref().unwrap_or_default();
        check_list(&earlier, wanted, MOST_STEPS)?;
        if let Some(missing) = wanted.iter().find(|w| !names[..position].contains(w)) {
            return Err(format!(
                "{earlier} holds {}, which is not an earlier {}",
                quote(missing, ""),
                word_for(step)
            ));
        }
        let begins = position == 0 || steps[position - 1].phase != step.phase;
        if begins {
            known.clear();
        }
        if step.shares_agent() {
            let is_told = |at: &usize| match &step.earlier_results {
                Some(wanted) => wanted.contains(&names[*at]),
                None => true,
            };
            ensure(known.iter().all(is_told), || {
                format!(
                    "{earlier} leaves out a result that the agent of this phase knows already. Name \
                     it too, or give the step ownAgent"
                )
            })?;
            known.extend((0..position).filter(is_told));
            known.insert(position);
        }
        ensure(step.own_agent != Some(false), || {
            format!("{} is false. Leave it out", field("ownAgent"))
        })?;
        ensure(step.own_agent.is_none() || step.phase.is_some(), || {
            format!(
                "{} is only for a step inside a phase. In a flat list each has an agent of its own",
                field("ownAgent")
            )
        })?;
        let changes = |step: &Step| !step.read_only;
        let last_change = steps[..=position].iter().rposition(changes);
        ensure(step.review != Some(false), || {
            format!("{} is false. Leave it out", field("review"))
        })?;
        // What a review in the design phase reads is the design, and that phase begins with one.
        let reviews_work = step.is_review() && !step.is_design();
        ensure(
            !reviews_work || last_change.is_some_and(|at| at < position),
            || {
                let (review, kind) = (field("review"), word_for(step));
                format!("{review} needs a readOnly {kind} after one that may change files")
            },
        )?;
        let mut before = steps[..position].iter();
        let always = before.any(|one| changes(one) && one.is_on_with(step));
        ensure(!reviews_work || always, || {
            let review = field("review");
            format!(
                "{review} could be left with nothing to review, because all before it that may \
                     change files is optional"
            )
        })?;
        if let Some(accept) = &step.accept {
            let since = last_change.unwrap_or(0)..=position;
            let reviewed = since.clone().any(|at| steps[at].review.is_some());
            let mut on = since.filter(|at| steps[*at].review.is_some());
            let always = on.any(|at| at == position || steps[at].is_on_with(step));
            check_accept(accept, reviewed, always)
                .map_err(|why| format!("accept of {place} {why}"))?;
        }
    }
    Ok(())
}

/// What a reason calls a step, so that the writer of a flat list finds their own word again.
fn word_for(step: &Step) -> &'static str {
    match step.phase {
        Some(_) => "step",
        None => "phase",
    }
}

/// `reviewed` is true if a step that is marked as the review came after the last change, `always` if
/// no choice of the owner leaves that one out and keeps this step.
fn check_accept(accept: &Accept, reviewed: bool, always: bool) -> Checked {
    let needs = match (&accept.needs, accept.decides) {
        (None, Decides::Owner) => return Ok(()),
        (Some(_), Decides::Owner) => {
            return Err("has needs, which are only for the Lead".into());
        }
        (None, _) => return Err("lacks needs. Write [] if there are none".into()),
        (Some(needs), _) => needs,
    };
    let twice = (needs.iter().enumerate()).any(|(at, need)| needs[..at].contains(need));
    ensure(!twice, || "names one of its needs twice".into())?;
    ensure(
        reviewed || !needs.contains(&Need::IndependentReview),
        || "needs independent_review, but nothing after the last change has review".into(),
    )?;
    ensure(always || !needs.contains(&Need::IndependentReview), || {
        "needs independent_review, but the review is optional, so it could be off".into()
    })
}

/// Later edits are compared by section, so a protected heading must be written exactly one way, and
/// nothing may hide one from a reader.
///
/// `required` is how many of the protected sections it has to have.
fn check_text(text: &str, required: usize) -> Checked {
    ensure(text.lines().next() != Some("---"), || {
        "starts with ---. Some readers hide what follows as settings, so start with text".into()
    })?;
    let mut seen = Vec::new();
    let mut above = "";
    for (line, at) in text.lines().zip(1..) {
        ensure(!could_be_title(above) || !is_underline(line), || {
            let above = at - 1;
            format!(
                "line {above} could be underlined by the next line. Leave an empty line between"
            )
        })?;
        above = line;
        ensure(!has_html(line), || {
            for comment in text.split("<!--").skip(1) {
                let body = comment.split("-->").next().unwrap_or_default();
                for line in body.lines() {
                    if let Some(name) = inside(line).strip_prefix('#').and_then(protected_name) {
                        return format!(
                            "move \"## {name}\" outside the HTML comment and remove the comment"
                        );
                    }
                }
            }
            format!("line {at} could start HTML or a comment, which could hide a heading")
        })?;
        let inner = inside(line);
        ensure(
            !inner.starts_with("```") && !inner.starts_with("~~~"),
            || "has a code block, which could hide a heading".into(),
        )?;
        let name = inner.strip_prefix('#').and_then(protected_name);
        let Some(name) = name else {
            continue;
        };
        ensure(line == format!("## {name}"), || {
            format!("line {at} must be written \"## {name}\"")
        })?;
        ensure(!seen.contains(&name), || {
            format!("has the section {name} twice")
        })?;
        seen.push(name);
    }
    let mut required = PROTECTED[..required].iter();
    match required.find(|name| !seen.contains(name)) {
        Some(missing) => Err(format!("needs a section \"## {missing}\"")),
        None => Ok(()),
    }
}

/// What a line holds after the marks of quotes and lists.
fn inside(line: &str) -> &str {
    line.trim_start_matches(|c: char| {
        c.is_whitespace() || c.is_ascii_digit() || ">-*+.)".contains(c)
    })
}

/// A browser takes `<` for text only if a space, a digit or the like follows.
fn has_html(line: &str) -> bool {
    let mut after = line.split('<').skip(1);
    after.any(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic() || "!/?".contains(c)))
}

fn unquoted(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace() || c == '>')
}

/// Below text, Markdown makes a heading of this. It joins all lines above it into the title, so
/// no single line has to show a protected name.
fn is_underline(line: &str) -> bool {
    let line = unquoted(line);
    let only = |c| line.chars().all(|found| found == c);
    !line.is_empty() && (only('-') || only('='))
}

/// Anything but an empty line and one that only separates.
fn could_be_title(line: &str) -> bool {
    let marks: Vec<char> = unquoted(line)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let separates = |mark| marks.len() >= 3 && marks.iter().all(|found| *found == mark);
    !marks.is_empty() && !['-', '*', '_'].into_iter().any(separates)
}

#[cfg(test)]
mod tests {
    use super::{REQUIRED, REQUIRED_IN_BRIEF, check_text};

    fn check_design(text: &str) -> crate::Checked {
        check_text(text, REQUIRED)
    }

    #[test]
    fn a_brief_needs_only_its_outcome() {
        assert_eq!(check_text("## Outcome", REQUIRED_IN_BRIEF), Ok(()));
        let why = check_text("## Scope", REQUIRED_IN_BRIEF).unwrap_err();
        assert!(why.contains("## Outcome"), "{why}");
        assert!(check_design("## Outcome").is_err());
    }

    #[test]
    fn inline_comment_names_hidden_scope() {
        let why = check_design("## Outcome\n## Acceptance\n<!-- ## Scope -->").unwrap_err();
        assert!(why.contains("## Scope"), "{why}");
    }

    #[test]
    fn multiline_comment_names_hidden_acceptance() {
        let why = check_design("## Outcome\n<!--\n## Acceptance\n-->\n## Scope").unwrap_err();
        assert!(why.contains("## Acceptance"), "{why}");
    }

    #[test]
    fn quote_names_hidden_outcome() {
        let why = check_design("> ## Outcome\n## Acceptance\n## Scope").unwrap_err();
        assert!(why.contains("## Outcome"), "{why}");
    }
}
