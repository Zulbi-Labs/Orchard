// Guards rights, data: nothing merges a change that somebody holds, and afterwards only the usual rules act
// Runs with: rights
// In Orchard: yes
//! Somebody holds the merge of one change, in Orchard or where it is. Nothing merges it then, and what merges by itself was checked and reviewed exactly as it is.

mod before_holds;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use std::collections::BTreeMap;

use desk::*;
use orchard_core::{
    artifact::{Choice, Condition, DraftOf, Field, Look, No, Of, Test, Type, Value, Values, Who},
    merging::{MergeOf, Merging},
    needs_person::Action,
};
use orchard_store::{
    ActionEnd, ActionState, ActionWords, Allowed, ByRule, HeldElsewhere, HoldView, Kept,
    KindProposes, NeedsAt, NewAction, NewRule, NotNow, OfKind, PreparedAction, Refusal, RulePlace,
    Seen, SeenArchiving, Tapped, ToActFor,
};
use sqlx::Result;

const MERGE: &str = "merge";
const ADDRESS: &str = "https://github.com/tide/timer/pull/7";
/// Where its repository is one day.
const MOVED: &str = "https://github.com/shore/timer/pull/7";
const OTHER: &str = "https://github.com/tide/timer/pull/8";

fn field(name: &str, test: Test) -> Vec<Condition> {
    vec![Condition {
        of: Of::Field(name.into()),
        test,
    }]
}

/// Its artifact type can tell all that a merge needs.
fn kind() -> OfKind {
    let mut kind = outside::letters("files");
    let fields = [
        ("on_hold", Type::YesNo),
        ("held_by", Type::Text),
        ("against", Type::Number),
        ("checks", Type::Text),
        ("green", Type::YesNo),
        ("approvals", Type::Number),
        ("reviews_awaited", Type::Number),
        ("draft", Type::YesNo),
        ("was_draft", Type::YesNo),
        ("drafts_again", Type::Number),
    ];
    kind.fields.extend(fields.map(|(name, of)| Field {
        name: name.into(),
        of,
        per_version: false,
    }));
    let merge = outside::as_the_kind_has_it(MERGE, "files");
    kind.acts.insert(MERGE.into(), merge);
    kind.merge = Some(MergeOf {
        hold: "on_hold".into(),
        held_by: "held_by".into(),
        under_way: vec![],
        unopposed: field("against", Test::AtMost(0.0)),
        checked: field("green", Test::Is(Value::YesNo(true))),
        no_checks: field("checks", Test::Is(Value::Text("none".into()))),
        reviewed: field("approvals", Test::AtLeast(1.0)),
    });
    // Nothing acts at a pull request whose artifact type cannot tell whether it is a draft.
    kind.draft = Some(DraftOf {
        field: "draft".into(),
        ever: "was_draft".into(),
        again: "drafts_again".into(),
        ends: "make_ready".into(),
    });
    kind
}

/// The same for an artifact type that says nothing about a merge.
fn silent() -> OfKind {
    OfKind {
        merge: None,
        ..kind()
    }
}

fn words() -> ActionWords {
    ActionWords {
        title: "Merge".into(),
        changes: String::new(),
        protects: String::new(),
        risk: None,
        acts_as: None,
        seen_by_others: true,
        can_be_undone: false,
    }
}

/// Everything there is as it should be, at this commit.
fn good(commit: &str) -> Look {
    let mut look = outside::Letter::default().look();
    look.link = Some(ADDRESS.into());
    look.reading.version = commit.into();
    let fields = [
        ("on_hold", Value::YesNo(false)),
        ("against", Value::Number(0.0)),
        ("checks", Value::Text("passed".into())),
        ("green", Value::YesNo(true)),
        ("approvals", Value::Number(1.0)),
        ("draft", Value::YesNo(false)),
        ("was_draft", Value::YesNo(false)),
        ("drafts_again", Value::Number(0.0)),
    ];
    let fields = fields.map(|(name, value)| (name.to_owned(), value));
    look.reading.fields.extend(fields);
    look
}

fn but(mut look: Look, name: &str, value: Option<Value>) -> Look {
    match value {
        Some(value) => look.reading.fields.insert(name.into(), value),
        None => look.reading.fields.remove(name),
    };
    look
}

fn held(commit: &str) -> Look {
    let look = but(good(commit), "on_hold", Some(Value::YesNo(true)));
    but(look, "held_by", Some(Value::Text("set by lee".into())))
}

struct Change {
    action: &'static str,
    desk: Desk,
    kind: OfKind,
    task: String,
    id: String,
}

impl Change {
    /// The owner lets Orchard merge it by itself, and nothing stands in the way.
    async fn open() -> Result<Self> {
        let desk = Desk::open().await?;
        let task = desk.ready("Alarms").await?;
        let mut new = outside::letter("7", &task);
        new.link = Some(ADDRESS);
        let ids = outside::link(&desk.store, "home", new).await?;
        let change = Self {
            action: MERGE,
            desk,
            kind: kind(),
            task,
            id: ids.artifact,
        };
        // Without this the store lets nothing out at all.
        let (store, files) = (&change.desk.store, BTreeMap::new());
        for kind in ["letter", "card", "note"] {
            done(
                store
                    .agree_to_kind(tap(), kind, "files", &files, None)
                    .await?,
            );
        }
        change.reads(&good("one")).await?;
        change.lets_merge().await?;
        Ok(change)
    }

    async fn lets_merge(&self) -> Result<()> {
        self.lets("letter").await
    }

    async fn lets(&self, kind: &str) -> Result<()> {
        let choice = Choice {
            who: Who::ByItself,
            conditions: field("signed", Test::Is(Value::YesNo(false))),
            input: BTreeMap::new(),
            every_hours: None,
            ready: None,
            again: None,
        };
        let new = NewRule {
            kind,
            action: self.action,
            place: RulePlace::Project,
            choice: Some(&choice),
            says: "As soon as it can",
            digest: "files",
            was: 0,
        };
        let (store, project) = (&self.desk.store, &self.desk.project);
        done(store.set_rule(tap(), project, new, 1).await?);
        Ok(())
    }

    async fn reads(&self, look: &Look) -> Result<()> {
        let at = ("home", &*self.id);
        outside::see_as(&self.desk.store, at, 1, &self.kind, look).await?;
        Ok(())
    }

    /// Nobody could read it this time.
    async fn cannot_read(&self, id: &str) -> Result<()> {
        let sql = "UPDATE artifacts SET why='No answer.', why_since=1 WHERE id=?";
        let done = sqlx::query(sql).bind(id).execute(&self.desk.raw);
        assert_eq!(done.await?.rows_affected(), 1);
        Ok(())
    }

    /// Something else in Orchard, for this task, that knows the same change. Its link and its own.
    async fn card(&self, task: &str) -> Result<(String, String)> {
        let mut new = outside::letter("card-7", task);
        let address = ADDRESS.to_uppercase();
        (new.kind, new.title, new.link) = ("card", "The card", Some(address.as_str()));
        let ids = outside::link(&self.desk.store, "home", new).await?;
        Ok((ids.link, ids.artifact))
    }

    /// Another artifact type knows something at this address, and the owner lets Orchard merge that by itself too.
    async fn by_another_kind(&self, link: &str) -> Result<String> {
        self.lets("card").await?;
        let mut new = outside::letter("card-7", &self.task);
        (new.kind, new.link) = ("card", Some(link));
        Ok(outside::link(&self.desk.store, "home", new).await?.artifact)
    }

    /// Another one of the same artifact type.
    async fn letter(&self, theirs: &str, link: &str) -> Result<String> {
        let mut new = outside::letter(theirs, &self.task);
        new.link = Some(link);
        Ok(outside::link(&self.desk.store, "home", new).await?.artifact)
    }

    async fn linked(&self, (kind, theirs): (&str, &str), task: &str, link: &str) -> Result<String> {
        let mut new = outside::letter(theirs, task);
        (new.kind, new.link) = (kind, Some(link));
        Ok(outside::link(&self.desk.store, "home", new).await?.artifact)
    }

    /// The project with everything so far is deleted, and the owner lets the same in the next one.
    async fn begins_anew(&mut self) -> Result<()> {
        let (next, task) = self.elsewhere().await?;
        let mine = std::mem::replace(&mut self.desk.project, next);
        self.archives(&mine, true).await?;
        self.task = task;
        for kind in ["letter", "card", "note"] {
            self.lets(kind).await?;
        }
        Ok(())
    }

    async fn at(&self, id: &str, link: &str, look: Look) -> Result<()> {
        let mut look = look;
        look.link = Some(link.into());
        outside::see_as(&self.desk.store, ("home", id), 1, &self.kind, &look).await?;
        Ok(())
    }

    /// What the artifact type of that one says about the change, which can tell all of it.
    async fn card_reads(&self, card: &str, look: Look) -> Result<()> {
        let mut look = look;
        look.link = Some(ADDRESS.to_uppercase());
        let at = ("home", card);
        outside::see_as(&self.desk.store, at, 1, &kind(), &look).await?;
        Ok(())
    }

    async fn card_gone(&self, card: &str) -> Result<()> {
        let store = &self.desk.store;
        let number = store.begin_look("home", card, 1).await?.unwrap();
        let answer = store
            .keep_look("home", card, number, &kind(), Seen::Gone("Removed."), 1)
            .await?;
        assert!(matches!(answer, Kept::Kept { .. }));
        Ok(())
    }

    /// The owner archives this project, and deletes it if they want that too.
    async fn archives(&self, project: &str, deletes: bool) -> Result<()> {
        let store = &self.desk.store;
        let now = store.archiving("home", project).await?;
        let seen = SeenArchiving {
            newest: now.newest,
            open_tasks: now.open_tasks,
            ..SeenArchiving::default()
        };
        done(store.archive_project(tap(), project, seen).await?);
        if deletes {
            let all = store.archived_projects("home").await?;
            let old = all.iter().find(|one| one.id == project).unwrap();
            let gone = store.delete_project(
                tap(),
                project,
                old.pause,
                &old.name,
                old.only_here(&Default::default()),
                Default::default(),
            );
            done(gone.await?);
        }
        Ok(())
    }

    /// A task of another project.
    async fn elsewhere(&mut self) -> Result<(String, String)> {
        let other = new_project(&self.desk.store).await?;
        let here = std::mem::replace(&mut self.desk.project, other);
        let task = self.desk.ready("Elsewhere").await?;
        Ok((std::mem::replace(&mut self.desk.project, here), task))
    }

    /// A program was asked and has not answered yet.
    async fn begins_to_look(&self) -> Result<i64> {
        let look = self.desk.store.begin_look("home", &self.id, 1);
        Ok(look.await?.expect("it may be asked"))
    }

    async fn keeps(&self, look: i64, said: &Look) -> Result<()> {
        let store = &self.desk.store;
        let kept = store.keep_look("home", &self.id, look, &self.kind, Seen::Reading(said), 1);
        assert!(matches!(kept.await?, Kept::Kept { .. }));
        Ok(())
    }

    async fn look(&self) -> Result<i64> {
        let look = sqlx::query_scalar("SELECT kept FROM artifacts WHERE id=?");
        look.bind(&self.id).fetch_one(&self.desk.raw).await
    }

    async fn plan(&self) -> Result<Option<PreparedAction>> {
        let wanted = ByRule {
            look: self.look().await?,
            what: self.wanted(),
            kind: &self.kind,
            operation: &outside::request(),
            words: &|given, _| Ok((given.clone(), words())),
        };
        self.desk.store.prepare_action("home", wanted, 9).await
    }

    fn wanted(&self) -> ToActFor<'_> {
        ToActFor {
            artifact: &self.id,
            action: self.action,
            task: &self.task,
            draft: None,
        }
    }

    /// Whether it goes by itself now. It is written down if it does.
    async fn by_rule(&self) -> Result<Allowed> {
        let wanted = ByRule {
            look: self.look().await?,
            what: self.wanted(),
            kind: &self.kind,
            operation: &outside::request(),
            words: &|given, _| Ok((given.clone(), words())),
        };
        self.desk.store.begin_by_rule("home", wanted, 9).await
    }

    async fn rests_as(&self, why: Merging, when: &str) -> Result<()> {
        let no = Allowed::No(NotNow::Rule(No::Merging(why)));
        assert_eq!(self.by_rule().await?, no, "{when}");
        assert_eq!(self.plan().await?.map(|_| ()), None, "{when}");
        Ok(())
    }

    async fn taps(&self, action: &str) -> Result<Tapped<String>> {
        self.taps_as(action, &outside::request()).await
    }

    async fn taps_as(&self, action: &str, operation: &str) -> Result<Tapped<String>> {
        let there = self.desk.store.artifact("home", &self.id).await?;
        let there = there.unwrap().artifact;
        self.taps_from(action, operation, there.reading).await
    }

    async fn taps_from(
        &self,
        action: &str,
        operation: &str,
        reading: i64,
    ) -> Result<Tapped<String>> {
        let there = self
            .desk
            .store
            .artifact("home", &self.id)
            .await?
            .unwrap()
            .artifact;
        let new = NewAction {
            artifact: &self.id,
            action,
            runs: action,
            given: &Values::new(),
            input: &Values::new(),
            version: &there.version,
            reading,
            shown: "files",
            kind: &self.kind,
            words: &words(),
            operation,
            proposal: None,
            again_of: None,
            names: &[],
            tasks: &[],
            places: &[],
            retry_of: None,
        };
        self.desk.store.begin_action(tap(), new, 9).await
    }

    async fn hold(&self) -> Result<i64> {
        Ok(done(self.desk.store.hold_merge(tap(), &self.id).await?))
    }

    /// The one that holds it, by the owner or by what its source says.
    async fn held_at(&self, id: &str) -> Result<Option<String>> {
        let store = &self.desk.store;
        if let Some(hold) = store.hold("home", id).await? {
            return Ok(Some(hold.on.map_or(id.into(), |(there, _)| there)));
        }
        let other = store.held_elsewhere("home", id).await?;
        Ok(other.filter(|one| one.held).map(|one| one.id))
    }

    async fn ends(&self, number: i64) -> Result<Tapped<()>> {
        self.desk.store.end_hold(tap(), &self.id, number).await
    }

    /// The questions to the owner that Home shows.
    async fn at_home(&self) -> Result<i64> {
        let sql = "SELECT count(*) FROM actions_for_owner WHERE artifact=?";
        let all = sqlx::query_scalar(sql).bind(&self.id);
        all.fetch_one(&self.desk.raw).await
    }

    async fn asks(&self) -> Result<Vec<(String, String)>> {
        let sql = "SELECT state, why FROM artifact_actions WHERE by='rule' AND state='asks'";
        sqlx::query_as(sql).fetch_all(&self.desk.raw).await
    }

    /// Orchard sent these files as this commit, for a phase that is or is not a review of another one.
    async fn sent(&self, commit: &str) -> Result<String> {
        self.sent_as("s-1", commit).await
    }

    async fn sent_as(&self, id: &str, commit: &str) -> Result<String> {
        let result = self.desk.accept_all(&self.task).await?;
        self.sent_result(id, commit, &result).await?;
        Ok(result)
    }

    async fn sent_result(&self, id: &str, commit: &str, result: &str) -> Result<()> {
        let sql =
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
                parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,
                branch_there,request_there,artifact,line)
            SELECT space,?6,?2,id,'github','github.com','tide/timer',0,'main','orchard/x','base',
                files,'Kim','Alarms','','',1,?5,?3,'opened',7,'open','yes','yes',?4,?2||'-1'
                FROM results WHERE id=?1";
        let done = sqlx::query(sql)
            .bind(result)
            .bind(&self.task)
            .bind(commit)
            .bind(&self.id)
            .bind(tap().owner)
            .bind(id);
        assert_eq!(done.execute(&self.desk.raw).await?.rows_affected(), 1);
        Ok(())
    }

    /// How many are deleted and still count for others, with nothing in it that anybody can read.
    async fn left(&self) -> Result<i64> {
        let sql = "SELECT count(*) FROM artifact_addresses WHERE artifact NOT IN (SELECT id FROM artifacts)";
        let readable = "SELECT count(*) FROM artifact_addresses WHERE length(address)<>64
            OR artifact NOT IN (SELECT id FROM artifacts) AND length(artifact)<>64";
        let none: i64 = sqlx::query_scalar(readable)
            .fetch_one(&self.desk.raw)
            .await?;
        assert_eq!(none, 0);
        sqlx::query_scalar(sql).fetch_one(&self.desk.raw).await
    }

    async fn recorded_merge(&self, id: &str) -> Result<()> {
        let sql = "SELECT EXISTS(SELECT 1 FROM artifact_actions x, json_each(x.does) d
            WHERE x.id=? AND d.value='merge')";
        let recorded: bool = sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&self.desk.raw)
            .await?;
        assert!(recorded);
        Ok(())
    }

    async fn sql(&self, sql: &str) -> Result<()> {
        sqlx::raw_sql(sql).execute(&self.desk.raw).await?;
        Ok(())
    }
}

fn refused<T: std::fmt::Debug>(tapped: Tapped<T>, why: Refusal) {
    match tapped {
        Tapped::Refused(no) if no == why => {}
        other => panic!("not {why:?}: {other:?}"),
    }
}

fn goes(allowed: Allowed) -> String {
    match allowed {
        Allowed::Now { id, .. } => id,
        other => panic!("it does not go: {other:?}"),
    }
}

/// Nobody works on that change any more, so nothing happens to its pull request without a tap of the owner.
/// What still had to look at it is no less than before.
#[tokio::test]
async fn a_rule_leaves_the_pull_request_of_a_change_that_is_out_alone() -> Result<()> {
    let mut change = Change::open().await?;
    let result = change.sent("one").await?;
    change.desk.another_change(&change.task).await?;
    let of = format!("UPDATE sendings SET artifact='{}'", change.id);
    change.sql(&of).await?;
    let planned = change.plan().await?;
    assert!(planned.is_some(), "it could be merged");
    let out = |is: &str| format!("UPDATE lines SET out_by={is} WHERE number=1");
    change.sql(&out("1")).await?;
    let store = &change.desk.store;
    let there = store.artifact("home", &change.id).await?.unwrap().artifact;
    assert_ne!(
        store
            .merge_after_acceptance("home", &there, &change.kind, &result)
            .await?,
        Merging::Free,
        "an old approval cannot free a change the design left out"
    );
    let over = Allowed::No(NotNow::TaskIsOver);
    assert_eq!(change.by_rule().await?, over);
    assert_eq!(change.plan().await?.map(|_| ()), None);

    // Somebody else opened it, and the step that it was linked to is of that change.
    let by_hand = "UPDATE sendings SET artifact=NULL, number=9;
        UPDATE artifact_links SET phase=(SELECT id FROM phases WHERE position=1)";
    change.sql(by_hand).await?;
    assert_eq!(change.by_rule().await?, over);
    // Another artifact type knows it too, and the owner linked that one to the whole task.
    let card = change.by_another_kind(ADDRESS).await?;
    change.card_reads(&card, good("one")).await?;
    let first = std::mem::replace(&mut change.id, card.clone());
    assert_eq!(change.by_rule().await?, over);
    let raw = &change.desk.raw;
    let next: String = sqlx::query_scalar("SELECT id FROM phases WHERE line=?1||'-2' LIMIT 1")
        .bind(&change.task)
        .fetch_one(raw)
        .await?;
    let not_its = change.desk.store.of_other_changes("home", &next).await?;
    assert_eq!(not_its, [first.clone(), card.clone()].into());
    let news = async || -> Result<Vec<Option<String>>> {
        let all = "SELECT phase FROM link_phases";
        sqlx::query_scalar(all).fetch_all(raw).await
    };
    let nobody = [None, None];
    assert_eq!(news().await?, nobody, "the next change hears nothing of it");
    // Also if its agent says that it is of their step.
    let asks = "UPDATE artifact_links SET phase=?, confirmed=0, by='agent' WHERE artifact=?";
    let asks = sqlx::query(asks)
        .bind(&next)
        .bind(&card)
        .execute(raw)
        .await?;
    assert_eq!(asks.rows_affected(), 1);
    assert_eq!(news().await?, nobody);
    let back = "UPDATE artifact_links SET phase=NULL, confirmed=1, by='owner' WHERE phase=?";
    sqlx::query(back).bind(&next).execute(raw).await?;
    // The same for another task that has it.
    let other = change.desk.task("Colors").await?;
    let moves = format!("UPDATE artifact_links SET task='{other}' WHERE artifact='{card}'");
    change.sql(&moves).await?;
    assert_eq!(change.by_rule().await?, over);
    // An agent can say of anything that it is of its step.
    change
        .sql("UPDATE artifact_links SET confirmed=0 WHERE phase IS NOT NULL")
        .await?;
    assert_ne!(change.by_rule().await?, over);
    change
        .sql("UPDATE artifact_links SET confirmed=1; UPDATE artifact_links SET ended=1 WHERE phase IS NULL")
        .await?;
    change.id = first;
    change.sql(&out("NULL")).await?;
    assert!(change.plan().await?.is_some(), "it is back");
    // Nobody knows of which change it is, only that its commit is one that was sent for this one. So the review of
    // that is still to come, whether somebody works on the change or not.
    let review =
        "UPDATE artifact_links SET phase=NULL; UPDATE phases SET review=1 WHERE position=1";
    change.sql(review).await?;
    // A missing review can still arrive. It cannot bring back a change the design left out.
    for (is, reason) in [("NULL", Merging::Unreviewed), ("1", Merging::Out)] {
        change.sql(&out(is)).await?;
        change.rests_as(reason, is).await?;
    }
    done(change.taps(MERGE).await?);
    Ok(())
}

/// The owner sets it in Orchard. Their own tap does not go around it, everything else at the change goes on,
/// and it is theirs to say when it ends.
#[tokio::test]
async fn a_hold_of_the_owner_stops_their_rule_and_their_own_tap() -> Result<()> {
    let change = Change::open().await?;
    let store = &change.desk.store;
    let number = change.hold().await?;
    assert_eq!(change.hold().await?, number, "one is enough");
    let hold = store.hold("home", &change.id).await?;
    let HoldView { number: at, by, .. } = hold.expect("it is there");
    assert_eq!((at, &*by), (number, tap().owner));
    change.rests_as(Merging::Held, "a hold").await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    // A new commit is on hold as well.
    change.reads(&good("two")).await?;
    change.rests_as(Merging::Held, "another commit").await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    done(change.taps("remark").await?);

    // It is no setting of the space, and no such setting ends it.
    let all = store.needs_person("home", NeedsAt::Space).await?.unwrap();
    assert!(all.iter().all(|one| one.here.is_none()), "{all:?}");
    let space = NeedsAt::Space;
    refused(
        store
            .needs_no_person(tap(), space, number, (&[], &[]))
            .await?,
        Refusal::Outdated,
    );
    let other = done((store.always_needs_person(tap(), space, Action::Merge)).await?);
    assert_ne!(other, number);
    done(
        store
            .needs_no_person(tap(), space, other, (&[], &[]))
            .await?,
    );
    change.rests_as(Merging::Held, "still").await?;

    refused(change.ends(number + 100).await?, Refusal::Outdated);
    done(change.ends(number).await?);
    refused(change.ends(number).await?, Refusal::Outdated);
    assert_eq!(store.hold("home", &change.id).await?, None);
    change.reads(&good("two")).await?;
    done(change.taps(MERGE).await?);
    // An old page ends no newer one.
    let newer = change.hold().await?;
    refused(change.ends(number).await?, Refusal::Outdated);
    assert_ne!(newer, number);
    Ok(())
}

#[tokio::test]
async fn after_the_last_hold_a_rule_merges_only_the_newest_checked_and_reviewed_commit_once()
-> Result<()> {
    for label in [false, true] {
        for (field, value, why) in [
            ("green", Some(Value::YesNo(false)), Merging::Unchecked),
            ("green", None, Merging::Unchecked),
            (
                "approvals",
                Some(Value::Number(0.0)),
                Merging::NeedsApproval,
            ),
            ("approvals", None, Merging::NeedsApproval),
        ] {
            let change = Change::open().await?;
            let before = change.hold().await?;
            change.reads(&held("two")).await?;
            if label {
                done(change.ends(before).await?);
                change.rests_as(Merging::Held, "the label remains").await?;
            } else {
                change.reads(&good("two")).await?;
                change
                    .rests_as(Merging::Held, "the owner still holds it")
                    .await?;
                let reading = change.begins_to_look().await?;
                done(change.ends(before).await?);
                change.keeps(reading, &good("two")).await?;
                assert!(change.plan().await?.is_none(), "an earlier look");
            }
            change.reads(&but(good("three"), field, value)).await?;
            change.rests_as(why, field).await?;
            assert!(change.asks().await?.is_empty());
            change.reads(&good("four")).await?;
            assert!(matches!(change.by_rule().await?, Allowed::Now{version,..} if version=="four"));
            assert!(change.plan().await?.is_none());
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_hold_set_again_during_the_look_stops_the_rule_and_the_tap() -> Result<()> {
    let change = Change::open().await?;
    let number = change.hold().await?;
    done(change.ends(number).await?);
    let look = change.begins_to_look().await?;
    let newer = change.hold().await?;
    change.keeps(look, &good("two")).await?;
    change.rests_as(Merging::Held, "a new hold").await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    done(change.ends(newer).await?);
    change.reads(&good("two")).await?;
    goes(change.by_rule().await?);
    Ok(())
}

/// Unknown is no "no", whoever wants to merge.
#[tokio::test]
async fn a_hold_that_nobody_can_read_stops_it_too() -> Result<()> {
    let change = Change::open().await?;
    change.reads(&but(good("one"), "on_hold", None)).await?;
    change.rests_as(Merging::HoldUnknown, "no word").await?;
    refused(change.taps(MERGE).await?, Refusal::HoldUnknown);
    done(change.taps("remark").await?);
    change.reads(&good("one")).await?;
    change.cannot_read(&change.id).await?;
    refused(change.taps(MERGE).await?, Refusal::HoldUnknown);
    assert!(!matches!(change.by_rule().await?, Allowed::Now { .. }));

    // Only a complete answer tells whether the label is gone.
    let change = Change::open().await?;
    change.reads(&held("one")).await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    change.reads(&but(good("one"), "on_hold", None)).await?;
    change.reads(&good("two")).await?;
    goes(change.by_rule().await?);
    Ok(())
}

/// The program has everything ready and asks for the last time. A hold from right before that counts.
#[tokio::test]
async fn a_hold_in_the_last_moment_still_stops_it() -> Result<()> {
    for by in ["nobody", "the owner", "a label"] {
        let change = Change::open().await?;
        let operation = outside::request();
        let tapped = done(change.taps_as(MERGE, &operation).await?);
        match by {
            "the owner" => drop(change.hold().await?),
            "a label" => change.reads(&held("one")).await?,
            _ => {}
        }
        let sent = (change.desk.store).send_tapped("home", &tapped, &operation, &change.kind, 9);
        assert_eq!(sent.await?, by == "nobody", "a tap, held by {by}");
    }
    for is_held in [false, true] {
        let change = Change::open().await?;
        let plan = change.plan().await?.expect("it is ready");
        if is_held {
            change.hold().await?;
        }
        let sent = change.desk.store.send_prepared("home", &plan, 9).await?;
        let began = "SELECT count(*) FROM artifact_actions WHERE state='running'";
        let began = sqlx::query_scalar(began).fetch_one(&change.desk.raw);
        let began: i64 = began.await?;
        assert_eq!((sent.is_ok(), began), (!is_held, i64::from(!is_held)));
        if let Err(why) = sent {
            assert!(why.contains("holds this merge"), "{why}");
        }
    }
    Ok(())
}

/// It is about this one change and no setting. Everything else merges as before.
#[tokio::test]
async fn a_hold_on_one_change_holds_no_other() -> Result<()> {
    let mut change = Change::open().await?;
    let held = change.id.clone();
    change.hold().await?;
    let store = &change.desk.store;
    let kept = store.kept_at_artifact("home", &held).await?;
    assert!(kept.is_empty(), "a hold is told as one: {kept:?}");
    let kept = store.kept_at_task("home", &change.task).await?;
    assert!(kept.is_empty(), "{kept:?}");
    let mut new = outside::letter("8", &change.task);
    new.link = Some(OTHER);
    change.id = outside::link(store, "home", new).await?.artifact;
    let mut look = good("one");
    look.link = Some(OTHER.into());
    change.reads(&look).await?;
    let id = goes(change.by_rule().await?);
    let of = "SELECT artifact FROM artifact_actions WHERE id=?";
    let of = sqlx::query_scalar(of).bind(&id).fetch_one(&change.desk.raw);
    let of: String = of.await?;
    assert_eq!(of, change.id);
    change.id = held;
    change.rests_as(Merging::Held, "the first one").await
}

/// Two artifact types know the same pull request. A hold is about the change, whoever would merge it.
#[tokio::test]
async fn a_hold_counts_for_everything_that_knows_the_same_change() -> Result<()> {
    let change = Change::open().await?;
    let (_, card) = change.card(&change.task).await?;
    change.card_reads(&card, good("one")).await?;
    let store = &change.desk.store;
    let number = done(store.hold_merge(tap(), &card).await?);
    change.rests_as(Merging::Held, "the other one").await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    assert_eq!(change.held_at(&change.id).await?.as_ref(), Some(&card));
    done(change.ends(number).await?);
    change.reads(&good("one")).await?;
    done(change.taps(MERGE).await?);

    // Each of two cards holds it, whichever Orchard knew first, by the owner or by a label.
    for (at_first, label) in [(true, true), (true, false), (false, true), (false, false)] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let (link, first) = change.card(&change.task).await?;
        let mut new = outside::letter("card-8", &change.task);
        (new.kind, new.link) = ("card", Some(ADDRESS));
        let second = outside::link(store, "home", new).await?.artifact;
        for id in [&first, &second] {
            change.card_reads(id, good("one")).await?;
        }
        let there = if at_first { &first } else { &second };
        match label {
            true => change.card_reads(there, held("one")).await?,
            false => drop(done(store.hold_merge(tap(), there).await?)),
        }
        let when = format!("{at_first} {label}");
        change.rests_as(Merging::Held, &when).await?;
        refused(change.taps(MERGE).await?, Refusal::Held);
        change.reads(&good("two")).await?;
        change.rests_as(Merging::Held, &when).await?;
        // Whether the first one is still there changes nothing for the second.
        done(store.unlink(tap(), &link, 1, 3).await?);
        change.reads(&good("three")).await?;
        if !at_first {
            change.rests_as(Merging::Held, &when).await?;
        }
    }
    Ok(())
}

/// Only one of the two artifact types can tell. What it said last counts for the other one, until nobody asks it.
#[tokio::test]
async fn what_one_kind_knows_about_a_hold_counts_for_the_other_one() -> Result<()> {
    let mut change = Change::open().await?;
    let (link, card) = change.card(&change.task).await?;
    change.kind = silent();
    // The next thing that is missing, if there is no hold.
    const NONE: Merging = Merging::Unchecked;
    let store = &change.desk.store;
    let says = async |held: Option<bool>| {
        let word = store.held_elsewhere("home", &change.id).await?;
        let title = || word.as_ref().map(|one| one.title.clone()).unwrap();
        let expected = held.map(|held| HeldElsewhere {
            id: word.as_ref().unwrap().id.clone(),
            title: title(),
            held,
        });
        assert_eq!(word, expected);
        Ok::<_, sqlx::Error>(())
    };
    change.rests_as(Merging::HoldUnknown, "never read").await?;
    refused(change.taps(MERGE).await?, Refusal::HoldUnknown);
    says(Some(false)).await?;
    change.card_reads(&card, held("one")).await?;
    change.rests_as(Merging::Held, "a label").await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    says(Some(true)).await?;
    done(change.taps("remark").await?);
    // Nobody can see it any more, and that is no end of it.
    let none = but(good("one"), "on_hold", None);
    change.card_reads(&card, none.clone()).await?;
    change.rests_as(Merging::Held, "still").await?;
    change.card_reads(&card, good("one")).await?;
    change.reads(&good("one")).await?;
    change.rests_as(NONE, "the label is gone").await?;
    says(None).await?;
    change.card_reads(&card, none).await?;
    change.rests_as(Merging::HoldUnknown, "no word").await?;
    refused(change.taps(MERGE).await?, Refusal::HoldUnknown);
    change.card_reads(&card, good("one")).await?;
    change.cannot_read(&card).await?;
    change.rests_as(Merging::HoldUnknown, "no answer").await?;
    change.card_gone(&card).await?;
    change.rests_as(NONE, "it is not there any more").await?;
    change.card_reads(&card, held("one")).await?;
    change.rests_as(Merging::Held, "it is back").await?;
    // Nobody looks at it from here on, so nobody can say when that label goes.
    done(store.unlink(tap(), &link, 1, 3).await?);
    change.reads(&good("one")).await?;
    change.rests_as(NONE, "its link ended").await?;
    done(change.taps(MERGE).await?);

    // The same one in a project that the owner archives.
    let mut change = Change::open().await?;
    let (other, task) = change.elsewhere().await?;
    let (_, card) = change.card(&task).await?;
    change.card_reads(&card, held("one")).await?;
    change.rests_as(Merging::Held, "a label").await?;
    change.archives(&other, false).await?;
    assert!(change.plan().await?.is_none());
    change.reads(&good("one")).await?;
    goes(change.by_rule().await?);
    assert_eq!(change.at_home().await?, 0);
    Ok(())
}

#[tokio::test]
async fn each_card_needs_a_fresh_look_after_the_last_hold_ends() -> Result<()> {
    for label in [false, true] {
        let change = Change::open().await?;
        let card = change.by_another_kind(ADDRESS).await?;
        change.card_reads(&card, good("one")).await?;
        if label {
            change.card_reads(&card, held("one")).await?;
            change.rests_as(Merging::Held, "label").await?;
            change.card_reads(&card, good("two")).await?;
        } else {
            let number = done(change.desk.store.hold_merge(tap(), &card).await?);
            change.rests_as(Merging::Held, "owner").await?;
            done(change.ends(number).await?);
        }
        assert!(change.plan().await?.is_none());
        refused(change.taps(MERGE).await?, Refusal::HoldUnknown);
        change.reads(&good("three")).await?;
        goes(change.by_rule().await?);
    }
    Ok(())
}

#[tokio::test]
async fn a_look_from_before_release_cannot_clear_both_holds() -> Result<()> {
    let change = Change::open().await?;
    change.reads(&held("one")).await?;
    let number = change.hold().await?;
    let look = change.begins_to_look().await?;
    done(change.ends(number).await?);
    change.keeps(look, &good("two")).await?;
    assert!(change.plan().await?.is_none());
    change.reads(&good("three")).await?;
    goes(change.by_rule().await?);
    Ok(())
}

/// The hold was set at the one whose project goes. The owner never ended it.
#[tokio::test]
async fn a_hold_stays_when_the_project_goes_in_which_it_was_set() -> Result<()> {
    let mut change = Change::open().await?;
    let (other, task) = change.elsewhere().await?;
    let (_, card) = change.card(&task).await?;
    change.card_reads(&card, good("one")).await?;
    let first = done(change.desk.store.hold_merge(tap(), &card).await?);
    change.card_reads(&card, good("two")).await?;
    let store = &change.desk.store;
    done(store.end_hold(tap(), &card, first).await?);
    done(store.hold_merge(tap(), &card).await?);
    let was = store.hold("home", &card).await?.unwrap();
    change.archives(&other, true).await?;
    let hold = store.hold("home", &change.id).await?;
    let hold = hold.expect("it still counts");
    assert_eq!((hold.at, hold.by), (was.at, was.by));
    change.rests_as(Merging::Held, "after that").await?;
    done(change.ends(hold.number).await?);
    // Only the one that is gone ever saw this commit.
    change.reads(&good("three")).await?;
    change.reads(&good("two")).await?;
    assert!(change.plan().await?.is_some());
    change.reads(&good("four")).await?;
    goes(change.by_rule().await?);
    Ok(())
}

#[tokio::test]
async fn a_hold_follows_the_card_and_only_its_current_address() -> Result<()> {
    for same_kind in [false, true] {
        for delete in [false, true] {
            let mut change = Change::open().await?;
            let (other, task) = change.elsewhere().await?;
            let name = if same_kind { "letter" } else { "card" };
            let card = change.linked((name, "second"), &task, ADDRESS).await?;
            change.at(&card, ADDRESS, good("one")).await?;
            let number = done(change.desk.store.hold_merge(tap(), &card).await?);
            change.rests_as(Merging::Held, "same address").await?;
            let rules = change
                .desk
                .store
                .rules_here("home", &change.id, &change.kind, 9)
                .await?;
            let decision = rules[0].decision(&change.kind, rules[0].standing.merging);
            assert!(rules[0].automatic_decision(&change.kind).armed());
            assert!(decision.armed(), "{decision:?}");
            assert!(
                decision
                    .reasons
                    .contains(&orchard_core::artifact::Reason::OtherCard)
            );
            let third = change.letter("8", MOVED).await?;
            change.at(&third, MOVED, good("another")).await?;
            assert_eq!(change.held_at(&third).await?, None);
            change.at(&card, MOVED, good("one")).await?;
            assert_eq!(change.held_at(&change.id).await?, None);
            assert_eq!(change.held_at(&third).await?.as_ref(), Some(&card));
            refused(change.ends(number).await?, Refusal::Outdated);
            change.reads(&good("two")).await?;
            goes(change.by_rule().await?);
            if delete {
                change.archives(&other, true).await?;
            }
            let store = &change.desk.store;
            assert!(store.hold("home", &third).await?.is_some());
            done(store.end_hold(tap(), &third, number).await?);
            assert_eq!(change.held_at(&third).await?, None);
        }
    }
    Ok(())
}

#[tokio::test]
async fn labels_only_count_while_the_other_card_is_read() -> Result<()> {
    for why in ["gone", "unlink", "archive", "drop project", "moved"] {
        let mut change = Change::open().await?;
        let (other, task) = change.elsewhere().await?;
        let (link, card) = change.card(&task).await?;
        change.card_reads(&card, held("one")).await?;
        change.rests_as(Merging::Held, why).await?;
        match why {
            "unlink" => {
                done(change.desk.store.unlink(tap(), &link, 1, 3).await?);
            }
            "archive" | "drop project" => change.archives(&other, why == "drop project").await?,
            "moved" => change.at(&card, MOVED, held("two")).await?,
            _ => change.card_gone(&card).await?,
        }
        change.reads(&good("three")).await?;
        goes(change.by_rule().await?);
    }
    Ok(())
}

/// Its own work is finished, so nobody needs it for that. But the same change is still looked at.
#[tokio::test]
async fn what_can_hold_a_change_is_read_as_long_as_the_change_is() -> Result<()> {
    let change = Change::open().await?;
    let task = change.desk.ready("Another").await?;
    let (link, card) = change.card(&task).await?;
    change.desk.accept_all(&task).await?;
    let done_with = sqlx::query("UPDATE plans SET done=1 WHERE task=?").bind(&task);
    done_with.execute(&change.desk.raw).await?;
    let looks = async |id: &str| {
        let all = change.desk.store.to_look("home", 1_000_000_000_000).await?;
        Ok::<_, sqlx::Error>(all.iter().any(|one| one.id == id))
    };
    assert!(looks(&card).await?, "never read");
    change.card_reads(&card, held("one")).await?;
    assert!(looks(&card).await? && looks(&change.id).await?);
    // It has no word about holds.
    change
        .sql("UPDATE artifacts SET hold='none' WHERE kind='card'")
        .await?;
    assert!(!looks(&card).await?);
    change
        .sql("UPDATE artifacts SET hold='yes' WHERE kind='card'")
        .await?;
    done(change.desk.store.unlink(tap(), &link, 1, 3).await?);
    assert!(!looks(&card).await?);
    Ok(())
}

#[tokio::test]
async fn a_card_linked_after_release_only_needs_its_own_checks() -> Result<()> {
    let mut change = Change::open().await?;
    let number = change.hold().await?;
    done(change.ends(number).await?);
    change.id = change.by_another_kind(ADDRESS).await?;
    change.reads(&good("one")).await?;
    goes(change.by_rule().await?);
    Ok(())
}

/// The owner tapped, and before its program asks for the last time somebody holds it and lets go again. That
/// tap was for the time before, so it does not go on.
#[tokio::test]
async fn a_tap_from_before_a_hold_does_not_outlive_it() -> Result<()> {
    for at_card in [false, true] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let (_, card) = change.card(&change.task).await?;
        change.card_reads(&card, good("one")).await?;
        let there = if at_card { &card } else { &change.id };
        let operation = outside::request();
        let id = done(change.taps_as(MERGE, &operation).await?);
        let number = done(store.hold_merge(tap(), there).await?);
        done(store.end_hold(tap(), there, number).await?);
        let sends = async |id: &str, operation: &str| {
            let kind = &change.kind;
            let begins = store
                .may_still_merge("home", id, operation, kind, None)
                .await?
                .is_ok();
            let asks = store.send_tapped("home", id, operation, kind, 9).await?;
            assert_eq!(begins, asks, "both ways to start it");
            Ok::<_, sqlx::Error>(asks)
        };
        assert!(!sends(&id, &operation).await?, "{at_card}");
        let end = ActionEnd {
            state: ActionState::Refused,
            says: "Held.",
            version: None,
            entry: None,
            made: None,
        };
        store.end_action("home", &id, end, 9).await?;
        // A new tap is one for the time after.
        change.reads(&good("one")).await?;
        let operation = outside::request();
        let id = done(change.taps_as(MERGE, &operation).await?);
        assert!(sends(&id, &operation).await?, "{at_card}");
        // Nobody can tell any more whether somebody holds it, and that is no "no".
        change.cannot_read(&change.id).await?;
        assert!(!sends(&id, &operation).await?, "{at_card}: no answer");
    }
    Ok(())
}

/// Its program asks nothing itself, so this is the last question of all, also for a rule. It is written down
/// by then.
#[tokio::test]
async fn what_a_rule_began_does_not_start_if_something_came_in_between() -> Result<()> {
    for came in [
        "nothing",
        "a hold",
        "a label",
        "a reviewer",
        "a person",
        "no answer",
    ] {
        let change = Change::open().await?;
        let operation = outside::request();
        let wanted = ByRule {
            look: change.look().await?,
            what: change.wanted(),
            kind: &change.kind,
            operation: &operation,
            words: &|given, _| Ok((given.clone(), words())),
        };
        let store = &change.desk.store;
        let id = goes(store.begin_by_rule("home", wanted, 9).await?);
        change.recorded_merge(&id).await?;
        match came {
            "a hold" => drop(change.hold().await?),
            "a label" => change.reads(&held("one")).await?,
            "a reviewer" => {
                let against = but(good("one"), "against", Some(Value::Number(1.0)));
                change.reads(&against).await?;
            }
            "a person" => {
                let space = NeedsAt::Space;
                done(
                    store
                        .always_needs_person(tap(), space, Action::Merge)
                        .await?,
                );
            }
            "no answer" => change.cannot_read(&change.id).await?,
            _ => {}
        }
        let may = store.may_still_merge("home", &id, &operation, &change.kind, None);
        assert_eq!(may.await?.is_ok(), came == "nothing", "{came}");
    }
    Ok(())
}

/// The owner says why it has to wait, and holds it right after. Only merges wait for a hold.
#[tokio::test]
async fn a_comment_on_its_way_goes_on_although_somebody_holds_the_merge() -> Result<()> {
    let change = Change::open().await?;
    let store = &change.desk.store;
    let operation = outside::request();
    let id = done(change.taps_as("remark", &operation).await?);
    change.hold().await?;
    let sends = store.send_tapped("home", &id, &operation, &change.kind, 9);
    assert!(sends.await?);
    Ok(())
}

#[tokio::test]
async fn a_label_stops_both_reservations_but_only_one_saw_it() -> Result<()> {
    let mut change = Change::open().await?;
    let sibling = change.letter("9", ADDRESS).await?;
    change.at(&sibling, ADDRESS, good("one")).await?;
    let first = change.plan().await?.unwrap();
    let store = &change.desk.store;
    let id = store.send_prepared("home", &first, 9).await?.unwrap();
    let source = std::mem::replace(&mut change.id, sibling);
    let second = change.plan().await?.unwrap();
    let other = store.send_prepared("home", &second, 9).await?.unwrap();
    let why = "The label “wait”, set by mira.";
    let saw = orchard_store::Observation::Held(Some((&id, why)));
    store.observe_merge("home", &source, saw).await?;
    for (op, words) in [
        (&id, why),
        (&other, "A hold stopped this merge before it was sent."),
    ] {
        let (state, says, tries): (String, String, i64) = sqlx::query_as(
            "SELECT x.merge_send,x.says,a.in_a_row FROM artifact_actions x JOIN artifacts a
            ON x.space=a.space AND x.artifact=a.id WHERE x.id=?",
        )
        .bind(op)
        .fetch_one(&change.desk.raw)
        .await?;
        assert_eq!(state, "stopped");
        assert_eq!(says, words);
        assert_eq!(tries, 0);
    }
    change.at(&source, ADDRESS, good("one")).await?;
    change.reads(&good("one")).await?;
    assert!(change.plan().await?.is_some());
    change.id = source;
    change.reads(&good("one")).await?;
    assert!(change.plan().await?.is_some());
    Ok(())
}

#[tokio::test]
async fn a_hold_seen_by_the_program_counts_until_a_complete_look() -> Result<()> {
    for alias in [false, true] {
        let change = Change::open().await?;
        let card = if alias {
            change.by_another_kind(ADDRESS).await?
        } else {
            change.id.clone()
        };
        change.card_reads(&card, good("one")).await?;
        change
            .desk
            .store
            .observe_merge("home", &card, orchard_store::Observation::Held(None))
            .await?;
        change
            .rests_as(Merging::Held, "reported by the program")
            .await?;
        refused(change.taps(MERGE).await?, Refusal::Held);
        change.card_reads(&card, good("two")).await?;
        change.reads(&good("three")).await?;
        goes(change.by_rule().await?);
    }
    Ok(())
}

#[tokio::test]
async fn only_a_live_owner_hold_outlasts_its_project() -> Result<()> {
    for active in [false, true] {
        for name in ["card", "letter"] {
            let mut change = Change::open().await?;
            let number = change.hold().await?;
            if !active {
                done(change.ends(number).await?);
            }
            change.begins_anew().await?;
            assert_eq!(change.left().await?, i64::from(active));
            change.id = change.linked((name, "7"), &change.task, ADDRESS).await?;
            change.reads(&good("two")).await?;
            if active {
                change
                    .rests_as(Merging::Held, "active after deletion")
                    .await?;
                done(change.ends(number).await?);
                change.reads(&good("two")).await?;
            }
            assert_eq!(change.left().await?, 0);
            goes(change.by_rule().await?);
        }
    }
    Ok(())
}

/// The owner held two entries of the change. Nobody ended the second hold, wherever the first one ended.
#[tokio::test]
async fn each_hold_outlives_its_own_project() -> Result<()> {
    let mut change = Change::open().await?;
    let (other, task) = change.elsewhere().await?;
    let (_, card) = change.card(&task).await?;
    let own = change.hold().await?;
    done(change.desk.store.hold_merge(tap(), &card).await?);
    change.archives(&other, true).await?;
    done(change.ends(own).await?);
    refused(change.taps(MERGE).await?, Refusal::Held);
    change
        .rests_as(Merging::Held, "the one of the card")
        .await?;
    let hold = change.desk.store.hold("home", &change.id).await?.unwrap();
    assert!(matches!(&hold.on, Some((_, None))), "{hold:?}");
    done(change.ends(hold.number).await?);
    assert_eq!(change.held_at(&change.id).await?, None);

    // Both go with one project, and only one of them is there again.
    let mut change = Change::open().await?;
    let (_, card) = change.card(&change.task).await?;
    let own = change.hold().await?;
    done(change.desk.store.hold_merge(tap(), &card).await?);
    change.begins_anew().await?;
    change.id = change.letter("7", ADDRESS).await?;
    done(change.ends(own).await?);
    change.reads(&good("two")).await?;
    change.rests_as(Merging::Held, "the one of the card").await
}

#[tokio::test]
async fn deleting_a_project_never_connects_two_addresses() -> Result<()> {
    let mut change = Change::open().await?;
    let (other, task) = change.elsewhere().await?;
    let (_, card) = change.card(&task).await?;
    change.card_reads(&card, good("one")).await?;
    change.at(&card, OTHER, good("two")).await?;
    let number = done(change.desk.store.hold_merge(tap(), &card).await?);
    change.archives(&other, true).await?;
    assert_eq!(change.held_at(&change.id).await?, None);
    refused(change.ends(number).await?, Refusal::Outdated);
    goes(change.by_rule().await?);
    Ok(())
}

/// Each of these stands at the source, for exactly this commit.
#[tokio::test]
async fn what_merges_by_itself_was_checked_and_reviewed_and_nobody_is_against_it() -> Result<()> {
    let change = Change::open().await?;
    let (yes, no) = (Value::YesNo(true), Value::YesNo(false));
    let cases = [
        ("against", Some(Value::Number(1.0)), Merging::Opposed),
        ("against", None, Merging::Opposed),
        ("green", Some(no), Merging::Unchecked),
        ("green", None, Merging::Unchecked),
        (
            "approvals",
            Some(Value::Number(0.0)),
            Merging::NeedsApproval,
        ),
        ("approvals", None, Merging::NeedsApproval),
    ];
    for (name, value, why) in cases {
        let when = format!("{name} is {value:?}");
        change.reads(&but(good("one"), name, value)).await?;
        change.rests_as(why, &when).await?;
    }
    // The owner sees what is missing, and their tap is theirs.
    done(change.taps(MERGE).await?);
    let change = Change::open().await?;
    change.reads(&but(good("one"), "green", None)).await?;
    change.rests_as(Merging::Unchecked, "not yet").await?;
    change.reads(&but(good("one"), "green", Some(yes))).await?;
    goes(change.by_rule().await?);
    Ok(())
}

/// Orchard sends exactly the files of a result. So it knows about that commit what it knows about those.
#[tokio::test]
async fn checks_and_reviews_in_orchard_count_for_exactly_the_commit_that_it_sent() -> Result<()> {
    let mut change = Change::open().await?;
    change.kind = silent();
    change
        .rests_as(Merging::Unchecked, "nobody checked")
        .await?;
    let result = change.sent("one").await?;
    change
        .rests_as(Merging::Unchecked, "no checks at all")
        .await?;
    let project = change.desk.project.clone();
    change
        .sql("UPDATE projects SET checks='[[\"test\",[\"true\"]]]'")
        .await?;
    let state = async |state: &str| {
        let sql = "INSERT INTO checks(space,project,files,name,state)
            SELECT space,?,files,'test',? FROM results WHERE id=?
            ON CONFLICT DO UPDATE SET state=excluded.state";
        let done = sqlx::query(sql).bind(&project).bind(state).bind(&result);
        done.execute(&change.desk.raw).await
    };
    for not_passed in [
        "waiting",
        "running",
        "fail",
        "cancelled",
        "skipped",
        "unknown",
    ] {
        state(not_passed).await?;
        change.rests_as(Merging::Unchecked, not_passed).await?;
    }
    state("pass").await?;
    // The owner accepted it. Without their word, and without a review, nobody has looked at it.
    let as_the = async |role: &str| {
        let sql = "UPDATE result_decisions SET role=?1,
            permission=CASE ?1 WHEN 'owner' THEN 'own_tap' WHEN 'checks' THEN 'beforehand' ELSE 'setting' END,
            beforehand=iif(?1='checks',1,NULL), setting=iif(?1='lead',1,NULL),
            generation=iif(?1='lead',1,NULL)";
        sqlx::query(sql).bind(role).execute(&change.desk.raw).await
    };
    for role in ["lead", "checks"] {
        as_the(role).await?;
        change.rests_as(Merging::Unreviewed, role).await?;
    }
    let review = async |is: i64, word: &str| {
        let phase = "UPDATE phases SET review=?";
        sqlx::query(phase)
            .bind(is)
            .execute(&change.desk.raw)
            .await?;
        let word_of = "UPDATE results SET review=?";
        sqlx::query(word_of)
            .bind(word)
            .execute(&change.desk.raw)
            .await
    };
    review(0, "clear").await?;
    change
        .rests_as(Merging::Unreviewed, "a word of its maker")
        .await?;
    review(1, "findings").await?;
    change.rests_as(Merging::Opposed, "findings").await?;
    change.sql("UPDATE results SET superseded=1").await?;
    change
        .rests_as(Merging::TakenBack, "the accepted work was reopened")
        .await?;
    change
        .sql("UPDATE results SET decision=NULL,decided_at=NULL,decided_by=NULL")
        .await?;
    change.rests_as(Merging::Unaccepted, "an old one").await?;
    change
        .sql("UPDATE results SET decision='accepted',decided_at='today',decided_by='Kim'")
        .await?;
    change.sql("UPDATE results SET superseded=0").await?;
    review(1, "clear").await?;
    assert!(change.plan().await?.is_some(), "a reviewer found nothing");
    review(0, "clear").await?;
    as_the("owner").await?;
    assert!(change.plan().await?.is_some(), "the owner accepted it");

    // The same commit in a second pull request has no right to this one's acceptance.
    change.sql("UPDATE sendings SET artifact=NULL").await?;
    change
        .rests_as(Merging::Unchecked, "no link to this change")
        .await?;
    let other = change.letter("8", ADDRESS).await?;
    change
        .rests_as(
            Merging::HoldUnknown,
            "another card at this address is unread",
        )
        .await?;
    change.at(&other, ADDRESS, good("one")).await?;
    for id in [&other, &change.id] {
        sqlx::query("UPDATE sendings SET artifact=?")
            .bind(id)
            .execute(&change.desk.raw)
            .await?;
        if id == &other {
            change
                .rests_as(Merging::Unchecked, "another change")
                .await?;
        }
    }

    // Another commit on top is not what they saw, whoever pushed it.
    change.reads(&good("two")).await?;
    change
        .rests_as(Merging::Unchecked, "another commit")
        .await?;
    change.reads(&good("one")).await?;
    goes(change.by_rule().await?);
    Ok(())
}

/// The newest review alone says nothing about the others, and an approval elsewhere stands in for none.
#[tokio::test]
async fn every_review_that_the_workflow_asks_for_has_to_end_with_clear() -> Result<()> {
    let change = Change::open().await?;
    change.sent("one").await?;
    let last = "(SELECT max(position) FROM phases)";
    let both = format!("UPDATE phases SET review=1 WHERE position IN (1,{last})");
    change.sql(&both).await?;
    let word = async |place: &str, word: &str| {
        let sql = format!(
            "UPDATE results SET review={word} WHERE phase=(SELECT id FROM phases WHERE position={place})"
        );
        change.sql(&sql).await
    };
    for (first, second, why, when) in [
        ("NULL", "NULL", Merging::Unreviewed, "none has ended"),
        (
            "NULL",
            "'clear'",
            Merging::Unreviewed,
            "only the newest one",
        ),
        ("'clear'", "NULL", Merging::Unreviewed, "only the first one"),
        (
            "'findings'",
            "'clear'",
            Merging::Unreviewed,
            "accepted all the same",
        ),
    ] {
        word("1", first).await?;
        word(last, second).await?;
        change.rests_as(why, when).await?;
    }
    word("1", "'clear'").await?;
    word(last, "'clear'").await?;
    assert!(change.plan().await?.is_some(), "both are clear");
    // Another change of the task has reviews of its own, and nobody did those.
    change.desk.another_change(&change.task).await?;
    assert!(change.plan().await?.is_some(), "of another change");
    change
        .sql("DELETE FROM phases WHERE line LIKE '%-2'; DELETE FROM lines WHERE number=2")
        .await?;
    // It was about other files.
    change
        .sql(
            "UPDATE results SET files='other' WHERE phase=(SELECT id FROM phases WHERE position=1)",
        )
        .await?;
    change
        .rests_as(Merging::Unreviewed, "of an earlier commit")
        .await?;
    // A step that the owner did not switch on asks for nothing.
    let off = "INSERT INTO optional_parts(space,task,part,name)
        SELECT space,task,'step',name FROM phases ORDER BY position LIMIT 1";
    change.sql(off).await?;
    goes(change.by_rule().await?);
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum By {
    Rule,
    Bot,
    Owner,
}

impl Change {
    async fn tries_merge(mut self, by: By, why: Merging) -> Result<()> {
        match by {
            By::Owner => {
                let tap = self.taps(MERGE).await?;
                if why == Merging::OnOpen {
                    refused(tap, Refusal::BelowNotMerged("The data".into()));
                } else {
                    done(tap);
                }
                return Ok(());
            }
            By::Bot => {
                self.action = "comment";
                let mut comment = outside::as_the_kind_has_it(self.action, "files");
                // The artifact type declares that this command merges. An ordinary comment cannot confer that right.
                comment.effect = orchard_core::effective::Effect::Merge;
                comment
                    .fixed
                    .insert("text".into(), Value::Text("/merge".into()));
                self.kind.acts.insert(self.action.into(), comment);
                let kind = self
                    .desk
                    .store
                    .artifact("home", &self.id)
                    .await?
                    .unwrap()
                    .artifact
                    .kind;
                self.lets(&kind).await?;
            }
            By::Rule => {}
        }
        if why == Merging::Free {
            assert!(self.plan().await?.is_some(), "{by:?}");
            goes(self.by_rule().await?);
        } else {
            self.rests_as(why, &format!("{by:?}")).await?;
        }
        Ok(())
    }
}

#[tokio::test]
async fn a_rule_for_a_pull_request_only_linked_still_trusts_its_source() -> Result<()> {
    for by in [By::Rule, By::Bot] {
        let change = Change::open().await?;
        change.reads(&good("another")).await?;
        change.tries_merge(by, Merging::Free).await?;
    }
    Ok(())
}

/// The source approves whatever is there now. That is no right to merge another commit.
#[tokio::test]
async fn a_rule_or_a_bot_merges_only_the_commit_of_its_change() -> Result<()> {
    for several in [false, true] {
        for (version, expected) in [("one", Merging::Free), ("other", Merging::Unreviewed)] {
            for by in [By::Rule, By::Bot, By::Owner] {
                let mut change = Change::open().await?;
                change.sent("one").await?;
                if several {
                    change.desk.another_change(&change.task).await?;
                    change.id = change.by_another_kind(ADDRESS).await?;
                }
                change.reads(&good(version)).await?;
                change.tries_merge(by, expected).await?;
            }
        }
    }
    Ok(())
}

/// Two changes of a task can have the same files and with them the same commit. Each pull request has the
/// checks and reviews of its own change.
#[tokio::test]
async fn the_same_commit_of_another_change_counts_only_for_that_one() -> Result<()> {
    let mut change = Change::open().await?;
    change.sent("one").await?;
    change.desk.another_change(&change.task).await?;
    for position in 3..6 {
        change.desk.accept(&change.task, position).await?;
    }
    let mut other = outside::letter("8", &change.task);
    other.link = Some(OTHER);
    let other = outside::link(&change.desk.store, "home", other)
        .await?
        .artifact;
    change
        .sql(
            "UPDATE projects SET checks='[[\"test\",[\"true\"]]]';
            INSERT INTO checks(space,project,files,name,state)
                SELECT DISTINCT r.space,p.id,r.files,'test','pass' FROM results r, projects p;
            UPDATE sendings SET artifact=NULL;
            CREATE TEMP TABLE second AS SELECT * FROM sendings;
            UPDATE second SET id='s-2', number=8, branch='orchard/y', line=task||'-2',
                result=(SELECT t.result FROM task_results t WHERE t.line=task||'-2');
            INSERT INTO sendings SELECT * FROM second; DROP TABLE second;",
        )
        .await?;
    // Nobody can tell yet which of the two this pull request is of, whatever its source says.
    change
        .rests_as(Merging::Unreviewed, "of one of two, green there")
        .await?;
    change.kind = silent();
    change.rests_as(Merging::Unchecked, "of one of two").await?;
    let of_other = "(SELECT id FROM phases WHERE line LIKE '%-2')";
    let says = async |change: &Change, word: &str, of: &str| {
        // A reviewer said it, and the Lead accepted that.
        let sql = format!(
            "UPDATE phases SET review=1 WHERE id {of} AND position IN (3,6);
            UPDATE results SET review={word} WHERE phase IN (SELECT id FROM phases WHERE id {of} AND review=1);
            UPDATE result_decisions SET role='lead', permission='setting', setting=1, generation=1
                WHERE result IN (SELECT id FROM results WHERE phase {of})"
        );
        change.sql(&sql).await
    };
    says(&change, "'findings'", &format!("IN {of_other}")).await?;
    change.rests_as(Merging::Opposed, "one has a no").await?;
    let link = async |id: &str, artifact: &str| {
        let sql = "UPDATE sendings SET artifact=? WHERE id=?";
        sqlx::query(sql)
            .bind(artifact)
            .bind(id)
            .execute(&change.desk.raw)
            .await
    };
    link("s-2", &other).await?;
    change.rests_as(Merging::Opposed, "still").await?;
    link("s-1", &change.id).await?;
    assert!(change.plan().await?.is_some(), "that no is about another");

    // Nor does a yes to the other one count here.
    says(&change, "'clear'", &format!("IN {of_other}")).await?;
    says(&change, "NULL", &format!("NOT IN {of_other}")).await?;
    change.rests_as(Merging::Unreviewed, "of another").await?;
    says(&change, "'clear'", &format!("NOT IN {of_other}")).await?;
    goes(change.by_rule().await?);

    // What the owner went on without in this one leaves out no review of the other.
    let without = "INSERT INTO left_out(space,id,task,result,publication,at,by)
        SELECT space,'l-1',task,(SELECT r.id FROM results r JOIN phases p ON p.id=r.phase
            WHERE p.position=1),number,1,'owner' FROM publications";
    change.sql(without).await?;
    says(&change, "NULL", &format!("IN {of_other}")).await?;
    change.id = other;
    let mut its = good("one");
    its.link = Some(OTHER.into());
    change.reads(&its).await?;
    change
        .rests_as(Merging::Unreviewed, "the other one")
        .await?;
    let clear = "UPDATE results SET review='clear' WHERE phase IN
        (SELECT id FROM phases WHERE line LIKE '%-2' AND position=6)";
    change.sql(clear).await?;
    assert!(change.plan().await?.is_some(), "its own review");

    // Somebody puts the commit of the first change onto this pull request, which had another one. What is
    // known about that is no yes here, and a no is one. All of its reviews are on again, so they could count.
    change
        .sql(
            "UPDATE left_out SET taken_back=2;
            UPDATE sendings SET commit_id='two', files='two' WHERE id='s-2'",
        )
        .await?;
    says(&change, "'clear'", &format!("NOT IN {of_other}")).await?;
    change
        .rests_as(Merging::Unchecked, "of another change")
        .await?;
    // If its source has the checks, neither a review of the other change nor the owner's yes to that is one.
    change.kind = kind();
    let unread = but(its, "approvals", Some(Value::Number(0.0)));
    change.reads(&unread).await?;
    change
        .rests_as(Merging::Unreviewed, "a review of another change")
        .await?;
    let by_owner = "UPDATE phases SET review=0; UPDATE result_decisions
        SET role='owner', permission='own_tap', setting=NULL, generation=NULL";
    change.sql(by_owner).await?;
    change
        .rests_as(Merging::Unreviewed, "a yes to another change")
        .await?;
    // Another artifact type still says where it was before its repository moved, and it is the same change.
    let card = change.by_another_kind(OTHER).await?;
    change.at(&card, OTHER, unread.clone()).await?;
    change.at(&change.id, MOVED, unread.clone()).await?;
    let own = std::mem::replace(&mut change.id, card.clone());
    change
        .rests_as(Merging::NeedsApproval, "a yes to another change, elsewhere")
        .await?;
    change.id = own;
    change.at(&change.id, OTHER, unread.clone()).await?;
    // Then the other artifact type names the first pull request, which Orchard has not linked. So it stays with this one
    // for now, and this one is none of the first change for that.
    let not_there = format!(
        "UPDATE sendings SET artifact=NULL WHERE id='s-1';
        UPDATE artifacts SET link=NULL WHERE link='{ADDRESS}'"
    );
    change.sql(&not_there).await?;
    change.at(&card, ADDRESS, unread).await?;
    change
        .rests_as(
            Merging::Unreviewed,
            "a yes to where the other artifact type is now",
        )
        .await?;
    // Its address says of which change it is, also before Orchard links what it sent.
    change
        .sql("UPDATE sendings SET artifact=NULL WHERE id='s-2'")
        .await?;
    change
        .rests_as(Merging::Unreviewed, "not linked yet")
        .await?;
    says(&change, "'findings'", &format!("NOT IN {of_other}")).await?;
    change
        .rests_as(Merging::Opposed, "a no of another change")
        .await?;
    // Its repository moved, and a new one with the old name has another pull request with this number.
    change.at(&change.id, MOVED, good("two")).await?;
    let new = change.letter("9", OTHER).await?;
    let sent =
        "UPDATE sendings SET artifact=(SELECT id FROM artifacts WHERE theirs='8') WHERE id='s-2'";
    change.sql(sent).await?;
    let its = "SELECT artifact FROM changes_of_artifacts WHERE line LIKE '%-2'";
    let its: Vec<String> = sqlx::query_scalar(its).fetch_all(&change.desk.raw).await?;
    assert!(its.contains(&change.id) && !its.contains(&new), "{its:?}");
    Ok(())
}

async fn stack() -> Result<Change> {
    let change = Change::open().await?;
    change.sent("one").await?;
    change.desk.another_change(&change.task).await?;
    for position in 3..6 {
        change.desk.accept(&change.task, position).await?;
    }
    let below = "UPDATE lines SET title='The data' WHERE number=2;
        CREATE TEMP TABLE second AS SELECT * FROM sendings;
        UPDATE second SET id='s-2', number=8, branch='orchard/y', commit_id='below', line=task||'-2',
            result=(SELECT t.result FROM task_results t WHERE t.line=task||'-2');
        INSERT INTO sendings SELECT * FROM second; DROP TABLE second;";
    change.sql(below).await?;
    // Copying the sending also copied the first pull request's link. That would give
    // the same entry two different changes and commits.
    change
        .rests_as(Merging::Unreviewed, "both linked to one entry")
        .await?;
    change.sql("UPDATE sendings SET artifact=NULL").await?;
    Ok(change)
}

async fn says_merged(change: &Change, result: &str, reached: bool) -> Result<()> {
    let newest = change.desk.plan(&change.task).await?.words;
    let says = orchard_store::Says {
        result: Some(result),
        flag: None,
        newest: newest.iter().map(|word| word.at).max().unwrap_or(0),
        point: orchard_core::point::Point::Merged,
        reached,
        note: "",
    };
    done(
        change
            .desk
            .store
            .say(tap(), &change.task, says)
            .await?
            .expect("theirs"),
    );
    Ok(())
}

async fn on_top() -> Result<Change> {
    let change = stack().await?;
    change
        .sql(
            "UPDATE lines SET stands_on=task||'-2' WHERE number=1;
        UPDATE sendings SET stands_on='below' WHERE id='s-1'",
        )
        .await?;
    change.rests_as(Merging::OnOpen, "open").await?;
    Ok(change)
}

/// A look at the branch can come between two looks at the pull request. Even the owner's
/// word that it is merged says nothing about which commit was there.
#[tokio::test]
async fn a_right_waits_to_hear_which_head_was_merged() -> Result<()> {
    for owner in [false, true] {
        let change = on_top().await?;
        let result: String = sqlx::query_scalar("SELECT result FROM sendings WHERE id='s-2'")
            .fetch_one(&change.desk.raw)
            .await?;
        if owner {
            says_merged(&change, &result, true).await?;
            change
                .rests_as(Merging::OnAnother, "only the owner's word")
                .await?;
        } else {
            change
                .desk
                .store
                .report(repository(&change.task, &result, true))
                .await?;
            let view = change.desk.store.task("home", &change.task).await?.unwrap();
            assert!(view.lines[1].is_merged, "the work is in the branch");
            assert!(view.lines[1].merge_settled, "the work counts for order");
            change
                .rests_as(Merging::OnAnother, "only the branch")
                .await?;
        }
        change
            .sql("UPDATE sendings SET stood='merged' WHERE id='s-2'")
            .await?;
        change.tries_merge(By::Rule, Merging::Free).await?;
    }
    Ok(())
}

#[tokio::test]
async fn a_later_design_counts_even_if_the_upper_change_was_sent_alone() -> Result<()> {
    let change = stack().await?;
    change
        .sql("UPDATE lines SET stands_on=task||'-2' WHERE number=1")
        .await?;
    change
        .rests_as(Merging::OnOpen, "the new dependency")
        .await?;
    change
        .sql("UPDATE sendings SET stood='merged',as_sent=0 WHERE id='s-2'")
        .await?;
    change.rests_as(Merging::OnAnother, "another head").await?;
    change
        .sql("UPDATE sendings SET joined='the new base' WHERE id='s-1'")
        .await?;
    change
        .rests_as(
            Merging::OnAnother,
            "bringing in main grants no right over a foreign head",
        )
        .await?;
    done(change.taps(MERGE).await?);
    Ok(())
}

#[tokio::test]
async fn opening_the_work_again_does_not_undo_the_merge_below() -> Result<()> {
    let change = on_top().await?;
    change
        .sql("UPDATE sendings SET stood='merged',as_sent=0 WHERE id='s-2'")
        .await?;
    for reopened in [false, true] {
        if reopened {
            change
                .sql(
                    "UPDATE results SET decision='sent_back',note='Again'
                WHERE id=(SELECT result FROM sendings WHERE id='s-2')",
                )
                .await?;
        }
        let view = change.desk.store.task("home", &change.task).await?.unwrap();
        let below = &view.lines[1];
        assert!(below.merge_settled);
        assert_eq!(below.is_merged, !reopened);
        assert_eq!(below.result.is_none(), reopened);
        assert_eq!(view.summary.plan.changes[1].needs_settling, !reopened);
        change.rests_as(Merging::OnAnother, "another head").await?;
    }
    done(change.taps(MERGE).await?);
    Ok(())
}

async fn three() -> Result<Change> {
    let change = on_top().await?;
    change.sql("INSERT INTO lines(space,id,task,number) SELECT space,task||'-3',task,3 FROM lines WHERE number=1;
        INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,review,part_of,line)
        SELECT space,id||'-3',project,task,position+6,name,purpose,proof,read_only,skills,review,part_of,task||'-3'
            FROM phases WHERE line=task||'-1'").await?;
    for position in 6..9 {
        change.desk.accept(&change.task, position).await?;
    }
    change.sql("CREATE TEMP TABLE third AS SELECT * FROM sendings WHERE id='s-2';
        UPDATE third SET id='s-3', number=9, branch='orchard/z', commit_id='lowest', line=task||'-3', artifact=NULL,
            result=(SELECT t.result FROM task_results t WHERE t.line=task||'-3');
        INSERT INTO sendings SELECT * FROM third; DROP TABLE third;
        UPDATE lines SET stands_on=task||'-3' WHERE number=2;
        UPDATE sendings SET stands_on='lowest' WHERE id='s-2';
        UPDATE sendings SET stood='merged', as_sent=0 WHERE id='s-3'").await?;
    change
        .rests_as(Merging::OnOpen, "the middle one is open")
        .await?;
    Ok(change)
}

#[tokio::test]
async fn only_the_change_being_merged_can_be_out_of_the_design() -> Result<()> {
    let change = on_top().await?;
    change
        .sql(
            "UPDATE lines SET out_by=1 WHERE number=2;
        UPDATE sendings SET stood='merged' WHERE id='s-2'",
        )
        .await?;
    change.tries_merge(By::Rule, Merging::Free).await
}

#[tokio::test]
async fn a_merge_in_the_middle_settles_the_order_but_gives_no_right() -> Result<()> {
    let change = three().await?;
    change
        .sql(
            "UPDATE sendings SET stood='open',as_sent=1 WHERE id='s-3';
        UPDATE sendings SET stood='merged' WHERE id='s-2'",
        )
        .await?;
    change
        .rests_as(Merging::OnAnother, "only the middle one was merged")
        .await?;
    done(change.taps(MERGE).await?);
    Ok(())
}

/// The page and the action see the same lower change before, during and after the work.
#[tokio::test]
async fn what_the_change_above_can_do_at_each_step() -> Result<()> {
    use orchard_core::phase::{Blocker, Status};

    let open = Merging::OnOpen;
    let another = Merging::OnAnother;
    let free = Merging::Free;
    for (lower, waits_for, right) in [
        ("open", None, open),
        ("as sent", Some(Blocker::MergeUnconfirmed), free),
        ("by hand without a pull request", None, another),
        ("another head", None, another),
        ("reopened", Some(Blocker::ChangeBelow), another),
        ("left out", None, free),
    ] {
        for upper in ["not begun", "working", "accepted before the merge"] {
            let change = Change::open().await?;
            let result = change.sent("below").await?;
            let (desk, task) = (&change.desk, &change.task);
            desk.another_change(task).await?;
            change
                .sql(
                    "UPDATE sendings SET number=8,artifact=NULL,branch='below';
                UPDATE lines SET title='The data' WHERE number=1;
                UPDATE lines SET stands_on=task||'-1' WHERE number=2",
                )
                .await?;
            let by_hand = lower == "by hand without a pull request";
            if by_hand {
                change.sql("UPDATE sendings SET commit_id=files").await?;
            }
            let working = if upper == "not begun" {
                None
            } else {
                let base = if by_hand { "base" } else { "below" };
                let started = done(desk.start_from(task, 3, base).await?);
                if upper == "working" {
                    Some(started)
                } else {
                    desk.finish(&started).await?;
                    desk.accept(task, 4).await?;
                    desk.accept(task, 5).await?;
                    change.sql("CREATE TEMP TABLE top AS SELECT * FROM sendings;
                        UPDATE top SET id='s-2',number=7,branch='page',commit_id='one',stands_on='below',
                            line=task||'-2',result=(SELECT result FROM task_results WHERE line=task||'-2');
                        INSERT INTO sendings SELECT * FROM top; DROP TABLE top").await?;
                    None
                }
            };
            if lower != "open" {
                change
                    .sql("UPDATE sendings SET stood='merged' WHERE number=8")
                    .await?;
            }
            match lower {
                "by hand without a pull request" => {
                    change
                        .sql(
                            "DELETE FROM sendings WHERE number=8;
                         UPDATE sendings SET stands_on=NULL WHERE number=7",
                        )
                        .await?;
                    desk.store.report(repository(task, &result, true)).await?;
                }
                "another head" => {
                    change
                        .sql("UPDATE sendings SET as_sent=0 WHERE number=8")
                        .await?;
                    desk.store.report(repository(task, &result, false)).await?;
                }
                "reopened" => {
                    change
                        .sql(
                            "UPDATE results SET decision='sent_back',note='Again'
                    WHERE id=(SELECT result FROM sendings WHERE number=8)",
                        )
                        .await?
                }
                "left out" => {
                    change
                        .sql(
                            "UPDATE lines SET out_by=1 WHERE number=1;
                    UPDATE lines SET stands_on=NULL WHERE number=2",
                        )
                        .await?
                }
                _ => {}
            }
            let view = desk.store.task("home", task).await?.unwrap();
            let below = &view.lines[0];
            assert_eq!(below.merge_settled, lower != "open", "{lower}, {upper}");
            assert_eq!(
                below.is_merged,
                !matches!(lower, "open" | "reopened"),
                "{lower}, {upper}"
            );
            let first = if lower == "left out" { 0 } else { 3 };
            let page = view.summary.phases[first].status;
            if upper == "not begun" {
                let base = if lower == "open" { "below" } else { "base" };
                let tap = desk.start_from(task, first, base).await?;
                if let Some(reason) = waits_for {
                    assert_eq!(page, Status::Blocked(reason), "{lower}");
                    refused(tap, Refusal::PhaseBlocked(reason));
                } else {
                    assert_eq!(page, Status::Ready, "{lower}");
                    assert_eq!(done(tap).files, base, "{lower}");
                }
            } else if let Some(started) = working {
                assert_eq!(page, Status::Working, "{lower}");
                desk.finish(&started).await?;
                assert_eq!(
                    desk.phases(task).await?[first + 1].1,
                    Status::Ready,
                    "{lower}"
                );
            } else {
                assert_eq!(page, Status::Done, "{lower}");
                if right == free {
                    assert!(change.plan().await?.is_some(), "{lower}");
                } else {
                    change.rests_as(right, lower).await?;
                }
                change.tries_merge(By::Owner, right).await?;
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_branch_merge_counts_for_one_change_and_allows_a_tap_above_it() -> Result<()> {
    let single = Change::open().await?;
    let result = single.sent("one").await?;
    single
        .desk
        .store
        .report(repository(&single.task, &result, true))
        .await?;
    let view = single.desk.store.task("home", &single.task).await?.unwrap();
    assert!(view.lines[0].is_merged && view.summary.plan.changes[0].is_merged);

    let change = on_top().await?;
    let result: String = sqlx::query_scalar("SELECT result FROM sendings WHERE number=8")
        .fetch_one(&change.desk.raw)
        .await?;
    change
        .desk
        .store
        .report(repository(&change.task, &result, true))
        .await?;
    change
        .rests_as(Merging::OnAnother, "GitHub has not confirmed the head")
        .await?;
    done(change.taps(MERGE).await?);
    Ok(())
}

async fn tap_below(change: &mut Change, number: i64, commit: &str) -> Result<String> {
    let link = &format!("https://github.com/tide/timer/pull/{number}");
    let id = change.letter(commit, link).await?;
    let top = std::mem::replace(&mut change.id, id);
    let mut look = good(commit);
    look.link = Some(link.into());
    change.reads(&look).await?;
    let action = done(change.taps(MERGE).await?);
    change.recorded_merge(&action).await?;
    change.id = top;
    Ok(action)
}

async fn finish_tap(change: &Change, action: &str) -> Result<()> {
    change
        .desk
        .store
        .end_action(
            "home",
            action,
            ActionEnd {
                state: ActionState::Did,
                says: "Merged.",
                version: None,
                entry: None,
                made: None,
            },
            9,
        )
        .await?;
    Ok(())
}

/// A merge outside Orchard, an unfinished tap and a right all leave the lower changes to check.
#[tokio::test]
async fn only_the_owners_own_merge_settles_everything_below_it() -> Result<()> {
    let mut change = three().await?;
    let middle = "UPDATE sendings SET stood='merged' WHERE id='s-2'";
    change.sql(middle).await?;
    change
        .rests_as(Merging::OnAnother, "another head two below")
        .await?;
    change
        .sql("UPDATE sendings SET stood='open' WHERE id='s-2'")
        .await?;

    let action = tap_below(&mut change, 8, "below").await?;
    change.sql(middle).await?;
    change
        .rests_as(Merging::OnAnother, "the tap has not finished")
        .await?;
    finish_tap(&change, &action).await?;
    assert!(
        change.plan().await?.is_some(),
        "the owner merged the middle one"
    );
    change
        .sql("UPDATE artifact_actions SET rule='By itself' WHERE state='did'")
        .await?;
    change
        .rests_as(Merging::OnAnother, "the right was used")
        .await?;

    // The same three changes, this time with the owner's tap below the foreign merge.
    let mut change = three().await?;
    change
        .sql("UPDATE sendings SET stood='open',as_sent=1 WHERE id='s-3'")
        .await?;
    let action = tap_below(&mut change, 9, "lowest").await?;
    finish_tap(&change, &action).await?;
    change
        .sql("UPDATE sendings SET stood='merged',as_sent=id='s-3' WHERE id IN ('s-2','s-3')")
        .await?;
    change
        .rests_as(Merging::OnAnother, "another head above the tap")
        .await?;
    change.sql("UPDATE sendings SET as_sent=1").await?;
    change.tries_merge(By::Rule, Merging::Free).await
}

/// Both the pull request and what it was built on must be what was accepted. A squash
/// can put a different commit in the base without changing what was merged.
#[tokio::test]
async fn only_the_lower_commit_that_was_accepted_frees_a_rule_or_a_bot() -> Result<()> {
    for (as_sent, contained, word, expected) in [
        (true, true, None, Merging::Free),
        (true, false, None, Merging::Free),
        (false, true, None, Merging::OnAnother),
        (false, false, None, Merging::OnAnother),
        (false, false, Some(true), Merging::OnAnother),
        (false, false, Some(false), Merging::OnOpen),
    ] {
        for by in [By::Rule, By::Bot, By::Owner] {
            let change = on_top().await?;
            let result: String = sqlx::query_scalar(
                "UPDATE sendings SET stood='merged',as_sent=?,merged_as=? WHERE id='s-2' RETURNING result"
            ).bind(as_sent).bind(contained.then_some("merge")).fetch_one(&change.desk.raw).await?;
            change
                .desk
                .store
                .report(repository(&change.task, &result, contained))
                .await?;
            if let Some(reached) = word {
                says_merged(&change, &result, reached).await?;
            }
            change.tries_merge(by, expected).await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_new_dependency_stops_a_prepared_merge_and_one_waiting_to_go_out() -> Result<()> {
    for at in ["prepared", "reserved", "tapped"] {
        let change = stack().await?;
        let store = &change.desk.store;
        let plan = change.plan().await?.unwrap();
        let id = match at {
            "reserved" => Some(store.send_prepared("home", &plan, 9).await?.unwrap()),
            "tapped" => Some(done(change.taps_as(MERGE, &outside::request()).await?)),
            _ => None,
        };
        change
            .sql("UPDATE lines SET stands_on=task||'-2' WHERE number=1")
            .await?;
        let why = if let Some(id) = id {
            let op = store.action("home", &id).await?.unwrap().operation.unwrap();
            let prepared = (at == "reserved").then_some(&plan);
            store
                .may_still_merge("home", &id, &op, &change.kind, prepared)
                .await?
                .unwrap_err()
        } else {
            store.send_prepared("home", &plan, 9).await?.unwrap_err()
        };
        assert_eq!(why, Merging::ON_OPEN, "{at}");
        assert!(change.plan().await?.is_none());
        change
            .sql("UPDATE lines SET stands_on=NULL WHERE number=1")
            .await?;
        assert!(change.plan().await?.is_some(), "{at}");
    }
    Ok(())
}

#[tokio::test]
async fn releasing_a_hold_promises_no_merge_that_the_change_cannot_make() -> Result<()> {
    use orchard_core::merging::Place;
    for (state, unanswered, expected) in [
        ("open", false, Place::OnOpen),
        ("open", true, Place::OnOpen),
        ("another", false, Place::OnAnother),
        ("another", true, Place::OnAnother),
        ("out", false, Place::Out),
        ("out", true, Place::Out),
        ("accepted", false, Place::Free),
        ("accepted", true, Place::Free),
    ] {
        let change = on_top().await?;
        if state != "open" {
            change
                .sql("UPDATE sendings SET stood='merged' WHERE id='s-2'")
                .await?;
        }
        if state == "another" {
            change
                .sql("UPDATE sendings SET as_sent=0 WHERE id='s-2'")
                .await?;
        }
        if state == "out" {
            change
                .sql("UPDATE lines SET out_by=1 WHERE number=1")
                .await?;
        }
        let case = format!("{state}, unanswered push {unanswered}");
        let store = &change.desk.store;
        if unanswered {
            change
                .sql(
                    "UPDATE sendings SET state='half', onto=number, number=NULL, stood=NULL,
                    request_there='maybe', unsure_since=1, let_be=1 WHERE id='s-1'",
                )
                .await?;
            let there = store.artifact("home", &change.id).await?.unwrap().artifact;
            let result: String = sqlx::query_scalar("SELECT result FROM sendings WHERE id='s-1'")
                .fetch_one(&change.desk.raw)
                .await?;
            for accepting in [None, Some(result.as_str())] {
                let after = store
                    .merge_after_lower("home", &there, &change.kind, accepting)
                    .await?;
                assert_eq!(
                    after,
                    (expected == Place::OnOpen).then(|| (Merging::Sending, "The data".into())),
                    "{case}, accepting {accepting:?}"
                );
            }
        }
        change.hold().await?;
        let view = store
            .merge_view("home", &change.id, ("orchard/pull-request", &change.kind))
            .await?;
        assert_eq!(view.place, expected, "{case}");
        assert_eq!(view.place.stops_tap(), state == "open", "{case}");
        let rules = store
            .rules_here("home", &change.id, &change.kind, 10)
            .await?;
        assert_eq!(
            rules.iter().any(|one| one.merges_by_itself),
            expected == Place::Free,
            "{case}"
        );
        assert_eq!(
            rules.iter().any(|one| one.merges_after_lower),
            expected == Place::OnOpen,
            "{case}"
        );
    }
    Ok(())
}

/// Its work would bring that of the other one along. And once that is merged as something else than this one
/// was built on, nobody checked or reviewed both together.
#[tokio::test]
async fn what_stands_on_another_change_merges_after_it_and_as_it_was_built() -> Result<()> {
    let change = stack().await?;
    assert!(change.plan().await?.is_some(), "it stands on none");
    let on_it = "UPDATE lines SET stands_on=task||'-2' WHERE number=1;
        UPDATE sendings SET stands_on='below' WHERE id='s-1'";
    change.sql(on_it).await?;

    // Neither a rule nor the owner's own tap, as long as the one below is open.
    let open = || Refusal::BelowNotMerged("The data".into());
    change.rests_as(Merging::OnOpen, "open").await?;
    refused(change.taps(MERGE).await?, open());
    let linked = format!(
        "UPDATE sendings SET artifact='{}' WHERE id='s-1'",
        change.id
    );
    change.sql(&linked).await?;
    change.rests_as(Merging::OnOpen, "linked").await?;
    refused(change.taps(MERGE).await?, open());
    // A later design can take out the dependency. Its work still went into this commit.
    change
        .sql("UPDATE lines SET stands_on=NULL WHERE number=1")
        .await?;
    change
        .rests_as(Merging::OnOpen, "the same work is still there")
        .await?;
    refused(change.taps(MERGE).await?, open());
    change.sql(on_it).await?;
    // Also not with a commit that somebody else put on top.
    change.reads(&good("two")).await?;
    change.rests_as(Merging::OnOpen, "another commit").await?;
    refused(change.taps(MERGE).await?, open());
    change.reads(&good("one")).await?;

    let merged = "UPDATE sendings SET stood='merged' WHERE id='s-2'";
    change.sql(merged).await?;
    assert!(change.plan().await?.is_some(), "merged as it was built on");
    // What went in is not what this one was built on, or was sent once more since.
    let files = async |files: &str| {
        let sql = format!(
            "UPDATE results SET files={files} WHERE id=(SELECT result FROM sendings WHERE id='s-2')"
        );
        change.sql(&sql).await
    };
    files("'other'").await?;
    change.rests_as(Merging::OnAnother, "other files").await?;
    files("(SELECT files FROM sendings WHERE id='s-2')").await?;
    let on = async |commit: &str| {
        let sql = format!("UPDATE sendings SET stands_on={commit} WHERE id='s-1'");
        change.sql(&sql).await
    };
    on("'an earlier one'").await?;
    change
        .rests_as(Merging::OnAnother, "another commit")
        .await?;
    // It could have been sent before the design put it on the other one.
    on("NULL").await?;
    change
        .rests_as(
            Merging::OnAnother,
            "no evidence that both were seen together",
        )
        .await?;
    // A fresh base that contains the merge records its head too.
    change
        .sql("UPDATE sendings SET parent='main',stands_on='below' WHERE id='s-1'")
        .await?;
    assert!(change.plan().await?.is_some(), "built on the project");

    // Of a change that the design does not name any more only the owner can merge something.
    change
        .sql("UPDATE lines SET out_by=1 WHERE number=1")
        .await?;
    assert_eq!(change.by_rule().await?, Allowed::No(NotNow::TaskIsOver));
    // Even before the link is known, the commit identifies the removed change.
    change
        .sql("UPDATE sendings SET artifact=NULL, number=9 WHERE id='s-1'")
        .await?;
    change.rests_as(Merging::Out, "taken out").await?;
    done(change.taps(MERGE).await?);
    Ok(())
}

/// Its source has no checks, so those of Orchard count. If it has some, they do not replace them.
#[tokio::test]
async fn checks_of_orchard_replace_none_that_failed_elsewhere() -> Result<()> {
    let change = Change::open().await?;
    change.sent("one").await?;
    change
        .sql(
            "UPDATE projects SET checks='[[\"test\",[\"true\"]]]';
        INSERT INTO checks(space,project,files,name,state)
            SELECT DISTINCT r.space,p.id,r.files,'test','pass' FROM results r, projects p",
        )
        .await?;
    let red = but(good("one"), "green", Some(Value::YesNo(false)));
    change.reads(&red).await?;
    change.rests_as(Merging::Unchecked, "red there").await?;
    let none = but(red, "checks", Some(Value::Text("none".into())));
    change.reads(&none).await?;
    goes(change.by_rule().await?);
    Ok(())
}

/// The program of an artifact type proposes a merge once the work is accepted. While somebody holds it, Home stays
/// quiet about that.
#[tokio::test]
async fn what_a_kind_proposes_waits_as_long_as_the_hold() -> Result<()> {
    let change = Change::open().await?;
    let store = &change.desk.store;
    let moment = store.moments("home", i64::MAX).await?.remove(0);
    let proposes = [KindProposes {
        action: MERGE.into(),
        input: Values::new(),
        words: words(),
        why: "It is accepted.".into(),
    }];
    let kept = store.keep_proposals("home", &moment, &proposes, &change.kind, 5);
    kept.await?;
    assert_eq!(change.at_home().await?, 1);
    let number = change.hold().await?;
    assert_eq!(change.at_home().await?, 0);
    done(change.ends(number).await?);
    change.reads(&good("one")).await?;
    assert_eq!(change.at_home().await?, 1);

    // Orchard did not write down what an older one does. Its artifact type tells with the next look.
    change.hold().await?;
    for (action, input, there) in [
        (MERGE, "{}", 0),
        ("comment", "{\"text\":\"/Merge\"}", 0),
        ("comment", "{\"text\":\"bors r+\"}", 0),
        ("comment", "{\"text\":\"Thanks\"}", 1),
        (
            "comment",
            "{\"text\":\"See https://example.org/merge-guide\"}",
            1,
        ),
    ] {
        let older = "UPDATE artifact_actions SET does=NULL, action=?, input=?";
        let older = sqlx::query(older).bind(action).bind(input);
        older.execute(&change.desk.raw).await?;
        assert_eq!(change.at_home().await?, 1, "nobody knows yet");
        change.reads(&good("one")).await?;
        assert_eq!(change.at_home().await?, there, "{action} {input}");
    }
    Ok(())
}

/// The data of the version before had no hold. Everything in it stays as it was, and a hold works there.
fn before_merge_holds() -> String {
    let before = "DROP TRIGGER draft_yes_sent_back; DROP TRIGGER draft_yes_brought_back;
        DROP VIEW link_phases; DROP VIEW linked_changes; DROP VIEW linked_steps;
        DROP VIEW changes_of_artifacts; DROP VIEW artifacts_of_tasks;
        CREATE VIEW artifacts_of_tasks AS SELECT space, task, artifact FROM linked_or_sent
            UNION SELECT t.space, t.task, b.id FROM linked_or_sent t
            JOIN artifacts a ON a.space = t.space AND a.id = t.artifact AND a.link IS NOT NULL
            JOIN artifacts b ON b.space = a.space AND lower(b.link) = lower(a.link);
        ";
    format!("{before} {}", before_holds::BEFORE_HOLDS.join("; "))
}

#[tokio::test]
async fn data_from_before_takes_a_hold() -> Result<()> {
    let mut change = Change::open().await?;
    let space = NeedsAt::Space;
    let kept = change
        .desk
        .store
        .always_needs_person(tap(), space, Action::Merge);
    let kept = done(kept.await?);
    let (_, card) = change.card(&change.task).await?;
    let second = change.letter("8", ADDRESS).await?;
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&change.desk.raw)
        .await?;
    let made = "SELECT name, sql FROM sqlite_master WHERE type IN ('view','trigger','index') ORDER BY name";
    let new: Vec<(String, Option<String>)> =
        sqlx::query_as(made).fetch_all(&change.desk.raw).await?;
    let before = before_merge_holds();
    change
        .sql(&format!("{before}; PRAGMA user_version = {}", version - 1))
        .await?;
    change.desk.restart().await?;
    let now: Vec<(String, Option<String>)> =
        sqlx::query_as(made).fetch_all(&change.desk.raw).await?;
    assert_eq!(now, new, "they are made like new ones");
    // The setting of the space is in no way of a hold, and the other way round.
    let number = change.hold().await?;
    assert_ne!(number, kept);
    // A hold counts for every card at the same address.
    let by = change.held_at(&card).await?;
    assert_eq!(by.as_ref(), Some(&change.id));
    assert_eq!(change.held_at(&second).await?, Some(change.id.clone()));
    let last = "SELECT project FROM changes ORDER BY seq DESC LIMIT 1";
    let last: String = sqlx::query_scalar(last).fetch_one(&change.desk.raw).await?;
    assert_eq!(last, change.id, "its page hears of it");
    change.at(&second, ADDRESS, good("one")).await?;
    change.card_reads(&card, good("one")).await?;
    done(
        (change.desk.store)
            .needs_no_person(tap(), space, kept, (&[], &[]))
            .await?,
    );
    change.rests_as(Merging::Held, "a hold").await?;
    // And what only the card sees holds each of the two.
    change.card_reads(&card, held("one")).await?;
    let by = change.held_at(&second).await?;
    assert_eq!(by.as_ref(), Some(&change.id));
    change.card_reads(&card, good("one")).await?;
    done(change.ends(number).await?);
    change.reads(&good("one")).await?;
    goes(change.by_rule().await?);
    assert_eq!(change.at_home().await?, 0);
    Ok(())
}

/// Even when the reply was lost, and the page no longer lists that action, a hold cannot promise safety.
#[tokio::test]
async fn an_earlier_merge_can_still_go_through_outside_orchard() -> Result<()> {
    let change = Change::open().await?;
    let id = done(change.taps(MERGE).await?);
    change.hold().await?;
    change.recorded_merge(&id).await?;
    change
        .sql("UPDATE artifact_actions SET state='unsure'")
        .await?;
    change.sql("WITH RECURSIVE more(i) AS (VALUES (1) UNION ALL SELECT i+1 FROM more WHERE i<51)
        INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,at)
        SELECT space,'more-'||i,artifact,'remark',input,version,digest,words,'declined',by,at+i
        FROM artifact_actions,more WHERE state='unsure'").await?;
    let store = &change.desk.store;
    // Open questions now survive the history limit. In older data another tap
    // could settle the question, without cancelling what was sent outside.
    let waiting = store.artifact("home", &change.id).await?.unwrap();
    assert!(waiting.actions.iter().any(|one| one.action == MERGE));
    change
        .sql("UPDATE artifact_actions SET settled_by='another-tap' WHERE state='unsure'")
        .await?;
    let page = store.artifact("home", &change.id).await?.unwrap();
    assert!(page.actions.iter().all(|one| one.action != MERGE));
    let under_way = || store.merge_under_way("home", &change.id, ("letter", &change.kind));
    assert!(under_way().await?);
    let (_, card) = change.card(&change.task).await?;
    let missing = OfKind::default();
    assert!(
        store
            .merge_under_way("home", &card, ("card", &missing))
            .await?
    );
    change
        .sql("UPDATE artifact_actions SET state='did_not' WHERE state='unsure'")
        .await?;
    assert!(!under_way().await?);
    Ok(())
}

#[tokio::test]
async fn a_hold_after_the_tap_but_before_the_action_ends_the_tap() -> Result<()> {
    for at_card in [false, true] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let (_, card) = change.card(&change.task).await?;
        change.card_reads(&card, good("one")).await?;
        let there = if at_card { &card } else { &change.id };
        let before = store.artifact("home", &change.id).await?.unwrap().artifact;
        let number = done(store.hold_merge(tap(), there).await?);
        done(store.end_hold(tap(), there, number).await?);
        change.reads(&good("one")).await?;
        refused(
            change
                .taps_from(MERGE, &outside::request(), before.reading)
                .await?,
            Refusal::Outdated,
        );
        done(change.taps(MERGE).await?);
    }
    Ok(())
}

#[tokio::test]
async fn a_hold_after_an_update_counts_only_the_current_address() -> Result<()> {
    let mut change = Change::open().await?;
    let (_, card) = change.card(&change.task).await?;
    change.at(&change.id, MOVED, good("one")).await?;
    let old: String = sqlx::query_scalar("SELECT addresses FROM artifacts WHERE id=?")
        .bind(&change.id)
        .fetch_one(&change.desk.raw)
        .await?;
    assert!(old.contains(ADDRESS), "{old}");
    change.sql(&before_merge_holds()).await?;
    change.desk.restart().await?;
    done(change.desk.store.hold_merge(tap(), &card).await?);
    assert_eq!(change.held_at(&change.id).await?, None);
    done(change.taps(MERGE).await?);
    Ok(())
}

#[tokio::test]
async fn a_hold_never_keeps_the_words_of_a_version_after_deletion() -> Result<()> {
    let mut change = Change::open().await?;
    let version = "deleted private-customer-name";
    change.reads(&good(version)).await?;
    let number = change.hold().await?;
    done(change.ends(number).await?);
    change.begins_anew().await?;
    assert_eq!(change.left().await?, 0);
    change.id = change.letter("7", ADDRESS).await?;
    for commit in ["two", "three", version] {
        change.reads(&good(commit)).await?;
    }
    goes(change.by_rule().await?);
    Ok(())
}

#[tokio::test]
async fn the_last_check_saw_a_different_commit_held() -> Result<()> {
    let change = Change::open().await?;
    change
        .desk
        .store
        .observe_merge("home", &change.id, orchard_store::Observation::Held(None))
        .await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    for commit in ["two", "three", "between"] {
        change.reads(&good(commit)).await?;
    }
    goes(change.by_rule().await?);
    Ok(())
}

#[tokio::test]
async fn a_card_moving_after_a_hold_leaves_the_other_pull_requests_yes_alone() -> Result<()> {
    let change = Change::open().await?;
    let store = &change.desk.store;
    let card = change
        .linked(("card", "card-7"), &change.task, MOVED)
        .await?;
    change.at(&card, MOVED, good("other")).await?;
    let before = store.artifact("home", &change.id).await?.unwrap().artifact;
    sqlx::query(
        "INSERT INTO draft_yeses(space,artifact,version,again,by,who,names,at)
        VALUES('home',?,'one',0,'Pat','Pat','[]',1)",
    )
    .bind(&change.id)
    .execute(&change.desk.raw)
    .await?;
    let number = done(store.hold_merge(tap(), &card).await?);
    done(store.end_hold(tap(), &card, number).await?);
    change.at(&card, ADDRESS, good("other")).await?;
    let ended: Option<String> =
        sqlx::query_scalar("SELECT ended FROM draft_yeses WHERE artifact=?")
            .bind(&change.id)
            .fetch_one(&change.desk.raw)
            .await?;
    assert_eq!(ended, None);
    done(
        change
            .taps_from(MERGE, &outside::request(), before.reading)
            .await?,
    );
    Ok(())
}

#[tokio::test]
async fn a_discarded_reading_under_an_orchard_hold_cannot_outlast_it() -> Result<()> {
    for late in [false, true] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let number = change.hold().await?;
        let look = store.begin_look("home", &change.id, 1).await?.unwrap();
        let two = good("two");
        if !late {
            // The answer which makes the Host look again for parts.
            let saw = orchard_store::Observation::Reading(look, &two, change.kind.merge.as_ref());
            store.observe_merge("home", &change.id, saw).await?;
        }
        change.reads(&good("three")).await?;
        if late {
            let label = held("two");
            let saw = orchard_store::Observation::Reading(look, &label, change.kind.merge.as_ref());
            store.observe_merge("home", &change.id, saw).await?;
            let kept = store
                .keep_look(
                    "home",
                    &change.id,
                    look,
                    &change.kind,
                    Seen::Reading(&two),
                    1,
                )
                .await?;
            assert!(matches!(kept, Kept::Late));
        }
        done(change.ends(number).await?);
        for commit in ["three", "four", "two"] {
            change.reads(&good(commit)).await?;
        }
        goes(change.by_rule().await?);
    }
    Ok(())
}

#[tokio::test]
async fn renaming_the_repository_after_a_hold_leaves_the_rule_in_charge() -> Result<()> {
    let change = Change::open().await?;
    let number = change.hold().await?;
    done(change.ends(number).await?);
    change.reads(&good("two")).await?;
    change.at(&change.id, MOVED, good("three")).await?;
    goes(change.by_rule().await?);
    Ok(())
}

#[tokio::test]
async fn linking_an_existing_card_at_a_new_address_waits_for_a_look() -> Result<()> {
    let change = Change::open().await?;
    let other = change.desk.ready("More alarms").await?;
    let mut new = outside::letter("7", &other);
    new.link = Some(MOVED);
    let ids = outside::link(&change.desk.store, "home", new).await?;
    assert_eq!(ids.artifact, change.id);
    let card = change
        .desk
        .store
        .artifact("home", &change.id)
        .await?
        .unwrap()
        .artifact;
    assert_eq!(card.link.as_deref(), Some(MOVED));
    assert!(change.plan().await?.is_none());
    change.at(&change.id, MOVED, held("two")).await?;
    refused(change.taps(MERGE).await?, Refusal::Held);
    Ok(())
}

#[tokio::test]
async fn a_rejected_older_reading_cannot_move_a_card_or_hold_the_new_commit() -> Result<()> {
    let change = Change::open().await?;
    let mut latest = good("two");
    latest.reading.source_at = Some(2);
    change.reads(&latest).await?;
    let mut old = held("one");
    old.link = Some(MOVED.into());
    old.reading.source_at = Some(1);
    change.reads(&old).await?;
    let view = change
        .desk
        .store
        .merge_view("home", &change.id, ("letter", &change.kind))
        .await?;
    assert!(!view.held_at_source);
    assert_eq!(view.link.as_deref(), Some(ADDRESS));
    assert!(view.fields.is_empty(), "the look was refused");
    change.reads(&latest).await?;
    goes(change.by_rule().await?);
    Ok(())
}

#[tokio::test]
async fn a_release_on_a_finished_task_still_gets_its_look_after_a_restart() -> Result<()> {
    let mut change = Change::open().await?;
    change.desk.accept_all(&change.task).await?;
    sqlx::query("UPDATE plans SET done=1 WHERE task=?")
        .bind(&change.task)
        .execute(&change.desk.raw)
        .await?;
    let late = 1_000_000_000_000;
    assert!(change.desk.store.to_look("home", late).await?.is_empty());
    let number = change.hold().await?;
    done(change.ends(number).await?);
    change.desk.restart().await?;
    let due = change.desk.store.to_look("home", late).await?;
    assert!(due.iter().any(|one| one.id == change.id));
    change.reads(&good("one")).await?;
    assert!(change.desk.store.to_look("home", late).await?.is_empty());
    goes(change.by_rule().await?);
    Ok(())
}

mod orders {
    use super::*;
    use orchard_store::{Aim, Linked};

    #[derive(Debug, Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
    enum Event {
        Tap,
        ChecksGood,
        Try,
        Link,
        Remove,
        Confirm,
        Decline,
        Restart,
        ReadLabel,
        DifferentInput,
        HoldAndRelease,
        Hold,
        Release,
    }
    use Event::*;

    const EVENTS: [Event; 9] = [
        Tap, ChecksGood, Try, Link, Remove, Confirm, Decline, Restart, ReadLabel,
    ];

    #[derive(Clone, Default, Debug, Ord, PartialOrd, Eq, PartialEq)]
    struct State {
        green: bool,
        label: bool,
        confirmed: Option<bool>,
        waiting: Option<Event>,
        declined: bool,
        question: Option<(String, String, bool, bool)>,
        holding: Option<i64>,
        // Keep the generations of the readings, holds and questions as well as
        // their visible state. Capture them before restart or the final try.
        remembered: String,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct Answer {
        automatic: bool,
        merges: bool,
        question: Option<String>,
        declined: bool,
        tries: i64,
    }

    impl State {
        fn reading(&self) -> Look {
            let look = if self.label { held("one") } else { good("one") };
            but(look, "green", Some(Value::YesNo(self.green)))
        }
    }

    struct Start {
        change: Change,
        other: String,
        worker: orchard_store::Worker,
    }

    async fn prepare() -> Result<Start> {
        let change = Change::open().await?;
        let desk = &change.desk;
        let store = &desk.store;
        let other = desk.ready("Beside it").await?;
        let scope = done(
            store
                .create_initiative(
                    tap(),
                    &desk.project,
                    Aim {
                        name: "Bells",
                        goal: "Alert on time.",
                        reached_when: "The bells ring.",
                        wanted_by: None,
                    },
                )
                .await?,
        );
        done(store.move_task(tap(), &other, None, Some(&scope)).await?);
        done(
            store
                .always_needs_person(tap(), NeedsAt::Initiative(&scope), Action::Merge)
                .await?,
        );
        let worker = done(desk.start(&other, 0).await?).worker;
        change.reads(&State::default().reading()).await?;
        // The initial position never changes. Every play gets its own copy, including
        // the worker and the second task, before the first event.
        let busy: i64 = sqlx::query_scalar("PRAGMA wal_checkpoint(TRUNCATE)")
            .fetch_one(&desk.raw)
            .await?;
        assert_eq!(busy, 0);
        Ok(Start {
            change,
            other,
            worker,
        })
    }

    async fn play(start: &Start, events: &[Event]) -> Result<(State, Answer)> {
        let change = Change {
            action: start.change.action,
            desk: start.change.desk.copy().await?,
            kind: kind(),
            task: start.change.task.clone(),
            id: start.change.id.clone(),
        };
        let desk = &change.desk;
        let store = &desk.store;
        let mut link = String::new();
        let mut at = State::default();
        for event in events {
            match event {
                Tap if at.holding.is_none()
                    && at.waiting.is_none()
                    && !at.label
                    && !at.declined =>
                {
                    done(change.taps(MERGE).await?);
                    at.waiting = Some(Tap);
                }
                Try if at.waiting.is_none() && at.holding.is_none() => {
                    if matches!(change.by_rule().await?, Allowed::Now { .. }) {
                        at.waiting = Some(Try);
                    }
                }
                ChecksGood => at.green = true,
                ReadLabel => at.label = !at.label,
                Link if at.confirmed.is_none() => {
                    let mut new = outside::letter("7", &start.other);
                    new.link = Some(ADDRESS);
                    let Linked::New(ids) = store.link_for_agent(&start.worker, new, 9).await?
                    else {
                        panic!("link {events:?}")
                    };
                    link = ids.link;
                    at.confirmed = Some(false);
                }
                Remove if at.confirmed == Some(false) => {
                    done(store.unlink(tap(), &link, 1, 10).await?);
                    at.confirmed = None;
                }
                Confirm if at.confirmed == Some(false) => {
                    done(
                        store
                            .change_link(tap(), &link, 1, outside::letter("7", &start.other).about)
                            .await?,
                    );
                    at.confirmed = Some(true);
                }
                Decline => {
                    if let Some(one) = store.asked_by_rules("home", &change.id).await?.first() {
                        done(store.decline_action(tap(), &one.question.0, 10).await?);
                        at.declined = true;
                    }
                }
                DifferentInput => {
                    // The rule now asks with different words. It replaces a question
                    // that came only from this unconfirmed link.
                    let changed=sqlx::query("UPDATE artifact_actions SET input=json_object('text','earlier'),reading=NULL
                        WHERE state='asks' AND only_link").execute(&desk.raw).await?;
                    assert_eq!(changed.rows_affected(), 1);
                    assert!(matches!(change.by_rule().await?, Allowed::No(_)));
                    let link_only: bool = sqlx::query_scalar(
                        "SELECT only_link FROM artifact_actions WHERE state='asks'",
                    )
                    .fetch_one(&desk.raw)
                    .await?;
                    assert!(link_only);
                }
                HoldAndRelease => {
                    let number = change.hold().await?;
                    let questions = store.asked_by_rules("home", &change.id).await?;
                    let questions: Vec<_> = questions.into_iter().map(|one| one.question).collect();
                    store.ask_no_more("home", &questions, 10).await?;
                    done(change.ends(number).await?);
                    at.waiting = None;
                }
                Hold => {
                    at.holding = Some(change.hold().await?);
                    let questions = store.asked_by_rules("home", &change.id).await?;
                    let questions: Vec<_> = questions.into_iter().map(|one| one.question).collect();
                    store.ask_no_more("home", &questions, 10).await?;
                    at.waiting = None;
                }
                Release => {
                    done(change.ends(at.holding.take().unwrap()).await?);
                }
                Restart => {
                    store.cut_off_actions("home", "Interrupted.", 10).await?;
                    at.waiting = None;
                }
                _ => {}
            }
            if matches!(event, ChecksGood | ReadLabel | HoldAndRelease | Release) {
                change.reads(&at.reading()).await?;
                if at.label {
                    at.waiting = None;
                }
            }
            if at.label || at.holding.is_some() {
                let questions = store.asked_by_rules("home", &change.id).await?;
                let questions: Vec<_> = questions.into_iter().map(|one| one.question).collect();
                store.ask_no_more("home", &questions, 10).await?;
            } else if at.green && at.confirmed.is_some() && at.waiting.is_none() {
                assert!(
                    matches!(change.by_rule().await?, Allowed::No(_)),
                    "{events:?}"
                );
            }
        }
        at.question = sqlx::query_as(
            "SELECT state,why,kept,only_link FROM artifact_actions
            WHERE by='rule' AND state IN ('asks','declined','outdated') ORDER BY rowid DESC LIMIT 1",
        )
        .fetch_optional(&desk.raw)
        .await?;
        at.remembered=sqlx::query_scalar(
            "SELECT json_array(reading,looks,kept,merge_after,look_after_hold,hold,queue_seen,
                in_a_row,was_draft,drafted_again,older_held,
                (SELECT json_group_array(json_array(state,by,reading,kept,only_link,merge_send,merge_grounds))
                    FROM artifact_actions),
                (SELECT count(*) FROM needs_person),
                (SELECT count(*) FROM rule_grounds),
                (SELECT count(*) FROM action_requests),
                (SELECT count(*) FROM artifact_links))
            FROM artifacts WHERE id=?").bind(&change.id).fetch_one(&desk.raw).await?;
        // Nothing still waiting received final permission. Give both runs the
        // same opportunity to recover and act on a fresh reading.
        if at.waiting.is_some() {
            store.cut_off_actions("home", "Interrupted.", 11).await?;
            change.reads(&at.reading()).await?;
        }
        let rule = store
            .rules_here("home", &change.id, &change.kind, 12)
            .await?
            .into_iter()
            .find(|one| one.task == change.task)
            .unwrap();
        let mut answer = Answer {
            automatic: rule.merges_by_itself,
            ..Answer::default()
        };
        let operation = outside::request();
        let wanted = ByRule {
            look: change.look().await?,
            what: change.wanted(),
            kind: &change.kind,
            operation: &operation,
            words: &|given, _| Ok((given.clone(), words())),
        };
        if let Allowed::Now { id, .. } = store.begin_by_rule("home", wanted, 12).await? {
            answer.merges = store
                .may_still_merge("home", &id, &operation, &change.kind, None)
                .await?
                .is_ok();
            assert!(answer.merges, "{events:?}");
        }
        answer.question = change.asks().await?.pop().map(|(_, why)| why);
        answer.declined = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM artifact_actions WHERE state='declined')",
        )
        .fetch_one(&desk.raw)
        .await?;
        answer.tries = sqlx::query_scalar("SELECT in_a_row FROM artifacts WHERE id=?")
            .bind(&change.id)
            .fetch_one(&desk.raw)
            .await?;
        assert_eq!(answer.declined, at.declined, "a decline stays: {events:?}");
        assert_eq!(
            answer.merges,
            at.green && !at.label && !at.declined && at.confirmed.is_none(),
            "{events:?}: {answer:?}"
        );
        assert_eq!(answer.tries, i64::from(answer.merges), "{events:?}");
        assert_eq!(
            answer.automatic,
            at.confirmed.is_none() && !at.declined,
            "{events:?}"
        );
        Ok((at, answer))
    }

    // Replay each distinct transition in the real Store. The key includes
    // the outstanding reservation and question, not just what is on the card.
    type Transitions = BTreeMap<(State, Event), (State, Answer)>;

    async fn run(start: &Start, events: &[Event], seen: &mut Transitions) -> Result<Answer> {
        let mut at = State::default();
        if events.is_empty() {
            return Ok(play(start, events).await?.1);
        }
        let mut answer = Answer::default();
        for (i, event) in events.iter().enumerate() {
            use std::collections::btree_map::Entry;
            (at, answer) = match seen.entry((at, *event)) {
                Entry::Occupied(entry) => entry.get().clone(),
                Entry::Vacant(entry) => entry.insert(play(start, &events[..=i]).await?).clone(),
            };
        }
        Ok(answer)
    }

    #[tokio::test]
    async fn a_changed_question_keeps_the_link_that_was_its_only_reason() -> Result<()> {
        play(&prepare().await?, &[ChecksGood, Link, DifferentInput]).await?;
        Ok(())
    }

    /// Random longer orders, with other events between the hold and the release. Each order runs from scratch.
    #[tokio::test]
    async fn two_hundred_longer_orders_without_reusing_a_step() -> Result<()> {
        let start = prepare().await?;
        let mut seed: u64 = 7;
        let mut next = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % most as u64) as usize
        };
        let mut pairs = 0;
        while pairs < 200 {
            let length = 4 + next(4);
            let events: Vec<Event> = (0..length).map(|_| EVENTS[next(9)]).collect();
            let from = next(length + 1);
            let to = from + next(length + 1 - from);
            if events.contains(&Decline) {
                continue;
            }
            let mut held = events.clone();
            held.insert(to, Release);
            held.insert(from, Hold);
            let plain = play(&start, &events).await?.1;
            let after = play(&start, &held).await?.1;
            pairs += 1;
            assert_eq!(after, plain, "{held:?}");
        }
        Ok(())
    }

    // Every order of zero through four events runs in the normal suite, with
    // the hold at every boundary. Split by the first event so the cases can run
    // alongside one another. Keep equivalent first steps in the same cache.
    #[tokio::test]
    async fn a_hold_has_no_memory_after_a_tap() -> Result<()> {
        orders(Some(Tap), None).await
    }

    mod after_checks {
        use super::*;

        #[tokio::test]
        async fn link() -> Result<()> {
            orders(Some(ChecksGood), Some(Link)).await
        }

        #[tokio::test]
        async fn good_checks() -> Result<()> {
            orders(Some(ChecksGood), Some(ChecksGood)).await
        }

        #[tokio::test]
        async fn label() -> Result<()> {
            orders(Some(ChecksGood), Some(ReadLabel)).await
        }

        #[tokio::test]
        async fn tap() -> Result<()> {
            orders(Some(ChecksGood), Some(Tap)).await
        }

        #[tokio::test]
        async fn rule() -> Result<()> {
            orders(Some(ChecksGood), Some(Try)).await
        }

        #[tokio::test]
        async fn other_orders() -> Result<()> {
            orders(Some(ChecksGood), None).await
        }
    }

    mod after_link {
        use super::*;

        #[tokio::test]
        async fn good_checks() -> Result<()> {
            orders(Some(Link), Some(ChecksGood)).await
        }

        #[tokio::test]
        async fn label() -> Result<()> {
            orders(Some(Link), Some(ReadLabel)).await
        }

        #[tokio::test]
        async fn remove() -> Result<()> {
            orders(Some(Link), Some(Remove)).await
        }

        #[tokio::test]
        async fn confirm() -> Result<()> {
            orders(Some(Link), Some(Confirm)).await
        }

        #[tokio::test]
        async fn tap() -> Result<()> {
            orders(Some(Link), Some(Tap)).await
        }

        #[tokio::test]
        async fn other_orders() -> Result<()> {
            orders(Some(Link), None).await
        }
    }

    #[tokio::test]
    async fn a_hold_has_no_memory_after_a_label() -> Result<()> {
        orders(Some(ReadLabel), None).await
    }

    #[tokio::test]
    async fn a_hold_has_no_memory_in_the_other_orders() -> Result<()> {
        orders(None, None).await
    }

    async fn orders(first: Option<Event>, second: Option<Event>) -> Result<()> {
        let start = prepare().await?;
        let mut seen = Transitions::new();
        for length in 0..=4 {
            for mut n in 0..EVENTS.len().pow(length) {
                let events: Vec<_> = (0..length)
                    .map(|_| {
                        let event = EVENTS[n % EVENTS.len()];
                        n /= EVENTS.len();
                        event
                    })
                    .collect();
                let group = events
                    .first()
                    .copied()
                    .filter(|event| matches!(event, Tap | ChecksGood | Link | ReadLabel));
                if group != first {
                    continue;
                }
                // Split the two long branches again. Keep the one-event order
                // and second steps that leave the same state together.
                let next = events.get(1).copied().filter(|event| match first {
                    Some(ChecksGood) => matches!(event, Link | ChecksGood | ReadLabel | Tap | Try),
                    Some(Link) => matches!(event, ChecksGood | ReadLabel | Remove | Confirm | Tap),
                    _ => false,
                });
                if next != second {
                    continue;
                }
                let plain = run(&start, &events, &mut seen).await?;

                for position in 0..=events.len() {
                    let mut held = events.clone();
                    held.insert(position, HoldAndRelease);
                    let after = run(&start, &held, &mut seen).await?;
                    // Cancelling a waiting tap or rule can expose the link question in
                    // time to decline it. Only that actual answer may differ.
                    if after.declined && !plain.declined {
                        assert!(
                            held[..position]
                                .iter()
                                .any(|event| matches!(event, Tap | Try)),
                            "{held:?}"
                        );
                        assert!(held[position + 1..].contains(&Decline), "{held:?}");
                        assert!(plain.question.is_some(), "{held:?}");
                        assert_eq!(
                            after,
                            Answer {
                                declined: true,
                                ..Answer::default()
                            },
                            "{held:?}"
                        );
                        assert_eq!(
                            plain,
                            Answer {
                                question: plain.question.clone(),
                                ..Answer::default()
                            },
                            "{held:?}"
                        );
                    } else {
                        assert_eq!(after, plain, "{held:?}");
                    }
                }
            }
        }
        Ok(())
    }

    /// A merge with final permission is already under way and cannot be called back.
    #[tokio::test]
    async fn a_hold_after_final_permission_leaves_the_merge_running() -> Result<()> {
        let change = Change::open().await?;
        let operation = outside::request();
        let id = done(change.taps_as(MERGE, &operation).await?);
        let store = &change.desk.store;
        assert!(
            store
                .may_still_merge("home", &id, &operation, &change.kind, None)
                .await?
                .is_ok()
        );
        let number = change.hold().await?;
        done(change.ends(number).await?);
        assert_eq!(
            store.action("home", &id).await?.unwrap().state,
            ActionState::Running
        );
        Ok(())
    }
}

/// The owner took the accepted work back after it was sent. Nothing here merges the old commit by itself.
#[tokio::test]
async fn a_new_result_does_not_clear_the_commit_the_owner_took_back() -> Result<()> {
    for superseded in [false, true] {
        let change = Change::open().await?;
        let result = change.sent("one").await?;
        assert!(change.plan().await?.is_some());
        sqlx::query("UPDATE results SET decision='sent_back', note='Please change this.',superseded=? WHERE id=?")
        .bind(superseded).bind(&result).execute(&change.desk.raw).await?;
        assert!(change.plan().await?.is_none());
        let view = change
            .desk
            .store
            .merge_view("home", &change.id, ("letter", &change.kind))
            .await?;
        assert_eq!(view.taken_back, Some(orchard_store::TakenBack::Commit));
        done(change.taps(MERGE).await?);
        change
            .desk
            .store
            .cut_off_actions("home", "Stop", 11)
            .await?;
        change.reads(&good("unknown")).await?;
        assert_eq!(withdrawal(&change).await?, None);
        change.rests_as(Merging::Unreviewed, "not sent").await?;
        done(change.taps(MERGE).await?);
        change
            .desk
            .store
            .cut_off_actions("home", "Stop", 12)
            .await?;
        change.sql("UPDATE sendings SET later='s-2'").await?;
        let second = change.sent_as("s-2", "two").await?;
        assert_ne!(second, result);
        change.sql("UPDATE results SET files='changed' WHERE id=(SELECT result FROM sendings WHERE id='s-2');
                    UPDATE sendings SET files='changed' WHERE id='s-2'").await?;
        change.reads(&good("two")).await?;
        assert_eq!(withdrawal(&change).await?, None);
        assert!(change.plan().await?.is_some());
    }
    Ok(())
}

/// Something at the last permission that passes again and is no hold.
#[tokio::test]
async fn what_passes_at_the_last_permission_leaves_the_rule_free() -> Result<()> {
    for what in [
        "another card cannot be read",
        "a card nobody read",
        "a pause",
        "checks start again",
    ] {
        let change = Change::open().await?;
        let (_, card) = change.card(&change.task).await?;
        change.card_reads(&card, good("one")).await?;
        let plan = change.plan().await?.expect("ready");
        let store = &change.desk.store;
        let id = store.send_prepared("home", &plan, 9).await?.unwrap();
        let operation: String =
            sqlx::query_scalar("SELECT operation FROM artifact_actions WHERE id=?")
                .bind(&id)
                .fetch_one(&change.desk.raw)
                .await?;
        match what {
            "another card cannot be read" => change.cannot_read(&card).await?,
            "a card nobody read" => {
                change.letter("9", ADDRESS).await?;
            }
            "checks start again" => {
                change
                    .reads(&but(good("one"), "green", Some(Value::YesNo(false))))
                    .await?
            }
            _ => {
                change.sql("INSERT INTO pauses(space,project,at,by) SELECT 'home',id,1,'Kim' FROM projects").await?;
            }
        }
        let store = &change.desk.store;
        let may = store
            .may_still_merge("home", &id, &operation, &change.kind, Some(&plan))
            .await?;
        let reason = match what {
            "a pause" => "The project is paused.",
            "checks start again" => "This commit needs to pass its checks.",
            _ => "Orchard could not tell whether somebody holds this merge.",
        };
        assert_eq!(may, Err(reason), "{what}");
        let end = ActionEnd {
            state: ActionState::Refused,
            says: "Not ready.",
            version: None,
            entry: None,
            made: None,
        };
        assert!(!store.end_action("home", &id, end, 9).await?);
        let saved: String = sqlx::query_scalar(
            "SELECT says FROM artifact_actions WHERE id=? AND merge_send='stopped'",
        )
        .bind(&id)
        .fetch_one(&change.desk.raw)
        .await?;
        assert_eq!(saved, reason);
        match what {
            "another card cannot be read" => change.card_reads(&card, good("one")).await?,
            "a card nobody read" => {
                let other: String = sqlx::query_scalar("SELECT id FROM artifacts WHERE theirs='9'")
                    .fetch_one(&change.desk.raw)
                    .await?;
                change.at(&other, ADDRESS, good("one")).await?;
            }
            "checks start again" => {}
            _ => {
                change
                    .sql("UPDATE pauses SET ended_at=2, ended_by='Kim'")
                    .await?
            }
        }
        change.reads(&good("one")).await?;
        goes(change.by_rule().await?);
    }
    Ok(())
}

#[tokio::test]
async fn a_new_sending_of_the_same_commit_needs_a_fresh_reservation() -> Result<()> {
    for reserved in [false, true] {
        let change = Change::open().await?;
        let result = change.sent("one").await?;
        let store = &change.desk.store;
        let old = change.plan().await?.unwrap();
        let id = if reserved {
            Some(store.send_prepared("home", &old, 9).await?.unwrap())
        } else {
            None
        };
        change.sql("UPDATE sendings SET later='s-2'").await?;
        assert_eq!(change.sent_as("s-2", "one").await?, result);
        if let Some(id) = id {
            let op = store.action("home", &id).await?.unwrap().operation.unwrap();
            assert_eq!(
                store
                    .may_still_merge("home", &id, &op, &change.kind, Some(&old))
                    .await?,
                Err(Merging::REPLACED)
            );
        } else {
            assert_eq!(
                store.send_prepared("home", &old, 9).await?,
                Err(Merging::REPLACED)
            );
        }
        goes(change.by_rule().await?);
    }
    Ok(())
}

/// A tap does not need a rule's checks. It still needs the last reading from every card.
#[tokio::test]
async fn the_final_permission_of_a_tap_needs_the_other_card_too() -> Result<()> {
    let change = Change::open().await?;
    let (_, card) = change.card(&change.task).await?;
    change.card_reads(&card, good("one")).await?;
    let operation = outside::request();
    let id = done(change.taps_as(MERGE, &operation).await?);
    change.cannot_read(&card).await?;
    let store = &change.desk.store;
    assert_eq!(
        store
            .may_still_merge("home", &id, &operation, &change.kind, None)
            .await?,
        Err("Orchard could not tell whether somebody holds this merge.")
    );
    change.card_reads(&card, good("one")).await?;
    assert!(change.plan().await?.is_some());
    let operation = outside::request();
    let id = done(change.taps_as(MERGE, &operation).await?);
    change.cannot_read(&card).await?;
    assert!(
        !store
            .send_tapped("home", &id, &operation, &change.kind, 9)
            .await?
    );
    let kept: String =
        sqlx::query_scalar("SELECT says FROM artifact_actions WHERE id=? AND merge_send='stopped'")
            .bind(id)
            .fetch_one(&change.desk.raw)
            .await?;
    assert_eq!(
        kept,
        "Orchard could not tell whether somebody holds this merge."
    );
    Ok(())
}

async fn withdrawal(change: &Change) -> Result<Option<orchard_store::TakenBack>> {
    Ok(change
        .desk
        .store
        .merge_view("home", &change.id, ("letter", &change.kind))
        .await?
        .taken_back)
}

async fn accepted_by(change: &Change, result: &str, role: &str) -> Result<()> {
    sqlx::query(
        "UPDATE result_decisions SET role=?1, permission=iif(?1='owner','own_tap','beforehand'),
        beforehand=iif(?1='checks',1,NULL) WHERE result=?2",
    )
    .bind(role)
    .bind(result)
    .execute(&change.desk.raw)
    .await?;
    Ok(())
}

#[tokio::test]
async fn the_result_of_a_draft_can_change_twice_without_losing_the_first_commit() -> Result<()> {
    let change = Change::open().await?;
    let desk = &change.desk;
    let first = change.sent("one").await?;
    change.sql("UPDATE sendings SET by_design=1").await?;
    desk.take_back(&change.task).await?;
    assert_eq!(
        withdrawal(&change).await?,
        Some(orchard_store::TakenBack::Commit)
    );

    let second = desk.accept_all(&change.task).await?;
    assert_ne!(first, second);
    let current = async || {
        sqlx::query_scalar::<_, String>("SELECT result FROM sendings WHERE id='s-1'")
            .fetch_one(&desk.raw)
            .await
    };
    assert_eq!(current().await?, second);
    accepted_by(&change, &second, "checks").await?;
    assert_eq!(
        withdrawal(&change).await?,
        Some(orchard_store::TakenBack::Commit)
    );
    assert!(change.plan().await?.is_none());
    accepted_by(&change, &second, "owner").await?;
    assert_eq!(withdrawal(&change).await?, None);

    desk.take_back(&change.task).await?;
    let third = desk.accept_all(&change.task).await?;
    assert_eq!(current().await?, third);
    let links: Vec<String> = sqlx::query_scalar(
        "SELECT result FROM sending_results WHERE sending='s-1' AND commit_id='one' ORDER BY rowid",
    )
    .fetch_all(&desk.raw)
    .await?;
    assert_eq!(links, [first, second, third.clone()]);
    accepted_by(&change, &third, "checks").await?;
    assert_eq!(
        withdrawal(&change).await?,
        Some(orchard_store::TakenBack::Commit)
    );
    // The new commit has the very same files. Only its own history counts.
    change
        .sql(
            "UPDATE sendings SET later='s-2';
        INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
            parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,
            branch_there,request_there,artifact,by_design,line)
        SELECT space,'s-2',task,result,kind,host,repository,public,base,branch,
            parent,files,author,title,text,credit,at,sent_by,'two',state,number,stood,
            branch_there,request_there,artifact,by_design,line FROM sendings WHERE id='s-1'",
        )
        .await?;
    assert_eq!(
        withdrawal(&change).await?,
        Some(orchard_store::TakenBack::Commit)
    );
    change.reads(&good("two")).await?;
    assert_eq!(withdrawal(&change).await?, None);
    Ok(())
}

#[tokio::test]
async fn leaving_out_a_step_keeps_the_previous_result_of_the_draft() -> Result<()> {
    let change = Change::open().await?;
    let result = change.sent("one").await?;
    change.sql("UPDATE sendings SET by_design=1").await?;
    change.desk.take_back(&change.task).await?;
    change
        .sql(
            "INSERT INTO left_out(space,id,task,result,publication,at,by)
        SELECT p.space,'left',p.task,r.id,r.publication,1,'Kim' FROM results r
        JOIN phases p ON p.space=r.space AND p.id=r.phase
        WHERE NOT r.superseded AND r.decision='accepted' AND NOT p.designs
        ORDER BY p.position DESC LIMIT 1",
        )
        .await?;
    let new: String = sqlx::query_scalar("SELECT result FROM left_out")
        .fetch_one(&change.desk.raw)
        .await?;
    assert_ne!(new, result);
    let links: Vec<String> = sqlx::query_scalar(
        "SELECT result FROM sending_results WHERE sending='s-1' AND commit_id='one' ORDER BY rowid",
    )
    .fetch_all(&change.desk.raw)
    .await?;
    assert_eq!(links, [result, new]);
    assert_eq!(
        withdrawal(&change).await?,
        Some(orchard_store::TakenBack::Commit)
    );
    Ok(())
}

#[tokio::test]
async fn accepting_the_same_files_of_another_change_leaves_the_withdrawal() -> Result<()> {
    let change = Change::open().await?;
    let result = change.sent("one").await?;
    let (desk, task) = (&change.desk, &change.task);
    desk.take_back(task).await?;
    desk.another_change(task).await?;
    for position in 3..5 {
        desk.accept(task, position).await?;
    }
    let hand = done(desk.start(task, 5).await?);
    desk.store.lease(&hand.worker, order().policy).await?;
    let other = desk.propose(&hand).await?;
    let there = desk
        .store
        .artifact("home", &change.id)
        .await?
        .unwrap()
        .artifact;
    let preview = desk
        .store
        .merge_after_acceptance("home", &there, &change.kind, &other)
        .await?;
    assert_eq!(preview, Merging::TakenBack);
    done(desk.decide(&desk.store, tap(), &other).await?);
    let history: Vec<String> = sqlx::query_scalar("SELECT result FROM sending_results")
        .fetch_all(&desk.raw)
        .await?;
    assert_eq!(history, [result]);
    assert_eq!(
        withdrawal(&change).await?,
        Some(orchard_store::TakenBack::Commit)
    );

    // On older data a draft may have no history. A withdrawal of the other
    // change with those files is still no withdrawal here.
    let change = Change::open().await?;
    change.sent("one").await?;
    let (desk, task) = (&change.desk, &change.task);
    desk.another_change(task).await?;
    for position in 3..6 {
        desk.accept(task, position).await?;
    }
    change.sql("UPDATE sendings SET by_design=1;
        DELETE FROM sending_results;
        UPDATE results SET superseded=1 WHERE phase IN (SELECT id FROM phases WHERE line LIKE '%-2')").await?;
    assert_eq!(withdrawal(&change).await?, None);
    Ok(())
}

#[tokio::test]
async fn an_older_draft_never_invents_the_commit_of_the_work_taken_back() -> Result<()> {
    let mut change = Change::open().await?;
    change.sent("one").await?;
    change.sql("UPDATE sendings SET by_design=1").await?;
    change.desk.take_back(&change.task).await?;
    let second = change.desk.accept_all(&change.task).await?;
    accepted_by(&change, &second, "checks").await?;
    let before = before_merge_holds();
    change
        .sql(&format!(
            "{before}; PRAGMA user_version = {};",
            orchard_store::VERSION - 1
        ))
        .await?;
    change.desk.restart().await?;
    assert_eq!(
        withdrawal(&change).await?,
        Some(orchard_store::TakenBack::OlderDraft)
    );
    assert!(change.plan().await?.is_none());
    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM sending_results")
        .fetch_one(&change.desk.raw)
        .await?;
    assert_eq!(links, 0);
    accepted_by(&change, &second, "owner").await?;
    assert_eq!(withdrawal(&change).await?, None);
    Ok(())
}

#[tokio::test]
async fn a_question_and_the_last_try_belong_to_one_commit() -> Result<()> {
    use orchard_core::artifact::Reason;
    for (state, why) in [
        ("asks", Reason::Question),
        ("outdated", Reason::NoMoreTries),
    ] {
        let change = Change::open().await?;
        let db = &change.desk.raw;
        sqlx::query("INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,task,at,operation,decided_by,reading,rests)
            SELECT 'home','last',id,'merge','{}',version,'files','{}',?,'rule',?,1,'send','rule',reading,'As soon as it can'
            FROM artifacts WHERE id=?")
            .bind(state).bind(&change.task).bind(&change.id).execute(db).await?;
        if why == Reason::NoMoreTries {
            sqlx::query("INSERT INTO merge_failures VALUES ('home',?,'merge','one','last',3,NULL)")
                .bind(&change.id)
                .execute(db)
                .await?;
        }
        let rules = change
            .desk
            .store
            .rules_here("home", &change.id, &change.kind, 9)
            .await?;
        let rule = &rules[0];
        let preview = rule.decision(&change.kind, rule.standing.merging);
        assert_eq!(preview.reasons, [why]);
        assert!(preview.armed());
        assert!(change.plan().await?.is_none());
        change.reads(&good("two")).await?;
        assert!(
            matches!(change.by_rule().await?, Allowed::Now { version, .. } if version == "two")
        );
    }
    Ok(())
}

#[tokio::test]
async fn the_inbox_only_offers_a_merge_while_the_same_change_can_be_merged() -> Result<()> {
    let change = Change::open().await?;
    let db = &change.desk.raw;
    for question in ["proposal", "interrupted", "last try"] {
        sqlx::query("INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,task,at,does,operation,decided_by)
            VALUES ('home','last',?,'merge','{}','one','files','{}',?,'rule',?,1,?,'send','rule')")
            .bind(&change.id)
            .bind(match question { "proposal" => "asks", "interrupted" => "outdated", _ => "asked" })
            .bind(&change.task)
            .bind((question != "interrupted").then_some(r#"["merge"]"#))
            .execute(db).await?;
        if question == "interrupted" {
            sqlx::query("INSERT INTO merge_failures VALUES ('home',?,'merge','one','last',3,NULL)")
                .bind(&change.id)
                .execute(db)
                .await?;
        } else if question == "last try" {
            sqlx::query("INSERT INTO action_requests(space,action,artifact,name,version,later,holds,seen,state,stopped,bound,new_count)
                VALUES ('home','last',?,'merge','one','{}',1,'{}','failed','last_try','{}',0)")
                .bind(&change.id).execute(db).await?;
        }
        assert_eq!(change.at_home().await?, 1, "{question}");
        let cases = [
            "UPDATE artifacts SET fields=json_set(fields,'$.state','closed')",
            "UPDATE artifacts SET fields=json_set(fields,'$.state','merged')",
            "UPDATE artifacts SET hold='yes'",
            "UPDATE artifacts SET version='two'",
            "UPDATE artifacts SET gone=1, why='Gone', why_since=2",
            "INSERT INTO drops(space,task,at,by,note) SELECT space,id,2,'owner','Done' FROM tasks",
            "UPDATE artifact_links SET ended=2",
        ];
        for sql in cases {
            let mut tx = db.begin().await?;
            sqlx::query(sql).execute(&mut *tx).await?;
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM actions_for_owner")
                .fetch_one(&mut *tx)
                .await?;
            assert_eq!(count, 0, "{question} {sql}");
            tx.rollback().await?;
        }
        sqlx::query("DELETE FROM action_requests")
            .execute(db)
            .await?;
        sqlx::query("DELETE FROM artifact_actions WHERE id='last'")
            .execute(db)
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn an_outside_review_never_hides_the_owners_turn_for_work_without_acceptance() -> Result<()> {
    for reason in [Merging::Unaccepted, Merging::Replaced, Merging::Unreviewed] {
        let change = Change::open().await?;
        change.sent("one").await?;
        match reason {
            Merging::Unaccepted => {
                change
                    .sql("UPDATE results SET decision=NULL,decided_at=NULL,decided_by=NULL")
                    .await?
            }
            Merging::Replaced => change.sql("UPDATE sendings SET later='s-2'").await?,
            _ => change.reads(&good("other")).await?,
        }
        let store = &change.desk.store;
        let there = store.artifact("home", &change.id).await?.unwrap().artifact;
        let rules = store
            .rules_here("home", &change.id, &change.kind, 10)
            .await?;
        let rule = rules.iter().find(|r| r.rule.action == MERGE).unwrap();
        assert_eq!(rule.standing.merging, reason);
        assert!(!rule.merges_by_itself);
        assert_eq!(rule.merge_when(&change.kind), None);
        assert!(
            store
                .needs_owner_merge("home", &there, &change.kind, &Values::new(), 10)
                .await?
        );
        done(change.taps(MERGE).await?);
    }
    Ok(())
}

#[tokio::test]
async fn the_merge_question_needs_a_free_tap_and_no_rule_to_do_it() -> Result<()> {
    for automatic in [true, false] {
        for wait in [
            "Orchard",
            "GitHub",
            "review",
            "checks",
            "rest",
            "push",
            "none",
            "no checks",
            "nobody asked for a review",
        ] {
            let change = Change::open().await?;
            let store = &change.desk.store;
            if !automatic {
                change
                    .sql("UPDATE action_rules SET ended_at=2,ended_by='owner'")
                    .await?;
            }
            match wait {
                "Orchard" => {
                    change.hold().await?;
                }
                "GitHub" => change.reads(&held("one")).await?,
                "review" | "nobody asked for a review" => {
                    let look = but(good("one"), "approvals", Some(Value::Number(0.)));
                    let count = if wait == "review" { 1. } else { 0. };
                    change
                        .reads(&but(look, "reviews_awaited", Some(Value::Number(count))))
                        .await?;
                }
                "checks" | "no checks" => {
                    let look = but(good("one"), "green", Some(Value::YesNo(false)));
                    let checks = if wait == "checks" { "waiting" } else { "none" };
                    change
                        .reads(&but(look, "checks", Some(Value::Text(checks.into()))))
                        .await?;
                }
                "rest" => {
                    sqlx::query("INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,task,at,operation,decided_by,merge_send)
                        VALUES ('home','last',?,'merge','{}','one','files',?,'outdated','rule',?,1,'send','rule','stopped')")
                        .bind(&change.id).bind(serde_json::to_string(&words()).unwrap()).bind(&change.task).execute(&change.desk.raw).await?;
                    sqlx::query(
                        "INSERT INTO merge_failures VALUES ('home',?,'merge','one','last',1,100)",
                    )
                    .bind(&change.id)
                    .execute(&change.desk.raw)
                    .await?;
                }
                "push" => {
                    change.sent("one").await?;
                    change
                        .sql(
                            "UPDATE sendings SET state='half',onto=number,number=NULL,stood=NULL,
                        request_there='maybe',unsure_since=2",
                        )
                        .await?;
                }
                _ => {}
            }
            let there = store.artifact("home", &change.id).await?.unwrap().artifact;
            let asks = store
                .needs_owner_merge("home", &there, &change.kind, &Values::new(), 10)
                .await?;
            let rules = store
                .rules_here("home", &change.id, &change.kind, 10)
                .await?;
            assert_eq!(
                rules.iter().any(|r| r.merges_by_itself),
                automatic,
                "{wait} {rules:?}"
            );
            if automatic {
                let standing = rules
                    .iter()
                    .find(|r| r.rule.action == MERGE)
                    .unwrap()
                    .standing;
                let why = match wait {
                    "Orchard" | "GitHub" => Merging::Held,
                    "review" | "nobody asked for a review" => Merging::NeedsApproval,
                    "checks" | "no checks" => Merging::Unchecked,
                    "push" => Merging::Sending,
                    _ => Merging::Free,
                };
                assert_eq!(standing.merging, why, "{wait}");
                assert_eq!(
                    standing.interrupted,
                    (wait == "rest").then_some(false),
                    "{wait}"
                );
            }
            let held = matches!(wait, "Orchard" | "GitHub");
            let missing = matches!(wait, "no checks" | "nobody asked for a review");
            assert_eq!(
                asks,
                (!automatic || missing) && !held,
                "{wait}, rule={automatic}"
            );
            if missing {
                let own = change.hold().await?;
                assert!(
                    !store
                        .needs_owner_merge("home", &there, &change.kind, &Values::new(), 10)
                        .await?
                );
                refused(change.taps(MERGE).await?, Refusal::Held);
                done(change.ends(own).await?);
                let mut same = good("one");
                same.reading.fields = there.fields.clone();
                change.reads(&same).await?;
            }
            let tap = change.taps(MERGE).await?;
            if held {
                refused(tap, Refusal::Held);
            } else {
                done(tap);
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_checks_can_accept_a_step_but_cannot_review_it_for_a_merge() -> Result<()> {
    let change = Change::open().await?;
    let first = change.desk.accept(&change.task, 0).await?;
    change.sent_result("s-1", "one", &first).await?;
    accepted_by(&change, &first, "checks").await?;
    change
        .rests_as(Merging::Unaccepted, "only the first step was accepted")
        .await?;
    let result = change.desk.accept_all(&change.task).await?;
    sqlx::query("UPDATE sendings SET result=? WHERE id='s-1'")
        .bind(&result)
        .execute(&change.desk.raw)
        .await?;
    let store = &change.desk.store;
    let asks = async || {
        let there = store.artifact("home", &change.id).await?.unwrap().artifact;
        store
            .needs_owner_merge("home", &there, &change.kind, &Values::new(), 10)
            .await
    };
    let not_checked = but(good("one"), "green", Some(Value::YesNo(false)));
    let none = but(
        not_checked.clone(),
        "checks",
        Some(Value::Text("none".into())),
    );
    change.reads(&none).await?;
    assert!(
        asks().await?,
        "neither the source nor the project has a check"
    );
    change
        .sql(
            "UPDATE projects SET checks='[[\"test\",[\"true\"]]]';
            INSERT INTO checks(space,project,files,name,state)
                SELECT DISTINCT r.space,p.id,r.files,'test','pass' FROM results r, projects p",
        )
        .await?;
    assert!(!asks().await?, "the project checked exactly what was sent");
    let unreviewed = but(none.clone(), "approvals", Some(Value::Number(0.)));
    change.reads(&unreviewed).await?;
    change
        .sql("UPDATE result_decisions SET role='checks',permission='beforehand',beforehand=1")
        .await?;
    change
        .rests_as(Merging::NeedsApproval, "the checks alone")
        .await?;
    assert!(asks().await?, "the checks cannot replace the owner");
    let held = change.hold().await?;
    assert!(!asks().await?, "a hold keeps the question away");
    change.reads(&none).await?;
    change
        .rests_as(Merging::Held, "a reviewer approved during a hold")
        .await?;
    done(change.ends(held).await?);
    change.reads(&none).await?;
    assert!(
        change.plan().await?.is_some(),
        "the separate approval counts"
    );
    change.reads(&unreviewed).await?;
    change
        .rests_as(Merging::NeedsApproval, "the approval went away")
        .await?;
    assert!(asks().await?);
    accepted_by(&change, &result, "owner").await?;
    assert!(!asks().await?);
    change
        .reads(&but(
            not_checked,
            "checks",
            Some(Value::Text("waiting".into())),
        ))
        .await?;
    assert!(!asks().await?, "the source still has a check at work");
    assert!(change.plan().await?.is_none());
    Ok(())
}

#[tokio::test]
async fn previewing_acceptance_changes_no_right_and_matches_the_later_merge() -> Result<()> {
    for findings in [false, true] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let result = change.sent("one").await?;
        change
            .reads(&but(good("one"), "approvals", Some(Value::Number(0.))))
            .await?;
        change
            .sql(
                "UPDATE phases SET review=0;
            UPDATE result_decisions SET role='checks', permission='beforehand', beforehand=1
                WHERE result NOT IN (SELECT result FROM sendings);
            UPDATE results SET decision=NULL, decided_at=NULL, decided_by=NULL
                WHERE id IN (SELECT result FROM sendings)",
            )
            .await?;
        if findings {
            sqlx::query("UPDATE results SET review='findings' WHERE id=?")
                .bind(&result)
                .execute(&change.desk.raw)
                .await?;
        }
        let there = store.artifact("home", &change.id).await?.unwrap().artifact;
        let preview = async |id: &str| {
            store
                .merge_after_acceptance("home", &there, &change.kind, id)
                .await
        };
        // Unaccepted takes precedence over a review on this exact sending.
        let reason = Merging::Unaccepted;
        assert_eq!(preview("another result").await?, reason);
        assert_eq!(preview(&result).await?, Merging::Free);
        change.rests_as(reason, "before the tap").await?;
        if findings {
            change.sql("UPDATE phases SET review=1").await?;
            assert_eq!(
                preview(&result).await?,
                Merging::Unreviewed,
                "a required review must be clear"
            );
            change.sql("UPDATE phases SET review=0").await?;
        }
        sqlx::query(
            "UPDATE results SET decision='accepted',decided_at='today',decided_by='Kim' WHERE id=?",
        )
        .bind(&result)
        .execute(&change.desk.raw)
        .await?;
        goes(change.by_rule().await?);
    }
    Ok(())
}

#[tokio::test]
async fn previewing_acceptance_after_withdrawal_frees_only_the_same_work() -> Result<()> {
    for files in ["base", "different"] {
        let change = Change::open().await?;
        let (desk, task) = (&change.desk, &change.task);
        change.sent("one").await?;
        desk.take_back(task).await?;
        let last = desk.phases(task).await?.len() - 1;
        let hand = done(desk.start(task, last).await?);
        desk.store.lease(&hand.worker, order().policy).await?;
        let next = desk.propose_files(&hand, files).await?;
        desk.another_change(task).await?;
        let there = desk
            .store
            .artifact("home", &change.id)
            .await?
            .unwrap()
            .artifact;
        let preview = desk
            .store
            .merge_after_acceptance("home", &there, &change.kind, &next)
            .await?;
        change
            .rests_as(Merging::TakenBack, "a preview grants no right")
            .await?;
        done(desk.decide(&desk.store, tap(), &next).await?);
        if files == "base" {
            assert_eq!(preview, Merging::Free);
            goes(change.by_rule().await?);
        } else {
            assert_eq!(preview, Merging::TakenBack);
            change
                .rests_as(preview, "these files were never sent")
                .await?;
        }
    }
    Ok(())
}

/// Both taps can make a newer result the one on the withdrawn commit.
/// Compare the preview with the real write in a fresh Store for each case.
#[tokio::test]
async fn the_preview_of_both_ways_to_finish_matches_the_rule_after_the_tap() -> Result<()> {
    for leave_out in [true, false] {
        for (draft, held, owner) in [
            (true, false, true),
            (true, true, true),
            (false, false, true),
            (true, false, false),
        ] {
            if !owner && !leave_out {
                continue;
            }
            let change = Change::open().await?;
            let desk = &change.desk;
            let store = &desk.store;
            let task = &change.task;
            change.sent("one").await?;
            if draft {
                change.sql("UPDATE sendings SET by_design=1").await?;
            }
            desk.take_back(task).await?;
            let result = if leave_out {
                change
                    .sql("UPDATE phases SET read_only=1 WHERE name='Review'")
                    .await?;
                let phases = desk.phases(task).await?;
                let earlier = phases[1].3.as_deref().unwrap();
                let undoes = orchard_store::Undoes {
                    publication: 1,
                    saves: &[(phases[2].0.clone(), 1)],
                    ..Default::default()
                };
                done(store.reopen(tap(), earlier, undoes, "Again").await?);
                let result = desk.accept(task, 1).await?;
                if !owner {
                    accepted_by(&change, &result, "checks").await?;
                }
                result
            } else {
                let handed = done(desk.start(task, 2).await?);
                store.lease(&handed.worker, order().policy).await?;
                desk.propose(&handed).await?
            };
            desk.another_change(task).await?;
            if held {
                change.hold().await?;
            }
            let there = store.artifact("home", &change.id).await?.unwrap().artifact;
            let preview = store
                .merge_after_acceptance("home", &there, &change.kind, &result)
                .await?;
            assert!(withdrawal(&change).await?.is_some());
            if leave_out {
                let rest = store
                    .task("home", task)
                    .await?
                    .unwrap()
                    .lines
                    .remove(0)
                    .rest
                    .unwrap();
                done(store.leave_out(tap(), task, &rest).await?);
            } else {
                done(desk.decide_files(tap(), &result, "base").await?);
            }
            let after = store
                .rules_here("home", &change.id, &change.kind, 12)
                .await?
                .into_iter()
                .find(|rule| rule.task == *task)
                .unwrap()
                .standing
                .merging;
            assert_eq!(
                preview, after,
                "leave_out={leave_out} draft={draft} held={held} owner={owner}"
            );
            assert_eq!(
                after == Merging::Free,
                !held && (!leave_out || draft && owner)
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn review_terms_end_unsent_merges_but_leave_sent_ones_for_reconciliation() -> Result<()> {
    for sent in [true, false] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let operation = outside::request();
        let id = done(change.taps_as(MERGE, &operation).await?);
        assert!(
            store
                .send_tapped("home", &id, &operation, &change.kind, 9)
                .await?
        );
        if sent {
            store
                .may_still_merge("home", &id, &operation, &change.kind, None)
                .await?
                .unwrap();
        }
        let at = store
            .kind_yeses("home")
            .await?
            .into_iter()
            .find(|x| x.kind == "letter")
            .unwrap()
            .at;
        done(store.take_back_kind(tap(), "letter", at).await?);
        done(
            store
                .agree_to_kind(tap(), "letter", "files", &BTreeMap::new(), None)
                .await?,
        );
        if !sent {
            assert!(
                store
                    .may_still_merge("home", &id, &operation, &change.kind, None)
                    .await?
                    .is_err()
            );
        }
        let state: String =
            sqlx::query_scalar("SELECT merge_send FROM artifact_actions WHERE id=?")
                .bind(&id)
                .fetch_one(&change.desk.raw)
                .await?;
        assert_eq!(state, if sent { "sent" } else { "stopped" });
    }
    Ok(())
}

#[tokio::test]
async fn review_terms_a_tap_cannot_follow_a_change_and_return() -> Result<()> {
    for action in ["remark", MERGE] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let operation = outside::request();
        let id = done(change.taps_as(action, &operation).await?);
        for files in ["other", "files"] {
            done(
                store
                    .agree_to_kind(tap(), "letter", files, &BTreeMap::new(), None)
                    .await?,
            );
        }
        assert!(
            !store
                .send_tapped("home", &id, &operation, &change.kind, 9)
                .await?
        );
    }
    Ok(())
}

#[tokio::test]
async fn review_terms_reverting_files_does_not_revive_a_project_grant() -> Result<()> {
    let change = Change::open().await?;
    assert!(change.plan().await?.is_some());
    for files in ["other", "files"] {
        done(
            change
                .desk
                .store
                .agree_to_kind(tap(), "letter", files, &BTreeMap::new(), None)
                .await?,
        );
    }
    assert!(change.plan().await?.is_none());
    Ok(())
}

#[tokio::test]
async fn an_older_sending_without_history_holds_only_its_own_result() -> Result<()> {
    let change = stack().await?;
    let (desk, task) = (&change.desk, &change.task);
    change.sql("DELETE FROM sending_results").await?;
    let all = desk.store.sendings_of("home", &[task]).await?;
    let both = &all.by_task[task];
    assert_eq!(both.len(), 2);
    for one in both {
        assert_eq!(one.accepted.as_ref(), Some(&one.what.result));
    }
    assert_eq!(both[0].what.files, both[1].what.files);
    desk.take_back(task).await?;
    let next = desk.accept_all(task).await?;
    change.sql("DELETE FROM sending_results").await?;
    let all = desk.store.sendings_of("home", &[task]).await?;
    for one in &all.by_task[task] {
        assert_ne!(one.what.result, next);
        assert_eq!(one.accepted.is_some(), one.id == "s-1");
    }
    Ok(())
}

/// Both the look at the repository and a start waiting for this task use precisely
/// the commits of the accepted change. None of its neighbours can borrow a squash.
#[tokio::test]
async fn only_the_accepted_review_of_that_head_can_count_its_squash() -> Result<()> {
    let change = Change::open().await?;
    let (desk, task) = (&change.desk, &change.task);
    let commits = async |result: Option<&str>, sent: bool, merged: bool| -> Result<()> {
        let all = desk.store.sendings_of("home", &[task]).await?;
        let sending = &all.by_task[task][0];
        assert_eq!(all.accepted.get(&sending.line).map(String::as_str), result);
        let holds = sending
            .accepted
            .as_deref()
            .or_else(|| sending.before.as_ref()?.accepted.as_deref());
        assert_eq!(holds, result.filter(|_| sent));
        let accepted = desk.store.accepted_commits("home", &desk.project).await?;
        let waited = desk.store.waited_commits("home", &desk.project).await?;
        for rows in [accepted, waited] {
            let in_result = |commit: &str| {
                rows.iter()
                    .any(|row| row.commit == commit && Some(row.result.as_str()) == result)
            };
            assert_eq!(in_result("base"), result.is_some(), "{rows:?}");
            assert_eq!(in_result("one"), sent, "{rows:?}");
            assert_eq!(in_result("squash"), merged, "{rows:?}");
            assert!(
                rows.iter()
                    .all(|row| row.commit == "base" || Some(row.result.as_str()) == result),
                "{rows:?}"
            );
        }
        Ok(())
    };
    desk.accept(task, 0).await?;
    desk.accept(task, 1).await?;
    let handed = done(desk.start(task, 2).await?);
    desk.store.lease(&handed.worker, order().policy).await?;
    let first = desk.propose(&handed).await?;
    change.sent_result("s-1", "one", &first).await?;
    change
        .sql("UPDATE sendings SET stood='merged', merged_as='squash'")
        .await?;
    commits(None, false, false).await?;
    change
        .sql("UPDATE sendings SET stood='open', merged_as=NULL")
        .await?;
    done(desk.decide(&desk.store, tap(), &first).await?);
    commits(Some(&first), true, false).await?;
    desk.take_back(task).await?;
    commits(None, false, false).await?;
    let current = desk.accept_all(task).await?;
    assert_ne!(current, first);
    // The pull request merged something else on the branch.
    change
        .sql("UPDATE sendings SET stood='merged', as_sent=0, merged_as='squash'")
        .await?;
    commits(Some(&current), true, false).await?;
    change.sql("UPDATE sendings SET as_sent=1").await?;
    commits(Some(&current), true, true).await?;

    // The other change even has the same files.
    desk.another_change(task).await?;
    for position in 3..6 {
        desk.accept(task, position).await?;
    }
    commits(Some(&current), true, true).await?;
    change
        .sql("UPDATE sending_results SET commit_id='old' WHERE first=0")
        .await?;
    commits(Some(&current), false, false).await?;
    change
        .sql(
            "UPDATE sending_results SET commit_id='one' WHERE first=0;
             UPDATE sendings SET files='other'",
        )
        .await?;
    commits(Some(&current), false, false).await?;
    // Another sending of the very same head never got this second acceptance.
    change
        .sql("UPDATE sendings SET files='base', later='s-2', stood='closed', merged_as=NULL")
        .await?;
    change.sent_result("s-2", "one", &first).await?;
    change
        .sql("UPDATE sendings SET number=8, stood='merged', merged_as='squash' WHERE id='s-2'")
        .await?;
    let all = desk.store.sendings_of("home", &[task]).await?;
    let last = &all.by_task[task][0];
    assert_eq!(last.accepted, None);
    assert_eq!(
        last.before.as_ref().unwrap().accepted.as_ref(),
        Some(&current)
    );
    commits(Some(&current), true, false).await?;
    Ok(())
}

#[tokio::test]
async fn a_merge_waits_for_the_place_at_each_decision() -> Result<()> {
    for when in ["look", "prepared", "reserved", "tap"] {
        let change = Change::open().await?;
        let store = &change.desk.store;
        let mut here = good("one");
        here.place = Some("acme/shop".into());
        let mut moved = here.clone();
        moved.place = Some("acme/kitchen".into());
        if when == "look" {
            change.reads(&but(here, "green", None)).await?;
            assert!(change.plan().await?.is_none());
            change.reads(&moved).await?;
            assert_eq!(
                change.by_rule().await?,
                Allowed::No(NotNow::Rule(No::Unplaced))
            );
            assert!(change.plan().await?.is_none());
            done(
                store
                    .confirm_place(tap(), &change.id, "acme/kitchen")
                    .await?,
            );
            goes(change.by_rule().await?);
            continue;
        }
        change.reads(&here).await?;
        if when == "tap" {
            change.reads(&moved).await?;
            let operation = outside::request();
            let id = done(change.taps_as(MERGE, &operation).await?);
            assert!(
                store
                    .send_tapped("home", &id, &operation, &change.kind, 9)
                    .await?
            );
            continue;
        }
        let plan = change.plan().await?.unwrap();
        if when == "prepared" {
            change.reads(&moved).await?;
            assert!(store.send_prepared("home", &plan, 9).await?.is_err());
            continue;
        }
        let id = store.send_prepared("home", &plan, 9).await?.unwrap();
        let operation: String =
            sqlx::query_scalar("SELECT operation FROM artifact_actions WHERE id=?")
                .bind(&id)
                .fetch_one(&change.desk.raw)
                .await?;
        change.reads(&moved).await?;
        assert_eq!(
            store
                .may_still_merge("home", &id, &operation, &change.kind, Some(&plan))
                .await?,
            Err("Confirm where it is first.")
        );
    }
    Ok(())
}
