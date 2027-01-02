// Decides: rights, start, data
//! A step that Orchard accepts by itself, because every check passed on exactly its commit and the owner
//! allowed that with “Approve and start”. See decision 012. Whatever speaks for asking them is looked at
//! in the step that stores the acceptance. It starts nothing. The next step starts by the same yes.

use orchard_core::{
    accept::{Seen, Step, checks_may_accept, doubts_of_checks},
    needs_person::Action,
    phase::Status,
    touched::Touched,
};
use sqlx::{Result, SqliteConnection};

use crate::{
    Store,
    beforehand::{Beforehand, read},
    board::{tell, tick},
    commands::Touches,
    lead_accepts::{Facts, Ran, UNREADABLE, kept, ran},
    needs_person::{About, held},
    request_checks,
    results::{Decided, Proposal},
    tries::goes_back,
    values::json,
};

/// A result whose checks have all ended, under a yes that lets them accept it. The Host says which files
/// changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToAccept {
    pub result: String,
    pub project: String,
    /// Where the work of the step began, or `None` if nobody knows.
    pub base: Option<String>,
    pub commit: String,
    /// The number of the owner's yes, see [`crate::StartsView`].
    pub beforehand: i64,
    pub checks: Vec<Ran>,
}

/// The newest result of this step, if the checks can accept it under this yes and Orchard did not look at
/// it yet. Its checks can still run, and a no can still go back to the agent first.
async fn waits_for_checks(
    tx: &mut SqliteConnection,
    space: &str,
    one: &Beforehand,
    phase: &str,
) -> Result<Option<(String, String)>> {
    let covers = one.begun.iter().any(|named| named.id == phase);
    if !one.checks_accept || one.ended.is_some() || !covers {
        return Ok(None);
    }
    type Row = (String, bool, bool, Option<String>);
    let found: Option<Row> = sqlx::query_as(
        "SELECT r.id, p.review, p.designs, (SELECT l.phase FROM phase_facts l WHERE l.space=f.space
            AND l.task=f.task AND l.line=f.line AND l.position>f.position ORDER BY l.position LIMIT 1)
        FROM phase_facts f JOIN phases p ON p.space=f.space AND p.id=f.phase
        JOIN results r ON r.space=f.space AND r.phase=f.phase AND r.generation=f.generation
            AND r.files=f.files AND r.publication=f.publication
        WHERE f.space=?1 AND f.phase=?2 AND f.open_question=0 AND r.decision IS NULL AND r.superseded=0
        AND NOT EXISTS (SELECT 1 FROM check_looks k WHERE k.space=r.space AND k.result=r.id)
        AND NOT EXISTS (SELECT 1 FROM reviews v WHERE v.space=f.space AND v.task=f.task)",
    )
    .bind(space)
    .bind(phase)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((result, is_review, designs, Some(next))) = found else {
        return Ok(None);
    };
    let step = Step {
        is_review,
        designs,
        next_follows: one.phases.iter().any(|named| named.id == next),
    };
    Ok(checks_may_accept(step).then_some((result, next)))
}

/// The yes that lets the checks accept this result now, or `None` if it is not its turn: a pause, a check
/// that still runs, or a failed one that goes back.
async fn is_due(
    tx: &mut SqliteConnection,
    space: &str,
    (task, phase, result): (&str, &str, &str),
    resuming: bool,
) -> Result<Option<Beforehand>> {
    let Some(one) = read(tx, space, Some(task)).await?.remove(task) else {
        return Ok(None);
    };
    if waits_for_checks(tx, space, &one, phase)
        .await?
        .is_none_or(|(id, _)| id != result)
    {
        return Ok(None);
    }
    let rests: bool = sqlx::query_scalar(
        "SELECT NOT ?4 AND EXISTS (SELECT 1 FROM held_tasks WHERE space=?1 AND task=?2)
        OR EXISTS (SELECT 1 FROM check_states WHERE space=?1 AND phase=?3
            AND counts=1 AND state IN ('waiting','running'))",
    )
    .bind(space)
    .bind(task)
    .bind(phase)
    .bind(resuming)
    .fetch_one(&mut *tx)
    .await?;
    let rests = rests
        || goes_back(tx, space, phase).await?
        || request_checks::holds(tx, space, task, phase).await?;
    Ok((!rests).then_some(one))
}

/// A change of commands can carry a new choice only for the steps of the same
/// outstanding approval. A result already handed to the owner stays theirs.
pub(crate) async fn choice(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    one: &Beforehand,
) -> Result<Vec<String>> {
    if one.ended.is_some() || one.phases.is_empty() || one.answers {
        return Ok(vec![]);
    }
    type Row = (String, bool, bool, bool, Option<String>);
    let steps: Vec<Row> = sqlx::query_as(
        "SELECT f.phase, p.review, p.designs, f.accepted OR f.left_out OR EXISTS (
            SELECT 1 FROM results r JOIN check_looks k ON k.space=r.space AND k.result=r.id
            WHERE r.space=f.space AND r.phase=f.phase AND r.generation=f.generation),
            lead(f.phase) OVER (PARTITION BY f.line ORDER BY f.position)
        FROM phase_facts f JOIN phases p ON p.space=f.space AND p.id=f.phase
        WHERE f.space=? AND f.task=? ORDER BY f.position",
    )
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await?;
    let covers = |phase: &str| one.phases.iter().any(|next| next.id == phase);
    let names = steps
        .iter()
        .filter(|(id, is_review, designs, over, next)| {
            !over
                && (covers(id) || one.begun.iter().any(|p| p.id == *id))
                && checks_may_accept(Step {
                    is_review: *is_review,
                    designs: *designs,
                    next_follows: next.as_deref().is_some_and(covers),
                })
        })
        .map(|step| step.0.clone());
    Ok(names.collect())
}

/// What lifting the pause can release before the next owner tap. The comparison of the
/// repository can still give it to the owner, so the page lists this as a possible start.
pub(crate) async fn after_acceptance(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    one: &Beforehand,
    phase: &str,
) -> Result<Option<String>> {
    let Some((result, next)) = waits_for_checks(tx, space, one, phase).await? else {
        return Ok(None);
    };
    if is_due(tx, space, (task, phase, &result), true)
        .await?
        .is_none()
    {
        return Ok(None);
    }
    let Some(found) = Proposal::read(tx, space, &result).await? else {
        return Ok(None);
    };
    if request_checks::of_result(tx, space, task, phase)
        .await?
        .doubt()
        .is_some()
    {
        return Ok(None);
    }
    let nothing = Touched::default();
    Ok(
        why_owner(tx, space, &found, &result, one.number, Some(&nothing))
            .await?
            .is_none()
            .then_some(next),
    )
}

impl Store {
    /// The same commands Orchard compares, for an owner who accepts before that comparison.
    pub async fn checks_on_result(
        &self,
        space: &str,
        phase: &str,
        commit: &str,
    ) -> Result<Vec<Ran>> {
        ran(&mut *self.0.begin().await?, space, phase, commit).await
    }

    /// The results that the checks may accept now, oldest first. Pass each to
    /// [`Store::accept_by_checks`], which looks at everything again.
    pub async fn results_for_checks(&self, space: &str) -> Result<Vec<ToAccept>> {
        let mut tx = self.0.begin().await?;
        type Row = (String, String, String, String, String, Option<String>);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT r.id, r.phase, f.task, r.files, f.project, f.started_from
            FROM beforehand b JOIN beforehand_phases s ON s.number=b.number
            JOIN results r ON r.space=s.space AND r.phase=s.phase AND r.decision IS NULL
                AND r.superseded=0
            JOIN phase_facts f ON f.space=r.space AND f.phase=r.phase
            WHERE b.space=? AND b.checks_accept=1 AND b.ended IS NULL
            AND b.number=(SELECT max(o.number) FROM beforehand o WHERE o.space=b.space
                AND o.task=b.task AND o.answers IS NULL)
            AND NOT EXISTS (SELECT 1 FROM drops x WHERE x.space=b.space AND x.task=b.task
                AND x.taken_up IS NULL)
            AND NOT EXISTS (SELECT 1 FROM check_looks k WHERE k.space=r.space AND k.result=r.id)
            ORDER BY r.rowid",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let mut all = vec![];
        for (result, phase, task, commit, project, base) in rows {
            let Some(one) = is_due(&mut tx, space, (&task, &phase, &result), false).await? else {
                continue;
            };
            all.push(ToAccept {
                checks: ran(&mut tx, space, &phase, &commit).await?,
                beforehand: one.number,
                result,
                project,
                base,
                commit,
            });
        }
        Ok(all)
    }

    /// Accept a result of [`Store::results_for_checks`], or give it to the owner with the reason. Either
    /// happens once for each result, so a yes that ended or a check that ran again is never made up for
    /// later. `touched` is about exactly its commit and its checks, or `None` if Orchard could not read
    /// the change. True if it was accepted.
    pub async fn accept_by_checks(
        &self,
        space: &str,
        new: &ToAccept,
        touched: Option<&Touched>,
    ) -> Result<bool> {
        let result = &*new.result;
        let mut tx = self.write().await?;
        if (Touches::Result(result).refused(&mut tx, space).await?).is_some() {
            return Ok(false);
        }
        let Some(found) = Proposal::read(&mut tx, space, result).await? else {
            return Ok(false);
        };
        if found.facts.is_for.project() != Some(&new.project)
            || new.base.is_some() && found.facts.started_from != new.base
        {
            return Ok(false);
        }
        let waits = found.facts.status == Status::Result && found.waits(&new.commit);
        let of = (found.task(), &*found.phase, result);
        let one = match waits {
            true => is_due(&mut tx, space, of, false).await?,
            false => None,
        };
        // Whatever is another one by now is looked at anew, with what it touches.
        let now = ran(&mut tx, space, &found.phase, &found.files).await?;
        if one.is_none_or(|one| one.number != new.beforehand) || now != new.checks {
            return Ok(false);
        }
        let of_request =
            request_checks::of_result(&mut tx, space, found.task(), &found.phase).await?;
        let because = match touched {
            None => Some(UNREADABLE.into()),
            Some(touched) => {
                let touched = new.base.as_ref().map(|_| touched);
                why_owner(&mut tx, space, &found, result, new.beforehand, touched).await?
            }
        };
        let all: Vec<_> = because.into_iter().chain(of_request.doubt()).collect();
        let because = (!all.is_empty()).then(|| all.join(" "));
        sqlx::query(
            "INSERT INTO check_looks(space,result,beforehand,touched,checks,owner_because)
            VALUES (?,?,?,?,?,?)",
        )
        .bind(space)
        .bind(result)
        .bind(new.beforehand)
        .bind(kept(touched.unwrap_or(&Touched::unknown())))
        .bind(json(&new.checks))
        .bind(&because)
        .execute(&mut *tx)
        .await?;
        let accepted = because.is_none();
        if accepted {
            let decided = Decided {
                verdict: "accepted",
                by: "orchard",
                note: "",
                despite_checks: false,
                only_accept: false,
                role: "checks",
                permission: "beforehand",
                setting: None,
                beforehand: Some(new.beforehand),
                generation: None,
                reason: "",
            };
            found.decide(&mut tx, space, result, &decided).await?;
            let (phase, title): (String, String) = sqlx::query_as(
                "SELECT p.name, coalesce(l.title, t.title) FROM phases p
                JOIN tasks t ON t.space=p.space AND t.id=p.task
                LEFT JOIN lines l ON l.space=p.space AND l.id=p.line
                WHERE p.space=? AND p.id=?",
            )
            .bind(space)
            .bind(&found.phase)
            .fetch_one(&mut *tx)
            .await?;
            // Nobody asks the owner about it, so they hear that it happened.
            let says = match of_request {
                orchard_core::request_checks::Stands::NotRun(names) => {
                    let why = orchard_core::request_checks::did_not_run(&names, true);
                    format!("Orchard accepted {phase} of “{title}”. {why}")
                }
                _ => format!("Every check passed, so Orchard accepted {phase} of “{title}”."),
            };
            let at = tick(&mut tx).await?;
            tell(&mut tx, space, &says, at, &[found.task().into()]).await?;
        }
        tx.commit().await?;
        Ok(accepted)
    }
}

/// Everything that speaks for the owner, as one text, or `None`.
async fn why_owner(
    tx: &mut SqliteConnection,
    space: &str,
    found: &Proposal,
    result: &str,
    yes: i64,
    touched: Option<&Touched>,
) -> Result<Option<String>> {
    if crate::review_requests::needs_acceptance(tx, space, &found.phase, found.generation).await? {
        return Ok(Some("Review the work changed for the pull request.".into()));
    }
    if crate::behind::needs_owner(tx, space, &found.phase).await? {
        return Ok(Some("Check who gets this change when it goes live.".into()));
    }
    // Whatever the yes allows and however good it is.
    if let Some(held) = held(tx, space, Action::Accept, About::Phase(&found.phase)).await? {
        return Ok(Some(held.says()));
    }
    let facts = Facts::read(tx, space, found, result).await?;
    let seen = Seen {
        // Compared above, and no Lead has a part in this.
        same_checks: true,
        same_account: true,
        ..facts.seen(touched)
    };
    let all = doubts_of_checks(&seen, owner_stepped_in(tx, space, &found.phase, yes).await?);
    let words: Vec<_> = all.iter().map(|doubt| doubt.words()).collect();
    Ok((!words.is_empty()).then(|| words.join(" ")))
}

/// Whether the owner opened the step or one before it again since it began under this yes, sent a result of
/// it back or wrote about one. No check knows what they wanted then.
async fn owner_stepped_in(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    yes: i64,
) -> Result<bool> {
    // An earlier step that is opened again undoes this one, whether it had a result or not. A result
    // that nobody decided is superseded by words of the owner or by a try, and a try is counted.
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM beforehand_phases s JOIN phases p ON p.space=s.space AND p.id=s.phase
            WHERE s.space=? AND s.phase=? AND s.number=? AND (p.redo_after>s.follows
            OR EXISTS (SELECT 1 FROM results r WHERE r.space=s.space AND r.phase=s.phase
                AND r.generation>s.follows
                AND (r.decision='sent_back' OR r.superseded=1 AND NOT EXISTS (SELECT 1 FROM went_on g
                    WHERE g.space=r.space AND g.phase=r.phase AND g.generation=r.generation+1)))))",
    )
    .bind(space)
    .bind(phase)
    .bind(yes)
    .fetch_one(tx)
    .await
}

/// For the page of a task: whether Orchard looks at the result of this step before the owner has to.
pub(crate) async fn looks_first(
    tx: &mut SqliteConnection,
    space: &str,
    one: Option<&Beforehand>,
    phase: &str,
    status: Status,
) -> Result<bool> {
    Ok(match one {
        Some(one) if status == Status::Result => {
            waits_for_checks(tx, space, one, phase).await?.is_some()
        }
        _ => false,
    })
}
