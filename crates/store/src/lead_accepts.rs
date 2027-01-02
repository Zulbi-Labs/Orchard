//! A result that the project's Lead may accept, because the owner allowed it for this phase. See
//! decision 012. The Lead only says yes or gives it to the owner. Whether it may is looked at again
//! in the step that stores its yes.

use std::collections::BTreeSet;

use orchard_core::{
    RoutePolicy,
    accept::{Checks, Doubt, Seen, Who, about_texts, doubts},
    delivery::RESULT,
    document::Mentions,
    lead::MINUTES,
    needs_person::Action,
    phase::Status,
    request_checks::Stands,
    review::{Scope, Word},
    touched::Touched,
};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    Store,
    board::{tell, tick},
    checks::{CheckState, ProjectCheck, required_checks},
    commands::{Refusal, Tap, Tapped, Touches},
    events::HostEvent,
    leads::{Lead, may_act, withdraw_refused},
    needs_person::{About, held},
    request_checks,
    results::{Decided, Proposal},
    reviews::is_of_pull_request,
    tries::goes_back,
    values::{from_json, json},
    who_accepts::{InForce, in_force},
    workers::Worker,
};

/// A new result under a setting that lets the Lead accept it. The Host says which files changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToOffer {
    pub result: String,
    pub project: String,
    /// Where the work of the phase began, or `None` if nobody knows.
    pub base: Option<String>,
    pub commit: String,
    /// The number of the setting that lets the Lead accept it.
    pub setting: i64,
    pub checks: Vec<Ran>,
}

/// A check with the number of its attempt on the commit of a result.
pub type Ran = (ProjectCheck, i64);

/// Nobody can judge what nobody can show.
pub(crate) const UNREADABLE: &str = "Orchard could not read the change.";

/// How the owner sees that a result is or was with the Lead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferView {
    pub with_lead: bool,
    /// Why the owner has it. Empty also if they took the setting back or decided it.
    pub because: String,
    /// What the Lead wrote when it handed it up.
    pub note: String,
    /// What it would ask the worker to change. Only the owner sends something to a worker.
    pub repair: String,
    pub touched: Touched,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LeadAnswer {
    /// It is stored. The same call again gives the same.
    Done,
    /// This run accepted it before and now leaves it to the owner. The yes stands.
    AcceptedAlready,
    /// Nothing was accepted, and the owner decides. This says why in plain words, or is empty if the
    /// owner did something themselves.
    OwnerHasIt(String),
    /// This run of the Lead was not given such a result, or nobody can decide it now.
    Missing,
    /// It has to say why.
    NoReason,
    Fenced,
}

/// Before the scope column, every review of a change left this question open. The Lead may
/// already have read the offer, so give it back during the upgrade, before it can answer.
pub(crate) async fn before_scope(tx: &mut SqliteConnection) -> Result<()> {
    sqlx::query(
        "UPDATE result_offers SET owner_because=? WHERE (space,result) IN (
            SELECT q.space,q.result FROM lead_queue q
            JOIN results r ON r.space=q.space AND r.id=q.result
            JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE p.designs=0 AND NOT EXISTS (SELECT 1 FROM reviews v
                WHERE v.space=p.space AND v.task=p.task)
            AND EXISTS (SELECT 1 FROM phases y JOIN results x ON x.space=y.space AND x.phase=y.id
                WHERE y.space=p.space AND y.task=p.task AND y.designs=0 AND x.review IS NOT NULL
                AND x.files=r.files AND x.publication=r.publication))",
    )
    .bind(Doubt::ScopeUnknown.words())
    .execute(tx)
    .await?;
    Ok(())
}

/// Which of the results that are with a Lead.
#[derive(Clone, Copy)]
pub(crate) enum Which<'a> {
    OfProject(&'a str),
    TakenIn(&'a str),
    HeldIn(&'a str),
    With(&'a str),
    /// With a Lead that works on this account, in any project.
    OnAccount(&'a str),
    OfTask(&'a str),
    OfPhase(&'a str),
    /// With this Lead or with any, and due by this second.
    Due(Option<&'a str>, i64),
    One(&'a str),
}

/// Give them to the owner, with the reason, and return how many it were.
pub(crate) async fn to_owner(
    tx: &mut SqliteConnection,
    space: &str,
    which: Which<'_>,
    why: &str,
) -> Result<u64> {
    let (these, id, until) = match which {
        Which::OfProject(id) => ("project=?3", Some(id), i64::MAX),
        Which::TakenIn(id) => ("project=?3 AND taken=1", Some(id), i64::MAX),
        Which::HeldIn(id) => (
            "project=?3 AND asks IN (SELECT p.id FROM held_tasks h
                JOIN phases p USING(space,task) WHERE p.space=?2)",
            Some(id),
            i64::MAX,
        ),
        Which::With(id) => ("lead=?3", Some(id), i64::MAX),
        Which::OnAccount(id) => (
            "project IN (SELECT id FROM projects WHERE space=?2 AND lead_account=?3)",
            Some(id),
            i64::MAX,
        ),
        Which::OfTask(id) => (
            "asks IN (SELECT id FROM phases WHERE space=?2 AND task=?3)",
            Some(id),
            i64::MAX,
        ),
        Which::OfPhase(id) => ("asks=?3 AND taken=0", Some(id), i64::MAX),
        Which::Due(id, until) => ("lead=coalesce(?3,lead)", id, until),
        Which::One(id) => ("result=?3", Some(id), i64::MAX),
    };
    let given = sqlx::query(&format!(
        "UPDATE result_offers SET owner_because=?1 WHERE space=?2 AND result IN
            (SELECT result FROM lead_queue WHERE space=?2 AND deadline<=?4 AND {these})"
    ))
    .bind(why)
    .bind(space)
    .bind(id)
    .bind(until)
    .execute(tx)
    .await?;
    Ok(given.rows_affected())
}

/// The owner has these results of a task, although their setting would offer them to the Lead once their checks
/// have ended.
pub(crate) async fn not_offered(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    why: &str,
) -> Result<()> {
    let results: Vec<(String, String)> = sqlx::query_as(
        "SELECT r.id, r.phase FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN counting_settings c ON c.space=p.space AND c.task=p.task
        JOIN who_accepts w ON w.space=p.space AND w.project=p.project AND w.number=c.number
        WHERE r.space=?1 AND p.task=?2 AND r.at>w.set_at AND r.decision IS NULL AND r.superseded=0
        AND NOT EXISTS (SELECT 1 FROM result_offers o WHERE o.space=r.space AND o.result=r.id)",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    for (result, phase) in results {
        let Some(setting) = for_lead(tx, space, &phase).await? else {
            continue;
        };
        sqlx::query(
            "INSERT INTO result_offers(space,result,setting,touched,checks,deadline,owner_because)
            VALUES (?,?,?,?,'[]',unixepoch(),?)",
        )
        .bind(space)
        .bind(result)
        .bind(setting.number)
        .bind(kept(&Touched::default()))
        .bind(why)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

pub(crate) fn kept(touched: &Touched) -> String {
    json(&(
        &touched.steering,
        &touched.checks,
        &touched.others,
        &touched.unread,
        touched.incomplete,
        touched.uncertain,
        &touched.programs,
        &touched.links,
        &touched.submodules,
    ))
}

pub(crate) fn read(touched: &str) -> Result<Touched> {
    #[derive(serde::Deserialize)]
    struct Files(
        Vec<String>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
        #[serde(default)] bool,
        #[serde(default)] bool,
        #[serde(default)] Vec<String>,
        #[serde(default)] Vec<String>,
        #[serde(default)] Vec<String>,
    );
    let Files(steering, checks, others, unread, incomplete, uncertain, programs, links, submodules) =
        from_json(touched)?;
    Ok(Touched {
        programs,
        links,
        submodules,
        uncertain,
        incomplete,
        steering,
        checks,
        others,
        unread,
    })
}

impl Store {
    /// The results of a project that came since the owner let the Lead accept such ones, oldest
    /// first. Each has all its checks behind it, and nobody was given it yet. Pass each to
    /// [`Store::offer_result`].
    pub async fn results_to_offer(&self, space: &str, project: &str) -> Result<Vec<ToOffer>> {
        let mut tx = self.0.begin().await?;
        let rows = sqlx::query(
            "SELECT r.id, r.phase, r.files, f.task, f.project, f.started_from
            FROM results r JOIN phase_facts f USING(space,phase)
            JOIN tasks t ON t.space=f.space AND t.id=f.task
            JOIN counting_settings c ON c.space=t.space AND c.task=t.id
            JOIN who_accepts w ON w.space=t.space AND w.project=t.project AND w.number=c.number
            WHERE r.space=? AND t.project=? AND r.at>w.set_at AND r.decision IS NULL AND r.superseded=0
            AND r.publication=f.publication
            AND NOT EXISTS (SELECT 1 FROM drops x WHERE x.space=t.space AND x.task=t.id
                AND x.taken_up IS NULL)
            AND NOT EXISTS (SELECT 1 FROM result_offers o WHERE o.space=r.space AND o.result=r.id)
            AND NOT EXISTS (SELECT 1 FROM check_states s WHERE s.space=r.space
                AND s.phase=r.phase AND s.files=r.files AND s.state IN ('waiting','running'))
            ORDER BY r.rowid",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&mut *tx)
        .await?;
        let mut all = vec![];
        for row in rows {
            let (phase, commit): (&str, String) = (row.try_get("phase")?, row.try_get("files")?);
            let Some(setting) = for_lead(&mut tx, space, phase).await? else {
                continue;
            };
            // It goes to its agent first, and the next result is another one.
            let task: &str = row.try_get("task")?;
            if goes_back(&mut tx, space, phase).await?
                || request_checks::holds(&mut tx, space, task, phase).await?
            {
                continue;
            }
            all.push(ToOffer {
                result: row.try_get("id")?,
                project: row.try_get("project")?,
                base: row.try_get("started_from")?,
                setting: setting.number,
                checks: ran(&mut tx, space, phase, &commit).await?,
                commit,
            });
        }
        Ok(all)
    }

    /// Give a result of [`Store::results_to_offer`] to the project's Lead, or let the owner have it
    /// with the reason. A Lead gets it by the rule for questions, and it counts as one. `touched` is
    /// about exactly its commit and its checks, so this compares what they were with the present, or
    /// `None` if Orchard could not read the change. It starts nothing. [`Store::start_lead`] does.
    pub async fn offer_result(
        &self,
        space: &str,
        new: &ToOffer,
        touched: Option<&Touched>,
        policy: RoutePolicy,
    ) -> Result<bool> {
        let result = &*new.result;
        let mut tx = self.write().await?;
        let touches = Touches::Result(result);
        if touches.refused(&mut tx, space).await?.is_some() {
            return Ok(false);
        }
        let Some(found) = Proposal::read(&mut tx, space, result).await? else {
            return Ok(false);
        };
        if goes_back(&mut tx, space, &found.phase).await?
            || request_checks::holds(&mut tx, space, found.task(), &found.phase).await?
        {
            return Ok(false);
        }
        let setting = for_lead(&mut tx, space, &found.phase).await?;
        // One that was given since is another right, and only for results after it.
        let Some(setting) = setting.filter(|one| one.number == new.setting) else {
            return Ok(false);
        };
        let stored = sqlx::query(
            "INSERT INTO result_offers(space,result,setting,touched,checks,deadline)
            VALUES (?,?,?,?,?,unixepoch()+60*?) ON CONFLICT DO NOTHING",
        )
        .bind(space)
        .bind(result)
        .bind(setting.number)
        .bind(kept(touched.unwrap_or(&Touched::unknown())))
        .bind(json(&new.checks))
        .bind(MINUTES)
        .execute(&mut *tx)
        .await?;
        let waits = found.facts.status == Status::Result && found.waits(&found.files);
        if stored.rows_affected() == 0 || !waits {
            return Ok(false);
        }
        let Some(project) = found.facts.is_for.project() else {
            return Ok(false);
        };
        let lead = Lead::read(&mut tx, space, project).await?;
        let because = match (&lead, touched) {
            (None, _) => Some("The project has no Lead.".into()),
            (_, None) => Some(UNREADABLE.into()),
            (Some(lead), Some(touched)) => {
                let generation =
                    sqlx::query_scalar("SELECT generation FROM results WHERE space=? AND id=?")
                        .bind(space)
                        .bind(result)
                        .fetch_one(&mut *tx)
                        .await?;
                let maker = Worker {
                    space: space.into(),
                    phase: found.phase.clone(),
                    generation,
                };
                match lead.may_take_from(&mut tx, policy, &maker).await? {
                    Err(why) => Some(why.words().into()),
                    Ok(()) => {
                        let seen = Offered {
                            setting,
                            touched: new.base.as_ref().map(|_| touched.clone()),
                            checks: new.checks.clone(),
                        };
                        let account = &lead.account;
                        why_owner(&mut tx, space, &found, result, &seen, account).await?
                    }
                }
            }
        };
        let given = because.is_none();
        match (lead, because) {
            (Some(lead), None) => {
                let summary: String =
                    sqlx::query_scalar("SELECT summary FROM results WHERE space=? AND id=?")
                        .bind(space)
                        .bind(result)
                        .fetch_one(&mut *tx)
                        .await?;
                sqlx::query(
                    "UPDATE projects SET lead_questions=lead_questions+1 WHERE space=? AND id=?",
                )
                .bind(space)
                .bind(project)
                .execute(&mut *tx)
                .await?;
                let event = HostEvent {
                    artifact: result,
                    kind: RESULT,
                    revision: &found.publication.to_string(),
                    key: &found.phase,
                    value: &summary,
                    ..HostEvent::default()
                };
                event.send(&mut tx, space, &lead.phase).await?;
            }
            (_, because) => {
                sqlx::query("UPDATE result_offers SET owner_because=? WHERE space=? AND result=?")
                    .bind(because)
                    .bind(space)
                    .bind(result)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tx.commit().await?;
        Ok(given)
    }

    /// The Lead was given this result, and now Orchard cannot show it what changed.
    pub async fn give_unreadable(&self, space: &str, result: &str) -> Result<()> {
        let mut tx = self.write().await?;
        to_owner(&mut tx, space, Which::One(result), UNREADABLE).await?;
        tx.commit().await
    }

    /// The Lead accepts a result that it was given, with its reason. Everything that would give it to
    /// the owner is looked at again here, so also what changed since the Lead read it. Like the
    /// owner's own yes it starts nothing. `policy` is the Host's for the Lead's account.
    pub async fn accept_as_lead(
        &self,
        lead: &Worker,
        result: &str,
        reason: &str,
        policy: RoutePolicy,
    ) -> Result<LeadAnswer> {
        let space = &lead.space;
        let reason = reason.trim();
        let mut tx = self.write().await?;
        let (found, seen) = match open_for(&mut tx, lead, result, None, policy).await? {
            Ok(open) => open,
            Err(answer) => {
                // What it may not have any more is with the owner now.
                tx.commit().await?;
                return Ok(answer);
            }
        };
        if reason.is_empty() {
            return Ok(LeadAnswer::NoReason);
        }
        if found.facts.status != Status::Result {
            return Ok(LeadAnswer::Missing);
        }
        let account: String = sqlx::query_scalar(
            "SELECT account FROM runs WHERE space=? AND phase=? AND generation=?",
        )
        .bind(space)
        .bind(&lead.phase)
        .bind(lead.generation)
        .fetch_one(&mut *tx)
        .await?;
        let why = why_owner(&mut tx, space, &found, result, &seen, &account).await?;
        if let Some(why) = why {
            to_owner(&mut tx, space, Which::One(result), &why).await?;
            tx.commit().await?;
            return Ok(LeadAnswer::OwnerHasIt(why));
        }
        let decided = Decided {
            verdict: "accepted",
            by: &account,
            note: "",
            despite_checks: false,
            only_accept: false,
            role: "lead",
            permission: "setting",
            setting: Some(seen.setting.number),
            beforehand: None,
            generation: Some(lead.generation),
            reason,
        };
        found.decide(&mut tx, space, result, &decided).await?;
        let (phase, title): (String, String) = sqlx::query_as(
            "SELECT p.name, t.title FROM phases p JOIN tasks t ON t.space=p.space AND t.id=p.task
            WHERE p.space=? AND p.id=?",
        )
        .bind(space)
        .bind(&found.phase)
        .fetch_one(&mut *tx)
        .await?;
        // Nobody asks the owner about it, so they hear that it happened.
        let says = format!("The Lead accepted {phase} of “{title}”.");
        let now = tick(&mut tx).await?;
        tell(&mut tx, space, &says, now, &[found.task().into()]).await?;
        tx.commit().await?;
        Ok(LeadAnswer::Done)
    }

    /// The Lead leaves a result to the owner, with a note, such as what it recommends. `repair` is
    /// what it would ask the worker to change, and can be empty. It reaches no worker from here.
    pub async fn hand_up_result(
        &self,
        lead: &Worker,
        result: &str,
        note: &str,
        repair: &str,
        policy: RoutePolicy,
    ) -> Result<LeadAnswer> {
        let (space, note, repair) = (&lead.space, note.trim(), repair.trim());
        let mut tx = self.write().await?;
        if let Err(answer) = open_for(&mut tx, lead, result, Some((note, repair)), policy).await? {
            tx.commit().await?;
            return Ok(answer);
        }
        if note.is_empty() {
            return Ok(LeadAnswer::NoReason);
        }
        to_owner(
            &mut tx,
            space,
            Which::One(result),
            "The Lead leaves it to you.",
        )
        .await?;
        sqlx::query("UPDATE result_offers SET lead_note=?, repair=? WHERE space=? AND result=?")
            .bind(note)
            .bind(repair)
            .bind(space)
            .bind(result)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(LeadAnswer::Done)
    }

    /// The owner decides this result themselves. The answer of a Lead that has it is refused from
    /// then on.
    pub async fn take_result(&self, tap: Tap<'_>, result: &str) -> Result<Tapped<()>> {
        let what = json(&("take result", result));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Result(result)).await? {
            return Ok(earlier.into());
        }
        let Some(found) = Proposal::read(&mut tx, tap.space, result).await? else {
            return Ok(Refusal::Missing.into());
        };
        let why = "You took it over from the Lead.";
        if to_owner(&mut tx, tap.space, Which::One(result), why).await? == 0 {
            return Ok(Refusal::Outdated.into());
        }
        tap.record(&mut tx, &what, result, found.facts.is_for.project())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// `None` if no setting ever gave it to a Lead.
    pub async fn result_offer(&self, space: &str, result: &str) -> Result<Option<OfferView>> {
        let row: Option<(bool, String, String, String, String)> = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM lead_queue q WHERE q.space=o.space
                AND q.result=o.result),
            coalesce(owner_because,''), lead_note, repair, touched
            FROM result_offers o WHERE space=? AND result=?",
        )
        .bind(space)
        .bind(result)
        .fetch_optional(&self.0)
        .await?;
        let view = |(with_lead, because, note, repair, touched): (_, _, _, _, String)| {
            Ok(OfferView {
                with_lead,
                because,
                note,
                repair,
                touched: read(&touched)?,
            })
        };
        row.map(view).transpose()
    }
}

/// What Orchard saw when it offered a result.
struct Offered {
    setting: InForce,
    /// `None` if nobody knows where the work began.
    touched: Option<Touched>,
    checks: Vec<Ran>,
}

/// The checks that count for this phase, as they ran on its current commit.
pub(crate) async fn ran(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    commit: &str,
) -> Result<Vec<Ran>> {
    let all: Vec<(String, i64)> = sqlx::query_as(
        "SELECT item, attempt FROM check_states WHERE space=? AND phase=? AND files=? ORDER BY place",
    )
    .bind(space)
    .bind(phase)
    .bind(commit)
    .fetch_all(tx)
    .await?;
    let all = all.into_iter();
    all.map(|(check, attempt)| Ok((from_json(&check)?, attempt)))
        .collect()
}

/// The workflow decides independently of which future starts the owner selects.
/// A running predecessor can release any of them, even when it was started by hand.
pub(crate) async fn at_approval(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    summary: &crate::TaskSummary,
) -> Result<Option<Vec<String>>> {
    if held(tx, space, Action::Accept, About::Task(task))
        .await?
        .is_some()
    {
        return Ok(Some(vec![]));
    }
    let set: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tasks_with_setting WHERE space=? AND task=?)",
    )
    .bind(space)
    .bind(task)
    .fetch_one(&mut *tx)
    .await?;
    if !set {
        return Ok(None);
    }
    let mut names = vec![];
    for phase in &summary.phases {
        if !matches!(phase.status, Status::Done | Status::LeftOut)
            && for_lead(tx, space, &phase.id).await?.is_some()
            && held(tx, space, Action::Accept, About::Phase(&phase.id))
                .await?
                .is_none()
        {
            names.push(summary.acceptance_key(phase).clone());
        }
    }
    Ok(Some(names))
}

async fn for_lead(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<Option<InForce>> {
    let setting = in_force(tx, space, phase).await?;
    Ok(setting.filter(|one| one.accepts.who == Who::LeadWhenSure))
}

/// A result that this very run of the Lead was given and that it may still answer. `handed_up` is its
/// note and what it would ask the worker to change, or `None` for a yes.
async fn open_for(
    tx: &mut SqliteConnection,
    lead: &Worker,
    result: &str,
    handed_up: Option<(&str, &str)>,
    policy: RoutePolicy,
) -> Result<std::result::Result<(Proposal, Offered), LeadAnswer>> {
    let space = &lead.space;
    if !may_act(tx, lead).await? {
        return Ok(Err(LeadAnswer::Fenced));
    }
    withdraw_refused(tx, lead, policy).await?;
    type Row = (
        i64,
        String,
        String,
        Option<String>,
        String,
        String,
        bool,
        bool,
    );
    let row: Option<Row> = sqlx::query_as(
        "SELECT o.setting, o.touched, o.checks, o.owner_because, o.lead_note, o.repair,
        EXISTS (SELECT 1 FROM lead_queue q
            WHERE q.space=o.space AND q.result=o.result AND q.lead=d.phase) AS open,
        EXISTS (SELECT 1 FROM result_decisions x JOIN results r ON r.space=x.space AND r.id=x.result
            WHERE x.space=o.space AND x.result=o.result AND x.role='lead'
            AND x.generation=d.generation AND r.superseded=0) AS decided
        FROM result_offers o JOIN events e ON e.space=o.space AND e.artifact=o.result AND e.kind=?
            AND e.connection IS NULL
        JOIN deliveries d ON d.space=e.space AND d.seq=e.seq
        WHERE o.space=? AND o.result=? AND d.phase=? AND d.generation=?",
    )
    .bind(RESULT)
    .bind(space)
    .bind(result)
    .bind(&lead.phase)
    .bind(lead.generation)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((number, touched, checks, because, note, repair, open, decided)) = row else {
        return Ok(Err(LeadAnswer::Missing));
    };
    let is_repeat = match handed_up {
        None => decided,
        Some(now) => !now.0.is_empty() && now == (&*note, &*repair),
    };
    if is_repeat {
        // The answer to the first call was lost.
        return Ok(Err(LeadAnswer::Done));
    }
    if decided {
        return Ok(Err(LeadAnswer::AcceptedAlready));
    }
    if !open {
        return Ok(Err(LeadAnswer::OwnerHasIt(because.unwrap_or_default())));
    }
    if Touches::Result(result).refused(tx, space).await?.is_some() {
        return Ok(Err(LeadAnswer::Missing));
    }
    let found = Proposal::read(tx, space, result).await?;
    let Some(found) = found.filter(|found| found.waits(&found.files)) else {
        return Ok(Err(LeadAnswer::Missing));
    };
    let setting = for_lead(tx, space, &found.phase).await?;
    let Some(setting) = setting.filter(|one| one.number == number) else {
        return Ok(Err(LeadAnswer::OwnerHasIt(String::new())));
    };
    let seen = Offered {
        setting,
        touched: Some(read(&touched)?),
        checks: from_json(&checks)?,
    };
    Ok(Ok((found, seen)))
}

/// Everything that speaks for the owner, as one text, or `None`. All of it is read in the step that
/// acts on it.
async fn why_owner(
    tx: &mut SqliteConnection,
    space: &str,
    found: &Proposal,
    result: &str,
    offered: &Offered,
    account: &str,
) -> Result<Option<String>> {
    if crate::review_requests::needs_acceptance(tx, space, &found.phase, found.generation).await? {
        return Ok(Some("Review the work changed for the pull request.".into()));
    }
    if crate::behind::needs_owner(tx, space, &found.phase).await? {
        return Ok(Some("Check who gets this change when it goes live.".into()));
    }
    // Whatever the setting allows and however good it is.
    if let Some(held) = held(tx, space, Action::Accept, About::Phase(&found.phase)).await? {
        return Ok(Some(held.says()));
    }
    let same_checks = ran(tx, space, &found.phase, &found.files).await? == offered.checks;
    let facts = Facts::read(tx, space, found, result).await?;
    let seen = Seen {
        same_account: offered.setting.lead.as_deref() == Some(account),
        same_checks,
        ..facts.seen(offered.touched.as_ref())
    };
    let mut all = doubts(&offered.setting.accepts.needs, &seen);
    let of_request = request_checks::of_result(tx, space, found.task(), &found.phase).await?;
    if matches!(of_request, Stands::NotRun(_))
        && seen.checks == Checks::None
        && !all.contains(&Doubt::NoChecks)
    {
        all.push(Doubt::NoChecks);
    }
    let words = all.iter().map(|doubt| doubt.words());
    // Orchard gives the Lead no result that still waits, so one began again since. It comes only once.
    let of_request = match of_request {
        Stands::Waits => of_request.words(),
        _ => of_request.doubt(),
    };
    let words: Vec<_> = words.chain(of_request).collect();
    Ok((!words.is_empty()).then(|| words.join(" ")))
}

/// What a result says and what is known about its commit, for whoever may accept it in the owner's place.
pub(crate) struct Facts {
    of_pull_request: bool,
    checks: Checks,
    review: Option<Word>,
    found_something: bool,
    outside_design: bool,
    scope_unknown: bool,
    review_steered: bool,
    names_gaps: bool,
    lead_answered: bool,
    brief: Mentions,
    design: Option<Mentions>,
}

impl Facts {
    /// `same_account` and `same_checks` are only for whoever compared them.
    pub fn seen<'a>(&'a self, touched: Option<&'a Touched>) -> Seen<'a> {
        Seen {
            of_pull_request: self.of_pull_request,
            checks: self.checks,
            review: self.review,
            found_something: self.found_something,
            outside_design: self.outside_design,
            scope_unknown: self.scope_unknown,
            review_steered: self.review_steered,
            names_gaps: self.names_gaps,
            lead_answered: self.lead_answered,
            brief: &self.brief,
            design: self.design.as_ref(),
            same_account: false,
            same_checks: false,
            touched,
        }
    }

    pub async fn read(
        tx: &mut SqliteConnection,
        space: &str,
        found: &Proposal,
        result: &str,
    ) -> Result<Self> {
        let checks = required_checks(tx, space, &found.phase, &found.files).await?;
        let checks = match &checks[..] {
            [] => Checks::None,
            all if all.iter().all(|(_, state, _)| *state == CheckState::Pass) => Checks::Passed,
            _ => Checks::NotPassed,
        };
        // A review that said no about this commit counts also after somebody asked for another one. The
        // review of a design counts its yes in another table, so its number can be the same by chance.
        let reviews: Vec<(String, String, bool, Option<String>)> = sqlx::query_as(
            "SELECT r.phase, r.review, r.superseded=0 AND r.decision IS NOT 'sent_back', r.outside
        FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
        WHERE r.space=?1 AND p.task=?2 AND p.designs=0 AND r.files=?3 AND r.publication=?4
        AND p.line=(SELECT o.line FROM phases o WHERE o.space=?1 AND o.id=?5)
        AND r.review IS NOT NULL ORDER BY r.rowid",
        )
        .bind(space)
        .bind(found.task())
        .bind(&found.files)
        .bind(found.publication)
        .bind(&found.phase)
        .fetch_all(&mut *tx)
        .await?;
        let newest = reviews.iter().rfind(|(_, _, counts, _)| *counts);
        let mut review = newest.and_then(|(_, word, ..)| Word::named(word));
        let mut unanswered = BTreeSet::new();
        let mut outside_design = false;
        for (phase, _, _, outside) in &reviews {
            let outside: Option<Vec<String>> = outside.as_deref().map(from_json).transpose()?;
            match Scope::of(outside.as_deref()) {
                Scope::Unknown => {
                    unanswered.insert(phase);
                }
                Scope::Inside => {
                    unanswered.remove(phase);
                }
                Scope::Outside => outside_design = true,
            }
        }
        let of_pull_request = is_of_pull_request(tx, space, found.task()).await?;
        let mut review_steered = match newest {
            Some((phase, ..)) => lead_answered(tx, space, phase).await?,
            None => false,
        };
        // A later clear word cannot make an earlier group independent of this Lead.
        let groups: Vec<String> = sqlx::query_scalar(
            "SELECT min(p.id) FROM phases p JOIN phase_facts f ON f.space=p.space AND f.phase=p.id
             WHERE p.space=? AND p.task=? AND p.parallel=1 AND f.base=? AND f.publication=?
             AND p.line=(SELECT o.line FROM phases o WHERE o.space=p.space AND o.id=?) GROUP BY p.part_of",
        )
        .bind(space)
        .bind(found.task())
        .bind(&found.files)
        .bind(found.publication)
        .bind(&found.phase)
        .fetch_all(&mut *tx)
        .await?;
        for phase in groups {
            for member in crate::findings::group_at(tx, space, &phase, &found.files).await? {
                if member.word != Some(Word::Clear) {
                    review = None;
                }
                review_steered |= lead_answered(tx, space, &member.phase).await?;
            }
        }
        let (gaps, brief, design) = texts(tx, space, result).await?;
        Ok(Self {
            of_pull_request,
            checks,
            review,
            found_something: (reviews.iter()).any(|(_, word, ..)| word == Word::Findings.name()),
            outside_design,
            // Nobody approved the design of somebody else's change, so its reviewer is not asked.
            scope_unknown: !of_pull_request && !unanswered.is_empty(),
            review_steered,
            names_gaps: !from_json::<Vec<String>>(&gaps)?.is_empty(),
            lead_answered: lead_answered(tx, space, &found.phase).await?,
            brief,
            design,
        })
    }
}

async fn texts(
    tx: &mut SqliteConnection,
    space: &str,
    result: &str,
) -> Result<(String, Mentions, Option<Mentions>)> {
    let (gaps, approved, from, brief): (String, String, Option<i64>, Option<String>) =
        sqlx::query_as(
            "SELECT r.gaps, v.text, d.accepted, b.text
        FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN publications u ON u.space=p.space AND u.task=p.task AND u.number=r.publication
        JOIN revisions v ON v.space=u.space AND v.task=u.task AND v.number=u.revision
        LEFT JOIN design_versions d ON d.space=v.space AND d.task=v.task AND d.revision=v.number
        LEFT JOIN brief_yes y ON y.space=d.space AND y.task=d.task AND y.number=d.accepted
        LEFT JOIN revisions b ON b.space=y.space AND b.task=y.task AND b.number=y.revision
        WHERE r.space=? AND r.id=?",
        )
        .bind(space)
        .bind(result)
        .fetch_one(tx)
        .await?;
    let approved = Mentions::of(&approved);
    match from {
        None => Ok((gaps, approved, None)),
        Some(0) => Ok((gaps, Mentions::default(), Some(approved))),
        Some(_) => {
            let brief = brief.ok_or(sqlx::Error::RowNotFound)?;
            Ok((gaps, Mentions::of(&brief), Some(approved)))
        }
    }
}

/// A Lead could already have read a result under the old rule. Close just the offers the brief rules out.
pub(crate) async fn before_both_texts(tx: &mut SqliteConnection) -> Result<()> {
    let waiting: Vec<(String, String)> =
        sqlx::query_as("SELECT space, result FROM lead_queue WHERE result IS NOT NULL")
            .fetch_all(&mut *tx)
            .await?;
    for (space, result) in waiting {
        let (_, brief, design) = texts(tx, &space, &result).await?;
        let doubts = about_texts(&brief, design.as_ref());
        if !doubts.is_empty() {
            let why = doubts
                .iter()
                .map(|one| one.words())
                .collect::<Vec<_>>()
                .join(" ");
            to_owner(tx, &space, Which::One(&result), &why).await?;
        }
    }
    Ok(())
}

/// Whether the Lead answered a question of this phase, and the owner did not answer it since. If its agent
/// also does other steps, their questions count too, whichever agent asked: this one has the answer in its
/// conversation or was told it. That stays so when a step is opened again.
async fn lead_answered(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM requests q JOIN phases p ON p.space=q.space AND p.id=q.phase
            JOIN answers a ON a.space=q.space AND a.request=q.id AND a.kind='interpretation'
            WHERE q.space=?1 AND q.phase IN (SELECT step FROM one_agent WHERE space=?1 AND phase=?2)
            AND (q.generation>p.redo_after OR p.shares_agent=1)
            AND NOT EXISTS (SELECT 1 FROM answers o WHERE o.space=q.space AND o.request=q.id
                AND o.kind='decision'))",
    )
    .bind(space)
    .bind(phase)
    .fetch_one(tx)
    .await
}

#[test]
fn a_saved_comparison_keeps_the_names_and_only_the_known_modes() {
    let old = Touched {
        others: vec!["src/a.rs".into()],
        ..Touched::default()
    };
    for saved in [
        r#"[[],[],["src/a.rs"],[]]"#,
        r#"[[],[],["src/a.rs"],[],false,false]"#,
    ] {
        assert_eq!(read(saved).unwrap(), old);
    }
    let changed = old.with_modes(vec!["a".into()], vec!["b".into()], vec!["c".into()]);
    assert_eq!(read(&kept(&changed)).unwrap(), changed);
}
