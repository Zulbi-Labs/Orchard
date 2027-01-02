//! The editor supplies only text and order. Roles and skills come from the kept source.
use super::*;

pub const BUILD: &str = "engineering/build-a-change";

pub struct EditStep<'a> {
    pub id: Option<&'a str>,
    pub name: &'a str,
    pub lane: &'a str,
    pub purpose: &'a str,
    pub proof: &'a str,
}

fn preset(name: &str) -> bool {
    name == "Read through"
        || name
            .strip_prefix("Read through ")
            .is_some_and(|n| n.parse::<u32>().is_ok_and(|i| i >= 2 && i.to_string() == n))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Origins {
    pub step_ids: Vec<String>,
    optional_verify: Option<String>,
}

impl Origins {
    pub fn supplied(snapshot: &Snapshot, fingerprint: &str) -> Self {
        let steps = &snapshot.workflow.steps;
        let step_ids: Vec<_> = (0..steps.len())
            .map(|i| format!("pack/{fingerprint}/{i}"))
            .collect();
        let optional_verify = steps
            .iter()
            .position(|s| s.name == "Verify" && s.optional.is_some())
            .map(|i| step_ids[i].clone());
        Self {
            step_ids,
            optional_verify,
        }
    }

    pub fn removable(&self, i: usize) -> bool {
        let id = &self.step_ids[i];
        id.starts_with("added/") || self.optional_verify.as_ref() == Some(id)
    }
}

fn required(lane: &[Step], first: &str, review: &str, design: bool) -> Checked {
    let need = |name: &str| format!("{name} is required in its original role.");
    let head = lane.first().ok_or_else(|| need(first))?;
    ensure(
        head.name == first
            && head.optional.is_none()
            && !head.is_review()
            && head.read_only == design,
        || format!("{} cannot take the place of {first}.", head.name),
    )?;
    let at = lane
        .iter()
        .position(|s| s.name == review && s.is_review() && s.read_only && s.optional.is_none())
        .ok_or_else(|| need(review))?;
    ensure(
        lane[at + 1..].iter().all(|s| s.read_only) && (!design || at + 1 == lane.len()),
        || format!("{review} must follow the last change."),
    )
}

impl Snapshot {
    pub fn edited(&self, origins: &Origins, edits: &[EditStep<'_>]) -> Result<Self, String> {
        let w = &self.workflow;
        ensure(w.id == BUILD, || {
            "Only Build a change can be copied.".into()
        })?;
        ensure(origins.step_ids.len() == w.steps.len(), || {
            "This copy has missing step identities.".into()
        })?;
        for (i, step) in w.steps.iter().enumerate() {
            ensure(
                origins.removable(i)
                    || edits
                        .iter()
                        .any(|e| e.id == Some(origins.step_ids[i].as_str())),
                || format!("{} is required.", step.name),
            )?;
        }
        let mut design = Vec::new();
        let mut build = Vec::new();
        for edit in edits {
            let name = edit.name;
            let original = edit
                .id
                .and_then(|id| origins.step_ids.iter().position(|key| key == id));
            let mut step = match original.map(|i| &w.steps[i]) {
                Some(step) if step.name == name && step.phase.as_deref() == Some(edit.lane) => {
                    step.clone()
                }
                None if edit.id.is_none() && preset(name) && edit.lane == "Build" => Step {
                    ask_me: vec![],
                    name: name.into(),
                    phase: None,
                    phase_optional: None,
                    designs: None,
                    parallel: None,
                    optional: None,
                    review: None,
                    own_agent: Some(true),
                    skills: vec![],
                    purpose: String::new(),
                    proof: String::new(),
                    model: None,
                    accept: None,
                    earlier_results: None,
                    read_only: true,
                },
                _ => return Err(format!("{name} cannot be added to {}.", edit.lane)),
            };
            let lane = match edit.lane {
                "Design" if build.is_empty() && step.is_design() => &mut design,
                "Build" if !step.is_design() => &mut build,
                _ => return Err(format!("{name} must stay in its phase.")),
            };
            ensure(step.phase_optional.is_none(), || {
                format!("{name} needs a required phase.")
            })?;
            step.phase = None;
            step.designs = None;
            step.purpose = edit.purpose.into();
            step.proof = edit.proof.into();
            lane.push(step);
        }
        required(&design, "Draft the design", "Review the design", true)?;
        required(&build, "Implement", "Review", false)?;
        if let Some(verify) = build.iter().find(|s| s.name == "Verify") {
            ensure(verify.read_only && verify.own_agent == Some(true), || {
                "Verify needs its own read-only agent.".into()
            })?;
        } else if origins.optional_verify.is_none() {
            return Err("Verify is required.".into());
        }
        let phase = |name: &str, designs, steps| PhaseFile {
            name: name.into(),
            designs,
            parallel: None,
            optional: None,
            steps,
        };
        let (steps, _) = in_order(vec![
            phase("Design", Some(true), design),
            phase("Build", None, build),
        ])?;
        let file = WorkflowFile {
            name: w.name.clone(),
            version: w.version.clone(),
            description: w.description.clone(),
            design: w.design.clone(),
            phases: vec![],
        };
        let skills: Vec<_> = self.skills.iter().map(|s| s.name.clone()).collect();
        let places: Vec<_> = steps.iter().map(|s| s.name.clone()).collect();
        check_workflow(&file, &steps, &places, &skills)?;
        check_text(&w.design_template, REQUIRED)?;
        check_text(
            w.brief_template.as_deref().unwrap_or_default(),
            REQUIRED_IN_BRIEF,
        )?;
        let mut copy = self.clone();
        copy.workflow.steps = steps;
        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(original: &Snapshot) -> Result<Snapshot, String> {
        let origins = Origins::supplied(original, "supplied");
        let steps = original
            .workflow
            .steps
            .iter()
            .enumerate()
            .map(|(i, step)| EditStep {
                id: Some(&origins.step_ids[i]),
                name: &step.name,
                lane: step.phase.as_deref().unwrap(),
                purpose: &step.purpose,
                proof: &step.proof,
            })
            .collect::<Vec<_>>();
        original.edited(&origins, &steps)
    }

    #[test]
    fn each_required_role_survives_every_path_and_model_suggestions_stay() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/engineering");
        let mut original = Pack::load(&path).unwrap().snapshot(BUILD).unwrap();
        original.workflow.steps[2].model = Some("small".into());
        assert_eq!(save(&original).unwrap(), original);
        for (index, field) in [
            (0, "write"),
            (1, "review"),
            (1, "optional"),
            (2, "optional"),
            (2, "read"),
            (3, "shared"),
            (4, "review"),
            (4, "optional"),
            (4, "write"),
        ] {
            let mut forged = original.clone();
            let step = &mut forged.workflow.steps[index];
            match field {
                "write" => step.read_only = false,
                "read" => step.read_only = true,
                "review" => step.review = None,
                "shared" => step.own_agent = None,
                _ => step.optional = Some("Skip it".into()),
            }
            let name = step.name.clone();
            let reason = save(&forged).unwrap_err();
            assert!(reason.contains(&name), "{name} {field}: {reason}");
        }
    }
}
