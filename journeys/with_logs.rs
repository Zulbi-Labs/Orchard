// Guards leaves, rights, tap, data: logs go only to a provider that the owner allowed, and a flag goes up only after a clear word or a yes
//! An agent reads a log before each further step. It can only hold the flag back, whatever becomes of it.
//! The agent and the log are stand-ins.

use orchard_core::{AccountKind, Budget, RunFor, rollout::Says};
use orchard_store::{
    Agent, Asks, Ending, Fetched, LogReader, MayStart, Reach, ReadingView, Role, Worker,
};

use super::*;

const LOG: &str = "logs: shop.log, at most 4 reads, ask me after 2 hours\n";

/// Whom the owner chose, and who reads now.
pub struct Reading {
    at: orchard_core::effective::Where,
    known_as: Option<&'static str>,
    artifact: String,
    agent: Agent,
    /// Why nobody can read the log.
    why_not: Option<&'static str>,
    pub reads: Option<Worker>,
}

impl Reading {
    pub fn chosen(&self) -> LogReader<'_> {
        LogReader {
            known_as: self.known_as,
            artifact: &self.artifact,
            agent: &self.agent,
        }
    }

    pub fn fetched(&self, from: i64, until: i64) -> Fetched<'_> {
        let agent = MayStart {
            policy: order().policy,
            reach: Reach::HostOnly,
            base: "nothing",
        };
        Fetched {
            from,
            until,
            agent: self.why_not.map_or(Ok((agent, &self.at)), Err),
        }
    }
}

impl Menu {
    async fn with_logs() -> Result<Self> {
        let with = block(STEPS).replace("if a number", &format!("{LOG}if a number"));
        let mut menu = Self::designed(&design(&with)).await?;
        let store = &menu.desk.store;
        done(store.set_balanced(tap(), "codex", true, false).await?);
        let log = link(store, "home", linked("shop.log", &menu.task)).await?;
        menu.logs = Some(Reading {
            at: Default::default(),
            known_as: None,
            artifact: log.artifact,
            agent: Agent {
                account: "codex".into(),
                asks: Asks {
                    model: Some("small".into()),
                    effort: None,
                },
            },
            why_not: None,
            reads: None,
        });
        Ok(menu)
    }

    /// Its provider gets the words of the log, or not any more.
    async fn lets_go(&self, account: &str, yes: bool) -> Result<Tapped<()>> {
        let log = &self.logs.as_ref().unwrap().artifact;
        let (store, project) = (&self.desk.store, &self.desk.project);
        let of = (&**log, account);
        store
            .let_logs_go(tap(), project, of, yes, Some((&self.task, None)), self.now)
            .await
    }

    /// Ten of a hundred have it, and the time of that step is over.
    async fn reads() -> Result<Self> {
        Self::with_logs().await?.start_reading().await
    }

    async fn start_reading(mut self) -> Result<Self> {
        done(self.lets_go("codex", true).await?);
        done(self.approve(1, 1, 0, true).await?);
        self.merge().await?;
        self.runs = Contains::Yes;
        self.look_at_place().await?;
        assert_eq!(self.tick().await?, watching(0, DAY), "nobody had it before");
        assert_eq!(self.agents().await?, 0);
        assert_eq!(self.later(DAY).await?, Next::Stands(Why::LogsAreRead));
        assert_eq!(self.wrote, [10.0]);
        Ok(self)
    }

    fn reader(&self) -> &Worker {
        let reads = &self.logs.as_ref().unwrap().reads;
        reads.as_ref().expect("somebody reads")
    }

    async fn answers(&self, says: Says, words: &str) -> Result<bool> {
        let store = &self.desk.store;
        let kept = store
            .answer_logs(self.reader(), says, words, self.now)
            .await?;
        if kept {
            self.is_gone().await?;
        }
        Ok(kept)
    }

    /// Nothing of its run is left.
    async fn is_gone(&self) -> Result<()> {
        let store = &self.desk.store;
        assert!(store.confirm_stopped(self.reader()).await?);
        assert!(store.set_aside(self.reader(), None).await?);
        Ok(())
    }

    async fn ends_as(&self, ending: Ending, detail: &str) -> Result<()> {
        let store = &self.desk.store;
        assert!(store.end_run(self.reader(), ending, detail, None).await?);
        self.is_gone().await
    }

    async fn delete_after_reading(&mut self) -> Result<()> {
        done(self.taps(RolloutTap::Off).await?);
        self.tick().await?;
        self.is_archived().await?;
        done(self.deletes().await?);
        self.desk.restart().await
    }

    async fn agents(&self) -> Result<i64> {
        let all = "SELECT count(*) FROM runs";
        sqlx::query_scalar(all).fetch_one(&self.desk.raw).await
    }

    async fn last_reading(&self) -> Result<ReadingView> {
        let logs = self.view().await?.logs.expect("it has a log");
        Ok(logs.readings[0].clone())
    }

    /// Those whose process the Host has to end.
    async fn to_stop(&self) -> Result<Vec<Worker>> {
        self.desk.store.hand_up_overdue("home").await
    }
}

#[tokio::test]
async fn a_clear_word_before_each_step_lets_it_go_up() -> Result<()> {
    let mut menu = Menu::reads().await?;
    let id = menu.view().await?.id;
    let store = &menu.desk.store;
    let standing = store.standing(menu.reader()).await?.unwrap();
    assert_eq!(standing.is_for, RunFor::Logs { rollout: id });
    assert!(standing.read_only && standing.automatic);
    assert_eq!(standing.asks.model.as_deref(), Some("small"));
    let hash = "ab".repeat(32);
    assert!(store.admit(menu.reader(), &hash).await?);
    let admitted = store.admitted(&hash).await?;
    assert_eq!(admitted, Some((menu.reader().clone(), Role::Logs)));
    // Asking again starts nobody else, however often Orchard looks.
    assert_eq!(menu.later(60_000).await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, 1);

    assert!(menu.answers(Says::Clear, "Nothing new.").await?);
    assert_eq!(menu.tick().await?, watching(0, 2 * DAY));
    assert_eq!(menu.wrote, [10.0, 50.0]);
    assert!(
        !menu.answers(Says::Found, "Late.").await?,
        "it said one word"
    );
    assert_eq!(menu.last_reading().await?.words, "Nothing new.");
    assert_eq!(menu.to_stop().await?, [], "it ended by itself");

    // What it said was about the step before.
    assert_eq!(menu.later(2 * DAY).await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, 2);
    assert!(menu.answers(Says::Clear, "Still nothing.").await?);
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.now += DAY;
    menu.tick().await?;
    let ended = menu.view().await?;
    assert_eq!(ended.ended.unwrap().0, RolloutEnd::Done);
    assert_eq!(
        ended.logs.unwrap().used,
        2,
        "nobody reads after the last step"
    );
    Ok(())
}

/// What it read is old once the flag waited for something else.
#[tokio::test]
async fn a_clear_word_counts_for_an_hour() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::Clear, "Nothing new.").await?);
    assert_eq!(menu.later(HOUR + 1).await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, 2);
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn waiting_for_a_person_to_open_the_flag_starts_no_more_readers() -> Result<()> {
    let mut menu = Menu::reads().await?;
    let project = menu.desk.project.clone();
    let here = NeedsAt::Project(&project);
    let kept = menu
        .desk
        .store
        .always_needs_person(tap(), here, Action::Flag);
    let number = done(kept.await?);
    assert!(menu.answers(Says::Clear, "Nothing new.").await?);
    let asks = Next::Asks(Ask::NextStep(50.0));
    assert_eq!(menu.tick().await?, asks);
    let question = menu.asked().await?;
    for _ in 0..6 {
        assert_eq!(menu.later(HOUR + 1).await?, asks);
        assert_eq!(menu.agents().await?, 1);
    }
    assert_eq!(menu.asked().await?, question);
    let store = &menu.desk.store;
    let then = store.goes_on_then("home", number).await?.unwrap();
    let shown = then.shown();
    assert_eq!(then.flags[0].to, 50.0);
    done(
        store
            .needs_no_person(tap(), here, number, (&shown, &shown))
            .await?,
    );
    assert_eq!(menu.tick().await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, 2);
    assert_eq!(menu.wrote, [10.0]);
    assert!(menu.answers(Says::Clear, "Still clear.").await?);
    assert_eq!(menu.tick().await?, watching(0, 2 * DAY));
    assert_eq!(menu.wrote, [10.0, 50.0]);
    Ok(())
}

#[tokio::test]
async fn what_it_found_goes_up_only_with_a_yes() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::Found, "Prices are missing.").await?);
    let asks = Next::Asks(Ask::LogsFound(50.0));
    assert_eq!(menu.tick().await?, asks);
    assert_eq!(menu.later(3 * DAY).await?, asks, "and nobody else is asked");
    assert_eq!((menu.agents().await?, &*menu.wrote), (1, &[10.0][..]));
    done(menu.yes(&menu.asked().await?).await?);
    assert_eq!(menu.tick().await?, watching(0, 2 * DAY));
    assert_eq!(menu.wrote, [10.0, 50.0]);
    // The yes was for one step.
    assert_eq!(menu.later(2 * DAY).await?, Next::Stands(Why::LogsAreRead));
    Ok(())
}

/// The number went bad for a moment, so the time of the step began again. A later agent would read only
/// the logs from then on, and could say that nothing is in them.
#[tokio::test]
async fn what_it_found_waits_for_an_answer_also_when_the_time_begins_again() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::Found, "Prices are missing.").await?);
    let asks = Next::Asks(Ask::LogsFound(50.0));
    assert_eq!(menu.tick().await?, asks);
    let was_good = menu.worst;
    menu.worst = 0.15;
    let said = menu.later(60_000).await?;
    assert!(matches!(said, Next::Stands(Why::NotGood(_))), "{said:?}");
    menu.worst = was_good;
    assert_eq!(menu.later(60_000).await?, watching(60_000, DAY));
    let found = menu.view().await?.found;
    assert_eq!(found.as_deref(), Some("Prices are missing."));
    assert_eq!(menu.later(DAY).await?, asks);
    assert_eq!((menu.agents().await?, &*menu.wrote), (1, &[10.0][..]));

    done(menu.yes(&menu.asked().await?).await?);
    assert_eq!(menu.view().await?.found, None);
    assert_eq!(menu.tick().await?, watching(0, 2 * DAY));
    // The answer was about that step, so an agent reads before the next one.
    assert_eq!(menu.later(2 * DAY).await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, 2);
    Ok(())
}

/// The next design can name the same log or none. Neither answers what an agent found before.
#[tokio::test]
async fn another_design_does_not_answer_what_an_agent_found() -> Result<()> {
    for names_a_log in [true, false] {
        let mut menu = Menu::reads().await?;
        let old_page = menu.before().await?;
        assert!(menu.answers(Says::Found, "Prices are missing.").await?);
        menu.tick().await?;
        let logs = if names_a_log { LOG } else { "" };
        let next = block(STEPS).replace("if a number", &format!("{logs}if a number"));
        let next = design(&next).replace("# ", "# Another ");
        let store = &menu.desk.store;
        done(store.revise(tap(), &menu.task, &next, 1).await?);
        if !names_a_log {
            menu.logs = None;
        }
        let old = menu.approve_from(old_page.as_deref(), (2, 2, 1), true);
        assert_eq!(old.await?, Tapped::Refused(Refusal::Outdated));
        done(menu.approve(2, 2, 1, true).await?);

        assert_eq!(menu.tick().await?, watching(0, DAY));
        let asks = Next::Asks(Ask::LogsFound(50.0));
        assert_eq!(menu.later(DAY).await?, asks, "with a log: {names_a_log}");
        assert_eq!((menu.agents().await?, &*menu.wrote), (1, &[10.0][..]));
        done(menu.yes(&menu.asked().await?).await?);
        assert_eq!(menu.tick().await?, watching(0, 2 * DAY));
    }
    Ok(())
}

/// A schedule that ends at the same share is no answer either. If the owner gave the flag to more people
/// by hand after that, it is one.
#[tokio::test]
async fn a_schedule_that_ends_does_not_answer_what_an_agent_found() -> Result<()> {
    for by_hand in [false, true] {
        let mut menu = Menu::reads().await?;
        assert!(menu.answers(Says::Found, "Prices are missing.").await?);
        menu.tick().await?;
        menu.logs = None;
        let only_ten = block("10% for 24 hours").replace(
            "14 days after everyone has it",
            "stays, because only some need it",
        );
        let store = &menu.desk.store;
        done(
            store
                .revise(tap(), &menu.task, &design(&only_ten), 1)
                .await?,
        );
        done(menu.approve(2, 2, 1, true).await?);
        assert_eq!(menu.tick().await?, watching(0, DAY));
        menu.later(DAY).await?;
        let ended = menu.view().await?.ended;
        assert_eq!(ended.unwrap().0, RolloutEnd::Done);

        if by_hand {
            menu.by_hand(20.0);
        }
        let more = design(&block(OTHER_STEPS));
        let store = &menu.desk.store;
        done(store.revise(tap(), &menu.task, &more, 2).await?);
        done(menu.approve(3, 3, 2, true).await?);
        let found = menu.view().await?.found;
        if by_hand {
            assert_eq!(found, None);
            continue;
        }
        assert_eq!(found.as_deref(), Some("Prices are missing."));
        assert_eq!(menu.tick().await?, watching(0, DAY));
        assert_eq!(menu.later(DAY).await?, Next::Asks(Ask::LogsFound(20.0)));
        assert_eq!(menu.wrote, [10.0]);
    }
    Ok(())
}

#[tokio::test]
async fn allowing_an_unwatched_flag_again_does_not_restore_log_access() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::Found, "Prices are missing.").await?);
    menu.tick().await?;
    let schedule = menu.view().await?.schedule.text;
    menu.went_back().await?;
    done(menu.lets_go("codex", false).await?);
    menu.now += HOUR;
    menu.sees_who_has().await?;
    assert_eq!(menu.left_behind().await?, (1, true));
    let one = [(&*menu.flag, &*schedule)];
    let refused = lets(&menu, (1, 1), &one).await?;
    assert!(
        matches!(refused, Tapped::Refused(Refusal::Schedule(_))),
        "{refused:?}"
    );
    assert_eq!(menu.left_behind().await?, (1, true));
    done(menu.lets_go("codex", true).await?);
    done(lets(&menu, (1, 1), &one).await?);
    assert_eq!(menu.left_behind().await?, (0, false));
    assert_eq!(
        menu.view().await?.found.as_deref(),
        Some("Prices are missing.")
    );
    assert_eq!(menu.later(DAY).await?, Next::Asks(Ask::LogsFound(50.0)));
    assert_eq!(menu.agents().await?, 1);
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn taking_the_flag_over_answers_what_an_agent_found() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::Found, "Prices are missing.").await?);
    menu.tick().await?;
    done(menu.leaves().await?);
    menu.logs = None;
    menu.approves_other_steps().await?;
    assert_eq!(menu.view().await?.found, None);
    Ok(())
}

/// Whatever keeps the word away, nothing goes up, and the owner hears of it after the time of the design.
#[tokio::test]
async fn without_a_word_it_tries_again_and_then_asks() -> Result<()> {
    let mut menu = Menu::reads().await?;
    let asks_at = menu.now + 2 * HOUR;
    let nobody_knows = Next::Stands(Why::LogsUnknown(asks_at));
    assert!(menu.answers(Says::CannotTell, "It ends in a line.").await?);
    assert_eq!(menu.tick().await?, nobody_knows);
    assert_eq!(menu.agents().await?, 1, "not again at once");

    assert_eq!(menu.later(60_000).await?, Next::Stands(Why::LogsAreRead));
    menu.ends_as(Ending::Failed, "The connection failed.")
        .await?;
    assert_eq!(menu.tick().await?, nobody_knows);
    let last = menu.last_reading().await?;
    assert_eq!(
        (last.says, &*last.words),
        (Says::CannotTell, "The connection failed.")
    );

    // Nobody starts for a log that is not whole.
    menu.logs.as_mut().unwrap().why_not = Some("A part of the log is missing.");
    assert_eq!(menu.later(5 * 60_000).await?, nobody_knows);
    assert_eq!(menu.agents().await?, 2);
    let last = menu.last_reading().await?.words;
    assert_eq!(last, "A part of the log is missing.");

    menu.now = asks_at;
    let asks = Next::Asks(Ask::LogsUnknown(50.0));
    assert_eq!(menu.tick().await?, asks);
    assert_eq!(menu.wrote, [10.0]);
    done(menu.yes(&menu.asked().await?).await?);
    assert_eq!(menu.tick().await?, watching(0, 2 * DAY));
    Ok(())
}

#[tokio::test]
async fn it_starts_no_more_often_than_the_design_says() -> Result<()> {
    let mut menu = Menu::reads().await?;
    let asks_at = menu.now + 2 * HOUR;
    for used in 1..=4 {
        assert_eq!(menu.agents().await?, used);
        assert!(menu.answers(Says::CannotTell, "No idea.").await?);
        menu.later(20 * 60_000).await?;
    }
    assert_eq!(menu.agents().await?, 4);
    assert_eq!(menu.says().await?, Next::Stands(Why::LogsUnknown(asks_at)));
    menu.now = asks_at;
    assert_eq!(menu.tick().await?, Next::Asks(Ask::LogsUnknown(50.0)));
    done(menu.yes(&menu.asked().await?).await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    // None is left for the next step, so it waits and asks.
    menu.now += 2 * DAY;
    assert!(matches!(
        menu.tick().await?,
        Next::Stands(Why::LogsUnknown(_))
    ));
    assert_eq!(menu.agents().await?, 4);
    Ok(())
}

/// The answer of an agent that nobody waits for any more changes nothing, and the Host ends its process.
#[tokio::test]
async fn a_limit_that_is_crossed_meanwhile_turns_it_off_and_ends_the_reading() -> Result<()> {
    let mut menu = Menu::reads().await?;
    menu.worst = 0.4;
    menu.later(60_000).await?;
    assert_eq!(menu.wrote, [10.0, 0.0]);
    assert_eq!(menu.to_stop().await?, [menu.reader().clone()]);
    assert!(!menu.answers(Says::Clear, "Nothing new.").await?);
    assert_eq!(menu.tick().await?, Next::Asks(Ask::Again(10.0)));
    assert_eq!(menu.wrote, [10.0, 0.0]);
    Ok(())
}

#[tokio::test]
async fn a_reader_cannot_answer_after_the_owner_drops_the_task() -> Result<()> {
    let menu = Menu::reads().await?;
    done(menu.leaves().await?);
    let shown = Dropping {
        publication: 1,
        ..Default::default()
    };
    let store = &menu.desk.store;
    done(store.drop_task(tap(), &menu.task, shown).await?);
    assert!(!menu.answers(Says::Found, "Too late.").await?);
    assert_eq!(store.said_of_logs(menu.reader()).await?, None);
    assert_eq!(menu.view().await?.found, None);
    Ok(())
}

#[tokio::test]
async fn an_answer_after_its_time_does_not_count() -> Result<()> {
    let mut menu = Menu::reads().await?;
    let earlier = "UPDATE runs SET started_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-16 minutes')";
    sqlx::query(earlier).execute(&menu.desk.raw).await?;
    assert_eq!(menu.to_stop().await?, [menu.reader().clone()]);
    assert!(!menu.answers(Says::Clear, "Nothing new.").await?);
    menu.ends_as(Ending::Stopped, "Its time was up.").await?;
    assert!(matches!(
        menu.tick().await?,
        Next::Stands(Why::LogsUnknown(_))
    ));
    assert_eq!(menu.last_reading().await?.words, "Its time was up.");
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

/// The next one does not begin while something of the last one may still run.
#[tokio::test]
async fn only_one_reads_at_a_time() -> Result<()> {
    let mut menu = Menu::reads().await?;
    let store = &menu.desk.store;
    let ends = store.end_run(menu.reader(), Ending::Lost, "", None);
    assert!(ends.await?);
    menu.tick().await?;
    assert_eq!(
        menu.last_reading().await?.words,
        "It ended without an answer."
    );
    menu.later(60_000).await?;
    assert_eq!(menu.agents().await?, 1);
    let last = menu.last_reading().await?.words;
    assert!(last.contains("has not confirmed yet"), "{last}");
    menu.is_gone().await?;
    menu.later(5 * 60_000).await?;
    assert_eq!(menu.agents().await?, 2);
    Ok(())
}

#[tokio::test]
async fn whoever_is_cut_off_starts_one_agent() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::CannotTell, "No idea.").await?);
    menu.tick().await?;
    menu.now += 60_000;
    let mut cuts = Cuts::default();
    for _ in 0..Cuts::TRIES {
        // Each restart also needs a fresh deployment answer before a reader can start.
        menu.look_at_place().await?;
        let turn = menu.view().await?.turn;
        let flag = menu.look_at_flag().await?;
        let _ = cut_short(cuts.pauses, menu.decide_after(turn, flag, AtPlace::NotYet)).await;
        // A call that was cut short may still be committing. What is read after this is final.
        let writer = menu.desk.raw.begin_with("BEGIN IMMEDIATE").await?;
        writer.rollback().await?;
        menu.desk.restart().await?;
        let logs = menu.view().await?.logs.unwrap();
        assert_eq!(logs.used, menu.agents().await?, "each has its reading");
        if logs.used == 2 {
            break;
        }
        cuts.enough(false);
    }
    assert!(cuts.made > 0, "nothing was cut short");
    assert_eq!(menu.agents().await?, 2);
    // Whoever wrote it down is gone, so nobody launched it. Another one does not begin beside it.
    assert_eq!(menu.tick().await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, 2);
    Ok(())
}

#[tokio::test]
async fn of_two_hosts_one_starts_the_agent() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::CannotTell, "No idea.").await?);
    menu.tick().await?;
    menu.now += 60_000;
    let turn = menu.view().await?.turn;
    let flag = menu.look_at_flag().await?;
    let both = tokio::try_join!(
        menu.decide_after(turn, flag, AtPlace::NotYet),
        menu.decide_after(turn, flag, AtPlace::NotYet)
    )?;
    let reads = [&both.0, &both.1].map(|one| matches!(one, FlagMove::Reads(_)));
    assert_ne!(reads[0], reads[1], "{both:?}");
    assert_eq!(menu.agents().await?, 2);
    Ok(())
}

/// The time of the step can begin again while the Host reads the log.
#[tokio::test]
async fn logs_from_another_time_start_nobody() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::CannotTell, "No idea.").await?);
    menu.tick().await?;
    menu.now += 60_000;
    let turn = menu.view().await?.turn;
    let flag = menu.look_at_flag().await?;
    let logs = menu.logs.as_ref().unwrap();
    let hands = |logs| menu.decide_reading(turn, flag, AtPlace::NotYet, logs);
    let FlagMove::LookAtLogs(from) = hands(LogsHere::NotYet).await? else {
        panic!("it needs the log first")
    };
    let old = hands(LogsHere::Here(logs.fetched(from - 1, menu.now))).await?;
    assert_eq!(old, FlagMove::LookAtLogs(from));
    assert_eq!(menu.agents().await?, 1);
    for before in [None, Some("shop.log".into())] {
        let away = orchard_core::effective::Where {
            place: Some("away".into()),
            before,
        };
        let mut other = logs.fetched(from, menu.now);
        other.agent.as_mut().unwrap().1 = &away;
        assert_eq!(
            menu.decide_reading(turn, flag, AtPlace::NotYet, LogsHere::Here(other))
                .await?,
            FlagMove::LookAtLogs(from)
        );
        assert_eq!(menu.agents().await?, 1);
    }
    let right = hands(LogsHere::Here(logs.fetched(from, menu.now))).await?;
    assert!(matches!(right, FlagMove::Reads(_)), "{right:?}");
    Ok(())
}

/// Nobody chose for the owner who gets the words of strangers.
#[tokio::test]
async fn only_an_agent_that_the_owner_lets_read_may_begin() -> Result<()> {
    let mut menu = Menu::with_logs().await?;
    let no = |tapped| matches!(tapped, Tapped::Refused(Refusal::Schedule(_)));
    assert!(no(menu.approve(1, 1, 0, true).await?), "its provider");
    // A Claude plan needs a tap for each start, also with that yes.
    let store = &menu.desk.store;
    let claude = AccountKind::Claude;
    store
        .save_account("home", "claude", "Claude", claude)
        .await?;
    let budget = store.set_budget(tap(), "claude", Budget::NoLimit, Budget::NotSet);
    done(budget.await?);
    done(menu.lets_go("claude", true).await?);
    menu.logs.as_mut().unwrap().agent.account = "claude".into();
    assert!(no(menu.approve(1, 1, 0, true).await?), "it asks first");
    let log = menu.logs.as_ref().unwrap().artifact.clone();
    let project = &menu.desk.project;
    let all = menu.desk.store.may_read_logs("home", project, &log).await?;
    let all = all
        .iter()
        .map(|one| (&*one.account, one.starts_itself, one.gets_them));
    let all: Vec<_> = all.collect();
    assert_eq!(all, [("codex", true, false), ("claude", false, true)]);
    // Antigravity would keep the words of the log.
    let store = &menu.desk.store;
    let google = AccountKind::Antigravity;
    store
        .save_account("home", "google", "Google", google)
        .await?;
    let budget = store.set_budget(tap(), "google", Budget::NoLimit, Budget::NotSet);
    done(budget.await?);
    done(store.set_balanced(tap(), "google", true, false).await?);
    done(menu.lets_go("google", true).await?);
    menu.logs.as_mut().unwrap().agent.account = "google".into();
    assert!(no(menu.approve(1, 1, 0, true).await?), "it keeps them");

    menu.logs.as_mut().unwrap().agent.account = "codex".into();
    done(menu.lets_go("codex", true).await?);
    // Without somebody who reads, the design is not what the owner approves.
    let logs = menu.logs.take();
    let without = menu.approve(1, 1, 0, true).await?;
    assert_eq!(without, Tapped::Refused(Refusal::Outdated));
    menu.logs = logs;
    done(menu.approve(1, 1, 0, true).await?);
    Ok(())
}

#[tokio::test]
async fn the_owner_takes_back_who_gets_the_log() -> Result<()> {
    let mut menu = Menu::reads().await?;
    done(menu.lets_go("codex", false).await?);
    assert_eq!(menu.to_stop().await?, [menu.reader().clone()]);
    assert!(!menu.answers(Says::Clear, "Nothing new.").await?);
    menu.ends_as(Ending::Stopped, "").await?;
    menu.tick().await?;
    menu.later(60_000).await?;
    assert_eq!(menu.agents().await?, 1);
    let last = menu.last_reading().await?.words;
    assert!(last.contains("You took back"), "{last}");
    done(menu.lets_go("codex", true).await?);
    assert_eq!(
        menu.later(5 * 60_000).await?,
        Next::Stands(Why::LogsAreRead)
    );
    Ok(())
}

/// The account can have been set to "Ask me" since.
#[tokio::test]
async fn an_account_that_asks_first_now_starts_nobody() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::CannotTell, "No idea.").await?);
    menu.tick().await?;
    sqlx::query("UPDATE accounts SET balanced=0")
        .execute(&menu.desk.raw)
        .await?;
    menu.later(60_000).await?;
    assert_eq!(menu.agents().await?, 1);
    let last = menu.last_reading().await?.words;
    assert!(last.contains("may not start by itself"), "{last}");
    Ok(())
}

#[tokio::test]
async fn a_log_that_is_not_linked_any_more_holds_the_flag() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::Clear, "Nothing new.").await?);
    let log = menu.logs.as_ref().unwrap().artifact.clone();
    sqlx::query("UPDATE artifact_links SET ended=1 WHERE artifact=?")
        .bind(&log)
        .execute(&menu.desk.raw)
        .await?;
    let held = Next::Stands(Why::Hold(Hold::LinkEnded));
    assert_eq!(menu.tick().await?, held);
    assert_eq!(menu.wrote, [10.0]);
    Ok(())
}

#[tokio::test]
async fn deleting_a_reader_keeps_its_limit_and_reset_time() -> Result<()> {
    for guessed in [false, true] {
        let mut menu = Menu::reads().await?;
        let until = if guessed {
            orchard_store::NO_RESET
        } else {
            sqlx::query_scalar("SELECT unixepoch()+3600")
                .fetch_one(&menu.desk.raw)
                .await?
        };
        let desk = &mut menu.desk;
        let other = new_project(&desk.store).await?;
        let own = std::mem::replace(&mut desk.project, other);
        let task = desk.ready("Waiting").await?;
        done(desk.by_itself(&task, &[0]).await?);
        desk.project = own;
        let store = &menu.desk.store;
        assert!(
            store
                .end_run(menu.reader(), Ending::Failed, "Limit", Some(until))
                .await?
        );
        menu.is_gone().await?;
        let before = store.accounts("home").await?.remove(0).limit.unwrap();
        assert_eq!(before.guessed, guessed);
        if !guessed {
            assert_eq!(before.until_at, until);
        }
        assert!(store.to_start("home").await?.remove(0).limited);
        menu.delete_after_reading().await?;
        let store = &menu.desk.store;
        let after = store.accounts("home").await?.remove(0).limit.unwrap();
        assert_eq!((after.until_at, after.guessed), (before.until_at, guessed));
        assert!(store.to_start("home").await?.remove(0).limited);
        assert_eq!(menu.agents().await?, 0);
    }
    Ok(())
}

#[tokio::test]
async fn deleting_a_successful_reader_does_not_revive_another_projects_limit() -> Result<()> {
    let mut menu = Menu::with_logs().await?;
    menu.logs.as_mut().unwrap().agent.asks = Asks::NOTHING;
    let mut menu = menu.start_reading().await?;
    another_project_hits(&mut menu).await?;
    assert!(menu.answers(Says::Clear, "Nothing new.").await?);
    assert!(menu.desk.store.accounts("home").await?[0].limit.is_none());
    menu.delete_after_reading().await?;
    assert!(menu.desk.store.accounts("home").await?[0].limit.is_none());
    assert_eq!(menu.desk.start_approved().await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_reader_on_another_model_never_releases_the_default() -> Result<()> {
    let mut menu = Menu::reads().await?;
    another_project_hits(&mut menu).await?;
    assert!(menu.answers(Says::Clear, "Nothing new.").await?);
    assert!(menu.desk.store.to_start("home").await?.remove(0).limited);
    menu.delete_after_reading().await?;
    assert!(menu.desk.store.to_start("home").await?.remove(0).limited);
    Ok(())
}

#[tokio::test]
async fn resume_warns_of_the_reader_even_when_it_cannot_be_checked() -> Result<()> {
    use orchard_store::{PauseArtifact, PauseFlag};
    let mut menu = Menu::with_logs().await?;
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    let store = &menu.desk.store;
    let project = &menu.desk.project;
    done(store.pause(tap(), project, 0, Running::MayFinish).await?);
    let view = menu.view().await?;
    let before = menu.agents().await?;
    for away in ["type", "digest", "model", "provider"] {
        let mut policy = order().policy;
        policy.provider_allowed = away != "provider";
        let artifact = PauseArtifact {
            id: menu.flag.clone(),
            kind: flags(),
            places: vec![],
            flags: vec![PauseFlag {
                id: view.id.clone(),
                turn: view.turn,
                digest: if away == "digest" {
                    "changed"
                } else {
                    menu.digest
                }
                .into(),
                now: menu.now,
                reader: (away != "model").then_some(policy),
            }],
        };
        let places = if away == "type" {
            vec![]
        } else {
            vec![artifact]
        };
        let page = store
            .after_pause("home", project, 1, &places, menu.now)
            .await?;
        assert_eq!(page.unchecked_flags.len(), 1, "{away}");
        let flag = &page.unchecked_flags[0];
        assert!(flag.reads && flag.id == view.id, "{away}");
        assert!(page.flags.is_empty() && page.changed_flags.is_empty());
        assert_eq!(menu.agents().await?, before);
    }
    done(store.go_on(tap(), project, 1, &[]).await?);
    menu.later(DAY).await?;
    assert!(menu.agents().await? > before);
    Ok(())
}

#[tokio::test]
async fn resume_lists_only_a_reader_that_can_start() -> Result<()> {
    use orchard_store::{PauseArtifact, PauseFlag, SignIn};
    for stop in [
        "none",
        "signed out",
        "limit",
        "permission withdrawn",
        "flag paused",
    ] {
        let mut menu = Menu::with_logs().await?;
        done(menu.lets_go("codex", true).await?);
        done(menu.approve(1, 1, 0, true).await?);
        menu.merge().await?;
        menu.runs = Contains::Yes;
        menu.look_at_place().await?;
        assert_eq!(menu.tick().await?, watching(0, DAY));
        if stop == "limit" {
            another_project_hits(&mut menu).await?;
        }
        let store = &menu.desk.store;
        let project = &menu.desk.project;
        done(store.pause(tap(), project, 0, Running::MayFinish).await?);
        match stop {
            "signed out" => {
                store.observed_person("home", "codex", SignIn::Out).await?;
            }
            "permission withdrawn" => {
                done(menu.lets_go("codex", false).await?);
            }
            "flag paused" => {
                done(menu.taps(RolloutTap::Pause).await?);
            }
            _ => {}
        }
        let view = menu.view().await?;
        let artifact = PauseArtifact {
            id: menu.flag.clone(),
            kind: flags(),
            places: vec![],
            flags: vec![PauseFlag {
                id: view.id,
                turn: view.turn,
                digest: menu.digest.into(),
                now: menu.now,
                reader: Some(order().policy),
            }],
        };
        let before = menu.agents().await?;
        let page = store
            .after_pause("home", project, 1, &[artifact], menu.now)
            .await?;
        let listed = page.flags.iter().any(|one| one.reads);
        if stop == "signed out" {
            // Neither a person nor a name was recorded, so no return can be proved.
            assert!(page.unchecked_flags.is_empty() && page.changed_flags.is_empty());
        }
        assert_eq!(menu.agents().await?, before);
        done(store.go_on(tap(), project, 1, &[]).await?);
        menu.later(DAY).await?;
        let started = menu.agents().await? > before;
        assert_eq!(started, stop == "none", "{stop}");
        if stop == "limit" {
            assert!(
                page.flags
                    .iter()
                    .any(|flag| flag.reads && flag.reader_limited)
            );
            sqlx::query("UPDATE runs SET limited_until=limited_until-7200 WHERE limited_until>0")
                .execute(&menu.desk.raw)
                .await?;
            menu.later(HOUR).await?;
            assert!(
                menu.agents().await? > before,
                "the reader can start after the reset"
            );
        }
        assert_eq!(listed, menu.agents().await? > before, "{stop}");
    }
    Ok(())
}

#[tokio::test]
async fn a_reader_waits_for_its_own_model() -> Result<()> {
    let mut menu = Menu::reads().await?;
    assert!(menu.answers(Says::CannotTell, "No idea.").await?);
    menu.tick().await?;
    // This reading preceded the other project's limit, which the fixture puts a minute ago.
    sqlx::query("UPDATE runs SET started_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-2 minutes')")
        .execute(&menu.desk.raw)
        .await?;
    another_project_hits(&mut menu).await?;
    let task = menu.desk.ready("Retry").await?;
    let retry = done(menu.desk.start(&task, 0).await?);
    menu.desk.finish(&retry).await?;
    let before = menu.agents().await?;
    menu.later(60_000).await?;
    assert_eq!(menu.agents().await?, before);
    let last = menu.last_reading().await?.words;
    assert!(last.contains("at its limit"), "{last}");
    Ok(())
}

async fn another_project_hits(menu: &mut Menu) -> Result<()> {
    let desk = &mut menu.desk;
    let other = new_project(&desk.store).await?;
    let own = std::mem::replace(&mut desk.project, other);
    let task = desk.ready("At the limit").await?;
    let worker = done(desk.start(&task, 0).await?).worker;
    let until = sqlx::query_scalar("SELECT unixepoch()+3600")
        .fetch_one(&desk.raw)
        .await?;
    assert!(
        desk.store
            .end_run(&worker, Ending::Failed, "Limit", Some(until))
            .await?
    );
    assert!(desk.store.confirm_stopped(&worker).await?);
    // The other project hit the limit before the reader began.
    sqlx::query("UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 minute') WHERE limited_until IS NOT NULL")
        .execute(&desk.raw).await?;
    let waiting = desk.ready("Waiting").await?;
    done(desk.by_itself(&waiting, &[0]).await?);
    desk.project = own;
    assert!(desk.store.to_start("home").await?.remove(0).limited);
    Ok(())
}

#[tokio::test]
async fn deleting_a_reader_leaves_a_spent_budget_spent() -> Result<()> {
    let menu = Menu::with_logs().await?;
    let store = &menu.desk.store;
    store
        .know_account(
            "home",
            "codex",
            "Work",
            AccountKind::Codex,
            false,
            Some("paid"),
        )
        .await?;
    let shown = store.accounts("home").await?.remove(0).by_use.unwrap();
    done(store.set_starts(tap(), "codex", true, &shown).await?);
    let mut menu = menu.start_reading().await?;
    assert!(menu.answers(Says::Clear, "Nothing new.").await?);
    let store = &menu.desk.store;
    done(
        store
            .set_budget(tap(), "codex", Budget::Spent, Budget::NoLimit)
            .await?,
    );
    let before = store.accounts("home").await?.remove(0);
    assert_eq!(before.budget, Budget::Spent);
    assert!(before.by_use.is_some());
    menu.delete_after_reading().await?;
    assert_eq!(menu.desk.store.accounts("home").await?[0], before);
    Ok(())
}

/// Whoever still reads is stopped first, and then nothing is left of what it said.
#[tokio::test]
async fn a_deleted_project_leaves_nothing_of_its_logs() -> Result<()> {
    let mut menu = Menu::reads().await?;
    done(menu.taps(RolloutTap::Off).await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 0.0]);
    menu.is_archived().await?;
    let still = Tapped::Refused(Refusal::StillRuns);
    assert_eq!(menu.deletes().await?, still);
    menu.is_gone().await?;
    done(menu.deletes().await?);
    // Its folders go after this.
    let left = menu.desk.store.deletions("home").await?.remove(0);
    assert_eq!(left.runs, [menu.reader().clone()]);
    let raw = &menu.desk.raw;
    for table in [
        "rollouts",
        "logs_go_to",
        "log_readers",
        "log_readings",
        "phases",
        "runs",
    ] {
        let count = format!("SELECT count(*) FROM {table}");
        let count: i64 = sqlx::query_scalar(&count).fetch_one(raw).await?;
        assert_eq!(count, 0, "{table}");
    }
    let broken = sqlx::query("PRAGMA foreign_key_check");
    assert!(broken.fetch_all(raw).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_reader_that_needs_a_person_leaves_the_step_with_the_owner() -> Result<()> {
    let mut menu = Menu::with_logs().await?;
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    let project = menu.desk.project.clone();
    let here = NeedsAt::Project(&project);
    let number = done(
        menu.desk
            .store
            .always_needs_person(tap(), here, Action::Start)
            .await?,
    );
    let asked = Next::Asks(Ask::LogsUnknown(50.0));
    assert_eq!(menu.later(DAY).await?, asked);
    assert_eq!(menu.agents().await?, 0);
    assert_eq!(menu.view().await?.needs.unwrap().number, number);
    done(
        menu.desk
            .store
            .needs_no_person(tap(), here, number, (&[], &[]))
            .await?,
    );
    assert_eq!(menu.later(60_000).await?, asked);
    assert_eq!(menu.agents().await?, 0);
    done(menu.yes(&menu.asked().await?).await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    Ok(())
}

#[tokio::test]
async fn a_setting_before_launch_keeps_the_log_reader_too() -> Result<()> {
    let mut menu = Menu::reads().await?;
    let here = NeedsAt::Project(&menu.desk.project);
    let store = &menu.desk.store;
    let number = done(
        store
            .always_needs_person(tap(), here, Action::Start)
            .await?,
    );
    let kept = store.start_is_kept(menu.reader()).await?;
    assert_eq!(kept.map(|one| one.number), Some(number));
    done(
        store
            .needs_no_person(tap(), here, number, (&[], &[]))
            .await?,
    );
    menu.ends_as(Ending::Failed, "It did not begin.").await?;
    menu.tick().await?;
    assert_eq!(
        menu.later(60_000).await?,
        Next::Asks(Ask::LogsUnknown(50.0))
    );
    assert_eq!(menu.agents().await?, 1);
    Ok(())
}

#[tokio::test]
async fn the_reader_asks_again_when_the_sign_in_changed() -> Result<()> {
    use orchard_store::SignIn;
    let mut menu = Menu::with_logs().await?;
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    for sign_in in [SignIn::Out, SignIn::In(None)] {
        menu.desk
            .store
            .observed_person("home", "codex", sign_in)
            .await?;
    }
    let store = &menu.desk.store;
    let log = &menu.logs.as_ref().unwrap().artifact;
    for renew_on in [None, Some(("another task", None))] {
        done(
            store
                .let_logs_go(
                    tap(),
                    &menu.desk.project,
                    (log, "codex"),
                    true,
                    renew_on,
                    menu.now,
                )
                .await?,
        );
        assert_eq!(
            menu.view().await?.logs.unwrap().sign_in_notice,
            Some("The sign-in changed.")
        );
    }
    menu.later(DAY).await?;
    assert_eq!(menu.agents().await?, 0);
    done(menu.lets_go("codex", true).await?);
    assert_eq!(
        menu.later(5 * 60_000).await?,
        Next::Stands(Why::LogsAreRead)
    );
    assert_eq!(menu.agents().await?, 1);
    Ok(())
}

#[tokio::test]
async fn questions_and_logs_recognise_the_same_person_after_a_restart() -> Result<()> {
    use orchard_store::SignIn;
    let mut menu = Menu::with_logs().await?;
    let who = |name: &str| SignIn::In(Some(name.into()));
    let store = &menu.desk.store;
    store.observed_person("home", "codex", who("one")).await?;
    done(
        store
            .set_lead(tap(), &menu.desk.project, Some("codex"), true, None, None)
            .await?,
    );
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.desk.restart().await?;
    let check = async |changed: bool| -> Result<()> {
        let project = menu.desk.store.projects("home").await?.remove(0);
        let lead = project.lead.unwrap();
        assert_eq!(
            lead.sign_in_notice,
            changed.then_some("The sign-in changed.")
        );
        assert_eq!(lead.starts_itself, !changed);
        assert_eq!(
            menu.view().await?.logs.unwrap().sign_in_notice,
            changed.then_some("The sign-in changed.")
        );
        Ok(())
    };
    check(false).await?;
    for (answer, changed) in [
        (SignIn::Uncertain, false),
        (SignIn::Out, true),
        (who("another"), true),
        (who("one"), false),
    ] {
        menu.desk
            .store
            .observed_person("home", "codex", answer)
            .await?;
        check(changed).await?;
    }
    Ok(())
}

#[tokio::test]
async fn earlier_settings_ask_once_for_questions_and_logs() -> Result<()> {
    let mut menu = Menu::with_logs().await?;
    let store = &menu.desk.store;
    done(
        store
            .set_lead(tap(), &menu.desk.project, Some("codex"), true, None, None)
            .await?,
    );
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    sqlx::raw_sql(
        "ALTER TABLE accounts DROP COLUMN checked_name;
         ALTER TABLE projects DROP COLUMN lead_known_as;
         ALTER TABLE log_readers DROP COLUMN known_as;
         ALTER TABLE projects DROP COLUMN lead_person;
         ALTER TABLE projects DROP COLUMN lead_sign_outs;
         ALTER TABLE log_readers DROP COLUMN person;
         ALTER TABLE log_readers DROP COLUMN sign_outs;
         PRAGMA user_version=111;",
    )
    .execute(&menu.desk.raw)
    .await?;
    menu.desk.restart().await?;
    let store = &menu.desk.store;
    let lead = store.projects("home").await?.remove(0).lead.unwrap();
    let notice = Some("Orchard doesn't know who was signed in when you allowed this.");
    assert_eq!(lead.sign_in_notice, notice);
    assert_eq!(
        store.lead_only_by_tap("home", &menu.desk.project).await?,
        Some(orchard_core::lead::OnlyByTap::CheckSignIn)
    );
    assert!(!lead.starts_itself);
    assert_eq!(menu.view().await?.logs.unwrap().sign_in_notice, notice);
    done(
        store
            .set_lead(
                tap(),
                &menu.desk.project,
                Some("codex"),
                true,
                Some(("codex", false)),
                None,
            )
            .await?,
    );
    done(menu.lets_go("codex", true).await?);
    menu.desk.restart().await?;
    let lead = menu
        .desk
        .store
        .projects("home")
        .await?
        .remove(0)
        .lead
        .unwrap();
    assert!(lead.sign_in_notice.is_none() && lead.starts_itself);
    assert!(menu.view().await?.logs.unwrap().sign_in_notice.is_none());
    Ok(())
}

#[tokio::test]
async fn questions_and_logs_use_the_name_given_when_asked() -> Result<()> {
    let mut menu = Menu::with_logs().await?;
    menu.logs.as_mut().unwrap().known_as = Some("kim");
    let lead = orchard_store::LeadSetting {
        account: "codex",
        starts_itself: true,
        asks: &Asks::NOTHING,
        known_as: Some("kim"),
    };
    let store = &menu.desk.store;
    store.observed_name("home", "codex", Some("kim")).await?;
    done(
        store
            .choose_lead(tap(), &menu.desk.project, Some(lead), None, None)
            .await?,
    );
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    menu.desk.restart().await?;
    for (who, changed) in [
        (None, false),
        (Some("lee"), true),
        (None, true),
        (Some("kim"), false),
    ] {
        let store = &menu.desk.store;
        store.observed_name("home", "codex", who).await?;
        let lead = store.projects("home").await?.remove(0).lead.unwrap();
        assert_eq!(
            lead.sign_in_notice,
            changed.then_some("The sign-in changed.")
        );
        assert_eq!(lead.starts_itself, !changed);
        assert_eq!(
            menu.view().await?.logs.unwrap().sign_in_notice,
            changed.then_some("The sign-in changed.")
        );
        if changed {
            // The first reading is due after a day. A waiting reader retries after five minutes.
            menu.later(if who.is_some() { DAY } else { 5 * 60_000 })
                .await?;
            assert_eq!(menu.agents().await?, 0);
        }
    }
    menu.later(5 * 60_000).await?;
    let worker = menu.view().await?.logs.unwrap().reads.unwrap();
    let terms = menu.desk.store.launch_terms(&worker).await?;
    assert_eq!(terms.allowed_as.as_deref(), Some("kim"));
    Ok(())
}

#[tokio::test]
async fn automatic_starts_remember_the_last_confirmed_name() -> Result<()> {
    use orchard_store::{LeadSetting, SignIn};
    #[derive(Debug, Clone, Copy)]
    enum Answer {
        Same,
        Other,
        Unnamed,
        Key,
        Out,
    }
    use Answer::*;
    let answers = [Same, Other, Unnamed, Key, Out];
    let mut menu = Menu::with_logs().await?;
    menu.logs.as_mut().unwrap().known_as = Some("kim");
    let store = &menu.desk.store;
    store
        .observed_person("home", "codex", SignIn::In(None))
        .await?;
    store.observed_name("home", "codex", Some("kim")).await?;
    let lead = LeadSetting {
        account: "codex",
        starts_itself: true,
        asks: &Asks::NOTHING,
        known_as: Some("kim"),
    };
    done(
        store
            .choose_lead(tap(), &menu.desk.project, Some(lead), None, None)
            .await?,
    );
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    let task = menu.desk.ready("Another").await?;
    let run = done(menu.desk.start(&task, 0).await?).worker;
    menu.desk.store.runs_known_as(&run, "kim", true).await?;
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&menu.desk.raw)
        .await?;
    let allowed = menu.desk.copy().await?;
    for first in answers {
        for second in answers {
            for restart in [false, true] {
                menu.desk = allowed.copy().await?;
                let mut ask = false;
                for (index, answer) in [first, second].into_iter().enumerate() {
                    if index == 1 && restart {
                        menu.desk.restart().await?;
                    }
                    let store = &menu.desk.store;
                    match answer {
                        Same | Other | Unnamed => {
                            store
                                .observed_person("home", "codex", SignIn::In(None))
                                .await?;
                            let name = match answer {
                                Same => Some("kim"),
                                Other => Some("lee"),
                                _ => None,
                            };
                            store.observed_name("home", "codex", name).await?;
                        }
                        // A key says nothing about who is signed in.
                        Key => {
                            store.observed_name("home", "codex", None).await?;
                        }
                        Out => store.observed_person("home", "codex", SignIn::Out).await?,
                    }
                    ask = match answer {
                        Same => false,
                        Other | Out => true,
                        Unnamed | Key => ask,
                    };
                    let lead = store.projects("home").await?.remove(0).lead.unwrap();
                    let logs = menu.view().await?.logs.unwrap();
                    let task = store.sign_in_change(&run).await?;
                    assert_eq!(
                        store.lead_only_by_tap("home", &menu.desk.project).await?,
                        ask.then_some(orchard_core::lead::OnlyByTap::CheckSignIn),
                        "{first:?} then {second:?}, restart {restart}, at {index}"
                    );
                    assert_eq!(
                        (
                            task.is_some(),
                            !lead.starts_itself,
                            logs.sign_in_notice.is_some()
                        ),
                        (ask, ask, ask),
                        "{first:?} then {second:?}, restart {restart}, at {index}"
                    );
                }
            }
        }
    }
    Ok(())
}

/// The owner is asked because nobody could read the logs. Then a number is not good for a moment.
#[tokio::test]
async fn resume_names_an_unread_log_that_can_be_checked_again() -> Result<()> {
    for ticks in [false, true] {
        let mut menu = Menu::reads().await?;
        assert!(menu.answers(Says::CannotTell, "No idea.").await?);
        menu.logs.as_mut().unwrap().why_not = Some("A part of the log is missing.");
        let asks = menu.later(2 * HOUR).await?;
        done(
            menu.desk
                .store
                .pause(tap(), &menu.desk.project, 0, Running::MayFinish)
                .await?,
        );
        assert_eq!(asks, Next::Asks(Ask::LogsUnknown(50.0)));
        if ticks {
            assert_eq!(menu.tick().await?, Next::Stands(Why::Hold(Hold::Project)));
        }
        let page = menu.paused_flag(1).await?;
        done(
            menu.desk
                .store
                .go_on(tap(), &menu.desk.project, 1, &[])
                .await?,
        );
        let resumed = menu.tick().await?;
        menu.worst = 0.15;
        let bad = menu.later(60_000).await?;
        menu.worst = 0.05;
        menu.logs.as_mut().unwrap().why_not = None;
        menu.later(60_000).await?;
        let before = menu.agents().await?;
        let day = menu.later(DAY).await?;
        assert_eq!(day, Next::Stands(Why::LogsAreRead));
        assert_eq!(menu.agents().await?, before + 1);
        assert!(matches!(bad, Next::Stands(Why::NotGood(_))));
        assert!(menu.answers(Says::Clear, "Nothing.").await?);
        menu.tick().await?;
        assert_eq!(menu.wrote, [10.0, 50.0]);
        if ticks {
            assert_eq!(page.flags.len(), 1);
            assert!(page.flags[0].reads);
        } else {
            assert_eq!(resumed, Next::Asks(Ask::LogsUnknown(50.0)));
            unchecked_schedule(&page, &menu.task, true);
        }
    }
    Ok(())
}

/// The owner took back that the logs go to the provider, and lets them go again after Resume.
#[tokio::test]
async fn resume_names_a_reader_that_can_regain_permission() -> Result<()> {
    let mut menu = Menu::with_logs().await?;
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    menu.tick().await?;
    done(menu.lets_go("codex", false).await?);
    done(
        menu.desk
            .store
            .pause(tap(), &menu.desk.project, 0, Running::MayFinish)
            .await?,
    );
    menu.tick().await?;
    let page = menu.paused_flag(1).await?;
    let before = menu.agents().await?;
    done(
        menu.desk
            .store
            .go_on(tap(), &menu.desk.project, 1, &[])
            .await?,
    );
    menu.tick().await?;
    assert_eq!(menu.agents().await?, before);
    done(menu.lets_go("codex", true).await?);
    menu.tick().await?;
    assert_eq!(menu.later(DAY).await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, before + 1);
    assert!(menu.answers(Says::Clear, "Nothing.").await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    unchecked_schedule(&page, &menu.task, true);
    Ok(())
}

#[tokio::test]
async fn resume_names_the_reader_when_its_sign_in_can_return() -> Result<()> {
    use orchard_store::SignIn;
    let who = |name: &str| SignIn::In(Some(name.into()));
    for (changed, back) in [
        (SignIn::Out, "one"),
        (who("two"), "one"),
        (SignIn::Out, "two"),
    ] {
        let mut menu = Menu::with_logs().await?;
        menu.desk
            .store
            .observed_person("home", "codex", who("one"))
            .await?;
        returning_reader(&mut menu, changed, false, back).await?;
    }
    Ok(())
}

#[tokio::test]
async fn resume_names_a_reader_known_only_by_its_checked_name() -> Result<()> {
    use orchard_store::SignIn;
    let mut menu = Menu::with_logs().await?;
    menu.logs.as_mut().unwrap().known_as = Some("one");
    menu.desk
        .store
        .observed_person("home", "codex", SignIn::In(None))
        .await?;
    menu.desk
        .store
        .observed_name("home", "codex", Some("one"))
        .await?;
    returning_reader(&mut menu, SignIn::Out, true, "one").await
}

async fn returning_reader(
    menu: &mut Menu,
    changed: orchard_store::SignIn,
    by_name: bool,
    back: &str,
) -> Result<()> {
    use orchard_store::SignIn;
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    menu.tick().await?;
    done(
        menu.desk
            .store
            .pause(tap(), &menu.desk.project, 0, Running::MayFinish)
            .await?,
    );
    menu.desk
        .store
        .observed_person("home", "codex", changed)
        .await?;
    menu.tick().await?;
    let page = menu.paused_flag(1).await?;
    let before = menu.agents().await?;
    done(
        menu.desk
            .store
            .go_on(tap(), &menu.desk.project, 1, &[])
            .await?,
    );
    menu.tick().await?;
    assert_eq!(menu.agents().await?, before);
    if by_name {
        menu.desk
            .store
            .observed_person("home", "codex", SignIn::In(None))
            .await?;
        menu.desk
            .store
            .observed_name("home", "codex", Some(back))
            .await?;
    } else {
        menu.desk
            .store
            .observed_person("home", "codex", SignIn::In(Some(back.into())))
            .await?;
    }
    menu.tick().await?;
    let day = menu.later(DAY).await?;
    if back == "one" {
        assert_eq!(day, Next::Stands(Why::LogsAreRead));
        assert_eq!(menu.agents().await?, before + 1);
        assert!(menu.answers(Says::Clear, "Nothing.").await?);
        menu.tick().await?;
        assert_eq!(menu.wrote, [10.0, 50.0]);
    } else {
        assert_eq!(menu.agents().await?, before);
        assert_eq!(menu.wrote, [10.0]);
    }
    unchecked_schedule(&page, &menu.task, true);
    Ok(())
}

pub(super) async fn after_move(action: &str, step: moved_place::Movement) -> Result<()> {
    use moved_place::Movement::*;
    let mut menu = match action {
        "rollout" => Menu::at_ten().await?,
        "log" => {
            let mut menu = Menu::with_logs().await?;
            done(menu.lets_go("codex", true).await?);
            done(menu.approve(1, 1, 0, true).await?);
            menu.merge().await?;
            menu.runs = Contains::Yes;
            menu.look_at_place().await?;
            assert_eq!(menu.tick().await?, watching(0, DAY));
            menu
        }
        _ => unreachable!(),
    };
    let id = menu
        .logs
        .as_ref()
        .map_or(&menu.flag, |l| &l.artifact)
        .clone();
    let read = async |menu: &mut Menu, place: &str| -> Result<()> {
        if let Some(log) = menu.logs.as_mut() {
            log.at = log.at.after(Some(place));
            let mut reading = look("shop.log", "1".into(), vec![], None);
            reading.place = Some(place.into());
            menu.keep(&id, &OfKind::default(), Seen::Reading(&reading))
                .await?;
        } else {
            menu.outside.place = Some(place.into());
            menu.look_at_flag().await?;
        }
        Ok(())
    };
    read(&mut menu, "A").await?;
    menu.now += DAY;
    let mut last = "B";
    for place in ["B"].into_iter().chain((step == Twice).then_some("C")) {
        last = place;
        read(&mut menu, place).await?;
        menu.tick().await?;
        if step == Reopen {
            if action == "rollout" {
                menu.outside.share = Some(0.0);
                menu.outside.version += 1;
                menu.tick().await?;
                menu.outside.share = Some(10.0);
                menu.outside.version += 1;
            } else {
                menu.keep(&id, &OfKind::default(), Seen::Gone("The log is missing."))
                    .await?;
            }
            menu.desk.restart().await?;
            read(&mut menu, place).await?;
            menu.tick().await?;
        }
        let view = menu
            .desk
            .store
            .artifact("home", &id)
            .await?
            .unwrap()
            .artifact;
        assert_eq!(view.place.before.as_deref(), Some("A"));
        assert_eq!(view.place.place.as_deref(), Some(place));
        assert_eq!(menu.wrote, [10.0]);
        assert_eq!(menu.agents().await?, 0);
    }
    if action == "rollout" {
        if step == Return {
            read(&mut menu, "A").await?;
            menu.tick().await?;
        }
        return Ok(());
    }
    if step == Return {
        read(&mut menu, "A").await?;
    } else {
        done(menu.desk.store.confirm_place(tap(), &id, last).await?);
        if let Some(log) = menu.logs.as_mut() {
            log.at.before = None;
        }
    }
    menu.tick().await?;
    assert_eq!(menu.agents().await?, 1);
    assert!(menu.answers(Says::Clear, "All is well.").await?);
    menu.tick().await?;
    assert_eq!(menu.wrote, [10.0, 50.0]);
    Ok(())
}

#[tokio::test]
async fn a_log_reader_counts_toward_its_task_and_project() -> Result<()> {
    let menu = Menu::reads().await?;
    let store = &menu.desk.store;
    let before = store.projects("home").await?.remove(0).usage;
    assert!(before.limits.running.contains(&menu.task));
    store.report_usage(menu.reader(), Some(37), None).await?;
    menu.ends_as(Ending::Finished, "").await?;
    let after = store.projects("home").await?.remove(0).usage;
    assert!(!after.limits.running.contains(&menu.task));
    assert_eq!(after.limits.used, before.limits.used + 37);
    Ok(())
}

#[tokio::test]
async fn a_log_reader_waits_for_its_task_place_and_the_token_limit() -> Result<()> {
    use orchard_store::ProjectLimit::{Tasks, Tokens};
    let mut menu = Menu::with_logs().await?;
    done(menu.lets_go("codex", true).await?);
    done(menu.approve(1, 1, 0, true).await?);
    menu.merge().await?;
    menu.runs = Contains::Yes;
    menu.look_at_place().await?;
    assert_eq!(menu.tick().await?, watching(0, DAY));
    let other = menu.desk.ready("Other").await?;
    let running = done(menu.desk.start(&other, 0).await?).worker;
    done(
        menu.desk
            .store
            .set_project_limit(tap(), &menu.desk.project, Tasks, 1, None)
            .await?,
    );
    menu.now += DAY;
    let Err(sqlx::Error::Configuration(wait)) = menu.tick().await else {
        panic!("reader did not wait")
    };
    assert_eq!(wait.to_string(), "1 task running");
    assert_eq!(menu.agents().await?, 1);
    menu.desk
        .store
        .report_usage(&running, Some(42), None)
        .await?;
    menu.desk
        .store
        .end_run(&running, Ending::Finished, "", None)
        .await?;
    menu.desk.store.confirm_stopped(&running).await?;
    done(
        menu.desk
            .store
            .set_project_limit(tap(), &menu.desk.project, Tokens, 42, None)
            .await?,
    );
    let Err(sqlx::Error::Configuration(wait)) = menu.tick().await else {
        panic!("reader did not wait")
    };
    assert_eq!(wait.to_string(), "Token limit reached");
    assert_eq!(menu.agents().await?, 1);
    done(
        menu.desk
            .store
            .set_project_limit(tap(), &menu.desk.project, Tokens, 0, Some(42))
            .await?,
    );
    assert_eq!(menu.tick().await?, Next::Stands(Why::LogsAreRead));
    assert_eq!(menu.agents().await?, 2);
    Ok(())
}
