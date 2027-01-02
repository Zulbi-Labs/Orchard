//! What the owner's rules let happen outside rests for a task that came back: they took it up again, or opened its
//! complete initiative again. So nothing leaves in the moment after that tap. A rule that would act asks the owner
//! instead, and one more tap lets the rules act for the task again. That tap is for what its list named. What a rule could
//! have done in that moment and the list did not name still asks, see [`still_asks`], so nobody has to find out why the
//! list was not complete. See decision 003.

use std::collections::BTreeSet;

use sqlx::{Result, SqliteConnection};

use crate::{
    Store,
    artifact_actions::{ActionWords, same_question},
    commands::{Refusal, Tap, Tapped, Touches},
    sendings,
    tasks::project_of,
    values::{from_json, json},
    wishes,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameBack {
    TakenUp,
    OpenedAgain,
}

impl CameBack {
    pub(crate) const ALL: [Self; 2] = [Self::TakenUp, Self::OpenedAgain];

    /// Why a rule asks, for the owner. The questions of a right to open are found by it again.
    pub fn says(self) -> &'static str {
        match self {
            Self::TakenUp => "You took this task up again, so your rules ask you first.",
            Self::OpenedAgain => {
                "You opened the initiative of this task again, so your rules ask you first."
            }
        }
    }
}

/// One of the things that rules would do now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Would {
    Act {
        title: String,
        /// What is different after it, in the words of its artifact type.
        changes: String,
        artifact: String,
        /// The title of that.
        on: String,
        /// An agent proposed it, so nothing happens at once. It still waits for the owner's yes.
        still_asks: bool,
    },
    /// Open something new for the work.
    Open {
        /// An agent asked for it, so it still waits for the owner's yes too.
        still_asks: bool,
    },
    /// Go on with the opening that was cut short, or that is on its way and stops at its next step.
    GoOn,
}

/// A task for which rules rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestView {
    pub task: String,
    pub title: String,
    /// On the one clock. Coming back once more is another rest.
    pub since: i64,
    pub because: CameBack,
    /// Its project is paused. Rules ask nothing new then, so nobody can say what would happen, and no tap counts.
    pub paused: bool,
    /// What happens at once when they act again, each with the ID of its question. Equal questions have the same.
    pub then: Vec<(String, Would)>,
}

#[derive(Clone, Copy, Debug)]
pub enum RestsAt<'a> {
    Task(&'a str),
    /// Every task of it.
    Initiative(&'a str),
    /// Every task that has it.
    Artifact(&'a str),
}

/// A [`RestView`] as it was on screen.
#[derive(Clone, Debug)]
pub struct LetAct {
    pub task: String,
    pub since: i64,
    pub then: BTreeSet<String>,
}

/// From now on rules rest for this task.
pub(crate) async fn rest(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    at: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO resting_rules(space,task,at,began) VALUES (?1,?2,?3,?3)
        ON CONFLICT (space,task) DO UPDATE SET at=excluded.at, initiative=NULL",
    )
    .bind(space)
    .bind(task)
    .bind(at)
    .execute(tx)
    .await?;
    Ok(())
}

/// The same for all tasks of an initiative that is opened again. A flag of theirs stands still too, until the owner
/// lets it go on. Nobody has it yet, or the initiative could not have been completed.
pub(crate) async fn rest_all(
    tx: &mut SqliteConnection,
    space: &str,
    initiative: &str,
    at: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO resting_rules(space,task,at,began,initiative)
        SELECT space,task,?3,?3,initiative FROM members WHERE space=?1 AND initiative=?2
        ON CONFLICT (space,task) DO UPDATE SET at=excluded.at, initiative=excluded.initiative",
    )
    .bind(space)
    .bind(initiative)
    .bind(at)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE rollouts SET paused=turn+1, turn=turn+1 WHERE space=?1 AND ended IS NULL AND paused IS NULL
        AND task IN (SELECT task FROM members WHERE space=?1 AND initiative=?2)",
    )
    .bind(space)
    .bind(initiative)
    .execute(tx)
    .await?;
    Ok(())
}

/// **The one question.** Whether rules rest for this task now, and why. Whoever acts without a tap asks it in the
/// transaction that writes that down, and again right before anything leaves.
pub(crate) async fn came_back(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Option<CameBack>> {
    let row: Option<bool> = sqlx::query_scalar(
        "SELECT initiative IS NOT NULL FROM resting_rules WHERE space=? AND task=?",
    )
    .bind(space)
    .bind(task)
    .fetch_optional(tx)
    .await?;
    Ok(row.map(why))
}

fn why(opened: bool) -> CameBack {
    match opened {
        true => CameBack::OpenedAgain,
        false => CameBack::TakenUp,
    }
}

/// Nobody knows how this artifact is now: it was never read, or its place does not answer. One that is gone is known to be.
macro_rules! unread {
    () => {
        "(a.gone=0 AND (a.why IS NOT NULL OR a.read_at IS NULL))"
    };
}

/// What a rule would do by itself.
#[derive(Clone, Copy)]
pub(crate) enum ByItself<'a> {
    /// This action at this artifact.
    Act(&'a str, &'a str),
    /// Open something for this result.
    Open { line: &'a str, result: &'a str },
}

impl<'a> ByItself<'a> {
    fn at(self) -> (&'a str, &'a str, &'a str, &'a str) {
        match self {
            Self::Act(artifact, action) => (artifact, action, "", ""),
            Self::Open { line, result } => ("", "", line, result),
        }
    }
}

/// **The same question for what happens by itself.** After the tap that lets rules act, it is also yes for what the owner
/// did not see and what could have happened already then: the artifact is as it was, and the rule was there. So it asks for
/// itself. Once it asked, it waits for the next such tap, whatever is read after that.
pub(crate) async fn still_asks(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    (what, rule): (ByItself<'_>, i64),
) -> Result<Option<CameBack>> {
    Ok(rest_for(tx, space, task, (what, rule)).await?.0)
}

/// An unlisted rule can wake on a new reading only until it asks its own question.
pub(crate) async fn rest_for(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    (what, rule): (ByItself<'_>, i64),
) -> Result<(Option<CameBack>, bool)> {
    if let Some(because) = came_back(tx, space, task).await? {
        return Ok((Some(because), false));
    }
    let (artifact, action, line, result) = what.at();
    let row: Option<(bool, bool)> = sqlx::query_as(
        "WITH unlisted AS (
            SELECT initiative, artifact, result, stands,
                EXISTS (SELECT 1 FROM json_each(asked) WHERE value=?4)
                    OR (artifact<>'' AND coalesce(?5<=uncertain_through,0)) AS pinned
            FROM still_resting
            WHERE space=?1 AND task=?2 AND artifact=?3 AND line=?7 AND ?5<=rules
                AND NOT EXISTS (SELECT 1 FROM json_each(seen) WHERE value=?4))
        SELECT initiative IS NOT NULL, artifact<>'' AND NOT pinned FROM unlisted
        WHERE pinned OR iif(artifact='', result=?6, stands<>'other')",
    )
    .bind(space)
    .bind(task)
    .bind(artifact)
    .bind(action)
    .bind(rule)
    .bind(result)
    .bind(line)
    .fetch_optional(tx)
    .await?;
    Ok(row.map_or((None, false), |(opened, changes)| {
        (Some(why(opened)), changes)
    }))
}

/// The same for one more try of what a right began to send. The owner did not see it on the list, because the try of then
/// was past the point at which anything holds it back.
pub(crate) async fn still_asks_to_try(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    sending: &str,
) -> Result<Option<CameBack>> {
    if let Some(because) = came_back(tx, space, task).await? {
        return Ok(Some(because));
    }
    let row: Option<bool> = sqlx::query_scalar(
        "SELECT initiative IS NOT NULL FROM still_resting WHERE space=? AND task=? AND artifact='' AND sending=?",
    )
    .bind(space)
    .bind(task)
    .bind(sending)
    .fetch_optional(tx)
    .await?;
    Ok(row.map(why))
}

/// `sending` may have opened this artifact before the owner let their rules act for the task again, and only now it is
/// linked. So no list could name what rules would do there, and they still ask.
pub(crate) async fn linked_late(
    tx: &mut SqliteConnection,
    space: &str,
    (task, sending): (&str, &str),
    artifact: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO still_resting(space,task,artifact,at,initiative,stands,rules)
        SELECT space, task, ?4, at, initiative, 'unread', rules FROM still_resting
        WHERE space=?1 AND task=?2 AND artifact='' AND opened=?3
        ON CONFLICT DO NOTHING",
    )
    .bind(space)
    .bind(task)
    .bind(sending)
    .bind(artifact)
    .execute(tx)
    .await?;
    Ok(())
}

/// A rule asked the owner about this action there, or about opening this change.
pub(crate) async fn asked_there(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    what: ByItself<'_>,
) -> Result<()> {
    let (artifact, action, line, _) = what.at();
    sqlx::query(
        "UPDATE still_resting SET asked=json_insert(asked,'$[#]',?4) WHERE space=?1 AND task=?2 AND artifact=?3
            AND line=?5 AND NOT EXISTS (SELECT 1 FROM json_each(asked) WHERE value=?4)",
    )
    .bind(space)
    .bind(task)
    .bind(artifact)
    .bind(action)
    .bind(line)
    .execute(tx)
    .await?;
    Ok(())
}

/// A look read this artifact. Only that says that it is another one than at the tap: its
/// `reading` also goes on with what Orchard did itself.
pub(crate) async fn looked(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    differs: bool,
    older: bool,
) -> Result<()> {
    // Neither taking an old state nor returning from it proves a change since the tap.
    // Keep the cutoff of that tap even after another look. Only a listed action gets a yes.
    if older {
        sqlx::query(
            "UPDATE still_resting SET uncertain_through=rules
            WHERE space=? AND artifact=? AND stands<>'other'",
        )
        .bind(space)
        .bind(artifact)
        .execute(tx)
        .await?;
        return Ok(());
    }
    sqlx::query(
        "UPDATE still_resting SET stands=iif(stands='unread','same','other')
        WHERE space=? AND artifact=? AND (stands='unread' OR stands='same' AND ?)",
    )
    .bind(space)
    .bind(artifact)
    .bind(differs)
    .execute(tx)
    .await?;
    Ok(())
}

/// Rules act for this task from now on, except for what they did not ask so far, see [`still_asks`].
async fn lets_act(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<()> {
    // Without one that was asked at an earlier reading, because its rule can want something else by now.
    let listed: Vec<(String, String)> = sqlx::query_as(concat!(
        "SELECT DISTINCT x.artifact, x.action FROM artifact_actions x
        JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
        WHERE x.space=? AND x.task=? AND x.by='rule' AND x.state='asks' AND x.rests IS NOT NULL AND x.reading=a.reading AND NOT ",
        unread!()
    ))
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let opens = wishes::asks_for_rest(tx, space, task).await?;
    // They saw that the right opens this work, so what an agent asked for about the same work before does not hold it back.
    for one in &opens {
        if one.by == wishes::WishBy::Rule {
            wishes::answered(tx, space, &one.id).await?;
        }
    }
    let goes_on = sendings::rests(tx, space, task).await?;
    if came_back(tx, space, task).await?.is_some() {
        for sql in [
            "DELETE FROM still_resting WHERE space=?1 AND task=?2",
            "INSERT INTO still_resting(space,task,artifact,at,initiative)
            SELECT r.space, r.task, l.artifact, r.at, r.initiative FROM resting_rules r JOIN artifact_links l
                ON l.space=r.space AND l.task=r.task AND l.ended IS NULL WHERE r.space=?1 AND r.task=?2",
            "INSERT INTO still_resting(space,task,artifact,at,initiative,result,sending,opened,line)
            SELECT r.space, r.task, '', r.at, r.initiative, coalesce(t.result,s.result), s.id, s.id, l.id
            FROM resting_rules r JOIN lines l ON l.space=r.space AND l.task=r.task
            LEFT JOIN task_results t ON t.space=l.space AND t.line=l.id
            LEFT JOIN sendings s ON s.space=l.space AND s.line=l.id AND s.later IS NULL
                AND s.state<>'set_aside' AND s.artifact IS NULL
            WHERE r.space=?1 AND r.task=?2 AND coalesce(t.result,s.result) IS NOT NULL",
            "DELETE FROM resting_rules WHERE space=?1 AND task=?2",
            LOOKED_AT,
        ] {
            sqlx::query(sql)
                .bind(space)
                .bind(task)
                .bind("")
                .execute(&mut *tx)
                .await?;
        }
    }
    // What surely opened nothing so far, and was not even asked for, is new once it does. The owner's own can be such a one
    // too, and no list names that.
    sqlx::query(
        "UPDATE still_resting SET opened=NULL WHERE space=?1 AND task=?2 AND artifact='' AND opened IN (
            SELECT id FROM sendings WHERE space=?1 AND task=?2 AND request_there='no' AND onto IS NULL
                AND (state='half' OR asked=0))",
    )
    .bind(space)
    .bind(task)
    .execute(&mut *tx)
    .await?;
    let there: BTreeSet<_> = listed.iter().map(|(artifact, _)| artifact).collect();
    for artifact in there {
        sqlx::query(LOOKED_AT)
            .bind(space)
            .bind(task)
            .bind(artifact)
            .execute(&mut *tx)
            .await?;
    }
    for (artifact, action) in &listed {
        sqlx::query(
            "UPDATE still_resting SET seen=json_insert(seen,'$[#]',?4) WHERE space=?1 AND task=?2 AND artifact=?3
                AND NOT EXISTS (SELECT 1 FROM json_each(seen) WHERE value=?4)",
        )
        .bind(space)
        .bind(task)
        .bind(artifact)
        .bind(action)
        .execute(&mut *tx)
        .await?;
    }
    for sending in goes_on {
        sqlx::query(
            "UPDATE still_resting SET sending=NULL WHERE space=? AND task=? AND artifact='' AND sending=?",
        )
        .bind(space)
        .bind(task)
        .bind(sending)
        .execute(&mut *tx)
        .await?;
    }
    // What an agent asked for waits for its own yes.
    for one in opens
        .into_iter()
        .filter(|one| one.by == wishes::WishBy::Rule)
    {
        sqlx::query(
            "DELETE FROM still_resting WHERE space=? AND task=? AND artifact='' AND line=?",
        )
        .bind(space)
        .bind(task)
        .bind(one.line)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// How it stands there at this tap, or at each of them if `?3` is empty. A question that is not on the list goes with the
/// tap too, and its rule asks it again.
const LOOKED_AT: &str = concat!(
    "UPDATE still_resting AS s SET seen=iif(uncertain_through IS NULL,'[]',seen),
    asked=(SELECT json_group_array(DISTINCT x.action) FROM artifact_actions x WHERE x.space=s.space AND x.task=s.task
        AND x.artifact=s.artifact AND x.by='rule' AND x.state='asks' AND x.rests IS NOT NULL),
    rules=coalesce((SELECT max(r.number) FROM action_rules r JOIN tasks t ON t.space=r.space AND t.project=r.project
        WHERE t.space=s.space AND t.id=s.task),0),
    stands=iif(EXISTS (SELECT 1 FROM artifacts a WHERE a.space=s.space AND a.id=s.artifact AND ",
    unread!(),
    "), 'unread', 'same')
    WHERE space=?1 AND task=?2 AND (?3='' OR artifact=?3)"
);

/// Without those that are over. Their rules do nothing anyway. One whose rules act again is only there while something
/// [still asks](still_asks).
async fn rests(tx: &mut SqliteConnection, space: &str, at: RestsAt<'_>) -> Result<Vec<RestView>> {
    let (which, id) = match at {
        RestsAt::Task(id) => ("r.task=?2", id),
        RestsAt::Initiative(id) => (
            "r.task IN (SELECT task FROM members WHERE space=?1 AND initiative=?2)",
            id,
        ),
        RestsAt::Artifact(id) => (
            "r.task IN (SELECT task FROM artifact_links WHERE space=?1 AND artifact=?2 AND ended IS NULL)",
            id,
        ),
    };
    let rows: Vec<(String, String, i64, bool, bool, bool)> = sqlx::query_as(&format!(
        "SELECT r.task, t.title, r.at, r.initiative IS NOT NULL, EXISTS (SELECT 1 FROM pauses p
            WHERE p.space=t.space AND p.project=t.project AND p.ended_at IS NULL), r.whole
        FROM (SELECT space, task, at, initiative, 1 AS whole FROM resting_rules
            UNION ALL SELECT DISTINCT space, task, at, initiative, 0 FROM still_resting s
                WHERE NOT EXISTS (SELECT 1 FROM resting_rules w WHERE w.space=s.space AND w.task=s.task)) r
        JOIN tasks t ON t.space=r.space AND t.id=r.task WHERE r.space=?1 AND {which} ORDER BY t.rowid"
    ))
    .bind(space)
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for (task, title, since, opened, paused, whole) in rows {
        if Touches::Task(&task).refused(tx, space).await?.is_some() {
            continue;
        }
        let then = then(tx, space, &task).await?;
        if !whole && then.is_empty() {
            continue;
        }
        all.push(RestView {
            task,
            title,
            since,
            because: why(opened),
            paused,
            then,
        });
    }
    Ok(all)
}

async fn then(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<Vec<(String, Would)>> {
    // What a rule asked at one that nobody can read now can be about something else, so no tap lets it happen at once.
    let acts: Vec<(String, String, String, String, bool)> = sqlx::query_as(concat!(
        "SELECT coalesce((SELECT y.id FROM artifact_actions y WHERE y.state='asks' AND ",
        same_question!(),
        " ORDER BY y.rowid LIMIT 1), x.id), x.words, a.id, iif(a.access_denied, 'Access denied', a.title), x.by<>'rule' FROM artifact_actions x
        JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
        WHERE x.space=? AND x.task=? AND x.rests<>'' AND x.state='asks' AND (x.by<>'rule' OR NOT ",
        unread!(),
        ") ORDER BY x.rowid"
    ))
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for (id, words, artifact, on, still_asks) in acts {
        let ActionWords { title, changes, .. } = from_json(&words)?;
        all.push((
            id,
            Would::Act {
                title,
                changes,
                artifact,
                on,
                still_asks,
            },
        ));
    }
    for one in wishes::asks_for_rest(tx, space, task).await? {
        let still_asks = one.by != wishes::WishBy::Rule;
        all.push((one.id, Would::Open { still_asks }));
    }
    for sending in sendings::rests(tx, space, task).await? {
        all.push((sending, Would::GoOn));
    }
    Ok(all)
}

impl Store {
    /// Whether the right to open asks first at the next result of this change, so no page promises that it opens by itself.
    pub async fn asks_before_opening(&self, space: &str, line: &str) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM resting_rules r JOIN lines l ON l.space=r.space AND l.task=r.task
                    WHERE l.space=?1 AND l.id=?2)
                OR EXISTS (SELECT 1 FROM still_resting s JOIN tasks t ON t.space=s.space AND t.id=s.task
                    JOIN action_rules a ON a.space=t.space AND a.project=t.project AND a.binds IS NOT NULL
                        AND a.ended_at IS NULL AND a.number<=s.rules
                    WHERE s.space=?1 AND s.line=?2 AND s.artifact='' AND s.asked<>'[]')",
        )
        .bind(space)
        .bind(line)
        .fetch_one(&self.0)
        .await
    }

    /// The tasks there for which rules rest, also if no rule would do anything for them now.
    pub async fn resting_rules(&self, space: &str, at: RestsAt<'_>) -> Result<Vec<RestView>> {
        rests(&mut *self.0.begin().await?, space, at).await
    }

    /// The owner lets their rules act again for these tasks, as they were on screen. Whatever a rule asked for them
    /// is no question any more, and the Host looks what happens now.
    pub async fn let_rules_act(
        &self,
        tap: Tap<'_>,
        at: RestsAt<'_>,
        shown: &[LetAct],
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let (touches, id) = match at {
            RestsAt::Task(id) => (Touches::Task(id), id),
            RestsAt::Initiative(id) => (Touches::Initiative(id), id),
            RestsAt::Artifact(id) => (Touches::NoWork, id),
        };
        let named: Vec<_> = shown
            .iter()
            .map(|one| (&one.task, one.since, &one.then))
            .collect();
        let what = json(&("let rules act", id, named));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches).await? {
            return Ok(earlier.into());
        }
        let now = rests(&mut tx, space, at).await?;
        let is_so = |shown: &LetAct| {
            now.iter().any(|one| {
                let then: BTreeSet<_> = one.then.iter().map(|(id, _)| id).collect();
                !one.paused
                    && (&one.task, one.since) == (&shown.task, shown.since)
                    && then.into_iter().eq(&shown.then)
            })
        };
        if shown.is_empty() || !shown.iter().all(is_so) {
            return Ok(Refusal::Outdated.into());
        }
        for LetAct { task, .. } in shown {
            let began: Option<i64> =
                sqlx::query_scalar("SELECT began FROM resting_rules WHERE space=? AND task=?")
                    .bind(space)
                    .bind(task)
                    .fetch_optional(&mut *tx)
                    .await?;
            lets_act(&mut tx, space, task).await?;
            if began.is_some() {
                // Also one that an agent proposed a moment ago, of which nobody asked its rule yet.
                sqlx::query(
                    "UPDATE artifact_actions SET rests='' WHERE space=? AND task=? AND by<>'rule' AND state='asks'",
                )
                .bind(space)
                .bind(task)
                .execute(&mut *tx)
                .await?;
            }
            ask_no_more(
                &mut tx,
                space,
                task,
                "You let your rules act for this task again.",
            )
            .await?;
            wishes::rests_no_more(&mut tx, space, (task, began)).await?;
        }
        let project = project_of(&mut tx, space, &shown[0].task).await?;
        tap.record(&mut tx, &what, id, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}

/// Nobody has to answer what rules asked for this task.
pub(crate) async fn ask_no_more(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    why: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE artifact_actions SET state='outdated', why=?,
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
        WHERE space=? AND task=? AND by='rule' AND state='asks'",
    )
    .bind(why)
    .bind(space)
    .bind(task)
    .execute(tx)
    .await?;
    Ok(())
}
