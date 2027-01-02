//! What an artifact is for a task: the link, the news on its way to an agent, and the wait of an agent
//! that ended its run for it. News belongs to the task and not to a phase, until an agent takes it.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    Budget, Disposition, Pace, RoutePolicy, RunFor, Trigger,
    artifact::{ARRIVED, FAILED, How, IN_A_ROW, LEFT, ends_at, has_ended},
    handoff::{Asker, Blocked},
    needs_person::Action,
    phase::Status,
};
use serde::{Deserialize, Serialize};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    artifact_actions::ActionWords,
    artifacts::{ArtifactNewsView, NEWS_ROWS, news, place_of},
    commands::{Refusal, Tap, Tapped, Touches},
    drafted::end_changed_terms,
    holds,
    leads::may_act,
    left_out::WENT_ON,
    needs_person::{self as kept, NeedsPerson, held},
    optional::SWITCHED_OFF,
    pauses::{For, pace},
    projects::{dispatch, stored_policy},
    read::{Limits, limits},
    runs::{Ending, close_run},
    tasks::project_of,
    values::{PhaseFacts, from_json, json, new_id},
    workers::{
        Asks, Handed, Next, Order, Progress, Saving, Worker, ended_with, hand_over, save_in,
        startable,
    },
};

/// How much an agent gets at once. The rest comes when it asks again.
const MOST_AT_ONCE: i64 = 50;
/// Why an agent waits for nothing any more that the page did not name at that tap.
const ALLOWED: &str = "You allowed its account without a limit meanwhile.";
/// If nobody can read an artifact for so long, a wait for it is over.
pub(crate) const UNREADABLE: i64 = 60 * 60_000;
const DAY: i64 = 24 * 60 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkedBy {
    Owner,
    /// The agent of a phase of that task.
    Agent,
    Lead,
}

impl LinkedBy {
    fn name(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Agent => "agent",
            Self::Lead => "lead",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkView {
    pub id: String,
    pub artifact: String,
    pub task: String,
    /// In the words of who linked it.
    pub role: String,
    /// The events that come otherwise than the artifact type suggests.
    pub wants: Vec<(String, How)>,
    /// Only this phase gets its news.
    pub phase: Option<String>,
    pub by: LinkedBy,
    /// The owner linked it or saw it. Rules count only then.
    pub confirmed: bool,
    pub number: i64,
    pub at: i64,
    pub made_by: Option<MadeBy>,
}

/// The action through Orchard that made the artifact of a link, which so linked itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MadeBy {
    pub artifact: String,
    /// How that one is called now.
    pub of: String,
    /// How the action was called then.
    pub action: String,
}

/// Something that an artifact type found, and what it is for the task.
#[derive(Clone, Copy, Debug)]
pub struct NewLink<'a> {
    pub kind: &'a str,
    pub theirs: &'a str,
    /// Where it was found, or for a tap of the owner the place whose rules they read. Its next reading is
    /// compared with that. An artifact that Orchard knows at a place already keeps its own.
    pub place: Option<&'a str>,
    pub title: &'a str,
    pub link: Option<&'a str>,
    pub task: &'a str,
    pub about: About<'a>,
}

#[derive(Clone, Copy, Debug)]
pub struct About<'a> {
    pub role: &'a str,
    pub wants: &'a [(String, How)],
    pub phase: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkIds {
    pub link: String,
    pub artifact: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Linked {
    New(LinkIds),
    /// It is linked to this task already, and stays as it was.
    Already(LinkIds),
    /// No such task that this agent may change.
    Missing,
    Refused(Refusal),
    Fenced,
}

/// One thing that an agent waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitsFor {
    pub artifact: String,
    /// The number of the reading that it saw.
    pub reading: i64,
    pub events: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Waiting {
    Began,
    /// This worker began exactly this wait before, and its run has ended.
    Already,
    /// Nothing was saved, and its run goes on.
    NotSaved(Progress),
    /// This one is not linked to its task, or its news goes to another phase.
    NotLinked(String),
    /// Nobody could read this one yet, or not so often.
    NoSuchReading(String),
}

/// The wait that the newest worker of a phase began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewsWaitView {
    pub phase: String,
    pub on: Vec<WaitsFor>,
    pub since: i64,
    pub until: i64,
    /// News came, and it ends then if no more comes.
    pub ends_at: Option<i64>,
    pub ended: Option<i64>,
    /// The account to check before continuing on news.
    pub check_account: Option<crate::CheckSignIn>,
    /// What ended it, if that was not the news.
    pub why: Option<String>,
}

/// An artifact at one task, with its news.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskNews {
    pub link: LinkView,
    /// Words of others that the owner has to send, oldest first.
    pub held: Vec<ArtifactNewsView>,
    /// What the next agent gets, oldest first. After the last phase that is the owner.
    pub waiting: Vec<ArtifactNewsView>,
    /// What an agent has now.
    pub given: Vec<ArtifactNewsView>,
    /// Words of others went by themselves so often in a row that the owner is asked again.
    pub asks_again: bool,
}

/// News of one artifact at one task that the owner has to look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForOwner {
    pub task: String,
    pub artifact: String,
    pub title: String,
    pub many: i64,
    /// When the first of it came.
    pub since: i64,
    /// Failed requests and rollbacks still need a person after the task ends.
    pub after_task: Option<(i64, i64)>,
}

/// News that an agent got with its other messages.
#[derive(Clone, Debug, PartialEq)]
pub struct GivenNews {
    /// The delivery, as for every other message.
    pub id: i64,
    pub news: ArtifactNewsView,
    /// An agent before this one had it and did not say that it dealt with it.
    pub seen_before: bool,
}

/// A phase that may go on by itself, because the news came that its agent waited for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToContinue {
    pub signed_in: Option<String>,
    pub task: String,
    pub phase: String,
    /// The one that waited.
    pub generation: i64,
    pub account: String,
    pub asks: Asks,
    /// Its account is at its limit, so it goes on after that.
    pub limited: bool,
    /// See [`crate::ToStart::needs`].
    pub needs: Option<NeedsPerson>,
    /// Its project is paused too.
    pub paused: bool,
    /// Its turn went away since, such as when the phase before it was opened again.
    pub away: bool,
}

// A rollout watches its own inputs. Routine readings stay quiet after it ends, too.
// A wake, a failed request or a rollback still matters. Unanswered and exhausted
// requests already have their own decision.
const OWNER_NEWS: &str =
    "SELECT p.link, p.task, p.artifact, s.seq, s.at, s.event IN (?2,?3) OR EXISTS (SELECT 1 FROM review_referrals o
        JOIN review_rights y ON y.space=o.space AND y.number=o.allowed_by
        WHERE o.space=n.space AND o.seq=n.seq AND y.task=p.task) AS after_task
    FROM link_news n JOIN link_phases p USING(space,link)
    JOIN visible_artifact_news s ON s.space=n.space AND s.seq=n.seq
    JOIN artifacts a ON a.space=n.space AND a.id=p.artifact
    WHERE n.space=?1 AND s.action IS NULL
    AND NOT EXISTS (SELECT 1 FROM review_questions q
        JOIN review_batches b ON b.space=q.space AND b.id=q.batch AND b.link=n.link
        LEFT JOIN review_repairs f ON f.space=q.space AND f.seq=q.seq
        JOIN artifact_actions x ON x.space=q.space AND x.id=coalesce(q.action,f.action) AND x.state='did' AND x.entry IS NOT NULL
        WHERE q.space=n.space AND q.seq=n.seq AND NOT EXISTS (
            SELECT 1 FROM review_referrals o WHERE o.space=q.space AND o.seq=q.seq))
    AND (p.phase IS NOT NULL AND n.state='held' OR NOT EXISTS (
        SELECT 1 FROM json_each(?4) q
        WHERE json_extract(q.value,'$[0]')=a.kind AND json_extract(q.value,'$[1]')=s.event))
    AND s.event<>'request.no_answer' AND json_extract(s.request,'$.why') IS NOT 'last_try'
    AND (n.state='held' OR n.state='waiting' AND (p.phase IS NULL
        OR EXISTS (SELECT 1 FROM drops d WHERE d.space=p.space AND d.task=p.task
            AND d.taken_up IS NULL)))
    -- Held words still need permission before a phase can read them.
    AND ((n.state='held' AND p.phase IS NOT NULL)
        OR n.wakes=1 OR s.event IN (?2,?3) OR NOT EXISTS (SELECT 1 FROM rollouts r
        WHERE r.space=p.space AND r.task=p.task
        AND (r.ended_at IS NULL OR s.at<=r.ended_at)
        AND (r.artifact=p.artifact OR r.place=p.artifact
            OR p.artifact IN (SELECT value FROM json_each(r.numbers)))))";

impl Store {
    /// The owner links it. If an agent did that before, this confirms it.
    pub async fn link_artifact(
        &self,
        tap: Tap<'_>,
        new: NewLink<'_>,
        now: i64,
    ) -> Result<Tapped<LinkIds>> {
        let about = new.about;
        let what = json(&(
            ("link", new.kind, new.theirs, new.task),
            (about.role, names(about.wants), about.phase),
        ));
        let mut tx = self.write().await?;
        let touches = Touches::Task(new.task);
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, tap.space, new.task).await? else {
            return Ok(Refusal::Missing.into());
        };
        if !has_phase(&mut tx, tap.space, new.task, about.phase).await? {
            return Ok(Refusal::Missing.into());
        }
        // A look can have said another place since the owner read what happens at this one.
        if !stands_at(&mut tx, tap.space, &new).await? {
            return Ok(Refusal::Outdated.into());
        }
        let owner = (LinkedBy::Owner, tap.owner, true);
        let ids = match link(&mut tx, tap.space, new, owner, now).await? {
            Linked::New(ids) => ids,
            Linked::Already(ids) => {
                change(&mut tx, tap.space, &ids.link, about).await?;
                end_changed_terms(&mut tx, tap.space, &ids.artifact).await?;
                ids
            }
            _ => return Ok(Refusal::Missing.into()),
        };
        tap.record(&mut tx, &what, &ids.link, Some(&project))
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(ids))
    }

    /// An agent links it to its own task, or a Lead to one of its project. Its news comes, but no rule
    /// of the owner counts for it before they confirm it.
    pub async fn link_for_agent(
        &self,
        worker: &Worker,
        new: NewLink<'_>,
        now: i64,
    ) -> Result<Linked> {
        let space = &*worker.space;
        let mut tx = self.write().await?;
        if !may_act(&mut tx, worker).await? {
            tx.commit().await?;
            return Ok(Linked::Fenced);
        }
        let facts = PhaseFacts::read(&mut tx, space, &worker.phase).await?;
        let by = match facts.map(|facts| facts.is_for) {
            Some(RunFor::Task { task, .. }) if task == new.task => LinkedBy::Agent,
            Some(RunFor::Lead { project })
                if project_of(&mut tx, space, new.task).await? == Some(project.clone()) =>
            {
                LinkedBy::Lead
            }
            _ => return Ok(Linked::Missing),
        };
        if let Some(why) = Touches::Task(new.task).refused(&mut tx, space).await? {
            return Ok(Linked::Refused(why));
        }
        if !has_phase(&mut tx, space, new.task, new.about.phase).await? {
            return Ok(Linked::Missing);
        }
        let who = format!("{} {}", worker.phase, worker.generation);
        let linked = link(&mut tx, space, new, (by, &who, false), now).await?;
        tx.commit().await?;
        Ok(linked)
    }

    /// Say what the task wants of it, and confirm it with that. `number` is what was on screen.
    pub async fn change_link(
        &self,
        tap: Tap<'_>,
        id: &str,
        number: i64,
        about: About<'_>,
    ) -> Result<Tapped<LinkIds>> {
        let what = json(&(
            ("change link", id, number),
            (about.role, names(about.wants), about.phase),
        ));
        let mut tx = self.write().await?;
        let (ids, task) = match shown_link(&mut tx, tap, &what, id, Some(number)).await? {
            Ok(found) => found,
            Err(tapped) => return Ok(tapped),
        };
        if !has_phase(&mut tx, tap.space, &task, about.phase).await? {
            return Ok(Refusal::Missing.into());
        }
        change(&mut tx, tap.space, id, about).await?;
        end_changed_terms(&mut tx, tap.space, &ids.artifact).await?;
        let project = project_of(&mut tx, tap.space, &task).await?;
        tap.record(&mut tx, &what, id, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(ids))
    }

    /// Nothing of it goes to this task any more. What an agent has already stays with it. A flag that rested
    /// only because of this task waits for its own tap from now on.
    pub async fn unlink(
        &self,
        tap: Tap<'_>,
        id: &str,
        number: i64,
        now: i64,
    ) -> Result<Tapped<LinkIds>> {
        let what = json(&("unlink", id, number));
        let mut tx = self.write().await?;
        let (ids, task) = match shown_link(&mut tx, tap, &what, id, Some(number)).await? {
            Ok(found) => found,
            Err(tapped) => return Ok(tapped),
        };
        let rests = kept::resting(&mut tx, tap.space, &task).await?;
        crate::flag_ends::link_changed(&mut tx, tap.space, &task, &ids.artifact, true).await?;
        let confirmed: bool = sqlx::query_scalar(
            "UPDATE artifact_links SET ended=? WHERE space=? AND id=? RETURNING confirmed",
        )
        .bind(now)
        .bind(tap.space)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if confirmed {
            crate::confirmed_actions::unlink(&mut tx, tap.space, &task, &ids.artifact).await?;
            end_changed_terms(&mut tx, tap.space, &ids.artifact).await?;
        } else if held(
            &mut tx,
            tap.space,
            Action::Merge,
            kept::About::Artifact {
                artifact: &ids.artifact,
                task: "",
            },
        )
        .await?
        .is_none()
        {
            // A rule must read the change again. Any remaining link that needs a
            // person will still ask, and a decline is never withdrawn here.
            sqlx::query(
                "UPDATE artifact_actions SET state='outdated',kept=0,only_link=0,
                    ended_at=coalesce(ended_at,?1),why='The link that asked for a person changed.'
                WHERE space=?2 AND artifact=?3 AND by='rule' AND only_link AND state IN ('asks','outdated')",
            )
            .bind(now).bind(tap.space).bind(&ids.artifact).execute(&mut *tx).await?;
        }
        holds::mark_if_held(&mut tx, tap.space, &ids.artifact).await?;
        kept::keep_resting(&mut tx, tap.space, &task, rests).await?;
        let project = project_of(&mut tx, tap.space, &task).await?;
        if let Some(project) = &project {
            crate::requests_outside::reconsider(&mut tx, tap.space, project, now).await?;
        }
        tap.record(&mut tx, &what, id, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(ids))
    }

    /// The owner sends these to the next agent, or says that nobody needs them. Exactly those that
    /// were on screen, and nothing that an agent has or dealt with.
    pub async fn handle_news(
        &self,
        tap: Tap<'_>,
        id: &str,
        news: &[i64],
        send: bool,
    ) -> Result<Tapped<LinkIds>> {
        let news: BTreeSet<_> = news.iter().copied().collect();
        let what = json(&("handle news", id, &news, send));
        let mut tx = self.write().await?;
        let (ids, task) = match shown_link(&mut tx, tap, &what, id, None).await? {
            Ok(found) => found,
            Err(tapped) => return Ok(tapped),
        };
        let done = sqlx::query(
            "UPDATE link_news SET state=? WHERE space=? AND link=?
            AND state IN ('held','waiting') AND seq IN (SELECT value FROM json_each(?))
            AND EXISTS (SELECT 1 FROM visible_artifact_news s WHERE s.space=link_news.space AND s.seq=link_news.seq)",
        )
        .bind(if send { "waiting" } else { "dismissed" })
        .bind(tap.space)
        .bind(id)
        .bind(json(&news))
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != news.len() as u64 || news.is_empty() {
            return Ok(Refusal::Outdated.into());
        }
        count_anew(&mut tx, tap.space, "id=?2", id).await?;
        let project = project_of(&mut tx, tap.space, &task).await?;
        tap.record(&mut tx, &what, id, project.as_deref()).await?;
        tx.commit().await?;
        Ok(Tapped::Done(ids))
    }

    /// Also of a link that has ended.
    pub async fn artifact_of_link(&self, space: &str, link: &str) -> Result<String> {
        sqlx::query_scalar("SELECT artifact FROM artifact_links WHERE space=? AND id=?")
            .bind(space)
            .bind(link)
            .fetch_one(&self.0)
            .await
    }

    /// All that is linked to a task, with its news.
    pub async fn news_of_task(&self, space: &str, task: &str) -> Result<Vec<TaskNews>> {
        self.task_news(space, task, None, &[]).await
    }

    /// On the task page, held means the owner has a decision. The delivery state stays intact.
    pub async fn news_on_page(&self, space: &str, task: &str, over: bool) -> Result<Vec<TaskNews>> {
        self.news_on_page_except(space, task, over, &[]).await
    }

    /// Leave informational events out of decisions without changing an agent's subscriptions.
    pub async fn news_on_page_except(
        &self,
        space: &str,
        task: &str,
        over: bool,
        quiet: &[(&str, &str)],
    ) -> Result<Vec<TaskNews>> {
        self.task_news(space, task, Some(over), quiet).await
    }

    async fn task_news(
        &self,
        space: &str,
        task: &str,
        over: Option<bool>,
        quiet: &[(&str, &str)],
    ) -> Result<Vec<TaskNews>> {
        let mut tx = self.0.begin().await?;
        let links = read_links(&mut tx, space, "l.task=?2", Some(task)).await?;
        let mut all = Vec::new();
        let mut asks = BTreeSet::new();
        if let Some(over) = over
            && !links.is_empty()
        {
            let ids = sqlx::query_scalar::<_, i64>(&format!(
                "SELECT seq FROM ({OWNER_NEWS}) WHERE task=?5 AND (NOT ?6 OR after_task)"
            ))
            .bind(space)
            .bind(FAILED)
            .bind(LEFT)
            .bind(json(quiet))
            .bind(task)
            .bind(over)
            .fetch_all(&mut *tx)
            .await?;
            asks.extend(ids);
        }
        for (link, batches) in links {
            let mut one = TaskNews {
                held: vec![],
                waiting: vec![],
                given: vec![],
                asks_again: batches >= IN_A_ROW,
                link,
            };
            let rows = sqlx::query(&format!(
                "SELECT s.state, r.* FROM link_news s JOIN ({NEWS_ROWS} true) r ON r.seq=s.seq
                WHERE s.space=?1 AND s.link=?2 AND s.state IN ('held','waiting','given')
                ORDER BY s.seq"
            ))
            .bind(space)
            .bind(&one.link.id)
            .fetch_all(&mut *tx)
            .await?;
            for row in &rows {
                let item = news(row)?;
                let list = match row.try_get("state")? {
                    "given" => &mut one.given,
                    state if over.map_or(state == "held", |_| asks.contains(&item.id)) => {
                        &mut one.held
                    }
                    _ => &mut one.waiting,
                };
                list.push(item);
            }
            all.push(one);
        }
        Ok(all)
    }

    /// An agent saves its work and ends its run until one of these events comes. All that is new
    /// since the reading that it saw counts at once, so nothing gets lost in between.
    pub async fn wait_for(
        &self,
        worker: &Worker,
        saving: Saving<'_>,
        on: &[WaitsFor],
        days: i64,
        now: i64,
    ) -> Result<Waiting> {
        let Worker {
            space,
            phase,
            generation,
        } = worker;
        let mut tx = self.write().await?;
        let before: Option<String> = sqlx::query_scalar(
            "SELECT for_events FROM news_waits WHERE space=? AND phase=? AND generation=?",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .fetch_optional(&mut *tx)
        .await?;
        if before == Some(json(on)) && ended_with(&mut tx, worker, saving).await? {
            return Ok(Waiting::Already);
        }
        let facts = PhaseFacts::read(&mut tx, space, phase).await?;
        if !matches!(facts.map(|facts| facts.is_for), Some(RunFor::Task { .. })) {
            return Ok(Waiting::NotSaved(Progress::WrongRole));
        }
        let mut found = Vec::new();
        for one in on {
            let link: Option<(String, i64)> = sqlx::query_as(
                "SELECT l.link, a.reading FROM link_phases l
                JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
                WHERE l.space=? AND l.phase=? AND l.artifact=?",
            )
            .bind(space)
            .bind(phase)
            .bind(&one.artifact)
            .fetch_optional(&mut *tx)
            .await?;
            match link {
                None => return Ok(Waiting::NotLinked(one.artifact.clone())),
                Some((_, there)) if !(1..=there).contains(&one.reading) => {
                    return Ok(Waiting::NoSuchReading(one.artifact.clone()));
                }
                Some((link, _)) => found.push((link, one)),
            }
        }
        let progress = save_in(&mut tx, worker, saving).await?;
        if !matches!(progress, Progress::Saved(_)) {
            return Ok(Waiting::NotSaved(progress));
        }
        for (link, one) in found {
            // The agent saw that already, so it only goes along with the next batch.
            sqlx::query(
                "UPDATE link_news SET wakes=0 WHERE space=?1 AND link=?2 AND wakes=1 AND seq IN
                    (SELECT seq FROM artifact_news WHERE space=?1 AND artifact=?3 AND reading<=?4)",
            )
            .bind(space)
            .bind(&link)
            .bind(&one.artifact)
            .bind(one.reading)
            .execute(&mut *tx)
            .await?;
            came_since(&mut tx, space, &link, one).await?;
        }
        sqlx::query(
            "INSERT INTO news_waits(space,phase,generation,for_events,since,until,through)
            VALUES (?,?,?,?,?,?,(SELECT coalesce(max(seq),0) FROM events))",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .bind(json(on))
        .bind(now)
        .bind(now + days * DAY)
        .execute(&mut *tx)
        .await?;
        close_run(&mut tx, worker, Ending::Finished).await?;
        tx.commit().await?;
        Ok(Waiting::Began)
    }

    /// End each wait whose news came, whose time is over or for which nobody can look any more.
    /// `usable` are the artifact types whose programs may run now. Says for which phases it ended one.
    pub async fn end_waits(
        &self,
        space: &str,
        usable: &BTreeSet<String>,
        now: Clock<'_>,
    ) -> Result<Vec<String>> {
        let mut tx = self.write().await?;
        let ended = end_over(&mut tx, space, Over::Any(usable), now()).await?;
        tx.commit().await?;
        Ok(ended)
    }

    /// The waits that the newest worker of each phase began, of one task or of all.
    pub async fn news_waits(&self, space: &str, task: Option<&str>) -> Result<Vec<NewsWaitView>> {
        waits(&mut *self.0.begin().await?, space, task, false).await
    }

    /// Read the end of a wait and permission to continue in one snapshot. Only candidates
    /// for dispatch have a disposition, and the Host may still find a reason to refuse.
    pub async fn waits_on_page(
        &self,
        space: &str,
        task: &str,
    ) -> Result<Vec<(NewsWaitView, Option<Disposition>)>> {
        let mut tx = self.0.begin().await?;
        let waits = waits(&mut tx, space, Some(task), false).await?;
        let mut decisions = BTreeMap::new();
        if waits
            .iter()
            .any(|wait| wait.ended.is_some() && wait.why.is_none())
        {
            for one in awaited(&mut tx, space, None).await? {
                if one.task == task {
                    let answer = on_news(&mut tx, space, &one).await?;
                    decisions.insert(one.phase, answer);
                }
            }
        }
        Ok(waits
            .into_iter()
            .map(|wait| {
                let answer = decisions.remove(&wait.phase);
                (wait, answer)
            })
            .collect())
    }

    /// Counts and oldest times for the same events as the task page.
    pub async fn news_for_owner(&self, space: &str) -> Result<Vec<ForOwner>> {
        self.news_for_owner_except(space, &[]).await
    }

    /// Count the decisions left by the same filter as on the task page.
    pub async fn news_for_owner_except(
        &self,
        space: &str,
        quiet: &[(&str, &str)],
    ) -> Result<Vec<ForOwner>> {
        let rows = sqlx::query(&format!(
            "SELECT e.task, e.artifact, a.title, count(*) AS many, min(e.at) AS since,
                count(*) FILTER (WHERE e.after_task) AS remaining,
                min(e.at) FILTER (WHERE e.after_task) AS remaining_since
            FROM ({OWNER_NEWS}) e JOIN artifacts a ON a.space=?1 AND a.id=e.artifact
            GROUP BY e.link ORDER BY since DESC"
        ))
        .bind(space)
        .bind(FAILED)
        .bind(LEFT)
        .bind(json(quiet))
        .fetch_all(&self.0)
        .await?;
        let read = |row: &SqliteRow| {
            Ok(ForOwner {
                task: row.try_get("task")?,
                artifact: row.try_get("artifact")?,
                title: row.try_get("title")?,
                many: row.try_get("many")?,
                since: row.try_get("since")?,
                after_task: (row.try_get::<Option<i64>, _>("remaining_since")?)
                    .map(|since| Ok::<_, sqlx::Error>((row.try_get("remaining")?, since)))
                    .transpose()?,
            })
        };
        rows.iter().map(read).collect()
    }

    /// Candidates for the Host to check. Account policy and the need for a person still
    /// apply, and [`Store::continue_awaited`] checks again at handoff.
    pub async fn to_continue(&self, space: &str) -> Result<Vec<ToContinue>> {
        awaited(&mut *self.0.begin().await?, space, None).await
    }

    /// The same phases of this project that wait only for the end of its pause, on accounts where the
    /// owner lets them start by themselves. The page names them before the tap that ends it.
    pub async fn continues_when_it_goes_on(
        &self,
        space: &str,
        project: &str,
    ) -> Result<Vec<ToContinue>> {
        let mut tx = self.0.begin().await?;
        let mut all = vec![];
        for one in awaited(&mut tx, space, Some(project)).await? {
            if on_news(&mut tx, space, &one).await? == Disposition::EligibleForDispatch {
                all.push(one);
            }
        }
        Ok(all)
    }

    /// The phases that go on as soon as the owner allows this account without a limit, because only its
    /// budget holds them. The page names them before that tap. `None` if news starts nobody there after
    /// it either.
    pub async fn continues_when_allowed(
        &self,
        space: &str,
        account: &str,
        now: Clock<'_>,
    ) -> Result<Option<Vec<ToContinue>>> {
        // As that tap finds it. A question changes nothing, so none of this stays.
        let mut tx = self.write().await?;
        end_over(&mut tx, space, Over::CameOn(account), now()).await?;
        held_by_budget(&mut tx, space, account).await
    }

    /// The name can be available only in the conversation of an earlier run.
    pub async fn name_before_news(&self, old: &Worker) -> Result<Option<String>> {
        waiting_as(&mut *self.0.acquire().await?, old).await
    }

    /// Continue a phase, because its agent waited for news and that came. The account of the last
    /// run goes on, and its setting decides whether it may start by itself. See decision 003.
    pub async fn continue_awaited(
        &self,
        old: &Worker,
        order: Order<'_>,
        person: Option<&str>,
    ) -> Result<std::result::Result<Handed, Refusal>> {
        let (space, phase) = (&*old.space, &*old.phase);
        let mut tx = self.write().await?;
        let waited: Option<String> = sqlx::query_scalar(
            "SELECT r.account FROM news_waits w JOIN runs r USING(space,phase,generation)
            WHERE space=? AND phase=? AND generation=? AND w.by_news=1
              AND r.signed_in IS ? AND r.asked_model IS ? AND r.asked_effort IS ?",
        )
        .bind(space)
        .bind(phase)
        .bind(old.generation)
        .bind(person)
        .bind(&order.asks.model)
        .bind(&order.asks.effort)
        .fetch_optional(&mut *tx)
        .await?;
        if waited.as_deref() != Some(order.account) {
            return Ok(Err(Refusal::Outdated));
        }
        if let Some(why) = why_not(&mut tx, space, phase, &order).await? {
            return Ok(Err(Refusal::Handoff(why)));
        }
        let facts = match startable(&mut tx, space, phase, &order).await? {
            Ok(facts) => facts,
            Err(refusal) => return Ok(Err(refusal)),
        };
        Ok(
            match hand_over(&mut tx, old, Asker::News, &order, facts).await? {
                Next::Handed(handed) => {
                    if let Some(name) = waiting_as(&mut tx, old).await? {
                        sqlx::query("UPDATE runs SET allowed_as=? WHERE space=? AND phase=? AND generation=?")
                            .bind(name)
                            .bind(space)
                            .bind(phase)
                            .bind(handed.worker.generation)
                            .execute(&mut *tx)
                            .await?;
                    }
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

/// What says how late it is, in milliseconds. It is asked only once nobody else can write, because news from after
/// that moment would look as if the clock had been set back.
pub type Clock<'a> = &'a (dyn Fn() -> i64 + Sync);

/// Which waits may end.
#[derive(Clone, Copy)]
pub(crate) enum Over<'a> {
    /// Each one that is over. These are the artifact types whose programs may run now.
    Any(&'a BTreeSet<String>),
    /// Only those of agents on this account whose news came.
    CameOn(&'a str),
}

/// Ends the waits that are over, see [`Store::end_waits`].
pub(crate) async fn end_over(
    tx: &mut SqliteConnection,
    space: &str,
    which: Over<'_>,
    now: i64,
) -> Result<Vec<String>> {
    let account = match which {
        Over::Any(_) => None,
        Over::CameOn(account) => Some(account),
    };
    let here: Vec<String> = sqlx::query_scalar(
        "SELECT w.phase FROM news_waits w JOIN runs r USING(space,phase,generation)
        WHERE space=?1 AND w.ended IS NULL AND (?2 IS NULL OR r.account=?2)",
    )
    .bind(space)
    .bind(account)
    .fetch_all(&mut *tx)
    .await?;
    // The clock was set back, and the wait does not get longer by that.
    sqlx::query(
        "UPDATE news_waits SET until=until-(since-?1), since=?1
        WHERE space=?2 AND ended IS NULL AND since>?1
        AND phase IN (SELECT value FROM json_each(?3))",
    )
    .bind(now)
    .bind(space)
    .bind(json(&here))
    .execute(&mut *tx)
    .await?;
    let mut ended = Vec::new();
    for wait in waits(tx, space, None, true).await? {
        if !here.contains(&wait.phase) {
            continue;
        }
        let over = match (wait.ends_at, which) {
            (Some(at), _) if has_ended(at, now) => Some(None),
            // The news that came counts, whatever happened since.
            (Some(_), _) | (None, Over::CameOn(_)) => None,
            (None, Over::Any(usable)) => (why_over(tx, space, &wait, usable, now).await?).map(Some),
        };
        let Some(why) = over else { continue };
        sqlx::query(
            "UPDATE news_waits SET ended=?, by_news=?, why=?
            WHERE space=? AND phase=? AND ended IS NULL",
        )
        .bind(now)
        .bind(why.is_none())
        .bind(why)
        .bind(space)
        .bind(&wait.phase)
        .execute(&mut *tx)
        .await?;
        ended.push(wait.phase);
    }
    Ok(ended)
}

/// The phases that only the budget of this account keeps from going on. `None` if none ever goes on
/// because of it.
pub(crate) async fn held_by_budget(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
) -> Result<Option<Vec<ToContinue>>> {
    let Some(policy) = stored_policy(tx, space, account).await? else {
        return Ok(None);
    };
    let goes_on = |budget| {
        let then = RoutePolicy { budget, ..policy }.evaluate(Trigger::Awaited, Pace::Runs);
        then == Disposition::EligibleForDispatch
    };
    if goes_on(policy.budget) || !goes_on(Budget::NoLimit) {
        return Ok(None);
    }
    let mut all = awaited(tx, space, None).await?;
    all.retain(|one| one.account == account && one.needs.is_none());
    Ok(Some(all))
}

/// The owner allows this account and saw that the agents of `named` go on. Whatever else holds back another one
/// there whose news came can end without a tap, or with one that does not name it, so that one asks.
pub(crate) async fn others_ask(
    tx: &mut SqliteConnection,
    space: &str,
    account: &str,
    named: &BTreeSet<(&str, i64)>,
) -> Result<()> {
    let came: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT p.task, w.phase, w.generation
        FROM news_waits w JOIN phases p ON p.space=w.space AND p.id=w.phase
        JOIN runs r ON r.space=w.space AND r.phase=w.phase AND r.generation=w.generation
        WHERE w.space=? AND w.by_news=1 AND r.account=? AND p.task IS NOT NULL
        AND NOT EXISTS (SELECT 1 FROM workers n
            WHERE n.space=w.space AND n.phase=w.phase AND n.generation>w.generation)",
    )
    .bind(space)
    .bind(account)
    .fetch_all(&mut *tx)
    .await?;
    for (task, phase, generation) in &came {
        if !named.contains(&(&**phase, *generation)) {
            ends_waits(tx, space, task, Some(phase), ALLOWED).await?;
        }
    }
    Ok(())
}

async fn on_news(tx: &mut SqliteConnection, space: &str, one: &ToContinue) -> Result<Disposition> {
    let pace = if one.needs.is_some() {
        Pace::NeedsPerson
    } else {
        Pace::Runs
    };
    let policy = stored_policy(tx, space, &one.account).await?;
    Ok(policy.map_or(Disposition::Block, |policy| {
        policy.evaluate(Trigger::Awaited, pace)
    }))
}

/// Candidates whose news came, before checking permission. With `paused` those of this project
/// that its pause holds, else those that no pause does.
async fn awaited(
    tx: &mut SqliteConnection,
    space: &str,
    paused: Option<&str>,
) -> Result<Vec<ToContinue>> {
    let mut all = news_came(tx, space, None).await?;
    all.retain(|came| came.ready(paused) && !came.one.limited);
    Ok(all.into_iter().map(|came| came.one).collect())
}

/// What is kept for a person now of all whose news came, also if a pause is in its way, its turn went away or
/// its project is archived. Each of these can pass without anybody naming it again.
pub(crate) async fn resting(tx: &mut SqliteConnection, space: &str) -> Result<Vec<ToContinue>> {
    let all = news_came(tx, space, None).await?.into_iter();
    Ok(all
        .map(|came| came.one)
        .filter(|one| one.needs.is_some())
        .collect())
}

struct Came {
    one: ToContinue,
    /// The project whose pause holds it.
    pause_of: Option<String>,
    /// Whether anything can happen there now, which it cannot in an archived project.
    open: bool,
}

impl Came {
    fn ready(&self, paused: Option<&str>) -> bool {
        self.open && self.pause_of.as_deref() == paused && !self.one.away
    }
}

pub(crate) async fn news_for_limits(
    tx: &mut SqliteConnection,
    space: &str,
    active: &Limits,
) -> Result<Vec<ToContinue>> {
    Ok(news_came(tx, space, Some(active))
        .await?
        .into_iter()
        .filter(|came| came.ready(None) && came.one.needs.is_none())
        .map(|came| came.one)
        .collect())
}

async fn waiting_as(tx: &mut SqliteConnection, old: &Worker) -> Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT coalesce(r.allowed_as,iif(r.signed_in IS NULL,c.person,NULL)) FROM runs r LEFT JOIN conversations c
        ON c.space=r.space AND c.phase=coalesce(r.conversation_in,r.phase) AND c.began=r.conversation
        WHERE r.space=? AND r.phase=? AND r.generation=?",
    )
    .bind(&old.space)
    .bind(&old.phase)
    .bind(old.generation)
    .fetch_one(tx)
    .await
}

async fn news_came(
    tx: &mut SqliteConnection,
    space: &str,
    active: Option<&Limits>,
) -> Result<Vec<Came>> {
    let rows = sqlx::query(concat!(
        "SELECT p.task, w.phase, w.generation, r.account, r.signed_in, r.asked_model, r.asked_effort,
            (SELECT h.project FROM held_tasks h WHERE h.space=w.space AND h.task=p.task) AS paused
        FROM news_waits w JOIN phases p ON p.space=w.space AND p.id=w.phase
        JOIN runs r ON r.space=w.space AND r.phase=w.phase AND r.generation=w.generation
        JOIN accounts a ON a.space=r.space AND a.id=r.account
        WHERE w.space=? AND w.by_news=1 AND ",
        crate::beforehand::confirmed_sign_in!("a", "r.signed_in", "r.sign_outs", "r.allowed_as"),
        " AND NOT EXISTS (SELECT 1 FROM workers n
            WHERE n.space=w.space AND n.phase=w.phase AND n.generation>w.generation)
        ORDER BY w.ended"
    ))
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    let limited = match active {
        Some(snapshot) => snapshot,
        None => &limits(&mut *tx, space, 0).await?,
    };
    for row in &rows {
        let (phase, account): (String, String) = (row.try_get("phase")?, row.try_get("account")?);
        let paused: Option<String> = row.try_get("paused")?;
        let status = PhaseFacts::read(tx, space, &phase).await?;
        let status = status.map(|facts| facts.status);
        let refused = Touches::Phase(&phase).refused(tx, space).await?;
        // Whoever brings one of these back starts nothing with it, see `ends_waits`.
        if matches!(refused, Some(Refusal::Dropped))
            || matches!(status, None | Some(Status::LeftOut))
        {
            continue;
        }
        let asks = Asks::from(row)?;
        let signed_in: Option<String> = row.try_get("signed_in")?;
        let one = ToContinue {
            paused: paused.is_some(),
            away: status != Some(Status::Continue),
            needs: held(tx, space, Action::Start, kept::About::Phase(&phase)).await?,
            task: row.try_get("task")?,
            phase,
            generation: row.try_get("generation")?,
            limited: limited.holds(&account, signed_in.as_deref(), asks.model.as_deref()),
            signed_in,
            account,
            asks,
        };
        if has_news(tx, space, &one.phase, one.away).await? {
            all.push(Came {
                one,
                pause_of: paused,
                open: refused.is_none(),
            });
        }
    }
    Ok(all)
}

/// Everything besides the policy of the account that keeps a phase from going on by itself.
async fn why_not(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    order: &Order<'_>,
) -> Result<Option<Blocked>> {
    match pace(tx, space, For::Phase(phase), None).await? {
        Pace::Paused => Ok(Some(Blocked::Paused)),
        Pace::NeedsPerson => Ok(Some(Blocked::NeedsPerson)),
        Pace::Runs => holds_back(tx, space, phase, order).await,
    }
}

/// The news came, and the owner decided something with which this phase does not go on by itself.
pub(crate) async fn stays_with_owner(
    tx: &mut SqliteConnection,
    space: &str,
    one: &ToContinue,
    why: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE news_waits SET by_news=0, why=?
        WHERE space=? AND phase=? AND generation=? AND by_news=1",
    )
    .bind(why)
    .bind(space)
    .bind(&one.phase)
    .bind(one.generation)
    .execute(tx)
    .await?;
    Ok(())
}

/// The same without the pause.
async fn holds_back(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    order: &Order<'_>,
) -> Result<Option<Blocked>> {
    // Another run can have found the limit a moment ago.
    if limits(&mut *tx, space, 0)
        .await?
        .holds(order.account, None, order.asks.model.as_deref())
    {
        return Ok(Some(Blocked::Denied));
    }
    let goes_on = has_news(tx, space, phase, false).await?;
    Ok((!goes_on).then_some(Blocked::AskOwner))
}

/// Whether there is news that may wake its agent. Words of others that nobody let through start nobody.
/// And two programs that answer each other cannot go on for ever.
///
/// While the turn of the phase is `away`, its news can stand at another one, with the worker there, which
/// can give it back, or nowhere if the owner went on without the rest. All of it can come to this phase,
/// but not what a link has for a later one, or for another change.
async fn has_news(tx: &mut SqliteConnection, space: &str, phase: &str, away: bool) -> Result<bool> {
    let (news, in_a_row): (bool, i64) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM link_news n JOIN link_phases l USING(space,link)
            JOIN visible_artifact_news s ON s.space=n.space AND s.seq=n.seq
            WHERE n.space=?1 AND (l.phase=?2
                OR ?3 AND EXISTS (SELECT 1 FROM artifact_links k
                    JOIN phases a ON a.space=k.space AND a.task=k.task AND a.id=?2
                    LEFT JOIN phases b ON b.space=k.space AND b.id=k.phase
                    WHERE k.space=?1 AND k.id=l.link
                    AND coalesce(b.position<=a.position AND coalesce(b.line=a.line,1),1)))
            AND (n.state='waiting' OR ?3 AND n.state='given' OR n.state='held'
                AND NOT EXISTS (SELECT 1 FROM review_referrals o JOIN review_rights a ON a.number=o.allowed_by
                    WHERE o.space=n.space AND o.seq=n.seq AND a.task=l.task)
                AND n.seq IN (SELECT seq FROM chosen_news WHERE space=?1))),
        (SELECT count(*) FROM workers w WHERE w.space=?1 AND w.phase=?2 AND w.generation>
            (SELECT coalesce(max(o.generation),0) FROM workers o
                WHERE o.space=?1 AND o.phase=?2 AND o.automatic=0))",
    )
    .bind(space)
    .bind(phase)
    .bind(away)
    .fetch_one(tx)
    .await?;
    Ok(news && in_a_row < IN_A_ROW)
}

/// An open link, as far as a new event needs it.
pub(crate) struct Link {
    id: String,
    pub task: String,
    wants: BTreeMap<String, How>,
    /// Deliver these even after the wait ends without them.
    awaited: BTreeSet<String>,
}

impl Link {
    /// What this task does with an event for which its artifact type, or Orchard, suggests that.
    pub fn how(&self, event: &str, suggests: How) -> How {
        // A wait changes delivery. Only that wait can turn the delivery into a wake.
        match self.wants.get(event).copied().unwrap_or(suggests) {
            How::Observe if self.awaited.contains(event) => How::Batch,
            how => how,
        }
    }
}

pub(crate) async fn open_links(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Vec<Link>> {
    let mut all = Vec::new();
    for (link, _) in read_links(tx, space, "l.artifact=?2", Some(artifact)).await? {
        let waits: Vec<String> = sqlx::query_scalar(
            "SELECT w.for_events FROM phase_facts f JOIN news_waits w ON w.space=f.space AND w.phase=f.phase
                AND w.generation=f.generation
            WHERE f.space=? AND f.task=? AND w.by_news=0 AND f.accepted=0 AND f.left_out=0",
        )
        .bind(space)
        .bind(&link.task)
        .fetch_all(&mut *tx)
        .await?;
        let mut awaited = BTreeSet::new();
        for text in waits {
            let on: Vec<WaitsFor> = from_json(&text)?;
            let on = on.into_iter().filter(|one| one.artifact == artifact);
            awaited.extend(on.flat_map(|one| one.events));
        }
        all.push(Link {
            id: link.id,
            task: link.task,
            wants: link.wants.into_iter().collect(),
            awaited,
        });
    }
    Ok(all)
}

/// Words of others are held until the owner sends them, or chose who wrote them. `free` says that
/// there are none in it.
pub(crate) async fn hand_on(
    tx: &mut SqliteConnection,
    space: &str,
    link: &Link,
    seq: i64,
    free: bool,
    wakes: bool,
) -> Result<()> {
    sqlx::query("INSERT INTO link_news(space,link,seq,state,wakes) VALUES (?,?,?,?,?)")
        .bind(space)
        .bind(&link.id)
        .bind(seq)
        .bind(if free { "waiting" } else { "held" })
        .bind(wakes)
        .execute(tx)
        .await?;
    Ok(())
}

/// Whether an agent waits for news of this artifact.
pub(crate) async fn is_waited_for(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<bool> {
    let open = waits(tx, space, None, true).await?;
    Ok((open.iter().flat_map(|wait| &wait.on)).any(|one| one.artifact == artifact))
}

/// Give a worker the news for its phase, with what may send itself on this account. It stays with the
/// worker until its run is over, see `news_goes_back` in the schema.
pub(crate) async fn take_news(
    tx: &mut SqliteConnection,
    worker: &Worker,
    account: &str,
    policy: RoutePolicy,
) -> Result<()> {
    let Worker {
        space,
        phase,
        generation,
    } = worker;
    let start = For::Phase(phase);
    let by_itself = dispatch(tx, space, account, policy, Trigger::ChosenComment, start).await?;
    let by_itself = by_itself == Some(Disposition::EligibleForDispatch);
    let ready: Vec<(String, i64, bool, bool)> = sqlx::query_as(
        "SELECT n.link, n.seq, n.state='held', n.times=0 FROM link_news n
        JOIN link_phases p USING(space,link)
        JOIN visible_artifact_news s ON s.space=n.space AND s.seq=n.seq
        JOIN artifact_links l ON l.space=n.space AND l.id=n.link
        WHERE n.space=?1 AND p.phase=?2 AND (n.state='waiting' OR ?3 AND n.state='held'
            AND (n.times>0 OR l.batches<?4)
            AND NOT EXISTS (SELECT 1 FROM review_referrals o JOIN review_rights a ON a.number=o.allowed_by
                    WHERE o.space=n.space AND o.seq=n.seq AND a.task=l.task)
                AND n.seq IN (SELECT seq FROM chosen_news WHERE space=?1))
        ORDER BY n.seq LIMIT ?5",
    )
    .bind(space)
    .bind(phase)
    .bind(by_itself)
    .bind(IN_A_ROW)
    .bind(MOST_AT_ONCE)
    .fetch_all(&mut *tx)
    .await?;
    let new = ready.iter().filter(|(_, _, held, first)| *held && *first);
    let batches: BTreeSet<_> = new.map(|(link, ..)| link).collect();
    for link in batches {
        sqlx::query("UPDATE artifact_links SET batches=batches+1 WHERE space=? AND id=?")
            .bind(space)
            .bind(link)
            .execute(&mut *tx)
            .await?;
    }
    for (link, seq, held, _) in &ready {
        let delivery: i64 = sqlx::query_scalar(
            "INSERT INTO deliveries(space,phase,seq,state,generation,automatic)
            VALUES (?,?,?,'leased',?,?) ON CONFLICT(space,phase,seq) DO UPDATE
            SET state='leased', generation=excluded.generation, automatic=excluded.automatic
            RETURNING id",
        )
        .bind(space)
        .bind(phase)
        .bind(seq)
        .bind(generation)
        .bind(held)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE link_news SET state='given', delivery=?, times=times+1, wakes=0
            WHERE space=? AND link=? AND seq=?",
        )
        .bind(delivery)
        .bind(space)
        .bind(link)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// The news that this worker has and did not deal with yet, oldest first.
pub(crate) async fn given(tx: &mut SqliteConnection, worker: &Worker) -> Result<Vec<GivenNews>> {
    let rows = sqlx::query(&format!(
        "SELECT s.delivery, s.times, r.* FROM deliveries d
        JOIN link_news s ON s.delivery=d.id AND s.state='given'
        JOIN ({NEWS_ROWS} true) r ON r.seq=d.seq
        WHERE d.space=?1 AND d.phase=?2 AND d.generation=?3 AND d.state='leased' ORDER BY d.seq"
    ))
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .fetch_all(tx)
    .await?;
    let read = |row: &SqliteRow| {
        Ok(GivenNews {
            id: row.try_get("delivery")?,
            news: news(row)?,
            seen_before: row.try_get::<i64, _>("times")? > 1,
        })
    };
    rows.iter().map(read).collect()
}

/// The worker said that it dealt with this message. Does nothing if it is no news of an artifact.
pub(crate) async fn settle(tx: &mut SqliteConnection, delivery: i64) -> Result<()> {
    sqlx::query("UPDATE link_news SET state='settled' WHERE delivery=? AND state='given'")
        .bind(delivery)
        .execute(tx)
        .await?;
    Ok(())
}

/// Another worker of the phase begins, so whatever the last one waited for is over. `by_owner` says
/// that they did something for the task, and then what went by itself is counted anew.
pub(crate) async fn goes_on(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
    by_owner: bool,
) -> Result<()> {
    sqlx::query(
        "UPDATE news_waits SET why='The phase went on before the news came.',
            ended=CAST(round(unixepoch('subsec')*1000) AS INTEGER)
        WHERE space=? AND phase=? AND ended IS NULL",
    )
    .bind(space)
    .bind(phase)
    .execute(&mut *tx)
    .await?;
    if by_owner {
        let task = "task=(SELECT task FROM phases WHERE space=?1 AND id=?2)";
        count_anew(tx, space, task, phase).await?;
    }
    Ok(())
}

/// Hand on what an agent waits for and what came since the reading that it saw. As in [`crate::artifacts`], a task
/// hears neither its own words nor the change of another one, and nothing that it dealt with comes again.
async fn came_since(
    tx: &mut SqliteConnection,
    space: &str,
    link: &str,
    one: &WaitsFor,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO link_news(space,link,seq,state,wakes)
        SELECT n.space, l.id, n.seq, iif(n.closed=1 OR n.action IS NOT NULL,'waiting','held'), 0
        FROM artifact_links l JOIN artifact_news n ON n.space=l.space AND n.artifact=?3
        WHERE l.space=?1 AND l.id=?2 AND n.reading>?4
        AND n.older=0 AND n.event IN (SELECT value FROM json_each(?5))
        AND (n.edited=1 OR NOT EXISTS (SELECT 1 FROM artifact_actions x WHERE x.space=n.space
            AND x.artifact=n.artifact AND x.entry=n.entry AND x.task=l.task))
        AND (n.event NOT IN (?6,?7) OR EXISTS (SELECT 1 FROM sendings s WHERE s.space=l.space
            AND s.task=l.task AND s.merged_as=json_extract(n.is_now,'$')))
        AND NOT EXISTS (SELECT 1 FROM link_news o JOIN artifact_links t ON t.space=o.space AND t.id=o.link
            WHERE o.space=n.space AND o.seq=n.seq AND t.task=l.task AND o.state IN ('settled','dismissed'))
        ON CONFLICT(space,link,seq) DO NOTHING",
    )
    .bind(space)
    .bind(link)
    .bind(&one.artifact)
    .bind(one.reading)
    .bind(json(&one.events))
    .bind(ARRIVED)
    .bind(LEFT)
    .execute(tx)
    .await?;
    Ok(())
}

/// The owner puts this work aside and takes it up again, or goes back to earlier work. That starts nothing, so no
/// agent of the task goes on by itself for what it waited for, whether that came or not. The news stays for whoever
/// comes next, also what nobody got while the phase was left out. With `only` it is about that phase of the task.
pub(crate) async fn ends_waits(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    only: Option<&str>,
    why: &str,
) -> Result<()> {
    let waited: Vec<String> = sqlx::query_scalar(
        "SELECT w.for_events FROM phase_facts f JOIN news_waits w ON w.space=f.space AND w.phase=f.phase
            AND w.generation=f.generation
        WHERE f.space=?1 AND f.task=?2 AND f.accepted=0 AND (?3 IS NULL OR f.phase=?3)",
    )
    .bind(space)
    .bind(task)
    .bind(only)
    .fetch_all(&mut *tx)
    .await?;
    for text in waited {
        for one in from_json::<Vec<WaitsFor>>(&text)? {
            let link: Option<String> = sqlx::query_scalar(
                "SELECT id FROM artifact_links WHERE space=? AND task=? AND artifact=? AND ended IS NULL",
            )
            .bind(space)
            .bind(task)
            .bind(&one.artifact)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(link) = link {
                came_since(tx, space, &link, &one).await?;
            }
        }
    }
    sqlx::query(
        "UPDATE news_waits SET by_news=0, why=?3,
            ended=coalesce(ended, CAST(round(unixepoch('subsec')*1000) AS INTEGER))
        WHERE space=?1 AND (ended IS NULL OR by_news=1)
        AND phase IN (SELECT id FROM phases WHERE space=?1 AND task=?2 AND (?4 IS NULL OR id=?4))
        AND generation=(SELECT max(w.generation) FROM workers w
            WHERE w.space=?1 AND w.phase=news_waits.phase)",
    )
    .bind(space)
    .bind(task)
    .bind(why)
    .bind(only)
    .execute(tx)
    .await?;
    Ok(())
}

async fn count_anew(tx: &mut SqliteConnection, space: &str, which: &str, of: &str) -> Result<()> {
    let sql =
        format!("UPDATE artifact_links SET batches=0 WHERE space=?1 AND {which} AND batches>0");
    sqlx::query(&sql).bind(space).bind(of).execute(tx).await?;
    Ok(())
}

pub(crate) async fn by_artifact(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: Option<&str>,
) -> Result<BTreeMap<String, Vec<LinkView>>> {
    let which = "(?2 IS NULL OR l.artifact=?2)";
    let mut all: BTreeMap<String, Vec<LinkView>> = BTreeMap::new();
    for (link, _) in read_links(tx, space, which, artifact).await? {
        all.entry(link.artifact.clone()).or_default().push(link);
    }
    Ok(all)
}

/// The open ones, in the order in which they were made, with how often words of others went by
/// themselves. `?2` is `of`.
async fn read_links(
    tx: &mut SqliteConnection,
    space: &str,
    which: &str,
    of: Option<&str>,
) -> Result<Vec<(LinkView, i64)>> {
    let sql = format!(
        "SELECT l.*, x.artifact AS from_artifact, iif(f.access_denied, 'Access denied', f.title) AS from_title, x.words AS from_words
        FROM artifact_links l
        LEFT JOIN artifact_actions x ON x.space=l.space AND x.id=l.who AND x.made=l.artifact
        LEFT JOIN artifacts f ON f.space=x.space AND f.id=x.artifact
        WHERE l.space=?1 AND {which} AND l.ended IS NULL ORDER BY l.at, l.rowid"
    );
    let rows = sqlx::query(&sql).bind(space).bind(of).fetch_all(tx).await?;
    let read = |row: &SqliteRow| {
        let wants: Vec<(String, String)> = from_json(row.try_get("wants")?)?;
        let wants = wants.into_iter();
        let link = LinkView {
            id: row.try_get("id")?,
            artifact: row.try_get("artifact")?,
            task: row.try_get("task")?,
            role: row.try_get("role")?,
            wants: wants
                .filter_map(|(event, how)| Some((event, How::named(&how)?)))
                .collect(),
            phase: row.try_get("phase")?,
            by: match row.try_get("by")? {
                "owner" => LinkedBy::Owner,
                "lead" => LinkedBy::Lead,
                _ => LinkedBy::Agent,
            },
            confirmed: row.try_get("confirmed")?,
            number: row.try_get("number")?,
            at: row.try_get("at")?,
            made_by: match row.try_get("from_artifact")? {
                Some(artifact) => {
                    let words: ActionWords = from_json(row.try_get("from_words")?)?;
                    Some(MadeBy {
                        artifact,
                        of: row.try_get("from_title")?,
                        action: words.title,
                    })
                }
                None => None,
            },
        };
        Ok((link, row.try_get("batches")?))
    };
    rows.iter().map(read).collect()
}

fn names(wants: &[(String, How)]) -> BTreeMap<&str, &str> {
    let all = wants.iter();
    all.map(|(event, how)| (&**event, how.name())).collect()
}

async fn has_phase(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: Option<&str>,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT ?3 IS NULL OR EXISTS (SELECT 1 FROM phases WHERE space=?1 AND task=?2 AND id=?3)",
    )
    .bind(space)
    .bind(task)
    .bind(phase)
    .fetch_one(tx)
    .await
}

/// Whether no other place than `new.place` can count for it without another word of the owner. One that
/// Orchard knows at no place yet is there from now on.
pub(crate) async fn stands_at(
    tx: &mut SqliteConnection,
    space: &str,
    new: &NewLink<'_>,
) -> Result<bool> {
    let Some(place) = new.place else {
        return Ok(true);
    };
    let known = sqlx::query(
        "SELECT id, place, place_before FROM artifacts WHERE space=? AND kind=? AND theirs=?",
    )
    .bind(space)
    .bind(new.kind)
    .bind(new.theirs)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(known) = known else {
        return Ok(true);
    };
    let there = place_of(&known)?;
    if there.counted().is_some() {
        return Ok(there.is_known_at(place));
    }
    sqlx::query("UPDATE artifacts SET place=? WHERE space=? AND id=?")
        .bind(place)
        .bind(space)
        .bind(known.try_get::<&str, _>("id")?)
        .execute(tx)
        .await?;
    Ok(true)
}

/// `confirmed` only counts for a link that is not there yet.
pub(crate) async fn link(
    tx: &mut SqliteConnection,
    space: &str,
    new: NewLink<'_>,
    (by, who, confirmed): (LinkedBy, &str, bool),
    now: i64,
) -> Result<Linked> {
    let known: Option<String> =
        sqlx::query_scalar("SELECT id FROM artifacts WHERE space=? AND kind=? AND theirs=?")
            .bind(space)
            .bind(new.kind)
            .bind(new.theirs)
            .fetch_optional(&mut *tx)
            .await?;
    let artifact = match known {
        Some(id) => {
            if let Some(link) = new.link {
                holds::linked_at(tx, space, &id, link).await?;
            }
            id
        }
        None => {
            let id = new_id(&mut *tx, "a").await?;
            sqlx::query(
                "INSERT INTO artifacts(space,id,kind,theirs,title,link,place,changed_at)
                VALUES (?,?,?,?,?,?,?,?)",
            )
            .bind(space)
            .bind(&id)
            .bind(new.kind)
            .bind(new.theirs)
            .bind(new.title)
            .bind(new.link)
            .bind(new.place)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            holds::meet(tx, space, &id).await?;
            id
        }
    };
    let there: Option<String> = sqlx::query_scalar(
        "SELECT id FROM artifact_links WHERE space=? AND artifact=? AND task=? AND ended IS NULL",
    )
    .bind(space)
    .bind(&artifact)
    .bind(new.task)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(link) = there {
        return Ok(Linked::Already(LinkIds { link, artifact }));
    }
    let id = new_id(&mut *tx, "k").await?;
    sqlx::query(
        "INSERT INTO artifact_links(space,id,artifact,task,role,wants,phase,by,who,confirmed,at)
        VALUES (?,?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(space)
    .bind(&id)
    .bind(&artifact)
    .bind(new.task)
    .bind(new.about.role)
    .bind(json(
        &names(new.about.wants).into_iter().collect::<Vec<_>>(),
    ))
    .bind(new.about.phase)
    .bind(by.name())
    .bind(who)
    .bind(confirmed)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    crate::flag_ends::link_changed(tx, space, new.task, &artifact, by == LinkedBy::Owner).await?;
    if confirmed {
        end_changed_terms(tx, space, &artifact).await?;
    }
    if let Some(project) = project_of(tx, space, new.task).await? {
        crate::requests_outside::reconsider(tx, space, &project, now).await?;
    }
    Ok(Linked::New(LinkIds { link: id, artifact }))
}

/// A phase that rested on its news does not wait for that any more once the link is for a later one, also
/// if the owner gives it back.
async fn change(tx: &mut SqliteConnection, space: &str, id: &str, about: About<'_>) -> Result<()> {
    let rested = resting(tx, space).await?;
    sqlx::query(
        "UPDATE artifact_links SET role=?, wants=?, phase=?, confirmed=1, number=number+1
        WHERE space=? AND id=?",
    )
    .bind(about.role)
    .bind(json(&names(about.wants).into_iter().collect::<Vec<_>>()))
    .bind(about.phase)
    .bind(space)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let rests = resting(tx, space).await?;
    for one in rested {
        if !rests.iter().any(|other| other.phase == one.phase) {
            let why = "The news came. You gave it to another phase.";
            stays_with_owner(tx, space, &one, why).await?;
        }
    }
    Ok(())
}

/// The open link that a tap is about, and its task. The error is what the tap gets instead.
pub(crate) async fn shown_link(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    what: &str,
    id: &str,
    number: Option<i64>,
) -> Result<std::result::Result<(LinkIds, String), Tapped<LinkIds>>> {
    let found: Option<(String, String, i64, bool)> = sqlx::query_as(
        "SELECT artifact, task, number, ended IS NULL FROM artifact_links WHERE space=? AND id=?",
    )
    .bind(tap.space)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let touches = match &found {
        Some((_, task, ..)) => Touches::Task(task),
        None => Touches::NoWork,
    };
    if let Some(earlier) = tap.earlier(tx, what, touches).await? {
        return Ok(Err(earlier.into()));
    }
    let Some((artifact, task, now, open)) = found else {
        return Ok(Err(Refusal::Missing.into()));
    };
    if !open || number.is_some_and(|number| number != now) {
        return Ok(Err(Refusal::Outdated.into()));
    }
    let link = id.into();
    Ok(Ok((LinkIds { link, artifact }, task)))
}

/// The waits of a whole space or of one task, of the newest worker of each phase.
async fn waits(
    tx: &mut SqliteConnection,
    space: &str,
    task: Option<&str>,
    only_open: bool,
) -> Result<Vec<NewsWaitView>> {
    let rows = sqlx::query(concat!(
        // A request can end without a new reading. Count it if it arrived after the wait
        // began. For earlier news only changes since the agent's reading count.
        "SELECT w.*, min(s.at) AS first, max(s.at) AS last,
            a.name AS check_account, CASE WHEN w.by_news THEN ",
        crate::beforehand::sign_in_change!("a", "r.signed_in", "r.sign_outs", "r.allowed_as"),
        " END AS sign_in_change
        FROM news_waits w JOIN phases p ON p.space=w.space AND p.id=w.phase
        JOIN runs r ON r.space=w.space AND r.phase=w.phase AND r.generation=w.generation
        JOIN accounts a ON a.space=r.space AND a.id=r.account
        LEFT JOIN link_phases l ON l.space=w.space AND l.phase=w.phase AND w.ended IS NULL
        LEFT JOIN link_news n ON n.space=l.space AND n.link=l.link AND n.state IN ('held','waiting')
        LEFT JOIN visible_artifact_news s ON s.space=n.space AND s.seq=n.seq AND (n.wakes=1 OR
            (s.older=0 AND EXISTS (SELECT 1 FROM json_each(w.for_events) wanted
                WHERE json_extract(wanted.value,'$.artifact')=s.artifact
                AND (s.seq>w.through OR s.reading>json_extract(wanted.value,'$.reading'))
                AND s.event IN (SELECT value FROM json_each(wanted.value,'$.events')))))
        WHERE w.space=?1 AND (?2 IS NULL OR p.task=?2) AND (?3=0 OR w.ended IS NULL)
        AND w.generation=(SELECT max(o.generation) FROM workers o
            WHERE o.space=w.space AND o.phase=w.phase)
        GROUP BY w.rowid ORDER BY w.since, w.rowid"
    ))
    .bind(space)
    .bind(task)
    .bind(only_open)
    .fetch_all(tx)
    .await?;
    let read = |row: &SqliteRow| {
        let ended: Option<i64> = row.try_get("ended")?;
        let since: i64 = row.try_get("since")?;
        let until = row.try_get("until")?;
        let came: Option<(i64, i64)> = Option::zip(row.try_get("first")?, row.try_get("last")?);
        // What came before it began to wait counts from then.
        let came = came.filter(|_| ended.is_none());
        let came = came.map(|(first, last)| ends_at(first.max(since), last.max(since), until));
        Ok(NewsWaitView {
            phase: row.try_get("phase")?,
            on: from_json(row.try_get("for_events")?)?,
            since,
            until,
            ends_at: came,
            check_account: crate::CheckSignIn::read(row)?,
            ended,
            why: row.try_get("why")?,
        })
    };
    rows.iter().map(read).collect()
}

/// Why a wait without news is over.
async fn why_over(
    tx: &mut SqliteConnection,
    space: &str,
    wait: &NewsWaitView,
    usable: &BTreeSet<String>,
    now: i64,
) -> Result<Option<String>> {
    let facts = PhaseFacts::read(tx, space, &wait.phase).await?;
    match facts.map(|facts| facts.status) {
        None => return Ok(Some(SWITCHED_OFF.into())),
        Some(Status::Done) => return Ok(Some("The phase is over.".into())),
        Some(Status::LeftOut) => return Ok(Some(WENT_ON.into())),
        Some(_) => {}
    }
    if wait.until <= now {
        return Ok(Some("The news did not come in time.".into()));
    }
    for one in &wait.on {
        let row = sqlx::query(
            "SELECT iif(a.access_denied, 'Access denied', a.title) AS title, a.kind, a.gone, a.why_since, EXISTS (SELECT 1 FROM link_phases l
                WHERE l.space=a.space AND l.artifact=a.id AND l.phase=?3) AS linked
            FROM artifacts a WHERE a.space=?1 AND a.id=?2",
        )
        .bind(space)
        .bind(&one.artifact)
        .bind(&wait.phase)
        .fetch_one(&mut *tx)
        .await?;
        let title: &str = row.try_get("title")?;
        let since: Option<i64> = row.try_get("why_since")?;
        let why = if !row.try_get("linked")? {
            "is not linked to this task any more"
        } else if row.try_get("gone")? {
            "is gone"
        } else if !usable.contains(row.try_get::<&str, _>("kind")?) {
            "is of an artifact type that may not run now"
        } else if since.is_some_and(|since| since + UNREADABLE <= now) {
            "could not be read for an hour"
        } else {
            continue;
        };
        return Ok(Some(format!("“{title}” {why}.")));
    }
    Ok(None)
}
