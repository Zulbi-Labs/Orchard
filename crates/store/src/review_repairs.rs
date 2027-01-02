// Decides: data, rights, start
//! A repair spends a try of the original build approval. Taking back the result and
//! reserving the next generation must succeed together, including after a restart.

use super::{Looking, Next, PendingReview, current, may_start, pending};
use crate::{
    OfKind, Order, Store, Tap, Worker,
    beforehand::{self, Beforehand},
    holds, initiatives, left_out,
    results::{self, Proposal},
    workers,
};
use orchard_core::{
    beforehand::{Decision, Moment},
    handoff::Asker,
};
use sqlx::{Result, Row, SqliteConnection};

pub(super) async fn allowance(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
    number: i64,
) -> Result<Option<(Beforehand, i64)>> {
    let Some(yes) = beforehand::read(tx, space, Some(task)).await?.remove(task) else {
        return Ok(None);
    };
    if yes.number != number
        || yes.ended.is_some()
        || yes.working.is_some()
        || yes.decision(Moment::Retry) != Decision::Start
    {
        return Ok(None);
    }
    let Some(builder) = yes
        .begun
        .iter()
        .find(|p| p.id == phase && p.is_change && p.over && !p.unidentified)
    else {
        return Ok(None);
    };
    let left = yes.tries - builder.used;
    Ok(Some((yes, left)))
}

/// The budget tap must include a repair it would release, just like an ordinary retry.
pub(crate) async fn after_budget(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
) -> Result<Vec<beforehand::ToStart>> {
    use crate::needs_person::{About, held};
    use orchard_core::{needs_person::Action, review_requests::Owner};
    let mut out = Vec::new();
    let now = sqlx::query_scalar("SELECT CAST(unixepoch('subsec')*1000 AS INTEGER)")
        .fetch_one(&mut *tx)
        .await?;
    for one in current(tx, space, None, now, Looking::Budget).await? {
        if one.account != account
            || !matches!(
                one.next,
                Next::Ask(Owner::BudgetSpent | Owner::BudgetMissing)
            )
            || out
                .iter()
                .any(|s: &beforehand::ToStart| s.phase == one.builder)
            || held(tx, space, Action::Start, About::Phase(&one.builder))
                .await?
                .is_some()
        {
            continue;
        }
        let Some((yes, 1..)) =
            allowance(tx, space, &one.task, &one.builder, one.starts_with).await?
        else {
            continue;
        };
        let Some(step) = yes.begun.iter().find(|s| s.id == one.builder) else {
            continue;
        };
        out.push(beforehand::ToStart {
            task: one.task,
            phase: one.builder,
            account: one.account,
            asks: one.asks,
            signed_in: one.person,
            approval: yes.number,
            at: yes.at,
            exact_models: yes.exact_models,
            same_model: one.same_model,
            follows: step.follows,
            again: true,
            answers: false,
            after_files: false,
            without: yes.without,
            limited: false,
            needs: None,
            paused: false,
            away: false,
        });
    }
    Ok(out)
}

pub(crate) async fn merging(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<bool> {
    let waiting: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS(SELECT 1 FROM artifact_actions WHERE space=?1 AND artifact IN {same}
            AND state='running' AND merge_send='waiting') OR EXISTS(
            SELECT 1 FROM artifacts WHERE space=?1 AND id IN {same} AND (queue_seen IS NOT NULL
              OR fields->>'in_queue'=1 OR fields->>'auto_merge'=1))",
        same = holds::SAME
    ))
    .bind(space)
    .bind(artifact)
    .fetch_one(&mut *tx)
    .await?;
    Ok(waiting
        || holds::waiting(tx, space, artifact).await?
        || holds::under_way(
            tx,
            space,
            artifact,
            ("orchard/pull-request", &OfKind::default()),
        )
        .await?)
}

/// Applies to both a tap and a rule, even on another card for the same change.
/// Only a fresh acceptance of the work in the draft lifts this stop.
pub(crate) async fn changing(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<bool> {
    changing_after(tx, space, artifact, None).await
}

/// Only work_when can supply the matching sending and final result of a preview.
pub(crate) async fn changing_after(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    preview: Option<&(String, String)>,
) -> Result<bool> {
    sqlx::query_scalar(&format!("SELECT EXISTS (
        SELECT 1 FROM review_repairs f JOIN review_questions q ON q.space=f.space AND q.seq=f.seq
        JOIN review_batches b ON b.space=q.space AND b.id=q.batch
        JOIN sendings old ON old.space=b.space AND old.id=b.sending
        WHERE f.space=?1 AND old.artifact IN {} AND NOT EXISTS (
            SELECT 1 FROM sendings s JOIN artifacts a ON a.space=s.space AND a.id=s.artifact AND a.version=s.commit_id
            JOIN results r ON r.space=s.space AND r.phase=f.phase AND r.files=s.files AND r.generation>=f.generation
                AND NOT r.superseded AND (r.decision='accepted' OR (s.id=?3 AND r.id=?4 AND r.decision IS NULL))
            WHERE s.space=old.space AND s.task=old.task AND s.artifact=old.artifact AND s.line=old.line
                AND s.later IS NULL AND s.state='opened' AND s.as_sent AND s.verified
                AND (s.id=?3 OR EXISTS (
                    SELECT 1 FROM sending_results sr JOIN task_results t ON t.space=sr.space AND t.result=sr.result
                    WHERE sr.space=s.space AND sr.sending=s.id AND sr.commit_id=s.commit_id
                    AND t.task=s.task AND t.line=s.line AND t.files=s.files AND NOT t.is_out))))",holds::SAME))
        .bind(space).bind(artifact).bind(preview.map(|p|&p.0)).bind(preview.map(|p|&p.1)).fetch_one(tx).await
}

/// A repair's outcome always goes back to a person. A standing acceptance rule
/// cannot tell whether a review request was addressed.
pub(crate) async fn needs_acceptance(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    generation: i64,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM review_repairs WHERE space=? AND phase=? AND generation=?)",
    )
    .bind(space)
    .bind(phase)
    .bind(generation)
    .fetch_one(tx)
    .await
}

/// A repeat review must not inherit permission from a different draft or an owner tap.
/// No row means that this start has nothing to do with a repair.
pub(crate) async fn recheck(
    tx: &mut SqliteConnection,
    space: &str,
    number: i64,
    phase: &str,
    follows: i64,
) -> Result<Option<(String, bool)>> {
    let row:Option<(String,bool,i64)>=sqlx::query_as("SELECT old.artifact, EXISTS(
        SELECT 1 FROM sendings s JOIN artifacts d ON d.space=s.space AND d.id=s.artifact
          AND d.version=s.commit_id AND d.fields->>'draft'=1 AND d.fields->>'state'='open'
          AND NOT d.gone AND d.why IS NULL AND d.kept=d.looks AND d.hold IN ('none','no')
        JOIN artifact_links l ON l.space=s.space AND l.id=b.link AND l.task=a.task AND l.artifact=d.id AND l.ended IS NULL AND l.confirmed
        JOIN results r ON r.space=f.space AND r.phase=f.phase AND r.generation=f.generation
          AND r.decision='accepted' AND NOT r.superseded AND r.publication=a.publication
        WHERE s.space=a.space AND s.task=a.task AND s.by_design=a.draft AND s.artifact=old.artifact
          AND s.state='opened' AND s.stood='open' AND s.later IS NULL AND s.as_sent AND s.is_draft
          AND s.verified AND s.by_us AND NOT s.let_be AND s.unsure_since IS NULL),f.seq
        FROM repair_rechecks c JOIN review_repairs f ON f.space=c.space AND f.seq=c.seq
        JOIN review_questions q ON q.space=c.space AND q.seq=c.seq
        JOIN review_batches b ON b.space=q.space AND b.id=q.batch
        JOIN review_rights a ON a.number=b.allowed_by JOIN sendings old ON old.space=b.space AND old.id=b.sending
        WHERE c.space=? AND a.starts_with=? AND c.phase=? AND c.follows=? ORDER BY f.generation DESC LIMIT 1")
        .bind(space).bind(number).bind(phase).bind(follows).fetch_optional(&mut *tx).await?;
    let Some((artifact, open, seq)) = row else {
        return Ok(None);
    };
    let open = open
        && crate::artifacts::place_rest_in(tx, space, &artifact)
            .await?
            .is_none();
    Ok(Some((
        artifact,
        open && standing(tx, space, Scope::Request(seq)).await? == Permission::Live,
    )))
}

/// The owner can accept despite a failed check or review. That choice alone
/// must never tell the reviewer that the repair was verified.
pub(super) async fn checked(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
    files: &str,
    seq: i64,
) -> Result<orchard_core::review_requests::Progress> {
    use crate::checks::CheckState;
    use orchard_core::{request_checks::Stands, review_requests::Progress};
    let checks = crate::checks::required_checks(tx, space, phase, files).await?;
    let outside = crate::request_checks::of_result(tx, space, task, phase).await?;
    let reviewed: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS (
            SELECT 1 FROM repair_rechecks c JOIN phases p ON p.space=c.space AND p.id=c.phase
            WHERE c.space=? AND c.seq=? AND p.review AND NOT EXISTS (
                SELECT 1 FROM results r WHERE r.space=c.space AND r.phase=c.phase
                  AND r.generation>c.follows AND r.files=? AND NOT r.superseded
                  AND r.decision='accepted' AND r.review='clear' AND json_array_length(r.outside)=0))")
        .bind(space).bind(seq).bind(files).fetch_one(tx).await?;
    Ok(
        if !reviewed
            || outside.doubt().is_some()
            || checks.iter().any(|(_, state, _)| {
                !matches!(
                    state,
                    CheckState::Pass | CheckState::Waiting | CheckState::Running
                )
            })
        {
            Progress::UnconfirmedRepair
        } else if outside == Stands::Waits
            || checks
                .iter()
                .any(|(_, state, _)| *state != CheckState::Pass)
        {
            Progress::Evaluating
        } else {
            Progress::Repaired
        },
    )
}

pub struct RepairHistory {
    pub seq: i64,
    pub previous: String,
    pub taken_over: bool,
    pub phase: String,
    pub generation: i64,
    pub accepted_at: String,
    pub owner: bool,
    pub head: String,
    pub attempt: i64,
    pub writer: String,
    pub request: String,
    pub state: String,
    pub draft: Option<String>,
}

struct Reservation {
    seq: i64,
    artifact: String,
    publication: i64,
    accepted: bool,
    repeat: Option<(i64, i64)>,
}

// A repeated review is still spending the same grant after a continuation.
// A new, independent approval never matches its approval number.
async fn reservation(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    generation: i64,
) -> Result<Option<Reservation>> {
    let row = sqlx::query(
        "WITH uses AS (
        SELECT f.seq, NULL AS follows FROM review_repairs f
        WHERE f.space=?1 AND f.phase=?2 AND f.generation=?3
        UNION ALL SELECT c.seq,c.follows FROM repair_rechecks c
        WHERE c.space=?1 AND c.phase=?2 AND c.follows<?3)
        SELECT u.seq,s.artifact,r.publication,a.starts_with,u.follows,
          EXISTS(SELECT 1 FROM results x WHERE x.space=r.space AND x.phase=r.phase
            AND x.generation=r.generation AND x.decision='accepted') AS accepted
        FROM uses u JOIN review_questions q ON q.space=?1 AND q.seq=u.seq
        JOIN review_batches b ON b.space=q.space AND b.id=q.batch
        JOIN sendings s ON s.space=b.space AND s.id=b.sending
        JOIN review_rights a ON a.number=b.allowed_by
        JOIN runs r ON r.space=?1 AND r.phase=?2 AND r.generation=?3
        WHERE u.follows IS NULL OR r.approved_by=a.starts_with
        ORDER BY u.follows DESC,u.seq DESC LIMIT 1",
    )
    .bind(space)
    .bind(phase)
    .bind(generation)
    .fetch_optional(tx)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let approval = row.try_get("starts_with")?;
    Ok(Some(Reservation {
        seq: row.try_get("seq")?,
        artifact: row.try_get("artifact")?,
        publication: row.try_get("publication")?,
        accepted: row.try_get("accepted")?,
        repeat: row
            .try_get::<Option<i64>, _>("follows")?
            .map(|n| (approval, n)),
    }))
}

pub(crate) enum Carry {
    Unrelated,
    Repair(i64),
    Owner(i64),
    Blocked(i64),
}

pub(crate) async fn carry_repair(
    tx: &mut SqliteConnection,
    old: &Worker,
    order: &Order<'_>,
) -> Result<Carry> {
    let Some(use_of) = reservation(tx, &old.space, &old.phase, old.generation)
        .await?
        .filter(|r| !r.accepted && r.publication == order.publication)
    else {
        return Ok(Carry::Unrelated);
    };
    let seq = use_of.seq;
    Ok(match standing(tx, &old.space, Scope::Request(seq)).await? {
        Permission::Owner => Carry::Owner(seq),
        Permission::Live
            if Box::pin(authorized(
                tx,
                old,
                &use_of,
                order.policy,
                Some(order.account),
            ))
            .await? =>
        {
            Carry::Repair(seq)
        }
        _ => Carry::Blocked(seq),
    })
}

pub(crate) async fn carried(tx: &mut SqliteConnection, old: &Worker, carry: Carry) -> Result<()> {
    let (seq, taken) = match carry {
        Carry::Unrelated => return Ok(()),
        Carry::Owner(seq) => (seq, true),
        Carry::Repair(seq) => (seq, false),
        Carry::Blocked(_) => unreachable!("a blocked start is refused before handoff"),
    };
    if taken {
        sqlx::query("UPDATE review_repairs SET taken_over=1 WHERE space=? AND seq=?")
            .bind(&old.space)
            .bind(seq)
            .execute(&mut *tx)
            .await?;
        let task: String = sqlx::query_scalar("SELECT task FROM phases WHERE space=? AND id=?")
            .bind(&old.space)
            .bind(&old.phase)
            .fetch_one(&mut *tx)
            .await?;
        crate::draft_rights::stop_rechecks(tx, &old.space, &task).await?;
    } else {
        sqlx::query(
            "UPDATE runs SET (approved_by,allowed_as)=(
            SELECT approved_by,allowed_as FROM runs WHERE space=?1 AND phase=?2 AND generation=?3)
            WHERE space=?1 AND phase=?2 AND generation=?3+1",
        )
        .bind(&old.space)
        .bind(&old.phase)
        .bind(old.generation)
        .execute(&mut *tx)
        .await?;
    }
    // A takeover still requires a new acceptance. Only the builder moves this record.
    sqlx::query("UPDATE review_repairs SET generation=generation+1 WHERE space=? AND phase=? AND generation=? AND seq=?")
        .bind(&old.space).bind(&old.phase).bind(old.generation).bind(seq).execute(tx).await?;
    Ok(())
}

/// A grant can cover a future request. Once work has begun, only the exact
/// conversation that caused it may spend that grant or get a reply.
pub(crate) enum Scope {
    Grant(i64),
    Request(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Permission {
    Live,
    Owner,
    Stopped(&'static str),
}

/// This checks the right, independently of a particular action's requirements
/// (for instance a free try to start, a clear review to reply, or a reset time).
/// Losing it never restores an acceptance or removes a merge hold.
pub(crate) async fn standing(
    tx: &mut SqliteConnection,
    space: &str,
    scope: Scope,
) -> Result<Permission> {
    use Permission::{Live, Owner, Stopped};
    let (grant, seq) = match scope {
        Scope::Grant(n) => (Some(n), None),
        Scope::Request(seq) => (None, Some(seq)),
    };
    let row=sqlx::query(concat!("SELECT f.taken_over,
        a.ended IS NOT NULL OR g.ended_at IS NOT NULL OR h.ended IS NOT NULL OR p.retired OR p.request_stop IS NOT NULL AS ended,
        EXISTS (SELECT 1 FROM pauses z JOIN tasks t ON t.project=z.project AND t.space=z.space
          WHERE t.space=a.space AND t.id=a.task AND z.number>a.pause) AS paused,
        NOT ",crate::beforehand::confirmed_sign_in!("payer","iif(p.agent IS NULL,h.signed_in,p.person)","a.sign_outs","a.known_as")," AS signed_out,
        a.publication=(SELECT max(number) FROM publications WHERE space=a.space AND task=a.task)
          AND a.revision=(SELECT max(number) FROM revisions WHERE space=a.space AND task=a.task)
          AND h.number=(SELECT max(number) FROM beforehand WHERE space=a.space AND task=a.task AND answers IS NULL)
          AND EXISTS(SELECT 1 FROM plans WHERE space=a.space AND task=a.task AND done IS NULL AND version=h.plan)
          AND EXISTS(SELECT 1 FROM kind_yes y WHERE y.space=a.space AND y.number=a.kind_yes AND y.kind=g.kind AND y.ended_at IS NULL)
          AND a.overrides=(SELECT coalesce(max(number),0) FROM kind_overrides WHERE space=g.space AND kind=g.kind)
          AND NOT EXISTS(SELECT 1 FROM kind_overrides WHERE space=g.space AND kind=g.kind AND number=a.overrides AND ended_at>=a.at)
          AND NOT EXISTS(SELECT 1 FROM drops WHERE space=a.space AND task=a.task AND (taken_up IS NULL OR at>=a.at))
          AND NOT EXISTS(SELECT 1 FROM left_out WHERE space=a.space AND task=a.task AND at>=a.at) AS current,
        d.id IS NULL OR d.gone OR d.fields->>'state' IS NOT 'open' OR d.fields->>'draft' IS NOT 1 AS closed,
        c.value->>'resolved' IS 1 AS resolved,
        c.value IS NULL OR proof.value->>'updated' IS NOT q.updated
          OR c.value->>'partial' IS NOT 0 OR proof.value->>'entry' IS NOT n.entry
          OR proof.value->>'writer' IS NOT n.by_id OR proof.value->>'viewer' IS NOT g.binds->>'account'
          OR c.value->>'$.comments[#-1]' IS NOT n.entry
          OR NOT EXISTS(SELECT 1 FROM artifact_entries e WHERE e.space=n.space AND e.artifact=n.artifact
            AND e.id=n.entry AND e.here AND e.by_id=n.by_id AND e.text=n.text AND e.reply_to IS n.reply_to)
          OR EXISTS(SELECT 1 FROM artifact_news u WHERE u.space=n.space AND u.artifact=n.artifact AND u.entry=n.entry AND u.seq>n.seq) AS edited,
        -- Sending the repaired work ends the question on its old version. Only
        -- this repair's own replacement of that version can carry it forward.
        (q.ended IS NULL OR EXISTS(
            SELECT 1 FROM results made JOIN sendings sent ON sent.space=made.space AND sent.files=made.files
            WHERE made.space=f.space AND made.phase=f.phase AND made.generation=f.generation AND NOT made.superseded
              AND sent.artifact=d.id AND sent.commit_id=d.version AND sent.commit_id<>b.head
              AND sent.later IS NULL AND sent.task=a.task AND sent.by_design=a.draft AND sent.branch=s.branch
              AND sent.state='opened' AND sent.stood='open' AND sent.is_draft AND sent.by_us AND sent.as_sent AND sent.verified))
          AND d.why IS NULL AND d.kept=d.looks AND d.hold IN ('none','no')
          AND EXISTS(SELECT 1 FROM artifact_links l WHERE l.space=b.space AND l.id=b.link
             AND l.artifact=d.id AND l.task=a.task AND l.confirmed AND l.ended IS NULL)
          AND NOT EXISTS(SELECT 1 FROM link_news u WHERE u.space=b.space AND u.link=b.link AND u.seq=q.seq AND u.state='dismissed')
          AND EXISTS(SELECT 1 FROM news_people u WHERE u.space=d.space AND u.kind=d.kind AND u.person=n.by_id AND NOT u.everyone AND n.seq>u.since)
          AND NOT EXISTS (SELECT 1 FROM held_tasks WHERE space=a.space AND task=a.task) AS linked
        FROM review_rights a JOIN repair_rights arm ON arm.number=a.number
        JOIN draft_rights g ON g.space=a.space AND g.number=a.draft AND g.task=a.task
        JOIN beforehand h ON h.number=a.starts_with AND h.space=a.space AND h.task=a.task
        JOIN beforehand_phases p ON p.number=h.number AND p.phase=a.builder
        JOIN accounts payer ON payer.space=a.space AND payer.id=coalesce(p.agent,h.account)
        LEFT JOIN review_repairs f ON f.space=a.space AND f.seq=?3
        LEFT JOIN review_questions q ON q.space=f.space AND q.seq=f.seq
        LEFT JOIN review_batches b ON b.space=q.space AND b.id=q.batch
        LEFT JOIN sendings s ON s.space=b.space AND s.id=b.sending
        LEFT JOIN artifacts d ON d.space=s.space AND d.id=s.artifact
        LEFT JOIN artifact_news n ON n.space=q.space AND n.seq=q.seq
        LEFT JOIN json_each(iif(json_valid(d.data),d.data,'{}'),'$.conversations') c ON c.value->>'id'=q.thread
        LEFT JOIN json_each(c.value) proof ON proof.type='object'
          AND proof.key=CASE c.value->>'outdated' WHEN 0 THEN 'request' WHEN 1 THEN 'earlierRequest' END
        WHERE a.space=?1 AND a.number=coalesce(?2,b.allowed_by)"))
        .bind(space).bind(grant).bind(seq).fetch_optional(&mut *tx).await?;
    let changed = Stopped("The review request or its permission changed.");
    let Some(row) = row else { return Ok(changed) };
    Ok(
        if row.try_get::<Option<bool>, _>("taken_over")? == Some(true) {
            Owner
        } else if seq.is_some() && row.try_get("closed")? {
            Stopped("The draft is no longer open for repairs.")
        } else if row.try_get("paused")? {
            Stopped("Pausing the project ended the repair permission.")
        } else if seq.is_some() && row.try_get("resolved")? {
            Stopped("The conversation was resolved.")
        } else if seq.is_some() && row.try_get("edited")? {
            Stopped("The review request changed.")
        } else if row.try_get("signed_out")? {
            Stopped("The sign-in changed.")
        } else if row.try_get("ended")? {
            Stopped("Review permission ended.")
        } else if !row.try_get::<bool, _>("current")?
            || (seq.is_some() && !row.try_get::<bool, _>("linked")?)
        {
            changed
        } else {
            Live
        },
    )
}

/// Use the launch decision for a waiting repair too. The reason explains a refusal,
/// never grants permission. A reset can be in the future, so it is not itself a stop.
pub(crate) async fn repair_stop(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
    generation: i64,
    account: Option<&str>,
) -> Result<Option<&'static str>> {
    let Some(use_of) = reservation(tx, space, phase, generation).await? else {
        return Ok(None);
    };
    let seq = use_of.seq;
    match standing(tx, space, Scope::Request(seq)).await? {
        Permission::Stopped(why) => return Ok(Some(why)),
        Permission::Owner => return Ok(None),
        Permission::Live => {}
    }
    if let Some((approval, follows)) = use_of.repeat {
        return Ok((!matches!(
            recheck(tx, space, approval, phase, follows).await?,
            Some((_, true))
        ) || merging(tx, space, &use_of.artifact).await?)
            .then_some("The draft is no longer open for repairs."));
    }
    let one = current(tx, space, Some(task), 0, Looking::Launch(seq))
        .await?
        .pop();
    Ok(Some(if let Some(one) = one {
        if one.account_budget == "spent" {
            "The budget is spent."
        } else if one.account_budget == "not_set" {
            "No budget is set."
        } else if account.is_some_and(|a| a != one.account) {
            "The repair was approved for another account."
        } else if merging(tx, space, &one.artifact).await? {
            "A merge is already under way."
        } else {
            return Ok(None);
        }
    } else {
        "The review request or its permission changed."
    }))
}

async fn authorized(
    tx: &mut SqliteConnection,
    worker: &Worker,
    use_of: &Reservation,
    policy: orchard_core::RoutePolicy,
    next: Option<&str>,
) -> Result<bool> {
    if let Some((number, follows)) = use_of.repeat {
        return Ok(matches!(
            recheck(tx, &worker.space, number, &worker.phase, follows).await?,
            Some((_, true))
        ) && !merging(tx, &worker.space, &use_of.artifact).await?
            && policy.evaluate(
                orchard_core::Trigger::ReviewRequest,
                orchard_core::Pace::Runs,
            ) == orchard_core::Disposition::EligibleForDispatch);
    }
    let seq = use_of.seq;
    let task: String = sqlx::query_scalar("SELECT task FROM phases WHERE space=? AND id=?")
        .bind(&worker.space)
        .bind(&worker.phase)
        .fetch_one(&mut *tx)
        .await?;
    let Some(one) = current(tx, &worker.space, Some(&task), 0, Looking::Launch(seq))
        .await?
        .pop()
    else {
        return Ok(false);
    };
    let matches:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM runs r JOIN accounts a ON a.space=r.space AND a.id=r.account
        WHERE r.space=? AND r.phase=? AND r.generation=? AND r.account=? AND EXISTS (SELECT 1 FROM review_rights y WHERE y.number=? AND y.publication=r.publication
            AND y.starts_with=r.approved_by AND (y.known_as IS NULL OR y.known_as=r.allowed_as))
        AND a.budget NOT IN ('spent','not_set'))")
        .bind(&worker.space).bind(&worker.phase).bind(worker.generation).bind(&one.account).bind(one.permission)
        .fetch_one(&mut *tx).await?;
    Ok(matches
        && next.is_none_or(|id| id == one.account)
        && !merging(tx, &worker.space, &one.artifact).await?
        && may_start(tx, &worker.space, &one, policy).await?)
}

/// A reply belongs to one request. The acceptance alone does not say that it
/// went out, and a later repair must never inherit that request's reason.
pub(crate) async fn missed_replies(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<std::collections::BTreeMap<String, std::collections::BTreeMap<i64, String>>> {
    let owed: Vec<(String, i64)> = sqlx::query_as(
        "SELECT a.task,f.seq FROM review_repairs f
         JOIN review_questions q ON q.space=f.space AND q.seq=f.seq
         JOIN review_batches b ON b.space=q.space AND b.id=q.batch
         JOIN review_rights a ON a.number=b.allowed_by AND a.answer
         JOIN results old ON old.space=f.space AND old.id=b.result
         JOIN results made ON made.space=f.space AND made.phase=f.phase AND made.generation=f.generation
         WHERE f.space=?1 AND (?2 IS NULL OR a.task=?2)
           AND made.decision='accepted' AND NOT made.superseded AND made.files<>old.files
           AND f.action IS NULL AND q.action IS NULL",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut missed = std::collections::BTreeMap::new();
    for (task, seq) in owed {
        let why = match standing(tx, space, Scope::Request(seq)).await? {
            Permission::Live => continue,
            Permission::Owner => "You took over the repair.",
            Permission::Stopped(why) => why,
        };
        missed
            .entry(task)
            .or_insert_with(std::collections::BTreeMap::new)
            .insert(seq, format!("No reply sent — {why}"));
    }
    Ok(missed)
}

impl crate::AfterPause {
    /// Resume cannot bring back a repair permission. Show the owner both work
    /// that stopped and requests that never got as far as reserving a worker.
    pub(crate) async fn stopped_repairs(
        &mut self,
        tx: &mut SqliteConnection,
        space: &str,
        project: &str,
    ) -> Result<()> {
        use orchard_core::phase::Status;
        let phases: Vec<(String, String)> = sqlx::query_as(
            "SELECT p.task,p.id FROM phases p
             WHERE p.space=?1 AND p.project=?2 AND p.id IN (
                 SELECT phase FROM review_repairs WHERE space=?1
                 UNION SELECT phase FROM repair_rechecks WHERE space=?1)",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&mut *tx)
        .await?;
        for (task, phase) in phases {
            let Some(step) = crate::values::PhaseFacts::read(tx, space, &phase).await? else {
                continue;
            };
            let Some(why) = repair_stop(tx, space, &task, &phase, step.generation, None).await?
            else {
                continue;
            };
            // A remaining try in the task approval cannot restart this repair.
            self.starts.remove(&phase);
            if matches!(
                step.status,
                Status::Stopped | Status::Continue | Status::Waits | Status::Asks
            ) {
                self.stopped_repairs.insert((task, why));
            }
        }
        let waiting: Vec<(String, i64)> = sqlx::query_as(
            "SELECT DISTINCT a.task,a.number FROM review_referrals o
             JOIN review_rights a ON a.space=o.space AND a.number=o.allowed_by
             JOIN repair_rights arm ON arm.number=a.number
             JOIN tasks t ON t.space=a.space AND t.id=a.task
             JOIN review_questions q ON q.space=o.space AND q.seq=o.seq
             JOIN review_batches b ON b.space=q.space AND b.id=q.batch AND b.allowed_by=a.number
             JOIN results r ON r.space=b.space AND r.id=b.result AND NOT r.superseded
             WHERE o.space=?1 AND t.project=?2 AND o.waiting IS NOT NULL
               AND q.opinion='inside' AND q.ended IS NULL AND q.action IS NULL
               AND NOT EXISTS (SELECT 1 FROM link_news n WHERE n.space=o.space
                 AND n.link=b.link AND n.seq=o.seq AND n.state='dismissed')",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&mut *tx)
        .await?;
        for (task, grant) in waiting {
            if let Permission::Stopped(why) = standing(tx, space, Scope::Grant(grant)).await? {
                self.stopped_repairs.insert((task, why));
            }
        }
        Ok(())
    }
}

impl Store {
    pub async fn repair_history(&self, space: &str, task: &str) -> Result<Vec<RepairHistory>> {
        let rows=sqlx::query("SELECT f.seq,f.phase,f.generation,b.result AS previous,f.taken_over,b.head, f.attempt, old.decided_at, d.role='owner' AS owner,
          coalesce(n.by_name,n.by_id) AS writer, n.text, a.version AS draft,
          CASE WHEN f.taken_over THEN 'Repair set aside'
               WHEN w.state='active' THEN 'Changing the work'
               WHEN made.id IS NULL AND EXISTS (SELECT 1 FROM requests req WHERE req.space=f.space
                    AND req.phase=f.phase AND req.generation=f.generation AND req.state='open' AND req.blocking)
                    THEN 'Waiting for an answer'
               WHEN made.id IS NULL THEN 'Repair stopped'
               WHEN made.files=old.files THEN 'No change'
               WHEN made.superseded OR made.decision='sent_back' THEN 'Set aside'
               WHEN made.decision='accepted' THEN 'New work accepted'
               ELSE 'New work proposed' END AS state
          FROM review_repairs f
          JOIN workers w ON w.space=f.space AND w.phase=f.phase AND w.generation=f.generation
          JOIN review_questions q ON q.space=f.space AND q.seq=f.seq
          JOIN review_batches b ON b.space=q.space AND b.id=q.batch
          JOIN results old ON old.space=f.space AND old.id=b.result
          JOIN result_decisions d ON d.space=f.space AND d.result=old.id
          JOIN artifact_news n ON n.space=f.space AND n.seq=f.seq
          JOIN sendings s ON s.space=b.space AND s.id=b.sending
          LEFT JOIN artifacts a ON a.space=s.space AND a.id=s.artifact AND a.gone=0 AND a.why IS NULL AND a.fields->>'draft'=1 AND a.fields->>'state'='open'
          LEFT JOIN results made ON made.space=f.space AND made.phase=f.phase AND made.generation=f.generation
          WHERE f.space=? AND s.task=? ORDER BY f.at DESC,f.seq DESC").bind(space).bind(task).fetch_all(&self.0).await?;
        rows.into_iter()
            .map(|r| {
                Ok(RepairHistory {
                    seq: r.try_get("seq")?,
                    previous: r.try_get("previous")?,
                    taken_over: r.try_get("taken_over")?,
                    phase: r.try_get("phase")?,
                    generation: r.try_get("generation")?,
                    accepted_at: r.try_get("decided_at")?,
                    owner: r.try_get("owner")?,
                    head: r.try_get("head")?,
                    attempt: r.try_get("attempt")?,
                    writer: r.try_get("writer")?,
                    request: r.try_get("text")?,
                    state: r.try_get("state")?,
                    draft: r.try_get("draft")?,
                })
            })
            .collect()
    }

    /// Put the earlier files up for a new decision. The old decision stays in history,
    /// with its original checks and evidence. Nothing here accepts, publishes or starts.
    pub async fn leave_repair(
        &self,
        tap: Tap<'_>,
        task: &str,
        previous: &str,
        generation: i64,
        save: i64,
    ) -> Result<crate::Tapped<()>> {
        use crate::{
            Refusal,
            commands::Touches,
            values::{json, new_id},
        };
        use orchard_core::phase::Status;
        let space = tap.space;
        let what = json(&("leave repair", task, previous, generation, save));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let Some(old) = Proposal::read(&mut tx, space, previous).await? else {
            return Ok(Refusal::Missing.into());
        };
        let phase = &old.phase;
        let facts = &old.facts;
        if old.task() != task
            || facts.generation != generation
            || facts.save != save
            || old.publication != facts.publication
            || !matches!(facts.status, Status::Stopped | Status::Continue)
            || !initiatives::open_for(&mut tx, space, task, None).await?
        {
            return Ok(Refusal::Outdated.into());
        }
        let worker = Worker {
            space: space.into(),
            phase: phase.clone(),
            generation,
        };
        let Some(old_worker) = workers::fenced(&mut tx, &worker).await? else {
            return Ok(Refusal::Outdated.into());
        };
        if let Err(why) = orchard_core::handoff::may_replace(
            old_worker,
            orchard_core::Disposition::EligibleForDispatch,
            Asker::Owner,
        ) {
            return Ok(Refusal::Handoff(why).into());
        }
        let changed=sqlx::query("UPDATE review_repairs AS f SET taken_over=1
            WHERE f.space=?1 AND f.phase=?2 AND f.generation=?3 AND NOT f.taken_over
            AND EXISTS(SELECT 1 FROM review_questions q JOIN review_batches b ON b.space=q.space AND b.id=q.batch
                JOIN results old ON old.space=b.space AND old.id=b.result AND old.decision='accepted' AND old.superseded
                JOIN phases p ON p.space=old.space AND p.id=old.phase AND old.generation>p.redo_after
                WHERE q.space=f.space AND q.seq=f.seq AND b.result=?4)
            AND NOT EXISTS(SELECT 1 FROM results r WHERE r.space=f.space AND r.phase=f.phase AND r.generation=f.generation)")
            .bind(space).bind(phase).bind(generation).bind(previous).execute(&mut *tx).await?;
        if changed.rows_affected() != 1 {
            return Ok(Refusal::Outdated.into());
        }
        // Sending the restored work back must not revive the repair's scheduled start.
        sqlx::query(
            "UPDATE after_limits SET asked_by=? WHERE space=? AND phase=? AND generation=?
            AND next IS NULL AND asked_by IS NULL AND asks IS NULL",
        )
        .bind(tap.owner)
        .bind(space)
        .bind(phase)
        .bind(generation)
        .execute(&mut *tx)
        .await?;
        crate::draft_rights::stop_rechecks(&mut tx, space, task).await?;
        let id = new_id(&mut tx, "r").await?;
        sqlx::query(
            "INSERT INTO saves(space,phase,number,generation,files,handled,note)
            VALUES(?,?,?,?,?,'[]','The owner chose the earlier result for review.')",
        )
        .bind(space)
        .bind(phase)
        .bind(save + 1)
        .bind(generation)
        .bind(&old.files)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,review,outside,findings,how_to_try)
            SELECT space,?,phase,?,?,files,publication,summary,gaps,review,outside,findings,how_to_try
            FROM results WHERE space=? AND id=?")
            .bind(&id).bind(generation).bind(save+1).bind(space).bind(previous).execute(&mut *tx).await?;
        crate::checks::expect_checks(&mut tx, space, phase, &old.files).await?;
        tap.record(&mut tx, &what, task, facts.is_for.project())
            .await?;
        tx.commit().await?;
        Ok(crate::Tapped::Done(()))
    }

    pub async fn begin_review_repair(
        &self,
        space: &str,
        one: &PendingReview,
        order: Order<'_>,
        now: i64,
    ) -> Result<Option<Worker>> {
        let mut tx = self.write().await?;
        let phase = &one.builder;
        let due = pending(&mut tx, space, Some(&one.task), now).await?;
        if one.next != Next::Repair
            || one.account != order.account
            || &one.asks != order.asks
            || !due.contains(one)
            || !may_start(&mut tx, space, one, order.policy).await?
            || !initiatives::open_for(&mut tx, space, &one.task, None).await?
            || !left_out::back_to_earlier(&mut tx, space, &one.task, &one.result, None).await?
        {
            return Ok(None);
        }
        let Some((yes, left)) =
            allowance(&mut tx, space, &one.task, phase, one.starts_with).await?
        else {
            return Ok(None);
        };
        if !yes.on(phase).may_spend {
            return Ok(None);
        }
        let Some(result) = Proposal::read(&mut tx, space, &one.result).await? else {
            return Ok(None);
        };
        if !result.is_accepted
            || result.phase != *phase
            || result.generation != result.facts.generation
            || Some(&result.files) != result.facts.files.as_ref()
            || result.publication != order.publication
            || !results::open_later(&mut tx, space, phase).await?.is_empty()
        {
            return Ok(None);
        }
        let later = results::later(&mut tx, space, phase).await?;
        if later
            .iter()
            .any(|(_, running, _, accepted)| *running || accepted.is_none())
        {
            return Ok(None);
        }
        for (id, ..) in &later {
            if !yes
                .begun
                .iter()
                .any(|p| p.id == *id && p.over && !p.unidentified)
            {
                return Ok(None);
            }
            let saved=sqlx::query("UPDATE beforehand_phases SET follows=(SELECT max(generation) FROM workers WHERE space=?1 AND phase=?2)
                WHERE space=?1 AND phase=?2 AND number=?3 AND retired=0 AND unidentified=0 AND request_stop IS NULL")
                .bind(space).bind(id).bind(yes.number).execute(&mut *tx).await?;
            if saved.rows_affected() != 1 {
                return Ok(None);
            }
        }
        // Reopening retires this version for every conversation. Never let
        // one repair appear to cover a second request that was not in its brief.
        for other in due.iter().filter(|other| {
            other.permission == one.permission && other.seq != one.seq && other.next == Next::Repair
        }) {
            super::refer(
                &mut tx,
                space,
                other,
                orchard_core::review_requests::Owner::AnotherRepair,
            )
            .await?;
        }
        sqlx::query("DELETE FROM review_referrals WHERE space=? AND allowed_by=? AND seq=? AND waiting IS NOT NULL")
            .bind(space).bind(one.permission).bind(one.seq).execute(&mut *tx).await?;
        result.withdraw(&mut tx, space, &later).await?;
        let Ok(facts) = workers::startable(&mut tx, space, phase, &order).await? else {
            return Ok(None);
        };
        let old = Worker {
            space: space.into(),
            phase: phase.clone(),
            generation: result.generation,
        };
        let workers::Next::Handed(handed) =
            workers::hand_over(&mut tx, &old, Asker::Approval, &order, facts).await?
        else {
            return Ok(None);
        };
        if handed.files != result.files {
            return Ok(None);
        }
        let worker = handed.worker;
        sqlx::query("UPDATE runs SET approved_by=?, allowed_as=(SELECT known_as FROM review_rights WHERE number=?)
            WHERE space=? AND phase=? AND generation=?")
            .bind(yes.number).bind(one.permission).bind(space).bind(phase).bind(worker.generation).execute(&mut *tx).await?;
        if !spend(&mut tx, &worker, yes.number, left).await? {
            return Ok(None);
        }
        sqlx::query("INSERT INTO review_repairs(space,seq,phase,generation,attempt,at) VALUES (?,?,?,?,?,?)")
            .bind(space).bind(one.seq).bind(phase).bind(worker.generation).bind(yes.tries-left+1).bind(now).execute(&mut *tx).await?;
        let complete:bool=sqlx::query_scalar(
            "SELECT NOT EXISTS (SELECT 1 FROM review_questions q
                JOIN review_batches b ON b.space=q.space AND b.id=q.batch
                LEFT JOIN review_repairs f ON f.space=q.space AND f.seq=q.seq
                LEFT JOIN review_referrals o ON o.space=q.space AND o.allowed_by=b.allowed_by AND o.seq=q.seq
                WHERE q.space=?1 AND q.batch=(SELECT batch FROM review_questions WHERE space=?1 AND seq=?2)
                AND q.ended IS NULL AND NOT EXISTS (SELECT 1 FROM link_news n WHERE n.space=q.space AND n.link=b.link AND n.seq=q.seq AND n.state='dismissed')
                AND (f.seq IS NOT NULL)+(o.seq IS NOT NULL)+(q.action IS NOT NULL AND o.seq IS NULL)<>1)"
        ).bind(space).bind(one.seq).fetch_one(&mut *tx).await?;
        if !complete {
            return Ok(None);
        }
        for (id, ..) in &later {
            sqlx::query(
                "INSERT INTO repair_rechecks(space,seq,phase,follows)
                SELECT space,?,phase,follows FROM beforehand_phases WHERE number=? AND phase=?",
            )
            .bind(one.seq)
            .bind(yes.number)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(Some(worker))
    }

    /// Only this generation receives the request, as outside content in its brief.
    pub async fn repair_request(&self, worker: &Worker) -> Result<Option<crate::ReviewToAssess>> {
        let mut tx = self.0.begin().await?;
        let found: Option<(String,String,i64)> = sqlx::query_as("SELECT coalesce(n.place,''),q.conversation,f.seq FROM review_repairs f
          JOIN review_questions q ON q.space=f.space AND q.seq=f.seq JOIN artifact_news n ON n.space=f.space AND n.seq=f.seq
          WHERE f.space=? AND f.phase=? AND f.generation=?").bind(&worker.space).bind(&worker.phase).bind(worker.generation).fetch_optional(&mut *tx).await?;
        if let Some((_, _, seq)) = &found
            && standing(&mut tx, &worker.space, Scope::Request(*seq)).await? != Permission::Live
        {
            return Ok(None);
        }
        found
            .map(|(place, comments, _)| {
                Ok(crate::ReviewToAssess {
                    number: 1,
                    place,
                    comments: crate::values::from_json(&comments)?,
                })
            })
            .transpose()
    }

    pub async fn repair_artifact(&self, worker: &Worker) -> Result<Option<String>> {
        let mut tx = self.0.begin().await?;
        let Some(use_of) =
            reservation(&mut tx, &worker.space, &worker.phase, worker.generation).await?
        else {
            return Ok(None);
        };
        // Even a revoked grant must reach the launch check. Only an owner's
        // independent run can skip it.
        Ok(
            (standing(&mut tx, &worker.space, Scope::Request(use_of.seq)).await?
                != Permission::Owner)
                .then_some(use_of.artifact),
        )
    }

    /// A worker may have waited for disk space after taking back the result.
    pub async fn repair_still_allowed(
        &self,
        worker: &Worker,
        policy: orchard_core::RoutePolicy,
    ) -> Result<bool> {
        let mut tx = self.0.begin().await?;
        let Some(use_of) =
            reservation(&mut tx, &worker.space, &worker.phase, worker.generation).await?
        else {
            return Ok(false);
        };
        authorized(&mut tx, worker, &use_of, policy, None).await
    }
}

async fn spend(
    tx: &mut SqliteConnection,
    worker: &Worker,
    approval: i64,
    left: i64,
) -> Result<bool> {
    if left <= 0 {
        return Ok(false);
    }
    let saved=sqlx::query("UPDATE beforehand_phases SET review_rounds=review_rounds+1,
        keep_model=CASE WHEN keep_model IS NOT NULL THEN ? END WHERE number=? AND space=? AND phase=?
        AND retired=0 AND request_stop IS NULL AND unidentified=0")
        .bind(worker.generation).bind(approval).bind(&worker.space).bind(&worker.phase).execute(tx).await?;
    Ok(saved.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::{Connection, Executor, sqlite::SqliteConnectOptions};

    // Every way of spending a repair right must still reach standing. Historical
    // records, refusals and the owner's own decisions do not confer that right.
    #[test]
    fn every_use_of_a_repair_names_its_authority() {
        use std::{collections::BTreeMap, fs, path::Path};
        fn scan(root: &Path, folder: &Path, found: &mut BTreeMap<String, String>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    scan(root, &path, found);
                    continue;
                }
                if !matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("rs" | "sql")
                ) {
                    continue;
                }
                let file = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace("/src/", "/")
                    .replace(".rs", "");
                let source = fs::read_to_string(&path).unwrap();
                let mut part = "sql";
                let mut code = String::new();
                let mut reads = false;
                for line in source.lines().chain(["fn end()"]) {
                    let line = line.trim_start();
                    if line.starts_with("//")
                        || line.starts_with("#[path")
                        || (path.ends_with("schema.sql")
                            && (line.starts_with("CREATE TABLE")
                                || line.starts_with("CREATE UNIQUE INDEX")
                                || line.starts_with("FOREIGN KEY")
                                || line.contains(" REFERENCES ")))
                    {
                        continue;
                    }
                    if let Some(name) = line
                        .split_once("fn ")
                        .map(|(_, n)| n)
                        .or_else(|| line.strip_prefix("const "))
                        .or_else(|| line.strip_prefix("CREATE TRIGGER IF NOT EXISTS "))
                        .or_else(|| line.strip_prefix("CREATE VIEW IF NOT EXISTS "))
                    {
                        if reads {
                            found.insert(format!("{file}::{part}"), std::mem::take(&mut code));
                        }
                        if path.ends_with("review_repairs.rs")
                            && name.starts_with("every_use_of_a_repair_names_its_authority")
                        {
                            break;
                        }
                        part = name.split(['(', '<', ':', ' ']).next().unwrap();
                        reads = false;
                        code.clear();
                    }
                    reads |= line
                        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .any(|word| {
                            matches!(
                                word,
                                "review_rights"
                                    | "repair_rights"
                                    | "repair_rechecks"
                                    | "review_repairs"
                            )
                        });
                    reads |= [
                        "Looking::",
                        ".repair_stop",
                        "::repair_stop(",
                        "::carry_repair(",
                        "::carried(",
                        "::recheck(",
                        "::after_budget(",
                        "::needs_acceptance(",
                        "::changing_after(",
                        "::changing(",
                        ".repair_request(",
                        ".repair_still_allowed(",
                        ".repair_artifact(",
                        ".begin_review_repair(",
                        ".repair_history(",
                        "::missed_replies(",
                        ".missed_replies",
                        ".stopped_repairs(",
                        ".leave_repair(",
                        ".pending_reviews(",
                        ".send_review_answer(",
                        ".review_notes(",
                        "reservation(",
                        "repair::checked(",
                        "repair::allowance(",
                    ]
                    .iter()
                    .any(|word| line.contains(word));
                    code.extend(line.split_whitespace());
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut uses = BTreeMap::new();
        for folder in ["store/src", "host/src"] {
            scan(root, &root.join(folder), &mut uses);
        }
        // What can spend it, and the next check on the way to standing.
        for (name, check) in [
            ("store/review_requests::current", "standing("),
            ("store/review_requests::pending", "current("),
            ("store/review_repairs::after_budget", "current("),
            ("store/review_requests::reading", "pending("),
            ("store/review_requests::begin_review", "pending("),
            ("store/review_requests::send_review_answer", "pending("),
            ("store/review_repairs::begin_review_repair", "pending("),
            ("store/review_repairs::carry_repair", "standing("),
            ("store/review_repairs::recheck", "standing("),
            ("store/review_repairs::repair_request", "standing("),
            ("store/review_repairs::repair_artifact", "standing("),
            ("store/review_repairs::repair_still_allowed", "authorized("),
            ("store/review_repairs::authorized", "recheck("),
            ("store/review_repairs::repair_stop", "standing("),
            ("store/review_repairs::missed_replies", "standing("),
            ("store/read::summaries", "::missed_replies("),
            ("store/review_repairs::stopped_repairs", "standing("),
            ("store/pauses::after_pause", ".stopped_repairs("),
            ("store/approval::review_rules", "standing("),
            ("store/beforehand::select", "standing("),
            ("store/beforehand::start_approved", "::recheck("),
            ("store/beforehand::held_by_budget", "::after_budget("),
            ("store/workers::hand_over", "::carry_repair("),
            ("store/read::phase_summaries", "::repair_stop("),
            ("store/limits::read", "::repair_stop("),
            (
                "host/orchard/review_requests::handle_reviews",
                ".pending_reviews(",
            ),
            (
                "host/orchard/review_requests::handle_review",
                ".pending_reviews(",
            ),
            (
                "host/orchard/review_requests::repair_review",
                ".begin_review_repair(",
            ),
            ("host/orchard/acting::run_action", ".send_review_answer("),
            ("host/orchard/brief::write_brief", ".repair_request("),
            ("host/orchard/runs::start_agent", ".repair_still_allowed("),
            ("host/orchard/runs::check_launch", ".repair_artifact("),
        ] {
            let body = uses
                .remove(name)
                .unwrap_or_else(|| panic!("no longer reads a repair: {name}"));
            assert!(body.contains(check), "{name} lost {check}");
        }
        // The source of the decision, the grant and the records it reads or writes.
        for name in [
            "store/review_repairs::standing",
            "store/review_repairs::reservation",
            "store/reviews_due.sql::sql",
            "store/review_requests::approve",
            "store/review_repairs::carried",
            "store/review_repairs::leave_repair",
            "store/draft_rights::stop_rechecks",
            "store/draft_rights::end_review_reads",
            "store/needs_person::held_reviews",
            "store/needs_person::keep_reviews",
            "store/copy::ALLOWED",
            "store/copy::COUNTS",
            "store/schema.sql::end_reviews_after_removing_a_writer",
            "store/schema.sql::reviews_of_another_version",
            "store/schema.sql::reviews_without_a_draft",
            "store/schema.sql::reviews_without_a_start",
            "store/schema.sql::reviews_taken_back",
            "host/orchard/owner::leave_repair",
            // These holds survive the loss of permission.
            "store/approval::read",
            "store/review_repairs::changing_after",
            "store/review_repairs::checked",
            "store/review_repairs::needs_acceptance",
            "store/tries::next_of",
            "store/lead_accepts::why_owner",
            "store/checks_accept::why_owner",
            "store/holds::after_hold",
            "store/holds::in_orchard",
            "store/holds::merge_gate",
            "store/holds::merge_view",
            // Receipts, referrals and what the owner sees.
            "store/draft_rights::view",
            "store/review_repairs::repair_history",
            "store/review_requests::review_notes",
            "store/artifact_links::OWNER_NEWS",
            "store/artifact_links::has_news",
            "store/artifact_links::take_news",
            "host/orchard/artifacts::review_conversations",
            "host/orchard/owner/review_permissions::show_review_repairs",
            "host/orchard/show::phase_item",
            "host/orchard/show::about",
            "host/orchard/show::task",
            "host/types::words",
        ] {
            assert!(
                uses.remove(name).is_some(),
                "no longer reads a repair: {name}"
            );
        }
        assert!(
            uses.is_empty(),
            "who allowed these uses of a repair? {:?}",
            uses.keys()
        );
    }

    async fn database() -> Result<SqliteConnection> {
        let mut db =
            SqliteConnection::connect_with(&SqliteConnectOptions::new().foreign_keys(false))
                .await?;
        db.execute(sqlx::raw_sql(include_str!("schema.sql")))
            .await?;
        Ok(db)
    }

    #[tokio::test]
    async fn the_current_repair_generation_always_needs_the_owner() -> Result<()> {
        let mut db = database().await?;
        db.execute("INSERT INTO review_repairs(space,seq,phase,generation,attempt,at) VALUES('s',1,'build',3,1,1)").await?;
        assert!(needs_acceptance(&mut db, "s", "build", 3).await?);
        assert!(!needs_acceptance(&mut db, "s", "build", 2).await?);
        assert!(!needs_acceptance(&mut db, "s", "review", 3).await?);
        Ok(())
    }

    #[tokio::test]
    async fn a_merge_already_sent_wins_over_a_repair() -> Result<()> {
        let mut db = database().await?;
        db.execute("INSERT INTO artifacts(space,id,kind,theirs,title,version,changed_at) VALUES('s','a','orchard/pull-request','1','Change','v',1)").await?;
        assert!(!merging(&mut db, "s", "a").await?);
        db.execute(r#"INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,at,operation,decided_by,does,merge_send)
            VALUES ('s','x','a','merge','{}','v','d','{}','running','owner',1,'merge','owner','["merge"]','sent')"#).await?;
        assert!(merging(&mut db, "s", "a").await?);
        Ok(())
    }

    #[tokio::test]
    async fn the_reservation_refuses_to_spend_an_exhausted_try() -> Result<()> {
        let mut db = database().await?;
        let worker = Worker {
            space: "s".into(),
            phase: "build".into(),
            generation: 2,
        };
        db.execute(sqlx::raw_sql(
            "INSERT INTO publications(space,task,number,revision,by) VALUES('s','t',1,1,'owner');
            INSERT INTO lines(space,id,task,number) VALUES('s','change','t',1);
            INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,line)
            VALUES ('s','build','p','t',1,'Build','','',0,'[]','change');
            INSERT INTO beforehand(space,task,at,by,account,publication,revision,plan,tries)
            VALUES ('s','t',1,'owner','a',1,1,0,1);
            INSERT INTO beforehand_phases(space,number,phase) VALUES('s',1,'build')",
        ))
        .await?;
        assert!(!spend(&mut db, &worker, 1, 0).await?);
        assert!(spend(&mut db, &worker, 1, 1).await?);
        let spent: i64 = sqlx::query_scalar("SELECT review_rounds FROM beforehand_phases")
            .fetch_one(&mut db)
            .await?;
        assert_eq!(spent, 1);
        Ok(())
    }
}
