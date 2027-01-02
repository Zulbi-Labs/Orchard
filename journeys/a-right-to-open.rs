// Guards rights, leaves, data: a right to send counts only for what came after it, and once
// Runs with: rights
// In Orchard: yes
//! Somebody asks for a pull request while the owner decides something else. Whatever came last counts, and
//! a word of the Host that comes late changes nothing. Each case runs over real connections to one SQLite
//! file. The Host, the repository and workers are stand-ins.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)]
mod outside;

use std::collections::BTreeMap;

use desk::*;
use orchard_core::{
    artifact::{Asker, Choice, Condition, Drafted, Limit, No, Of, Test, Value, Values, Who},
    effective::Later,
    may_create::{Bound, Right},
    needs_person::Action,
};
use orchard_store::{
    ActionEnd, ActionState, ActionWords, Allowed, Approve, ByRule, CameBack, ChangesShown,
    ComesLater, Decide, DraftRight, DraftYes, FoundSending, LeadStarted, LineView, LinkView,
    LinkedSending, NeedsAt, NewAction, NewRule, NewSending, NewWish, NotNow, OfKind, Old, Refusal,
    RestsAt, RulePlace, RulesFor, Running, SeenArchiving, SendingState, Stood, Stops, Store,
    Tapped, There, ToActFor, ToCreate, Undoes, UpstreamView, Verdict, WishState, WishView, Wished,
    Worker, Would,
};
use sqlx::Result;

const HOW: &str = "gh";
const KIND: &str = "letter";

/// How the only change of this task stands.
async fn only(store: &Store, task: &str) -> Result<LineView> {
    Ok(store.task("home", task).await?.unwrap().lines.remove(0))
}

/// The ID of that change.
fn line(task: &str) -> String {
    format!("{task}-1")
}

/// A project with a place, a Lead that runs, and this right.
struct Office {
    desk: Desk,
    lead: Worker,
}

impl Office {
    async fn open(who: Who) -> Result<Self> {
        let desk = Desk::open().await?;
        let store = &desk.store;
        for name in [KIND, OTHER_KIND] {
            done(
                store
                    .agree_to_kind(tap(), name, "files", &BTreeMap::new(), None)
                    .await?,
            );
        }
        done(store.set_balanced(tap(), "codex", true, false).await?);
        let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
        done(lead.await?);
        let place = UpstreamView {
            host: "github.com".into(),
            repository: "tide/timer".into(),
            branch: "main".into(),
            opens: None,
        };
        let place = store.set_upstream(tap(), &desk.project, Some(&place), None);
        done(place.await?);
        desk.ask(&desk.ready("Elsewhere").await?).await?;
        let order = order();
        let lead = store.start_lead("home", &desk.project, "base", order.policy, order.reach);
        let LeadStarted::New(lead) = lead.await? else {
            panic!("no Lead")
        };
        let lead = lead.worker.clone();
        let office = Self { desk, lead };
        office.allow(who).await?;
        Ok(office)
    }

    /// The right that counts from now on. All of them have the same words.
    async fn allow(&self, who: Who) -> Result<()> {
        self.allow_form(who, true).await
    }

    async fn allow_form(&self, who: Who, draft: bool) -> Result<()> {
        let right = Right {
            who,
            draft,
            words: false,
            bound: Bound::default(),
        };
        let new = (who != Who::Owner).then_some((&right, "Without me.", KIND, "digest"));
        let was = self.number().await?;
        // The clock of the computer says nothing here, because it can stand still or go back.
        let set = (self.desk.store).set_create_rule(tap(), &self.desk.project, new, was, 0);
        done(set.await?);
        Ok(())
    }

    async fn number(&self) -> Result<i64> {
        let there = self.desk.store.create_rule("home", &self.desk.project);
        Ok(there.await?.map_or(0, |rule| rule.number))
    }

    async fn asks(&self, who: &Worker, task: &str, why: &str) -> Result<WishView> {
        self.calls(who, task, why, &format!("{:?}", tap().request))
            .await
    }

    async fn calls(&self, who: &Worker, task: &str, why: &str, call: &str) -> Result<WishView> {
        let new = NewWish {
            call,
            task,
            input: &Values::new(),
            why,
            how: HOW,
            change: None,
        };
        match self.desk.store.wish_to_create(who, new, 4).await? {
            Wished::There(wish) => Ok(*wish),
            other => panic!("{other:?}"),
        }
    }

    async fn accepted(&self, title: &str) -> Result<String> {
        let task = self.desk.ready(title).await?;
        self.desk.accept_all(&task).await?;
        Ok(task)
    }

    async fn due(&self, task: &str) -> Result<Option<ToCreate>> {
        self.desk.store.ask_what_is_left("home").await?;
        let due = self.desk.store.to_create("home").await?;
        Ok(due.into_iter().find(|one| one.task == task))
    }

    async fn wish(&self, task: &str) -> Result<Option<WishView>> {
        self.desk.store.wish("home", &line(task)).await
    }

    /// The Lead asks while the work is still under review. Accepting the review keeps the same files.
    async fn asked_before_review(&self) -> Result<(String, WishView)> {
        let desk = &self.desk;
        let task = desk.ready("A").await?;
        desk.accept(&task, 0).await?;
        desk.accept(&task, 1).await?;
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let wish = self.asks(&self.lead, &task, "It is done.").await?;
        desk.accept(&task, 2).await?;
        Ok((task, wish))
    }

    /// Nobody has to answer it any more.
    async fn end_wish(&self, wish: &WishView) -> Result<()> {
        let sql =
            "UPDATE create_wishes SET state='put_away', ended_by='Drew', ended_at=1 WHERE id=?";
        let ended = sqlx::query(sql).bind(&wish.id).execute(&self.desk.raw);
        assert_eq!(ended.await?.rows_affected(), 1);
        Ok(())
    }

    async fn declines(&self, task: &str, wish: &str) -> Result<()> {
        done(self.desk.store.decline_wish(tap(), task, wish).await?);
        Ok(())
    }

    /// Neither of the two steps of a right does anything with what it was given before.
    async fn is_too_late(&self, of: &ToCreate) -> Result<()> {
        let store = &self.desk.store;
        let before = self.wish(&of.task).await?;
        let wish = of.wish.as_deref();
        let new = sending(&of.result);
        let sent = store.send_by_rule("home", of, &new, (wish, HOW), 5).await?;
        assert_eq!(sent, None, "{of:?}");
        let why = (HOW, "GitHub does not answer.");
        assert!(!store.wait_for_owner("home", of, wish, why, 5).await?);
        assert_eq!(self.wish(&of.task).await?, before);
        Ok(())
    }
}

fn sending(result: &str) -> NewSending {
    NewSending {
        result: result.into(),
        host: "github.com".into(),
        repository: "tide/timer".into(),
        public: false,
        internal: false,
        base: "main".into(),
        branch: "orchard/x".into(),
        parent: "base".into(),
        files: "base".into(),
        author: "Kim <kim@example.com>".into(),
        title: "Alarms".into(),
        request_title: None,
        text: String::new(),
        credit: "Made with Orchard".into(),
        at: 1,
        commit: "sent".into(),
        onto: None,
        joined: None,
        stands_on: None,
        draft: false,
        chose: None,
        shown: None,
        opens: None,
        confirms: None,
        operation: String::new(),
    }
}

#[tokio::test]
async fn what_was_selected_before_the_owner_decided_goes_nowhere() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    // The same words, and another right: it is for what comes after it.
    let of = office.accepted("A").await?;
    let of = office.due(&of).await?.expect("covered");
    office.allow(Who::ByItself).await?;
    assert_eq!(office.due(&of.task).await?, None);
    office.is_too_late(&of).await?;

    let of = office.accepted("B").await?;
    let of = office.due(&of).await?.expect("covered");
    office.allow(Who::Owner).await?;
    office.is_too_late(&of).await?;
    office.allow(Who::ByItself).await?;

    let of = office.accepted("C").await?;
    let wish = office.asks(&office.lead, &of, "It is done.").await?;
    let of = office.due(&of).await?.expect("covered");
    assert_eq!(of.wish.as_ref(), Some(&wish.id));
    office.declines(&of.task, &wish.id).await?;
    office.is_too_late(&of).await?;

    // Nobody had asked when it was selected.
    let of = office.accepted("D").await?;
    let of = office.due(&of).await?.expect("covered");
    let wish = office.asks(&office.lead, &of.task, "It is done.").await?;
    office.is_too_late(&of).await?;
    // And then with other words.
    let of = office.due(&of.task).await?.expect("covered");
    let newer = office.asks(&office.lead, &of.task, "Or now.").await?;
    assert_ne!(newer.id, wish.id);
    office.is_too_late(&of).await?;
    let of = office.due(&of.task).await?.expect("covered");
    let new = sending(&of.result);
    let with = (Some(&*newer.id), HOW);
    let sent = (office.desk.store).send_by_rule("home", &of, &new, with, 5);
    assert!(sent.await?.is_some(), "what counts now goes");
    Ok(())
}

/// The work was accepted a moment before, also if both have the same time.
#[tokio::test]
async fn a_right_is_for_what_comes_after_it_in_the_order_of_the_database() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let before = office.accepted("Before").await?;
    let asked = office.accepted("Asked").await?;
    office.asks(&office.lead, &asked, "It is done.").await?;
    office.allow(Who::ByItself).await?;
    let after = office.accepted("After").await?;
    for (task, is_due) in [(&before, false), (&asked, false), (&after, true)] {
        assert_eq!(office.due(task).await?.is_some(), is_due, "{task}");
    }
    office.asks(&office.lead, &asked, "Once more.").await?;
    let due = office.due(&asked).await?.expect("somebody asked since");
    assert!(!due.is_new, "it goes only with those words");
    let new = sending(&due.result);
    let sent = (office.desk.store).send_by_rule("home", &due, &new, (None, HOW), 5);
    assert_eq!(sent.await?, None);
    Ok(())
}

#[tokio::test]
async fn an_answer_that_got_lost_does_not_push_a_newer_one_aside() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let desk = &office.desk;
    let task = desk.ready("A").await?;
    desk.accept(&task, 0).await?;
    let worker = done(desk.start(&task, 1).await?).worker;
    desk.store.lease(&worker, order().policy).await?;
    let first = office.asks(&worker, &task, "The team reads it.").await?;
    let newer = office.asks(&office.lead, &task, "It is done.").await?;
    let again = office.asks(&worker, &task, "The team reads it.").await?;
    assert_eq!(
        (&again.id, again.state),
        (&first.id, WishState::Old(Old::Replaced))
    );
    let there = office.wish(&task).await?.unwrap();
    assert_eq!((there.id, there.state), (newer.id, WishState::Waits));

    // The Lead asked for the first result, and by now there is a second one and a worker who asks. The
    // same call is still about the first.
    let task = desk.ready("B").await?;
    desk.accept(&task, 0).await?;
    let call = async || {
        office
            .calls(&office.lead, &task, "It is done.", "one")
            .await
    };
    let first = call().await?;
    assert_eq!(call().await?.id, first.id);
    let handed = done(desk.start(&task, 1).await?);
    desk.store.lease(&handed.worker, order().policy).await?;
    let newer = office
        .asks(&handed.worker, &task, "The team reads it.")
        .await?;
    desk.finish(&handed).await?;
    let again = call().await?;
    assert_eq!(
        (&again.id, again.state),
        (&first.id, WishState::Old(Old::Replaced))
    );
    assert_eq!(office.wish(&task).await?.unwrap().id, newer.id);
    // Another call of the same run is a new one.
    let other = office.asks(&office.lead, &task, "It is done.").await?;
    assert_ne!(other.id, first.id);
    Ok(())
}

#[tokio::test]
async fn what_waits_for_the_owner_still_does_whatever_an_agent_says_next() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let task = office.accepted("A").await?;
    let of = office.due(&task).await?.expect("covered");
    let why = (HOW, "No check ran on it.");
    let store = &office.desk.store;
    let gone = store.wait_for_owner("home", &of, Some("gone"), why, 5);
    assert!(!gone.await?, "no such wish waits now");
    assert!(store.wait_for_owner("home", &of, None, why, 5).await?);
    for words in ["It is done.", "Really."] {
        let wish = office.asks(&office.lead, &task, words).await?;
        assert_eq!(wish.problem, "No check ran on it.");
        assert_eq!(office.due(&task).await?, None);
    }

    // Another run hands in the same files.
    let store = &office.desk.store;
    let task = office.desk.ready("B").await?;
    let reads = sqlx::query("UPDATE phases SET read_only=1 WHERE task=? AND position>1");
    reads.bind(&task).execute(&office.desk.raw).await?;
    office.desk.accept(&task, 0).await?;
    let rest = async || only(store, &task).await;
    done(
        store
            .leave_out(tap(), &task, &rest().await?.rest.unwrap())
            .await?,
    );
    let of = office.due(&task).await?.expect("covered");
    let waits = store.wait_for_owner("home", &of, None, why, 5);
    assert!(waits.await?);
    let left = rest().await?.left_out;
    done(store.bring_back(tap(), &task, &left.unwrap().id).await?);
    let handed = done(office.desk.start(&task, 1).await?);
    store.lease(&handed.worker, order().policy).await?;
    // It asks before anybody knows what it hands in.
    let wish = office.asks(&handed.worker, &task, "It is done.").await?;
    assert_eq!(wish.problem, "");
    office.desk.finish(&handed).await?;
    office.desk.accept_all(&task).await?;
    let wish = office.asks(&office.lead, &task, "It is done.").await?;
    assert_eq!(wish.problem, "No check ran on it.");
    assert_eq!(office.due(&task).await?, None);

    // Also if nobody asks, and if the result that waited was taken back.
    let task = office.accepted("C").await?;
    let of = office.due(&task).await?.expect("covered");
    let waits = store.wait_for_owner("home", &of, None, why, 5);
    assert!(waits.await?);
    office.desk.take_back(&task).await?;
    office.desk.accept_all(&task).await?;
    assert_eq!(office.due(&task).await?, None);

    // Other files are other work, and nothing spoke against that yet.
    let result = office.desk.result(&task).await?.unwrap();
    let other = sqlx::query("UPDATE results SET files='other' WHERE id=?");
    other.bind(&result).execute(&office.desk.raw).await?;
    assert!(office.due(&task).await?.is_some());
    Ok(())
}

#[tokio::test]
async fn putting_one_away_is_no_no_and_only_for_what_is_out_of_date() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = desk.ready("A").await?;
    desk.accept(&task, 0).await?;
    let wish = office.asks(&office.lead, &task, "It is done.").await?;
    let now = store
        .put_wish_away(tap(), &task, &wish.id, Some(HOW))
        .await?;
    assert_eq!(now, Tapped::Refused(Refusal::Outdated), "it is not old");
    done(store.put_wish_away(tap(), &task, &wish.id, None).await?);
    assert_eq!(office.wish(&task).await?.unwrap().state, WishState::PutAway);
    assert_eq!(store.no_to_wish("home", &line(&task)).await?, None);
    // The same words about the same work, because the way is there again.
    let again = office.asks(&office.lead, &task, "It is done.").await?;
    assert_ne!(again.id, wish.id);
    assert_eq!(again.state, WishState::Waits);
    desk.accept_all(&task).await?;
    assert!(office.due(&task).await?.is_some(), "the right still counts");

    Ok(())
}

/// A right sends it, the owner says no while it is on its way, and then lets the right count again. That
/// is only for what comes after it, so nothing here goes on.
#[tokio::test]
async fn a_no_is_over_only_with_the_owners_word_and_for_what_comes_after_it() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let store = &office.desk.store;
    let task = office.accepted("A").await?;
    let of = office.due(&task).await?.expect("covered");
    let new = sending(&of.result);
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    let sent = sent.await?.expect("it goes");
    let wish = office.wish(&task).await?.unwrap().id;
    office.declines(&task, &wish).await?;
    let ask = || store.may_ask("home", (&sent.id, 1));
    assert_eq!(ask().await?, Err(Stops::Declined));
    let rule = office.number().await?;
    done(store.let_rule_count(tap(), &task, (&wish, rule)).await?);
    assert_eq!(ask().await?, Err(Stops::Changed));

    let task = office.accepted("B").await?;
    let wish = office.asks(&office.lead, &task, "It is done.").await?.id;
    office.declines(&task, &wish).await?;
    // Another no or another right is on screen than the ones that count.
    for (no, number) in [("x", rule), (&*wish, rule + 1)] {
        let said = store.let_rule_count(tap(), &task, (no, number)).await?;
        assert_eq!(said, Tapped::Refused(Refusal::Outdated));
    }
    assert_eq!(
        store.no_to_wish("home", &line(&task)).await?.unwrap().id,
        wish
    );
    done(store.let_rule_count(tap(), &task, (&wish, rule)).await?);
    assert_eq!(store.no_to_wish("home", &line(&task)).await?, None);
    assert_eq!(office.due(&task).await?, None, "it was accepted before");

    // What the owner sends themselves ends it as well.
    let task = office.accepted("C").await?;
    let wish = office.asks(&office.lead, &task, "It is done.").await?.id;
    office.declines(&task, &wish).await?;
    let new = sending(&office.desk.result(&task).await?.unwrap());
    done(store.send(tap(), &task, &new, (None, None)).await?);
    assert_eq!(store.no_to_wish("home", &line(&task)).await?, None);
    Ok(())
}

/// The first try stopped, and Orchard goes on once more by itself. Until it asks for the pull request
/// that is no different from the first one.
#[tokio::test]
async fn a_no_counts_in_the_second_try_too() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let store = &office.desk.store;
    let task = office.accepted("A").await?;
    let of = office.due(&task).await?.expect("covered");
    let new = sending(&of.result);
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    let id = sent.await?.expect("it goes").id;
    assert_eq!(store.may_push("home", (&id, 1)).await?, Ok(()));
    let now = only(store, &task).await?.sending.unwrap();
    assert!(now.allowed.unwrap().wish.is_some(), "a no is not too late");
    assert_eq!(store.may_ask("home", (&id, 1)).await?, Ok(()));
    let half = SendingState::Half {
        why: "GitHub does not answer.".into(),
        seen: String::new(),
    };
    let there = There {
        branch: Some(true),
        request: Some(false),
    };
    store.sent("home", (&id, 1), &half, there).await?;
    let on = store.send_on_by_rule("home", &task, (&id, 1)).await?;
    assert_eq!(on.expect("once more").tries, 2);
    let now = only(store, &task).await?.sending.unwrap();
    let wish = now
        .allowed
        .unwrap()
        .wish
        .expect("the page can still stop it");
    office.declines(&task, &wish).await?;
    let push = store.may_push("home", (&id, 2)).await?;
    assert_eq!(push, Err(Stops::Declined));
    let earlier = store.may_push("home", (&id, 1)).await?;
    assert_eq!(earlier, Err(Stops::Changed));
    let ask = store.may_ask("home", (&id, 2)).await?;
    assert_eq!(ask, Err(Stops::Declined));
    Ok(())
}

#[tokio::test]
async fn a_dropped_task_and_work_that_the_owner_did_not_accept_stay_with_them() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    for (title, by) in [
        (
            "A",
            "role='lead', permission='setting', setting=1, generation=1",
        ),
        ("C", "role='checks', permission='beforehand', beforehand=1"),
    ] {
        let task = office.accepted(title).await?;
        let of = office.due(&task).await?.expect("covered");
        let decided = format!("UPDATE result_decisions SET {by} WHERE result=?");
        let decided = sqlx::query(&decided).bind(&of.result);
        decided.execute(&desk.raw).await?;
        let new = sending(&of.result);
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        assert_eq!(sent.await?, None, "{by}");
    }

    let task = office.accepted("B").await?;
    assert!(office.due(&task).await?.is_some());
    desk.drop(&task).await?;
    assert_eq!(office.due(&task).await?, None);
    Ok(())
}

/// The owner puts accepted work aside and takes it up, or opens its complete initiative again.
async fn rests_after(opened_again: bool) -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.accepted("A").await?;
    let of = office.due(&task).await?.expect("covered");
    if opened_again {
        // To complete it would drop work that is not merged yet.
        desk.merged(&task, true).await?;
        let (it, version) = desk.completes(&task).await?;
        done(store.open_initiative(tap(), &it, version).await?);
    } else {
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
    }
    let because = match opened_again {
        true => CameBack::OpenedAgain,
        false => CameBack::TakenUp,
    };
    office.is_too_late(&of).await?;
    // It can only ask.
    let rests = office.due(&task).await?.expect("a question");
    assert_eq!(rests.came_back, Some(because));
    let new = sending(&rests.result);
    let sent = store
        .send_by_rule("home", &rests, &new, (None, HOW), 5)
        .await?;
    assert_eq!(sent, None, "nobody tapped");
    let at = RestsAt::Task(&task);
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!((rest.because, &rest.then[..]), (because, &[][..]));
    // Nobody asked yet, so no list names it. The tap for such a list is no yes to it.
    let before = as_shown(rest);
    done(
        store
            .let_rules_act(tap(), at, std::slice::from_ref(&before))
            .await?,
    );
    assert_eq!(store.resting_rules("home", at).await?, []);
    assert_eq!(office.due(&task).await?.as_ref(), Some(&rests));
    assert!(!store.asks_before_opening("home", &of.line).await?);

    let asks = (HOW, because.says());
    assert!(store.wait_for_owner("home", &rests, None, asks, 5).await?);
    let wish = office.wish(&task).await?.expect("a question");
    assert_eq!((&wish.state, &*wish.problem), (&WishState::Asks, asks.1));
    assert_eq!(office.due(&task).await?, None, "asked once");
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(
        rest.then,
        [(wish.id.clone(), Would::Open { still_asks: false })]
    );
    assert!(store.asks_before_opening("home", &of.line).await?);
    // Their page showed something else.
    let said = store.let_rules_act(tap(), at, &[before]).await?;
    assert_eq!(said, Tapped::Refused(Refusal::Outdated));

    desk.lets_rules_act(&task).await?;
    let now = office.due(&task).await?.expect("covered again");
    assert_eq!((now.came_back, &now.wish), (None, &None));
    let sent = store
        .send_by_rule("home", &now, &new, (None, HOW), 6)
        .await?;
    assert!(sent.is_some(), "it goes without another tap");
    Ok(())
}

/// Nobody asked for anything when the owner let their rules act, so what an agent asks for after that goes by the right. The
/// owner knew that an agent can.
#[tokio::test]
async fn what_an_agent_asks_for_after_the_tap_goes_by_the_right() -> Result<()> {
    let office = Office::open(Who::Lead).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.accepted("A").await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    desk.lets_rules_act(&task).await?;
    assert_eq!(store.resting_rules("home", RestsAt::Task(&task)).await?, []);
    let wish = office.asks(&office.lead, &task, "It is done.").await?;
    let of = office.due(&task).await?.expect("covered");
    assert_eq!((of.wish, of.came_back), (Some(wish.id), None));
    Ok(())
}

/// The right asked and waits. Then the owner lets only the Lead ask for one, so no page says that it waits for them.
#[tokio::test]
async fn a_page_says_that_the_right_asks_only_while_it_does() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.accepted("A").await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    desk.lets_rules_act_as_listed(&task).await?;
    let of = office.due(&task).await?.expect("a question");
    let asks = (HOW, CameBack::TakenUp.says());
    assert!(store.wait_for_owner("home", &of, None, asks, 5).await?);
    assert!(store.asks_before_opening("home", &of.line).await?);
    for who in [Who::Lead, Who::ByItself] {
        office.allow(who).await?;
        let asks = store.asks_before_opening("home", &of.line).await?;
        assert!(!asks, "a new right goes by itself: {who:?}");
    }
    Ok(())
}

/// Another run hands in the same files and the owner accepts them. The question from before was about the run before it,
/// so the right asks again, and until then no list says that something would be opened.
#[tokio::test]
async fn the_same_files_accepted_again_are_asked_about_again() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.accepted("A").await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let asks = (HOW, CameBack::TakenUp.says());
    let first = office.due(&task).await?.expect("a question");
    assert!(store.wait_for_owner("home", &first, None, asks, 5).await?);
    desk.take_back(&task).await?;
    desk.accept_all(&task).await?;
    let at = RestsAt::Task(&task);
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(rest.then, []);
    desk.lets_rules_act_as_listed(&task).await?;
    let again = office.due(&task).await?.expect("a question");
    assert_eq!(again.came_back, Some(CameBack::TakenUp));
    assert!(store.wait_for_owner("home", &again, None, asks, 6).await?);
    assert_eq!(office.due(&task).await?, None, "asked once");
    let wish = office.wish(&task).await?.expect("a question");
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(rest.then, [(wish.id, Would::Open { still_asks: false })]);
    desk.lets_rules_act(&task).await?;
    let now = office.due(&task).await?.expect("covered again");
    assert_eq!(now.came_back, None);
    Ok(())
}

/// An agent asked for it, and then the right asked itself, because it is opened another way since. The list names that, so the
/// tap is the yes to this work, and nothing from before holds it back.
#[tokio::test]
async fn the_yes_to_what_the_right_asked_is_enough_after_an_agent_asked() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.accepted("A").await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let earlier = office.asks(&office.lead, &task, "It is done.").await?;
    let of = office.due(&task).await?.expect("a question");
    let asks = ("another way", CameBack::TakenUp.says());
    assert!(store.wait_for_owner("home", &of, None, asks, 5).await?);
    let wish = office.wish(&task).await?.expect("a question");
    assert_ne!(wish.id, earlier.id);
    let rest = store.resting_rules("home", RestsAt::Task(&task)).await?;
    assert_eq!(rest[0].then, [(wish.id, Would::Open { still_asks: false })]);
    desk.lets_rules_act_as_listed(&task).await?;
    let now = office.due(&task).await?.expect("covered again");
    assert_eq!((now.came_back, now.wish), (None, None));
    Ok(())
}

/// Orchard knows only later which artifact it opened. If that could be there when the owner let their rules act, no list
/// named what rules would do with it, so they ask first. What came after the tap goes by the rules.
#[tokio::test]
async fn what_is_linked_after_the_tap_asks_if_it_was_there_before() -> Result<()> {
    let half = |request| {
        let (why, seen) = ("It stopped.".into(), String::new());
        let branch = Some(true);
        (SendingState::Half { why, seen }, There { branch, request })
    };
    for (case, asks) in [
        ("opened before", true),
        ("opened before by the owner", true),
        ("past the last question at the tap", true),
        ("cut short, and maybe opened", true),
        ("cut short, and not opened", false),
        ("cut short by the owner, and maybe opened", true),
        ("cut short by the owner, and not opened", false),
        ("cut short by the owner, for one that was open", true),
        ("sent by the owner, and nobody asked for it so far", false),
        ("sent by the owner, and past the last question", true),
        (
            "past the last question, and cut short until another tap",
            false,
        ),
        ("began after the tap", false),
    ] {
        println!("{case}");
        let office = Office::open(Who::ByItself).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let task = office.accepted("A").await?;
        let kind = outside::letters("files");
        let choice = Choice {
            who: Who::ByItself,
            conditions: vec![],
            input: BTreeMap::new(),
            every_hours: None,
            ready: None,
            again: None,
        };
        let rule = NewRule {
            kind: KIND,
            action: "send",
            place: RulePlace::Project,
            choice: Some(&choice),
            says: "Send it.",
            digest: &kind.digest,
            was: 0,
        };
        done(store.set_rule(tap(), &desk.project, rule, 1).await?);
        let sends = async || {
            let of = office.due(&task).await?.expect("covered");
            let new = sending(&of.result);
            let sent = store
                .send_by_rule("home", &of, &new, (None, HOW), 2)
                .await?;
            let sent = sent.expect("it goes");
            Ok::<_, sqlx::Error>((sent.id, sent.tries))
        };
        let opened = async |(id, tries): &(String, i64)| {
            let state = SendingState::Opened {
                number: 7,
                as_sent: true,
                draft: false,
                stood: Stood::Open,
                merged_as: None,
                by_us: true,
                created: false,
            };
            let there = There {
                branch: Some(true),
                request: Some(true),
            };
            store.sent("home", (id, *tries), &state, there).await
        };
        let before = match case.contains("after") {
            true => None,
            false => Some(sends().await?),
        };
        if let Some(sent) = &before {
            let this = (&*sent.0, sent.1);
            if case.contains("by the owner") {
                let own = "UPDATE sendings SET allowed_by=NULL";
                sqlx::query(own).execute(&desk.raw).await?;
            }
            match case {
                _ if case.contains("before") => opened(sent).await?,
                _ if case.contains("last question") => {
                    assert_eq!(store.may_ask("home", this).await?, Ok(()));
                }
                _ if case.contains("nobody asked") => {}
                _ => {
                    let (state, there) = half((!case.contains("maybe")).then_some(false));
                    store.sent("home", this, &state, there).await?;
                }
            }
            if case.contains("was open") {
                let onto = "UPDATE sendings SET onto=7";
                sqlx::query(onto).execute(&desk.raw).await?;
            }
        }
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let at = RestsAt::Task(&task);
        let sent = match before {
            None => {
                desk.lets_rules_act(&task).await?;
                sends().await?
            }
            Some(sent) => {
                let rest = store.resting_rules("home", at).await?.remove(0);
                let goes_on = case.contains("cut short,");
                let goes_on = goes_on.then(|| (sent.0.clone(), Would::GoOn));
                assert_eq!(rest.then, Vec::from_iter(goes_on));
                desk.lets_rules_act_as_listed(&task).await?;
                if case.contains("another tap") {
                    let (state, there) = half(Some(false));
                    store.sent("home", (&sent.0, sent.1), &state, there).await?;
                    let rest = store.resting_rules("home", at).await?.remove(0);
                    assert_eq!(rest.then, [(sent.0.clone(), Would::GoOn)]);
                    desk.lets_rules_act_as_listed(&task).await?;
                }
                sent
            }
        };
        if case.contains("cut short,") || case.contains("another tap") {
            let on = store.send_on_by_rule("home", &task, (&sent.0, sent.1));
            assert!(on.await?.is_some(), "the owner saw that it goes on");
        }
        if !case.contains("before") {
            let tries: i64 = sqlx::query_scalar("SELECT tries FROM sendings")
                .fetch_one(&desk.raw)
                .await?;
            opened(&(sent.0.clone(), tries)).await?;
        }
        let found = FoundSending {
            kind: KIND,
            theirs: "seven",
            place: None,
            title: "Alarms",
            link: None,
        };
        let linked = store.link_sending("home", &sent.0, found, 4).await?;
        assert_eq!(linked, LinkedSending::Linked);
        let id = store.artifacts("home").await?.remove(0).id;
        let because = async || {
            let here = store.rules_here("home", &id, &kind, 5).await?;
            Ok::<_, sqlx::Error>(here[0].came_back)
        };
        let letter = |draft| outside::Letter {
            draft,
            ..Default::default()
        };
        let asked = asks.then_some(CameBack::TakenUp);
        assert_eq!(because().await?, asked);
        outside::see(store, "home", &id, 5, &letter(1)).await?;
        assert_eq!(because().await?, asked, "nobody knows how it was");
        outside::see(store, "home", &id, 6, &letter(2)).await?;
        assert_eq!(because().await?, None, "it is another one than then");
    }
    Ok(())
}

/// The three ways in which the artifact type that opens a pull request is decided anew, in their order.
const DECIDED_ANEW: [&str; 3] = [
    "INSERT INTO kind_overrides(space,kind,number,text,files,set_by,set_at)
        VALUES ('home',?,1,'{}','files','owner',1)",
    "UPDATE kind_overrides SET ended_at=2, ended_by='owner' WHERE kind=?",
    "UPDATE kind_yes SET ended_at=2, ended_by='owner' WHERE kind=?",
];

/// An agent asked for it, so the owner has it already, and no tap for their rules sends it. That stays so if the artifact type
/// that opens it is decided anew.
#[tokio::test]
async fn what_an_agent_asked_for_waits_for_the_owner_after_their_rules_act_again() -> Result<()> {
    for who in [Who::ByItself, Who::Lead] {
        for decided_anew in 0..=DECIDED_ANEW.len() {
            println!("{who:?} {decided_anew}");
            let office = Office::open(who).await?;
            let (desk, store) = (&office.desk, &office.desk.store);
            let kind = (store.create_rule("home", &desk.project).await?.unwrap()).kind;
            if decided_anew == 2 {
                // This one ends what the first one began.
                sqlx::query(DECIDED_ANEW[0])
                    .bind(&kind)
                    .execute(&desk.raw)
                    .await?;
            }
            let (task, wish) = office.asked_before_review().await?;
            let asks = (HOW, CameBack::TakenUp.says());
            let of = office.due(&task).await?.expect("a question");
            let waits = store.wait_for_owner("home", &of, Some(&wish.id), asks, 5);
            assert!(waits.await?);
            if let Some(way) = decided_anew.checked_sub(1) {
                let way = sqlx::query(DECIDED_ANEW[way]).bind(&kind);
                assert_eq!(way.execute(&desk.raw).await?.rows_affected(), 1);
            }
            let at = RestsAt::Task(&task);
            let rest = store.resting_rules("home", at).await?.remove(0);
            let open = (wish.id.clone(), Would::Open { still_asks: true });
            assert_eq!(
                rest.then,
                Vec::from_iter((decided_anew == 0).then_some(open))
            );
            desk.lets_rules_act(&task).await?;
            assert_eq!(office.due(&task).await?, None, "nobody said yes to it");
            let there = office.wish(&task).await?.expect("it stays");
            assert_eq!((&there.id, there.state), (&wish.id, WishState::Asks));
            assert!(!there.problem.is_empty(), "the page says why");
            let again = office.asks(&office.lead, &task, "Really.").await?;
            assert!(!again.problem.is_empty());
            assert_eq!(office.due(&task).await?, None);
        }
    }
    Ok(())
}

/// The owner opened the last step again when they let their rules act, so nothing asked in that moment. The wish of the
/// earlier step still stands, and it waits for their yes once the work is accepted again.
#[tokio::test]
async fn what_an_agent_asked_for_waits_also_if_the_work_was_open_at_the_tap() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let (task, wish) = office.asked_before_review().await?;
    let asks = (HOW, CameBack::TakenUp.says());
    let of = office.due(&task).await?.expect("a question");
    let waits = store.wait_for_owner("home", &of, Some(&wish.id), asks, 5);
    assert!(waits.await?);
    desk.take_back(&task).await?;
    let rest = store.resting_rules("home", RestsAt::Task(&task)).await?;
    assert_eq!(rest[0].then, [], "nothing would be opened now");
    desk.lets_rules_act(&task).await?;
    desk.accept_all(&task).await?;
    assert_eq!(office.due(&task).await?, None, "nobody said yes to it");
    let there = office.wish(&task).await?.expect("it stays");
    assert_eq!((&there.id, there.state), (&wish.id, WishState::Asks));

    // It is out of date, so they take it off the page. Then it holds nothing back any more.
    done(store.put_wish_away(tap(), &task, &wish.id, None).await?);
    let of = office.due(&task).await?.expect("the right counts");
    assert_eq!((of.wish, of.came_back), (None, None));
    Ok(())
}

/// An agent asks while the work was never accepted so far, so nobody could ask the owner about it yet. They let their
/// rules act for something else there, and that is no yes to this.
#[tokio::test]
async fn what_an_agent_asked_for_before_the_work_was_accepted_waits_too() -> Result<()> {
    for who in [Who::ByItself, Who::Lead] {
        println!("{who:?}");
        let office = Office::open(who).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let task = desk.ready("A").await?;
        desk.accept(&task, 0).await?;
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let wish = office.asks(&office.lead, &task, "It is done.").await?;
        assert_eq!((wish.state, wish.is_left), (WishState::Waits, false));
        desk.lets_rules_act(&task).await?;
        let there = office.wish(&task).await?.expect("it stays");
        assert!(there.is_left, "the page says that it waits for their tap");
        // Other words are no other work.
        let wish = office.asks(&office.lead, &task, "Really.").await?;
        assert!(wish.is_left, "it says so still");
        desk.accept_all(&task).await?;
        let there = office.wish(&task).await?.expect("it stays");
        assert_eq!((&there.id, there.state), (&wish.id, WishState::Asks));
        assert!(!there.problem.is_empty(), "the page says why");
        assert_eq!(office.due(&task).await?, None, "nobody said yes to it");
        let asks = store.wishes_that_ask("home").await?;
        assert!(asks.iter().any(|(_, one)| one.id == wish.id));
        // They take the newer words off the page, and those from before hold nothing back in secret.
        done(store.put_wish_away(tap(), &task, &wish.id, None).await?);
        let of = office.due(&task).await?;
        assert_eq!(of.is_some(), who == Who::ByItself);
    }
    Ok(())
}

/// A worker asks before it handed anything in, and once more in other words after the tap.
#[tokio::test]
async fn what_a_worker_says_again_before_its_result_still_waits() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let desk = &office.desk;
    let task = desk.ready("A").await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let worker = done(desk.start(&task, 0).await?).worker;
    office.asks(&worker, &task, "The team reads it.").await?;
    desk.lets_rules_act(&task).await?;
    let again = office.asks(&worker, &task, "Really.").await?;
    assert!(again.is_left && again.files.is_none(), "{again:?}");
    Ok(())
}

/// The Lead asks for the step before it in between, and that is about other work. The worker is still the same run.
#[tokio::test]
async fn what_waits_for_the_owner_does_so_whoever_asks_in_between() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let desk = &office.desk;
    let task = desk.ready("A").await?;
    desk.accept(&task, 0).await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let worker = done(desk.start(&task, 1).await?).worker;
    office.asks(&worker, &task, "The team reads it.").await?;
    desk.lets_rules_act(&task).await?;
    let between = office.asks(&office.lead, &task, "It is done.").await?;
    assert!(between.is_left, "the worker is still at what it asked for");
    let again = office.asks(&worker, &task, "Really.").await?;
    assert!(again.is_left, "{again:?}");
    Ok(())
}

/// When the owner lets their rules act, while an agent asked for something else after the worker did.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Taps {
    BeforeTheLeadAsks,
    BeforeTheHandIn,
    AfterTheHandIn,
    /// They dropped it in between and took it up once more.
    AfterTheNextTakeUp,
}

/// What they do with the question.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Then {
    Dismiss,
    Decline,
    /// Also the one of the Lead, before the worker hands in.
    DismissBoth,
}

/// Nobody knows yet what the worker will hand in when the Lead asks for the step before it. Its files say that they are about
/// the same work or not, and in both cases what was left with the owner is their question.
#[tokio::test]
async fn what_waits_for_the_owner_is_the_question_again_once_the_run_hands_in() -> Result<()> {
    for taps in [
        Taps::BeforeTheLeadAsks,
        Taps::BeforeTheHandIn,
        Taps::AfterTheHandIn,
        Taps::AfterTheNextTakeUp,
    ] {
        for is_same in [true, false] {
            for then in [Then::Dismiss, Then::Decline, Then::DismissBoth] {
                println!("{taps:?} {is_same} {then:?}");
                is_the_question_again(taps, is_same, then).await?;
            }
        }
    }
    Ok(())
}

async fn is_the_question_again(taps: Taps, is_same: bool, then: Then) -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = desk.ready("A").await?;
    let last = desk.phases(&task).await?.len() - 1;
    for position in 0..last {
        desk.accept(&task, position).await?;
    }
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let handed = done(desk.start(&task, last).await?);
    let call = async || {
        let why = "The team reads it.";
        office.calls(&handed.worker, &task, why, "one").await
    };
    let first = call().await?;
    if taps == Taps::BeforeTheLeadAsks {
        desk.lets_rules_act(&task).await?;
    }
    let between = office.asks(&office.lead, &task, "It is done.").await?;
    if taps == Taps::BeforeTheHandIn {
        desk.lets_rules_act(&task).await?;
    }
    let again = call().await?;
    assert_eq!(
        (&again.id, again.state),
        (&first.id, WishState::Old(Old::Replaced)),
        "an answer that got lost changes nothing"
    );
    if then == Then::DismissBoth {
        done(store.put_wish_away(tap(), &task, &between.id, None).await?);
    }
    store.lease(&handed.worker, order().policy).await?;
    let files = if is_same { "base" } else { "other" };
    let result = desk.propose_files(&handed, files).await?;
    if taps == Taps::AfterTheNextTakeUp {
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
    }
    if matches!(taps, Taps::AfterTheHandIn | Taps::AfterTheNextTakeUp) {
        desk.lets_rules_act(&task).await?;
    }
    if then != Then::DismissBoth {
        let waits = office.wish(&task).await?.expect("the one of the Lead");
        assert!(waits.is_left, "nothing opens by itself with it");
    }
    done(desk.decide_files(tap(), &result, files).await?);
    assert_eq!(office.due(&task).await?, None, "nobody said yes to it");
    let there = office.wish(&task).await?.expect("a question");
    let of_lead = is_same && then != Then::DismissBoth;
    let why = if of_lead { &between.why } else { &first.why };
    assert_eq!((&there.why, there.state), (why, WishState::Asks));
    assert!(there.is_left && !there.problem.is_empty(), "{there:?}");
    let asks = store.wishes_that_ask("home").await?;
    assert!(asks.iter().any(|(_, one)| one.id == there.id));
    assert_eq!(office.due(&task).await?, None);
    let same = office.wish(&task).await?.expect("the same");
    assert_eq!(same.id, there.id, "it asks once");
    if then == Then::Decline {
        office.declines(&task, &there.id).await?;
        assert_eq!(office.due(&task).await?, None);
        let there = office.wish(&task).await?.expect("the no");
        assert_eq!(there.state, WishState::Declined, "no older one is back");
        return Ok(());
    }
    done(store.put_wish_away(tap(), &task, &there.id, None).await?);
    assert!(
        office.due(&task).await?.is_some(),
        "nothing holds in secret"
    );
    Ok(())
}

/// What the Lead asked for while the rules rested was the step before, and the last one changed the files. So nothing holds
/// back what is asked for about them, and the page says so.
#[tokio::test]
async fn what_is_left_says_nothing_about_other_files() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = desk.ready("A").await?;
    let last = desk.phases(&task).await?.len() - 1;
    for position in 0..last {
        desk.accept(&task, position).await?;
    }
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    office.asks(&office.lead, &task, "It is done.").await?;
    desk.lets_rules_act(&task).await?;
    let handed = done(desk.start(&task, last).await?);
    store.lease(&handed.worker, order().policy).await?;
    let result = desk.propose_files(&handed, "other").await?;
    let before = office.wish(&task).await?.expect("the first one");
    assert_eq!((before.state, before.is_left), (WishState::Waits, false));
    let newer = office.asks(&office.lead, &task, "Really.").await?;
    assert_eq!((newer.state, newer.is_left), (WishState::Waits, false));
    done(desk.decide_files(tap(), &result, "other").await?);
    let of = office.due(&task).await?.expect("the right counts");
    assert_eq!(of.wish, Some(newer.id));
    Ok(())
}

/// A new right opens nothing for old work, so nothing holds it back there and nobody has to answer an old question.
#[tokio::test]
async fn a_new_right_brings_back_no_question_about_old_work() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = desk.ready("A").await?;
    let last = desk.phases(&task).await?.len() - 1;
    for position in 0..last {
        desk.accept(&task, position).await?;
    }
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let handed = done(desk.start(&task, last).await?);
    office
        .asks(&handed.worker, &task, "The team reads it.")
        .await?;
    desk.lets_rules_act(&task).await?;
    let newer = office.asks(&office.lead, &task, "It is done.").await?;
    store.lease(&handed.worker, order().policy).await?;
    let result = desk.propose_files(&handed, "other").await?;
    done(desk.decide_files(tap(), &result, "other").await?);
    office.allow(Who::ByItself).await?;
    assert_eq!(office.due(&task).await?, None);
    assert_eq!(office.wish(&task).await?.expect("asked").id, newer.id);
    Ok(())
}

/// Something else holds back these files, and what is left with the owner is about others. So there is nothing to ask again,
/// in whatever round.
#[tokio::test]
async fn nobody_asks_again_for_what_another_reason_holds_back() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = desk.ready("A").await?;
    let last = desk.phases(&task).await?.len() - 1;
    for position in 0..last {
        desk.accept(&task, position).await?;
    }
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    office.asks(&office.lead, &task, "It is done.").await?;
    desk.lets_rules_act(&task).await?;
    let hands_in = async || {
        let handed = done(desk.start(&task, last).await?);
        store.lease(&handed.worker, order().policy).await?;
        let result = desk.propose_files(&handed, "other").await?;
        done(desk.decide_files(tap(), &result, "other").await?);
        Ok::<_, sqlx::Error>(())
    };
    hands_in().await?;
    let of = office.due(&task).await?.expect("the right counts");
    let why = (HOW, "No check ran on it.");
    assert!(
        store
            .wait_for_owner("home", &of, of.wish.as_deref(), why, 5)
            .await?
    );
    // Also as if somebody asked for another step since.
    for state in ["replaced", "open"] {
        let sql = "UPDATE create_wishes SET state=?1, ended_by=iif(?1='open',NULL,'lead'),
            ended_at=iif(?1='open',NULL,1) WHERE problem='No check ran on it.'";
        let set = sqlx::query(sql).bind(state).execute(&desk.raw).await?;
        assert_eq!(set.rows_affected(), 1);
        assert!(!store.ask_what_is_left("home").await?, "{state}");
    }
    desk.take_back(&task).await?;
    hands_in().await?;
    let before = office.wish(&task).await?;
    assert!(!store.ask_what_is_left("home").await?);
    assert_eq!(office.due(&task).await?, None);
    assert_eq!(office.wish(&task).await?, before);
    Ok(())
}

/// The worker asked while the rules rested and stopped before it handed anything in. No other run hands in for it, so the
/// page promises no tap for what the Lead asks for.
#[tokio::test]
async fn a_run_that_ended_without_a_result_leaves_nothing() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let desk = &office.desk;
    let task = desk.ready("A").await?;
    desk.accept(&task, 0).await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let worker = done(desk.start(&task, 1).await?).worker;
    office.asks(&worker, &task, "The team reads it.").await?;
    desk.lets_rules_act(&task).await?;
    let wish = office.asks(&office.lead, &task, "It is done.").await?;
    assert!(wish.is_left, "it is still at work");
    desk.asks(&worker).await?;
    let wish = office.wish(&task).await?.expect("the same");
    assert_eq!((wish.state, wish.is_left), (WishState::Waits, false));
    Ok(())
}

/// They said no to it, and then that their right counts again for what comes. So what the worker hands in is opened.
#[tokio::test]
async fn a_no_that_is_taken_back_leaves_no_question() -> Result<()> {
    for rests_at_the_no in [false, true] {
        println!("{rests_at_the_no}");
        let office = Office::open(Who::ByItself).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let task = desk.ready("A").await?;
        let last = desk.phases(&task).await?.len() - 1;
        for position in 0..last {
            desk.accept(&task, position).await?;
        }
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let handed = done(desk.start(&task, last).await?);
        office
            .asks(&handed.worker, &task, "The team reads it.")
            .await?;
        if !rests_at_the_no {
            desk.lets_rules_act(&task).await?;
        }
        let wish = office.asks(&handed.worker, &task, "Really.").await?;
        office.declines(&task, &wish.id).await?;
        let number = office.number().await?;
        done(
            store
                .let_rule_count(tap(), &task, (&wish.id, number))
                .await?,
        );
        if rests_at_the_no {
            desk.lets_rules_act(&task).await?;
        }
        desk.finish(&handed).await?;
        assert!(office.due(&task).await?.is_some(), "the right counts");
    }
    Ok(())
}

/// The no was to an earlier run, and another worker asked since. That one has no answer, whatever the Lead asked for after it.
#[tokio::test]
async fn an_old_no_that_is_taken_back_is_no_answer_to_a_newer_run() -> Result<()> {
    for after_the_tap in [false, true] {
        println!("{after_the_tap}");
        let office = Office::open(Who::ByItself).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let task = desk.ready("A").await?;
        let last = desk.phases(&task).await?.len() - 1;
        for position in 0..last {
            desk.accept(&task, position).await?;
        }
        let asks_and_hands_in = async |why: &str, is_new: bool| {
            let handed = done(desk.start(&task, last).await?);
            store.lease(&handed.worker, order().policy).await?;
            let wish = office.asks(&handed.worker, &task, why).await?;
            if is_new {
                office.asks(&office.lead, &task, "It is done.").await?;
            } else {
                office.declines(&task, &wish.id).await?;
            }
            Ok::<_, sqlx::Error>((wish, desk.propose_files(&handed, "other").await?))
        };
        let (no, result) = asks_and_hands_in("The team reads it.", false).await?;
        done(desk.decide_files(tap(), &result, "other").await?);
        desk.take_back(&task).await?;
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let (newer, result) = asks_and_hands_in("The team waits.", true).await?;
        let number = office.number().await?;
        if after_the_tap {
            desk.lets_rules_act(&task).await?;
        }
        done(store.let_rule_count(tap(), &task, (&no.id, number)).await?);
        if !after_the_tap {
            desk.lets_rules_act(&task).await?;
        }
        done(desk.decide_files(tap(), &result, "other").await?);
        assert_eq!(office.due(&task).await?, None, "nobody said yes to it");
        let there = office.wish(&task).await?.expect("a question");
        assert_eq!((there.why, there.state), (newer.why, WishState::Asks));
    }
    Ok(())
}

/// The owner took the step back whose agent asked, so its next run has nothing to do with that question.
#[tokio::test]
async fn what_an_earlier_run_left_is_no_question_again() -> Result<()> {
    for files in ["base", "other"] {
        println!("{files}");
        let office = Office::open(Who::ByItself).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let task = desk.ready("A").await?;
        let last = desk.phases(&task).await?.len() - 1;
        for position in 0..last {
            desk.accept(&task, position).await?;
        }
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let hands_in = async |asks: bool| {
            let handed = done(desk.start(&task, last).await?);
            store.lease(&handed.worker, order().policy).await?;
            if asks {
                let why = "The team reads it.";
                office.asks(&handed.worker, &task, why).await?;
                desk.lets_rules_act(&task).await?;
            }
            let result = desk.propose_files(&handed, files).await?;
            done(desk.decide_files(tap(), &result, files).await?);
            Ok::<_, sqlx::Error>(())
        };
        hands_in(true).await?;
        desk.take_back(&task).await?;
        let newer = office.asks(&office.lead, &task, "It is done.").await?;
        assert!(!newer.is_left, "it is about the step before");
        hands_in(false).await?;
        assert_eq!(office.wish(&task).await?.expect("asked").id, newer.id);
        assert!(office.due(&task).await?.is_some(), "the right counts");
    }
    Ok(())
}

/// The owner opened it themselves, so no right opens another one and nothing waits for them.
#[tokio::test]
async fn what_the_owner_sent_is_no_question_again() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let (task, before) = office.asked_before_review().await?;
    let wish = office.asks(&office.lead, &task, "Really.").await?;
    assert_ne!(wish.id, before.id);
    desk.lets_rules_act(&task).await?;
    let result = desk.result(&task).await?.expect("accepted");
    let new = sending(&result);
    done(
        store
            .send(tap(), &task, &new, (None, Some(&wish.id)))
            .await?,
    );
    desk.take_back(&task).await?;
    desk.accept_all(&task).await?;
    assert_eq!(office.due(&task).await?, None);
    let there = office.wish(&task).await?.expect("sent");
    assert_eq!((there.id, there.state), (wish.id, WishState::Sent));
    Ok(())
}

/// That is only for what an agent asked while the rules rested. What came before or after goes by the rules.
#[tokio::test]
async fn what_was_asked_at_another_time_is_no_question_again() -> Result<()> {
    for after_tap in [false, true] {
        println!("{after_tap}");
        let office = Office::open(Who::ByItself).await?;
        let desk = &office.desk;
        let task = desk.ready("A").await?;
        let last = desk.phases(&task).await?.len() - 1;
        for position in 0..last {
            desk.accept(&task, position).await?;
        }
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        if after_tap {
            desk.lets_rules_act(&task).await?;
        }
        let handed = done(desk.start(&task, last).await?);
        office
            .asks(&handed.worker, &task, "The team reads it.")
            .await?;
        let between = office.asks(&office.lead, &task, "It is done.").await?;
        if !after_tap {
            // The task came back only after both.
            sqlx::query("UPDATE resting_rules SET (at,began)=(SELECT max(turn)+1, max(turn)+1 FROM create_wishes)")
                .execute(&desk.raw)
                .await?;
            office.end_wish(&between).await?;
            desk.lets_rules_act(&task).await?;
        }
        desk.finish(&handed).await?;
        assert!(office.due(&task).await?.is_some(), "the right counts");
    }
    Ok(())
}

/// What was left with the owner was the wish of that run. Another one hands in the same files, and the right counts for
/// them as for any others, whatever was decided in between.
#[tokio::test]
async fn what_was_left_with_the_owner_holds_back_no_later_run() -> Result<()> {
    for decided_anew in 0..=DECIDED_ANEW.len() {
        println!("{decided_anew}");
        let office = Office::open(Who::ByItself).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let kind = (store.create_rule("home", &desk.project).await?.unwrap()).kind;
        if decided_anew == 2 {
            // This one ends what the first one began.
            let first = sqlx::query(DECIDED_ANEW[0]).bind(&kind);
            first.execute(&desk.raw).await?;
        }
        let task = office.accepted("A").await?;
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let wish = office.asks(&office.lead, &task, "It is done.").await?;
        let asks = (HOW, CameBack::TakenUp.says());
        let of = office.due(&task).await?.expect("a question");
        let waits = store.wait_for_owner("home", &of, Some(&wish.id), asks, 5);
        assert!(waits.await?);
        if decided_anew == 0 {
            desk.lets_rules_act(&task).await?;
        }
        desk.take_back(&task).await?;
        desk.accept_all(&task).await?;
        if let Some(way) = decided_anew.checked_sub(1) {
            let way = sqlx::query(DECIDED_ANEW[way]).bind(&kind);
            assert_eq!(way.execute(&desk.raw).await?.rows_affected(), 1);
        }
        let of = office.due(&task).await?.expect("the right counts for it");
        let rests = (decided_anew > 0).then_some(CameBack::TakenUp);
        assert_eq!((&of.wish, of.came_back), (&None, rests));
        if decided_anew == 0 {
            let again = office.asks(&office.lead, &task, "Really.").await?;
            assert!(!again.is_left, "it is the wish of that run");
        }
    }
    Ok(())
}

/// With the right goes what it asked. What an agent asked for stays, and only for its own reason.
#[tokio::test]
async fn the_question_goes_with_the_right() -> Result<()> {
    for because in [CameBack::TakenUp, CameBack::OpenedAgain] {
        let office = Office::open(Who::ByItself).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let task = office.accepted("A").await?;
        desk.drop(&task).await?;
        desk.take_up(&task).await?;
        let rests = office.due(&task).await?.expect("a question");
        let asks = (HOW, because.says());
        assert!(store.wait_for_owner("home", &rests, None, asks, 5).await?);
        office.allow(Who::ByItself).await?;
        let wish = office.wish(&task).await?.expect("there was one");
        assert_eq!(
            (&wish.state, &*wish.problem),
            (&WishState::Old(Old::Replaced), "")
        );
        let rest = store.resting_rules("home", RestsAt::Task(&task)).await?;
        assert_eq!(rest[0].then, [], "a new right opens nothing for old work");
    }
    Ok(())
}

/// Nobody opens anything there in the old way after the owner decided anew about the artifact type that does it.
#[tokio::test]
async fn the_question_goes_when_the_kind_that_opens_is_decided_anew() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let kind = (store.create_rule("home", &desk.project).await?.unwrap()).kind;
    let task = office.accepted("A").await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    for way in DECIDED_ANEW {
        let rests = office.due(&task).await?.expect("a question");
        let asks = (HOW, CameBack::TakenUp.says());
        assert!(store.wait_for_owner("home", &rests, None, asks, 5).await?);
        sqlx::query(way).bind(&kind).execute(&desk.raw).await?;
        let rest = store.resting_rules("home", RestsAt::Task(&task)).await?;
        assert_eq!(rest[0].then, [], "{way}");
        assert!(office.due(&task).await?.is_some(), "it asks anew: {way}");
    }
    Ok(())
}

/// The owner opens it themselves, whatever rests, and that is no yes to their rules.
#[tokio::test]
async fn the_owner_sends_what_came_back_without_letting_their_rules_act() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.accepted("A").await?;
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let rests = office.due(&task).await?.expect("a question");
    let asks = (HOW, CameBack::TakenUp.says());
    assert!(store.wait_for_owner("home", &rests, None, asks, 5).await?);
    let wish = office.wish(&task).await?.expect("a question").id;
    let new = sending(&rests.result);
    done(store.send(tap(), &task, &new, (None, Some(&wish))).await?);
    let rest = store.resting_rules("home", RestsAt::Task(&task)).await?;
    assert_eq!((rest.len(), rest[0].then.len()), (1, 0));
    Ok(())
}

/// What spoke against it before stays with the owner, also once their rules act again.
#[tokio::test]
async fn letting_rules_act_is_no_yes_to_what_was_asked_for_another_reason() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.accepted("A").await?;
    let of = office.due(&task).await?.expect("covered");
    let asks = (HOW, "A check did not pass.");
    assert!(store.wait_for_owner("home", &of, None, asks, 5).await?);
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    desk.lets_rules_act(&task).await?;
    assert_eq!(office.due(&task).await?, None);
    let wish = office.wish(&task).await?.expect("still asked");
    assert_eq!(wish.problem, "A check did not pass.");
    Ok(())
}

#[tokio::test]
async fn letting_rules_act_only_opens_the_changes_that_were_shown() -> Result<()> {
    let mut office = Office::open(Who::ByItself).await?;
    let desk = &office.desk;
    let task = desk.ready("Two").await?;
    desk.another_change(&task).await?;
    for position in 0..6 {
        desk.accept(&task, position).await?;
    }
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    let store = &desk.store;
    let at = RestsAt::Task(&task);
    let old = as_shown(store.resting_rules("home", at).await?.remove(0));
    let due = store.to_create("home").await?;
    assert_eq!(due.len(), 2);
    let asks = (HOW, CameBack::TakenUp.says());
    assert!(store.wait_for_owner("home", &due[0], None, asks, 5).await?);
    let stale = store.let_rules_act(tap(), at, &[old]).await?;
    assert_eq!(stale, Tapped::Refused(Refusal::Outdated));
    let rest = store.resting_rules("home", at).await?.remove(0);
    assert_eq!(rest.then.len(), 1);
    let shown = [as_shown(rest)];
    let yes = tap();
    done(store.let_rules_act(yes, at, &shown).await?);
    office.desk.restart().await?;
    let store = &office.desk.store;
    assert_eq!(
        store.let_rules_act(yes, at, &shown).await?,
        Tapped::Repeat(task.clone())
    );
    let after = store.to_create("home").await?;
    assert_eq!(after.len(), 2);
    for one in &after {
        assert_eq!(one.came_back.is_none(), one.line == due[0].line);
    }
    assert!(store.wait_for_owner("home", &due[1], None, asks, 6).await?);
    assert_eq!(store.resting_rules("home", at).await?[0].then.len(), 1);
    assert!(!store.asks_before_opening("home", &due[0].line).await?);
    assert!(store.asks_before_opening("home", &due[1].line).await?);
    office.desk.lets_rules_act(&task).await?;
    let all = store.to_create("home").await?;
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|one| one.came_back.is_none()));
    Ok(())
}

#[tokio::test]
async fn a_right_rests_for_a_task_that_is_taken_up_again() -> Result<()> {
    rests_after(false).await
}

#[tokio::test]
async fn a_right_rests_for_the_tasks_of_an_initiative_that_is_opened_again() -> Result<()> {
    rests_after(true).await
}

/// An artifact type can call an action of its own as the right to open something is called here.
#[tokio::test]
async fn an_action_with_the_same_name_keeps_its_own_rules() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (project, store) = (&office.desk.project, &office.desk.store);
    let choice = Choice {
        who: Who::ByItself,
        conditions: vec![],
        input: Default::default(),
        every_hours: None,
        ready: None,
        again: None,
    };
    let rule = |was, digest| NewRule {
        kind: "tide/ticket",
        action: "create",
        place: RulePlace::Project,
        choice: Some(&choice),
        says: "It makes a ticket.",
        digest,
        was,
    };
    let numbers = async || -> Result<Vec<i64>> {
        let there = store.rules("home", project).await?;
        Ok(there.iter().map(|one| one.number).collect())
    };
    done(store.set_rule(tap(), project, rule(0, "a"), 5).await?);
    assert_eq!((office.number().await?, numbers().await?), (1, vec![2]));
    // Each of them changes and ends alone.
    done(store.set_rule(tap(), project, rule(2, "b"), 5).await?);
    assert_eq!((office.number().await?, numbers().await?), (1, vec![3]));
    office.allow(Who::Worker).await?;
    assert_eq!((office.number().await?, numbers().await?), (4, vec![3]));
    office.allow(Who::Owner).await?;
    assert_eq!((office.number().await?, numbers().await?), (0, vec![3]));
    office.allow(Who::ByItself).await?;
    // The artifact type whose right this is can have such an action after an update.
    let of_its_kind = NewRule {
        kind: KIND,
        ..rule(0, "a")
    };
    done(store.set_rule(tap(), project, of_its_kind, 5).await?);
    let none = NewRule {
        choice: None,
        ..rule(3, "b")
    };
    done(store.set_rule(tap(), project, none, 5).await?);
    assert_eq!((office.number().await?, numbers().await?), (5, vec![6]));
    Ok(())
}

/// The right names an artifact type whose newer version has such an action. It is no yes to that one.
#[tokio::test]
async fn the_right_does_nothing_with_what_is_there_already() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = desk.ready("A").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let letter = outside::Letter::default();
    let id = (outside::followed(store, "home", &phase, &letter).await?).artifact;
    let mut kind = outside::letters("files");
    let create = outside::as_the_kind_has_it("create", "files");
    kind.acts.insert("create".into(), create);
    assert!(!store.acts_by_itself("home").await?);
    let here = store.rules_here("home", &id, &kind, 1).await?;
    assert!(here.is_empty(), "{here:?}");

    let there = store.artifact("home", &id).await?.unwrap().artifact;
    let none = Values::new();
    let words = ActionWords {
        title: "Create".into(),
        changes: String::new(),
        protects: String::new(),
        risk: None,
        acts_as: None,
        seen_by_others: false,
        can_be_undone: false,
    };
    let new = NewAction {
        artifact: &id,
        action: "create",
        runs: "create",
        given: &none,
        input: &none,
        version: "draft-0",
        reading: there.reading,
        shown: "files",
        kind: &kind,
        words: &words,
        operation: "one",
        proposal: None,
        again_of: None,
        names: &[],
        places: &[],
        tasks: &[],
        retry_of: None,
    };
    done(store.begin_action(tap(), new, 1).await?);
    let grounds: i64 = sqlx::query_scalar("SELECT count(*) FROM rule_grounds")
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(grounds, 0, "no rule could have done that");

    desk.accept_all(&task).await?;
    desk.merged(&task, true).await?;
    let far = 24 * 60 * 60 * 1000;
    assert_eq!(store.to_look("home", far).await?, []);
    Ok(())
}

#[tokio::test]
async fn disconnect_ends_the_right_and_reconnect_retires_one_left_by_an_older_host() -> Result<()> {
    for legacy in [false, true] {
        let office = Office::open(Who::ByItself).await?;
        let (store, project) = (&office.desk.store, &office.desk.project);
        let at = store.projects("home").await?.remove(0).upstream.unwrap();
        let task = office.accepted("Before").await?;
        let chosen = office.due(&task).await?.unwrap();
        let disconnect = tap();
        if legacy {
            sqlx::query("DELETE FROM upstreams WHERE space='home' AND project=?")
                .bind(project)
                .execute(&office.desk.raw)
                .await?;
        } else {
            let stale = store.set_upstream(tap(), project, None, None).await?;
            assert_eq!(stale, Tapped::Refused(Refusal::Outdated));
            assert_eq!(office.number().await?, chosen.rule.number());
            done(
                store
                    .set_upstream(disconnect, project, None, Some(&at))
                    .await?,
            );
            assert_eq!(office.number().await?, 0);
        }
        done(store.set_upstream(tap(), project, Some(&at), None).await?);
        assert_eq!(office.number().await?, 0);
        office.is_too_late(&chosen).await?;
        office.allow(Who::ByItself).await?;
        if !legacy {
            let again = store
                .set_upstream(disconnect, project, None, Some(&at))
                .await?;
            assert!(matches!(again, Tapped::Repeat(_)));
        }
        assert!(office.number().await? > chosen.rule.number());
        assert_eq!(office.due(&task).await?, None);
    }
    Ok(())
}

#[tokio::test]
async fn reconnecting_cannot_resume_a_sending_under_the_old_rule() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (store, project) = (&office.desk.store, &office.desk.project);
    let at = store.projects("home").await?.remove(0).upstream.unwrap();
    let task = office.accepted("On the way").await?;
    let of = office.due(&task).await?.unwrap();
    let new = sending(&of.result);
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    let id = sent.await?.unwrap().id;
    done(store.set_upstream(tap(), project, None, Some(&at)).await?);
    done(store.set_upstream(tap(), project, Some(&at), None).await?);
    assert_eq!(
        store.may_push("home", (&id, 1)).await?,
        Err(Stops::RuleEnded)
    );
    assert_eq!(
        store.may_ask("home", (&id, 1)).await?,
        Err(Stops::RuleEnded)
    );
    Ok(())
}

#[tokio::test]
async fn a_choice_prepared_while_connected_cannot_be_saved_after_disconnect() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (store, project) = (&office.desk.store, &office.desk.project);
    let at = store.projects("home").await?.remove(0).upstream.unwrap();
    let right = Right {
        who: Who::ByItself,
        draft: true,
        words: false,
        bound: Bound::default(),
    };
    let new = Some((&right, "Without me.", KIND, "digest"));
    done(store.set_upstream(tap(), project, None, Some(&at)).await?);
    let late = store.set_create_rule(tap(), project, new, 0, 1).await?;
    assert_eq!(late, Tapped::Refused(Refusal::Outdated));
    assert_eq!(office.number().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_later_request_cannot_publish_an_only_accept_result() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let desk = &office.desk;
    let task = desk.ready("Reserve publication").await?;
    let last = PHASES.len() - 1;
    for position in 0..last {
        desk.accept(&task, position).await?;
    }
    let handed = done(desk.start(&task, last).await?);
    desk.store.lease(&handed.worker, order().policy).await?;
    let result = desk.propose(&handed).await?;
    let request = office.asks(&office.lead, &task, "Open it.").await?;
    office.declines(&task, &request.id).await?;
    let only = orchard_store::Decide {
        touched: None,
        result: &result,
        commit: "base",
        publication: 1,
        checks: &[],
        verdict: orchard_store::Verdict::OnlyAccept {
            despite_checks: false,
        },
        note: "",
    };
    done(desk.store.decide(tap(), only).await?);
    let rule = office.number().await?;
    done(
        desk.store
            .let_rule_count(tap(), &task, (&request.id, rule))
            .await?,
    );
    assert_eq!(office.due(&task).await?, None);
    office.allow(Who::ByItself).await?;
    let wish = office.asks(&office.lead, &task, "Please publish.").await?;
    assert_eq!(wish.state, WishState::Asks);
    assert_eq!(office.due(&task).await?, None);
    desk.take_back(&task).await?;
    let replacement = desk.accept_all(&task).await?;
    assert_ne!(result, replacement);
    assert_eq!(office.due(&task).await?.unwrap().result, replacement);
    Ok(())
}

#[tokio::test]
async fn old_acceptances_keep_their_publication_setting() -> Result<()> {
    let mut office = Office::open(Who::ByItself).await?;
    let task = office.accepted("Before the upgrade").await?;
    let before = office.due(&task).await?.unwrap();
    sqlx::raw_sql("ALTER TABLE result_decisions DROP COLUMN only_accept; PRAGMA user_version=74;")
        .execute(&office.desk.raw)
        .await?;
    office.desk.restart().await?;
    assert_eq!(office.due(&task).await?, Some(before));
    Ok(())
}

/// With the approval of a design, for its own task alone.
const DRAFTS: &str = "It opens a draft.";
const ADDRESS: &str = "https://github.com/tide/timer/pull/7";
/// Where the same one is after its repository got another name.
const RENAMED: &str = "https://github.com/tide/clock/pull/7";
const OTHER_KIND: &str = "card";
const PRINT: &str = "print";

fn kind() -> OfKind {
    outside::unfinished_letters("files")
}

fn words() -> ActionWords {
    ActionWords {
        title: "Print it".into(),
        changes: String::new(),
        protects: String::new(),
        risk: None,
        acts_as: None,
        seen_by_others: false,
        can_be_undone: false,
    }
}

fn right(bound: &Bound) -> DraftRight<'_> {
    DraftRight {
        bound,
        kind: KIND,
        digest: "digest",
        says: DRAFTS,
    }
}

impl Office {
    /// A task whose first phase changes files and whose others only read, approved with that right.
    async fn drafts(&self, title: &str) -> Result<String> {
        let task = self.desk.task(title).await?;
        let reads = sqlx::query("UPDATE phases SET read_only=1 WHERE task=? AND position>1");
        reads.bind(&task).execute(&self.desk.raw).await?;
        self.desk
            .approve_with(&task, Some(right(&Bound::default())))
            .await?;
        Ok(task)
    }

    /// These phases are accepted too, with these files. Gives the last result.
    async fn accepts_the_rest(&self, task: &str, all: &[usize], files: &str) -> Result<String> {
        let (desk, store) = (&self.desk, &self.desk.store);
        let mut last = None;
        for position in all {
            let handed = done(desk.start_from(task, *position, files).await?);
            store.lease(&handed.worker, order().policy).await?;
            let result = desk.propose_files(&handed, files).await?;
            done(desk.decide(store, tap(), &result).await?);
            last = Some(result);
        }
        Ok(last.unwrap())
    }

    /// The first phase is done again, after the owner went on without the others.
    async fn takes_back(&self, task: &str, result: &str) -> Result<()> {
        let store = &self.desk.store;
        let left_out = only(store, task).await?.left_out;
        let undoes = Undoes {
            publication: 1,
            left_out: left_out.as_ref().map(|one| &*one.id),
            ..Undoes::default()
        };
        done(store.reopen(tap(), result, undoes, "Again").await?);
        Ok(())
    }

    async fn leaves_out_the_rest(&self, task: &str) -> Result<()> {
        let store = &self.desk.store;
        let rest = only(store, task).await?.rest;
        done(store.leave_out(tap(), task, &rest.unwrap()).await?);
        Ok(())
    }

    /// The result that what was sent for this task counts as.
    async fn stands_for(&self, task: &str) -> Result<String> {
        let one = only(&self.desk.store, task).await?.sending;
        Ok(one.unwrap().what.result)
    }

    /// The draft of this task becomes its artifact.
    async fn is_linked(&self, id: &str) -> Result<()> {
        let found = FoundSending {
            kind: KIND,
            theirs: "7",
            place: Some("tide/timer"),
            title: "Alarms",
            link: Some(ADDRESS),
        };
        let linked = self.desk.store.link_sending("home", id, found, 5).await?;
        assert_eq!(linked, LinkedSending::Linked);
        Ok(())
    }

    /// The link of this task that came last.
    async fn link_of(&self, task: &str) -> Result<LinkView> {
        let mut all = self.desk.store.news_of_task("home", task).await?;
        Ok(all.pop().expect("it is linked").link)
    }

    async fn grant_change(&self, task: &str, id: &str) -> Result<()> {
        let store = &self.desk.store;
        let link = store
            .artifact("home", id)
            .await?
            .unwrap()
            .artifact
            .links
            .into_iter()
            .find(|l| l.task == task)
            .unwrap();
        let access = store.link_access("home", id, task, &kind()).await?.unwrap();
        assert_eq!(access.change, Some(false));
        let change = orchard_store::AccessChange {
            link: link.id,
            number: link.number,
            shown: access.shown,
            action: "change".into(),
            allow: true,
        };
        done(store.set_access(tap(), &change, &kind(), 8).await?);
        Ok(())
    }

    /// The owner adds it by hand, whatever it is for them. `link` is empty if it has none.
    async fn adds(&self, task: &str, kind: &str, theirs: &str, link: &str) -> Result<String> {
        let mut new = outside::letter(theirs, task);
        (new.kind, new.link) = (kind, Some(link).filter(|link| !link.is_empty()));
        let ids = done(self.desk.store.link_artifact(tap(), new, 5000).await?);
        Ok(ids.artifact)
    }

    /// A look finds this commit at this address, and says whether it is a draft if anybody can. It
    /// knows nothing of before, so what Orchard remembers has to be enough.
    async fn reads(&self, id: &str, at: &str, commit: &str, draft: Option<bool>) -> Result<()> {
        let again = draft.map(|_| 0);
        self.reads_all(id, at, commit, (draft, draft, again)).await
    }

    /// The same with what GitHub keeps: whether it is a draft, whether it ever was one, and how often it
    /// was made one again. `at` is empty if the artifact type gives no address.
    async fn reads_all(
        &self,
        id: &str,
        at: &str,
        commit: &str,
        (draft, ever, again): (Option<bool>, Option<bool>, Option<u32>),
    ) -> Result<()> {
        self.reads_in(id, at, commit, (draft, ever, again), Some("tide/timer"))
            .await
    }

    async fn reads_in(
        &self,
        id: &str,
        at: &str,
        commit: &str,
        (draft, ever, again): (Option<bool>, Option<bool>, Option<u32>),
        place: Option<&'static str>,
    ) -> Result<()> {
        let mut look = outside::Letter {
            place,
            ..Default::default()
        }
        .look();
        look.link = Some(at.to_owned()).filter(|at| !at.is_empty());
        look.reading.version = commit.into();
        let says = [
            ("unfinished", draft.map(Value::YesNo)),
            ("ever_unfinished", ever.map(Value::YesNo)),
            ("unfinished_again", again.map(|n| Value::Number(n.into()))),
        ];
        let says = says
            .into_iter()
            .filter_map(|(name, one)| Some((name.to_owned(), one?)));
        look.reading.fields.extend(says);
        outside::see_as(&self.desk.store, ("home", id), 6000, &kind(), &look).await?;
        Ok(())
    }

    /// From now on something happens by itself in this project, at whatever is not signed.
    async fn lets_print(&self, project: &str) -> Result<()> {
        let choice = Choice {
            who: Who::ByItself,
            conditions: vec![Condition {
                of: Of::Field("signed".into()),
                test: Test::Is(Value::YesNo(false)),
            }],
            input: Default::default(),
            every_hours: None,
            ready: None,
            again: None,
        };
        for kind in [KIND, OTHER_KIND] {
            let new = NewRule {
                kind,
                action: PRINT,
                place: RulePlace::Project,
                choice: Some(&choice),
                says: "If it is not signed",
                digest: "files",
                was: 0,
            };
            done(self.desk.store.set_rule(tap(), project, new, 1).await?);
        }
        Ok(())
    }

    /// The tasks for which that would happen right now.
    async fn acts(&self) -> Result<Vec<String>> {
        let (store, none) = (&self.desk.store, Values::new());
        let mut all = Vec::new();
        for there in store.artifacts("home").await? {
            for here in store.rules_here("home", &there.id, &kind(), 9).await? {
                let (choice, now) = (&here.rule.choice, here.standing);
                let may = choice.allows(Asker::Orchard, &none, &here.fields, now, None);
                all.extend(may.ok().map(|_| here.task));
            }
        }
        all.sort();
        Ok(all)
    }

    async fn nothing_acts(&self, when: &str) -> Result<()> {
        let all = self.acts().await?;
        assert!(all.is_empty(), "{when}: a rule acts for {all:?}");
        Ok(())
    }

    /// The same as a real try, which writes it down.
    async fn begins(&self, task: &str, id: &str) -> Result<Allowed> {
        let look = sqlx::query_scalar("SELECT kept FROM artifacts WHERE id=?").bind(id);
        let words = words();
        let wanted = ByRule {
            look: look.fetch_one(&self.desk.raw).await?,
            what: ToActFor {
                artifact: id,
                action: PRINT,
                task,
                draft: None,
            },
            kind: &kind(),
            operation: id,
            words: &|given, _| Ok((given.clone(), words.clone())),
        };
        self.desk.store.begin_by_rule("home", wanted, 9).await
    }

    /// A look at this time finds the commit that was sent, which was a draft at least once.
    async fn sees(&self, id: &str, kind: &OfKind, link: &str, at: i64, draft: bool) -> Result<()> {
        let mut look = outside::Letter {
            place: Some("tide/timer"),
            ..Default::default()
        }
        .look();
        (look.link, look.reading.version) = (Some(link.into()), "sent".into());
        look.reading.fields.extend([
            ("unfinished".to_owned(), Value::YesNo(draft)),
            ("ever_unfinished".to_owned(), Value::YesNo(true)),
            ("unfinished_again".to_owned(), Value::Number(0.0)),
        ]);
        outside::see_as(&self.desk.store, ("home", id), at, kind, &look).await?;
        Ok(())
    }

    /// The owner says yes to this commit after it was a draft.
    async fn says_yes(&self, id: &str, commit: &str) -> Result<Tapped<()>> {
        let there = self.desk.store.artifact("home", id).await?.unwrap();
        self.says_yes_to(id, commit, there.artifact.draft.again)
            .await
    }

    /// The same with how often it was a draft again on screen.
    async fn says_yes_to(&self, id: &str, commit: &str, again: i64) -> Result<Tapped<()>> {
        self.says_yes_for(id, commit, again, &self.tasks_at(id).await?)
            .await
    }

    /// Those whose rules act there.
    async fn tasks_at(&self, id: &str) -> Result<Vec<String>> {
        let there = self.desk.store.artifact("home", id).await?.unwrap();
        let links = there.artifact.links.into_iter().filter(|one| one.confirmed);
        Ok(links.map(|one| one.task).collect())
    }

    /// They read only what the rules of these tasks do.
    async fn says_yes_for(
        &self,
        id: &str,
        commit: &str,
        again: i64,
        tasks: &[String],
    ) -> Result<Tapped<()>> {
        let yes = DraftYes {
            artifact: id,
            version: commit,
            reading: 0,
            again,
            names: &["Print it".into()],
            places: &[],
            tasks,
            kind: &kind(),
        };
        self.desk.store.say_yes_after_draft(tap(), yes, 9).await
    }

    /// The owner makes it ready with the commit on screen.
    async fn finishes(&self, id: &str) -> Result<Tapped<String>> {
        self.finishes_as(id, &kind()).await
    }

    async fn finishes_as(&self, id: &str, kind: &OfKind) -> Result<Tapped<String>> {
        let tasks = self.tasks_at(id).await?;
        self.finishes_for(id, kind, &tasks, None).await
    }

    /// They read only what the rules of these tasks do.
    async fn finishes_for(
        &self,
        id: &str,
        kind: &OfKind,
        tasks: &[String],
        again_of: Option<&str>,
    ) -> Result<Tapped<String>> {
        let there = self.desk.store.artifact("home", id).await?.unwrap();
        let none = Values::new();
        let new = NewAction {
            artifact: id,
            action: "finish",
            runs: "finish",
            given: &none,
            input: &none,
            version: &there.artifact.version,
            reading: there.artifact.reading,
            shown: "files",
            kind,
            words: &words(),
            operation: &outside::request(),
            proposal: None,
            again_of,
            names: &["Print it".into()],
            places: &[],
            tasks,
            retry_of: None,
        };
        self.desk.store.begin_action(tap(), new, 9).await
    }

    async fn ends(&self, action: &str, state: ActionState) -> Result<()> {
        let end = ActionEnd {
            state,
            says: "",
            version: None,
            entry: None,
            made: None,
        };
        assert!((self.desk.store.end_action("home", action, end, 9)).await?);
        Ok(())
    }

    /// A draft of this task is open, and Orchard linked it. Gives its result and the artifact.
    async fn has_a_draft(&self, task: &str) -> Result<(String, String)> {
        let (first, _) = self.opens_one(task).await?;
        let link = self.link_of(task).await?;
        assert!(link.confirmed, "nobody has to say that it belongs there");
        Ok((first, link.artifact))
    }

    /// The answer of GitHub to the first draft of this task got lost.
    async fn loses_the_answer(&self, task: &str, at: i64) -> Result<String> {
        let store = &self.desk.store;
        let result = self.hands_in(task, "one").await?;
        let of = self.due(task).await?.expect("it is due");
        let new = NewSending {
            at,
            ..a_draft(&result, "one", None)
        };
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), at);
        let sent = sent.await?.expect("it goes").id;
        assert_eq!(store.may_push("home", (&sent, 1)).await?, Ok(()));
        assert_eq!(store.may_ask("home", (&sent, 1)).await?, Ok(()));
        let half = SendingState::Half {
            why: "No answer".into(),
            seen: String::new(),
        };
        let there = There {
            branch: Some(true),
            request: None,
        };
        store.sent("home", (&sent, 1), &half, there).await?;
        Ok(result)
    }

    /// The repair of this task goes onto its draft as another commit.
    async fn repairs(&self, task: &str, first: &str) -> Result<String> {
        let store = &self.desk.store;
        self.send_back(first, "one").await?;
        let second = self.hands_in(task, "two").await?;
        let of = self.due(task).await?.expect("the repair is due");
        let new = NewSending {
            commit: "sent-2".into(),
            ..a_draft(&second, "two", Some(7))
        };
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        let sent = sent.await?.expect("it goes").id;
        assert_eq!(store.may_push("home", (&sent, 1)).await?, Ok(()));
        self.stands(&sent, Stood::Open, (true, true)).await?;
        Ok(second)
    }

    /// The owner's own tap sends the accepted work as another commit. Gives the sending.
    async fn sends_later(
        &self,
        task: &str,
        result: &str,
        (commit, parent, files): (&str, &str, &str),
    ) -> Result<String> {
        let store = &self.desk.store;
        let now = only(store, task).await?.sending.unwrap();
        let new = NewSending {
            commit: commit.into(),
            parent: parent.into(),
            draft: false,
            ..a_draft(result, files, Some(7))
        };
        let on = (Some((&*now.id, now.tries)), None);
        let sent = done(store.send(tap(), task, &new, on).await?).id;
        assert_eq!(store.may_push("home", (&sent, 1)).await?, Ok(()));
        Ok(sent)
    }

    /// The same, and nobody hears whether it arrived. Gives the sending.
    async fn repairs_and_loses_the_answer(&self, task: &str, first: &str) -> Result<String> {
        self.send_back(first, "one").await?;
        let second = self.hands_in(task, "two").await?;
        let of = self.due(task).await?.expect("the repair is due");
        let new = NewSending {
            commit: "sent-2".into(),
            ..a_draft(&second, "two", Some(7))
        };
        let sent = (self.desk.store).send_by_rule("home", &of, &new, (None, HOW), 5);
        let sent = sent.await?.expect("it goes").id;
        self.loses(&sent, 1, None).await?;
        Ok(sent)
    }

    /// This try ends without an answer. `branch` is whether its commit is there, if anybody knows.
    async fn loses(&self, sent: &str, tries: i64, branch: Option<bool>) -> Result<()> {
        let half = SendingState::Half {
            why: "No answer".into(),
            seen: String::new(),
        };
        let there = There {
            branch,
            request: None,
        };
        let store = &self.desk.store;
        store.sent("home", (sent, tries), &half, there).await
    }

    /// The owner deletes this project for good.
    async fn deletes(&self, project: &str) -> Result<()> {
        let store = &self.desk.store;
        let now = store.archiving("home", project).await?;
        let open: Vec<_> = (now.pull_requests.iter())
            .map(|one| (one.task.clone(), one.number))
            .collect();
        let running = now.running.iter();
        let stops: Vec<_> = running
            .map(|one| (one.phase.clone(), one.generation))
            .collect();
        let seen = SeenArchiving {
            newest: now.newest,
            open_tasks: now.open_tasks,
            pull_requests: &open,
            stops: &stops,
            ..SeenArchiving::default()
        };
        done(store.archive_project(tap(), project, seen).await?);
        // Whoever worked there is gone.
        let stopped = sqlx::query("UPDATE workers SET stopped=1");
        stopped.execute(&self.desk.raw).await?;
        let all = store.archived_projects("home").await?;
        let old = all.iter().find(|one| one.id == project).unwrap();
        let deleting = orchard_store::Deleting {
            on_branches: Default::default(),
            ending: &[],
        };
        let (pause, only_here) = (old.pause, old.only_here(&deleting.on_branches));
        let gone = store.delete_project(tap(), project, pause, &old.name, only_here, deleting);
        done(gone.await?);
        Ok(())
    }

    /// The first draft of this task is open and its artifact. Gives its result and its sending.
    async fn opens_one(&self, task: &str) -> Result<(String, String)> {
        let first = self.hands_in(task, "one").await?;
        let of = self.due(task).await?.expect("it is due");
        let id = self.is_open(&of, "one").await?;
        self.is_linked(&id).await?;
        Ok((first, id))
    }

    /// The owner accepts this and goes on without the other phases.
    async fn accepts(&self, task: &str, result: &str) -> Result<()> {
        let store = &self.desk.store;
        done(self.desk.decide(store, tap(), result).await?);
        self.leaves_out_the_rest(task).await
    }

    async fn hands_in(&self, task: &str, files: &str) -> Result<String> {
        let handed = done(self.desk.start(task, 0).await?);
        self.desk
            .store
            .lease(&handed.worker, order().policy)
            .await?;
        self.desk.propose_files(&handed, files).await
    }

    async fn send_back(&self, result: &str, commit: &str) -> Result<()> {
        let back = Decide {
            touched: None,
            result,
            commit,
            publication: 1,
            checks: &[],
            verdict: Verdict::SendBack,
            note: "Quieter.",
        };
        done(self.desk.store.decide(tap(), back).await?);
        Ok(())
    }

    /// The draft of what is due now, as open at its place under number 7.
    async fn is_open(&self, of: &ToCreate, files: &str) -> Result<String> {
        let store = &self.desk.store;
        let onto = only(store, &of.task).await?.sending;
        let new = a_draft(&of.result, files, onto.map(|_| 7));
        let sent = store.send_by_rule("home", of, &new, (None, HOW), 5).await?;
        let sent = sent.expect("it goes");
        assert!(sent.of_design);
        assert_eq!(store.may_push("home", (&sent.id, 1)).await?, Ok(()));
        assert_eq!(store.may_ask("home", (&sent.id, 1)).await?, Ok(()));
        self.stands(&sent.id, Stood::Open, (true, true)).await?;
        Ok(sent.id)
    }

    /// The first draft of this change, open at its place under this number with a branch and a commit of
    /// its own.
    async fn opens_as(&self, of: &ToCreate, files: &str, number: i64) -> Result<String> {
        let store = &self.desk.store;
        let new = NewSending {
            branch: format!("orchard/{number}"),
            commit: format!("sent-{number}"),
            ..a_draft(&of.result, files, None)
        };
        let sent = store.send_by_rule("home", of, &new, (None, HOW), 5).await?;
        let id = sent.expect("it goes").id;
        assert_eq!(store.may_push("home", (&id, 1)).await?, Ok(()));
        assert_eq!(store.may_ask("home", (&id, 1)).await?, Ok(()));
        self.stands_as(&id, number, Stood::Open, (true, true))
            .await?;
        Ok(id)
    }

    /// Its artifact then, after the owner made it ready and said yes to that commit.
    async fn has_a_yes(&self, task: &str, sent: &str, number: i64) -> Result<String> {
        let (theirs, commit) = (number.to_string(), format!("sent-{number}"));
        let link = format!("https://github.com/tide/timer/pull/{number}");
        let found = FoundSending {
            kind: KIND,
            theirs: &theirs,
            place: Some("tide/timer"),
            title: "Alarms",
            link: Some(&link),
        };
        let linked = self.desk.store.link_sending("home", sent, found, 5).await?;
        assert_eq!(linked, LinkedSending::Linked);
        let id = self.link_of(task).await?.artifact;
        self.reads(&id, &link, &commit, Some(false)).await?;
        done(self.says_yes(&id, &commit).await?);
        Ok(id)
    }

    async fn stands(&self, id: &str, stood: Stood, how: (bool, bool)) -> Result<()> {
        self.stands_as(id, 7, stood, how).await
    }

    async fn stands_as(
        &self,
        id: &str,
        number: i64,
        stood: Stood,
        (as_sent, draft): (bool, bool),
    ) -> Result<()> {
        let state = SendingState::Opened {
            number,
            as_sent,
            draft,
            stood,
            merged_as: None,
            by_us: true,
            created: true,
        };
        let there = There {
            branch: Some(true),
            request: Some(true),
        };
        let store = &self.desk.store;
        store.sent("home", (id, 1), &state, there).await?;
        store.stands("home", id, &state).await
    }
}

fn a_draft(result: &str, files: &str, onto: Option<i64>) -> NewSending {
    NewSending {
        files: files.into(),
        draft: true,
        // It goes on top of what is there.
        parent: onto.map_or("base", |_| "sent").into(),
        onto,
        ..sending(result)
    }
}

/// Each change of a task gets a draft of its own, and a no to one is none to the other.
#[tokio::test]
async fn each_change_of_a_task_is_opened_once_for_itself() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.drafts("A").await?;
    desk.another_change(&task).await?;
    let lines = [1, 2].map(|number| format!("{task}-{number}"));
    let mut opened = vec![];
    for (line, position) in lines.iter().zip([0, 3]) {
        let handed = done(desk.start(&task, position).await?);
        store.lease(&handed.worker, order().policy).await?;
        // The same files, so nothing but the change tells them apart.
        let result = desk.propose_files(&handed, "one").await?;
        let of = office.due(&task).await?.expect("it is due");
        assert_eq!((&of.line, &of.result), (line, &result));
        let sent = office.opens_as(&of, "one", 7 + position as i64).await?;
        let its: String = sqlx::query_scalar("SELECT line FROM sendings WHERE id=?")
            .bind(&sent)
            .fetch_one(&desk.raw)
            .await?;
        assert_eq!(&its, line);
        assert_eq!(office.due(&task).await?, None, "not twice");
        opened.push((sent, result));
        // A no to one of them, also while the right goes on for the other.
        let no =
            "INSERT INTO create_wishes(space,id,task,line,phase,generation,by,input,why,how,state,
                turn,at,ended_by,ended_at)
            SELECT 'home',?1||'-no',?2,?1,?3,1,'lead','{}','','','declined',1,1,'owner',1";
        let no = sqlx::query(no).bind(line).bind(&task);
        no.bind(&handed.worker.phase).execute(&desk.raw).await?;
    }
    (sqlx::query("DELETE FROM create_wishes").execute(&desk.raw)).await?;
    let stand_for = async || -> Result<Vec<String>> {
        sqlx::query_scalar("SELECT result FROM sendings WHERE later IS NULL ORDER BY line")
            .fetch_all(&desk.raw)
            .await
    };
    done(desk.decide(store, tap(), &opened[0].1).await?);
    let last = office.accepts_the_rest(&task, &[1, 2], "one").await?;
    // The accepted work of the first one is its pull request, and says nothing about the second.
    assert_eq!(stand_for().await?, [last, opened[1].1.clone()]);
    done(desk.decide(store, tap(), &opened[1].1).await?);
    let other = office.accepts_the_rest(&task, &[4, 5], "one").await?;
    assert_eq!(stand_for().await?[1], other);

    // Without a draft, each waits for its own word.
    let task = desk.task("B").await?;
    desk.approve(&task).await?;
    desk.another_change(&task).await?;
    for position in 0..6 {
        desk.accept(&task, position).await?;
    }
    let wish = office.asks(&office.lead, &task, "It is done.").await?;
    assert_eq!(wish.line, format!("{task}-2"), "what was handed in last");
    office.declines(&task, &wish.id).await?;
    let due = async || -> Result<Vec<String>> {
        let due = store.to_create("home").await?.into_iter();
        Ok(due.map(|one| one.line).collect())
    };
    assert_eq!(due().await?, [format!("{task}-1")]);
    // From then on the right counts there for what comes next, and here still for what is there.
    let rule = store.create_rule("home", &desk.project).await?.unwrap();
    done(
        store
            .let_rule_count(tap(), &task, (&wish.id, rule.number))
            .await?,
    );
    assert_eq!(due().await?, [format!("{task}-1")]);

    // Nor does a no to the first one end what the design allows for the second.
    let task = office.drafts("C").await?;
    desk.another_change(&task).await?;
    let handed = done(desk.start(&task, 0).await?);
    store.lease(&handed.worker, order().policy).await?;
    desk.propose_files(&handed, "one").await?;
    let wish = office.asks(&office.lead, &task, "It is done.").await?;
    assert_eq!(wish.line, format!("{task}-1"));
    office.declines(&task, &wish.id).await?;
    assert_eq!(office.due(&task).await?, None);
    let handed = done(desk.start(&task, 3).await?);
    store.lease(&handed.worker, order().policy).await?;
    let result = desk.propose_files(&handed, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    assert_eq!((of.line, of.result), (format!("{task}-2"), result));

    // One that is open keeps no other from going out, and neither does what the Lead accepted of one.
    let both = desk.ready("Both").await?;
    desk.another_change(&both).await?;
    for position in 0..6 {
        desk.accept(&both, position).await?;
    }
    let task = desk.task("D").await?;
    desk.approve(&task).await?;
    desk.another_change(&task).await?;
    for position in 0..6 {
        desk.accept(&task, position).await?;
    }
    let by_lead = "UPDATE result_decisions SET role='lead', permission='setting', setting=1, generation=1
        WHERE result IN (SELECT r.id FROM results r JOIN phases p ON p.id=r.phase WHERE p.line=?||'-1')";
    let by_lead = sqlx::query(by_lead).bind(&task);
    by_lead.execute(&desk.raw).await?;
    let mut goes = vec![];
    for of in store.to_create("home").await? {
        if of.task == task || of.task == both {
            let new = sending(&of.result);
            let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
            goes.push((of.line.clone(), sent.await?.is_some()));
        }
    }
    goes.sort();
    let mut all = vec![
        (format!("{both}-1"), true),
        (format!("{both}-2"), true),
        (format!("{task}-1"), false),
        (format!("{task}-2"), true),
    ];
    all.sort();
    assert_eq!(goes, all);
    Ok(())
}

/// Two changes have the same files. The draft of one counts as its own accepted work, whether that is there
/// before the draft or the owner goes on without the rest afterwards.
#[tokio::test]
async fn a_draft_stands_for_the_accepted_work_of_its_own_change() -> Result<()> {
    for all_accepted in [true, false] {
        let office = Office::open(Who::Owner).await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let task = office.drafts("A").await?;
        desk.another_change(&task).await?;
        let mut last = vec![];
        for position in [0, 3] {
            let handed = done(desk.start(&task, position).await?);
            store.lease(&handed.worker, order().policy).await?;
            let mut result = desk.propose_files(&handed, "one").await?;
            if all_accepted {
                done(desk.decide(store, tap(), &result).await?);
                let rest = [position + 1, position + 2];
                result = office.accepts_the_rest(&task, &rest, "one").await?;
            }
            last.push(result);
        }
        for number in [7, 8] {
            let of = office.due(&task).await?.expect("it is due");
            office.opens_as(&of, "one", number).await?;
        }
        if !all_accepted {
            office.accepts(&task, &last[0]).await?;
        }
        let stand_for: Vec<String> =
            sqlx::query_scalar("SELECT result FROM sendings ORDER BY line")
                .fetch_all(&desk.raw)
                .await?;
        assert_eq!(stand_for, last, "all accepted: {all_accepted}");
    }
    Ok(())
}

/// Everything that is true of the first draft is asked again in the step that sends.
#[tokio::test]
async fn a_draft_that_was_chosen_goes_nowhere_once_its_right_is_gone() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    for how in ["taken back", "design", "sent back", "dropped", "pause"] {
        let task = office.drafts(how).await?;
        assert_eq!(office.due(&task).await?, None, "nothing is handed in");
        let result = office.hands_in(&task, "one").await?;
        let of = office.due(&task).await?.expect("it is due");
        assert!(of.rule.is_design());
        match how {
            "taken back" => {
                let there = store.draft_right("home", &task).await?.unwrap();
                let other = store.end_drafts(tap(), &task, there.number + 1).await?;
                assert_eq!(other, Tapped::Refused(Refusal::Outdated));
                done(store.end_drafts(tap(), &task, there.number).await?);
            }
            "design" => drop(done(store.revise(tap(), &task, "Other words", 1).await?)),
            "pause" => drop(done(
                store
                    .pause(tap(), &desk.project, 0, Running::MayFinish)
                    .await?,
            )),
            "sent back" => office.send_back(&result, "one").await?,
            _ => drop(desk.drop(&task).await?),
        }
        assert_eq!(office.due(&task).await?, None, "{how}");
        let new = a_draft(&of.result, "one", None);
        let sent = store
            .send_by_rule("home", &of, &new, (None, HOW), 5)
            .await?;
        assert_eq!(sent, None, "{how}");
        let why = (HOW, "GitHub does not answer.");
        assert!(
            !store.wait_for_owner("home", &of, None, why, 5).await?,
            "{how}"
        );
    }
    Ok(())
}

/// The pause was there before the approval, so the draft waits with everything else, and does not end.
#[tokio::test]
async fn a_right_from_a_paused_project_rests_until_it_goes_on() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    done(
        store
            .pause(tap(), &desk.project, 0, Running::MayFinish)
            .await?,
    );
    let task = office.drafts("A").await?;
    assert!(store.draft_right("home", &task).await?.is_some());
    done(store.go_on(tap(), &desk.project, 1, &[]).await?);
    office.hands_in(&task, "one").await?;
    assert!(office.due(&task).await?.is_some());
    Ok(())
}

/// One draft at most, and each result once. What somebody did at its place leaves the rest to the owner.
#[tokio::test]
async fn a_repair_goes_onto_the_draft_and_nothing_takes_its_place() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let store = &office.desk.store;
    let task = office.drafts("A").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    // It is always a draft, and nobody said yet that it belongs to the task.
    for wrong in [
        NewSending {
            draft: false,
            ..a_draft(&first, "one", None)
        },
        NewSending {
            confirms: Some(KIND.into()),
            ..a_draft(&first, "one", None)
        },
        a_draft(&first, "one", Some(7)),
    ] {
        let sent = store
            .send_by_rule("home", &of, &wrong, (None, HOW), 5)
            .await?;
        assert_eq!(sent, None);
    }
    let id = office.is_open(&of, "one").await?;
    assert_eq!(office.due(&task).await?, None);
    let twice = a_draft(&first, "one", None);
    let sent = store.send_by_rule("home", &of, &twice, (None, HOW), 5);
    assert_eq!(sent.await?, None, "not twice");

    // The same files once more are nothing new.
    office.send_back(&first, "one").await?;
    let same = office.hands_in(&task, "one").await?;
    assert_eq!(office.due(&task).await?, None);
    office.send_back(&same, "one").await?;
    let second = office.hands_in(&task, "two").await?;
    let of = office.due(&task).await?.expect("the repair is due");
    let beside = a_draft(&second, "two", None);
    let sent = store
        .send_by_rule("home", &of, &beside, (None, HOW), 5)
        .await?;
    assert_eq!(sent, None, "no second one beside it");
    for (stood, as_sent) in [
        (Stood::Closed, true),
        (Stood::Merged, true),
        (Stood::Open, false),
    ] {
        office.stands(&id, stood, (as_sent, true)).await?;
        assert_eq!(office.due(&task).await?, None, "{stood:?}");
        let onto = a_draft(&second, "two", Some(7));
        let sent = store
            .send_by_rule("home", &of, &onto, (None, HOW), 5)
            .await?;
        assert_eq!(sent, None, "{stood:?}");
    }
    office.stands(&id, Stood::Open, (true, true)).await?;
    office.is_open(&of, "two").await?;
    let now = only(store, &task).await?.sending.unwrap();
    assert_eq!((now.what.onto, &*now.what.files), (Some(7), "two"));
    Ok(())
}

/// The draft is the pull request of the accepted work, whichever of both comes first. The right for the
/// whole project opens nothing beside it.
#[tokio::test]
async fn accepting_the_work_makes_the_draft_its_pull_request() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.drafts("A").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    office.is_open(&of, "one").await?;
    assert_eq!(office.stands_for(&task).await?, first);
    done(desk.decide(store, tap(), &first).await?);
    assert_eq!(
        office.stands_for(&task).await?,
        first,
        "two phases are left"
    );
    let last = office.accepts_the_rest(&task, &[1, 2], "one").await?;
    assert_ne!(last, first);
    assert_eq!(office.stands_for(&task).await?, last);
    assert_eq!(office.due(&task).await?, None);

    // Other files than the accepted ones are not what was accepted, so the owner sends them.
    let task = office.drafts("B").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    let id = office.is_open(&of, "one").await?;
    office.stands(&id, Stood::Open, (true, true)).await?;
    office.send_back(&first, "one").await?;
    let there = store.draft_right("home", &task).await?.unwrap();
    done(store.end_drafts(tap(), &task, there.number).await?);
    let second = office.hands_in(&task, "two").await?;
    done(desk.decide(store, tap(), &second).await?);
    office.leaves_out_the_rest(&task).await?;
    assert_eq!(office.stands_for(&task).await?, first);
    assert_eq!(office.due(&task).await?, None);
    let new = a_draft(&second, "two", Some(7));
    done(
        store
            .send(tap(), &task, &new, (Some((&id, 1)), None))
            .await?,
    );
    assert_eq!(office.stands_for(&task).await?, second);

    // The owner went on without the other phases, and only then the draft leaves.
    let task = office.drafts("C").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    done(desk.decide(store, tap(), &first).await?);
    office.leaves_out_the_rest(&task).await?;
    office.is_open(&of, "one").await?;
    assert_eq!(office.stands_for(&task).await?, first);
    assert_eq!(office.due(&task).await?, None);

    // The other phases are accepted before it leaves. Only one of both rights sends the work.
    let task = office.drafts("D").await?;
    let first = office.hands_in(&task, "one").await?;
    done(desk.decide(store, tap(), &first).await?);
    let last = office.accepts_the_rest(&task, &[1, 2], "one").await?;
    let due = store.to_create("home").await?.into_iter();
    let due: Vec<_> = due.filter(|one| one.task == task).collect();
    assert!(due.len() == 1 && due[0].rule.is_design(), "{due:?}");
    assert_eq!(due[0].result, first);
    office.is_open(&due[0], "one").await?;
    assert_eq!(office.stands_for(&task).await?, last);

    // The owner accepts the second phase too, and goes on without the third.
    let task = office.drafts("E").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    office.is_open(&of, "one").await?;
    done(desk.decide(store, tap(), &first).await?);
    let last = office.accepts_the_rest(&task, &[1], "one").await?;
    assert_eq!(office.stands_for(&task).await?, first, "one is left");
    office.leaves_out_the_rest(&task).await?;
    assert_eq!(office.stands_for(&task).await?, last);
    Ok(())
}

/// An older copy knows nothing of a draft that is open since, so its right would open a second one.
#[tokio::test]
async fn going_back_to_a_copy_ends_the_right_in_it() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let task = office.drafts("A").await?;
    office.hands_in(&task, "one").await?;
    let folder = tempfile::tempdir()?;
    let copy = folder.path().join("copy.db");
    orchard_store::copy_data(&office.desk.file, &copy).await?;
    orchard_store::end_what_was_allowed(&copy, &office.desk.file).await?;
    let store = Store::open(&copy).await?;
    assert_eq!(store.to_create("home").await?, []);
    assert_eq!(store.draft_right("home", &task).await?, None);
    assert!(
        office.due(&task).await?.is_some(),
        "the data itself did not change"
    );
    Ok(())
}

/// Takes out of the data what says that something is or was a draft.
const WITHOUT_DRAFTS: &str = "DROP TRIGGER merge_yes_new_head;
    DROP TRIGGER end_reviews_after_removing_a_writer;
    DROP TRIGGER drafts_marked_insert; DROP TRIGGER drafts_marked_update;
    DROP TRIGGER drafts_marked_same; DROP TRIGGER drafts_marked_known;
    DROP TRIGGER draft_yes_sent_back; DROP TRIGGER draft_yes_new_design;
    DROP TRIGGER draft_yes_brought_back; DROP TRIGGER draft_yes_dropped;
    DROP TRIGGER draft_yes_not_done;
    DROP TRIGGER draft_yes_not_happened; DROP TRIGGER artifacts_newest_sent;
    DROP VIEW artifacts_of_tasks; DROP VIEW linked_or_sent;
    DROP VIEW artifacts_sent_as_drafts; DROP VIEW drafts_sent;
    DROP TABLE draft_yeses; DROP TABLE drafts_known; ALTER TABLE artifacts DROP COLUMN was_draft;
    ALTER TABLE artifacts DROP COLUMN drafted_again; ALTER TABLE artifacts DROP COLUMN newest_sent;
    ALTER TABLE artifacts DROP COLUMN addresses; PRAGMA user_version = 65;";

/// Number 64 knew only the right of a project. What that began goes on, and an approval from then opens
/// nothing before the owner accepted the work.
#[tokio::test]
async fn data_from_before_keeps_what_was_sent_and_gives_no_right() -> Result<()> {
    let mut office = Office::open(Who::ByItself).await?;
    let sent = office.accepted("Sent").await?;
    let of = office.due(&sent).await?.expect("it is due");
    let new = sending(&of.result);
    let going = (office.desk.store).send_by_rule("home", &of, &new, (None, HOW), 5);
    let going = going.await?.expect("it goes");
    let task = office.desk.task("Old").await?;
    office.desk.approve(&task).await?;
    let before =
        "DROP TRIGGER drafts_accepted; DROP TRIGGER drafts_left_out; DROP TRIGGER drafts_insert;
        DROP TABLE draft_rights; ALTER TABLE sendings DROP COLUMN by_design;
        PRAGMA user_version = 64;";
    let raw = &office.desk.raw;
    sqlx::raw_sql(WITHOUT_DRAFTS).execute(raw).await?;
    sqlx::raw_sql(before).execute(raw).await?;
    office.desk.restart().await?;

    let store = &office.desk.store;
    assert_eq!(store.draft_right("home", &task).await?, None);
    office.hands_in(&task, "one").await?;
    assert_eq!(office.due(&task).await?, None);
    let now = only(store, &sent).await?.sending.unwrap();
    assert_eq!((&now.id, now.of_design), (&going.id, false));
    assert_eq!(now.allowed.map(|by| by.goes_on), Some(true));
    assert_eq!(store.may_push("home", (&now.id, 1)).await?, Ok(()));
    // The same data takes the new right.
    let new = office.drafts("New").await?;
    office.hands_in(&new, "one").await?;
    assert!(office.due(&new).await?.is_some());
    Ok(())
}

/// A later commit is in the pull request once it arrives, and nobody asks GitHub for anything after it.
#[tokio::test]
async fn a_no_to_a_repair_counts_until_it_leaves() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let store = &office.desk.store;
    for left in [false, true] {
        let task = office.drafts("A").await?;
        let first = office.hands_in(&task, "one").await?;
        let of = office.due(&task).await?.expect("it is due");
        office.is_open(&of, "one").await?;
        office.send_back(&first, "one").await?;
        office.hands_in(&task, "two").await?;
        let of = office.due(&task).await?.expect("the repair is due");
        let new = a_draft(&of.result, "two", Some(7));
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        let sent = sent.await?.expect("it goes");
        if left {
            assert_eq!(store.may_push("home", (&sent.id, 1)).await?, Ok(()));
        }
        let wish = sent.allowed.unwrap().wish.unwrap();
        let no = store.decline_wish(tap(), &task, &wish).await?;
        assert_eq!(no == Tapped::Done(()), !left, "{no:?}");
        assert_eq!(store.draft_right("home", &task).await?.is_some(), left);
        if !left {
            let may = store.may_push("home", (&sent.id, 1)).await?;
            assert_eq!(may, Err(Stops::Declined));
        }
    }
    Ok(())
}

/// The owner said no in a window from before another version of the design left that change out. The right that
/// came with that version is for the others.
#[tokio::test]
async fn a_late_no_to_a_change_that_is_out_ends_no_right() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.drafts("A").await?;
    desk.another_change(&task).await?;
    for sql in [
        "INSERT INTO workers(space,phase,generation,state,automatic,own_logins,stopped)
        SELECT space,id,1,'fenced',0,0,1 FROM phases WHERE line=?1||'-2' ORDER BY position LIMIT 1",
        "INSERT INTO create_wishes(space,id,task,line,phase,generation,by,input,why,how,turn,at)
        SELECT p.space,'late',?1,p.line,p.id,1,'agent','{}','','',1,1 FROM phases p
            JOIN workers w ON w.space=p.space AND w.phase=p.id WHERE p.line=?1||'-2'",
        "UPDATE lines SET out_by=1 WHERE id=?1||'-2'",
    ] {
        let done = sqlx::query(sql).bind(&task).execute(&desk.raw).await?;
        assert_eq!(done.rows_affected(), 1, "{sql}");
    }
    let no = store.decline_wish(tap(), &task, "late").await?;
    assert_eq!(no, Tapped::Refused(Refusal::Outdated));
    assert!(store.draft_right("home", &task).await?.is_some());
    Ok(())
}

/// The draft is open and nobody has read it there yet, when a later commit for it stops half way.
#[tokio::test]
async fn an_open_draft_is_linked_also_while_its_repair_did_not_arrive() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let store = &office.desk.store;
    let task = office.drafts("A").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    let id = office.is_open(&of, "one").await?;
    let unlinked = async || -> Result<Vec<String>> {
        let all = store.unlinked_sendings("home").await?;
        Ok(all.into_iter().map(|one| one.id).collect())
    };
    assert_eq!(unlinked().await?, [&*id]);
    office.send_back(&first, "one").await?;
    office.hands_in(&task, "two").await?;
    let of = office.due(&task).await?.expect("the repair is due");
    let new = a_draft(&of.result, "two", Some(7));
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    let sent = sent.await?.expect("it goes");
    assert!(unlinked().await?.is_empty(), "it can arrive now");
    let half = SendingState::Half {
        why: "You paused it.".into(),
        seen: String::new(),
    };
    let there = There {
        branch: Some(false),
        request: Some(false),
    };
    store.sent("home", (&sent.id, 1), &half, there).await?;
    assert_eq!(unlinked().await?, [&*id]);
    office.is_linked(&id).await?;
    assert!(unlinked().await?.is_empty());
    let now = only(store, &task).await?.sending.unwrap();
    assert_eq!(now.id, sent.id);
    assert!(now.artifact.is_some(), "the page finds it");
    Ok(())
}

/// Each of these is asked for every result, and says that the owner sends it or that it waits.
#[tokio::test]
async fn a_design_lets_only_its_own_work_out() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let bound = Bound::default();

    // The same design approved once more, without the right.
    let task = office.drafts("Again without").await?;
    desk.approve_again(&task, (1, 1), &[], None).await?;
    assert_eq!(store.draft_right("home", &task).await?, None);

    // And with it, after what was handed in before.
    let task = desk.task("Again with").await?;
    let reads = sqlx::query("UPDATE phases SET read_only=1 WHERE task=? AND position>1");
    reads.bind(&task).execute(&desk.raw).await?;
    desk.approve(&task).await?;
    let first = office.hands_in(&task, "one").await?;
    done(desk.decide(store, tap(), &first).await?);
    let again = desk.approve_again(&task, (1, 1), &[], Some(right(&bound)));
    again.await?;
    assert!(store.draft_right("home", &task).await?.is_some());
    assert_eq!(office.due(&task).await?, None);

    // A pause after it ends it, also once the project goes on.
    let task = office.drafts("Paused").await?;
    office.hands_in(&task, "one").await?;
    let pause = store.pause(tap(), &desk.project, 0, Running::MayFinish);
    done(pause.await?);
    done(store.go_on(tap(), &desk.project, 1, &[]).await?);
    assert_eq!(office.due(&task).await?, None);

    // One from before only holds it, also if the owner lets this one work meanwhile.
    let pause = store.pause(tap(), &desk.project, 1, Running::MayFinish);
    done(pause.await?);
    let task = office.drafts("In a pause").await?;
    office.hands_in(&task, "one").await?;
    assert_eq!(office.due(&task).await?, None);
    done(store.go_on(tap(), &desk.project, 2, &[]).await?);
    assert!(office.due(&task).await?.is_some());

    // Two phases change files, so the first one is not all of the work.
    let task = office.drafts("Two").await?;
    let both = sqlx::query("UPDATE phases SET read_only=0 WHERE task=? AND position=2");
    both.bind(&task).execute(&desk.raw).await?;
    let first = office.hands_in(&task, "one").await?;
    assert_eq!(office.due(&task).await?, None);
    done(desk.decide(store, tap(), &first).await?);
    let handed = done(desk.start_from(&task, 1, "one").await?);
    store.lease(&handed.worker, order().policy).await?;
    let second = desk.propose_files(&handed, "two").await?;
    assert_eq!(office.due(&task).await?.map(|one| one.result), Some(second));

    // Nothing changed.
    let task = office.drafts("Nothing").await?;
    office.hands_in(&task, "base").await?;
    assert_eq!(office.due(&task).await?, None);

    // The first or the last phase that could change files is off, so nobody waits for it.
    for (off, files) in [
        ("Implement", "one"),
        ("Verify", "one"),
        ("Implement", "base"),
    ] {
        let task = office.drafts(off).await?;
        let both = sqlx::query("UPDATE phases SET read_only=0 WHERE task=? AND position=2");
        both.bind(&task).execute(&desk.raw).await?;
        let part = "INSERT INTO optional_parts(space,task,part,name) VALUES ('home',?,'step',?)";
        let part = sqlx::query(part).bind(&task).bind(off);
        part.execute(&desk.raw).await?;
        let result = office.hands_in(&task, files).await?;
        let due = office.due(&task).await?.map(|one| one.result);
        let is_work = files != "base";
        assert_eq!(due, is_work.then_some(result), "{off} {files}");
    }

    // What waits for the owner is not tried again, and their no counts for the next approval too.
    let task = office.drafts("No").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    let why = (HOW, "GitHub does not answer.");
    assert!(store.wait_for_owner("home", &of, None, why, 5).await?);
    assert_eq!(office.due(&task).await?, None);
    let wish = office.wish(&task).await?.unwrap().id;
    office.declines(&task, &wish).await?;
    desk.approve_again(&task, (1, 1), &[first], Some(right(&bound)))
        .await?;
    assert!(store.draft_right("home", &task).await?.is_some());
    office.hands_in(&task, "two").await?;
    assert_eq!(office.due(&task).await?, None);

    // The owner sent it themselves before, and the work goes on.
    let task = office.drafts("Mine").await?;
    let first = office.hands_in(&task, "one").await?;
    done(desk.decide(store, tap(), &first).await?);
    office.leaves_out_the_rest(&task).await?;
    let new = NewSending {
        draft: false,
        ..a_draft(&first, "one", None)
    };
    done(store.send(tap(), &task, &new, (None, None)).await?);
    let id = only(store, &task).await?.sending.unwrap().id;
    office.stands(&id, Stood::Open, (true, false)).await?;
    office.takes_back(&task, &first).await?;
    assert!(store.draft_right("home", &task).await?.is_some());
    office.hands_in(&task, "two").await?;
    assert_eq!(office.due(&task).await?, None);
    Ok(())
}

/// It was sent, and before it leaves the right ends or rests.
#[tokio::test]
async fn what_ends_the_right_also_stops_the_draft_on_its_way() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    for (how, why) in [
        ("goes on", None),
        ("taken back", Some(Stops::RuleEnded)),
        ("design", Some(Stops::RuleEnded)),
        ("pause", Some(Stops::Paused)),
    ] {
        let task = office.drafts(how).await?;
        let first = office.hands_in(&task, "one").await?;
        let of = office.due(&task).await?.expect("it is due");
        let new = a_draft(&first, "one", None);
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        let sent = sent.await?.expect("it goes");
        match how {
            "taken back" => {
                let there = store.draft_right("home", &task).await?.unwrap();
                done(store.end_drafts(tap(), &task, there.number).await?);
            }
            "design" => drop(done(store.revise(tap(), &task, "Other words", 1).await?)),
            "pause" => {
                let pause = store.pause(tap(), &desk.project, 0, Running::MayFinish);
                done(pause.await?);
            }
            _ => (),
        }
        let may = store.may_push("home", (&sent.id, 1)).await?;
        assert_eq!(may.err(), why, "{how}");
    }
    Ok(())
}

/// Something that was asked for at the draft would be about another commit then.
#[tokio::test]
async fn a_repair_waits_for_what_was_asked_for_at_the_draft() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let store = &office.desk.store;
    let task = office.drafts("A").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    let id = office.is_open(&of, "one").await?;
    office.is_linked(&id).await?;
    let artifact = office.link_of(&task).await?.artifact;
    let asks = "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,
            operation,decided_by,state,by,at)
        VALUES ('home','x',?1,'print','{}','1','digest','{}','o','drew','asked','owner',1);
        INSERT INTO action_requests(space,action,artifact,name,version,later,holds,seen,state,bound,
            asked_at,until,new_count)
        VALUES ('home','x',?1,'print','1','{}',1,'[]','asked','{}',1,2,0)";
    for one in asks.split(';') {
        let one = sqlx::query(one).bind(&artifact);
        one.execute(&office.desk.raw).await?;
    }
    office.send_back(&first, "one").await?;
    let second = office.hands_in(&task, "two").await?;
    let of = office.due(&task).await?.expect("the repair is due");
    let new = a_draft(&second, "two", Some(7));
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    assert_eq!(sent.await?, None);
    let ends = "UPDATE action_requests SET state='happened', ended_at=3";
    sqlx::query(ends).execute(&office.desk.raw).await?;
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    assert!(sent.await?.is_some());
    Ok(())
}

/// A task whose work opens as a draft, and another one. A rule acts for both wherever it can.
async fn with_a_rule() -> Result<(Office, String, String)> {
    let office = Office::open(Who::Owner).await?;
    office.lets_print(&office.desk.project).await?;
    let task = office.drafts("A").await?;
    let other = office.desk.ready("Other").await?;
    Ok((office, task, other))
}

#[tokio::test]
async fn a_draft_yes_waits_for_the_place_to_return() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads_all(&id, ADDRESS, "sent", WAS_ONE).await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, [&*task]);
    office.reads_in(&id, ADDRESS, "sent", WAS_ONE, None).await?;
    office
        .nothing_acts("the source no longer names the place")
        .await?;
    assert_eq!(
        office.begins(&task, &id).await?,
        Allowed::No(NotNow::Rule(No::Unplaced))
    );
    office.reads_all(&id, ADDRESS, "sent", WAS_ONE).await?;
    assert_eq!(office.acts().await?, [task]);
    Ok(())
}

#[tokio::test]
async fn a_merge_hold_leaves_the_yes_to_a_draft_in_place() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    let store = &office.desk.store;
    let number = done(store.hold_merge(tap(), &id).await?);
    assert_eq!(office.acts().await?, [&*task], "printing is no merge");
    done(store.end_hold(tap(), &id, number).await?);
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    assert_eq!(office.acts().await?, [task]);
    office.reads(&id, ADDRESS, "another", Some(false)).await?;
    office.nothing_acts("a new commit").await?;
    Ok(())
}

/// The rules of the owner rest at each draft, and after it until their yes to exactly what is there.
#[tokio::test]
async fn nothing_acts_at_a_draft_nor_after_it_without_a_yes_to_that_commit() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    let ours = office.adds(&other, KIND, "7", ADDRESS).await?;
    assert_eq!(ours, id, "both tasks have the same one");
    let both = {
        let mut both = [task.clone(), other];
        both.sort();
        both
    };
    office.nothing_acts("nobody read it").await?;
    let no = |drafted| Allowed::No(NotNow::Rule(No::Draft(drafted)));
    for (draft, why) in [
        (Some(true), Drafted::Still),
        // The artifact type can tell, and did not.
        (None, Drafted::Unknown),
        (Some(false), Drafted::Unapproved),
    ] {
        office.reads(&id, ADDRESS, "sent", draft).await?;
        office.nothing_acts(&format!("{why:?}")).await?;
        assert_eq!(office.begins(&task, &id).await?, no(why));
        let yes = office.says_yes(&id, "sent").await?;
        let counts = why == Drafted::Unapproved;
        assert_eq!(yes == Tapped::Done(()), counts, "{why:?}: {yes:?}");
    }
    assert_eq!(office.acts().await?, both);

    // Whoever puts another commit there, and also if they take it out again.
    let outdated = Tapped::Refused(Refusal::Outdated);
    office.reads(&id, ADDRESS, "theirs", Some(false)).await?;
    office.nothing_acts("another commit").await?;
    assert_eq!(office.says_yes(&id, "sent").await?, outdated);
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    office.nothing_acts("the first one is back").await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, both);

    // Nobody knows for a while, and then somebody made it a draft again.
    office.reads(&id, ADDRESS, "sent", None).await?;
    office.nothing_acts("nobody knows").await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    assert_eq!(office.acts().await?, both, "nothing was different");
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    office.nothing_acts("it was a draft again").await?;
    done(office.says_yes(&id, "sent").await?);
    let begun = office.begins(&task, &id).await?;
    assert!(matches!(begun, Allowed::Now { .. }), "{begun:?}");
    Ok(())
}

/// Only an owner's tap counts, and what is kept says who gave the yes, to what, and what they read.
#[tokio::test]
async fn the_tap_that_ends_the_draft_is_the_yes_if_it_happened() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let raw = &office.desk.raw;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    let ends = done(office.finishes(&id).await?);
    office.nothing_acts("it is one still").await?;
    let kept = sqlx::query_as("SELECT version, by, who, names->'read', action FROM draft_yeses");
    let kept: Vec<(String, String, String, String, String)> = kept.fetch_all(raw).await?;
    let one = ["sent", "owner", "drew", r#"["Print it"]"#, &ends].map(String::from);
    let [version, by, who, names, action] = one;
    assert_eq!(kept, [(version, by, who, names, action)]);
    // GitHub refused. Somebody else ends the draft then, so that tap was no yes to it.
    office.ends(&ends, ActionState::Refused).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    office.nothing_acts("it was refused").await?;

    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    let ends = done(office.finishes(&id).await?);
    office.ends(&ends, ActionState::Did).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    assert_eq!(office.acts().await?, [&*task]);
    // One day something else can give it. Nobody lets it now.
    let other = "UPDATE draft_yeses SET by='workflow' WHERE ended IS NULL";
    sqlx::query(other).execute(raw).await?;
    office.nothing_acts("no owner said that").await?;
    let other = "UPDATE draft_yeses SET by='owner', version='another' WHERE ended IS NULL";
    sqlx::query(other).execute(raw).await?;
    office.nothing_acts("that was to another commit").await?;
    Ok(())
}

/// Whatever comes next is not what the owner said yes to, although the same commit is there still.
#[tokio::test]
async fn opening_the_work_again_ends_the_yes_after_a_draft() -> Result<()> {
    for how in ["sent back", "taken back", "a newer design", "dropped"] {
        let (office, task, other) = with_a_rule().await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        let (first, id) = office.has_a_draft(&task).await?;
        // The rules of another task that has it too would still count.
        office.adds(&other, KIND, "7", ADDRESS).await?;
        office.reads(&id, ADDRESS, "sent", Some(false)).await?;
        done(office.says_yes(&id, "sent").await?);
        assert_eq!(office.acts().await?.len(), 2);
        match how {
            "sent back" => office.send_back(&first, "one").await?,
            "dropped" => drop(desk.drop(&task).await?),
            _ => {
                office.accepts(&task, &first).await?;
                assert_eq!(office.acts().await?.len(), 2, "accepting ends nothing");
                if how == "taken back" {
                    office.takes_back(&task, &first).await?;
                } else {
                    let left_out = only(store, &task).await?.left_out;
                    let shown = Approve {
                        revision: 1,
                        newest: 1,
                        publication: 1,
                        accepted: 0,
                        plan: desk.plan(&task).await?.version,
                        closes: &[],
                        stops: &[],
                        outdates: &[],
                        left_out: left_out.as_ref().map(|one| &*one.id),
                        starts: None,
                        review: None,
                        drafts: None,
                        optional: &[],
                        rollouts: &[],
                        changes: ChangesShown::default(),
                    };
                    done(store.approve(tap(), &task, shown).await?);
                }
            }
        }
        office.nothing_acts(how).await?;
        office.reads(&id, ADDRESS, "sent", Some(false)).await?;
        done(office.says_yes(&id, "sent").await?);
        assert!(office.acts().await?.contains(&other), "{how}");
    }
    Ok(())
}

/// Two tasks can have one pull request. Only the changes of the one that is opened again are compared.
#[tokio::test]
async fn opening_the_other_task_with_the_same_draft_again_ends_the_yes() -> Result<()> {
    for how in ["sent back", "taken back", "brought back"] {
        let (office, task, other) = with_a_rule().await?;
        let reads = sqlx::query("UPDATE phases SET read_only=1 WHERE task=? AND position>1");
        reads.bind(&other).execute(&office.desk.raw).await?;
        let (_, id) = office.has_a_draft(&task).await?;
        assert_eq!(office.adds(&other, KIND, "7", ADDRESS).await?, id);
        let first = office.hands_in(&other, "two").await?;
        if how != "sent back" {
            office.accepts(&other, &first).await?;
        }
        office.reads(&id, ADDRESS, "sent", Some(false)).await?;
        done(office.says_yes(&id, "sent").await?);
        assert_eq!(office.acts().await?.len(), 2, "{how}");
        match how {
            "sent back" => office.send_back(&first, "two").await?,
            "taken back" => office.takes_back(&other, &first).await?,
            _ => {
                let store = &office.desk.store;
                let left = only(store, &other).await?.left_out;
                done(store.bring_back(tap(), &other, &left.unwrap().id).await?);
            }
        }
        office.nothing_acts(how).await?;
    }
    Ok(())
}

/// What the owner saw of another change of the task is still there, whatever becomes of this one.
#[tokio::test]
async fn opening_one_change_again_leaves_the_yes_to_another() -> Result<()> {
    for how in ["sent back", "taken back", "brought back"] {
        let (office, task, _) = with_a_rule().await?;
        let (desk, store) = (&office.desk, &office.desk.store);
        desk.another_change(&task).await?;
        let handed = done(desk.start(&task, 3).await?);
        store.lease(&handed.worker, order().policy).await?;
        let result = desk.propose_files(&handed, "two").await?;
        let of = office.due(&task).await?.expect("it is due");
        let sent = office.opens_as(&of, "two", 8).await?;
        done(desk.decide(store, tap(), &result).await?);
        office.accepts_the_rest(&task, &[4, 5], "two").await?;
        let other = office.has_a_yes(&task, &sent, 8).await?;
        // Somebody opened one more by hand, and the owner linked that to a step of the same change.
        let nine = "https://github.com/tide/timer/pull/9";
        let by_hand = office.adds(&task, KIND, "9", nine).await?;
        let its = "UPDATE artifact_links SET at=5, phase=(SELECT id FROM phases WHERE position=4) WHERE artifact=?";
        let its = sqlx::query(its).bind(&by_hand).execute(&desk.raw).await?;
        assert_eq!(its.rows_affected(), 1);
        for draft in [true, false] {
            office.reads(&by_hand, nine, "own", Some(draft)).await?;
        }
        done(office.says_yes(&by_hand, "own").await?);

        let first = office.hands_in(&task, "one").await?;
        if how == "brought back" {
            // Only what never left this computer can be.
            office.accepts(&task, &first).await?;
            let view = store.task("home", &task).await?.unwrap();
            let left = view.lines[0].left_out.as_ref().unwrap();
            done(store.bring_back(tap(), &task, &left.id).await?);
        } else {
            let of = office.due(&task).await?.expect("it is due");
            let sent = office.opens_as(&of, "one", 7).await?;
            office.has_a_yes(&task, &sent, 7).await?;
            assert_eq!(office.acts().await?, [&*task; 3]);
            if how == "taken back" {
                office.accepts(&task, &first).await?;
                assert_eq!(office.acts().await?.len(), 3, "accepting ends nothing");
                office.takes_back(&task, &first).await?;
            } else {
                office.send_back(&first, "one").await?;
            }
        }
        assert_eq!(office.acts().await?, [&*task; 2], "{how}");
        let left = "SELECT artifact FROM draft_yeses WHERE ended IS NULL ORDER BY rowid";
        let left: Vec<String> = sqlx::query_scalar(left).fetch_all(&desk.raw).await?;
        assert_eq!(left, [other, by_hand], "{how}");
    }
    Ok(())
}

/// Two changes can be the same commit for a while. What Orchard puts onto one of them says nothing about
/// the other.
#[tokio::test]
async fn a_later_commit_for_one_change_leaves_the_yes_to_the_same_commit_of_another() -> Result<()>
{
    let (office, task, _) = with_a_rule().await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    desk.another_change(&task).await?;
    let mut ids = vec![];
    for (position, number) in [(0, 7), (3, 8)] {
        let handed = done(desk.start(&task, position).await?);
        store.lease(&handed.worker, order().policy).await?;
        desk.propose_files(&handed, "one").await?;
        let of = office.due(&task).await?.expect("it is due");
        let sent = office.opens_as(&of, "one", number).await?;
        ids.push(office.has_a_yes(&task, &sent, number).await?);
    }
    sqlx::query("UPDATE sendings SET commit_id='sent-7'")
        .execute(&desk.raw)
        .await?;
    let eight = "https://github.com/tide/timer/pull/8";
    office.reads(&ids[1], eight, "sent-7", Some(false)).await?;
    done(office.says_yes(&ids[1], "sent-7").await?);
    // Somebody else opened these with the same commit. The owner has the last two at a step of the second change
    // and of the first one. Nobody can tell whether the next commit is for the one that is at no step.
    let mut by_hand = vec![];
    for (number, step) in [("9", None), ("10", Some(4)), ("11", Some(1))] {
        let at = format!("https://github.com/tide/timer/pull/{number}");
        let id = office.adds(&task, KIND, number, &at).await?;
        let its = "UPDATE artifact_links SET phase=(SELECT id FROM phases WHERE position=? AND task=artifact_links.task) WHERE artifact=?";
        let its = sqlx::query(its).bind(step).bind(&id);
        its.execute(&desk.raw).await?;
        for draft in [true, false] {
            office.reads(&id, &at, "sent-7", Some(draft)).await?;
        }
        done(office.says_yes(&id, "sent-7").await?);
        office.grant_change(&task, &id).await?;
        by_hand.push(id);
    }
    assert_eq!(office.acts().await?, [&*task; 5]);
    sqlx::raw_sql(
        "CREATE TEMP TABLE later AS SELECT * FROM sendings WHERE number=7;
        UPDATE later SET id='later', onto=7, number=NULL, commit_id='next', state='sending', stood=NULL,
            request_there='no', branch_there='no';
        UPDATE sendings SET later='later' WHERE number=7;
        INSERT INTO sendings SELECT * FROM later; DROP TABLE later;",
    )
    .execute(&desk.raw)
    .await?;
    assert_eq!(office.acts().await?, [&*task; 2]);
    for (id, goes) in by_hand.iter().zip([false, true, false]) {
        let begun = office.begins(&task, id).await?;
        assert_eq!(matches!(begun, Allowed::Now { .. }), goes, "{begun:?}");
    }
    // Also while Orchard has not linked what it sent, because its address says which one that is.
    sqlx::query("UPDATE sendings SET artifact=NULL WHERE number=8")
        .execute(&desk.raw)
        .await?;
    // The address identifies the draft, but no longer proves this task created it.
    assert_eq!(
        office.begins(&task, &ids[1]).await?,
        Allowed::No(NotNow::NeedsAccess)
    );
    office.grant_change(&task, &ids[1]).await?;
    let begun = office.begins(&task, &ids[1]).await?;
    assert!(matches!(begun, Allowed::Now { .. }), "{begun:?}");
    Ok(())
}

/// Two artifact types know one pull request, and one of them lost its address or has the new one of a repository that
/// was renamed. What Orchard puts there is a later commit for both all the same.
#[tokio::test]
async fn a_later_commit_ends_the_yes_under_another_kind_wherever_that_says_it_is() -> Result<()> {
    for renamed in [false, true] {
        let (office, task, other) = with_a_rule().await?;
        let raw = &office.desk.raw;
        let (first, id) = office.has_a_draft(&task).await?;
        let twice = office.adds(&other, OTHER_KIND, "seven", ADDRESS).await?;
        let commit = match renamed {
            true => {
                office.repairs(&task, &first).await?;
                "sent-2"
            }
            false => "sent",
        };
        office.reads(&twice, ADDRESS, commit, Some(false)).await?;
        done(office.says_yes(&twice, commit).await?);
        assert_eq!(office.acts().await?, [&*other], "renamed: {renamed}");
        // Only the first commit still says where it was, because Orchard never linked that one.
        for sql in [
            "UPDATE sendings SET artifact=iif(onto IS NULL, NULL, ?1) WHERE ?2 IS NOT NULL",
            "UPDATE artifacts SET link=?2 WHERE id=?1",
        ] {
            let sql = sqlx::query(sql).bind(&id).bind(renamed.then_some(RENAMED));
            sql.execute(raw).await?;
        }
        assert_eq!(office.acts().await?, [&*other], "renamed: {renamed}");
        sqlx::raw_sql(
            "CREATE TEMP TABLE next AS SELECT * FROM sendings WHERE later IS NULL;
            UPDATE next SET id='next', onto=7, number=NULL, commit_id='next', state='sending', stood=NULL,
                request_there='no', branch_there='no';
            UPDATE sendings SET later='next' WHERE later IS NULL;
            INSERT INTO sendings SELECT * FROM next; DROP TABLE next;",
        )
        .execute(raw)
        .await?;
        office.nothing_acts(&format!("renamed: {renamed}")).await?;
    }
    Ok(())
}

/// Orchard did not open it, but it read that it is a draft. The owner went on without some phases, and
/// takes that back.
#[tokio::test]
async fn a_draft_of_somebody_else_is_one_too() -> Result<()> {
    let (office, _, _) = with_a_rule().await?;
    let store = &office.desk.store;
    let task = office.drafts("Mine").await?;
    let id = office
        .adds(&task, KIND, "8", "https://github.com/tide/timer/pull/8")
        .await?;
    let there = "https://github.com/tide/timer/pull/8";
    office.reads(&id, there, "theirs", Some(false)).await?;
    assert_eq!(office.acts().await?, [&*task], "it never was one");
    office.reads(&id, there, "theirs", Some(true)).await?;
    office.nothing_acts("a draft").await?;
    office.reads(&id, there, "theirs", Some(false)).await?;
    office.nothing_acts("it was one").await?;

    let first = office.hands_in(&task, "one").await?;
    office.accepts(&task, &first).await?;
    done(office.says_yes(&id, "theirs").await?);
    let left = only(store, &task).await?.left_out.unwrap();
    done(store.bring_back(tap(), &task, &left.id).await?);
    office.nothing_acts("brought back").await?;
    Ok(())
}

/// Orchard forgets the draft with its project, but not that it was one. The yes is still to come for
/// whoever has it, under its old name or a new one, and for another artifact type too.
#[tokio::test]
async fn a_draft_stays_one_after_its_project_is_deleted() -> Result<()> {
    let shouted = "https://github.com/Tide/TIMER/pull/7";
    for (had_it, of, theirs, at, commit) in [
        (true, KIND, "7", ADDRESS, "theirs"),
        (true, OTHER_KIND, "seven", ADDRESS, "theirs"),
        (false, KIND, "7", RENAMED, "theirs"),
        (false, OTHER_KIND, "seven", shouted, "theirs"),
        (false, OTHER_KIND, "seven", RENAMED, "sent"),
    ] {
        let when = format!("{had_it} {of} {at} {commit}");
        let (mut office, task, _) = with_a_rule().await?;
        let elsewhere = new_project(&office.desk.store).await?;
        let own = std::mem::replace(&mut office.desk.project, elsewhere.clone());
        let other = office.desk.ready("There").await?;
        office.desk.project = own;
        let desk = &office.desk;
        office.lets_print(&elsewhere).await?;
        office.has_a_draft(&task).await?;
        if had_it {
            office.adds(&other, of, theirs, at).await?;
        }
        office.deletes(&desk.project).await?;
        let id = office.adds(&other, of, theirs, at).await?;
        office.reads(&id, at, commit, Some(false)).await?;
        office.nothing_acts(&when).await?;
        done(office.says_yes(&id, commit).await?);
        assert_eq!(office.acts().await?, [other], "{when}");
        // Nobody can read out of the data what that was.
        let marks = sqlx::query_scalar("SELECT group_concat(mark) FROM drafts_known");
        let marks: String = marks.fetch_one(&desk.raw).await?;
        assert!(
            !marks.contains("tide") && !marks.contains("sent"),
            "{marks}"
        );
    }
    Ok(())
}

/// Its repository has another name, before Orchard linked it or after that, and a repair comes.
#[tokio::test]
async fn a_draft_stays_one_under_another_name() -> Result<()> {
    // Linked, and then another artifact type finds it there.
    let (office, task, other) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, RENAMED, "sent", Some(true)).await?;
    let twice = office.adds(&other, OTHER_KIND, "seven", RENAMED).await?;
    office.reads(&twice, RENAMED, "theirs", Some(false)).await?;
    office.nothing_acts("another artifact type").await?;

    // The owner is faster than Orchard.
    let (office, task, _) = with_a_rule().await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    office.is_open(&of, "one").await?;
    let id = office.adds(&task, KIND, "7", RENAMED).await?;
    office.reads(&id, RENAMED, "sent", Some(false)).await?;
    office.nothing_acts("the first commit").await?;
    office.repairs(&task, &first).await?;
    office.reads(&id, RENAMED, "sent-2", Some(false)).await?;
    office.nothing_acts("the repair").await?;

    // Nobody read it before the repair is there.
    let (office, task, _) = with_a_rule().await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    office.is_open(&of, "one").await?;
    office.repairs(&task, &first).await?;
    let id = office.adds(&task, KIND, "7", RENAMED).await?;
    office.reads(&id, RENAMED, "sent-2", Some(false)).await?;
    office.nothing_acts("only the repair").await?;
    Ok(())
}

/// Orchard asked GitHub to open it and does not know that it did, but the owner finds it.
#[tokio::test]
async fn a_draft_whose_answer_got_lost_is_one() -> Result<()> {
    let elsewhere = There {
        branch: Some(true),
        request: Some(false),
    };
    for (at, commit, target) in [
        (ADDRESS, "sent", false),
        (RENAMED, "sent", false),
        // Somebody went on with it at once.
        (ADDRESS, "theirs", false),
        // Somebody gave it another target, so a look says that none is there as it was sent.
        (ADDRESS, "sent", true),
        (ADDRESS, "theirs", true),
    ] {
        let (office, task, other) = with_a_rule().await?;
        let store = &office.desk.store;
        // The clock went back since.
        office.loses_the_answer(&task, 600).await?;
        if target {
            let was = only(store, &task).await?.sending.unwrap();
            store.found_elsewhere("home", &was.id, 7).await?;
            assert!(store.looked("home", &was, elsewhere, "For next.").await?);
        }
        let id = office.adds(&other, KIND, "7", at).await?;
        office.reads(&id, at, commit, Some(false)).await?;
        office
            .nothing_acts(&format!("{at} {commit} {target}"))
            .await?;
        done(office.says_yes(&id, commit).await?);
        assert_eq!(office.acts().await?, [other]);
    }
    Ok(())
}

/// While the answer of a draft is lost, each new pull request there can be it, but none that Orchard knows.
#[tokio::test]
async fn what_the_owner_opened_is_not_the_lost_draft() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    let store = &office.desk.store;
    office.loses_the_answer(&task, 5).await?;
    let usual = office.accepted("Usual").await?;
    let new = NewSending {
        commit: "usual".into(),
        ..sending(&office.desk.result(&usual).await?.unwrap())
    };
    let sent = done(store.send(tap(), &usual, &new, (None, None)).await?);
    let state = SendingState::Opened {
        number: 8,
        as_sent: true,
        draft: false,
        stood: Stood::Open,
        merged_as: None,
        by_us: true,
        created: false,
    };
    let there = There {
        branch: Some(true),
        request: Some(true),
    };
    store.sent("home", (&sent.id, 1), &state, there).await?;
    let id = office.adds(&other, KIND, "8", EIGHT).await?;
    office.reads(&id, EIGHT, "usual", Some(false)).await?;
    assert_eq!(office.acts().await?, [other]);
    Ok(())
}

/// GitHub can say that it is a draft and nothing of before, and data from before has only what was read. So
/// Orchard keeps that, and for each artifact type that has the same one.
#[tokio::test]
async fn what_was_read_as_a_draft_stays_one_under_every_kind() -> Result<()> {
    let is_one = (Some(true), None, None);
    let (office, task, other) = with_a_rule().await?;
    let id = office.adds(&task, KIND, "8", EIGHT).await?;
    let twice = office.adds(&other, OTHER_KIND, "eight", EIGHT).await?;
    office.reads(&twice, EIGHT, "theirs", Some(false)).await?;
    assert_eq!(office.acts().await?, [&*other], "it never was one");
    office.reads_all(&id, EIGHT, "theirs", is_one).await?;
    office
        .nothing_acts("the other artifact type read that")
        .await?;
    office.reads(&id, EIGHT, "theirs", Some(false)).await?;
    office.nothing_acts("it was one").await?;

    let (mut office, task, _) = with_a_rule().await?;
    let id = office.adds(&task, KIND, "8", EIGHT).await?;
    office.reads_all(&id, EIGHT, "theirs", is_one).await?;
    sqlx::raw_sql(WITHOUT_DRAFTS)
        .execute(&office.desk.raw)
        .await?;
    office.desk.restart().await?;
    office.reads(&id, EIGHT, "theirs", Some(false)).await?;
    office.nothing_acts("before the upgrade").await?;
    Ok(())
}

/// The owner had added it before Orchard knew that it is the draft: a look finds its new address, or the
/// answer comes at last.
#[tokio::test]
async fn what_was_there_already_can_turn_out_to_be_the_draft() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    office.has_a_draft(&task).await?;
    let id = office.adds(&other, OTHER_KIND, "seven", RENAMED).await?;
    office.reads(&id, RENAMED, "theirs", Some(false)).await?;
    assert_eq!(office.acts().await?, [&*other], "nobody can know it");
    office.reads(&id, ADDRESS, "theirs", Some(false)).await?;
    office.nothing_acts("its address is the one").await?;

    let (office, task, other) = with_a_rule().await?;
    let id = office.adds(&other, KIND, "7", ADDRESS).await?;
    office.reads(&id, ADDRESS, "theirs", Some(false)).await?;
    assert_eq!(office.acts().await?, [&*other], "it never was one");
    office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    office.is_open(&of, "one").await?;
    office.nothing_acts("Orchard opened it").await?;
    Ok(())
}

/// The owner said yes for the task that had it, and only then Orchard finds that it is its draft for
/// another one. Nobody told them what the rules of that task do.
#[tokio::test]
async fn a_draft_that_is_linked_after_the_yes_waits_for_the_owner() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    let sent = office.is_open(&of, "one").await?;
    let id = office.adds(&other, KIND, "7", ADDRESS).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, [&*other]);
    office.is_linked(&sent).await?;
    assert_eq!(office.acts().await?, [&*other]);
    assert!(!office.link_of(&task).await?.confirmed);
    Ok(())
}

/// The copy is from while the draft was on its way, and a yes from then is none to what is there now.
#[tokio::test]
async fn an_older_copy_knows_the_draft_and_no_yes() -> Result<()> {
    for linked in [false, true] {
        let (mut office, task, _) = with_a_rule().await?;
        if linked {
            let (_, id) = office.has_a_draft(&task).await?;
            office.reads(&id, ADDRESS, "sent", Some(false)).await?;
            done(office.says_yes(&id, "sent").await?);
            assert_eq!(office.acts().await?, [&*task]);
        } else {
            office.loses_the_answer(&task, 5).await?;
        }
        let folder = tempfile::tempdir()?;
        let copy = folder.path().join("copy.db");
        orchard_store::copy_data(&office.desk.file, &copy).await?;
        orchard_store::end_what_was_allowed(&copy, &office.desk.file).await?;
        let store = Store::open(&copy).await?;
        store.stopped_sending().await?;
        let data = format!("sqlite://{}", copy.display());
        office.desk.raw = sqlx::SqlitePool::connect(&data).await?;
        std::mem::replace(&mut office.desk.store, store)
            .close()
            .await;
        let id = office.adds(&task, KIND, "7", ADDRESS).await?;
        office.reads(&id, ADDRESS, "sent", Some(false)).await?;
        office.nothing_acts(&format!("linked: {linked}")).await?;
    }
    Ok(())
}

/// Orchard put a later commit there, and the page still shows the one before.
#[tokio::test]
async fn a_yes_to_the_commit_before_the_repair_is_none() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let (first, id) = office.has_a_draft(&task).await?;
    let outdated = Tapped::Refused(Refusal::Outdated);
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    let second = office.repairs(&task, &first).await?;
    office.nothing_acts("nobody read the repair").await?;
    office.accepts(&task, &second).await?;
    assert_eq!(office.says_yes(&id, "sent").await?, outdated);
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    assert_eq!(
        office.finishes(&id).await?,
        Tapped::Refused(Refusal::Outdated)
    );
    office.reads(&id, ADDRESS, "sent-2", Some(false)).await?;
    office.nothing_acts("the repair").await?;
    done(office.says_yes(&id, "sent-2").await?);
    assert_eq!(office.acts().await?, [task]);
    Ok(())
}

/// Being careful must not leave the owner without a way: they can say yes to whatever is there, and
/// what is no draft needs none.
#[tokio::test]
async fn a_yes_is_possible_for_each_commit_and_other_pull_requests_need_none() -> Result<()> {
    // The accepted work has the same content as the draft, but as another commit that nobody sends.
    let (office, task, _) = with_a_rule().await?;
    let (first, id) = office.has_a_draft(&task).await?;
    office.send_back(&first, "one").await?;
    let same = office.hands_in(&task, "one-again").await?;
    office.accepts(&task, &same).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, [task]);

    // One in another repository has the number of a draft that never was linked.
    let (office, task, other) = with_a_rule().await?;
    office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    office.is_open(&of, "one").await?;
    office.desk.drop(&task).await?;
    let tables = "https://github.com/kim/tables/pull/7";
    let id = office.adds(&other, KIND, "70", tables).await?;
    office.reads(&id, tables, "theirs", Some(false)).await?;
    assert_eq!(office.acts().await?, [other]);
    Ok(())
}

/// Data from before says only what was sent. That is enough to know the drafts in it, and a link that
/// was confirmed then is no yes to one.
#[tokio::test]
async fn data_from_before_knows_its_drafts() -> Result<()> {
    let (mut office, task, other) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    let six = "https://github.com/tide/timer/pull/6";
    let usual = office.adds(&other, KIND, "6", six).await?;
    office.reads(&usual, six, "theirs", Some(false)).await?;
    sqlx::raw_sql(WITHOUT_DRAFTS)
        .execute(&office.desk.raw)
        .await?;
    office.desk.restart().await?;
    office.reads(&id, ADDRESS, "theirs", Some(false)).await?;
    assert_eq!(office.acts().await?, [other], "only the usual one");
    done(office.says_yes(&id, "theirs").await?);
    assert_eq!(office.acts().await?.len(), 2);
    Ok(())
}

const EIGHT: &str = "https://github.com/tide/timer/pull/8";

/// A rule really tries, which writes an action down if it may.
async fn no_rule_begins(
    office: &Office,
    task: &str,
    id: &str,
    why: Drafted,
    when: &str,
) -> Result<()> {
    let begun = office.begins(task, id).await?;
    let no = Allowed::No(NotNow::Rule(No::Draft(why)));
    assert_eq!(begun, no, "{when}");
    Ok(())
}

/// Another project of this owner, with a task and the same rule.
async fn another_project(office: &mut Office) -> Result<String> {
    let elsewhere = new_project(&office.desk.store).await?;
    let own = std::mem::replace(&mut office.desk.project, elsewhere.clone());
    let other = office.desk.ready("There").await?;
    office.desk.project = own;
    office.lets_print(&elsewhere).await?;
    Ok(other)
}

/// What GitHub says of one that was a draft, was made ready, and never became one again.
const WAS_ONE: (Option<bool>, Option<bool>, Option<u32>) = (Some(false), Some(true), Some(0));

/// GitHub knows by itself what something was. So nothing acts there whatever Orchard missed: an answer that
/// got lost and a commit that somebody replaced, a project that is deleted, or a look that came too late.
#[tokio::test]
async fn what_orchard_missed_is_in_the_history_of_the_place() -> Result<()> {
    let unapproved = Drafted::Unapproved;
    // The answer got lost, and nobody finds our commit in what is there now.
    let (office, task, other) = with_a_rule().await?;
    let store = &office.desk.store;
    office.loses_the_answer(&task, 5).await?;
    let was = only(store, &task).await?.sending.unwrap();
    let there = There {
        branch: Some(true),
        request: Some(false),
    };
    let says = "Pull request #7 at tide/timer is from this branch, but without this commit.";
    assert!(store.looked("home", &was, there, says).await?);
    let id = office.adds(&other, KIND, "7", ADDRESS).await?;
    office.reads_all(&id, ADDRESS, "theirs", WAS_ONE).await?;
    no_rule_begins(&office, &other, &id, unapproved, "our commit was replaced").await?;
    // It is no trap either: the owner can say yes to it.
    done(office.says_yes(&id, "theirs").await?);
    assert_eq!(office.acts().await?, [&*other]);

    // The same, and its project is gone.
    let (mut office, task, _) = with_a_rule().await?;
    let other = another_project(&mut office).await?;
    let store = &office.desk.store;
    office.loses_the_answer(&task, 5).await?;
    let was = only(store, &task).await?.sending.unwrap();
    let left = store.leave_sending(tap(), &task, (&was.id, was.tries), Some(&was));
    done(left.await?);
    office.deletes(&office.desk.project).await?;
    let id = office.adds(&other, KIND, "7", ADDRESS).await?;
    office.reads_all(&id, ADDRESS, "theirs", WAS_ONE).await?;
    no_rule_begins(&office, &other, &id, unapproved, "its project is deleted").await?;

    // Orchard opened a usual one, and its own look with `gh` saw a draft before any artifact type read it.
    let office = Office::open(Who::ByItself).await?;
    office.lets_print(&office.desk.project).await?;
    let store = &office.desk.store;
    let task = office.accepted("A").await?;
    let of = office.due(&task).await?.expect("it is due");
    let new = sending(&of.result);
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    let sent = sent.await?.expect("it goes").id;
    assert_eq!(store.may_push("home", (&sent, 1)).await?, Ok(()));
    assert_eq!(store.may_ask("home", (&sent, 1)).await?, Ok(()));
    for draft in [false, true, false] {
        office.stands(&sent, Stood::Open, (true, draft)).await?;
    }
    let id = office.adds(&task, KIND, "7", ADDRESS).await?;
    office
        .reads_all(&id, ADDRESS, "sent", (Some(false), Some(true), Some(1)))
        .await?;
    no_rule_begins(
        &office,
        &task,
        &id,
        unapproved,
        "gh said that it is a draft",
    )
    .await
}

/// Data from before says nothing of a draft that somebody else opened, not even once its project is deleted.
#[tokio::test]
async fn a_draft_that_was_read_before_the_upgrade_was_one() -> Result<()> {
    for deleted in [false, true] {
        let (mut office, task, other) = with_a_rule().await?;
        let elsewhere = another_project(&mut office).await?;
        let id = office.adds(&task, KIND, "8", EIGHT).await?;
        office.reads(&id, EIGHT, "theirs", Some(true)).await?;
        sqlx::raw_sql(WITHOUT_DRAFTS)
            .execute(&office.desk.raw)
            .await?;
        office.desk.restart().await?;
        let has_it = match deleted {
            true => elsewhere,
            false => other,
        };
        if deleted {
            office.deletes(&office.desk.project).await?;
        }
        let id = office.adds(&has_it, KIND, "8", EIGHT).await?;
        office.reads_all(&id, EIGHT, "theirs", WAS_ONE).await?;
        let why = Drafted::Unapproved;
        no_rule_begins(&office, &has_it, &id, why, "it was a draft before").await?;
    }
    Ok(())
}

/// Between two looks somebody can make it a draft and end that again. The number says it.
#[tokio::test]
async fn a_draft_again_that_nobody_saw_ends_the_yes() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    let times = |again| (Some(false), Some(true), Some(again));
    // The tap that ended the draft was the yes.
    office
        .reads_all(&id, ADDRESS, "sent", (Some(true), Some(true), Some(0)))
        .await?;
    let ends = done(office.finishes(&id).await?);
    office.ends(&ends, ActionState::Did).await?;
    office.reads_all(&id, ADDRESS, "sent", times(0)).await?;
    assert_eq!(office.acts().await?, [&*task]);
    office.reads_all(&id, ADDRESS, "sent", times(1)).await?;
    let why = Drafted::Unapproved;
    no_rule_begins(&office, &task, &id, why, "a draft again after the tap").await?;

    // The other yes counts for the number that was on screen.
    let outdated = Tapped::Refused(Refusal::Outdated);
    assert_eq!(office.says_yes_to(&id, "sent", 0).await?, outdated);
    done(office.says_yes_to(&id, "sent", 1).await?);
    assert_eq!(office.acts().await?, [&*task]);
    office.reads_all(&id, ADDRESS, "sent", times(3)).await?;
    no_rule_begins(&office, &task, &id, why, "twice more").await?;
    done(office.says_yes(&id, "sent").await?);
    let begun = office.begins(&task, &id).await?;
    assert!(matches!(begun, Allowed::Now { .. }), "{begun:?}");

    // Before the first look after the tap, too.
    let (office, task, _) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    let ends = done(office.finishes(&id).await?);
    office.ends(&ends, ActionState::Did).await?;
    office
        .reads_all(&id, ADDRESS, "sent", (Some(true), Some(true), Some(1)))
        .await?;
    office.nothing_acts("it is a draft again").await?;
    office.reads_all(&id, ADDRESS, "sent", times(1)).await?;
    no_rule_begins(&office, &task, &id, why, "somebody else ended that draft").await
}

/// The program of an artifact type can be wrong, and GitHub can keep something back. A usual pull request goes on as
/// always as long as all of it is said, and stops with whatever is missing or cannot be.
#[tokio::test]
async fn a_usual_pull_request_acts_only_while_its_history_is_whole() -> Result<()> {
    let (office, _, other) = with_a_rule().await?;
    let id = office.adds(&other, KIND, "8", EIGHT).await?;
    let never = (Some(false), Some(false), Some(0));
    for commit in ["theirs", "theirs", "theirs-2"] {
        office.reads_all(&id, EIGHT, commit, never).await?;
        assert_eq!(office.acts().await?, [&*other], "nobody has to say yes");
    }
    let (no, yes) = (Some(false), Some(true));
    for (says, what) in [
        ((None, no, Some(0)), "not whether it is one"),
        ((no, None, Some(0)), "not whether it ever was one"),
        ((no, no, None), "not how often again"),
        ((no, no, Some(1)), "again without ever"),
    ] {
        office.reads_all(&id, EIGHT, "theirs-2", says).await?;
        no_rule_begins(&office, &other, &id, Drafted::Unknown, what).await?;
    }

    // It was made a draft again twice, and the owner said yes after that. Then it is said to be fewer.
    let id = office.adds(&other, KIND, "9", ADDRESS).await?;
    office
        .reads_all(&id, ADDRESS, "theirs", (no, yes, Some(2)))
        .await?;
    done(office.says_yes(&id, "theirs").await?);
    assert_eq!(office.acts().await?, [&*other]);
    for fewer in [1, 0] {
        office
            .reads_all(&id, ADDRESS, "theirs", (no, yes, Some(fewer)))
            .await?;
        no_rule_begins(&office, &other, &id, Drafted::Unknown, "fewer than before").await?;
        assert_ne!(office.says_yes(&id, "theirs").await?, Tapped::Done(()));
    }
    office
        .reads_all(&id, ADDRESS, "theirs", (no, yes, Some(2)))
        .await?;
    assert_eq!(office.acts().await?, [other]);
    Ok(())
}

/// An artifact type that knows no drafts cannot say that a pull request is none. Elsewhere its rules act as always.
#[tokio::test]
async fn a_kind_without_drafts_acts_at_no_pull_request() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    let store = &office.desk.store;
    office.loses_the_answer(&task, 5).await?;
    let id = office.adds(&other, OTHER_KIND, "seven", ADDRESS).await?;
    let plain = outside::letters("files");
    for (at, acts) in [
        (ADDRESS, false),
        ("https://git.cafe.example/tide/timer/pull/12", false),
        ("https://mail.cafe.example/letters/7", true),
    ] {
        let mut look = outside::Letter::default().look();
        (look.link, look.reading.version) = (Some(at.into()), "theirs".into());
        outside::see_as(store, ("home", &id), 6000, &plain, &look).await?;
        let here = store.rules_here("home", &id, &plain, 9).await?;
        assert_eq!(here.len(), 1, "{at}");
        let (choice, now) = (&here[0].rule.choice, here[0].standing);
        let may = choice.allows(Asker::Orchard, &Values::new(), &here[0].fields, now, None);
        let no = No::Draft(Drafted::Untold);
        assert_eq!(may.err(), (!acts).then_some(no), "{at}");
    }
    Ok(())
}

/// What the owner reads before their yes has the rights of the Lead and of the worker in it, because those
/// begin with that yes as well. Those that ended are not there.
#[tokio::test]
async fn the_yes_names_what_agents_may_do_from_then_on() -> Result<()> {
    for (who, asker) in [(Who::Lead, Asker::Lead), (Who::Worker, Asker::Worker)] {
        let office = Office::open(Who::Owner).await?;
        let store = &office.desk.store;
        let choice = Choice {
            who,
            conditions: vec![],
            input: Default::default(),
            every_hours: None,
            ready: None,
            again: None,
        };
        for action in [PRINT, "finish"] {
            let new = NewRule {
                kind: KIND,
                action,
                place: RulePlace::Project,
                choice: Some(&choice),
                says: "Without asking",
                digest: "files",
                was: 0,
            };
            done(store.set_rule(tap(), &office.desk.project, new, 1).await?);
        }
        let task = office.drafts("A").await?;
        let (first, id) = office.has_a_draft(&task).await?;
        office.reads(&id, ADDRESS, "sent", Some(false)).await?;

        let at = RulesFor::Task(&task, Some(&id));
        let kind = kind();
        let named = async |whose: &[Who]| -> Result<Vec<_>> {
            let all = store.without_asking("home", at, (KIND, &kind), whose);
            let all = all.await?.into_iter();
            Ok(all
                .map(|(rule, _, permission)| {
                    assert_eq!(
                        permission,
                        orchard_store::RuleAccess::Allowed,
                        "the task has its create receipt"
                    );
                    (rule.action, rule.choice.who)
                })
                .collect())
        };
        let everybody = [Who::ByItself, Who::Lead, Who::Worker];
        let names = named(&everybody).await?;
        assert_eq!(
            names,
            [(PRINT.to_owned(), who)],
            "and not what ends a draft"
        );
        assert_eq!(named(&[Who::ByItself]).await?, []);
        done(office.says_yes(&id, "sent").await?);
        let mut counts = Vec::new();
        for here in store.rules_here("home", &id, &kind, 9).await? {
            let choice = &here.rule.choice;
            let may = choice.allows(asker, &Values::new(), &here.fields, here.standing, None);
            counts.extend(may.ok().map(|_| (here.rule.action, choice.who)));
        }
        assert_eq!(counts, names, "what counts now, and what the owner read");

        // The task is done, and so are the rights of its agents.
        office.accepts(&task, &first).await?;
        assert_eq!(named(&everybody).await?, []);
    }
    Ok(())
}

/// An old rule for the action that ends a draft does nothing, also where none is and none was.
#[tokio::test]
async fn no_rule_does_what_ends_a_draft() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let store = &office.desk.store;
    let choice = Choice {
        who: Who::ByItself,
        conditions: vec![],
        input: Default::default(),
        every_hours: None,
        ready: None,
        again: None,
    };
    let new = NewRule {
        kind: KIND,
        action: "finish",
        place: RulePlace::Project,
        choice: Some(&choice),
        says: "By itself",
        digest: "files",
        was: 0,
    };
    done(store.set_rule(tap(), &office.desk.project, new, 1).await?);
    let task = office.desk.ready("A").await?;
    let id = office.adds(&task, KIND, "8", EIGHT).await?;
    office.reads(&id, EIGHT, "theirs", Some(false)).await?;
    let look = sqlx::query_scalar("SELECT kept FROM artifacts WHERE id=?").bind(&id);
    let words = words();
    let wanted = ByRule {
        look: look.fetch_one(&office.desk.raw).await?,
        what: ToActFor {
            artifact: &id,
            action: "finish",
            task: &task,
            draft: None,
        },
        kind: &kind(),
        operation: "one",
        words: &|given, _| Ok((given.clone(), words.clone())),
    };
    let begun = store.begin_by_rule("home", wanted, 9).await?;
    assert_eq!(begun, Allowed::No(NotNow::Rule(No::OnlyOwner)));
    Ok(())
}

/// The artifact type only asks for the end of a draft, and what came of it is known later.
fn asks_to_finish() -> OfKind {
    let mut kind = kind();
    let finish = kind.acts.get_mut("finish").expect("it can end a draft");
    finish.later = Some(ComesLater {
        later: Later {
            part: None,
            also: vec![],
            happened: vec![Condition {
                of: Of::Field("unfinished".into()),
                test: Test::Is(Value::YesNo(false)),
            }],
            instead: vec![],
            failed: vec![],
            minutes: 1,
            flaky: vec![],
            real: vec![],
        },
        holds: false,
    });
    kind
}

#[tokio::test]
async fn a_request_to_end_the_draft_that_came_to_nothing_is_no_yes() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let store = &office.desk.store;
    let (_, id) = office.has_a_draft(&task).await?;
    let kind = asks_to_finish();
    let looks = async |at, draft| office.sees(&id, &kind, ADDRESS, at, draft).await;
    looks(6000, true).await?;
    let ends = done(office.finishes_as(&id, &kind).await?);
    office.ends(&ends, ActionState::Asked).await?;
    // Its time is over, and it still is a draft.
    looks(7000, true).await?;
    looks(3_700_000, true).await?;
    done(store.settle_action(tap(), &ends, false, 9_000_000).await?);
    // Somebody else ends it now.
    looks(9_100_000, false).await?;
    office
        .nothing_acts("what the owner asked for did not happen")
        .await
}

/// Two artifact types know the same pull request, each for a task of its own.
#[tokio::test]
async fn opening_the_work_again_ends_the_yes_under_every_kind() -> Result<()> {
    // The repository can get another name, and one of them can be read again before the other.
    for (renamed, designs) in [
        (None, false),
        (Some(0), false),
        (Some(1), false),
        (Some(0), true),
    ] {
        let (office, task, other) = with_a_rule().await?;
        let mine = office.adds(&task, KIND, "8", EIGHT).await?;
        let twin = office.adds(&other, OTHER_KIND, "eight", EIGHT).await?;
        let first = office.hands_in(&task, "one").await?;
        for id in [&mine, &twin] {
            office.reads_all(id, EIGHT, "theirs", WAS_ONE).await?;
            done(office.says_yes(id, "theirs").await?);
        }
        if let Some(one) = renamed {
            let id = [&mine, &twin][one];
            office.reads_all(id, RENAMED, "theirs", WAS_ONE).await?;
        }
        assert_eq!(office.acts().await?.len(), 2, "{renamed:?}");
        if designs {
            let desk = &office.desk;
            desk.approve_again(&task, (1, 1), &[first], None).await?;
        } else {
            office.send_back(&first, "one").await?;
        }
        let why = format!("the work is open again, {renamed:?} has another address");
        office.nothing_acts(&why).await?;
    }
    Ok(())
}

/// Another artifact type goes from one pull request to that of another change, and stays with the first one until it is
/// read again. A repair of the other change is a later commit for it all the same.
#[tokio::test]
async fn a_yes_ends_also_where_an_entry_names_another_pull_request_since() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    let mine = office.adds(&other, KIND, "8", EIGHT).await?;
    let card = office.adds(&other, OTHER_KIND, "eight", EIGHT).await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    let sent = office.is_open(&of, "one").await?;
    let eights = office.hands_in(&other, "eight").await?;
    let sql = format!(
        "CREATE TEMP TABLE its AS SELECT * FROM sendings;
        UPDATE its SET id='s-8', task='{other}', line='{other}-1', result='{eights}', number=8,
            branch='orchard/eight', commit_id='eight', files='eight', artifact='{mine}';
        INSERT INTO sendings SELECT * FROM its; DROP TABLE its;"
    );
    sqlx::raw_sql(&sql).execute(&office.desk.raw).await?;

    office.reads(&card, ADDRESS, "sent", Some(false)).await?;
    office.is_linked(&sent).await?;
    done(office.says_yes(&card, "sent").await?);
    assert_eq!(office.acts().await?, [&*other]);
    office.repairs(&task, &first).await?;
    office.nothing_acts("a repair of the other change").await
}

/// The tap is for the commit on screen, so Orchard adds none while it is at work. What was on its way before
/// it refuses the tap.
#[tokio::test]
async fn a_repair_and_the_tap_that_ends_the_draft_wait_for_each_other() -> Result<()> {
    for how in ["renamed", "only asks for it", "under another artifact type"] {
        let (office, task, other) = with_a_rule().await?;
        let (first, mine) = office.has_a_draft(&task).await?;
        let store = &office.desk.store;
        let later = how == "only asks for it";
        let kind = if later { asks_to_finish() } else { kind() };
        let (id, link) = match how {
            "under another artifact type" => {
                let twin = office.adds(&other, OTHER_KIND, "seven", ADDRESS).await?;
                (twin, ADDRESS)
            }
            _ => (mine, RENAMED),
        };
        office.sees(&id, &kind, link, 6000, true).await?;
        office.send_back(&first, "one").await?;
        let ends = done(office.finishes_as(&id, &kind).await?);
        if later {
            office.ends(&ends, ActionState::Asked).await?;
        }
        let second = office.hands_in(&task, "two").await?;
        let of = office.due(&task).await?.expect("the repair is due");
        let new = NewSending {
            commit: "sent-2".into(),
            ..a_draft(&second, "two", Some(7))
        };
        let sends = async || store.send_by_rule("home", &of, &new, (None, HOW), 5).await;
        assert_eq!(sends().await?, None, "{how}");
        if later {
            // Its time is over, and nobody knows what comes of it.
            office.sees(&id, &kind, link, 7000, true).await?;
            office.sees(&id, &kind, link, 3_700_000, true).await?;
            assert_eq!(sends().await?, None);
            done(store.settle_action(tap(), &ends, false, 9).await?);
        } else {
            office.ends(&ends, ActionState::Refused).await?;
        }
        let sent = sends().await?.expect("the tap came to nothing");
        let refused = office.finishes_as(&id, &kind).await?;
        assert_eq!(refused, Tapped::Refused(Refusal::Outdated));

        // It stopped before it left, so the tap counts again. Then nothing goes on beside that.
        let half = SendingState::Half {
            why: "No answer.".into(),
            seen: String::new(),
        };
        let nothing = There {
            branch: Some(false),
            request: Some(false),
        };
        let shown = (&*sent.id, 1);
        store.sent("home", shown, &half, nothing).await?;
        let ends = done(office.finishes_as(&id, &kind).await?);
        let goes_on = async || store.send_on_by_rule("home", &task, shown).await;
        assert_eq!(goes_on().await?, None, "{how}");
        office.ends(&ends, ActionState::Refused).await?;
        assert!(goes_on().await?.is_some(), "{how}");
    }
    Ok(())
}

/// Orchard links what it sent in the moment between what the owner read and their yes.
#[tokio::test]
async fn a_yes_names_the_rules_of_every_task_that_has_it_by_then() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.expect("it is due");
    let sent = office.is_open(&of, "one").await?;
    // The owner was faster than Orchard and added it for another task.
    let id = office.adds(&other, KIND, "7", ADDRESS).await?;
    for draft in [true, false] {
        office.reads(&id, ADDRESS, "sent", Some(draft)).await?;
        let read = [other.clone()];
        if draft {
            office.is_linked(&sent).await?;
            let ends = office.finishes_for(&id, &kind(), &read, None).await?;
            assert_eq!(ends, Tapped::Refused(Refusal::Outdated));
        } else {
            let yes = office.says_yes_for(&id, "sent", 0, &read).await?;
            assert_eq!(yes, Tapped::Refused(Refusal::Outdated));
            done(office.says_yes(&id, "sent").await?);
            assert_eq!(office.acts().await?.len(), 2);
        }
    }
    Ok(())
}

/// The owner tried it again, or said that it did not happen. So nobody waits for that request any more.
#[tokio::test]
async fn only_the_newest_request_to_end_the_draft_holds_a_repair() -> Result<()> {
    for (how, again) in [
        ("no answer", true),
        ("it ended", true),
        ("no answer", false),
        ("it ended", false),
    ] {
        let (office, task, _) = with_a_rule().await?;
        let store = &office.desk.store;
        let (first, id) = office.has_a_draft(&task).await?;
        let kind = asks_to_finish();
        office.sees(&id, &kind, ADDRESS, 6000, true).await?;
        let before = done(office.finishes_as(&id, &kind).await?);
        if how == "no answer" {
            office.ends(&before, ActionState::Asked).await?;
            office.sees(&id, &kind, ADDRESS, 7000, true).await?;
            office.sees(&id, &kind, ADDRESS, 3_700_000, true).await?;
        } else {
            assert_eq!(store.cut_off_actions("home", "It ended.", 9).await?, 1);
        }
        office.send_back(&first, "one").await?;
        let second = office.hands_in(&task, "two").await?;
        let of = office.due(&task).await?.expect("the repair is due");
        let new = a_draft(&second, "two", Some(7));
        let sends = async || store.send_by_rule("home", &of, &new, (None, HOW), 5).await;
        assert_eq!(sends().await?, None, "{how}: nobody knows");
        if again {
            let tasks = office.tasks_at(&id).await?;
            let next = office.finishes_for(&id, &kind, &tasks, Some(&before));
            let next = done(next.await?);
            assert_eq!(sends().await?, None, "{how}: the next one is at work");
            office.ends(&next, ActionState::Refused).await?;
        } else {
            done(store.settle_action(tap(), &before, false, 9).await?);
        }
        assert!(sends().await?.is_some(), "{how}, {again}");
    }
    Ok(())
}

/// Somebody took the repair out again at GitHub, and a look read that. Nothing is on its way.
#[tokio::test]
async fn the_owner_can_say_yes_to_what_somebody_put_back() -> Result<()> {
    for draft in [true, false] {
        let (office, task, _) = with_a_rule().await?;
        let (first, id) = office.has_a_draft(&task).await?;
        office.reads(&id, ADDRESS, "sent", Some(true)).await?;
        office.repairs(&task, &first).await?;
        office.reads(&id, ADDRESS, "sent", Some(draft)).await?;
        let outdated = match draft {
            true => office.finishes(&id).await? == Tapped::Refused(Refusal::Outdated),
            false => office.says_yes(&id, "sent").await? == Tapped::Refused(Refusal::Outdated),
        };
        assert!(outdated, "nobody read the repair yet");
        office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
        office.reads(&id, ADDRESS, "sent", Some(draft)).await?;
        match draft {
            true => drop(done(office.finishes(&id).await?)),
            false => done(office.says_yes(&id, "sent").await?),
        }
    }
    Ok(())
}

/// The yes named what acts, and it is given although it does not count at this moment. So whatever is linked
/// now has to name that itself.
#[tokio::test]
async fn a_yes_is_given_also_while_it_does_not_count() -> Result<()> {
    let kept = async |office: &Office, id: &str| -> Result<(bool, bool)> {
        let there = office.desk.store.artifact("home", id).await?.unwrap();
        let draft = there.artifact.draft;
        Ok((draft.given, draft.yes))
    };
    for state in [ActionState::Did, ActionState::Unsure, ActionState::Refused] {
        let (office, task, _) = with_a_rule().await?;
        let (_, id) = office.has_a_draft(&task).await?;
        office.reads(&id, ADDRESS, "sent", Some(true)).await?;
        assert_eq!(kept(&office, &id).await?, (false, false));
        let ends = done(office.finishes(&id).await?);
        assert!(kept(&office, &id).await?.0, "at work");
        office.ends(&ends, state).await?;
        let given = state != ActionState::Refused;
        assert_eq!(kept(&office, &id).await?.0, given, "{state:?}");
    }

    let (office, task, _) = with_a_rule().await?;
    let (first, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(kept(&office, &id).await?, (true, true));
    // The repair of accepted work is on its way.
    office.send_back(&first, "one").await?;
    let second = office.hands_in(&task, "two").await?;
    done(office.says_yes(&id, "sent").await?);
    let of = office.due(&task).await?.expect("the repair is due");
    let new = NewSending {
        commit: "sent-2".into(),
        ..a_draft(&second, "two", Some(7))
    };
    let store = &office.desk.store;
    let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
    assert!(sent.await?.is_some());
    assert_eq!(kept(&office, &id).await?, (true, false));
    office.reads(&id, ADDRESS, "sent-2", Some(false)).await?;
    assert_eq!(kept(&office, &id).await?, (false, false));
    Ok(())
}

/// Two artifact types know the same pull request, and each writes its address in its own way, or one read it before its
/// repository got another name.
#[tokio::test]
async fn the_same_commit_is_the_same_one_under_another_address() -> Result<()> {
    for spelling in [
        "https://github.com/tide/timer/pull/7/files",
        "https://github.com/tide/clock/pull/7",
    ] {
        let (office, task, other) = with_a_rule().await?;
        let (first, mine) = office.has_a_draft(&task).await?;
        let twin = office.adds(&other, OTHER_KIND, "seven", spelling).await?;
        for (id, link) in [(&mine, ADDRESS), (&twin, spelling)] {
            // Not one that Orchard sent, because it knows those by themselves.
            office.reads_all(id, link, "theirs", WAS_ONE).await?;
            done(office.says_yes(id, "theirs").await?);
        }
        assert_eq!(office.acts().await?.len(), 2);
        office.send_back(&first, "one").await?;
        office.nothing_acts(spelling).await?;

        // The tap that ends the draft is at work there, and the repair waits for it.
        office.reads(&twin, spelling, "sent", Some(true)).await?;
        let ends = done(office.finishes(&twin).await?);
        let second = office.hands_in(&task, "two").await?;
        let of = office.due(&task).await?.expect("the repair is due");
        let new = a_draft(&second, "two", Some(7));
        let store = &office.desk.store;
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        assert_eq!(sent.await?, None, "{spelling}");
        office.ends(&ends, ActionState::Refused).await?;
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        assert!(sent.await?.is_some(), "{spelling}");
    }
    Ok(())
}

/// The answer to a repair got lost, a look found it all the same, and somebody took it out. Gives the artifact
/// and the sending.
async fn a_repair_was_taken_out(draft: bool) -> Result<(Office, String, String, String)> {
    let (office, task, _) = with_a_rule().await?;
    let (first, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    let sent = office.repairs_and_loses_the_answer(&task, &first).await?;
    office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
    office.reads(&id, ADDRESS, "sent", Some(draft)).await?;
    Ok((office, task, id, sent))
}

/// Then the same repair goes out once more. It is on its way like the first time.
#[tokio::test]
async fn a_repair_that_goes_out_again_and_the_end_of_the_draft_wait_for_each_other() -> Result<()> {
    let refused = |tapped| assert_eq!(tapped, Tapped::Refused(Refusal::Outdated));
    let (office, task, id, sent) = a_repair_was_taken_out(true).await?;
    let store = &office.desk.store;
    let on = store.send_on_by_rule("home", &task, (&sent, 1)).await?;
    assert_eq!(on.expect("once more").tries, 2);
    refused(office.finishes(&id).await?);
    // What a look finds now can be from the first time.
    office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    refused(office.finishes(&id).await?);
    // The second answer gets lost too.
    office.loses(&sent, 2, None).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    refused(office.finishes(&id).await?);
    // Another look finds it, and somebody takes it out once more.
    office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    done(office.finishes(&id).await?);

    // It was there all the time, so no look says that there is another commit.
    let (office, task, id, sent) = a_repair_was_taken_out(true).await?;
    let store = &office.desk.store;
    office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
    let on = store.send_on_by_rule("home", &task, (&sent, 1)).await?;
    assert!(on.is_some());
    office.loses(&sent, 2, None).await?;
    office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    done(office.finishes(&id).await?);
    Ok(())
}

#[tokio::test]
async fn a_yes_does_not_count_while_a_repair_goes_out_again() -> Result<()> {
    let (office, task, id, sent) = a_repair_was_taken_out(false).await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?.len(), 1);
    let on = office.desk.store.send_on(tap(), &task, (&sent, 1)).await?;
    assert_eq!(done(on).tries, 2);
    office.nothing_acts("it is on its way again").await?;
    office.loses(&sent, 2, None).await?;
    office.nothing_acts("nobody knows whether it arrived").await
}

/// What a look found of an earlier repair still holds, if the last one certainly did not arrive the second time.
#[tokio::test]
async fn an_earlier_repair_that_was_taken_out_holds_nothing_back() -> Result<()> {
    let (office, task, id, sent) = a_repair_was_taken_out(true).await?;
    let store = &office.desk.store;
    office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
    office.stands(&sent, Stood::Open, (true, true)).await?;
    let second = office.stands_for(&task).await?;
    office.send_back(&second, "two").await?;
    let third = office.hands_in(&task, "three").await?;
    let of = office.due(&task).await?.expect("the next repair is due");
    let new = NewSending {
        commit: "sent-3".into(),
        parent: "sent-2".into(),
        ..a_draft(&third, "three", Some(7))
    };
    let last = store
        .send_by_rule("home", &of, &new, (None, HOW), 5)
        .await?;
    let last = last.expect("it goes").id;
    office.loses(&last, 1, None).await?;
    office.reads(&id, ADDRESS, "sent-3", Some(true)).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    let on = store.send_on_by_rule("home", &task, (&last, 1)).await?;
    assert!(on.is_some());
    office.loses(&last, 2, Some(false)).await?;
    done(office.finishes(&id).await?);
    Ok(())
}

/// A look had found the repair before the upgrade, and somebody takes it out after it. If its answer was lost,
/// nobody knows whether that look was before its last try.
#[tokio::test]
async fn what_was_found_before_the_upgrade_counts_if_it_had_arrived() -> Result<()> {
    for (arrived, draft) in [(true, true), (true, false), (false, true), (false, false)] {
        let (mut office, task, _) = with_a_rule().await?;
        let (first, id) = office.has_a_draft(&task).await?;
        office.reads(&id, ADDRESS, "sent", Some(true)).await?;
        match arrived {
            true => drop(office.repairs(&task, &first).await?),
            false => drop(office.repairs_and_loses_the_answer(&task, &first).await?),
        }
        office.reads(&id, ADDRESS, "sent-2", Some(true)).await?;
        let raw = &office.desk.raw;
        sqlx::raw_sql(WITHOUT_DRAFTS).execute(raw).await?;
        office.desk.restart().await?;
        office.reads(&id, ADDRESS, "sent", Some(draft)).await?;
        let refused = match draft {
            true => office.finishes(&id).await? == Tapped::Refused(Refusal::Outdated),
            false => office.says_yes(&id, "sent").await? == Tapped::Refused(Refusal::Outdated),
        };
        assert_eq!(refused, !arrived, "arrived {arrived}, draft {draft}");
    }
    Ok(())
}

/// A look under one artifact type found the repair, and somebody took it out. Another artifact type has the same pull request.
#[tokio::test]
async fn what_a_look_found_counts_under_each_kind_that_reads_the_same_by_now() -> Result<()> {
    for draft in [true, false] {
        for comes_later in [true, false] {
            let (office, task, other) = with_a_rule().await?;
            let (first, mine) = office.has_a_draft(&task).await?;
            office.reads(&mine, ADDRESS, "sent", Some(true)).await?;
            let adds = async || {
                let twin = office.adds(&other, OTHER_KIND, "seven", ADDRESS).await?;
                office.reads(&twin, ADDRESS, "sent", Some(draft)).await?;
                Ok::<_, sqlx::Error>(twin)
            };
            let refused = async |id: &str| {
                Ok::<_, sqlx::Error>(match draft {
                    true => office.finishes(id).await? == Tapped::Refused(Refusal::Outdated),
                    false => {
                        office.says_yes(id, "sent").await? == Tapped::Refused(Refusal::Outdated)
                    }
                })
            };
            let before = match comes_later {
                true => None,
                false => Some(adds().await?),
            };
            office.repairs(&task, &first).await?;
            office.reads(&mine, ADDRESS, "sent-2", Some(true)).await?;
            if let Some(twin) = &before {
                assert!(
                    refused(twin).await?,
                    "it is there, and this artifact type did not look yet"
                );
            }
            office.reads(&mine, ADDRESS, "sent", Some(draft)).await?;
            let twin = match before {
                Some(twin) => twin,
                None => adds().await?,
            };
            assert!(!refused(&twin).await?, "draft {draft}, later {comes_later}");
        }
    }
    // The same commits at another address say nothing about this one.
    let (office, task, other) = with_a_rule().await?;
    let (first, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(true)).await?;
    office.repairs(&task, &first).await?;
    let elsewhere = office.adds(&other, OTHER_KIND, "eight", EIGHT).await?;
    office
        .reads(&elsewhere, EIGHT, "sent-2", Some(true))
        .await?;
    office.reads(&elsewhere, EIGHT, "sent", Some(true)).await?;
    let ends = office.finishes(&id).await?;
    assert_eq!(ends, Tapped::Refused(Refusal::Outdated));
    Ok(())
}

/// Accepted work is no draft any more, and two artifact types have it, each for a task of its own. Gives the result that
/// can go out as the next commit.
async fn two_kinds_have_it(twin_at: &str) -> Result<(Office, [String; 2], String, [String; 2])> {
    let (office, task, other) = with_a_rule().await?;
    let (first, mine) = office.has_a_draft(&task).await?;
    let twin = office.adds(&other, OTHER_KIND, "seven", twin_at).await?;
    office.reads(&mine, ADDRESS, "sent", Some(false)).await?;
    office.reads(&twin, twin_at, "sent", Some(false)).await?;
    office.send_back(&first, "one").await?;
    let second = office.hands_in(&task, "two").await?;
    office.accepts(&task, &second).await?;
    Ok((office, [task, other], second, [mine, twin]))
}

/// Another new name of the repository.
const AGAIN: &str = "https://github.com/ebb/timer/pull/7";
const SECOND: (&str, &str, &str) = ("sent-2", "sent", "two");

/// The owner said yes under two artifact types, and then another commit was there for a while. Only one artifact type looked in
/// that time, and both read the earlier commit after it.
#[tokio::test]
async fn another_commit_ends_the_yes_under_a_kind_that_never_saw_it() -> Result<()> {
    // Where the first artifact type finds it in its looks, and where the other one reads before and after that.
    let orders = [
        ([ADDRESS, ADDRESS], [ADDRESS, ADDRESS], "one address"),
        (
            [RENAMED, RENAMED],
            [ADDRESS, RENAMED],
            "both learn the new name",
        ),
        (
            [RENAMED, RENAMED],
            [ADDRESS, ADDRESS],
            "only the first one learns it",
        ),
        (
            [RENAMED, RENAMED],
            [RENAMED, RENAMED],
            "the other one knew it",
        ),
        (
            [ADDRESS, ADDRESS],
            [RENAMED, RENAMED],
            "only the other one knew it",
        ),
        ([RENAMED, AGAIN], [ADDRESS, AGAIN], "it gets two new names"),
    ];
    for ([first_at, finds_at], [before, after], order) in orders {
        // Of Orchard and arrived, of Orchard and only looked up once it was gone, or of somebody else.
        for (ours, arrived) in [(true, true), (true, false), (false, true), (false, false)] {
            let when = format!("{order}, ours {ours}, {arrived}");
            let (office, [task, other], second, [mine, twin]) = two_kinds_have_it(ADDRESS).await?;
            office.reads(&twin, before, "sent", Some(false)).await?;
            for id in [&mine, &twin] {
                done(office.says_yes(id, "sent").await?);
            }
            assert_eq!(office.acts().await?.len(), 2, "{when}: the owner said yes");
            // The new name can come in a look before the commit.
            if arrived {
                office.reads(&mine, first_at, "sent", Some(false)).await?;
            }
            if ours {
                let sent = office.sends_later(&task, &second, SECOND).await?;
                office.reads(&mine, finds_at, "sent-2", Some(false)).await?;
                match arrived {
                    true => office.stands(&sent, Stood::Open, (true, false)).await?,
                    false => office.loses(&sent, 1, Some(false)).await?,
                }
                office.reads(&mine, finds_at, "sent-2", Some(false)).await?;
            } else {
                office.reads(&mine, finds_at, "theirs", Some(false)).await?;
            }
            office.reads(&mine, finds_at, "sent", Some(false)).await?;
            office.reads(&twin, after, "sent", Some(false)).await?;
            office.nothing_acts(&when).await?;
            let begins = office.begins(&other, &twin).await?;
            assert!(!matches!(begins, Allowed::Now { .. }), "{when}");
            // By its next look it knows the new name too.
            office.reads(&twin, finds_at, "sent", Some(false)).await?;
            office.nothing_acts(&when).await?;
            done(office.says_yes(&twin, "sent").await?);
            assert_eq!(
                office.acts().await?.len(),
                1,
                "{when}: they can say it again"
            );
        }
    }
    Ok(())
}

/// Nobody can say what else is the same one then, and its own yes ends as usual.
#[tokio::test]
async fn another_commit_ends_the_yes_without_an_address() -> Result<()> {
    let (office, _, other) = with_a_rule().await?;
    let id = office.adds(&other, KIND, "7", "").await?;
    office.reads(&id, "", "sent", Some(true)).await?;
    office.reads(&id, "", "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, [other]);
    for commit in ["theirs", "sent"] {
        office.reads(&id, "", commit, Some(false)).await?;
        office.nothing_acts(commit).await?;
    }
    Ok(())
}

/// Whatever changes its address with each look does not grow for ever.
#[tokio::test]
async fn only_other_addresses_of_the_pull_request_are_kept() -> Result<()> {
    let (office, _, other) = with_a_rule().await?;
    let id = office.adds(&other, KIND, "7", ADDRESS).await?;
    let pages = ["https://example.com/a?at=1", "https://example.com/a?at=2"];
    let looks = [
        (ADDRESS, vec![]),
        (RENAMED, vec![ADDRESS]),
        (ADDRESS, vec![ADDRESS, RENAMED]),
        (RENAMED, vec![ADDRESS, RENAMED]),
        (pages[0], vec![ADDRESS, RENAMED]),
        (pages[1], vec![ADDRESS, RENAMED]),
        (ADDRESS, vec![ADDRESS, RENAMED]),
    ];
    for (at, kept) in looks {
        office.reads(&id, at, "sent", Some(true)).await?;
        let all: String = sqlx::query_scalar("SELECT addresses FROM artifacts WHERE id=?")
            .bind(&id)
            .fetch_one(&office.desk.raw)
            .await?;
        assert_eq!(all, serde_json::to_string(&kept).unwrap(), "{at}");
    }
    Ok(())
}

/// One artifact type found the first try, and did not look after somebody took it out. The second try arrives, and that
/// artifact type reads the same as before.
#[tokio::test]
async fn a_commit_that_comes_once_more_ends_the_yes_without_a_new_version() -> Result<()> {
    let (office, [task, _], second, [mine, twin]) = two_kinds_have_it(ADDRESS).await?;
    let store = &office.desk.store;
    let sent = office.sends_later(&task, &second, SECOND).await?;
    office.loses(&sent, 1, None).await?;
    office.reads(&mine, ADDRESS, "sent-2", Some(false)).await?;
    let half = only(store, &task).await?.sending.unwrap();
    let no = There {
        branch: Some(false),
        request: Some(false),
    };
    assert!(store.looked("home", &half, no, "").await?);
    office.reads(&twin, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&twin, "sent").await?);
    assert_eq!(office.acts().await?.len(), 1);

    done(store.send_on(tap(), &task, (&sent, 1)).await?);
    assert_eq!(store.may_push("home", (&sent, 2)).await?, Ok(()));
    office.nothing_acts("it goes out again").await?;
    office.reads(&mine, ADDRESS, "sent-2", Some(false)).await?;
    office.loses(&sent, 2, Some(false)).await?;
    for id in [&mine, &twin] {
        office.reads(id, ADDRESS, "sent", Some(false)).await?;
    }
    office.nothing_acts("it was there").await
}

/// The commit of the yes is in no sending, and the artifact type that looked never saw it.
#[tokio::test]
async fn a_commit_of_orchard_ends_the_yes_to_one_of_somebody_else() -> Result<()> {
    let (office, [task, _], second, [mine, twin]) = two_kinds_have_it(ADDRESS).await?;
    office.reads(&twin, ADDRESS, "theirs", Some(false)).await?;
    done(office.says_yes(&twin, "theirs").await?);
    let sent = office.sends_later(&task, &second, SECOND).await?;
    office.stands(&sent, Stood::Open, (true, false)).await?;
    office.reads(&mine, ADDRESS, "sent-2", Some(false)).await?;
    office.reads(&twin, ADDRESS, "theirs", Some(false)).await?;
    office.nothing_acts("one of Orchard was there").await
}

/// Orchard knows its own commits, also where another artifact type writes the address in its own way.
#[tokio::test]
async fn a_commit_of_orchard_ends_the_yes_under_another_way_to_write_the_address() -> Result<()> {
    let files = format!("{ADDRESS}/files");
    let (office, [task, _], second, [mine, twin]) = two_kinds_have_it(&files).await?;
    done(office.says_yes(&twin, "sent").await?);
    let sent = office.sends_later(&task, &second, SECOND).await?;
    office.reads(&mine, ADDRESS, "sent-2", Some(false)).await?;
    office.loses(&sent, 1, Some(false)).await?;
    office.reads(&twin, &files, "sent", Some(false)).await?;
    office.nothing_acts("it was there").await
}

/// Something at another address has the same commits, such as a deployment, and an artifact type at this one can be late or
/// mean something else by its version. Otherwise the owner would be asked again and again.
#[tokio::test]
async fn a_yes_stays_if_another_commit_says_nothing_about_it() -> Result<()> {
    let (office, [task, other], second, [mine, twin]) = two_kinds_have_it(ADDRESS).await?;
    let sent = office.sends_later(&task, &second, SECOND).await?;
    office.stands(&sent, Stood::Open, (true, false)).await?;
    office.reads(&mine, ADDRESS, "sent-2", Some(false)).await?;
    office.reads(&mine, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&mine, "sent").await?);
    let elsewhere = "https://staging.example.com/timer";
    for (theirs, at) in [("eight", EIGHT), ("staging", elsewhere)] {
        let id = office.adds(&other, OTHER_KIND, theirs, at).await?;
        for commit in ["sent", "theirs", "sent-2"] {
            office.reads(&id, at, commit, None).await?;
            assert_eq!(
                office.acts().await?,
                std::slice::from_ref(&task),
                "{at}: {commit}"
            );
        }
    }
    office.reads(&twin, ADDRESS, "round-2", None).await?;
    assert!(
        office.acts().await?.is_empty(),
        "it had the commit of the yes until now"
    );
    done(office.says_yes(&mine, "sent").await?);
    office.reads(&twin, ADDRESS, "round-3", None).await?;
    assert_eq!(
        office.acts().await?,
        std::slice::from_ref(&task),
        "no commit"
    );

    office.reads(&mine, ADDRESS, "sent-2", Some(false)).await?;
    office.takes_back(&task, &second).await?;
    let third = office.hands_in(&task, "three").await?;
    office.accepts(&task, &third).await?;
    let sent = office
        .sends_later(&task, &third, ("sent-3", "sent-2", "three"))
        .await?;
    office.stands(&sent, Stood::Open, (true, false)).await?;
    office.reads(&mine, ADDRESS, "sent-3", Some(false)).await?;
    done(office.says_yes(&mine, "sent-3").await?);
    office.reads(&twin, ADDRESS, "sent-2", None).await?;
    assert_eq!(office.acts().await?, [task], "it is only late");
    Ok(())
}

#[tokio::test]
async fn taking_up_a_task_needs_a_new_approval_to_publish_drafts() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.drafts("Again").await?;
    let first = office.hands_in(&task, "one").await?;
    let old = office.due(&task).await?.unwrap();
    desk.drop(&task).await?;
    desk.take_up(&task).await?;
    assert_eq!(store.draft_right("home", &task).await?, None);
    assert_eq!(office.due(&task).await?, None);
    desk.lets_rules_act(&task).await?;
    assert_eq!(office.due(&task).await?, None);
    let new = a_draft(&first, "one", None);
    assert_eq!(
        store
            .send_by_rule("home", &old, &new, (None, HOW), 5)
            .await?,
        None
    );
    desk.approve_again(&task, (1, 1), &[first], Some(right(&Bound::default())))
        .await?;
    let second = office.hands_in(&task, "two").await?;
    let fresh = office.due(&task).await?.unwrap();
    assert_ne!(fresh.rule, old.rule);
    assert_eq!(fresh.result, second);
    Ok(())
}

#[tokio::test]
async fn opening_an_initiative_again_retires_even_its_finished_tasks_draft_rights() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.drafts("Finished").await?;
    let first = office.hands_in(&task, "one").await?;
    done(desk.decide(store, tap(), &first).await?);
    office.accepts_the_rest(&task, &[1, 2], "one").await?;
    desk.merged(&task, true).await?;
    assert!(store.draft_right("home", &task).await?.is_some());
    let (it, version) = desk.completes(&task).await?;
    assert_eq!(store.draft_right("home", &task).await?, None);
    done(store.open_initiative(tap(), &it, version).await?);
    assert_eq!(store.draft_right("home", &task).await?, None);
    desk.lets_rules_act(&task).await?;
    assert_eq!(office.due(&task).await?, None);
    Ok(())
}

#[tokio::test]
async fn reconnecting_the_same_repository_does_not_revive_draft_permission() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let (store, project) = (&office.desk.store, &office.desk.project);
    let task = office.drafts("Work").await?;
    let result = office.hands_in(&task, "one").await?;
    let chosen = office.due(&task).await?.unwrap();
    let at = store.projects("home").await?.remove(0).upstream.unwrap();
    done(store.set_upstream(tap(), project, None, Some(&at)).await?);
    done(store.set_upstream(tap(), project, Some(&at), None).await?);
    assert_eq!(office.due(&task).await?, None);
    let new = a_draft(&result, "one", None);
    assert_eq!(
        store
            .send_by_rule("home", &chosen, &new, (None, HOW), 5)
            .await?,
        None
    );
    Ok(())
}

/// The owner keeps one of the two steps of opening something for a person. Nothing leaves by the right,
/// what it would have opened waits for their tap, and it stays with them afterwards.
#[tokio::test]
async fn a_right_rests_where_pushing_or_opening_needs_a_person() -> Result<()> {
    for action in [Action::Push, Action::Open] {
        let office = Office::open(Who::ByItself).await?;
        let (store, here) = (&office.desk.store, NeedsAt::Project(&office.desk.project));
        let free = office.accepted("Found before").await?;
        let free = office.due(&free).await?.expect("covered");
        assert_eq!(free.needs, None);
        let sends = office.accepted("On its way").await?;
        let sends = office.due(&sends).await?.expect("covered");
        let new = sending(&sends.result);
        let sent = store.send_by_rule("home", &sends, &new, (None, HOW), 5);
        let sent = sent.await?.expect("nothing speaks against it");
        let shown = (&*sent.id, sent.tries);
        assert_eq!(store.may_push("home", shown).await?, Ok(()));

        let kept = store.always_needs_person(tap(), here, action);
        let number = done(kept.await?);
        // What was selected a moment ago, and what is prepared already.
        office.is_too_late(&free).await?;
        assert_eq!(
            store.may_push("home", shown).await?,
            Err(Stops::NeedsPerson)
        );
        assert_eq!(store.may_ask("home", shown).await?, Err(Stops::NeedsPerson));

        let of = office
            .due(&free.task)
            .await?
            .expect("the owner has to hear it");
        let says = of.needs.as_ref().expect("it needs a person").says();
        assert!(
            says.contains("always needs a person in “Orchard”"),
            "{says}"
        );
        let new = sending(&of.result);
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        assert_eq!(sent.await?, None);
        assert!(
            store
                .wait_for_owner("home", &of, None, (HOW, &says), 5)
                .await?
        );
        let wish = office.wish(&of.task).await?.unwrap();
        assert_eq!((wish.state, wish.problem), (WishState::Asks, says));

        // Also what the Host had not come to when it was loosened.
        let missed = office.accepted("Missed").await?;
        let ended = store.needs_no_person(tap(), here, number, (&[], &[]));
        done(ended.await?);
        for task in [&of.task, &missed] {
            assert_eq!(office.due(task).await?, None, "{action:?}");
        }
        let next = office.accepted("Next").await?;
        assert_eq!(office.due(&next).await?.expect("covered").needs, None);
    }
    Ok(())
}

/// Moving a task out of the initiative that kept it is no way around the owner, neither for what stopped
/// half-way nor for work that the Host had not come to.
#[tokio::test]
async fn moving_a_task_out_opens_nothing_that_waited() -> Result<()> {
    // Also if the setting ended before the task left.
    let all = [Action::Push, Action::Open].map(|action| [(action, false), (action, true)]);
    for (action, ended) in all.into_iter().flatten() {
        let office = Office::open(Who::ByItself).await?;
        let store = &office.desk.store;
        let aim = orchard_store::Aim {
            name: "Careful",
            goal: "",
            reached_when: "",
            wanted_by: None,
        };
        let made = store.create_initiative(tap(), &office.desk.project, aim);
        let initiative = done(made.await?);
        let [half, missed] = ["Half-way", "Missed"];
        let half = office.accepted(half).await?;
        let missed = office.desk.ready(missed).await?;
        let draft = office.drafts("Draft").await?;
        let first = office.opens_one(&draft).await?.0;
        office.send_back(&first, "one").await?;
        office.hands_in(&draft, "two").await?;
        assert!(office.due(&draft).await?.is_some());
        for task in [&half, &missed, &draft] {
            done(
                store
                    .move_task(tap(), task, None, Some(&initiative))
                    .await?,
            );
        }
        let of = office.due(&half).await?.expect("covered");
        let new = sending(&of.result);
        let sent = store.send_by_rule("home", &of, &new, (None, HOW), 5);
        let sent = sent.await?.expect("nothing speaks against it");
        let shown = (&*sent.id, sent.tries);

        let at = NeedsAt::Initiative(&initiative);
        let number = done(store.always_needs_person(tap(), at, action).await?);
        office.desk.accept_all(&missed).await?;
        let stopped = store.may_push("home", shown).await?;
        assert_eq!(stopped, Err(Stops::NeedsPerson));
        let state = SendingState::Half {
            why: "You chose that this always needs a person here.".into(),
            seen: String::new(),
        };
        let there = There {
            branch: Some(false),
            request: Some(false),
        };
        store.sent("home", shown, &state, there).await?;
        if ended {
            let end = store.needs_no_person(tap(), at, number, (&[], &[]));
            done(end.await?);
        }
        for task in [&half, &missed, &draft] {
            done(
                store
                    .move_task(tap(), task, Some(&initiative), None)
                    .await?,
            );
        }

        assert!(office.due(&draft).await?.is_none());
        let all = store.half_sendings("home").await?;
        let allowed = all[0].1.allowed.as_ref().expect("a right sent it");
        assert!(!allowed.goes_on, "it is with the owner");
        assert_eq!(store.send_on_by_rule("home", &half, shown).await?, None);
        assert_eq!(
            office.due(&missed).await?,
            None,
            "{action:?}, ended: {ended}"
        );
        let next = office.accepted("Next").await?;
        assert_eq!(office.due(&next).await?.expect("covered").needs, None);
    }
    Ok(())
}

#[tokio::test]
async fn a_draft_right_never_outlives_a_person_setting() -> Result<()> {
    for action in [Action::Open, Action::Push] {
        let office = Office::open(Who::Owner).await?;
        let store = &office.desk.store;
        let task = office.drafts("Draft").await?;
        let result = office.hands_in(&task, "one").await?;
        let of = office.due(&task).await?.unwrap();
        let new = a_draft(&result, "one", None);
        let sent = store
            .send_by_rule("home", &of, &new, (None, HOW), 5)
            .await?
            .unwrap();
        let shown = (sent.id.as_str(), sent.tries);
        assert_eq!(store.may_push("home", shown).await?, Ok(()));
        let another = office.drafts("Another draft").await?;
        let second = office.hands_in(&another, "two").await?;
        let selected = office.due(&another).await?.unwrap();
        let number = done(
            store
                .always_needs_person(tap(), NeedsAt::Space, action)
                .await?,
        );
        assert_eq!(
            store.may_push("home", shown).await?,
            Err(Stops::NeedsPerson)
        );
        assert_eq!(store.may_ask("home", shown).await?, Err(Stops::NeedsPerson));
        let new = a_draft(&second, "two", None);
        assert!(
            store
                .send_by_rule("home", &selected, &new, (None, HOW), 5)
                .await?
                .is_none()
        );
        let blocked = office.due(&another).await?.unwrap();
        assert_eq!(blocked.needs.as_ref().unwrap().action, action);
        assert!(
            store
                .send_by_rule("home", &blocked, &new, (None, HOW), 5)
                .await?
                .is_none()
        );
        done(
            store
                .needs_no_person(tap(), NeedsAt::Space, number, (&[], &[]))
                .await?,
        );
        assert_eq!(office.due(&another).await?, None);
        assert_eq!(store.may_ask("home", shown).await?, Err(Stops::RuleEnded));
    }
    Ok(())
}

/// The same action can belong to a different rule. The old yes was for the earlier one.
#[tokio::test]
async fn a_draft_yes_names_the_rule_even_when_its_action_stays_the_same() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    let store = &office.desk.store;
    let rule = store
        .rules_here("home", &id, &kind(), 9)
        .await?
        .remove(0)
        .rule;
    for at in [&other, &task] {
        let new = NewRule {
            kind: KIND,
            action: PRINT,
            place: RulePlace::Task(at),
            choice: Some(&rule.choice),
            says: &rule.says,
            digest: &rule.digest,
            was: 0,
        };
        done(store.set_rule(tap(), &office.desk.project, new, 10).await?);
        if at == &other {
            assert_eq!(office.acts().await?, std::slice::from_ref(&task));
        }
    }
    office
        .nothing_acts("a new rule for the same action")
        .await?;
    let no = Allowed::No(NotNow::Rule(No::Draft(Drafted::Unapproved)));
    assert_eq!(office.begins(&task, &id).await?, no);
    let live: i64 = sqlx::query_scalar("SELECT count(*) FROM draft_yeses WHERE ended IS NULL")
        .fetch_one(&office.desk.raw)
        .await?;
    assert_eq!(live, 0, "the earlier yes cannot come back");
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, std::slice::from_ref(&task));
    assert!(!store.draft_before_update("home", &id).await?);
    // A copy from before the terms were kept has titles alone.
    sqlx::query("UPDATE draft_yeses SET names='[\"Print it\"]' WHERE ended IS NULL")
        .execute(&office.desk.raw)
        .await?;
    office.nothing_acts("titles carry no terms").await?;
    assert_eq!(office.begins(&task, &id).await?, no);
    assert!(store.draft_before_update("home", &id).await?);
    done(office.says_yes(&id, "sent").await?);
    assert!(!store.draft_before_update("home", &id).await?);
    assert_eq!(office.acts().await?, [task]);
    Ok(())
}

#[tokio::test]
async fn a_draft_yes_counts_only_settings_for_its_actions() -> Result<()> {
    for action in [Action::Flag, Action::Outside] {
        let (office, task, _) = with_a_rule().await?;
        let (_, id) = office.has_a_draft(&task).await?;
        office.reads(&id, ADDRESS, "sent", Some(false)).await?;
        done(office.says_yes(&id, "sent").await?);
        let store = &office.desk.store;
        let here = NeedsAt::Project(&office.desk.project);
        let number = done(store.always_needs_person(tap(), here, action).await?);
        if action == Action::Flag {
            assert_eq!(office.acts().await?, std::slice::from_ref(&task));
        }
        done(
            store
                .needs_no_person(tap(), here, number, (&[], &[]))
                .await?,
        );
        if action == Action::Outside {
            office.nothing_acts("the setting for Print changed").await?;
            done(office.says_yes(&id, "sent").await?);
        }
        assert_eq!(office.acts().await?, [task]);
    }
    Ok(())
}

#[tokio::test]
async fn an_older_acceptance_has_no_pending_send_after_upgrade() -> Result<()> {
    for version in [83, 91] {
        let mut office = Office::open(Who::ByItself).await?;
        let task = office.accepted("Before the upgrade").await?;
        let before = office.due(&task).await?.unwrap();
        sqlx::raw_sql(&format!(
            "ALTER TABLE result_decisions DROP COLUMN pending_send; PRAGMA user_version={version};"
        ))
        .execute(&office.desk.raw)
        .await?;
        office.desk.restart().await?;
        assert_eq!(office.due(&task).await?, Some(before));
    }
    Ok(())
}

#[tokio::test]
async fn the_terms_include_the_agreed_version_of_the_kind() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    let store = &office.desk.store;
    let files = BTreeMap::new();
    done(
        store
            .agree_to_kind(tap(), KIND, "files", &files, None)
            .await?,
    );
    done(office.says_yes(&id, "sent").await?);
    done(
        store
            .agree_to_kind(tap(), OTHER_KIND, "files", &files, None)
            .await?,
    );
    assert_eq!(office.acts().await?, std::slice::from_ref(&task));
    done(
        store
            .agree_to_kind(tap(), KIND, "files", &files, None)
            .await?,
    );
    office.nothing_acts("the agreed version").await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, [task]);
    Ok(())
}

#[tokio::test]
async fn a_draft_yes_ends_even_if_a_new_rule_was_withdrawn_before_the_next_look() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    let store = &office.desk.store;
    let project = &office.desk.project;
    let rule = store
        .rules_here("home", &id, &kind(), 9)
        .await?
        .remove(0)
        .rule;
    let new = NewRule {
        kind: KIND,
        action: PRINT,
        place: RulePlace::Task(&task),
        choice: Some(&rule.choice),
        says: &rule.says,
        digest: &rule.digest,
        was: 0,
    };
    done(store.set_rule(tap(), project, new, 10).await?);
    let was = store.rules("home", project).await?[0].number;
    let withdraw = NewRule {
        choice: None,
        was,
        ..new
    };
    done(store.set_rule(tap(), project, withdraw, 11).await?);
    office
        .nothing_acts("the owner has not read the rules since")
        .await?;
    done(office.says_yes(&id, "sent").await?);
    assert_eq!(office.acts().await?, [task]);
    Ok(())
}

#[tokio::test]
async fn draft_terms_cover_the_inputs_the_owner_leaves_open() -> Result<()> {
    for who in [Who::Lead, Who::Worker] {
        for limit in [
            Limit::Open,
            Limit::Is(Value::Text("Done".into())),
            Limit::Within {
                at_least: None,
                at_most: Some(10.),
            },
            Limit::Step {
                from: "count".into(),
                step: 1.,
                at_least: None,
                at_most: None,
            },
        ] {
            let open = limit == Limit::Open;
            let (office, task, _) = with_a_rule().await?;
            let (_, id) = office.has_a_draft(&task).await?;
            office.reads(&id, ADDRESS, "sent", Some(false)).await?;
            let store = &office.desk.store;
            let choice = Choice {
                who,
                conditions: vec![],
                input: BTreeMap::from([("text".into(), limit)]),
                every_hours: None,
                ready: None,
                again: None,
            };
            let new = NewRule {
                kind: KIND,
                action: PRINT,
                place: RulePlace::Task(&task),
                choice: Some(&choice),
                says: "Print",
                digest: "files",
                was: 0,
            };
            done(store.set_rule(tap(), &office.desk.project, new, 10).await?);
            let here = NeedsAt::Project(&office.desk.project);
            done(
                store
                    .always_needs_person(tap(), here, Action::Merge)
                    .await?,
            );
            let of = kind();
            let rules = store
                .without_asking(
                    "home",
                    RulesFor::Task(&task, Some(&id)),
                    (KIND, &of),
                    &[who],
                )
                .await?;
            assert_eq!(rules.len(), 1);
            assert!(rules[0].1.always.is_none());
            assert_eq!(rules[0].1.asks_to_merge, open);
            done(office.says_yes(&id, "sent").await?);
            let saved: String =
                sqlx::query_scalar("SELECT names->'actions' FROM draft_yeses WHERE ended IS NULL")
                    .fetch_one(&office.desk.raw)
                    .await?;
            assert_eq!(
                saved,
                if open {
                    r#"["merge","outside"]"#
                } else {
                    r#"["outside"]"#
                }
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_draft_yes_needs_the_agreed_kind_and_its_reading() -> Result<()> {
    let (office, task, _) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    let store = &office.desk.store;
    done(
        store
            .agree_to_kind(tap(), KIND, "next", &BTreeMap::new(), None)
            .await?,
    );
    assert!(matches!(
        office.says_yes(&id, "sent").await?,
        Tapped::Refused(Refusal::Outdated)
    ));
    Ok(())
}

#[tokio::test]
async fn a_pending_owner_send_stops_a_project_rule_at_its_last_write() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let task = office.accepted("Owner sends").await?;
    let selected = office.due(&task).await?.unwrap();
    // Stand in for a rule that already holds everything it needs when the owner reserves publication.
    sqlx::query("UPDATE result_decisions SET pending_send='{}' WHERE result=?")
        .bind(&selected.result)
        .execute(&office.desk.raw)
        .await?;
    office.is_too_late(&selected).await?;
    assert_eq!(office.due(&task).await?, None);
    let store = &office.desk.store;
    let mut own = sending(&selected.result);
    own.title = "By hand".into();
    own.draft = true;
    done(store.send(tap(), &task, &own, (None, None)).await?);
    let pending: bool =
        sqlx::query_scalar("SELECT pending_send IS NOT NULL FROM result_decisions WHERE result=?")
            .bind(&selected.result)
            .fetch_one(&office.desk.raw)
            .await?;
    assert!(!pending);
    Ok(())
}

#[tokio::test]
async fn acceptance_reserves_publication_even_against_an_earlier_draft_right() -> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let desk = &office.desk;
    let task = office.drafts("The owner sends").await?;
    let first = office.hands_in(&task, "one").await?;
    let selection = office.due(&task).await?.unwrap();
    assert!(selection.rule.is_design());
    done(desk.decide_files(tap(), &first, "one").await?);
    let last = PHASES.len() - 1;
    office
        .accepts_the_rest(&task, &(1..last).collect::<Vec<_>>(), "one")
        .await?;
    let run = done(desk.start_from(&task, last, "one").await?);
    desk.store.lease(&run.worker, order().policy).await?;
    let result = desk.propose_files(&run, "one").await?;
    let accept = Decide {
        touched: None,
        result: &result,
        commit: "one",
        publication: 1,
        checks: &[],
        verdict: Verdict::Accept {
            despite_checks: false,
        },
        note: "",
    };
    let request = tap();
    let stale = desk
        .store
        .decide_after(request, accept, Some(r#"{"draft":true}"#), "[]", |_| {
            std::future::ready(false)
        })
        .await?;
    assert_eq!(stale, Tapped::Refused(Refusal::EffectsChanged));
    assert!(!desk.store.was_made(request).await?);
    assert_eq!(office.due(&task).await?, Some(selection.clone()));
    done(
        desk.store
            .accept_for_sending(request, accept, r#"{"draft":true}"#)
            .await?,
    );
    let changed = desk
        .store
        .accept_for_sending(request, accept, r#"{"draft":false}"#)
        .await?;
    assert_eq!(changed, Tapped::Refused(Refusal::Conflict));
    let draft = a_draft(&first, "one", None);
    assert_eq!(
        desk.store
            .send_by_rule("home", &selection, &draft, (None, HOW), 5)
            .await?,
        None
    );
    assert_eq!(office.due(&task).await?, None);
    Ok(())
}

#[tokio::test]
async fn a_pending_send_stops_a_design_at_the_branch_and_the_request_until_the_owner_finishes()
-> Result<()> {
    let office = Office::open(Who::Owner).await?;
    let desk = &office.desk;
    let store = &desk.store;
    let task = office.drafts("Half sent").await?;
    let first = office.hands_in(&task, "one").await?;
    let of = office.due(&task).await?.unwrap();
    let draft = a_draft(&first, "one", None);
    let sent = store
        .send_by_rule("home", &of, &draft, (None, HOW), 5)
        .await?
        .unwrap();
    let shown = (&*sent.id, sent.tries);

    done(desk.decide_files(tap(), &first, "one").await?);
    let last = office
        .accepts_the_rest(&task, &(1..PHASES.len()).collect::<Vec<_>>(), "one")
        .await?;
    assert_ne!(first, last);
    sqlx::query("UPDATE result_decisions SET pending_send='{}' WHERE result=?")
        .bind(&last)
        .execute(&desk.raw)
        .await?;
    assert_eq!(store.may_push("home", shown).await?, Err(Stops::RuleEnded));
    assert_eq!(store.may_ask("home", shown).await?, Err(Stops::RuleEnded));
    let half = SendingState::Half {
        why: "Stopped".into(),
        seen: String::new(),
    };
    let there = There {
        branch: Some(false),
        request: Some(false),
    };
    store.sent("home", shown, &half, there).await?;
    assert_eq!(store.send_on_by_rule("home", &task, shown).await?, None);
    done(store.send_on(tap(), &task, shown).await?);
    let pending: bool =
        sqlx::query_scalar("SELECT pending_send IS NOT NULL FROM result_decisions WHERE result=?")
            .bind(&last)
            .fetch_one(&desk.raw)
            .await?;
    assert!(!pending);
    Ok(())
}

#[tokio::test]
async fn a_draft_yes_stays_while_a_tasks_grant_changes() -> Result<()> {
    let (office, task, other) = with_a_rule().await?;
    let (_, id) = office.has_a_draft(&task).await?;
    assert_eq!(office.adds(&other, KIND, "7", ADDRESS).await?, id);
    office.reads(&id, ADDRESS, "sent", Some(false)).await?;
    done(office.says_yes(&id, "sent").await?);
    let store = &office.desk.store;
    let no = Allowed::No(NotNow::NeedsAccess);
    assert_eq!(office.begins(&other, &id).await?, no);
    for allow in [true, false, true] {
        let link = office.link_of(&other).await?;
        let access = store
            .link_access("home", &id, &other, &kind())
            .await?
            .unwrap();
        assert_eq!(access.change, Some(!allow));
        let change = orchard_store::AccessChange {
            link: link.id,
            number: link.number,
            shown: access.shown,
            action: "change".into(),
            allow,
        };
        done(store.set_access(tap(), &change, &kind(), 8).await?);
        let there = store.artifact("home", &id).await?.unwrap().artifact;
        assert!(there.draft.yes);
        if !allow {
            assert_eq!(office.begins(&other, &id).await?, no);
        }
    }
    assert!(matches!(
        office.begins(&other, &id).await?,
        Allowed::Now { .. }
    ));
    Ok(())
}

/// A linked pull request can be merging independently of the work that a right opens.
async fn linked_request(office: &Office, task: &str, state: &str) -> Result<Option<String>> {
    if state == "none" {
        return Ok(None);
    }
    let store = &office.desk.store;
    let id = office.adds(task, KIND, task, ADDRESS).await?;
    office.reads(&id, ADDRESS, "linked", Some(false)).await?;
    if state == "queued" {
        let mut look = outside::Letter::default().look();
        look.reading.version = "linked".into();
        look.reading
            .fields
            .insert("in_queue".into(), Value::YesNo(true));
        outside::see_as(store, ("home", &id), 6001, &kind(), &look).await?;
    } else if state != "open" && state != "waiting" {
        let mut kind = kind();
        kind.acts.insert(
            "merge".into(),
            outside::as_the_kind_has_it("merge", "files"),
        );
        let there = store.artifact("home", &id).await?.unwrap().artifact;
        let new = NewAction {
            artifact: &id,
            action: "merge",
            runs: "merge",
            given: &Values::new(),
            input: &Values::new(),
            version: &there.version,
            reading: there.reading,
            shown: "files",
            kind: &kind,
            words: &words(),
            operation: &outside::request(),
            proposal: None,
            again_of: None,
            names: &[],
            places: &[],
            tasks: &[task.into()],
            retry_of: None,
        };
        let action = done(store.begin_action(tap(), new, 9).await?);
        if state == "uncertain" {
            office.ends(&action, ActionState::Unsure).await?;
        }
        if state == "merged" {
            office.ends(&action, ActionState::Did).await?;
            office.reads(&id, ADDRESS, "merged", Some(false)).await?;
        }
    }
    Ok(Some(id))
}

async fn last_result(office: &Office, task: &str) -> Result<String> {
    let desk = &office.desk;
    let store = &desk.store;
    let mut result = String::new();
    let mut commit = "base";
    for position in 0..PHASES.len() {
        let worker = done(desk.start_from(task, position, commit).await?);
        store.lease(&worker.worker, order().policy).await?;
        if position == 0 {
            office.asks(&worker.worker, task, "Open it.").await?;
        }
        commit = "changed";
        result = desk.propose_files(&worker, commit).await?;
        if position + 1 < PHASES.len() {
            done(desk.decide(store, tap(), &result).await?);
        }
    }
    Ok(result)
}

async fn in_progress(store: &Store, id: Option<&str>) -> Result<bool> {
    let Some(id) = id else { return Ok(false) };
    let there = store.artifact("home", id).await?.unwrap().artifact;
    Ok(store.action_progress("home", &there, "merge").await?
        == Some(orchard_store::ActionProgress::Running))
}

#[tokio::test]
async fn every_combination_of_opening_and_merging_matches_the_real_selection() -> Result<()> {
    let mut lists = std::collections::BTreeSet::new();
    let mut rows = 0;
    for (right, who) in [
        ("none", Who::Owner),
        ("worker", Who::Worker),
        ("design", Who::Owner),
        ("automatic", Who::ByItself),
    ] {
        for place in ["active", "paused", "local"] {
            let office = Office::open(Who::Owner).await?;
            if who != Who::Owner {
                // The worker’s right opens a draft and the automatic right opens a ready request.
                office.allow_form(who, who == Who::Worker).await?;
            }
            let desk = &office.desk;
            let store = &desk.store;
            let mut cases = Vec::new();
            for linked in ["none", "open", "merging", "merged"] {
                for only in [false, true] {
                    let title = format!("{right} {place} {linked} {only}");
                    let task = if right == "design" {
                        office.drafts(&title).await?
                    } else {
                        desk.ready(&title).await?
                    };
                    let result = last_result(&office, &task).await?;
                    let id = linked_request(&office, &task, linked).await?;
                    cases.push((title, task, result, id, linked, only));
                }
            }
            if place == "paused" {
                done(
                    store
                        .pause(tap(), &desk.project, 0, Running::MayFinish)
                        .await?,
                );
            } else if place == "local" {
                let at = store.projects("home").await?.remove(0).upstream.unwrap();
                done(
                    store
                        .set_upstream(tap(), &desk.project, None, Some(&at))
                        .await?,
                );
            }
            let draft = store
                .create_rule("home", &desk.project)
                .await?
                .is_some_and(|rule| rule.right.draft);
            let mut pictures = Vec::new();
            for (title, task, result, id, linked, only) in &cases {
                let projected = store.on_acceptance("home", task, result).await?;
                let merges = in_progress(store, id.as_deref()).await?;
                assert_eq!(merges, *linked == "merging", "{title}");
                let verdict = if *only {
                    Verdict::OnlyAccept {
                        despite_checks: false,
                    }
                } else {
                    Verdict::Accept {
                        despite_checks: false,
                    }
                };
                done(
                    store
                        .decide_after(
                            tap(),
                            Decide {
                                touched: None,
                                result,
                                commit: "changed",
                                publication: 1,
                                checks: &[],
                                verdict,
                                note: "",
                            },
                            None,
                            "[]",
                            |due| std::future::ready(due == projected),
                        )
                        .await?,
                );
                pictures.push((projected.filter(|_| !only), merges));
            }
            if place == "paused" {
                assert!(store.to_create("home").await?.is_empty());
                done(store.go_on(tap(), &desk.project, 1, &[]).await?);
            }
            let due = store.to_create("home").await?;
            for ((title, task, _, id, _, only), (projected, merges)) in
                cases.into_iter().zip(pictures)
            {
                let after = due.iter().find(|one| one.task == task);
                assert_eq!(merges, in_progress(store, id.as_deref()).await?, "{title}");
                for how in [Some(HOW), None, Some("changed since the request")] {
                    let select = |one: &ToCreate| {
                        one.opens_with(how)
                            .then_some((one.rule.is_design() || draft, place == "paused"))
                    };
                    let opens = projected.as_ref().and_then(select);
                    assert_eq!(opens, after.and_then(select), "{title} {how:?}");
                    let expected = !only
                        && place != "local"
                        && right != "none"
                        // A new pause ends an earlier design right, but only delays a project right.
                        && !(right == "design" && place == "paused")
                        && how.is_some()
                        && (right != "worker" || how == Some(HOW));
                    assert_eq!(
                        opens,
                        expected
                            .then_some((matches!(right, "design" | "worker"), place == "paused")),
                        "{title} {how:?}"
                    );
                    lists.insert((opens, merges));
                    rows += 1;
                }
            }
        }
    }
    assert_eq!((rows, lists.len()), (288, 10));
    Ok(())
}

#[tokio::test]
async fn acceptance_keeps_the_destination_and_each_merge_state() -> Result<()> {
    for row in [
        "ready",
        "draft",
        "both rights",
        "own draft",
        "own request",
        "waiting",
        "queued",
        "uncertain",
        "came back",
        "kept",
    ] {
        let office = Office::open(Who::Owner).await?;
        let desk = &office.desk;
        let store = &desk.store;
        let project = &desk.project;
        let mut kind = kind();
        kind.acts.insert(
            "merge".into(),
            outside::as_the_kind_has_it("merge", "files"),
        );
        let rule = matches!(row, "ready" | "draft" | "waiting");
        if rule {
            let choice = Choice {
                who: Who::ByItself,
                conditions: vec![Condition {
                    of: Of::Field("signed".into()),
                    test: Test::Is(Value::YesNo(true)),
                }],
                input: Default::default(),
                every_hours: None,
                ready: None,
                again: None,
            };
            let new = NewRule {
                kind: KIND,
                action: "merge",
                place: RulePlace::Project,
                choice: Some(&choice),
                says: "Merge once signed",
                digest: "files",
                was: 0,
            };
            done(store.set_rule(tap(), project, new, 1).await?);
        }
        let linked = matches!(row, "waiting" | "queued" | "uncertain");
        if !linked {
            office.allow_form(Who::ByItself, row == "draft").await?;
        }
        let design = matches!(row, "both rights" | "own draft" | "own request");
        let task = if design {
            office.drafts(row).await?
        } else {
            desk.ready(row).await?
        };
        let own = matches!(row, "own draft" | "own request");
        if own {
            let (first, id) = office.opens_one(&task).await?;
            if row == "own request" {
                office.stands(&id, Stood::Open, (true, false)).await?;
            }
            office.send_back(&first, "one").await?;
        }
        let result = last_result(&office, &task).await?;
        if row == "came back" {
            desk.drop(&task).await?;
            desk.take_up(&task).await?;
        }
        if row == "kept" {
            done(
                store
                    .always_needs_person(tap(), NeedsAt::Project(project), Action::Push)
                    .await?,
            );
        }
        let id = if linked {
            linked_request(&office, &task, row).await?
        } else {
            None
        };
        let projected = store.on_acceptance("home", &task, &result).await?;
        let verdict = Verdict::Accept {
            despite_checks: false,
        };
        let decide = Decide {
            touched: None,
            result: &result,
            commit: "changed",
            publication: 1,
            checks: &[],
            verdict,
            note: "",
        };
        for accepted in [false, true] {
            let at = store.task("home", &task).await?.unwrap();
            if own {
                let sent = at.change(None).unwrap().line.sending.unwrap();
                assert!(
                    matches!(sent.state, SendingState::Opened { number: 7, .. }),
                    "{row}"
                );
            }
            let due = if accepted {
                office.due(&task).await?
            } else {
                projected.clone()
            };
            if let Some(one) = &due {
                assert_eq!(one.rule.is_design(), design, "{row}");
                assert_eq!(one.needs.is_some(), row == "kept", "{row}");
                assert_eq!(one.came_back.is_some(), row == "came back", "{row}");
            }
            assert_eq!(due.is_some(), !linked, "{row}");
            if rule {
                let rules = store
                    .without_asking(
                        "home",
                        RulesFor::Task(&task, None),
                        (KIND, &kind),
                        &[Who::ByItself],
                    )
                    .await?;
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].0.action, "merge");
                if row != "waiting" {
                    let right = store.create_rule("home", project).await?.unwrap();
                    assert_eq!(right.right.draft, row == "draft");
                }
            }
            if let Some(id) = id.as_deref() {
                let there = store.artifact("home", id).await?.unwrap().artifact;
                match row {
                    "waiting" => {
                        let rules = store.rules_here("home", id, &kind, 9).await?;
                        assert_eq!(rules.len(), 1);
                        assert_eq!(
                            rules[0].rule.choice.conditions[0].holds(&rules[0].fields),
                            Some(false)
                        );
                    }
                    "queued" => assert_eq!(there.fields.get("in_queue"), Some(&Value::YesNo(true))),
                    "uncertain" => assert_eq!(
                        store.action_progress("home", &there, "merge").await?,
                        Some(orchard_store::ActionProgress::Unknown)
                    ),
                    _ => unreachable!(),
                }
            }
            if !accepted {
                done(
                    store
                        .decide_after(tap(), decide, None, "[]", |due| {
                            std::future::ready(due == projected)
                        })
                        .await?,
                );
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_effects_are_checked_under_the_writer_lock_and_never_after_a_receipt() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let desk = &office.desk;
    let store = &desk.store;
    let task = desk.ready("Before the tap").await?;
    let result = last_result(&office, &task).await?;
    let decide = Decide {
        touched: None,
        result: &result,
        commit: "changed",
        publication: 1,
        checks: &[],
        verdict: Verdict::Accept {
            despite_checks: false,
        },
        note: "",
    };
    let mut other = desk.raw.acquire().await?;
    sqlx::query("PRAGMA busy_timeout=0")
        .execute(&mut *other)
        .await?;
    let request = tap();
    let before = store.on_acceptance("home", &task, &result).await?;
    assert!(before.is_some());
    let expected = before.clone();
    let stale = store
        .decide_after(request, decide, None, "[]", |due| async move {
            assert_eq!(due, expected);
            let busy = sqlx::query("BEGIN IMMEDIATE")
                .execute(&mut *other)
                .await
                .unwrap_err();
            assert_eq!(
                busy.as_database_error().unwrap().code().as_deref(),
                Some("5")
            );
            false
        })
        .await?;
    assert_eq!(stale, Tapped::Refused(Refusal::EffectsChanged));
    assert_eq!(store.on_acceptance("home", &task, &result).await?, before);
    assert!(!store.was_made(request).await?);
    let effects = r#"["draft"]"#;
    done(
        store
            .decide_after(request, decide, None, effects, |due| {
                std::future::ready(due == before)
            })
            .await?,
    );
    let never = |_| -> std::future::Ready<bool> { panic!("the first tap already decided") };
    assert_eq!(
        store
            .decide_after(request, decide, None, effects, never)
            .await?,
        Tapped::Repeat(result.clone())
    );
    assert_eq!(
        store
            .decide_after(request, decide, None, "[]", never)
            .await?,
        Tapped::Refused(Refusal::Conflict)
    );
    Ok(())
}

#[tokio::test]
async fn going_on_without_review_keeps_the_original_acceptance_time() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let desk = &office.desk;
    let store = &desk.store;
    for later in [false, true] {
        let task = desk.ready(if later { "Later" } else { "Before" }).await?;
        sqlx::query("UPDATE phases SET read_only=1 WHERE task=? AND position>1")
            .bind(&task)
            .execute(&desk.raw)
            .await?;
        desk.accept(&task, 0).await?;
        if later {
            office.allow(Who::ByItself).await?;
        }
        let rest = store
            .task("home", &task)
            .await?
            .unwrap()
            .change(None)
            .unwrap()
            .line
            .rest
            .unwrap();
        let preview = store.on_acceptance("home", &task, &rest.result).await?;
        assert_eq!(preview.is_none(), later);
        let seen = Some((rest.result.clone(), preview.clone()));
        let tap = tap();
        let stale = store
            .leave_out_after(tap, &task, &rest, "[]", |now| {
                assert_eq!(now, seen);
                std::future::ready(false)
            })
            .await?;
        assert_eq!(stale, Tapped::Refused(Refusal::EffectsChanged));
        assert!(!store.was_made(tap).await?);
        assert_eq!(
            store
                .task("home", &task)
                .await?
                .unwrap()
                .change(None)
                .unwrap()
                .line
                .rest
                .as_ref(),
            Some(&rest)
        );
        let list = if later { "[]" } else { r#"["open"]"# };
        done(
            store
                .leave_out_after(tap, &task, &rest, list, |now| {
                    std::future::ready(now == seen)
                })
                .await?,
        );
        assert_eq!(office.due(&task).await?, preview);
        let replay = store
            .leave_out_after(tap, &task, &rest, list, |_| -> std::future::Ready<bool> {
                panic!("received already")
            })
            .await?;
        assert!(matches!(replay, Tapped::Repeat(_)));
    }
    Ok(())
}

#[tokio::test]
async fn only_accept_of_one_change_keeps_drafts_of_the_other() -> Result<()> {
    let office = Office::open(Who::ByItself).await?;
    let (desk, store) = (&office.desk, &office.desk.store);
    let task = office.drafts("A").await?;
    desk.another_change(&task).await?;
    let first = done(desk.start(&task, 0).await?);
    store.lease(&first.worker, order().policy).await?;
    let result = desk.propose_files(&first, "one").await?;
    let decide = Decide {
        touched: None,
        result: &result,
        commit: "one",
        publication: 1,
        checks: &[],
        verdict: Verdict::OnlyAccept {
            despite_checks: false,
        },
        note: "",
    };
    done(store.decide(tap(), decide).await?);
    assert_eq!(
        office.due(&task).await?,
        None,
        "only accept reserved the first one"
    );
    let second = done(desk.start(&task, 3).await?);
    store.lease(&second.worker, order().policy).await?;
    desk.propose_files(&second, "two").await?;
    let of = office.due(&task).await?;
    assert_eq!(of.map(|of| of.line), Some(format!("{task}-2")));
    Ok(())
}
