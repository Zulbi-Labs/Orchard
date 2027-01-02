//! What the owner chose for the time when an account reaches its limit, and what follows after a run on
//! a task that ended there. See [`orchard_core::limit`].

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    Disposition, Pace, Trigger,
    handoff::{Asker, Blocked},
    limit::{
        Account, Asks as AsksOwner, Ended, Over, RESETS, Starts, Step, after, backup, may_choose,
        starts,
    },
    needs_person::Action,
    phase::Status,
};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    beforehand::StartsShown,
    board::tick,
    commands::{Refusal, Tap, Tapped, Touches},
    needs_person::{About, NeedsPerson, held},
    pauses::{For, pace},
    projects::{budget_named, kind_named, stored_policy},
    read::limits,
    values::{PhaseFacts, json},
    workers::{Asks, Handed, Next, Order, Worker, hand_over, startable},
};

/// What the owner allows from now on. Everything in it was on screen.
#[derive(Clone, Copy, Debug)]
pub struct NewLimitChoice<'a> {
    pub step: Step,
    /// Where it goes on: the account itself, or the backup.
    pub onto: &'a str,
    pub asks: &'a Asks,
    /// Who is signed in to each of the two, see [`crate::ByItself::signed_in`].
    pub person: Option<&'a str>,
    pub onto_person: Option<&'a str>,
    /// The same, right after both tools were asked for it.
    pub known: KnownAs<&'a str>,
}

/// Who is signed in to the account that reached its limit, and where the work goes on, as far as their
/// tools say it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KnownAs<T> {
    pub own: Option<T>,
    pub onto: Option<T>,
}

impl KnownAs<String> {
    pub fn as_deref(&self) -> KnownAs<&str> {
        KnownAs {
            own: self.own.as_deref(),
            onto: self.onto.as_deref(),
        }
    }
}

/// The limit that a run ended at.
#[derive(Clone, Copy, Debug)]
pub struct ReachedLimit {
    /// When it resets, in Unix seconds, or [`crate::NO_RESET`].
    pub until: i64,
    pub end: AtEnd,
}

/// What held when the agent of a run ended. Its end can be written down much later, and nothing that the
/// owner allows or changes until then counts for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AtEnd {
    /// What they chose for the limit of its account.
    pub choice: Option<i64>,
    /// Only this choice needs to know the default that the tool took.
    pub lighter: bool,
    /// The version of its task's plan.
    pub plan: i64,
    /// In Unix milliseconds, to compare with a reset.
    pub at: i64,
    /// The last time of the one clock before it. Whatever the owner taps after this has a later one, also
    /// if the computer's clock is set back.
    pub order: i64,
}

/// What the owner agreed to about a run that a choice for a limit started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgreedAtLimit {
    pub choice: i64,
    /// Who was signed in there, see [`KnownAs::onto`].
    pub known: Option<String>,
    pub ended: Option<Over>,
}

/// The newest one of an account, also if it counts no more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitChoiceView {
    pub number: i64,
    pub step: Step,
    pub onto: String,
    pub asks: Asks,
    pub person: Option<String>,
    pub onto_person: Option<String>,
    /// In Unix milliseconds.
    pub at: i64,
    pub by: String,
    pub ended: Option<Over>,
}

/// What follows after the newest run of a phase, if that ended at a limit while a choice held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AfterLimitView {
    pub check_account: Option<crate::CheckSignIn>,
    pub generation: i64,
    pub step: Step,
    /// Where it goes on, or would have.
    pub account: String,
    pub asks: Asks,
    pub next: NextAfterLimit,
    /// It would go on by itself, but the owner keeps every start for a person here.
    pub needs: Option<NeedsPerson>,
    /// Nobody said when a limit resets that it waits for, so the moment in `next` is only the earliest one.
    pub guessed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextAfterLimit {
    /// By itself, not before this moment in Unix seconds. 0 is now.
    GoesOn(i64),
    /// The owner taps there. See also [`AfterLimitView::needs`].
    Taps,
    Asks(WhyAsks),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyAsks {
    Review(&'static str),
    /// They tapped "Ask me instead".
    Wanted,
    Over(Over),
    Rule(AsksOwner),
    /// The design, the task or the work before this step is another one since.
    Changed,
}

/// A phase that goes on by itself after a limit, at once or at a moment that is still to come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToGoOn {
    pub task: String,
    pub phase: String,
    /// The run that ended at the limit.
    pub generation: i64,
    pub choice: i64,
    pub step: Step,
    /// The one that reached its limit.
    pub own: String,
    /// Where it goes on.
    pub account: String,
    pub asks: Asks,
    /// Who was signed in to the two when the owner chose this.
    pub known: KnownAs<String>,
    /// See [`NextAfterLimit::GoesOn`].
    pub at: i64,
    /// That moment is still to come.
    pub waits: bool,
    /// Its project is paused.
    pub paused: bool,
    /// Something else has to happen first, such as an answer.
    pub away: bool,
}

/// A tool can round its time down, so the first moments after it can still be too early.
pub(crate) const SETTLES: i64 = 60;

/// Whether the run `n` works on the lighter model that the owner chose for the limit of its account. That is
/// the one that began because of the choice, and each later one there with the same model, such as after an
/// interrupt.
macro_rules! on_lighter {
    () => {
        "EXISTS (SELECT 1 FROM after_limits a JOIN limit_choices c ON c.number=a.choice
            WHERE a.space=n.space AND a.phase=n.phase AND a.next<=n.generation AND c.step='lighter'
            AND c.account=n.account AND c.model=n.asked_model)"
    };
}
pub(crate) use on_lighter;

// One account spans projects. Both the account and a particular model need the same history,
// including what is left after a deletion. ?1 is the space.
macro_rules! limit_facts {
    () => {
        concat!(
            "WITH plans AS (SELECT id FROM accounts WHERE space=?1 AND kind='claude' AND by_use IS NULL),
            hits AS (
                SELECT NULL AS kept, account, phase, asked_model, ended_at, detail,
                    CASE WHEN account IN plans THEN signed_in END AS person,
                    ", crate::limits::on_lighter!(), " AS lighter,
                    iif(limited_until>0 AND datetime(limited_until,'unixepoch') IS NOT NULL,
                        limited_until, unixepoch(ended_at)+3600) AS until_at,
                    limited_until<=0 OR datetime(limited_until,'unixepoch') IS NULL AS guessed,
                    (SELECT coalesce(nullif(json_group_array(DISTINCT m.model) FILTER (WHERE m.answered),'[]'),
                        -- A single recorded default names the request when nobody answered.
                        CASE WHEN n.asked_model IS NULL AND count(DISTINCT m.model)=1
                            THEN json_array(NULL,min(m.model)) END)
                        FROM run_models m WHERE m.space=n.space AND m.phase=n.phase
                        AND m.generation=n.generation) AS models
                FROM runs n WHERE space=?1 AND limited_until IS NOT NULL
                UNION ALL
                SELECT rowid, account, NULL, asked_model, at, 'Usage limit reached.', signed_in, lighter, until_at, guessed, models
                FROM plan_limits WHERE space=?1 AND until_at IS NOT NULL),
            worked AS (
                SELECT account, phase, asked_model, started_at,
                    CASE WHEN account IN plans THEN signed_in END AS person,
                    (SELECT json_group_array(DISTINCT m.model) FROM run_models m WHERE m.space=n.space
                        AND m.phase=n.phase AND m.generation=n.generation AND m.answered) AS models,
                    ", crate::limits::on_lighter!(), " AS lighter FROM runs n WHERE space=?1 AND ending IN ('asked','finished')
                -- A Lead that did not start never used the account.
                AND n.reason IS NOT 'not_started'
                UNION ALL
                SELECT account, NULL, asked_model, at, signed_in, models, lighter
                FROM plan_limits WHERE space=?1 AND until_at IS NULL) "
        )
    };
}
pub(crate) use limit_facts;

// A guess can arrive after deletion but before a named reset. Keep that reset until
// the last guess it suppresses has passed too, including the minute for continuations.
macro_rules! needed {
    () => {
        concat!(
            crate::limits::limit_facts!(),
            ", needed AS (SELECT * FROM hits h WHERE h.until_at>unixepoch()-?2
                OR NOT h.guessed AND EXISTS (SELECT 1 FROM hits g WHERE g.account=h.account
                    AND g.person IS h.person AND g.guessed AND g.until_at>unixepoch()-?2 AND unixepoch(g.ended_at)<h.until_at)) "
        )
    };
}

pub(crate) use needed;

// A substitute never proves a requested name. A success on the tool's own
// choice proves that choice (NULL) as well as each model that answered.
macro_rules! recoveries {
    () => {
        concat!(
            crate::limits::needed!(),
            ", tried AS MATERIALIZED (SELECT h.*,
                coalesce(nullif(h.models,'[]'),json_array(h.asked_model)) AS hit_models,
                (SELECT json_group_array(DISTINCT m.value)
                    FROM worked w, json_each(CASE WHEN w.asked_model IS NULL
                        THEN json_insert(coalesce(w.models,'[]'),'$[#]',NULL)
                        ELSE coalesce(nullif(w.models,'[]'),json_array(w.asked_model)) END) m
                    WHERE w.account=h.account AND w.person IS h.person AND w.started_at>h.ended_at
                    AND (h.person IS NOT NULL OR h.account NOT IN plans)) AS proven
                FROM needed h),
            scoped AS (SELECT t.*, EXISTS (SELECT 1 FROM json_each(t.hit_models) WHERE value IS NULL) AS own
                FROM tried t),
            recovery AS (SELECT s.*,
                -- A working default proves the tool's choice. The converse need not hold.
                CASE WHEN s.own AND EXISTS (SELECT 1 FROM json_each(s.hit_models) m
                    JOIN json_each(s.proven) p ON p.value=m.value)
                    THEN json_insert(s.proven,'$[#]',NULL) ELSE s.proven END AS free
                FROM scoped s) "
        )
    };
}
pub(crate) use recoveries;

pub(crate) async fn expire(tx: &mut SqliteConnection) -> Result<()> {
    let spaces: Vec<String> = sqlx::query_scalar("SELECT DISTINCT space FROM plan_limits")
        .fetch_all(&mut *tx)
        .await?;
    for space in spaces {
        sqlx::query(concat!(
            needed!(),
            "DELETE FROM plan_limits AS l WHERE space=?1 AND CASE WHEN until_at IS NULL THEN
                NOT EXISTS (SELECT 1 FROM needed h WHERE h.account=l.account AND h.ended_at<l.at)
            ELSE rowid NOT IN (SELECT kept FROM needed WHERE kept IS NOT NULL) END"
        ))
        .bind(space)
        .bind(SETTLES)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Use the IDs that deletion will remove. A log reader belongs to its project only through a rollout.
pub(crate) async fn keep(tx: &mut SqliteConnection, space: &str, ids: &str) -> Result<()> {
    expire(tx).await?;
    sqlx::query(concat!(
        needed!(),
        ", own AS (SELECT value FROM json_each(?3))
        INSERT INTO plan_limits(space,account,asked_model,models,at,until_at,guessed,lighter,signed_in)
        SELECT ?1, account, asked_model, models, ended_at, until_at, guessed, lighter, person
        FROM needed WHERE phase IN own
        UNION ALL
        SELECT ?1, w.account, w.asked_model, w.models, max(w.started_at), NULL, 0, w.lighter, w.person
        FROM worked w WHERE w.phase IN own AND EXISTS (SELECT 1 FROM needed h
            WHERE h.account=w.account AND h.person IS w.person AND h.ended_at<w.started_at)
        GROUP BY w.account, w.person, w.models, w.asked_model, w.lighter"
    ))
    .bind(space)
    .bind(SETTLES)
    .bind(ids)
    .execute(tx)
    .await?;
    Ok(())
}

impl Store {
    /// The owner chooses what follows at the limit of this account, or with `None` that they are asked.
    /// `shown` is the choice that was on screen. It counts for runs that end after this.
    pub async fn choose_at_limit(
        &self,
        tap: Tap<'_>,
        account: &str,
        shown: StartsShown,
        new: Option<NewLimitChoice<'_>>,
    ) -> Result<Tapped<()>> {
        let told = new.map(|new| {
            let who = (new.person, new.onto_person);
            (new.step.name(), new.onto, new.asks, who)
        });
        let what = json(&("at limit", account, (shown.number, shown.holds), told));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let Some(from) = read_account(&mut tx, tap.space, account).await? else {
            return Ok(Refusal::Missing.into());
        };
        let newest = choices(&mut tx, tap.space).await?.remove(account);
        let now = newest.map_or(StartsShown::default(), |one| StartsShown {
            number: one.number,
            holds: one.ended.is_none(),
        });
        if now != shown {
            return Ok(Refusal::Outdated.into());
        }
        let ended = sqlx::query(
            "UPDATE limit_choices SET ended='taken_back' WHERE number=? AND ended IS NULL",
        );
        ended.bind(now.number).execute(&mut *tx).await?;
        if let Some(new) = new {
            if may_choose(from).is_err() {
                return Ok(Refusal::Handoff(Blocked::Denied).into());
            }
            let fits = match new.step {
                Step::Backup => {
                    let Some(to) = read_account(&mut tx, tap.space, new.onto).await? else {
                        return Ok(Refusal::Missing.into());
                    };
                    new.onto != account && backup(from, to).is_ok()
                }
                Step::Lighter => new.onto == account && new.asks.model.is_some(),
                Step::Reset => new.onto == account && *new.asks == Asks::NOTHING,
            };
            if !fits {
                return Ok(Refusal::Handoff(Blocked::Denied).into());
            }
            let at = tick(&mut tx).await?;
            sqlx::query(
                "INSERT INTO limit_choices(space,account,step,onto,model,effort,person,onto_person,
                    known_as,onto_known_as,at,by)
                VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
            )
            .bind(tap.space)
            .bind(account)
            .bind(new.step.name())
            .bind(new.onto)
            .bind(&new.asks.model)
            .bind(&new.asks.effort)
            .bind(new.person)
            .bind(new.onto_person)
            .bind(new.known.own)
            .bind(new.known.onto)
            .bind(at)
            .bind(tap.owner)
            .execute(&mut *tx)
            .await?;
        }
        tap.record(&mut tx, &what, account, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// What holds now for a run whose agent ends at this moment.
    pub async fn at_the_end(&self, worker: &Worker) -> Result<AtEnd> {
        let (choice, lighter, plan, at, order) = sqlx::query_as(
            "SELECT c.number, c.step IS 'lighter',
                coalesce((SELECT version FROM plans v JOIN phases p USING(space,task)
                    WHERE p.space=r.space AND p.id=r.phase), 0),
                CAST(unixepoch('subsec')*1000 AS INTEGER), coalesce((SELECT last FROM clock), 0)
            FROM runs r LEFT JOIN limit_choices c ON c.space=r.space AND c.account=r.account
                AND c.ended IS NULL
            WHERE r.space=? AND r.phase=? AND r.generation=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&self.0)
        .await?;
        Ok(AtEnd {
            choice,
            lighter,
            plan,
            at,
            order,
        })
    }

    /// If the owner's choice for a limit started this run.
    pub async fn agreed_at_limit(&self, worker: &Worker) -> Result<Option<AgreedAtLimit>> {
        let row = sqlx::query(
            "SELECT c.number, c.onto_known_as, c.ended, c.sign_in_end FROM after_limits a
            JOIN limit_choices c ON c.number=a.choice
            WHERE a.space=? AND a.phase=? AND a.next=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_optional(&self.0)
        .await?;
        let read = |row: SqliteRow| {
            Ok(AgreedAtLimit {
                choice: row.try_get("number")?,
                known: row.try_get("onto_known_as")?,
                ended: over_of(&row)?,
            })
        };
        row.map(read).transpose()
    }

    /// Something that the owner agreed to is not so any more, so this choice counts no more.
    pub async fn limit_choice_is_over(&self, choice: i64, why: Over) -> Result<()> {
        let mut tx = self.write().await?;
        end(&mut tx, choice, why).await?;
        tx.commit().await
    }

    /// The tool of this run's account said who is signed in when it was asked for it. The same as
    /// [`Store::runs_for`], for the tools that say it only then.
    pub async fn runs_known_as(&self, worker: &Worker, known: &str, separate: bool) -> Result<()> {
        let mut tx = self.write().await?;
        // Preparing a new conversation cannot replace the name on the permission.
        sqlx::query("UPDATE runs SET allowed_as=? WHERE space=? AND phase=? AND generation=? AND allowed_as IS NULL")
            .bind(separate.then_some(known))
            .bind(&worker.space)
            .bind(&worker.phase)
            .bind(worker.generation)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE limit_choices SET ended='person' WHERE space=?1 AND ended IS NULL AND EXISTS
                (SELECT 1 FROM runs r WHERE r.space=?1 AND r.phase=?2 AND r.generation=?3
                AND (r.account=limit_choices.account AND limit_choices.known_as IS NOT ?4
                    OR r.account=limit_choices.onto AND limit_choices.onto_known_as IS NOT ?4))",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .bind(known)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// The moments after `since` at which a limit resets for work that ended there, or at which such work
    /// goes on by itself, each with its task. In Unix seconds, the first one first. Nobody else tells the
    /// Host of them. The limits of all runs on the account count, also of a thread, because the page waits for
    /// the longest one. A pause or a start that needs a person changes nothing: an open page says what goes on
    /// once that ends.
    pub async fn moments_after_limits(
        &self,
        space: &str,
        since: i64,
    ) -> Result<Vec<(i64, String)>> {
        let mut tx = self.0.begin().await?;
        let resets: Vec<(i64, String)> = sqlx::query_as(concat!(
            limit_facts!(),
            "SELECT DISTINCT h.until_at, p.task FROM hits h
                JOIN runs r ON r.space=?1 AND r.account=h.account AND r.limited_until IS NOT NULL
                JOIN phases p ON p.space=r.space AND p.id=r.phase
                WHERE h.until_at>?2 AND p.task IS NOT NULL"
        ))
        .bind(space)
        .bind(since)
        .fetch_all(&mut *tx)
        .await?;
        let all = read(&mut tx, space, None, None).await?.into_iter();
        let goes_on = all.filter_map(|one| {
            let at = one.may_go_on().filter(|at| *at > since)?;
            Some((at, one.task))
        });
        let all: BTreeSet<_> = goes_on.chain(resets).collect();
        Ok(all.into_iter().collect())
    }

    /// After this run the owner is asked, whatever they chose for its account.
    pub async fn ask_after_limit(
        &self,
        tap: Tap<'_>,
        phase: &str,
        generation: i64,
    ) -> Result<Tapped<()>> {
        let what = json(&("ask after limit", phase, generation));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Phase(phase)).await? {
            return Ok(earlier.into());
        }
        let Some(facts) = PhaseFacts::read(&mut tx, tap.space, phase).await? else {
            return Ok(Refusal::Missing.into());
        };
        let asked = sqlx::query(
            "UPDATE after_limits SET asked_by=? WHERE space=? AND phase=? AND generation=?
            AND next IS NULL AND asked_by IS NULL AND asks IS NULL",
        )
        .bind(tap.owner)
        .bind(tap.space)
        .bind(phase)
        .bind(generation)
        .execute(&mut *tx)
        .await?;
        if asked.rows_affected() == 0 || facts.generation != generation {
            return Ok(Refusal::Outdated.into());
        }
        tap.record(&mut tx, &what, phase, facts.is_for.project())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The phases that go on by themselves now, because the owner chose that for the limit. The Host
    /// continues each with [`Store::go_on_after_limit`], which looks at everything again.
    pub async fn to_go_on(&self, space: &str) -> Result<Vec<ToGoOn>> {
        let mut tx = self.0.begin().await?;
        let mut all = due(&mut tx, space, None).await?;
        all.retain(|one| !one.waits);
        Ok(all)
    }

    /// The same phases of this project that wait only for the end of its pause, or for a moment after
    /// that. The page names them before the tap that ends it.
    pub async fn goes_on_after_pause(&self, space: &str, project: &str) -> Result<Vec<ToGoOn>> {
        let mut tx = self.0.begin().await?;
        let mut all = vec![];
        for one in due(&mut tx, space, Some(project)).await? {
            let policy = stored_policy(&mut tx, space, &one.account).await?;
            let may = policy.map(|policy| policy.evaluate(Trigger::AfterLimit, Pace::Runs));
            if may == Some(Disposition::EligibleForDispatch) {
                all.push(one);
            }
        }
        Ok(all)
    }

    /// Start the run that follows `one`, and mark that as used in the same step. `known` is who is
    /// signed in to the two accounts now, asked as for the choice.
    pub async fn go_on_after_limit(
        &self,
        space: &str,
        one: &ToGoOn,
        order: Order<'_>,
        known: KnownAs<&str>,
    ) -> Result<std::result::Result<Handed, Refusal>> {
        let phase = &*one.phase;
        let mut tx = self.write().await?;
        let found = read(&mut tx, space, None, Some(phase)).await?;
        let Some(row) = found.into_iter().next() else {
            return Ok(Err(Refusal::Outdated));
        };
        let same = (row.generation, row.choice) == (one.generation, one.choice)
            && (&*row.account, &row.asks) == (order.account, order.asks);
        if !same {
            return Ok(Err(Refusal::Outdated));
        }
        match pace(&mut tx, space, For::Phase(phase), None).await? {
            Pace::Paused => return Ok(Err(Refusal::Handoff(Blocked::Paused))),
            Pace::NeedsPerson => return Ok(Err(Refusal::Handoff(Blocked::NeedsPerson))),
            Pace::Runs => {}
        }
        let now = seconds(&mut tx).await?;
        match row.next() {
            NextAfterLimit::GoesOn(at) if at <= now => {}
            _ => return Ok(Err(Refusal::Outdated)),
        }
        // A tool can name a person only when asked for a limit. The Host asks
        // both accounts again, but a later sign-out still takes precedence.
        let signed_out: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE space=? AND id IN (?,?) AND signed_out=1)",
        )
        .bind(space)
        .bind(&row.own)
        .bind(&row.account)
        .fetch_one(&mut *tx)
        .await?;
        if row.check_account.is_some() || signed_out {
            return Ok(Err(Refusal::Outdated));
        }
        if row.known.as_deref() != known {
            end(&mut tx, row.choice, Over::Person).await?;
            tx.commit().await?;
            return Ok(Err(Refusal::Handoff(Blocked::AskOwner)));
        }
        // The other checks are about where it goes on.
        let own = read_account(&mut tx, space, &row.own).await?;
        if own.is_none_or(|own| may_choose(own).is_err()) {
            return Ok(Err(Refusal::Handoff(Blocked::Denied)));
        }
        let facts = match startable(&mut tx, space, phase, &order).await? {
            Ok(facts) => facts,
            Err(refusal) => return Ok(Err(refusal)),
        };
        // First, because the start asks whether it is such a one.
        sqlx::query(
            "UPDATE after_limits SET next=generation+1 WHERE space=? AND phase=? AND generation=?",
        )
        .bind(space)
        .bind(phase)
        .bind(row.generation)
        .execute(&mut *tx)
        .await?;
        let old = Worker {
            space: space.into(),
            phase: phase.into(),
            generation: row.generation,
        };
        Ok(
            match hand_over(&mut tx, &old, Asker::Limit, &order, facts).await? {
                Next::Handed(handed) => {
                    tx.commit().await?;
                    Ok(handed)
                }
                Next::Blocked(why) => Err(Refusal::Handoff(why)),
                Next::NotFenced => Err(Refusal::Outdated),
                Next::Refused(refusal) => Err(refusal),
            },
        )
    }
}

async fn seconds(tx: &mut SqliteConnection) -> Result<i64> {
    sqlx::query_scalar("SELECT unixepoch()").fetch_one(tx).await
}

async fn end(tx: &mut SqliteConnection, choice: i64, why: Over) -> Result<()> {
    // Earlier databases constrain ended to the original six reasons.
    let detail = matches!(why, Over::Earlier | Over::SignedOut).then_some(why.name());
    sqlx::query("UPDATE limit_choices SET ended=?,sign_in_end=? WHERE number=? AND ended IS NULL")
        .bind(if detail.is_some() {
            Over::Person.name()
        } else {
            why.name()
        })
        .bind(detail)
        .bind(choice)
        .execute(tx)
        .await?;
    Ok(())
}

/// A run on this account works for `signed_in`. What the owner chose while somebody else was signed in
/// counts no more, also once that person is back.
pub(crate) async fn runs_for(
    tx: &mut SqliteConnection,
    worker: &Worker,
    signed_in: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE limit_choices SET ended='person' WHERE space=?1 AND ended IS NULL AND EXISTS
            (SELECT 1 FROM runs r WHERE r.space=?1 AND r.phase=?2 AND r.generation=?3
            AND (r.account=limit_choices.account AND limit_choices.person IS NOT ?4
                OR r.account=limit_choices.onto AND limit_choices.onto_person IS NOT ?4))",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .bind(signed_in)
    .execute(tx)
    .await?;
    Ok(())
}

async fn read_account(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
) -> Result<Option<Account>> {
    let row: Option<(String, bool, bool, String, bool)> = sqlx::query_as(
        "SELECT kind, by_use IS NOT NULL, EXISTS (SELECT 1 FROM plugin_accounts p
            WHERE p.space=a.space AND p.account=a.id), budget, balanced
        FROM accounts a WHERE space=? AND id=?",
    )
    .bind(space)
    .bind(account)
    .fetch_optional(tx)
    .await?;
    Ok(row.map(|(kind, by_use, plugin, budget, balanced)| Account {
        kind: kind_named(&kind),
        by_use,
        plugin,
        budget: budget_named(&budget),
        balanced,
    }))
}

/// The newest choice of each account that ever had one.
pub(crate) async fn choices(
    tx: &mut SqliteConnection,
    space: &str,
) -> Result<BTreeMap<String, LimitChoiceView>> {
    let rows = sqlx::query(
        "SELECT *, model AS asked_model, effort AS asked_effort FROM limit_choices
        WHERE number IN (SELECT max(number) FROM limit_choices WHERE space=? GROUP BY account)",
    )
    .bind(space)
    .fetch_all(tx)
    .await?;
    let read = |row: &SqliteRow| {
        let one = LimitChoiceView {
            number: row.try_get("number")?,
            step: step_of(row, "step")?.expect("the table has a step"),
            onto: row.try_get("onto")?,
            asks: Asks::from(row)?,
            person: row.try_get("person")?,
            onto_person: row.try_get("onto_person")?,
            at: row.try_get("at")?,
            by: row.try_get("by")?,
            ended: over_of(row)?,
        };
        Ok((row.try_get("account")?, one))
    };
    rows.iter().map(read).collect()
}

/// The schema allows no other words. If one appears anyway, the strictest answer holds.
fn step_of(row: &SqliteRow, column: &str) -> Result<Option<Step>> {
    let name: Option<&str> = row.try_get(column)?;
    Ok(name.map(|name| Step::named(name).unwrap_or(Step::Reset)))
}

fn over_of(row: &SqliteRow) -> Result<Option<Over>> {
    let name: Option<&str> = row.try_get("sign_in_end")?;
    let name = name.or(row.try_get("ended")?);
    Ok(name.map(|name| Over::named(name).unwrap_or(Over::TakenBack)))
}

/// Codex can name the model that answered instead of the default. Only a recorded request
/// proves what it took by default. Older Hosts could allow a retry before that name arrived,
/// so check pending decisions too, without undoing any reason to ask.
macro_rules! same_model {
    () => {
        "(r.asked_model IS c.model OR r.asked_model IS NULL AND (
            EXISTS (SELECT 1 FROM run_models m WHERE m.space=r.space AND m.phase=r.phase
                AND m.generation=r.generation AND m.model=c.model)
            OR EXISTS (SELECT 1 FROM accounts k WHERE k.space=r.space AND k.id=r.account AND k.kind='codex')
                AND NOT EXISTS (SELECT 1 FROM run_models m WHERE m.space=r.space AND m.phase=r.phase
                    AND m.generation=r.generation AND m.answered=0 AND m.model<>''
                    AND (r.new_agent IS NOT 'stuck' OR m.model=(SELECT t.model FROM conversations t
                        WHERE t.space=r.space AND t.phase=r.phase AND t.began=r.generation)))))"
    };
}

/// Only the start itself says why this worker followed the last one.
pub(crate) async fn continued(tx: &mut SqliteConnection, old: &Worker) -> Result<()> {
    sqlx::query(
        "UPDATE after_limits SET continued=?3+1 WHERE space=?1 AND phase=?2
        AND coalesce(continued,next)=?3",
    )
    .bind(&old.space)
    .bind(&old.phase)
    .bind(old.generation)
    .execute(tx)
    .await?;
    Ok(())
}

/// An earlier Host could already have scheduled another switch after news or an answer.
/// Recover the chain up to the latest worker, also for a run that has not ended yet.
/// Where an approval and news could both have started it on the same account, ask.
pub(crate) async fn ask_if_stepped(tx: &mut SqliteConnection) -> Result<()> {
    sqlx::query(concat!(
        "WITH taps AS (SELECT c.space, c.about, ", crate::workers::start_tap!(), " AS what
            FROM commands c WHERE json_valid(c.what) AND EXISTS (SELECT 1 FROM after_limits a
                WHERE a.space=c.space AND a.phase=c.about AND a.next IS NOT NULL)),
        continued_runs(space,phase,generation) AS (
            SELECT space, phase, started FROM interrupts WHERE started IS NOT NULL
            UNION
            SELECT w.space, w.phase, w.generation FROM news_waits n
            JOIN workers w ON w.space=n.space AND w.phase=n.phase AND w.generation=n.generation+1
            JOIN runs old ON old.space=n.space AND old.phase=n.phase AND old.generation=n.generation
            JOIN runs r ON r.space=w.space AND r.phase=w.phase AND r.generation=w.generation
            WHERE n.by_news AND w.automatic AND old.account=r.account
            UNION
            SELECT w.space, w.phase, w.generation FROM beforehand_phases s JOIN beforehand b USING(number)
            JOIN workers w ON w.space=s.space AND w.phase=s.phase AND w.generation=s.follows+1
            WHERE b.answers IS NOT NULL AND NOT w.automatic
            EXCEPT
            SELECT space, about, (what->>'$[1][0]')+1 FROM taps
            WHERE json_valid(what) AND what->>'$[0][0]'='resume')
        UPDATE after_limits AS a SET continued=w.generation FROM workers w
        WHERE w.space=a.space AND w.phase=a.phase AND w.state<>'replaced' AND w.generation>a.next
        AND w.generation-a.next=(SELECT count(*) FROM continued_runs i WHERE i.space=a.space
            AND i.phase=a.phase AND i.generation>a.next AND i.generation<=w.generation)"
    ))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE after_limits AS pending SET choice=a.choice, asks='stepped'
        FROM after_limits a JOIN limit_choices c ON c.number=a.choice
        WHERE pending.space=a.space AND pending.phase=a.phase AND pending.generation=a.continued
        AND c.step IN ('lighter','backup') AND pending.next IS NULL
        AND pending.asks IS NULL AND pending.asked_by IS NULL",
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// A run ended at the limit of its account. If a choice held there then and still does, write down which
/// one, and whether it can follow at all. That never changes again: otherwise a phase that said "it asks
/// you" could start by itself hours later.
///
/// A run that went to a lighter model or a backup because of a limit is asked about whatever holds at the
/// account where it ended, so the choice that sent it there stands beside it. The same agent that went on
/// there after interrupts, news or answers is still that one.
pub(crate) async fn reached(
    tx: &mut SqliteConnection,
    worker: &Worker,
    limit: ReachedLimit,
) -> Result<()> {
    let Worker {
        space,
        phase,
        generation,
    } = worker;
    let came_by = sqlx::query(
        "SELECT a.choice, c.step FROM after_limits a JOIN limit_choices c ON c.number=a.choice
        WHERE a.space=? AND a.phase=? AND coalesce(a.continued,a.next)=?",
    )
    .bind(space)
    .bind(phase)
    .bind(generation)
    .fetch_optional(&mut *tx)
    .await?;
    let (sent_by, came_by) = match came_by {
        Some(row) => (Some(row.try_get("choice")?), step_of(&row, "step")?),
        None => (None, None),
    };
    let stepped = came_by.is_some_and(|step| step != Step::Reset);
    let fruitless = fruitless(tx, worker).await?;
    // Then the owner is asked, and what holds now changes nothing about that.
    let insists = stepped || fruitless >= RESETS;
    let choice: Option<i64> = if insists { sent_by } else { limit.end.choice };
    // A time that no calendar has is none, as for the limit of the account.
    let row = sqlx::query(concat!(
        "SELECT c.number, c.step, c.onto, c.onto_person, c.model, ",
        same_model!(),
        " AS had_it,
            iif(r.limited_until>0 AND datetime(r.limited_until,'unixepoch') IS NOT NULL,
                r.limited_until, NULL) AS resets
        FROM runs r JOIN phases p ON p.space=r.space AND p.id=r.phase
        JOIN limit_choices c ON c.space=r.space AND c.number=?4
        WHERE r.space=?1 AND r.phase=?2 AND r.generation=?3 AND p.task IS NOT NULL
        AND r.limited_until IS NOT NULL AND r.ending='failed'
        AND (?5 OR c.account=r.account AND c.ended IS NULL AND r.signed_in IS c.person)"
    ))
    .bind(space)
    .bind(phase)
    .bind(generation)
    .bind(choice)
    .bind(insists)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else { return Ok(()) };
    let step = step_of(&row, "step")?.expect("the table has a step");
    let onto: String = row.try_get("onto")?;
    let model: Option<String> = row.try_get("model")?;
    let person: Option<&str> = row.try_get("onto_person")?;
    let next_is_limited = match step {
        Step::Reset => false,
        Step::Lighter => {
            (busy_model(tx, space, &onto, person, model.as_deref(), 0).await?).is_some()
        }
        Step::Backup => limits(&mut *tx, space, 0)
            .await?
            .for_model(&onto, person, model.as_deref())
            .is_some(),
    };
    let asks = after(Ended {
        step,
        resets: row.try_get("resets")?,
        at: limit.end.at / 1000,
        came_by,
        fruitless,
        had_it: step == Step::Lighter && row.try_get("had_it")?,
        next_is_limited,
    });
    sqlx::query(
        "INSERT INTO after_limits(space,phase,generation,choice,at,plan,asks) VALUES (?,?,?,?,?,?,?)",
    )
    .bind(space)
    .bind(phase)
    .bind(generation)
    .bind(row.try_get::<i64, _>("number")?)
    .bind(limit.end.order)
    .bind(limit.end.plan)
    .bind(asks.err().map(AsksOwner::name))
    .execute(tx)
    .await?;
    Ok(())
}

/// How many runs in a row, up to this one, went on after a reset and saved nothing, no design either.
async fn fruitless(tx: &mut SqliteConnection, worker: &Worker) -> Result<usize> {
    let runs: Vec<(bool, bool)> = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM after_limits b JOIN limit_choices m ON m.number=b.choice
                WHERE b.space=r.space AND b.phase=r.phase AND b.next=r.generation AND m.step='reset'),
            EXISTS (SELECT 1 FROM saves s WHERE s.space=r.space AND s.phase=r.phase
                AND s.generation=r.generation)
            OR EXISTS (SELECT 1 FROM design_versions d WHERE d.space=r.space AND d.phase=r.phase
                AND d.generation=r.generation)
        FROM runs r WHERE r.space=? AND r.phase=? AND r.generation<=?
        ORDER BY r.generation DESC LIMIT 10",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_all(tx)
    .await?;
    let in_vain = |(by_reset, saved): &&(bool, bool)| *by_reset && !*saved;
    Ok(runs.iter().take_while(in_vain).count())
}

/// Whether the agent of this run would meet a limit if it went on now. The one of the account is why it
/// works on the lighter model, so there that model has to be at its limit too.
pub(crate) async fn is_at_limit(tx: &mut SqliteConnection, worker: &Worker) -> Result<bool> {
    let space = &*worker.space;
    let row = sqlx::query(concat!(
        "SELECT account, signed_in, asked_model, ",
        on_lighter!(),
        " AS lighter FROM runs n WHERE space=? AND phase=? AND generation=?"
    ))
    .bind(space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_one(&mut *tx)
    .await?;
    let account = row.try_get("account")?;
    let person = row.try_get("signed_in")?;
    let model = row.try_get("asked_model")?;
    if !limits(&mut *tx, space, 0)
        .await?
        .holds(account, person, model)
    {
        return Ok(false);
    }
    if !row.try_get::<bool, _>("lighter")? {
        return Ok(true);
    }
    let busy = busy_model(tx, space, account, person, model, 0).await?;
    Ok(busy.is_some())
}

/// Until when runs with this model of the account ended at a limit. One counts for `more` seconds after
/// its end, unless the model worked there since. The account can be free again before that.
async fn busy_model(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
    person: Option<&str>,
    model: Option<&str>,
    more: i64,
) -> Result<Option<(i64, bool)>> {
    let until: Option<(i64, bool)> = sqlx::query_as(concat!(
        recoveries!(),
        "SELECT until_at, guessed FROM recovery r WHERE account=?3 AND (?5 IS NULL OR r.person IS NULL OR r.person=?5)
        AND EXISTS (SELECT 1 FROM json_each(r.hit_models) WHERE value IS ?4)
        AND NOT EXISTS (SELECT 1 FROM json_each(r.free) WHERE value IS ?4)
        ORDER BY until_at DESC, guessed LIMIT 1"
    ))
    .bind(space)
    .bind(more)
    .bind(account)
    .bind(model)
    .bind(person)
    .fetch_optional(&mut *tx)
    .await?;
    let now = seconds(tx).await?;
    Ok(until.filter(|(until, _)| until.saturating_add(more) > now))
}

/// One row of `after_limits` whose phase had no other worker since.
struct Waiting {
    review: Option<&'static str>,
    check_account: Option<crate::CheckSignIn>,
    task: String,
    phase: String,
    generation: i64,
    choice: i64,
    step: Step,
    own: String,
    account: String,
    asks: Asks,
    known: KnownAs<String>,
    asked: bool,
    over: Option<Over>,
    rule: Option<AsksOwner>,
    /// Since then the task was dropped, the owner went on without this phase, its design or its plan is another
    /// one, a newer design waits for the owner, or earlier work was opened again.
    changed: bool,
    /// It goes on at a Claude plan.
    taps: bool,
    needs: Option<NeedsPerson>,
    at: i64,
    guessed: bool,
}

impl Waiting {
    fn next(&self) -> NextAfterLimit {
        let asks = NextAfterLimit::Asks;
        if let Some(why) = self.review {
            return asks(WhyAsks::Review(why));
        }
        match (self.over, self.rule) {
            _ if self.asked => asks(WhyAsks::Wanted),
            (_, Some(why)) => asks(WhyAsks::Rule(why)),
            (Some(why), _) => asks(WhyAsks::Over(why)),
            _ if self.changed => asks(WhyAsks::Changed),
            _ if self.taps || self.needs.is_some() => NextAfterLimit::Taps,
            _ => NextAfterLimit::GoesOn(self.at),
        }
    }

    /// When it goes on by itself, whether a person has to start it here or not.
    fn may_go_on(&self) -> Option<i64> {
        let is_free = self.review.is_none()
            && !self.asked
            && !self.changed
            && !self.taps
            && self.check_account.is_none();
        (is_free && self.over.is_none() && self.rule.is_none()).then_some(self.at)
    }
}

/// All that ended at a limit and that nobody followed yet, of one task, of one phase or of all.
async fn read(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    phase: Option<&str>,
) -> Result<Vec<Waiting>> {
    let rows = sqlx::query(concat!(
        "SELECT p.task, a.phase, a.generation,
            a.choice, c.step, c.account AS own, c.onto,
            c.ended, c.sign_in_end, sign.name AS check_account,
            iif(r.signed_in IS NULL AND c.account=r.account AND c.known_as IS NOT NULL,NULL,",
        crate::beforehand::sign_in_change!("sign", "r.signed_in", "r.sign_outs", "r.allowed_as"),
        ") AS sign_in_change,
            c.known_as, c.onto_known_as, c.onto_person,
            coalesce(a.asks, iif(c.step='lighter' AND ",
        same_model!(),
        ", 'same_model', NULL)) AS asks,
            a.asked_by IS NOT NULL AS asked, r.limited_until,
            iif(c.step='reset', r.asked_model, c.model) AS asked_model,
            iif(c.step='reset', r.asked_effort, c.effort) AS asked_effort,
            p.redo_after>=a.generation
                OR a.plan<>coalesce((SELECT version FROM plans v WHERE v.space=p.space AND v.task=p.task), 0)
                -- Its own versions are no other brief for an agent that designs, and another brief is no
                -- other design for one that builds.
                OR (SELECT max(n.number) FROM revisions n WHERE n.space=p.space AND n.task=p.task
                        AND p.designs<>EXISTS (SELECT 1 FROM approvable v
                            WHERE v.space=n.space AND v.task=n.task AND v.number=n.number))
                    > (SELECT b.revision FROM step_yeses b WHERE b.space=p.space AND b.phase=p.id
                        ORDER BY b.number DESC LIMIT 1)
                -- One by the owner's own hand waits for them, and they may want no other one.
                OR p.designs=1 AND EXISTS (SELECT 1 FROM design_versions v
                    WHERE v.space=p.space AND v.task=p.task AND v.phase IS NULL
                    AND v.accepted=r.publication AND v.revision=(SELECT max(w.revision)
                        FROM design_versions w WHERE w.space=p.space AND w.task=p.task))
                OR r.publication<>(SELECT max(b.number) FROM step_yeses b
                    WHERE b.space=p.space AND b.phase=p.id) OR EXISTS (SELECT 1 FROM drops d WHERE d.space=p.space
                AND d.task=p.task AND d.at>a.at) OR EXISTS (SELECT 1 FROM left_out o
                JOIN results x ON x.space=o.space AND x.id=o.result
                JOIN phases h ON h.space=x.space AND h.id=x.phase
                WHERE o.space=p.space AND o.task=p.task AND h.line=p.line AND o.at>a.at) AS changed
        FROM after_limits a JOIN limit_choices c ON c.number=a.choice
        JOIN runs r ON r.space=a.space AND r.phase=a.phase AND r.generation=a.generation
        JOIN accounts sign ON sign.space=r.space AND sign.id=r.account
        JOIN phases p ON p.space=a.space AND p.id=a.phase
        WHERE a.space=?1 AND a.next IS NULL AND (?2 IS NULL OR p.task=?2)
        AND (?3 IS NULL OR p.id=?3) AND NOT EXISTS (SELECT 1 FROM workers n
            WHERE n.space=a.space AND n.phase=a.phase AND n.generation>a.generation)
        ORDER BY a.at"
    ))
    .bind(space)
    .bind(task)
    .bind(phase)
    .fetch_all(&mut *tx)
    .await?;
    if rows.is_empty() {
        return Ok(vec![]);
    }
    // What was found a moment ago has to settle too.
    let busy = limits(&mut *tx, space, SETTLES).await?;
    let mut all = vec![];
    for row in &rows {
        let step = step_of(row, "step")?.expect("the table has a step");
        let account: String = row.try_get("onto")?;
        let asks = Asks::from(row)?;
        // Another run can have found a later time, or that the limit is there again.
        let person: Option<&str> = row.try_get("onto_person")?;
        let busy = match step {
            Step::Lighter => {
                busy_model(tx, space, &account, person, asks.model.as_deref(), SETTLES).await?
            }
            Step::Reset | Step::Backup => busy
                .for_model(&account, person, asks.model.as_deref())
                .map(|limit| (limit.until_at, limit.guessed)),
        };
        let (busy, guessed) = busy.unwrap_or_default();
        let resets = match step {
            Step::Reset => row.try_get::<Option<i64>, _>("limited_until")?.unwrap_or(0),
            Step::Lighter | Step::Backup => 0,
        };
        let to = read_account(tx, space, &account).await?;
        let taps = to.is_none_or(|to| starts(to) == Starts::WithATap);
        let rule: Option<&str> = row.try_get("asks")?;
        let phase: String = row.try_get("phase")?;
        all.push(Waiting {
            review: Box::pin(crate::review_requests::repair_stop(
                tx,
                space,
                row.try_get("task")?,
                &phase,
                row.try_get("generation")?,
                Some(&account),
            ))
            .await?,
            check_account: crate::CheckSignIn::read(row)?,
            needs: held(tx, space, Action::Start, About::Phase(&phase)).await?,
            task: row.try_get("task")?,
            phase,
            generation: row.try_get("generation")?,
            choice: row.try_get("choice")?,
            step,
            own: row.try_get("own")?,
            account,
            asks,
            known: KnownAs {
                own: row.try_get("known_as")?,
                onto: row.try_get("onto_known_as")?,
            },
            asked: row.try_get("asked")?,
            over: over_of(row)?,
            rule: rule.map(|rule| AsksOwner::named(rule).unwrap_or(AsksOwner::NoTime)),
            changed: row.try_get("changed")?,
            taps,
            at: match resets.max(busy) {
                0 => 0,
                until => until.saturating_add(SETTLES),
            },
            guessed: guessed && busy > resets,
        });
    }
    Ok(all)
}

/// A sign-in can return after Resume. Only dispatch needs it now.
pub(crate) async fn waiting_after_pause(
    tx: &mut SqliteConnection,
    space: &str,
    tasks: &BTreeSet<String>,
) -> Result<Vec<(String, String, String)>> {
    let mut waits = vec![];
    for one in read(tx, space, None, None).await? {
        if !tasks.contains(&one.task) {
            continue;
        }
        match one.next() {
            NextAfterLimit::GoesOn(_) => waits.push((one.task, one.phase, one.account)),
            NextAfterLimit::Asks(_) | NextAfterLimit::Taps => continue,
        }
    }
    Ok(waits)
}

/// Everything that goes on by itself, now or later. With `paused` only what the pause of this project
/// holds, else only what no pause does.
async fn due(tx: &mut SqliteConnection, space: &str, paused: Option<&str>) -> Result<Vec<ToGoOn>> {
    let mut all = follows(tx, space, false).await?;
    all.retain(|one| one.open && one.pause_of.as_deref() == paused && !one.one.away);
    Ok(all.into_iter().map(|one| one.one).collect())
}

/// What would go on by itself if nobody had to start it here. As with news, also if a pause is in its way
/// too, its project is archived or something else has to happen first. A drop ends it for good.
pub(crate) async fn resting(tx: &mut SqliteConnection, space: &str) -> Result<Vec<ToGoOn>> {
    let all = follows(tx, space, true).await?;
    Ok(all.into_iter().map(|one| one.one).collect())
}

struct Follows {
    one: ToGoOn,
    /// The project whose pause holds it.
    pause_of: Option<String>,
    /// Whether anything can happen there now.
    open: bool,
}

/// Those that need a person, or those that do not.
async fn follows(tx: &mut SqliteConnection, space: &str, needs: bool) -> Result<Vec<Follows>> {
    let now = seconds(tx).await?;
    let mut all = vec![];
    for one in read(tx, space, None, None).await? {
        let Some(at) = one.may_go_on().filter(|_| one.needs.is_some() == needs) else {
            continue;
        };
        let pause_of: Option<String> =
            sqlx::query_scalar("SELECT project FROM held_tasks WHERE space=? AND task=?")
                .bind(space)
                .bind(&one.task)
                .fetch_optional(&mut *tx)
                .await?;
        let facts = PhaseFacts::read(tx, space, &one.phase).await?;
        let rests = facts.is_some_and(|facts| can_follow(facts.status));
        let open = Touches::Phase(&one.phase).refused(tx, space).await?;
        let one = ToGoOn {
            task: one.task,
            phase: one.phase,
            generation: one.generation,
            choice: one.choice,
            step: one.step,
            own: one.own,
            account: one.account,
            asks: one.asks,
            known: one.known,
            at,
            waits: at > now,
            paused: pause_of.is_some(),
            away: !rests,
        };
        all.push(Follows {
            one,
            pause_of,
            open: open.is_none(),
        });
    }
    Ok(all)
}

/// The owner is asked about this one, as with [`Store::ask_after_limit`].
pub(crate) async fn asks_instead(
    tx: &mut SqliteConnection,
    space: &str,
    one: &ToGoOn,
) -> Result<()> {
    sqlx::query(
        "UPDATE after_limits SET asked_by=(SELECT by FROM limit_choices WHERE number=choice)
        WHERE space=? AND phase=? AND generation=? AND next IS NULL AND asks IS NULL",
    )
    .bind(space)
    .bind(&one.phase)
    .bind(one.generation)
    .execute(tx)
    .await?;
    Ok(())
}

fn can_follow(status: Status) -> bool {
    matches!(status, Status::Stopped | Status::Continue)
}

/// By phase, for the page. Only [`can_follow`] says whether it still matters there.
pub(crate) async fn views(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
) -> Result<BTreeMap<String, AfterLimitView>> {
    let all = read(tx, space, task, None).await?.into_iter();
    let view = |one: Waiting| {
        let view = AfterLimitView {
            generation: one.generation,
            step: one.step,
            next: one.next(),
            guessed: one.guessed,
            needs: one.may_go_on().and(one.needs),
            check_account: one.check_account,
            account: one.account,
            asks: one.asks,
        };
        (one.phase, view)
    };
    Ok(all.map(view).collect())
}

/// `status` is the one of its phase.
pub(crate) fn view(status: Status, view: Option<AfterLimitView>) -> Option<AfterLimitView> {
    view.filter(|_| can_follow(status))
}
