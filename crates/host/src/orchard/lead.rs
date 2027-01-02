//! The project's Lead: the only worker that starts without a tap, and only through the store's
//! rule. Nothing here starts one again after a usage limit, a failure or a stop.

use orchard_core::{AccountKind, Budget, RoutePolicy, RunFor, lead::Skip};
use orchard_store::{AccountView, Asks, LeadStarted, LeadView, ToOffer, Worker};

use super::{Orchard, Reply, SPACE, asks::For, fault, limits::LookedAt, lock, runner, runs::Why};
use crate::types::{Changed, Problem, Refusal};

/// Where there is no account.
pub(super) fn allows_nothing() -> RoutePolicy {
    RoutePolicy {
        route: AccountKind::StandIn.route(),
        source_allowed: false,
        provider_allowed: false,
        data_allowed: false,
        grant_active: false,
        budget: Budget::Spent,
        balanced: false,
    }
}

impl Orchard {
    pub(super) async fn account_of(&self, worker: &Worker) -> Reply<AccountView> {
        let standing = self.standing(worker).await?;
        self.account(&standing.account).await
    }

    /// What the Host allows the account of a project's Lead.
    pub(super) async fn lead_policy(&self, project: &str) -> Reply<RoutePolicy> {
        match self.project_view(project).await?.lead {
            Some(lead) => Ok(self.tools.policy(&self.account(&lead.account).await?)),
            None => Ok(allows_nothing()),
        }
    }

    /// Where a Lead's notes begin.
    pub(super) async fn empty_notes(&self, project: &str) -> Reply<String> {
        let notes = self.notes_of(project).await?;
        let empty = runner(move || notes.empty_base()).await?;
        Ok(empty.as_str().into())
    }

    /// Starts the Lead if questions wait and it may start by itself. Otherwise the store gives
    /// them to the owner.
    pub(super) async fn wake_lead(&self, project: &str) {
        if self.is_closing() {
            return;
        }
        let blocked = match self.try_wake_lead(project).await {
            Err(refusal) if refusal.error == Problem::Busy => {
                Some(super::beforehand::WaitReason::from_refusal(refusal, true))
            }
            Err(refusal) => {
                eprintln!("The Lead of {project} was not started: {}", refusal.message);
                None
            }
            Ok(()) => None,
        };
        let changed = {
            let mut waits = lock(&self.lead_model_waits);
            match blocked {
                Some(why) => waits.insert(project.into(), why.clone()) != Some(why),
                None => waits.remove(project).is_some(),
            }
        };
        if changed && let Some(outside) = self.outside.get() {
            outside.feed.changed(Changed {
                projects: vec![project.into()],
                ..Changed::default()
            });
        }
        self.changed();
    }

    async fn try_wake_lead(&self, project: &str) -> Reply<()> {
        let starts_itself = |lead: LeadView| lead.starts_itself;
        let room = match self
            .project_view(project)
            .await?
            .lead
            .is_some_and(starts_itself)
        {
            // The store says no in any case.
            false => None,
            // Before its tool, and before the store counts a start. It is tried again once there is room.
            true => Some(self.disk_for_start(project).await?),
        };
        let mut took_too_long = false;
        let (account, ready, base, _turn) = loop {
            let view = self.project_view(project).await?;
            let Some(asked) = view.lead else {
                return Ok(());
            };
            let held = self.store.pause_holds_lead(SPACE, project).await?;
            if !held
                && asked.starts_itself
                && !asked.waiting.is_empty()
                && let Some(wait) = view.usage.limits.warning()
            {
                return Err(Refusal {
                    project_limit: Some(true),
                    ..Refusal::new(Problem::Busy, wait.to_string())
                });
            }
            let before = self.account(&asked.account).await?;
            // If it may not start by itself or the project is paused, the store says no in any case.
            // Then its tool is not asked for nothing.
            let (ready, looked) = match asked.starts_itself && !held {
                true => self.is_ready(&before, &asked.asks).await?,
                false => (Ok(true), None),
            };
            let turn = self.owner_turn.lock().await;
            // The owner can end the pause meanwhile, and then the tool has to be asked after all.
            if self.store.pause_holds_lead(SPACE, project).await? != held {
                continue;
            }
            let Some(lead) = self.project_view(project).await?.lead else {
                return Ok(());
            };
            // The owner can choose another account while the tool thinks.
            let setting =
                |lead: &LeadView| (lead.account.clone(), lead.starts_itself, lead.asks.clone());
            if setting(&lead) != setting(&asked) {
                continue;
            }
            let account = self.account(&lead.account).await?;
            // The owner can keep less by now, and then the Lead gets the question after all.
            if ready == Err(Skip::KeepsRest) && account.keeps != before.keeps {
                continue;
            }
            // Before the last look at the rest, because git can take long.
            let base = match ready.is_ok() && !held {
                true => Some(self.empty_notes(project).await?),
                false => None,
            };
            fault::point("the Lead has its notes");
            // Only one that may start by itself was asked about the rest.
            let starts = asked.starts_itself && base.is_some() && ready == Ok(true);
            if !starts {
                break (account, ready, base, turn);
            }
            match self.still_leaves_the_rest(&account, looked) {
                Ok(true) => break (account, ready, base, turn),
                Ok(false) => {}
                // What its tool said before is known by now, so once more is quicker. If not, the owner gets it.
                Err(_) if !took_too_long => took_too_long = true,
                Err(_) => break (account, Err(Skip::TooSlow), base, turn),
            }
        };
        let ready = match ready {
            Ok(ready) => ready,
            Err(why) => {
                let skipped = self.store.lead_does_not_start(SPACE, project, why);
                return Ok(skipped.await?);
            }
        };
        let Some(base) = base else {
            fault::point("a pause leaves the Lead nothing");
            self.store.start_no_lead(SPACE, project).await?;
            return Ok(());
        };
        let (mut policy, reach) = (self.tools.policy(&account), self.tools.reach(&account));
        policy.provider_allowed &= ready && self.tools.why_not_start(&account.id).is_none();
        let who = self.tools.who(&account.id);
        let started = (self.store).start_lead(SPACE, project, &base, policy, reach);
        // Another run may have taken the project over its limit while the tool answered.
        let started = match started.await.map_err(Refusal::from) {
            Err(why) if why.error == Problem::Blocked => {
                return Err(Refusal {
                    error: Problem::Busy,
                    ..why
                });
            }
            other => other?,
        };
        if let LeadStarted::New(handed) = started {
            fault::point("lead started");
            self.launch_with(handed.worker, account.id, who, room, None);
        }
        Ok(())
    }

    /// Gives each new result of a project to its Lead, where the owner lets it accept and nothing
    /// speaks against it. The owner has every other one. Returns at once.
    pub(super) fn offer_results(&self, project: &str) {
        let Some(mut turn) = self.offering.begins(project) else {
            return;
        };
        let project = project.to_owned();
        self.spawn(|orchard| async move {
            loop {
                orchard.look_at_results(&project).await;
                if !turn.goes_on(orchard.is_closing()) {
                    return;
                }
            }
        });
    }

    async fn look_at_results(&self, project: &str) {
        if self.is_closing() {
            return;
        }
        let new = match self.store.results_to_offer(SPACE, project).await {
            Ok(new) => new,
            Err(error) => {
                eprintln!("The results of {project} stay with the owner: {error}");
                return;
            }
        };
        let mut given = false;
        for one in new {
            // The others do not wait for one that fails.
            match self.offer(&one).await {
                Ok(with_lead) => given |= with_lead,
                Err(refusal) => {
                    let why = refusal.message;
                    eprintln!("A result of {project} stays with the owner: {why}");
                }
            }
            self.changed();
        }
        if given {
            let project = project.to_owned();
            self.spawn(|orchard| async move { orchard.wake_lead(&project).await });
        }
    }

    async fn offer(&self, new: &ToOffer) -> Reply<bool> {
        // Without a start the store gives it to the owner.
        let base = new.base.as_deref().unwrap_or(&new.commit);
        let touched = self.touched(&new.project, base, &new.commit, &new.checks);
        let touched = match touched.await {
            Ok(touched) => Some(touched),
            // The next start looks again.
            Err(refusal) if self.is_closing() => return Err(refusal),
            Err(refusal) => {
                eprintln!("Orchard cannot read a change: {}", refusal.message);
                None
            }
        };
        let policy = self.lead_policy(&new.project).await?;
        let offered = (self.store).offer_result(SPACE, new, touched.as_ref(), policy);
        Ok(offered.await?)
    }

    /// Whether the Lead's tool can work, before it starts by itself. An error says what else is in the way:
    /// it does not have what the owner chose, or less is left than they keep.
    async fn is_ready(
        &self,
        account: &AccountView,
        asks: &Asks,
    ) -> Reply<(Result<bool, Skip>, LookedAt)> {
        // Before the tool, so that it is not asked for nothing again and again.
        let offered = |why: crate::types::Refusal| {
            if why.error == Problem::Busy {
                Err(why)
            } else {
                Ok(Err(Skip::NotOffered))
            }
        };
        if let Err(why) = self.is_known_to_have(account, asks).await {
            return Ok((offered(why)?, None));
        }
        if self.ask_before_start(&account.id).await.is_err() {
            return Ok((Ok(false), None));
        }
        self.name_when_asked(&account.id).await?;
        let Ok(looked) = self.leaves_the_rest(account).await else {
            return Ok((Err(Skip::KeepsRest), None));
        };
        let can = self.can_ask(account, asks, For::Start).await;
        let ready = match can {
            Ok(()) => Ok(true),
            Err(why) => offered(why)?,
        };
        Ok((ready, looked))
    }

    /// Before a tap that starts the Lead.
    pub(super) async fn lead_can_ask(&self, project: &str) -> Reply<()> {
        match self.project_view(project).await?.lead {
            Some(lead) => {
                let account = self.account(&lead.account).await?;
                self.can_ask(&account, &lead.asks, For::Tap).await
            }
            None => Ok(()),
        }
    }

    /// Gives the owner what was with a Lead for too long, and ends that Lead. Also ends a run in a
    /// thread whose time is up.
    pub(super) async fn stop_overdue_leads(&self) {
        let _turn = self.owner_turn.lock().await;
        match self.store.hand_up_overdue(SPACE).await {
            Ok(fenced) => {
                for worker in fenced {
                    let is_for = self.standing(&worker).await.map(|found| found.is_for);
                    let why = match is_for {
                        Ok(RunFor::Thread) => Why::ThreadTooLate,
                        Ok(RunFor::Logs { .. }) => Why::LogsOver,
                        _ => Why::TooLate,
                    };
                    self.halt(&worker, why);
                }
            }
            Err(error) => eprintln!("Overdue questions could not be looked up: {error}"),
        }
    }

    /// A Lead that ended may have questions that arrived meanwhile, and a flag waits for whoever reads its
    /// logs.
    pub(super) async fn after_run(&self, worker: &Worker) {
        let Ok(standing) = self.standing(worker).await else {
            return;
        };
        match standing.is_for {
            RunFor::Lead { project } => self.wake_lead(&project).await,
            RunFor::Logs { rollout } => self.move_and_say(&rollout).await,
            RunFor::ReviewRequest { .. } => self.changed(),
            RunFor::Task { .. } | RunFor::Thread => {}
        }
    }
}
