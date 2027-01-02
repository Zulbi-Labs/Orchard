// Decides: data, rights, start
//! The read-only part of a return to an accepted draft. A worker can name only the numbers
//! in its own brief. Its assessment has no destination, no authority and no operation ID.

#[path = "review_repairs.rs"]
mod repair;
use orchard_core::review_requests::Opinion;
pub use repair::RepairHistory;
pub(crate) use repair::{
    Carry, Permission, Scope, after_budget, carried, carry_repair, changing, changing_after,
    merging, missed_replies, needs_acceptance, recheck, repair_stop, standing,
};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    Store,
    leads::may_act,
    runs::{Ending, close_run},
    values::from_json,
    workers::Worker,
};

pub struct ReviewReading {
    pub builder: String,
    pub files: String,
    pub publication: i64,
    pub head: String,
    pub result: String,
    pub requests: Vec<ReviewToAssess>,
}

pub struct ReviewToAssess {
    pub number: i64,
    pub place: String,
    pub comments: Vec<(String, String)>,
}

fn named(opinion: Opinion) -> &'static str {
    match opinion {
        Opinion::Question => "question",
        Opinion::Disagree => "disagree",
        Opinion::Inside => "inside",
        Opinion::Outside => "outside",
        Opinion::Unsure => "unsure",
    }
}

/// The brief and the final answer both refer to the snapshot kept when the run was reserved.
/// A later action has to prove again that the same conversation still waits at the source.
async fn reading(tx: &mut SqliteConnection, worker: &Worker) -> Result<Option<ReviewReading>> {
    if !may_act(tx, worker).await? {
        return Ok(None);
    }
    let rows = sqlx::query(
        "SELECT a.publication, a.builder, b.head, r.files, r.summary, q.position, n.place, q.conversation
        FROM review_batches b
        JOIN review_rights a ON a.space=b.space AND a.number=b.allowed_by AND a.ended IS NULL
        JOIN phases p ON p.space=b.space AND p.id=b.phase AND p.review_task=a.task
        JOIN results r ON r.space=b.space AND r.id=b.result AND r.phase=a.builder
            AND r.publication=a.publication AND r.decision='accepted' AND NOT r.superseded
        JOIN sendings s ON s.space=b.space AND s.id=b.sending AND s.task=a.task
            AND s.stood='open' AND s.later IS NULL AND s.commit_id=b.head AND s.is_draft
        JOIN artifact_links l ON l.space=b.space AND l.id=b.link AND l.artifact=s.artifact
            AND l.task=a.task AND l.confirmed AND l.ended IS NULL
        JOIN review_questions q ON q.space=b.space AND q.batch=b.id
        JOIN artifact_news n ON n.space=q.space AND n.seq=q.seq
        WHERE b.space=?1 AND b.phase=?2 AND b.generation=?3
        AND NOT EXISTS (SELECT 1 FROM drops x WHERE x.space=b.space AND x.task=a.task AND x.taken_up IS NULL)
        AND NOT EXISTS (SELECT 1 FROM held_tasks x WHERE x.space=b.space AND x.task=a.task)
        AND NOT EXISTS (SELECT 1 FROM plans x WHERE x.space=b.space AND x.task=a.task AND x.done IS NOT NULL)
        AND a.publication=(SELECT max(number) FROM publications WHERE space=b.space AND task=a.task)
        AND a.revision=(SELECT max(number) FROM revisions WHERE space=b.space AND task=a.task)
        ORDER BY q.position",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_all(&mut *tx)
    .await?;
    let Some(first) = rows.first() else {
        return Ok(None);
    };
    let still = pending(tx, &worker.space, None, 0)
        .await?
        .into_iter()
        .filter(|one| one.reader.as_ref() == Some(&worker.phase))
        .count();
    if still != rows.len() {
        return Ok(None);
    }
    let mut requests = Vec::new();
    for row in &rows {
        requests.push(ReviewToAssess {
            number: row.try_get("position")?,
            place: row
                .try_get::<Option<String>, _>("place")?
                .unwrap_or_default(),
            comments: from_json(row.try_get("conversation")?)?,
        });
    }
    Ok(Some(ReviewReading {
        builder: first.try_get("builder")?,
        files: first.try_get("files")?,
        publication: first.try_get("publication")?,
        head: first.try_get("head")?,
        result: first.try_get("summary")?,
        requests,
    }))
}

impl Store {
    pub async fn reviews_to_read(&self, worker: &Worker) -> Result<Option<ReviewReading>> {
        let mut tx = self.write().await?;
        let found = reading(&mut tx, worker).await?;
        tx.commit().await?;
        Ok(found)
    }

    pub async fn assess_reviews(
        &self,
        worker: &Worker,
        opinions: &[(i64, Opinion, String)],
    ) -> Result<Option<bool>> {
        let mut tx = self.write().await?;
        let Some(brief) = reading(&mut tx, worker).await? else {
            tx.commit().await?;
            return Ok(None);
        };
        if brief.requests.len() != opinions.len()
            || brief
                .requests
                .iter()
                .zip(opinions)
                .any(|(q, (n, _, words))| {
                    q.number != *n || words.trim().is_empty() || words.chars().count() > 1200
                })
        {
            return Ok(Some(false));
        }
        for (number, opinion, words) in opinions {
            let saved = sqlx::query(
                "UPDATE review_questions SET opinion=?4,words=?5 WHERE space=?1 AND opinion IS NULL
                AND position=?6 AND batch=(SELECT id FROM review_batches WHERE space=?1 AND phase=?2 AND generation=?3)",
            )
            .bind(&worker.space)
            .bind(&worker.phase)
            .bind(worker.generation)
            .bind(named(*opinion))
            .bind(words)
            .bind(number)
            .execute(&mut *tx)
            .await?;
            if saved.rows_affected() != 1 {
                return Ok(None);
            }
        }
        close_run(&mut tx, worker, Ending::Finished).await?;
        tx.commit().await?;
        Ok(Some(true))
    }

    pub async fn reviews_assessed(&self, worker: &Worker) -> Result<i64> {
        sqlx::query_scalar(
            "SELECT count(*) FROM review_questions q JOIN review_batches b
            ON q.space=b.space AND q.batch=b.id WHERE b.space=? AND b.phase=? AND b.generation=?
            AND q.opinion IS NOT NULL",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&self.0)
        .await
    }
}

use crate::{ByItself, DraftRight, commands::Tap, pauses::For, projects::dispatch, values::json};
use orchard_core::{Disposition, Trigger, review_requests::MOST};

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ReviewPermission {
    pub builder: String,
    pub account: String,
    // Observed by the Host. A repeat of the original tap need not observe it again.
    #[serde(skip)]
    pub known_as: Option<String>,
    pub reviewers: Vec<String>,
    pub starts: i64,
    pub rounds: i64,
    pub answer: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair: Option<bool>,
}

/// Only a fresh approval can join these two receipts. A later yes to the same design,
/// even with identical choices, cannot inherit this permission.
pub(crate) async fn approve(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    task: &str,
    choice: Option<&ReviewPermission>,
    starts: Option<ByItself<'_>>,
    draft: Option<DraftRight<'_>>,
) -> Result<bool> {
    let space = tap.space;
    sqlx::query(
        "UPDATE review_rights SET ended=CAST(unixepoch('subsec')*1000 AS INTEGER)
        WHERE space=? AND task=? AND ended IS NULL",
    )
    .bind(space)
    .bind(task)
    .execute(&mut *tx)
    .await?;
    let Some(choice) = choice else {
        return Ok(true);
    };
    let (Some(starts), Some(draft)) = (starts, draft) else {
        return Ok(false);
    };
    let bound = draft.bound;
    if (choice.repair == Some(true) && starts.tries <= 0)
        || choice.reviewers.is_empty()
        || choice.reviewers.len() > 100
        || !(1..=MOST).contains(&choice.rounds)
        || !(1..=10).contains(&choice.starts)
        || draft.kind != "orchard/pull-request"
        || bound.account.is_empty()
        || !starts.phases.iter().any(|(id, _)| id == &choice.builder)
        || choice.reviewers.iter().any(|id| {
            id == &bound.account
                || !matches!(id.split_once('/'),
            Some((host, uid)) if host == bound.host && uid.parse::<u64>().is_ok_and(|n| n>0))
        })
    {
        return Ok(false);
    }
    let policy = starts
        .agents
        .iter()
        .find(|step| step.phase == choice.builder)
        .map_or(starts.policy, |step| step.policy);
    if dispatch(
        tx,
        space,
        &choice.account,
        policy,
        Trigger::ReviewRequest,
        For::Phase(&choice.builder),
    )
    .await?
        != Some(Disposition::EligibleForDispatch)
    {
        return Ok(false);
    }
    let saved = sqlx::query(
        "INSERT INTO review_rights(space,task,publication,builder,revision,pause,starts_with,draft,
            kind_yes,overrides,reviewers,since,starts,rounds,answer,owner,at,sign_outs,known_as)
        SELECT d.space,d.task,d.publication,p.id,d.revision,d.pause,b.number,d.number,y.number,
            (SELECT coalesce(max(number),0) FROM kind_overrides WHERE space=d.space AND kind=d.kind),?5,
            (SELECT coalesce(max(seq),0) FROM events),?6,?7,?8,?9,CAST(unixepoch('subsec')*1000 AS INTEGER),
            payer.sign_outs,?10
        FROM draft_rights d JOIN kind_yes y ON y.space=d.space AND y.kind=d.kind AND y.ended_at IS NULL
        JOIN beforehand b ON b.space=d.space AND b.task=d.task AND b.publication=d.publication
            AND b.revision=d.revision AND b.ended IS NULL AND b.answers IS NULL AND NOT b.designs
        JOIN beforehand_phases h ON h.number=b.number AND h.space=b.space AND coalesce(h.agent,b.account)=?4
        JOIN accounts payer ON payer.space=b.space AND payer.id=?4 AND payer.signed_out IS NOT 1
            AND (?10 IS NULL OR payer.checked_name=?10)
        JOIN phases p ON p.space=b.space AND p.task=b.task AND p.id=h.phase AND p.id=?3
            AND p.line IS NOT NULL AND NOT p.read_only AND NOT p.designs
        WHERE d.space=?1 AND d.task=?2 AND d.ended_at IS NULL
        AND d.number=(SELECT max(number) FROM draft_rights WHERE space=?1 AND task=?2)
        AND b.number=(SELECT max(number) FROM beforehand WHERE space=?1 AND task=?2 AND answers IS NULL)
        AND (SELECT count(*) FROM lines WHERE space=?1 AND task=?2 AND out_by IS NULL)=1
        AND (SELECT count(*) FROM news_people WHERE space=?1 AND kind=d.kind AND NOT everyone
             AND person IN (SELECT value FROM json_each(?5)))=json_array_length(?5)",
    )
    .bind(space).bind(task).bind(&choice.builder).bind(&choice.account)
    .bind(json(&choice.reviewers)).bind(choice.starts).bind(choice.rounds).bind(choice.answer)
    .bind(tap.owner).bind(&choice.known_as).execute(&mut *tx).await?;
    if saved.rows_affected() != 1 {
        return Ok(false);
    }
    if choice.repair == Some(true) {
        sqlx::query("INSERT INTO repair_rights(number) VALUES (?)")
            .bind(saved.last_insert_rowid())
            .execute(tx)
            .await?;
    }
    Ok(true)
}

use crate::{
    Asks, MayStart, Order, commands::Touches, leads::next_run, pauses::PauseShown, read::limits,
    values::new_id,
};
use orchard_core::review_requests::{Next, Progress, Standing, next};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReview {
    pub task: String,
    pub artifact: String,
    pub builder: String,
    pub account: String,
    pub person: Option<String>,
    pub asks: Asks,
    pub permission: i64,
    account_budget: String,
    starts_with: i64,
    pub same_model: bool,
    pub link: String,
    pub head: String,
    pub result: String,
    pub sending: String,
    pub digest: String,
    pub viewer: String,
    pub posting: String,
    pub base: String,
    pub branch: String,
    pub repository: String,
    pub thread: String,
    pub seq: i64,
    pub entry: String,
    pub writer: String,
    pub updated: String,
    pub comments: Vec<(String, String)>,
    pub words: Option<String>,
    pub next: Next,
    pub repaired: bool,
    reader: Option<String>,
    action: Option<String>,
    reading: i64,
}

fn opinion(value: &str) -> Opinion {
    match value {
        "question" => Opinion::Question,
        "disagree" => Opinion::Disagree,
        "inside" => Opinion::Inside,
        "outside" => Opinion::Outside,
        _ => Opinion::Unsure,
    }
}

async fn pending(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    now: i64,
) -> Result<Vec<PendingReview>> {
    current(tx, space, task, now, Looking::Due).await
}

enum Looking {
    Due,
    Launch(i64),
    Budget,
}

async fn current(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    now: i64,
    looking: Looking,
) -> Result<Vec<PendingReview>> {
    let launching = match looking {
        Looking::Launch(seq) => Some(seq),
        _ => None,
    };
    let mut found = vec![];
    let rows = sqlx::query(concat!(
        include_str!("reviews_due.sql"),
        " AND ",
        crate::beforehand::confirmed_sign_in!(
            "payer",
            "iif(h.agent IS NULL,f.signed_in,h.person)",
            "a.sign_outs",
            "a.known_as"
        ),
        " ORDER BY a.number,n.seq"
    ))
    .bind(space)
    .bind(task)
    .bind(launching)
    .fetch_all(&mut *tx)
    .await?;
    for row in rows {
        let task: String = row.try_get("task")?;
        if Touches::Task(&task).refused(tx, space).await?.is_some() {
            continue;
        }
        let artifact: String = row.try_get("artifact")?;
        if crate::artifacts::place_rest_in(tx, space, &artifact)
            .await?
            .is_some()
        {
            continue;
        }
        let entries: &str = row.try_get("entries")?;
        let comments: Vec<(String, String)> = sqlx::query_as(
            "SELECT coalesce(e.by_name,''), e.text FROM json_each(?1) i
            JOIN artifact_entries e ON e.space=?2 AND e.artifact=?3 AND e.id=i.value
                AND e.sort='line_comment' AND e.here ORDER BY i.key",
        )
        .bind(entries)
        .bind(space)
        .bind(&artifact)
        .fetch_all(&mut *tx)
        .await?;
        let ids: Vec<String> = from_json(entries)?;
        if comments.len() != ids.len() || comments.is_empty() || comments.len() > 50 {
            continue;
        }
        let thread: String = row.try_get("thread")?;
        let permission: i64 = row.try_get("permission")?;
        let (answered, disagreed):(i64,bool)=sqlx::query_as(
            "SELECT count(*) FILTER(WHERE x.state='did' OR (f.seq IS NOT NULL AND q.seq<>?4)),coalesce(max(x.state='did' AND q.opinion='disagree'),0) FROM review_questions q
            JOIN review_batches b ON b.space=q.space AND b.id=q.batch
            LEFT JOIN artifact_actions x ON x.space=q.space AND x.id=q.action
            LEFT JOIN review_repairs f ON f.space=q.space AND f.seq=q.seq
            WHERE q.space=?1 AND b.allowed_by=?2 AND q.thread=?3")
            .bind(space).bind(permission).bind(&thread).bind(row.try_get::<i64,_>("seq")?).fetch_one(&mut *tx).await?;
        let link: String = row.try_get("link")?;
        let result: String = row.try_get("result")?;
        let sending: String = row.try_get("sending")?;
        let head: String = row.try_get("commit_id")?;
        let updated: String = row.try_get("updated")?;
        let reader: Option<String> = row.try_get("reader")?;
        let repaired: bool = row.try_get("repaired")?;
        let scope = if repaired {
            Scope::Request(row.try_get("seq")?)
        } else {
            Scope::Grant(permission)
        };
        let repair = row.try_get::<bool, _>("repair")?
            && standing(tx, space, scope).await? == Permission::Live;
        if repaired && !repair {
            continue;
        }
        if reader.is_some()
            && ((!repaired
                && (row.try_get::<&str, _>("read_head")? != head
                    || row.try_get::<&str, _>("read_result")? != result
                    || row.try_get::<&str, _>("read_sending")? != sending))
                || row.try_get::<&str, _>("read_link")? != link
                || row.try_get::<&str, _>("was")? != updated
                || row.try_get::<&str, _>("conversation")? != json(&comments))
        {
            continue;
        }
        let progress = if let Some(sent) = row.try_get::<Option<&str>, _>("sent")? {
            match sent {
                "running" => Progress::Sending,
                "did" => Progress::Answered,
                _ => Progress::Unknown,
            }
        } else if repaired && launching.is_none() {
            repair::checked(
                tx,
                space,
                &task,
                row.try_get("builder")?,
                row.try_get("built_files")?,
                row.try_get("seq")?,
            )
            .await?
        } else if let Some(said) = row.try_get::<Option<&str>, _>("opinion")? {
            Progress::Read(opinion(said))
        } else if reader.is_none() {
            Progress::New
        } else if row.try_get("active")? {
            Progress::Evaluating
        } else {
            Progress::Interrupted
        };
        let seen: i64 = row.try_get("at")?;
        let read: i64 = row.try_get("read_at")?;
        let about = About::Artifact {
            artifact: &artifact,
            task: &task,
        };
        let can_reply =
            row.try_get("answer")? && held(tx, space, Action::Answer, about).await?.is_none();
        let mut tries_left = 0;
        let mut merging = false;
        if repair && progress == Progress::Read(Opinion::Inside) {
            tries_left = repair::allowance(
                tx,
                space,
                &task,
                row.try_get("builder")?,
                row.try_get("starts_with")?,
            )
            .await?
            .map_or(0, |(_, remaining)| remaining);
            merging = repair::merging(tx, space, &artifact).await?;
        }
        let next = next(Standing {
            own: true,
            current: true,
            chosen: true,
            evaluate: true,
            wait: row.try_get("working")? || now.saturating_sub(seen) < 30_000 || read < seen,
            reply: can_reply,
            repair,
            tries_left,
            budget: match row.try_get::<&str, _>("budget")? {
                "spent" => orchard_core::Budget::Spent,
                "left" => orchard_core::Budget::Left,
                "no_limit" => orchard_core::Budget::NoLimit,
                _ => orchard_core::Budget::NotSet,
            },
            merging,
            starts_left: row.try_get("left")?,
            rounds: row.try_get("rounds")?,
            answered,
            disagreed,
            progress,
        });
        if !matches!(looking, Looking::Budget)
            && let Some(waiting) = row.try_get::<Option<&str>, _>("waiting")?
            && let Next::Ask(owner) = next
            && owner.waiting() == Some(waiting)
        {
            continue;
        }
        found.push(PendingReview {
            task,
            artifact,
            permission,
            account_budget: row.try_get("budget")?,
            starts_with: row.try_get("starts_with")?,
            same_model: row.try_get("same_model")?,
            link,
            result,
            head: head.clone(),
            sending,
            thread,
            updated,
            reader,
            comments,
            next,
            builder: row.try_get("builder")?,
            account: row.try_get("account")?,
            person: row.try_get("person")?,
            asks: Asks {
                model: row.try_get("model")?,
                effort: row.try_get("effort")?,
            },
            digest: row.try_get("digest")?,
            viewer: row.try_get("viewer")?,
            posting: row.try_get("posting")?,
            base: row.try_get("base")?,
            branch: row.try_get("branch")?,
            repository: row.try_get("repository")?,
            seq: row.try_get("seq")?,
            entry: row.try_get("entry")?,
            writer: row.try_get("by_id")?,
            repaired,
            words: if repaired {
                Some(format!("Updated in {head}."))
            } else {
                row.try_get("words")?
            },
            action: row.try_get("action")?,
            reading: row.try_get("reading")?,
        });
    }
    Ok(found)
}

async fn may_start(
    tx: &mut SqliteConnection,
    space: &str,
    one: &PendingReview,
    policy: orchard_core::RoutePolicy,
) -> Result<bool> {
    let allowed = dispatch(
        tx,
        space,
        &one.account,
        policy,
        Trigger::ReviewRequest,
        For::Phase(&one.builder),
    )
    .await?;
    Ok(allowed == Some(Disposition::EligibleForDispatch)
        && !limits(tx, space, 0)
            .await?
            .holds(&one.account, None, one.asks.model.as_deref()))
}

impl Store {
    pub async fn pending_reviews(
        &self,
        space: &str,
        task: Option<&str>,
        now: i64,
    ) -> Result<Vec<PendingReview>> {
        let mut tx = self.0.begin().await?;
        let mut found = pending(&mut tx, space, task, now).await?;
        found.retain(|item| !matches!(item.next, Next::Wait | Next::Quiet));
        // Reopening retires the accepted commit. First give the owner every wider
        // request in the same batch and send any answers that belong to that commit.
        found.sort_by_key(|item| item.next == Next::Repair);
        Ok(found)
    }

    /// The right is spent with the worker, before the Host can launch it. A failed run still counts.
    pub async fn begin_review(
        &self,
        space: &str,
        one: &PendingReview,
        agent: MayStart<'_>,
        now: i64,
    ) -> Result<Option<Worker>> {
        let mut tx = self.write().await?;
        let group: Vec<_> = pending(&mut tx, space, Some(&one.task), now)
            .await?
            .into_iter()
            .filter(|q| {
                q.next == Next::Evaluate
                    && q.permission == one.permission
                    && q.sending == one.sending
                    && q.link == one.link
            })
            .take(10)
            .collect();
        if group.first() != Some(one) || !may_start(&mut tx, space, one, agent.policy).await? {
            return Ok(None);
        }
        let phase = new_id(&mut tx, "p").await?;
        sqlx::query(
            "INSERT INTO phases(space,id,review_task,position,name,purpose,proof,read_only,skills)
            VALUES (?,?,?,0,'Read the review','','',1,'[]')",
        )
        .bind(space)
        .bind(&phase)
        .bind(&one.task)
        .execute(&mut *tx)
        .await?;
        let order = Order {
            account: &one.account,
            publication: 0,
            plan: 0,
            pause: PauseShown::default(),
            policy: agent.policy,
            reach: agent.reach,
            asks: &one.asks,
        };
        let worker = next_run(&mut tx, space, &phase, None, agent.base, &order, true)
            .await?
            .worker;
        sqlx::query(
            "UPDATE runs SET allowed_as=(SELECT known_as FROM review_rights WHERE number=?)
             WHERE space=? AND phase=? AND generation=?",
        )
        .bind(one.permission)
        .bind(space)
        .bind(&phase)
        .bind(worker.generation)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO run_deadlines(space,phase,generation,at) VALUES (?,?,1,unixepoch()+900)",
        )
        .bind(space)
        .bind(&phase)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO review_batches(space,id,allowed_by,sending,link,reading,head,result,phase,generation,at)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?2,1,?9)")
            .bind(space).bind(&phase).bind(one.permission).bind(&one.sending).bind(&one.link)
            .bind(one.reading).bind(&one.head).bind(&one.result).bind(now).execute(&mut *tx).await?;
        for (position, q) in (1_i64..).zip(group) {
            sqlx::query(
                "INSERT INTO review_questions(space,batch,thread,seq,position,conversation,updated)
                VALUES (?,?,?,?,?,?,?)",
            )
            .bind(space)
            .bind(&phase)
            .bind(q.thread)
            .bind(q.seq)
            .bind(position)
            .bind(json(&q.comments))
            .bind(q.updated)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(Some(worker))
    }
}

impl Store {
    /// A pause, revoked permission or changed conversation can arrive while the process is prepared.
    pub async fn may_read_reviews(
        &self,
        worker: &Worker,
        policy: orchard_core::RoutePolicy,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let Some(brief) = reading(&mut tx, worker).await? else {
            return Ok(false);
        };
        let current = pending(&mut tx, &worker.space, None, 0).await?;
        let Some(one) = current
            .iter()
            .find(|q| q.reader.as_ref() == Some(&worker.phase))
        else {
            return Ok(false);
        };
        let allowed =
            !brief.requests.is_empty() && may_start(&mut tx, &worker.space, one, policy).await?;
        tx.commit().await?;
        Ok(allowed)
    }
}

use crate::{
    ActionWords,
    artifacts::values_json,
    board::{tell, tick},
    needs_person::{About, held},
};
use orchard_core::{artifact::Values, needs_person::Action, review_requests::Owner};

pub struct ReviewAnswer<'a> {
    pub input: &'a Values,
    pub settings: &'a Values,
    pub operation: &'a str,
    pub words: &'a ActionWords,
}

pub struct ReviewNote {
    pub thread: String,
    pub reason: Option<String>,
    pub words: Option<String>,
    pub seq: i64,
    pub entry: String,
    pub answer: Option<String>,
}

impl Store {
    /// The program asks just before its one write. The permission and its consumption are atomic.
    pub async fn send_review_answer(
        &self,
        space: &str,
        one: &PendingReview,
        answer: ReviewAnswer<'_>,
        now: i64,
    ) -> Result<Option<String>> {
        let mut tx = self.write().await?;
        let about = About::Artifact {
            artifact: &one.artifact,
            task: &one.task,
        };
        if one.next != Next::Reply
            || !pending(&mut tx, space, Some(&one.task), now)
                .await?
                .contains(one)
            || held(&mut tx, space, Action::Answer, about).await?.is_some()
            || crate::holds::hold_on(&mut tx, space, &one.artifact)
                .await?
                .is_some()
            || crate::holds::elsewhere(&mut tx, space, &one.artifact)
                .await?
                .is_some()
        {
            return Ok(None);
        }
        let id = new_id(&mut tx, "x").await?;
        sqlx::query("INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,operation,
            state,by,task,at,decided_by,rule,decided_at,reading,settings,does)
            VALUES (?1,?2,?3,'answer',?4,?5,?6,?7,?8,'running','rule',?9,?10,'rule',
            'Answer reviews on this draft',?10,?11,?12,'[\"answer\"]')")
            .bind(space).bind(&id).bind(&one.artifact).bind(values_json(answer.input))
            .bind(&one.head).bind(&one.digest).bind(json(answer.words)).bind(answer.operation)
            .bind(&one.task).bind(now).bind(one.reading).bind(values_json(answer.settings)).execute(&mut *tx).await?;
        let saved = sqlx::query(if one.repaired {
            "UPDATE review_repairs SET action=? WHERE space=? AND seq=? AND action IS NULL"
        } else {
            "UPDATE review_questions SET action=? WHERE space=? AND seq=? AND action IS NULL"
        })
        .bind(&id)
        .bind(space)
        .bind(one.seq)
        .execute(&mut *tx)
        .await?;
        if saved.rows_affected() != 1 {
            return Ok(None);
        }
        tx.commit().await?;
        Ok(Some(id))
    }

    pub async fn refer_review(
        &self,
        space: &str,
        one: &PendingReview,
        reason: Owner,
        now: i64,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        if !pending(&mut tx, space, Some(&one.task), now)
            .await?
            .contains(one)
        {
            return Ok(false);
        }
        refer(&mut tx, space, one, reason).await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn review_notes(
        &self,
        space: &str,
        task: &str,
        artifact: &str,
    ) -> Result<Vec<ReviewNote>> {
        let rows=sqlx::query("WITH notes AS (
            SELECT b.allowed_by,q.thread,q.seq,q.words,coalesce(q.action,f.action) AS action FROM review_batches b
                JOIN review_questions q ON q.space=b.space AND q.batch=b.id
                LEFT JOIN review_repairs f ON f.space=q.space AND f.seq=q.seq WHERE b.space=?1
            UNION ALL SELECT allowed_by,thread,seq,NULL,NULL FROM review_referrals WHERE space=?1)
            SELECT n.thread,o.reason,n.words,n.seq,e.entry,CASE WHEN x.state='did' THEN x.entry END AS answer
            FROM notes n JOIN review_rights a ON a.number=n.allowed_by AND a.space=?1 AND a.task=?2
            JOIN artifact_news e ON e.space=a.space AND e.seq=n.seq AND e.artifact=?3
            LEFT JOIN review_referrals o ON o.space=a.space AND o.allowed_by=a.number AND o.seq=n.seq
            LEFT JOIN artifact_actions x ON x.space=a.space AND x.id=n.action
            ORDER BY n.seq DESC,n.words IS NULL")
            .bind(space).bind(task).bind(artifact).fetch_all(&self.0).await?;
        rows.into_iter()
            .map(|row| {
                Ok(ReviewNote {
                    thread: row.try_get("thread")?,
                    reason: row.try_get("reason")?,
                    words: row.try_get("words")?,
                    seq: row.try_get("seq")?,
                    entry: row.try_get("entry")?,
                    answer: row.try_get("answer")?,
                })
            })
            .collect()
    }
}

async fn refer(
    tx: &mut SqliteConnection,
    space: &str,
    one: &PendingReview,
    reason: Owner,
) -> Result<()> {
    let says = match reason {
        Owner::BudgetSpent => "The budget is spent.",
        Owner::BudgetMissing => "No budget is set.",
        Owner::AnotherRepair => {
            "Another request reopened this draft. Check this one against the new work."
        }
        Owner::CheckRepair => "Check the repair before answering.",
        Owner::Wider => "This change goes beyond the design.",
        Owner::Tries => "No tries remain for this repair.",
        Owner::Repair => "The builder recommends a repair.",
        Owner::Unsure => "The builder needs your decision.",
        Owner::Again => "The builder disagreed again.",
        Owner::NoStart => "The builder cannot start this review.",
        Owner::NoAnswer => "An answer needs you.",
        Owner::Rounds => "The conversation reached its last round.",
        Owner::Starts => "The builder reached the review limit.",
        Owner::Interrupted => "The review stopped before the builder answered.",
        Owner::UncertainSend => "Check whether the answer reached the pull request.",
    };
    let at = tick(tx).await?;
    sqlx::query("INSERT INTO review_referrals(space,allowed_by,thread,seq,reason,at,waiting) VALUES(?,?,?,?,?,?,?)
            ON CONFLICT(space,allowed_by,thread) DO UPDATE SET reason=excluded.reason,at=excluded.at,waiting=excluded.waiting
            WHERE review_referrals.waiting IS NOT NULL AND review_referrals.seq=excluded.seq")
            .bind(space).bind(one.permission).bind(&one.thread).bind(one.seq).bind(says).bind(at).bind(reason.waiting())
            .execute(&mut *tx).await?;
    // A link that only observed this event had no news for the owner. Never revive
    // a message they already dismissed or pass an assessment to another worker.
    sqlx::query(
        "INSERT INTO link_news(space,link,seq,state,wakes) VALUES (?,?,?,'held',0)
            ON CONFLICT(space,link,seq) DO UPDATE SET state='held',wakes=0 WHERE state='waiting'",
    )
    .bind(space)
    .bind(&one.link)
    .bind(one.seq)
    .execute(&mut *tx)
    .await?;
    tell(tx, space, says, at, std::slice::from_ref(&one.task)).await?;
    Ok(())
}
