//! Starts what the owner approved to start by itself. Everything that a tap on Start compares is
//! looked at here right before, and the store looks again. See decision 003.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use orchard_core::{Budget, handoff::Blocked};
use orchard_store::{
    self as store, AccountView, ByItself, Order, Tap, TaskView, ToContinue, ToStart,
};

use tokio::time::Instant;

use super::{
    Orchard, Reply, SPACE,
    disk_room::Taken,
    fault,
    first::StartedBy,
    lock,
    owner::{outdated, pause_shown, refused, starts_shown},
    resolve_start::{Bound, When},
    runs::now,
    show,
};
use crate::types::*;

/// A limit or a repository that comes back tells nobody.
const AGAIN: Duration = Duration::from_secs(60);

/// Orchard needs a moment after each worker, and nobody has to hear of that.
const SETTLES: Duration = Duration::from_secs(15);

/// Moments of limits in Unix seconds, each with its task, see [`store::Store::moments_after_limits`].
type Moments = Vec<(i64, String)>;

/// The tasks to tell about, because one of their moments passed, and the moments that are still to come. Work
/// that waits for a reset asks its owner then, and what a page says about the end of a pause changes too.
///
/// One that was `coming` can be gone from what is `found` once it passed, and a run can end during a pass of
/// the loop with a reset that is over at the end of that pass.
fn passed(coming: Moments, found: Moments, until: i64) -> (Vec<String>, Moments) {
    let is_over = |(at, _): &(i64, String)| *at <= until;
    let (over, rest): (Moments, _) = found.into_iter().partition(is_over);
    let over = over.into_iter().chain(coming.into_iter().filter(is_over));
    let tasks: BTreeSet<_> = over.map(|(_, task)| task).collect();
    (tasks.into_iter().collect(), rest)
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum WaitReason {
    Project { automatic: bool },
    Other(String),
}

impl WaitReason {
    pub(super) fn from_refusal(why: Refusal, automatic: bool) -> Self {
        if why.project_limit == Some(true) {
            Self::Project { automatic }
        } else {
            Self::Other(why.message)
        }
    }

    pub(super) async fn current(self, orchard: &Orchard, task: &str) -> Reply<Option<String>> {
        match self {
            Self::Other(why) => Ok(Some(why)),
            Self::Project { automatic } => {
                Ok(orchard.store.task_wait(SPACE, task, automatic).await?)
            }
        }
    }
}

impl Orchard {
    pub(super) async fn current_stuck(&self) -> Reply<BTreeMap<String, show::StartWait>> {
        let waits = lock(&self.stuck).clone();
        let mut current = BTreeMap::new();
        for (phase, (task, wait)) in waits {
            let project_limit = matches!(wait, WaitReason::Project { .. });
            if let Some(why) = wait.current(self, &task).await? {
                current.insert(phase, show::StartWait { why, project_limit });
            }
        }
        if !lock(&self.interrupted).is_empty() {
            for one in self.store.interrupts(SPACE).await? {
                if one.settled
                    && !one.is_over
                    && let orchard_core::RunFor::Task { task, .. } = one.is_for
                    && let Some(why) = self.store.task_wait(SPACE, &task, false).await?
                {
                    let why = format!("{why}. It goes on when a place is free.");
                    current.insert(
                        one.worker.phase,
                        show::StartWait {
                            why,
                            project_limit: true,
                        },
                    );
                }
            }
        }
        Ok(current)
    }

    async fn as_approved(&self, one: &ToStart, account: &AccountView, resume: bool) -> Reply<()> {
        use orchard_core::beforehand::Moment;
        let moment = if one.answers {
            Moment::Answer
        } else if one.again {
            Moment::Retry
        } else {
            Moment::Start
        };
        let at = if !one.exact_models {
            When::Legacy(moment)
        } else if resume {
            When::Resume(moment)
        } else {
            When::Approved(moment)
        };
        let bound = Bound {
            phase: &one.phase,
            account,
            asks: &one.asks,
            person: one.signed_in.as_deref(),
            limited: one.limited,
            same: one.same_model,
        };
        let result = self.resolve_bound(bound, at).await;
        // An earlier run can predate sign-in records. Its answer must also
        // expire when the tool confirms the current payer without a change.
        if !resume
            && result.is_err()
            && let Some(person) = self.tools.who(&one.account)
            && Some(&person) != one.signed_in.as_ref()
        {
            self.store
                .observed_person(SPACE, &one.account, store::SignIn::In(Some(person)))
                .await?;
            self.changed();
        }
        result.map(|_| ())
    }

    pub(super) async fn start_what_is_approved(self) {
        let mut closing = self.closing.subscribe();
        let (mut since, mut coming) = (now(), vec![]);
        let mut reviews = super::review_requests::Attempts::default();
        loop {
            let until = now();
            match self.store.moments_after_limits(SPACE, since / 1000).await {
                Ok(found) => {
                    let over;
                    (over, coming) = passed(coming, found, until / 1000);
                    self.tasks_changed(over);
                    since = until;
                }
                Err(error) => {
                    eprintln!("When a limit resets is not known: {error}");
                    // The next look finds them again, and one that is over would keep this loop awake.
                    coming.clear();
                }
            }
            self.start_approved().await;
            if let Err(why) = Box::pin(self.handle_reviews(&mut reviews, AGAIN)).await {
                eprintln!("Orchard could not read reviews: {}", why.message);
            }
            let settles = |since: &Instant| since.elapsed() < SETTLES;
            let again = match lock(&self.unconfirmed).values().any(settles) {
                true => SETTLES,
                false => AGAIN,
            };
            let first = coming.first().map_or(again, |(at, _)| {
                let wait = at.saturating_mul(1000).saturating_sub(now());
                Duration::from_millis(wait.max(1).unsigned_abs())
            });
            tokio::select! {
                () = self.maybe_free.notified() => {}
                () = tokio::time::sleep(again.min(first)) => {}
                _ = closing.wait_for(|closing| *closing) => return,
            }
        }
    }

    pub(super) fn tasks_changed(&self, tasks: Vec<String>) {
        if !tasks.is_empty()
            && let Some(outside) = self.outside.get()
        {
            outside.feed.changed(Changed {
                tasks,
                ..Changed::default()
            });
        }
    }

    async fn start_approved(&self) {
        self.wait_for_request_checks().await;
        // What it accepts can bring the next step its turn.
        self.accept_by_checks().await;
        let found = match self.store.to_start(SPACE).await {
            Ok(found) => found,
            Err(error) => return eprintln!("What may start by itself is not known: {error}"),
        };
        let awaited = match self.store.to_continue(SPACE).await {
            Ok(awaited) => awaited,
            Err(error) => return eprintln!("What may go on by itself is not known: {error}"),
        };
        let limited = match self.store.to_go_on(SPACE).await {
            Ok(limited) => limited,
            Err(error) => return eprintln!("What goes on after a limit is not known: {error}"),
        };
        lock(&self.unconfirmed).retain(|phase, _| {
            found.iter().any(|one| one.phase == *phase)
                || limited.iter().any(|one| one.phase == *phase)
        });
        lock(&self.asked_in_vain).retain(|phase, _| limited.iter().any(|one| one.phase == *phase));
        let stuck = Arc::new(Mutex::new(BTreeMap::new()));
        // Side by side, so that one slow repository holds up no other task.
        let starts = found.into_iter().map(|one| {
            let stuck = stuck.clone();
            self.spawn(|orchard| async move {
                if let Err(why) = orchard.start_one(&one).await {
                    lock(&stuck).insert(
                        one.phase,
                        (one.task, WaitReason::from_refusal(why, !one.answers)),
                    );
                }
            })
        });
        let goes_on = awaited.into_iter().map(|one| {
            let stuck = stuck.clone();
            self.spawn(|orchard| async move {
                if let Err(why) = orchard.continue_one(&one).await {
                    lock(&stuck).insert(one.phase, (one.task, WaitReason::from_refusal(why, true)));
                }
            })
        });
        let limited = limited.into_iter().map(|one| {
            let stuck = stuck.clone();
            self.spawn(|orchard| async move {
                if let Err(why) = orchard.go_on_one(&one).await {
                    lock(&stuck).insert(one.phase, (one.task, WaitReason::from_refusal(why, true)));
                }
            })
        });
        let waiting: Vec<_> = lock(&self.lead_model_waits).keys().cloned().collect();
        let leads = waiting
            .into_iter()
            .map(|project| self.spawn(|orchard| async move { orchard.wake_lead(&project).await }));
        let all = starts.chain(goes_on).chain(limited).chain(leads);
        for one in all.collect::<Vec<_>>() {
            let _ = one.await;
        }
        if self.is_closing() {
            return;
        }
        let stuck = std::mem::take(&mut *lock(&stuck));
        let before = std::mem::replace(&mut *lock(&self.stuck), stuck.clone());
        let differs = |(phase, one): &(&String, &(String, WaitReason))| {
            before.get(*phase) != Some(*one) || stuck.get(*phase) != Some(*one)
        };
        let tasks = before.iter().chain(&stuck).filter(differs);
        self.tasks_changed(tasks.map(|(_, (task, _))| task.clone()).collect());
    }

    // Avoid asking the tool while the project waits. The write checks again before it
    // spends the approval, since two tasks can see the same last place here.
    pub(super) async fn project_room(
        &self,
        project: &str,
        task: &str,
        automatic: bool,
    ) -> Reply<()> {
        let limits = self.store.project_limits(SPACE, project).await?;
        if let Some(wait) = limits.wait(Some(task), automatic) {
            return Err(Refusal {
                project_limit: Some(true),
                ..Refusal::new(Problem::Blocked, wait.to_string())
            });
        }
        Ok(())
    }

    async fn start_one(&self, one: &ToStart) -> Reply<()> {
        if let Some(needs) = &one.needs {
            return Err(Refusal::new(Problem::Blocked, needs.says()));
        }
        let account = self.account(&one.account).await?;
        let (view, position) = self.phase_in_task(&one.phase).await?;
        // Before the tool, so that it is not asked for nothing again and again.
        if !self.has_settled(&one.phase, view.phases[position].blocked)? {
            return Ok(());
        }
        self.project_room(&view.summary.project, &one.task, !one.answers)
            .await?;
        fault::point("project has room");
        // A recent negative list can rule out a start before asking about the
        // login again. Only the resolver can decide what the approval requires.
        if self.is_known_to_have(&account, &one.asks).await.is_err() {
            self.as_approved(one, &account, false).await?;
        }
        let room = self.disk_for_start(&view.summary.project).await?;
        if one.follows > 0 {
            return self.follow_one(one, &account, room).await;
        }
        // Before the tool, so that it is not asked for nothing again and again.
        self.is_not_known_to_be_kept(&account).await?;
        let by = StartedBy::Itself;
        let head = self.look_before_first(&one.phase, &one.account, by).await?;
        let looked = self.leaves_the_rest(&account).await?;
        self.as_approved(one, &account, false).await?;
        let _turn = self.owner_turn.lock().await;
        if self.is_closing() {
            return Ok(());
        }
        let ready = self
            .ready_to_start(&one.phase, &one.account, head, None)
            .await?;
        // A merge can have come since it was looked at.
        self.has_its_merges(&ready.view, ready.position, &ready.base, None)
            .await?;
        if !self.still_leaves_the_rest(&ready.account, looked)? {
            return Ok(());
        }
        let order = Order {
            publication: ready.view.yes_for(ready.position),
            ..self.order(
                &ready.account,
                0,
                ready.view.summary.plan.version,
                &one.asks,
            )
        };
        self.hand_to(one, &ready.base, order, room).await
    }

    /// False while Orchard still cleans up after the last worker. If that takes long, it is an error with
    /// the reason, because then only the owner can end it.
    pub(super) fn has_settled(&self, phase: &str, blocked: Option<Blocked>) -> Reply<bool> {
        let mut waits = lock(&self.unconfirmed);
        let Some(why) = blocked else {
            waits.remove(phase);
            return Ok(true);
        };
        let since = *waits.entry(phase.to_owned()).or_insert_with(Instant::now);
        match since.elapsed() < SETTLES {
            true => Ok(false),
            false => Err(Refusal::new(Problem::Blocked, show::blocked(why))),
        }
    }

    /// The same for a phase that had a worker. It goes on from its save, on what the owner chose.
    async fn follow_one(&self, one: &ToStart, account: &AccountView, room: Taken) -> Reply<()> {
        if let Some(why) = self.tools.just_said_no(&one.account) {
            return Err(Refusal::new(Problem::Blocked, why));
        }
        if !one.answers {
            self.is_not_known_to_be_kept(account).await?;
        }
        let (view, position) = self.phase_in_task(&one.phase).await?;
        let attempt = self.attempt(&view, StartedBy::Itself);
        self.look_before_start(&view, &attempt).await?;
        self.goes_on_with_its_merges(&view, position, one).await?;
        self.ask_right_now(&one.account).await?;
        let looked = match one.answers {
            // With their answer the owner let this run go on, so it is their own tap.
            true => None,
            false => self.leaves_the_rest(account).await?,
        };
        fault::point("may go on");
        self.as_approved(one, account, false).await?;
        let _turn = self.owner_turn.lock().await;
        if self.is_closing() {
            return Ok(());
        }
        let account = self.usable(&one.account).await?;
        let (view, position) = self.phase_in_task(&one.phase).await?;
        self.goes_on_with_its_merges(&view, position, one).await?;
        if !one.answers && !self.still_leaves_the_rest(&account, looked)? {
            return Ok(());
        }
        let publication = view.yes_for(position);
        let order = self.order(&account, publication, view.summary.plan.version, &one.asks);
        self.hand_to(one, "", order, room).await
    }

    async fn goes_on_with_its_merges(
        &self,
        view: &TaskView,
        position: usize,
        one: &ToStart,
    ) -> Reply<()> {
        let seen = one.without.as_deref();
        match &view.phases[position].base {
            Some(base) => self.has_its_merges(view, position, base, seen).await,
            None => Ok(()),
        }
    }

    /// Call this under the owner's turn. `base` is for the first worker of a task.
    async fn hand_to(&self, one: &ToStart, base: &str, order: Order<'_>, room: Taken) -> Reply<()> {
        let account = order.account.to_owned();
        let who = self.tools.who(&account);
        if one.again {
            fault::point("try is due");
        }
        // Even the very same agent can belong to a new approval. Nothing can
        // replace the owner's yes between this comparison and the handoff.
        if !self.store.to_start(SPACE).await?.contains(one) {
            return Ok(());
        }
        let handed = (self.store).start_approved(SPACE, &one.phase, base, order, who.as_deref());
        let handed = match handed.await? {
            Ok(handed) => handed,
            // A check, a result or the yes is another one than a moment ago. The next look finds what
            // is due then.
            Err(store::Refusal::Outdated | store::Refusal::Handoff(Blocked::AskOwner))
                if one.again =>
            {
                return Ok(());
            }
            // The owner paused the project since this was found or keeps every start for a person now, or
            // a worker ended a moment ago. It waits, and the next look says why.
            Err(store::Refusal::Handoff(
                Blocked::Paused
                | Blocked::NeedsPerson
                | Blocked::NotStopped
                | Blocked::EditsNotKept,
            )) => return Ok(()),
            Err(why) => return Err(refused(why)),
        };
        if one.again {
            fault::point("tried again");
        }
        self.launch_with(handed.worker, account, who, Some(room), None);
        Ok(())
    }

    /// The news came that the agent of a phase waited for. Its account goes on, if work may start by
    /// itself there.
    async fn continue_one(&self, one: &ToContinue) -> Reply<()> {
        fault::point("before checking the news account");
        if let Some(needs) = &one.needs {
            return Err(Refusal::new(Problem::Blocked, needs.says()));
        }
        let account = self.usable(&one.account).await?;
        may_spend(&account)?;
        let project = self.task_view(&one.task).await?.summary.project;
        self.project_room(&project, &one.task, true).await?;
        let room = self.disk_for_start(&project).await?;
        self.is_not_known_to_be_kept(&account).await?;
        self.after_news(one, &account, false).await?;
        let looked = self.leaves_the_rest(&account).await?;
        let _turn = self.owner_turn.lock().await;
        let account = self.account(&one.account).await?;
        let view = self.task_view(&one.task).await?;
        fault::point("the news has its task");
        // Last, because all before it can take long.
        if self.is_closing() || !self.still_leaves_the_rest(&account, looked)? {
            return Ok(());
        }
        // Whoever designs waits for nothing outside, because `wait_for` is refused there.
        let publication = view.summary.yes(false);
        let order = self.order(&account, publication, view.summary.plan.version, &one.asks);
        let old = store::Worker {
            space: SPACE.into(),
            phase: one.phase.clone(),
            generation: one.generation,
        };
        let who = self.tools.who(&account.id);
        let handed = match self
            .store
            .continue_awaited(&old, order, who.as_deref())
            .await?
        {
            Ok(handed) => handed,
            // It goes on once these are over, or somebody else was faster. Nothing is wrong.
            Err(store::Refusal::Outdated)
            | Err(store::Refusal::Handoff(
                Blocked::Paused
                | Blocked::NeedsPerson
                | Blocked::NotStopped
                | Blocked::EditsNotKept,
            )) => return Ok(()),
            Err(store::Refusal::Handoff(Blocked::AskOwner)) => {
                let why = format!("Nothing starts by itself on {}.", account.name);
                return Err(Refusal::new(Problem::Blocked, why));
            }
            Err(why) => return Err(refused(why)),
        };
        fault::point("went on");
        self.launch_with(handed.worker, account.id, who, Some(room), None);
        Ok(())
    }

    pub(super) async fn why_not_right_then(
        &self,
        one: &ToStart,
        account: &AccountView,
    ) -> Reply<Option<String>> {
        let result = async {
            self.ask_right_now(&one.account).await?;
            self.as_approved(one, account, true).await?;
            if !one.answers {
                self.leaves_the_rest(account).await?;
            }
            Ok::<_, Refusal>(())
        }
        .await;
        Ok(result.err().map(|why| why.message))
    }

    pub(super) async fn after_news(
        &self,
        one: &ToContinue,
        account: &AccountView,
        preview: bool,
    ) -> Reply<()> {
        use orchard_core::beforehand::Moment;
        self.ask_before_start(&one.account).await?;
        let old = store::Worker {
            space: SPACE.into(),
            phase: one.phase.clone(),
            generation: one.generation,
        };
        let allowed = self.store.name_before_news(&old).await?;
        self.check_named_sign_in(&old, &one.account, allowed.as_deref())
            .await?;
        let bound = Bound {
            phase: &one.phase,
            account,
            asks: &one.asks,
            person: one.signed_in.as_deref(),
            limited: one.limited,
            same: false,
        };
        let at = if preview {
            When::Resume(Moment::Start)
        } else {
            When::Approved(Moment::Start)
        };
        self.resolve_bound(bound, at).await?;
        if preview {
            self.leaves_the_rest(account).await?;
        }
        Ok(())
    }

    /// The tap is for the person whom the page knew. Ask the tool first, so that this is about who
    /// is signed in now. From here on pass on `shown`: whoever a second look finds was never on
    /// screen.
    pub(super) fn same_person(&self, account: &str, shown: &Option<String>) -> Reply<()> {
        if self.tools.who(account) == *shown {
            return Ok(());
        }
        if shown.is_some() {
            return Err(outdated("Another person is signed in to this account now."));
        }
        // A page from before an update never says whom it knew.
        let why = "This page does not know who is signed in to this account. Load it again.";
        Err(Refusal::new(Problem::Outdated, why))
    }

    pub(super) async fn can_ask_steps(
        &self,
        tap: Tap<'_>,
        steps: Option<&[crate::types::StepAgent]>,
    ) -> Reply<()> {
        for step in steps.unwrap_or_default() {
            let asks = super::asks::asked(step.asks.as_ref());
            self.can_ask_later(tap, &step.account_id, &asks).await?;
        }
        Ok(())
    }

    pub(super) async fn step_agents(
        &self,
        tap: Tap<'_>,
        steps: Option<&[crate::types::StepAgent]>,
        choices: Option<&[crate::types::StepChoice]>,
    ) -> Reply<Vec<store::StepAgent>> {
        let mut agents = Vec::new();
        for step in steps.unwrap_or_default() {
            let asks = super::asks::asked(step.asks.as_ref());
            let checked = self
                .by_itself(tap, &step.account_id, &step.signed_in, &asks, true)
                .await?;
            agents.push(store::StepAgent {
                same_model: choices
                    .unwrap_or_default()
                    .iter()
                    .any(|one| one.phase_id == step.phase_id && one.source == "same"),
                phase: step.phase_id.clone(),
                account: step.account_id.clone(),
                policy: checked.policy,
                signed_in: step.signed_in.clone(),
                asks,
            });
        }
        Ok(agents)
    }

    /// What starts by itself with the owner's yes to a brief or a design, as it was on screen.
    pub(super) async fn with_the_yes<'a>(
        &self,
        tap: Tap<'_>,
        starts: Option<&'a crate::types::ByItself>,
        agents: &'a [store::StepAgent],
        checks: Option<&'a [store::ProjectCheck]>,
        phases: &'a [(String, i64)],
        asks: &'a store::Asks,
    ) -> Reply<Option<ByItself<'a>>> {
        let Some(starts) = starts else {
            return Ok(None);
        };
        let (account, who) = (&starts.account_id, &starts.signed_in);
        Ok(Some(ByItself {
            agents,
            phases,
            before: starts_shown(&starts.before),
            pause: pause_shown(starts.pause, starts.pace),
            keep: starts.keep == Some(true),
            starts_from: &starts.starts_from,
            tries: starts.tries.unwrap_or(0),
            checks_accept: checks,
            request_checks: starts.request_checks == Some(true),
            ..self
                .by_itself(tap, account, who, asks, agents.len() < phases.len())
                .await?
        }))
    }

    /// Who pays for what the owner's tap lets start by itself. The caller adds the rest that was on
    /// screen.
    pub(super) async fn by_itself<'a>(
        &self,
        tap: Tap<'_>,
        account: &'a str,
        signed_in: &'a Option<String>,
        asks: &'a store::Asks,
        used: bool,
    ) -> Reply<ByItself<'a>> {
        let view = self.account(account).await?;
        // The same tap again only shows what it did.
        if used && !self.store.was_made(tap).await? {
            self.same_person(account, signed_in)?;
        }
        Ok(ByItself {
            agents: &[],
            account,
            phases: &[],
            policy: self.tools.policy(&view),
            signed_in: signed_in.as_deref(),
            before: store::StartsShown::default(),
            asks,
            pause: store::PauseShown::default(),
            keep: false,
            starts_from: "",
            tries: 0,
            checks_accept: None,
            request_checks: false,
        })
    }
}

pub(super) fn may_spend(account: &AccountView) -> Reply<()> {
    spending(&account.name, account.budget)
}

pub(super) fn spending(name: &str, budget: Budget) -> Reply<()> {
    match budget {
        Budget::NotSet => {
            let why = format!(
                "Decide first what {} may spend. Until then nothing starts by itself on it.",
                name
            );
            Err(Refusal::new(Problem::Blocked, why))
        }
        Budget::Spent => {
            let why = format!(
                "{} has used up what you allowed. Allow it more under Agents and plans. Until then \
                 nothing starts by itself on it.",
                name
            );
            Err(Refusal::new(Problem::Blocked, why))
        }
        Budget::NoLimit | Budget::Left => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_moment_that_passed_is_told_once() {
        let of = |all: &[(i64, &str)]| -> Moments {
            all.iter().map(|(at, task)| (*at, (*task).into())).collect()
        };
        // B is gone from what is found, because its limit is over. C ended and was over during one pass.
        let coming = of(&[(10, "a"), (10, "b"), (30, "d")]);
        let found = of(&[(10, "a"), (15, "c"), (16, "a"), (30, "d"), (40, "e")]);
        let (over, rest) = passed(coming, found, 20);
        assert_eq!(over, ["a", "b", "c"]);
        assert_eq!(rest, of(&[(30, "d"), (40, "e")]));
        // The next look asks only for what is after this one, and names no task twice.
        let (over, rest) = passed(rest, of(&[(30, "d"), (40, "e")]), 25);
        assert_eq!((over.len(), rest.len()), (0, 2));
        assert_eq!(passed(rest, vec![], 40).0, ["d", "e"]);
    }
}
