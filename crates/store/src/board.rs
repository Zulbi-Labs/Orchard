//! What is known about every task of a space, and what a change of one means for the others.
//! The rules are in [`orchard_core::point`] and [`orchard_core::wait`]. See decision 009.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    beforehand::{Ended, runs_as},
    point::{self, News, Point, Reading, Source, Stage, Word},
    wait::{
        self, About, Affected, Flag, Listed, Sent, Step, Wait, holding, in_vain, sentence, turned,
    },
};
use sqlx::{Error, Result, Row, SqliteConnection};

use crate::{
    Store,
    beforehand::{self, Beforehand, GoesOnView, Named, StartsShown, StartsView, note_rests},
    flag_ends,
    leads::may_act,
    values::{json, point_name, point_named, step_name, step_named},
    workers::Worker,
};

/// What a task waits for and what is known about its own points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanView {
    /// Goes up with every new flag or list of waits. 0 before the first one.
    pub version: i64,
    pub flag: Option<String>,
    pub flag_by_owner: bool,
    pub waits: Vec<WaitView>,
    /// What the step that the task is at waits for, in a sentence.
    pub says: Option<String>,
    /// Oldest first, also those about an earlier result or flag, which count for nothing.
    pub words: Vec<WordView>,
    /// The results that stand as merged, also an earlier one, see [`point::Task::is_merged`].
    pub merged: Vec<String>,
    /// The changes that the design has now, in order.
    pub changes: Vec<ChangeLine>,
    pub stage: Stage,
    /// Since when it is done, in Unix milliseconds.
    pub done: Option<i64>,
    pub dropped: Option<Dropped>,
    /// The tasks that wait for it and are not finished.
    pub waited_for_by: Vec<String>,
    /// It reviews a commit of somebody else.
    pub only_reads: bool,
    /// What the owner approved to start by itself, as long as something of it did not start.
    pub starts: Option<StartsView>,
    /// By phase, what goes on because the owner answered. Not what went on since.
    pub goes_on: Vec<(String, GoesOnView)>,
    /// The newest such approval, also if all of it has started.
    pub starts_shown: StartsShown,
    /// Its project is paused, and the owner did not choose this task to go on.
    pub held: bool,
    /// The owner archived its project, so nobody can change it now.
    pub archived: bool,
    /// Goes up whenever the owner lets the task go on in a paused project or holds it again, and
    /// whenever such an approval is saved or ends. A tap that lets it go on names it.
    pub pace: i64,
}

/// One change of a task, as a list shows it. See [`crate::LineView`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeLine {
    pub id: String,
    /// `None` if no design names changes.
    pub name: Option<String>,
    pub title: Option<String>,
    pub is_merged: bool,
    /// GitHub merged another head and nobody has confirmed the accepted work in the branch.
    pub needs_settling: bool,
    pub result: Option<String>,
}

/// The owner dropped the task and did not take it up again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    /// In Unix milliseconds.
    pub at: i64,
    pub by: String,
    /// Empty if completing an initiative dropped it.
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitView {
    pub wait: Wait<String>,
    pub reads: Reading,
    pub why: String,
    /// The owner set it, or the Lead put this stricter one in place of one that they set.
    pub by_owner: bool,
    /// It counts as merged, and the base branch of its project does not show the accepted commit. So
    /// a worker that starts now may not get that code. Never for a review, which has none.
    pub not_in_base: bool,
    /// The first step that this still holds back or will, in a sentence. `None` once the point is
    /// reached or the task is finished.
    pub says: Option<String>,
}

/// What somebody said about a point outside Orchard. Times are in Unix milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordView {
    pub by: Speaker,
    pub point: Point,
    pub reached: bool,
    pub result: String,
    pub flag: Option<String>,
    /// When the answer changed. It decides which word counts.
    pub at: i64,
    /// When it was last read.
    pub read_at: i64,
    /// Its source can still be read. Always true for the owner.
    pub fresh: bool,
    /// How far a flag is on, in the connector's words.
    pub on_for: Option<String>,
    /// The commits, the connector's record or the owner's note.
    pub proof: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Speaker {
    Repository,
    Connector(String),
    Owner(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewsView {
    pub seq: i64,
    pub says: String,
    /// In Unix milliseconds.
    pub at: i64,
    /// The tasks it names.
    pub tasks: Vec<String>,
}

impl Store {
    /// The plan of each task in the space, by the task's ID.
    pub async fn plans(&self, space: &str) -> Result<BTreeMap<String, PlanView>> {
        let board = Board::read(&mut *self.0.begin().await?, space).await?;
        let words = board.words();
        let look = board.look(&words);
        let plans = board.tasks.iter();
        Ok(plans
            .map(|known| (known.id.clone(), look.view(known)))
            .collect())
    }

    /// The news after number `after`, oldest first and at most `limit`.
    pub async fn news_after(&self, space: &str, after: i64, limit: i64) -> Result<Vec<NewsView>> {
        let rows: Vec<(i64, String, i64, String)> = sqlx::query_as(
            "SELECT n.seq, n.says, n.at, t.task FROM (SELECT * FROM news
                WHERE space=? AND seq>? ORDER BY seq LIMIT ?) n JOIN news_tasks t USING(seq)
            ORDER BY n.seq, t.rowid",
        )
        .bind(space)
        .bind(after)
        .bind(limit.max(0))
        .fetch_all(&self.0)
        .await?;
        Ok(gather(rows))
    }

    /// The news about the Lead's project that no finished run of it was given: the last `limit`,
    /// oldest first, and how many are left out before them. The same run gets them again each time.
    /// `None` means that it was fenced.
    pub async fn news_for_lead(
        &self,
        lead: &Worker,
        limit: i64,
    ) -> Result<Option<(Vec<NewsView>, i64)>> {
        let Worker {
            space,
            phase,
            generation,
        } = lead;
        let mut tx = self.write().await?;
        if !may_act(&mut tx, lead).await? {
            tx.commit().await?;
            return Ok(None);
        }
        let new: Vec<i64> = sqlx::query_scalar(
            "SELECT DISTINCT n.seq FROM news_tasks n JOIN tasks t ON t.space=n.space AND t.id=n.task
            WHERE n.space=?1 AND t.project=(SELECT project FROM phases WHERE space=?1 AND id=?2)
            AND n.seq>(SELECT coalesce(max(l.seq),0) FROM lead_news l
                JOIN runs r USING(space,phase,generation)
                WHERE l.space=?1 AND l.phase=?2 AND r.ending='finished')
            ORDER BY n.seq DESC",
        )
        .bind(space)
        .bind(phase)
        .fetch_all(&mut *tx)
        .await?;
        let given: Vec<_> = new.iter().take(limit.max(0) as usize).collect();
        let Some(newest) = given.first() else {
            tx.commit().await?;
            return Ok(Some((vec![], 0)));
        };
        sqlx::query(
            "INSERT INTO lead_news(space,phase,generation,seq) VALUES (?,?,?,?)
            ON CONFLICT DO UPDATE SET seq=excluded.seq",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .bind(newest)
        .execute(&mut *tx)
        .await?;
        let rows = sqlx::query_as(
            "SELECT n.seq, n.says, n.at, t.task FROM news n JOIN news_tasks t USING(seq)
            WHERE n.seq IN (SELECT value FROM json_each(?)) ORDER BY n.seq, t.rowid",
        )
        .bind(json(&given))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some((gather(rows), (new.len() - given.len()) as i64)))
    }

    /// The last `limit` news before one of them, or of all, oldest first.
    pub async fn news_before(
        &self,
        space: &str,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<NewsView>> {
        let before = before.unwrap_or(i64::MAX);
        let last: i64 = sqlx::query_scalar(
            "SELECT coalesce(max(seq),0) FROM (SELECT seq FROM news
            WHERE space=? AND seq<? ORDER BY seq DESC LIMIT -1 OFFSET ?)",
        )
        .bind(space)
        .bind(before)
        .bind(limit.max(0))
        .fetch_one(&self.0)
        .await?;
        let mut news = self.news_after(space, last, limit).await?;
        news.retain(|one| one.seq < before);
        Ok(news)
    }
}

pub(crate) struct Phase {
    /// Its place among all steps of the workflow, from 1. The same step of each change has the same one.
    number: u32,
    /// The change that it builds. `None` if an agent designs in it.
    line: Option<String>,
    name: String,
    parallel: Option<String>,
    accepted: Option<String>,
    left_out: bool,
    /// A worker was here. Of a phase that is the task's step now, this is what
    /// [`orchard_core::phase::went_ahead`] asks.
    begun: bool,
    /// An agent designs in it. It is over once a design is approved, also without a result of its own.
    designs: bool,
}

/// What was said about a task, see the table `plans`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Said {
    announced: Option<Point>,
    step: Option<Step>,
    free: bool,
    done: Option<i64>,
}

pub(crate) struct Heard {
    pub id: i64,
    pub view: WordView,
}

impl Heard {
    pub fn word(&self) -> Word<'_> {
        let view = &self.view;
        Word {
            source: match &view.by {
                Speaker::Repository => Source::Repository,
                Speaker::Connector(name) => Source::Connector(name),
                Speaker::Owner(_) => Source::Owner,
            },
            point: view.point,
            reached: view.reached,
            result: &view.result,
            flag: view.flag.as_deref(),
            at: view.at,
            fresh: view.fresh,
            old: false,
        }
    }
}

/// The last look at the pull request that counts for a change.
struct Pull {
    result: String,
    commit: String,
    merged: bool,
    as_sent: bool,
    same_files: bool,
}

/// Whether the accepted work is accounted for when the pull request alone cannot prove that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Work {
    Current,
    Unconfirmed,
    Reopened,
}

/// A report from the branch can arrive before the next look at the pull request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Merge<'a> {
    Open,
    Unread,
    Otherwise(Work),
    Accepted(&'a str),
}

impl Merge<'_> {
    pub fn settled(self) -> bool {
        self != Self::Open
    }

    pub fn current(self) -> bool {
        !matches!(self, Self::Open | Self::Otherwise(Work::Reopened))
    }
}

pub(crate) struct Known {
    pub id: String,
    pub project: String,
    /// The owner archived its project.
    pub archived: bool,
    pub title: String,
    /// The newest approval, or 0.
    pub publication: i64,
    pub dropped: Option<Dropped>,
    /// Those that are on, in order.
    phases: Vec<Phase>,
    /// The numbers of the steps that design, once the owner accepted a brief.
    designing: BTreeSet<u32>,
    pub version: i64,
    pub flag: Option<String>,
    pub flag_by_owner: bool,
    pub flag_at: Option<i64>,
    said: Said,
    /// Each with its reason.
    pub waits: Vec<(Listed<String>, String)>,
    pub heard: Vec<Heard>,
    beforehand: Option<Beforehand>,
    answered: Vec<Beforehand>,
    held: bool,
    pace: i64,
    /// It reviews a commit of somebody else.
    pub only_reads: bool,
    pulls: BTreeMap<String, Pull>,
    /// The changes of the design, in order.
    lines: Vec<String>,
    /// What the design calls each of them.
    names: Vec<(Option<String>, Option<String>)>,
    /// Of each of them, the result of its last phase that was not left out.
    results: Vec<Option<String>>,
    /// The other changes, on which nobody works, with the same.
    left_out: Vec<(String, Option<String>)>,
    pub rollout: Option<crate::rollouts::Reach>,
    ends: Ends,
}

impl Known {
    /// The result of the last change, if every change has one.
    pub fn result(&self) -> Option<&str> {
        let results: Option<Vec<_>> = self.results.iter().map(Option::as_deref).collect();
        results?.pop()
    }

    /// The accepted result of this change, also if the design left it out.
    pub fn result_of(&self, line: &str) -> Option<&str> {
        let named = self.lines.iter().zip(&self.results);
        let out = self.left_out.iter().map(|(line, result)| (line, result));
        let its = named.chain(out).find(|(one, _)| *one == line);
        its.and_then(|(_, result)| result.as_deref())
    }

    /// The accepted result of this change, if the design left it out. `None` for one that it has.
    pub fn left_out(&self, line: &str) -> Option<Option<&str>> {
        let mut out = self.left_out.iter();
        out.find(|(one, _)| one == line)
            .map(|(_, result)| result.as_deref())
    }

    /// The results that the task has now, one for each change that has one, in order.
    pub fn results(&self) -> impl Iterator<Item = &str> {
        self.results.iter().flatten().map(String::as_str)
    }

    pub fn counted_results(&self) -> impl Iterator<Item = &str> {
        self.also().into_iter().chain(self.counted())
    }

    /// The results beside [`Known::result`], for [`Known::task`].
    pub fn also(&self) -> Vec<&str> {
        let whole = self.result().is_some();
        let mut all: Vec<_> = self.results().collect();
        if whole {
            all.pop();
        }
        all
    }

    /// Also if the design left out all but one of them. What was said until then was about each.
    pub fn has_several(&self) -> bool {
        self.lines.len() + self.left_out.len() > 1
    }

    /// The flag of several changes is about all of them, and another version of the design can put them into
    /// another order. So what was said about it is about [`Known::result`], whichever that was then, as long as
    /// nobody accepted one of the results of now later. `accepted` has when that was.
    fn heard_of_the_task(&mut self, accepted: &BTreeMap<String, i64>) {
        let Some(result) = self.result().map(str::to_owned) else {
            return;
        };
        let newest = self.results().filter_map(|one| accepted.get(one)).max();
        let newest = newest.copied().unwrap_or(0);
        self.heard.retain_mut(|heard| {
            let word = &mut heard.view;
            if word.flag.is_none() {
                return true;
            }
            word.result.clone_from(&result);
            word.read_at >= newest
        });
    }

    /// The result that the points of the task are about. The change that takes a flag out of the code
    /// is none of what others wait for, so until that one is the work of the task, and while it is, the
    /// one from before stands for it.
    pub fn counted(&self) -> Option<&str> {
        let now = self.result();
        let stands = self.ends.was.as_ref().filter(|(_, by)| match by {
            None => true,
            Some(merged) => now == Some(merged),
        });
        stands.map_or(now, |(was, _)| Some(was))
    }

    /// The task as its points read it, see [`Known::counted`].
    pub fn counts<'a>(&'a self, words: &'a (Vec<Word<'a>>, Vec<&'a str>)) -> point::Task<'a> {
        point::Task {
            result: self.counted(),
            ..self.task(words)
        }
    }

    /// `words` are its own, in the form that the rules take, and `also` is what [`Known::also`] gives.
    pub fn task<'a>(&'a self, (words, also): &'a (Vec<Word<'a>>, Vec<&'a str>)) -> point::Task<'a> {
        point::Task {
            approved: self.approved(),
            result: self.result(),
            also,
            several: self.has_several(),
            flag: self.flag.as_deref(),
            new_flag: false,
            dropped: self.dropped.is_some(),
            only_reads: self.only_reads,
            clean_up: self.ends.clean_up,
            words,
        }
    }

    fn waits_for_acceptance(&self, position: u32, line: &Option<String>) -> Option<&str> {
        let current = self
            .phases
            .iter()
            .find(|step| step.number == position && step.line == *line)?;
        let before = self.phases.iter().rev().find(|step| {
            step.number < position
                && step.line == *line
                && (current.parallel.is_none() || step.parallel != current.parallel)
        })?;
        if let Some(group) = &before.parallel {
            let pending = self.phases.iter().any(|step| {
                step.line == *line && step.parallel == before.parallel && !self.is_over(step)
            });
            return pending.then_some(group);
        }
        (!self.is_over(before)).then_some(&before.name)
    }

    fn is_over(&self, phase: &Phase) -> bool {
        phase.accepted.is_some() || phase.designs && self.approved()
    }

    pub fn approved(&self) -> bool {
        self.publication > 0
    }

    pub fn done(&self) -> Option<i64> {
        self.said.done
    }

    pub fn flag(&self) -> Flag<'_> {
        Flag {
            name: self.flag.as_deref(),
            by_owner: self.flag_by_owner,
        }
    }

    /// Everything that was said about it, in the form that the rules take.
    pub fn words(&self) -> Vec<Word<'_>> {
        let was = self.ends.was.as_ref().map(|(was, _)| &**was);
        let words = self.heard.iter().map(|heard| {
            let word = heard.word();
            // Nobody asks about these any more: that work gave way to the change that takes the flag
            // out, and no code asks for the flag.
            let rests = Some(word.result) == was && word.reached && word.point == Point::Merged;
            Word {
                old: Some(heard.view.read_at) < self.flag_at,
                fresh: word.fresh || rests,
                ..word
            }
        });
        words.collect()
    }

    /// The base branch of its project has the accepted commit of each change, as far as the repository
    /// said.
    fn in_base(&self) -> bool {
        let has = |result: &str| {
            let words = self.heard.iter().map(|heard| &heard.view);
            let merged =
                words.filter(|word| word.by == Speaker::Repository && word.result == result);
            merged
                .max_by_key(|word| word.at)
                .is_some_and(|word| word.reached)
        };
        self.counted().is_some() && self.counted_results().all(has)
    }

    /// What GitHub said last about the accepted result of each change, for a wait that only a merge ends.
    /// One that is open is what is missing, whatever is merged beside it.
    fn sent(&self, until: Point) -> Option<Sent> {
        let is_merge = until == Point::Merged || until == Point::Done && self.flag.is_none();
        self.counted().filter(|_| is_merge)?;
        let mut sent = Sent::Merged;
        for (line, result) in self.lines.iter().zip(self.counted_results()) {
            let pull = self.pulls.get(line)?;
            if !pull.as_sent || result != pull.result {
                return None;
            }
            if !pull.merged {
                sent = Sent::Open;
            }
        }
        Some(sent)
    }

    pub fn list(&self) -> Vec<Wait<String>> {
        let waits = self.waits.iter();
        waits.map(|(listed, _)| listed.wait.clone()).collect()
    }

    /// The phase with this number, or the next one if that is off. `None` after the last one.
    fn phase(&self, number: u32) -> Option<&Phase> {
        self.phases.iter().find(|phase| phase.number >= number)
    }

    /// A wait for a step that is off holds back whatever comes next, and that is what it says.
    fn name_of(&self, step: Step) -> &str {
        match step {
            Step::Designing => "Writing the brief",
            Step::Phase(number) => self.phase(number).map_or("Merging", |phase| &phase.name),
            Step::Merging => "Merging",
        }
    }
}

/// How far the flags of a task are on their way out, see [`crate::flag_ends`].
#[derive(Clone, Debug, Default)]
pub(crate) struct Ends {
    pub clean_up: point::CleanUp,
    /// The result that was accepted before the newest change that takes one out, and the result of that
    /// change once it is merged.
    pub was: Option<(String, Option<String>)>,
}

/// The task, the place in the workflow, the name, the accepted result, whether it was left out, whether a
/// worker was there, its reviewer group and the change that it builds.
pub(crate) type PhaseRow = (
    String,
    u32,
    String,
    Option<String>,
    bool,
    bool,
    Option<String>,
    Option<String>,
);

/// Every task of a space from one moment, oldest first.
pub(crate) struct Board {
    pub tasks: Vec<Known>,
    /// Where each of them is.
    places: BTreeMap<String, usize>,
    /// Those that wait for each task, oldest first.
    waiting: BTreeMap<String, Vec<usize>>,
}

impl Board {
    pub async fn read(tx: &mut SqliteConnection, space: &str) -> Result<Self> {
        let phases: Vec<PhaseRow> = sqlx::query_as(
            "SELECT p.task, coalesce(p.place,p.position), p.name, r.id, EXISTS (SELECT 1 FROM left_out_now o
                WHERE o.space=p.space AND o.task=p.task AND o.line=p.line AND o.position<p.position),
            EXISTS (SELECT 1 FROM workers w
                WHERE w.space=p.space AND w.phase=p.id),
            CASE WHEN p.parallel THEN p.part_of END, p.line
            FROM phases p LEFT JOIN results r ON r.space=p.space AND r.phase=p.id
                AND r.decision='accepted' AND r.superseded=0
            WHERE p.space=? AND p.task IS NOT NULL AND NOT EXISTS (SELECT 1 FROM steps_off x
                WHERE x.space=p.space AND x.phase=p.id) ORDER BY p.position",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        Self::with(tx, space, phases).await
    }

    /// The same, if somebody has read the phases of every task that are on already, in order.
    pub async fn with(
        tx: &mut SqliteConnection,
        space: &str,
        phases: Vec<PhaseRow>,
    ) -> Result<Self> {
        let rows = sqlx::query(
            "SELECT t.title, t.project, EXISTS (SELECT 1 FROM archived_projects j
                WHERE j.space=t.space AND j.project=t.project) AS archived, p.*, (SELECT coalesce(max(b.number),0) FROM publications b
                WHERE b.space=t.space AND b.task=t.id) AS publication, d.at AS dropped, d.by,
            d.note, s.pace, EXISTS (SELECT 1 FROM held_tasks h
                WHERE h.space=t.space AND h.task=t.id) AS held,
            EXISTS (SELECT 1 FROM reviews v
                WHERE v.space=t.space AND v.task=t.id) AS only_reads
            FROM tasks t JOIN plans p ON p.space=t.space AND p.task=t.id
            JOIN task_paces s ON s.space=t.space AND s.task=t.id
            LEFT JOIN drops d ON d.space=t.space AND d.task=t.id AND d.taken_up IS NULL
            WHERE t.space=? ORDER BY t.rowid",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        let tasks = rows.iter().map(|row| {
            let announced: Option<&str> = row.try_get("announced")?;
            let step: Option<&str> = row.try_get("step")?;
            Ok(Known {
                id: row.try_get("task")?,
                project: row.try_get("project")?,
                archived: row.try_get("archived")?,
                title: row.try_get("title")?,
                publication: row.try_get("publication")?,
                dropped: match row.try_get("dropped")? {
                    Some(at) => Some(Dropped {
                        at,
                        by: row.try_get("by")?,
                        note: row.try_get("note")?,
                    }),
                    None => None,
                },
                phases: Vec::new(),
                designing: BTreeSet::new(),
                version: row.try_get("version")?,
                flag: row.try_get("flag")?,
                flag_by_owner: row.try_get("flag_by_owner")?,
                flag_at: row.try_get("flag_at")?,
                said: Said {
                    announced: announced.map(point_named).transpose()?,
                    step: step.map(step_named).transpose()?,
                    free: row.try_get("free")?,
                    done: row.try_get("done")?,
                },
                waits: Vec::new(),
                heard: Vec::new(),
                beforehand: None,
                answered: Vec::new(),
                held: row.try_get("held")?,
                pace: row.try_get("pace")?,
                only_reads: row.try_get("only_reads")?,
                pulls: BTreeMap::new(),
                lines: Vec::new(),
                names: Vec::new(),
                results: Vec::new(),
                left_out: Vec::new(),
                rollout: None,
                ends: Ends::default(),
            })
        });
        let tasks = tasks.collect::<Result<Vec<_>>>()?;
        let places = tasks.iter().enumerate();
        let places: BTreeMap<_, _> = places.map(|(at, known)| (known.id.clone(), at)).collect();
        let place = |id: &str| places.get(id).copied().ok_or(Error::RowNotFound);
        let mut tasks = tasks;

        for (task, number, name, accepted, left_out, begun, parallel, line) in phases {
            tasks[place(&task)?].phases.push(Phase {
                number,
                line,
                name,
                parallel,
                accepted,
                left_out,
                begun,
                designs: false,
            });
        }

        let designing: Vec<(String, u32, bool)> = sqlx::query_as(
            "SELECT p.task, p.position,
            EXISTS (SELECT 1 FROM brief_yes y WHERE y.space=p.space AND y.task=p.task)
            FROM phases p WHERE p.space=? AND p.designs=1",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        for (task, number, may_begin) in designing {
            let known = &mut tasks[place(&task)?];
            let mut phases = known.phases.iter_mut();
            if let Some(phase) = phases.find(|phase| phase.number == number) {
                phase.designs = true;
            }
            if may_begin {
                known.designing.insert(number);
            }
        }

        let waits: Vec<(String, String, String, String, String, bool)> = sqlx::query_as(
            "SELECT task, step, other, until, why, by_owner FROM waits
            WHERE space=? ORDER BY place",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        for (task, step, on, until, why, by_owner) in waits {
            // Nobody merges a review. Accepted is its end, and what waits for it says so.
            let until = match point_named(&until)? {
                Point::Merged | Point::Done if tasks[place(&on)?].only_reads => Point::Accepted,
                until => until,
            };
            let wait = Wait {
                step: step_named(&step)?,
                on,
                until,
            };
            let listed = Listed { wait, by_owner };
            tasks[place(&task)?].waits.push((listed, why));
        }

        let lines = sqlx::query(
            "SELECT l.task, l.id, l.out_by IS NOT NULL AS is_out, l.name, l.title, r.result
            FROM lines l LEFT JOIN task_results r ON r.space=l.space AND r.line=l.id
            WHERE l.space=? ORDER BY l.number",
        )
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        for row in &lines {
            let task: &str = row.try_get("task")?;
            let known = &mut tasks[place(task)?];
            let line = row.try_get("id")?;
            let result = row.try_get("result")?;
            if row.try_get("is_out")? {
                known.left_out.push((line, result));
            } else {
                let name = row.try_get("name")?;
                let title = row.try_get("title")?;
                known.results.push(result);
                known.lines.push(line);
                known.names.push((name, title));
            }
        }

        let as_sent = crate::holds::AS_SENT;
        let pulls = sqlx::query(&format!(
            "SELECT s.task,s.line,s.result,s.commit_id,s.stood='merged' AS merged,
                ({as_sent}) AS as_sent,r.files=s.files AS same_files
            FROM sendings s JOIN results r ON r.space=s.space AND r.id=s.result
            WHERE s.space=? AND s.later IS NULL AND s.stood IN ('open','merged')"
        ))
        .bind(space)
        .fetch_all(&mut *tx)
        .await?;
        for row in pulls {
            let known = &mut tasks[place(row.try_get("task")?)?];
            known.pulls.insert(
                row.try_get("line")?,
                Pull {
                    result: row.try_get("result")?,
                    commit: row.try_get("commit_id")?,
                    merged: row.try_get("merged")?,
                    as_sent: row.try_get("as_sent")?,
                    same_files: row.try_get("same_files")?,
                },
            );
        }

        for (task, ends) in flag_ends::of_tasks(tx, space).await? {
            tasks[place(&task)?].ends = ends;
        }
        for (task, one) in beforehand::read(tx, space, None).await? {
            tasks[place(&task)?].beforehand = Some(one);
        }
        for (task, one) in beforehand::answered(tx, space, None).await? {
            tasks[place(&task)?].answered.push(one);
        }

        let words = sqlx::query("SELECT * FROM words WHERE space=? ORDER BY id")
            .bind(space)
            .fetch_all(&mut *tx)
            .await?;
        for row in &words {
            let name: String = row.try_get("name")?;
            let view = WordView {
                by: match row.try_get("source")? {
                    "repository" => Speaker::Repository,
                    "connector" => Speaker::Connector(name),
                    _ => Speaker::Owner(name),
                },
                point: point_named(row.try_get("point")?)?,
                reached: row.try_get("reached")?,
                result: row.try_get("result")?,
                flag: row.try_get("flag")?,
                at: row.try_get("at")?,
                read_at: row.try_get("read_at")?,
                fresh: row.try_get("fresh")?,
                on_for: row.try_get("on_for")?,
                proof: row.try_get("proof")?,
            };
            let id = row.try_get("id")?;
            tasks[place(row.try_get("task")?)?]
                .heard
                .push(Heard { id, view });
        }
        let flags = |known: &Known| {
            known.has_several() && known.heard.iter().any(|heard| heard.view.flag.is_some())
        };
        if tasks.iter().any(flags) {
            // Of a result from before Orchard kept that nobody knows it.
            let accepted: Vec<(String, i64)> = sqlx::query_as(
                "SELECT d.result, max(d.turn) FROM result_decisions d
                JOIN results r ON r.space=d.space AND r.id=d.result
                JOIN phases p ON p.space=r.space AND p.id=r.phase
                WHERE d.space=?1 AND d.turn IS NOT NULL AND r.decision='accepted' AND r.superseded=0
                AND EXISTS (SELECT 1 FROM words w WHERE w.space=?1 AND w.task=p.task AND w.flag IS NOT NULL)
                GROUP BY d.result",
            )
            .bind(space)
            .fetch_all(&mut *tx)
            .await?;
            let accepted = accepted.into_iter().collect();
            for known in tasks.iter_mut().filter(|known| flags(known)) {
                known.heard_of_the_task(&accepted);
            }
        }
        let mut waiting: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (at, known) in tasks.iter().enumerate() {
            for (listed, _) in &known.waits {
                let waiters = waiting.entry(listed.wait.on.clone()).or_default();
                // Two waits for the same task come right after each other here.
                if waiters.last() != Some(&at) {
                    waiters.push(at);
                }
            }
        }
        let mut board = Self {
            tasks,
            places,
            waiting,
        };
        let current = crate::rollouts::current(tx, space, &board).await?;
        for task in &mut board.tasks {
            task.rollout = current.get(&task.id).copied();
            for heard in &mut task.heard {
                let word = &mut heard.view;
                if matches!(&word.by, Speaker::Connector(name) if name == crate::rollouts::CONNECTOR)
                {
                    word.fresh &= task.rollout.is_some_and(|reach| {
                        let reached = match word.point {
                            Point::FlagEveryone => reach.everyone.report(),
                            Point::FlagSome => reach.share.map(|share| share > 0.0),
                            _ => return false,
                        };
                        reached == Some(word.reached)
                    });
                }
            }
        }
        Ok(board)
    }

    /// `None` if nothing about this task needs it: it waits for no other one, and none of its changes stands
    /// on another. So it is for most.
    pub async fn if_asked(
        tx: &mut SqliteConnection,
        space: &str,
        task: &str,
    ) -> Result<Option<Self>> {
        let stands: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM lines
            WHERE space=? AND task=? AND stands_on IS NOT NULL AND out_by IS NULL)",
        )
        .bind(space)
        .bind(task)
        .fetch_one(&mut *tx)
        .await?;
        match stands {
            true => Ok(Some(Self::read(tx, space).await?)),
            false => Self::if_waiting(tx, space, Some(task)).await,
        }
    }

    /// `None` if no task, or not this one, waits for anything. Most do not.
    pub async fn if_waiting(
        tx: &mut SqliteConnection,
        space: &str,
        task: Option<&str>,
    ) -> Result<Option<Self>> {
        let waits: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM waits WHERE space=?1 AND (?2 IS NULL OR task=?2))",
        )
        .bind(space)
        .bind(task)
        .fetch_one(&mut *tx)
        .await?;
        Ok(if waits {
            Some(Self::read(tx, space).await?)
        } else {
            None
        })
    }

    pub fn find(&self, task: &str) -> Option<&Known> {
        self.places.get(task).map(|at| &self.tasks[*at])
    }

    /// Each task of this project with the result that its points are about, see [`Known::counted`].
    pub fn counted_of(&self, project: &str) -> Vec<(&str, &str)> {
        let tasks = self.tasks.iter().filter(|known| known.project == project);
        tasks
            .flat_map(|known| known.counted_results().map(|result| (&*known.id, result)))
            .collect()
    }

    /// How many of its first phases design.
    pub fn designs(&self, task: &str) -> u32 {
        let phases = self.find(task).into_iter().flat_map(|known| &known.phases);
        phases.map(|phase| u32::from(phase.designs)).sum()
    }

    /// The tasks that wait for this one, also those that are finished.
    fn waiting_for<'a>(&'a self, task: &str) -> impl Iterator<Item = &'a Known> + use<'a> {
        let places = self.waiting.get(task).into_iter().flatten();
        places.map(|at| &self.tasks[*at])
    }

    /// The words of each task and the results of its other changes, for [`Board::look`].
    pub fn words(&self) -> Words<'_> {
        let tasks = self.tasks.iter();
        let words = tasks.map(|known| (&*known.id, (known.words(), known.also())));
        words.collect()
    }

    /// The changes of this task that are merged, by their lines. Also if the design left one out.
    pub fn merged_lines(&self, task: &str) -> BTreeSet<String> {
        let words = self.words();
        let look = self.look(&words);
        let Some(known) = self.find(task) else {
            return BTreeSet::new();
        };
        let all = known
            .lines
            .iter()
            .chain(known.left_out.iter().map(|(line, _)| line));
        all.filter(|line| look.merge(task, line).current())
            .cloned()
            .collect()
    }

    pub fn look<'a>(&'a self, words: &'a Words<'a>) -> Look<'a> {
        Look {
            board: self,
            words,
            new_flag: None,
        }
    }
}

pub(crate) type Words<'a> = BTreeMap<&'a str, (Vec<Word<'a>>, Vec<&'a str>)>;

/// The board as the rules see it.
pub(crate) struct Look<'a> {
    board: &'a Board,
    words: &'a Words<'a>,
    /// The task whose flag this change added, renamed or removed.
    new_flag: Option<&'a str>,
}

impl<'a> Look<'a> {
    pub fn find(&self, id: &str) -> Option<point::Task<'a>> {
        let known = self.board.find(id)?;
        Some(point::Task {
            new_flag: self.new_flag == Some(id),
            ..known.counts(&self.words[&*known.id])
        })
    }

    /// What is known about the change below, even if its work has since been opened again.
    /// A word can settle the order. Only GitHub can say which head it merged.
    pub fn merge(&self, task: &str, line: &str) -> Merge<'_> {
        let (Some(known), Some(now)) = (self.board.find(task), self.find(task)) else {
            return Merge::Open;
        };
        let current = known.result_of(line);
        let pull = known.pulls.get(line);
        let Some(result) = current.or_else(|| pull.map(|one| one.result.as_str())) else {
            return Merge::Open;
        };
        if now.owner_says_not_merged(result) {
            return Merge::Open;
        }
        let work_merged = now.is_merged(result);
        let pull = pull.filter(|one| one.result == result);
        let otherwise = Merge::Otherwise(match current {
            None => Work::Reopened,
            Some(_) if !work_merged && pull.is_some_and(|one| !one.as_sent) => Work::Unconfirmed,
            Some(_) => Work::Current,
        });
        if let Some(one) = pull.filter(|one| one.merged) {
            return if current.is_some() && one.as_sent && one.same_files {
                Merge::Accepted(&one.commit)
            } else {
                otherwise
            };
        }
        if !work_merged || current.is_none() {
            return Merge::Open;
        }
        let by_owner = now.words.iter().any(|word| {
            word.source == Source::Owner
                && word.point == Point::Merged
                && word.result == result
                && word.reached
        });
        if pull.is_some() && !by_owner {
            Merge::Unread
        } else {
            otherwise
        }
    }

    /// Whether what stands on this change can begin on the base branch: somebody who can tell says now that
    /// it is in there. GitHub alone cannot, because a pull request can go into another branch.
    pub fn has_the_code_of(&self, task: &str, line: &str) -> bool {
        let known = self.board.find(task);
        let result = known.and_then(|known| known.result_of(line));
        let now = self.find(task).zip(result);
        now.is_some_and(|(now, result)| now.is_merged_now(result))
    }

    fn reads(&self, id: &str, point: Point) -> Reading {
        self.find(id)
            .map_or(Reading::Unknown, |task| task.reads(point))
    }

    pub fn step(&self, known: &Known) -> Option<Step> {
        let next = known.phases.iter().find(|phase| !known.is_over(phase));
        let next = next.map_or(1, |phase| phase.number);
        match Step::of(&self.find(&known.id)?, next)? {
            // Its agent works before there is a design to approve. Once that is done, the approval is next.
            Step::Designing if known.designing.contains(&next) => Some(Step::Phase(next)),
            step => Some(step),
        }
    }

    /// Whether another task holds back the phase that has this place in the workflow.
    pub fn holds(&self, task: &str, place: i64) -> bool {
        let known = self
            .board
            .find(task)
            .filter(|known| !known.waits.is_empty());
        let (Some(known), Ok(place)) = (known, u32::try_from(place)) else {
            return false;
        };
        let reads = |on: &String, point| self.reads(on, point);
        !holding(&known.list(), Step::Phase(place), reads).is_empty()
    }

    /// The tasks that wait for this one and are not finished, without those of an archived project.
    pub fn waiters(&self, task: &str) -> impl Iterator<Item = &'a Known> {
        let all = self.board.waiting_for(task);
        all.filter(|known| !known.archived && self.step(known).is_some())
    }

    /// The tasks of other projects that something in this one still holds back.
    pub fn waiters_elsewhere(&self, project: &str) -> impl Iterator<Item = &'a Known> {
        let others = self.board.tasks.iter();
        let others = others.filter(move |known| known.project != project);
        others.filter(move |known| {
            let missing = self.missing(known);
            let mut on = missing.iter().filter_map(|(on, ..)| self.board.find(on));
            on.any(|other| other.project == project)
        })
    }

    pub fn stage(&self, known: &Known) -> Stage {
        let task = known.counts(&self.words[&*known.id]);
        // What others wait for is accepted, and its own work goes on: a flag is taken out of the code.
        let works = !task.dropped && known.result().is_none() && known.counted().is_some();
        match works {
            true => Stage::Open,
            false => task.stage(known.said.done.is_some()),
        }
    }

    fn sent(&self, wait: &Wait<String>) -> Option<Sent> {
        self.board.find(&wait.on)?.sent(wait.until)
    }

    fn title(&self, id: &str) -> &'a str {
        self.board.find(id).map_or("", |other| &other.title)
    }

    /// What one wait still holds back of a task that is `at` this step.
    fn says_of(
        &self,
        known: &Known,
        at: Step,
        wait: &Wait<String>,
        reads: Reading,
    ) -> Option<String> {
        let missing = [(wait, reads)];
        let missing = if reads == Reading::Reached {
            &[][..]
        } else {
            &missing
        };
        self.sentence(known.name_of(at.max(wait.step)), missing)
    }

    fn sentence(&self, step: &str, holding: &[(&Wait<String>, Reading)]) -> Option<String> {
        let sent = |wait: &Wait<String>| self.sent(wait);
        let mut says = sentence(step, holding, sent, |id| self.title(id))?;
        let on: BTreeSet<_> = holding.iter().map(|(wait, _)| &wait.on).collect();
        for other in on.into_iter().filter_map(|id| self.board.find(id)) {
            if other.archived {
                says += &format!(" The project of “{}” is archived.", other.title);
            }
        }
        Some(says)
    }

    /// The other task, the point and the sentence of each wait whose point is not reached.
    pub fn missing(&self, known: &Known) -> Vec<(String, Point, String)> {
        let Some(at) = self.step(known).filter(|_| !known.waits.is_empty()) else {
            return Vec::new();
        };
        let waits = known.waits.iter().map(|(listed, _)| &listed.wait);
        let says = waits.filter_map(|wait| {
            let says = self.says_of(known, at, wait, self.reads(&wait.on, wait.until))?;
            Some((wait.on.clone(), wait.until, says))
        });
        says.collect()
    }

    /// The other tasks that it waited for and waits for no more, each once.
    pub fn followed(&self, known: &Known) -> Vec<String> {
        let missing = self.missing(known);
        let waits = known.waits.iter().map(|(listed, _)| &listed.wait);
        let over = waits.filter(|wait| !missing.iter().any(|(on, ..)| *on == wait.on));
        BTreeSet::from_iter(over.map(|wait| wait.on.clone()))
            .into_iter()
            .collect()
    }

    /// What the owner approved to start by itself, for the next phase that it is about.
    fn starts(&self, known: &Known) -> Option<StartsView> {
        let one = known.beforehand.as_ref()?;
        let next = one.phases.first();
        let (first, agent, retry) = one.upcoming().next()?;
        let waiting = one.ended.is_none() && one.lost.is_some();
        let Named {
            place: position,
            line: next_line,
            used,
            ..
        } = next.or(one.may_try())?;
        let (position, used) = (*position, one.tries_for().map_or(*used, |phase| phase.used));
        let says = match one.ended {
            Some(_) if one.request_stop.is_some() => one.request_stop.clone().unwrap(),
            Some(why) => {
                let what = match next {
                    Some(_) => "It does not start by itself any more",
                    None => "Orchard does not send it back by itself any more",
                };
                let mut says = format!("{what}, because {}.", why.words());
                if (why == Ended::Account || !one.agents.is_empty())
                    && let Some(lost) = &one.lost
                    && let Some(step) = one.phases.iter().chain(&one.begun).find(|s| &s.id == lost)
                    && matches!(why, Ended::Account | Ended::SignedIn | Ended::Budget)
                {
                    let name = known.name_of(Step::Phase(step.place));
                    let account = &one.on(lost).name;
                    let reason = match why {
                        Ended::Account => "account changed",
                        Ended::Budget => "budget changed",
                        _ => "sign-in changed",
                    };
                    says = format!("{name} stopped automatic starts. The {account} {reason}.");
                }
                if let (Ended::TakenBack, Some(phase)) = (why, &one.working) {
                    says += &format!(" {phase} has already started. Stop it there.");
                }
                says
            }
            None if waiting => {
                let lost = one.lost.as_deref().unwrap();
                let step = one
                    .upcoming()
                    .find(|(step, ..)| step.id == lost)
                    .map(|(step, ..)| known.name_of(Step::Phase(step.place)));
                one.waiting(
                    orchard_core::beforehand::Moment::Start,
                    step.unwrap_or("the start"),
                )?
            }
            None => {
                let list = known.list();
                let reads = |on: &String, point| self.reads(on, point);
                let holding = holding(&list, Step::Phase(position), reads);
                let before = known.waits_for_acceptance(position, next_line);
                let title = |id: &String| self.title(id);
                let mixed = retry && !one.agents.is_empty();
                let starts = next
                    .filter(|step| !mixed || one.on(&step.id).may_spend)
                    .map(|step| {
                        let mut later = Vec::new();
                        for name in one
                            .phases
                            .iter()
                            .skip(1)
                            .map(|at| known.name_of(Step::Phase(at.place)))
                        {
                            if name != step.name && !later.contains(&name) {
                                later.push(name);
                            }
                        }
                        wait::starts(
                            known.name_of(Step::Phase(step.place)),
                            &one.on(&step.id).name,
                            before,
                            &holding,
                            if one.agents.is_empty() { &later } else { &[] },
                            title,
                        )
                    });
                let mut parts = Vec::new();
                if mixed && agent.may_spend {
                    let name = known.name_of(Step::Phase(first.place));
                    parts.push(format!("If {name} fails, {} tries again.", agent.name));
                }
                parts.extend(starts);
                parts.extend(one.says_checks());
                if mixed {
                    for (step, on, _) in one.upcoming().filter(|(_, on, _)| !on.may_spend) {
                        let name = known.name_of(Step::Phase(step.place));
                        parts.push(format!(
                            "{name} waits until you decide what {} may spend.",
                            on.name
                        ));
                    }
                } else {
                    parts.extend(one.says_tries());
                }
                parts.extend(one.says_request_checks());
                let mut says = parts.join(" ");
                let its: BTreeSet<_> = one.phases.iter().map(|at| &at.line).collect();
                if its.len() > 1 {
                    says += &format!(" So it is for {} changes, one after the other.", its.len());
                }
                if agent.signed_in.is_none() {
                    says += &format!(" {}", runs_as(&agent.name));
                }
                if known.held {
                    says += " But the project is paused. Nothing starts before it goes on.";
                }
                match agent.may_spend || (retry && !one.agents.is_empty()) {
                    true => says,
                    false => format!(
                        "{says} But first decide what {} may spend. Until then nothing starts.",
                        agent.name
                    ),
                }
            }
        };
        Some(StartsView {
            waiting,
            upcoming: one
                .upcoming()
                .map(|(phase, agent, again)| crate::beforehand::Upcoming {
                    phase: phase.id.clone(),
                    again,
                    may_spend: agent.may_spend,
                    agent: crate::Agent {
                        account: agent.account.clone(),
                        asks: agent.asks.clone(),
                    },
                })
                .collect(),
            number: one.number,
            account: one.default.account.clone(),
            same_models: one
                .agents
                .iter()
                .filter(|(_, a)| a.same_model)
                .map(|(phase, _)| phase.clone())
                .collect(),
            agents: one
                .agents
                .iter()
                .map(|(phase, a)| {
                    (
                        phase.clone(),
                        crate::Agent {
                            account: a.account.clone(),
                            asks: a.asks.clone(),
                        },
                    )
                })
                .collect(),
            by: one.by.clone(),
            at: one.at,
            phases: one.phases.iter().map(|phase| phase.id.clone()).collect(),
            asks: one.default.asks.clone(),
            ended: one.ended,
            tries: one.tries,
            used,
            says,
        })
    }

    /// The newest yes to its design, also if it has ended.
    pub fn beforehand(&self, task: &str) -> Option<&Beforehand> {
        self.board.find(task)?.beforehand.as_ref()
    }

    pub fn changes(&self, known: &Known) -> Vec<ChangeLine> {
        let named = known.lines.iter().zip(&known.names);
        let changes = named.map(|(id, (name, title))| {
            let merge = self.merge(&known.id, id);
            ChangeLine {
                id: id.clone(),
                name: name.clone(),
                title: title.clone(),
                is_merged: merge.current(),
                needs_settling: merge == Merge::Otherwise(Work::Unconfirmed),
                result: known.result_of(id).map(str::to_owned),
            }
        });
        changes.collect()
    }

    pub fn view(&self, known: &Known) -> PlanView {
        let list = known.list();
        let at = self.step(known);
        let says = at.and_then(|step| {
            let holding = holding(&list, step, |on, point| self.reads(on, point));
            self.sentence(known.name_of(step), &holding)
        });
        let waits = known.waits.iter().map(|(listed, why)| {
            let wait = &listed.wait;
            let reads = self.reads(&wait.on, wait.until);
            WaitView {
                wait: wait.clone(),
                reads,
                why: why.clone(),
                by_owner: listed.by_owner,
                not_in_base: reads == Reading::Reached
                    && wait.until >= Point::Merged
                    && self
                        .board
                        .find(&wait.on)
                        .is_some_and(|other| !other.in_base()),
                says: at.and_then(|at| self.says_of(known, at, wait, reads)),
            }
        });
        let task = self.find(&known.id).expect("it is on this board");
        let results = task.words.iter().map(|word| word.result);
        let merged: BTreeSet<_> = results.filter(|result| task.is_merged(result)).collect();
        PlanView {
            merged: merged.into_iter().map(Into::into).collect(),
            changes: self.changes(known),
            version: known.version,
            flag: known.flag.clone(),
            flag_by_owner: known.flag_by_owner,
            waits: waits.collect(),
            says,
            words: known.heard.iter().map(|heard| heard.view.clone()).collect(),
            stage: self.stage(known),
            starts: self.starts(known),
            goes_on: known
                .answered
                .iter()
                .flat_map(Beforehand::goes_on)
                .collect(),
            starts_shown: (known.beforehand.as_ref())
                .map_or_else(StartsShown::default, Beforehand::shown),
            held: known.held,
            archived: known.archived,
            pace: known.pace,
            done: known.said.done,
            dropped: known.dropped.clone(),
            only_reads: known.only_reads,
            waited_for_by: self
                .waiters(&known.id)
                .map(|other| other.id.clone())
                .collect(),
        }
    }

    /// What the change of `known` means for it and for each task that waits for it.
    /// `all` is what was said until now, where it is not on the board any more, and gets what is
    /// said from now on.
    fn settle(
        &self,
        known: &Known,
        new: New,
        now: i64,
        all: &mut BTreeMap<String, Said>,
    ) -> Option<(String, Vec<String>)> {
        let task = self.find(&known.id).expect("it is on this board");
        let own = all.entry(known.id.clone()).or_insert(known.said);
        let (announced, news) = task.news(own.announced);
        let news = news.filter(|_| !new.quiet);
        own.announced = announced;
        own.done = task.done(own.done, now);
        let mut steps = Vec::new();
        // Its own step can be another one now.
        let own = Some(known).filter(|known| !known.waits.is_empty());
        for waiter in own.into_iter().chain(self.board.waiting_for(&known.id)) {
            let own = waiter.id == known.id;
            let list = waiter.list();
            let at = self.step(waiter);
            let said = all.entry(waiter.id.clone()).or_insert(waiter.said);
            if at != said.step || (own && new.waits) {
                let reads = |on: &String, point| self.reads(on, point);
                said.free = at.is_some_and(|step| holding(&list, step, reads).is_empty());
                said.step = at;
            } else if let Some(free) = turned(&list, at, said.free, |id| self.find(id)) {
                said.free = free;
                steps.push((waiter, at.expect("only a step turns"), free));
            }
        }
        let waiting = self.board.waiting_for(&known.id).filter(|_| new.dropped);
        let never = waiting.filter_map(|waiter| {
            let step = in_vain(&waiter.list(), self.step(waiter), (&known.id, &task))?;
            Some((waiter, step))
        });
        let never: Vec<_> = never.collect();
        let news = news.or((!never.is_empty()).then_some(News::DROPPED));
        if news.is_none() && steps.is_empty() {
            return None;
        }
        let affected = steps.iter().map(|(waiter, step, free)| Affected {
            step: waiter.name_of(*step),
            title: &waiter.title,
            free: *free,
            begun: match step {
                Step::Phase(number) => waiter.phase(*number).is_some_and(|phase| phase.begun),
                Step::Designing | Step::Merging => false,
            },
        });
        let affected: Vec<_> = affected.collect();
        let vain = never
            .iter()
            .map(|(waiter, step)| (waiter.name_of(*step), &*waiter.title));
        let vain: Vec<_> = vain.collect();
        let without = known.phases.iter().filter(|phase| phase.left_out);
        let without: Vec<_> = without.map(|phase| &*phase.name).collect();
        let about = news.map(|news| About {
            title: &known.title,
            news,
            without: &without,
        });
        let says = wait::news(about, &affected, &vain);
        let about = news.map(|_| known.id.clone());
        let mut waiters: Vec<_> = steps.iter().map(|(waiter, ..)| waiter.id.clone()).collect();
        for (waiter, _) in never {
            if !waiters.contains(&waiter.id) {
                waiters.push(waiter.id.clone());
            }
        }
        Some((says, about.into_iter().chain(waiters).collect()))
    }
}

/// Each row names one task, and the rows of one piece of news stand together.
fn gather(rows: Vec<(i64, String, i64, String)>) -> Vec<NewsView> {
    let mut news: Vec<NewsView> = Vec::new();
    for (seq, says, at, task) in rows {
        match news.last_mut().filter(|last| last.seq == seq) {
            Some(last) => last.tasks.push(task),
            None => news.push(NewsView {
                seq,
                says,
                at,
                tasks: vec![task],
            }),
        }
    }
    news
}

/// What a change did besides what the task has reached.
#[derive(Clone, Copy, Default)]
pub(crate) struct New {
    /// The flag was added, renamed or removed.
    pub flag: bool,
    pub waits: bool,
    /// The task was dropped.
    pub dropped: bool,
    /// What it says about the task itself is old and no news.
    pub quiet: bool,
    /// Only something that was known before can be read again.
    pub again: bool,
}

impl New {
    pub const DROPPED: Self = Self {
        flag: false,
        waits: false,
        dropped: true,
        quiet: false,
        again: false,
    };
}

/// Work out what the change of `task` means, and save it with the news. Every change of an
/// approval, an accepted result, a word, a flag or a wait ends with this, and so does dropping a
/// task, taking it up, and going on without a phase or with it after all. It runs once for each and in the same transaction. So a crash loses no news and says none twice.
///
/// Several tasks are for one change of all of them, such as completing an initiative.
pub(crate) async fn settle(
    tx: &mut SqliteConnection,
    space: &str,
    tasks: &[&str],
    new: New,
) -> Result<()> {
    let now = tick(tx).await?;
    let board = Board::read(tx, space).await?;
    let words = board.words();
    let mut all = BTreeMap::new();
    for task in tasks {
        let look = Look {
            new_flag: Some(*task).filter(|_| new.flag),
            ..board.look(&words)
        };
        let known = board.find(task).ok_or(Error::RowNotFound)?;
        let Some((says, about)) = look.settle(known, new, now, &mut all) else {
            continue;
        };
        tell(tx, space, &says, now, &about).await?;
    }
    for (id, said) in &all {
        // The tasks themselves are written also without a difference, which tells the clients.
        let same = board.find(id).is_some_and(|before| before.said == *said);
        if same && (new.again || !tasks.contains(&&**id)) {
            continue;
        }
        sqlx::query(
            "UPDATE plans SET announced=?, step=?, free=?, done=? WHERE space=? AND task=?",
        )
        .bind(said.announced.map(point_name))
        .bind(said.step.map(step_name))
        .bind(said.free)
        .bind(said.done)
        .bind(space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    // Any of these can bring a phase its turn.
    note_rests(tx, space).await
}

/// Save one piece of news, with the tasks that it is about.
pub(crate) async fn tell(
    tx: &mut SqliteConnection,
    space: &str,
    says: &str,
    now: i64,
    about: &[String],
) -> Result<()> {
    let seq: i64 =
        sqlx::query_scalar("INSERT INTO news(space,says,at) VALUES (?,?,?) RETURNING seq")
            .bind(space)
            .bind(says)
            .bind(now)
            .fetch_one(&mut *tx)
            .await?;
    for id in about {
        sqlx::query("INSERT INTO news_tasks(seq,space,task) VALUES (?,?,?)")
            .bind(seq)
            .bind(space)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// The time now, later than every time that this gave before. See the table `clock`.
pub(crate) async fn tick(tx: &mut SqliteConnection) -> Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO clock(only,last) VALUES (1, CAST(round(unixepoch('subsec')*1000) AS INTEGER))
        ON CONFLICT(only) DO UPDATE SET last=max(excluded.last, last+1) RETURNING last",
    )
    .fetch_one(tx)
    .await
}
