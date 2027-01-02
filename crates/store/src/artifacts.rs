//! What is known about things outside of a task: each reading as a whole, and what is new in it. See
//! [`orchard_core::artifact`] and `contracts/artifact`.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    artifact::{
        ByShare, Choice, Contained, DraftKept, DraftOf, Event, Field, GAP, GONE, How, Known, Look,
        News, OF_CHANGES, Value, Values,
    },
    delivery::NEWS,
    effective::Where,
    merging::MergeOf,
    own_work::{Own, gave, whose},
    request_checks::ChecksOf,
};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    action_rules::settle_grounds,
    artifact_actions::{ActionBy, ActionView, ActionWords, actions_of},
    artifact_links::{self, Link, LinkView, UNREADABLE},
    came_back,
    contained::{self, STILL_WANTED},
    drafted::{HAS_YES, ReadAs, keep_drafted, kept_of},
    flag_ends,
    holds::{self, STILL_READ},
    overrides::BY_ITSELF,
    request_checks,
    requests_outside::{self, AskedNews, ComesLater, parts_json},
    values::{from_json, json},
};

/// A source can ask Orchard to wait, but not for longer.
const LONGEST_REST: i64 = 24 * 60 * 60_000;
/// How long Orchard still looks for a finished task after the last change.
const STAYS: i64 = 7 * 24 * 60 * 60_000;
const MOST_SHOWN: i64 = 200;
const MOST_NEWS: i64 = 100;

/// What the store has to know of an artifact type, as it is for one artifact.
#[derive(Clone, Debug, Default)]
pub struct OfKind {
    pub review: bool,
    /// All of its files, see [`crate::KindYes::digest`].
    pub digest: String,
    pub fields: Vec<Field>,
    pub events: Vec<OfEvent>,
    pub draft: Option<DraftOf>,
    pub checks: Option<ChecksOf>,
    /// What it says about a merge, if it can merge something.
    pub merge: Option<MergeOf>,
    /// The fields that each action of the artifact type says it changes itself.
    pub sets: BTreeMap<String, Vec<String>>,
    /// What anybody can do, by the name that the owner and agents know. Nothing else goes by a rule.
    pub acts: BTreeMap<String, CanAct>,
    /// What its program is told besides an input.
    pub settings: Values,
    /// How it gives something to a share of the people, if it does.
    pub share: Option<ByShare>,
    /// How to interpret the approved variant when upgrading an ended schedule.
    pub rollout_inputs: Option<Vec<orchard_core::artifact::Input>>,
    /// The number of the override that is in all of this, and 0 without one.
    pub over: i64,
}

#[derive(Clone, Debug)]
pub struct CanAct {
    pub accepts_words: bool,
    pub effect: orchard_core::effective::Effect,
    /// Stands for the files of the artifact type and everything that the owner changed about this action. A yes
    /// to it is one to exactly that.
    pub digest: String,
    /// The action of the artifact type that its program gets.
    pub runs: String,
    /// The inputs that nobody says, because the owner fixed them.
    pub fixed: Values,
    /// What the owner chose for everywhere or for this place, in an override.
    pub who: Option<ChosenOver>,
    /// If it can only ask for something.
    pub later: Option<ComesLater>,
    /// Nobody knows for sure where the artifact is, and somewhere this is another action. So only the
    /// owner can do it, whenever a rule for it was saved.
    pub may_differ: bool,
}

impl OfKind {
    pub(crate) fn later(&self, action: &str) -> Option<&ComesLater> {
        self.acts.get(action)?.later.as_ref()
    }

    /// Whether this action of the artifact type ends a draft, so only the owner's own tap does it.
    pub(crate) fn ends_draft(&self, runs: &str) -> bool {
        (self.draft.as_ref()).is_some_and(|draft| draft.ends == runs)
    }
}

#[derive(Clone, Debug)]
pub struct ChosenOver {
    pub choice: Choice,
    pub says: String,
    pub by: String,
    pub at: i64,
}

#[derive(Clone, Debug)]
pub struct OfEvent {
    pub event: Event,
    pub says: String,
    pub suggests: How,
}

pub enum ComparisonDenial<'a> {
    Source,
    Sections {
        names: &'a [&'a str],
        request_types: &'a [&'a str],
    },
}

/// What the program of an artifact type said about one artifact.
#[derive(Clone, Copy, Debug)]
pub enum Seen<'a> {
    Reading(&'a Look),
    /// Nobody could read it. That says nothing about it. The source may want to be left alone until
    /// then, in Unix milliseconds.
    Unknown(&'a str, Option<i64>),
    Denied(&'a str, Option<i64>),
    /// Its source says for sure that it is no more.
    Gone(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// The number of its reading now, and how much news that made.
    Kept { reading: i64, news: usize },
    /// One that began later was kept already, so this one changed nothing.
    Late,
    /// Its source answered with a state that may be older, and nothing of that answer counts.
    Older,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactView {
    pub access_denied: bool,
    pub source_at: Option<i64>,
    pub details: Option<String>,
    pub id: String,
    pub kind: String,
    /// The ID that its artifact type gave it.
    pub theirs: String,
    pub title: String,
    pub link: Option<String>,
    /// The account under which an action appears there.
    pub acts_as: Option<String>,
    /// Goes up when something in it is different, and when an action was done here. 0 if nobody read
    /// it yet.
    pub reading: i64,
    pub version: String,
    /// A program can report a hold before another reading replaces the fields.
    pub held_at_source: bool,
    /// What the last reading knew.
    pub fields: Values,
    /// There are older entries that nobody read.
    pub more: bool,
    /// For the panel of its artifact type, as JSON.
    pub data: String,
    /// The files of its artifact type at that reading.
    pub digest: String,
    pub changed_at: i64,
    pub read_at: Option<i64>,
    /// When the last look began, whatever came of it.
    pub asked_at: Option<i64>,
    pub not_before: Option<i64>,
    pub gone: bool,
    /// Why the last look could not read it, or how its source says that it is gone.
    pub why: Option<String>,
    pub why_since: Option<i64>,
    /// Since when its readings are compared anew, because the files of its artifact type changed.
    pub began_again: Option<i64>,
    /// News since the owner had it on screen.
    pub unseen: i64,
    /// Where it is, and whether that counts.
    pub place: Where,
    /// Whether it contains the changes of the tasks that it is linked to. `None` if its artifact type cannot tell. If the
    /// last look could not read it, nobody can tell.
    pub contains: Option<Vec<Contained>>,
    /// What Orchard keeps about whether it is or was a draft.
    pub draft: DraftKept,
    /// Actions that wait for the owner.
    pub asks: i64,
    pub links: Vec<LinkView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryView {
    pub recipient: Option<String>,
    pub id: String,
    pub sort: String,
    pub text: String,
    /// The version that it is about.
    pub about: Option<String>,
    pub by_id: Option<String>,
    pub by: Option<String>,
    pub at: Option<String>,
    pub link: Option<String>,
    pub place: Option<String>,
    pub reply_to: Option<String>,
    pub edited: bool,
    /// An action through Orchard wrote it.
    pub ours: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtifactNewsView {
    /// Goes up with each news of all artifacts.
    pub id: i64,
    pub artifact: String,
    pub event: String,
    pub says: String,
    /// The reading that it came with.
    pub reading: i64,
    pub version: String,
    pub at: i64,
    /// No words of others are in it.
    pub closed: bool,
    pub was: Option<Value>,
    pub is: Option<Value>,
    /// As it was in that reading.
    pub entry: Option<EntryView>,
    /// It came of this action through Orchard, so nobody else did it.
    pub action: Option<OwnAction>,
    /// It says how a request ended, with the link to its run.
    pub request: Option<(AskedNews, Option<String>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OwnAction {
    pub id: String,
    pub title: String,
    pub by: ActionBy,
    pub task: Option<String>,
    /// Only these words are surely not a stranger's, whatever the news says besides.
    pub input: Values,
}

/// All that is known about one, at one moment: what came of an action is never there without its news.
#[derive(Clone, Debug, PartialEq)]
pub struct WholeArtifact {
    pub review_entries: Option<Vec<String>>,
    pub artifact: ArtifactView,
    /// The newest one first.
    pub entries: Vec<EntryView>,
    /// The newest one first.
    pub news: Vec<ArtifactNewsView>,
    /// The newest one first.
    pub actions: Vec<ActionView>,
}

/// Something to look at, because it is linked to a task that is not finished.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToLook {
    pub id: String,
    pub kind: String,
    pub theirs: String,
    /// Empty before the first reading.
    pub version: String,
    pub asked_at: Option<i64>,
    pub not_before: Option<i64>,
    /// A change made the last reading stale before the next scheduled look.
    pub needs_look: bool,
    /// The first consecutive failed look. A confirmed absence is an answer.
    pub failed_since: Option<i64>,
}

impl ToLook {
    /// A retry date can only postpone the next automatic look. The source's
    /// clock may be behind ours, so even its next date can be in the past.
    pub fn due(&self, every: i64, now: i64, request: Option<i64>) -> bool {
        if let Some(until) = self.not_before {
            return now >= until
                && self
                    .asked_at
                    .is_none_or(|at| at.saturating_add(every) <= now);
        }
        let Some(at) = self.asked_at else { return true };
        at > now
            || at.saturating_add(every) <= now
            || request.is_some_and(|asked| at < asked && asked <= now)
    }
}

const LOOKS: &str = concat!(
    "WITH silent AS MATERIALIZED (
        SELECT DISTINCT l.task,a.id FROM artifacts a
        JOIN artifact_links l ON l.space=a.space AND l.artifact=a.id AND l.ended IS NULL
        JOIN rollouts r ON r.space=l.space AND r.task=l.task
        WHERE a.space=?1 AND a.why IS NOT NULL AND ", flag_ends::interrupts!("a.gone"), ")
    SELECT id, kind, theirs, version, asked_at, not_before,
        iif(a.gone,NULL,a.why_since) AS failed_since,
        EXISTS(SELECT 1 FROM artifact_links l JOIN silent s ON s.task=l.task
            WHERE l.space=a.space AND l.artifact=a.id AND l.ended IS NULL AND s.id<>a.id) AS other_silent,
        ", flag_ends::evidence!(), ", EXISTS(SELECT 1 FROM artifact_links l
        WHERE l.space=a.space AND l.artifact=a.id AND l.ended IS NULL AND l.deploy_after>0 AND l.deploy_after>=a.kept) AS place_due FROM artifacts a
    WHERE space=?1"
);

// A step in progress may replace a stale answer within the same round,
// but never while another source is silent.
fn needs_look(row: &SqliteRow) -> Result<bool> {
    Ok(!row.try_get::<bool, _>("other_silent")?
        && (row.try_get("place_due")?
            || flag_ends::observation(row)? == flag_ends::Observation::AwaitingLook))
}

pub(crate) async fn stale_look(tx: &mut SqliteConnection, space: &str, id: &str) -> Result<bool> {
    let row = sqlx::query(&format!("{LOOKS} AND a.id=?2"))
        .bind(space)
        .bind(id)
        .fetch_one(tx)
        .await?;
    Ok(row.try_get::<Option<&str>, _>("unread")?.is_none() && needs_look(&row)?)
}

impl Store {
    /// All of them, the one that changed last first.
    pub async fn artifacts(&self, space: &str) -> Result<Vec<ArtifactView>> {
        views(&mut *self.0.begin().await?, space, None).await
    }

    pub async fn artifact(&self, space: &str, id: &str) -> Result<Option<WholeArtifact>> {
        let mut tx = self.0.begin().await?;
        let Some(artifact) = views(&mut tx, space, Some(id)).await?.pop() else {
            return Ok(None);
        };
        if artifact.access_denied {
            return Ok(Some(WholeArtifact {
                artifact,
                review_entries: None,
                entries: vec![],
                news: vec![],
                actions: vec![],
            }));
        }
        let review_entries: Option<String> =
            sqlx::query_scalar("SELECT review_entries FROM artifacts WHERE space=? AND id=?")
                .bind(space)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        // One without a time stands where it was first read.
        let entries = sqlx::query(
            "SELECT *, EXISTS (SELECT 1 FROM artifact_actions x WHERE x.space=e.space
                AND x.artifact=e.artifact AND x.entry=e.id) AS ours
            FROM visible_artifact_entries e WHERE space=?1 AND artifact=?2
            AND (number IN (SELECT number FROM visible_artifact_entries WHERE space=?1 AND artifact=?2
                    ORDER BY coalesce(at,'') DESC, number DESC LIMIT ?3)
                OR id IN (SELECT value FROM json_each(?4))
                OR id IN (SELECT j.value FROM artifact_actions x, json_each(x.input) j
                    WHERE x.space=?1 AND x.artifact=?2 AND x.state='asks'))
            ORDER BY coalesce(at,'') DESC, number DESC",
        )
        .bind(space)
        .bind(id)
        .bind(MOST_SHOWN)
        .bind(&review_entries)
        .fetch_all(&mut *tx)
        .await?;
        let which = "n.artifact=?2 ORDER BY n.seq DESC LIMIT ?3";
        let rows = sqlx::query(&format!("{NEWS_ROWS} {which}"))
            .bind(space)
            .bind(id)
            .bind(MOST_NEWS)
            .fetch_all(&mut *tx)
            .await?;
        Ok(Some(WholeArtifact {
            review_entries: review_entries.as_deref().map(from_json).transpose()?,
            actions: actions_of(&mut tx, space, id).await?,
            artifact,
            entries: entries.iter().map(entry).collect::<Result<_>>()?,
            news: rows.iter().map(news).collect::<Result<_>>()?,
        }))
    }

    /// Everything that some task still needs. Whoever looks decides how often. While something may
    /// happen by itself there, a finished task counts too, until nothing changes any more. So it does
    /// until what failed there is asked for again. What waits for its answer needs no task at all. An
    /// archived project needs nothing. Whatever says whether somebody holds the same change is there as
    /// long as that is, or a word from long ago would hold it.
    pub async fn to_look(&self, space: &str, now: i64) -> Result<Vec<ToLook>> {
        let requests = self.next_of_requests(space).await?;
        let pending: Vec<_> = requests.iter().map(|(id, _)| id).collect();
        let rows = sqlx::query(&format!(
            "{LOOKS} AND a.id IN (WITH needed AS (SELECT a.id FROM artifacts a
            WHERE a.space=?1 AND (EXISTS (SELECT 1 FROM action_requests q
                WHERE q.space=a.space AND q.artifact=a.id AND q.replaced=0
                AND q.state IN ('asked','running'))
            OR EXISTS (SELECT 1 FROM artifact_links l
                JOIN plans p ON p.space=l.space AND p.task=l.task
                JOIN tasks t ON t.space=l.space AND t.id=l.task
                WHERE l.space=a.space AND l.artifact=a.id AND l.ended IS NULL
                AND (p.done IS NULL OR a.id IN (SELECT value FROM json_each(?3))
                OR EXISTS (SELECT 1 FROM waits w JOIN plans waiting ON waiting.space=w.space AND waiting.task=w.task
                    JOIN rollouts r ON r.space=w.space AND r.task=w.other
                    WHERE w.space=l.space AND w.other=l.task AND w.until IN ('flag_some','flag_everyone','done')
                    AND waiting.done IS NULL AND r.ended='done'
                    AND (a.id=r.artifact OR a.id=r.place OR a.contains IS NOT NULL OR a.kind IN (SELECT kind FROM deployment_kinds WHERE space=a.space)))
                OR EXISTS (SELECT 1 FROM merge_yes y WHERE y.space=a.space
                    AND y.artifact=a.id AND y.ended IS NULL)
                OR EXISTS (SELECT 1 FROM merge_failures f WHERE f.space=a.space
                    AND f.artifact=a.id AND f.version=a.version AND f.next_at IS NOT NULL)
                OR (a.look_after_hold IS NOT NULL OR a.changed_at>?2) AND EXISTS (SELECT 1 FROM action_rules r
                    WHERE r.space=l.space AND r.project=t.project AND r.kind=a.kind
                    AND r.who='by_itself' AND r.ended_at IS NULL AND r.binds IS NULL
                    AND (r.task IS NULL OR r.task=t.id) AND (r.artifact IS NULL OR r.artifact=a.id))
                    OR (a.look_after_hold IS NOT NULL OR a.changed_at>?2) AND a.kind IN ({BY_ITSELF})
                    OR {STILL_WANTED})
                AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=l.space AND d.task=l.task
                    AND d.taken_up IS NULL)
                AND NOT EXISTS (SELECT 1 FROM archived_projects j WHERE j.space=t.space
                    AND j.project=t.project))))
            SELECT o.id FROM artifacts o
            WHERE o.space=?1 AND (o.id IN (SELECT id FROM needed) OR o.hold IS NOT 'none'
                AND o.id IN (SELECT s.other FROM needed n JOIN same_changes s
                    ON s.space=?1 AND s.artifact=n.id) AND {STILL_READ}))
            ORDER BY coalesce(a.asked_at,0), a.id"
        ))
        .bind(space)
        .bind(now - STAYS)
        .bind(json(&pending))
        .fetch_all(&self.0)
        .await?;
        let read = |row: &SqliteRow| {
            Ok(ToLook {
                id: row.try_get("id")?,
                kind: row.try_get("kind")?,
                theirs: row.try_get("theirs")?,
                version: row.try_get("version")?,
                needs_look: needs_look(row)?,
                failed_since: row.try_get("failed_since")?,
                asked_at: row.try_get("asked_at")?,
                not_before: row.try_get("not_before")?,
            })
        };
        rows.iter().map(read).collect()
    }

    /// The sort of each entry that somebody read and that is not known to be gone, by its ID.
    /// [`Self::artifact`] has only the newest ones.
    pub async fn entries_there(&self, space: &str, id: &str) -> Result<BTreeMap<String, String>> {
        let all: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, sort FROM visible_artifact_entries WHERE space=? AND artifact=?",
        )
        .bind(space)
        .bind(id)
        .fetch_all(&self.0)
        .await?;
        Ok(all.into_iter().collect())
    }

    /// Call this before the program is asked. Its number says which of two looks began later. `None`
    /// if there is no such artifact, or if its source wants to be left alone for now.
    pub async fn begin_look(&self, space: &str, id: &str, now: i64) -> Result<Option<i64>> {
        let mut tx = self.write().await?;
        let look = sqlx::query_scalar(
            "UPDATE artifacts SET looks=looks+1, asked_at=?1 WHERE space=?2 AND id=?3
            AND (not_before IS NULL OR not_before<=?1) RETURNING looks",
        )
        .bind(now)
        .bind(space)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(look)
    }

    /// A comparison can disprove access, but cannot replace an ordinary reading.
    pub async fn withhold_comparison(
        &self,
        space: &str,
        shown: &ArtifactView,
        link: (&str, i64),
        agreed: i64,
        over: Option<i64>,
        denial: ComparisonDenial<'_>,
    ) -> Result<bool> {
        let mut tx = self.write().await?;
        let current: Option<Option<String>> = sqlx::query_scalar(
            "SELECT details FROM artifacts
            WHERE space=?1 AND id=?2 AND reading=?3 AND digest=?4
            AND asked_at IS ?5 AND read_at IS ?6 AND why IS NULL AND NOT gone
            AND place_before IS NULL AND NOT access_denied
            AND EXISTS(SELECT 1 FROM artifact_links
                WHERE space=?1 AND artifact=?2 AND id=?7 AND number=?8 AND ended IS NULL)
            AND EXISTS(SELECT 1 FROM kind_yes
                WHERE space=?1 AND kind=artifacts.kind AND digest=?4 AND at=?9 AND ended_at IS NULL)
            AND (SELECT number FROM kind_overrides
                WHERE space=?1 AND kind=artifacts.kind AND ended_at IS NULL) IS ?10",
        )
        .bind(space)
        .bind(&shown.id)
        .bind(shown.reading)
        .bind(&shown.digest)
        .bind(shown.asked_at)
        .bind(shown.read_at)
        .bind(link.0)
        .bind(link.1)
        .bind(agreed)
        .bind(over)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(details) = current else {
            return Ok(false);
        };
        match denial {
            ComparisonDenial::Source => {
                sqlx::query(
                    "UPDATE artifacts SET access_denied=1, why='Access denied.',
                    why_since=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE space=? AND id=?",
                )
                .bind(space)
                .bind(&shown.id)
                .execute(&mut *tx)
                .await?;
            }
            ComparisonDenial::Sections {
                names,
                request_types,
            } => {
                let mut parts: serde_json::Value = from_json(details.as_deref().unwrap_or("{}"))?;
                for name in names {
                    parts["parts"][*name] = serde_json::json!({"status":"denied"});
                }
                sqlx::query("UPDATE artifacts SET details=? WHERE space=? AND id=?")
                    .bind(json(&parts))
                    .bind(space)
                    .bind(&shown.id)
                    .execute(&mut *tx)
                    .await?;
                if names.contains(&"discussion") {
                    sqlx::query(
                        "UPDATE artifact_entries SET here=0 WHERE space=? AND artifact=?
                        AND here=1 AND sort NOT IN (SELECT value FROM json_each(?))",
                    )
                    .bind(space)
                    .bind(&shown.id)
                    .bind(json(request_types))
                    .execute(&mut *tx)
                    .await?;
                    // No ordinary reading was taken. Include news from this reading in the recheck.
                    sqlx::query("UPDATE artifacts SET review_since=reading+1,
                        review_entries=(SELECT json_group_array(value) FROM json_each(review_entries)
                            WHERE value IN (SELECT id FROM artifact_entries WHERE space=?1 AND artifact=?2 AND here=1))
                        WHERE space=?1 AND id=?2")
                        .bind(space).bind(&shown.id).execute(&mut *tx).await?;
                }
            }
        }
        tx.commit().await?;
        Ok(true)
    }

    /// Keep what a look said, compare it with the reading before, and hand on what is new, all in
    /// one step. After a crash the next look finds the same difference.
    pub async fn keep_look(
        &self,
        space: &str,
        id: &str,
        look: i64,
        kind: &OfKind,
        seen: Seen<'_>,
        now: i64,
    ) -> Result<Kept> {
        let mut tx = self.write().await?;
        let before = sqlx::query("SELECT * FROM artifacts WHERE space=? AND id=?")
            .bind(space)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if look <= before.try_get("kept")? {
            return Ok(Kept::Late);
        }
        let before = Before {
            look,
            number: before.try_get("reading")?,
            version: before.try_get("version")?,
            known: values(before.try_get("known")?)?,
            kind: before.try_get("kind")?,
            gone: before.try_get("gone")?,
            digest: before.try_get("digest")?,
            why_since: before.try_get("why_since")?,
            row: before,
        };
        let older = match seen {
            // Other files of the type can mean another time.
            Seen::Reading(look) if before.digest == kind.digest => {
                let known = Known {
                    version: before.version.clone(),
                    source_at: before.row.try_get("source_at")?,
                    ..Known::default()
                };
                known.may_be_after(&look.reading)
            }
            _ => false,
        };
        // A wait on it ends first, or it would go on without the news that nobody gets. And an old state
        // never says how something went that was asked for here.
        let long = older && before.only_older_for_long(now)?;
        let held = long && requests_outside::needs_answer(&mut tx, (space, id), now).await?;
        let refused =
            older && (!long || held || artifact_links::is_waited_for(&mut tx, space, id).await?);
        let seen = match refused {
            true => Seen::Unknown(OLDER, None),
            false => seen,
        };
        let (reading, all, own) = match seen {
            Seen::Reading(now_read) => {
                let is = (&before, older);
                keep_reading(&mut tx, space, id, is, kind, now_read, now).await?
            }
            Seen::Denied(why, not_before) | Seen::Unknown(why, not_before) => {
                flag_ends::unread(&mut tx, space, id, false).await?;
                let not_before = not_before.map(|at| at.min(now + LONGEST_REST));
                // A flag can be restored. Keep the new reason even after an absence.
                let flag = before.gone && (kind.share.is_some() || sqlx::query_scalar::<_, bool>(
                        "SELECT EXISTS(SELECT 1 FROM rollouts WHERE space=?1 AND artifact=?2
                            UNION ALL SELECT 1 FROM flag_sources WHERE space=?1 AND artifact=?2 AND is_flag)",
                    ).bind(space).bind(id).fetch_one(&mut *tx).await?);
                sqlx::query(
                    "UPDATE artifacts SET gone=gone AND NOT ?8, why=iif(gone=1 AND NOT ?8,why,?1),
                    why_since=iif(?8,?2,min(coalesce(why_since,?2),?2)), not_before=?3,
                    older_since=iif(?6,min(coalesce(older_since,?2),?2),older_since),
                    access_denied=access_denied OR ?9, older_held=older_held OR ?7
                    WHERE space=?4 AND id=?5",
                )
                .bind(why)
                .bind(now)
                .bind(not_before)
                .bind(space)
                .bind(id)
                .bind(refused)
                .bind(held)
                .bind(flag)
                .bind(matches!(seen, Seen::Denied(..)))
                .execute(&mut *tx)
                .await?;
                if (before.why_since).is_some_and(|since| since + UNREADABLE <= now) {
                    requests_outside::unread(&mut tx, (space, id), before.began(now)?, now).await?;
                }
                (before.number, vec![], vec![])
            }
            Seen::Gone(why) => {
                let news = match before.gone {
                    true => vec![],
                    false => vec![News::own(GONE)],
                };
                let reading = before.number + i64::from(!before.gone);
                flag_ends::unread(&mut tx, space, id, true).await?;
                flag_ends::was_gone(&mut tx, (space, id), look).await?;
                sqlx::query(
                    "UPDATE artifacts SET why=?1, why_since=iif(gone=1,why_since,?2), gone=1,
                    not_before=NULL, older_since=NULL, older_held=0, reading=?3, changed_at=iif(gone=1,changed_at,?2)
                    WHERE space=?4 AND id=?5",
                )
                .bind(why)
                .bind(now)
                .bind(reading)
                .bind(space)
                .bind(id)
                .execute(&mut *tx)
                .await?;
                if !before.gone {
                    holds::mark_if_held(&mut tx, space, id).await?;
                }
                requests_outside::unread(&mut tx, (space, id), before.began(now)?, now).await?;
                (reading, news, vec![])
            }
        };
        sqlx::query("UPDATE artifacts SET kept=? WHERE space=? AND id=?")
            .bind(look)
            .bind(space)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if let Some(inputs) = &kind.rollout_inputs
            && matches!(seen, Seen::Reading(_))
        {
            crate::rollouts::first_comparison(&mut tx, space, id, look, kind, inputs).await?;
        }
        if let Some(share) = &kind.share {
            let percent = match seen {
                Seen::Reading(read) => share.now(&read.reading.fields),
                _ => None,
            };
            sqlx::query(
                "INSERT INTO flag_sources(space,artifact,is_flag,look,share)
                VALUES(?,?,1,?,?) ON CONFLICT(space,artifact) DO UPDATE SET
                is_flag=1,look=excluded.look,share=excluded.share",
            )
            .bind(space)
            .bind(id)
            .bind(look)
            .bind(percent)
            .execute(&mut *tx)
            .await?;
        }
        // Even an identical answer can be the first usable one after a restart.
        let watching: Vec<String> = sqlx::query_scalar(
            "SELECT r.id FROM rollouts r WHERE r.space=?1 AND (r.ended IS NULL OR r.ended='done')
            AND (r.artifact=?2 OR EXISTS (SELECT 1 FROM artifact_links l JOIN flag_ends e ON e.space=l.space
                WHERE l.space=r.space AND l.artifact=?2 AND l.ended IS NULL AND l.task=r.task
                    AND e.rollout=r.id AND e.begun IS NOT NULL))"
        ).bind(space).bind(id).fetch_all(&mut *tx).await?;
        for rollout in watching {
            crate::rollouts::report_flags(&mut tx, space, &rollout).await?;
        }
        let links = artifact_links::open_links(&mut tx, space, id).await?;
        let place = (space, id, &*before.kind, reading);
        let versions = match seen {
            Seen::Reading(look) => (&*before.version, &*look.reading.version),
            _ => (&*before.version, &*before.version),
        };
        for numbered in all.iter().enumerate() {
            tell(
                &mut tx,
                place,
                numbered,
                kind,
                (versions, &own),
                &links,
                now,
            )
            .await?;
        }
        tx.commit().await?;
        let news = all.len();
        Ok(match refused {
            true => Kept::Older,
            false => Kept::Kept { reading, news },
        })
    }

    /// The owner had the news of this artifact on screen, up to this one.
    pub async fn see_news(&self, space: &str, id: &str, newest: i64) -> Result<bool> {
        let changed = self.change(
            sqlx::query(
                "UPDATE artifacts SET seen=max(seen,min(?1,(SELECT coalesce(max(n.seq),0)
                    FROM visible_artifact_news n WHERE n.space=?2 AND n.artifact=?3)))
                WHERE space=?2 AND id=?3 AND seen<?1",
            )
            .bind(newest)
            .bind(space)
            .bind(id),
        );
        Ok(changed.await?.rows_affected() == 1)
    }
}

/// The versions of the last reading and of this one, and what Orchard did in between.
type Since<'a> = ((&'a str, &'a str), &'a [Own]);

/// What was known before a look.
struct Before {
    row: SqliteRow,
    /// The look that is kept now.
    look: i64,
    number: i64,
    version: String,
    known: Values,
    kind: String,
    gone: bool,
    digest: String,
    why_since: Option<i64>,
}

pub const OLDER: &str =
    "Its source answered with a state that may be from before, so the last one stays.";

impl Before {
    /// Then its clock went back, or it gives no time any more. Its state is taken without news.
    fn only_older_for_long(&self, now: i64) -> Result<bool> {
        let since: Option<i64> = self.row.try_get("older_since")?;
        Ok(since.is_some_and(|since| since + UNREADABLE <= now))
    }

    /// When the look began that is kept now.
    fn began(&self, now: i64) -> Result<i64> {
        Ok(self
            .row
            .try_get::<Option<i64>, _>("asked_at")?
            .unwrap_or(now))
    }
}

async fn keep_reading(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    (before, older): (&Before, bool),
    kind: &OfKind,
    look: &Look,
    now: i64,
) -> Result<(i64, Vec<News>, Vec<Own>)> {
    let Before { row, number, .. } = before;
    // One that was gone at each look so far has a number, but nobody ever read it.
    let first = before.digest.is_empty();
    let known = match first {
        true => None,
        false => Some(Known {
            version: before.version.clone(),
            source_at: row.try_get("source_at")?,
            fields: before.known.clone(),
            entries: texts(tx, space, id).await?,
            none_of_more: row.try_get("none_of_more")?,
        }),
    };
    let other_files = !first && before.digest != kind.digest;
    let anew = other_files || older;
    let events: Vec<Event> = kind.events.iter().map(|one| one.event.clone()).collect();
    let reading = &look.reading;
    let (next, mut news) = Known::compare(known.as_ref(), anew, &kind.fields, &events, reading);
    // A later artifact type may drop review support. It cannot undo an access boundary.
    let denied = row.try_get::<bool, _>("access_denied")?;
    let previous = row.try_get::<Option<&str>, _>("review_entries")?;
    let tracks_access = kind.review || previous.is_some() || denied;
    // Adopting review support may replace a login with an ID. After a refusal,
    // recheck the exact entry without treating that first ID as an account switch.
    let account_changed = !first
        && previous.is_some()
        && row.try_get::<Option<&str>, _>("acts_as")? != look.acts_as.as_deref();
    let access_changed = denied || account_changed;
    let ids = (tracks_access || !reading.more).then(|| {
        json(
            &reading
                .entries
                .iter()
                .map(|one| &one.id)
                .collect::<BTreeSet<_>>(),
        )
    });
    // A refused discussion cannot leave older comments visible through news or a shorter window.
    let discussion_denied = look
        .details
        .as_deref()
        .map(from_json::<serde_json::Value>)
        .transpose()?
        .is_some_and(|d| d["parts"]["discussion"]["status"] == "denied");
    let recheck_entries = access_changed || discussion_denied;
    let retain = ids.as_deref().filter(|_| !reading.more || recheck_entries);
    let entries = keep_entries(tx, space, id, look, retain).await?;
    let returned = ids.filter(|_| tracks_access);
    let before_this = place_of(row)?;
    let place = before_this.after(look.place.as_deref());
    let fields = values_json(&reading.fields);
    let parts = parts_json(look.parts.as_ref());
    let mut now_has = look.contains.clone();
    let mut turned = vec![];
    if let Some(now) = &mut now_has {
        let known = contained::of(row)?.unwrap_or_default();
        turned = Contained::turned(&known, now);
        now.extend(contained::left_out(tx, (space, id), &known, now).await?);
        flag_ends::deployment(tx, space, id, row, now).await?;
    } else if row.try_get::<Option<&str>, _>("contains")?.is_some() {
        flag_ends::unread(tx, space, id, true).await?;
    }
    if !first && !anew {
        news.extend(turned);
    }
    let contains = contained::to_text(now_has.as_deref());
    let same = *number > 0
        && !before.gone
        && !entries
        && !access_changed
        && previous == returned.as_deref()
        && row.try_get::<&str, _>("title")? == look.title
        && row.try_get::<Option<&str>, _>("link")? == look.link.as_deref()
        && row.try_get::<Option<&str>, _>("acts_as")? == look.acts_as.as_deref()
        && before.version == reading.version
        && row.try_get::<&str, _>("fields")? == fields
        && row.try_get::<bool, _>("more")? == reading.more
        && row.try_get::<bool, _>("none_of_more")? == next.none_of_more
        && row.try_get::<Option<&str>, _>("details")? == look.details.as_deref()
        && row.try_get::<&str, _>("data")? == look.data
        && row.try_get::<Option<String>, _>("parts")? == parts
        && row.try_get::<Option<String>, _>("contains")? == contains
        && before_this == place;
    let number = number + i64::from(!same);
    if row.try_get::<&str, _>("fields")? != fields {
        flag_ends::was_read(tx, (space, id), &fields).await?;
    }
    sqlx::query(
        "UPDATE artifacts SET title=?1, link=?2, acts_as=?3, reading=?4, version=?5, fields=?6,
        known=?7, more=?8, data=?9, digest=?10, read_at=?11, not_before=NULL, gone=0, why=NULL, access_denied=0,
        why_since=NULL, changed_at=iif(reading=?4,changed_at,?11),
        began_again=iif(?12,?11,began_again), none_of_more=?13, place=?16, place_before=?17,
        parts=?18, contains=?19, source_at=?20, details=?21,
        review_entries=?22, review_since=iif(?23,max(review_since,?4),review_since),
        review_account_since=iif(?24,max(review_account_since,?4),review_account_since),
        older_since=NULL, older_held=0
        WHERE space=?14 AND id=?15",
    )
    .bind(&look.title)
    .bind(&look.link)
    .bind(&look.acts_as)
    .bind(number)
    .bind(&reading.version)
    .bind(fields)
    .bind(values_json(&next.fields))
    .bind(reading.more)
    .bind(&look.data)
    .bind(&kind.digest)
    .bind(now)
    .bind(other_files)
    .bind(next.none_of_more)
    .bind(space)
    .bind(id)
    .bind(place.place)
    .bind(place.before)
    .bind(parts)
    .bind(contains)
    .bind(next.source_at)
    .bind(&look.details)
    .bind(returned)
    .bind(recheck_entries)
    .bind(account_changed)
    .execute(&mut *tx)
    .await?;
    came_back::looked(tx, space, id, !same, older).await?;
    let read = ReadAs {
        kind,
        theirs: (&before.kind, row.try_get("theirs")?),
        before: &before.known,
        now: &reading.fields,
        versions: (&before.version, &reading.version),
        links: (row.try_get("link")?, look.link.as_deref()),
        first,
    };
    let links = read.links;
    keep_drafted(tx, (space, id), read).await?;
    let interrupted = before.version != reading.version || before.why_since.is_some() || anew;
    request_checks::read_on(
        tx,
        (space, id),
        kind,
        look,
        now,
        (interrupted, row.try_get("data")?),
    )
    .await?;
    let at = (space, id, before.look);
    holds::read_hold(tx, at, kind, &reading.fields, links).await?;
    requests_outside::read_on(tx, (space, id), kind, look, before.began(now)?, now).await?;
    settle_grounds(tx, space, id, &kind.fields, reading).await?;
    let own = new_actions(tx, space, id, kind).await?;
    let kept = sqlx::query_scalar("SELECT reading FROM artifacts WHERE space=? AND id=?")
        .bind(space)
        .bind(id)
        .fetch_one(tx)
        .await?;
    Ok((kept, news, own))
}

/// What Orchard did since the last reading, in that order. Each counts for one reading only.
async fn new_actions(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    kind: &OfKind,
) -> Result<Vec<Own>> {
    let rows = sqlx::query(
        "SELECT id, coalesce(runs,action) AS runs, version, after, input FROM artifact_actions
        WHERE space=? AND artifact=? AND read=0 AND state='did' ORDER BY done",
    )
    .bind(space)
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE artifact_actions SET read=1
        WHERE space=? AND artifact=? AND read=0 AND state NOT IN ('asks','running')",
    )
    .bind(space)
    .bind(id)
    .execute(tx)
    .await?;
    let own = |row: &SqliteRow| {
        let runs: &str = row.try_get("runs")?;
        Ok(Own {
            id: row.try_get("id")?,
            version: row.try_get("version")?,
            after: row.try_get("after")?,
            input: values(row.try_get("input")?)?,
            sets: kind.sets.get(runs).cloned().unwrap_or_default(),
        })
    };
    rows.iter().map(own).collect()
}

/// The text of every entry that was ever read, by its ID.
async fn texts(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
) -> Result<BTreeMap<String, String>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT id, text FROM artifact_entries WHERE space=? AND artifact=?")
            .bind(space)
            .bind(id)
            .fetch_all(tx)
            .await?;
    Ok(rows.into_iter().collect())
}

/// Says whether one of them is different now.
async fn keep_entries(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    look: &Look,
    retain: Option<&str>,
) -> Result<bool> {
    let mut changed = false;
    for (entry, signed) in look.reading.entries.iter().zip(&look.signed) {
        let done = sqlx::query(
            "INSERT INTO artifact_entries(space,artifact,id,sort,text,about,by_id,by_name,at,link,
                place,reply_to,recipient)
            VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(space,artifact,id) DO UPDATE
            SET sort=excluded.sort, text=excluded.text, about=excluded.about,
                by_id=excluded.by_id, by_name=excluded.by_name, at=excluded.at,
                link=excluded.link, place=excluded.place, reply_to=excluded.reply_to, recipient=excluded.recipient, here=1,
                edited=max(edited, text<>excluded.text)
            WHERE (sort,text,about,by_id,by_name,at,link,place,reply_to,recipient,here) IS NOT
                (excluded.sort,excluded.text,excluded.about,excluded.by_id,excluded.by_name,
                excluded.at,excluded.link,excluded.place,excluded.reply_to,excluded.recipient,1)",
        )
        .bind(space)
        .bind(id)
        .bind(&entry.id)
        .bind(&entry.sort)
        .bind(&entry.text)
        .bind(&entry.about)
        .bind(&signed.by_id)
        .bind(&signed.by)
        .bind(&signed.at)
        .bind(&signed.link)
        .bind(&signed.place)
        .bind(&signed.reply_to)
        .bind(&signed.recipient)
        .execute(&mut *tx)
        .await?;
        changed |= done.rows_affected() > 0;
    }
    // A shorter window can retain history only while the same account still has access.
    if let Some(there) = retain {
        let taken = sqlx::query(
            "UPDATE artifact_entries SET here=0 WHERE space=? AND artifact=? AND here=1
            AND id NOT IN (SELECT value FROM json_each(?))",
        )
        .bind(space)
        .bind(id)
        .bind(there)
        .execute(tx)
        .await?;
        changed |= taken.rows_affected() > 0;
    }
    Ok(changed)
}

/// Save one news and give it to every task that wants it.
async fn tell(
    tx: &mut SqliteConnection,
    (space, id, kind_name, reading): (&str, &str, &str, i64),
    (n, one): (usize, &News),
    kind: &OfKind,
    since: Since<'_>,
    links: &[Link],
    now: i64,
) -> Result<()> {
    let of_kind = kind.events.iter().find(|of| of.event.name == one.event);
    let (says, suggests) = match (of_kind, &*one.event) {
        (Some(of), _) => (&*of.says, of.suggests),
        (None, GAP) => (
            "There may be entries in between that nobody read",
            How::of_own(GAP).expect("it is Orchard's own"),
        ),
        (None, own) => match OF_CHANGES.iter().find(|(name, _)| *name == own) {
            Some((name, says)) => (*says, How::of_own(name).expect("it is Orchard's own")),
            None => ("Its source says that it is gone", How::Wake),
        },
    };
    let made_by = action_of(tx, (space, id), one, of_kind, since).await?;
    // Text needs an owner who read it, and an entry can be edited before the first look at it.
    let action = (made_by.as_ref()).filter(|by| one.closed || by.owner_chose && by.its_words);
    let entry = one.entry.as_ref();
    let entry_id = entry.map(|entry| &entry.id);
    // The connection keeps it apart from what Orchard itself says.
    let seq: i64 = sqlx::query_scalar(
        "INSERT INTO events(space,connection,delivery,artifact,kind,revision,key,value,required,
            author)
        SELECT a.space, ?1, ?2, a.id, ?3, a.version, ?4, '', 1, coalesce((
            SELECT e.by_id FROM artifact_entries e
            WHERE e.space=a.space AND e.artifact=a.id AND e.id=?5),'')
        FROM artifacts a WHERE a.space=?6 AND a.id=?7 RETURNING seq",
    )
    .bind(kind_name)
    .bind(format!("{id} {reading} {n}"))
    .bind(NEWS)
    .bind(&one.event)
    .bind(entry_id)
    .bind(space)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let older = entry.is_some_and(|entry| entry.older);
    sqlx::query(
        "INSERT INTO artifact_news(space,seq,artifact,event,says,reading,version,at,closed,was,
            is_now,edited,older,action,entry,sort,text,about,by_id,by_name,written_at,link,place,reply_to,recipient)
        SELECT a.space, ?, a.id, ?, ?, ?, a.version, ?, ?, ?, ?, ?, ?, ?, e.id, e.sort, e.text, e.about,
            e.by_id, e.by_name, e.at, e.link, e.place, e.reply_to, e.recipient
        FROM artifacts a
        LEFT JOIN artifact_entries e ON e.space=a.space AND e.artifact=a.id AND e.id=?
        WHERE a.space=? AND a.id=?",
    )
    .bind(seq)
    .bind(&one.event)
    .bind(says)
    .bind(reading)
    .bind(now)
    .bind(one.closed)
    .bind(one.was.as_ref().map(value_json))
    .bind(one.is.as_ref().map(value_json))
    .bind(entry.is_some_and(|entry| entry.edited))
    .bind(older)
    .bind(action.map(|by| &by.id))
    .bind(entry_id)
    .bind(space)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    for link in contained::those_of(tx, (space, id), one, links).await? {
        // An answer that Orchard wrote cannot set off the next one in the task that it came from.
        if let Some(by) = &made_by
            && entry.is_some()
            && by.task.as_ref() == Some(&link.task)
        {
            continue;
        }
        let how = link.how(&one.event, suggests);
        if how != How::Observe {
            let wakes = how == How::Wake && !older;
            let free = one.closed || action.is_some();
            artifact_links::hand_on(tx, space, link, seq, free, wakes).await?;
        }
    }
    Ok(())
}

struct MadeBy {
    id: String,
    task: Option<String>,
    /// By a tap, or in a rule for what happens by itself. What an agent wrote with the right of a rule
    /// nobody read, so it would go from one task to the agents of all others.
    owner_chose: bool,
    /// An entry says exactly what the action was given.
    its_words: bool,
}

/// The action through Orchard that made this news.
async fn action_of(
    tx: &mut SqliteConnection,
    (space, id): (&str, &str),
    one: &News,
    of_kind: Option<&OfEvent>,
    (versions, own): Since<'_>,
) -> Result<Option<MadeBy>> {
    let (column, is) = match (&one.entry, of_kind) {
        (Some(entry), _) if entry.edited => return Ok(None),
        (Some(entry), _) => ("entry", &*entry.id),
        (None, of) => match of.and_then(|of| whose(one, &of.event.when, versions, own)) {
            Some(action) => ("id", action),
            None => return Ok(None),
        },
    };
    let row = sqlx::query(&format!(
        "SELECT x.id, x.task, x.input, x.rule IS NULL OR x.by='rule' AS chose, e.text
        FROM artifact_actions x
        LEFT JOIN artifact_entries e ON e.space=x.space AND e.artifact=x.artifact AND e.id=x.entry
        WHERE x.space=? AND x.artifact=? AND x.{column}=?"
    ))
    .bind(space)
    .bind(id)
    .bind(is)
    .fetch_optional(tx)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let its_words = match &one.entry {
        None => true,
        Some(_) => gave(&values(row.try_get("input")?)?, row.try_get("text")?),
    };
    Ok(Some(MadeBy {
        id: row.try_get("id")?,
        task: row.try_get("task")?,
        owner_chose: row.try_get("chose")?,
        its_words,
    }))
}

pub(crate) async fn views(
    tx: &mut SqliteConnection,
    space: &str,
    id: Option<&str>,
) -> Result<Vec<ArtifactView>> {
    let rows = sqlx::query(&format!(
        "SELECT a.*, {}, (SELECT count(*) FROM visible_artifact_news n WHERE n.space=a.space
            AND n.artifact=a.id AND n.seq>a.seen AND n.action IS NULL) AS unseen,
            (SELECT count(*) FROM actions_for_owner o JOIN artifact_actions x ON x.space=o.space AND x.id=o.id
                WHERE o.space=a.space AND o.artifact=a.id AND NOT {}) AS asks, {HAS_YES}
        FROM artifacts a WHERE a.space=?1 AND (?2 IS NULL OR a.id=?2)
        ORDER BY a.changed_at DESC, a.id", flag_ends::evidence!(), crate::artifact_actions::asked_twice!()
    ))
    .bind(space)
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let mut links = artifact_links::by_artifact(tx, space, id).await?;
    let view = |row: &SqliteRow| {
        let id: String = row.try_get("id")?;
        let (gone, why) = match flag_ends::observation(row)? {
            flag_ends::Observation::Present => (false, None),
            flag_ends::Observation::Gone => (true, row.try_get("why")?),
            flag_ends::Observation::AwaitingLook => {
                (false, Some("Waiting for a new reading.".into()))
            }
            flag_ends::Observation::Unknown(why) => (false, why.map(str::to_owned)),
        };
        let contains = contained::of(row)?.map(|all| match gone || why.is_some() {
            true => all.into_iter().map(Contained::unread).collect(),
            false => all,
        });
        let mut view = ArtifactView {
            access_denied: row.try_get("access_denied")?,
            source_at: row.try_get("source_at")?,
            contains,
            links: links.remove(&id).unwrap_or_default(),
            id,
            kind: row.try_get("kind")?,
            theirs: row.try_get("theirs")?,
            title: row.try_get("title")?,
            link: row.try_get("link")?,
            acts_as: row.try_get("acts_as")?,
            reading: row.try_get("reading")?,
            version: row.try_get("version")?,
            held_at_source: row.try_get::<Option<&str>, _>("hold")? == Some("yes"),
            fields: values(row.try_get("fields")?)?,
            more: row.try_get("more")?,
            data: row.try_get("data")?,
            details: row.try_get("details")?,
            digest: row.try_get("digest")?,
            changed_at: row.try_get("changed_at")?,
            read_at: row.try_get("read_at")?,
            asked_at: row.try_get("asked_at")?,
            not_before: row.try_get("not_before")?,
            gone,
            why,
            why_since: row.try_get("why_since")?,
            began_again: row.try_get("began_again")?,
            unseen: row.try_get("unseen")?,
            asks: row.try_get("asks")?,
            draft: kept_of(row)?,
            place: place_of(row)?,
        };
        if view.access_denied {
            view.title = "Access denied".into();
            view.why.get_or_insert_with(|| "Access denied.".into());
            view.link = None;
            view.acts_as = None;
            view.version.clear();
            view.fields.clear();
            view.more = false;
            view.data = "{}".into();
            view.details = None;
            view.contains = None;
            view.unseen = 0;
        }
        Ok(view)
    };
    rows.iter().map(view).collect()
}

/// A move suspends every automatic action, including ones identical in both places.
/// A type that has never reported a place has no move to confirm.
pub fn place_rest(at: &Where) -> Option<&'static str> {
    at.before.as_ref()?;
    Some(if at.place.is_some() {
        "Confirm where it is first."
    } else {
        "Rules wait until the place is back."
    })
}

pub(crate) async fn place_rest_in(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Option<&'static str>> {
    Ok(place_rest(&place_in(tx, space, artifact).await?))
}

pub(crate) async fn place_in(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<Where> {
    let row = sqlx::query("SELECT place, place_before FROM artifacts WHERE space=? AND id=?")
        .bind(space)
        .bind(artifact)
        .fetch_one(tx)
        .await?;
    place_of(&row)
}

pub(crate) fn place_of(row: &SqliteRow) -> Result<Where> {
    Ok(Where {
        place: row.try_get("place")?,
        before: row.try_get("place_before")?,
    })
}

/// `?1` is the space. What selects them comes after it.
pub(crate) const NEWS_ROWS: &str =
    "SELECT n.seq, n.artifact, n.event, n.says, n.reading, n.version,
    n.at AS came, n.closed, n.was, n.is_now, n.entry AS id, n.sort, n.text, n.about, n.by_id,
    n.by_name, n.written_at AS at, n.link, n.place, n.reply_to, n.recipient, n.edited,
    EXISTS (SELECT 1 FROM artifact_actions x WHERE x.space=n.space AND x.artifact=n.artifact
        AND x.entry=n.entry) AS ours,
    n.action, o.words AS action_words, o.by AS action_by, o.task AS action_task,
    o.input AS action_input, n.request, iif(n.request IS NULL,NULL,n.link) AS request_link
    FROM visible_artifact_news n LEFT JOIN artifact_actions o ON o.space=n.space AND o.id=n.action
    WHERE n.space=?1 AND";

pub(crate) fn news(row: &SqliteRow) -> Result<ArtifactNewsView> {
    let value = |name: &str| {
        let text: Option<&str> = row.try_get(name)?;
        text.map(|text| value_of(from_json(text)?)).transpose()
    };
    Ok(ArtifactNewsView {
        id: row.try_get("seq")?,
        artifact: row.try_get("artifact")?,
        event: row.try_get("event")?,
        says: row.try_get("says")?,
        reading: row.try_get("reading")?,
        version: row.try_get("version")?,
        at: row.try_get("came")?,
        closed: row.try_get("closed")?,
        was: value("was")?,
        is: value("is_now")?,
        entry: row
            .try_get::<Option<&str>, _>("id")?
            .map(|_| entry(row))
            .transpose()?,
        action: (row.try_get::<Option<String>, _>("action")?)
            .map(|id| own_action(id, row))
            .transpose()?,
        request: (row.try_get::<Option<&str>, _>("request")?)
            .map(|text| Ok::<_, sqlx::Error>((from_json(text)?, row.try_get("request_link")?)))
            .transpose()?,
    })
}

fn own_action(id: String, row: &SqliteRow) -> Result<OwnAction> {
    let words: ActionWords = from_json(row.try_get("action_words")?)?;
    Ok(OwnAction {
        id,
        title: words.title,
        by: ActionBy::named(row.try_get("action_by")?)?,
        task: row.try_get("action_task")?,
        input: values(row.try_get("action_input")?)?,
    })
}

fn entry(row: &SqliteRow) -> Result<EntryView> {
    Ok(EntryView {
        id: row.try_get("id")?,
        sort: row.try_get("sort")?,
        text: row.try_get("text")?,
        about: row.try_get("about")?,
        by_id: row.try_get("by_id")?,
        recipient: row.try_get("recipient")?,
        by: row.try_get("by_name")?,
        at: row.try_get("at")?,
        link: row.try_get("link")?,
        place: row.try_get("place")?,
        reply_to: row.try_get("reply_to")?,
        edited: row.try_get("edited")?,
        ours: row.try_get("ours")?,
    })
}

pub(crate) fn to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::YesNo(yes) => (*yes).into(),
        Value::Number(n) => (*n).into(),
        Value::Text(text) => text.as_str().into(),
    }
}

fn value_json(value: &Value) -> String {
    json(&to_json(value))
}

pub(crate) fn values_json(all: &Values) -> String {
    let all: BTreeMap<_, _> = all.iter().map(|(name, v)| (name, to_json(v))).collect();
    json(&all)
}

pub(crate) fn value_of(value: serde_json::Value) -> Result<Value> {
    let other = || sqlx::Error::Decode("a field holds no value of an artifact".into());
    Ok(match value {
        serde_json::Value::Bool(yes) => Value::YesNo(yes),
        serde_json::Value::Number(n) => Value::Number(n.as_f64().ok_or_else(other)?),
        serde_json::Value::String(text) => Value::Text(text),
        _ => return Err(other()),
    })
}

pub(crate) fn values(text: &str) -> Result<Values> {
    let all: BTreeMap<String, serde_json::Value> = from_json(text)?;
    all.into_iter()
        .map(|(name, value)| Ok((name, value_of(value)?)))
        .collect()
}
