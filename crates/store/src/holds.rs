//! A hold on the merge of one change, and what a merge needs that nobody taps for. The owner sets the one
//! of Orchard, and each reading says whether somebody holds it at its source. The rule is in
//! [`orchard_core::merging`], and decision 023 says why. Every start checks [`merge_gate`] in the write
//! that lets it proceed. Rules must also pass [`merging`].

mod begin;
pub(crate) use begin::Start;

use orchard_core::{
    artifact::{Known, Look, Values},
    merging::{HeldThere, InOrchard, MergeOf, Merging, Work, held_there},
    needs_person::{Action, orders_any_merge},
};
use sqlx::{Result, SqliteConnection};

use crate::{
    OfKind, Store,
    action_rules::{name_older, what_it_is},
    artifacts::values,
    board::tick,
    commands::{Refusal, Tap, Tapped, Touches},
    drafted::{mark_of_id, mark_of_link},
    lines::place,
    values::json,
};

/// What the owner said in Orchard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoldView {
    pub number: i64,
    pub by: String,
    /// On the one clock.
    pub at: i64,
    /// The ID and the title of the artifact on which they set it, if that is another one that is the same change.
    /// One whose project was deleted has no title any more.
    pub on: Option<(String, Option<String>)>,
}

/// The card and the cards at its current address. Prior addresses never connect two changes.
pub(crate) const SAME: &str =
    "(SELECT ?2 AS id UNION SELECT s.other FROM same_changes s WHERE s.space=?1 AND s.artifact=?2)";

/// With this in a query, `o` is an artifact that still says something about a hold. Nobody looks any more
/// at one without a link, of dropped work, or in an archived project, so its last word is from another
/// day. Every other one is looked at as long as the change is, see [`Store::to_look`].
pub(crate) const STILL_READ: &str =
    "EXISTS (SELECT 1 FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
    WHERE l.space=o.space AND l.artifact=o.id AND l.ended IS NULL AND NOT EXISTS (SELECT 1
        FROM archived_projects p WHERE p.space=t.space AND p.project=t.project)
    AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=t.space AND d.task=t.id AND d.taken_up IS NULL))";

/// Something else that knows the same change and has a word about a hold on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldElsewhere {
    pub id: String,
    /// What it is called in Orchard.
    pub title: String,
    /// Somebody holds it. Otherwise it cannot tell.
    pub held: bool,
}

/// The last word of everything else that knows the same change, a hold first. **One that knows holds and
/// did not say anything yet cannot tell either.**
pub(crate) async fn elsewhere(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Option<HeldElsewhere>> {
    let found: Option<(String, String, bool)> = sqlx::query_as(&format!(
        "SELECT o.id, o.title, o.hold IS 'yes' AS held FROM artifacts o
        WHERE o.space=?1 AND o.id<>?2 AND o.id IN {SAME} AND {STILL_READ}
        AND o.gone=0 AND (o.hold IS NULL OR o.hold IN ('yes','unknown')
            OR o.hold='no' AND o.why IS NOT NULL)
        ORDER BY held DESC, o.id LIMIT 1"
    ))
    .bind(space)
    .bind(artifact)
    .fetch_optional(tx)
    .await?;
    Ok(found.map(|(id, title, held)| HeldElsewhere { id, title, held }))
}

/// The hold of the owner that counts here, first the one on exactly this artifact.
pub(crate) async fn hold_on(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Option<HoldView>> {
    let found: Option<(i64, String, i64, String, Option<String>)> = sqlx::query_as(&format!(
        "SELECT n.number, n.by, n.at, n.artifact, o.title FROM needs_person n
        LEFT JOIN artifacts o ON o.space=n.space AND o.id=n.artifact
        WHERE n.space=?1 AND n.ended_at IS NULL AND n.artifact IN {SAME}
        ORDER BY n.artifact<>?2, n.number LIMIT 1"
    ))
    .bind(space)
    .bind(artifact)
    .fetch_optional(tx)
    .await?;
    Ok(found.map(|(number, by, at, id, title)| HoldView {
        number,
        by,
        at,
        on: (id != artifact).then_some((id, title)),
    }))
}

async fn own_hold(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Option<HoldView>> {
    let hold = hold_on(tx, space, artifact).await?;
    Ok(hold.filter(|hold| hold.on.is_none()))
}

/// Cancel a merge on its way. A tap made before the hold cannot wait out the hold.
/// After release a rule needs a complete look that began after the release.
async fn changed_hold(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    receipt: Option<(&str, &str)>,
) -> Result<()> {
    sqlx::query(&format!(
        "UPDATE artifacts SET merge_after=reading+1, reading=reading+1, look_after_hold=looks
        WHERE space=?1 AND id IN {SAME}"
    ))
    .bind(space)
    .bind(artifact)
    .execute(&mut *tx)
    .await?;
    stop_waiting(tx, space, Stop::Hold(artifact, receipt)).await?;
    Ok(())
}

pub(crate) enum Stop<'a> {
    Hold(&'a str, Option<(&'a str, &'a str)>),
    Moved(&'a str),
    Restart(i64),
    One(&'a str, &'a str),
}

/// A reservation has no effect once it loses permission. End it and restore its
/// predecessor before a card, a new rule or the waiting program can read again.
pub(crate) async fn stop_waiting(
    tx: &mut SqliteConnection,
    space: &str,
    why: Stop<'_>,
) -> Result<usize> {
    let one = match why {
        Stop::One(id, _) => Some(id),
        _ => None,
    };
    let receipt = match why {
        Stop::Hold(_, receipt) => receipt,
        _ => None,
    };
    let (artifact, siblings, now, says) = match why {
        Stop::Hold(id, _) => (
            Some(id),
            true,
            None,
            "A hold stopped this merge before it was sent.",
        ),
        Stop::One(_, says) => (None, false, None, says),
        Stop::Moved(id) => (
            Some(id),
            false,
            None,
            "The link changed before this merge was sent.",
        ),
        Stop::Restart(now) => (
            None,
            false,
            Some(now),
            "Orchard stopped before it sent this merge.",
        ),
    };
    let stopped: Vec<String> = sqlx::query_scalar(&format!(
        "UPDATE artifact_actions SET state='refused',merge_send='stopped',merge_grounds=NULL,
            ended_at=coalesce(?4,CAST(unixepoch('subsec')*1000 AS INTEGER)),
            says=iif(artifact=?2 AND id=?6,?7,?5)
        WHERE space=?1 AND state='running' AND merge_send='waiting' AND (?8 IS NULL OR id=?8)
        AND (?2 IS NULL OR artifact=?2 OR (?3 AND artifact IN {SAME})) RETURNING id"
    ))
    .bind(space)
    .bind(artifact)
    .bind(siblings)
    .bind(now)
    .bind(says)
    .bind(receipt.map(|(id, _)| id))
    .bind(receipt.map(|(_, says)| says))
    .bind(one)
    .fetch_all(&mut *tx)
    .await?;
    for id in &stopped {
        crate::requests_outside::cancel(tx, space, id).await?;
    }
    Ok(stopped.len())
}

pub(crate) async fn count_attempt(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    by_rule: bool,
) -> Result<()> {
    sqlx::query("UPDATE artifacts SET in_a_row=iif(?,in_a_row+1,0) WHERE space=? AND id=?")
        .bind(by_rule)
        .bind(space)
        .bind(artifact)
        .execute(tx)
        .await?;
    Ok(())
}

/// The link of this one ends or it is gone at its source, and with that nobody asks any more whether
/// somebody holds it there. That ends a hold, so it starts nothing either.
pub(crate) async fn mark_if_held(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<()> {
    let held: bool =
        sqlx::query_scalar("SELECT hold IS 'yes' FROM artifacts WHERE space=? AND id=?")
            .bind(space)
            .bind(artifact)
            .fetch_one(&mut *tx)
            .await?;
    match held {
        true => changed_hold(tx, space, artifact, None).await,
        false => Ok(()),
    }
}

/// The same for everything of this work, which nobody looks at from here on.
pub(crate) async fn mark_work(
    tx: &mut SqliteConnection,
    space: &str,
    (column, id): (&'static str, &str),
) -> Result<()> {
    let all: Vec<String> = sqlx::query_scalar(&format!(
        "SELECT DISTINCT l.artifact FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
        WHERE l.space=? AND l.ended IS NULL AND {column}=?"
    ))
    .bind(space)
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for artifact in all {
        mark_if_held(tx, space, &artifact).await?;
    }
    Ok(())
}

pub(crate) async fn addresses_so_far(tx: &mut SqliteConnection) -> Result<()> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT space,id,link FROM artifacts WHERE link IS NOT NULL")
            .fetch_all(&mut *tx)
            .await?;
    for (space, id, link) in rows {
        address(tx, &space, &id, Some(&link)).await?;
    }
    Ok(())
}

async fn address(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    link: Option<&str>,
) -> Result<()> {
    let next = link.map(mark_of_link);
    let old: Option<String> =
        sqlx::query_scalar("SELECT address FROM artifact_addresses WHERE space=? AND artifact=?")
            .bind(space)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    if old == next {
        return Ok(());
    }
    let own = own_hold(tx, space, id).await?.is_some();
    if old.is_some() && (own || at_source(tx, space, id).await?) {
        changed_hold(tx, space, id, None).await?;
    }
    sqlx::query("DELETE FROM artifact_addresses WHERE space=? AND artifact=?")
        .bind(space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if let Some(next) = next {
        sqlx::query("INSERT INTO artifact_addresses(space,artifact,address) VALUES (?,?,?)")
            .bind(space)
            .bind(id)
            .bind(next)
            .execute(&mut *tx)
            .await?;
        if own {
            changed_hold(tx, space, id, None).await?;
        }
    }
    Ok(())
}

/// An agent can rediscover a card before a look knows about its new address.
/// Refuse both a stale tap and a look that was already in flight.
pub(crate) async fn linked_at(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    link: &str,
) -> Result<()> {
    let changed = sqlx::query(
        "UPDATE artifacts SET link=?3, queue_seen=NULL, kept=looks, read_at=NULL, not_before=NULL,
        merge_after=reading+1, reading=reading+1, look_after_hold=looks
        WHERE space=?1 AND id=?2 AND link IS NOT ?3 COLLATE NOCASE",
    )
    .bind(space)
    .bind(id)
    .bind(link)
    .execute(&mut *tx)
    .await?;
    if changed.rows_affected() != 0 {
        address(tx, space, id, Some(link)).await?;
        set_source(tx, space, id, None).await?;
        stop_waiting(tx, space, Stop::Moved(id)).await?;
    }
    Ok(())
}

pub(crate) async fn meet(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<()> {
    let (kind, theirs, link): (String, String, Option<String>) =
        sqlx::query_as("SELECT kind,theirs,link FROM artifacts WHERE space=? AND id=?")
            .bind(space)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    let was = mark_of_id(&kind, &theirs);
    sqlx::query(
        "UPDATE needs_person SET artifact=?3 WHERE space=?1 AND artifact=?2 AND ended_at IS NULL",
    )
    .bind(space)
    .bind(&was)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE artifact_addresses SET artifact=?3 WHERE space=?1 AND artifact=?2")
        .bind(space)
        .bind(was)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    address(tx, space, id, link.as_deref()).await
}

async fn keep_hold(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    (by, at): (&str, i64),
) -> Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO needs_person(space,artifact,action,at,by) VALUES (?,?,?,?,?) RETURNING number",
    )
    .bind(space)
    .bind(artifact)
    .bind(Action::Merge.name())
    .bind(at)
    .bind(by)
    .fetch_one(tx)
    .await
}

/// The owner's active hold can still be ended at another card at this address.
pub(crate) async fn forget(tx: &mut SqliteConnection, space: &str, leaving: &str) -> Result<()> {
    let rows: Vec<(String,String,String)> = sqlx::query_as(
        "SELECT id,kind,theirs FROM artifacts WHERE space=? AND id IN (SELECT value FROM json_each(?))")
        .bind(space).bind(leaving).fetch_all(&mut *tx).await?;
    for (id, kind, theirs) in rows {
        if own_hold(tx, space, &id).await?.is_some() {
            let key = mark_of_id(&kind, &theirs);
            for sql in [
                "UPDATE needs_person SET artifact=?3 WHERE space=?1 AND artifact=?2 AND ended_at IS NULL",
                "UPDATE artifact_addresses SET artifact=?3 WHERE space=?1 AND artifact=?2",
            ] {
                sqlx::query(sql)
                    .bind(space)
                    .bind(&id)
                    .bind(&key)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        for sql in [
            "DELETE FROM artifact_addresses WHERE space=? AND artifact=?",
            "DELETE FROM needs_person WHERE space=? AND artifact=?",
        ] {
            sqlx::query(sql)
                .bind(space)
                .bind(&id)
                .execute(&mut *tx)
                .await?;
        }
    }
    Ok(())
}

async fn set_source(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    says: Option<&str>,
) -> Result<()> {
    sqlx::query("UPDATE artifacts SET hold=?3 WHERE space=?1 AND id=?2 AND hold IS NOT ?3")
        .bind(space)
        .bind(artifact)
        .bind(says)
        .execute(tx)
        .await?;
    Ok(())
}

/// A complete look can be followed by another one for parts, or be the only
/// answer of a broken batch. A hold must already count between those looks.
pub enum Observation<'a> {
    Reading(i64, &'a Look, Option<&'a MergeOf>),
    Held(Option<(&'a str, &'a str)>),
    Stopped(&'a str, &'a str),
}

async fn observe(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    answer: Observation<'_>,
) -> Result<()> {
    if let Observation::Stopped(id, why) = answer {
        stop_waiting(tx, space, Stop::One(id, why)).await?;
        return Ok(());
    }
    if let Observation::Reading(number, look, merge) = answer {
        let held = held_there(merge, &look.reading.fields) == HeldThere::Yes;
        let queued = merge.is_some_and(|one| one.is_under_way(&look.reading.fields));
        if !held && !queued {
            return Ok(());
        }
        let (version, source_at, kept): (String, Option<i64>, i64) =
            sqlx::query_as("SELECT version,source_at,kept FROM artifacts WHERE space=? AND id=?")
                .bind(space)
                .bind(artifact)
                .fetch_one(&mut *tx)
                .await?;
        let known = Known {
            version,
            source_at,
            ..Known::default()
        };
        if number <= kept || known.may_be_after(&look.reading) {
            return Ok(());
        }
        if queued {
            sqlx::query(
                "UPDATE artifacts SET queue_seen=json_array(?3,?4)
                WHERE space=?1 AND id=?2 AND (queue_seen IS NULL OR queue_seen->>0<=?3)",
            )
            .bind(space)
            .bind(artifact)
            .bind(number)
            .bind(&look.link)
            .execute(&mut *tx)
            .await?;
        }
        if !held {
            return Ok(());
        }
    }
    if !at_source(tx, space, artifact).await? {
        set_source(tx, space, artifact, Some("yes")).await?;
        let receipt = match answer {
            Observation::Held(receipt) => receipt,
            _ => None,
        };
        changed_hold(tx, space, artifact, receipt).await?;
    }
    Ok(())
}

impl Store {
    /// Record a hold before any other question can replace this answer.
    pub async fn observe_merge(
        &self,
        space: &str,
        artifact: &str,
        answer: Observation<'_>,
    ) -> Result<()> {
        let mut tx = self.write().await?;
        observe(&mut tx, space, artifact, answer).await?;
        tx.commit().await
    }

    /// The hold of the owner that counts for this one, if there is one.
    pub async fn hold(&self, space: &str, artifact: &str) -> Result<Option<HoldView>> {
        hold_on(&mut *self.0.begin().await?, space, artifact).await
    }

    /// What something else in Orchard says about the same change, if that stops its merge.
    pub async fn held_elsewhere(
        &self,
        space: &str,
        artifact: &str,
    ) -> Result<Option<HeldElsewhere>> {
        elsewhere(&mut *self.0.begin().await?, space, artifact).await
    }

    /// Nothing merges this one from here on, not even a tap of the owner. This only takes away, so it
    /// counts from an old page too. Gives its number.
    pub async fn hold_merge(&self, tap: Tap<'_>, artifact: &str) -> Result<Tapped<i64>> {
        let what = json(&("hold the merge", artifact));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let there: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM artifacts WHERE space=? AND id=?)")
                .bind(tap.space)
                .bind(artifact)
                .fetch_one(&mut *tx)
                .await?;
        if !there {
            return Ok(Refusal::Missing.into());
        }
        let number = match own_hold(&mut tx, tap.space, artifact).await? {
            Some(hold) => hold.number,
            None => {
                let now = tick(&mut tx).await?;
                changed_hold(&mut tx, tap.space, artifact, None).await?;
                keep_hold(&mut tx, tap.space, artifact, (tap.owner, now)).await?
            }
        };

        tap.record(&mut tx, &what, &number.to_string(), None)
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(number))
    }

    /// The hold with this number ends. If the owner set it anew since, that is another number, so an old
    /// page loosens nothing. Only a fresh look can let a rule merge.
    ///
    /// If it was set on something else that is the same change, it ends there. Another hold that counts here too
    /// goes on.
    pub async fn end_hold(&self, tap: Tap<'_>, artifact: &str, number: i64) -> Result<Tapped<()>> {
        let what = json(&("end the hold", artifact, number));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let now = tick(&mut tx).await?;
        let there: Option<String> = sqlx::query_scalar(&format!(
            "UPDATE needs_person SET ended_at=?4, ended_by=?5
            WHERE space=?1 AND number=?3 AND ended_at IS NULL AND artifact IN {SAME} RETURNING artifact"
        ))
        .bind(tap.space)
        .bind(artifact)
        .bind(number)
        .bind(now)
        .bind(tap.owner)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(there) = there else {
            return Ok(Refusal::Outdated.into());
        };
        changed_hold(&mut tx, tap.space, &there, None).await?;
        sqlx::query(
            "DELETE FROM artifact_addresses WHERE space=?1 AND artifact=?2 AND NOT EXISTS
            (SELECT 1 FROM artifacts WHERE space=?1 AND id=?2)",
        )
        .bind(tap.space)
        .bind(&there)
        .execute(&mut *tx)
        .await?;

        tap.record(&mut tx, &what, &number.to_string(), None)
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}

/// What the look with this number says about a hold at its source. While nobody can tell, a hold from
/// before still counts.
pub(crate) async fn read_hold(
    tx: &mut SqliteConnection,
    (space, artifact, look): (&str, &str, i64),
    kind: &OfKind,
    now: &Values,
    (before, link): (Option<&str>, Option<&str>),
) -> Result<()> {
    if before != link {
        address(tx, space, artifact, link).await?;
    }
    name_older(tx, space, artifact, kind).await?;
    let says = match held_there(kind.merge.as_ref(), now) {
        HeldThere::NoSuch => "none",
        HeldThere::No => "no",
        HeldThere::Yes => "yes",
        HeldThere::Unknown => "unknown",
    };
    let (was, fresh): (bool, bool) = sqlx::query_as(
        "SELECT hold IS 'yes', look_after_hold IS NULL OR look_after_hold<? FROM artifacts WHERE space=? AND id=?")
        .bind(look).bind(space).bind(artifact).fetch_one(&mut *tx).await?;
    let says = if was && says == "unknown" {
        "yes"
    } else {
        says
    };
    set_source(tx, space, artifact, Some(says)).await?;
    // Only a complete reading can replace what a first answer already showed.
    sqlx::query(
        "UPDATE artifacts SET queue_seen=NULL WHERE space=? AND id=? AND queue_seen->>0<=?",
    )
    .bind(space)
    .bind(artifact)
    .bind(look)
    .execute(&mut *tx)
    .await?;
    if was != (says == "yes") {
        changed_hold(tx, space, artifact, None).await?;
    }
    // This complete answer can itself show that the label went away. A look
    // from before an Orchard release cannot answer for what happened after it.
    if fresh && matches!(says, "no" | "none") {
        sqlx::query("UPDATE artifacts SET look_after_hold=NULL WHERE space=? AND id=? AND look_after_hold IS NOT NULL")
            .bind(space).bind(artifact).execute(tx).await?;
    }
    Ok(())
}

pub(crate) async fn waiting(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<bool> {
    sqlx::query_scalar("SELECT look_after_hold IS NOT NULL FROM artifacts WHERE space=? AND id=?")
        .bind(space)
        .bind(artifact)
        .fetch_one(tx)
        .await
}

/// A final check or an intermediate reading can be newer than the fields on file.
async fn at_source(tx: &mut SqliteConnection, space: &str, artifact: &str) -> Result<bool> {
    sqlx::query_scalar("SELECT hold IS 'yes' FROM artifacts WHERE space=? AND id=?")
        .bind(space)
        .bind(artifact)
        .fetch_one(tx)
        .await
}

/// Whether this merges, and what speaks against that if nobody taps for it. `now` is empty if nobody could
/// read it.
pub(crate) async fn merging(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    kind: (&str, &OfKind),
    (action, says): (&str, &Values),
    (version, now): (&str, &Values),
) -> Result<(Merging, Option<(InOrchard, String)>)> {
    if !merges(kind, action, says) {
        return Ok((Merging::Free, None));
    }
    let source = in_orchard(tx, (space, artifact), version, None).await?;
    Ok((
        Merging::of(kind.1.merge.as_ref(), now, source.0),
        Some(source),
    ))
}

/// What anybody could take for a merge counts as one, see [`orchard_core::needs_person::Does::all`].
pub fn merges(kind: (&str, &OfKind), action: &str, says: &Values) -> bool {
    what_it_is(kind, action, says).contains(&Action::Merge)
}

/// The commit that still counts for the change. A newer sending or another push gives no right.
pub(crate) const AS_SENT: &str = "s.state='opened' AND s.later IS NULL AND s.as_sent=1";

/// An outside approval cannot replace acceptance in Orchard. A link alone
/// does not make somebody else's pull request one of Orchard's sendings.
pub(crate) async fn work_at(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    version: &str,
) -> Result<(Work, Option<(String, String)>)> {
    work_when(tx, space, artifact, version, None).await
}

/// Only the preview supplies the final result. It can become the result of this sending
/// through the draft triggers or record_acceptance, even when no further push is needed.
pub(crate) async fn work_when(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    version: &str,
    accepting: Option<&str>,
) -> Result<(Work, Option<(String, String)>)> {
    type Sent = (String, String, bool, bool, Option<String>);
    let rows: Vec<Sent> = sqlx::query_as(&format!(
        "SELECT s.id, s.line, s.commit_id=?3 AND ?3<>'', {AS_SENT},
            coalesce(t.result, (SELECT r.id FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
                WHERE r.space=s.space AND r.id=?4 AND p.line=s.line AND r.files=s.files AND NOT r.superseded
                AND NOT EXISTS (SELECT 1 FROM lines n WHERE n.space=p.space AND n.id=p.line AND n.out_by IS NOT NULL)
                AND (r.decision IS NULL OR r.decision='accepted')
                AND (s.result=r.id OR s.by_design IS NOT NULL OR EXISTS (SELECT 1 FROM sending_results h
                    WHERE h.space=s.space AND h.sending=s.id AND h.commit_id=s.commit_id AND h.result=r.id)
                    OR r.decision IS NULL AND s.stood='open' AND EXISTS (SELECT 1 FROM artifacts a
                        WHERE a.space=s.space AND a.id=s.artifact AND a.version=s.commit_id AND NOT a.gone))))
         FROM changes_of_artifacts c JOIN sendings s ON s.space=c.space AND s.id=c.sending
         LEFT JOIN task_results t ON t.space=s.space AND t.line=s.line AND t.files=s.files AND NOT t.is_out
            AND (t.result=s.result OR EXISTS (SELECT 1 FROM sending_results h WHERE h.space=s.space
                AND h.sending=s.id AND h.commit_id=s.commit_id AND h.result=t.result))
         WHERE c.space=?1 AND c.artifact=?2"
    ))
    .bind(space)
    .bind(artifact)
    .bind(version)
    .bind(accepting)
    .fetch_all(tx)
    .await?;
    let Some(first) = rows.first() else {
        return Ok((Work::LinkedOnly, None));
    };
    if rows.iter().any(|one| one.1 != first.1) {
        return Ok((Work::Unknown, None));
    }
    let mut matching = rows.iter().filter(|one| one.2 && one.3);
    Ok(match (matching.next(), matching.next()) {
        (Some((id, _, _, _, Some(result))), None) => {
            (Work::Accepted, Some((id.clone(), result.clone())))
        }
        (Some(_), None) => (Work::Unaccepted, None),
        (None, _) if rows.iter().any(|one| one.2) => (Work::Replaced, None),
        _ => (Work::Unknown, None),
    })
}

/// A hold can hide another reason the rule will still wait after release.
pub(crate) async fn after_hold(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    version: &str,
) -> Result<Option<orchard_core::merging::Place>> {
    use orchard_core::merging::Place;
    let (back, sending) = sending_state(tx, space, artifact, version, None).await?;
    if back.is_some() || crate::review_requests::changing(tx, space, artifact).await? {
        return Ok(None);
    }
    let (place, _) = place(tx, (space, artifact), version).await?;
    let possible = match place {
        Place::Free | Place::OnOpen if sending => true,
        Place::Free => matches!(
            work_at(tx, space, artifact, version).await?.0,
            Work::LinkedOnly | Work::Accepted
        ),
        Place::OnOpen => work_at(tx, space, artifact, version).await?.0 == Work::Accepted,
        Place::Out | Place::OnAnother | Place::Unread => false,
    };
    Ok(possible.then_some(place))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakenBack {
    Commit,
    OlderDraft,
}

const CURRENT_SENDING: &str =
    "SELECT s.space,s.id,s.task,s.line,s.files,s.commit_id FROM sendings s
    JOIN artifacts a ON a.space=s.space AND a.id=s.artifact AND a.version=s.commit_id
    WHERE s.state='opened' AND s.stood='open' AND s.later IS NULL AND s.as_sent
        AND NOT a.gone AND s.commit_id<>''";

/// Nothing is pushed when the final result has the files already in this
/// pull request. Only that sending and that head gain its new acceptance.
pub(crate) async fn record_acceptance(
    tx: &mut SqliteConnection,
    space: &str,
    sending: &str,
    result: &str,
) -> Result<()> {
    sqlx::query(&format!(
        "INSERT OR IGNORE INTO sending_results(space,sending,commit_id,result,first)
        SELECT s.space,s.id,s.commit_id,t.result,0 FROM task_results t
        JOIN ({CURRENT_SENDING}) s ON s.space=t.space AND s.task=t.task AND s.line=t.line AND s.files=t.files
        WHERE t.space=? AND s.id=? AND t.result=?"
    ))
    .bind(space)
    .bind(sending)
    .bind(result)
    .execute(tx)
    .await?;
    Ok(())
}

fn sent_at_head() -> String {
    format!("SELECT s.id,s.task,s.line,s.result,s.files,s.by_design,s.state,s.let_be,s.host,s.repository,
                coalesce(s.number,s.onto) AS number FROM sendings s
            JOIN artifacts a ON a.space=s.space AND a.id=?2
            WHERE s.space=?1 AND s.state IN ('opened','sending','half')
                AND s.commit_id=?3 AND ?3<>''
                AND (s.artifact IN {SAME} OR s.artifact IS NULL AND
                    (lower(a.link)=lower('https://'||s.host||'/'||s.repository||'/pull/'||coalesce(s.number,s.onto))
                    OR coalesce(s.number,s.onto) IS NULL AND
                        instr(lower(a.link),lower('https://'||s.host||'/'||s.repository||'/pull/'))=1))")
}

/// Only a new acceptance by the owner can clear the same commit. Before
/// sending_results, a draft could have changed results without leaving a trace.
async fn sending_state(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    version: &str,
    preview: Option<&(String, String)>,
) -> Result<(Option<TakenBack>, bool)> {
    let sent = sent_at_head();
    let (uncertain,pending): (Option<bool>,bool) = sqlx::query_as(&format!(
        "WITH sent AS ({sent}), links AS (
            SELECT id AS sending,result,0 AS uncertain FROM sent
            UNION ALL
            SELECT s.id,h.result,0 FROM sent s JOIN sending_results h
                ON h.space=?1 AND h.sending=s.id AND h.commit_id=?3
            UNION ALL
            SELECT s.id,r.id,1 FROM sent s JOIN phases p ON p.space=?1 AND p.task=s.task AND p.line=s.line
                JOIN results r ON r.space=p.space AND r.phase=p.id AND r.files=s.files
                WHERE s.by_design IS NOT NULL AND NOT EXISTS (
                    SELECT 1 FROM sending_results h WHERE h.space=?1 AND h.sending=s.id AND h.first)
        ), accepted AS (
            SELECT l.sending,r.rowid AS turn FROM links l
            JOIN results r ON r.space=?1 AND r.id=l.result
            JOIN result_decisions d ON d.space=r.space AND d.result=r.id
            WHERE NOT l.uncertain AND r.decision='accepted' AND NOT r.superseded AND d.role='owner'
            UNION ALL
            -- drafts_accepted and drafts_left_out both repoint a current
            -- draft. Only a new acceptance can also link a non-draft through
            -- record_acceptance. Leaving steps out never changes who accepted.
            SELECT s.id,r.rowid FROM sendings s
            JOIN phases p ON p.space=s.space AND p.task=s.task AND p.line=s.line AND NOT p.designs
            JOIN results r ON r.space=p.space AND r.phase=p.id AND r.files=s.files
            WHERE s.space=?1 AND s.id=?4 AND s.commit_id=?3 AND s.later IS NULL AND r.id=?5 AND NOT r.superseded
                AND (r.decision='accepted' AND s.by_design IS NOT NULL AND EXISTS (
                    SELECT 1 FROM result_decisions d WHERE d.space=r.space AND d.result=r.id AND d.role='owner')
                OR r.decision IS NULL AND (s.by_design IS NOT NULL OR EXISTS (
                    SELECT 1 FROM ({CURRENT_SENDING}) c WHERE c.space=s.space AND c.id=s.id))
                AND NOT EXISTS (SELECT 1 FROM phases later
                    WHERE later.space=p.space AND later.line=p.line AND later.position>p.position
                    AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space=later.space AND x.phase=later.id)))
        )
        SELECT (SELECT l.uncertain FROM links l JOIN results old ON old.space=?1 AND old.id=l.result
        WHERE (old.superseded AND old.decision='accepted' OR old.decision='sent_back') AND NOT EXISTS (
            SELECT 1 FROM accepted newer JOIN sent current ON current.id=newer.sending
            JOIN sent previous ON previous.id=l.sending AND previous.line=current.line
            WHERE newer.turn>old.rowid AND (current.id=previous.id OR
                (current.host,current.repository,current.number)=(previous.host,previous.repository,previous.number)))
        ORDER BY l.uncertain LIMIT 1), EXISTS (SELECT 1 FROM sent WHERE state<>'opened')"
    ))
    .bind(space)
    .bind(artifact)
    .bind(version)
    .bind(preview.map(|p| &p.0))
    .bind(preview.map(|p| &p.1))
    .fetch_one(tx)
    .await?;
    Ok((
        uncertain.map(|older| {
            if older {
                TakenBack::OlderDraft
            } else {
                TakenBack::Commit
            }
        }),
        pending,
    ))
}

/// Orchard sends exactly the files of a result, so what is known about those holds for that commit.
pub(crate) async fn in_orchard(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    version: &str,
    accepting: Option<&str>,
) -> Result<(InOrchard, String)> {
    let hold = hold_on(tx, space, artifact).await?;
    let held_at_source = at_source(tx, space, artifact).await?;
    let other = elsewhere(tx, space, artifact).await?;
    let waiting = waiting(tx, space, artifact).await?;
    let (checked, opposed, by_owner, asked, awaited): (bool, bool, bool, bool, bool) = sqlx::query_as(&format!(
        "WITH matching AS (SELECT s.task,s.line,s.files,s.artifact=?2 AS here FROM sendings s
                WHERE s.space=?1 AND s.commit_id=?3 AND ?3<>'' AND {AS_SENT}),
            sent AS (SELECT DISTINCT task,line,files FROM matching WHERE here
                OR NOT EXISTS (SELECT 1 FROM matching WHERE here)),
            -- Unidentified commits can carry objections but never approval or passing checks.
            unclear AS (SELECT 1 WHERE (SELECT count(DISTINCT line) FROM sent)>1
                OR EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space=?1 AND c.artifact=?2
                    AND NOT EXISTS (SELECT 1 FROM matching m WHERE m.line=c.line))),
            foreign_one AS (SELECT 1 WHERE NOT EXISTS (SELECT 1 FROM matching WHERE here)),
            states AS (SELECT c.state FROM sent s JOIN phases p ON p.space=?1 AND p.line=s.line
                JOIN check_states c ON c.space=?1 AND c.phase=p.id AND c.files=s.files),
            words AS (SELECT r.review AS word, r.decision,
                    (r.id IS ?4 AND r.decision IS NULL OR r.decision IS 'accepted' AND EXISTS (
                        SELECT 1 FROM result_decisions d WHERE d.space=r.space AND d.result=r.id AND d.role='owner')) AS by_owner
                FROM sent s JOIN phases p ON p.space=?1 AND p.task=s.task AND p.line=s.line
                JOIN results r ON r.space=p.space AND r.phase=p.id AND r.files=s.files
                WHERE r.superseded=0),
            -- The reviews of the work that are on, also of a change that the design left out since,
            -- each with whether it found nothing in these files.
            asked AS (SELECT EXISTS (SELECT 1 FROM results r WHERE r.space=p.space AND r.phase=p.id
                    AND r.files=s.files AND r.superseded=0 AND r.review='clear') AS is_clear
                FROM sent s JOIN phases p ON p.space=?1 AND p.task=s.task AND p.line=s.line
                WHERE p.review=1 AND p.designs=0
                -- Ending at an earlier accepted result leaves out its later steps.
                AND NOT EXISTS (SELECT 1 FROM results r JOIN phases e ON e.space=r.space AND e.id=r.phase
                    WHERE r.space=p.space AND r.id=?4 AND e.line=p.line AND e.position<p.position)
                AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space=p.space AND x.phase=p.id)
                AND NOT EXISTS (SELECT 1 FROM left_out_now o WHERE o.space=p.space
                    AND o.line=p.line AND o.position<p.position))
        SELECT EXISTS (SELECT 1 FROM states) AND NOT EXISTS (SELECT 1 FROM states WHERE state<>'pass')
                AND NOT EXISTS (SELECT 1 FROM unclear) AND NOT EXISTS (SELECT 1 FROM foreign_one),
            EXISTS (SELECT 1 FROM words WHERE word='findings' AND NOT by_owner OR decision='sent_back'),
            EXISTS (SELECT 1 FROM words WHERE by_owner) AND NOT EXISTS (SELECT 1 FROM foreign_one),
            EXISTS (SELECT 1 FROM asked) AND NOT EXISTS (SELECT 1 FROM foreign_one),
            EXISTS (SELECT 1 FROM asked WHERE NOT is_clear UNION ALL SELECT 1 FROM unclear)"
    ))
    .bind(space)
    .bind(artifact)
    .bind(version)
    .bind(accepting)
    .fetch_one(&mut *tx)
    .await?;
    let (work, pair) = work_when(tx, space, artifact, version, accepting).await?;
    let preview = pair
        .as_ref()
        .filter(|(_, result)| Some(result.as_str()) == accepting);
    let (back, sending) = sending_state(tx, space, artifact, version, preview).await?;
    let (place, below) = place(tx, (space, artifact), version).await?;
    Ok((
        InOrchard {
            taken_back: back.is_some()
                || crate::review_requests::changing_after(tx, space, artifact, preview).await?,
            work,
            sending,
            held: hold.as_ref().is_some_and(|h| h.on.is_none()),
            held_on_other_card: hold.is_some_and(|h| h.on.is_some()),
            held_at_source: held_at_source || other.as_ref().is_some_and(|one| one.held),
            hold_unknown: waiting || other.is_some_and(|one| !one.held),
            checked,
            opposed,
            reviewed: if asked { !awaited } else { by_owner },
            awaited,
            place,
        },
        below,
    ))
}

/// What the last look says, and nothing if that could not read it.
pub(crate) async fn says_now(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Values> {
    let (fields, readable): (String, bool) = sqlx::query_as(
        "SELECT fields, gone=0 AND why IS NULL AND read_at IS NOT NULL FROM artifacts
        WHERE space=? AND id=?",
    )
    .bind(space)
    .bind(artifact)
    .fetch_one(tx)
    .await?;
    match readable {
        true => values(&fields),
        false => Ok(Values::new()),
    }
}

/// A tap can wait for a look, a program can wait for its turn and a rule may have prepared different input.
pub(crate) enum MergeBy {
    Tap {
        reading: i64,
        after: i64,
        ends_draft: bool,
    },
    Running,
    Confirmed,
    Rule,
}

/// The last check on the actual action and input, inside the write that permits them.
pub(crate) async fn merge_gate(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    kind: (&str, &OfKind),
    (action, says): (&str, &Values),
    by: MergeBy,
) -> Result<Option<Refusal>> {
    if let MergeBy::Tap {
        reading,
        after,
        ends_draft: true,
    } = by
        && reading < after
    {
        return Ok(Some(Refusal::Outdated));
    }
    if !matches!(by, MergeBy::Confirmed) && !merges(kind, action, says) {
        return Ok(None);
    }
    if hold_on(tx, space, artifact).await?.is_some() || at_source(tx, space, artifact).await? {
        return Ok(Some(Refusal::Held));
    }
    if crate::review_requests::changing(tx, space, artifact).await? {
        return Ok(Some(Refusal::Outdated));
    }
    let now = says_now(tx, space, artifact).await?;
    let other = elsewhere(tx, space, artifact).await?;
    let held = match (held_there(kind.1.merge.as_ref(), &now), other) {
        (HeldThere::Yes, _) | (_, Some(HeldElsewhere { held: true, .. })) => Some(Refusal::Held),
        (HeldThere::Unknown, _) | (_, Some(_)) => Some(Refusal::HoldUnknown),
        (HeldThere::No | HeldThere::NoSuch, None) => match by {
            MergeBy::Tap { reading, after, .. } if reading < after => Some(Refusal::Outdated),
            _ if waiting(tx, space, artifact).await? => Some(Refusal::HoldUnknown),
            _ => None,
        },
    };
    if held.is_some() {
        return Ok(held);
    }
    let version: String =
        sqlx::query_scalar("SELECT version FROM artifacts WHERE space=? AND id=?")
            .bind(space)
            .bind(artifact)
            .fetch_one(&mut *tx)
            .await?;
    let (place, title) = place(tx, (space, artifact), &version).await?;
    Ok(place.stops_tap().then_some(Refusal::BelowNotMerged(title)))
}

/// What the page says about a hold and anything already on the way, from one read.
pub struct MergeView {
    pub repair: bool,
    pub place: orchard_core::merging::Place,
    pub below: String,
    pub own: Option<HoldView>,
    pub elsewhere: Option<HeldElsewhere>,
    pub held_at_source: bool,
    pub fields: Values,
    pub link: Option<String>,
    pub sources: Vec<MergeSource>,
    pub under_way: bool,
    pub taken_back: Option<TakenBack>,
    pub sending: bool,
}

pub struct MergeSource {
    pub queued: bool,
    pub id: String,
    pub kind: String,
    pub link: Option<String>,
    pub fields: Values,
}

impl Store {
    /// Preview only. The real permission always reads the decisions already on file.
    pub async fn merge_after_acceptance(
        &self,
        space: &str,
        there: &crate::ArtifactView,
        kind: &OfKind,
        result: &str,
    ) -> Result<Merging> {
        Self::merge_after_acceptance_in(&mut *self.0.begin().await?, space, there, kind, result)
            .await
    }

    pub(crate) async fn merge_after_acceptance_in(
        tx: &mut SqliteConnection,
        space: &str,
        there: &crate::ArtifactView,
        kind: &OfKind,
        result: &str,
    ) -> Result<Merging> {
        let (here, _) = in_orchard(tx, (space, &there.id), &there.version, Some(result)).await?;
        Ok(Merging::of(kind.merge.as_ref(), &there.fields, here))
    }

    /// A forecast only. The change below still stops a real merge.
    pub async fn merge_after_lower(
        &self,
        space: &str,
        there: &crate::ArtifactView,
        kind: &OfKind,
        accepting: Option<&str>,
    ) -> Result<Option<(Merging, String)>> {
        Self::merge_after_lower_in(&mut *self.0.begin().await?, space, there, kind, accepting).await
    }

    pub(crate) async fn merge_after_lower_in(
        tx: &mut SqliteConnection,
        space: &str,
        there: &crate::ArtifactView,
        kind: &OfKind,
        accepting: Option<&str>,
    ) -> Result<Option<(Merging, String)>> {
        use orchard_core::merging::Place;
        let (mut here, below) =
            in_orchard(tx, (space, &there.id), &there.version, accepting).await?;
        if here.place != Place::OnOpen || !(here.sending || here.work == Work::Accepted) {
            return Ok(None);
        }
        here.place = Place::Free;
        Ok(Some((
            Merging::of(kind.merge.as_ref(), &there.fields, here),
            below,
        )))
    }

    /// Home may ask for a tap only if the same change is free for it.
    pub async fn needs_owner_merge(
        &self,
        space: &str,
        there: &crate::ArtifactView,
        kind: &OfKind,
        input: &Values,
        now: i64,
    ) -> Result<bool> {
        let rules = self.rules_here(space, &there.id, kind, now).await?;
        let progress = self.action_progress(space, there, "merge").await?;
        if self.confirmation_pending(space, &there.id).await? {
            return Ok(false);
        }
        let mut tx = self.0.begin().await?;
        let left_push = if rules
            .iter()
            .any(|one| one.standing.merging == Merging::Sending)
        {
            sqlx::query_scalar(&format!(
                "SELECT EXISTS(SELECT 1 FROM ({}) WHERE state='half' AND let_be)",
                sent_at_head()
            ))
            .bind(space)
            .bind(&there.id)
            .bind(&there.version)
            .fetch_one(&mut *tx)
            .await?
        } else {
            false
        };
        if !crate::RuleHere::owner_next(&rules, kind, progress, left_push) {
            return Ok(false);
        }
        let of = (&*there.kind, kind);
        Ok(
            !crate::artifact_actions::only_archived(&mut *tx, space, &there.id).await?
                && merge_gate(
                    &mut tx,
                    (space, &there.id),
                    of,
                    ("merge", input),
                    MergeBy::Running,
                )
                .await?
                .is_none()
                && !under_way(&mut tx, space, &there.id, of).await?,
        )
    }

    pub async fn merge_view(
        &self,
        space: &str,
        artifact: &str,
        kind: (&str, &OfKind),
    ) -> Result<MergeView> {
        let mut tx = self.0.begin().await?;
        let own = hold_on(&mut tx, space, artifact).await?;
        let elsewhere = elsewhere(&mut tx, space, artifact).await?;
        let (held_at_source, fields, link,version):(bool,String,Option<String>,String)=sqlx::query_as(
            "SELECT hold IS 'yes', iif(gone=0 AND why IS NULL,fields,'{}'),link,version FROM artifacts WHERE space=? AND id=?")
            .bind(space).bind(artifact).fetch_one(&mut *tx).await?;
        // Even a failed look cannot cancel a queue entry.
        let sources = sqlx::query(&format!(
            "SELECT id,kind,coalesce(queue_seen->>1,link) AS address,fields,queue_seen IS NOT NULL AS queued
            FROM artifacts WHERE space=?1 AND id IN {SAME} AND (gone=0 OR queue_seen IS NOT NULL)
            ORDER BY address IS NULL, id<>?2, id"
        ))
        .bind(space)
        .bind(artifact)
        .fetch_all(&mut *tx)
        .await?;
        let sources = sources
            .into_iter()
            .map(|row| {
                use sqlx::Row;
                Ok(MergeSource {
                    id: row.try_get("id")?,
                    kind: row.try_get("kind")?,
                    link: row.try_get("address")?,
                    queued: row.try_get("queued")?,
                    fields: values(row.try_get("fields")?)?,
                })
            })
            .collect::<Result<_>>()?;
        let under_way = under_way(&mut tx, space, artifact, kind).await?;
        let (taken_back, sending) = sending_state(&mut tx, space, artifact, &version, None).await?;
        let (place, below) = place(&mut tx, (space, artifact), &version).await?;
        Ok(MergeView {
            repair: crate::review_requests::changing(&mut tx, space, artifact).await?,
            place,
            below,
            taken_back,
            sending,
            own,
            elsewhere,
            held_at_source,
            fields: values(&fields)?,
            link,
            sources,
            under_way,
        })
    }

    pub async fn merge_under_way(
        &self,
        space: &str,
        artifact: &str,
        kind: (&str, &OfKind),
    ) -> Result<bool> {
        under_way(&mut *self.0.begin().await?, space, artifact, kind).await
    }
}

/// The page shows only recent actions. An earlier request can still merge a change outside Orchard.
pub(crate) async fn under_way(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    kind: (&str, &OfKind),
) -> Result<bool> {
    let sql = format!(
            "SELECT x.action,coalesce(x.runs,x.action),x.input,x.version,iif(x.artifact=?2,NULL,a.kind),
                x.state='did' AND x.version<>a.version,
                EXISTS (SELECT 1 FROM json_each(x.does) d WHERE d.value='merge')
            FROM artifact_actions x
            JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
            LEFT JOIN action_requests r ON r.space=x.space AND r.action=x.id
            WHERE x.space=?1 AND x.artifact IN {SAME} AND (x.state='running' AND x.merge_send IS NOT 'waiting' OR x.state IN ('unsure','did')
                OR x.state='asked' AND coalesce(r.state,'') NOT IN ('failed','happened'))"
        );
    type Row = (String, String, String, String, Option<String>, bool, bool);
    let actions: Vec<Row> = sqlx::query_as(&sql)
        .bind(space)
        .bind(artifact)
        .fetch_all(tx)
        .await?;
    for (action, runs, input, sent, other, older, recorded) in actions {
        let input = values(&input)?;
        // Earlier versions recorded effects only for proposals. Never apply this type's overrides to another.
        let bare = OfKind::default();
        let kind = other.as_deref().map_or(kind, |name| (name, &bare));
        if (!older || orders_any_merge(&input, &sent))
            && (recorded || merges(kind, &action, &input) || merges(kind, &runs, &input))
        {
            return Ok(true);
        }
    }
    Ok(false)
}
