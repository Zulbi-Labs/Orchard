//! The changes of a task. Each has steps of its own that build it, one accepted result and one pull
//! request that counts. The data calls one a line, because a change there is anything that happened. See
//! decision 024.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    line::{self, Change, Had},
    merging::Place,
};
use sqlx::{Result, SqliteConnection};

use crate::{
    Store,
    board::{Board, Merge},
    commands::Refusal,
    sendings::sending,
    values::{json, new_id},
};

fn set<T: Clone + Ord>(all: &[T]) -> BTreeSet<T> {
    all.iter().cloned().collect()
}

/// Another change of this task, after those that it has. Gives its ID.
pub(crate) async fn add(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<String> {
    // A line is never deleted, so no ID comes twice.
    sqlx::query_scalar(
        "INSERT INTO lines(space,id,task,number)
        SELECT ?1, ?2||'-'||(count(*)+1), ?2, coalesce(max(number),0)+1 FROM lines
        WHERE space=?1 AND task=?2 RETURNING id",
    )
    .bind(space)
    .bind(task)
    .fetch_one(tx)
    .await
}

/// The change that this result is the work of. `None` if there is no such result, or it is a design.
pub(crate) async fn of_result(
    tx: &mut SqliteConnection,
    space: &str,
    result: &str,
) -> Result<Option<String>> {
    let line: Option<Option<String>> = sqlx::query_scalar(
        "SELECT p.line FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
        WHERE r.space=? AND r.id=?",
    )
    .bind(space)
    .bind(result)
    .fetch_optional(tx)
    .await?;
    Ok(line.flatten())
}

/// The change that this pull request is of, if that is one of this task.
pub(crate) async fn of_sending(
    tx: &mut SqliteConnection,
    space: &str,
    (task, id): (&str, &str),
) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT line FROM sendings WHERE space=? AND task=? AND id=?")
        .bind(space)
        .bind(task)
        .bind(id)
        .fetch_optional(tx)
        .await
}

/// A proposal can keep the name of its author when the owner agrees. A rule always records
/// which right it used. Only a completed merge of this very head settles what is below it.
async fn by_owner(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    commit: &str,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sendings s
            JOIN artifact_actions x ON x.space=s.space AND x.version=s.commit_id
            JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
            WHERE s.space=? AND s.line=? AND s.commit_id=? AND s.later IS NULL
            AND (x.artifact=s.artifact OR x.artifact IN
                (SELECT m.other FROM same_changes m WHERE m.space=s.space AND m.artifact=s.artifact)
                OR s.artifact IS NULL AND lower(a.link)=lower('https://'||s.host||'/'||s.repository||'/pull/'||s.number))
            AND x.decided_by IS NOT NULL AND x.rule IS NULL
            AND EXISTS (SELECT 1 FROM json_each(x.does) d WHERE d.value='merge')
            AND (x.state='did' OR x.state='asked' AND EXISTS (
                SELECT 1 FROM action_requests r WHERE r.space=x.space AND r.action=x.id AND r.state='happened')))"
    )
    .bind(space).bind(line).bind(commit).fetch_one(tx).await
}

type Ground = (String, bool, Option<String>, Option<String>, Option<String>);

/// The design can add a dependency after sending, but cannot remove a commit already brought along.
async fn ground(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    version: &str,
    line: Option<&str>,
) -> Result<Vec<Ground>> {
    sqlx::query_as(
        "WITH own AS (SELECT ?4 AS line WHERE ?4 IS NOT NULL
            UNION SELECT c.line FROM changes_of_artifacts c WHERE ?4 IS NULL AND c.space=?1 AND c.artifact=?2
            UNION SELECT s.line FROM sendings s WHERE ?4 IS NULL AND s.space=?1 AND s.commit_id=?3 AND ?3<>''
                AND s.artifact IS NULL),
        -- If somebody else put another commit there, what was sent last says it.
        it AS (SELECT l.*, (SELECT s.stands_on FROM sendings s WHERE s.space=l.space AND s.line=l.id
                ORDER BY s.commit_id=?3 DESC, s.rowid DESC LIMIT 1) AS built_on
            FROM own JOIN lines l ON l.space=?1 AND l.id=own.line)
        SELECT it.task, it.out_by IS NOT NULL, b.id, b.title, it.built_on
        FROM it LEFT JOIN lines b ON b.space=it.space AND b.task=it.task AND b.id<>it.id
            AND (b.id=it.stands_on OR EXISTS (SELECT 1 FROM sendings lower
                WHERE lower.space=it.space AND lower.line=b.id AND lower.commit_id=it.built_on))"
    )
    .bind(space).bind(artifact).bind(version).bind(line).fetch_all(tx).await
}

/// Where the change of this pull request is among those of its task, and the title of the one that it
/// waits for. `version` is the commit that is there now. See [`Place`].
pub(crate) async fn place(
    tx: &mut SqliteConnection,
    here: (&str, &str),
    version: &str,
) -> Result<(Place, String)> {
    let rows = ground(tx, here, version, None).await?;
    let board = match rows.iter().any(|(_, _, below, ..)| below.is_some()) {
        true => Some(Board::read(tx, here.0).await?),
        false => None,
    };
    let words = board.as_ref().map(Board::words).unwrap_or_default();
    let look = board.as_ref().map(|board| board.look(&words));
    let mut visited = BTreeSet::new();
    let mut places = Vec::new();
    // Once the immediate change was merged, its own ground only matters to a standing right.
    let mut rows: Vec<_> = rows.into_iter().map(|row| (true, row)).collect();
    while let Some((direct, (task, out, below, title, built_on))) = rows.pop() {
        let out = direct && out;
        let Some(line) = below else {
            places.push((Place::of(out, None, built_on.map(|_| false)), String::new()));
            continue;
        };
        let merge = look
            .as_ref()
            .expect("there is a change below")
            .merge(&task, &line);
        let same = match merge {
            // An indirect dependency was already brought along by a known merge above it.
            Merge::Unread if direct => None,
            Merge::Accepted(commit) => Some(built_on.as_deref() == Some(commit)),
            Merge::Open | Merge::Unread | Merge::Otherwise(_) => Some(false),
        };
        let place = Place::of(out, Some(!direct || merge.settled()), same);
        places.push((place, title.unwrap_or_default()));
        if let Merge::Accepted(commit) = merge
            && visited.insert(line.clone())
            && !by_owner(tx, here.0, &line, commit).await?
        {
            rows.extend(
                ground(tx, here, commit, Some(&line))
                    .await?
                    .into_iter()
                    .map(|row| (false, row)),
            );
        }
    }
    // Two changes can have one pull request, and then what stops one of them stops it.
    let order = |place| match place {
        Place::OnOpen => 0,
        Place::Out => 1,
        Place::OnAnother => 2,
        Place::Unread => 3,
        Place::Free => 4,
    };
    let first = places.into_iter().min_by_key(|(place, _)| order(*place));
    Ok(first.unwrap_or_default())
}

/// The change that this wish is for, if that is one of this task.
pub(crate) async fn of_wish(
    tx: &mut SqliteConnection,
    space: &str,
    (task, id): (&str, &str),
) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT line FROM create_wishes WHERE space=? AND task=? AND id=?")
        .bind(space)
        .bind(task)
        .bind(id)
        .fetch_optional(tx)
        .await
}

/// The changes of a task in the order in which they are built, without those that the design left out.
pub(crate) async fn of_task(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT id FROM lines WHERE space=? AND task=? AND out_by IS NULL ORDER BY number",
    )
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await
}

/// One change of the design as it was on screen, with the line that goes on with it, or `None` for a new
/// one.
pub type ChangeShown = (String, Option<String>);

/// What a change that is out leaves at its place: the number of its open pull request, or `None` if sending it
/// has not finished, so nobody knows what is there.
pub type Stays = Option<i64>;

/// What the owner read about the changes of the design that they approve.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChangesShown<'a> {
    /// In the order of the design. Empty if it names none.
    pub named: &'a [ChangeShown],
    /// The lines on which nobody works any more, in any order.
    pub out: &'a [String],
    /// Those of `named` that were merged already, in any order.
    pub merged: &'a [String],
    /// What each of `out` leaves outside, see [`Stays`].
    pub stay: &'a [(String, Stays)],
    /// What the owner went on without in those that are still to do, see [`crate::LeftOut`]. It ends with
    /// this.
    pub left_out: &'a [String],
}

/// What an approval of this revision makes of the changes of its task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub changes: Vec<Change>,
    /// The line of each of them, or `None` for a new one.
    pub lines: Vec<Option<String>>,
    pub out: Vec<String>,
    /// The line that no design named before, and that the first change goes on with.
    pub goes_on: Option<String>,
    /// Those of `lines` that are merged already. Nothing more is built for them.
    pub merged: Vec<String>,
    /// Those of `lines` that an earlier version left out and on which somebody works again.
    pub back: Vec<String>,
    /// The steps already accepted in a returning change, which have no row on the page while it is out.
    pub accepted: BTreeMap<String, Vec<String>>,
    /// What each of `out` leaves outside. Orchard closes nothing there.
    pub stay: Vec<(String, Stays)>,
    /// The lines for which it ends what the owner went on without, because they are still to do.
    ends: Vec<String>,
}

impl Named {
    /// Which changes share the permission to start that comes with the approval.
    pub fn starts_anew(&self, line: Option<&String>) -> bool {
        line.is_none_or(|id| self.back.contains(id))
    }
}

/// What a tap says about them. Empty without any, as it was before a design could name some.
pub(crate) fn told(shown: ChangesShown<'_>) -> String {
    if shown.named.is_empty()
        && shown.left_out.is_empty()
        && shown.out.is_empty()
        && shown.merged.is_empty()
        && shown.stay.is_empty()
    {
        return String::new();
    }
    let becomes = (set(shown.out), set(shown.merged), set(shown.stay));
    json(&("changes", shown.named, becomes, set(shown.left_out)))
}

/// Reads the changes that this revision names, beside those that are there. The error says what is wrong
/// with the design.
pub(crate) async fn named(
    tx: &mut SqliteConnection,
    space: &str,
    (task, revision): (&str, i64),
) -> Result<std::result::Result<Named, String>> {
    let design: String =
        sqlx::query_scalar("SELECT text FROM revisions WHERE space=? AND task=? AND number=?")
            .bind(space)
            .bind(task)
            .bind(revision)
            .fetch_one(&mut *tx)
            .await?;
    let changes = match line::named(&design) {
        Ok(changes) => changes,
        Err(why) => return Ok(Err(why)),
    };
    let rows: Vec<(String, Option<String>, bool)> = sqlx::query_as(
        "SELECT id, name, out_by IS NOT NULL FROM lines WHERE space=? AND task=? ORDER BY number",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    // Most tasks have one change that nobody named, and nothing about it depends on what is merged.
    if changes.is_empty() && rows.len() == 1 {
        return Ok(Ok(Named {
            changes,
            lines: vec![],
            out: vec![],
            goes_on: None,
            merged: vec![],
            back: vec![],
            accepted: BTreeMap::new(),
            stay: vec![],
            ends: rows.into_iter().map(|(id, ..)| id).collect(),
        }));
    }
    let board = Board::read(tx, space).await?;
    let merged_now = board.merged_lines(task);
    let had: Vec<_> = rows
        .iter()
        .map(|(id, name, is_out)| Had {
            id,
            name: name.as_deref(),
            is_merged: merged_now.contains(id),
            is_out: *is_out,
        })
        .collect();
    let becomes = match line::becomes(&changes, &had) {
        Ok(becomes) => becomes,
        Err(why) => return Ok(Err(why)),
    };
    let own = |id: &str| id.to_owned();
    let there = |id: &str| had.iter().find(|one| one.id == id);
    let kept = || becomes.lines.iter().flatten().filter_map(|id| there(id));
    let still = kept().filter(|one| !one.is_merged);
    let mut stay = Vec::new();
    for id in &becomes.out {
        let sending = sending(tx, space, id).await?;
        let stays = sending.and_then(|one| one.state.stays());
        stay.extend(stays.map(|stays| (own(id), stays)));
    }
    let ends = match changes.is_empty() {
        // The design names none, so the one that is there goes on.
        true => had
            .iter()
            .filter(|one| !one.is_out && !one.is_merged)
            .collect(),
        false => still.clone().collect::<Vec<_>>(),
    };
    let back: Vec<_> = still
        .filter(|one| one.is_out)
        .map(|one| own(one.id))
        .collect();
    let mut accepted = BTreeMap::new();
    for id in &back {
        let steps = sqlx::query_scalar(
            "SELECT p.name FROM phases p JOIN results r ON r.space=p.space AND r.phase=p.id
            WHERE p.space=? AND p.line=? AND r.decision='accepted' AND r.superseded=0 ORDER BY p.position",
        ).bind(space).bind(id).fetch_all(&mut *tx).await?;
        accepted.insert(id.clone(), steps);
    }
    Ok(Ok(Named {
        lines: becomes.lines.iter().map(|id| id.map(own)).collect(),
        out: becomes.out.iter().map(|id| own(id)).collect(),
        goes_on: becomes.goes_on.map(own),
        merged: (kept().filter(|one| one.is_merged))
            .map(|one| own(one.id))
            .collect(),
        back,
        accepted,
        stay,
        ends: ends.into_iter().map(|one| own(one.id)).collect(),
        changes,
    }))
}

impl Store {
    /// Pull requests sent or linked to steps, including a second artifact type's entry for the same pull request.
    pub async fn linked_changes(
        &self,
        space: &str,
        requests: &[&str],
    ) -> Result<BTreeMap<String, BTreeSet<String>>> {
        Self::linked_changes_in(&mut *self.0.acquire().await?, space, requests).await
    }

    pub(crate) async fn linked_changes_in(
        tx: &mut SqliteConnection,
        space: &str,
        requests: &[&str],
    ) -> Result<BTreeMap<String, BTreeSet<String>>> {
        let mut found = BTreeMap::<String, BTreeSet<String>>::new();
        if !requests.is_empty() {
            let rows: Vec<(String, String)> = sqlx::query_as(
                "SELECT artifact,line FROM linked_changes WHERE space=?1 AND artifact IN
                    (SELECT value FROM json_each(?2))
                UNION ALL SELECT artifact,line FROM changes_of_artifacts WHERE space=?1 AND artifact IN
                    (SELECT value FROM json_each(?2))",
            )
            .bind(space)
            .bind(json(&requests))
            .fetch_all(tx)
            .await?;
            for (artifact, line) in rows {
                found.entry(artifact).or_default().insert(line);
            }
        }
        Ok(found)
    }

    /// The pull requests of only the other changes of its task, under each artifact type that knows them. They are not for
    /// whoever works on this step. One that designs is of no change, so all of them are for it.
    pub async fn of_other_changes(&self, space: &str, phase: &str) -> Result<BTreeSet<String>> {
        let all: Vec<String> = sqlx::query_scalar(
            "WITH own AS (SELECT task, line FROM phases WHERE space=?1 AND id=?2 AND line IS NOT NULL),
            known AS MATERIALIZED (SELECT line, artifact FROM changes_of_artifacts
                    WHERE space=?1 AND task=(SELECT task FROM own)
                UNION ALL SELECT line, artifact FROM linked_changes
                    WHERE space=?1 AND task=(SELECT task FROM own) AND artifact IN (SELECT artifact
                        FROM artifact_links WHERE space=?1 AND task=(SELECT task FROM own) AND ended IS NULL))
            SELECT DISTINCT artifact FROM known WHERE line<>(SELECT line FROM own)
                AND artifact NOT IN (SELECT artifact FROM known WHERE line=(SELECT line FROM own))",
        )
        .bind(space)
        .bind(phase)
        .fetch_all(&self.0)
        .await?;
        Ok(all.into_iter().collect())
    }

    /// What the page shows beside the tap that approves this revision, or what is wrong with it.
    pub async fn changes_named(
        &self,
        space: &str,
        task: &str,
        revision: i64,
    ) -> Result<std::result::Result<Named, String>> {
        named(&mut *self.0.begin().await?, space, (task, revision)).await
    }
}

/// The approved changes and the lines where skipped steps come back, if the owner saw exactly this.
/// `left_out` is what they saw of the only change of a task. Ask before saving the approval.
/// A result with skipped steps counts only under the previous approval.
pub(crate) async fn as_shown(
    tx: &mut SqliteConnection,
    space: &str,
    of: (&str, i64),
    (shown, left_out): (ChangesShown<'_>, Option<&str>),
) -> Result<std::result::Result<(Named, Vec<String>), Refusal>> {
    let now = match named(tx, space, of).await? {
        Ok(now) => now,
        Err(why) => return Ok(Err(Refusal::Changes(why))),
    };
    let names = now.changes.iter().map(|one| one.name.clone());
    let list: Vec<ChangeShown> = names.zip(now.lines.iter().cloned()).collect();
    let same = list == shown.named
        && set(&now.out) == set(shown.out)
        && set(&now.merged) == set(shown.merged)
        && set(&now.stay) == set(shown.stay);
    let (ended, skipped) = ending(tx, space, of.0, &now, left_out.is_some()).await?;
    let seen = shown.left_out.iter().cloned();
    let seen = seen.chain(left_out.map(Into::into)).collect();
    Ok(match same && ended == seen {
        true => Ok((now, skipped)),
        false => Err(Refusal::Outdated),
    })
}

pub(crate) async fn ending(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    now: &Named,
    single: bool,
) -> Result<(BTreeSet<String>, Vec<String>)> {
    let ends = now.ends.iter();
    // The page of a task with one change shows it whatever became of that.
    let only = single && now.ends.is_empty();
    let only = only.then(|| format!("{}-1", task));
    let mut ended = BTreeSet::new();
    let mut skipped = Vec::new();
    for line in ends.chain(&only) {
        if let Some(one) = crate::left_out::left_out(tx, space, line).await? {
            ended.insert(one.id);
            if only.is_none() {
                skipped.push(line.clone());
            }
        }
    }
    Ok((ended, skipped))
}

/// Writes them down with the approval `publication`. Gives the changes that are new or come back, which
/// nobody worked on until now.
pub(crate) async fn approve(
    tx: &mut SqliteConnection,
    space: &str,
    (task, publication): (&str, i64),
    now: Named,
) -> Result<Vec<String>> {
    // An approval ends what the owner went on without, because that holds only for the one that it was said
    // under. What is merged stays as it was, and so does what nobody works on: its result is what its pull
    // request has.
    sqlx::query(
        "UPDATE left_out SET publication=?3 WHERE space=?1 AND task=?2 AND taken_back IS NULL
        AND publication=(SELECT max(number) FROM publications WHERE space=?1 AND task=?2 AND number<?3)
        AND result IN (SELECT r.id FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE r.space=?1 AND p.line NOT IN (SELECT value FROM json_each(?4)))",
    )
    .bind(space)
    .bind(task)
    .bind(publication)
    .bind(json(&now.ends))
    .execute(&mut *tx)
    .await?;
    if now.changes.is_empty() {
        return Ok(Vec::new());
    }
    sqlx::query(
        "UPDATE phases SET place=position
        WHERE space=? AND task=? AND place IS NULL AND line IS NOT NULL",
    )
    .bind(space)
    .bind(task)
    .execute(&mut *tx)
    .await?;
    for id in &now.out {
        sqlx::query("UPDATE lines SET out_by=? WHERE space=? AND id=?")
            .bind(publication)
            .bind(space)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    let mut ids: BTreeMap<&str, String> = BTreeMap::new();
    let mut added = Vec::new();
    for (change, line) in now.changes.iter().zip(&now.lines) {
        let id = match line {
            Some(id) => id.clone(),
            None => {
                let id = add(tx, space, task).await?;
                copy_steps(tx, space, task, &id).await?;
                id
            }
        };
        if now.starts_anew(line.as_ref()) {
            added.push(id.clone());
        }
        let below = change.stands_on.as_deref().map(|on| &ids[on]);
        sqlx::query(
            "UPDATE lines SET name=?, title=?, stands_on=?, out_by=NULL WHERE space=? AND id=?",
        )
        .bind(&change.name)
        .bind(&change.title)
        .bind(below)
        .bind(space)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
        ids.insert(&change.name, id);
    }
    let order: Vec<_> = now.changes.iter().map(|one| &ids[&*one.name]).collect();
    lay_out(tx, space, task, &order).await?;
    Ok(added)
}

/// The steps of these changes on which somebody can work, each with its newest worker.
pub(crate) async fn to_start(
    tx: &mut SqliteConnection,
    space: &str,
    lines: &[String],
) -> Result<Vec<(String, i64)>> {
    sqlx::query_as(
        "SELECT phase, coalesce(generation,0) FROM phase_facts WHERE space=?1
        AND line IN (SELECT value FROM json_each(?2)) AND accepted=0 AND left_out=0 ORDER BY position",
    )
    .bind(space)
    .bind(json(&lines))
    .fetch_all(tx)
    .await
}

/// The steps of the workflow once more, for a change that is new. Each is as the task got it when it was
/// made, whatever its pack says since.
async fn copy_steps(tx: &mut SqliteConnection, space: &str, task: &str, line: &str) -> Result<()> {
    let first: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM phases WHERE space=?1 AND task=?2 AND line=?2||'-1' ORDER BY position",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    for step in first {
        let id = new_id(tx, "p").await?;
        sqlx::query(
            "INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,
                review,part_of,shares_agent,parallel,line,place)
            SELECT space,?1,project,task,
                (SELECT max(position)+1 FROM phases WHERE space=?2 AND task=p.task),
                name,purpose,proof,read_only,skills,review,part_of,shares_agent,parallel,?3,place
            FROM phases p WHERE space=?2 AND id=?4",
        )
        .bind(&id)
        .bind(space)
        .bind(line)
        .bind(&step)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// The changes in the order in which they are built, and their steps after each other. First comes what
/// the design does not name any more because it is merged, and last what it left out.
async fn lay_out(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    order: &[&String],
) -> Result<()> {
    let order = json(&order);
    // Both numbers are there only once, so everything moves away first.
    for sql in [
        "UPDATE lines SET number=number+100000 WHERE space=?1 AND task=?2 AND ?3=?3",
        "UPDATE lines SET number=n.new FROM (SELECT l.id, row_number() OVER (ORDER BY
                iif(o.key IS NULL, iif(l.out_by IS NULL, 0, 2), 1), o.key, l.number) AS new
            FROM lines l LEFT JOIN json_each(?3) o ON o.value=l.id
            WHERE l.space=?1 AND l.task=?2) n
        WHERE lines.space=?1 AND lines.id=n.id",
        "UPDATE phases SET position=position+100000 WHERE space=?1 AND task=?2 AND ?3=?3",
        "UPDATE phases SET position=n.new FROM (SELECT p.id, row_number() OVER (ORDER BY
                coalesce(l.number,0), p.position) AS new
            FROM phases p LEFT JOIN lines l ON l.space=p.space AND l.id=p.line
            WHERE p.space=?1 AND p.task=?2) n
        WHERE phases.space=?1 AND phases.id=n.id",
    ] {
        let sql = sqlx::query(sql).bind(space).bind(task).bind(&order);
        sql.execute(&mut *tx).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_approval_repeats_only_with_the_same_changes() {
        let empty = ChangesShown::default();
        assert_eq!(told(empty), "");
        let line = &["t-1".to_owned()];
        for changed in [
            ChangesShown { out: line, ..empty },
            ChangesShown {
                merged: line,
                ..empty
            },
            ChangesShown {
                stay: &[("t-1".into(), Some(7))],
                ..empty
            },
        ] {
            assert_ne!(told(changed), told(empty));
        }
    }
}
