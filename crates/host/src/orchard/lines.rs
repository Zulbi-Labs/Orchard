//! What the page shows about several changes of one task, and what it sends back about them with an
//! approval. The store has the rules, see decision 024.

use orchard_store::{ChangeShown, ChangesNamed, ChangesShown, LineView, Stays, TaskView};

use super::{Orchard, Reply, SPACE};
use crate::types::{ChangeOut, NamedChange, NamedChanges, ReadChanges, Task};

/// The pull request of a change that is open now.
pub(super) fn open_number(line: &LineView) -> Option<i64> {
    line.sending.as_ref()?.state.open_number()
}

/// What stays outside of a change on which nobody works any more. Orchard closes nothing by itself.
pub(super) fn stays_outside(stays: Stays) -> String {
    match stays {
        Some(number) => {
            format!("Pull request #{number} stays open at GitHub until somebody closes it there.")
        }
        None => {
            "Sending it has not finished, so a branch or a pull request of it may be at GitHub."
                .into()
        }
    }
}

/// `None` if the design names no changes and the task never had more than one.
fn shown(view: &TaskView, named: Result<ChangesNamed, String>) -> Option<NamedChanges> {
    let named = match named {
        Ok(named) => named,
        Err(why) => {
            return Some(NamedChanges {
                changes: vec![],
                out: vec![],
                if_starts: None,
                wrong: Some(why),
            });
        }
    };
    if named.changes.is_empty() {
        return None;
    }
    let titles = named.changes.iter().map(|one| (&*one.name, &*one.title));
    let titles: Vec<_> = titles.collect();
    let changes = named.changes.iter().zip(&named.lines).map(|(one, line)| {
        let there = line.as_deref().and_then(|line| view.line(line));
        let says = match there {
            None => "New",
            Some(there) if named.merged.contains(&there.id) => "Merged already",
            Some(there) if named.back.contains(&there.id) => "Comes back",
            Some(there) if named.goes_on.as_ref() == Some(&there.id) => {
                "Goes on with the work so far"
            }
            Some(_) => "Stays",
        };
        let below = titles
            .iter()
            .find(|(name, _)| one.stands_on.as_deref() == Some(*name));
        NamedChange {
            name: one.name.clone(),
            title: one.title.clone(),
            says: match below {
                Some((_, title)) => format!("{says}, after “{title}” is accepted"),
                None => says.into(),
            },
            anew: named.starts_anew(line.as_ref()).then_some(true),
            accepted_steps: line.as_ref().and_then(|id| named.accepted.get(id)).cloned(),
            merged: there
                .is_some_and(|there| named.merged.contains(&there.id))
                .then_some(true),
            id: line.clone(),
            stands_on: below.map(|(_, title)| (*title).to_owned()),
        }
    });
    let out = named.out.iter().filter_map(|id| view.line(id)).map(|line| {
        // The same look that the tap is compared with, and not that of `view`.
        let stays = named.stay.iter().find(|(id, _)| *id == line.id);
        let stays = stays.map(|(_, stays)| *stays);
        let kept = stays.map_or_else(|| "What was done stays in Orchard.".into(), stays_outside);
        let says = format!("Nobody works on it any more. {kept}");
        ChangeOut {
            id: line.id.clone(),
            pull_request: stays.flatten(),
            unfinished: (stays == Some(None)).then_some(true),
            title: (line.title.as_ref()).map_or_else(|| view.summary.title.clone(), Clone::clone),
            says,
        }
    });
    let changes: Vec<_> = changes.collect();
    let anew = changes.iter().filter(|one| one.anew == Some(true));
    let back = anew.clone().filter(|one| one.id.is_some()).count();
    let which = match (changes.len(), anew.count(), back) {
        (1, _, _) | (_, 0, _) => None,
        (_, 1, 0) => Some("the new change"),
        (_, 1, _) => Some("the change that comes back"),
        (_, _, 0) => Some("the new changes"),
        (_, n, back) if back == n => Some("the changes that come back"),
        _ => Some("the changes that are new or come back"),
    };
    Some(NamedChanges {
        if_starts: which.map(|what| format!("What you let start by itself counts for {what} too.")),
        changes,
        out: out.collect(),
        wrong: None,
    })
}

/// What the owner read about them, as it comes back with the approval.
#[derive(Default)]
pub(super) struct Read {
    named: Vec<ChangeShown>,
    out: Vec<String>,
    merged: Vec<String>,
    stay: Vec<(String, Stays)>,
    left_out: Vec<String>,
}

impl Read {
    pub fn of(read: Option<ReadChanges>) -> Self {
        let Some(read) = read else {
            return Self::default();
        };
        let merged = read.named.iter().filter(|one| one.merged == Some(true));
        let merged = merged.filter_map(|one| one.id.clone()).collect();
        let stay = read.out.iter().filter_map(|one| {
            let stays = one.pull_request.map(Some);
            let stays = stays.or((one.unfinished == Some(true)).then_some(None))?;
            Some((one.id.clone(), stays))
        });
        let named = read.named.into_iter().map(|one| (one.name, one.id));
        Self {
            merged,
            stay: stay.collect(),
            named: named.collect(),
            out: read.out.into_iter().map(|one| one.id).collect(),
            left_out: read.left_out,
        }
    }

    pub fn shown(&self) -> ChangesShown<'_> {
        ChangesShown {
            named: &self.named,
            out: &self.out,
            merged: &self.merged,
            stay: &self.stay,
            left_out: &self.left_out,
        }
    }
}

impl Orchard {
    /// An unsent brief can be newer than the design on the approval card.
    pub(super) async fn changes_for_approval(
        &self,
        view: &TaskView,
    ) -> Reply<Option<Result<ChangesNamed, String>>> {
        let revision = match &view.summary.designing {
            Some(designing) => {
                let Some(design) = designing.versions.last() else {
                    return Ok(None);
                };
                design.revision
            }
            None => view.summary.revision,
        };
        let named = self
            .store
            .changes_named(SPACE, &view.summary.id, revision)
            .await?;
        Ok(Some(named))
    }

    pub(super) async fn with_named_changes(&self, mut task: Task, view: &TaskView) -> Reply<Task> {
        // A brief that an agent designs from names nothing, whatever it says.
        let design = match &task.designing {
            Some(designing) => designing.design.as_ref(),
            None => Some(&task.design.latest),
        };
        let Some(design) = design else {
            return Ok(task);
        };
        if task
            .design
            .publication
            .as_ref()
            .is_none_or(|p| p.revision != design.number)
        {
            task.behind = self.behind(&view.summary.id, design).await?;
        }
        if let Some(named) = self.changes_for_approval(view).await? {
            task.names_changes = shown(view, named);
        }
        Ok(task)
    }
}

/// A single change is flattened on the page. Its merge still counts, even if
/// the design does not name it, or names only a replacement.
pub(super) fn approval_plan(
    view: &TaskView,
    named: Option<ChangesNamed>,
    off: &str,
) -> crate::types::ApprovalPlan {
    use crate::types::{ApprovalCopy, ApprovalPlan};
    use orchard_core::{phase::Status, tries::MOST};
    use std::collections::{BTreeMap, BTreeSet};

    let disabled: BTreeSet<_> = off.split(',').collect();
    let mut available = Vec::new();
    let mut open = Vec::new();
    let mut workflow = BTreeMap::new();
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let active = view
        .summary
        .phases
        .iter()
        .filter(|step| !step.designs)
        .map(|step| {
            (
                step.number,
                &step.id,
                &step.name,
                step.line.as_ref(),
                step.status == Status::Done,
            )
        });
    let inactive = view
        .summary
        .off
        .iter()
        .filter(|step| step.line.is_some())
        .map(|step| (step.number, &step.id, &step.name, step.line.as_ref(), false));
    for (number, id, name, line, done) in active.chain(inactive) {
        let Some(line) = line
            .and_then(|id| view.line(id))
            .filter(|line| !line.is_out)
        else {
            continue;
        };
        let excluded = named
            .as_ref()
            .is_some_and(|n| n.out.contains(&line.id) || n.merged.contains(&line.id));
        let starts = !done && !line.is_merged && !excluded;
        if starts || !workflow.contains_key(&number) {
            workflow.insert(number, (id, name));
        }
        if starts {
            available.push(id.clone());
            if !disabled.contains(id.as_str()) {
                open.push(id.clone());
                groups.entry(&line.id).or_default().push(name);
            }
        }
    }
    let mut returning = Vec::new();
    let mut copies = Vec::new();
    let mut all: Vec<_> = groups.into_values().collect();
    if let Some(named) = named {
        for (change, line) in named.changes.iter().zip(&named.lines) {
            if !named.starts_anew(line.as_ref()) {
                // A merge keeps the steps closed, but restoring the result can still have effects.
                if let Some(id) = line
                    && named.merged.contains(id)
                    && view.line(id).is_some_and(|one| one.is_out)
                {
                    returning.push(id.clone());
                }
                continue;
            }
            let accepted = line.as_ref().and_then(|id| named.accepted.get(id));
            let mut steps = Vec::new();
            let mut names = Vec::new();
            for &(id, name) in workflow.values() {
                if accepted.is_some_and(|done| done.contains(name)) {
                    continue;
                }
                if !available.contains(id) {
                    available.push(id.clone());
                }
                if !disabled.contains(id.as_str()) {
                    steps.push(id.clone());
                    names.push(name);
                }
            }
            if !steps.is_empty() {
                copies.push(ApprovalCopy {
                    title: change.title.clone(),
                    steps,
                });
                all.push(names);
            } else if let Some(id) = line {
                returning.push(id.clone());
            }
        }
    }
    let snapshot = super::brief::snapshot(view);
    let parts = super::optional::of_task(view, snapshot.as_ref().ok()).unwrap_or_default();
    let mut reviewers = 0;
    let mut runs = vec![0; MOST as usize + 1];
    let mut review_runs = runs.clone();
    for steps in &all {
        let mut sizes = BTreeMap::new();
        for group in parts
            .iter()
            .filter(|p| steps.contains(&&p.name))
            .filter_map(|p| p.review_group.as_ref())
        {
            *sizes.entry(group).or_insert(0_i64) += 1;
        }
        let size = sizes.values().copied().max().unwrap_or(0);
        let members = sizes.values().sum::<i64>();
        reviewers += members;
        for tries in 0..=MOST {
            runs[tries as usize] += steps.len() as i64 + size.max(1) * tries;
            review_runs[tries as usize] += members + size * tries;
        }
    }
    ApprovalPlan {
        busy: None,
        effects: None,
        available,
        open,
        copies,
        returning: (!returning.is_empty()).then_some(returning),
        runs,
        reviewers,
        review_runs,
        changes: all.len(),
    }
}
