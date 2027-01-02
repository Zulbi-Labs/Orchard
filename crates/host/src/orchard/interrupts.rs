//! The owner interrupts an agent at work: its run ends, and the same agent goes on once with their words.
//! The store writes that right down with the tap and uses it up with the start. Here is what lies between:
//! the end has to be proven, and the account has to be the same. See decision 003.

use std::time::Duration;

use orchard_core::{RoutePolicy, RunFor};
use orchard_runner::Commit;
use orchard_store::{Interrupt, Interrupted, Interrupting, Over, Tap, Until, Worker};

use super::{
    Orchard, Reply, SPACE, fault,
    lead::allows_nothing,
    lock,
    owner::{Did, outdated},
    places, runner,
    runs::{Why, key},
};
use crate::types::{Problem, Refusal};

/// How long the end of a run may take while Orchard looks. An agent that was told to end has five seconds,
/// and then everything of it is ended.
const PATIENCE: Duration = Duration::from_secs(60);
const LOOK_AGAIN: Duration = Duration::from_millis(100);

enum Next {
    Done,
    LookAgain,
    Place(Duration),
}

/// Who pays for the run that the owner interrupts, as the Host knows it now.
pub(super) struct Pays {
    policy: RoutePolicy,
    signed_in: Option<String>,
}

impl Pays {
    /// For a tap that was made. The store answers that before it looks at this, and nothing could start
    /// with it.
    pub fn nobody() -> Self {
        Self {
            policy: allows_nothing(),
            signed_in: None,
        }
    }

    pub fn now(&self) -> Interrupting<'_> {
        Interrupting {
            policy: self.policy,
            signed_in: self.signed_in.as_deref(),
        }
    }
}

/// The page always sends some.
pub(super) fn without_words() -> Refusal {
    let why = "Write what the agent should do instead. To end it without that, stop it.";
    Refusal::new(Problem::Invalid, why)
}

impl Orchard {
    /// Before a tap that interrupts. An agent that cannot go on is not stopped for nothing. This can ask a
    /// tool, so call it before the lock.
    pub(super) async fn can_interrupt(&self, tap: Tap<'_>, phase: &str) -> Reply<()> {
        if self.store.was_made(tap).await? {
            return Ok(());
        }
        let account = self.account_of(&self.last_run_of(phase).await?).await?;
        if let Some(why) = self.account_on_page(&account.id).await?.cannot.interrupt {
            return Err(Refusal::new(Problem::Blocked, why));
        }
        self.ask_before_start(&account.id).await
    }

    /// Call it under the owner's turn. The store compares it with the run.
    pub(super) async fn pays_now(&self, phase: &str) -> Reply<Pays> {
        let account = self.account_of(&self.last_run_of(phase).await?).await?;
        Ok(Pays {
            policy: self.tools.policy(&account),
            signed_in: self.tools.who(&account.id),
        })
    }

    /// The last run there. The store says whether it is still at work.
    async fn last_run_of(&self, phase: &str) -> Reply<Worker> {
        let worker = self.store.holder(SPACE, phase).await?;
        worker.ok_or_else(|| outdated("No agent is at work here now."))
    }

    /// Ends the run that the store has cut off, and lets its agent go on after that. The same tap again does
    /// what is missing of both.
    pub(super) async fn end_interrupted(&self, done: Did<Worker>) -> Reply<()> {
        let cut_off = done.map(|worker| vec![worker]);
        (self.end_cut_off(cut_off, "interrupt recorded", Why::Interrupted)).await?;
        self.go_on_after_interrupts().await
    }

    /// Looks after each interrupt that nobody looks after yet, also after those of the last Host.
    pub(super) async fn go_on_after_interrupts(&self) -> Reply<()> {
        for one in self.store.interrupts(SPACE).await? {
            let worker = one.worker;
            if lock(&self.interrupted).insert(key(&worker)) {
                self.spawn(|orchard| async move {
                    orchard.go_on_after(&worker).await;
                    lock(&orchard.interrupted).remove(&key(&worker));
                });
            }
        }
        Ok(())
    }

    /// Waits for the end of this run and lets its agent go on. If Orchard closes before that, the next one
    /// does it.
    async fn go_on_after(&self, worker: &Worker) {
        let patience = fault::limit("interrupt", PATIENCE);
        let mut until = Until::after(patience);
        let mut changes = self.places_changed.subscribe();
        let mut closing = self.closing.subscribe();
        let mut is_told = false;
        loop {
            if self.is_closing() {
                return;
            }
            fault::point("interrupt is looked at");
            changes.borrow_and_update();
            match self.look_at_interrupt(worker, until).await {
                // The end was proven in time. A full project leaves the tap outstanding.
                Ok(Next::Place(left)) => {
                    tokio::select! {
                        _ = changes.changed() => {}
                        () = tokio::time::sleep(left) => {}
                        _ = closing.wait_for(|closing| *closing) => return,
                    }
                    until = Until::after(patience);
                    continue;
                }
                Ok(Next::Done) => return,
                Ok(Next::LookAgain) => {}
                // Whoever gave up here would leave the right open. So this looks until it can end it.
                Err(refusal) if until.is_over() && !is_told => {
                    is_told = true;
                    eprintln!("An interrupt waits still: {}", refusal.message);
                }
                Err(_) => {}
            }
            tokio::select! {
                () = tokio::time::sleep(LOOK_AGAIN) => {}
                _ = closing.wait_for(|closing| *closing) => return,
            }
        }
    }

    async fn look_at_interrupt(&self, worker: &Worker, until: Until) -> Reply<Next> {
        let looked = tokio::time::Instant::now();
        let Some(one) = self.store.interrupt(worker).await? else {
            return Ok(Next::Done);
        };
        if one.is_over {
            // Its Lead gives what it had to the owner, and may start again for what came since.
            self.store.interrupt_is_over(worker).await?;
            self.changed();
            if let RunFor::Lead { project } = &one.is_for {
                self.wake_lead(project).await;
            }
            return Ok(Next::Done);
        }
        if until.is_over() {
            // Also if its end is proven by now. The page promised no start after that.
            if fault::fails("late interrupt") {
                return Err(Refusal::new(Problem::Failed, "A test wants this to fail."));
            }
            self.store
                .end_interrupt(worker, Over::NotConfirmed, "")
                .await?;
        } else if one.settled && !self.live.has(worker) {
            if one.time_left.is_zero() {
                self.store.end_interrupt(worker, Over::TooLate, "").await?;
            } else if let Err(why) = self.go_on(&one, until).await {
                if why.project_limit == Some(true) && !until.is_over() {
                    return Ok(Next::Place(one.time_left.saturating_sub(looked.elapsed())));
                }
                return Err(why);
            }
        }
        self.changed();
        Ok(Next::LookAgain)
    }

    /// Its run is over. Whatever is not as it was at the tap ends the right in the store.
    async fn go_on(&self, one: &Interrupt, until: Until) -> Reply<()> {
        let worker = &one.worker;
        if let RunFor::Task { project, task } = &one.is_for {
            self.project_room(project, task, false).await?;
        }
        // Both can take long, so they come before the lock.
        let ready = async {
            self.ask_right_now(&one.account).await?;
            self.edits_of(one).await
        };
        let ready = ready.await;
        fault::point("interrupt is due");
        let _turn = self.owner_turn.lock().await;
        // What fails now can fail because Orchard ends its tools.
        if self.is_closing() {
            return Ok(());
        }
        let ready = match ready {
            Ok(edits) => self.usable(&one.account).await.map(|found| (found, edits)),
            Err(refusal) => Err(refusal),
        };
        let (account, edits) = match ready {
            Ok(ready) => ready,
            Err(refusal) => {
                (self
                    .store
                    .end_interrupt(worker, Over::Refused, &refusal.message))
                .await?;
                return Ok(());
            }
        };
        let signed_in = self.tools.who(&account.id);
        let now = Interrupted {
            policy: self.tools.policy(&account),
            reach: self.tools.reach(&account),
            signed_in: signed_in.as_deref(),
            edits: edits.as_ref().map(Commit::as_str),
            until,
        };
        if let Ok(handed) = self.store.start_interrupted(worker, now).await? {
            fault::point("interrupt used");
            if let Some(edits) = &edits
                && let Err(refusal) = (self.move_branch(&worker.phase, edits.as_str())).await
            {
                // The next start of Orchard moves it.
                eprintln!("A branch is behind its save: {}", refusal.message);
            }
            self.launch(handed.worker, account.id, signed_in);
        }
        Ok(())
    }

    /// What the agent had not saved, as the commit in which it was kept.
    async fn edits_of(&self, one: &Interrupt) -> Reply<Option<Commit>> {
        if one.edits == 0 {
            return Ok(None);
        }
        let standing = self.standing(&one.worker).await?;
        let copy = self.copy_for(&standing).await?;
        let phase = places::name(&one.worker.phase)?;
        let run = one.worker.generation.unsigned_abs();
        runner(move || copy.aside(&phase, run)).await
    }
}
