//! The agent that reads the logs of a flag before each step, see decision 020. That it starts is saved
//! with the decision that asks for it, and its answer with the end of its run. The logs are nowhere here.

use orchard_core::{
    Budget, Disposition, Pace, RoutePolicy, Trigger,
    rollout::{Logs, Read, Says},
};
use sqlx::{Error, Result, SqliteConnection};

use crate::{
    Store,
    commands::{Refusal, Tap, Tapped, Touches},
    leads::{Newest, may_act, next_run},
    pauses::{For, PauseShown},
    projects::{Agent, dispatch, stored_policy},
    read::limits,
    runs::{Ending, close_run},
    values::{json, new_id},
    workers::{Asks, Handed, Order, Reach, Worker},
};

/// How many tries the page gets.
const MOST_SHOWN: i64 = 30;
/// What a run of one of these is called wherever runs are listed.
const NAME: &str = "Reads the logs";

const SAYS: [(Says, &str); 3] = [
    (Says::Clear, "clear"),
    (Says::Found, "found"),
    (Says::CannotTell, "cannot_tell"),
];

fn said(name: Option<&str>) -> Says {
    let known = SAYS.iter().find(|(_, known)| Some(*known) == name);
    known.map_or(Says::Reads, |(says, _)| *says)
}

/// Whom the owner chose for it when they approved the design.
#[derive(Clone, Copy, Debug)]
pub struct LogReader<'a> {
    pub known_as: Option<&'a str>,
    /// The artifact of the log.
    pub artifact: &'a str,
    pub agent: &'a Agent,
}

/// What the Host found for a step that needs somebody to read the logs. It keeps the text itself.
#[derive(Clone, Copy)]
pub struct Fetched<'a> {
    pub from: i64,
    pub until: i64,
    /// Or why nobody can read them, such as a part that is missing.
    pub agent: std::result::Result<(MayStart<'a>, &'a orchard_core::effective::Where), &'a str>,
}

#[derive(Clone, Copy)]
pub struct MayStart<'a> {
    pub policy: RoutePolicy,
    pub reach: Reach,
    /// The commit that the run begins with, which has no files.
    pub base: &'a str,
}

pub(crate) fn log_rest(
    fetched: &orchard_core::effective::Where,
    current: &orchard_core::effective::Where,
) -> Option<&'static str> {
    crate::place_rest(current).or_else(|| {
        (crate::place_rest(fetched).is_some() || fetched != current)
            .then_some("The log needs a fresh reading at its confirmed place.")
    })
}

/// How far the Host is with the logs of a step.
#[derive(Clone, Copy)]
pub enum LogsHere<'a> {
    /// Nobody asked for them, because it did not say yet that somebody has to read them.
    NotYet,
    /// A slow source can take minutes, and the flag is looked at meanwhile.
    Coming,
    Here(Fetched<'a>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogsView {
    pub place_rest: Option<&'static str>,
    pub sign_in_notice: Option<&'static str>,
    pub artifact: String,
    pub agent: Agent,
    /// How many agents started for it.
    pub used: i64,
    /// Set while one reads.
    pub reads: Option<Worker>,
    /// The newest one first.
    pub readings: Vec<ReadingView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MayRead {
    pub account: String,
    /// It may start by itself for this, as it is set now.
    pub starts_itself: bool,
    /// The owner lets its provider of models have the words of the log.
    pub gets_them: bool,
}

/// One try to hear what the logs say.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadingView {
    /// The share that people had.
    pub share: f64,
    pub says: Says,
    /// Those of the agent, or why there was none.
    pub words: String,
    pub at: i64,
}

/// Which provider of models an account belongs to, for the yes that it gets the words of a log. `None` if
/// there is no such account.
async fn provider(tx: &mut SqliteConnection, space: &str, account: &str) -> Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT kind || coalesce(' ' || by_use, '') FROM accounts WHERE space=? AND id=?",
    )
    .bind(space)
    .bind(account)
    .fetch_optional(tx)
    .await
}

/// Whether the owner lets the provider of this account have the words of the log.
async fn goes_to(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    (artifact, account): (&str, &str),
) -> Result<bool> {
    let provider = provider(tx, space, account).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM logs_go_to WHERE space=? AND project=? AND artifact=?
            AND provider=? AND ended_at IS NULL)",
    )
    .bind(space)
    .bind(project)
    .bind(artifact)
    .bind(provider)
    .fetch_one(tx)
    .await
}

/// Whether this account may start by itself for it, as it is set now. What it has left is asked at each
/// start.
async fn may_ever(tx: &mut SqliteConnection, space: &str, account: &str) -> Result<bool> {
    let policy = stored_policy(tx, space, account).await?;
    let policy = policy.map(|policy| RoutePolicy {
        budget: match policy.budget {
            Budget::Spent => Budget::Left,
            other => other,
        },
        ..policy
    });
    let answer = policy.map(|policy| policy.evaluate(Trigger::LogsBeforeStep, Pace::Runs));
    Ok(answer == Some(Disposition::EligibleForDispatch))
}

/// With the approval that lets a flag open. `false` if this agent may not read this log.
pub(crate) async fn begin(
    tx: &mut SqliteConnection,
    space: &str,
    (project, rollout): (&str, &str),
    reader: LogReader<'_>,
) -> Result<bool> {
    let Agent { account, asks } = reader.agent;
    let of = (reader.artifact, &**account);
    if !may_ever(tx, space, account).await? || !goes_to(tx, space, project, of).await? {
        return Ok(false);
    }
    let phase = new_id(tx, "p").await?;
    sqlx::query(
        "INSERT INTO phases(space,id,rollout,position,name,purpose,proof,read_only,skills)
        VALUES (?,?,?,0,?,'','',1,'[]')",
    )
    .bind(space)
    .bind(&phase)
    .bind(rollout)
    .bind(NAME)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO log_readers(space,rollout,phase,artifact,account,model,effort,known_as,person,sign_outs)
        SELECT ?1,?2,?3,?4,?5,?6,?7,?8,observed_person,iif(signed_out IS 1,NULL,sign_outs)
        FROM accounts WHERE space=?1 AND id=?5",
    )
    .bind(space)
    .bind(rollout)
    .bind(phase)
    .bind(reader.artifact)
    .bind(account)
    .bind(&asks.model)
    .bind(&asks.effort)
    .bind(reader.known_as)
    .execute(tx)
    .await?;
    Ok(true)
}

/// The agent of one flag.
pub(crate) struct Reader {
    space: String,
    rollout: String,
    phase: String,
    artifact: String,
    account: String,
    asks: Asks,
    pub waits_since: Option<i64>,
    pub kept: bool,
    recognises_return: bool,
    sign_in_notice: Option<&'static str>,
}

pub(crate) enum Stop {
    Limit,
    Busy,
    Owner(String),
    Blocked(String),
}

impl Reader {
    pub async fn read(
        tx: &mut SqliteConnection,
        space: &str,
        rollout: &str,
    ) -> Result<Option<Self>> {
        type Row = (
            String,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<i64>,
            bool,
            bool,
            bool,
            bool,
        );
        let row: Option<Row> = sqlx::query_as(concat!(
            "SELECT l.phase,l.artifact,l.account,l.model,l.effort,l.waits_since,l.kept,
            l.person IS NOT NULL OR l.known_as IS NOT NULL, l.sign_outs IS NULL, NOT ",
            crate::beforehand::confirmed_sign_in!("a", "l.person", "l.sign_outs", "l.known_as"),
            " FROM log_readers l JOIN accounts a ON a.space=l.space AND a.id=l.account
            WHERE l.space=? AND l.rollout=?"
        ))
        .bind(space)
        .bind(rollout)
        .fetch_optional(tx)
        .await?;
        Ok(row.map(
            |(
                phase,
                artifact,
                account,
                model,
                effort,
                waits_since,
                kept,
                recognises_return,
                earlier,
                changed,
            )| Self {
                recognises_return,
                sign_in_notice: crate::beforehand::sign_in_notice(changed, earlier),
                space: space.into(),
                rollout: rollout.into(),
                phase,
                artifact,
                account,
                asks: Asks { model, effort },
                waits_since,
                kept,
            },
        ))
    }

    async fn used(&self, tx: &mut SqliteConnection) -> Result<i64> {
        sqlx::query_scalar("SELECT count(generation) FROM log_readings WHERE space=? AND rollout=?")
            .bind(&self.space)
            .bind(&self.rollout)
            .fetch_one(tx)
            .await
    }

    /// What is known of the logs of this step, which is a share and since when it counts. An agent that is
    /// gone without an answer could not tell, whatever the reason.
    pub async fn known(
        &self,
        tx: &mut SqliteConnection,
        (share, since): (f64, i64),
        most: i64,
        now: i64,
    ) -> Result<Logs> {
        sqlx::query(
            "UPDATE log_readings AS g SET says='cannot_tell', at=?3,
                words=coalesce((SELECT nullif(r.detail,'') FROM runs r WHERE r.space=g.space
                    AND r.phase=?4 AND r.generation=g.generation),'It ended without an answer.')
            WHERE space=?1 AND rollout=?2 AND says IS NULL AND NOT EXISTS (SELECT 1 FROM workers w
                WHERE w.space=g.space AND w.phase=?4 AND w.generation=g.generation
                AND w.state='active')",
        )
        .bind(&self.space)
        .bind(&self.rollout)
        .bind(now)
        .bind(&self.phase)
        .execute(&mut *tx)
        .await?;
        let last: Option<(Option<String>, i64, i64, i64)> = sqlx::query_as(
            "SELECT says,read_to,at,tries FROM log_readings
            WHERE space=? AND rollout=? AND share=? AND since=? ORDER BY number DESC LIMIT 1",
        )
        .bind(&self.space)
        .bind(&self.rollout)
        .bind(share)
        .bind(since)
        .fetch_optional(&mut *tx)
        .await?;
        Ok(Logs {
            found: false,
            last: last.map(|(says, until, at, tries)| Read {
                says: said(says.as_deref()),
                until,
                at,
                tries,
            }),
            waits_since: self.waits_since,
            left: most - self.used(tx).await?,
        })
    }

    /// What an agent begins with now, or why none may.
    pub async fn may_begin<'a>(
        &self,
        tx: &mut SqliteConnection,
        project: &str,
        fetched: &Fetched<'a>,
    ) -> Result<std::result::Result<MayStart<'a>, String>> {
        let agent = match fetched.agent {
            Ok((agent, _)) => agent,
            Err(why) => return Ok(Err(why.into())),
        };
        Ok(self
            .may_dispatch(tx, project, agent.policy)
            .await?
            .map(|()| agent)
            .map_err(|stop| match stop {
                Stop::Limit => "The account of the agent that reads them is at its limit.".into(),
                Stop::Busy => {
                    "Orchard has not confirmed yet that the agent before it ended.".into()
                }
                Stop::Owner(why) | Stop::Blocked(why) => why,
            }))
    }

    pub(crate) async fn may_dispatch(
        &self,
        tx: &mut SqliteConnection,
        project: &str,
        policy: RoutePolicy,
    ) -> Result<std::result::Result<(), Stop>> {
        if let Some(why) = crate::artifacts::place_rest_in(tx, &self.space, &self.artifact).await? {
            return Ok(Err(Stop::Owner(why.into())));
        }
        let of = (&*self.artifact, &*self.account);
        if !goes_to(tx, &self.space, project, of).await? {
            let why = "You took back that these logs go to the agent that reads them.";
            return Ok(Err(Stop::Blocked(why.into())));
        }
        if let Some(notice) = self.sign_in_notice {
            let why = format!("{notice} Check who is signed in and allow the reader again.");
            return Ok(Err(if self.recognises_return {
                Stop::Blocked(why)
            } else {
                Stop::Owner(why)
            }));
        }
        let trigger = Trigger::LogsBeforeStep;
        let account = &self.account;
        let may = dispatch(
            tx,
            &self.space,
            account,
            policy,
            trigger,
            For::Phase(&self.phase),
        )
        .await?;
        if may != Some(Disposition::EligibleForDispatch) {
            let why = "The account of the agent that reads them may not start by itself now.";
            return Ok(Err(Stop::Blocked(why.into())));
        }
        if limits(&mut *tx, &self.space, 0)
            .await?
            .holds(account, None, self.asks.model.as_deref())
        {
            return Ok(Err(Stop::Limit));
        }
        let newest = Newest::read(tx, &self.space, &self.phase, account).await?;
        Ok(match newest.settled && newest.is_proven {
            true => Ok(()),
            false => Err(Stop::Busy),
        })
    }

    /// Writes down that somebody wanted to hear it. If one may begin, that is an agent, which the Host has
    /// to launch.
    pub async fn begin(
        &self,
        tx: &mut SqliteConnection,
        (share, since): (f64, i64),
        read: Read,
        agent: std::result::Result<MayStart<'_>, &str>,
    ) -> Result<Option<Handed>> {
        let handed = match agent {
            Err(_) => None,
            Ok(agent) => {
                let newest = Newest::read(tx, &self.space, &self.phase, &self.account).await?;
                let order = Order {
                    account: &self.account,
                    publication: 0,
                    plan: 0,
                    pause: PauseShown::default(),
                    policy: agent.policy,
                    reach: agent.reach,
                    asks: &self.asks,
                };
                let (last, base) = (newest.worker.as_ref(), agent.base);
                Some(next_run(tx, &self.space, &self.phase, last, base, &order, true).await?)
            }
        };
        sqlx::query(
            "INSERT INTO log_readings(space,rollout,number,share,since,read_to,generation,says,words,
                at,tries)
            SELECT ?1,?2,coalesce(max(number),0)+1,?3,?4,?5,?6,?7,?8,?9,?10 FROM log_readings
            WHERE space=?1 AND rollout=?2",
        )
        .bind(&self.space)
        .bind(&self.rollout)
        .bind(share)
        .bind(since)
        .bind(read.until)
        .bind(handed.as_ref().map(|handed| handed.worker.generation))
        .bind(agent.err().map(|_| "cannot_tell"))
        .bind(agent.err().unwrap_or_default())
        .bind(read.at)
        .bind(read.tries)
        .execute(tx)
        .await?;
        Ok(handed)
    }

    pub async fn waits(&self, tx: &mut SqliteConnection, since: Option<i64>) -> Result<()> {
        sqlx::query("UPDATE log_readers SET waits_since=? WHERE space=? AND rollout=?")
            .bind(since)
            .bind(&self.space)
            .bind(&self.rollout)
            .execute(tx)
            .await?;
        Ok(())
    }

    pub async fn view(self, tx: &mut SqliteConnection) -> Result<LogsView> {
        let used = self.used(tx).await?;
        let reads: Option<i64> = sqlx::query_scalar(
            "SELECT generation FROM workers WHERE space=? AND phase=? AND state='active'",
        )
        .bind(&self.space)
        .bind(&self.phase)
        .fetch_optional(&mut *tx)
        .await?;
        let place_rest = crate::artifacts::place_rest_in(tx, &self.space, &self.artifact).await?;
        let readings: Vec<(f64, Option<String>, String, i64)> = sqlx::query_as(
            "SELECT share,says,words,at FROM log_readings WHERE space=? AND rollout=?
            ORDER BY number DESC LIMIT ?",
        )
        .bind(&self.space)
        .bind(&self.rollout)
        .bind(MOST_SHOWN)
        .fetch_all(tx)
        .await?;
        let readings = readings.into_iter();
        Ok(LogsView {
            place_rest,
            sign_in_notice: self.sign_in_notice,
            used,
            reads: reads.map(|generation| Worker {
                space: self.space,
                phase: self.phase,
                generation,
            }),
            readings: readings
                .map(|(share, says, words, at)| ReadingView {
                    share,
                    says: said(says.as_deref()),
                    words,
                    at,
                })
                .collect(),
            artifact: self.artifact,
            agent: Agent {
                account: self.account,
                asks: self.asks,
            },
        })
    }
}

impl Store {
    /// The one answer of an agent that read the logs, which ends its run. `false` if nothing of this run
    /// counts any more: another step, a flag that is off, or its time is up.
    pub async fn answer_logs(
        &self,
        worker: &Worker,
        says: Says,
        words: &str,
        now: i64,
    ) -> Result<bool> {
        let name = SAYS.iter().find(|(known, _)| *known == says);
        let name = name
            .ok_or_else(|| Error::Decode("this is no answer".into()))?
            .1;
        let mut tx = self.write().await?;
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(false);
        }
        let kept = sqlx::query(
            "UPDATE log_readings SET says=?1, words=?2, at=?3 WHERE space=?4 AND generation=?6
            AND says IS NULL AND rollout=(SELECT rollout FROM log_readers WHERE space=?4 AND phase=?5)",
        )
        .bind(name)
        .bind(words)
        .bind(now)
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .execute(&mut *tx)
        .await?;
        if kept.rows_affected() == 0 {
            return Ok(false);
        }
        if says == Says::Found {
            sqlx::query(
                "UPDATE rollouts SET found=?1 WHERE space=?2
                AND id=(SELECT rollout FROM log_readers WHERE space=?2 AND phase=?3)",
            )
            .bind(words)
            .bind(&worker.space)
            .bind(&worker.phase)
            .execute(&mut *tx)
            .await?;
        }
        close_run(&mut tx, worker, Ending::Finished).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// What this agent said, also after its run ended. `None` without an answer.
    pub async fn said_of_logs(&self, worker: &Worker) -> Result<Option<Says>> {
        let name: Option<Option<String>> = sqlx::query_scalar(
            "SELECT g.says FROM log_readings g JOIN log_readers l USING (space,rollout)
            WHERE g.space=? AND l.phase=? AND g.generation=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_optional(&self.0)
        .await?;
        let name = name.flatten();
        Ok(name.map(|name| said(Some(&name))))
    }

    /// A flag or its log can move while the reader is being prepared.
    pub async fn log_reader_rest(
        &self,
        worker: &Worker,
        fetched: &orchard_core::effective::Where,
    ) -> Result<Option<&'static str>> {
        let mut tx = self.0.begin().await?;
        let pair: Option<(String, String)> = sqlx::query_as(
            "SELECT r.artifact,l.artifact FROM log_readers l
            JOIN rollouts r ON r.space=l.space AND r.id=l.rollout
            WHERE l.space=? AND l.phase=? AND r.ended IS NULL",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((flag, log)) = pair else {
            return Ok(Some("The flag schedule ended."));
        };
        if let Some(why) = crate::artifacts::place_rest_in(&mut tx, &worker.space, &flag).await? {
            return Ok(Some(why));
        }
        let current = crate::artifacts::place_in(&mut tx, &worker.space, &log).await?;
        Ok(log_rest(fetched, &current))
    }

    /// Each account of this space with what it may do about this log in this project.
    pub async fn may_read_logs(
        &self,
        space: &str,
        project: &str,
        artifact: &str,
    ) -> Result<Vec<MayRead>> {
        let mut tx = self.0.begin().await?;
        let accounts: Vec<String> =
            sqlx::query_scalar("SELECT id FROM accounts WHERE space=? ORDER BY rowid")
                .bind(space)
                .fetch_all(&mut *tx)
                .await?;
        let mut all = Vec::new();
        for account in accounts {
            all.push(MayRead {
                starts_itself: may_ever(&mut tx, space, &account).await?,
                gets_them: goes_to(&mut tx, space, project, (artifact, &account)).await?,
                account,
            });
        }
        Ok(all)
    }

    /// The owner lets the provider of this account have the words of a log, for every flag of the project,
    /// or takes that back. An agent that reads it now is stopped with that.
    pub async fn let_logs_go(
        &self,
        tap: Tap<'_>,
        project: &str,
        (artifact, account): (&str, &str),
        yes: bool,
        renew_on: Option<(&str, Option<&str>)>,
        now: i64,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let what = json(&("logs go to", project, artifact, account, yes));
        let mut tx = self.write().await?;
        let touches = Touches::Project(project);
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches).await? {
            return Ok(earlier.into());
        }
        let Some(provider) = provider(&mut tx, space, account).await? else {
            return Ok(Refusal::Missing.into());
        };
        let known: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
                WHERE l.space=? AND l.artifact=? AND t.project=?)",
        )
        .bind(space)
        .bind(artifact)
        .bind(project)
        .fetch_one(&mut *tx)
        .await?;
        if !known {
            return Ok(Refusal::Missing.into());
        }
        let sql = match yes {
            true => {
                "INSERT INTO logs_go_to(space,project,artifact,provider,at,by) VALUES (?1,?2,?3,?4,?5,?6)
                ON CONFLICT DO NOTHING"
            }
            false => {
                "UPDATE logs_go_to SET ended_at=?5, ended_by=?6 WHERE space=?1 AND project=?2
                AND artifact=?3 AND provider=?4 AND ended_at IS NULL"
            }
        };
        sqlx::query(sql)
            .bind(space)
            .bind(project)
            .bind(artifact)
            .bind(&provider)
            .bind(now)
            .bind(tap.owner)
            .execute(&mut *tx)
            .await?;
        if yes && let Some((task, name)) = renew_on {
            sqlx::query(
                "UPDATE log_readers AS l SET (person,sign_outs,known_as)=(a.observed_person,a.sign_outs,?6)
                FROM accounts a, rollouts r JOIN tasks t ON t.space=r.space AND t.id=r.task
                WHERE l.space=?1 AND t.project=?2 AND l.artifact=?3 AND l.account=?4
                AND r.space=l.space AND r.id=l.rollout AND r.ended IS NULL AND r.task=?5
                AND a.space=l.space AND a.id=l.account
                AND a.signed_out IS NOT 1",
            )
            .bind(space)
            .bind(project)
            .bind(artifact)
            .bind(account)
            .bind(task)
            .bind(name)
            .execute(&mut *tx)
            .await?;
        } else if !yes {
            stop_readers(&mut tx, space, project, (artifact, &provider)).await?;
        }
        tap.record(&mut tx, &what, artifact, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}

/// Those that read this log for this provider now. The Host ends them with [`Store::hand_up_overdue`].
async fn stop_readers(
    tx: &mut SqliteConnection,
    space: &str,
    project: &str,
    (artifact, provider): (&str, &str),
) -> Result<()> {
    let which = "SELECT w.phase, w.generation FROM log_readers l
        JOIN workers w ON w.space=l.space AND w.phase=l.phase AND w.state='active'
        JOIN rollouts r ON r.space=l.space AND r.id=l.rollout
        JOIN tasks t ON t.space=r.space AND t.id=r.task
        JOIN accounts a ON a.space=l.space AND a.id=l.account
        WHERE l.space=?1 AND t.project=?2 AND l.artifact=?3
        AND a.kind || coalesce(' ' || a.by_use, '')=?4";
    for sql in [
        format!(
            "INSERT INTO run_deadlines(space,phase,generation,at)
            SELECT ?1,phase,generation,unixepoch() FROM ({which}) WHERE true
            ON CONFLICT DO UPDATE SET at=min(at,excluded.at)"
        ),
        format!(
            "UPDATE workers SET state='fenced' WHERE space=?1 AND (phase,generation) IN ({which})"
        ),
    ] {
        sqlx::query(&sql)
            .bind(space)
            .bind(project)
            .bind(artifact)
            .bind(provider)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}
