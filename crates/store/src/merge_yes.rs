// Decides: data, rights, start
//! The owner's confirmation of a single published change. A reading identifies the files,
//! proof and rules. Only the Host can also compare the work with the repository.

use orchard_core::{
    merging::{InOrchard, Place, confirmed::Checks},
    phase::Status,
    review::Scope,
};
use serde::{Deserialize, Serialize};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    CheckState, OfKind, Store, Tap, Tapped,
    board::tick,
    commands::{Refusal, Touches},
    drafted,
    results::{Decided, Proposal},
    values::json,
};

/// The parts of a reading that only the Host can supply. The two commits locate this
/// comparison for the owner. Only the difference and the branch survive a change of tip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeTarget {
    pub head: String,
    pub base: String,
    pub tip: String,
    pub from: String,
    pub difference: String,
    pub repository: String,
    pub number: i64,
    pub account: String,
    pub method: String,
    pub queue: bool,
}

#[derive(Clone, Copy)]
pub struct ReviewAt<'a> {
    pub task: &'a str,
    pub artifact: &'a str,
    pub sending: &'a str,
    pub result: &'a str,
    pub target: &'a MergeTarget,
    pub kind: &'a OfKind,
    pub places: &'a [OfKind],
}

#[derive(Debug, PartialEq, Eq)]
pub struct MergeBasis {
    pub here: InOrchard,
    pub paused: bool,
    pub below: String,
    pub design: i64,
    previous: i64,
    results: Vec<String>,
    pub files: String,
    pub scope: Scope,
    pub checks: Checks,
    pub draft: Option<bool>,
    pub queued: Option<bool>,
    pub no_checks: bool,
    pub reviewed: bool,
    pub accepted: bool,
    pub evidence: String,
    pub terms: String,
}

async fn proof(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    files: &str,
    design: i64,
) -> Result<(Scope, bool, String)> {
    // A verdict belongs to one step of this line on these files under this approval.
    // Absence of a review or a sentence about the scope is never a favourable verdict.
    let rows = sqlx::query(
        "SELECT p.id, r.id AS result, r.review, r.outside FROM phases p
         LEFT JOIN results r ON r.space=p.space AND r.phase=p.id AND r.files=?3
             AND r.publication=?4 AND r.superseded=0 AND r.decision IS NOT 'sent_back'
             AND r.rowid=(SELECT max(q.rowid) FROM results q WHERE q.space=p.space AND q.phase=p.id)
         WHERE p.space=?1 AND p.line=?2 AND p.review AND NOT p.designs
             AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space=p.space AND x.phase=p.id)
             AND NOT EXISTS (SELECT 1 FROM left_out_now o WHERE o.space=p.space
                 AND o.line=p.line AND o.position<p.position)
         ORDER BY p.position",
    )
    .bind(space)
    .bind(line)
    .bind(files)
    .bind(design)
    .fetch_all(&mut *tx)
    .await?;
    let mut scope = if rows.is_empty() {
        Scope::Unknown
    } else {
        Scope::Inside
    };
    let mut reviewed = !rows.is_empty();
    let mut reviews = vec![];
    for row in &rows {
        let verdict: Option<&str> = row.try_get("review")?;
        reviewed &= verdict == Some("clear");
        let outside = crate::findings::outside(row)?;
        match Scope::of(outside.as_deref()) {
            Scope::Inside => {}
            Scope::Unknown if scope == Scope::Outside => {}
            other => scope = other,
        }
        reviews.push((
            row.try_get::<&str, _>("id")?,
            row.try_get::<Option<&str>, _>("result")?,
            verdict,
            outside,
        ));
    }
    // Keep the identity of the proof and finding decisions even when the code did not change.
    let evidence: String = sqlx::query_scalar(
        "WITH seen AS MATERIALIZED (
            SELECT r.* FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE p.space=?1 AND p.line=?2 AND NOT p.designs AND r.publication=?4
        )
        SELECT json_array(
            (SELECT json_group_array(json_array(id,phase,generation,save,summary,gaps,findings,how_to_try)
                ORDER BY id) FROM seen WHERE NOT superseded AND files=?3),
            (SELECT json_group_array(json_array(e.id,e.claim,e.method,e.observed,e.point,e.chart,f.id,f.hash)
                ORDER BY e.id,f.id) FROM seen s JOIN evidence e ON e.space=s.space
                AND e.phase=s.phase AND e.save=s.save LEFT JOIN evidence_files f ON f.evidence=e.id
                WHERE s.files=?3 AND NOT s.superseded),
            (SELECT json_group_array(json_array(c.review,c.finding,c.after,c.by,c.choice,c.words)
                ORDER BY c.rowid) FROM finding_choices c JOIN seen s ON c.review=s.id AND c.space=s.space),
            (SELECT json_group_array(json_array(a.review,a.finding,a.result,a.repaired,a.why)
                ORDER BY a.rowid) FROM finding_answers a JOIN seen s ON a.review=s.id AND a.space=s.space)
        )",
    ).bind(space).bind(line).bind(files).bind(design).fetch_one(tx).await?;
    Ok((scope, reviewed, drafted::mark(&json(&(reviews, evidence)))))
}

// Reopening a review can leave a non-draft at the same commit. The
// owner's new acceptance records the result against that sending and head.
// Never identify a change by files or commit alone.
const OPEN_RESULT: &str = "
    FROM sendings s
    JOIN artifacts a ON a.space=s.space AND a.id=s.artifact AND a.version=s.commit_id AND NOT a.gone
    JOIN artifact_links l ON l.space=s.space AND l.task=s.task AND l.artifact=s.artifact
        AND l.confirmed AND l.ended IS NULL
    JOIN lines n ON n.space=s.space AND n.id=s.line AND n.task=s.task AND n.out_by IS NULL
    JOIN phases p ON p.space=s.space AND p.task=s.task AND p.line=s.line AND NOT p.designs
    JOIN results r ON r.space=p.space AND r.phase=p.id AND r.files=s.files AND NOT r.superseded
    WHERE s.space=?1 AND s.state='opened' AND s.stood='open' AND s.verified AND s.as_sent
        AND s.later IS NULL AND s.commit_id<>''
        AND r.publication=(SELECT max(number) FROM publications WHERE space=s.space AND task=s.task)
        AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space=p.space AND x.phase=p.id)
        AND ((r.decision IS NULL AND NOT EXISTS (
            SELECT 1 FROM left_out_now o WHERE o.space=p.space AND o.line=p.line AND o.position<p.position))
        OR (r.decision='accepted' AND EXISTS (
            SELECT 1 FROM task_results tr WHERE tr.space=s.space AND tr.line=s.line
                AND NOT tr.is_out AND tr.result=r.id)
            AND (s.result=r.id OR EXISTS (SELECT 1 FROM sending_results h WHERE h.space=s.space
                AND h.sending=s.id AND h.commit_id=s.commit_id AND h.result=r.id))))";

// The last enabled position of parallel reviews need not be the last one accepted.
// Use the same rule as ordinary acceptance, including when the tap checks again.
async fn finishing_results(
    tx: &mut SqliteConnection,
    space: &str,
    line: &str,
    phase: &str,
    result: &str,
) -> Result<Option<Vec<String>>> {
    let steps: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT p.id, r.id FROM phases p
         LEFT JOIN results r ON r.space=p.space AND r.phase=p.id
            AND r.decision='accepted' AND NOT r.superseded
         WHERE p.space=? AND p.line=? AND NOT p.designs
            AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space=p.space AND x.phase=p.id)
            AND NOT EXISTS (SELECT 1 FROM left_out_now o WHERE o.space=p.space AND o.line=p.line
                AND o.position<p.position)
         ORDER BY p.position",
    )
    .bind(space)
    .bind(line)
    .fetch_all(tx)
    .await?;
    // Treat this result as the last acceptance both before and after the tap.
    // The same set must still stand when the merge leaves Orchard.
    if !orchard_core::accept::finishes(
        phase,
        steps
            .iter()
            .map(|(id, done)| (id.as_str(), id != phase && done.is_some())),
    ) {
        return Ok(None);
    }
    Ok(steps
        .into_iter()
        .map(|(id, done)| {
            if id == phase {
                Some(result.to_owned())
            } else {
                done
            }
        })
        .collect())
}

impl ReviewAt<'_> {
    pub(crate) async fn read(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
    ) -> Result<Option<MergeBasis>> {
        if Touches::Task(self.task).refused(tx, space).await?.is_some()
            || !drafted::can_name_actions(tx, space, self.artifact, self.kind).await?
        {
            return Ok(None);
        }
        let t = self.target;
        let row = sqlx::query(&format!(
            "SELECT p.id AS phase,p.project,r.files,r.publication,r.decision IS 'accepted' AS accepted,
                coalesce((SELECT max(y.number) FROM merge_yes y
                    WHERE y.space=a.space AND y.artifact=a.id), 0) AS previous,
                s.line,l.id AS link, a.fields->>'draft' AS draft,
                ((a.fields->>'in_queue') OR (a.fields->>'auto_merge')) AS queued,
                a.fields->>'checks' IS 'none' AS no_checks,
                a.drafted_again,a.theirs,a.place,s.tries,s.host,s.parent,s.branch,s.by_design,
                (SELECT list FROM checks_of WHERE space=p.space AND task=p.task) AS checks
            {OPEN_RESULT}
                AND s.task=?2 AND s.id=?3 AND a.id=?4 AND r.id=?5
                AND s.commit_id=?6 AND s.number=?7 AND s.repository=?8 COLLATE NOCASE
                AND s.base=?9 AND a.kind='orchard/pull-request' AND a.digest=?10
                AND a.why IS NULL AND a.read_at IS NOT NULL AND a.data->>'account'=?11
                AND a.link=('https://'||s.host||'/'||s.repository||'/pull/'||s.number) COLLATE NOCASE",
        ))
        .bind(space).bind(self.task).bind(self.sending).bind(self.artifact).bind(self.result)
        .bind(&t.head).bind(t.number).bind(&t.repository).bind(&t.base).bind(&self.kind.digest)
        .bind(&t.account).fetch_optional(&mut *tx).await?;
        let Some(row) = row else { return Ok(None) };
        let Some(results) = finishing_results(
            tx,
            space,
            row.try_get("line")?,
            row.try_get("phase")?,
            self.result,
        )
        .await?
        else {
            return Ok(None);
        };
        let files: String = row.try_get("files")?;
        let design: i64 = row.try_get("publication")?;
        let (scope, reviewed, reports) =
            proof(tx, space, row.try_get("line")?, &files, design).await?;
        let phase: &str = row.try_get("phase")?;
        let checks = crate::checks::required_checks(tx, space, phase, &files).await?;
        let list: &str = row.try_get("checks")?;
        let required: Vec<crate::ProjectCheck> = crate::values::from_json(list)?;
        let project = if required.is_empty() && checks.is_empty() {
            Checks::None
        } else if checks
            .iter()
            .any(|(_, state, _)| *state == CheckState::Fail)
        {
            Checks::Failed
        } else if required.len() != checks.len()
            || checks.iter().any(|(_, state, _)| {
                matches!(
                    state,
                    CheckState::Unknown | CheckState::Cancelled | CheckState::Skipped
                )
            })
        {
            Checks::Unknown
        } else if checks
            .iter()
            .all(|(_, state, _)| *state == CheckState::Pass)
        {
            Checks::Passed
        } else {
            Checks::Waiting
        };
        let no_checks = project == Checks::None && row.try_get::<bool, _>("no_checks")?;
        let attempts: Vec<_> = checks
            .iter()
            .map(|(name, state, attempt)| (name, state.name(), attempt))
            .collect();
        let evidence = drafted::mark(&json(&(
            reports,
            &results,
            &files,
            list,
            attempts,
            row.try_get::<i64, _>("tries")?,
            row.try_get::<&str, _>("parent")?,
            row.try_get::<&str, _>("branch")?,
            row.try_get::<Option<i64>, _>("by_design")?,
        )));
        let rules = drafted::current_terms(tx, space, self.artifact, self.places).await?;
        let terms = drafted::mark(&json(&(
            rules,
            row.try_get::<&str, _>("line")?,
            row.try_get::<&str, _>("link")?,
            &t.account,
            &t.method,
            t.queue,
            no_checks,
            &self.kind.digest,
            self.kind.over,
            row.try_get::<&str, _>("host")?,
            row.try_get::<&str, _>("theirs")?,
            row.try_get::<Option<&str>, _>("place")?,
            row.try_get::<i64, _>("drafted_again")?,
        )));
        let (here, below) =
            crate::holds::in_orchard(tx, (space, self.artifact), &t.head, None).await?;
        let paused = crate::pauses::pace(
            tx,
            space,
            crate::pauses::For::Lead(row.try_get("project")?),
            None,
        )
        .await?
            == orchard_core::Pace::Paused;
        Ok(Some(MergeBasis {
            here,
            paused,
            below,
            design,
            files,
            scope,
            checks: project,
            draft: row.try_get("draft")?,
            queued: row.try_get("queued")?,
            no_checks,
            reviewed,
            previous: row.try_get("previous")?,
            results,
            accepted: row.try_get("accepted")?,
            evidence,
            terms,
        }))
    }
}

impl Store {
    pub async fn merge_basis(&self, space: &str, at: ReviewAt<'_>) -> Result<Option<MergeBasis>> {
        at.read(&mut *self.0.begin().await?, space).await
    }
}

impl MergeBasis {
    pub(crate) fn warning(&self) -> Option<(Place, &str)> {
        match self.here.place {
            Place::OnAnother | Place::Unread => Some((self.here.place, &self.below)),
            _ => None,
        }
    }

    pub fn can_confirm(&self) -> bool {
        self.checks.can_confirm()
            && self.reviewed
            && self.scope == Scope::Inside
            && self.draft.is_some()
            && self.queued == Some(false)
    }

    /// This also names the previous decision, so a page from before withdrawal cannot renew it.
    pub fn shown_with(&self, at: &ReviewAt<'_>, effects: &str) -> String {
        let t = at.target;
        drafted::mark(&json(&(
            (
                at.task,
                at.artifact,
                at.sending,
                at.result,
                self.design,
                self.accepted,
                self.draft,
                self.queued,
                self.previous,
            ),
            (&t.repository, t.number, &t.head, &t.base, &t.difference),
            (&self.evidence, &self.terms, effects),
            (
                self.here.place == Place::OnAnother,
                self.here.place == Place::Unread,
                self.here.place.stops_tap(),
                &self.below,
            ),
        )))
    }
}

impl Store {
    /// Acceptance and confirmation take effect together. Neither one can be left behind
    /// by a stale question, a competing tap or a failure to store the other.
    pub async fn confirm_merge<F: Future<Output = Option<String>>>(
        &self,
        tap: Tap<'_>,
        at: ReviewAt<'_>,
        shown: &str,
        effects: F,
    ) -> Result<Tapped<i64>> {
        let space = tap.space;
        let what = json(&(
            "confirm merge",
            at.task,
            at.artifact,
            at.sending,
            at.result,
            shown,
        ));
        let mut tx = self.write().await?;
        if let Some(before) = tap.earlier(&mut tx, &what, Touches::Task(at.task)).await? {
            return Ok(before.into());
        }
        let Some(now) = at.read(&mut tx, space).await? else {
            return Ok(Refusal::Outdated.into());
        };
        if !now.can_confirm() || now.accepted && now.shown_with(&at, "[]") != shown {
            return Ok(Refusal::Outdated.into());
        }
        // Use the same before-image as an ordinary acceptance. A rule that
        // this tap would free can change even if the files have not moved.
        let seen = if now.accepted {
            "[]".to_owned()
        } else {
            let Some(seen) = effects
                .await
                .filter(|seen| now.shown_with(&at, seen) == shown)
            else {
                return Ok(Refusal::EffectsChanged.into());
            };
            seen
        };
        let (number, project) =
            match Self::accept_reviewed(&mut tx, tap.space, tap.owner, at, &now, true, &seen)
                .await?
            {
                Ok(done) => done,
                Err(why) => return Ok(why.into()),
            };
        tap.record(&mut tx, &what, at.task, project.as_deref())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(number.expect("a merge was requested")))
    }

    /// The caller compares the review and rolls back this row on refusal,
    /// including a refusal found after recording the acceptance.
    pub(crate) async fn accept_reviewed(
        tx: &mut SqliteConnection,
        space: &str,
        owner: &str,
        at: ReviewAt<'_>,
        now: &MergeBasis,
        merge: bool,
        effects: &str,
    ) -> Result<Result<(Option<i64>, Option<String>), Refusal>> {
        let busy: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM merge_yes WHERE space=?1 AND (artifact=?2 OR sending=?3)
                AND ended IS NULL) OR EXISTS (SELECT 1 FROM open_actions WHERE space=?1 AND artifact=?2
                AND state IN ('running','unsure','asked'))"
        ).bind(space).bind(at.artifact).bind(at.sending).fetch_one(&mut *tx).await?;
        if busy {
            return Ok(Err(Refusal::StillUnsure));
        }
        let Some(proposal) = Proposal::read(tx, space, at.result).await? else {
            return Ok(Err(Refusal::Outdated));
        };
        if !now.accepted {
            if proposal.facts.status != Status::Result || !proposal.waits(&now.files) {
                return Ok(Err(Refusal::Outdated));
            }
            if crate::behind::needs_owner(tx, space, &proposal.phase).await?
                && !crate::behind::reviewed(tx, space, at.result, effects).await?
            {
                return Ok(Err(Refusal::EffectsChanged));
            }
            let setting = crate::who_accepts::in_force(tx, space, &proposal.phase).await?;
            proposal
                .decide(
                    tx,
                    space,
                    at.result,
                    &Decided {
                        verdict: "accepted",
                        by: owner,
                        note: "",
                        despite_checks: false,
                        only_accept: true,
                        role: "owner",
                        permission: "own_tap",
                        setting: setting.map(|one| one.number),
                        beforehand: None,
                        generation: None,
                        reason: "",
                    },
                )
                .await?;
            if crate::lines::of_task(tx, space, at.task).await?.len() < 2 {
                crate::draft_rights::end(tx, (space, at.task), owner).await?;
            }
            let current = at.read(tx, space).await?;
            if !current.is_some_and(|next| {
                next.accepted
                    && next.evidence == now.evidence
                    && next.terms == now.terms
                    && next.warning() == now.warning()
            }) {
                return Ok(Err(Refusal::Outdated));
            }
        }
        let project = proposal.facts.is_for.project().map(str::to_owned);
        if !merge {
            return Ok(Ok((None, project)));
        }
        let when = tick(tx).await?;
        let t = at.target;
        let number = sqlx::query_scalar(
            "INSERT INTO merge_yes(space,task,sending,artifact,result,design,head,base,difference,
                evidence,terms,comparison,who,at)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,json_set(?, '$.another', ?, '$.unread', ?,
                    '$.results', json(?)),?,?) RETURNING number",
        )
        .bind(space)
        .bind(at.task)
        .bind(at.sending)
        .bind(at.artifact)
        .bind(at.result)
        .bind(now.design)
        .bind(&t.head)
        .bind(&t.base)
        .bind(&t.difference)
        .bind(&now.evidence)
        .bind(&now.terms)
        .bind(json(t))
        .bind((now.here.place == Place::OnAnother).then_some(&now.below))
        .bind((now.here.place == Place::Unread).then_some(&now.below))
        .bind(json(&now.results))
        .bind(owner)
        .bind(when)
        .fetch_one(&mut *tx)
        .await?;
        Ok(Ok((Some(number), project)))
    }

    pub async fn withdraw_merge(
        &self,
        tap: Tap<'_>,
        task: &str,
        artifact: &str,
        number: i64,
    ) -> Result<Tapped<()>> {
        let what = json(&("withdraw merge", task, artifact, number));
        let mut tx = self.write().await?;
        if let Some(before) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(before.into());
        }
        if !crate::confirmed_actions::latest(&mut tx, tap.space, artifact)
            .await?
            .is_some_and(|yes| yes.number == number && yes.task == task && yes.can_withdraw)
        {
            return Ok(Refusal::Outdated.into());
        }
        sqlx::query(
            "UPDATE merge_yes SET ended='withdrawn' WHERE space=? AND task=? AND artifact=?
             AND number=? AND ended IS NULL",
        )
        .bind(tap.space)
        .bind(task)
        .bind(artifact)
        .bind(number)
        .execute(&mut *tx)
        .await?;
        let project: String =
            sqlx::query_scalar("SELECT project FROM tasks WHERE space=? AND id=?")
                .bind(tap.space)
                .bind(task)
                .fetch_one(&mut *tx)
                .await?;
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}

/// A card that belongs to more than one sending cannot stand for any one of them by itself.
pub struct MergeSubject {
    pub title: Option<String>,
    pub task: String,
    pub project: String,
    pub sending: String,
    pub result: String,
    pub summary: String,
    pub number: i64,
}

pub enum MergeChoice {
    Ready(MergeSubject),
    Reviews {
        task: String,
        number: i64,
        steps: Vec<(String, String)>,
    },
}

impl Store {
    pub async fn merge_subject(&self, space: &str, artifact: &str) -> Result<Option<MergeChoice>> {
        let mut tx = self.0.begin().await?;
        let rows = sqlx::query(&format!(
            "SELECT s.id,s.task,p.project,s.number,r.id AS result,r.summary,n.title,
                p.id AS phase,p.line,p.name,p.parallel
             {OPEN_RESULT} AND s.artifact=?2 ORDER BY p.position"
        ))
        .bind(space)
        .bind(artifact)
        .fetch_all(&mut *tx)
        .await?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let sending: String = row.try_get("id")?;
        let task = row.try_get("task")?;
        let number = row.try_get("number")?;
        if finishing_results(
            &mut tx,
            space,
            row.try_get("line")?,
            row.try_get("phase")?,
            row.try_get("result")?,
        )
        .await?
        .is_none()
        {
            let mut steps = vec![];
            for step in &rows {
                if step.try_get::<&str, _>("id")? != sending
                    || !step.try_get::<bool, _>("parallel")?
                {
                    return Ok(None);
                }
                steps.push((step.try_get("phase")?, step.try_get("name")?));
            }
            return Ok(Some(MergeChoice::Reviews {
                task,
                number,
                steps,
            }));
        }
        if rows.len() != 1 {
            return Ok(None);
        }
        Ok(Some(MergeChoice::Ready(MergeSubject {
            title: row.try_get("title")?,
            task,
            project: row.try_get("project")?,
            number,
            sending,
            result: row.try_get("result")?,
            summary: row.try_get("summary")?,
        })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::ConnectOptions;

    #[tokio::test]
    async fn only_the_reviews_of_this_change_on_this_design_count() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("orchard.db");
        Store::open(&file).await?.close().await;
        let mut db = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(file)
            .foreign_keys(false)
            .connect()
            .await?;
        sqlx::raw_sql(
            "INSERT INTO lines(space,id,task,number) VALUES ('s','one','t',1), ('s','two','t',2), ('s','other','u',1);
             INSERT INTO phases(space,id,project,task,line,position,name,purpose,proof,read_only,skills,review) VALUES
                ('s','p1','project','t','one',1,'review','','',1,'[]',1),
                ('s','p2','project','t','two',2,'review','','',1,'[]',1),
                ('s','p3','project','u','other',1,'review','','',1,'[]',1);
             INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,review,outside)
             VALUES ('s','r1','p1',1,1,'same',1,'','[]','clear','[]');"
        ).execute(&mut db).await?;
        let (scope, clear, first) = proof(&mut db, "s", "one", "same", 1).await?;
        assert_eq!((scope, clear), (Scope::Inside, true));
        for (task, files, design) in [
            ("one", "same", 2),
            ("two", "same", 1),
            ("other", "same", 1),
            ("one", "other", 1),
        ] {
            let (scope, clear, key) = proof(&mut db, "s", task, files, design).await?;
            assert_eq!((scope, clear), (Scope::Unknown, false));
            assert_ne!(key, first);
        }
        sqlx::query(
            "INSERT INTO evidence(space,phase,save,claim,method,observed)
            VALUES ('s','p1',1,'claim','test','yes')",
        )
        .execute(&mut db)
        .await?;
        let updated = proof(&mut db, "s", "one", "same", 1).await?.2;
        assert_ne!(first, updated);
        for (outside, expected) in [
            (None, Scope::Unknown),
            (Some(r#"["another file"]"#), Scope::Outside),
        ] {
            sqlx::query("UPDATE results SET outside=? WHERE id='r1'")
                .bind(outside)
                .execute(&mut db)
                .await?;
            let (scope, _, key) = proof(&mut db, "s", "one", "same", 1).await?;
            assert_eq!(scope, expected);
            assert_ne!(updated, key);
        }
        sqlx::query("UPDATE results SET outside='[]',superseded=1 WHERE id='r1'")
            .execute(&mut db)
            .await?;
        assert!(!proof(&mut db, "s", "one", "same", 1).await?.1);
        Ok(())
    }

    async fn reviewed(dir: &std::path::Path) -> Result<(Store, SqliteConnection)> {
        let file = dir.join("orchard.db");
        let store = Store::open(&file).await?;
        let mut db = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(file)
            .foreign_keys(false)
            .connect()
            .await?;
        sqlx::raw_sql(
            r#"INSERT INTO projects(space,id,name,repo,git,base,checks)
                VALUES ('s','project','Project','','','main','[["test",["test"]]]');
             INSERT INTO tasks(space,id,project,title,outcome,workflow,snapshot)
                VALUES ('s','one','project','one','','','{}');
             INSERT INTO lines(space,id,task,number) VALUES ('s','l1','one',1);
             INSERT INTO phases(space,id,project,task,line,position,name,purpose,proof,read_only,skills,review)
                VALUES ('s','p1','project','one','l1',1,'review','','',1,'[]',1);
             INSERT INTO publications(space,task,number,revision,by) VALUES ('s','one',1,1,'owner');
             INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
                VALUES ('s','p1',1,'fenced',0,0);
             INSERT INTO saves(space,phase,number,generation,files,handled,note)
                VALUES ('s','p1',1,1,'same','','');
             INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,review,outside,
                 decision,decided_by,decided_at)
                VALUES ('s','r1','p1',1,1,'same',1,'','[]','clear','[]','accepted','owner','then');
             INSERT INTO checks(space,project,files,name,state,attempt)
                VALUES ('s','project','same','test','pass',1);
             INSERT INTO kind_yes(space,kind,digest,files,at,by)
                VALUES ('s','orchard/pull-request','','[]',1,'owner');
             INSERT INTO artifacts(space,id,kind,theirs,title,link,version,changed_at,read_at,data)
                VALUES ('s','a','orchard/pull-request','github.com/p','','https://github.com/a/b/pull/4','head',1,1,
                    '{"account":"one"}');
             UPDATE artifacts SET fields='{"state":"open","base":"main","draft":false,"in_queue":false,"auto_merge":false}';
             INSERT INTO artifact_links(space,id,artifact,task,role,wants,by,who,confirmed,at)
                VALUES ('s','l','a','one','change','[]','owner','owner',1,1);
             INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,files,
                author,title,text,credit,at,sent_by,commit_id,state,number,stood,request_there,artifact,verified,line)
                VALUES ('s','sending','one','r1','github','github.com','a/b',0,'main','branch','base','same',
                    '','','','',1,'owner','head','opened',4,'open','yes','a',1,'l1');"#
        ).execute(&mut db).await?;
        Ok((store, db))
    }

    fn target() -> MergeTarget {
        MergeTarget {
            head: "head".into(),
            base: "main".into(),
            tip: "tip".into(),
            from: "start".into(),
            difference: "change".into(),
            repository: "a/b".into(),
            number: 4,
            account: "one".into(),
            method: "squash".into(),
            queue: false,
        }
    }

    #[tokio::test]
    async fn a_confirmation_only_uses_the_steps_that_finished_its_change() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let (store, mut db) = reviewed(dir.path()).await?;
        sqlx::raw_sql(
            "INSERT INTO lines(space,id,task,number) VALUES ('s','l2','one',2);
             INSERT INTO phases(space,id,project,task,line,position,name,purpose,proof,read_only,skills,review) VALUES
                ('s','p2','project','one','l1',2,'repair','','',0,'[]',0),
                ('s','p3','project','one','l1',3,'later review','','',1,'[]',1),
                ('s','p4','project','one','l2',4,'other review','','',1,'[]',1);
             INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
                VALUES ('s','p2',1,'fenced',0,0);
             INSERT INTO saves(space,phase,number,generation,files,handled,note)
                VALUES ('s','p2',1,1,'same','','');
             INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,decision,decided_by,decided_at)
             VALUES ('s','r2','p2',1,1,'same',1,'','[]','accepted','owner','then'),
                    ('s','r4','p4',1,1,'same',1,'','[]','accepted','owner','then');
             UPDATE sendings SET result='r2';"
        ).execute(&mut db).await?;
        let kind = OfKind::default();
        let target = target();
        let at = ReviewAt {
            task: "one",
            artifact: "a",
            sending: "sending",
            result: "r2",
            target: &target,
            kind: &kind,
            places: &[],
        };
        assert!(store.merge_subject("s", "a").await?.is_none());
        assert!(store.merge_basis("s", at).await?.is_none());
        sqlx::query(
            "INSERT INTO left_out(space,id,task,result,publication,at,by)
             VALUES ('s','skip','one','r2',1,1,'owner')",
        )
        .execute(&mut db)
        .await?;
        let basis = store.merge_basis("s", at).await?.unwrap();
        assert!(basis.can_confirm(), "{basis:?}");
        assert_eq!(basis.results, ["r1", "r2"]);
        let tap = Tap::new("s", "owner", "yes");
        assert!(matches!(
            store
                .confirm_merge(tap, at, &basis.shown_with(&at, "[]"), async {
                    Some("[]".into())
                })
                .await?,
            Tapped::Done(_)
        ));
        sqlx::query("UPDATE results SET superseded=1 WHERE id='r4'")
            .execute(&mut db)
            .await?;
        assert!(store.confirmation_pending("s", "a").await?);
        sqlx::query("UPDATE results SET superseded=1 WHERE id='r1'")
            .execute(&mut db)
            .await?;
        assert_eq!(
            store
                .confirmation("s", "a")
                .await?
                .unwrap()
                .ended
                .as_deref(),
            Some("result")
        );
        sqlx::query("INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,
                review,outside,decision,decided_by,decided_at)
             VALUES ('s','other','p1',2,2,'before repair',1,'','[]','clear','[]','accepted','owner','then')")
            .execute(&mut db).await?;
        assert!(
            !store.merge_basis("s", at).await?.unwrap().can_confirm(),
            "the review was before the repair"
        );
        sqlx::query("UPDATE lines SET out_by=2 WHERE id='l1'")
            .execute(&mut db)
            .await?;
        assert!(store.merge_subject("s", "a").await?.is_none());
        assert!(store.merge_basis("s", at).await?.is_none());
        Ok(())
    }

    /// Check the confirmation itself. The separate send gate would hide
    /// a mistake here by also refusing a merge above an open change.
    #[tokio::test]
    async fn a_confirmation_checks_the_change_below_before_the_send_gate() -> Result<()> {
        use orchard_core::merging::confirmed::{Changed, Next, Progress, Step};
        let dir = tempfile::tempdir().unwrap();
        let (store, mut db) = reviewed(dir.path()).await?;
        sqlx::raw_sql(
            "UPDATE artifacts SET fields=json_set(fields, '$.merge', 'ready');
             INSERT INTO plans(space,task) VALUES ('s','one');
             INSERT INTO lines(space,id,task,number,title) VALUES ('s','l2','one',2,'Data');
             UPDATE lines SET stands_on='l2' WHERE id='l1';
             UPDATE sendings SET stands_on='below' WHERE id='sending';
             INSERT INTO phases(space,id,project,task,line,position,name,purpose,proof,read_only,skills,review)
                VALUES ('s','p2','project','one','l2',2,'review','','',1,'[]',1);
             INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,review,outside,
                 decision,decided_by,decided_at)
                VALUES ('s','r2','p2',1,1,'lower files',1,'','[]','clear','[]','accepted','owner','then');
             CREATE TEMP TABLE lower AS SELECT * FROM sendings;
             UPDATE lower SET id='lower',line='l2',result='r2',files='lower files',branch='lower',commit_id='below',
                stands_on=NULL,number=3,artifact=NULL;
             INSERT INTO sendings SELECT * FROM lower;",
        )
        .execute(&mut db)
        .await?;
        let kind = OfKind::default();
        let target = target();
        let at = ReviewAt {
            task: "one",
            artifact: "a",
            sending: "sending",
            result: "r1",
            target: &target,
            kind: &kind,
            places: &[],
        };
        let tap = |request| Tap::new("s", "owner", request);
        let before = store.merge_basis("s", at).await?.unwrap();
        assert_eq!(before.here.place, Place::OnOpen);
        let Tapped::Done(number) = store
            .confirm_merge(tap("first"), at, &before.shown_with(&at, "[]"), async {
                Some("[]".into())
            })
            .await?
        else {
            panic!("confirm before")
        };
        let first = store.confirmation("s", "a").await?.unwrap();
        assert_eq!(
            first.next(&mut db, "s", &at, Progress::Pending).await?,
            Next::Wait(orchard_core::merging::confirmed::Waiting::Merge(
                orchard_core::merging::Merging::OnOpen
            ))
        );

        sqlx::query("UPDATE sendings SET stood='merged',as_sent=0 WHERE id='lower'")
            .execute(&mut db)
            .await?;
        let after = store.merge_basis("s", at).await?.unwrap();
        assert_eq!(after.here.place, Place::OnAnother);
        assert_eq!(
            first.next(&mut db, "s", &at, Progress::Pending).await?,
            Next::AskAgain(Changed::Lower)
        );
        assert_eq!(
            store.withdraw_merge(tap("end"), "one", "a", number).await?,
            Tapped::Done(())
        );
        let fresh = store.merge_basis("s", at).await?.unwrap();
        let Tapped::Done(_) = store
            .confirm_merge(tap("second"), at, &fresh.shown_with(&at, "[]"), async {
                Some("[]".into())
            })
            .await?
        else {
            panic!("confirm after")
        };
        let second = store.confirmation("s", "a").await?.unwrap();
        assert_eq!(
            second.next(&mut db, "s", &at, Progress::Pending).await?,
            Next::Start(Step::Merge)
        );
        sqlx::query("UPDATE artifacts SET hold='yes'")
            .execute(&mut db)
            .await?;
        assert_eq!(
            second.next(&mut db, "s", &at, Progress::Pending).await?,
            Next::Wait(orchard_core::merging::confirmed::Waiting::Merge(
                orchard_core::merging::Merging::Held
            ))
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_confirmation_survives_a_new_tip_but_not_a_new_attempt_or_withdrawal() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let (store, mut db) = reviewed(dir.path()).await?;
        let kind = OfKind::default();
        let target = target();
        let at = |target| ReviewAt {
            task: "one",
            artifact: "a",
            sending: "sending",
            result: "r1",
            target,
            kind: &kind,
            places: &[],
        };
        let tap = |request| Tap::new("s", "owner", request);
        let first = store.merge_basis("s", at(&target)).await?.unwrap();
        assert!(first.accepted && first.checks == Checks::Passed && first.reviewed);
        let shown = first.shown_with(&at(&target), "[]");
        let mut moved = target.clone();
        moved.tip = "new".into();
        assert_eq!(shown, first.shown_with(&at(&moved), "[]"));
        let moved = MergeTarget {
            difference: "other".into(),
            ..moved.clone()
        };
        assert_ne!(shown, first.shown_with(&at(&moved), "[]"));
        sqlx::query("UPDATE checks SET attempt=2")
            .execute(&mut db)
            .await?;
        assert_eq!(
            store
                .confirm_merge(tap("stale"), at(&target), &shown, async {
                    Some("[]".to_owned())
                })
                .await?,
            Tapped::Refused(Refusal::Outdated)
        );
        let shown = store
            .merge_basis("s", at(&target))
            .await?
            .unwrap()
            .shown_with(&at(&target), "[]");
        let mut target = target.clone();
        target.tip = "new".into();
        let Tapped::Done(number) = store
            .confirm_merge(tap("yes"), at(&target), &shown, async {
                Some("[]".to_owned())
            })
            .await?
        else {
            panic!("not saved")
        };
        assert!(matches!(
            store
                .confirm_merge(tap("yes"), at(&target), &shown, async {
                    Some("[]".to_owned())
                })
                .await?,
            Tapped::Repeat(_)
        ));
        assert!(matches!(
            store
                .withdraw_merge(tap("withdraw"), "one", "a", number)
                .await?,
            Tapped::Done(())
        ));
        assert_eq!(
            store
                .confirm_merge(tap("again"), at(&target), &shown, async {
                    Some("[]".to_owned())
                })
                .await?,
            Tapped::Refused(Refusal::Outdated)
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_confirmation_never_switches_a_rule_on_or_off() -> Result<()> {
        for state in ["off", "waiting", "on", "changed"] {
            let dir = tempfile::tempdir().unwrap();
            let (store, mut db) = reviewed(dir.path()).await?;
            let kind = OfKind::default();
            let target = target();
            let at = || ReviewAt {
                task: "one",
                artifact: "a",
                sending: "sending",
                result: "r1",
                target: &target,
                kind: &kind,
                places: &[],
            };
            let tap = |request| Tap::new("s", "owner", request);
            sqlx::query("UPDATE artifacts SET was_draft=1")
                .execute(&mut db)
                .await?;
            if state != "off" {
                sqlx::query(
                    "INSERT INTO action_rules(space,project,number,kind,action,who,choice,says,digest,set_by,set_at)
                        VALUES ('s','project',1,'orchard/pull-request','merge','by_itself','{}','merge','','owner',1)"
                ).execute(&mut db).await?;
            }
            if state == "on" || state == "changed" {
                let yes = crate::DraftYes {
                    artifact: "a",
                    version: "head",
                    reading: 0,
                    again: 0,
                    names: &["Merge".into()],
                    tasks: &["one".into()],
                    kind: &kind,
                    places: &[],
                };
                drafted::keep_yes(&mut db, tap("rules"), yes, None, 1).await?;
            }
            let agreed = format!("SELECT {} FROM artifacts a WHERE a.id='a'", drafted::GIVEN);
            let before = sqlx::query_scalar::<_, bool>(&agreed)
                .fetch_one(&mut db)
                .await?;
            assert_eq!(before, matches!(state, "on" | "changed"));
            let shown = store
                .merge_basis("s", at())
                .await?
                .unwrap()
                .shown_with(&at(), "[]");
            if state == "changed" {
                sqlx::query("UPDATE action_rules SET ended_at=2, ended_by='owner'")
                    .execute(&mut db)
                    .await?;
                assert_eq!(
                    store
                        .confirm_merge(tap("changed"), at(), &shown, async {
                            Some("[]".to_owned())
                        })
                        .await?,
                    Tapped::Refused(Refusal::Outdated)
                );
                assert!(
                    !sqlx::query_scalar::<_, bool>(&agreed)
                        .fetch_one(&mut db)
                        .await?
                );
                continue;
            }
            let Tapped::Done(number) = store
                .confirm_merge(tap("yes"), at(), &shown, async { Some("[]".to_owned()) })
                .await?
            else {
                panic!("{state}")
            };
            assert_eq!(
                sqlx::query_scalar::<_, bool>(&agreed)
                    .fetch_one(&mut db)
                    .await?,
                before,
                "{state}"
            );
            assert_eq!(
                store
                    .withdraw_merge(tap("withdraw"), "one", "a", number)
                    .await?,
                Tapped::Done(())
            );
            assert_eq!(
                sqlx::query_scalar::<_, bool>(&agreed)
                    .fetch_one(&mut db)
                    .await?,
                before,
                "{state}"
            );
            assert!(store.merge_basis("s", at()).await?.unwrap().accepted);
        }
        Ok(())
    }

    #[tokio::test]
    async fn resume_lists_only_confirmed_steps_that_can_still_begin() -> Result<()> {
        use orchard_core::merging::confirmed::Step;
        for step in [Step::MakeReady, Step::Merge] {
            use orchard_core::resume::Forecast;
            for event in [
                "same",
                "hold",
                "source hold",
                "withdrawn",
                "failed checks",
                "new head",
                "waiting",
            ] {
                if event == "waiting" && step == Step::MakeReady {
                    continue;
                }
                let dir = tempfile::tempdir().unwrap();
                let (store, mut db) = reviewed(dir.path()).await?;
                let target = target();
                let artifact = crate::PauseArtifact {
                    id: "a".into(),
                    kind: OfKind::default(),
                    places: vec![],
                    flags: vec![],
                };
                sqlx::query("UPDATE artifacts SET fields=json_set(fields,'$.draft',json(?),'$.merge','ready')")
                    .bind(if step == Step::MakeReady {
                        "true"
                    } else {
                        "false"
                    })
                    .execute(&mut db)
                    .await?;
                let at = ReviewAt {
                    task: "one",
                    artifact: "a",
                    sending: "sending",
                    result: "r1",
                    target: &target,
                    kind: &artifact.kind,
                    places: &[],
                };
                let tap = |request| Tap::new("s", "owner", request);
                let shown = store
                    .merge_basis("s", at)
                    .await?
                    .unwrap()
                    .shown_with(&at, "[]");
                let Tapped::Done(number) = store
                    .confirm_merge(tap("yes"), at, &shown, async { Some("[]".into()) })
                    .await?
                else {
                    panic!("{step:?}")
                };
                sqlx::query(
                    "INSERT INTO pauses(space,project,at,by) VALUES ('s','project',1,'owner')",
                )
                .execute(&mut db)
                .await?;
                match event {
                    "waiting" => {
                        sqlx::query(
                            "UPDATE artifacts SET fields=json_set(fields,'$.merge','waiting')",
                        )
                        .execute(&mut db)
                        .await?;
                    }
                    "withdrawn" => assert_eq!(
                        store.withdraw_merge(tap("no"), "one", "a", number).await?,
                        Tapped::Done(())
                    ),
                    "hold" => {
                        assert!(matches!(
                            store.hold_merge(tap("hold"), "a").await?,
                            Tapped::Done(_)
                        ));
                    }
                    "source hold" => {
                        sqlx::query("UPDATE artifacts SET hold='yes'")
                            .execute(&mut db)
                            .await?;
                    }
                    "failed checks" => {
                        sqlx::query("UPDATE checks SET state='fail'")
                            .execute(&mut db)
                            .await?;
                    }
                    "new head" => {
                        sqlx::query("UPDATE artifacts SET version='other'")
                            .execute(&mut db)
                            .await?;
                    }
                    _ => {}
                }
                let page = store
                    .after_pause("s", "project", 1, std::slice::from_ref(&artifact), 5)
                    .await?;
                let words = crate::ActionWords {
                    title: "One change".into(),
                    changes: String::new(),
                    protects: String::new(),
                    risk: None,
                    acts_as: None,
                    seen_by_others: true,
                    can_be_undone: false,
                };
                let order = crate::ConfirmedStep {
                    number,
                    step,
                    at,
                    operation: "op",
                };
                assert_eq!(
                    store.go_on(tap("go"), "project", 1, &[]).await?,
                    Tapped::Done(())
                );
                let began = store
                    .begin_confirmed("s", &order, Some(&words), 5)
                    .await?
                    .is_some();
                assert_eq!(began, event == "same", "{step:?}: {event}");
                if event == "waiting" {
                    sqlx::query("UPDATE artifacts SET fields=json_set(fields,'$.merge','ready')")
                        .execute(&mut db)
                        .await?;
                    assert!(
                        store
                            .begin_confirmed("s", &order, Some(&words), 6)
                            .await?
                            .is_some()
                    );
                }
                let expected = match event {
                    "waiting" => Some((
                        "a".into(),
                        "one".into(),
                        step,
                        Forecast::When("GitHub allows the merge"),
                    )),
                    "source hold" => Some((
                        "a".into(),
                        "one".into(),
                        Step::Merge,
                        Forecast::When("the hold at the source is lifted"),
                    )),
                    _ => began.then(|| ("a".into(), "one".into(), step, Forecast::Now)),
                };
                assert_eq!(
                    page.confirmed,
                    Vec::from_iter(expected),
                    "{step:?}: {event}"
                );
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn one_confirmation_checks_the_same_work_at_both_permissions() -> Result<()> {
        use crate::ConfirmedStep;
        use orchard_core::merging::confirmed::{Progress, Step};
        for step in [Step::MakeReady, Step::Merge] {
            for event in [
                "same",
                "hold",
                "withdraw",
                "checks",
                "head",
                "base",
                "terms",
                "pause",
                "new tip",
                "ordinary tap",
                "moved",
                "another publication",
                "refusal",
            ] {
                let dir = tempfile::tempdir().unwrap();
                let (store, mut db) = reviewed(dir.path()).await?;
                let kind = OfKind::default();
                let target = target();
                let fields = serde_json::json!({"state":"open","base":"main","draft":step==Step::MakeReady,
                    "merge":"ready","auto_merge":false,"in_queue":false});
                sqlx::query("UPDATE artifacts SET fields=?")
                    .bind(fields.to_string())
                    .execute(&mut db)
                    .await?;
                let at = ReviewAt {
                    task: "one",
                    artifact: "a",
                    sending: "sending",
                    result: "r1",
                    kind: &kind,
                    target: &target,
                    places: &[],
                };
                let tap = |request| Tap::new("s", "owner", request);
                if event == "moved" {
                    sqlx::query("UPDATE artifacts SET place='now'")
                        .execute(&mut db)
                        .await?;
                }
                let needs_owner = async || {
                    let there = store.artifact("s", "a").await?.unwrap().artifact;
                    store
                        .needs_owner_merge("s", &there, &kind, &Default::default(), 5)
                        .await
                };
                if event == "same" && step == Step::Merge {
                    assert!(needs_owner().await?);
                }
                let shown = store
                    .merge_basis("s", at)
                    .await?
                    .unwrap()
                    .shown_with(&at, "[]");
                let Tapped::Done(number) = store
                    .confirm_merge(tap("yes"), at, &shown, async { Some("[]".to_owned()) })
                    .await?
                else {
                    panic!("{step:?} {event}")
                };
                if event == "same" && step == Step::Merge {
                    assert!(
                        !needs_owner().await?,
                        "the owner agreed to this merge already"
                    );
                }
                assert!(store.confirmation_pending("s", "a").await?);
                let words = crate::ActionWords {
                    title: "One change".into(),
                    changes: String::new(),
                    protects: String::new(),
                    risk: None,
                    acts_as: None,
                    seen_by_others: true,
                    can_be_undone: false,
                };
                let order = ConfirmedStep {
                    number,
                    step,
                    at,
                    operation: "op",
                };
                if event == "moved" {
                    let pending = store.confirmations_after_hold("s", "a").await?;
                    assert_eq!(pending.len(), 1);
                    assert_eq!(crate::place_rest(&pending[0]), None);
                    sqlx::query("UPDATE artifacts SET place_before='before'")
                        .execute(&mut db)
                        .await?;
                    assert!(store.confirmation_pending("s", "a").await?);
                    let pending = store.confirmations_after_hold("s", "a").await?;
                    assert_eq!(pending.len(), 1);
                    assert!(crate::place_rest(&pending[0]).is_some());
                    assert_eq!(pending[0].before.as_deref(), Some("before"));
                    assert!(
                        store
                            .begin_confirmed("s", &order, Some(&words), 5)
                            .await?
                            .is_none()
                    );
                    sqlx::query("UPDATE artifacts SET place_before=NULL")
                        .execute(&mut db)
                        .await?;
                }
                if event == "another publication" {
                    // A confirmation belongs to its result on its original design,
                    // even if the same change returns with identical files.
                    sqlx::query("INSERT INTO publications(space,task,number,revision,by) VALUES ('s','one',2,2,'owner')")
                        .execute(&mut db).await?;
                    assert!(store.merge_basis("s", at).await?.is_none());
                    assert!(
                        store
                            .begin_confirmed("s", &order, Some(&words), 5)
                            .await?
                            .is_none()
                    );
                    continue;
                }
                let id = store
                    .begin_confirmed("s", &order, Some(&words), 5)
                    .await?
                    .unwrap_or_else(|| panic!("could not begin {step:?} {event}"));
                assert!(
                    store
                        .begin_confirmed("s", &order, Some(&words), 5)
                        .await?
                        .is_none()
                );
                assert!(store.confirmation("s", "a").await?.unwrap().can_withdraw);
                if event == "refusal" {
                    sqlx::query(
                        "UPDATE artifact_actions SET merge_send=NULL,state='refused' WHERE id=?",
                    )
                    .bind(&id)
                    .execute(&mut db)
                    .await?;
                    assert!(
                        !store.confirmation_pending("s", "a").await?,
                        "failed {step:?}"
                    );
                    continue;
                }
                if event == "ordinary tap" {
                    assert!(
                        store
                            .may_still_merge("s", &id, "op", &kind, None)
                            .await?
                            .is_err(),
                        "{step:?}"
                    );
                    continue;
                }
                let mut changed = target.clone();
                let sql = match event {
                    "moved" => "UPDATE artifacts SET place_before='before'",
                    "hold" => "UPDATE artifacts SET hold='yes'",
                    "withdraw" => {
                        assert_eq!(
                            store
                                .withdraw_merge(tap("withdraw"), "one", "a", number)
                                .await?,
                            Tapped::Done(())
                        );
                        ""
                    }
                    "checks" => "UPDATE checks SET state='fail'",
                    "head" => "UPDATE artifacts SET version='other'",
                    "base" => "UPDATE artifacts SET fields=json_set(fields,'$.base','elsewhere')",
                    "terms" => {
                        changed.account = "other".into();
                        ""
                    }
                    "pause" => {
                        "INSERT INTO pauses(space,project,at,by) VALUES ('s','project',1,'owner')"
                    }
                    "new tip" => {
                        changed.tip = "next".into();
                        ""
                    }
                    _ => "",
                };
                if !sql.is_empty() {
                    sqlx::query(sql).execute(&mut db).await?;
                }
                let order = ConfirmedStep {
                    at: ReviewAt {
                        target: &changed,
                        ..at
                    },
                    ..order
                };
                let allowed = matches!(event, "same" | "new tip");
                assert_eq!(
                    store.send_confirmed("s", &id, &order).await?,
                    allowed,
                    "{step:?} {event}"
                );
                assert!(!store.send_confirmed("s", &id, &order).await?);
                if allowed {
                    assert_eq!(
                        store.confirmation("s", "a").await?.unwrap().can_withdraw,
                        step == Step::MakeReady
                    );
                    store.cut_off_actions("s", "Lost the answer.", 10).await?;
                    let recovered = store.confirmation("s", "a").await?.unwrap();
                    assert_eq!(recovered.progress, Progress::Unsure(step));
                    assert_eq!(recovered.can_withdraw, step == Step::MakeReady);
                    assert!(
                        store
                            .begin_confirmed("s", &order, Some(&words), 15)
                            .await?
                            .is_none()
                    );
                }
            }
        }
        Ok(())
    }
}
