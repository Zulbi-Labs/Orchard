// Guards tap, data: each moment is told once, and a draft whose reason is over takes no yes
// Runs with: none
// In Orchard: yes
//! An artifact type hears what happens to a task of something that it knows, and what it proposes waits for the
//! owner as long as its reason counts. The artifact type and the workers are stand-ins.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use desk::*;
use orchard_core::artifact::{Value, Values};
use orchard_store::{
    ActionBy, ActionState, ActionWords, Ending, KindProposes, LinkIds, MomentView, OfKind, Seen,
    Tapped,
};
use outside::{Letter, link, see};
use sqlx::Result;

const MINUTE: i64 = 60_000;

fn proposes(pages: f64) -> KindProposes {
    KindProposes {
        action: "send".into(),
        input: Values::from([("pages".into(), Value::Number(pages))]),
        words: ActionWords {
            title: "Send it".into(),
            changes: "It is on its way.".into(),
            protects: "The letter is the one that you saw.".into(),
            risk: None,
            acts_as: None,
            seen_by_others: true,
            can_be_undone: false,
        },
        why: "It is ready.".into(),
    }
}

impl Desk {
    /// A letter of the task that somebody read once.
    async fn letter(&self, theirs: &str, task: &str) -> Result<LinkIds> {
        let ids = link(&self.store, "home", outside::letter(theirs, task)).await?;
        self.write(&ids, 1).await?;
        Ok(ids)
    }

    async fn write(&self, ids: &LinkIds, draft: i64) -> Result<()> {
        let letter = Letter {
            draft,
            ..Letter::default()
        };
        see(&self.store, "home", &ids.artifact, draft, &letter).await?;
        Ok(())
    }

    /// What the Host has to tell now, and then nobody has to tell it again.
    async fn told(&self) -> Result<Vec<MomentView>> {
        let all = self.store.moments("home", i64::MAX).await?;
        for one in &all {
            self.keep(one, &[]).await?;
        }
        assert_eq!(self.store.moments("home", i64::MAX).await?, []);
        Ok(all)
    }

    async fn keep(&self, moment: &MomentView, all: &[KindProposes]) -> Result<()> {
        let files = OfKind {
            digest: "files".into(),
            ..OfKind::default()
        };
        let kept = (self.store).keep_proposals("home", moment, all, &files, 5);
        kept.await
    }

    /// The only moment now, with this name.
    async fn only(&self, name: &str) -> Result<MomentView> {
        let mut all = self.store.moments("home", i64::MAX).await?;
        assert_eq!(names(&all), [name]);
        Ok(all.remove(0))
    }

    /// The newest first.
    async fn drafts(&self, ids: &LinkIds) -> Result<Vec<(ActionState, Option<String>)>> {
        let all = self
            .store
            .artifact("home", &ids.artifact)
            .await?
            .unwrap()
            .actions;
        Ok(all.into_iter().map(|one| (one.state, one.why)).collect())
    }

    /// How many moments nobody has told yet, whether they count now or not.
    async fn waiting(&self) -> Result<i64> {
        let count = "SELECT count(*) FROM artifact_moments WHERE told=0";
        sqlx::query_scalar(count).fetch_one(&self.raw).await
    }

    async fn unlink(&self, ids: &LinkIds) -> Result<()> {
        done(self.store.unlink(tap(), &ids.link, 1, 9).await?);
        Ok(())
    }
}

fn names(all: &[MomentView]) -> Vec<&str> {
    all.iter().map(|one| &*one.name).collect()
}

/// A reason that is over, in the words that the owner reads.
fn over(why: &str) -> (ActionState, Option<String>) {
    (ActionState::Outdated, Some(why.into()))
}

fn asks() -> (ActionState, Option<String>) {
    (ActionState::Asks, Some("It is ready.".into()))
}

const REASON: &str = "The reason for it is over.";

#[tokio::test]
async fn each_moment_of_a_task_is_told_once_with_what_it_is_about() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    let ids = link(&desk.store, "home", outside::letter("one", &task)).await?;
    // Without a reading nobody knows its version.
    assert_eq!(desk.store.moments("home", i64::MAX).await?, []);
    desk.write(&ids, 1).await?;
    let [linked] = &desk.told().await?[..] else {
        panic!("not one")
    };
    let version = desk.store.artifact("home", &ids.artifact).await?;
    assert_eq!(linked.version, version.unwrap().artifact.version);
    assert_eq!((&*linked.name, &*linked.theirs), ("linked", "one"));
    assert_eq!(
        (&linked.task, &*linked.task_title),
        (&task, "Write to the baker")
    );
    assert_eq!((&linked.phase, &linked.commit), (&None, &None));

    let phases = desk.phases(&task).await?;
    let first = done(desk.start(&task, 0).await?);
    let said = desk.told().await?;
    assert_eq!(names(&said), ["phase_started"]);
    assert_eq!(said[0].phase.as_ref().unwrap().0, phases[0].0);
    desk.store.fence(&first.worker).await?;
    let ended = desk.store.end_run(&first.worker, Ending::Stopped, "", None);
    ended.await?;
    desk.store.confirm_stopped(&first.worker).await?;
    // Its next run goes on with the same phase.
    let again = done(desk.start(&task, 0).await?);
    assert_eq!(desk.told().await?, []);
    let result = desk.propose(&again).await?;
    let ready = desk.told().await?;
    assert_eq!(names(&ready), ["result_ready"]);
    assert_eq!(ready[0].commit.as_deref(), Some("base"));
    done(desk.decide(&desk.store, tap(), &result).await?);
    let accepted = desk.told().await?;
    assert_eq!(names(&accepted), ["result_accepted"]);
    assert_eq!(accepted[0].commit.as_deref(), Some("base"));
    assert!(accepted[0].phase.is_some());

    desk.accept_all(&task).await?;
    desk.told().await?;
    desk.merged(&task, true).await?;
    assert_eq!(names(&desk.told().await?), ["task_done"]);

    // Other tasks have nothing to do with it.
    let other = desk.ready("Something else").await?;
    desk.accept(&other, 0).await?;
    assert_eq!(desk.told().await?, []);
    desk.unlink(&ids).await?;
    assert_eq!(names(&desk.told().await?), ["unlinked"]);
    let two = desk.letter("two", &other).await?;
    desk.told().await?;
    desk.drop(&other).await?;
    let dropped = desk.told().await?;
    assert_eq!(names(&dropped), ["task_dropped"]);
    assert_eq!(dropped[0].artifact, two.artifact);
    Ok(())
}

#[tokio::test]
async fn a_proposal_is_not_made_twice_and_goes_away_with_its_reason() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    let ids = desk.letter("one", &task).await?;
    desk.told().await?;
    let handed = done(desk.start(&task, 0).await?);
    desk.told().await?;
    let result = desk.propose(&handed).await?;
    let ready = desk.only("result_ready").await?;
    let two = [proposes(1.0), proposes(1.0), proposes(2.0)];
    desk.keep(&ready, &two).await?;
    // The answer of a Host that crashed meanwhile, or came late.
    desk.keep(&ready, &two).await?;
    assert_eq!(desk.drafts(&ids).await?, [asks(), asks()]);
    let newest = desk
        .store
        .artifact("home", &ids.artifact)
        .await?
        .unwrap()
        .actions
        .remove(0);
    assert_eq!(newest.task.as_deref(), Some(&*task));
    assert_eq!(newest.by, ActionBy::Kind);
    done(desk.store.decline_action(tap(), &newest.id, 6).await?);
    let declined = desk.drafts(&ids).await?.remove(0);
    assert_eq!(declined.0, ActionState::Declined);
    done(desk.decide(&desk.store, tap(), &result).await?);
    let accepted = desk.only("result_accepted").await?;
    // The owner said no to one of them, and the other one waits already.
    desk.keep(&accepted, &two).await?;
    assert_eq!(desk.drafts(&ids).await?, [declined.clone(), asks()]);

    // It is about the version that it saw.
    desk.write(&ids, 2).await?;
    let old = over("It has changed since.");
    assert_eq!(desk.drafts(&ids).await?, [declined, old]);

    // The owner takes the result of the last phase back.
    desk.accept_all(&task).await?;
    let all = desk.store.moments("home", i64::MAX).await?;
    let last = all.last().unwrap();
    assert_eq!(last.name, "result_accepted");
    desk.keep(last, &[proposes(3.0)]).await?;
    desk.told().await?;
    assert_eq!(desk.drafts(&ids).await?[0], asks());
    desk.take_back(&task).await?;
    assert_eq!(desk.drafts(&ids).await?[0], over(REASON));

    // One that was asked about before, and answered after.
    desk.accept_all(&task).await?;
    let late = desk.store.moments("home", i64::MAX).await?.pop().unwrap();
    desk.take_back(&task).await?;
    let before = desk.drafts(&ids).await?.len();
    desk.keep(&late, &[proposes(4.0)]).await?;
    assert_eq!(desk.drafts(&ids).await?.len(), before);
    Ok(())
}

/// To drop a task or to end a link is a reason as well, until the owner takes that back.
#[tokio::test]
async fn an_end_is_a_reason_until_it_is_taken_back() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    let ids = desk.letter("one", &task).await?;
    let linked = desk.only("linked").await?;
    desk.keep(&linked, &[proposes(1.0)]).await?;
    desk.drop(&task).await?;
    assert_eq!(desk.drafts(&ids).await?, [over("Its task was dropped.")]);
    let dropped = desk.only("task_dropped").await?;
    desk.keep(&dropped, &[proposes(2.0)]).await?;
    assert_eq!(desk.drafts(&ids).await?[0], asks());
    desk.take_up(&task).await?;
    assert_eq!(desk.drafts(&ids).await?[0], over(REASON));

    desk.unlink(&ids).await?;
    let unlinked = desk.only("unlinked").await?;
    desk.keep(&unlinked, &[proposes(3.0)]).await?;
    assert_eq!(desk.drafts(&ids).await?[0], asks());
    link(&desk.store, "home", outside::letter("one", &task)).await?;
    assert_eq!(desk.drafts(&ids).await?[0], over(REASON));

    // The owner can say yes to one as to every other draft.
    let linked = desk.only("linked").await?;
    desk.keep(&linked, &[proposes(4.0)]).await?;
    let draft = desk
        .store
        .artifact("home", &ids.artifact)
        .await?
        .unwrap()
        .actions
        .remove(0);
    let yes = orchard_store::NewAction {
        artifact: &ids.artifact,
        action: "send",
        runs: "send",
        given: &draft.input,
        input: &draft.input,
        version: &draft.version,
        reading: 1,
        shown: "files",
        kind: &outside::letters("files"),
        words: &draft.words,
        operation: "one",
        proposal: Some(&draft.id),
        again_of: None,
        names: &[],
        places: &[],
        tasks: &[],
        retry_of: None,
    };
    let said = desk.store.begin_action(tap(), yes, 7).await?;
    assert_eq!(said, Tapped::Done(draft.id));
    Ok(())
}

/// Whoever asks only now what still holds would take an older moment for the new one.
#[tokio::test]
async fn a_moment_that_waits_ends_with_its_reason_for_good() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    let ids = desk.letter("one", &task).await?;
    let linked = desk.only("linked").await?;
    desk.unlink(&ids).await?;
    let first = desk.only("unlinked").await?;
    assert_eq!(desk.waiting().await?, 1, "not that it was linked");
    let again = link(&desk.store, "home", outside::letter("one", &task)).await?;
    desk.only("linked").await?;
    desk.unlink(&again).await?;
    let second = desk.only("unlinked").await?;
    assert!(linked.number < first.number && first.number < second.number);

    let ids = link(&desk.store, "home", outside::letter("one", &task)).await?;
    desk.drop(&task).await?;
    let first = desk.only("task_dropped").await?;
    desk.take_up(&task).await?;
    assert_eq!(desk.waiting().await?, 0, "also that it was linked");
    desk.drop(&task).await?;
    assert_ne!(desk.only("task_dropped").await?.number, first.number);
    desk.take_up(&task).await?;

    let handed = done(desk.start(&task, 0).await?);
    desk.only("phase_started").await?;
    let look = desk.store.begin_look("home", &ids.artifact, 3).await?;
    let kind = outside::letters("files");
    let gone = Seen::Gone("Lost.");
    let kept = desk
        .store
        .keep_look("home", &ids.artifact, look.unwrap(), &kind, gone, 3);
    kept.await?;
    assert_eq!(desk.waiting().await?, 0);
    desk.write(&ids, 1).await?;
    assert_eq!(desk.store.moments("home", i64::MAX).await?, []);

    let result = desk.propose(&handed).await?;
    desk.only("result_ready").await?;
    done(desk.decide(&desk.store, tap(), &result).await?);
    desk.accept_all(&task).await?;
    let before = desk.waiting().await?;
    desk.take_back(&task).await?;
    assert!(desk.waiting().await? < before);
    desk.accept_all(&task).await?;
    desk.told().await?;
    desk.merged(&task, true).await?;
    desk.only("task_done").await?;
    let open = sqlx::query("UPDATE plans SET done=NULL WHERE task=?").bind(&task);
    open.execute(&desk.raw).await?;
    assert_eq!(desk.waiting().await?, 0);
    Ok(())
}

#[tokio::test]
async fn a_program_without_an_answer_is_asked_later_and_not_for_ever() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    desk.letter("one", &task).await?;
    let one = desk.only("linked").await?.number;
    let begin = |now| desk.store.begin_moment("home", one, now);
    let mut now = 0;
    for wait in [1, 5, 25, 125] {
        assert!(begin(now).await?);
        // It took a second to fail.
        desk.store.moment_failed("home", one, now + 1000).await?;
        let next = now + 1000 + wait * MINUTE;
        assert_eq!(desk.store.moments("home", next - 1).await?, []);
        assert!(!begin(next - 1).await?);
        now = next;
    }
    assert!(begin(now).await?);
    desk.store.moment_failed("home", one, now).await?;
    assert_eq!(desk.store.moments("home", i64::MAX).await?, []);
    Ok(())
}

#[tokio::test]
async fn a_try_counts_also_if_the_host_dies_during_it() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    desk.letter("one", &task).await?;
    let one = desk.only("linked").await?.number;
    // The owner stopped the Host, which says nothing about the program.
    for _ in 0..9 {
        assert!(desk.store.begin_moment("home", one, 0).await?);
        desk.store.moment_was_not_told("home", one).await?;
    }
    let mut now = 0;
    for wait in [1, 5, 25, 125, 625] {
        assert!(desk.store.begin_moment("home", one, now).await?);
        let next = now + wait * MINUTE;
        assert_eq!(desk.store.moments("home", next - 1).await?, []);
        now = next;
    }
    assert!(!desk.store.begin_moment("home", one, now).await?);
    assert_eq!(desk.waiting().await?, 0);
    Ok(())
}

/// Its answer was about a version that is not there any more, and it did nothing wrong.
#[tokio::test]
async fn an_answer_that_came_too_late_is_asked_for_again_at_once() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    let ids = desk.letter("one", &task).await?;
    let linked = desk.only("linked").await?;
    assert!(desk.store.begin_moment("home", linked.number, 0).await?);
    desk.write(&ids, 2).await?;
    desk.keep(&linked, &[proposes(1.0)]).await?;
    assert_eq!(desk.drafts(&ids).await?, []);
    assert_eq!(names(&desk.store.moments("home", 0).await?), ["linked"]);
    Ok(())
}
