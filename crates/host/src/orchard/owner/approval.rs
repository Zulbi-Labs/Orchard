use std::collections::BTreeMap;

use orchard_store::{self as store, Approve, ProjectView, Refusal as No, RolloutsOf, TaskView};

use super::{
    Acceptance, Did, Orchard, Reply, SPACE, Why, after_acceptance, agents, approved_checks, brief,
    did, earlier_result, now, optional, outdated, readers, refused, seen, tap, workers,
};
use crate::{
    orchard::{lines, may_create::Drafts, step_plan, who_may},
    types::*,
};

#[derive(Default)]
struct ApprovalCard {
    endings: Vec<(String, Option<String>, AfterAcceptance)>,
    other: Vec<AcceptanceEffect>,
}

impl ApprovalCard {
    fn list(self) -> Vec<AcceptanceEffect> {
        let mut list = vec![];
        for (_, title, after) in self.endings {
            for mut effect in after.accept {
                if let Some(name) = &title {
                    effect.says.insert_str(0, &format!("“{name}” · "));
                }
                list.push(effect);
            }
        }
        list.extend(self.other);
        list
    }
}

impl Orchard {
    pub(super) async fn approval_links(
        &self,
        links: Option<Vec<LinkChoice>>,
    ) -> Reply<store::ApprovalLinks> {
        let choices = links
            .unwrap_or_default()
            .into_iter()
            .map(|one| store::LinkChoice {
                link: one.link_id,
                shown: one.shown,
                comment: one.comment,
                change: one.change,
            })
            .collect();
        let linked = self.linked().await?;
        Ok(store::ApprovalLinks {
            reviews: None,
            now: now(),
            places: linked.for_confirmations(),
            behind: None,
            limits: None,
            choices,
            kinds: linked.for_access(),
        })
    }

    pub(super) async fn show_approval_effects(
        &self,
        task: &str,
        view: &TaskView,
        project: &ProjectView,
        shown: &mut Task,
    ) -> Reply<()> {
        let mut card = ApprovalCard::default();
        let revision = view
            .summary
            .designing
            .as_ref()
            .map_or(Some(view.summary.revision), |d| {
                d.versions.last().map(|v| v.revision)
            });
        if let Some(revision) = revision
            && view
                .summary
                .publication
                .as_ref()
                .is_some_and(|p| p.revision != revision)
            && view.lines.iter().any(|line| line.ending.is_some())
        {
            // The task describes the earlier ending if the remaining optional work is off.
            // The approval card asks separately with the owner's actual selections.
            let optional = view
                .optional
                .iter()
                .map(|one| store::Chosen {
                    part: one.part,
                    name: one.name.clone(),
                    on: one.fixed.is_some() && one.on.unwrap_or(false),
                })
                .collect::<Vec<_>>();
            let access = shown
                .artifacts
                .iter()
                .filter_map(|one| {
                    let proposal = one.proposal.as_ref()?;
                    Some(LinkChoice {
                        link_id: one.link_id.clone(),
                        shown: proposal.shown.clone(),
                        change: proposal.change,
                        comment: proposal.comment,
                    })
                })
                .collect();
            let links = self.approval_links(Some(access)).await?;
            if let store::ApprovalPreview::Ready(effects) =
                Box::pin(
                    self.store
                        .preview_approval(SPACE, task, revision, &optional, &links, &[]),
                )
                .await?
                && let Ok(preview) = Box::pin(self.approval_card(view, revision, effects)).await
            {
                card = preview;
            }
        }
        let mut facts: Vec<_> = match &mut shown.changes {
            Some(changes) => changes.iter_mut().map(|one| &mut one.facts).collect(),
            None => vec![&mut shown.change],
        };
        for (line, facts) in view.lines.iter().zip(&mut facts) {
            if let Some(one) = view.change(Some(&line.id)) {
                self.finish_facts(&one, project, facts).await?;
                if let Some(i) = card.endings.iter().position(|(id, _, _)| id == &line.id) {
                    facts.after_approval = Some(Box::new(card.endings.remove(i).2));
                }
            }
        }
        Ok(())
    }

    async fn approval_card(
        &self,
        view: &TaskView,
        revision: i64,
        effects: store::ApprovalEffects,
    ) -> Reply<ApprovalCard> {
        let task = &view.summary.id;
        let mut card = ApprovalCard::default();
        let mut rows = BTreeMap::<String, Vec<AcceptanceEffect>>::new();
        for id in &effects.endings {
            let Some(line) = view
                .lines
                .iter()
                .find(|l| l.ending.as_ref().is_some_and(|r| r.id == *id))
            else {
                return Err(refused(No::EffectsChanged));
            };
            rows.insert(line.id.clone(), vec![]);
        }
        let mut changing = effects.scheduled;
        if !effects.after.is_empty() {
            let kinds = self.all_kinds().await?;
            for at in &effects.after {
                let previous = effects
                    .before
                    .iter()
                    .find(|old| old.artifact.id == at.artifact.id);
                let lines = |row| {
                    kinds
                        .at_approval(task, row)
                        .ok_or_else(|| refused(No::EffectsChanged))
                };
                let before = previous.map(lines).transpose()?.unwrap_or_default();
                let line = rows.keys().find(|line| at.lines.contains(*line)).cloned();
                let after = lines(at)?;
                // An unresolved rule on both sides is no proof that nothing changes.
                for effect in after.checked.into_iter().chain(after.unchecked) {
                    if effect.fact.kind == AcceptanceKind::Action {
                        changing.insert(at.artifact.id.clone());
                    }
                    // An existing queue entry matters to someone bringing a change back, too.
                    if before.checked.iter().any(|old| old.fact == effect.fact)
                        && !(line.is_some()
                            && effect.fact.kind == AcceptanceKind::Merge
                            && effect.fact.then.is_empty())
                    {
                        continue;
                    }
                    let dest = line
                        .as_ref()
                        .and_then(|id| rows.get_mut(id))
                        .unwrap_or(&mut card.other);
                    dest.push(effect);
                }
            }
        }
        for (start, title, step) in effects.starts {
            let when = if start.paused {
                " when the project goes on"
            } else {
                ""
            };
            card.other.push(AcceptanceEffect {
                says: format!("“{title}” may start {step}{when}."),
                fact: AcceptanceFact {
                    kind: AcceptanceKind::Start,
                    target: format!("{}@{}@{}", start.phase, start.approval, start.account),
                    later: start.paused,
                    then: vec![],
                },
                rules: None,
            });
        }
        let project = self.project_view(&view.summary.project).await?;
        for one in effects.resumes {
            let what = &one.what;
            let (kind, name) = match what.onto {
                Some(n) => (AcceptanceKind::Add, format!("add the work to #{n}")),
                None if what.draft => (AcceptanceKind::Draft, "open a draft".into()),
                None => (AcceptanceKind::Open, "open a pull request".into()),
            };
            let when = if project.pause.now.is_some() {
                "When the project goes on, "
            } else {
                ""
            };
            let mut says = format!(
                "{when}Orchard may resume sending to {} and {name}",
                what.repository
            );
            let steps = self.following_resume(task, &project, what).await?;
            if !steps.is_empty() {
                says.push_str(" and ");
                says.push_str(&who_may::following_words(&steps));
            }
            let then = steps.into_iter().map(|one| one.fact).collect();
            says.push('.');
            rows.get_mut(&one.line)
                .unwrap_or(&mut card.other)
                .push(AcceptanceEffect {
                    says,
                    rules: one.allowed.map(|right| vec![right.says]),
                    fact: AcceptanceFact {
                        kind,
                        target: format!("{}@{}@{}", one.id, one.tries, what.commit),
                        later: project.pause.now.is_some(),
                        then,
                    },
                });
        }
        let expected = effects.openings.len();
        let mut openings = Vec::with_capacity(expected);
        for due in effects.openings {
            if due.needs_owner() {
                openings.push(store::RuleOutcome::OwnerOnly);
                continue;
            }
            let one = view
                .change(Some(&due.line))
                .ok_or_else(|| refused(No::EffectsChanged))?;
            let result = one
                .line
                .ending
                .as_ref()
                .filter(|r| r.id == due.result)
                .ok_or_else(|| refused(No::EffectsChanged))?;
            let opening = self.openings(task, &project, Some(&due)).await?;
            let effect = if opening.0.is_some() {
                let after = after_acceptance(&one, result, &project, opening, vec![]);
                let [effect]: [AcceptanceEffect; 1] = after
                    .accept
                    .try_into()
                    .map_err(|_| refused(No::EffectsChanged))?;
                effect
            } else {
                // An unavailable type can return while the right still stands.
                AcceptanceEffect {
                    says: who_may::unchecked_opening(&opening.1),
                    rules: None,
                    fact: AcceptanceFact {
                        kind: AcceptanceKind::Open,
                        target: format!(
                            "{}@{}@unchecked@{:?}@{}",
                            due.line,
                            due.result,
                            due.rule,
                            due.wish.as_deref().unwrap_or_default()
                        ),
                        later: true,
                        then: opening.1.into_iter().map(|one| one.fact).collect(),
                    },
                }
            };
            openings.push(store::RuleOutcome::OnCard((due.result, effect)));
        }
        let mut opening_at_end = BTreeMap::new();
        for (id, effect) in store::RuleOutcome::account(expected, openings)
            .ok_or_else(|| refused(No::EffectsChanged))?
        {
            if effects.endings.contains(&id) {
                if opening_at_end.insert(id, effect).is_some() {
                    return Err(refused(No::EffectsChanged));
                }
            } else {
                card.other.push(effect);
            }
        }
        for id in effects.endings {
            let line = view
                .lines
                .iter()
                .find(|l| l.ending.as_ref().is_some_and(|r| r.id == id))
                .ok_or_else(|| refused(No::EffectsChanged))?;
            let one = view
                .change(Some(&line.id))
                .ok_or_else(|| refused(No::EffectsChanged))?;
            let result = earlier_result(&one)
                .filter(|r| r.id == id)
                .ok_or_else(|| refused(No::EffectsChanged))?;
            let mut linked = rows.remove(&line.id).unwrap_or_default();
            linked.sort_by(|a, b| a.fact.target.cmp(&b.fact.target));
            linked.extend(
                self.audience(&one, &result, Some(revision), &changing)
                    .await?,
            );
            let mut after = after_acceptance(&one, &result, &project, (None, vec![]), linked);
            after.accept.extend(opening_at_end.remove(&id));
            let mut after = after.for_approval(&result);
            after.only_accept.clear();
            card.endings
                .push((line.id.clone(), line.title.clone(), after));
        }
        card.other.sort_by(|a, b| a.fact.target.cmp(&b.fact.target));
        Ok(card)
    }

    pub(super) async fn plan_approval(
        &self,
        task: &str,
        off: &str,
        choices: Option<&str>,
    ) -> Reply<ApprovalPlan> {
        let view = self.task_view(task).await?;
        let named = self.changes_for_approval(&view).await?.and_then(Result::ok);
        let mut plan = lines::approval_plan(&view, named, off);
        if let Some(choices) = choices {
            #[derive(serde::Deserialize)]
            struct Choices {
                revision: i64,
                optional: Vec<ChosenOptional>,
                access: Vec<LinkChoice>,
                #[serde(default)]
                rollouts: Vec<Option<Agent>>,
            }
            let choices: Choices =
                serde_json::from_str(choices).map_err(|_| outdated("the choices"))?;
            let revision = choices.revision;
            if !view.revisions.iter().any(|r| r.number == revision) {
                return Err(outdated("the revision"));
            }
            let links = self.approval_links(Some(choices.access)).await?;
            let optional = optional::chosen(choices.optional);
            let rights = self
                .preview_rights(task, revision, choices.rollouts)
                .await?;
            match Box::pin(self.store.preview_approval(
                SPACE,
                task,
                revision,
                &optional,
                &links,
                &rights.given(),
            ))
            .await?
            {
                store::ApprovalPreview::Ready(effects) => {
                    plan.effects = Some(
                        Box::pin(self.approval_card(&view, revision, effects))
                            .await?
                            .list(),
                    )
                }
                store::ApprovalPreview::Busy => plan.busy = Some(true),
                store::ApprovalPreview::Unavailable => {}
            }
        }
        Ok(plan)
    }

    pub(super) async fn approve_design(
        &self,
        owner: &str,
        task: &str,
        approval: Approval,
    ) -> Reply<Task> {
        let accounts = approval
            .starts_itself
            .iter()
            .flat_map(|s| agents(&s.account_id, s.agents.as_deref(), Some(s.phases.len())))
            .chain(readers(approval.rollouts.as_deref().unwrap_or_default()))
            .collect::<Vec<_>>();
        let sign_ins = self.store.sign_ins(SPACE, &accounts).await?;
        let tap = tap(owner, &approval.request_id).checking(&sign_ins);
        let starts = approval.starts_itself.as_ref();
        let asks = starts.map_or(store::Asks::NOTHING, |s| {
            step_plan::task_asks(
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
        self.look_who_has(tap, RolloutsOf::Task(task)).await?;
        let made = self.store.was_made(tap).await?;
        let view = self.task_view(task).await?;
        if !made
            && starts.is_some_and(|s| s.choices.is_none())
            && approval.changes.as_ref().is_some_and(|changes| {
                changes.named.iter().any(|change| {
                    change
                        .id
                        .as_deref()
                        .is_none_or(|id| view.line(id).is_some_and(|line| line.is_out))
                })
            })
        {
            return Err(refused(store::Refusal::Outdated));
        }
        let choice = Acceptance::Approving(approval.revision);
        if !made {
            self.read_before_finishing(&view, choice, approval.effects.as_deref())
                .await?;
        }
        let about = (&*view.summary.project, Some(&view));
        // This asks GitHub, so it comes before the turn.
        let (drafts, _turn) = (self.drafts_of(made, about, approval.drafts.as_ref())).await?;
        if !made && !self.store.was_made(tap).await? {
            let workflow = brief::snapshot(&view)?.workflow;
            if workflow.id == brief::SMALL_CHANGE && workflow.version != "0.1.0" {
                let older;
                let text = if approval.revision == view.summary.revision {
                    &view.text
                } else {
                    older = self
                        .store
                        .revision(SPACE, task, approval.revision)
                        .await?
                        .ok_or_else(|| refused(store::Refusal::Outdated))?;
                    &older
                };
                let imported = self
                    .store
                    .matches_given_draft(SPACE, &view.summary.project, text)
                    .await?;
                brief::check_plan(&workflow.design_template, text, imported)
                    .map_err(|why| Refusal::new(Problem::Blocked, why))?;
            }
        }
        let closes = seen(approval.closes);
        let chosen = optional::chosen(approval.optional.unwrap_or_default());
        let stops = workers(&approval.stops);
        let agents = self
            .step_agents(tap, steps, starts.and_then(|s| s.choices.as_deref()))
            .await?;
        let phases = starts.map_or_else(Vec::new, |starts| workers(&starts.phases));
        let changes = lines::Read::of(approval.changes);
        let checks = approved_checks(
            starts.and_then(|s| s.checks_accept),
            starts.and_then(|s| s.checks_shown.clone()),
        )?;
        let read = approval.rollouts.as_deref().unwrap_or_default();
        let of = (None, approval.revision);
        let rights = self.rights(tap, task, of, read).await?;
        let shown = Approve {
            revision: approval.revision,
            newest: approval.newest,
            publication: approval.publication,
            accepted: approval.accepted.unwrap_or(0),
            plan: approval.plan,
            closes: &closes,
            stops: &stops,
            outdates: &approval.outdates,
            left_out: approval.left_out.as_deref(),
            review: match (approval.review.as_deref(), approval.without_review) {
                (Some(_), Some(true)) => {
                    let why =
                        "An approval names the review that you read, or says that you want none.";
                    return Err(Refusal::new(Problem::Invalid, why));
                }
                (Some(id), _) => Some(orchard_store::Reviewed::Saw(id)),
                (None, Some(true)) => Some(orchard_store::Reviewed::Without),
                (None, _) => None,
            },
            starts: self
                .with_the_yes(tap, starts, &agents, checks.as_deref(), &phases, &asks)
                .await?,
            drafts: drafts.as_ref().map(Drafts::right),
            optional: &chosen,
            rollouts: &rights.given(),
            changes: changes.shown(),
        };
        let mut links = self.approval_links(approval.access).await?;
        links.reviews = self.review_permission(tap, made, approval.reviews).await?;
        links.behind = approval.behind;
        links.limits = approval.limits;
        let seen = approval.effects.unwrap_or_default();
        let list = serde_json::to_string(&seen).expect("acceptance facts are JSON");
        let done = did(self
            .store
            .approve_after(tap, task, shown, &links, &list, |ending| {
                Box::pin(async {
                    self.approval_card(&view, approval.revision, ending)
                        .await
                        .is_ok_and(|card| {
                            card.list()
                                .into_iter()
                                .map(|e| e.fact)
                                .eq(seen.iter().cloned())
                        })
                })
            })
            .await?)?;
        // Switching off the last steps can make earlier work ready for a project rule.
        let approved = matches!(done, Did::Now(_));
        if approved && !seen.is_empty() {
            self.create_soon();
        }
        let done = done.map(|published| published.fenced);
        self.end_cut_off(done, "approve recorded", Why::NewDesign)
            .await?;
        self.changed();
        self.flags_soon(task).await?;
        let current = self.full_task(task).await?;
        if approved {
            for link in &current.artifacts {
                self.rules_soon(&link.artifact.id);
            }
        }
        Ok(current)
    }
}
