// Guards data, rights: each change of a task keeps its own work, and no old yes counts for more
// Runs with: data, rights
// In Orchard: yes
//! One task can have several changes. Each has steps, an accepted result and a pull request of its own,
//! and nothing that becomes of one changes another. A task from before has one.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)]
mod outside;

use std::collections::{BTreeMap, BTreeSet};

use desk::*;
use orchard_core::{
    phase::{Blocker, Status},
    point::{NotTheirs, Point, Source, Stage},
    question::State,
};
use orchard_store::{
    Approve, ByItself, ChangeShown, ChangesShown, Ending, Handed, LineView, NewSending, Order,
    Receiver, Refusal, Says, SendingState, Speaker, StartsShown, Stood, Store, Tapped, There,
    Undoes, UpstreamView,
};
use sqlx::{ConnectOptions, Connection, Result, sqlite::SqliteConnectOptions};

fn sending(result: &str, files: &str) -> NewSending {
    NewSending {
        result: result.into(),
        host: "github.com".into(),
        repository: "tide/timer".into(),
        public: false,
        internal: false,
        base: "main".into(),
        branch: "orchard/x".into(),
        parent: "base".into(),
        files: files.into(),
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

/// The numbers before knew only tasks. This makes such data out of what a store of today wrote, with the
/// indexes, views and triggers that knew nothing of a change. Another build can have left some of it: then
/// only these tables have no `line`, the others say nothing in it, and the changes themselves are gone or not.
async fn without_lines(
    desk: &Desk,
    missing: &[&str],
    no_changes: bool,
    version: i64,
) -> Result<()> {
    let options = SqliteConnectOptions::new().filename(&desk.file);
    let options = options
        .foreign_keys(false)
        .pragma("legacy_alter_table", "ON");
    let mut one = options.connect().await?;
    let knew_all = knew_all(missing, no_changes);
    let mut gone: String = TABLES
        .iter()
        .filter(|_| !knew_all)
        .map(|table| match missing.contains(table) {
            true => format!("ALTER TABLE {table} DROP COLUMN line;"),
            // This is no news of a task either.
            false => {
                format!("DROP TRIGGER IF EXISTS {table}_update; UPDATE {table} SET line=NULL;")
            }
        })
        .collect();
    if version < 97 {
        gone += "DROP TRIGGER sending_result_changed; DROP TABLE sending_results;";
    }
    if version < 99 {
        gone += "DROP TABLE request_checks; DROP TABLE request_waits;
            ALTER TABLE beforehand DROP COLUMN request_checks;
            ALTER TABLE beforehand DROP COLUMN request_stop;
            ALTER TABLE result_decisions DROP COLUMN not_run;";
    }
    if version < 98 {
        gone += "DROP TABLE check_looks; ALTER TABLE beforehand DROP COLUMN checks_accept;";
    }
    if no_changes {
        gone += "DROP TABLE lines;";
    }
    if knew_all {
        // These were already as they are now.
        let same: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT type, name, sql FROM sqlite_master
            WHERE name IN ('sent_once','one_wish','drafts_accepted','drafts_left_out','drafts_insert')",
        )
        .fetch_all(&mut one)
        .await?;
        gone.extend(
            same.iter()
                .map(|(what, name, sql)| format!("DROP {what} {name}; {sql};")),
        );
    }
    sqlx::raw_sql(&format!(
        "{} ALTER TABLE phases DROP COLUMN place; ALTER TABLE beforehand_phases DROP COLUMN request_stop; ALTER TABLE sendings DROP COLUMN stands_on;
        {gone} PRAGMA user_version = {};",
        include_str!("one-change-each.sql"),
        version
    ))
    .execute(&mut one)
    .await?;
    one.close().await
}

fn knew_all(missing: &[&str], no_changes: bool) -> bool {
    missing.is_empty() && !no_changes
}

/// What a page shows of these tasks, and what could happen by itself.
async fn shows(store: &Store, tasks: &[&String]) -> Result<Vec<String>> {
    let mut all = vec![];
    for task in tasks {
        all.push(format!("{:?}", store.task("home", task).await?.unwrap()));
        all.push(format!(
            "{:?}",
            store.wish("home", &format!("{task}-1")).await?
        ));
        all.push(format!(
            "{:?}",
            store.no_to_wish("home", &format!("{task}-1")).await?
        ));
    }
    all.push(format!("{:?}", store.plans("home").await?));
    all.push(format!("{:?}", store.to_create("home").await?));
    Ok(all)
}

const TABLES: [&str; 3] = ["phases", "sendings", "create_wishes"];

#[tokio::test]
async fn a_task_from_before_is_one_change_with_its_yes_unchanged() -> Result<()> {
    for version in 95..orchard_store::VERSION {
        goes_on_without(&TABLES, true, version).await?;
    }
    Ok(())
}

/// Data of another build can have some of this already. What is missing is filled as if all of it was.
#[tokio::test]
async fn data_that_knows_only_some_of_it_is_the_same_afterwards() -> Result<()> {
    for some in 0..8 {
        let missing = (0..3).filter(|at| some & (1 << at) != 0);
        let missing: Vec<_> = missing.map(|at| TABLES[at]).collect();
        for no_changes in [true, false] {
            // With all of it missing that is the test above.
            if (some, no_changes) != (7, true) {
                println!("without {missing:?} and the changes: {no_changes}");
                goes_on_without(&missing, no_changes, orchard_store::VERSION - 1).await?;
            }
        }
    }
    Ok(())
}

async fn goes_on_without(missing: &[&str], no_changes: bool, version: i64) -> Result<()> {
    let mut desk = Desk::open().await?;
    let begun = desk.ready("Begun").await?;
    let first = desk.accept(&begun, 0).await?;
    let sent = desk.ready("Sent").await?;
    let result = desk.accept_all(&sent).await?;
    // The owner's yes of now is for this pull request alone.
    let raw =
        "INSERT INTO create_wishes(space,id,task,phase,generation,by,input,why,how,state,turn,at,
            ended_by,ended_at,line)
        SELECT 'home',?1,p.task,p.id,1,'agent','{}','','gh',?2,1,1,iif(?2='open',NULL,'owner'),
            iif(?2='open',NULL,1),p.line
        FROM phases p WHERE p.task=?3 AND p.position=1";
    for (id, state, task) in [("c1", "declined", &begun), ("c2", "sent", &sent)] {
        let wish = sqlx::query(raw).bind(id).bind(state).bind(task);
        wish.execute(&desk.raw).await?;
    }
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
    // Its place is no matter of the data, so the row is written as Orchard has it.
    let row = "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
            files,author,title,text,credit,at,sent_by,commit_id,state,line)
        VALUES ('home','s1',?1,?2,'github','github.com','tide/timer',0,'main','orchard/x','base','base',
            'Kim','Alarms','','',1,'owner','sent','sending',?1||'-1')";
    let row = sqlx::query(row).bind(&sent).bind(&result);
    row.execute(&desk.raw).await?;
    desk.store.sent("home", ("s1", 1), &state, there).await?;

    // Whoever designs builds nothing, so this step is of no change.
    let designs = "INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,
            part_of,designs)
        SELECT space,'designs',project,id,90,'Design','','',1,'[]','Design',1 FROM tasks WHERE id=?";
    let designs = sqlx::query(designs).bind(&begun);
    designs.execute(&desk.raw).await?;

    sqlx::query(
        "INSERT INTO still_resting(space,task,artifact,at,result,line,asked)
        VALUES ('home',?1,'',11,?2,?1||'-1','[\"\"]'),('home',?1,'pr',11,NULL,'','[]')",
    )
    .bind(&begun)
    .bind(&first)
    .execute(&desk.raw)
    .await?;
    let tasks = [&begun, &sent];
    if version < 97 {
        sqlx::query("DELETE FROM sending_results")
            .execute(&desk.raw)
            .await?;
    }
    let made = whole(&desk.file).await?;
    let before = shows(&desk.store, &tasks).await?;
    without_lines(&desk, missing, no_changes, version).await?;
    let old = whole(&desk.file).await?;
    assert_eq!(!old.1.contains_key("lines"), no_changes);
    desk.restart().await?;
    let now = whole(&desk.file).await?;
    assert_eq!(now.0, made.0);
    for (table, rows) in &made.1 {
        // It only says that a page has to read these again.
        if table != "changes" && table != "sqlite_sequence" {
            assert_eq!(&now.1[table], rows, "{table}");
        }
    }
    let lines: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT id, task, number FROM lines ORDER BY rowid")
            .fetch_all(&desk.raw)
            .await?;
    let one_each = [&begun, &sent].map(|task| (format!("{task}-1"), task.clone(), 1));
    assert_eq!(lines, one_each);
    let others = |made: &BTreeMap<String, String>| -> BTreeMap<String, String> {
        let made = made
            .iter()
            .filter(|(_, sql)| !sql.starts_with("CREATE TABLE"));
        made.map(|(name, sql)| (name.clone(), sql.clone()))
            .collect()
    };
    assert_eq!(
        others(&now.2),
        others(&made.2),
        "they are made like new ones"
    );
    assert_eq!(shows(&desk.store, &tasks).await?, before);

    // What was accepted goes on from there, and what was sent goes nowhere a second time.
    let place = UpstreamView {
        host: "github.com".into(),
        repository: "tide/timer".into(),
        branch: "main".into(),
        opens: None,
    };
    let place = (desk.store).set_upstream(tap(), &desk.project, Some(&place), None);
    done(place.await?);
    let sends = async |task: &str, result: &str| {
        let new = sending(result, "base");
        desk.store.send(tap(), task, &new, (None, None)).await
    };
    let again = sends(&sent, &result).await?;
    assert!(matches!(again, Tapped::Refused(Refusal::Outdated)));
    assert_eq!(desk.phases(&begun).await?[0].3, Some(first));
    desk.accept(&begun, 1).await?;
    let last = desk.accept(&begun, 2).await?;
    done(sends(&begun, &last).await?);
    Ok(())
}

#[tokio::test]
async fn nothing_that_becomes_of_one_change_touches_another() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    // The owner can only go on without what reads.
    sqlx::query("UPDATE phases SET read_only=1 WHERE position>1")
        .execute(&desk.raw)
        .await?;
    desk.another_change(&task).await?;
    let first = desk.accept(&task, 0).await?;
    let verified = desk.accept(&task, 1).await?;
    // A page that shows work of the first one before a step of the second one is wrong.
    let next = desk.phases(&task).await?.remove(3).0;
    let shows = std::slice::from_ref(&first);
    let order_of_now = Order {
        plan: desk.plan(&task).await?.version,
        ..order()
    };
    let wrong = (desk.store).start(tap(), &next, "base", shows, &[], order_of_now);
    assert!(matches!(wrong.await?, Tapped::Refused(Refusal::Outdated)));
    // The second one begins at its own first step, not from the work of the first one.
    let handed = done(desk.start(&task, 3).await?);
    desk.finish(&handed).await?;
    let other = desk.accept(&task, 4).await?;
    let results = async || -> Result<Vec<bool>> {
        let phases = desk.phases(&task).await?;
        Ok(phases.iter().map(|phase| phase.3.is_some()).collect())
    };
    assert_eq!(results().await?, [true, true, false, true, true, false]);

    // Work of the first one is opened again. That undoes what was built on it, and nothing else.
    let of_verify = desk.phases(&task).await?.remove(1).0;
    let undoes = Undoes {
        publication: 1,
        results: &[verified],
        saves: &[(of_verify, 1)],
        ..Undoes::default()
    };
    done(desk.store.reopen(tap(), &first, undoes, "Again").await?);
    assert_eq!(results().await?, [false, false, false, true, true, false]);
    let last = done(desk.start(&task, 5).await?);
    desk.finish(&last).await?;
    let whole: Vec<(String, String)> =
        sqlx::query_as("SELECT line, result FROM task_results WHERE task=?")
            .bind(&task)
            .fetch_all(&desk.raw)
            .await?;
    assert_eq!(whole.len(), 1, "one of two is whole");
    assert_eq!(whole[0].0, format!("{task}-2"));
    assert_ne!(whole[0].1, other);

    // The owner goes on without the rest of the first one.
    desk.accept(&task, 0).await?;
    let rest = desk
        .store
        .task("home", &task)
        .await?
        .unwrap()
        .lines
        .remove(0)
        .rest
        .unwrap();
    assert_eq!(rest.phases.len(), 2);
    done(desk.store.leave_out(tap(), &task, &rest).await?);
    let status = desk.phases(&task).await?;
    let status: Vec<_> = status.iter().map(|phase| phase.1).collect();
    let (over, out) = (Status::Done, Status::LeftOut);
    assert_eq!(status, [over, out, out, over, over, over]);
    // What is still to do of the second one is not left out with that, and opening it again needs no word
    // about the first one.
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    done(
        desk.store
            .reopen(tap(), &whole[0].1, undoes, "Again")
            .await?,
    );
    let now = desk.phases(&task).await?;
    assert_eq!((now[1].1, now[2].1), (out, out));
    assert_ne!(now[5].1, out);
    Ok(())
}

/// The owner goes on without the rest of one change. That says nothing about the next one, and opening that
/// one again does not bring this rest back.
#[tokio::test]
async fn going_on_without_the_rest_of_one_change_leaves_the_task_open() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    sqlx::query("UPDATE phases SET read_only=1 WHERE position>1")
        .execute(&desk.raw)
        .await?;
    desk.another_change(&task).await?;
    desk.accept(&task, 0).await?;
    let view = desk.store.task("home", &task).await?.unwrap();
    let rest = view.lines[0].rest.clone().unwrap();
    assert_eq!(rest.phases.len(), 2, "of its own change");
    done(desk.store.leave_out(tap(), &task, &rest).await?);
    assert_eq!(desk.plan(&task).await?.stage, Stage::Open);
    let second = desk.accept(&task, 3).await?;
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    done(desk.store.reopen(tap(), &second, undoes, "Again").await?);
    let left = "SELECT count(*) FROM left_out_now WHERE line=?1||'-1'";
    let left: i64 = sqlx::query_scalar(left)
        .bind(&task)
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(left, 1);
    assert_eq!(desk.plan(&task).await?.stage, Stage::Open);
    // Nothing of the second one was left out, so it ends with its own last step.
    for position in 3..6 {
        assert_eq!(desk.plan(&task).await?.stage, Stage::Open);
        desk.accept(&task, position).await?;
    }
    assert_eq!(desk.plan(&task).await?.stage, Stage::OnItsWay);
    Ok(())
}

/// The commit that the work on a change began at, also once the one before it is accepted.
#[tokio::test]
async fn each_change_has_a_beginning_of_its_own() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    desk.another_change(&task).await?;
    for position in 0..3 {
        desk.accept(&task, position).await?;
    }
    let facts = async || -> Result<(Option<String>, Option<String>)> {
        let sql = "SELECT base, task_began FROM phase_facts WHERE task=? AND position=4";
        let facts = sqlx::query_as(sql).bind(&task);
        facts.fetch_one(&desk.raw).await
    };
    assert_eq!(
        facts().await?,
        (None, None),
        "it builds on no accepted step"
    );
    done(desk.start_from(&task, 3, "later").await?);
    assert_eq!(facts().await?, (None, Some("later".into())));
    Ok(())
}

/// Opening a change again closes the questions of its own later steps, which the page named.
#[tokio::test]
async fn a_change_that_is_done_again_undoes_nothing_of_a_later_one() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    desk.another_change(&task).await?;
    let first = desk.accept(&task, 0).await?;
    let question = desk.ask_in(&task, 3).await?;
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    done(desk.store.reopen(tap(), &first, undoes, "Again").await?);
    let question = desk.store.request("home", &question).await?.unwrap();
    assert_eq!(question.state, State::Open);

    // The same for a step that is off since. It counts again as it is, should somebody switch it on.
    let task = desk.ready("Colors").await?;
    desk.another_change(&task).await?;
    let first = desk.accept(&task, 0).await?;
    desk.accept(&task, 3).await?;
    let checked = desk.accept(&task, 4).await?;
    let off = "INSERT INTO optional_parts(space,task,part,name)
        SELECT space,task,'step',name FROM phases WHERE task=? AND position=5";
    let off = sqlx::query(off).bind(&task).execute(&desk.raw).await?;
    assert_eq!(off.rows_affected(), 1);
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    done(desk.store.reopen(tap(), &first, undoes, "Again").await?);
    let undone: bool = sqlx::query_scalar("SELECT superseded FROM results WHERE id=?")
        .bind(&checked)
        .fetch_one(&desk.raw)
        .await?;
    assert!(!undone);
    Ok(())
}

/// The data itself refuses it, whatever asks for that.
#[tokio::test]
async fn no_step_and_no_pull_request_is_of_a_change_of_another_task() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    let other = desk.ready("Colors").await?;
    let result = desk.accept_all(&task).await?;
    let step = |line: &str| {
        format!(
            "INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,line)
            SELECT space,'x',project,task,9,'','','',0,'[]',{line} FROM phases
            WHERE task='{task}' AND position=1"
        )
    };
    let sent = |line: &str| {
        format!(
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
                files,author,title,text,credit,at,sent_by,commit_id,state,line)
            VALUES ('home','x','{task}','{result}','github','','',0,'','','','','','','','',1,'','',
                'sending',{line})"
        )
    };
    let wish = |line: &str| {
        format!(
            "INSERT INTO create_wishes(space,id,task,phase,generation,by,input,why,how,turn,at,line)
            SELECT space,'x',task,id,1,'agent','{{}}','','',1,1,{line} FROM phases
            WHERE task='{task}' AND position=1"
        )
    };
    let own = format!("'{task}-1'");
    for wrong in ["NULL".to_owned(), format!("'{other}-1'"), "'gone'".into()] {
        for sql in [step(&wrong), sent(&wrong), wish(&wrong)] {
            let refused = sqlx::query(&sql).execute(&desk.raw).await.unwrap_err();
            assert!(
                refused.to_string().contains("one change of its task"),
                "{refused}: {sql}"
            );
        }
    }
    // Its result and its change fit, and only the task does not.
    let to_other = sent(&own).replacen(&format!("'{task}'"), &format!("'{other}'"), 1);
    assert!(sqlx::query(&to_other).execute(&desk.raw).await.is_err());
    desk.another_change(&task).await?;
    let second = format!("'{task}-2'");
    assert!(
        sqlx::query(&sent(&second))
            .execute(&desk.raw)
            .await
            .is_err()
    );
    assert!(
        sqlx::query(&wish(&second))
            .execute(&desk.raw)
            .await
            .is_err()
    );
    for sql in [step(&own), sent(&own), wish(&own)] {
        sqlx::query(&sql).execute(&desk.raw).await?;
    }

    // Nor does what is there go to another one later, not even within its task.
    let of_second = desk.phases(&task).await?.remove(3).0;
    let foreign = desk.accept(&other, 0).await?;
    for wrong in ["NULL".to_owned(), format!("'{other}-1'"), second.clone()] {
        for table in ["phases", "sendings", "create_wishes"] {
            let sql = format!("UPDATE {table} SET line={wrong} WHERE id='x'");
            let refused = sqlx::query(&sql).execute(&desk.raw).await.unwrap_err();
            assert!(
                refused.to_string().contains("one change of"),
                "{refused}: {sql}"
            );
        }
    }
    for sql in [
        format!("UPDATE phases SET line='{task}-2', designs=1 WHERE id='x'"),
        "UPDATE phases SET line=NULL, designs=1, read_only=1 WHERE id='x'".to_owned(),
        format!("UPDATE phases SET task='{other}' WHERE id='x'"),
        format!("UPDATE sendings SET task='{other}' WHERE id='x'"),
        format!("UPDATE sendings SET result='{foreign}' WHERE id='x'"),
        format!("UPDATE results SET phase='{of_second}' WHERE id='{result}'"),
        format!("UPDATE create_wishes SET phase='{of_second}' WHERE id='x'"),
        format!("UPDATE lines SET task='{other}', number=9 WHERE id='{task}-1'"),
        format!("UPDATE lines SET id='y' WHERE id='{task}-1'"),
        format!("DELETE FROM lines WHERE id='{task}-1'"),
    ] {
        let refused = sqlx::query(&sql).execute(&desk.raw).await.unwrap_err();
        assert!(refused.to_string().contains("change"), "{refused}: {sql}");
    }

    // Each change has one wish that is open.
    desk.accept(&task, 3).await?;
    let more = |line: &str, position: i64| {
        let wish = wish(line).replace("'x'", "'y'");
        wish.replace("position=1", &format!("position={position}"))
    };
    let twice = sqlx::query(&more(&own, 1)).execute(&desk.raw).await;
    assert!(twice.unwrap_err().to_string().contains("UNIQUE"));
    sqlx::query(&more(&second, 4)).execute(&desk.raw).await?;
    Ok(())
}

/// A design that names these changes, each with the one that it stands on.
fn design(changes: &[(&str, &str)]) -> String {
    let block = |(name, on): &(&str, &str)| {
        format!("```change\nname: {name}\ntitle: The {name}\nstands on: {on}\n```\n")
    };
    format!(
        "# Alarms\n\n{}",
        changes.iter().map(block).collect::<String>()
    )
}

/// What the owner saw beside a tap on an approval.
#[derive(Default)]
struct Seen {
    revision: i64,
    named: Vec<ChangeShown>,
    out: Vec<String>,
    merged: Vec<String>,
    stay: Vec<(String, Option<i64>)>,
    left_out: Vec<String>,
}

/// Another version of the design, as the page shows it.
async fn writes(desk: &Desk, task: &str, text: &str) -> Result<Seen> {
    let view = desk.store.task("home", task).await?.unwrap();
    let newest = view.revisions.iter().map(|one| one.number).max().unwrap();
    let revision = done(desk.store.revise(tap(), task, text, newest).await?);
    let seen = Seen {
        revision,
        ..Seen::default()
    };
    let Ok(now) = desk.store.changes_named("home", task, revision).await? else {
        return Ok(seen);
    };
    // It ends for what is still to do. A design without names is about the only one that is.
    let ends = |line: &&LineView| match now.changes.is_empty() {
        true => !line.is_merged && !line.is_out,
        false => !line.is_merged && now.lines.contains(&Some(line.id.clone())),
    };
    let left_out = view.lines.iter().filter(ends);
    let left_out = left_out.filter_map(|line| line.left_out.as_ref().map(|one| one.id.clone()));
    Ok(Seen {
        left_out: left_out.collect(),
        named: (now.changes.iter().map(|one| one.name.clone()))
            .zip(now.lines)
            .collect(),
        out: now.out,
        merged: now.merged,
        stay: now.stay,
        ..seen
    })
}

/// The owner approves what they saw, and lets these phases start by themselves with it.
async fn approve(
    desk: &Desk,
    task: &str,
    seen: &Seen,
    starts: Option<ByItself<'_>>,
) -> Result<Tapped<()>> {
    let shown = approval(desk, task, seen, starts).await?;
    let tapped = desk.store.approve(tap(), task, shown).await?;
    Ok(match tapped {
        Tapped::Done(_) => Tapped::Done(()),
        Tapped::Repeat(_) => panic!("each tap is a new one"),
        Tapped::Refused(why) => Tapped::Refused(why),
    })
}

async fn approval<'a>(
    desk: &Desk,
    task: &str,
    seen: &'a Seen,
    starts: Option<ByItself<'a>>,
) -> Result<Approve<'a>> {
    let view = desk.store.task("home", task).await?.unwrap();
    Ok(Approve {
        accepted: 0,
        review: None,
        revision: seen.revision,
        newest: seen.revision,
        publication: view.summary.publication.map_or(0, |one| one.number),
        plan: desk.plan(task).await?.version,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        starts,
        drafts: None,
        optional: &[],
        rollouts: &[],
        changes: ChangesShown {
            named: &seen.named,
            out: &seen.out,
            merged: &seen.merged,
            stay: &seen.stay,
            left_out: &seen.left_out,
        },
    })
}

#[tokio::test]
async fn a_grant_ends_when_the_approval_drops_the_last_unfinished_change() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Write the letter").await?;
    approved(&desk, &task, &[("data", "nothing"), ("page", "nothing")]).await?;
    let last = builds(&desk, &task, "data").await?;
    let seen = writes(&desk, &task, &design(&[("data", "nothing")])).await?;
    let shown = approval(&desk, &task, &seen, None).await?;
    outside::grant_at_the_end(&desk.store, &desk.raw, &task, shown, &last).await
}

fn why<T>(tapped: Tapped<T>) -> Option<Refusal> {
    match tapped {
        Tapped::Refused(why) => Some(why),
        _ => None,
    }
}

async fn approved(desk: &Desk, task: &str, changes: &[(&str, &str)]) -> Result<()> {
    let seen = writes(desk, task, &design(changes)).await?;
    done(approve(desk, task, &seen, None).await?);
    Ok(())
}

async fn lines(desk: &Desk, task: &str) -> Result<Vec<LineView>> {
    Ok(desk.store.task("home", task).await?.unwrap().lines)
}

/// Each change by its name, with whatever became of it.
async fn told(desk: &Desk, task: &str) -> Result<Vec<String>> {
    let lines = lines(desk, task).await?;
    Ok((lines.iter())
        .map(|line| {
            let name = line.name.as_deref().unwrap_or("nameless");
            let is = [(line.is_merged, " merged"), (line.is_out, " out")];
            is.iter().filter(|(is, _)| *is).fold(
                format!("{} {name}", line.id.rsplit('-').next().unwrap()),
                |all, (_, word)| all + word,
            )
        })
        .collect())
}

/// The place of the first step of this change among all steps that the task shows.
async fn first_of(desk: &Desk, task: &str, name: &str) -> Result<usize> {
    let phases = desk.phases(task).await?;
    let first: String = sqlx::query_scalar(
        "SELECT p.id FROM phases p JOIN lines l ON l.space=p.space AND l.id=p.line
        WHERE p.task=? AND l.name=? ORDER BY p.position LIMIT 1",
    )
    .bind(task)
    .bind(name)
    .fetch_one(&desk.raw)
    .await?;
    Ok(phases.iter().position(|phase| phase.0 == first).unwrap())
}

/// Builds all of this change, and the owner accepts it. Gives its result.
async fn builds(desk: &Desk, task: &str, name: &str) -> Result<String> {
    let first = first_of(desk, task, name).await?;
    let mut last = String::new();
    for at in first..first + 3 {
        let handed = done(desk.start(task, at).await?);
        last = accepts(desk, task, &handed).await?;
    }
    Ok(last)
}

async fn accepts(desk: &Desk, task: &str, handed: &Handed) -> Result<String> {
    desk.store.lease(&handed.worker, order().policy).await?;
    let result = desk.propose(handed).await?;
    let view = desk.store.task("home", task).await?.unwrap();
    let decide = orchard_store::Decide {
        touched: None,
        result: &result,
        commit: "base",
        publication: view.summary.publication.unwrap().number,
        checks: &[],
        verdict: orchard_store::Verdict::Accept {
            despite_checks: false,
        },
        note: "",
    };
    done(desk.store.decide(tap(), decide).await?);
    Ok(result)
}

const THREE: [(&str, &str); 3] = [("data", "nothing"), ("page", "data"), ("watch", "nothing")];

#[tokio::test]
async fn approving_a_design_approves_exactly_the_changes_that_the_owner_saw() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    let seen = writes(&desk, &task, &design(&THREE)).await?;
    let own = format!("{task}-1");
    let names = [("data", Some(own.clone())), ("page", None), ("watch", None)];
    let names = names.map(|(name, line)| (name.to_owned(), line));
    assert_eq!(seen.named, names, "what the task was so far goes on");

    // A page that shows no list, another one or another order approves nothing.
    let wrong = [vec![], names[..2].to_vec(), {
        let mut other = names.to_vec();
        other.swap(1, 2);
        other
    }];
    for named in wrong {
        let other = Seen {
            revision: seen.revision,
            named,
            ..Seen::default()
        };
        let refused = approve(&desk, &task, &other, None).await?;
        assert_eq!(why(refused), Some(Refusal::Outdated));
    }
    let broken = writes(&desk, &task, &design(&[("page", "data")])).await?;
    let refused = why(approve(&desk, &task, &broken, None).await?);
    assert!(matches!(refused, Some(Refusal::Changes(_))), "{refused:?}");
    assert_eq!(told(&desk, &task).await?, ["1 nameless"]);
    assert_eq!(desk.phases(&task).await?.len(), 3);

    let seen = writes(&desk, &task, &design(&THREE)).await?;
    done(approve(&desk, &task, &seen, None).await?);
    assert_eq!(told(&desk, &task).await?, ["1 data", "2 page", "3 watch"]);
    let now = lines(&desk, &task).await?;
    assert_eq!(now[0].title.as_deref(), Some("The data"));
    assert_eq!(now[1].stands_on.as_ref(), Some(&own));
    assert_eq!(now[2].stands_on, None);
    let steps: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT line||' '||name, position, place FROM phases WHERE task=? ORDER BY position",
    )
    .bind(&task)
    .fetch_all(&desk.raw)
    .await?;
    assert_eq!(steps.len(), 9);
    for (at, (name, position, place)) in steps.iter().enumerate() {
        let of = format!("{task}-{} {}", at / 3 + 1, PHASES[at % 3]);
        let has = (at as i64 + 1, at as i64 % 3 + 1);
        assert_eq!((name, (*position, *place)), (&of, has));
    }
    Ok(())
}

#[tokio::test]
async fn one_agent_works_on_one_change_after_the_other() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &THREE).await?;
    let blocked = |by| Some(Refusal::PhaseBlocked(by));
    let first = done(desk.start(&task, 0).await?);
    assert_eq!(
        why(desk.start(&task, 3).await?),
        blocked(Blocker::ChangeBelow)
    );
    assert_eq!(
        why(desk.start(&task, 6).await?),
        blocked(Blocker::OtherChange)
    );
    // Nor does the data take it, whoever asks.
    let watch = desk.phases(&task).await?[6].0.clone();
    let raw = "INSERT INTO workers SELECT * FROM workers WHERE phase=?";
    let columns: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info('workers')")
        .fetch_all(&desk.raw)
        .await?;
    let taken: Vec<_> = (columns.iter())
        .map(|name| match name.as_str() {
            "phase" => format!("'{watch}'"),
            "id" => "'other'".into(),
            _ => format!("\"{name}\""),
        })
        .collect();
    let raw = raw.replace("SELECT *", &format!("SELECT {}", taken.join(",")));
    let raw = raw.replace(
        "INTO workers",
        &format!("INTO workers({})", columns.join(",")),
    );
    let step = desk.phases(&task).await?.remove(0).0;
    let raw = sqlx::query(&raw).bind(&step);
    let refused = raw.execute(&desk.raw).await.unwrap_err();
    assert!(
        refused.to_string().contains("another change of this task"),
        "{refused}"
    );

    // A result that waits for the owner holds up no other change, but nothing stands on it before their yes.
    let result = desk.propose(&first).await?;
    assert_eq!(
        why(desk.start(&task, 3).await?),
        blocked(Blocker::ChangeBelow)
    );
    let other = done(desk.start(&task, 6).await?);
    accepts(&desk, &task, &other).await?;
    done(desk.decide(&desk.store, tap(), &result).await?);
    desk.accept(&task, 1).await?;
    assert_eq!(
        why(desk.start(&task, 3).await?),
        blocked(Blocker::ChangeBelow),
        "not all of it is accepted"
    );
    let last = desk.accept(&task, 2).await?;
    let page = done(desk.start(&task, 3).await?);
    // Whatever becomes of the one below, work that began goes on.
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    done(desk.store.reopen(tap(), &last, undoes, "Again").await?);
    assert_eq!(desk.phases(&task).await?[3].1, Status::Working);
    accepts(&desk, &task, &page).await?;
    assert_eq!(desk.phases(&task).await?[4].1, Status::Ready);
    Ok(())
}

#[tokio::test]
async fn a_stopped_change_keeps_its_start_when_the_one_below_is_sent_back() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &THREE).await?;
    let data = builds(&desk, &task, "data").await?;
    let page = first_of(&desk, &task, "page").await?;
    let began = done(desk.start(&task, page).await?);
    desk.store.fence(&began.worker).await?;
    assert!(
        desk.store
            .end_run(&began.worker, Ending::Stopped, "", None)
            .await?
    );
    let undoes = Undoes {
        publication: 1,
        ..Undoes::default()
    };
    done(desk.store.reopen(tap(), &data, undoes, "Again").await?);
    assert_eq!(desk.phases(&task).await?[page].1, Status::Stopped);
    let resumed = done(desk.start(&task, page).await?);
    assert_eq!(resumed.files, began.files);
    accepts(&desk, &task, &resumed).await?;
    assert_eq!(desk.phases(&task).await?[page + 1].1, Status::Ready);
    Ok(())
}

#[tokio::test]
async fn another_version_takes_a_change_out_and_brings_it_back_with_its_work() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &THREE).await?;
    let data = builds(&desk, &task, "data").await?;
    desk.store.report(repository(&task, &data, true)).await?;
    let watch = first_of(&desk, &task, "watch").await?;
    let kept = accepts(&desk, &task, &done(desk.start(&task, watch).await?)).await?;

    // Several changes are there, so nobody could say which of them a design without names is about.
    let none = writes(&desk, &task, "# Alarms, all of them").await?;
    let refused = why(approve(&desk, &task, &none, None).await?);
    assert!(matches!(refused, Some(Refusal::Changes(_))), "{refused:?}");

    let without = [("sound", "nothing"), ("page", "nothing")];
    let seen = writes(&desk, &task, &design(&without)).await?;
    assert_eq!(seen.out, [format!("{task}-3")]);
    let blind = Seen {
        revision: seen.revision,
        named: seen.named.clone(),
        ..Seen::default()
    };
    let refused = why(approve(&desk, &task, &blind, None).await?);
    assert_eq!(
        refused,
        Some(Refusal::Outdated),
        "the page says what is out"
    );
    done(approve(&desk, &task, &seen, None).await?);
    // What is merged stays, though the design does not name it any more.
    let now = ["1 data merged", "4 sound", "2 page", "3 watch out"];
    assert_eq!(told(&desk, &task).await?, now);
    assert_eq!(
        desk.phases(&task).await?.len(),
        9,
        "without those that are out"
    );
    let step: String = sqlx::query_scalar("SELECT phase FROM results WHERE id=?")
        .bind(&kept)
        .fetch_one(&desk.raw)
        .await?;
    let order = Order {
        publication: 2,
        plan: desk.plan(&task).await?.version,
        ..order()
    };
    let gone = desk.store.start(tap(), &step, "base", &[], &[], order);
    assert!(why(gone.await?).is_some(), "nobody works on it");

    let again = [
        ("sound", "nothing"),
        ("page", "nothing"),
        ("watch", "nothing"),
    ];
    let returns = writes(&desk, &task, &design(&again)).await?;
    let named = desk
        .store
        .changes_named("home", &task, returns.revision)
        .await?
        .unwrap();
    assert_eq!(named.accepted[&format!("{task}-3")], ["Implement"]);
    done(approve(&desk, &task, &returns, None).await?);
    let now = ["1 data merged", "4 sound", "2 page", "3 watch"];
    assert_eq!(told(&desk, &task).await?, now);
    let watch = first_of(&desk, &task, "watch").await?;
    let steps = desk.phases(&task).await?;
    assert_eq!(steps[watch].3, Some(kept), "with what was built for it");
    Ok(())
}

/// The owner agreed to a start of each step, and an agent begins the first change and nothing else.
#[tokio::test]
async fn a_yes_to_start_begins_one_change_after_the_other() -> Result<()> {
    let (desk, task) = starts_with_one_retry().await?;
    let next = async || -> Result<Vec<usize>> {
        let steps = desk.phases(&task).await?;
        let due = desk.store.to_start("home").await?;
        let at = |id: &String| steps.iter().position(|step| step.0 == *id).unwrap();
        Ok(due.iter().map(|one| at(&one.phase)).collect())
    };
    let begin = async |at: usize| -> Result<Handed> {
        assert_eq!(next().await?, [at]);
        let one = desk.store.to_start("home").await?.remove(0);
        let order = Order {
            plan: desk.plan(&task).await?.version,
            ..order()
        };
        let start = (desk.store).start_approved("home", &one.phase, "base", order, Some("Pat"));
        Ok(start.await?.expect("it may start"))
    };
    let first = begin(0).await?;
    assert_eq!(next().await?, [0_usize; 0], "one at a time");
    // The first change waits for the owner, so the agent goes on with the one that stands on none.
    let result = desk.propose(&first).await?;
    let other = begin(6).await?;
    done(desk.decide(&desk.store, tap(), &result).await?);
    assert_eq!(next().await?, [0_usize; 0]);
    accepts(&desk, &task, &other).await?;
    for at in 1..3 {
        assert_eq!(
            next().await?,
            [at],
            "nothing begins on what is not accepted"
        );
        accepts(&desk, &task, &begin(at).await?).await?;
    }
    assert_eq!(next().await?, [3], "in the order of the design");
    Ok(())
}

/// A squash that nobody can recognize, or a place that Orchard does not know.
#[tokio::test]
async fn the_owner_says_that_one_change_is_merged_whatever_became_of_the_others() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &THREE).await?;
    let data = builds(&desk, &task, "data").await?;
    let says = async |reached| -> Result<Tapped<()>> {
        let newest = desk.plan(&task).await?.words;
        let says = Says {
            result: Some(&data),
            flag: None,
            newest: newest.iter().map(|word| word.at).max().unwrap_or(0),
            point: Point::Merged,
            reached,
            note: "",
        };
        Ok((desk.store.say(tap(), &task, says).await?).expect("it is theirs to say"))
    };
    let page = first_of(&desk, &task, "page").await?;
    done(says(true).await?);
    assert_eq!(desk.phases(&task).await?[page].1, Status::Ready);
    assert_eq!(told(&desk, &task).await?[0], "1 data merged");
    done(says(false).await?);
    assert_eq!(told(&desk, &task).await?[0], "1 data");
    assert!(desk.plan(&task).await?.merged.is_empty());
    // This rules out the branch that was shown before. Only the accepted work can be used.
    let stale = desk.start_from(&task, page, "the old branch").await?;
    assert_eq!(why(stale), Some(Refusal::Outdated));
    let handed = done(desk.start(&task, page).await?);
    assert_eq!(handed.files, "base");
    Ok(())
}

/// What was read once keeps a change merged. Nothing begins on it before somebody can read it again.
#[tokio::test]
async fn a_change_begins_only_on_a_merge_that_can_be_seen_now() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &THREE).await?;
    let data = builds(&desk, &task, "data").await?;
    let watch = builds(&desk, &task, "watch").await?;
    for result in [&data, &watch] {
        desk.store.report(repository(&task, result, true)).await?;
    }
    let page = first_of(&desk, &task, "page").await?;
    let cannot_read = async |result: &str| {
        let about = Some((&*task, Some(result)));
        let store = &desk.store;
        store
            .cannot_read("home", Source::Repository, &desk.project, about)
            .await
    };
    cannot_read(&watch).await?;
    let steps = desk.phases(&task).await?;
    assert_eq!(steps[page].1, Status::Ready, "that is about another one");
    cannot_read(&data).await?;
    let below = Refusal::PhaseBlocked(Blocker::MergeUnconfirmed);
    assert_eq!(why(desk.start(&task, page).await?), Some(below));
    let now = ["1 data merged", "2 page", "3 watch merged"];
    assert_eq!(told(&desk, &task).await?, now);

    desk.store.report(repository(&task, &data, true)).await?;
    accepts(&desk, &task, &done(desk.start(&task, page).await?)).await?;
    cannot_read(&data).await?;
    let next = desk.phases(&task).await?[page + 1].1;
    assert_eq!(next, Status::Ready, "that work began already");
    Ok(())
}

/// Another version of the design can say later what a change stands on. Whoever began before that waits too.
#[tokio::test]
async fn a_change_that_began_waits_once_it_stands_on_another() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &[("data", "nothing"), ("page", "nothing")]).await?;
    let page = first_of(&desk, &task, "page").await?;
    let begun = done(desk.start(&task, page).await?);
    desk.store.fence(&begun.worker).await?;
    assert!((desk.store.end_run(&begun.worker, Ending::Stopped, "", None)).await?);
    assert_eq!(desk.phases(&task).await?[page].1, Status::Stopped);

    approved(&desk, &task, &[("data", "nothing"), ("page", "data")]).await?;
    let below = Refusal::PhaseBlocked(Blocker::ChangeBelow);
    assert_eq!(why(desk.start(&task, page).await?), Some(below));
    let data = builds(&desk, &task, "data").await?;
    desk.store.report(repository(&task, &data, true)).await?;
    done(desk.start(&task, page).await?);
    Ok(())
}

/// The flag is about all of the task, so nobody says with it that something of it is merged.
#[tokio::test]
async fn a_yes_to_the_flag_says_of_no_change_that_it_is_merged() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &[("data", "nothing"), ("page", "nothing")]).await?;
    let results = [
        builds(&desk, &task, "data").await?,
        builds(&desk, &task, "page").await?,
    ];
    done(desk.set(&task, Some("alarms"), &[]).await?.unwrap());
    let says = async |result: &str| -> Result<_> {
        let words = desk.plan(&task).await?.words;
        let says = Says {
            result: Some(result),
            flag: Some("alarms"),
            newest: words.iter().map(|word| word.at).max().unwrap_or(0),
            point: Point::FlagEveryone,
            reached: true,
            note: "",
        };
        desk.store.say(tap(), &task, says).await
    };
    desk.store
        .report(repository(&task, &results[1], true))
        .await?;
    let no = says(&results[1]).await?.unwrap_err();
    assert_eq!(no, NotTheirs::NotMerged);
    let merged = desk.plan(&task).await?.merged;
    assert_eq!(merged.len(), 1, "{merged:?}");
    desk.store
        .report(repository(&task, &results[0], true))
        .await?;
    // The page of any of them can say it.
    done(says(&results[0]).await?.expect("all of it is merged"));
    let plan = desk.plan(&task).await?;
    let owner = plan
        .words
        .iter()
        .filter(|word| matches!(word.by, Speaker::Owner(_)));
    let owner: Vec<_> = owner.map(|word| word.point).collect();
    assert_eq!(owner, [Point::FlagSome, Point::FlagEveryone]);
    assert_eq!(plan.stage, Stage::Done);
    Ok(())
}

/// The flag is about all changes, so neither their order nor which of them is the last one says what counts.
#[tokio::test]
async fn the_last_word_about_the_flag_counts_in_every_order_of_the_changes() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    let ab = [("data", "nothing"), ("page", "nothing")];
    approved(&desk, &task, &ab).await?;
    let mut results = Vec::new();
    for (name, _) in ab {
        let result = builds(&desk, &task, name).await?;
        desk.store.report(repository(&task, &result, true)).await?;
        results.push(result);
    }
    done(desk.set(&task, Some("alarms"), &[]).await?.unwrap());
    done(desk.say(&task, Point::FlagEveryone, true).await?.unwrap());
    assert_eq!(desk.plan(&task).await?.stage, Stage::Done);

    approved(&desk, &task, &[ab[1], ab[0]]).await?;
    assert_eq!(desk.plan(&task).await?.stage, Stage::Done, "only the order");
    done(desk.say(&task, Point::FlagEveryone, false).await?.unwrap());
    for order in [ab, [ab[1], ab[0]]] {
        approved(&desk, &task, &order).await?;
        assert_eq!(desk.plan(&task).await?.stage, Stage::OnItsWay);
    }
    // One of them is built again since, and nobody said yet that the flag is on for that.
    done(desk.say(&task, Point::FlagEveryone, true).await?.unwrap());
    assert_eq!(desk.plan(&task).await?.stage, Stage::Done);
    let later = "UPDATE result_decisions SET turn=(SELECT last+1 FROM clock) WHERE result=?";
    let later = sqlx::query(later).bind(&results[0]);
    later.execute(&desk.raw).await?;
    let words = desk.plan(&task).await?.words;
    assert!(
        words.iter().all(|word| word.point == Point::Merged),
        "{words:?}"
    );
    Ok(())
}

/// It was one of two, so its page says of it alone whether it is merged, and that is the only way to say it.
#[tokio::test]
async fn a_yes_to_the_flag_merges_no_change_that_is_left_alone() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    let ab = [("data", "nothing"), ("page", "nothing")];
    approved(&desk, &task, &ab).await?;
    let result = builds(&desk, &task, "data").await?;
    approved(&desk, &task, &ab[..1]).await?;
    done(desk.set(&task, Some("alarms"), &[]).await?.unwrap());
    let said = desk.say(&task, Point::FlagEveryone, true).await?;
    assert_eq!(said.unwrap_err(), NotTheirs::NotMerged);
    assert!(desk.plan(&task).await?.merged.is_empty());
    done(desk.say(&task, Point::Merged, true).await?.unwrap());
    assert_eq!(desk.plan(&task).await?.merged, [result]);
    done(desk.say(&task, Point::FlagEveryone, true).await?.unwrap());
    assert_eq!(desk.plan(&task).await?.stage, Stage::Done);
    Ok(())
}

/// The owner read that one is still built, or that no pull request of it stays open.
#[tokio::test]
async fn an_approval_is_for_what_becomes_of_each_change_as_it_was_shown() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &THREE).await?;
    let data = builds(&desk, &task, "data").await?;
    let seen = writes(&desk, &task, &design(&THREE)).await?;
    desk.store.report(repository(&task, &data, true)).await?;
    let old = why(approve(&desk, &task, &seen, None).await?);
    assert_eq!(old, Some(Refusal::Outdated), "it is merged already");

    let watch = builds(&desk, &task, "watch").await?;
    let seen = writes(&desk, &task, &design(&THREE[..2])).await?;
    assert_eq!(
        (&seen.merged, &seen.stay),
        (&vec![format!("{task}-1")], &vec![])
    );
    let sent = |state: &str| {
        format!(
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
                files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,line)
            VALUES ('home','s1','{task}','{watch}','github','','',0,'','','','','','','','',1,'','',
                {state},'{task}-3')"
        )
    };
    sqlx::query(&sent("'half',NULL,NULL"))
        .execute(&desk.raw)
        .await?;
    assert_eq!(desk.store.half_sendings("home").await?.len(), 1);
    let old = why(approve(&desk, &task, &seen, None).await?);
    assert_eq!(old, Some(Refusal::Outdated), "something of it may be there");
    let halfway = writes(&desk, &task, &design(&THREE[..2])).await?;
    assert_eq!(halfway.stay, [(format!("{task}-3"), None)]);
    sqlx::query("UPDATE sendings SET state='opened', request_there='yes', number=8, stood='open'")
        .execute(&desk.raw)
        .await?;
    let old = why(approve(&desk, &task, &halfway, None).await?);
    assert_eq!(old, Some(Refusal::Outdated), "its pull request stays open");
    let seen = writes(&desk, &task, &design(&THREE[..2])).await?;
    assert_eq!(seen.stay, [(format!("{task}-3"), Some(8))]);
    done(approve(&desk, &task, &seen, None).await?);

    sqlx::query("UPDATE sendings SET state='half', request_there='no', number=NULL, stood=NULL")
        .execute(&desk.raw)
        .await?;
    let half = desk.store.half_sendings("home").await?;
    assert_eq!(half, [], "nobody finishes what the design left out");
    Ok(())
}

/// An approval ends both waits. Only one change had already gone on without its review.
#[tokio::test]
async fn each_change_keeps_why_it_stopped_waiting_after_another_approval() -> Result<()> {
    use orchard_store::{Saving, Waiting, WaitsFor};

    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    sqlx::query("UPDATE phases SET read_only=1 WHERE position>1")
        .execute(&desk.raw)
        .await?;
    let both = [("data", "nothing"), ("watch", "nothing")];
    approved(&desk, &task, &both).await?;
    let store = &desk.store;
    let mut expected = BTreeMap::new();
    for (name, _) in both {
        let first = first_of(&desk, &task, name).await?;
        accepts(&desk, &task, &done(desk.start(&task, first).await?)).await?;
        let run = done(desk.start(&task, first + 1).await?).worker;
        let mut request = outside::letter(name, &task);
        request.about.phase = Some(&run.phase);
        let artifact = outside::link(store, "home", request).await?.artifact;
        outside::see(store, "home", &artifact, 1, &outside::Letter::default()).await?;
        let on = [WaitsFor {
            artifact,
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
            store.wait_for(&run, saving, &on, 7, 1).await?,
            Waiting::Began
        );
        store.confirm_stopped(&run).await?;
        let why = if name == "watch" {
            let rest = lines(&desk, &task).await?[1].rest.clone().unwrap();
            done(store.leave_out(tap(), &task, &rest).await?);
            "You went on without this phase meanwhile."
        } else {
            "You approved another brief meanwhile."
        };
        expected.insert(run.phase, why.to_string());
    }
    approved(&desk, &task, &both).await?;
    let waits = store.news_waits("home", Some(&task)).await?;
    let ended: BTreeMap<_, _> = waits
        .into_iter()
        .map(|w| (w.phase, w.why.unwrap()))
        .collect();
    assert_eq!(ended, expected);
    assert!(store.to_continue("home").await?.is_empty());
    Ok(())
}

/// The owner went on without the reviews of two changes. One is merged since, and the other one was taken
/// out while its pull request was open.
#[tokio::test]
async fn what_was_accepted_without_its_last_steps_stays_so_once_nobody_works_on_it() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    sqlx::query("UPDATE phases SET read_only=1 WHERE position>1")
        .execute(&desk.raw)
        .await?;
    approved(&desk, &task, &[("data", "nothing"), ("watch", "nothing")]).await?;
    let mut results = vec![];
    for name in ["data", "watch"] {
        let first = first_of(&desk, &task, name).await?;
        results.push(accepts(&desk, &task, &done(desk.start(&task, first).await?)).await?);
        let lines = lines(&desk, &task).await?;
        let line = lines.iter().find(|line| line.name.as_deref() == Some(name));
        let rest = line.unwrap().rest.clone().unwrap();
        done(desk.store.leave_out(tap(), &task, &rest).await?);
    }
    desk.store
        .report(repository(&task, &results[0], true))
        .await?;
    sqlx::query(
        "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
            files,author,title,text,credit,at,sent_by,commit_id,state,line,request_there,number,stood)
        VALUES ('home','x',?1,?2,'github','github.com','tide/timer',0,'main','b','','','','','','',1,
            '','','opened',?1||'-2','yes',8,'open')",
    )
    .bind(&task)
    .bind(&results[1])
    .execute(&desk.raw)
    .await?;
    let followed = async || desk.store.open_sendings("home", &desk.project).await;
    let has = async || -> Result<Vec<Option<String>>> {
        // The page of a change that is out has none, so this asks what a merge counts for.
        let sql = "SELECT (SELECT r.result FROM task_results r WHERE r.line=l.id)
            FROM lines l WHERE l.task=? ORDER BY l.id";
        sqlx::query_scalar(sql)
            .bind(&task)
            .fetch_all(&desk.raw)
            .await
    };

    approved(&desk, &task, &[("data", "nothing"), ("page", "nothing")]).await?;
    assert_eq!(
        told(&desk, &task).await?,
        ["1 data merged", "3 page", "2 watch out"]
    );
    let both = [Some(results[0].clone()), Some(results[1].clone()), None];
    assert_eq!(has().await?, both);
    // Only what is merged is left in the design, and that needs no yes again.
    approved(&desk, &task, &[("data", "nothing")]).await?;
    assert_eq!(has().await?, both);
    let left = "SELECT id FROM left_out_now WHERE line=?1||'-2'";
    let left: String = sqlx::query_scalar(left)
        .bind(&task)
        .fetch_one(&desk.raw)
        .await?;
    let back = desk.store.bring_back(tap(), &task, &left).await?;
    assert_eq!(why(back), Some(Refusal::Outdated), "nobody works on it");
    // The task is merged without it, and its pull request stays open.
    assert_eq!(followed().await?.len(), 1);

    // Somebody merged it in the meantime, so nothing of it is done again.
    desk.store
        .report(repository(&task, &results[1], true))
        .await?;
    assert!(followed().await?.is_empty());
    approved(&desk, &task, &[("data", "nothing"), ("watch", "nothing")]).await?;
    let now = ["1 data merged", "2 watch merged", "3 page out"];
    assert_eq!(told(&desk, &task).await?, now);
    assert_eq!(
        desk.store
            .task("home", &task)
            .await?
            .unwrap()
            .summary
            .plan
            .stage,
        Stage::Done
    );
    Ok(())
}

/// What stands outside of a change is for its own steps, and then for the owner. The same for the words of
/// the owner to the one who built it.
#[tokio::test]
async fn the_agent_of_the_next_change_hears_nothing_that_was_for_the_last_one() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &[("data", "nothing"), ("page", "nothing")]).await?;
    let first = done(desk.start(&task, 0).await?);
    let receiver = Receiver {
        generation: 1,
        working: true,
        outdates: None,
    };
    let note = (desk.store).note(tap(), &first.worker.phase, "The data only.", 1, receiver);
    done(note.await?);
    let result = accepts(&desk, &task, &first).await?;
    for at in 1..3 {
        accepts(&desk, &task, &done(desk.start(&task, at).await?)).await?;
    }
    let sql = "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
            files,author,title,text,credit,at,sent_by,commit_id,state,request_there,number,stood,line)
        VALUES ('home','s1',?1,?2,'github','','',0,'','','','','','','','',1,'','','opened','yes',7,'open',
            ?1||'-1')";
    let sent = sqlx::query(sql).bind(&task).bind(&result);
    sent.execute(&desk.raw).await?;
    let mut its = outside::letter("7", &task);
    let address = Some("https://github.com/tide/timer/pull/7");
    its.link = address;
    let ids = outside::link(&desk.store, "home", its).await?;
    sqlx::query("UPDATE sendings SET artifact=?")
        .bind(&ids.artifact)
        .execute(&desk.raw)
        .await?;
    let whose = "SELECT phase FROM link_phases WHERE artifact=?";
    let whose: Option<String> = sqlx::query_scalar(whose)
        .bind(&ids.artifact)
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(whose, None, "the owner hears it");
    // Somebody links it once more, under another artifact type and to a step of the other change.
    let phases = desk
        .store
        .task("home", &task)
        .await?
        .unwrap()
        .summary
        .phases;
    let mut again = outside::letter("seven", &task);
    again.link = address;
    (again.kind, again.about.phase) = ("card", Some(phases[3].id.as_str()));
    let twin = outside::link(&desk.store, "home", again).await?.artifact;
    let whose: Vec<Option<String>> = sqlx::query_scalar("SELECT phase FROM link_phases")
        .fetch_all(&desk.raw)
        .await?;
    assert_eq!(
        whose,
        [None, None],
        "it is the pull request of the first one"
    );
    let others = async |at: usize| desk.store.of_other_changes("home", &phases[at].id).await;
    assert_eq!(others(0).await?, BTreeSet::new());
    assert_eq!(others(3).await?, BTreeSet::from([ids.artifact, twin]));

    let next = done(desk.start(&task, 3).await?);
    let told = desk.store.told_before(&next.worker).await?;
    assert!(told.is_empty(), "{told:?}");
    let back = sqlx::query("UPDATE workers SET state='active' WHERE phase=?");
    let back = back.bind(&first.worker.phase).execute(&desk.raw).await;
    let back = back.unwrap_err().to_string();
    assert!(back.contains("a worker of their own"), "{back}");
    Ok(())
}

#[tokio::test]
async fn a_wait_names_the_open_pull_request_even_when_the_first_one_merged() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &[("data", "nothing"), ("page", "nothing")]).await?;
    let next = desk.ready("Install").await?;
    done(desk.set(&next, None, &[on(&task)]).await?.unwrap());
    for (name, state, number) in [("data", "merged", 7), ("page", "open", 8)] {
        let result = builds(&desk, &task, name).await?;
        let row =
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,
            parent,files,author,title,text,credit,at,sent_by,commit_id,state,number,stood,
            branch_there,request_there,line)
            SELECT r.space,?1,p.task,r.id,'github','github.com','tide/timer',0,'main',?1,'base',
                r.files,'Kim','Alarms','','',1,'owner',?1,'opened',?2,?3,'yes','yes',p.line
            FROM results r JOIN phases p ON r.space=p.space AND r.phase=p.id WHERE r.id=?4";
        sqlx::query(row)
            .bind(name)
            .bind(number)
            .bind(state)
            .bind(result)
            .execute(&desk.raw)
            .await?;
    }
    let says = desk.plan(&next).await?.says.unwrap();
    assert!(says.contains("Orchard asks GitHub once a minute"), "{says}");
    sqlx::query("UPDATE sendings SET stood='merged' WHERE number=8")
        .execute(&desk.raw)
        .await?;
    let says = desk.plan(&next).await?.says.unwrap();
    assert!(says.contains("GitHub says that"), "{says}");
    Ok(())
}

#[tokio::test]
async fn the_next_step_waits_only_for_its_own_change() -> Result<()> {
    let (desk, task) = starts_with_one_retry().await?;
    let due = desk.store.to_start("home").await?.remove(0);
    let order = Order {
        plan: desk.plan(&task).await?.version,
        ..order()
    };
    let worker = desk
        .store
        .start_approved("home", &due.phase, "base", order, Some("Pat"))
        .await?
        .unwrap();
    let before = desk.plan(&task).await?.starts.unwrap().says;
    assert!(
        before.starts_with("Verify starts by itself with Codex once Implement is accepted."),
        "{before}"
    );
    accepts(&desk, &task, &worker).await?;
    let after = desk.plan(&task).await?.starts.unwrap().says;
    assert!(
        after.starts_with("Verify starts by itself with Codex."),
        "{after}"
    );
    let steps = desk.phases(&task).await?;
    assert_eq!(desk.store.to_start("home").await?[0].phase, steps[1].0);
    Ok(())
}

async fn starts_with_one_retry() -> Result<(Desk, String)> {
    starts_on(None).await
}

#[tokio::test]
async fn a_new_change_needs_a_choice_for_steps_that_the_first_already_finished() -> Result<()> {
    choices_for_new_change(false).await
}

#[tokio::test]
async fn a_merged_change_only_lends_its_steps_to_the_new_change() -> Result<()> {
    choices_for_new_change(true).await
}

async fn choices_for_new_change(merged: bool) -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    if merged {
        sqlx::query("UPDATE phases SET read_only=1 WHERE position>1")
            .execute(&desk.raw)
            .await?;
    }
    approved(&desk, &task, &[("data", "nothing")]).await?;
    if merged {
        let result = accepts(&desk, &task, &done(desk.start(&task, 0).await?)).await?;
        let rest = lines(&desk, &task).await?[0].rest.clone().unwrap();
        done(desk.store.leave_out(tap(), &task, &rest).await?);
        desk.store.report(repository(&task, &result, true)).await?;
    } else {
        desk.accept(&task, 0).await?;
    }
    let seen = writes(
        &desk,
        &task,
        &design(&[("data", "nothing"), ("page", "nothing")]),
    )
    .await?;
    let phases: Vec<_> = desk
        .phases(&task)
        .await?
        .into_iter()
        .enumerate()
        .map(|(i, phase)| (phase.0, i64::from(i == 0)))
        .collect();
    let from = desk.starts_from().await?;
    let store = &desk.store;
    store
        .save_account("home", "other", "Other", orchard_core::AccountKind::Codex)
        .await?;
    done(
        store
            .set_budget(
                tap(),
                "other",
                orchard_core::Budget::NoLimit,
                orchard_core::Budget::NotSet,
            )
            .await?,
    );
    let agents: Vec<_> = phases
        .iter()
        .enumerate()
        .map(|(i, (phase, _))| orchard_store::StepAgent {
            same_model: false,
            phase: phase.clone(),
            account: "other".into(),
            policy: order().policy,
            signed_in: Some("Sam".into()),
            asks: orchard_store::Asks {
                model: Some(format!("model-{i}")),
                effort: None,
            },
        })
        .collect();
    let starts = ByItself {
        agents: &agents,
        phases: &phases,
        account: "codex",
        policy: order().policy,
        signed_in: Some("Pat"),
        before: StartsShown::default(),
        asks: &orchard_store::Asks::NOTHING,
        pause: desk.sees(&task).await?,
        keep: false,
        starts_from: &from,
        tries: 1,
        checks_accept: None,
        request_checks: false,
    };
    let request = tap();
    let missing = ByItself {
        agents: &agents[1..],
        phases: &phases[1..],
        ..starts
    };
    let wrong = approval(&desk, &task, &seen, Some(missing)).await?;
    assert!(matches!(
        store.approve(request, &task, wrong).await?,
        Tapped::Refused(Refusal::Outdated)
    ));
    assert!(!store.was_made(request).await?);
    assert_eq!(desk.phases(&task).await?.len(), 3);
    assert!(store.to_start("home").await?.is_empty());
    let complete = approval(&desk, &task, &seen, Some(starts)).await?;
    done(store.approve(request, &task, complete).await?);
    let steps = desk.phases(&task).await?;
    let plan = desk.plan(&task).await?.starts.unwrap();
    let first = if merged { 3 } else { 1 };
    assert_eq!(plan.upcoming.len(), 6 - first);
    for (i, step) in steps.iter().enumerate().skip(first) {
        let chosen = plan.upcoming.iter().find(|a| a.phase == step.0).unwrap();
        assert_eq!(chosen.agent.account, "other");
        assert_eq!(chosen.agent.asks, agents[i % 3].asks);
    }
    Ok(())
}

#[tokio::test]
async fn the_step_agent_applies_to_every_change_in_the_approval() -> Result<()> {
    let (desk, task) = starts_on(Some("other")).await?;
    let steps = desk.phases(&task).await?;
    let plan = desk.plan(&task).await?.starts.unwrap();
    let picked: Vec<_> = plan
        .upcoming
        .iter()
        .filter(|a| a.agent.account == "other")
        .map(|a| (&a.phase, a.agent.asks.model.as_deref()))
        .collect();
    assert_eq!(picked, [0, 3, 6].map(|i| (&steps[i].0, Some("chosen"))));
    for at in [0, 0, 6] {
        let due = desk.store.to_start("home").await?.remove(0);
        assert_eq!(due.phase, steps[at].0);
        assert_eq!(
            (
                due.account.as_str(),
                due.signed_in.as_deref(),
                due.asks.model.as_deref()
            ),
            ("other", Some("Sam"), Some("chosen"))
        );
        let order = Order {
            plan: desk.plan(&task).await?.version,
            account: &due.account,
            asks: &due.asks,
            ..order()
        };
        let one = desk
            .store
            .start_approved("home", &due.phase, "base", order, Some("Sam"))
            .await?
            .unwrap();
        desk.store.runs_for(&one.worker, "Sam").await?;
        assert!(
            desk.store
                .end_run_for(
                    &one.worker,
                    Ending::Failed,
                    Some(orchard_store::Reason::NoResult),
                    "",
                    None
                )
                .await?
        );
        desk.store.confirm_stopped(&one.worker).await?;
    }
    // The first change spent its retry. The last change still needs a sign-in for its own.
    desk.store
        .observed_person("home", "other", orchard_store::SignIn::Out)
        .await?;
    let held: i64 = sqlx::query_scalar("SELECT unidentified FROM beforehand_phases WHERE phase=?")
        .bind(&steps[6].0)
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(held, 1);
    assert!(desk.store.to_start("home").await?.is_empty());
    desk.store
        .observed_person(
            "home",
            "other",
            orchard_store::SignIn::In(Some("Sam".into())),
        )
        .await?;
    assert_eq!(desk.store.to_start("home").await?[0].phase, steps[6].0);
    Ok(())
}

async fn starts_on(account: Option<&str>) -> Result<(Desk, String)> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    let seen = writes(&desk, &task, &design(&THREE)).await?;
    let phases = desk.phases(&task).await?;
    let phases: Vec<_> = phases.iter().map(|phase| (phase.0.clone(), 0)).collect();
    let from = desk.starts_from().await?;
    let mut agents = vec![];
    if let Some(account) = account {
        desk.store
            .save_account("home", account, "Other", orchard_core::AccountKind::Codex)
            .await?;
        done(
            desk.store
                .set_budget(
                    tap(),
                    account,
                    orchard_core::Budget::NoLimit,
                    orchard_core::Budget::NotSet,
                )
                .await?,
        );
        agents.push(orchard_store::StepAgent {
            same_model: false,
            phase: phases[0].0.clone(),
            account: account.into(),
            policy: order().policy,
            signed_in: Some("Sam".into()),
            asks: orchard_store::Asks {
                model: Some("chosen".into()),
                effort: None,
            },
        });
    }
    let starts = ByItself {
        agents: &agents,
        checks_accept: None,
        request_checks: false,
        account: "codex",
        phases: &phases,
        policy: order().policy,
        signed_in: Some("Pat"),
        before: StartsShown::default(),
        asks: &orchard_store::Asks::NOTHING,
        pause: desk.sees(&task).await?,
        keep: false,
        starts_from: &from,
        tries: 1,
    };
    done(approve(&desk, &task, &seen, Some(starts)).await?);
    Ok((desk, task))
}

/// Each change gets its own retry. A retry has priority over beginning the next change.
#[tokio::test]
async fn one_retry_for_each_change_is_neither_shared_nor_renewed() -> Result<()> {
    let (desk, task) = starts_with_one_retry().await?;
    let steps = desk.phases(&task).await?;
    let store = &desk.store;
    let again = async |at: usize| -> Result<()> {
        let phase = &steps[at].0;
        for turn in 0..2 {
            let due = store.to_start("home").await?;
            assert_eq!(due.len(), 1);
            assert_eq!(&due[0].phase, phase);
            let order = Order {
                plan: desk.plan(&task).await?.version,
                ..order()
            };
            let one = store
                .start_approved("home", phase, "base", order, Some("Pat"))
                .await?
                .unwrap();
            store.runs_for(&one.worker, "Pat").await?;
            let no = Some(orchard_store::Reason::NoResult);
            assert!(
                store
                    .end_run_for(&one.worker, Ending::Failed, no, "", None)
                    .await?
            );
            store.confirm_stopped(&one.worker).await?;
            let view = store.task("home", &task).await?.unwrap();
            let tries = &view.summary.phases[at].tries;
            assert_eq!((tries.used, tries.allowed), (turn, 1));
            if turn == 1 {
                assert_eq!(tries.all[0].n, 1);
                assert!(!tries.is_due());
            } else {
                assert!(tries.is_due(), "{tries:?}");
            }
        }
        Ok(())
    };
    again(0).await?;
    let next = desk.plan(&task).await?.starts.unwrap();
    assert_eq!(next.used, 0);
    assert!(next.says.contains("once at most"), "{}", next.says);
    again(6).await?;
    assert!(store.to_start("home").await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_later_step_waits_once_its_change_stands_on_an_open_one() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.task("Alarms").await?;
    approved(&desk, &task, &[("data", "nothing"), ("page", "nothing")]).await?;
    let page = first_of(&desk, &task, "page").await?;
    accepts(&desk, &task, &done(desk.start(&task, page).await?)).await?;
    approved(&desk, &task, &[("data", "nothing"), ("page", "data")]).await?;
    let next = why(desk.start(&task, page + 1).await?);
    assert!(
        matches!(next, Some(Refusal::PhaseBlocked(Blocker::ChangeBelow))),
        "{next:?}"
    );
    Ok(())
}

#[tokio::test]
async fn leaving_the_rest_of_one_change_keeps_what_follows_a_limit_of_another() -> Result<()> {
    use orchard_store::{Asks, KnownAs, NewLimitChoice, NextAfterLimit};
    for leaves in [false, true] {
        let desk = Desk::open().await?;
        let task = desk.ready("Alarms").await?;
        sqlx::query("UPDATE phases SET read_only=1 WHERE position>1")
            .execute(&desk.raw)
            .await?;
        desk.another_change(&task).await?;
        desk.accept(&task, 0).await?;
        sqlx::query("UPDATE accounts SET balanced=1")
            .execute(&desk.raw)
            .await?;
        let known = KnownAs {
            own: Some("drew"),
            onto: Some("drew"),
        };
        let reset = NewLimitChoice {
            step: orchard_core::limit::Step::Reset,
            onto: "codex",
            asks: &Asks::NOTHING,
            person: Some("drew"),
            onto_person: Some("drew"),
            known,
        };
        done(
            desk.store
                .choose_at_limit(tap(), "codex", StartsShown::default(), Some(reset))
                .await?,
        );
        let second = done(desk.start(&task, 3).await?);
        desk.store.runs_for(&second.worker, "drew").await?;
        let soon: i64 = sqlx::query_scalar("SELECT unixepoch()+1800")
            .fetch_one(&desk.raw)
            .await?;
        desk.store
            .end_run(&second.worker, Ending::Failed, "Limit", Some(soon))
            .await?;
        desk.store.confirm_stopped(&second.worker).await?;
        if leaves {
            let rest = lines(&desk, &task).await?.remove(0).rest.unwrap();
            done(desk.store.leave_out(tap(), &task, &rest).await?);
        }
        let view = desk.store.task("home", &task).await?.unwrap();
        let next = view.summary.phases[3].after_limit.clone().unwrap().next;
        assert!(
            matches!(next, NextAfterLimit::GoesOn(_)),
            "leaves {leaves}: {next:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn an_old_approval_never_adopts_a_flag_from_the_text_on_upgrade() -> Result<()> {
    let mut desk = Desk::open().await?;
    let task = desk.task("Menu").await?;
    desk.approve(&task).await?;
    let line = only_line(&desk.store, &task).await?.id;
    // In data 107 this block was ordinary prose.
    sqlx::query("UPDATE revisions SET text=? WHERE task=?")
        .bind("```behind\nflag: menu\nruns in: shop\n```")
        .bind(&task)
        .execute(&desk.raw)
        .await?;
    sqlx::raw_sql("DROP TABLE change_flags; PRAGMA user_version=107;")
        .execute(&desk.raw)
        .await?;
    desk.restart().await?;
    assert!(desk.store.flag_of_change("home", &line).await?.is_none());
    desk.approve_again(&task, (1, 1), &[], None).await?;
    assert!(desk.store.flag_of_change("home", &line).await?.is_none());
    Ok(())
}
