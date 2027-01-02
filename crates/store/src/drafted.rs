//! What is or was a draft, and the owner's yes to what is there after that. See
//! [`orchard_core::artifact::Drafted`].

use orchard_core::artifact::{DraftKept, Drafted, Value, Values, Who, is_pull_request};
use sha2::{Digest, Sha256};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};
use std::collections::BTreeSet;

use crate::{
    OfKind, RulesFor, Store,
    action_rules::{rules_for, what_rule_covers},
    artifact_actions::{count_anew, only_archived},
    artifacts::values,
    commands::{Refusal, Tap, Tapped, Touches},
    values::json,
};

/// With this in a query, `a` is an artifact, and this says whether Orchard itself put a later commit
/// there than the one that was read last, or is at it. Two pull requests can have the same commit, and what
/// went onto that of one change says nothing about one that is known to be of others, because Orchard sent it
/// for them or the owner has it at their steps. Addresses do not tell them apart, because one can be missing or
/// from before the repository got another name.
macro_rules! overtaken {
    () => {
        "EXISTS (SELECT 1 FROM sendings s JOIN sendings n ON n.space=s.space AND n.rowid>s.rowid
            AND (n.host, n.repository, n.onto)=(s.host, s.repository, coalesce(s.number, s.onto))
            AND n.commit_id<>s.commit_id AND (n.state='sending' OR n.branch_there<>'no')
            WHERE s.space=a.space AND s.commit_id=a.version
            AND (EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space=a.space AND c.artifact=a.id
                    AND c.line=s.line)
                OR EXISTS (SELECT 1 FROM linked_changes c WHERE c.space=a.space AND c.artifact=a.id
                    AND c.line=s.line)
                OR NOT EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space=a.space AND c.artifact=a.id)
                    AND NOT EXISTS (SELECT 1 FROM linked_changes c WHERE c.space=a.space AND c.artifact=a.id)) AND n.rowid>coalesce((SELECT max(k.rowid)
                FROM artifacts t JOIN sendings k ON k.space=t.space AND k.id=t.newest_sent
                WHERE t.space=a.space AND t.version=a.version
                    AND (t.id=a.id OR lower(t.link)=lower(a.link))), 0))"
    };
}

/// The rule numbers are immutable within their project. Keep the live ones and a count or the last
/// number issued, so adding and then withdrawing a rule cannot bring an old yes back.
/// Include the changes at a shared task. Inserting at an occupied index leaves a
/// single-change task's previous terms byte for byte as they were.
/// Only the owner changes the terms. A pending link may still hold an action at send time.
macro_rules! terms {
    ($actions:literal) => { terms!($actions, "") };
    ($actions:literal, $change:literal) => {
        concat!("(WITH linked AS MATERIALIZED (
            SELECT t.id, t.project FROM artifact_links l
            JOIN tasks t ON t.space=l.space AND t.id=l.task
            WHERE l.space=a.space AND l.artifact=a.id AND l.ended IS NULL AND l.confirmed ", $change, "
        ), changes AS (
            SELECT DISTINCT c.line FROM changes_of_artifacts c JOIN linked t ON t.id=c.task
            WHERE c.space=a.space AND c.artifact=a.id
                AND EXISTS (SELECT 1 FROM lines o WHERE o.space=c.space AND o.task=c.task AND o.id<>c.line)
        ), rules AS (
            SELECT r.project, r.number, r.ended_at FROM action_rules r
            WHERE r.space=a.space AND r.kind=a.kind AND r.binds IS NULL
            AND (r.artifact IS NULL OR r.artifact=a.id)
            AND EXISTS (SELECT 1 FROM linked l WHERE r.project=l.project
                AND (r.task IS NULL OR r.task=l.id))
        ), personal AS (
            SELECT n.number, n.ended_at FROM needs_person n
            WHERE n.space=a.space AND n.artifact IS NULL AND n.action IN (SELECT value FROM json_each(", $actions, "))
            AND (n.project IS NULL
                OR n.initiative IS NULL AND n.project IN (SELECT project FROM linked)
                OR n.initiative IN (SELECT initiative FROM members
                    WHERE space=a.space AND task IN (SELECT id FROM linked)))
        )
        SELECT json_insert(json_insert(json_array(
            (SELECT json_group_array(json_array(project,number) ORDER BY project,number)
                FROM rules WHERE ended_at IS NULL),
            (SELECT count(*) FROM rules),
            (SELECT json_group_array(number ORDER BY number) FROM personal WHERE ended_at IS NULL),
            (SELECT max(number) FROM personal),
            (SELECT json_array(number,digest) FROM kind_yes WHERE space=a.space AND kind=a.kind AND ended_at IS NULL),
            (SELECT number FROM kind_overrides WHERE space=a.space AND kind=a.kind AND ended_at IS NULL),
            (SELECT max(number) FROM kind_overrides WHERE space=a.space AND kind=a.kind)),
            CASE WHEN EXISTS (SELECT 1 FROM changes) THEN '$[#]' ELSE '$[0]' END,
            (SELECT json_group_array(line ORDER BY line) FROM changes)),
            CASE WHEN EXISTS(SELECT 1 FROM task_limits WHERE space=a.space AND task IN (SELECT id FROM linked)) THEN '$[#]' ELSE '$[0]' END,
            (SELECT json_group_array(json_array(task,revision) ORDER BY task) FROM task_limits
                WHERE space=a.space AND task IN (SELECT id FROM linked))))")
    };
}

/// A yes from before Orchard kept the terms has only titles and must be given again.
macro_rules! given {
    () => {
        concat!("EXISTS (SELECT 1 FROM draft_yeses y WHERE y.space=a.space AND y.artifact=a.id
            AND y.version=a.version AND y.again=a.drafted_again AND y.by='owner' AND y.ended IS NULL
            AND y.names->'terms'=", terms!("y.names->'actions'"), ")")
    };
}
pub(crate) const GIVEN: &str = given!();

/// The columns `draft_given`, and `draft_yes` for whether it counts for what is there.
pub(crate) const HAS_YES: &str = concat!(
    given!(),
    " AS draft_given, (",
    given!(),
    " AND NOT ",
    overtaken!(),
    ") AS draft_yes"
);

/// What Orchard keeps about one, from a row with these columns of `artifacts` and with [`HAS_YES`].
pub(crate) fn kept_of(row: &SqliteRow) -> Result<DraftKept> {
    let link: Option<String> = row.try_get("link")?;
    Ok(DraftKept {
        was: row.try_get("was_draft")?,
        yes: row.try_get("draft_yes")?,
        given: row.try_get("draft_given")?,
        again: row.try_get("drafted_again")?,
        pull_request: link.is_some_and(|link| is_pull_request(&link)),
    })
}

/// What the owner says yes to.
#[derive(Clone, Copy, Debug)]
pub struct DraftYes<'a> {
    pub artifact: &'a str,
    /// What was on screen.
    pub version: &'a str,
    /// The reading on which this was tapped. Older pages omit it.
    pub reading: i64,
    /// [`DraftKept::again`] on screen.
    pub again: i64,
    /// What the owner read that happens there from then on without asking them.
    pub names: &'a [String],
    /// The tasks whose rules they read.
    pub tasks: &'a [String],
    pub kind: &'a OfKind,
    /// When the place is uncertain, the artifact types at all the places the owner read.
    pub places: &'a [OfKind],
}

/// Resolve the same rules as the card, including what a fixed input makes an action do.
async fn actions(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    places: &[OfKind],
) -> Result<String> {
    let name: String = sqlx::query_scalar("SELECT kind FROM artifacts WHERE space=? AND id=?")
        .bind(space)
        .bind(artifact)
        .fetch_one(&mut *tx)
        .await?;
    let tasks: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT task FROM artifact_links
        WHERE space=? AND artifact=? AND confirmed AND ended IS NULL",
    )
    .bind(space)
    .bind(artifact)
    .fetch_all(&mut *tx)
    .await?;
    let mut names = BTreeSet::new();
    for task in tasks {
        let at = RulesFor::Task(&task, Some(artifact));
        let whose = [Who::ByItself, Who::Lead, Who::Worker];
        for place in places {
            let kind = (name.as_str(), place);
            for rule in rules_for(tx, space, at, kind, &whose).await? {
                for action in what_rule_covers(kind, &rule) {
                    // These names select needs_person settings. Task-only limits are
                    // bound separately by their revision, even on a restore.
                    if orchard_core::needs_person::Action::ALL.contains(&action) {
                        names.insert(action.name());
                    }
                }
            }
        }
    }
    Ok(json(&names))
}

pub(crate) async fn current_terms(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    places: &[OfKind],
) -> Result<String> {
    let actions = actions(tx, space, artifact, places).await?;
    let terms: String = sqlx::query_scalar(concat!(
        "SELECT ",
        terms!("?3"),
        " FROM artifacts a WHERE a.space=?1 AND a.id=?2"
    ))
    .bind(space)
    .bind(artifact)
    .bind(actions)
    .fetch_one(tx)
    .await?;
    Ok(mark(&terms))
}

impl Store {
    /// Whether adding or confirming this task, or taking it away, changes what the owner agreed to.
    pub async fn link_ends_yes(
        &self,
        space: &str,
        artifact: &str,
        task: &str,
        add: bool,
    ) -> Result<bool> {
        sqlx::query_scalar(concat!(
            "SELECT EXISTS (SELECT 1 FROM artifacts a JOIN draft_yeses y ON y.space=a.space AND y.artifact=a.id
            WHERE a.space=?1 AND a.id=?2 AND y.ended IS NULL AND ", given!(),
            " AND y.names->'terms'<>", terms!("y.names->'actions'", "AND t.id<>?3
            UNION ALL SELECT id,project FROM tasks WHERE space=?1 AND id=?3 AND ?4"), ")"
        )).bind(space).bind(artifact).bind(task).bind(add).fetch_one(&self.0).await
    }

    /// The last yes for this reading had only titles.
    pub async fn draft_before_update(&self, space: &str, artifact: &str) -> Result<bool> {
        let earlier = sqlx::query_scalar(
            "SELECT json_type(y.names)='array' AND (y.ended IS NULL OR y.ended='terms')
            FROM draft_yeses y JOIN artifacts a ON a.space=y.space AND a.id=y.artifact
            WHERE y.space=? AND y.artifact=? AND y.version=a.version AND y.again=a.drafted_again
            ORDER BY y.number DESC LIMIT 1",
        )
        .bind(space)
        .bind(artifact)
        .fetch_optional(&self.0)
        .await?;
        Ok(earlier.unwrap_or(false))
    }

    /// Part of what stands for each action on the after-draft page.
    pub async fn draft_terms(
        &self,
        space: &str,
        artifact: &str,
        places: &[OfKind],
    ) -> Result<String> {
        let mut tx = self.0.begin().await?;
        current_terms(&mut tx, space, artifact, places).await
    }

    /// It was a draft, and somebody else than the owner ended that, or it is another version since. The
    /// owner lets their rules act at exactly this one.
    pub async fn say_yes_after_draft(
        &self,
        tap: Tap<'_>,
        yes: DraftYes<'_>,
        now: i64,
    ) -> Result<Tapped<()>> {
        let what = json(&("yes after a draft", yes.artifact, yes.version, yes.again));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let found = sqlx::query(&format!(
            "SELECT kind, version, fields, gone=0 AND why IS NULL AND read_at IS NOT NULL AS readable,
                link, was_draft, drafted_again, reading, merge_after, {HAS_YES}
            FROM artifacts a WHERE space=? AND id=?"
        ))
        .bind(tap.space)
        .bind(yes.artifact)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = found else {
            return Ok(Refusal::Missing.into());
        };
        if only_archived(&mut *tx, tap.space, yes.artifact).await? {
            return Ok(Refusal::ProjectArchived.into());
        }
        let (version, readable): (String, bool) =
            (row.try_get("version")?, row.try_get("readable")?);
        let kept = kept_of(&row)?;
        let fields = values(row.try_get("fields")?)?;
        let is = Drafted::of(yes.kind.draft.as_ref(), &fields, kept);
        let overtaken = is_overtaken(&mut tx, tap.space, yes.artifact).await?;
        let on_screen = (&*version, kept.again) == (yes.version, yes.again);
        let read = names_all(&mut tx, tap.space, yes.artifact, yes.tasks).await?;
        let current = row.try_get::<i64, _>("merge_after")?..=row.try_get::<i64, _>("reading")?;
        if !current.contains(&yes.reading)
            || !readable
            || overtaken
            || !on_screen
            || !read
            || is != Drafted::Unapproved
            || !orchard_core::merging::confirmed::can_ask_about_rules(row.try_get("kind")?, &fields)
            || !can_name_actions(&mut tx, tap.space, yes.artifact, yes.kind).await?
        {
            return Ok(Refusal::Outdated.into());
        }
        keep_yes(&mut tx, tap, yes, None, now).await?;
        count_anew(&mut tx, tap.space, yes.artifact).await?;
        tap.record(&mut tx, &what, yes.artifact, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// Orchard lost the answer when it opened this one, and somebody gave it another target since. So it
    /// is not what was sent, but it is the same draft.
    pub async fn found_elsewhere(&self, space: &str, sending: &str, number: i64) -> Result<()> {
        let mut tx = self.write().await?;
        let link: Option<String> = sqlx::query_scalar(
            "SELECT 'https://' || s.host || '/' || s.repository || '/pull/' || ?1 FROM sendings s
            JOIN drafts_sent d ON d.space=s.space AND d.id=s.id WHERE s.space=?2 AND s.id=?3",
        )
        .bind(number)
        .bind(space)
        .bind(sending)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(link) = link else { return Ok(()) };
        sqlx::query("INSERT OR IGNORE INTO drafts_known(space,mark) VALUES (?,?)")
            .bind(space)
            .bind(mark_of_link(&link))
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE artifacts SET was_draft=1 WHERE space=? AND was_draft=0 AND lower(link)=lower(?)",
        )
        .bind(space)
        .bind(&link)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }
}

/// Undoing a link change, even before the next reading, must not restore a yes.
pub(crate) async fn end_changed_terms(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<()> {
    sqlx::query(concat!(
        "UPDATE draft_yeses AS y SET ended='terms'
        WHERE y.space=?1 AND y.artifact=?2 AND y.ended IS NULL
        AND EXISTS (SELECT 1 FROM artifacts a WHERE a.space=?1 AND a.id=?2
            AND y.names->'terms' IS NOT ",
        terms!("y.names->'actions'"),
        ")"
    ))
    .bind(space)
    .bind(artifact)
    .execute(tx)
    .await?;
    Ok(())
}

/// As the last reading says it.
pub(crate) async fn drafted(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    kind: &OfKind,
) -> Result<Drafted> {
    let row = sqlx::query(&format!(
        "SELECT iif(gone=0 AND why IS NULL, fields, '{{}}') AS fields, link, was_draft,
            drafted_again, {HAS_YES}
        FROM artifacts a WHERE space=? AND id=?"
    ))
    .bind(space)
    .bind(artifact)
    .fetch_one(tx)
    .await?;
    let fields = values(row.try_get("fields")?)?;
    Ok(Drafted::of(kind.draft.as_ref(), &fields, kept_of(&row)?))
}

/// What the owner sees is not what is there any more, although nobody read that yet.
pub(crate) async fn is_overtaken(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
) -> Result<bool> {
    sqlx::query_scalar(concat!(
        "SELECT ",
        overtaken!(),
        " FROM artifacts a WHERE space=? AND id=?"
    ))
    .bind(space)
    .bind(artifact)
    .fetch_one(tx)
    .await
}

/// The files and settings that named the actions must still be the agreed ones.
pub(crate) async fn can_name_actions(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    kind: &OfKind,
) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM artifacts a JOIN kind_yes y USING(space,kind)
        WHERE a.space=? AND a.id=? AND y.ended_at IS NULL AND y.digest=? AND a.digest=y.digest
        AND a.read_at IS NOT NULL AND a.why IS NULL AND a.gone=0
        AND coalesce((SELECT number FROM kind_overrides WHERE space=a.space AND kind=a.kind AND ended_at IS NULL),0)=?)")
        .bind(space).bind(artifact).bind(&kind.digest).bind(kind.over).fetch_one(tx).await
}

/// Whether no other task has it by now, because nobody told the owner what the rules of that one do.
pub(crate) async fn names_all(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    tasks: &[String],
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM artifact_links WHERE space=? AND artifact=? AND ended IS NULL
            AND confirmed=1 AND task NOT IN (SELECT value FROM json_each(?)))",
    )
    .bind(space)
    .bind(artifact)
    .bind(json(&tasks))
    .fetch_one(tx)
    .await
}

/// Whether the owner's tap that ends this draft is at work. It is for the commit on screen, so Orchard adds
/// none by itself meanwhile. `artifact` is what Orchard linked and `parent` the commit below the new one,
/// because the address can be another one since, or another artifact type writes it in its own way.
pub(crate) async fn is_ending(
    tx: &mut SqliteConnection,
    space: &str,
    (host, repository, number): (&str, &str, i64),
    (artifact, parent): (Option<&str>, &str),
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM draft_yeses y
            JOIN artifact_actions x ON x.space=y.space AND x.id=y.action
            JOIN artifacts a ON a.space=y.space AND a.id=y.artifact
            WHERE y.space=?1 AND (x.state='running' OR EXISTS (SELECT 1 FROM action_requests r
                WHERE r.space=x.space AND r.action=x.id AND r.replaced=0
                    AND r.state IN ('sending','asked','running','no_answer')))
            AND (a.id=?5 OR y.version=?6 OR lower(a.link)=lower('https://'||?2||'/'||?3||'/pull/'||?4)))",
    )
    .bind(space)
    .bind(host)
    .bind(repository)
    .bind(number)
    .bind(artifact)
    .bind(parent)
    .fetch_one(tx)
    .await
}

/// Only for a tap of the owner. `action` is the one that ends the draft, if that is the yes.
pub(crate) async fn keep_yes(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    yes: DraftYes<'_>,
    action: Option<&str>,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE draft_yeses SET ended='renewed' WHERE space=? AND artifact=? AND ended IS NULL",
    )
    .bind(tap.space)
    .bind(yes.artifact)
    .execute(&mut *tx)
    .await?;
    let places = if yes.places.is_empty() {
        std::slice::from_ref(yes.kind)
    } else {
        yes.places
    };
    let actions = actions(tx, tap.space, yes.artifact, places).await?;
    sqlx::query(concat!(
        "INSERT INTO draft_yeses(space,artifact,version,again,by,who,names,action,at)
        SELECT ?1,?2,?3,?4,'owner',?5,json_object('read',json(?6),'actions',json(?9),'terms',json(",
        terms!("?9"),
        ")),?7,?8 FROM artifacts a WHERE a.space=?1 AND a.id=?2"
    ))
    .bind(tap.space)
    .bind(yes.artifact)
    .bind(yes.version)
    .bind(yes.again)
    .bind(tap.owner)
    .bind(json(&yes.names))
    .bind(action)
    .bind(now)
    .bind(actions)
    .execute(tx)
    .await?;
    Ok(())
}

/// One reading, for what it says about a draft.
pub(crate) struct ReadAs<'a> {
    pub kind: &'a OfKind,
    /// The name of the artifact type, and the ID that it gave this one.
    pub theirs: (&'a str, &'a str),
    pub before: &'a Values,
    pub now: &'a Values,
    /// As it was read before, and now.
    pub versions: (&'a str, &'a str),
    pub links: (Option<&'a str>, Option<&'a str>),
    /// Nobody read it before.
    pub first: bool,
}

/// With this in a query, `?1` is the space and `?6` the address of something that nobody read before.
/// While nobody knows whether a draft was opened, it can be each one there that no sending has.
const CAN_BE_ONE: &str =
    "EXISTS (SELECT 1 FROM sendings s JOIN drafts_sent d ON d.space=s.space AND d.id=s.id
    WHERE s.space=?1 AND s.number IS NULL AND s.onto IS NULL
        AND (s.request_there='maybe' OR s.state='sending' AND s.asked=1)
        AND instr(lower(?6), lower('https://' || s.host || '/' || s.repository || '/pull/'))=1)
    AND NOT EXISTS (SELECT 1 FROM sendings k WHERE k.space=?1 AND k.number IS NOT NULL
        AND lower('https://' || k.host || '/' || k.repository || '/pull/' || k.number)=lower(?6))";

/// Remembers for good that this is or was a draft, and how often it was made one again. That is a second
/// line only: what Orchard knows can be too little, so an artifact type says all of it each time. If it is one again,
/// an earlier yes ends.
pub(crate) async fn keep_drafted(
    tx: &mut SqliteConnection,
    (space, id): (&str, &str),
    read: ReadAs<'_>,
) -> Result<()> {
    let ((_, version), (_, link)) = (read.versions, read.links);
    let draft = read.kind.draft.as_ref();
    let yes_no = |values: &Values, field: Option<&String>| match values.get(field?) {
        Some(Value::YesNo(is)) => Some(*is),
        _ => None,
    };
    let is = |values| yes_no(values, draft.map(|of| &of.field));
    let (before, now) = (is(read.before), is(read.now));
    let ever = yes_no(read.now, draft.map(|of| &of.ever)) == Some(true);
    let again = draft.and_then(|of| of.times_again(read.now)).unwrap_or(0);
    sqlx::query(
        "UPDATE artifacts SET drafted_again=?1 WHERE space=?2 AND id=?3 AND drafted_again<?1",
    )
    .bind(again)
    .bind(space)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    // Orchard can lose the answer of the place, and the repository can get another name before this is
    // linked. So the commit counts too, but only here: a deployment can have the same one.
    let commit = Some(version).filter(|one| read.kind.draft.is_some() && !one.is_empty());
    let (kind, theirs) = read.theirs;
    let mut marks = vec![mark_of_id(kind, theirs)];
    marks.extend(link.map(mark_of_link));
    marks.extend(commit.map(mark_of_commit));
    sqlx::query(&format!(
        "UPDATE artifacts SET was_draft=1 WHERE space=?1 AND id=?2 AND was_draft=0 AND (?3
            OR ?6 IS NOT NULL AND {CAN_BE_ONE}
            OR EXISTS (SELECT 1 FROM drafts_sent d WHERE d.space=?1 AND d.commit_id=?4)
            OR EXISTS (SELECT 1 FROM drafts_known f WHERE f.space=?1
                AND f.mark IN (SELECT value FROM json_each(?5))))"
    ))
    .bind(space)
    .bind(id)
    .bind(before == Some(true) || now == Some(true) || ever || again > 0)
    .bind(commit)
    .bind(json(&marks))
    .bind(link.filter(|_| read.first && read.kind.draft.is_some()))
    .execute(&mut *tx)
    .await?;
    if before == Some(false) && now == Some(true) {
        sqlx::query(
            "UPDATE draft_yeses SET ended='a_draft_again' WHERE space=? AND artifact=? AND ended IS NULL",
        )
        .bind(space)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    end_yeses(tx, (space, id), &read).await
}

/// Another commit is there than the one that the owner said yes to, so that is over, also if the same one comes
/// back. It is over under each artifact type that has this pull request, because another one may never look while it is
/// there. Each look counts, because a commit that was taken out can come once more, and
/// nothing looks new then.
///
/// Another artifact type can mean something else by its version. So it has to be one that Orchard sent after the commit of the
/// yes, or this artifact type had that commit until now.
async fn end_yeses(
    tx: &mut SqliteConnection,
    (space, id): (&str, &str),
    read: &ReadAs<'_>,
) -> Result<()> {
    let before = read.links.0.filter(|link| is_pull_request(link));
    sqlx::query(
        "UPDATE artifacts SET addresses=json_insert(addresses,'$[#]',lower(?3))
        WHERE space=?1 AND id=?2 AND lower(?3)<>coalesce(lower(link),'')
            AND lower(?3) NOT IN (SELECT value FROM json_each(addresses))",
    )
    .bind(space)
    .bind(id)
    .bind(before)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "WITH here(address) AS (SELECT lower(link) FROM artifacts WHERE space=?1 AND id=?2 AND link IS NOT NULL
            UNION SELECT e.value FROM artifacts a, json_each(a.addresses) e WHERE a.space=?1 AND a.id=?2)
        UPDATE draft_yeses AS y SET ended='changed' WHERE y.space=?1 AND y.ended IS NULL AND y.version<>?4
            AND (y.artifact=?2
            OR y.artifact IN (SELECT b.id FROM artifacts b WHERE b.space=?1 AND (lower(b.link) IN here
                    OR EXISTS (SELECT 1 FROM json_each(b.addresses) e WHERE e.value IN here)))
                AND (y.version=?3 OR EXISTS (SELECT 1 FROM sendings n WHERE n.space=?1 AND n.commit_id=?4
                    AND n.rowid>coalesce((SELECT max(s.rowid) FROM sendings s
                        WHERE s.space=?1 AND s.commit_id=y.version), 0)))
            OR y.version IN (SELECT s.commit_id FROM sendings n JOIN sendings s ON s.space=n.space
                AND n.rowid>s.rowid
                AND (n.host, n.repository, n.onto)=(s.host, s.repository, coalesce(s.number, s.onto))
                WHERE n.space=?1 AND n.commit_id=?4
                    AND lower('https://'||n.host||'/'||n.repository||'/pull/'||n.onto) IN here))",
    )
    .bind(space)
    .bind(id)
    .bind(read.versions.0)
    .bind(read.versions.1)
    .execute(tx)
    .await?;
    Ok(())
}

/// The project is deleted, and with it what says that these were drafts. Whoever adds one of them again
/// begins there as after any draft.
pub(crate) async fn forget_drafts(
    tx: &mut SqliteConnection,
    space: &str,
    tasks: &str,
    artifacts: &str,
) -> Result<()> {
    let known: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT kind, theirs, link FROM artifacts WHERE space=? AND was_draft=1
            AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(space)
    .bind(artifacts)
    .fetch_all(&mut *tx)
    .await?;
    let sent: Vec<(Option<String>, String)> = sqlx::query_as(
        "SELECT link, commit_id FROM drafts_sent WHERE space=? AND task IN (SELECT value FROM json_each(?))",
    )
    .bind(space)
    .bind(tasks)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for (kind, theirs, link) in &known {
        all.push(mark_of_id(kind, theirs));
        all.extend(link.as_deref().map(mark_of_link));
    }
    for (link, commit) in &sent {
        all.push(mark_of_commit(commit));
        all.extend(link.as_deref().map(mark_of_link));
    }
    sqlx::query("INSERT OR IGNORE INTO drafts_known(space,mark) SELECT ?, value FROM json_each(?)")
        .bind(space)
        .bind(json(&all))
        .execute(tx)
        .await?;
    Ok(())
}

pub(crate) fn mark_of_id(kind: &str, theirs: &str) -> String {
    mark(&format!("id\n{kind}\n{theirs}"))
}

pub(crate) fn mark_of_link(link: &str) -> String {
    mark(&format!("link\n{}", link.to_lowercase()))
}

fn mark_of_commit(commit: &str) -> String {
    mark(&format!("commit\n{commit}"))
}

pub(crate) fn mark(of: &str) -> String {
    let hash = Sha256::digest(of);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}
