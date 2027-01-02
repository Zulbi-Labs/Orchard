// Decides: data, rights, start
//! One review, on the opened pull request. Only the Host combines Git's
//! comparison with a reading from the program and the proof in the Store.

use orchard_core::{
    artifact::Value,
    merging::{
        Place,
        confirmed::{Checks, Progress, Step},
    },
    review::Scope,
};
use orchard_packs::Comparison;
use orchard_runner::Commit;
use orchard_store as store;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use super::{
    Orchard, Reply, SPACE,
    acting::{self, Asked, Last, account_of},
    kinds::{AllKinds, Known},
    nothing_here,
    owner::{Acceptance, Did, did, outdated, tap},
    runner,
    runs::now,
    sending::blocked,
};
use crate::types::{
    AcceptanceEffect, AcceptanceKind, Artifact, ChangeDecision, ChangeDecisions, ConfirmMerge,
    DecideChanges, MergeOffer, MergeReview, MergeReviewStep, WithdrawMerge,
};

pub(super) const LOWER_MERGE: &str = "Orchard will ask again if the lower merge changes this comparison or brings in a different commit.";

pub(super) struct Read {
    subject: store::MergeSubject,
    pub comparison: Comparison,
    target: store::MergeTarget,
    artifact: String,
    kind: store::OfKind,
    places: Vec<store::OfKind>,
}

impl Read {
    fn at(&self) -> store::ReviewAt<'_> {
        store::ReviewAt {
            task: &self.subject.task,
            artifact: &self.artifact,
            sending: &self.subject.sending,
            result: &self.subject.result,
            target: &self.target,
            kind: &self.kind,
            places: &self.places,
        }
    }
}

pub(super) struct Order {
    pub read: Read,
    number: i64,
    action: Step,
}

impl Order {
    pub fn step<'a>(&'a self, operation: &'a str) -> store::ConfirmedStep<'a> {
        store::ConfirmedStep {
            number: self.number,
            step: self.action,
            at: self.read.at(),
            operation,
        }
    }
}

fn effects(list: &[AcceptanceEffect]) -> String {
    serde_json::to_string(&list.iter().map(|one| &one.fact).collect::<Vec<_>>())
        .expect("acceptance facts are serializable")
}

impl Orchard {
    async fn why_waiting(
        &self,
        yes: &store::Confirmation,
        known: &Known,
        there: &store::ArtifactView,
    ) -> Reply<String> {
        if let Some(why) = store::place_rest(&there.place) {
            return Ok(why.into());
        }
        let kind = known.of_kind(there);
        let places = known.draft_places(there);
        let at = store::ReviewAt {
            task: &yes.task,
            artifact: &there.id,
            sending: &yes.sending,
            result: &yes.result,
            target: &yes.target,
            kind: &kind,
            places: &places,
        };
        let Some(basis) = self.store.merge_basis(SPACE, at).await? else {
            return Ok("Orchard cannot verify this result on the open change. Look again or withdraw the confirmation.".into());
        };
        if basis.paused {
            return Ok("The project is paused.".into());
        }
        if basis.queued == Some(true) {
            return Ok("A merge is already underway. Wait for its outcome.".into());
        }
        let action = if basis.draft == Some(true) {
            "make_ready"
        } else {
            "merge"
        };
        if let Some(action) = known.action_at(there, action)
            && let Some(reason) = known.impossible(there, &action)
        {
            return Ok(reason);
        }
        let merging = yes.merging(&basis, &kind, &there.fields);
        Ok(super::who_may::of_merge(merging)
            .unwrap_or("Orchard will check again before sending it.")
            .into())
    }

    pub(super) async fn merge_offer(
        &self,
        known: Option<&Arc<Known>>,
        there: &store::ArtifactView,
        stops: Option<&str>,
        place: Place,
    ) -> Reply<Option<MergeOffer>> {
        if there.kind != "orchard/pull-request" {
            return Ok(None);
        }
        let latest = self.store.confirmation(SPACE, &there.id).await?;
        let notice = match latest.as_ref().and_then(|yes| yes.ended.as_deref()) {
            Some("result") => Some("A result changed. Review this change again before merging."),
            Some("left_queue") => Some(
                "This change left the queue without merging. Review it again to confirm another attempt.",
            ),
            Some("lower") => Some(
                "The work below came in through a different commit. Review this change again before merging.",
            ),
            Some("difference") if place == Place::OnAnother => Some(
                "The comparison changed. The work below came in through a different commit. Review this change again before merging.",
            ),
            Some("difference") => {
                Some("The comparison changed. Review the new difference and confirm again.")
            }
            Some("changed" | "terms") => {
                Some("The terms of this merge changed. Review it again before merging.")
            }
            _ => None,
        };
        if let Some(yes) = latest.filter(|x| x.ended.is_none()) {
            let message = match yes.progress {
                Progress::InQueue => "The merge was sent. Look again to see how it ended.",
                Progress::Running(Step::Merge) if yes.can_withdraw => {
                    "Orchard is preparing to send this merge."
                }
                Progress::Running(Step::Merge) | Progress::Unsure(Step::Merge) => {
                    "The merge may be on its way. Orchard will check before doing anything else."
                }
                Progress::Running(Step::MakeReady) | Progress::Unsure(Step::MakeReady) => {
                    "Orchard is checking whether it is ready for review."
                }
                Progress::Ended => {
                    "It could not go through. Withdraw this confirmation to review it again."
                }
                Progress::Pending | Progress::MadeReady => "You agreed to this merge.",
            };
            let mut waiting = message.to_owned();
            if matches!(yes.progress, Progress::Pending | Progress::MadeReady) {
                waiting.push(' ');
                let reason = match (stops, known) {
                    (Some(reason), _) => reason.to_owned(),
                    (_, Some(known)) if there.why.is_none() => {
                        self.why_waiting(&yes, known, there).await?
                    }
                    _ => "Orchard needs a fresh reading from the approved program.".into(),
                };
                waiting.push_str(&reason);
            }
            return Ok(Some(MergeOffer {
                number: yes.target.number,
                task_id: yes.task,
                waiting: Some(waiting),
                reviews: None,
                notice: None,
                withdraw: yes.can_withdraw.then_some(yes.number),
            }));
        }
        if !known.is_some_and(|k| k.kind.checks_comparison && k.can_name_actions(there))
            || !matches!(there.fields.get("state"),Some(Value::Text(s)) if s=="open")
        {
            return Ok(None);
        }
        let Some(choice) = self.store.merge_subject(SPACE, &there.id).await? else {
            return Ok(None);
        };
        let (task_id, number, reviews) = match choice {
            store::MergeChoice::Ready(s) => (s.task, s.number, None),
            store::MergeChoice::Reviews {
                task,
                number,
                steps,
            } => (
                task,
                number,
                Some(
                    steps
                        .into_iter()
                        .map(|(id, name)| MergeReviewStep { id, name })
                        .collect(),
                ),
            ),
        };
        Ok(Some(MergeOffer {
            task_id,
            number,
            reviews,
            withdraw: None,
            waiting: None,
            notice: notice.map(str::to_owned),
        }))
    }

    async fn read_merge(&self, known: &Arc<Known>, there: &store::ArtifactView) -> Reply<Read> {
        if there.kind != "orchard/pull-request"
            || !known.kind.checks_comparison
            || !known.can_name_actions(there)
        {
            return Err(blocked(
                "Look again with the approved pull request program.",
            ));
        }
        let store::MergeChoice::Ready(subject) = self
            .store
            .merge_subject(SPACE, &there.id)
            .await?
            .ok_or_else(|| outdated("the open change"))?
        else {
            return Err(blocked(
                "Decide the other reviews before merging this change.",
            ));
        };
        let account = account_of(there)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| blocked("Sign in and look again."))?;
        let (who, id, version) = (account.clone(), there.theirs.clone(), there.version.clone());
        let comparison = self
            .ask_kind(known, move |kind, ask| {
                kind.comparison(ask, &id, &version, &who)
            })
            .await
            .map_err(blocked)?
            .map_err(|_| blocked("The pull request could not be compared. Look again."))?;
        let method = match there.fields.get("merge_methods") {
            Some(Value::Text(methods)) => methods
                .split(", ")
                .find(|s| matches!(*s, "squash" | "merge" | "rebase")),
            _ => None,
        }
        .ok_or_else(|| blocked("The repository has no known way to merge this change."))?;
        let copy = self.copy_of(&subject.project).await?;
        let (from, head) = (comparison.from.clone(), comparison.head.clone());
        let difference =
            runner(move || copy.own_difference(&Commit::parse(&from)?, &Commit::parse(&head)?))
                .await?;
        let target = store::MergeTarget {
            head: comparison.head.clone(),
            base: comparison.base.clone(),
            tip: comparison.tip.clone(),
            from: comparison.from.clone(),
            difference,
            repository: comparison.repository.clone(),
            number: comparison.number,
            account,
            method: method.into(),
            queue: comparison.queue,
        };
        Ok(Read {
            subject,
            comparison,
            target,
            kind: known.of_kind(there),
            artifact: there.id.clone(),
            places: known.draft_places(there),
        })
    }

    async fn acceptance_merges(&self, read: &Read) -> Reply<Vec<AcceptanceEffect>> {
        let task = self.task_view(&read.subject.task).await?;
        let change = task
            .change_of_result(&read.subject.result)
            .ok_or_else(|| outdated("the result"))?;
        let result = Acceptance::Only
            .result(&change)
            .filter(|r| r.id == read.subject.result)
            .ok_or_else(|| outdated("the result"))?;
        self.consequences(&change, &result, None).await
    }

    async fn refresh_audience(&self, all: &AllKinds, read: &Read) -> Reply<()> {
        let task = self.task_view(&read.subject.task).await?;
        if let Some(change) = task.change_of_result(&read.subject.result)
            && let Some((_, binding)) = self.binding_for(&change, None).await?
            && let Some(id) = self.store.flag_to_read(SPACE, &binding).await?
        {
            let _ = self.look_now(all, &id).await;
        }
        Ok(())
    }

    pub(super) async fn open_merge(&self, artifact: &str) -> Reply<MergeReview> {
        let _turn = self.artifacts.turn(artifact).await;
        let all = self.all_kinds().await?;
        let there = self
            .store
            .artifact(SPACE, artifact)
            .await?
            .ok_or_else(|| nothing_here("artifact"))?
            .artifact;
        let known = all.usable(&there.kind)?;
        let read = self.read_merge(known, &there).await?;
        let basis = self
            .store
            .merge_basis(SPACE, read.at())
            .await?
            .ok_or_else(|| outdated("the review"))?;
        let t = &read.target;
        let head = t.head.clone();
        let copy = self.copy_of(&read.subject.project).await?;
        let changes = self
            .compare(copy, head.clone(), t.from.clone(), move |_| {
                Commit::parse(&head).map(Some)
            })
            .await?;
        let hold = self.on_hold(known, &there).await?;
        let merges = if basis.accepted {
            vec![]
        } else {
            self.acceptance_merges(&read).await?
        };
        let pending = self.store.confirmation_pending(SPACE, artifact).await?;
        let shown = (basis.can_confirm() && !pending)
            .then(|| basis.shown_with(&read.at(), &effects(&merges)));
        let mut acceptance = match (basis.queued, basis.accepted, basis.draft) {
            _ if pending => "There is already a confirmation for this pull request.",
            (Some(true), _, _) => "A merge is already underway. Wait for its outcome.",
            (None, _, _) | (_, _, None) => {
                "Look again to check whether it is a draft or already merging."
            }
            (_, true, Some(true)) => {
                "Already accepted. This makes the draft ready for review and permits this merge."
            }
            (_, true, Some(false)) => "Already accepted. This permits this merge.",
            (_, false, Some(true)) => {
                "This accepts the result, makes the draft ready for review and permits this merge."
            }
            (_, false, Some(false)) => "This accepts the result and permits this merge.",
        }
        .to_owned();
        match basis.here.place {
            Place::OnOpen => {
                acceptance.push(' ');
                acceptance.push_str(LOWER_MERGE);
            }
            Place::Unread => {
                acceptance.push_str(" Orchard is still checking which commit was merged below. It cannot confirm the two changes were checked together.");
            }
            Place::OnAnother => {
                acceptance.push_str(" The work below came in through a different commit. Orchard cannot confirm they were checked together.");
            }
            Place::Free | Place::Out => {}
        }
        for merge in &merges {
            if merge.fact.kind == AcceptanceKind::Exposure {
                acceptance.push(' ');
                acceptance.push_str(&merge.says);
                continue;
            }
            if merge.fact.then.is_empty() {
                continue;
            }
            acceptance.push(' ');
            acceptance.push_str(&merge.says);
            acceptance.push_str(" Withdrawing this confirmation does not stop that rule.");
        }
        if basis.accepted
            && let Some(merge) = self.merging(known, &there, None).await?
            && merge.rule.is_some()
        {
            acceptance.push(' ');
            acceptance.push_str(&merge.says);
            acceptance.push_str(" Withdrawing this confirmation does not stop that rule.");
        }
        let checks = match basis.checks {
            Checks::None if basis.no_checks => {
                "There are no checks in the project or on GitHub. Confirming permits this merge without checks."
            }
            Checks::None => "The project has no checks. Orchard waits for GitHub checks to pass.",
            Checks::Passed => "The project checks passed.",
            Checks::Waiting => "Project checks are still pending.",
            Checks::Failed => "A project check failed. Fix it and run the checks again.",
            Checks::Unknown => {
                "The project check results are incomplete. Check again before confirming."
            }
        };
        let reviews = match (basis.reviewed, basis.scope) {
            (_, Scope::Outside) => {
                "The review found work outside the design. Review the result again."
            }
            (_, Scope::Unknown) => "The review has not confirmed the scope of this work.",
            (false, _) => "A required review has not cleared this work.",
            _ => "The required reviews cleared these files within the design.",
        };
        let method = if t.queue {
            "Repository merge queue"
        } else {
            &t.method
        };
        let task = self.full_task(&read.subject.task).await?;
        let phase =
            task.phase_details
                .into_iter()
                .find(|phase| {
                    phase.result.as_ref().is_some_and(|r| {
                        r.id == read.subject.result && r.publication == basis.design
                    })
                })
                .ok_or_else(|| outdated("the result"))?;
        let result = phase.result.ok_or_else(|| outdated("the result"))?;
        let evidence = phase
            .evidence
            .into_iter()
            .filter(|one| {
                one.commit == result.commit
                    && (one.result_id.as_ref() == Some(&result.id)
                        || (one.result_id.is_none() && one.current))
            })
            .collect();
        let fact = |key| match there.fields.get(key) {
            Some(Value::Text(value)) => value.replace('_', " "),
            _ => "unknown".into(),
        };
        let conditions = format!(
            "Repository checks: {}. Review: {}. Merge: {}. Orchard waits for required checks, reviews and holds to clear. A new commit, target branch, difference or change of terms needs another confirmation. Withdrawing leaves acceptance and readiness in place.",
            fact("checks"),
            fact("review"),
            fact("merge")
        );
        Ok(MergeReview {
            number: t.number,
            task_id: read.subject.task,
            result_id: read.subject.result,
            design: basis.design,
            summary: match read.subject.title {
                Some(title) => format!("{title} — {}", read.subject.summary),
                None => read.subject.summary,
            },
            repository: t.repository.clone(),
            account: there.acts_as.clone().unwrap_or_else(|| t.account.clone()),
            head: t.head.clone(),
            base: t.base.clone(),
            tip: t.tip.clone(),
            method: method.into(),
            changes,
            gaps: result.gaps,
            evidence,
            accepted: basis.accepted,
            without_checks: basis.no_checks,
            acceptance,
            checks: checks.into(),
            reviews: reviews.into(),
            conditions,
            hold,
            shown,
        })
    }

    pub(super) async fn accept_and_merge(
        &self,
        owner: &str,
        artifact: &str,
        yes: ConfirmMerge,
    ) -> Reply<Artifact> {
        let turn = self.artifacts.turn(artifact).await;
        let all = self.all_kinds().await?;
        self.look_with(&turn, &all, artifact).await?;
        let there = self
            .store
            .artifact(SPACE, artifact)
            .await?
            .ok_or_else(|| nothing_here("artifact"))?
            .artifact;
        let read = self.read_merge(all.usable(&there.kind)?, &there).await?;
        self.refresh_audience(&all, &read).await?;
        let owner_turn = self.owner_turn.lock().await;
        did(self
            .store
            .confirm_merge(tap(owner, &yes.request_id), read.at(), &yes.shown, async {
                self.acceptance_merges(&read)
                    .await
                    .ok()
                    .map(|now| effects(&now))
            })
            .await?)?;
        drop(owner_turn);
        drop(turn);
        self.changed();
        self.rules_soon(artifact);
        self.show_artifact(&all, artifact).await
    }

    pub(super) async fn take_back_merge(
        &self,
        owner: &str,
        artifact: &str,
        end: WithdrawMerge,
    ) -> Reply<Artifact> {
        let turn = self.owner_turn.lock().await;
        did(self
            .store
            .withdraw_merge(
                tap(owner, &end.request_id),
                &end.task_id,
                artifact,
                end.number,
            )
            .await?)?;
        drop(turn);
        self.changed();
        self.show_artifact(&self.all_kinds().await?, artifact).await
    }

    pub(super) async fn continue_merge(&self, artifact: &str) -> Reply<()> {
        let Some(yes) = self.store.confirmation(SPACE, artifact).await? else {
            return Ok(());
        };
        if !matches!(yes.progress, Progress::Pending | Progress::MadeReady) {
            return Ok(());
        }
        let turn = self.artifacts.turn(artifact).await;
        let all = self.all_kinds().await?;
        // Another turn may just have made it ready. Its receipt alone
        // does not say whether the source has since made it a draft again.
        self.look_with(&turn, &all, artifact).await?;
        let there = self
            .store
            .artifact(SPACE, artifact)
            .await?
            .ok_or_else(|| nothing_here("artifact"))?
            .artifact;
        let known = all.usable(&there.kind)?;
        let read = self.read_merge(known, &there).await?;
        let (step, name) = match there.fields.get("draft") {
            Some(Value::YesNo(true)) => (Step::MakeReady, "make_ready"),
            Some(Value::YesNo(false)) => (Step::Merge, "merge"),
            _ => return Ok(()),
        };
        let action = known
            .action_at(&there, name)
            .ok_or_else(|| nothing_here("action"))?;
        if action.runs != name
            || action.only_asks()
            || !action.did_it
            || !known.kind.asks_before.contains(name)
        {
            return Ok(());
        }
        acting::can_happen(&action)?;
        let input = read.target.input(step);
        if acting::sent(&action, &input, &there.version)? != input {
            return Ok(());
        }
        let words = known
            .impossible(&there, &action)
            .is_none()
            .then(|| acting::words(&action, &input, acting::posting_name(&there)));
        let operation = acting::operation();
        let order = Order {
            read,
            number: yes.number,
            action: step,
        };
        let owner_turn = self.owner_turn.lock().await;
        let Some(id) = self
            .store
            .begin_confirmed(SPACE, &order.step(&operation), words.as_ref(), now())
            .await?
        else {
            return Ok(());
        };
        drop(owner_turn);
        let asked = Asked {
            id: Some(id),
            account: account_of(&there),
            theirs: there.theirs,
            version: there.version,
            only_asks: false,
            runs: action.runs,
            did_it: true,
            input,
            settings: order.read.kind.settings.clone(),
            merges: true,
            operation,
            last: Last::Confirmed(Box::new(order)),
        };
        self.carry_out(known, asked, artifact, turn).await;
        Ok(())
    }
}

fn decisions(done: store::ListDecision) -> ChangeDecisions {
    ChangeDecisions {
        shown: done.shown,
        rows: done
            .rows
            .into_iter()
            .map(|row| ChangeDecision {
                line: row.line,
                head: row.head,
                effects: row.effects,
                confirmation: row.confirmation,
                refused: row.refused,
            })
            .collect(),
    }
}

impl Orchard {
    async fn list_read(
        &self,
        all: &AllKinds,
        pick: &store::Pick,
        refresh: bool,
    ) -> Reply<Option<(Read, String, Option<String>)>> {
        let there = self
            .store
            .artifact(SPACE, &pick.artifact)
            .await?
            .ok_or_else(|| nothing_here("artifact"))?
            .artifact;
        // A new head need not have a reviewable result. Keep what the look
        // established even when a comparison on the old result is impossible.
        if there.why.is_none() && there.version != pick.head {
            return Ok(None);
        }
        let read = self.read_merge(all.usable(&there.kind)?, &there).await?;
        let basis = self
            .store
            .merge_basis(SPACE, read.at())
            .await?
            .ok_or_else(|| outdated("the review"))?;
        let facts = if basis.accepted {
            vec![]
        } else {
            if refresh {
                self.refresh_audience(all, &read).await?;
            }
            self.acceptance_merges(&read).await?
        };
        let audience = facts
            .iter()
            .find(|one| one.fact.kind == AcceptanceKind::Exposure)
            .map(|one| one.says.clone());
        Ok(Some((read, effects(&facts), audience)))
    }

    pub(super) async fn decide_list(
        &self,
        owner: &str,
        task: &str,
        yes: DecideChanges,
    ) -> Reply<ChangeDecisions> {
        let tap = tap(owner, &yes.request_id);
        let picks: Vec<_> = yes
            .picks
            .into_iter()
            .map(|pick| store::Pick {
                line: pick.line,
                artifact: pick.artifact,
                head: pick.head,
                review: pick.review,
                merge: pick.merge,
                without_checks: pick.without_checks,
            })
            .collect();
        let list = store::ChangeList {
            task,
            picks: &picks,
            shown: (yes.shown != "preview").then_some(&yes.shown),
        };
        if let Some(before) = self.store.list_receipt(tap, &list).await?
            && let Did::Now(done) = did(before)?
        {
            return Ok(decisions(done));
        }
        let view = self.task_view(task).await?;
        let ids: BTreeSet<_> = picks
            .iter()
            .filter(|p| {
                view.lines.iter().any(|line| {
                    line.id == p.line
                        && !line.is_out
                        && line.sending.as_ref().and_then(|s| s.artifact.as_ref())
                            == Some(&p.artifact)
                })
            })
            .map(|p| &p.artifact)
            .collect();
        let all = self.all_kinds().await?;
        // Take overlapping lists in the same order. No external read can be made
        // from the transaction that tests the combined effect.
        let mut turns = BTreeMap::new();
        for id in ids {
            turns.insert(id, self.artifacts.turn(id).await);
        }
        let mut prepared = BTreeMap::new();
        for pick in &picks {
            let id = &pick.artifact;
            let Some(turn) = turns.get(id) else { continue };
            if list.shown.is_some() && self.look_with(turn, &all, id).await.is_err() {
                continue;
            }
            if let Ok(row) = self.list_read(&all, pick, list.shown.is_some()).await {
                prepared.insert(pick.line.clone(), row);
            }
        }
        let readings = prepared
            .iter()
            .map(|(line, row)| {
                let reading = match row {
                    Some((read, facts, audience)) => store::ListRow::Reviewed {
                        audience: audience.as_deref(),
                        at: read.at(),
                        effects: facts,
                    },
                    None => store::ListRow::Moved,
                };
                (line.clone(), reading)
            })
            .collect();
        let owner_turn = self.owner_turn.lock().await;
        let result = did(self
            .store
            .decide_changes(tap, &list, &readings, &all, now())
            .await?)?;
        drop(owner_turn);
        drop(turns);
        let Did::Now(done) = result else {
            let Some(before) = self.store.list_receipt(tap, &list).await? else {
                return Err(outdated("the receipt"));
            };
            let Did::Now(done) = did(before)? else {
                return Err(outdated("the receipt"));
            };
            return Ok(decisions(done));
        };
        if list.shown.is_some() {
            self.changed();
            for row in done.rows.iter().filter(|r| r.refused.is_none()) {
                if let Some(Some((read, _, _))) = prepared.get(&row.line) {
                    self.rules_soon(&read.artifact);
                }
            }
        }
        Ok(decisions(done))
    }
}
