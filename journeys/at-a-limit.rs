// Guards rights, tap, data: after a limit it goes on once, and only as the owner chose
// Runs with: start
// In Orchard: yes
//! What the owner chose for the limit of an account happens once, or they are asked. See the section
//! about it in decision 003. The workers are stand-ins, and the tests move the time by hand.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use desk::*;
use orchard_core::{
    AccountKind, Budget,
    handoff::{Asker, Blocked},
    limit::{Asks as Rule, Over, Step},
    needs_person::Action,
    phase::Status,
    same_agent::Agent,
};
use orchard_store::{
    Aim, Asks, AtEnd, Ending, Handed, Interrupted, Interrupting, KnownAs, LimitChoiceView,
    NO_RESET, Named, NeedsAt, NewLimitChoice, NextAfterLimit, Now, Order, Over as After, Reach,
    ReachedLimit, Receiver, Refusal, Replaced, Running, Saving, StartsShown, Store, Tapped, ToGoOn,
    Until, WhyAsks, Worker,
};
use sqlx::{ConnectOptions, Connection, Result, sqlite::SqliteConnectOptions};
use std::time::Duration;

const NOW: NextAfterLimit = NextAfterLimit::GoesOn(0);
const SMALL: &str = "gpt-6-luna";
const BOTH: KnownAs<&str> = KnownAs {
    own: Some("drew"),
    onto: Some("drew"),
};

/// A tool can round the time down, so it is a minute later.
fn goes_on(until: i64) -> Option<NextAfterLimit> {
    Some(NextAfterLimit::GoesOn(until + 60))
}

fn asks(why: WhyAsks) -> Option<NextAfterLimit> {
    Some(NextAfterLimit::Asks(why))
}

fn over(why: Over) -> Option<NextAfterLimit> {
    asks(WhyAsks::Over(why))
}

fn rule(why: Rule) -> Option<NextAfterLimit> {
    asks(WhyAsks::Rule(why))
}

fn model(name: &str) -> Asks {
    Asks {
        model: Some(name.into()),
        effort: None,
    }
}

fn step(step: Step, onto: &'static str, asks: &'static Asks) -> NewLimitChoice<'static> {
    NewLimitChoice {
        step,
        onto,
        asks,
        person: Some("drew"),
        onto_person: Some("drew"),
        known: BOTH,
    }
}

fn reset() -> NewLimitChoice<'static> {
    step(Step::Reset, "codex", &Asks::NOTHING)
}

fn lighter() -> NewLimitChoice<'static> {
    step(Step::Lighter, "codex", Box::leak(Box::new(model(SMALL))))
}

fn backup(onto: &'static str) -> NewLimitChoice<'static> {
    step(Step::Backup, onto, &Asks::NOTHING)
}

/// The policy of the Host is no stricter than the stored one here, except for a Claude plan.
fn order_for<'a>(one: &'a ToGoOn, kind: AccountKind, plan: i64) -> Order<'a> {
    let mut order = Order {
        account: &one.account,
        asks: &one.asks,
        plan,
        ..order()
    };
    order.policy.route = kind.route();
    order
}

trait Limits {
    async fn with_more_accounts(&self) -> Result<()>;
    async fn chosen(&self) -> Result<Option<LimitChoiceView>>;
    async fn choose(&self, new: Option<NewLimitChoice<'_>>) -> Result<Tapped<()>>;
    async fn hits(&self, worker: &Worker, until: i64) -> Result<()>;
    async fn before_default(&self, task: &str, who: &str) -> Result<Worker>;
    async fn starts_as(&self, task: &str, who: &str) -> Result<Worker>;
    async fn time_goes_by(&self) -> Result<()>;
    async fn minutes_go_by(&self, minutes: i64) -> Result<()>;
    async fn next(&self, task: &str) -> Result<Option<NextAfterLimit>>;
    async fn go_on(&self) -> Result<Vec<Handed>>;
    async fn go_on_as(
        &self,
        one: &ToGoOn,
        known: KnownAs<&str>,
    ) -> Result<std::result::Result<Handed, Refusal>>;
    async fn by_hand(&self, sql: &str) -> Result<u64>;
    async fn soon(&self) -> Result<i64>;
}

impl Limits for Desk {
    /// Antigravity can start by itself. The plan of Claude never can.
    async fn with_more_accounts(&self) -> Result<()> {
        for (id, kind) in [
            ("google", AccountKind::Antigravity),
            ("claude", AccountKind::Claude),
            ("codex-2", AccountKind::Codex),
        ] {
            self.store.save_account("home", id, id, kind).await?;
            let budget = self
                .store
                .set_budget(tap(), id, Budget::NoLimit, Budget::NotSet);
            done(budget.await?);
        }
        self.by_hand("UPDATE accounts SET balanced=1").await?;
        Ok(())
    }

    async fn chosen(&self) -> Result<Option<LimitChoiceView>> {
        let all = self.store.accounts("home").await?;
        let own = all.into_iter().find(|one| one.id == "codex");
        Ok(own.unwrap().at_limit)
    }

    async fn choose(&self, new: Option<NewLimitChoice<'_>>) -> Result<Tapped<()>> {
        let shown = self.chosen().await?;
        let shown = shown.map_or(StartsShown::default(), |one| StartsShown {
            number: one.number,
            holds: one.ended.is_none(),
        });
        self.store.choose_at_limit(tap(), "codex", shown, new).await
    }

    async fn soon(&self) -> Result<i64> {
        let soon = sqlx::query_scalar("SELECT unixepoch()+1800");
        soon.fetch_one(&self.raw).await
    }

    async fn starts_as(&self, task: &str, who: &str) -> Result<Worker> {
        let worker = self.before_default(task, who).await?;
        large(self, &worker).await?;
        Ok(worker)
    }

    async fn before_default(&self, task: &str, who: &str) -> Result<Worker> {
        let worker = done(self.start(task, 0).await?).worker;
        self.store.runs_for(&worker, who).await?;
        Ok(worker)
    }

    /// The run ends at the limit, and nothing of it is left.
    async fn hits(&self, worker: &Worker, until: i64) -> Result<()> {
        let end = (self.store).end_run(worker, Ending::Failed, "Usage limit reached.", Some(until));
        assert!(end.await?);
        assert!(self.store.confirm_stopped(worker).await?);
        Ok(())
    }

    async fn time_goes_by(&self) -> Result<()> {
        self.minutes_go_by(120).await
    }

    /// All that is known about runs lies that much further back.
    async fn minutes_go_by(&self, minutes: i64) -> Result<()> {
        self.by_hand(&format!(
            "UPDATE runs SET
            limited_until=iif(limited_until>0, limited_until-60*{minutes}, limited_until),
            started_at=strftime('%Y-%m-%dT%H:%M:%fZ',started_at,'-{minutes} minutes'),
            ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-{minutes} minutes')"
        ))
        .await?;
        Ok(())
    }

    async fn next(&self, task: &str) -> Result<Option<NextAfterLimit>> {
        let view = self.store.task("home", task).await?.unwrap();
        let after = view.summary.phases[0].after_limit.clone();
        // The Inbox says the same.
        let inbox = self.store.inbox("home").await?.tasks;
        if let Some(line) = inbox.iter().find(|one| one.id == *task) {
            assert_eq!(line.phases[0].after_limit, after);
        }
        Ok(after.map(|after| after.next))
    }

    async fn go_on_as(
        &self,
        one: &ToGoOn,
        known: KnownAs<&str>,
    ) -> Result<std::result::Result<Handed, Refusal>> {
        let all = self.store.accounts("home").await?;
        let kind = all
            .iter()
            .find(|known| known.id == one.account)
            .unwrap()
            .kind;
        let order = order_for(one, kind, self.plan(&one.task).await?.version);
        let started = self.store.go_on_after_limit("home", one, order, known);
        started.await
    }

    /// What the Host does all the time.
    async fn go_on(&self) -> Result<Vec<Handed>> {
        let mut started = vec![];
        for one in self.store.to_go_on("home").await? {
            let handed = self.go_on_as(&one, BOTH).await?.expect("it may start");
            self.store.runs_for(&handed.worker, "drew").await?;
            started.push(handed);
        }
        Ok(started)
    }

    async fn by_hand(&self, sql: &str) -> Result<u64> {
        Ok(sqlx::query(sql).execute(&self.raw).await?.rows_affected())
    }
}

async fn desk() -> Result<Desk> {
    let desk = Desk::open().await?;
    desk.with_more_accounts().await?;
    Ok(desk)
}

#[tokio::test]
async fn without_a_choice_nothing_starts_after_a_limit() -> Result<()> {
    let desk = desk().await?;
    let task = desk.ready("One").await?;
    assert_eq!(desk.chosen().await?, None);
    let worker = desk.starts_as(&task, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, None);
    // It came later, so it does not count for this run.
    done(desk.choose(Some(reset())).await?);
    desk.time_goes_by().await?;
    assert_eq!(desk.go_on().await?, []);
    assert_eq!(desk.next(&task).await?, None);
    // Nobody but the choice starts it, and the Host never replaces a worker by itself.
    let replaced = desk.store.replace(&worker, Asker::Host, order()).await?;
    assert_eq!(replaced, Replaced::Blocked(Blocked::AskOwner));
    Ok(())
}

#[tokio::test]
async fn it_goes_on_once_after_the_reset() -> Result<()> {
    let mut desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let tasks = [desk.ready("One").await?, desk.ready("Two").await?];
    let soon = desk.soon().await?;
    for task in &tasks {
        let worker = desk.starts_as(task, "drew").await?;
        desk.hits(&worker, soon).await?;
        assert_eq!(desk.next(task).await?, goes_on(soon));
    }
    assert_eq!(desk.go_on().await?, [], "it is too early");
    // The Host was away meanwhile, and two of its looks find the same.
    desk.restart().await?;
    desk.time_goes_by().await?;
    let found = desk.store.to_go_on("home").await?;
    assert_eq!(found.len(), 2);
    let other = Store::open(&desk.file).await?;
    let one = &found[0];
    let order = || order_for(one, AccountKind::Codex, 0);
    let (a, b) = tokio::try_join!(
        desk.store.go_on_after_limit("home", one, order(), BOTH),
        other.go_on_after_limit("home", one, order(), BOTH),
    )?;
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    let worker = a.or(b).unwrap().worker;
    assert_eq!(worker.generation, 2);
    // Its Host looks once more who is there, right before the agent.
    let agreed = desk.store.agreed_at_limit(&worker).await?.unwrap();
    assert_eq!(
        (agreed.choice, agreed.known.as_deref(), agreed.ended),
        (one.choice, Some("drew"), None)
    );
    // The clock goes back, and then on again.
    desk.by_hand("UPDATE runs SET limited_until=limited_until+7200")
        .await?;
    assert_eq!(desk.go_on().await?, []);
    // Also if the Host found it before that.
    let early = desk.go_on_as(&found[1], BOTH).await?;
    assert_eq!(early, Err(Refusal::Outdated));
    desk.by_hand("UPDATE runs SET limited_until=limited_until-7200")
        .await?;
    assert_eq!(desk.go_on().await?.len(), 1, "only the other one is left");
    assert_eq!(desk.go_on().await?, []);
    for task in &tasks {
        assert_eq!(desk.phases(task).await?[0].2, 2);
        let run = desk.store.task("home", task).await?.unwrap();
        assert!(run.summary.phases[0].run.as_ref().unwrap().automatic);
    }
    Ok(())
}

#[tokio::test]
async fn after_two_resets_without_anything_saved_the_owner_is_asked() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let task = desk.ready("One").await?;
    let mut worker = desk.starts_as(&task, "drew").await?;
    let saves = async |worker: &Worker, after| {
        let saving = Saving {
            after,
            files: "more",
            note: "",
            handled: &[],
        };
        desk.store.save(worker, saving).await
    };
    // It saves something each time, so it gets on.
    for after in 0..4 {
        saves(&worker, after).await?;
        desk.hits(&worker, desk.soon().await?).await?;
        desk.time_goes_by().await?;
        worker = desk.go_on().await?.remove(0).worker;
    }
    // The limit is still used up each time.
    desk.hits(&worker, desk.soon().await?).await?;
    desk.time_goes_by().await?;
    worker = desk.go_on().await?.remove(0).worker;
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, rule(Rule::TwoResets));
    desk.time_goes_by().await?;
    assert_eq!(desk.go_on().await?, []);
    Ok(())
}

/// What starts at once could go round the count otherwise, and without a choice nobody would be asked before
/// the next reset.
#[tokio::test]
async fn two_resets_in_vain_count_whatever_is_chosen_then() -> Result<()> {
    for now in [Some(lighter()), None] {
        let desk = desk().await?;
        done(desk.choose(Some(reset())).await?);
        let task = desk.ready("One").await?;
        let mut worker = desk.starts_as(&task, "drew").await?;
        for _ in 0..2 {
            desk.hits(&worker, desk.soon().await?).await?;
            desk.time_goes_by().await?;
            worker = desk.go_on().await?.remove(0).worker;
        }
        done(desk.choose(now).await?);
        desk.hits(&worker, desk.soon().await?).await?;
        assert_eq!(desk.next(&task).await?, rule(Rule::TwoResets));
        assert_eq!(desk.go_on().await?, []);
    }
    Ok(())
}

/// The first minute after a reset can still be too early, also for whoever waits for the time of another
/// run.
#[tokio::test]
async fn a_reset_has_a_minute_to_settle() -> Result<()> {
    for (new, account) in [(reset(), "codex"), (backup("google"), "google")] {
        let desk = desk().await?;
        done(desk.choose(Some(new)).await?);
        let task = desk.ready("One").await?;
        let worker = desk.starts_as(&task, "drew").await?;
        desk.hits(&worker, desk.soon().await?).await?;
        if account == "google" {
            // Another run found out a moment later that the backup is used up too.
            let other = desk.ready("Two").await?;
            let run = desk.starts_as(&other, "drew").await?;
            desk.by_hand("UPDATE runs SET account='google' WHERE generation=1 AND ending IS NULL")
                .await?;
            desk.hits(&run, desk.soon().await?).await?;
        }
        let resets = async |ago: i64| {
            let sql = format!(
                "UPDATE runs SET limited_until=unixepoch()-{ago} WHERE account='{account}'"
            );
            desk.by_hand(&sql).await
        };
        resets(50).await?;
        assert!(matches!(
            desk.next(&task).await?,
            Some(NextAfterLimit::GoesOn(1..))
        ));
        assert_eq!(desk.go_on().await?, [], "{account}");
        resets(61).await?;
        assert_eq!(desk.go_on().await?.len(), 1, "{account}");
    }
    Ok(())
}

/// The Host can hear of an end only later, such as after its tool said when the limit resets.
#[tokio::test]
async fn only_what_held_at_the_end_counts() -> Result<()> {
    let desk = desk().await?;
    let until = desk.soon().await?;
    let ends = async |worker: &Worker, end: AtEnd, until| {
        let limit = Some(ReachedLimit { until, end });
        let end = (desk.store).end_run_for(worker, Ending::Failed, None, "Limit", limit);
        assert!(end.await?);
        assert!(desk.store.confirm_stopped(worker).await?);
        Ok::<_, sqlx::Error>(())
    };
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    let end = desk.store.at_the_end(&worker).await?;
    assert_eq!(end.choice, None);
    done(desk.choose(Some(lighter())).await?);
    ends(&worker, end, until).await?;
    assert_eq!(desk.next(&task).await?, None, "they chose it after that");

    let task = desk.ready("Two").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    let end = desk.store.at_the_end(&worker).await?;
    assert_eq!(end.choice, desk.chosen().await?.map(|one| one.number));
    done(desk.choose(Some(backup("google"))).await?);
    ends(&worker, end, until).await?;
    assert_eq!(desk.next(&task).await?, None, "and now something else");
    assert_eq!(desk.go_on().await?, []);

    // Meanwhile the reset came, or the plan of the task is another one.
    for (sql, next) in [
        ("UPDATE runs SET asked_model=asked_model", goes_on(until)),
        (
            "INSERT INTO plans(space,task,version) SELECT space,id,1 FROM tasks WHERE true
                ON CONFLICT DO UPDATE SET version=version+1",
            asks(WhyAsks::Changed),
        ),
    ] {
        done(desk.choose(Some(reset())).await?);
        let task = desk.ready("Three").await?;
        let worker = desk.starts_as(&task, "drew").await?;
        let mut end = desk.store.at_the_end(&worker).await?;
        end.at -= 7_200_000;
        desk.by_hand(sql).await?;
        ends(&worker, end, until - 7200).await?;
        let shown = desk.next(&task).await?;
        match next {
            Some(NextAfterLimit::GoesOn(_)) => {
                assert!(
                    matches!(shown, Some(NextAfterLimit::GoesOn(_))),
                    "{shown:?}"
                );
            }
            _ => assert_eq!(shown, next),
        }
    }
    Ok(())
}

/// The Host sleeps until then, and nobody else wakes it.
#[tokio::test]
async fn it_says_when_the_host_has_to_look_again() -> Result<()> {
    let desk = desk().await?;
    let moments = async |since| desk.store.moments_after_limits("home", since).await;
    assert_eq!(moments(0).await?, []);
    done(desk.choose(Some(reset())).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    let soon = desk.soon().await?;
    desk.hits(&worker, soon).await?;
    let (reset, goes_on) = ((soon, task.clone()), (soon + 60, task));
    assert_eq!(moments(soon - 1).await?, [reset, goes_on.clone()]);
    // It goes on a minute after the reset, and the page of a paused project says that too.
    assert_eq!(moments(soon).await?, std::slice::from_ref(&goes_on));
    let paused = (desk.store).pause(tap(), &desk.project, 0, Running::MayFinish);
    done(paused.await?);
    assert_eq!(moments(soon).await?, [goes_on]);
    assert_eq!(moments(soon + 60).await?, [], "that moment is over");
    desk.time_goes_by().await?;
    // One that passed while the Host was busy is still named, or it would sleep on.
    assert_eq!(moments(soon - 7201).await?.len(), 2);
    Ok(())
}

/// A computer that corrects its clock changes nothing about what the owner tapped after what.
#[tokio::test]
async fn a_clock_that_jumps_changes_no_order() -> Result<()> {
    for ahead in [0, 7_200_000] {
        let desk = desk().await?;
        done(desk.choose(Some(reset())).await?);
        let task = desk.ready("One").await?;
        let worker = desk.starts_as(&task, "drew").await?;
        // The taps so far were made with a clock that was ahead, and that is no time of a reset.
        desk.by_hand(&format!("UPDATE clock SET last=last+{ahead}"))
            .await?;
        let end = desk.store.at_the_end(&worker).await?;
        let until = desk.soon().await?;
        // The clock was ahead when the run ended, and the next tap comes with an earlier time.
        let end = AtEnd {
            at: end.at + 600_000,
            ..end
        };
        let limit = Some(ReachedLimit { until, end });
        let ended = (desk.store).end_run_for(&worker, Ending::Failed, None, "Limit", limit);
        assert!(ended.await?);
        assert!(desk.store.confirm_stopped(&worker).await?);
        assert_eq!(desk.next(&task).await?, goes_on(until), "{ahead}");
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        assert_eq!(desk.next(&task).await?, asks(WhyAsks::Changed), "{ahead}");
    }
    Ok(())
}

#[tokio::test]
async fn without_a_time_to_come_the_owner_is_asked() -> Result<()> {
    let desk = desk().await?;
    // Not even another account goes on for a reason that nobody can tell.
    for new in [reset(), lighter(), backup("google")] {
        done(desk.choose(Some(new)).await?);
        for until in [0, 1, i64::MAX] {
            let task = desk.ready("One").await?;
            let worker = desk.starts_as(&task, "drew").await?;
            desk.hits(&worker, until).await?;
            let next = desk.next(&task).await?;
            assert_eq!(next, rule(Rule::NoTime), "{new:?} {until}");
        }
    }
    desk.time_goes_by().await?;
    assert_eq!(desk.go_on().await?, []);
    Ok(())
}

#[tokio::test]
async fn a_later_limit_of_the_account_is_waited_for_too() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let (one, two) = (desk.ready("One").await?, desk.ready("Two").await?);
    let soon = desk.soon().await?;
    let first = desk.starts_as(&one, "drew").await?;
    let second = desk.starts_as(&two, "drew").await?;
    let last = desk.ready("Three").await?;
    let third = desk.starts_as(&last, "drew").await?;
    desk.hits(&first, soon).await?;
    desk.hits(&second, soon + 7200).await?;
    // Also if the shorter one is found last.
    desk.hits(&third, soon).await?;
    for task in [&one, &two, &last] {
        assert_eq!(desk.next(task).await?, goes_on(soon + 7200));
        // The page of each one says that time, so each has to hear of it.
        let moments = desk.store.moments_after_limits("home", soon).await?;
        assert!(moments.contains(&(soon + 7200, task.clone())));
    }
    desk.time_goes_by().await?;
    assert_eq!(desk.go_on().await?, []);
    desk.time_goes_by().await?;
    assert_eq!(desk.go_on().await?.len(), 3);
    Ok(())
}

/// The page named the time of the tool, and Orchard's own guess would move it at that very moment.
#[tokio::test]
async fn a_guess_does_not_come_back_after_a_named_time() -> Result<()> {
    let desk = desk().await?;
    let (one, two) = (desk.ready("One").await?, desk.ready("Two").await?);
    let first = desk.starts_as(&one, "drew").await?;
    let second = desk.starts_as(&two, "drew").await?;
    let soon = desk.soon().await?;
    desk.hits(&first, soon).await?;
    desk.hits(&second, NO_RESET).await?;
    let limit = async || {
        let all = desk.store.accounts("home").await?;
        let own = all.into_iter().find(|one| one.id == "codex").unwrap();
        Ok::<_, sqlx::Error>(own.limit.map(|limit| limit.until_at))
    };
    assert_eq!(limit().await?, Some(soon));
    desk.minutes_go_by(40).await?;
    assert_eq!(limit().await?, None);
    // One that comes after that time says that the limit is there again.
    let three = desk.ready("Three").await?;
    let third = desk.starts_as(&three, "drew").await?;
    desk.hits(&third, NO_RESET).await?;
    assert!(limit().await?.is_some());
    Ok(())
}

/// Another run reached a limit whose time nobody named, so the page has only the earliest moment to say.
#[tokio::test]
async fn a_guessed_moment_is_told_from_a_named_one() -> Result<()> {
    for new in [reset(), lighter()] {
        let desk = desk().await?;
        done(desk.choose(Some(new)).await?);
        let (one, two) = (desk.ready("One").await?, desk.ready("Two").await?);
        let first = desk.starts_as(&one, "drew").await?;
        desk.hits(&first, desk.soon().await?).await?;
        let after = async || {
            let view = desk.store.task("home", &one).await?.unwrap();
            let after = view.summary.phases[0].after_limit.clone().unwrap();
            Ok::<_, sqlx::Error>((after.next, after.guessed))
        };
        assert!(!after().await?.1);
        desk.minutes_go_by(40).await?;
        let second = desk.before_default(&two, BOTH.own.unwrap()).await?;
        let named = Named {
            model: SMALL.into(),
            answered: false,
        };
        assert!(desk.store.name_model(&second, &named).await?);
        desk.hits(&second, NO_RESET).await?;
        let (next, guessed) = after().await?;
        let later = desk.soon().await?;
        assert!(
            matches!(next, NextAfterLimit::GoesOn(at) if at > later),
            "{next:?}"
        );
        assert!(guessed);
        assert_eq!(desk.go_on().await?, []);
    }
    Ok(())
}

/// Something worked meanwhile, so the time that a tool named before counts no more.
#[tokio::test]
async fn a_guess_counts_if_the_named_limit_was_over_early() -> Result<()> {
    let desk = desk().await?;
    let (one, two) = (desk.ready("One").await?, desk.ready("Two").await?);
    let first = desk.starts_as(&one, "drew").await?;
    desk.hits(&first, desk.soon().await?).await?;
    desk.by_hand("UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-9 minutes')")
        .await?;
    let works = done(desk.start(&two, 0).await?);
    let limited = async || {
        let all = desk.store.accounts("home").await?;
        let own = all.into_iter().find(|one| one.id == "codex").unwrap();
        Ok::<_, sqlx::Error>(own.limit.is_some())
    };
    assert!(limited().await?);
    desk.finish(&works).await?;
    assert!(!limited().await?);
    let three = desk.ready("Three").await?;
    let third = desk.starts_as(&three, "drew").await?;
    desk.hits(&third, NO_RESET).await?;
    assert!(limited().await?);
    Ok(())
}

#[tokio::test]
async fn a_late_default_does_not_retry_the_same_model() -> Result<()> {
    let mut desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("Default").await?;
    let worker = desk.before_default(&task, BOTH.own.unwrap()).await?;
    desk.hits(&worker, desk.soon().await?).await?;
    let named = Named {
        model: SMALL.into(),
        answered: false,
    };
    assert!(desk.store.name_model(&worker, &named).await?);
    let before = desk.next(&task).await?;
    // An earlier Host could already have promised to go on before it learned the default.
    assert_eq!(desk.by_hand("UPDATE after_limits SET asks=NULL").await?, 1);
    desk.time_goes_by().await?;
    desk.restart().await?;
    let after = desk.next(&task).await?;
    let started = desk.go_on().await?.len();
    let asks = rule(Rule::SameModel);
    assert_eq!((before, after, started), (asks, asks, 0));
    Ok(())
}

/// A default different from the chosen lighter model was confirmed before the decision.
async fn large(desk: &Desk, worker: &Worker) -> Result<()> {
    let named = Named {
        model: "large".into(),
        answered: false,
    };
    assert!(desk.store.name_model(worker, &named).await?);
    Ok(())
}

#[tokio::test]
async fn a_new_agent_cannot_borrow_the_failed_resumes_default() -> Result<()> {
    after_a_failed_resume(false).await?;
    after_a_failed_resume(true).await
}

async fn after_a_failed_resume(confirmed: bool) -> Result<()> {
    use orchard_core::same_agent::Why;
    let mut desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("Lost conversation").await?;
    let who = BOTH.own.unwrap();
    let now = Now {
        keeps: true,
        lists_models: false,
        person: Some(who),
        had: Some("large"),
    };
    let first = desk.starts_as(&task, who).await?;
    let store = &desk.store;
    store.decide_agent(&first, now, || false).await?.unwrap();
    store.name_conversation(&first, "previous").await?;
    store.read_its_brief(&first).await?;
    store.brief_arrived(&first).await?;
    assert!(store.end_run(&first, Ending::Stopped, "", None).await?);
    assert!(store.confirm_stopped(&first).await?);
    store.set_aside(&first, None).await?;

    let next = desk.before_default(&task, who).await?;
    let same = store.decide_agent(&next, now, || false).await?.unwrap();
    assert_eq!(same.agent, Agent::Same);
    large(&desk, &next).await?;
    let fresh = Now { had: None, ..now };
    let new = store.begin_anew(&next, Why::Stuck, fresh, || false).await?;
    assert_eq!(new.unwrap().conversation.unwrap().model, None);
    if confirmed {
        store.conversation_asks_for(&next, "large").await?;
    }
    desk.hits(&next, desk.soon().await?).await?;
    if confirmed {
        assert_eq!(desk.next(&task).await?, Some(NOW));
        assert_eq!(desk.go_on().await?.len(), 1);
        return Ok(());
    }
    // The new lookup failed. Only the previous conversation named a default.
    let before = desk.next(&task).await?;
    assert_eq!(desk.by_hand("UPDATE after_limits SET asks=NULL").await?, 1);
    desk.time_goes_by().await?;
    desk.restart().await?;
    let after = desk.next(&task).await?;
    let started = desk.go_on().await?.len();
    let asks = rule(Rule::SameModel);
    assert_eq!((before, after, started), (asks, asks, 0));
    Ok(())
}

#[tokio::test]
async fn a_missing_default_asks_even_if_a_different_model_is_named_later() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("Unknown default").await?;
    let worker = desk.before_default(&task, BOTH.own.unwrap()).await?;
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, rule(Rule::SameModel));
    large(&desk, &worker).await?;
    desk.time_goes_by().await?;
    assert_eq!(desk.next(&task).await?, rule(Rule::SameModel));
    assert!(desk.go_on().await?.is_empty());
    Ok(())
}

/// Without a named model the tool takes one by itself, and that can be the lighter one already.
#[tokio::test]
async fn the_lighter_model_is_not_the_one_at_its_limit() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let (one, two) = (desk.ready("One").await?, desk.ready("Two").await?);
    let first = desk.before_default(&one, BOTH.own.unwrap()).await?;
    let second = desk.starts_as(&two, "drew").await?;
    let named = Named {
        model: SMALL.into(),
        answered: false,
    };
    assert!(desk.store.name_model(&first, &named).await?);
    let soon = desk.soon().await?;
    desk.hits(&first, soon).await?;
    assert_eq!(desk.next(&one).await?, rule(Rule::SameModel));
    desk.hits(&second, soon).await?;
    assert_eq!(desk.next(&two).await?, rule(Rule::NextIsLimited));
    assert_eq!(desk.go_on().await?, []);
    Ok(())
}

/// Both accounts are used up then, so nobody waits quietly for a reset.
#[tokio::test]
async fn a_backup_at_its_own_limit_asks_whatever_was_chosen_there() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(backup("google"))).await?);
    let task = desk.ready("One").await?;
    let first = desk.starts_as(&task, "drew").await?;
    desk.hits(&first, desk.soon().await?).await?;
    let one = desk.store.to_go_on("home").await?.remove(0);
    let there = desk.go_on_as(&one, BOTH).await?.unwrap().worker;
    // Nothing is chosen at the backup, and the choice of the first account is over by now.
    done(desk.choose(None).await?);
    desk.hits(&there, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, rule(Rule::Stepped));
    desk.time_goes_by().await?;
    assert_eq!(desk.go_on().await?, []);
    Ok(())
}

#[tokio::test]
async fn the_lighter_model_goes_on_and_the_first_one_waits_for_the_reset() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("One").await?;
    done(desk.by_itself(&task, &[0, 1]).await?);
    let first = desk.start_approved().await?.remove(0).1.worker;
    large(&desk, &first).await?;
    desk.store.runs_for(&first, "drew").await?;
    desk.hits(&first, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, Some(NOW));
    let handed = desk.go_on().await?.remove(0);
    let view = desk.store.task("home", &task).await?.unwrap().summary;
    let run = view.phases[0].run.as_ref().unwrap();
    assert_eq!((&*run.account, &run.asks), ("codex", &model(SMALL)));

    // It ends well, and that is no sign that the first model can work again.
    desk.finish(&handed).await?;
    let limit = async || {
        let all = desk.store.accounts("home").await?;
        Ok::<_, sqlx::Error>(all.into_iter().find(|one| one.id == "codex").unwrap().limit)
    };
    assert!(limit().await?.is_some());
    let waits = desk.store.to_start("home").await?;
    assert!(waits.iter().all(|one| one.limited), "{waits:?}");
    desk.time_goes_by().await?;
    let next = desk.start_approved().await?;
    assert_eq!(next.len(), 1, "the approval still holds");
    let view = desk.store.task("home", &task).await?.unwrap().summary;
    let run = view.phases[1].run.as_ref().unwrap();
    assert_eq!((&*run.account, &run.asks), ("codex", &Asks::NOTHING));
    Ok(())
}

#[tokio::test]
async fn it_steps_aside_only_once() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let (one, two) = (desk.ready("One").await?, desk.ready("Two").await?);
    let first = desk.starts_as(&one, "drew").await?;
    let second = desk.starts_as(&two, "drew").await?;
    let soon = desk.soon().await?;
    desk.hits(&first, soon).await?;
    let light = desk.go_on().await?.remove(0).worker;
    desk.hits(&light, soon).await?;
    assert_eq!(desk.next(&one).await?, rule(Rule::Stepped));
    // Nobody tries the lighter model again for another task as long as it is at its limit.
    desk.hits(&second, soon).await?;
    assert_eq!(desk.next(&two).await?, rule(Rule::NextIsLimited));
    desk.time_goes_by().await?;
    // What the page said stays, also once the limit is over.
    assert_eq!(desk.next(&two).await?, rule(Rule::NextIsLimited));
    assert_eq!(desk.go_on().await?, []);
    Ok(())
}

/// The owner interrupts this agent, and the same one goes on with their words.
async fn interrupted(desk: &Desk, agent: &Worker, who: &str) -> Result<Handed> {
    let same = talks(desk, agent, who).await? == Agent::Same;
    // The first one at the backup is new there. After that it is always the same.
    assert_eq!(same, agent.generation > 2);
    assert_eq!(done(told(desk, agent, who).await?), *agent);
    (desk.store.end_run(agent, Ending::Stopped, "", None)).await?;
    let handed = goes_on_after_words(desk, agent, who).await?.unwrap();
    desk.store.runs_for(&handed.worker, who).await?;
    Ok(handed)
}

/// It has read its brief, so it can go on in the same conversation.
async fn talks(desk: &Desk, agent: &Worker, who: &str) -> Result<Agent> {
    let store = &desk.store;
    let same = Now {
        keeps: true,
        lists_models: false,
        person: Some(who),
        had: Some("best"),
    };
    let decided = store.decide_agent(agent, same, || false).await?.unwrap();
    let talk = format!("the talk of {}", agent.phase);
    store.name_conversation(agent, &talk).await?;
    store.read_its_brief(agent).await?;
    Ok(decided.agent)
}

async fn told(desk: &Desk, agent: &Worker, who: &str) -> Result<Tapped<Worker>> {
    let at_work = Receiver {
        generation: agent.generation,
        working: true,
        outdates: None,
    };
    let now = Interrupting {
        policy: order().policy,
        signed_in: Some(who),
    };
    let words = "Stop, use the cache.";
    let store = &desk.store;
    let told = store.interrupt_with_note(tap(), &agent.phase, words, 1, at_work, now);
    told.await
}

/// Its run has ended, and nothing of it is left.
async fn goes_on_after_words(
    desk: &Desk,
    agent: &Worker,
    who: &str,
) -> Result<std::result::Result<Handed, After>> {
    let store = &desk.store;
    store.confirm_stopped(agent).await?;
    store.set_aside(agent, None).await?;
    let now = Interrupted {
        policy: order().policy,
        reach: Reach::HostOnly,
        signed_in: Some(who),
        edits: None,
        until: Until::after(Duration::from_secs(60)),
    };
    store.start_interrupted(agent, now).await
}

/// Its run ends at the limit of the account for half an hour, and it goes on with the lighter model.
async fn light(desk: &Desk, name: &str) -> Result<(String, Handed)> {
    let task = desk.ready(name).await?;
    let first = desk.starts_as(&task, "drew").await?;
    desk.hits(&first, desk.soon().await?).await?;
    Ok((task, desk.go_on().await?.remove(0)))
}

async fn is_limited(desk: &Desk) -> Result<bool> {
    let all = desk.store.accounts("home").await?;
    let own = all.into_iter().find(|one| one.id == "codex").unwrap();
    Ok(own.limit.is_some())
}

/// The owner ends this run, and nothing of it is left.
async fn stops(desk: &Desk, agent: &Worker) -> Result<()> {
    (desk.store.end_run(agent, Ending::Stopped, "", None)).await?;
    desk.store.confirm_stopped(agent).await?;
    desk.store.set_aside(agent, None).await?;
    Ok(())
}

async fn a_different_model_works(desk: &Desk) -> Result<()> {
    let task = desk.ready("Another model").await?;
    let other = done(
        desk.start_on(&task, 0, "codex", &model("gpt-6-sol"))
            .await?,
    );
    desk.store.runs_for(&other.worker, "drew").await?;
    desk.finish(&other).await?;
    assert!(
        is_limited(desk).await?,
        "another model says nothing about the first"
    );
    Ok(())
}

/// The limit of the account is why it works there, so only the one of its own model is in its way.
#[tokio::test]
async fn on_the_lighter_model_an_interrupt_goes_by_the_limit_of_that_model() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let (task, mut handed) = light(&desk, "One").await?;
    for generation in [3, 4] {
        assert!(is_limited(&desk).await?);
        handed = interrupted(&desk, &handed.worker, "drew").await?;
        assert_eq!(handed.worker.generation, generation);
        let view = desk.store.task("home", &task).await?.unwrap().summary;
        let run = view.phases[0].run.as_ref().unwrap();
        assert_eq!((&*run.account, &run.asks), ("codex", &model(SMALL)));
    }
    desk.finish(&handed).await?;
    assert!(
        is_limited(&desk).await?,
        "it says nothing about the first model"
    );

    // On any other model of the account it would meet the limit at once.
    let (task, there) = light(&desk, "Two").await?;
    stops(&desk, &there.worker).await?;
    let other = done(
        desk.start_on(
            &desk.ready("Unproven").await?,
            0,
            "codex",
            &model("gpt-6-sol"),
        )
        .await?,
    );
    desk.store.runs_for(&other.worker, "drew").await?;
    talks(&desk, &other.worker, "drew").await?;
    assert_eq!(
        told(&desk, &other.worker, "drew").await?,
        Refusal::AtLimit.into()
    );
    stops(&desk, &other.worker).await?;
    a_different_model_works(&desk).await?;
    let own = model("large");
    let heavy = done(desk.start_on(&task, 0, "codex", &own).await?);
    desk.store.runs_for(&heavy.worker, "drew").await?;
    talks(&desk, &heavy.worker, "drew").await?;
    assert_eq!(
        told(&desk, &heavy.worker, "drew").await?,
        Refusal::AtLimit.into()
    );
    desk.finish(&heavy).await?;
    assert!(!is_limited(&desk).await?, "the first model works again");

    // It finds the limit of its model with its last words, and nobody tries that again.
    let ((_, itself), (_, later), (_, other)) = (
        light(&desk, "Three").await?,
        light(&desk, "Four").await?,
        light(&desk, "Five").await?,
    );
    for one in [&itself, &later] {
        talks(&desk, &one.worker, "drew").await?;
        done(told(&desk, &one.worker, "drew").await?);
    }
    let soon = Some(desk.soon().await?);
    (desk.store.end_run(&itself.worker, Ending::Failed, "", soon)).await?;
    (desk.store.end_run(&later.worker, Ending::Stopped, "", None)).await?;
    for one in [&itself, &later] {
        let tried = goes_on_after_words(&desk, &one.worker, "drew").await?;
        assert_eq!(tried, Err(After::Limit));
    }
    talks(&desk, &other.worker, "drew").await?;
    assert_eq!(
        told(&desk, &other.worker, "drew").await?,
        Refusal::AtLimit.into()
    );
    Ok(())
}

/// The limit of the lighter model is only a guess here, and the page does not show it any more.
#[tokio::test]
async fn without_a_limit_of_the_account_nothing_is_in_the_way_of_an_interrupt() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let (_, one) = light(&desk, "One").await?;
    let (_, two) = light(&desk, "Two").await?;
    desk.hits(&one.worker, NO_RESET).await?;
    talks(&desk, &two.worker, "drew").await?;
    assert_eq!(
        told(&desk, &two.worker, "drew").await?,
        Refusal::AtLimit.into()
    );
    desk.minutes_go_by(40).await?;
    assert!(!is_limited(&desk).await?);
    done(told(&desk, &two.worker, "drew").await?);
    (desk.store.end_run(&two.worker, Ending::Stopped, "", None)).await?;
    let went_on = goes_on_after_words(&desk, &two.worker, "drew").await?;
    assert_eq!(went_on.unwrap().worker.generation, 3);
    Ok(())
}

/// It is still the agent that stepped aside once, whatever the owner chose meanwhile.
#[tokio::test]
async fn an_interrupt_does_not_let_it_step_aside_again() -> Result<()> {
    for interrupts in 0..3 {
        let desk = desk().await?;
        done(desk.choose(Some(lighter())).await?);
        let (task, mut handed) = light(&desk, "One").await?;
        for _ in 0..interrupts {
            handed = interrupted(&desk, &handed.worker, "drew").await?;
        }
        done(desk.choose(Some(backup("google"))).await?);
        desk.hits(&handed.worker, desk.soon().await?).await?;
        let next = desk.next(&task).await?;
        assert_eq!(next, rule(Rule::Stepped), "after {interrupts} interrupts");
        assert_eq!(desk.go_on().await?, []);

        // A start by the owner's own hand is a new beginning.
        let small = model(SMALL);
        let again = done(desk.start_on(&task, 0, "codex", &small).await?).worker;
        desk.store.runs_for(&again, "drew").await?;
        desk.hits(&again, desk.soon().await?).await?;
        assert_eq!(desk.next(&task).await?, Some(NOW));
    }
    Ok(())
}

#[tokio::test]
async fn the_lighter_model_that_works_ends_its_own_limit_only() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let (task, there) = light(&desk, "One").await?;
    let (_, other) = light(&desk, "Two").await?;
    desk.hits(&there.worker, desk.soon().await? + 7200).await?;
    let small = model(SMALL);
    let again = done(desk.start_on(&task, 0, "codex", &small).await?);
    desk.store.runs_for(&again.worker, "drew").await?;
    desk.finish(&again).await?;
    assert!(is_limited(&desk).await?, "the first model is at its limit");
    interrupted(&desk, &other.worker, "drew").await?;
    light(&desk, "Three").await?;
    desk.minutes_go_by(40).await?;
    assert!(!is_limited(&desk).await?, "and the lighter one works");
    Ok(())
}

#[tokio::test]
async fn another_model_that_works_says_nothing_about_the_lighter_one() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let (one, there) = light(&desk, "One").await?;
    desk.hits(&there.worker, desk.soon().await?).await?;
    a_different_model_works(&desk).await?;
    let own = model("large");
    let heavy = done(desk.start_on(&one, 0, "codex", &own).await?);
    desk.store.runs_for(&heavy.worker, "drew").await?;
    desk.finish(&heavy).await?;
    assert!(!is_limited(&desk).await?);
    let two = desk.ready("Two").await?;
    let first = desk.starts_as(&two, "drew").await?;
    desk.hits(&first, desk.soon().await?).await?;
    assert_eq!(desk.next(&two).await?, rule(Rule::NextIsLimited));
    Ok(())
}

/// The choice says nothing about a model of the same name there.
#[tokio::test]
async fn on_another_account_the_limit_there_counts() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let (one, there) = light(&desk, "One").await?;
    stops(&desk, &there.worker).await?;
    let two = desk.ready("Two").await?;
    let other = done(desk.start_on(&two, 0, "google", &Asks::NOTHING).await?).worker;
    desk.store.runs_for(&other, "drew").await?;
    desk.hits(&other, desk.soon().await?).await?;
    let small = model(SMALL);
    let moved = done(desk.start_on(&one, 0, "google", &small).await?).worker;
    desk.store.runs_for(&moved, "drew").await?;
    talks(&desk, &moved, "drew").await?;
    assert_eq!(told(&desk, &moved, "drew").await?, Refusal::AtLimit.into());
    Ok(())
}

#[tokio::test]
async fn a_backup_goes_on_and_the_approval_of_the_next_step_stays() -> Result<()> {
    for interrupts in 0..3 {
        the_next_step_stays_approved(interrupts).await?;
    }
    Ok(())
}

async fn the_next_step_stays_approved(interrupts: usize) -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(backup("google"))).await?);
    let task = desk.ready("One").await?;
    done(desk.by_itself(&task, &[0, 1]).await?);
    let first = desk.start_approved().await?.remove(0).1.worker;
    desk.store.runs_for(&first, "drew").await?;
    desk.hits(&first, desk.soon().await?).await?;
    let found = desk.store.to_go_on("home").await?;
    assert_eq!((found.len(), &*found[0].account), (1, "google"));
    let mut handed = desk.go_on_as(&found[0], BOTH).await?.unwrap();
    // Somebody else than at Codex can be signed in there, and that says nothing about the approval.
    desk.store.runs_for(&handed.worker, "their google").await?;
    for _ in 0..interrupts {
        handed = interrupted(&desk, &handed.worker, "their google").await?;
    }
    assert_eq!(desk.go_on().await?, []);
    desk.finish(&handed).await?;
    desk.time_goes_by().await?;
    let next = desk.start_approved().await?;
    assert_eq!(next.len(), 1, "after {interrupts} interrupts");
    let view = desk.store.task("home", &task).await?.unwrap().summary;
    let accounts = [0, 1].map(|at: usize| view.phases[at].run.as_ref().unwrap().account.clone());
    assert_eq!(accounts, ["google", "codex"]);
    Ok(())
}

#[tokio::test]
async fn a_claude_plan_as_the_backup_waits_for_a_tap() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(backup("claude"))).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, Some(NextAfterLimit::Taps));
    assert_eq!(desk.go_on().await?, []);
    // Not even a Host that got this wrong starts it.
    let wrong = ToGoOn {
        phase: worker.phase.clone(),
        task,
        generation: 1,
        choice: desk.chosen().await?.unwrap().number,
        step: Step::Backup,
        own: "codex".into(),
        account: "claude".into(),
        asks: Asks::NOTHING,
        known: KnownAs::default(),
        at: 0,
        waits: false,
        paused: false,
        away: false,
    };
    let refused = desk.go_on_as(&wrong, BOTH).await?;
    assert_eq!(refused, Err(Refusal::Outdated));
    Ok(())
}

#[tokio::test]
async fn only_what_the_rules_allow_can_be_chosen() -> Result<()> {
    let desk = desk().await?;
    let denied = Tapped::Refused(Refusal::Handoff(Blocked::Denied));
    let nameless = step(Step::Lighter, "codex", &Asks::NOTHING);
    let elsewhere = step(Step::Reset, "google", &Asks::NOTHING);
    let itself = step(Step::Backup, "codex", &Asks::NOTHING);
    // The page says that the same model goes on.
    let small = model(SMALL);
    let another = NewLimitChoice {
        asks: &small,
        ..reset()
    };
    for new in [backup("codex-2"), nameless, elsewhere, itself, another] {
        assert_eq!(desk.choose(Some(new)).await?, denied, "{new:?}");
    }
    let nobody = desk.choose(Some(backup("nobody"))).await?;
    assert_eq!(nobody, Tapped::Refused(Refusal::Missing));
    let onto = step(Step::Reset, "claude", &Asks::NOTHING);
    let none = StartsShown::default();
    let claude = (desk.store).choose_at_limit(tap(), "claude", none, Some(onto));
    assert_eq!(claude.await?, denied);
    // An old page, and a tap whose answer was lost.
    done(desk.choose(Some(reset())).await?);
    let late = desk
        .store
        .choose_at_limit(tap(), "codex", none, None)
        .await?;
    assert_eq!(late, Tapped::Refused(Refusal::Outdated));
    let number = desk.chosen().await?.unwrap().number;
    let shown = StartsShown {
        number,
        holds: true,
    };
    let again = named("again");
    let twice = async || {
        desk.store
            .choose_at_limit(again, "codex", shown, None)
            .await
    };
    done(twice().await?);
    assert_eq!(twice().await?, Tapped::Repeat("codex".into()));
    let ended = desk.chosen().await?.unwrap().ended;
    assert_eq!(ended, Some(Over::TakenBack));
    // The pair that an old page has never comes back.
    let old = (desk.store).choose_at_limit(tap(), "codex", shown, Some(reset()));
    assert_eq!(old.await?, Tapped::Refused(Refusal::Outdated));
    Ok(())
}

/// A run that ended at the limit while this choice held, and what happened then.
async fn ends(new: NewLimitChoice<'_>, sql: &str) -> Result<Option<NextAfterLimit>> {
    let desk = desk().await?;
    done(desk.choose(Some(new)).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    assert!(desk.by_hand(sql).await? > 0, "{sql}");
    desk.time_goes_by().await?;
    let after = desk.next(&task).await?;
    let started = !desk.go_on().await?.is_empty();
    assert_eq!(
        started,
        matches!(after, Some(NextAfterLimit::GoesOn(_))),
        "{sql}"
    );
    // What the owner undoes later does not bring it back.
    desk.by_hand(
        "UPDATE accounts SET balanced=1, budget='no_limit', by_use=NULL, kind='codex'
        WHERE id='codex'",
    )
    .await?;
    if !started {
        assert_eq!(desk.go_on().await?, [], "{sql}");
    }
    Ok(after)
}

#[tokio::test]
async fn whatever_changes_about_an_account_ends_the_choice() -> Result<()> {
    for id in ["codex", "google"] {
        for (set, why) in [
            ("budget='not_set'", Over::Budget),
            ("balanced=0", Over::AsksFirst),
            ("kind='claude'", Over::Account),
            // An account that is paid by use now, or that was changed.
            ("kind='codex', by_use='mark'", Over::Account),
        ] {
            let sql = format!("UPDATE accounts SET {set} WHERE id='{id}'");
            assert_eq!(ends(backup("google"), &sql).await?, over(why), "{sql}");
        }
        let same = format!("UPDATE accounts SET name='Mine', balanced=1 WHERE id='{id}'");
        assert!(matches!(
            ends(backup("google"), &same).await?,
            Some(NextAfterLimit::GoesOn(_))
        ));
    }
    let other = "UPDATE accounts SET budget='not_set', balanced=0 WHERE id='claude'";
    assert!(matches!(
        ends(reset(), other).await?,
        Some(NextAfterLimit::GoesOn(_))
    ));
    Ok(())
}

#[tokio::test]
async fn it_is_for_the_person_who_was_signed_in() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let one = desk.ready("One").await?;
    let worker = desk.starts_as(&one, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    desk.time_goes_by().await?;
    let found = desk.store.to_go_on("home").await?.remove(0);
    let ask = Err(Refusal::Handoff(Blocked::AskOwner));
    let kim = |own: bool| KnownAs {
        own: own.then_some("kim").or(BOTH.own),
        onto: Some("kim"),
    };
    assert_eq!(desk.go_on_as(&found, kim(true)).await?, ask);
    assert_eq!(desk.next(&one).await?, over(Over::Person));
    assert_eq!(desk.go_on().await?, [], "also once they are back");

    // Each of the two counts, also for a tool that says it only if it is asked.
    let known = [
        kim(false),
        KnownAs {
            own: Some("kim"),
            ..BOTH
        },
        KnownAs { own: None, ..BOTH },
        KnownAs { onto: None, ..BOTH },
    ];
    for now in known {
        done(desk.choose(Some(backup("google"))).await?);
        let task = desk.ready("One").await?;
        let worker = desk.starts_as(&task, "drew").await?;
        desk.hits(&worker, desk.soon().await?).await?;
        let mut found = desk.store.to_go_on("home").await?;
        let found = found.pop().unwrap();
        assert_eq!(found.known.as_deref(), BOTH);
        assert_eq!(desk.go_on_as(&found, now).await?, ask, "{now:?}");
        assert_eq!(desk.next(&task).await?, over(Over::Person), "{now:?}");
        desk.time_goes_by().await?;
    }

    // So does a run for them, and one whose tool says it only when it is asked.
    for (account, asked) in [
        ("codex", false),
        ("google", false),
        ("codex", true),
        ("google", true),
    ] {
        for (who, holds) in [("drew", true), ("kim", false)] {
            done(desk.choose(Some(backup("google"))).await?);
            let task = desk.ready("One").await?;
            let worker = done(desk.start(&task, 0).await?).worker;
            let sql = format!("UPDATE runs SET account='{account}' WHERE ending IS NULL");
            desk.by_hand(&sql).await?;
            match asked {
                true => desk.store.runs_known_as(&worker, who, true).await?,
                false => desk.store.runs_for(&worker, who).await?,
            }
            let ended = desk.chosen().await?.unwrap().ended;
            let expected = (!holds).then_some(Over::Person);
            assert_eq!(ended, expected, "{account} {who} {asked}");
            desk.store
                .end_run(&worker, Ending::Stopped, "", None)
                .await?;
        }
    }

    // A run for somebody else ends it too, and has no choice of its own.
    done(desk.choose(Some(reset())).await?);
    let two = desk.ready("Two").await?;
    let worker = desk.starts_as(&two, "kim").await?;
    assert_eq!(desk.chosen().await?.unwrap().ended, Some(Over::Person));
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&two).await?, None);

    // Nor if the owner signed in again as themselves meanwhile, and chose then.
    let three = desk.ready("Three").await?;
    let worker = desk.starts_as(&three, "kim").await?;
    done(desk.choose(Some(reset())).await?);
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&three).await?, None);
    assert_eq!(desk.chosen().await?.unwrap().ended, None);
    Ok(())
}

/// The page asks about work on tasks. Whoever stopped a run wants no next one.
#[tokio::test]
async fn a_thread_and_a_run_that_the_owner_stopped_ask() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let thread = (desk.store).start_thread(tap(), "Why?", None, "empty", order());
    let (_, handed) = done(thread.await?);
    desk.store.runs_for(&handed.worker, "drew").await?;
    desk.hits(&handed.worker, desk.soon().await?).await?;

    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    done(
        (desk.store)
            .stop(tap(), &worker.phase, worker.generation)
            .await?,
    );
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, None);
    let count = "SELECT count(*) FROM after_limits";
    let follow: i64 = sqlx::query_scalar(count).fetch_one(&desk.raw).await?;
    assert_eq!(follow, 0);

    // A page of the task waits for the limit of the thread too, and hears of it also once it is over.
    let long = (desk.store).start_thread(tap(), "And now?", None, "empty", order());
    let (_, long) = done(long.await?);
    let until = desk.soon().await? + 9000;
    desk.hits(&long.worker, until).await?;
    assert!(desk.store.moments_after_limits("home", until - 1).await? == [(until, task.clone())]);
    desk.time_goes_by().await?;
    desk.time_goes_by().await?;
    let (then, all) = (until - 14_400, desk.store.moments_after_limits("home", 0));
    assert!(all.await?.contains(&(then, task)));
    Ok(())
}

/// Orchard can tell a run to end right after it reached the limit. Then nothing follows by itself.
#[tokio::test]
async fn a_run_that_was_told_to_end_at_its_limit_asks() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    let limit = ReachedLimit {
        until: desk.soon().await?,
        end: desk.store.at_the_end(&worker).await?,
    };
    assert!(limit.end.choice.is_some(), "it held then");
    let (store, stopped) = (&desk.store, Ending::Stopped);
    let ended = store.end_run_for(&worker, stopped, None, "", Some(limit));
    assert!(ended.await?);
    assert_eq!(desk.next(&task).await?, None);
    let count = "SELECT count(*) FROM after_limits";
    let follow: i64 = sqlx::query_scalar(count).fetch_one(&desk.raw).await?;
    assert_eq!(follow, 0);
    Ok(())
}

#[tokio::test]
async fn a_model_that_is_gone_ends_the_choice() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    let one = desk.store.to_go_on("home").await?.remove(0);
    (desk.store)
        .limit_choice_is_over(one.choice, Over::Model)
        .await?;
    assert_eq!(desk.next(&task).await?, over(Over::Model));
    assert_eq!(desk.go_on_as(&one, BOTH).await?, Err(Refusal::Outdated));
    Ok(())
}

#[tokio::test]
async fn ask_me_instead_is_for_one_run_only() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let (one, two) = (desk.ready("One").await?, desk.ready("Two").await?);
    let soon = desk.soon().await?;
    let first = desk.starts_as(&one, "drew").await?;
    let second = desk.starts_as(&two, "drew").await?;
    desk.hits(&first, soon).await?;
    desk.hits(&second, soon).await?;
    let ask = async |generation| {
        let phase = &first.phase;
        desk.store.ask_after_limit(tap(), phase, generation).await
    };
    let outdated = Tapped::Refused(Refusal::Outdated);
    assert_eq!(ask(2).await?, outdated);
    done(ask(1).await?);
    assert_eq!(ask(1).await?, outdated, "nothing is left to take back");
    assert_eq!(desk.next(&one).await?, asks(WhyAsks::Wanted));
    desk.time_goes_by().await?;
    let started = desk.go_on().await?;
    assert_eq!(
        (started.len(), &started[0].worker.phase),
        (1, &second.phase)
    );
    let late = desk.store.ask_after_limit(tap(), &second.phase, 1).await?;
    assert_eq!(late, outdated, "it went on already");
    Ok(())
}

#[tokio::test]
async fn it_does_not_go_on_with_work_that_changed_or_was_taken_over() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let changed = desk.ready("One").await?;
    let taken = desk.ready("Two").await?;
    let soon = desk.soon().await?;
    for task in [&changed, &taken] {
        let worker = desk.starts_as(task, "drew").await?;
        desk.hits(&worker, soon).await?;
    }
    desk.time_goes_by().await?;
    let ready = desk.store.to_go_on("home").await?;
    let one = ready.into_iter().find(|one| one.task == changed).unwrap();
    desk.drop(&changed).await?;
    let late = desk.store.ask_after_limit(tap(), &one.phase, 1).await?;
    assert_eq!(late, Tapped::Refused(Refusal::Dropped));
    let refused = desk.go_on_as(&one, BOTH).await?;
    assert_eq!(refused, Err(Refusal::Outdated));
    desk.take_up(&changed).await?;
    assert_eq!(desk.next(&changed).await?, asks(WhyAsks::Changed));
    // The owner did not wait.
    done(desk.start(&taken, 0).await?);
    assert_eq!(desk.next(&taken).await?, None);
    desk.time_goes_by().await?;
    assert_eq!(desk.go_on().await?, []);
    assert_eq!(desk.phases(&taken).await?[0].2, 2);
    Ok(())
}

/// "Verify is back. Nothing has started."
#[tokio::test]
async fn it_does_not_go_on_with_a_phase_that_the_owner_went_on_without() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let task = desk.ready("One").await?;
    desk.by_hand("UPDATE phases SET read_only=1 WHERE position>1")
        .await?;
    desk.accept(&task, 0).await?;
    let worker = done(desk.start(&task, 1).await?).worker;
    desk.store.runs_for(&worker, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    desk.time_goes_by().await?;
    let ready = desk.store.to_go_on("home").await?;
    assert_eq!(ready.len(), 1);
    let rest = only_line(&desk.store, &task).await?.rest.unwrap();
    done(desk.store.leave_out(tap(), &task, &rest).await?);
    let left = only_line(&desk.store, &task).await?.left_out;
    let left = left.unwrap().id;
    let back = desk.store.bring_back(tap(), &task, &left);
    done(back.await?);
    assert_eq!(desk.go_on().await?, []);
    let late = desk.go_on_as(&ready[0], BOTH).await?;
    assert_eq!(late, Err(Refusal::Outdated));
    let view = desk.store.task("home", &task).await?.unwrap();
    let after = view.summary.phases[1].after_limit.clone();
    assert_eq!(
        after.map(|after| after.next),
        asks(WhyAsks::Changed),
        "it asks the owner"
    );
    // So the page of a setting that keeps starts for a person does not name it either.
    let kept = (desk.store).always_needs_person(tap(), NeedsAt::Space, Action::Start);
    let number = done(kept.await?);
    let then = desk.store.goes_on_then("home", number).await?.unwrap();
    assert_eq!(then.shown(), []);
    Ok(())
}

/// The page showed what goes on, and that was another plan or another design.
#[tokio::test]
async fn a_new_plan_or_a_design_that_waits_asks_first() -> Result<()> {
    for sql in [
        "INSERT INTO plans(space,task,version) SELECT space,id,1 FROM tasks WHERE true
            ON CONFLICT DO UPDATE SET version=version+1",
        "INSERT INTO revisions(space,task,number,text,author)
            SELECT space,task,max(number)+1,'Another','lead' FROM revisions GROUP BY space,task",
    ] {
        let after = ends(lighter(), sql).await?;
        assert_eq!(after, asks(WhyAsks::Changed), "{sql}");
    }
    Ok(())
}

#[tokio::test]
async fn a_worker_that_may_still_run_holds_the_next_one_back() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.by_hand("UPDATE workers SET own_logins=1").await?;
    let soon = Some(desk.soon().await?);
    let end = desk.store.end_run(&worker, Ending::Failed, "Limit", soon);
    end.await?;
    let one = desk.store.to_go_on("home").await?.remove(0);
    let refused = desk.go_on_as(&one, BOTH).await?;
    assert_eq!(refused, Err(Refusal::Handoff(Blocked::NotStopped)));
    // That used nothing up.
    desk.store.confirm_stopped(&worker).await?;
    assert_eq!(desk.go_on().await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_paused_project_waits_and_names_what_goes_on_then() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    let paused = (desk.store).pause(tap(), &desk.project, 0, Running::MayFinish);
    done(paused.await?);
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.go_on().await?, []);
    let then = (desk.store)
        .goes_on_after_pause("home", &desk.project)
        .await?;
    assert_eq!((then.len(), &then[0].phase), (1, &worker.phase));
    let refused = desk.go_on_as(&then[0], BOTH).await?;
    assert_eq!(refused, Err(Refusal::Handoff(Blocked::Paused)));
    let number = desk.sees(&task).await?.number;
    let page = desk
        .store
        .after_pause("home", &desk.project, number, &[], 0)
        .await?;
    assert!(matches!(
        page.starts.get(&worker.phase),
        Some((_, orchard_store::StartAfterPause::Limit))
    ));
    done(desk.store.go_on(tap(), &desk.project, number, &[]).await?);
    assert_eq!(desk.go_on().await?.len(), 1);
    assert_eq!(desk.phases(&task).await?[0].1, Status::Working);
    Ok(())
}

/// The owner keeps every start for a person. What else is in the way does not matter, because it can pass
/// after that ended, and then nobody would name this.
#[tokio::test]
async fn where_a_start_needs_a_person_it_rests_and_is_named() -> Result<()> {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Too {
        Nothing,
        Reset,
        Pause,
        Archive,
    }
    for (too, chosen) in [
        (Too::Nothing, false),
        (Too::Nothing, true),
        (Too::Reset, false),
        (Too::Reset, true),
        (Too::Pause, false),
        (Too::Pause, true),
        (Too::Archive, false),
        (Too::Archive, true),
    ] {
        let how = format!("{too:?}, chosen {chosen}");
        let desk = desk().await?;
        let new = if too == Too::Reset {
            reset()
        } else {
            lighter()
        };
        done(desk.choose(Some(new)).await?);
        let task = desk.ready("One").await?;
        let worker = desk.starts_as(&task, BOTH.own.unwrap()).await?;
        desk.hits(&worker, desk.soon().await?).await?;
        let found = desk.store.to_go_on("home").await?;
        let kept = (desk.store).always_needs_person(tap(), NeedsAt::Space, Action::Start);
        let number = done(kept.await?);
        assert_eq!(desk.next(&task).await?, Some(NextAfterLimit::Taps), "{how}");
        assert_eq!(desk.go_on().await?, []);
        // One that looked a moment ago.
        for one in &found {
            let refused = desk.go_on_as(one, BOTH).await?;
            assert_eq!(refused, Err(Refusal::Handoff(Blocked::NeedsPerson)));
        }
        match too {
            Too::Nothing | Too::Reset => {}
            Too::Pause => {
                let paused = (desk.store).pause(tap(), &desk.project, 0, Running::MayFinish);
                done(paused.await?);
            }
            Too::Archive => desk.goes_to_the_archive().await?,
        }
        let pauses = matches!(too, Too::Pause | Too::Archive);
        if pauses {
            let names = desk.store.goes_on_after_pause("home", &desk.project);
            assert_eq!(names.await?, [], "that pause is not all");
        }

        let then = desk.store.goes_on_then("home", number).await?.unwrap();
        let [one] = &then.limited[..] else {
            panic!("{how}: {then:?}")
        };
        assert_eq!((one.paused, one.waits), (pauses, too == Too::Reset));
        let shown = then.shown();
        let lets = if chosen { &shown[..] } else { &[] };
        let end = async |shown: &[_], lets: &[_]| {
            (desk.store)
                .needs_no_person(tap(), NeedsAt::Space, number, (shown, lets))
                .await
        };
        assert_eq!(end(&[], &[]).await?, Tapped::Refused(Refusal::Outdated));
        done(end(&shown, lets).await?);
        if too == Too::Archive {
            desk.comes_back().await?;
        }
        if pauses {
            let pause = desk.sees(&task).await?.number;
            done(desk.store.go_on(tap(), &desk.project, pause, &[]).await?);
        }
        if too == Too::Reset {
            desk.time_goes_by().await?;
        }
        assert_eq!(desk.go_on().await?.len(), usize::from(chosen), "{how}");
        if !chosen {
            assert_eq!(desk.next(&task).await?, asks(WhyAsks::Wanted), "{how}");
        }
    }
    Ok(())
}

/// It is no way around the list that names what would go on.
#[tokio::test]
async fn a_task_that_leaves_what_held_it_does_not_go_on_after_its_limit() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let aim = Aim {
        name: "Install in one step",
        goal: "One command.",
        reached_when: "Somebody did that.",
        wanted_by: None,
    };
    let made = desk.store.create_initiative(tap(), &desk.project, aim);
    let strict = done(made.await?);
    let at = NeedsAt::Initiative(&strict);
    done((desk.store.always_needs_person(tap(), at, Action::Start)).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, BOTH.own.unwrap()).await?;
    desk.hits(&worker, desk.soon().await?).await?;
    let to = async |was, to| desk.store.move_task(tap(), &task, was, to).await;
    done(to(None, Some(&*strict)).await?);
    assert_eq!(desk.go_on().await?, []);
    done(to(Some(&*strict), None).await?);
    assert_eq!(desk.next(&task).await?, asks(WhyAsks::Wanted));
    assert_eq!(desk.go_on().await?, []);
    Ok(())
}

/// Preparing it can take hours. What the owner tapped for begins all the same.
#[tokio::test]
async fn a_run_that_did_not_begin_yet_asks_again() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let task = desk.ready("One").await?;
    let tapped = desk.starts_as(&task, BOTH.own.unwrap()).await?;
    let keeps = async || {
        (desk.store)
            .always_needs_person(tap(), NeedsAt::Space, Action::Start)
            .await
    };
    let first = done(keeps().await?);
    assert_eq!(desk.store.start_is_kept(&tapped).await?, None);
    let ended = (desk.store).needs_no_person(tap(), NeedsAt::Space, first, (&[], &[]));
    done(ended.await?);
    desk.hits(&tapped, desk.soon().await?).await?;
    let by_itself = desk.go_on().await?.remove(0).worker;
    assert_eq!(desk.store.start_is_kept(&by_itself).await?, None);
    let second = done(keeps().await?);
    let kept = desk.store.start_is_kept(&by_itself).await?;
    assert_eq!(kept.map(|one| one.number), Some(second));
    Ok(())
}

#[tokio::test]
async fn a_budget_that_ran_out_starts_nothing_and_ends_nothing() -> Result<()> {
    let desk = desk().await?;
    // The second one goes on elsewhere, but the owner's yes is about both.
    for new in [lighter(), backup("google")] {
        done(desk.choose(Some(new)).await?);
        let task = desk.ready("One").await?;
        let worker = desk.starts_as(&task, "drew").await?;
        desk.hits(&worker, desk.soon().await?).await?;
        desk.by_hand("UPDATE accounts SET budget='spent' WHERE id='codex'")
            .await?;
        let one = desk.store.to_go_on("home").await?.pop().unwrap();
        let refused = desk.go_on_as(&one, BOTH).await?;
        assert_eq!(refused, Err(Refusal::Handoff(Blocked::Denied)), "{new:?}");
        assert_eq!(desk.next(&task).await?, Some(NOW));
        desk.by_hand("UPDATE accounts SET budget='no_limit' WHERE id='codex'")
            .await?;
        desk.time_goes_by().await?;
        assert_eq!(desk.go_on().await?.len(), 1);
    }
    Ok(())
}

/// It is off at first, and whatever the owner chose stays when the account changes.
#[tokio::test]
async fn the_rest_that_the_owner_keeps_is_theirs_alone() -> Result<()> {
    let desk = Desk::open().await?;
    desk.with_more_accounts().await?;
    let kept = async || -> Result<Vec<Option<u8>>> {
        let all = desk.store.accounts("home").await?;
        let ids = ["codex", "google"];
        let one = |id| all.iter().find(|one| one.id == id).unwrap().keeps;
        Ok(ids.map(one).into())
    };
    assert_eq!(kept().await?, [None, None]);
    let again = tap();
    let keeps = |tap, keeps, was| desk.store.set_keeps(tap, "codex", keeps, was);
    done(keeps(again, Some(20), None).await?);
    assert_eq!(kept().await?, [Some(20), None], "only this one");
    done(keeps(tap(), Some(30), Some(20)).await?);
    // The first tap arrives twice, and an old page knows nothing of the second one.
    let twice = keeps(again, Some(20), None).await?;
    assert!(matches!(twice, Tapped::Repeat(_)));
    let old = keeps(tap(), None, Some(20)).await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    let nobody = desk.store.set_keeps(tap(), "nobody", Some(20), None);
    assert_eq!(nobody.await?, Tapped::Refused(Refusal::Missing));
    assert_eq!(kept().await?, [Some(30), None]);
    // It permits nothing, so nothing that ends a consent ends it.
    desk.choose(Some(reset())).await?;
    desk.by_hand("UPDATE accounts SET budget='not_set', balanced=0")
        .await?;
    assert_eq!(kept().await?, [Some(30), None]);
    done(keeps(tap(), None, Some(30)).await?);
    assert_eq!(kept().await?, [None, None]);
    Ok(())
}

/// Number 69 had no such column. The rest of the account stays as it was.
#[tokio::test]
async fn an_account_from_before_keeps_nothing() -> Result<()> {
    let mut desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    done(desk.store.set_keeps(tap(), "codex", Some(20), None).await?);
    let known = async |desk: &Desk| -> Result<_> {
        let all = desk.store.accounts("home").await?;
        Ok(all.into_iter().find(|one| one.id == "codex").unwrap())
    };
    let mut before = known(&desk).await?;
    assert_eq!(before.keeps.take(), Some(20));
    let holds = before.at_limit.as_ref().map(|one| one.ended);
    assert_eq!(holds, Some(None), "the choice holds");
    // One of its own knows the tables as they are now.
    let mut own = (SqliteConnectOptions::new().filename(&desk.file))
        .connect()
        .await?;
    let older = "ALTER TABLE accounts DROP COLUMN keeps; PRAGMA user_version = 69;";
    sqlx::raw_sql(older).execute(&mut own).await?;
    own.close().await?;
    desk.restart().await?;
    assert_eq!(known(&desk).await?, before);
    done(desk.store.set_keeps(tap(), "codex", Some(30), None).await?);
    assert_eq!(known(&desk).await?.keeps, Some(30));
    Ok(())
}

async fn news_arrives(desk: &Desk, worker: &Worker) -> Result<()> {
    use orchard_store::{Waiting, WaitsFor};
    use outside::Letter;
    let store = &desk.store;
    let letter = outside::followed(store, "home", &worker.phase, &Letter::default()).await?;
    let on = [WaitsFor {
        artifact: letter.artifact.clone(),
        reading: 1,
        events: vec!["signed".into()],
    }];
    let saving = Saving {
        after: 0,
        files: "base",
        note: "",
        handled: &[],
    };
    assert_eq!(
        store.wait_for(worker, saving, &on, 7, 1).await?,
        Waiting::Began
    );
    assert!(store.confirm_stopped(worker).await?);
    let signed = Letter {
        signed: true,
        ..Letter::default()
    };
    assert_eq!(
        outside::see(store, "home", &letter.artifact, 2, &signed).await?,
        1
    );
    store
        .end_waits("home", &["letter".into()].into(), &|| 60_000)
        .await?;
    Ok(())
}

async fn owner_answers(desk: &Desk, worker: &Worker, order: Order<'_>) -> Result<()> {
    use orchard_store::{Choice, GoesOn, PauseShown};
    let question = desk.asks(worker).await?;
    let choice = Choice {
        request: &question,
        version: 1,
        publication: 1,
        wording: 1,
        response: None,
        note: "There.",
    };
    let on = GoesOn {
        account: order.account,
        asks: order.asks,
        plan: 0,
        newest: 1,
        pause: PauseShown::default(),
        without: None,
        starts_from: &desk.starts_from().await?,
    };
    let receiver = Receiver {
        generation: worker.generation,
        ..Receiver::default()
    };
    done(
        desk.store
            .answer_and_go_on(tap(), &[choice], receiver, on)
            .await?,
    );
    Ok(())
}

async fn at_the_backup(news: bool, manual: bool) -> Result<()> {
    let mut desk = desk().await?;
    done(desk.choose(Some(backup("google"))).await?);
    done(
        desk.store
            .choose_at_limit(
                tap(),
                "google",
                StartsShown::default(),
                Some(backup("codex")),
            )
            .await?,
    );
    let task = desk.ready("One").await?;
    let first = desk.starts_as(&task, "drew").await?;
    desk.hits(&first, desk.soon().await?).await?;
    let second = desk.go_on().await?.remove(0).worker;
    let mut there = Order {
        account: "google",
        ..order()
    };
    there.policy.route = AccountKind::Antigravity.route();
    if news {
        news_arrives(&desk, &second).await?;
    } else {
        owner_answers(&desk, &second, there).await?;
    }
    let next = if manual {
        done(desk.start_on(&task, 0, "google", &Asks::NOTHING).await?)
    } else if news {
        desk.store
            .continue_awaited(&second, there, Some("drew"))
            .await?
            .unwrap()
    } else {
        desk.store
            .start_approved("home", &second.phase, "base", there, Some("drew"))
            .await?
            .unwrap()
    };
    desk.store.runs_for(&next.worker, "drew").await?;
    desk.time_goes_by().await?;
    desk.hits(&next.worker, desk.soon().await?).await?;
    if manual {
        assert_eq!(desk.next(&task).await?, Some(NOW));
        sqlx::raw_sql("ALTER TABLE after_limits DROP COLUMN continued; PRAGMA user_version=75;")
            .execute(&desk.raw)
            .await?;
        desk.restart().await?;
        assert_eq!(desk.next(&task).await?, Some(NOW));
        return Ok(());
    }
    assert_eq!(desk.next(&task).await?, rule(Rule::Stepped));
    assert_eq!(desk.go_on().await?, []);
    // An older Host left the return to the first account ready to start.
    // The first builds with person settings and log readers also predated the switch history.
    for version in [75, 77, 78, 79, 80, 81, 82] {
        sqlx::raw_sql(&format!(
            "UPDATE after_limits SET asks=NULL,
            choice=(SELECT number FROM limit_choices WHERE account='google') WHERE generation=3;
            ALTER TABLE after_limits DROP COLUMN continued;
            DROP TABLE plan_limits;
            PRAGMA user_version={version};"
        ))
        .execute(&desk.raw)
        .await?;
        desk.restart().await?;
        assert_eq!(
            desk.next(&task).await?,
            rule(Rule::Stepped),
            "data {version}"
        );
        assert_eq!(desk.go_on().await?, []);
    }

    let again = done(desk.start_on(&task, 0, "google", &Asks::NOTHING).await?).worker;
    desk.store.runs_for(&again, "drew").await?;
    desk.hits(&again, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, Some(NOW));
    Ok(())
}

#[tokio::test]
async fn news_does_not_let_it_step_aside_again() -> Result<()> {
    at_the_backup(true, false).await
}

#[tokio::test]
async fn an_answer_does_not_let_it_step_aside_again() -> Result<()> {
    at_the_backup(false, false).await
}

#[tokio::test]
async fn a_manual_start_before_news_or_an_answer_can_start_work_is_a_new_beginning() -> Result<()> {
    for news in [true, false] {
        at_the_backup(news, true).await?;
    }
    Ok(())
}

async fn approve_after(
    desk: &Desk,
    task: &str,
    worker: &Worker,
    start: Order<'_>,
    who: &str,
) -> Result<()> {
    use orchard_store::{Approve, ByItself};
    let starts = ByItself {
        agents: &[],
        account: start.account,
        phases: &[(worker.phase.clone(), worker.generation)],
        policy: start.policy,
        signed_in: Some(who),
        before: StartsShown::default(),
        asks: &Asks::NOTHING,
        pause: desk.sees(task).await?,
        keep: false,
        starts_from: &desk.starts_from().await?,
        tries: 0,
        checks_accept: None,
        request_checks: false,
    };
    let shown = Approve {
        changes: orchard_store::ChangesShown::default(),
        revision: 1,
        newest: 1,
        publication: 1,
        accepted: 0,
        plan: desk.plan(task).await?.version,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        review: None,
        starts: Some(starts),
        drafts: None,
        optional: &[],
        rollouts: &[],
    };
    done(desk.store.approve(tap(), task, shown).await?);
    Ok(())
}

#[tokio::test]
async fn an_approved_start_after_news_is_a_new_beginning() -> Result<()> {
    for account in ["codex", "google"] {
        let mut desk = desk().await?;
        done(desk.choose(Some(backup("google"))).await?);
        done(
            desk.store
                .choose_at_limit(
                    tap(),
                    "google",
                    StartsShown::default(),
                    Some(backup("codex")),
                )
                .await?,
        );
        let task = desk.ready("One").await?;
        let first = desk.starts_as(&task, "drew").await?;
        desk.hits(&first, desk.soon().await?).await?;
        let second = desk.go_on().await?.remove(0).worker;
        news_arrives(&desk, &second).await?;
        desk.time_goes_by().await?;
        let mut start = Order {
            account,
            publication: 2,
            ..order()
        };
        if account == "google" {
            start.policy.route = AccountKind::Antigravity.route();
        }
        approve_after(&desk, &task, &second, start, "drew").await?;
        let next = desk
            .store
            .start_approved("home", &second.phase, "base", start, Some("drew"))
            .await?
            .unwrap();
        desk.store.runs_for(&next.worker, "drew").await?;
        desk.hits(&next.worker, desk.soon().await?).await?;
        assert_eq!(desk.next(&task).await?, Some(NOW));
        if account == "codex" {
            sqlx::raw_sql(
                "ALTER TABLE after_limits DROP COLUMN continued; PRAGMA user_version=75;",
            )
            .execute(&desk.raw)
            .await?;
            desk.restart().await?;
            assert_eq!(desk.next(&task).await?, Some(NOW));
        }
    }
    Ok(())
}

async fn approve_one(desk: &Desk, order: Order<'_>, who: &str) -> Result<String> {
    let task = desk.ready("Waiting").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let plan = desk.plan(&task).await?;
    let shown = orchard_store::StartsByItself {
        starts: orchard_store::ByItself {
            agents: &[],
            checks_accept: None,
            request_checks: false,
            account: order.account,
            phases: &[(phase.clone(), 0)],
            policy: order.policy,
            signed_in: Some(who),
            before: plan.starts_shown,
            asks: order.asks,
            pause: desk.sees(&task).await?,
            keep: false,
            starts_from: &desk.starts_from().await?,
            tries: 0,
        },
        publication: 1,
        newest: 1,
        plan: plan.version,
    };
    done(desk.store.start_by_itself(tap(), &task, shown).await?);
    Ok(phase)
}

#[tokio::test]
async fn another_organization_neither_inherits_nor_clears_the_limit() -> Result<()> {
    let mut desk = desk().await?;
    let mut plan = Order {
        account: "claude",
        ..order()
    };
    plan.policy.route = AccountKind::Claude.route();
    let manual = async |who: &str| -> Result<Handed> {
        let task = desk.ready("By hand").await?;
        let phase = desk.phases(&task).await?.remove(0).0;
        let run = done(
            desk.store
                .start(tap(), &phase, "base", &[], &[], plan)
                .await?,
        );
        desk.store.runs_for(&run.worker, who).await?;
        Ok(run)
    };
    let hit = manual("personal").await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    assert!(held_for(&desk, Some("personal")).await?);
    assert!(!held_for(&desk, Some("team")).await?);
    assert!(held_for(&desk, None).await?);
    let team = approve_one(&desk, plan, "team").await?;
    let inherited = desk.store.to_start("home").await?.remove(0);
    assert_eq!(inherited.phase, team);
    desk.minutes_go_by(1).await?;
    let retry = manual("team").await?;
    desk.finish(&retry).await?;
    desk.restart().await?;
    let own = approve_one(&desk, plan, "personal").await?;
    assert!(
        listed(&desk, "claude", &own).await?,
        "the approval still waits for its own plan"
    );
    let started = desk
        .store
        .start_approved("home", &own, "base", plan, Some("personal"))
        .await?;
    assert_eq!((inherited.limited, started.is_ok()), (false, false));
    let task = desk.ready("Recovered").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let recovery = done(
        desk.store
            .start(tap(), &phase, "base", &[], &[], plan)
            .await?,
    );
    desk.store.runs_for(&recovery.worker, "personal").await?;
    desk.finish(&recovery).await?;
    assert!(!held_for(&desk, Some("personal")).await?);
    Ok(())
}

#[tokio::test]
async fn a_manual_lighter_run_does_not_release_the_original_model() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(lighter())).await?);
    let who = BOTH.own.unwrap();
    let heavy = Order {
        asks: &model("heavy"),
        ..order()
    };
    let phase = approve_one(&desk, heavy, who).await?;
    let hit = desk
        .store
        .start_approved("home", &phase, "base", heavy, Some(who))
        .await?
        .unwrap();
    desk.store.runs_for(&hit.worker, who).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    let fallback = desk.go_on().await?.remove(0);
    desk.finish(&fallback).await?;
    let waiting = approve_one(&desk, heavy, who).await?;
    assert!(desk.store.to_start("home").await?.remove(0).limited);
    desk.minutes_go_by(1).await?;
    let task = desk.ready("Try anyway").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let light = Order {
        asks: &model(SMALL),
        ..order()
    };
    let run = done(
        desk.store
            .start(tap(), &phase, "base", &[], &[], light)
            .await?,
    );
    desk.store.runs_for(&run.worker, who).await?;
    desk.finish(&run).await?;
    let start = desk
        .store
        .start_approved("home", &waiting, "base", heavy, Some(who))
        .await?;
    assert_eq!(start, Err(Refusal::Handoff(Blocked::Denied)));
    let task = desk.ready("Try the original model").await?;
    let retry = done(desk.start_on(&task, 0, "codex", heavy.asks).await?);
    desk.store.runs_for(&retry.worker, who).await?;
    desk.finish(&retry).await?;
    assert!(
        desk.store
            .start_approved("home", &waiting, "base", heavy, Some(who))
            .await?
            .is_ok()
    );
    Ok(())
}

async fn held_for(desk: &Desk, who: Option<&str>) -> Result<bool> {
    let all = desk
        .store
        .accounts_for("home", |_| who.map(str::to_owned))
        .await?;
    Ok(all
        .into_iter()
        .find(|a| a.id == "claude")
        .unwrap()
        .limit
        .is_some())
}

#[tokio::test]
async fn an_older_plan_limit_without_an_identity_waits_for_its_reset() -> Result<()> {
    let mut desk = desk().await?;
    sqlx::raw_sql(
        "ALTER TABLE plan_limits DROP COLUMN signed_in;
        INSERT INTO plan_limits(space,account,at,until_at,guessed,lighter)
        VALUES ('home','claude',datetime('now','-1 minute'),unixepoch()+1800,0,0);
        PRAGMA user_version=83;",
    )
    .execute(&desk.raw)
    .await?;
    desk.restart().await?;
    assert!(held_for(&desk, Some("team")).await?);
    let mut plan = Order {
        account: "claude",
        ..order()
    };
    plan.policy.route = AccountKind::Claude.route();
    let task = desk.ready("Retry").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let run = done(
        desk.store
            .start(tap(), &phase, "base", &[], &[], plan)
            .await?,
    );
    desk.store.runs_for(&run.worker, "team").await?;
    desk.finish(&run).await?;
    assert!(held_for(&desk, Some("team")).await?);
    desk.by_hand("UPDATE plan_limits SET until_at=unixepoch()-1")
        .await?;
    assert!(!held_for(&desk, Some("team")).await?);
    Ok(())
}

async fn manual_run(desk: &Desk, plan: Order<'_>) -> Result<Handed> {
    let task = desk.ready("Try anyway").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let run = done(
        desk.store
            .start(tap(), &phase, "base", &[], &[], plan)
            .await?,
    );
    desk.store.runs_for(&run.worker, "team").await?;
    Ok(run)
}

#[tokio::test]
async fn waiting_names_only_what_the_limit_holds_and_until_when() -> Result<()> {
    use orchard_store::WaitingFor::Until;

    let mut wrong = vec![];
    for (case, offset) in [
        ("approval", Some(0)),
        ("news", Some(0)),
        ("approval needs a person", None),
        ("news needs a person", None),
        ("paused", None),
        ("waits for another task", None),
        ("archived", None),
        ("dropped", None),
        ("finished", None),
        ("another person", None),
        ("longer limit", Some(900)),
        ("last minute", Some(60)),
        ("goes on now", None),
        ("B stuck", None),
        ("B needs a person", None),
        ("B paused", None),
        ("B runs", None),
        ("B at its limit", Some(900)),
        ("both at their limits", Some(900)),
    ] {
        let desk = desk().await?;
        let goes_on = matches!(case, "last minute" | "goes on now");
        if goes_on {
            done(desk.choose(Some(reset())).await?);
        }
        let who = if goes_on { "drew" } else { "team" };
        let target = if case.starts_with("approval") {
            Some(approve_one(&desk, order(), who).await?)
        } else if case.starts_with("news") {
            let run = manual_run(&desk, order()).await?;
            news_arrives(&desk, &run.worker).await?;
            Some(run.worker.phase)
        } else {
            None
        };
        let task = desk.ready("Alarms").await?;
        let worker = desk.starts_as(&task, who).await?;
        let phase = target.unwrap_or(worker.phase.clone());
        let until = desk.soon().await?;
        desk.hits(&worker, until).await?;
        let until = match case {
            "last minute" | "goes on now" => {
                let ago = if case == "last minute" { 5 } else { 120 };
                let at = desk.soon().await? - 1800 - ago;
                desk.by_hand(&format!(
                    "UPDATE runs SET limited_until={at},
                    ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 hour')"
                ))
                .await?;
                at
            }
            "longer limit" => {
                let other = manual_run(&desk, order()).await?;
                desk.hits(&other.worker, until + 900).await?;
                until
            }
            _ => until,
        };
        let moved = case.starts_with("B ") || case == "both at their limits";
        if moved {
            let start = Order {
                account: "codex-2",
                publication: 2,
                ..order()
            };
            approve_after(&desk, &task, &worker, start, who).await?;
            match case {
                "B stuck" => {
                    desk.by_hand("UPDATE accounts SET budget='spent' WHERE id='codex-2'")
                        .await?;
                }
                "B runs" => {
                    let on = desk
                        .store
                        .start_approved("home", &phase, "base", start, Some(who))
                        .await?
                        .unwrap();
                    desk.store.runs_for(&on.worker, who).await?;
                }
                "B at its limit" | "both at their limits" => {
                    if case == "B at its limit" {
                        desk.time_goes_by().await?;
                    }
                    let other = manual_run(
                        &desk,
                        Order {
                            account: "codex-2",
                            ..order()
                        },
                    )
                    .await?;
                    desk.hits(&other.worker, until + 900).await?;
                }
                _ => {}
            }
        }
        match case {
            "approval needs a person" | "news needs a person" | "B needs a person" => {
                done(
                    desk.store
                        .always_needs_person(tap(), NeedsAt::Space, Action::Start)
                        .await?,
                );
            }
            "waits for another task" => {
                let other = desk.ready("Bells").await?;
                done(desk.set(&task, None, &[on(&other)]).await?.unwrap());
                let phases = desk.phases(&task).await?;
                assert!(matches!(phases[0].1, Status::Blocked(_)));
            }
            "paused" | "B paused" | "archived" => {
                desk.by_hand(
                    "INSERT INTO pauses(space,project,at,by)
                    SELECT space,id,1,'Kim' FROM projects",
                )
                .await?;
                if case == "archived" {
                    desk.by_hand("INSERT INTO pause_words(pause,space,task,goes_on)
                        SELECT p.number,t.space,t.id,1 FROM pauses p JOIN tasks t ON t.project=p.project").await?;
                    desk.by_hand("INSERT INTO archives(pause) SELECT number FROM pauses")
                        .await?;
                }
            }
            "dropped" => {
                desk.drop(&task).await?;
            }
            "finished" => {
                desk.by_hand("UPDATE plans SET done=1").await?;
            }
            _ => {}
        }
        let current = if case == "another person" { "Kim" } else { who };
        let (_, waits) = desk
            .store
            .accounts_with_waits("home", |_| Some(current.into()), |_| None)
            .await?;
        if case == "waits for another task" {
            let view = desk.store.task("home", &task).await?.unwrap();
            assert_eq!(waits.ask(&view.summary.phases[0]), None);
        }
        if moved {
            let view = desk.store.task("home", &task).await?.unwrap();
            let now = &view.summary.phases[0];
            assert_eq!(waits.ask(now), None, "{case}");
            assert_eq!(waits.held_start(now), offset.map(|_| "codex-2"), "{case}");
        }
        let found: Vec<_> = waits
            .by_account
            .iter()
            .flat_map(|(account, rows)| {
                rows.iter()
                    .filter(|row| row.phase == phase)
                    .map(move |row| (account.clone(), row.why.clone()))
            })
            .collect();
        let account = if moved { "codex-2" } else { "codex" };
        let expected: Vec<_> = offset
            .into_iter()
            .map(|delta| (account.to_owned(), Until(until + delta)))
            .collect();
        if found != expected {
            wrong.push((case, found, expected));
        }
    }
    assert!(wrong.is_empty(), "case, listed, expected: {wrong:?}");
    Ok(())
}

async fn listed(desk: &Desk, account: &str, phase: &str) -> Result<bool> {
    let (_, waits) = desk
        .store
        .accounts_with_waits("home", |_| Some("team".into()), |_| None)
        .await?;
    Ok(waits
        .by_account
        .get(account)
        .is_some_and(|rows| rows.iter().any(|row| row.phase == phase)))
}

async fn check_approval(desk: &Desk, plan: Order<'_>, held: bool) -> Result<()> {
    let phase = approve_one(desk, plan, "team").await?;
    check_shown(desk, plan, phase, held).await
}

async fn check_shown(desk: &Desk, plan: Order<'_>, phase: String, held: bool) -> Result<()> {
    let ready = desk
        .store
        .to_start("home")
        .await?
        .into_iter()
        .find(|one| one.phase == phase)
        .unwrap();
    let shown = listed(desk, plan.account, &phase).await?;
    let start = desk
        .store
        .start_approved("home", &phase, "base", plan, Some("team"))
        .await?;
    assert_eq!(
        (shown, ready.limited, start.is_ok()),
        (held, held, !held),
        "{:?}",
        plan.asks
    );
    if held {
        assert_eq!(start, Err(Refusal::Handoff(Blocked::Denied)));
    } else {
        stops(desk, &start.unwrap().worker).await?;
    }
    Ok(())
}

#[tokio::test]
async fn waiting_and_start_agree_when_the_tools_own_choice_works_again() -> Result<()> {
    let large_order = Order {
        asks: &model("large"),
        ..order()
    };
    let small_order = Order {
        asks: &model(SMALL),
        ..order()
    };
    for before in [Some(true), Some(false), None] {
        for after in [Some("large"), Some(SMALL), None] {
            let mut desk = desk().await?;
            let phase = approve_one(&desk, order(), "team").await?;
            let large_phase = approve_one(&desk, large_order, "team").await?;
            let small_phase = approve_one(&desk, small_order, "team").await?;
            let hit = manual_run(&desk, order()).await?;
            match before {
                Some(true) => answered(&desk, &hit, "large").await?,
                Some(false) => large(&desk, &hit.worker).await?,
                None => {}
            }
            desk.hits(&hit.worker, desk.soon().await?).await?;
            desk.restart().await?;
            for waiting in [&phase, &large_phase, &small_phase] {
                assert!(listed(&desk, "codex", waiting).await?);
            }
            desk.minutes_go_by(1).await?;
            let retry = manual_run(&desk, order()).await?;
            if let Some(name) = after {
                answered(&desk, &retry, name).await?;
            }
            desk.finish(&retry).await?;
            desk.restart().await?;
            if after == Some("large") {
                assert!(!is_limited(&desk).await?);
            }
            check_shown(&desk, order(), phase, false).await?;
            check_shown(&desk, large_order, large_phase, after != Some("large")).await?;
            check_shown(&desk, small_order, small_phase, after != Some(SMALL)).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_claude_default_waits_after_a_manual_success_on_another_model() -> Result<()> {
    let desk = desk().await?;
    let mut plan = Order {
        account: "claude",
        ..order()
    };
    plan.policy.route = AccountKind::Claude.route();
    let hit = manual_run(&desk, plan).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    let light = Order {
        asks: &model(SMALL),
        ..plan
    };
    let success = manual_run(&desk, light).await?;
    desk.finish(&success).await?;
    assert!(held_for(&desk, Some("team")).await?);
    check_approval(&desk, plan, true).await?;
    check_approval(&desk, light, false).await
}

#[tokio::test]
async fn only_the_model_that_worked_can_start_before_the_reset() -> Result<()> {
    let mut desk = desk().await?;
    let heavy = Order {
        asks: &model("heavy"),
        ..order()
    };
    let hit = manual_run(&desk, heavy).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    let light = Order {
        asks: &model(SMALL),
        ..order()
    };
    check_approval(&desk, light, true).await?;
    let success = manual_run(&desk, light).await?;
    desk.finish(&success).await?;
    desk.restart().await?;
    check_approval(&desk, light, false).await?;
    check_approval(&desk, heavy, true).await?;
    check_approval(&desk, order(), true).await?;
    let original = manual_run(&desk, heavy).await?;
    desk.finish(&original).await?;
    check_approval(&desk, heavy, false).await?;
    check_approval(
        &desk,
        Order {
            asks: &model("untested"),
            ..order()
        },
        true,
    )
    .await
}

#[tokio::test]
async fn the_default_can_prove_a_named_model_only_when_it_answers() -> Result<()> {
    let desk = desk().await?;
    let heavy = Order {
        asks: &model("heavy"),
        ..order()
    };
    let hit = manual_run(&desk, heavy).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    for answered in [false, true] {
        let success = manual_run(&desk, order()).await?;
        let named = Named {
            model: "heavy".into(),
            answered,
        };
        assert!(desk.store.name_model(&success.worker, &named).await?);
        desk.finish(&success).await?;
        check_approval(&desk, heavy, !answered).await?;
        assert_eq!(is_limited(&desk).await?, !answered);
    }
    Ok(())
}

#[tokio::test]
async fn a_named_default_that_works_again_releases_the_original_order() -> Result<()> {
    let desk = desk().await?;
    let hit = manual_run(&desk, order()).await?;
    large(&desk, &hit.worker).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    a_different_model_works(&desk).await?;
    check_approval(&desk, order(), true).await?;
    let large = Order {
        asks: &model("large"),
        ..order()
    };
    let success = manual_run(&desk, large).await?;
    desk.finish(&success).await?;
    check_approval(&desk, order(), false).await?;
    check_approval(&desk, large, false).await?;
    check_approval(
        &desk,
        Order {
            asks: &model(SMALL),
            ..order()
        },
        true,
    )
    .await
}

#[tokio::test]
async fn a_new_hit_without_a_time_ends_the_proof_for_that_model() -> Result<()> {
    let desk = desk().await?;
    let hit = manual_run(&desk, order()).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    let light = Order {
        asks: &model(SMALL),
        ..order()
    };
    let success = manual_run(&desk, light).await?;
    desk.finish(&success).await?;
    check_approval(&desk, light, false).await?;
    let again = manual_run(&desk, light).await?;
    desk.hits(&again.worker, NO_RESET).await?;
    check_approval(&desk, light, true).await?;
    desk.minutes_go_by(40).await?;
    check_approval(&desk, light, false).await
}

async fn answered(desk: &Desk, run: &Handed, name: &str) -> Result<()> {
    let name = Named {
        model: name.into(),
        answered: true,
    };
    assert!(desk.store.name_model(&run.worker, &name).await?);
    Ok(())
}

#[tokio::test]
async fn a_substitute_does_not_prove_the_model_requested() -> Result<()> {
    let desk = desk().await?;
    let heavy = Order {
        asks: &model("heavy"),
        ..order()
    };
    let hit = manual_run(&desk, heavy).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    let retry = manual_run(&desk, heavy).await?;
    answered(&desk, &retry, SMALL).await?;
    desk.finish(&retry).await?;
    check_approval(&desk, heavy, true).await?;
    assert!(is_limited(&desk).await?);
    check_approval(
        &desk,
        Order {
            asks: &model(SMALL),
            ..order()
        },
        false,
    )
    .await
}

#[tokio::test]
async fn each_model_that_answered_before_a_hit_must_work_again() -> Result<()> {
    let desk = desk().await?;
    let heavy = Order {
        asks: &model("heavy"),
        ..order()
    };
    let hit = manual_run(&desk, heavy).await?;
    answered(&desk, &hit, SMALL).await?;
    answered(&desk, &hit, "heavy").await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    let light = Order {
        asks: &model(SMALL),
        ..order()
    };
    let retry = manual_run(&desk, light).await?;
    desk.finish(&retry).await?;
    check_approval(&desk, light, false).await?;
    check_approval(&desk, heavy, true).await?;
    assert!(is_limited(&desk).await?);
    let retry = manual_run(&desk, heavy).await?;
    desk.finish(&retry).await?;
    assert!(!is_limited(&desk).await?);
    check_approval(&desk, heavy, false).await
}

#[tokio::test]
async fn an_interrupt_on_a_model_that_worked_can_go_on() -> Result<()> {
    let desk = desk().await?;
    let hit = manual_run(&desk, order()).await?;
    desk.hits(&hit.worker, desk.soon().await?).await?;
    desk.minutes_go_by(1).await?;
    let light = Order {
        asks: &model(SMALL),
        ..order()
    };
    let retry = manual_run(&desk, light).await?;
    desk.finish(&retry).await?;
    let work = manual_run(&desk, light).await?;
    interrupted(&desk, &work.worker, "team").await?;
    Ok(())
}

async fn heavy_recovers(desk: &Desk, account: &str) -> Result<()> {
    let heavy = model("heavy");
    let run = async |name: &str| -> Result<Handed> {
        let task = desk.ready(name).await?;
        let run = done(desk.start_on(&task, 0, account, &heavy).await?);
        desk.store.runs_for(&run.worker, "drew").await?;
        Ok(run)
    };
    let hit = run("Limit").await?;
    desk.hits(&hit.worker, desk.soon().await? + 7200).await?;
    desk.minutes_go_by(1).await?;
    let retry = run("Try again").await?;
    desk.finish(&retry).await?;
    Ok(())
}

#[tokio::test]
async fn news_waits_for_its_own_model_to_work() -> Result<()> {
    let desk = desk().await?;
    let run = manual_run(&desk, order()).await?;
    news_arrives(&desk, &run.worker).await?;
    assert_eq!(desk.store.to_continue("home").await?.len(), 1);
    heavy_recovers(&desk, "codex").await?;
    assert!(listed(&desk, "codex", &run.worker.phase).await?);
    let ready = desk.store.to_continue("home").await?;
    let start = desk
        .store
        .continue_awaited(&run.worker, order(), Some("team"))
        .await?;
    assert_eq!(
        (ready.len(), start),
        (0, Err(Refusal::Handoff(Blocked::Denied)))
    );
    let retry = manual_run(&desk, order()).await?;
    desk.finish(&retry).await?;
    assert!(!listed(&desk, "codex", &run.worker.phase).await?);
    assert_eq!(desk.store.to_continue("home").await?.len(), 1);
    assert!(
        desk.store
            .continue_awaited(&run.worker, order(), Some("team"))
            .await?
            .is_ok()
    );
    Ok(())
}

#[tokio::test]
async fn the_first_reset_waits_for_a_later_hold_on_its_model() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let task = desk.ready("At the first limit").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    heavy_recovers(&desk, "codex").await?;
    desk.minutes_go_by(40).await?;
    let ready = desk.store.to_go_on("home").await?;
    assert!(!ready.iter().any(|one| one.task == task));
    let retry = done(desk.start(&desk.ready("Retry").await?, 0).await?);
    desk.store.runs_for(&retry.worker, "drew").await?;
    desk.finish(&retry).await?;
    assert!(
        desk.store
            .to_go_on("home")
            .await?
            .iter()
            .any(|one| one.task == task)
    );
    Ok(())
}

#[tokio::test]
async fn a_backup_waits_for_its_own_model() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(backup("google"))).await?);
    heavy_recovers(&desk, "google").await?;
    let task = desk.ready("Uses backup").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    assert_eq!(desk.next(&task).await?, rule(Rule::NextIsLimited));
    Ok(())
}

#[tokio::test]
async fn a_lead_waits_for_its_own_model() -> Result<()> {
    let desk = desk().await?;
    done(
        desk.store
            .set_lead(tap(), &desk.project, Some("codex"), true, None, None)
            .await?,
    );
    heavy_recovers(&desk, "codex").await?;
    let task = desk.ready("Question").await?;
    let run = done(desk.start_on(&task, 0, "codex", &model("heavy")).await?);
    let question = desk.asks(&run.worker).await?;
    let asked = desk.store.request("home", &question).await?.unwrap();
    assert!(!asked.with_lead);
    assert_eq!(
        asked.owner_because.as_deref(),
        Some(orchard_core::lead::Skip::AtLimit.words())
    );
    Ok(())
}

#[tokio::test]
async fn a_success_on_the_tools_own_choice_releases_that_choice_and_the_answering_model()
-> Result<()> {
    for before in [Some(true), None, Some(false)] {
        for after in [Some("large"), None, Some(SMALL)] {
            let desk = desk().await?;
            let hit = manual_run(&desk, order()).await?;
            if let Some(answered) = before {
                let named = Named {
                    model: "large".into(),
                    answered,
                };
                assert!(desk.store.name_model(&hit.worker, &named).await?);
            }
            desk.hits(&hit.worker, desk.soon().await?).await?;
            desk.minutes_go_by(1).await?;
            let retry = manual_run(&desk, order()).await?;
            if let Some(name) = after {
                answered(&desk, &retry, name).await?;
            }
            desk.finish(&retry).await?;

            let large_still_hit = before == Some(true) && after != Some("large");
            assert_eq!(
                is_limited(&desk).await?,
                large_still_hit,
                "{before:?} then {after:?}"
            );
            let work = manual_run(&desk, order()).await?;
            interrupted(&desk, &work.worker, "team").await?;
            check_approval(&desk, order(), false).await?;
            let large = Order {
                asks: &model("large"),
                ..order()
            };
            check_approval(&desk, large, after != Some("large")).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_named_success_releases_only_a_default_recorded_for_that_name() -> Result<()> {
    for known in [false, true] {
        let desk = desk().await?;
        let hit = manual_run(&desk, order()).await?;
        if known {
            large(&desk, &hit.worker).await?;
        }
        desk.hits(&hit.worker, desk.soon().await?).await?;
        desk.minutes_go_by(1).await?;
        let large = Order {
            asks: &model("large"),
            ..order()
        };
        let retry = manual_run(&desk, large).await?;
        answered(&desk, &retry, "large").await?;
        desk.finish(&retry).await?;
        assert_eq!(is_limited(&desk).await?, !known);
        check_approval(&desk, order(), !known).await?;
        check_approval(&desk, large, false).await?;
    }
    Ok(())
}

#[tokio::test]
async fn each_name_needs_its_own_success_for_approvals_and_interrupts() -> Result<()> {
    let big = Order {
        asks: &model("large"),
        ..order()
    };
    let small = Order {
        asks: &model(SMALL),
        ..order()
    };
    let choices = [order(), big, small];
    // The request, who answered, then which of the three choices worked.
    let successes = [
        (order(), Some("large"), [true, true, false]),
        (order(), Some(SMALL), [true, false, true]),
        (order(), None, [true, false, false]),
        (big, Some("large"), [false, true, false]),
        (big, Some(SMALL), [false, false, true]),
        (big, None, [false, true, false]),
        (small, Some("large"), [false, true, false]),
        (small, Some(SMALL), [false, false, true]),
        (small, None, [false, false, true]),
    ];
    for named in [false, true] {
        for recorded in [true, false] {
            for (later, answer, mut free) in successes {
                let desk = desk().await?;
                let hit = manual_run(&desk, if named { big } else { order() }).await?;
                if recorded {
                    large(&desk, &hit.worker).await?;
                }
                desk.hits(&hit.worker, desk.soon().await?).await?;
                desk.minutes_go_by(1).await?;
                let retry = manual_run(&desk, later).await?;
                if let Some(name) = answer {
                    answered(&desk, &retry, name).await?;
                }
                desk.finish(&retry).await?;

                // The recorded default can prove the tool's choice, never the reverse.
                if !named && recorded && free[1] {
                    free[0] = true;
                }
                let case = format!(
                    "named={named}, recorded={recorded}, {:?} then {answer:?}",
                    later.asks
                );
                assert_eq!(
                    is_limited(&desk).await?,
                    !free[usize::from(named)],
                    "{case}"
                );
                for (plan, works) in choices.into_iter().zip(free) {
                    let work = manual_run(&desk, plan).await?;
                    if works {
                        let next = interrupted(&desk, &work.worker, "team").await?;
                        stops(&desk, &next.worker).await?;
                    } else {
                        talks(&desk, &work.worker, "team").await?;
                        assert_eq!(
                            told(&desk, &work.worker, "team").await?,
                            Refusal::AtLimit.into(),
                            "{case}, {:?}",
                            plan.asks
                        );
                        stops(&desk, &work.worker).await?;
                    }
                    check_approval(&desk, plan, !works).await?;
                }
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn one_answer_can_go_on_while_another_change_waits_for_its_account() -> Result<()> {
    let desk = desk().await?;
    let task = desk.ready("Alarms").await?;
    desk.another_change(&task).await?;
    let mut phases = Vec::new();
    for (position, account) in [(0, "codex"), (3, "codex-2")] {
        let worker = done(
            desk.start_on(&task, position, account, &Asks::NOTHING)
                .await?,
        )
        .worker;
        desk.store.runs_for(&worker, "drew").await?;
        owner_answers(&desk, &worker, Order { account, ..order() }).await?;
        phases.push(worker.phase);
    }
    let due = desk.store.to_start("home").await?;
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].phase, phases[0]);

    let other = desk.ready("Bells").await?;
    let worker = desk.starts_as(&other, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    let due = desk.store.to_start("home").await?;
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].phase, phases[1]);
    assert!(!due[0].limited);
    let on = Order {
        account: "codex-2",
        ..order()
    };
    let next = desk
        .store
        .start_approved("home", &phases[1], "base", on, Some("drew"))
        .await?
        .unwrap();
    assert!(desk.store.to_start("home").await?.is_empty());
    desk.store
        .end_run(&next.worker, Ending::Failed, "", None)
        .await?;
    desk.store.confirm_stopped(&next.worker).await?;
    let due = desk.store.to_start("home").await?;
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].phase, phases[0]);
    assert!(due[0].limited);
    Ok(())
}

#[tokio::test]
async fn a_reset_read_for_one_worker_says_nothing_about_its_replacement() -> Result<()> {
    let desk = desk().await?;
    let task = desk.ready("Alarms").await?;
    let first = desk.starts_as(&task, "team").await?;
    let until = desk.soon().await?;
    desk.hits(&first, until).await?;
    let (_, waits) = desk
        .store
        .accounts_with_waits("home", |_| Some("team".into()), |_| None)
        .await?;
    let then = desk.store.task("home", &task).await?.unwrap();
    assert_eq!(
        waits.ask(&then.summary.phases[0]),
        Some(orchard_store::AskAfterLimit::At(until))
    );

    let second = done(desk.start_on(&task, 0, "codex-2", &Asks::NOTHING).await?);
    assert_eq!(second.worker.phase, first.phase);
    assert_eq!(second.worker.generation, first.generation + 1);
    let now = desk.store.task("home", &task).await?.unwrap();
    assert_eq!(waits.ask(&now.summary.phases[0]), None);
    Ok(())
}

#[tokio::test]
async fn waiting_for_a_reset_keeps_the_chosen_sign_in() -> Result<()> {
    use orchard_store::SignIn;
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.hits(&worker, desk.soon().await?).await?;
    desk.time_goes_by().await?;
    let found = desk.store.to_go_on("home").await?.remove(0);
    desk.store
        .observed_person("home", "codex", SignIn::Out)
        .await?;
    assert!(desk.store.to_go_on("home").await?.is_empty());
    assert!(desk.go_on_as(&found, BOTH).await?.is_err());
    desk.store
        .observed_person("home", "codex", SignIn::In(Some("drew".into())))
        .await?;
    assert_eq!(desk.go_on().await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn waiting_for_a_reset_can_use_the_name_given_when_asked() -> Result<()> {
    use orchard_store::SignIn;
    for same in [true, false] {
        let desk = desk().await?;
        let mut choice = reset();
        choice.person = None;
        choice.onto_person = None;
        done(desk.choose(Some(choice)).await?);
        let task = desk.ready("One").await?;
        let worker = done(desk.start(&task, 0).await?).worker;
        large(&desk, &worker).await?;
        desk.hits(&worker, desk.soon().await?).await?;
        desk.time_goes_by().await?;
        let found = desk.store.to_go_on("home").await?.remove(0);
        desk.store
            .observed_person("home", "codex", SignIn::Out)
            .await?;
        assert!(desk.go_on_as(&found, BOTH).await?.is_err());
        desk.store
            .observed_person("home", "codex", SignIn::In(None))
            .await?;
        let again = desk.store.to_go_on("home").await?.remove(0);
        let known = if same {
            BOTH
        } else {
            KnownAs {
                own: Some("kim"),
                onto: Some("kim"),
            }
        };
        let result = desk.go_on_as(&again, known).await?;
        if same {
            assert_eq!(result.unwrap().worker.generation, 2);
        } else {
            assert_eq!(result, Err(Refusal::Handoff(Blocked::AskOwner)));
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_choice_says_what_is_known_about_the_sign_in() -> Result<()> {
    for earlier in [true, false] {
        let mut desk = desk().await?;
        let mut choice = reset();
        choice.person = None;
        choice.onto_person = None;
        choice.known = KnownAs::default();
        done(desk.choose(Some(choice)).await?);
        let expected = if earlier {
            sqlx::raw_sql(
                "ALTER TABLE runs DROP COLUMN sign_outs;
                 ALTER TABLE limit_choices DROP COLUMN sign_in_end;
                 PRAGMA user_version=105;",
            )
            .execute(&desk.raw)
            .await?;
            desk.restart().await?;
            "Orchard doesn't know who was signed in when you allowed this"
        } else {
            desk.store
                .observed_person("home", "codex", orchard_store::SignIn::Out)
                .await?;
            "an account in your choice signed out"
        };
        let ended = desk.chosen().await?.unwrap().ended.unwrap();
        assert_eq!(ended.words(), expected);
    }
    Ok(())
}

#[tokio::test]
async fn a_standing_choice_also_checks_the_name_on_the_run() -> Result<()> {
    let desk = desk().await?;
    done(desk.choose(Some(reset())).await?);
    let task = desk.ready("One").await?;
    let worker = desk.starts_as(&task, "drew").await?;
    desk.store.runs_known_as(&worker, "drew", true).await?;
    desk.hits(&worker, desk.soon().await?).await?;
    desk.time_goes_by().await?;
    for (name, expected) in [
        (Some("drew"), 1),
        (Some("kim"), 0),
        (None, 0),
        (Some("drew"), 1),
    ] {
        desk.store.observed_name("home", "codex", name).await?;
        assert_eq!(
            desk.store.to_go_on("home").await?.len(),
            expected,
            "{name:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn both_sign_ins_must_last_until_the_choice_is_saved() -> Result<()> {
    use orchard_store::SignIn;
    for account in ["codex", "google"] {
        let desk = desk().await?;
        let store = &desk.store;
        let accounts = ["codex", "google"];
        let request = tap();
        let choose = |tap| {
            store.choose_at_limit(tap, "codex", StartsShown::default(), Some(backup("google")))
        };
        let before = store.sign_ins("home", &accounts).await?;
        store.observed_person("home", account, SignIn::Out).await?;
        let out = store.sign_ins("home", &accounts).await?;
        let refused = Tapped::Refused(Refusal::SignedOut);
        assert_eq!(choose(request.checking(&out)).await?, refused);
        store
            .observed_person("home", account, SignIn::In(None))
            .await?;
        assert_eq!(choose(request.checking(&before)).await?, refused);
        assert!(desk.chosen().await?.is_none());
        let again = store.sign_ins("home", &accounts).await?;
        store.observed_person("home", "claude", SignIn::Out).await?;
        done(choose(request.checking(&again)).await?);
        store.observed_person("home", account, SignIn::Out).await?;
        assert!(matches!(
            choose(request.checking(&again)).await?,
            Tapped::Repeat(_)
        ));
    }
    Ok(())
}

/// A run waits for its reset in a paused project, and its account is signed out for a while.
#[tokio::test]
async fn resume_names_a_limit_wait_even_while_the_account_is_signed_out() -> Result<()> {
    use orchard_store::SignIn;
    for out in [false, true] {
        let desk = desk().await?;
        done(desk.choose(Some(reset())).await?);
        let task = desk.ready("One").await?;
        let worker = desk.starts_as(&task, "drew").await?;
        done(
            (desk.store)
                .pause(tap(), &desk.project, 0, Running::MayFinish)
                .await?,
        );
        desk.hits(&worker, desk.soon().await?).await?;
        desk.time_goes_by().await?;
        if out {
            desk.store
                .observed_person("home", "codex", SignIn::Out)
                .await?;
        }
        let listed = desk
            .store
            .goes_on_after_pause("home", &desk.project)
            .await?
            .len();
        let page = desk
            .store
            .after_pause("home", &desk.project, 1, &[], 0)
            .await?;
        done(desk.store.go_on(tap(), &desk.project, 1, &[]).await?);
        let before = desk.go_on().await?.len();
        if out {
            desk.store
                .observed_person("home", "codex", SignIn::In(Some("drew".into())))
                .await?;
        }
        let after = desk.go_on().await?.len();
        assert_eq!(
            (listed, before, after),
            if out { (0, 0, 1) } else { (1, 1, 0) }
        );
        assert_eq!(page.starts.len(), 1);
        assert!(
            matches!(page.starts.get(&worker.phase), Some((id, orchard_store::StartAfterPause::Limit)) if id == &task)
        );
    }
    Ok(())
}
