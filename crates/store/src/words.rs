use std::iter;

use orchard_core::point::{NotTheirs, Point, Source, Word, number};
use sqlx::{Result, SqliteConnection};

use crate::{
    Store,
    board::{Board, Heard, New, settle, tell, tick},
    commands::{Refusal, Tap, Tapped, Touches},
    tasks::project_of,
    values::{json, point_name},
};

/// What the repository or a connector says about one accepted result.
#[derive(Clone, Copy, Debug)]
pub struct Report<'a> {
    pub space: &'a str,
    pub task: &'a str,
    /// Never the owner, see [`Store::say`]. The repository only knows about merged.
    pub source: Source<'a>,
    pub result: &'a str,
    /// The flag that was read, for its points.
    pub flag: Option<&'a str>,
    /// Each point that was read, and whether it is reached.
    pub points: &'a [(Point, bool)],
    /// How far the flag is on, for a person to read.
    pub on_for: Option<&'a str>,
    /// The commits or the connector's record.
    pub proof: &'a str,
    /// The first look at a project. What it finds about a task was so before and is no news, but
    /// what that frees is.
    pub first: bool,
}

/// The accepted result of a whole change of a task, with the commit that has to be merged. If it was sent, it
/// comes once more with the commit that was made for that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptedCommit {
    pub task: String,
    pub result: String,
    pub commit: String,
    /// The design does not have this change any more, so nobody waits for its merge.
    pub is_out: bool,
    /// The pull request that GitHub names it for, if it is the one that a merge there made.
    pub merged_by: Option<i64>,
}

// A second acceptance on unchanged files need not make another commit. Its
// record belongs only to that sending at that head. Older sendings have no history.
pub(crate) const SENT_FOR: &str = "s.space=a.space AND s.task=a.task AND s.line=a.line AND
    (s.result=a.result OR (s.files=a.files AND s.commit_id<>'' AND EXISTS (
        SELECT 1 FROM sending_results h WHERE h.space=s.space AND h.sending=s.id
            AND h.commit_id=s.commit_id AND h.result=a.result)))";
const MERGED_AS_SENT: &str = "as_sent AND stood='merged' AND merged_as IS NOT NULL";

fn commits(results: &str) -> String {
    format!("WITH accepted AS ({results}), sent AS (
        SELECT a.task, a.result, a.is_out, a.turn, s.commit_id, s.merged_as, s.number, s.as_sent, s.stood
        FROM accepted a JOIN sendings s ON {SENT_FOR})
        SELECT task, result, files, is_out, number FROM (
            SELECT task, result, files, is_out, NULL AS number, turn FROM accepted
            UNION SELECT task, result, commit_id, is_out, NULL, turn FROM sent
            UNION SELECT task, result, merged_as, is_out, number, turn FROM sent
                WHERE {MERGED_AS_SENT})
        ORDER BY turn")
}

/// The exact commit to ask a place about after a repeated review. The caller
/// must have confirmation that the new result itself is merged.
pub(crate) async fn reviewed_merge(
    tx: &mut SqliteConnection,
    space: &str,
    result: &str,
) -> Result<Option<String>> {
    sqlx::query_scalar(&format!(
        "SELECT s.merged_as FROM task_results a JOIN sendings s ON {SENT_FOR}
        WHERE a.space=? AND a.result=? AND s.result<>a.result AND {MERGED_AS_SENT}
        ORDER BY s.merge DESC, s.rowid DESC LIMIT 1"
    ))
    .bind(space)
    .bind(result)
    .fetch_optional(tx)
    .await
}

fn accepted_commit(row: (String, String, String, bool, Option<i64>)) -> AcceptedCommit {
    let (task, result, commit, is_out, merged_by) = row;
    AcceptedCommit {
        task,
        result,
        commit,
        is_out,
        merged_by,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// An answer changed, or can be read again.
    New,
    /// It said the same before. Only when it was last read is new.
    Same,
    /// No such result of this task, nothing that this source can know, or two answers about one
    /// point. Nothing changed.
    Refused,
}

/// What the owner says by hand, with what was on screen.
#[derive(Clone, Copy, Debug)]
pub struct Says<'a> {
    pub result: Option<&'a str>,
    pub flag: Option<&'a str>,
    /// The highest [`crate::WordView::at`] on screen, or 0. The next other answer has a higher one.
    pub newest: i64,
    pub point: Point,
    pub reached: bool,
    pub note: &'a str,
}

/// Save what a source says now. If it says the same as before, the answer keeps its time.
///
/// A repository that does not have the commit proves nothing, unless it had it before. See
/// decision 009. So such a no is not saved, and the Host can report just what it read.
pub(crate) async fn report(tx: &mut SqliteConnection, report: Report<'_>) -> Result<Taken> {
    let Report { space, task, .. } = report;
    let (source, name) = named(report.source);
    let known = |point| match report.source {
        Source::Repository => point == Point::Merged,
        Source::Connector(name) => !name.is_empty() && outside(point),
        Source::Owner => false,
    };
    let flags = |point| point == Point::Merged || report.flag.is_some();
    let mut points = report.points.iter().map(|(point, _)| *point);
    let twice = (points.clone().enumerate())
        .any(|(at, point)| report.points[..at].iter().any(|(other, _)| *other == point));
    if twice || !points.all(|point| known(point) && flags(point)) {
        return Ok(Taken::Refused);
    }
    let of_task: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM results r JOIN phases p ON p.space=r.space
        AND p.id=r.phase WHERE r.space=? AND r.id=? AND p.task=? AND r.decision='accepted')",
    )
    .bind(space)
    .bind(report.result)
    .bind(task)
    .fetch_one(&mut *tx)
    .await?;
    if !of_task {
        return Ok(Taken::Refused);
    }
    let board = Board::read(&mut *tx, space).await?;
    let known = board.find(task).ok_or(sqlx::Error::RowNotFound)?;
    let (heard, words) = (&known.heard, known.words());
    let now = tick(&mut *tx).await?;
    let mut taken = Taken::Same;
    let mut again = true;
    for (point, reached) in report.points {
        let flag = report.flag.filter(|_| *point != Point::Merged);
        let word = Word {
            source: report.source,
            point: *point,
            reached: *reached,
            result: report.result,
            flag,
            at: now,
            fresh: true,
            old: false,
        };
        let before = |old: &&Heard| {
            let old = old.word();
            (old.source, old.point, old.result, old.flag)
                == (word.source, word.point, word.result, word.flag)
        };
        let at = number(&words, &word);
        let on_for = report.on_for.filter(|_| flag.is_some());
        if let Some(old) = heard.iter().filter(before).find(|old| old.view.at == at) {
            sqlx::query("UPDATE words SET read_at=?, fresh=1, on_for=?, proof=? WHERE id=?")
                .bind(now)
                .bind(on_for)
                .bind(report.proof)
                .bind(old.id)
                .execute(&mut *tx)
                .await?;
            if !old.view.fresh {
                taken = Taken::New;
            }
            continue;
        }
        if word.source == Source::Repository && !reached && !heard.iter().any(|h| before(&h)) {
            continue;
        }
        taken = Taken::New;
        again = false;
        save(
            &mut *tx,
            (space, task),
            (source, name),
            word,
            on_for,
            report.proof,
        )
        .await?;
    }
    if taken == Taken::New {
        let new = New {
            quiet: report.first,
            again,
            ..New::default()
        };
        settle(&mut *tx, space, &[task], new).await?;
    }
    Ok(taken)
}

pub(crate) async fn cannot_read(
    tx: &mut SqliteConnection,
    space: &str,
    source: Source<'_>,
    (project, task): (&str, Option<&str>),
    point: Option<Point>,
) -> Result<()> {
    let (source, name) = named(source);
    sqlx::query(
        "UPDATE words SET fresh=0 WHERE space=?1 AND source=?2 AND name=?3 AND fresh=1
        AND (?6 IS NULL OR point=?6)
        AND source<>'owner' AND task IN (SELECT id FROM tasks
            WHERE space=?1 AND project=?4 AND (?5 IS NULL OR id=?5))",
    )
    .bind(space)
    .bind(source)
    .bind(name)
    .bind(project)
    .bind(task)
    .bind(point.map(point_name))
    .execute(tx)
    .await?;
    Ok(())
}

impl Store {
    /// See the function of the same name.
    pub async fn report(&self, report: Report<'_>) -> Result<Taken> {
        let mut tx = self.write().await?;
        let taken = self::report(&mut tx, report).await?;
        tx.commit().await?;
        Ok(taken)
    }

    /// The repository was read again. Saves at once what says the same as before, and gives the
    /// others, which need a [`Store::report`] each. Each is about the merge of another task.
    pub async fn read_again<'a>(&self, reports: Vec<Report<'a>>) -> Result<Vec<Report<'a>>> {
        let Some(Report { space, .. }) = reports.first().copied() else {
            return Ok(reports);
        };
        let mut tx = self.write().await?;
        let board = Board::read(&mut tx, space).await?;
        let now = tick(&mut tx).await?;
        let (mut others, mut again) = (Vec::new(), Vec::new());
        for report in reports {
            let known = board.find(report.task);
            let known = known.filter(|known| known.results().any(|one| one == report.result));
            let (Some(known), [(Point::Merged, reached)]) = (known, report.points) else {
                others.push(report);
                continue;
            };
            let its = |old: &&Heard| {
                let word = old.word();
                word.source == Source::Repository && word.result == report.result
            };
            let Some(old) = known.heard.iter().filter(its).max_by_key(|old| old.view.at) else {
                // A no that was never a yes proves nothing.
                if *reached {
                    others.push(report);
                }
                continue;
            };
            if old.view.reached != *reached {
                others.push(report);
                continue;
            }
            sqlx::query("UPDATE words SET read_at=?, fresh=1, proof=? WHERE id=?")
                .bind(now)
                .bind(report.proof)
                .bind(old.id)
                .execute(&mut *tx)
                .await?;
            if !old.view.fresh {
                again.push(report.task);
            }
        }
        if !again.is_empty() {
            let new = New {
                again: true,
                ..New::default()
            };
            settle(&mut tx, space, &again, new).await?;
        }
        tx.commit().await?;
        Ok(others)
    }

    /// The accepted results of a project's tasks, also of dropped ones, because somebody can merge
    /// those all the same.
    pub async fn accepted_commits(
        &self,
        space: &str,
        project: &str,
    ) -> Result<Vec<AcceptedCommit>> {
        let query = commits(
            "SELECT space, task, line, result, files, turn, is_out
                FROM task_results a WHERE space=? AND project=? AND NOT EXISTS (
                    SELECT 1 FROM reviews v WHERE v.space=a.space AND v.task=a.task)",
        );
        let rows = sqlx::query_as(&query)
            .bind(space)
            .bind(project)
            .fetch_all(&self.0)
            .await?;
        Ok(rows.into_iter().map(accepted_commit).collect())
    }

    /// The commits that whoever waited for a merge needs, as in [`Store::accepted_commits`]. Of a task that
    /// takes its flag out of the code they are those from before: the change that others waited for.
    pub async fn waited_commits(&self, space: &str, project: &str) -> Result<Vec<AcceptedCommit>> {
        let mut tx = self.0.begin().await?;
        let board = Board::read(&mut tx, space).await?;
        let of = board.counted_of(project);
        let query = commits("SELECT r.space, p.task, p.line, r.id AS result, r.files, r.rowid AS turn, 0 AS is_out
                FROM json_each(?2) j JOIN results r ON r.space=?1 AND r.id=json_extract(j.value,'$[1]')
                JOIN phases p ON p.space=r.space AND p.id=r.phase AND p.task=json_extract(j.value,'$[0]')
                WHERE NOT EXISTS (SELECT 1 FROM reviews v WHERE v.space=r.space AND v.task=p.task)");
        let rows = sqlx::query_as(&query)
            .bind(space)
            .bind(json(&of))
            .fetch_all(&mut *tx)
            .await?;
        Ok(rows.into_iter().map(accepted_commit).collect())
    }

    /// Since when what is known about the merge of an accepted result is as it is, in Unix
    /// milliseconds: since it was accepted, or since somebody last gave another answer.
    pub async fn merge_known_since(&self, space: &str, result: &str) -> Result<Option<i64>> {
        sqlx::query_scalar(
            "SELECT max(CAST(round(unixepoch(r.decided_at,'subsec')*1000) AS INTEGER), coalesce(
                (SELECT max(w.at) FROM words w WHERE w.space=r.space AND w.result=r.id
                    AND w.point='merged'), 0))
            FROM results r WHERE r.space=? AND r.id=? AND r.decision='accepted'",
        )
        .bind(space)
        .bind(result)
        .fetch_optional(&self.0)
        .await
    }

    /// Whether the Host looked at this project before, see [`Report::first`].
    pub async fn has_looked(&self, space: &str, project: &str) -> Result<bool> {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM first_looks WHERE space=? AND project=?)")
            .bind(space)
            .bind(project)
            .fetch_one(&self.0)
            .await
    }

    /// The first look is over. `merged` are the tasks that it found merged. One line tells the owner
    /// of all of them.
    pub async fn end_first_look(
        &self,
        space: &str,
        project: &str,
        merged: &[String],
    ) -> Result<()> {
        let mut tx = self.write().await?;
        let now = tick(&mut tx).await?;
        let new = sqlx::query(
            "INSERT INTO first_looks(space,project,at) VALUES (?,?,?) ON CONFLICT DO NOTHING",
        )
        .bind(space)
        .bind(project)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if new.rows_affected() == 1 && !merged.is_empty() {
            let (name, base): (String, String) =
                sqlx::query_as("SELECT name, base FROM projects WHERE space=? AND id=?")
                    .bind(space)
                    .bind(project)
                    .fetch_one(&mut *tx)
                    .await?;
            let tasks = match merged.len() {
                1 => "1 accepted task is".to_owned(),
                n => format!("{n} accepted tasks are"),
            };
            let says = format!(
                "Orchard looked at {base} of {name} for the first time. {tasks} merged already."
            );
            tell(&mut tx, space, &says, now, merged).await?;
        }
        tx.commit().await
    }

    /// A source cannot be read now, for one result of a task, for the whole task or for all of the project. Its
    /// yes does not count until it can, and its no does. This is no news and undoes nothing.
    pub async fn cannot_read(
        &self,
        space: &str,
        source: Source<'_>,
        project: &str,
        about: Option<(&str, Option<&str>)>,
    ) -> Result<()> {
        let (source, name) = named(source);
        let (task, result) = about.unzip();
        self.change(
            sqlx::query(
                "UPDATE words SET fresh=0 WHERE space=?1 AND source=?2 AND name=?3 AND fresh=1
            AND source<>'owner' AND task IN (SELECT id FROM tasks
                WHERE space=?1 AND project=?4 AND (?5 IS NULL OR id=?5))
            AND (?6 IS NULL OR result=?6)",
            )
            .bind(space)
            .bind(source)
            .bind(name)
            .bind(project)
            .bind(task)
            .bind(result.flatten()),
        )
        .await?;
        Ok(())
    }

    /// The owner says that a point is reached, or is not any more. It counts for the points that
    /// [`orchard_core::point::Task::owner_says`] names, which the page shows first.
    pub async fn say(
        &self,
        tap: Tap<'_>,
        task: &str,
        says: Says<'_>,
    ) -> Result<std::result::Result<Tapped<()>, NotTheirs>> {
        let space = tap.space;
        let note = says.note.trim();
        let what = json(&(
            ("say", task, says.result, says.flag, says.newest),
            (point_name(says.point), says.reached, note),
        ));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Around(task)).await? {
            return Ok(Ok(earlier.into()));
        }
        let board = Board::read(&mut tx, space).await?;
        let Some(known) = board.find(task) else {
            return Ok(Ok(Refusal::Missing.into()));
        };
        // A tap concerns the work on screen, also when its flag still counts the earlier result.
        let words = (known.words(), known.also());
        let mut now = known.task(&words);
        let newest = now.words.iter().map(|word| word.at).max().unwrap_or(0);
        let flag = now.flag;
        let mut result = now.result;
        if known.has_several() {
            // The page is about one change. Each is merged for itself, whatever became of the others, and
            // the flag is about all of them.
            result = known.results().find(|one| Some(*one) == says.result);
            if says.point == Point::Merged {
                (now.result, now.also, now.flag) = (result, &[], None);
                now.several = false;
            }
        }
        if (result, flag, newest) != (says.result, says.flag, says.newest) {
            return Ok(Ok(Refusal::Outdated.into()));
        }
        let sets = match now.owner_says(says.point, says.reached) {
            Ok(tap) => tap.sets,
            Err(why) => return Ok(Err(why)),
        };
        let at = tick(&mut tx).await?;
        for (point, result) in sets.into_iter().zip(iter::repeat(now.result)) {
            let result = result.expect("whoever can say something has one");
            let word = Word {
                source: Source::Owner,
                point,
                reached: says.reached,
                result,
                flag: now.flag.filter(|_| point != Point::Merged),
                at,
                fresh: true,
                old: false,
            };
            save(
                &mut tx,
                (space, task),
                ("owner", tap.owner),
                word,
                None,
                note,
            )
            .await?;
        }
        settle(&mut tx, space, &[task], New::default()).await?;
        let project = project_of(&mut tx, tap.space, task).await?;
        tap.record(&mut tx, &what, task, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Ok(Tapped::Done(())))
    }
}

/// Orchard knows the points before these itself, and works out what is done.
fn outside(point: Point) -> bool {
    matches!(point, Point::Merged | Point::FlagSome | Point::FlagEveryone)
}

fn named(source: Source<'_>) -> (&'static str, &str) {
    match source {
        Source::Repository => ("repository", ""),
        Source::Connector(name) => ("connector", name),
        Source::Owner => ("owner", ""),
    }
}

async fn save(
    tx: &mut SqliteConnection,
    (space, task): (&str, &str),
    (source, name): (&str, &str),
    word: Word<'_>,
    on_for: Option<&str>,
    proof: &str,
) -> Result<()> {
    if word.point == Point::Merged {
        crate::flag_ends::merge_changed(tx, space, task).await?;
    }
    sqlx::query(
        "INSERT INTO words(space,task,source,name,point,reached,result,flag,at,read_at,on_for,
        proof) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,?10,?11)",
    )
    .bind(space)
    .bind(task)
    .bind(source)
    .bind(name)
    .bind(point_name(word.point))
    .bind(word.reached)
    .bind(word.result)
    .bind(word.flag)
    .bind(word.at)
    .bind(on_for)
    .bind(proof)
    .execute(tx)
    .await?;
    Ok(())
}
