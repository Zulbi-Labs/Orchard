// Decides: data, rights, start
//! A confirmation can survive a wait, but never a second send. Its receipts
//! are ordinary artifact actions, so recovery asks the same program what it did.

use orchard_core::{
    artifact::{Value, Values},
    merging::Place,
    merging::confirmed::{Changed, Next, Progress, Reading, Repository, Reviewed, Step, Waiting},
};
use sqlx::{Result, Row, SqliteConnection};

use super::{MergeTarget, ReviewAt};
use crate::{
    Store,
    action_rules::finish_attempt,
    artifact_actions::ActionWords,
    holds::{self, MergeBy, SAME, Start, Stop},
    requests_outside::{self, Bound},
    values::from_json,
};

#[derive(Debug, Clone)]
pub struct Confirmation {
    pub number: i64,
    pub task: String,
    pub artifact: String,
    pub sending: String,
    pub result: String,
    pub target: MergeTarget,
    pub progress: Progress,
    pub can_withdraw: bool,
    pub ready_action: Option<String>,
    pub merge_action: Option<String>,
    pub ended: Option<String>,
    warning: Option<(Place, String)>,
    design: String,
    evidence: String,
    terms: String,
    who: String,
}

pub(crate) async fn latest(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Option<Confirmation>> {
    let row = sqlx::query(
        "SELECT y.*,y.comparison->>'another' AS another,y.comparison->>'unread' AS unread,
            r.state AS ready_state,r.merge_send AS ready_send,
            m.state AS merge_state,m.merge_send AS sent
        FROM merge_yes y
        LEFT JOIN artifact_actions r ON r.space=y.space AND r.id=y.ready_action
        LEFT JOIN artifact_actions m ON m.space=y.space AND m.id=y.merge_action
        WHERE y.space=? AND y.artifact=? ORDER BY y.number DESC LIMIT 1",
    )
    .bind(space)
    .bind(artifact)
    .fetch_optional(tx)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let another: Option<String> = row.try_get("another")?;
    let unread: Option<String> = row.try_get("unread")?;
    let ended: Option<String> = row.try_get("ended")?;
    let sent: Option<&str> = row.try_get("sent")?;
    let merge_state: Option<&str> = row.try_get("merge_state")?;
    let progress = if ended.is_some() {
        Progress::Ended
    } else {
        let receipt = |step, state: Option<&str>, sent: Option<&str>| match (state, sent) {
            (None, _) | (_, Some("stopped")) => None,
            (Some("running"), _) => Some(Progress::Running(step)),
            (Some("unsure"), _) => Some(Progress::Unsure(step)),
            (Some("did"), _) if step == Step::MakeReady => Some(Progress::MadeReady),
            (Some("did" | "asked"), _) => Some(Progress::InQueue),
            _ => Some(Progress::Ended),
        };
        receipt(Step::Merge, merge_state, sent)
            .or(receipt(
                Step::MakeReady,
                row.try_get("ready_state")?,
                row.try_get("ready_send")?,
            ))
            .unwrap_or(Progress::Pending)
    };
    Ok(Some(Confirmation {
        number: row.try_get("number")?,
        task: row.try_get("task")?,
        artifact: row.try_get("artifact")?,
        sending: row.try_get("sending")?,
        result: row.try_get("result")?,
        warning: another
            .map(|title| (Place::OnAnother, title))
            .or_else(|| unread.map(|title| (Place::Unread, title))),
        design: row.try_get::<i64, _>("design")?.to_string(),
        target: from_json(row.try_get("comparison")?)?,
        evidence: row.try_get("evidence")?,
        terms: row.try_get("terms")?,
        who: row.try_get("who")?,
        ready_action: row.try_get("ready_action")?,
        merge_action: row.try_get("merge_action")?,
        progress,
        // Reserving the action does not spend the owner's permission. Once
        // sent, only a definite refusal can rule out a merge still on its way.
        can_withdraw: ended.is_none()
            && (sent != Some("sent") || matches!(merge_state, Some("refused" | "did_not"))),
        ended,
    }))
}

pub(crate) async fn unlink(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    artifact: &str,
) -> Result<()> {
    let action: Option<Option<String>> = sqlx::query_scalar(
        "UPDATE merge_yes SET ended='unlinked'
        WHERE space=? AND task=? AND artifact=? AND ended IS NULL
        RETURNING coalesce(merge_action,ready_action)",
    )
    .bind(space)
    .bind(task)
    .bind(artifact)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(Some(id)) = action {
        holds::stop_waiting(
            tx,
            space,
            Stop::One(&id, "The change was unlinked before sending."),
        )
        .await?;
    }
    Ok(())
}

impl Store {
    /// A receipt stays with the original task even if it no longer follows this change.
    pub async fn unlinked_merges(&self, space: &str, task: &str) -> Result<Vec<String>> {
        let rows = sqlx::query(
            "SELECT y.comparison->>'number' AS pr, m.merge_send AS sent, m.state AS receipt,
                q.state AS outcome, r.merge_send AS ready_sent, r.state AS ready
            FROM merge_yes y
            LEFT JOIN artifact_actions m ON m.space=y.space AND m.id=y.merge_action
            LEFT JOIN action_requests q ON q.space=y.space AND q.action=y.merge_action
            LEFT JOIN artifact_actions r ON r.space=y.space AND r.id=y.ready_action
            WHERE y.space=? AND y.task=? AND y.ended='unlinked' ORDER BY y.number DESC",
        )
        .bind(space)
        .bind(task)
        .fetch_all(&self.0)
        .await?;
        rows.iter()
            .map(|row| {
                let number: i64 = row.try_get("pr")?;
                let state: Option<&str> = row.try_get("receipt")?;
                let outcome: Option<&str> = row.try_get("outcome")?;
                let sent: Option<&str> = row.try_get("sent")?;
                let ready: Option<&str> = row.try_get("ready")?;
                let ready_sent: Option<&str> = row.try_get("ready_sent")?;
                let result = match (sent, state, outcome) {
                    (Some("sent"), Some("did"), _) | (Some("sent"), _, Some("happened")) => {
                        "merged."
                    }
                    (Some("sent"), Some("refused" | "did_not"), _)
                    | (Some("sent"), _, Some("failed")) => "did not merge.",
                    (Some("sent"), _, _) => "was sent for merge. The outcome is not known yet.",
                    _ if ready_sent == Some("sent") && ready == Some("did") => {
                        "was made ready. Unlinking stopped the merge."
                    }
                    _ if ready_sent == Some("sent")
                        && matches!(ready, Some("running" | "unsure" | "asked")) =>
                    {
                        "may have been made ready. Unlinking stopped the merge."
                    }
                    _ => "was unlinked. Orchard stopped the merge before sending it.",
                };
                Ok(format!("Pull request #{number} {result}"))
            })
            .collect()
    }
}

impl MergeTarget {
    pub fn input(&self, step: Step) -> Values {
        match step {
            Step::MakeReady => Values::new(),
            Step::Merge => Values::from([
                ("method".into(), Value::Text(self.method.clone())),
                ("base".into(), Value::Text(self.base.clone())),
            ]),
        }
    }
}

fn repository(now: &Values, base: &str) -> Option<Repository> {
    let text = |name: &str| match now.get(name) {
        Some(Value::Text(s)) => Some(s.as_str()),
        _ => None,
    };
    let flag = |name: &str| match now.get(name) {
        Some(Value::YesNo(b)) => Some(*b),
        _ => None,
    };
    Some(match text("state")? {
        "merged" => Repository::Merged,
        "closed" => Repository::Closed,
        "open" if text("base")? == base => {
            if flag("in_queue")? || flag("auto_merge")? {
                Repository::Queued
            } else if flag("draft")? {
                Repository::Draft
            } else if text("merge")? == "ready" {
                Repository::Ready
            } else {
                Repository::Waiting
            }
        }
        _ => return None,
    })
}

impl Confirmation {
    pub fn merging(
        &self,
        basis: &crate::MergeBasis,
        kind: &crate::OfKind,
        fields: &Values,
    ) -> orchard_core::merging::Merging {
        basis.checks.merging(
            kind.merge.as_ref(),
            fields,
            basis.here,
            &basis.below,
            self.expected().warning,
        )
    }

    pub(super) fn expected(&self) -> Reviewed<'_> {
        Reviewed {
            task: &self.task,
            change: &self.artifact,
            publication: &self.sending,
            repository: &self.target.repository,
            number: self.target.number,
            head: &self.target.head,
            base: &self.target.base,
            difference: &self.target.difference,
            warning: self
                .warning
                .as_ref()
                .map(|(place, title)| (*place, title.as_str())),
            result: &self.result,
            design: &self.design,
            evidence: &self.evidence,
            terms: &self.terms,
        }
    }

    pub(super) async fn next(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
        at: &ReviewAt<'_>,
        progress: Progress,
    ) -> Result<Next> {
        if crate::artifacts::place_rest_in(tx, space, at.artifact)
            .await?
            .is_some()
        {
            return Ok(Next::Wait(Waiting::Reading));
        }
        let Some(basis) = at.read(tx, space).await? else {
            return Ok(Next::Wait(Waiting::Evidence));
        };
        let design = basis.design.to_string();
        let reviewed = Reviewed {
            task: at.task,
            change: at.artifact,
            publication: at.sending,
            repository: &at.target.repository,
            number: at.target.number,
            head: &at.target.head,
            base: &at.target.base,
            difference: &at.target.difference,
            warning: basis.warning(),
            result: at.result,
            design: &design,
            evidence: &basis.evidence,
            terms: &basis.terms,
        };
        if !basis.accepted || !basis.checks.can_confirm() || !basis.reviewed {
            return Ok(Next::AskAgain(Changed::Evidence));
        }
        let now = holds::says_now(tx, space, at.artifact).await?;
        let Some(repository) = repository(&now, &at.target.base) else {
            return Ok(Next::Wait(Waiting::Reading));
        };
        let kind = ("orchard/pull-request", at.kind);
        let input = at.target.input(Step::Merge);
        if !holds::merges(kind, "merge", &input) {
            return Ok(Next::Wait(Waiting::Kind));
        }
        let merging = self.merging(&basis, at.kind, &now);
        let next = self.expected().next(
            progress,
            Some(Reading {
                reviewed,
                repository,
                merging,
                scope: basis.scope,
            }),
        );
        if matches!(next, Next::Start(_)) && basis.paused {
            return Ok(Next::Wait(Waiting::Paused));
        }
        Ok(next)
    }
}

/// One attempt under the numbered decision. The Host reuses these exact
/// facts when the program has finished its own last reading.
pub struct ConfirmedStep<'a> {
    pub number: i64,
    pub step: Step,
    pub at: ReviewAt<'a>,
    pub operation: &'a str,
}

impl Store {
    pub async fn confirmation_pending(&self, space: &str, artifact: &str) -> Result<bool> {
        Ok(!self
            .confirmations_after_hold(space, artifact)
            .await?
            .is_empty())
    }

    /// Each pending confirmation at the same address, including ones waiting for a return.
    pub async fn confirmations_after_hold(
        &self,
        space: &str,
        artifact: &str,
    ) -> Result<Vec<orchard_core::effective::Where>> {
        let mut tx = self.0.begin().await?;
        let cards: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT artifact FROM merge_yes WHERE space=?1 AND artifact IN {SAME} AND ended IS NULL"
        ))
        .bind(space)
        .bind(artifact)
        .fetch_all(&mut *tx)
        .await?;
        let mut at = Vec::new();
        for card in cards {
            if let Some(yes) = latest(&mut tx, space, &card).await?
                && yes.can_withdraw
                && yes.progress != Progress::Ended
            {
                at.push(crate::artifacts::place_in(&mut tx, space, &card).await?);
            }
        }
        Ok(at)
    }

    pub async fn confirmation(&self, space: &str, artifact: &str) -> Result<Option<Confirmation>> {
        latest(&mut *self.0.begin().await?, space, artifact).await
    }

    /// A source restriction can prevent sending without preventing a
    /// comparison. In that case pass no words and only retire a stale yes.
    pub async fn begin_confirmed(
        &self,
        space: &str,
        order: &ConfirmedStep<'_>,
        words: Option<&ActionWords>,
        now: i64,
    ) -> Result<Option<String>> {
        let at = &order.at;
        let mut tx = self.write().await?;
        let Some(yes) = latest(&mut tx, space, at.artifact).await? else {
            return Ok(None);
        };
        if yes.number != order.number
            || !matches!(yes.progress, Progress::Pending | Progress::MadeReady)
            || yes.task != at.task
            || yes.sending != at.sending
        {
            return Ok(None);
        }
        let step = match yes.next(&mut tx, space, at, yes.progress).await? {
            Next::Start(step) if step == order.step => step,
            next @ (Next::AskAgain(_) | Next::End) => {
                end(&mut tx, space, order.number, next).await?;
                tx.commit().await?;
                return Ok(None);
            }
            _ => return Ok(None),
        };
        let Some(words) = words else { return Ok(None) };
        let busy: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS(SELECT 1 FROM open_actions
            WHERE space=?1 AND artifact IN {SAME} AND state IN ('running','asked','unsure'))"
        ))
        .bind(space)
        .bind(at.artifact)
        .fetch_one(&mut *tx)
        .await?;
        if busy {
            return Ok(None);
        }
        let (action, column) = match step {
            Step::MakeReady => ("make_ready", "ready_action"),
            Step::Merge => ("merge", "merge_action"),
        };
        let outcome = at.kind.later(action);
        if let Some(outcome) = outcome
            && requests_outside::held(&mut tx, space, at.artifact, outcome)
                .await?
                .is_some()
        {
            return Ok(None);
        }
        let start = Start {
            space,
            artifact: at.artifact,
            kind: ("orchard/pull-request", at.kind),
            version: &at.target.head,
            action,
            input: &at.target.input(step),
            runs: Some(action),
            words,
            operation: order.operation,
            owner: &yes.who,
            proposal: None,
            again_of: None,
            rule: None,
        };
        let Ok(id) = start.begin(&mut tx, MergeBy::Confirmed, now).await? else {
            return Ok(None);
        };
        if let Some(outcome) = outcome {
            // Follow an asynchronous result, without granting a rule any retries.
            let bound = Bound::to(&mut tx, (space, at.artifact, action), at.kind, None).await?;
            requests_outside::begin(&mut tx, space, &id, outcome, &bound, true).await?;
        }
        sqlx::query(&format!(
            "UPDATE merge_yes SET {column}=? WHERE space=? AND number=?"
        ))
        .bind(&id)
        .bind(space)
        .bind(order.number)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(id))
    }

    pub async fn send_confirmed(
        &self,
        space: &str,
        id: &str,
        order: &ConfirmedStep<'_>,
    ) -> Result<bool> {
        self.before_request(async |tx| permit(tx, space, id, order).await)
            .await
    }
}

async fn permit(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    order: &ConfirmedStep<'_>,
) -> Result<bool> {
    let at = &order.at;
    let Some(yes) = latest(tx, space, at.artifact).await? else {
        return Ok(false);
    };
    let (action, receipt) = match order.step {
        Step::MakeReady => ("make_ready", &yes.ready_action),
        Step::Merge => ("merge", &yes.merge_action),
    };
    if order.number != yes.number || receipt.as_deref() != Some(id) {
        return Ok(false);
    }
    let same: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM artifact_actions
                WHERE space=? AND id=? AND operation=? AND state='running' AND merge_send='waiting'
                AND action=? AND artifact=? AND version=? AND digest=? AND input=?)",
    )
    .bind(space)
    .bind(id)
    .bind(order.operation)
    .bind(action)
    .bind(at.artifact)
    .bind(&at.target.head)
    .bind(&at.kind.digest)
    .bind(crate::artifacts::values_json(&at.target.input(order.step)))
    .fetch_one(&mut *tx)
    .await?;
    if !same {
        return Ok(false);
    }
    let next = if yes.progress == Progress::Running(order.step) {
        yes.next(tx, space, at, Progress::Pending).await?
    } else {
        Next::End
    };
    if next == Next::Start(order.step)
        && holds::merge_gate(
            tx,
            (space, at.artifact),
            ("orchard/pull-request", at.kind),
            (action, &at.target.input(order.step)),
            MergeBy::Confirmed,
        )
        .await?
        .is_none()
    {
        return finish_attempt(tx, space, id, true).await;
    }
    holds::stop_waiting(
        tx,
        space,
        Stop::One(id, "The confirmation no longer allows this action."),
    )
    .await?;
    end(tx, space, order.number, next).await?;
    Ok(false)
}

async fn end(tx: &mut SqliteConnection, space: &str, number: i64, next: Next) -> Result<()> {
    let reason = match next {
        Next::AskAgain(Changed::Result) => "result",
        Next::AskAgain(Changed::Lower) => "lower",
        Next::AskAgain(Changed::Difference) => "difference",
        Next::AskAgain(_) | Next::End => "changed",
        _ => return Ok(()),
    };
    sqlx::query("UPDATE merge_yes SET ended=? WHERE space=? AND number=? AND ended IS NULL")
        .bind(reason)
        .bind(space)
        .bind(number)
        .execute(tx)
        .await?;
    Ok(())
}
