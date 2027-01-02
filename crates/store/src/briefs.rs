//! What comes before there is a design to approve: the owner's yes to a brief, and the designs that an
//! agent writes from it. See decision 022.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{delivery::DESIGN, review::Word};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    Store, Worker,
    beforehand::{ByItself, Had, Seen, add, is_as_seen, is_as_shown, keep_agent, told},
    board::{New, settle},
    commands::{Refusal, Tap, Tapped, Touches},
    events::HostEvent,
    findings::{FindingAnswer, FindingBecame, With, answer, in_order, unknown},
    optional::{self, Advice},
    read::{AcceptedBrief, DesignReview, DesignVersion, Designing},
    results::{has_unread, starts_anew},
    tasks::{Published, add_revision, fence_all, open_questions, project_of, working},
    values::{from_json, json},
    workers::is_active,
};

/// The owner's tap that lets agents design from a brief, with everything that was on screen beside it.
#[derive(Clone, Copy, Debug)]
pub struct AcceptBrief<'a> {
    pub limits: Option<&'a str>,
    /// Always the newest brief. To go back to an older one, the owner writes it again.
    pub revision: i64,
    /// What the owner wrote in its place. The same tap saves it, and agents design from that.
    pub text: Option<&'a str>,
    /// The newest revision, which can be a design that this throws away.
    pub newest: i64,
    /// The newest yes to a brief of this task, or 0.
    pub accepted: i64,
    /// As in [`crate::Approve::plan`].
    pub plan: i64,
    /// The open questions this closes, each with its version, in any order.
    pub closes: &'a [(String, i64)],
    /// The workers this stops, each phase with its generation, in any order.
    pub stops: &'a [(String, i64)],
    /// The steps that were done for the brief before this one and are done again, in any order.
    pub undoes: &'a [String],
    /// The steps of the design that start by themselves from now on.
    pub starts: Option<ByItself<'a>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Designed {
    Saved(i64),
    /// This worker wrote exactly this before.
    Already(i64),
    /// Its run is over, so it writes nothing any more.
    Fenced,
    /// Only the agent of the phase that designs can, and no reviewer.
    NotForThis,
    /// Somebody told it something that it did not read.
    Unread,
    /// The text changed since it read it. This is the newest revision now.
    Outdated(i64),
    /// This answer, counted from 0, names no finding that a review of this task's designs has, or one
    /// that another answer names too.
    NoSuchFinding(usize),
}

impl Store {
    /// The owner's yes to a brief, so that agents can design. It stops every one that worked from the
    /// brief before it and closes their questions. It approves nothing, see [`Store::approve`]. New words
    /// are saved with it or not at all.
    pub async fn accept_brief(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: AcceptBrief<'_>,
    ) -> Result<Tapped<Published>> {
        let space = tap.space;
        let closes: BTreeSet<_> = shown.closes.iter().map(|(id, v)| (&**id, *v)).collect();
        let stops: BTreeSet<_> = shown.stops.iter().map(|(id, g)| (&**id, *g)).collect();
        let undoes: BTreeSet<_> = shown.undoes.iter().map(String::as_str).collect();
        let what = json(&(
            ("brief", task, shown.revision, shown.newest),
            (shown.accepted, shown.plan),
            (&closes, &stops, &undoes),
        )) + &shown
            .limits
            .map_or_else(String::new, |mark| json(&("limits", mark)))
            + &told(shown.starts)
            + &shown
                .text
                .map_or_else(String::new, |text| json(&("text", text)));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        if !crate::task_limits::confirm(&mut tx, space, task, shown.limits).await? {
            return Ok(Refusal::Outdated.into());
        }
        let Some(now) = Now::read(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let open = open_questions(&mut tx, space, task).await?;
        let open: BTreeSet<_> = open.iter().map(|(id, v)| (&**id, *v)).collect();
        let at_work = working(&mut tx, space, task).await?;
        let at_work: BTreeSet<_> = at_work.iter().map(|(id, g)| (&**id, *g)).collect();
        let done: BTreeSet<_> = now.done.iter().map(String::as_str).collect();
        let seen = Seen {
            // Once a design is approved, another brief would say nothing to anybody.
            publication: 0,
            newest: shown.newest,
            plan: shown.plan,
            phases: shown.starts.map_or(&[], |starts| starts.phases),
            pause: shown.starts.map(|starts| starts.pause),
            starts_from: shown.starts.map(|starts| starts.starts_from),
        };
        let same = is_as_seen(&mut tx, space, task, seen).await?
            && match shown.starts {
                Some(starts) => is_as_shown(&mut tx, space, task, starts).await?,
                None => true,
            };
        if !same
            || (now.brief, now.accepted) != (shown.revision, shown.accepted)
            || (open, at_work, done) != (closes, stops, undoes)
        {
            return Ok(Refusal::Outdated.into());
        }
        let revision = match shown.text {
            None => shown.revision,
            Some(text) => {
                let next = shown.newest + 1;
                add_revision(&mut tx, space, tap.owner, task, next, text).await?;
                next
            }
        };
        let number = shown.accepted + 1;
        accept(&mut tx, tap, task, number, revision).await?;
        sqlx::query(
            "UPDATE requests SET state='closed', closed_by=?
            WHERE space=? AND task=? AND state='open'",
        )
        .bind(number)
        .bind(space)
        .bind(task)
        .execute(&mut *tx)
        .await?;
        let fenced = fence_all(&mut tx, space, task).await?;
        for phase in now.begun {
            // Whatever it did was for another brief. Whoever comes next hears that this one is new.
            starts_anew(&mut tx, space, &phase).await?;
            let change = HostEvent {
                artifact: task,
                kind: DESIGN,
                revision: &format!("r{revision}"),
                value: &number.to_string(),
                author: tap.owner,
                ..HostEvent::default()
            };
            change.send(&mut tx, space, &phase).await?;
        }
        settle(&mut tx, space, &[task], New::default()).await?;
        if let Some(starts) = shown.starts {
            if starts.keep {
                keep_agent(&mut tx, space, &project, starts).await?;
            }
            if let Err(refusal) = add(&mut tx, tap, task, starts, Had::Workers).await? {
                return Ok(refusal.into());
            }
        }
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(Published { number, fenced }))
    }

    /// Save a design by the agent of this run, on top of revision `after`. It is a proposal: only the
    /// owner's approval makes it the design. `advice` takes the place of what an earlier one recommended.
    pub async fn write_design(
        &self,
        worker: &Worker,
        after: i64,
        text: &str,
        advice: &[Advice],
        answered: &[FindingAnswer],
    ) -> Result<Designed> {
        let Worker {
            space,
            phase,
            generation,
        } = worker;
        let mut tx = self.write().await?;
        if !is_active(&mut tx, worker).await? {
            return Ok(Designed::Fenced);
        }
        let task: Option<String> = sqlx::query_scalar(
            "SELECT task FROM phases WHERE space=? AND id=? AND designs=1 AND review=0",
        )
        .bind(space)
        .bind(phase)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(task) = task else {
            return Ok(Designed::NotForThis);
        };
        if let Some(at) = unknown(&mut tx, (space, &task), None, answered).await? {
            return Ok(Designed::NoSuchFinding(at));
        }
        let (newest, is_same): (i64, bool) = sqlx::query_as(
            "SELECT r.number, r.text=?5 AND EXISTS (SELECT 1 FROM design_versions d
                WHERE d.space=r.space AND d.task=r.task AND d.revision=r.number
                AND d.phase=?3 AND d.generation=?4)
            FROM revisions r WHERE r.space=?1 AND r.task=?2 ORDER BY r.number DESC LIMIT 1",
        )
        .bind(space)
        .bind(&task)
        .bind(phase)
        .bind(generation)
        .bind(text)
        .fetch_one(&mut *tx)
        .await?;
        // Its answer can have been lost, and then it does not know that number. With other advice, or
        // another word about a finding, it is another proposal, and the owner could be reading this one.
        if is_same
            && (after == newest || after == newest - 1)
            && optional::is_advised(&mut tx, space, &task, advice).await?
            && has_said(&mut tx, (space, &task), newest, answered).await?
        {
            return Ok(Designed::Already(newest));
        }
        if after != newest {
            return Ok(Designed::Outdated(newest));
        }
        if has_unread(&mut tx, space, phase).await? {
            return Ok(Designed::Unread);
        }
        let account: String = sqlx::query_scalar(
            "SELECT account FROM runs WHERE space=? AND phase=? AND generation=?",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .fetch_one(&mut *tx)
        .await?;
        let number = newest + 1;
        add_revision(&mut tx, space, &account, &task, number, text).await?;
        is_design(&mut tx, space, &task, number, Some(worker)).await?;
        optional::advise(&mut tx, space, &task, advice).await?;
        answer(&mut tx, (space, &task), With::Design(number), answered).await?;
        tx.commit().await?;
        Ok(Designed::Saved(number))
    }
}

/// How a task stands before its design is approved. `None` if no agent designs in it.
struct Now {
    brief: i64,
    accepted: i64,
    /// The steps that had a worker, in order, and those of them that are done.
    begun: Vec<String>,
    done: Vec<String>,
}

impl Now {
    async fn read(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<Option<Self>> {
        if !designs(tx, space, task).await? {
            return Ok(None);
        }
        let (brief, accepted) = sqlx::query_as(
            "SELECT (SELECT max(r.number) FROM revisions r WHERE r.space=?1 AND r.task=?2
                AND NOT EXISTS (SELECT 1 FROM design_versions d
                    WHERE d.space=r.space AND d.task=r.task AND d.revision=r.number)),
            (SELECT coalesce(max(number),0) FROM brief_yes WHERE space=?1 AND task=?2)",
        )
        .bind(space)
        .bind(task)
        .fetch_one(&mut *tx)
        .await?;
        let steps: Vec<(String, bool)> = sqlx::query_as(
            "SELECT f.phase, f.accepted FROM phase_facts f
            JOIN phases p ON p.space=f.space AND p.id=f.phase
            WHERE f.space=? AND f.task=? AND p.designs=1 AND f.generation>0 ORDER BY f.position",
        )
        .bind(space)
        .bind(task)
        .fetch_all(&mut *tx)
        .await?;
        let done = steps.iter().filter(|(_, done)| *done);
        Ok(Some(Self {
            brief,
            accepted,
            done: done.map(|(phase, _)| phase.clone()).collect(),
            begun: steps.into_iter().map(|(phase, _)| phase).collect(),
        }))
    }
}

/// How far each task is in which an agent designs, or one of them.
pub(crate) async fn read(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<BTreeMap<String, Designing>> {
    let briefs: Vec<(String, i64)> = sqlx::query_as(
        "SELECT r.task, max(r.number) FROM revisions r
        WHERE r.space=?1 AND (?2 IS NULL OR r.task=?2)
        AND EXISTS (SELECT 1 FROM phases p WHERE p.space=r.space AND p.task=r.task AND p.designs=1)
        AND NOT EXISTS (SELECT 1 FROM design_versions d
            WHERE d.space=r.space AND d.task=r.task AND d.revision=r.number)
        GROUP BY r.task",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let new = |(task, brief)| {
        let new = Designing {
            brief,
            accepted: None,
            versions: vec![],
            reviewers: vec![],
        };
        (task, new)
    };
    let mut all: BTreeMap<_, _> = briefs.into_iter().map(new).collect();
    // Most data has no such task.
    if all.is_empty() {
        return Ok(all);
    }
    let accepted: Vec<(String, i64, i64, String, String)> = sqlx::query_as(
        "SELECT task, number, revision, by, at FROM brief_yes
        WHERE space=?1 AND (?2 IS NULL OR task=?2) ORDER BY number",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    for (task, number, revision, by, at) in accepted {
        // The newest one comes last.
        if let Some(now) = all.get_mut(&task) {
            now.accepted = Some(AcceptedBrief {
                number,
                revision,
                by,
                at,
            });
        }
    }
    type Row = (
        String,
        i64,
        String,
        String,
        Option<String>,
        Option<i64>,
        i64,
    );
    let versions: Vec<Row> = sqlx::query_as(
        "SELECT d.task, d.revision, r.author, r.at, d.phase, d.generation, d.accepted
        FROM design_versions d JOIN revisions r
            ON r.space=d.space AND r.task=d.task AND r.number=d.revision
        WHERE d.space=?1 AND (?2 IS NULL OR d.task=?2) ORDER BY d.revision",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    for (task, revision, by, at, phase, generation, publication) in versions {
        if let Some(now) = all.get_mut(&task) {
            now.versions.push(DesignVersion {
                revision,
                by,
                at,
                wrote: phase.zip(generation),
                publication,
                reviews: vec![],
                reviewed: false,
            });
        }
    }
    let reviews: Vec<(String, i64, String, i64, bool)> = sqlx::query_as(
        "SELECT v.task, v.revision, v.phase, v.generation, EXISTS (SELECT 1 FROM results r
            WHERE r.space=v.space AND r.phase=v.phase AND r.generation=v.generation)
        FROM design_reviews v WHERE v.space=?1 AND (?2 IS NULL OR v.task=?2) ORDER BY v.rowid",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    for (task, revision, phase, generation, is_over) in reviews {
        let versions = all.get_mut(&task).map(|now| &mut now.versions);
        let of = |one: &&mut DesignVersion| one.revision == revision;
        if let Some(version) = versions.and_then(|all| all.iter_mut().find(of)) {
            version.reviews.push((phase, generation));
            version.reviewed |= is_over;
        }
    }
    let reviewers: Vec<(String, String)> = sqlx::query_as(
        "SELECT task, id FROM phases WHERE space=?1 AND (?2 IS NULL OR task=?2)
        AND designs=1 AND review=1 ORDER BY position",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    for (task, phase) in reviewers {
        if let Some(now) = all.get_mut(&task) {
            now.reviewers.push(phase);
        }
    }
    Ok(all)
}

/// The newest review of each version that has one, whether or not its step was opened again since.
pub(crate) async fn reviews(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    now: &Designing,
) -> Result<Vec<DesignReview>> {
    let rows = sqlx::query(
        "SELECT v.revision, r.id, n.account, r.at, r.review, r.summary, r.gaps, r.findings
        FROM design_reviews v JOIN runs n ON n.space=v.space AND n.phase=v.phase
            AND n.generation=v.generation
        JOIN results r ON r.space=v.space AND r.phase=v.phase AND r.generation=v.generation
        WHERE v.space=? AND v.task=? ORDER BY v.rowid",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut newest = BTreeMap::new();
    for row in &rows {
        let revision: i64 = row.try_get("revision")?;
        newest.insert(revision, row);
    }
    // The last one about a finding counts.
    let said: Vec<(String, i64, Option<bool>, String, i64)> = sqlx::query_as(
        "SELECT review, finding, repaired, why, revision FROM finding_answers
        WHERE space=? AND task=? AND revision IS NOT NULL ORDER BY revision",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut became = BTreeMap::new();
    for (review, finding, repaired, why, revision) in said {
        let one = FindingAnswer {
            review: review.clone(),
            finding,
            became: FindingBecame::from(repaired),
            why,
        };
        became.insert((review, finding), (one, revision));
    }
    let mut all = Vec::new();
    for version in &now.versions {
        let Some(row) = newest.get(&version.revision) else {
            continue;
        };
        let result: String = row.try_get("id")?;
        let findings = in_order(row.try_get("findings")?)?.into_iter().zip(1..);
        let findings =
            findings.map(|(finding, at)| (finding, became.remove(&(result.clone(), at))));
        all.push(DesignReview {
            revision: version.revision,
            findings: findings.collect(),
            by: row.try_get("account")?,
            at: row.try_get("at")?,
            word: row
                .try_get::<Option<&str>, _>("review")?
                .and_then(Word::named),
            summary: row.try_get("summary")?,
            gaps: from_json(row.try_get("gaps")?)?,
            result,
        });
    }
    Ok(all)
}

/// The review that says the most about this design, by its result: its own, or else the newest one before
/// it for the same brief. The page shows this one.
pub(crate) async fn review_for(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    revision: i64,
) -> Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT r.id FROM design_reviews v
        JOIN results r ON r.space=v.space AND r.phase=v.phase AND r.generation=v.generation
        JOIN design_versions d ON d.space=v.space AND d.task=v.task AND d.revision=v.revision
        JOIN design_versions n ON n.space=d.space AND n.task=d.task AND n.accepted=d.accepted
        WHERE v.space=?1 AND v.task=?2 AND n.revision=?3 AND d.revision<=n.revision
        ORDER BY v.revision DESC, v.rowid DESC LIMIT 1",
    )
    .bind(space)
    .bind(task)
    .bind(revision)
    .fetch_optional(tx)
    .await
}

/// Whether this is the newest design, with this review of it, see [`review_for`].
pub(crate) async fn sees_reviewed(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    (revision, review): (i64, Option<&str>),
) -> Result<bool> {
    let newest: Option<i64> =
        sqlx::query_scalar("SELECT max(revision) FROM design_versions WHERE space=? AND task=?")
            .bind(space)
            .bind(task)
            .fetch_one(&mut *tx)
            .await?;
    let known = review_for(tx, space, task, revision).await?;
    Ok(newest == Some(revision) && known.as_deref() == review)
}

/// The workflow of this task has a review of its design. If none is complete, see [`review_for`], only the
/// owner's own word lets an approval do without. Once a design was approved nobody reviews any more.
pub(crate) async fn is_reviewed_first(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM phases WHERE space=?1 AND task=?2 AND designs=1 AND review=1)
        AND NOT EXISTS (SELECT 1 FROM publications WHERE space=?1 AND task=?2)",
    )
    .bind(space)
    .bind(task)
    .fetch_one(tx)
    .await
}

/// The Orchard before this one left the step of a review done, whatever was written since.
pub(crate) async fn open_older_reviews(tx: &mut SqliteConnection) -> Result<()> {
    let tasks: Vec<(String, String)> =
        sqlx::query_as("SELECT DISTINCT space, task FROM design_reviews")
            .fetch_all(&mut *tx)
            .await?;
    for (space, task) in tasks {
        open_reviews(&mut *tx, &space, &task).await?;
    }
    Ok(())
}

/// A review is over only for the version that it read. Once there is a newer one, its step is open
/// again, and the owner can ask for another one or approve without it.
pub(crate) async fn open_reviews(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<()> {
    let over: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT p.id FROM phases p JOIN results r ON r.space=p.space AND r.phase=p.id
        JOIN design_reviews v ON v.space=r.space AND v.phase=r.phase AND v.generation=r.generation
        WHERE p.space=?1 AND p.task=?2 AND r.superseded=0
        AND v.revision<(SELECT max(d.revision) FROM design_versions d
            WHERE d.space=p.space AND d.task=p.task)
        AND NOT EXISTS (SELECT 1 FROM publications b WHERE b.space=p.space AND b.task=p.task)",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    for phase in over {
        starts_anew(&mut *tx, space, &phase).await?;
    }
    Ok(())
}

/// Whether exactly these stand with this version already, word for word.
async fn has_said(
    tx: &mut SqliteConnection,
    (space, task): (&str, &str),
    revision: i64,
    answered: &[FindingAnswer],
) -> Result<bool> {
    let many: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finding_answers WHERE space=? AND task=? AND revision=?",
    )
    .bind(space)
    .bind(task)
    .bind(revision)
    .fetch_one(&mut *tx)
    .await?;
    if usize::try_from(many) != Ok(answered.len()) {
        return Ok(false);
    }
    for one in answered {
        let same: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM finding_answers WHERE space=? AND task=? AND revision=?
                AND review=? AND finding=? AND repaired=? AND why=?)",
        )
        .bind(space)
        .bind(task)
        .bind(revision)
        .bind(&one.review)
        .bind(one.finding)
        .bind(one.became.repaired())
        .bind(&one.why)
        .fetch_one(&mut *tx)
        .await?;
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether an agent designs in this task before anything is built.
pub(crate) async fn designs(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM phases WHERE space=? AND task=? AND designs=1)",
    )
    .bind(space)
    .bind(task)
    .fetch_one(tx)
    .await
}

/// Save the yes to a brief. What it means for the rest of the task is up to the caller.
pub(crate) async fn accept(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    task: &str,
    number: i64,
    revision: i64,
) -> Result<()> {
    sqlx::query("INSERT INTO brief_yes(space,task,number,revision,by) VALUES (?,?,?,?,?)")
        .bind(tap.space)
        .bind(task)
        .bind(number)
        .bind(revision)
        .bind(tap.owner)
        .execute(tx)
        .await?;
    Ok(())
}

/// Whether this revision is one, in a task where an agent designs.
pub(crate) async fn is_a_design(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    revision: i64,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM design_versions WHERE space=? AND task=? AND revision=?)",
    )
    .bind(space)
    .bind(task)
    .bind(revision)
    .fetch_one(tx)
    .await
}

/// This revision is a design and no brief. `by` is empty if the owner wrote it.
pub(crate) async fn is_design(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    revision: i64,
    by: Option<&Worker>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO design_versions(space,task,revision,phase,generation,accepted)
        VALUES (?1,?2,?3,?4,?5,
            (SELECT coalesce(max(number),0) FROM brief_yes WHERE space=?1 AND task=?2))",
    )
    .bind(space)
    .bind(task)
    .bind(revision)
    .bind(by.map(|worker| &worker.phase))
    .bind(by.map(|worker| worker.generation))
    .execute(tx)
    .await?;
    Ok(())
}
