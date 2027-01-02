// Decides: rights, start
//! What can go ahead without a tap after the owner resumes the project.
//! A later look at the source can still stop an action.

use orchard_core::{
    artifact::Value,
    merging::confirmed::Step,
    resume::Forecast,
    rollout::{WaitFor, percent},
};
use orchard_store::{self as store, ProjectView, TaskLine};

use super::{Orchard, Reply, SPACE, runs::now, show::title_of};
use crate::types::{StoppedRepair, WouldGoOn};

fn wait(when: Forecast) -> String {
    match when {
        Forecast::When(reason) => format!(" when {reason}"),
        Forecast::Now => String::new(),
        Forecast::NotAutomatic => unreachable!("the store only returns automatic actions"),
    }
}

struct Preview {
    all: super::kinds::AllKinds,
    artifacts: Vec<store::ArtifactView>,
    reader_waits: std::collections::BTreeMap<String, Vec<String>>,
    then: store::AfterPause,
}

impl Orchard {
    async fn read_for_resume(&self, project: &ProjectView) -> Reply<Preview> {
        let all = self.all_kinds().await?;
        let artifacts = self.store.artifacts(SPACE).await?;
        // Missing evidence leaves a stored schedule or rule unchecked.
        let mut places = vec![];
        for there in &artifacts {
            if let Some(known) = all.named(&there.kind)
                && known.may_run()
            {
                places.push(store::PauseArtifact {
                    id: there.id.clone(),
                    kind: known.of_kind(there),
                    places: known.draft_places(there),
                    flags: vec![],
                });
            }
        }
        let mut reader_waits = std::collections::BTreeMap::new();
        let of = store::RolloutsOf::Project(&project.id);
        for one in self.store.rollouts_there(SPACE, of).await? {
            let place = places.iter_mut().find(|place| place.id == one.flag);
            let way = artifacts
                .iter()
                .find(|there| there.id == one.flag)
                .and_then(|there| {
                    let known = all.named(&there.kind)?;
                    super::rollouts::way(known, there, &one.schedule).ok()
                });
            if let (Some(place), Some(way)) = (place, way) {
                let mut reader = None;
                if let Some(logs) = &one.logs
                    && let Ok(account) = self.account(&logs.agent.account).await
                    && self
                        .model_confirmed(&account, &logs.agent.asks)
                        .await
                        .unwrap_or(false)
                {
                    let mut policy = self.tools.policy(&account);
                    let mut waits = vec![];
                    if self.tools.awaiting_sign_in(&account.id) {
                        policy.provider_allowed = true;
                        waits.push("Orchard can confirm the sign-in".to_string());
                    }
                    if let Some(percent) = super::limits::keeps(&account).percent
                        && self.known_to_be_kept(&account).await?.is_some()
                    {
                        waits.push(format!("it can leave the {percent}% you keep"));
                    }
                    if self.take_room(0).is_err() {
                        waits.push("there is room on the disk".to_string());
                    }
                    reader_waits.insert(one.id.clone(), waits);
                    reader = Some(policy);
                }
                place.flags.push(store::PauseFlag {
                    id: one.id,
                    turn: one.turn,
                    now: self.clock(),
                    digest: way.digest,
                    reader,
                });
            }
        }
        super::fault::point("flags for resume");
        let then = self
            .store
            .after_pause(SPACE, &project.id, project.pause.number, &places, now())
            .await?;
        Ok(Preview {
            all,
            artifacts,
            reader_waits,
            then,
        })
    }

    pub(super) async fn after_pause(
        &self,
        project: &ProjectView,
        tasks: &[TaskLine],
        shown: &std::collections::BTreeSet<&str>,
    ) -> Reply<(Vec<store::SendingView>, Vec<WouldGoOn>, Vec<StoppedRepair>)> {
        let mut preview = self.read_for_resume(project).await?;
        for _ in 0..2 {
            if preview.then.changed_flags.is_empty() {
                break;
            }
            preview = self.read_for_resume(project).await?;
        }
        let Preview {
            all,
            artifacts,
            mut reader_waits,
            then,
        } = preview;
        let store::AfterPause {
            starts,
            retries,
            stopped_repairs,
            checking,
            flags,
            unchecked_flags,
            changed_flags,
            openings,
            rules,
            unchecked,
            confirmed,
        } = then;
        let mut actions = vec![];
        let mut add = |id, about, task: String, says| {
            actions.push(WouldGoOn {
                asks_again: None,
                id,
                about,
                title: title_of(tasks, &task),
                task_id: task,
                says,
            });
        };
        for one in &checking {
            add(
                one.id.clone(),
                one.what.commit.clone(),
                one.task.clone(),
                format!(
                    "Sending {} to {} can't be checked now. It may go on after Resume.",
                    one.what.branch, one.what.repository
                ),
            );
        }
        for one in retries.iter().chain(&checking) {
            let steps = self.following_resume(&one.task, project, &one.what).await?;
            if !steps.is_empty() {
                add(
                    one.id.clone(),
                    one.what.commit.clone(),
                    one.task.clone(),
                    format!(
                        "After opening the pull request in {}, Orchard may {}.",
                        one.what.repository,
                        super::who_may::following_words(&steps)
                    ),
                );
            }
        }
        for one in openings {
            if let Some(says) = self.opening_after_pause(&one, project).await? {
                add(one.line, one.result, one.task, says);
            }
        }
        let find = |id: &str| {
            artifacts
                .iter()
                .find(|one| one.id == id)
                .ok_or_else(|| super::owner::outdated("the project"))
        };
        for one in unchecked {
            let words = super::who_may::unchecked_rules(
                std::iter::once(one.action.as_str()),
                one.return_to.as_deref(),
            );
            add(
                one.artifact,
                one.action,
                one.task,
                format!("“{}” · {words}", one.title),
            );
        }
        for (id, one, mut decision) in rules {
            let there = find(&id)?;
            let known = all
                .named(&there.kind)
                .expect("only approved artifact types supplied");
            let Some(action) = known.action_at(there, &one.rule.action) else {
                let words = super::who_may::unchecked_rules(
                    std::iter::once(one.rule.action.as_str()),
                    there.place.before.as_deref(),
                );
                add(
                    id,
                    one.rule.action,
                    one.task,
                    format!("“{}” · {words}", there.title),
                );
                continue;
            };
            decision.at_action(&action, &one.fields);
            let when = match Forecast::rule(&decision) {
                Forecast::NotAutomatic => continue,
                forecast @ (Forecast::Now | Forecast::When(_)) => wait(forecast),
            };
            let says = format!(
                "Orchard can run “{}” on “{}”{when}.",
                action.title, there.title
            );
            add(id, one.rule.action, one.task, says);
        }
        for (id, task, step, forecast) in confirmed {
            let there = find(&id)?;
            // A waiting confirmation names its eventual merge. A draft must first be made ready.
            let what = match (step, there.fields.get("draft")) {
                (Step::MakeReady, _) | (Step::Merge, Some(Value::YesNo(true))) => {
                    "mark ready and then merge"
                }
                (Step::Merge, _) => "merge",
            };
            let when = wait(forecast);
            add(
                id,
                there.version.clone(),
                task,
                format!("Orchard can {what} “{}”{when}.", there.title),
            );
        }
        for one in changed_flags.into_iter().chain(unchecked_flags) {
            let mut says = format!(
                "The schedule for “{}” can't be checked now. It may go on after Resume.",
                one.title
            );
            if one.reads {
                says.push_str(" An agent may read the logs.");
            }
            add(one.id, one.turn.to_string(), one.task, says);
        }
        for one in flags {
            let share = percent(one.to);
            let when = match one.waits {
                WaitFor::Checks => "if its checks pass",
                WaitFor::Merge => "once the change is merged, live and passing its checks",
                WaitFor::Release => "once the change is live and its checks pass",
                WaitFor::Flag => "once Orchard can read the flag and its checks pass",
                WaitFor::Move => "once Orchard confirms the current move and its checks pass",
                WaitFor::Retry => "on its next try if its checks pass",
                WaitFor::Logs => "once the logs and other checks are clear",
            };
            let mut says = if one.moves {
                format!("Orchard can raise “{}” to {share} {when}.", one.title)
            } else {
                format!(
                    "Raising “{}” to {share} still needs your approval.",
                    one.title
                )
            };
            if one.reads {
                let mut waits = reader_waits.remove(&one.id).unwrap_or_default();
                if one.reader_limited {
                    waits.push("its limit resets".into());
                }
                if one.reader_busy {
                    waits.push("Orchard confirms the previous reader stopped".into());
                }
                if waits.is_empty() {
                    says.push_str(" An agent can read the logs before that step.");
                } else {
                    says.push_str(&format!(
                        " An agent can read the logs once {}.",
                        waits.join(" and ")
                    ));
                }
            } else if one.may_read_later {
                says.push_str(" An agent may read the logs as this schedule continues.");
            }
            add(one.id, one.shown, one.task, says);
        }
        // Only the exact starts above are compared by the Resume tap.
        for (phase, (task, cause)) in starts {
            if shown.contains(phase.as_str()) {
                continue;
            }
            let name = tasks
                .iter()
                .flat_map(|one| &one.phases)
                .find(|one| one.id == phase)
                .map_or("this step", |one| one.name.as_str());
            let what = match cause {
                store::StartAfterPause::Approved => "The approved start",
                store::StartAfterPause::News => "The wait for news",
                store::StartAfterPause::Limit => "The wait for the limit to reset",
            };
            add(
                phase,
                what.into(),
                task,
                format!("{what} for “{name}” can't be checked now. It may go on after Resume."),
            );
        }
        let stopped = stopped_repairs
            .into_iter()
            .map(|(task_id, why)| StoppedRepair {
                title: title_of(tasks, &task_id),
                task_id,
                why: why.into(),
            })
            .collect();
        Ok((retries, actions, stopped))
    }
}
