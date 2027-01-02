//! A thread: the owner writes, an agent answers, and it goes on. It belongs to no project, and only
//! the owner's tap starts a run in it. See decision 017.

use orchard_core::{
    Disposition, Trigger,
    handoff::Blocked,
    lead::{LastRun, may_start_for_owner},
};
use serde::{Deserialize, Serialize};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    commands::{Refusal, Tap, Tapped, Touches},
    interrupts::{InterruptView, Interrupting, give, interrupt},
    leads::{Newest, end_overdue, next_run},
    pauses::For,
    projects::dispatch,
    read::{LeadStatus, RunView, models, settled},
    talk::{Row as Line, Talk, TalkShown, TalkState, TalkView, ThreadForLead, UpTo, view},
    values::{from_json, json, new_id, one_line},
    workers::{Handed, LOOKED, Order, Worker},
};

mod limit;
pub use limit::FOR_LEAD;

/// A folder of the owner's that a thread reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub path: String,
    /// Where its branches really are, as the owner confirmed it.
    pub git: String,
}

/// The commit that a run got, and the branch that the folder stood on then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadAt {
    pub branch: String,
    pub commit: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderRead {
    pub folder: Folder,
    pub at: ReadAt,
}

/// A folder that threads read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderUsed {
    pub folder: Folder,
    /// A run that is not over has it.
    pub in_use: bool,
}

/// The folder of a new thread.
#[derive(Clone, Copy, Debug)]
pub struct NewFolder<'a> {
    /// The path as the page sent it. It says which tap this is, also when the folder is gone.
    pub sent: &'a str,
    pub reads: &'a FolderRead,
}

/// What the next run in a thread begins with.
#[derive(Clone, Copy, Debug)]
pub struct Finds<'a> {
    /// The commit in its own folder.
    pub base: &'a str,
    /// What it gets of the thread's folder, if that has one.
    pub reads: Option<&'a ReadAt>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadView {
    pub id: String,
    /// Use it for the log.
    pub phase: String,
    /// The first line of its first message.
    pub begins: String,
    /// Its last message.
    pub newest: i64,
    /// When that was written.
    pub at: String,
    /// When the owner wrote the oldest message that has no answer.
    pub waits: Option<String>,
    /// The owner put it away, and nothing was written in it since.
    pub away: Option<Away>,
    /// The time until which they snoozed it came, and no page has shown it since.
    pub back: Option<i64>,
    /// An agent wrote something that the owner did not have on screen yet.
    pub unread: bool,
    /// `Idle` if its newest run ended normally.
    pub status: LeadStatus,
    /// Something of its newest run is left, so no other one can start yet.
    pub is_ending: bool,
    /// The newest one. It says on which account, and with what the owner chose.
    pub run: RunView,
    /// What that run reads.
    pub reads: Option<FolderRead>,
    /// The tasks that came from it, oldest first: the owner wrote them beside it, or accepted them in
    /// the list of a Lead that had it to read.
    pub became: Vec<Became>,
    /// Each Lead that the owner handed it to, with the time that reached furthest.
    pub handed_to: Vec<HandedTo>,
}

/// How long a thread stays away if nothing is written in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Away {
    /// Until the owner takes it back.
    Settled,
    /// Until then, in milliseconds since 1970.
    Snoozed(i64),
}

/// Whose turn it is in a thread. A list has a place for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The owner's: the agent answered, asks something or failed.
    Yours,
    /// An agent is at work, whatever the owner said before.
    Working,
    Snoozed(i64),
    Settled,
}

/// The owner handed the thread to the Lead of this project, up to its message `newest`. Whether that
/// Lead read it is not known.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HandedTo {
    pub project: String,
    pub newest: i64,
    pub at: String,
}

/// A task that came from a thread.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Became {
    pub task: String,
    pub title: String,
}

/// The thread that a task came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameFrom {
    pub thread: String,
    /// The first line of its first message.
    pub begins: String,
}

impl Store {
    /// Every folder that a thread ever read, by where its branches are. It is in use as long as anything
    /// of a run can be there, and while an interrupted one is to go on with what it read.
    pub async fn folders_used(&self, space: &str) -> Result<Vec<FolderUsed>> {
        let found: Vec<(String, String, bool)> = sqlx::query_as(
            "SELECT max(f.folder), f.git, max(EXISTS (SELECT 1 FROM thread_reads a
                JOIN workers w USING(space,phase,generation)
                JOIN runs r USING(space,phase,generation)
                WHERE a.space=f.space AND a.phase=f.phase
                AND (w.state='active' OR w.stopped=0 OR r.ending IS NULL
                    OR EXISTS (SELECT 1 FROM interrupts i WHERE i.space=a.space
                        AND i.phase=a.phase AND i.generation=a.generation
                        AND i.started IS NULL AND i.ended IS NULL))))
            FROM thread_folders f WHERE f.space=? GROUP BY f.git ORDER BY f.git",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let found = found.into_iter().map(|(path, git, in_use)| FolderUsed {
            folder: Folder { path, git },
            in_use,
        });
        Ok(found.collect())
    }

    /// The owner begins a thread, which starts its agent with the same tap. This gives the ID of the
    /// thread, and so does the same tap again. `base` is what its own folder holds. The thread reads the
    /// `folder` for good, and this run reads it at that commit.
    pub async fn start_thread(
        &self,
        tap: Tap<'_>,
        says: &str,
        folder: Option<NewFolder<'_>>,
        base: &str,
        order: Order<'_>,
    ) -> Result<Tapped<(String, Handed)>> {
        let (space, says) = (tap.space, says.trim());
        let sent = ("start-thread", says, order.account, order.asks);
        // What the owner confirmed, and as they sent it.
        let what = match folder {
            None => json(&sent),
            Some(NewFolder { sent: path, reads }) => {
                json(&(sent, path, &reads.folder.git, &reads.at.commit))
            }
        };
        let reads = folder.map(|folder| folder.reads);
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        if says.is_empty() {
            return Ok(Refusal::NoteNeeded.into());
        }
        match may_start(&mut tx, space, &order).await? {
            None => return Ok(Refusal::Missing.into()),
            Some(Disposition::EligibleForDispatch) => {}
            Some(_) => return Ok(Refusal::Handoff(Blocked::Denied).into()),
        }
        let phase = new_id(&mut tx, "p").await?;
        let id = new_id(&mut tx, "h").await?;
        sqlx::query(
            "INSERT INTO phases(space,id,position,name,purpose,proof,read_only,skills)
            VALUES (?,?,0,'','','',1,'[]')",
        )
        .bind(space)
        .bind(&phase)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO threads(space,id,phase) VALUES (?,?,?)")
            .bind(space)
            .bind(&id)
            .bind(&phase)
            .execute(&mut *tx)
            .await?;
        keep(&mut tx, tap, &phase, says).await?;
        if let Some(FolderRead { folder, .. }) = reads {
            sqlx::query("INSERT INTO thread_folders(space,phase,folder,git) VALUES (?,?,?,?)")
                .bind(space)
                .bind(&phase)
                .bind(&folder.path)
                .bind(&folder.git)
                .execute(&mut *tx)
                .await?;
        }
        let handed = next_run(&mut tx, space, &phase, None, base, &order, false).await?;
        if let Some(FolderRead { at, .. }) = reads {
            reads_at(&mut tx, &handed.worker, at).await?;
        }
        tap.record(&mut tx, &what, &id, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done((id, handed)))
    }

    /// The owner writes in a thread, and starts its agent with the same tap if it is not at work.
    /// `None` means that it is, and then the message waits until it looks again, which it has to do
    /// before it can finish.
    ///
    /// As with [`Store::write_to_lead`], a message that is left over starts nothing. It needs another
    /// tap, which may come without `says`. The next run can be on another account.
    pub async fn write_in_thread(
        &self,
        tap: Tap<'_>,
        thread: &str,
        says: Option<&str>,
        shown: TalkShown,
        finds: Finds<'_>,
        order: Order<'_>,
    ) -> Result<Tapped<Option<Handed>>> {
        let told = self.tell_thread(tap, thread, says, shown, (finds, order), None);
        Ok(told.await?.map(|(handed, _)| handed))
    }

    /// The same for an agent at work, which ends here and goes on once with these words, see
    /// [`Store::start_interrupted`]. The Host still has to end its process, as with [`Store::stop`].
    pub async fn interrupt_thread(
        &self,
        tap: Tap<'_>,
        thread: &str,
        says: &str,
        shown: TalkShown,
        order: Order<'_>,
        interrupts: Interrupting<'_>,
    ) -> Result<Tapped<Worker>> {
        let finds = Finds {
            base: "",
            reads: None,
        };
        let starts = (finds, order);
        let told = self.tell_thread(tap, thread, Some(says), shown, starts, Some(interrupts));
        Ok(told
            .await?
            .map(|(_, stopped)| stopped.expect("it was at work")))
    }

    async fn tell_thread(
        &self,
        tap: Tap<'_>,
        thread: &str,
        says: Option<&str>,
        shown: TalkShown,
        (Finds { base, reads }, order): (Finds<'_>, Order<'_>),
        interrupts: Option<Interrupting<'_>>,
    ) -> Result<Tapped<(Option<Handed>, Option<Worker>)>> {
        let says = says.map(str::trim).filter(|says| !says.is_empty());
        let what = json(&(
            ("write-in-thread", thread, says, order.account, order.asks),
            (shown.generation, shown.working, LOOKED, shown.newest),
        ));
        let what = match interrupts {
            None => what,
            Some(_) => json(&(what, "interrupt")),
        };
        let space = tap.space;
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let Some(phase) = phase_of(&mut tx, space, thread).await? else {
            return Ok(Refusal::Missing.into());
        };
        if end_overdue(&mut tx, space, Some(&phase)).await?.fenced {
            tx.commit().await?;
            return Ok(Refusal::Outdated.into());
        }
        let (newest, waits): (i64, bool) = sqlx::query_as(
            "SELECT max(seq), max(speaker='owner' AND answer IS NULL) FROM thread_messages
            WHERE space=? AND phase=?",
        )
        .bind(space)
        .bind(&phase)
        .fetch_one(&mut *tx)
        .await?;
        let run = Newest::read(&mut tx, space, &phase, order.account).await?;
        let generation = run.worker.as_ref().map_or(0, |last| last.generation);
        let working = run.last == LastRun::Working;
        if (generation, working, newest) != (shown.generation, shown.working, shown.newest) {
            return Ok(Refusal::Outdated.into());
        }
        // The agent at work gets the words, so the owner has to have named its account.
        let is_theirs = run.ran_on.as_deref() == Some(order.account);
        if working && !is_theirs || interrupts.is_some() && !working {
            return Ok(Refusal::Outdated.into());
        }
        if says.is_none() && (working || !waits) {
            return Ok(Refusal::NoteNeeded.into());
        }
        let answer = may_start(&mut tx, space, &order).await?;
        let answer = answer.unwrap_or(Disposition::Block);
        if working && answer != Disposition::EligibleForDispatch {
            return Ok(Refusal::Handoff(Blocked::Denied).into());
        }
        let kept = match says {
            Some(says) => Some(keep(&mut tx, tap, &phase, says).await?),
            None => None,
        };
        let stopped = run.worker.clone().filter(|_| interrupts.is_some());
        if let (Some(worker), Some(message), Some(now)) = (&stopped, kept, interrupts)
            && let Err(why) = give(&mut tx, tap, worker, message, For::Thread, now).await?
        {
            return Ok(why.into());
        }
        let mut handed = None;
        if !working {
            if let Err(why) = may_start_for_owner(answer, run.last, run.settled) {
                return Ok(Refusal::Handoff(why).into());
            }
            let has_folder: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM thread_folders WHERE space=? AND phase=?)",
            )
            .bind(space)
            .bind(&phase)
            .fetch_one(&mut *tx)
            .await?;
            // It would answer as if it had read the folder.
            if has_folder != reads.is_some() {
                return Ok(Refusal::Outdated.into());
            }
            let last = run.worker.as_ref();
            let next = next_run(&mut tx, space, &phase, last, base, &order, false).await?;
            // This one can end without a word, and then the owner has to hear of it.
            is_back(&mut tx, space, thread).await?;
            if let Some(at) = reads {
                reads_at(&mut tx, &next.worker, at).await?;
            }
            handed = Some(next);
        }
        tap.record(&mut tx, &what, thread, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done((handed, stopped)))
    }

    /// The owner had the thread on screen up to this message, and nothing that came after it. That
    /// never goes back, so a page that is behind changes nothing. `back` is [`ThreadView::back`] as
    /// they saw it. Another snooze can have ended before this arrives, and of that one they still have
    /// to hear. `false` if there is no such thread.
    pub async fn see_thread(
        &self,
        space: &str,
        thread: &str,
        newest: i64,
        back: Option<i64>,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let Some(phase) = phase_of(&mut tx, space, thread).await? else {
            return Ok(false);
        };
        sqlx::query(
            "UPDATE threads SET seen=n.seq FROM (SELECT max(seq) AS seq FROM thread_messages
                WHERE space=?1 AND phase=?3 AND seq<=?4) AS n
            WHERE space=?1 AND id=?2 AND seen<n.seq",
        )
        .bind(space)
        .bind(thread)
        .bind(&phase)
        .bind(newest)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM threads_away WHERE space=? AND id=? AND newest<=? AND back=1 AND until=?",
        )
        .bind(space)
        .bind(thread)
        .bind(newest)
        .bind(back)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// The owner puts a thread away, or takes it back with `None`. Nothing else changes in it. What is
    /// written after the last message on screen brings it back by itself. While an agent is at work, an
    /// answer is still to come, so it stays. A run can also end without a message, so `shown` says how
    /// far the owner saw that too.
    pub async fn put_away(
        &self,
        tap: Tap<'_>,
        thread: &str,
        shown: TalkShown,
        away: Option<Away>,
    ) -> Result<Tapped<()>> {
        let what = json(&(
            ("put-away", thread, away),
            (shown.generation, shown.working, shown.newest),
        ));
        let space = tap.space;
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let row = sqlx::query(THREADS).bind(space).bind(thread);
        let Some(row) = row.fetch_optional(&mut *tx).await? else {
            return Ok(Refusal::Missing.into());
        };
        let view = ThreadView::from(&row)?;
        let working = view.status == LeadStatus::Working;
        let now = (view.run.generation, working, view.newest);
        // Also not while an interrupted agent is about to go on.
        let rests = !working && view.run.interrupt != Some(InterruptView::GoesOn);
        if now != (shown.generation, shown.working, shown.newest) || away.is_some() && !rests {
            return Ok(Refusal::Outdated.into());
        }
        if away != view.away {
            is_back(&mut tx, space, thread).await?;
            if let Some(away) = away {
                let until = match away {
                    Away::Settled => None,
                    Away::Snoozed(until) => Some(until),
                };
                sqlx::query("INSERT INTO threads_away(space,id,newest,until) VALUES (?,?,?,?)")
                    .bind(space)
                    .bind(thread)
                    .bind(shown.newest)
                    .bind(until)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        tap.record(&mut tx, &what, thread, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// Whether a snooze was over at `now`. Call it now and then: a thread counts as back from that moment
    /// on, but only this tells the open pages, and only then it stays back if the clock is set back.
    pub async fn wake_threads(&self, space: &str, now: i64) -> Result<bool> {
        let over: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM threads_away WHERE space=? AND until<=? AND back=0)",
        )
        .bind(space)
        .bind(now)
        .fetch_one(&self.0)
        .await?;
        if over {
            let mut tx = self.write().await?;
            sqlx::query("UPDATE threads_away SET back=1 WHERE space=? AND until<=? AND back=0")
                .bind(space)
                .bind(now)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
        }
        Ok(over)
    }

    /// Every thread, the one with the newest message first.
    pub async fn threads(&self, space: &str) -> Result<Vec<ThreadView>> {
        let rows = sqlx::query(THREADS).bind(space).bind(None::<&str>);
        let rows = rows.fetch_all(&self.0).await?;
        rows.iter().map(ThreadView::from).collect()
    }

    pub async fn thread(&self, space: &str, thread: &str) -> Result<Option<ThreadView>> {
        let row = sqlx::query(THREADS).bind(space).bind(thread);
        let row = row.fetch_optional(&self.0).await?;
        row.as_ref().map(ThreadView::from).transpose()
    }

    /// The last `limit` messages of a thread before one of them, or of all, oldest first. Of all it is
    /// more if an older one waits.
    pub async fn thread_before(
        &self,
        space: &str,
        thread: &str,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<TalkView>> {
        (self.lines_before(Talk::Thread, space, thread, before, limit)).await
    }

    /// The first `limit` messages of a thread after one of them, oldest first.
    pub async fn thread_after(
        &self,
        space: &str,
        thread: &str,
        after: i64,
        limit: i64,
    ) -> Result<Vec<TalkView>> {
        (self.lines_after(Talk::Thread, space, thread, after, limit)).await
    }
}

async fn is_back(tx: &mut SqliteConnection, space: &str, thread: &str) -> Result<()> {
    sqlx::query("DELETE FROM threads_away WHERE space=? AND id=?")
        .bind(space)
        .bind(thread)
        .execute(tx)
        .await?;
    Ok(())
}

async fn may_start(
    tx: &mut SqliteConnection,
    space: &str,
    order: &Order<'_>,
) -> Result<Option<Disposition>> {
    let (account, by) = (order.account, Trigger::OwnerRequest);
    dispatch(tx, space, account, order.policy, by, For::Thread).await
}

/// Writes down what the owner says, and gives the number of that.
async fn keep(tx: &mut SqliteConnection, tap: Tap<'_>, phase: &str, says: &str) -> Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO thread_messages(space,phase,speaker,written_by,says,receipt)
        VALUES (?,?,'owner',?,?,?) RETURNING seq",
    )
    .bind(tap.space)
    .bind(phase)
    .bind(tap.owner)
    .bind(says)
    .bind(tap.request)
    .fetch_one(tx)
    .await
}

async fn reads_at(tx: &mut SqliteConnection, worker: &Worker, at: &ReadAt) -> Result<()> {
    sqlx::query(
        "INSERT INTO thread_reads(space,phase,generation,branch,version) VALUES (?,?,?,?,?)",
    )
    .bind(&worker.space)
    .bind(&worker.phase)
    .bind(worker.generation)
    .bind(&at.branch)
    .bind(&at.commit)
    .execute(tx)
    .await?;
    Ok(())
}

/// The owner hands a thread to a Lead with this message. `false` if there is no such thread, or it has
/// no such message.
pub(crate) async fn hand_over(
    tx: &mut SqliteConnection,
    space: &str,
    message: i64,
    UpTo { thread, newest }: UpTo<'_>,
) -> Result<bool> {
    let kept = sqlx::query(
        "INSERT INTO thread_handovers(message,space,phase,newest)
        SELECT ?, m.space, m.phase, m.seq FROM threads t
        JOIN thread_messages m ON m.space=t.space AND m.phase=t.phase
        WHERE t.space=? AND t.id=? AND m.seq=?",
    )
    .bind(message)
    .bind(space)
    .bind(thread)
    .bind(newest)
    .execute(tx)
    .await?;
    Ok(kept.rows_affected() > 0)
}

/// What a Lead gets of the threads that came with these messages. Each one comes once, up to the
/// latest message that the owner handed over with any of them. Those that came with a message that
/// waits are first, and of these the oldest: once the Lead answered that one, the next has room. If all
/// are too long together, the oldest messages are missing, and one without room for any comes without
/// messages. This run may name each thread in a list of which it got a message.
pub(crate) async fn read_for_lead(
    tx: &mut SqliteConnection,
    lead: &Worker,
    talk: &[TalkView],
) -> Result<Vec<ThreadForLead>> {
    let waits =
        |line: &&TalkView| matches!(line.state, Some(TalkState::Waits | TalkState::WithLead));
    let (waiting, others): (Vec<_>, Vec<_>) = talk.iter().partition(waits);
    let handed: Vec<_> = (waiting.into_iter().chain(others.into_iter().rev()))
        .filter_map(|line| line.thread.as_ref())
        .collect();
    let mut room = FOR_LEAD;
    let mut threads: Vec<ThreadForLead> = vec![];
    for with in &handed {
        if threads.iter().any(|one| one.thread == with.thread) {
            continue;
        }
        // An old page can hand it over again with less than before.
        let same = handed.iter().filter(|one| one.thread == with.thread);
        let newest = same.map(|one| one.newest).max();
        let rows: Vec<Line> = sqlx::query_as(&format!(
            "{} WHERE m.space=?1 AND {} AND m.seq<=?3 AND m.answer IS NOT m.seq
            ORDER BY m.seq DESC",
            Talk::Thread.lines(),
            Talk::Thread.whose(),
        ))
        .bind(&lead.space)
        .bind(&with.thread)
        .bind(newest)
        .fetch_all(&mut *tx)
        .await?;
        let all = rows.len();
        let mut lines = vec![];
        for line in rows.into_iter().map(view) {
            let Some(left) = room.checked_sub(line.says.chars().count()) else {
                break;
            };
            room = left;
            lines.push(line);
        }
        lines.reverse();
        if let Some(oldest) = lines.first().map(|line| line.seq) {
            sqlx::query(
                "INSERT OR IGNORE INTO thread_given(space,phase,generation,thread) VALUES (?,?,?,?)",
            )
            .bind(&lead.space)
            .bind(&lead.phase)
            .bind(lead.generation)
            .bind(&with.thread)
            .execute(&mut *tx)
            .await?;
            // The Lead works from these words, so they stay, also those that no agent of the thread got.
            sqlx::query(
                "UPDATE thread_messages SET given=strftime('%Y-%m-%dT%H:%M:%fZ','now')
                WHERE space=?1 AND phase=(SELECT phase FROM threads WHERE space=?1 AND id=?2)
                AND speaker='owner' AND seq BETWEEN ?3 AND ?4 AND given IS NULL AND answer IS NULL",
            )
            .bind(&lead.space)
            .bind(&with.thread)
            .bind(oldest)
            .bind(newest)
            .execute(&mut *tx)
            .await?;
        }
        threads.push(ThreadForLead {
            thread: with.thread.clone(),
            left_out: (all - lines.len()) as i64,
            lines,
        });
    }
    Ok(threads)
}

/// Whether this run of a Lead got a message of the thread to read.
pub(crate) async fn was_given(
    tx: &mut SqliteConnection,
    lead: &Worker,
    thread: &str,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM thread_given
            WHERE space=? AND phase=? AND generation=? AND thread=?)",
    )
    .bind(&lead.space)
    .bind(&lead.phase)
    .bind(lead.generation)
    .bind(thread)
    .fetch_one(tx)
    .await
}

/// The first line of its first message.
pub(crate) async fn begins(
    tx: &mut SqliteConnection,
    space: &str,
    thread: &str,
) -> Result<Option<String>> {
    let says: Option<String> = sqlx::query_scalar(
        "SELECT m.says FROM threads t JOIN thread_messages m ON m.space=t.space
            AND m.phase=t.phase WHERE t.space=? AND t.id=? ORDER BY m.seq LIMIT 1",
    )
    .bind(space)
    .bind(thread)
    .fetch_optional(tx)
    .await?;
    Ok(says.map(|says| one_line(&says).into()))
}

/// The task came from this thread. `false` if there is no such thread.
pub(crate) async fn became(
    tx: &mut SqliteConnection,
    space: &str,
    thread: &str,
    task: &str,
) -> Result<bool> {
    let kept = sqlx::query(
        "INSERT INTO thread_tasks(space,task,phase)
        SELECT space, ?, phase FROM threads WHERE space=? AND id=?",
    )
    .bind(task)
    .bind(space)
    .bind(thread)
    .execute(tx)
    .await?;
    Ok(kept.rows_affected() > 0)
}

pub(crate) async fn came_from(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Option<CameFrom>> {
    let thread: Option<String> = sqlx::query_scalar(
        "SELECT t.id FROM thread_tasks x JOIN threads t ON t.space=x.space AND t.phase=x.phase
        WHERE x.space=? AND x.task=?",
    )
    .bind(space)
    .bind(task)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(thread) = thread else {
        return Ok(None);
    };
    let begins = begins(tx, space, &thread).await?;
    Ok(begins.map(|begins| CameFrom { thread, begins }))
}

async fn phase_of(tx: &mut SqliteConnection, space: &str, thread: &str) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT phase FROM threads WHERE space=? AND id=?")
        .bind(space)
        .bind(thread)
        .fetch_optional(tx)
        .await
}

/// With their newest runs. Each has one, because it began with it.
const THREADS: &str = concat!(
    "SELECT t.id, r.*, 0 AS revision, w.state, w.automatic, w.own_logins, ",
    settled!(),
    " AS settled,
        n.seq AS newest, n.at,
        (SELECT says FROM thread_messages m WHERE m.space=t.space AND m.phase=t.phase
            ORDER BY m.seq LIMIT 1) AS begins,
        (SELECT m.at FROM thread_messages m WHERE m.space=t.space AND m.phase=t.phase
            AND m.speaker='owner' AND m.answer IS NULL ORDER BY m.seq LIMIT 1) AS waits,
        v.id IS NOT NULL AS away, v.until, coalesce(v.back,0) AS back,
        EXISTS (SELECT 1 FROM thread_messages m WHERE m.space=t.space AND m.phase=t.phase
            AND m.seq>t.seen AND m.speaker='agent') AS unread,
        (SELECT json_group_array(json_object('task',k.id,'title',k.title) ORDER BY x.rowid)
            FROM thread_tasks x JOIN tasks k ON k.space=x.space AND k.id=x.task
            WHERE x.space=t.space AND x.phase=t.phase) AS became,
        (SELECT json_group_array(json_object('project',m.project,'newest',x.newest,'at',m.at)
                ORDER BY m.seq)
            FROM thread_handovers x JOIN lead_messages m ON m.seq=x.message
            WHERE x.space=t.space AND x.phase=t.phase AND NOT EXISTS
                (SELECT 1 FROM thread_handovers y JOIN lead_messages l ON l.seq=y.message
                WHERE y.space=x.space AND y.phase=x.phase AND l.project=m.project
                AND (y.newest,l.seq)>(x.newest,m.seq))) AS handed_to,
        f.folder, f.git, a.branch, a.version, ",
    models!(),
    ", ",
    interrupt!(),
    "
    FROM threads t JOIN runs r ON r.space=t.space AND r.phase=t.phase AND r.generation=
        (SELECT max(generation) FROM runs o WHERE o.space=t.space AND o.phase=t.phase)
    JOIN workers w ON w.space=r.space AND w.phase=r.phase AND w.generation=r.generation
    LEFT JOIN thread_folders f ON f.space=t.space AND f.phase=t.phase
    LEFT JOIN thread_reads a ON a.space=r.space AND a.phase=r.phase AND a.generation=r.generation
    JOIN thread_messages n ON n.space=t.space AND n.seq=
        (SELECT max(seq) FROM thread_messages m WHERE m.space=t.space AND m.phase=t.phase)
    LEFT JOIN threads_away v ON v.space=t.space AND v.id=t.id AND v.newest=n.seq
    WHERE t.space=?1 AND t.id=coalesce(?2,t.id) ORDER BY n.seq DESC"
);

impl FolderRead {
    /// Each run in a thread with a folder has all four.
    pub(crate) fn from(row: &SqliteRow) -> Result<Option<Self>> {
        let Some(path) = row.try_get("folder")? else {
            return Ok(None);
        };
        Ok(Some(Self {
            folder: Folder {
                path,
                git: row.try_get("git")?,
            },
            at: ReadAt {
                branch: row.try_get("branch")?,
                commit: row.try_get("version")?,
            },
        }))
    }
}

impl ThreadView {
    /// At `now`, in milliseconds since 1970.
    pub fn place(&self, now: i64) -> Place {
        match self.away {
            _ if self.status == LeadStatus::Working
                || self.run.interrupt == Some(InterruptView::GoesOn) =>
            {
                Place::Working
            }
            Some(Away::Settled) => Place::Settled,
            Some(Away::Snoozed(until)) if until > now => Place::Snoozed(until),
            _ => Place::Yours,
        }
    }

    fn from(row: &SqliteRow) -> Result<Self> {
        let state: &str = row.try_get("state")?;
        let ending: Option<&str> = row.try_get("ending")?;
        let status = match (state, ending) {
            ("active", _) => LeadStatus::Working,
            (_, Some("finished")) => LeadStatus::Idle,
            _ => LeadStatus::Stopped,
        };
        let begins: &str = row.try_get("begins")?;
        let (until, back): (Option<i64>, bool) = (row.try_get("until")?, row.try_get("back")?);
        let run = RunView::from(row)?;
        Ok(Self {
            id: row.try_get("id")?,
            phase: row.try_get("phase")?,
            begins: one_line(begins).into(),
            newest: row.try_get("newest")?,
            at: row.try_get("at")?,
            waits: row.try_get("waits")?,
            away: match (row.try_get("away")?, until) {
                (false, _) => None,
                (true, None) => Some(Away::Settled),
                (true, Some(until)) => (!back).then_some(Away::Snoozed(until)),
            },
            back: until.filter(|_| back),
            is_ending: status != LeadStatus::Working && !run.settled,
            unread: row.try_get("unread")?,
            status,
            run,
            reads: FolderRead::from(row)?,
            became: from_json(row.try_get("became")?)?,
            handed_to: from_json(row.try_get("handed_to")?)?,
        })
    }
}
