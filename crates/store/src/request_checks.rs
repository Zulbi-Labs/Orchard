// Decides: rights, start, data
//! What Orchard keeps about the checks of a pull request, for each commit that it sent there. They count
//! beside the project's own ones if the owner's yes says so. See [`orchard_core::request_checks`] and
//! decision 012.

use orchard_core::{
    artifact::Look,
    request_checks::{LONGEST, MOST_AT_ONCE, QUIET, Said, Stands, Why, stands},
    tries::{Check, Failed},
};
use sqlx::{Result, SqliteConnection};

use crate::{
    OfKind, Store,
    beforehand::{Beforehand, read},
    board::{tell, tick},
    draft_rights,
    sendings::{SendingState, SendingView, sending},
    values::{from_json, json},
    wishes::{kept_for_owner, needs},
};

/// How they stand for the commit of a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OfStep {
    pub place_rest: Option<&'static str>,
    pub stands: Stands,
    pub confirming: bool,
    /// What those that failed said, by name. `None` while Orchard still asks for it.
    why: Option<Vec<(String, String)>>,
    /// The commit, once it is there.
    there: Option<String>,
}

impl OfStep {
    fn only(stands: Stands) -> Self {
        Self {
            place_rest: None,
            stands,
            confirming: false,
            why: None,
            there: None,
        }
    }

    /// Whether something about them can still come. What failed waits for its words.
    fn is_open(&self) -> bool {
        self.stands == Stands::Waits
            || matches!(self.stands, Stands::Failed(_)) && self.why.is_none()
    }

    /// For the tries: puts them beside the project's own checks. If one of those said no already, only
    /// another no is worth waiting for.
    pub fn beside(&self, all: &mut Vec<Check>) {
        let failed = all.iter().any(|check| matches!(check, Check::Failed(_)));
        if !failed || matches!(self.stands, Stands::Failed(_)) {
            all.extend(self.as_checks());
        }
    }

    /// Whatever only the owner can judge has no answer.
    fn as_checks(&self) -> Vec<Check> {
        match (&self.stands, &self.why) {
            (Stands::NotThere | Stands::Passed | Stands::NotRun(_), _) => vec![],
            // What they said goes to the agent, and Orchard still asks for it.
            (Stands::Waits, _) | (Stands::Failed(_), None) => vec![Check::Open],
            (Stands::Asks(_), _) => vec![Check::NoAnswer],
            (Stands::Failed(names), Some(why)) => {
                let one = |name: &str| {
                    let says = why.iter().find(|(of, _)| of == name);
                    Check::Failed(Failed {
                        // A check of the project can have the same name.
                        name: format!("{name} of the pull request"),
                        attempt: 0,
                        output: says.map(|(_, says)| says.clone()).unwrap_or_default(),
                    })
                };
                names.split("; ").map(one).collect()
            }
        }
    }
}

fn kept(said: &Said) -> (&'static str, &str) {
    match said {
        Said::Unknown => ("unknown", ""),
        Said::Running => ("running", ""),
        Said::Failed(names) => ("failed", names),
        Said::Stopped(names) => ("stopped", names),
        Said::NotRun(names) => ("not_run", names),
        Said::Passed => ("passed", ""),
    }
}

/// `None` if the artifact type says nothing about checks at all.
fn named(said: &str, names: String) -> Option<Said> {
    Some(match said {
        "nothing" => return None,
        "running" => Said::Running,
        "failed" => Said::Failed(names),
        "stopped" => Said::Stopped(names),
        "not_run" => Said::NotRun(names),
        "passed" => Said::Passed,
        _ => Said::Unknown,
    })
}

/// One reading, in the transaction that keeps it. Only a commit that Orchard sent matters here.
pub(crate) async fn read_on(
    tx: &mut SqliteConnection,
    (space, artifact): (&str, &str),
    kind: &OfKind,
    look: &Look,
    now: i64,
    (interrupted, before): (bool, &str),
) -> Result<()> {
    let said = (kind.checks.as_ref()).map(|checks| checks.said(&look.reading.fields));
    // The same skipped names can hide another job appearing or running again. Only the
    // list of checks matters here, not an unrelated change such as a comment.
    let changed = if let (Some(Said::NotRun(_)), Some(checks)) = (&said, &kind.checks) {
        let list = |data: &str| {
            serde_json::from_str::<serde_json::Value>(data)
                .ok()
                .and_then(|mut data| data.get_mut(&checks.field).map(serde_json::Value::take))
        };
        interrupted || list(before) != list(&look.data)
    } else {
        false
    };
    let why = (look.why_failed.as_ref()).filter(|_| matches!(said, Some(Said::Failed(_))));
    let why = why.map(|all| {
        let all = all.iter().map(|one| (&one.name, &one.says));
        json(&all.collect::<Vec<_>>())
    });
    let (said, names) = said.as_ref().map_or(("nothing", ""), kept);
    sqlx::query(
        "INSERT INTO request_checks(space,artifact,version,said,names,since,read_at,why)
        SELECT ?1,?2,?3,?4,?5,?6,?6,?7
        WHERE EXISTS (SELECT 1 FROM sendings WHERE space=?1 AND commit_id=?3)
        ON CONFLICT DO UPDATE SET read_at=?6, since=iif(said=?4 AND names=?5 AND NOT ?8, since, ?6),
            why=iif(said=?4 AND names=?5, coalesce(why, ?7), ?7), said=?4, names=?5",
    )
    .bind(space)
    .bind(artifact)
    .bind(&look.reading.version)
    .bind(said)
    .bind(names)
    .bind(now)
    .bind(why)
    .bind(changed)
    .execute(&mut *tx)
    .await?;
    if let Some(ended) = kind
        .checks
        .as_ref()
        .and_then(|checks| checks.after_acceptance(&look.reading.fields))
    {
        let tasks: Vec<(String,String)> = sqlx::query_as(
            "SELECT task,line FROM sendings WHERE space=? AND artifact=? AND commit_id=? AND later IS NULL AND line IS NOT NULL"
        ).bind(space).bind(artifact).bind(&look.reading.version).fetch_all(&mut *tx).await?;
        for (task, line) in tasks {
            if let Some(one) = read(tx, space, Some(&task)).await?.remove(&task)
                && let Some((phase, name)) = previous(tx, space, &one, &line).await?
            {
                let of = of_step(tx, space, &one, &phase).await?;
                if of.there.as_ref() == Some(&look.reading.version) {
                    stop(tx, space, &task, &one, (&line, &name), &ended).await?;
                }
            }
        }
    }
    Ok(())
}

/// Only the next unstarted step under the same yes can be held. A manual acceptance,
/// a new yes or a worker already started settles the question.
async fn previous(
    tx: &mut SqliteConnection,
    space: &str,
    one: &Beforehand,
    line: &str,
) -> Result<Option<(String, String)>> {
    let here = |p: &crate::beforehand::Named| p.line.as_deref() == Some(line);
    if !one.request_checks || one.ended.is_some() || !one.phases.iter().any(here) {
        return Ok(None);
    }
    // A Lead decides under a project setting, so that decision has no beforehand
    // number. The last worker must still have begun under this very approval.
    let Some(last) = one.begun.iter().rfind(|p| here(p)) else {
        return Ok(None);
    };
    sqlx::query_as(
        "SELECT p.id, p.name FROM phases p
        JOIN phase_facts f ON f.space=p.space AND f.phase=p.id
        JOIN results r ON r.space=p.space AND r.phase=p.id AND r.generation=f.generation
        JOIN result_decisions d ON d.space=r.space AND d.result=r.id
        WHERE p.space=? AND p.id=? AND r.decision='accepted' AND r.superseded=0
            AND (d.role='lead' OR d.role='checks' AND d.beforehand=?)",
    )
    .bind(space)
    .bind(&last.id)
    .bind(one.number)
    .fetch_optional(tx)
    .await
}

pub(crate) async fn holds_next(
    tx: &mut SqliteConnection,
    space: &str,
    one: &Beforehand,
    line: &str,
) -> Result<bool> {
    let Some((phase, _)) = previous(tx, space, one, line).await? else {
        return Ok(false);
    };
    let of = of_step(tx, space, one, &phase).await?;
    Ok(matches!(
        of.stands,
        Stands::Waits | Stands::Failed(_) | Stands::Asks(_)
    ))
}

async fn stop(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    one: &Beforehand,
    (line, step): (&str, &str),
    stands: &Stands,
) -> Result<bool> {
    let reason = match stands {
        Stands::Failed(names) => format!("{names} failed after {step} was accepted."),
        Stands::Asks(Why::Stopped(names)) => format!("{names} stopped after {step} was accepted."),
        Stands::Asks(why) => why.words(),
        _ => return Ok(false),
    };
    let title: Option<String> =
        sqlx::query_scalar("SELECT title FROM lines WHERE space=? AND id=?")
            .bind(space)
            .bind(line)
            .fetch_one(&mut *tx)
            .await?;
    let reason = match title {
        Some(title) => format!("“{title}” · {reason}"),
        None => reason,
    };
    let others = one
        .phases
        .iter()
        .chain(&one.begun)
        .any(|p| p.line.as_deref() != Some(line));
    let changed = if others {
        sqlx::query("UPDATE beforehand_phases SET request_stop=?1, rested=0 WHERE number=?2
            AND request_stop IS NULL AND phase IN (SELECT id FROM phases WHERE space=?3 AND line=?4)")
            .bind(&reason).bind(one.number).bind(space).bind(line).execute(&mut *tx).await?
    } else {
        sqlx::query("UPDATE beforehand SET ended='taken_back', request_stop=? WHERE number=? AND ended IS NULL")
            .bind(&reason).bind(one.number).execute(&mut *tx).await?
    };
    if changed.rows_affected() > 0 {
        let at = tick(tx).await?;
        tell(tx, space, &reason, at, &[task.into()]).await?;
    }
    Ok(true)
}

/// How they stand for the newest result of this step, by what `one` says. A step before the last one that
/// changes files has nothing to do with them. A yes that ended waits for nothing any more, and what they
/// said against the work still counts.
pub(crate) async fn of_step(
    tx: &mut SqliteConnection,
    space: &str,
    one: &Beforehand,
    phase: &str,
) -> Result<OfStep> {
    let of = now(tx, space, one, phase).await?;
    Ok(match one.ended {
        Some(_) if of.stands == Stands::Waits => OfStep::only(Stands::NotThere),
        _ => of,
    })
}

async fn now(
    tx: &mut SqliteConnection,
    space: &str,
    one: &Beforehand,
    phase: &str,
) -> Result<OfStep> {
    let nothing = OfStep::only(Stands::NotThere);
    if !one.request_checks {
        return Ok(nothing);
    }
    type Waited = (
        String,
        String,
        String,
        i64,
        i64,
        bool,
        Option<String>,
        Option<i64>,
    );
    let found: Option<Waited> = sqlx::query_as(
        "SELECT p.task, p.line, r.files, coalesce(w.waited,0), coalesce(w.at,0),
            coalesce(w.open,1), w.sent, w.arrived
        FROM phase_facts f JOIN phases p ON p.space=f.space AND p.id=f.phase
        JOIN results r ON r.space=f.space AND r.phase=f.phase AND r.generation=f.generation
        LEFT JOIN request_waits w ON w.space=r.space AND w.result=r.id
        WHERE f.space=?1 AND f.phase=?2
        AND p.position>=(SELECT max(l.position) FROM phases l WHERE l.space=p.space
            AND l.line=p.line AND l.read_only=0 AND NOT EXISTS (
                SELECT 1 FROM steps_off x WHERE x.space=l.space AND x.phase=l.id))",
    )
    .bind(space)
    .bind(phase)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((task, line, files, waited, counted, still, arrived_as, arrived)) = found else {
        return Ok(nothing);
    };
    // How long it waited since this commit is there, or since it should go there.
    let waited_for = |there: Option<&str>| match arrived_as.as_deref() == there {
        true => waited,
        false => 0,
    };
    let sent = sending(tx, space, &line).await?;
    // A suspended update is still owed. Treating it as absent would hand the
    // result to the owner for good, and a previous pass could accept it.
    if one.ended.is_none()
        && let Some(sending) = &sent
        && let Some(id) = &sending.artifact
        && let Some(why) = crate::artifacts::place_rest_in(tx, space, id).await?
    {
        return Ok(OfStep {
            place_rest: Some(why),
            there: (sending.what.files == files
                && matches!(sending.state, SendingState::Opened { .. }))
            .then(|| sending.what.commit.clone()),
            ..OfStep::only(Stands::Waits)
        });
    }
    let is_there = sent.is_some();
    // It is at its place soon, or Orchard looks whether it is there already.
    let on_its_way = |sent: &SendingView| match &sent.state {
        SendingState::Sending => true,
        SendingState::Half { .. } => {
            sent.there.is_unsure() || sent.allowed.as_ref().is_some_and(|one| one.goes_on)
        }
        SendingState::Opened { .. } => false,
    };
    let after = sent.as_ref().is_some_and(on_its_way);
    let Some(sent) = sent.filter(|sent| sent.what.files == files) else {
        let due = match after {
            true => draft_rights::due_then(tx, space, &task).await?,
            false => draft_rights::due(tx, space, Some(&task), false).await?,
        };
        let follows = due
            .into_iter()
            .find(|(draft, of)| draft.line == line && *of == files);
        return Ok(OfStep::only(match follows {
            Some(_) => {
                let kept = needs(tx, space, &task).await?.is_some()
                    || kept_for_owner(tx, space, (&task, &line, &files), None)
                        .await?
                        .is_some();
                stands_unsent(kept, waited_for(None))
            }
            // Something of the task is there, and these files will not get there by themselves.
            None if is_there => Stands::Asks(Why::NotSent),
            None => Stands::NotThere,
        }));
    };
    let SendingState::Opened { .. } = sent.state else {
        return Ok(OfStep::only(stands_unsent(!after, waited_for(None))));
    };
    let there = Some(sent.what.commit.clone());
    let waited = waited_for(there.as_deref());
    let arrived = arrived.filter(|_| arrived_as == there);
    let only = |stands| OfStep {
        there: there.clone(),
        ..OfStep::only(stands)
    };
    let Some(artifact) = &sent.artifact else {
        // The link follows at once if some artifact type can read it.
        return Ok(only(match waited >= QUIET {
            true => Stands::Asks(Why::CannotTell),
            false => Stands::Waits,
        }));
    };
    type Row = (
        bool,
        bool,
        bool,
        bool,
        Option<String>,
        String,
        i64,
        i64,
        Option<String>,
    );
    let (linked, readable, same, later, said, names, since, quiet, why): Row = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM artifact_links l WHERE l.space=a.space AND l.artifact=a.id
                AND l.task=?4 AND l.ended IS NULL),
            a.why IS NULL AND a.gone=0 AND a.read_at IS NOT NULL, a.version=?3,
            coalesce(a.read_at>=?5,0), c.said, coalesce(c.names,''),
            coalesce(c.since,0), coalesce(c.read_at-c.since,0), c.why
        FROM artifacts a LEFT JOIN request_checks c ON c.space=a.space AND c.artifact=a.id
            AND c.version=a.version WHERE a.space=?1 AND a.id=?2",
    )
    .bind(space)
    .bind(artifact)
    .bind(&sent.what.commit)
    .bind(&task)
    .bind(arrived.map(|at| at + QUIET))
    .fetch_one(&mut *tx)
    .await?;
    // Nobody looks at it for this task any more.
    if !linked {
        return Ok(only(Stands::Asks(Why::CannotTell)));
    }
    // A reading from right after it arrived can still have what was there before it.
    if readable && !same && later {
        return Ok(only(Stands::Asks(Why::NotSent)));
    }
    let said = match said.filter(|_| readable && same) {
        Some(said) => match named(&said, names) {
            Some(said) => said,
            None => return Ok(only(Stands::Asks(Why::CannotTell))),
        },
        None => Said::Unknown,
    };
    // What began after the wait was over has its own time.
    let waited = if !still && since > counted { 0 } else { waited };
    let why = match why {
        Some(why) => Some(from_json(&why)?),
        // Without a try nobody asks for the words. Else it goes back with the names alone at last.
        None => {
            let nobody_reads = waited >= LONGEST && counted - since >= QUIET;
            (one.tries == 0 || one.ended.is_some() || nobody_reads).then(Vec::new)
        }
    };
    let stands = stands(&said, quiet, waited);
    Ok(OfStep {
        place_rest: None,
        confirming: stands == Stands::Waits && said == Said::Passed,
        stands,
        why,
        there,
    })
}

/// The same for whoever may accept the newest result of this step in the owner's place, under the newest
/// yes to its task. Without a yes that counts them there is nothing to wait for.
pub(crate) async fn of_result(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
) -> Result<Stands> {
    Ok(match read(tx, space, Some(task)).await?.remove(task) {
        Some(one) => of_step(tx, space, &one, phase).await?.stands,
        None => Stands::NotThere,
    })
}

/// Whether they can still say something that matters to whoever accepts in the owner's place. If a check of
/// the project said no already, nothing does.
pub(crate) async fn holds(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
) -> Result<bool> {
    let failed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM check_states WHERE space=? AND phase=? AND counts=1
            AND state='fail')",
    )
    .bind(space)
    .bind(phase)
    .fetch_one(&mut *tx)
    .await?;
    Ok(!failed && of_result(tx, space, task, phase).await? == Stands::Waits)
}

/// It is not there yet. `kept` is whether only the owner can send it now.
fn stands_unsent(kept: bool, waited: i64) -> Stands {
    match kept || waited >= LONGEST {
        true => Stands::Asks(Why::NotSent),
        false => Stands::Waits,
    }
}

/// Whether Orchard left the newest result of this step to the owner, because of a check under this yes or
/// because the Lead may not accept it. Then it stays theirs, whatever a check says later.
pub(crate) async fn is_left(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    yes: i64,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM phase_facts f JOIN results r ON r.space=f.space
            AND r.phase=f.phase AND r.generation=f.generation
        LEFT JOIN request_waits w ON w.space=r.space AND w.result=r.id
        LEFT JOIN check_looks l ON l.space=r.space AND l.result=r.id
        LEFT JOIN result_offers o ON o.space=r.space AND o.result=r.id
        WHERE f.space=?1 AND f.phase=?2
        AND (w.left_by=?3 OR l.beforehand=?3 AND l.owner_because IS NOT NULL
            OR o.owner_because IS NOT NULL))",
    )
    .bind(space)
    .bind(phase)
    .bind(yes)
    .fetch_one(tx)
    .await
}

/// A result whose wait for the checks of its pull request is over, one way or the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitOver {
    pub task: String,
    pub project: String,
}

impl Store {
    /// Counts for how long each result waits for the checks of its pull request, and says for which of them
    /// that is over. Call it about once a minute, before anything that rests on it.
    pub async fn wait_for_request_checks(&self, space: &str, now: i64) -> Result<Vec<WaitOver>> {
        let some: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM beforehand WHERE space=? AND request_checks=1
                AND ended IS NULL)",
        )
        .bind(space)
        .fetch_one(&self.0)
        .await?;
        if !some {
            return Ok(vec![]);
        }
        let mut tx = self.write().await?;
        type Row = (
            String,
            String,
            String,
            String,
            String,
            i64,
            i64,
            bool,
            Option<String>,
            Option<i64>,
            bool,
            bool,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT r.id, r.phase, f.task, f.project, f.line, coalesce(w.waited,0), coalesce(w.at,0),
                coalesce(w.open,0), w.sent, w.left_by,
                r.decision IS NOT NULL,
                NOT EXISTS (SELECT 1 FROM check_states c WHERE c.space=f.space AND c.phase=f.phase
                    AND c.counts=1 AND c.state IN ('waiting','running','fail'))
            FROM beforehand b JOIN phase_facts f ON f.space=b.space AND f.task=b.task
            JOIN results r ON r.space=f.space AND r.phase=f.phase AND r.generation=f.generation
                AND r.superseded=0 AND (r.decision IS NULL OR EXISTS (
                    SELECT 1 FROM result_decisions d WHERE d.space=r.space AND d.result=r.id
                        AND (d.role='lead' OR d.role='checks' AND d.beforehand=b.number)))
            LEFT JOIN request_waits w ON w.space=r.space AND w.result=r.id
            WHERE b.space=? AND b.request_checks=1 AND b.ended IS NULL AND f.line IS NOT NULL
            AND b.number=(SELECT max(o.number) FROM beforehand o WHERE o.space=b.space
                AND o.task=b.task AND o.answers IS NULL)
            AND NOT EXISTS (SELECT 1 FROM drops x WHERE x.space=b.space AND x.task=b.task
                AND x.taken_up IS NULL)",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let mut over = vec![];
        for (
            result,
            phase,
            task,
            project,
            line,
            waited,
            at,
            was_open,
            sent,
            left_by,
            accepted,
            own_fine,
        ) in rows
        {
            let Some(one) = read(&mut tx, space, Some(&task)).await?.remove(&task) else {
                continue;
            };
            let mut of = of_step(&mut tx, space, &one, &phase).await?;
            if of.place_rest.is_some() {
                continue;
            }
            if accepted {
                let Some((last, name)) = previous(&mut tx, space, &one, &line).await? else {
                    continue;
                };
                if phase != last {
                    continue;
                }
                if stop(&mut tx, space, &task, &one, (&line, &name), &of.stands).await? {
                    over.push(WaitOver { task, project });
                    continue;
                }
                // There is no retry of accepted work, so no wait for a log either.
                of.why = Some(Vec::new());
            }
            let open = of.is_open();
            // As long as a check of the project says no or runs, that one decides whose turn it is.
            let is_left = own_fine && matches!(of.stands, Stands::Asks(_));
            let newly_left = is_left && left_by != Some(one.number);
            if !open && !was_open && !newly_left {
                continue;
            }
            let begins = of.there != sent || open && !was_open;
            let waited = match begins {
                true => 0,
                false if was_open => waited + (now - at).clamp(0, MOST_AT_ONCE),
                false => waited,
            };
            sqlx::query(
                "INSERT INTO request_waits(space,result,waited,at,open,sent,arrived,left_by)
                VALUES (?1,?2,?3,?4,?5,?6,iif(?6 IS NULL,NULL,?4),?7)
                ON CONFLICT DO UPDATE SET waited=?3, at=?4, open=?5, sent=?6,
                    arrived=iif(sent IS ?6, arrived, excluded.arrived),
                    left_by=coalesce(?7, left_by)",
            )
            .bind(space)
            .bind(&result)
            .bind(waited)
            .bind(now)
            .bind(open)
            .bind(&of.there)
            .bind(is_left.then_some(one.number))
            .execute(&mut *tx)
            .await?;
            if !open {
                over.push(WaitOver { task, project });
            }
        }
        tx.commit().await?;
        Ok(over)
    }

    /// Active approvals that can use this pull request's checks again once its place is confirmed.
    pub async fn checks_after_move(
        &self,
        space: &str,
        artifact: &str,
    ) -> Result<Vec<(String, i64, bool, bool)>> {
        sqlx::query_as(
            "SELECT DISTINCT s.task,b.number,b.checks_accept,b.tries>0
            FROM sendings s JOIN beforehand b ON b.space=s.space AND b.task=s.task
            WHERE s.space=? AND s.artifact=? AND s.later IS NULL AND s.state<>'set_aside'
            AND b.request_checks AND b.ended IS NULL
            AND b.number=(SELECT max(o.number) FROM beforehand o WHERE o.space=b.space
                AND o.task=b.task AND o.answers IS NULL)
            AND EXISTS (SELECT 1 FROM beforehand_phases h JOIN phases p ON p.space=h.space AND p.id=h.phase
                WHERE h.number=b.number AND p.line=s.line AND h.request_stop IS NULL)",
        )
        .bind(space).bind(artifact).fetch_all(&self.0).await
    }

    /// Whether the next look at this one asks what the checks that failed said. That happens once for each
    /// time that they fail on what Orchard sent last, and only if the yes to the task can send it back.
    pub async fn asks_why(&self, space: &str, artifact: &str) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM request_checks c
            JOIN artifacts a ON a.space=c.space AND a.id=c.artifact AND a.version=c.version
            JOIN sendings s ON s.space=c.space AND s.artifact=c.artifact AND s.commit_id=c.version
                AND s.later IS NULL
            JOIN beforehand b ON b.space=s.space AND b.task=s.task AND b.request_checks=1 AND b.tries>0
                AND b.ended IS NULL AND b.number=(SELECT max(o.number) FROM beforehand o
                    WHERE o.space=b.space AND o.task=b.task AND o.answers IS NULL)
            WHERE c.space=? AND c.artifact=? AND c.said='failed' AND c.why IS NULL
            AND EXISTS (SELECT 1 FROM beforehand_phases h JOIN phases p ON p.space=h.space AND p.id=h.phase
                WHERE h.number=b.number AND p.line=s.line AND h.request_stop IS NULL))",
        )
        .bind(space)
        .bind(artifact)
        .fetch_one(&self.0)
        .await
    }
}
