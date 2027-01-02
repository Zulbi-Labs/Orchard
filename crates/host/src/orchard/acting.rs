//! Actions on things outside. Orchard keeps the yes before the program runs, and never says that
//! something happened if nobody knows it.

use std::sync::Arc;

use orchard_core::{
    artifact::{Values, filled},
    effective::Effective,
    request::{State, Why},
};
use orchard_packs::{Act, Acted, Ask};
use orchard_store::{
    self as store, ActionEnd, ActionView, ActionWords, AskedView, MadeArtifact, NewAction, SentYes,
    Stopped,
};
use tokio::sync::{OwnedMutexGuard, oneshot};

use super::{
    Orchard, Reply, SPACE, fault,
    kinds::{self, Known, scalar},
    nothing_here,
    owner::{Did, did, outdated, refused, tap},
    runs::now,
    show::moment,
    who_may::{read_draft, tasks_of, titles},
};
use crate::{secret, types::*};

/// One yes, on its way to the program.
pub(super) enum Last {
    Review(Box<(store::PendingReview, store::ActionWords)>),
    Rule(Arc<store::PreparedAction>),
    Confirmed(Box<super::confirmed::Order>),
    Tap(Box<store::OfKind>),
    Rollout(store::FlagPass),
    /// The owner deletes a flag for good, see [`Orchard::end_by_owner`]. This is the rollout, and what their
    /// tap began.
    End(String, store::DeleteNow),
    Already,
}

pub(super) fn account_of(there: &store::ArtifactView) -> Option<String> {
    let data: serde_json::Value = serde_json::from_str(&there.data).ok()?;
    data["account"].as_str().map(str::to_owned)
}

pub(super) fn posting_name(there: &store::ArtifactView) -> Option<String> {
    let data: serde_json::Value = serde_json::from_str(&there.data).ok()?;
    match data.get("postingName") {
        Some(name) => name.as_str().map(str::to_owned),
        None => there.acts_as.clone(),
    }
}

enum Finished {
    /// Nothing was decided, so the next look may begin it again.
    Undecided,
    /// The Host said no, because something changed since its first check.
    Overtaken,
    Sent(Option<String>),
}

/// What became of the last question of a program that acts for a rule.
enum Decision {
    /// It ended before it asked.
    NotAsked,
    /// The Host itself could not answer.
    Failed,
    Saved,
}

pub(super) struct Asked {
    pub last: Last,
    pub account: Option<String>,
    pub id: Option<String>,
    pub theirs: String,
    pub version: String,
    /// The action of the artifact type that its program gets.
    pub runs: String,
    pub did_it: bool,
    /// See [`Effective::only_asks`].
    pub only_asks: bool,
    pub input: Values,
    pub settings: Values,
    pub merges: bool,
    pub operation: String,
}

/// The source can recognize a second try of the same action by this.
pub(super) fn operation() -> String {
    format!("orchard-{}", secret::random::<16>())
}

impl Asked {
    fn of(&self) -> Act<'_> {
        Act {
            artifact: &self.theirs,
            version: &self.version,
            action: &self.runs,
            input: &self.input,
            operation: &self.operation,
            settings: &self.settings,
            merges: self.merges,
        }
    }
}

impl Orchard {
    pub(super) async fn act_for_owner(
        &self,
        owner: &str,
        artifact: &str,
        new: ActOnArtifact,
    ) -> Reply<ArtifactAction> {
        // Nobody looks and nobody else acts until it is known how this one ended. Where it is can change
        // with a look, and with that what the action does.
        let turn = self.artifacts.turn(artifact).await;
        let tap = tap(owner, &new.request_id);
        let given = read_values(new.input)?;
        // The same tap again only wants to know what came of it, whatever changed since.
        let sent_yes = SentYes {
            artifact,
            action: &new.action,
            given: &given,
            version: &new.version,
            reading: new.reading,
            shown: &new.shown,
            proposal: new.proposal.as_deref(),
            again_of: new.again_of.as_deref(),
            retry_of: new.retry_of.as_deref(),
        };
        if let Some(before) = self.store.acted_before(tap, sent_yes).await?
            && let Did::Before(id) | Did::Now(id) = did(before)?
        {
            return self.show_action(&id).await;
        }
        let all = self.all_kinds().await?;
        let there = self.store.artifact(SPACE, artifact).await?;
        let mut there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let known = all.usable(&there.kind)?;
        let as_shown = |there: &store::ArtifactView| {
            let action = known.action_at(there, &new.action);
            let action = action.ok_or_else(|| nothing_here("action"))?;
            if new.shown != known.shown(&action) {
                return Err(outdated("What this does has changed since."));
            }
            can_happen(&action)?;
            match known.impossible(there, &action) {
                Some(why) => Err(cannot(&action, &why)),
                None => Ok(action),
            }
        };
        let mut action = as_shown(&there)?;
        let input = sent(&action, &given, &new.version)?;
        self.still_named(artifact, &action, &given).await?;
        // Only a run that is there before the ask is known to belong to somebody else. And somebody can
        // have put a merge on hold since the last look.
        let of_kind = known.of_kind(&there);
        let merges = store::merges((&known.kind.name, &of_kind), &new.action, &input);
        if merges || (action.later.iter()).any(|later| later.parts().next().is_some()) {
            // Nothing outside is asked for an archived project either.
            if self.store.only_archived(SPACE, artifact).await? {
                return Err(refused(store::Refusal::ProjectArchived));
            }
            self.look_with(&turn, &all, artifact).await?;
            let now = self.store.artifact(SPACE, artifact).await?;
            there = now.ok_or_else(|| nothing_here("artifact"))?.artifact;
            action = as_shown(&there)?;
            if merges && let Some(why) = self.on_hold(known, &there).await? {
                return Err(Refusal::new(Problem::Blocked, why));
            }
        }
        if (new.proposal.is_some() || new.again_of.is_some() || new.retry_of.is_some())
            && let Err(why) = action.check_credit(&given, posting_name(&there).as_deref())
            && self.store.needs_credit(SPACE, sent_yes).await?
        {
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let words = words(&action, &input, there.acts_as.clone());
        let operation = operation();
        let of_kind = known.of_kind(&there);
        // Everything that decides what acts from then on is read while nothing else can be saved.
        let owner_turn = self.owner_turn.lock().await;
        let mut tasks = vec![];
        let mut places = vec![];
        if known.is_yes_after_draft(&action) {
            let now = self.store.artifact(SPACE, artifact).await?;
            let now = now.ok_or_else(|| nothing_here("artifact"))?.artifact;
            let then = self.acts_after_draft(known, &now, None).await?;
            read_draft(new.by_itself.as_deref(), &then)?;
            tasks = tasks_of(&now);
            places = known.draft_places(&now);
        }
        let names = titles(new.by_itself.as_deref());
        let begun = self.store.begin_action(
            tap,
            NewAction {
                artifact,
                action: &new.action,
                runs: &action.runs,
                given: &given,
                input: &input,
                version: &new.version,
                reading: new.reading,
                shown: &new.shown,
                kind: &of_kind,
                words: &words,
                operation: &operation,
                proposal: new.proposal.as_deref(),
                again_of: new.again_of.as_deref(),
                names: &names,
                places: &places,
                tasks: &tasks,
                retry_of: new.retry_of.as_deref(),
            },
            now(),
        );
        let begun = begun.await?;
        drop(owner_turn);
        let id = match did(begun)? {
            Did::Before(id) => return self.show_action(&id).await,
            Did::Now(id) => id,
        };
        let asked = Asked {
            id: Some(id.clone()),
            last: Last::Tap(Box::new(of_kind.clone())),
            account: account_of(&there),
            theirs: there.theirs,
            version: new.version,
            only_asks: action.only_asks(),
            runs: action.runs,
            did_it: action.did_it,
            input,
            settings: of_kind.settings,
            merges,
            operation,
        };
        self.carry_out(known, asked, artifact, turn).await;
        self.show_action(&id).await
    }

    /// Runs one that is saved as running, and answers once it is known how it ended. It goes on if
    /// whoever asked goes away. What was done can be what a rule waits for.
    pub(super) async fn carry_out(
        &self,
        known: &Arc<Known>,
        asked: Asked,
        artifact: &str,
        turn: OwnedMutexGuard<()>,
    ) {
        self.changed();
        let (ended, end) = oneshot::channel();
        let (known, artifact) = (known.clone(), artifact.to_owned());
        self.spawn(|orchard| async move {
            let kept = orchard.run_action(&known, &artifact, asked).await;
            drop(turn);
            let made = match kept {
                Ok(Finished::Sent(made)) => made,
                Ok(Finished::Undecided) => {
                    orchard.changed();
                    return;
                }
                // What is there now can allow it already, such as after a short pause.
                Ok(Finished::Overtaken) => {
                    orchard.changed();
                    orchard.rules_soon(&artifact);
                    return;
                }
                Err(refusal) => {
                    eprintln!("What came of an action was not kept: {}", refusal.message);
                    None
                }
            };
            orchard.changed();
            // What is different now is on the page before the answer, and nobody waits for more.
            for id in [Some(&artifact), made.as_ref()].into_iter().flatten() {
                if let Ok(all) = orchard.all_kinds().await {
                    let _: Reply<()> = orchard.look_now(&all, id).await;
                }
            }
            orchard.rules_soon(&artifact);
            let _: Result<(), ()> = ended.send(());
        });
        let _: Result<(), _> = end.await;
    }

    /// Runs the program for a yes that is saved, and keeps how it ended. The answer is another
    /// artifact that came of it.
    async fn run_action(
        &self,
        known: &Arc<Known>,
        artifact: &str,
        asked: Asked,
    ) -> Reply<Finished> {
        let confirmed = matches!(asked.last, Last::Confirmed(_));
        let pending = match &asked.last {
            Last::Rule(plan) => Some(plan.clone()),
            _ => None,
        };
        let immediate = !known.kind.asks_before.contains(&asked.runs);
        let (old, only_asks, merges) = (asked.id.clone(), asked.only_asks, asked.merges);
        let host = tokio::runtime::Handle::current();
        let orchard = self.clone();
        let ran = self.ask_kind(known, move |kind, ask| {
            let mut id = asked.id.clone();
            let mut decision = Decision::NotAsked;
            let asks_nothing = asked.merges && !kind.asks_before.contains(&asked.runs);
            let begun = std::sync::OnceLock::new();
            // The last thing before it starts, because a token, a line of others and its files can take a while.
            let may_start = || {
                (ask.may_start)()?;
                if !asks_nothing {
                    return Ok(());
                }
                fault::point("a merge starts");
                if orchard.is_closing() {
                    return Err("Orchard is stopping.".into());
                }
                let may = match (&asked.last, asked.id.as_deref()) {
                    (Last::Tap(of_kind), Some(id)) => host.block_on(
                        orchard.store.may_still_merge(SPACE, id, &asked.operation, of_kind, None),
                    ),
                    (Last::Rule(plan), _) => host.block_on(orchard.store.may_still_merge(
                        SPACE, begun.get().map(String::as_str).ok_or("Missing merge.")?,
                        &asked.operation, plan.kind(), Some(plan),
                    )),
                    _ => Ok(Err("Missing merge.")),
                };
                may.map_err(|_| "The last check failed.")?.map_err(String::from)
            };
            let mut decide = |send: bool| {
                let saved = matches!(decision, Decision::Saved);
                if !saved {
                    decision = Decision::Failed;
                    fault::point("action asks");
                }
                (ask.may_start)()?;
                if orchard.is_closing() {
                    return Err("Orchard is stopping.".into());
                }
                if !saved {
                    match &asked.last {
                        Last::Rule(plan) => {
                            if fault::fails("a rule is decided") {
                                return Err("Orchard could not save the decision.".into());
                            }
                            let saved = host
                                .block_on(orchard.store.send_prepared(SPACE, plan, now()))
                                .map_err(|_| "Orchard could not save the decision.".to_owned())?;
                            decision = Decision::Saved;
                            let saved = saved?;
                            id = Some(begun.get_or_init(|| saved).clone());
                            fault::point("a rule began");
                        }
                        Last::Review(plan) => {
                            let answer=store::ReviewAnswer{
                                input:&asked.input,settings:&asked.settings,operation:&asked.operation,words:&plan.1,
                            };
                            let saved=host.block_on(orchard.store.send_review_answer(SPACE,&plan.0,answer,now()))
                                .map_err(|_| "Orchard could not save the answer.".to_owned())?;
                            id=Some(saved.ok_or("The review or its permission changed.")?);
                        }
                        Last::Confirmed(_) => {}
                        Last::Tap(of_kind) => {
                            if !host
                                .block_on(orchard.store.send_tapped(
                                    SPACE,
                                    id.as_deref().ok_or("Missing tap.")?,
                                    &asked.operation,
                                    of_kind,
                                    now(),
                                ))
                                .map_err(|_| "Orchard could not save the decision.".to_owned())?
                            {
                                return Err(
                                    "The approval or work changed before it could be sent, or somebody set a hold.".into()
                                );
                            }
                        }
                        Last::Rollout(pass) => {
                            let id = id.as_deref().ok_or("Missing move.")?;
                            let may = orchard.store.may_still_move(SPACE, id, *pass, now());
                            let may = host.block_on(may);
                            if !may.map_err(|_| "Orchard could not save the decision.".to_owned())? {
                                return Err("Something changed before it could be sent.".into());
                            }
                        }
                        Last::End(rollout, started) => {
                            let may = host.block_on(orchard.may_still_end(rollout, started, now()));
                            if !may.map_err(|_| "Orchard could not save the decision.".to_owned())? {
                                return Err("Something changed before it could be sent.".into());
                            }
                        }
                        Last::Already => {
                            return Err("No pending approval.".into());
                        }
                    }
                    decision = Decision::Saved;
                }
                if send && asked.merges {
                    fault::point("a merge asks to send");
                    if let Last::Confirmed(order) = &asked.last {
                        let id = id.as_deref().ok_or("Missing confirmation.")?;
                        if orchard.is_closing() {
                            return Err("Orchard is stopping.".into());
                        }
                        let checking = order.step(&asked.operation);
                        let may = orchard.store.send_confirmed(SPACE, id, &checking);
                        if !host.block_on(may).map_err(|_| "The last check failed.")? {
                            return Err("The confirmation no longer allows this action.".into());
                        }
                        fault::point("a merge was sent");
                        return Ok(());
                    }
                    let (of_kind, plan) = match &asked.last {
                        Last::Rule(plan) => (plan.kind(), Some(plan.as_ref())),
                        Last::Tap(kind) => (kind.as_ref(), None),
                        _ => return Err("Missing merge.".into()),
                    };
                    let id = id.as_deref().ok_or("Missing merge.")?;
                    let may = orchard.store.may_still_merge(SPACE, id, &asked.operation, of_kind, plan);
                    if orchard.is_closing() {
                        return Err("Orchard is stopping.".into());
                    }
                    host.block_on(may).map_err(|_| "The last check failed.")??;
                    fault::point("a merge was sent");
                }
                Ok(())
            };
            // An artifact type that never asks can write as soon as it starts.
            if matches!(asked.last, Last::Rollout(_) | Last::Rule(_))
                && immediate
                && let Err(why) = decide(false)
            {
                return (id, Acted::Refused(why), decision, false);
            }
            let (acted, _, refused) = match asked.last {
                Last::End(..) => match decide(false) {
                    Ok(()) => {
                        let (acted, why) = kind.end(ask, &asked.of());
                        (acted, why, false)
                    }
                    Err(why) => (Acted::Refused(why), String::new(), false),
                },
                _ => kind.act_observed(
                Ask {
                    may_start: &may_start,
                    ..ask
                },
                &asked.of(),
                asked.account.as_deref(),
                match &asked.last {
                    Last::Confirmed(order) => Some(&order.read.comparison),
                    _ => None,
                },
                &mut decide,
            ),
            };
            let end = match acted {
                Acted::Unsure(why) if asked.did_it => {
                    let (known, _) = kind.did_it(ask, &asked.of());
                    match known {
                        Acted::Unsure(_) => Acted::Unsure(why),
                        known => known,
                    }
                }
                acted => acted,
            };
            (id, end, decision, refused)
        });
        let result = ran.await;
        if immediate
            && !merges
            && let (Some(plan), Err(why)) = (&pending, &result)
            && !self.is_closing()
        {
            // A refusal to run these files used to be recorded before the last check moved to launch.
            self.store
                .rule_did_not_start(SPACE, plan, now(), why, true)
                .await?;
            return Ok(Finished::Undecided);
        }
        let (mut id, acted, decision, refused) =
            result.unwrap_or_else(|why| (old, Acted::Refused(why), Decision::Failed, false));
        if let Acted::Held(why, _) = &acted {
            let receipt = id.as_deref().map(|id| (id, why.as_str()));
            self.store
                .observe_merge(SPACE, artifact, orchard_store::Observation::Held(receipt))
                .await?;
        } else if merges
            // Stopped requests resume. A failed one-off confirmation must
            // instead keep its refusal unless the Host itself was stopping.
            && (!confirmed || self.is_closing())
            && !refused
            && let Acted::Refused(why) | Acted::AccountChanged(why) = &acted
        {
            if let Some(plan) = &pending {
                // A refusal saved by send_prepared already has its own reason.
                if id.is_some() || !matches!(decision, Decision::Saved) {
                    let closing = self.is_closing();
                    let why = if closing {
                        "Orchard stopped before it sent this merge."
                    } else {
                        why
                    };
                    self.store
                        .merge_interrupted(SPACE, plan, id.as_deref(), why, closing, now())
                        .await?;
                }
                return Ok(Finished::Undecided);
            }
            if let Some(id) = id.as_deref() {
                let why = if self.is_closing() {
                    "Orchard stopped before it sent this merge."
                } else {
                    why
                };
                self.store
                    .observe_merge(
                        SPACE,
                        artifact,
                        orchard_store::Observation::Stopped(id, why),
                    )
                    .await?;
            } else if matches!(acted, Acted::Refused(_)) {
                return Ok(Finished::Undecided);
            }
        }
        if let Some(plan) = pending {
            match (decision, &acted) {
                (Decision::Saved, _) => {}
                // Stopping also ends the program. Neither that nor a fault of the Host says anything
                // about the action, so no try is used.
                (Decision::NotAsked, _) if self.is_closing() => return Ok(Finished::Undecided),
                (Decision::Failed, Acted::Refused(why)) => {
                    eprintln!("A rule could not act: {why}");
                    return Ok(Finished::Undecided);
                }
                (Decision::Failed, _) => return Ok(Finished::Undecided),
                (Decision::NotAsked, Acted::AccountChanged(why)) => {
                    self.store
                        .rule_did_not_start(SPACE, &plan, now(), why, false)
                        .await?;
                    return Ok(Finished::Undecided);
                }
                // A refusal before the question uses a try, unless local authority ended first.
                (Decision::NotAsked, _) => {
                    id = self.store.send_prepared(SPACE, &plan, now()).await?.ok();
                }
            }
        }
        let Some(id) = id else {
            return Ok(Finished::Overtaken);
        };
        fault::point("an artifact type did it");
        self.keep_end(&id, acted, only_asks)
            .await
            .map(Finished::Sent)
    }

    async fn keep_end(&self, id: &str, acted: Acted, only_asks: bool) -> Reply<Option<String>> {
        let (state, says) = match &acted {
            Acted::Did { says, asked, .. } if *asked || only_asks => {
                (store::ActionState::Asked, says)
            }
            Acted::Did { says, .. } => (store::ActionState::Did, says),
            Acted::Refused(why) | Acted::AccountChanged(why) | Acted::Held(why, _) => {
                (store::ActionState::Refused, why)
            }
            Acted::Unsure(why) => (store::ActionState::Unsure, why),
            Acted::DidNot(why) => (store::ActionState::DidNot, why),
        };
        let mut end = ActionEnd {
            state,
            says,
            version: None,
            entry: None,
            made: None,
        };
        if let Acted::Did {
            version,
            entry,
            made,
            direct,
            ..
        } = &acted
        {
            end.version = version.as_deref();
            end.entry = entry.as_deref();
            end.made = made.as_ref().map(|made| MadeArtifact {
                direct: *direct,
                theirs: &made.id,
                place: made.place.as_deref(),
                title: &made.title,
                link: made.link.as_deref(),
            });
        }
        self.store.end_action(SPACE, id, end, now()).await?;
        let kept = self.store.action(SPACE, id).await?;
        Ok(kept.and_then(|kept| kept.made))
    }

    /// The last Host ended while these ran. If their artifact type can say whether they happened, it is asked
    /// once, which changes nothing outside.
    pub(super) async fn settle_cut_off(&self) -> Reply<()> {
        let why = "Orchard ended before its program had answered.";
        self.store.cut_off_actions(SPACE, why, now()).await?;
        let open = self.store.open_actions(SPACE).await?.into_iter();
        let open = open.filter(|one| one.state == store::ActionState::Unsure);
        let open: Vec<_> = open.collect();
        if open.is_empty() {
            return Ok(());
        }
        let all = self.all_kinds().await?;
        for one in open {
            let known = all.named(&one.kind).filter(|known| known.may_run());
            let action = known.and_then(|known| known.kind.described(&one.runs));
            let (Some((known, action)), Some(operation)) = (known.zip(action), one.operation)
            else {
                continue;
            };
            // Another version of the artifact type can mean something else with the same words.
            if known.digest != one.digest || !action.did_it {
                continue;
            }
            // Its program knows nothing of what the owner made of it.
            let only_asks = one.request.is_some() && action.later.is_none();
            let _turn = self.artifacts.turn(&one.artifact).await;
            let asked = Asked {
                id: Some(one.id.clone()),
                last: Last::Already,
                account: None,
                theirs: one.theirs,
                version: one.version,
                runs: one.runs,
                did_it: true,
                only_asks,
                input: one.input,
                settings: one.settings,
                // Nothing is sent any more.
                merges: false,
                operation,
            };
            let said = self.ask_kind(known, move |kind, ask| kind.did_it(ask, &asked.of()).0);
            if let Ok(acted @ (Acted::Did { .. } | Acted::DidNot(_))) = said.await {
                self.keep_end(&one.id, acted, only_asks).await?;
                self.changed();
            }
        }
        Ok(())
    }

    pub(super) async fn decline(
        &self,
        owner: &str,
        id: &str,
        no: DeclineAction,
    ) -> Reply<ArtifactAction> {
        let tap = tap(owner, &no.request_id);
        did(self.store.decline_action(tap, id, now()).await?)?;
        self.changed();
        self.show_action(id).await
    }

    pub(super) async fn say_happened(
        &self,
        owner: &str,
        id: &str,
        said: SettleAction,
    ) -> Reply<ArtifactAction> {
        let tap = tap(owner, &said.request_id);
        did(self
            .store
            .settle_action(tap, id, said.happened, now())
            .await?)?;
        self.changed();
        self.show_action(id).await
    }

    async fn show_action(&self, id: &str) -> Reply<ArtifactAction> {
        let there = self.store.action(SPACE, id).await?;
        let there = there.ok_or_else(|| nothing_here("action"))?;
        let whole = self.store.artifact(SPACE, &there.artifact).await?;
        let whole = whole.ok_or_else(|| nothing_here("artifact"))?;
        let kinds = self.all_kinds().await?;
        let known = kinds.named(&whole.artifact.kind);
        let all = actions_here(known, &whole.artifact, &whole.actions);
        let one = all.into_iter().find(|one| one.id == id);
        Ok(one.unwrap_or_else(|| shown(there)))
    }
}

/// Each with what the owner can still do about it, in the words of its artifact type.
pub(super) fn actions_here(
    known: Option<&Arc<Known>>,
    there: &store::ArtifactView,
    all: &[store::ActionView],
) -> Vec<ArtifactAction> {
    let shown = all.iter().map(|view| {
        let same_as = known
            .filter(|_| view.state == store::ActionState::Asks)
            .and_then(|known| {
                let action = known.action_at(there, &view.action)?;
                let given = action.given(&view.input);
                known.same_as(there, (&action, &given))
            });
        let mut one = ArtifactAction {
            same_as,
            ..shown(view.clone())
        };
        if let Some(request) = &mut one.request {
            request.tries = tries(view, all);
        }
        one
    });
    shown.collect()
}

/// The words of the artifact type for exactly this one, as the owner reads them before the yes.
pub(super) fn words(action: &Effective, input: &Values, acts_as: Option<String>) -> ActionWords {
    let inputs = action.all_inputs();
    let filled = |text: &str| filled(text, &inputs, input);
    ActionWords {
        title: action.title.clone(),
        changes: filled(&action.changes),
        protects: filled(&action.protects),
        risk: action.risk.as_deref().map(filled),
        acts_as,
        seen_by_others: action.seen_by_others,
        can_be_undone: action.can_be_undone,
    }
}

/// Whether anybody can do it, such as after the artifact type lost what it needs.
pub(super) fn can_happen(action: &Effective) -> Reply<()> {
    match &action.rests {
        None => Ok(()),
        Some(why) => Err(cannot(action, why)),
    }
}

fn cannot(action: &Effective, why: &str) -> Refusal {
    let why = format!("“{}” cannot be done now. {why}", action.title);
    Refusal::new(Problem::Blocked, why)
}

/// All that the program gets, if the action takes what somebody said.
pub(super) fn sent(action: &Effective, given: &Values, version: &str) -> Reply<Values> {
    let all = action.sent(given, version);
    all.map_err(|why| Refusal::new(Problem::Invalid, why))
}

pub(super) fn read_values(given: Vec<InputValue>) -> Reply<Values> {
    let mut input = Values::new();
    for InputValue { name, value } in given {
        let value = kinds::value(&name, &value)?;
        if input.insert(name.clone(), value).is_some() {
            let why = format!("{name} is there twice.");
            return Err(Refusal::new(Problem::Invalid, why));
        }
    }
    Ok(input)
}

/// Everything that was asked for with this one since the count began, out of `all`, which begins with
/// the newest.
fn tries(one: &ActionView, all: &[ActionView]) -> Vec<AskedOnce> {
    if one.request.as_ref().is_none_or(|request| request.replaced) {
        return vec![];
    }
    let same = all.iter().filter(|other| {
        other.action == one.action && other.version == one.version && other.at <= one.at
    });
    let mut tries = vec![];
    for other in same {
        let Some(request) = &other.request else {
            continue;
        };
        tries.push(AskedOnce {
            action_id: other.id.clone(),
            at: moment(request.asked_at.or(other.decided_at).unwrap_or(other.at)),
            state: asked_state(request.state),
            why: request.why.map(asked_why),
            outcome: request.outcome.clone(),
            link: request.link.clone(),
        });
        if request.new_count {
            break;
        }
    }
    tries.reverse();
    tries
}

pub(super) fn asked_state(state: Option<State>) -> AskedState {
    match state {
        None => AskedState::Sending,
        Some(State::Asked) => AskedState::Asked,
        Some(State::Running) => AskedState::Running,
        Some(State::Happened) => AskedState::Happened,
        Some(State::Failed) => AskedState::Failed,
        Some(State::NoAnswer) => AskedState::NoAnswer,
    }
}

fn asked_why(why: Why) -> AskedWhy {
    match why {
        Why::Real => AskedWhy::Real,
        Why::Flaky => AskedWhy::Flaky,
        Why::Unknown => AskedWhy::Unknown,
        Why::Silent => AskedWhy::Silent,
        Why::Unended => AskedWhy::Unended,
        Why::Passed => AskedWhy::Passed,
    }
}

fn request(view: AskedView, happened_to: Option<String>) -> AskedOutside {
    AskedOutside {
        state: asked_state(view.state),
        also: view.also,
        tries: vec![],
        why: view.why.map(asked_why),
        part: view.part,
        outcome: view.outcome,
        link: view.link,
        since: view.asked_at.map(moment),
        until: view.until.map(moment),
        next_at: view.next_at.map(moment),
        retry_waits: view
            .retry_waits
            .then(|| "The retry waits for the task to come back.".into()),
        stopped: view.stopped.map(|stopped| match stopped {
            Stopped::NewVersion => AskedStop::NewVersion,
            Stopped::Real => AskedStop::Real,
            Stopped::Condition => AskedStop::Condition,
            Stopped::NoRule => AskedStop::NoRule,
            Stopped::LastTry => AskedStop::LastTry,
            Stopped::Kind => AskedStop::Kind,
            Stopped::Place => AskedStop::Place,
            Stopped::Rule => AskedStop::Rule,
            Stopped::Settled => AskedStop::Settled,
        }),
        happened_to,
    }
}

pub(super) fn shown(view: ActionView) -> ArtifactAction {
    let happened_to = view.after.filter(|after| *after != view.version);
    let input = view.input.iter().map(|(name, value)| InputValue {
        name: name.clone(),
        value: scalar(value),
    });
    let words = view.words;
    ArtifactAction {
        input: input.collect(),
        id: view.id,
        artifact_id: view.artifact,
        artifact: view.of,
        action: view.action,
        title: words.title,
        changes: words.changes,
        protects: words.protects,
        version: view.version,
        state: match view.state {
            store::ActionState::Asks => ActionState::Asks,
            store::ActionState::Declined => ActionState::Declined,
            store::ActionState::Outdated => ActionState::Outdated,
            store::ActionState::Running => ActionState::Running,
            store::ActionState::Asked => ActionState::Asked,
            store::ActionState::Did => ActionState::Did,
            store::ActionState::Refused => ActionState::Refused,
            store::ActionState::Unsure => ActionState::Unsure,
            store::ActionState::DidNot => ActionState::DidNot,
        },
        by: by(view.by),
        at: moment(view.at),
        seen_by_others: words.seen_by_others,
        can_be_undone: words.can_be_undone,
        acts_as: words.acts_as,
        risk: words.risk,
        task_id: view.task,
        why: view.why,
        decided_by: view.decided_by,
        rule: view.rule,
        decided_at: view.decided_at.map(moment),
        ended_at: view.ended_at.map(moment),
        says: view.says,
        made: view.made,
        again_of: view.again_of,
        tried_again: view.tried_again.then_some(true),
        merge_stopped: view.merge_stopped.then_some(true),
        request: view.request.map(|one| request(one, happened_to)),
        same_as: None,
    }
}

pub(super) fn by(by: store::ActionBy) -> ActionBy {
    match by {
        store::ActionBy::Owner => ActionBy::Owner,
        store::ActionBy::Agent => ActionBy::Agent,
        store::ActionBy::Lead => ActionBy::Lead,
        store::ActionBy::Kind => ActionBy::Kind,
        store::ActionBy::Rule => ActionBy::Rule,
    }
}

#[test]
fn each_artifact_handoff_has_a_place_decision() {
    use std::collections::BTreeSet;
    // Labels are ordinary actions. Tap and End carry the owner's own decision.
    let flags = include_str!("rollouts.rs");
    assert_eq!(flags.matches("FlagPass::OffTap").count(), 2);
    assert!(flags.contains("if let Did::Now(pass) = did"));
    assert!(flags.contains("let sent = self.move_with(rollout, None, pass)"));
    let acting = include_str!("acting.rs");
    let variants = acting
        .split_once("enum Last {")
        .unwrap()
        .1
        .split_once("\n}")
        .unwrap()
        .0;
    let names = variants
        .lines()
        .map(str::trim)
        .filter(|s| s.starts_with(char::is_uppercase))
        .map(|s| s.split(['(', ',']).next().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        names,
        BTreeSet::from([
            "Tap",
            "Rule",
            "Confirmed",
            "Review",
            "Rollout",
            "End",
            "Already"
        ])
    );
}
