//! What follows once a run on a task ended at the usage limit of its account, as the owner chose it.
//! What may follow is decided in the core and in the store. See decision 003.

use orchard_core::{
    handoff::Blocked,
    limit::{self, KEEPS, No, Over, Starts, Step},
};
use orchard_store::{
    self as store, AccountView, KnownAs, NewLimitChoice, NextAfterLimit, Tap, ToGoOn, WhyAsks,
    Worker,
};
use tokio::time::{Duration, Instant};

use super::{
    Orchard, Reply, SPACE,
    accounts::RestNow,
    asks,
    beforehand::may_spend,
    blocking, fault,
    first::StartedBy,
    lock,
    owner::{did, refused},
    resolve_start::{Bound, When},
    sentence, show,
};
use crate::types::*;

/// Who is signed in, see [`Orchard::signed_in_now`].
type Known = KnownAs<String>;

fn as_ruled(account: &AccountView) -> limit::Account {
    limit::Account {
        kind: account.kind,
        by_use: account.by_use.is_some(),
        plugin: account.plugin.is_some(),
        budget: account.budget,
        balanced: account.balanced,
    }
}

fn asks_because(why: &str) -> String {
    format!("Orchard asks you, because {why}.")
}

/// What the owner agreed to does not hold any more.
fn ended_because(why: Over) -> String {
    format!(
        "What you chose for this limit ended, because {}.",
        why.words()
    )
}

/// What the tools said against a start, so that they are not asked again after every change.
pub(super) struct InVain {
    pub account: String,
    generation: i64,
    asked: Instant,
    why: Refusal,
}

/// As long as an answer of a tool counts for a start by itself.
const HOLDS: Duration = Duration::from_secs(60);

fn step(step: LimitStep) -> Step {
    match step {
        LimitStep::Reset => Step::Reset,
        LimitStep::Lighter => Step::Lighter,
        LimitStep::Backup => Step::Backup,
    }
}

fn step_shown(step: Step) -> LimitStep {
    match step {
        Step::Reset => LimitStep::Reset,
        Step::Lighter => LimitStep::Lighter,
        Step::Backup => LimitStep::Backup,
    }
}

/// The choice of one account beside what the owner could choose for it. `all` are the accounts of the
/// space.
pub fn choice(account: &AccountView, all: &[AccountView]) -> LimitChoice {
    let from = as_ruled(account);
    let locked = limit::may_choose(from).err();
    let others = all.iter().filter(|_| locked.is_none());
    let others = others.filter(|one| one.id != account.id).map(|one| {
        let may = limit::backup(from, as_ruled(one));
        LimitBackup {
            account_id: one.id.clone(),
            taps: may == Ok(Starts::WithATap),
            why_not: may.err().map(|no: No| no.as_a_backup().into()),
        }
    });
    let chosen = account.at_limit.as_ref();
    let ended = chosen.and_then(|one| one.ended);
    LimitChoice {
        number: chosen.map_or(0, |one| one.number),
        holds: chosen.is_some() && ended.is_none(),
        backups: others.collect(),
        locked: locked.map(|no| {
            let then = match no {
                No::NeverSaysWhen => "Asks you at once.",
                _ => "Waits until the reset, then asks you.",
            };
            format!("{then} {}", no.at_the_account())
        }),
        step: chosen.map(|one| step_shown(one.step)),
        account_id: chosen.map(|one| one.onto.clone()),
        asks: chosen.and_then(|one| asks::shown(&one.asks)),
        at: chosen.map(|one| show::moment(one.at)),
        // What the owner took back needs no words.
        ended: ended
            .filter(|why| *why != Over::TakenBack)
            .map(ended_because),
    }
}

/// How much of its limit the owner keeps for themselves.
pub fn keeps(account: &AccountView) -> KeepsRest {
    let locked = limit::may_keep(as_ruled(account)).err();
    KeepsRest {
        percent: account.keeps.filter(|_| locked.is_none()),
        locked: locked.map(|no| no.words().into()),
    }
}

pub(super) fn waiting(one: store::LimitWait) -> LimitWait {
    let (until, why) = match one.why {
        store::WaitingFor::Until(at) => (Some(at), None),
        store::WaitingFor::Reserve(kept) => (
            kept.resets,
            Some(match kept.left {
                Some(left) => format!("{left}% left, you keep {}%", kept.keeps),
                None => format!("Amount left unknown, you keep {}%", kept.keeps),
            }),
        ),
    };
    LimitWait {
        task_id: one.task,
        phase_id: one.phase,
        title: one.title,
        step: one.step,
        model: one.model,
        why,
        until: until.and_then(|at| at.checked_mul(1000)).map(show::moment),
    }
}

/// What the page says at the phase.
pub fn after(one: &store::AfterLimitView, stuck: Option<String>) -> AfterLimit {
    let (next, at, says) = match one.next {
        NextAfterLimit::GoesOn(0) => (NextAtLimit::GoesOn, None, None),
        NextAfterLimit::GoesOn(at) => (NextAtLimit::GoesOn, Some(show::moment(at * 1000)), None),
        NextAfterLimit::Taps => {
            let needs = one.needs.as_ref();
            (NextAtLimit::Taps, None, needs.map(|needs| needs.says()))
        }
        NextAfterLimit::Asks(why) => (NextAtLimit::Asks, None, Some(why_asks(why))),
    };
    let mut stuck = stuck;
    let mut says = says;
    if let Some(account) = &one.check_account {
        match one.next {
            NextAfterLimit::GoesOn(_) => stuck = Some(super::check_sign_in(account)),
            // The choice itself ended. Continuing the task cannot renew it.
            NextAfterLimit::Asks(WhyAsks::Over(Over::Person))
                if matches!(account, store::CheckSignIn::Another(_)) => {}
            NextAfterLimit::Asks(WhyAsks::Over(Over::Person | Over::Earlier | Over::SignedOut)) => {
                says = Some(super::check_sign_in(account))
            }
            _ => {}
        }
    }
    AfterLimit {
        generation: one.generation,
        next,
        step: step_shown(one.step),
        account_id: one.account.clone(),
        guessed: one.guessed && at.is_some(),
        asks: asks::shown(&one.asks),
        at,
        says,
        stuck: stuck.filter(|_| next == NextAtLimit::GoesOn),
    }
}

pub fn why_asks(why: WhyAsks) -> String {
    asks_because(match why {
        WhyAsks::Over(why) => return ended_because(why),
        WhyAsks::Review(why) => return why.into(),
        WhyAsks::Wanted => "you wanted that",
        WhyAsks::Rule(why) => why.words(),
        WhyAsks::Changed => {
            "the task changed. Check the latest brief, what you approved, the plan and the work so far"
        }
    })
}

/// Ends each reason why nothing starts by itself below what the owner keeps.
pub(super) const YOURSELF: &str = "You can still start it yourself.";

/// When a start by itself began to look at what is left. `None` if the owner kept nothing then.
pub(super) type LookedAt = Option<std::time::Instant>;

impl Orchard {
    pub(super) async fn keep_a_rest(&self, owner: &str, account: &str, set: SetKeeps) -> Reply<()> {
        if set.percent.is_some_and(|percent| !KEEPS.contains(&percent)) {
            let why = "Choose from 1 to 99 percent.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        // No start by itself is between its look at the rest and its worker then, which compares it once more.
        let _turn = self.owner_turn.lock().await;
        let view = self.account(account).await?;
        if let Err(no) = limit::may_keep(as_ruled(&view))
            && set.percent.is_some()
        {
            return Err(Refusal::new(Problem::Blocked, no.words()));
        }
        let tap = Tap::new(SPACE, owner, set.request_id.as_str());
        let done = self.store.set_keeps(tap, account, set.percent, set.was);
        did(done.await?)?;
        self.changed();
        Ok(())
    }

    /// Right before something starts by itself on this account. What the owner taps never asks this. Several
    /// starts at once can all see the same rest, so it is no exact line.
    pub(super) async fn leaves_the_rest(&self, account: &AccountView) -> Reply<LookedAt> {
        let since = std::time::Instant::now();
        let keeps = self::keeps(account).percent;
        let why = match keeps {
            Some(keeps) => self.why_too_little(account, keeps).await?,
            None => None,
        };
        fault::point("looked at the rest");
        why.map_or(Ok(keeps.map(|_| since)), |why| {
            Err(Refusal::new(Problem::Blocked, why))
        })
    }

    /// Under the owner's turn, right before the worker is made. False means that the next look asks again,
    /// also if the owner keeps something only since the look, and nothing was read for this start. An error
    /// says that it took too long until here. That can be so each time, so the owner has to hear of it.
    pub(super) fn still_leaves_the_rest(
        &self,
        account: &AccountView,
        looked: LookedAt,
    ) -> Reply<bool> {
        let Some(keeps) = self::keeps(account).percent else {
            return Ok(true);
        };
        let Some(since) = looked else {
            return Ok(false);
        };
        let still = self.tools.rest_still_there(&account.id, keeps, since);
        still.ok_or_else(|| {
            let why = format!(
                "What {} said about its limit was out of date before everything was ready.",
                account.name
            );
            Refusal::new(Problem::Blocked, why)
        })
    }

    /// Before anything else is asked for such a start, or whatever waits would ask git and the tool after every
    /// change. It says no only from a reading that still holds. [`Self::leaves_the_rest`] says yes.
    pub(super) async fn is_not_known_to_be_kept(&self, account: &AccountView) -> Reply<()> {
        let Some((keeps, known)) = self.rest_known(account) else {
            return Ok(());
        };
        let why = self.too_little(&account.name, keeps, known).await?;
        why.map_or(Ok(()), |why| Err(Refusal::new(Problem::Blocked, why)))
    }

    pub(super) async fn accounts_with_waits(&self) -> Reply<(Vec<AccountView>, store::LimitWaits)> {
        let kept = |account: &AccountView| {
            let (keeps, known) = self.rest_known(account)?;
            let (left, resets) = match known {
                Ok(RestNow::Enough) => return None,
                Ok(RestNow::Below(one)) => (Some(one.left), one.resets),
                Ok(RestNow::Unknown) | Err(_) => (None, None),
            };
            Some(store::Reserve {
                left,
                keeps,
                resets,
            })
        };
        Ok(self
            .store
            .accounts_with_waits(SPACE, |id| self.tools.who(id), kept)
            .await?)
    }

    fn rest_known(&self, account: &AccountView) -> Option<(u8, Result<RestNow, String>)> {
        let keeps = self::keeps(account).percent?;
        Some((keeps, self.tools.rest_known(&account.id, keeps)?))
    }

    async fn why_too_little(&self, account: &AccountView, keeps: u8) -> Reply<Option<String>> {
        let (orchard, id) = (self.clone(), account.id.clone());
        let at = self.store.now().await?;
        let found = blocking(move || orchard.tools.rest(&id, &at, keeps)).await?;
        self.too_little(&account.name, keeps, found).await
    }

    /// The same for a page that says what will start. Nobody is asked, so it says if that is still to come.
    pub(super) async fn known_to_be_kept(&self, account: &AccountView) -> Reply<Option<String>> {
        match (self.rest_known(account), self::keeps(account).percent) {
            (Some((keeps, known)), _) => self.too_little(&account.name, keeps, known).await,
            (None, Some(keeps)) => Ok(Some(format!(
                "Orchard first asks {} how much of its limit is left, because you keep {keeps}% of it.",
                account.name
            ))),
            (None, None) => Ok(None),
        }
    }

    async fn too_little(
        &self,
        name: &str,
        keeps: u8,
        found: Result<RestNow, String>,
    ) -> Reply<Option<String>> {
        let unsure = match found {
            Ok(RestNow::Enough) => return Ok(None),
            Ok(RestNow::Below(one)) => {
                let of = one.of.map(|of| format!(" for {of}")).unwrap_or_default();
                let again = match one.resets {
                    Some(at) => format!(" It resets at {}.", self.store.clock(at).await?),
                    None => String::new(),
                };
                return Ok(Some(format!(
                    "{name} has {}% of its limit \u{201c}{}\u{201d}{of} left, and you keep {keeps}%.{again} \
                     {YOURSELF}",
                    one.left, one.name
                )));
            }
            Ok(RestNow::Unknown) => String::new(),
            Err(why) => format!(" {}", sentence(&why)),
        };
        Ok(Some(format!(
            "Orchard cannot tell how much of its limit {name} has left, and you keep {keeps}% of \
             it.{unsure} {YOURSELF}"
        )))
    }

    pub(super) async fn choose_at_limit(
        &self,
        owner: &str,
        account: &str,
        set: SetAtLimit,
    ) -> Reply<()> {
        let then = set.then.as_ref();
        let accounts = then.map(|one| [account, one.account_id.as_str()]);
        let sign_ins = self
            .store
            .sign_ins(SPACE, accounts.as_ref().map_or(&[], |a| &a[..]))
            .await?;
        let tap = Tap::new(SPACE, owner, set.request_id.as_str()).checking(&sign_ins);
        let asks = asks::asked(then.and_then(|then| then.asks.as_ref()));
        if let Some(then) = then {
            self.can_ask_later(tap, &then.account_id, &asks).await?;
        }
        let mut known = Known::default();
        if let Some(then) = then
            && !self.store.was_made(tap).await?
        {
            known = self.who_is_at(account, &then.account_id).await?;
        }
        let _turn = self.owner_turn.lock().await;
        let mut new = None;
        if let Some(then) = then {
            if !self.store.was_made(tap).await? {
                // Whom they work for is part of the yes, so both tools have to have said it.
                self.usable(account).await?;
                self.usable(&then.account_id).await?;
                self.same_person(account, &then.signed_in)?;
                self.same_person(&then.account_id, &then.theirs)?;
            }
            new = Some(NewLimitChoice {
                step: step(then.step),
                onto: &then.account_id,
                asks: &asks,
                person: then.signed_in.as_deref(),
                onto_person: then.theirs.as_deref(),
                known: known.as_deref(),
            });
        }
        let shown = store::StartsShown {
            number: set.number,
            holds: set.holds,
        };
        did(self.store.choose_at_limit(tap, account, shown, new).await?)?;
        self.changed();
        Ok(())
    }

    /// Who is signed in to the account at the limit and where the work goes on, asked now.
    async fn who_is_at(&self, own: &str, onto: &str) -> Reply<Known> {
        let known = self.signed_in_now(&self.account(own).await?).await?;
        Ok(Known {
            onto: match own == onto {
                true => known.clone(),
                false => self.signed_in_now(&self.account(onto).await?).await?,
            },
            own: known,
        })
    }

    /// The run ended at a limit, and the owner chose beforehand that it goes on like this. Everything is
    /// looked at that a start by itself needs, as in [`Self::follow_one`].
    pub(super) async fn go_on_one(&self, one: &ToGoOn) -> Reply<()> {
        may_spend(&self.account(&one.own).await?)?;
        let account = self.account(&one.account).await?;
        may_spend(&account)?;
        let (view, position) = self.phase_in_task(&one.phase).await?;
        // Before the tool, so that it is not asked for nothing again and again.
        if !self.has_settled(&one.phase, view.phases[position].blocked)? {
            return Ok(());
        }
        self.project_room(&view.summary.project, &one.task, true)
            .await?;
        let room = self.disk_for_start(&view.summary.project).await?;
        if let Some(why) = self.was_asked_in_vain(one) {
            return Err(why);
        }
        if let Some(why) = self.tools.just_said_no(&one.account) {
            return Err(Refusal::new(Problem::Blocked, why));
        }
        let counts = limit::counts_the_rest(one.step);
        if counts {
            self.is_not_known_to_be_kept(&account).await?;
        }
        let attempt = self.attempt(&view, StartedBy::Itself);
        self.look_before_start(&view, &attempt).await?;
        self.still_has_its_merges(&one.phase).await?;
        let asked = self.ask_right_now(&one.account).await;
        asked.inspect_err(|why| self.asked_in_vain(one, why))?;
        let looked = match counts {
            // After the question who is there, or an old "signed out" would be all that it ever hears.
            true => self.leaves_the_rest(&account).await?,
            false => None,
        };
        let asked = self.after_reset(one, &account, false).await;
        let (who, known) = match asked {
            Ok(answer) => answer,
            Err(why) if why.error == Problem::Outdated => {
                self.store
                    .limit_choice_is_over(one.choice, Over::Person)
                    .await?;
                self.changed();
                return Ok(());
            }
            Err(why) if why.error == Problem::Blocked => {
                return self.has_it_no_more(one, why).await;
            }
            Err(why) => {
                self.asked_in_vain(one, &why);
                return Err(why);
            }
        };
        let _turn = self.owner_turn.lock().await;
        if self.is_closing() {
            return Ok(());
        }
        let account = self.usable(&one.account).await?;
        // An approval meanwhile can have left out steps, so its place can be another one.
        let (view, position) = self.still_has_its_merges(&one.phase).await?;
        let has_rest = !counts || self.still_leaves_the_rest(&account, looked)?;
        if self.tools.who(&one.account) != who || !has_rest {
            // Another answer came meanwhile. The next look asks again.
            return Ok(());
        }
        let publication = view.yes_for(position);
        let order = self.order(&account, publication, view.summary.plan.version, &one.asks);
        fault::point("limit is over");
        let handed = (self.store).go_on_after_limit(SPACE, one, order, known.as_deref());
        let handed = match handed.await? {
            Ok(handed) => handed,
            // Somebody else was faster, the owner took it back, or another person is signed in. The page
            // says what holds now.
            Err(store::Refusal::Outdated | store::Refusal::Handoff(Blocked::AskOwner)) => {
                self.changed();
                return Ok(());
            }
            Err(store::Refusal::Handoff(
                Blocked::Paused
                | Blocked::NeedsPerson
                | Blocked::NotStopped
                | Blocked::EditsNotKept,
            )) => return Ok(()),
            Err(why) => return Err(refused(why)),
        };
        fault::point("went on after a limit");
        self.launch_with(handed.worker, account.id, who, Some(room), None);
        Ok(())
    }

    pub(super) async fn after_reset(
        &self,
        one: &ToGoOn,
        account: &AccountView,
        preview: bool,
    ) -> Reply<(Option<String>, Known)> {
        use orchard_core::beforehand::Moment;
        if preview {
            self.ask_right_now(&one.account).await?;
            if limit::counts_the_rest(one.step) {
                self.leaves_the_rest(account).await?;
            }
        }
        let known = self
            .who_is_at(&one.own, &one.account)
            .await
            .map_err(|why| Refusal::new(Problem::Busy, why.message))?;
        if known != one.known {
            return Err(Refusal::new(
                Problem::Outdated,
                format!("Confirm who may pay for {} again.", account.name),
            ));
        }
        let who = self.tools.who(&one.account);
        let bound = Bound {
            phase: &one.phase,
            account,
            asks: &one.asks,
            person: who.as_deref(),
            limited: one.waits,
            same: false,
        };
        let at = if preview {
            When::Resume(Moment::Start)
        } else {
            When::Approved(Moment::Start)
        };
        self.resolve_bound(bound, at).await?;
        Ok((who, known))
    }

    fn asked_in_vain(&self, one: &ToGoOn, why: &Refusal) {
        let vain = InVain {
            account: one.account.clone(),
            generation: one.generation,
            asked: Instant::now(),
            why: why.clone(),
        };
        lock(&self.asked_in_vain).insert(one.phase.clone(), vain);
    }

    fn was_asked_in_vain(&self, one: &ToGoOn) -> Option<Refusal> {
        let all = lock(&self.asked_in_vain);
        let last = all.get(&one.phase)?;
        let holds = last.generation == one.generation && last.asked.elapsed() < HOLDS;
        (holds && !fault::answers_age()).then(|| last.why.clone())
    }

    /// Right before the agent of a run that a choice for a limit started. Preparing it can take hours, and
    /// somebody else can have signed in meanwhile.
    pub(super) async fn is_as_agreed_at_limit(&self, worker: &Worker, account: &str) -> Reply<()> {
        if self.store.agreed_at_limit(worker).await?.is_none() {
            return Ok(());
        }
        let known = self.signed_in_now(&self.account(account).await?).await?;
        // The answer can take seconds, so this is read after it.
        let Some(agreed) = self.store.agreed_at_limit(worker).await? else {
            return Ok(());
        };
        // Getting ready can take hours, and the owner can take it back until now.
        if let Some(why) = agreed.ended {
            return Err(Refusal::new(Problem::Blocked, ended_because(why)));
        }
        if known == agreed.known {
            return Ok(());
        }
        (self.store)
            .limit_choice_is_over(agreed.choice, Over::Person)
            .await?;
        self.changed();
        Err(self.somebody_else(account).await)
    }

    /// What it builds on is still in its base, or the owner has to say that this is fine.
    async fn still_has_its_merges(&self, phase: &str) -> Reply<(store::TaskView, usize)> {
        let (view, position) = self.phase_in_task(phase).await?;
        if let Some(base) = &view.phases[position].base {
            self.has_its_merges(&view, position, base, None).await?;
        }
        Ok((view, position))
    }

    /// The tool does not take what the owner named. Nothing else takes its place, and they are asked. After
    /// a reset it is only what that run asked for, and the choice named nothing.
    async fn has_it_no_more(&self, one: &ToGoOn, why: Refusal) -> Reply<()> {
        if one.step == Step::Reset || why.error != Problem::Blocked {
            return Err(why);
        }
        (self.store)
            .limit_choice_is_over(one.choice, Over::Model)
            .await?;
        lock(&self.stuck).remove(&one.phase);
        self.changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_brief_or_a_new_choice_can_end_the_wait() {
        assert_eq!(
            why_asks(WhyAsks::Changed),
            "Orchard asks you, because the task changed. Check the latest brief, what you approved, the plan and the work so far."
        );
    }
}
