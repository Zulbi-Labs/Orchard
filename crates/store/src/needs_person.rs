//! What the owner keeps for a person, for the space, a project or an initiative. The rule and the words
//! are in [`orchard_core::needs_person`], and decision 021 says why. **Whatever Orchard does without a
//! tap asks [`held`]**, in the transaction that writes it down and once more before its program starts.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    Budget, Disposition, Pace, RoutePolicy, Trigger,
    needs_person::{Action, Level, says, strictest},
    rollout::percent,
};
use sqlx::{Error, Result, SqliteConnection};

use crate::{
    Store, ToContinue, ToGoOn, ToStart,
    artifact_links::{self, stays_with_owner},
    beforehand::{self, note_rests, set_rested, take_back},
    board::tick,
    commands::{Refusal, Tap, Tapped, Touches},
    interrupts, leads, limits,
    projects::stored_policy,
    rollouts::{WaitingFlag, pause_these, waiting},
    values::{from_json, json},
    workers::Worker,
};

/// Where the owner says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedsAt<'a> {
    Space,
    Project(&'a str),
    Initiative(&'a str),
}

/// What keeps something for a person now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsPerson {
    pub action: Action,
    pub level: Level,
    /// The project or the initiative.
    pub id: Option<String>,
    pub name: String,
    pub number: i64,
    /// When the owner said it, on the one clock.
    pub at: i64,
    pub by: String,
}

impl NeedsPerson {
    /// One sentence for the owner.
    pub fn says(&self) -> String {
        says(self.action, self.level, &self.name)
    }
}

/// How one action stands at one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsView {
    pub action: Action,
    /// What was said at this very place.
    pub here: Option<NeedsPerson>,
    /// What a wider place says already. This one cannot give it back.
    pub above: Option<NeedsPerson>,
}

/// What would go on without a tap once a setting ends, because it waited only for that. It is here too if
/// something else is in its way now that passes by itself, such as a limit or a flag that nobody can read.
/// Whatever else waited is with the owner already and stays there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GoesOnThen {
    pub starts: Vec<ToStart>,
    pub continues: Vec<ToContinue>,
    /// After a usage limit, as the owner chose it for the account.
    pub limited: Vec<ToGoOn>,
    pub flags: Vec<WaitingFlag>,
    /// Named for information only. Ending the setting changes these tasks' limits.
    pub asks_again: BTreeSet<String>,
}

/// One of [`GoesOnThen`], as it was on screen: a phase with the yes or the run that it is about, or a
/// rollout with its next step.
pub type ThenShown = (String, String);

/// What something is about, so that the settings of its places count.
#[derive(Clone, Copy, Debug)]
pub(crate) enum About<'a> {
    Phase(&'a str),
    Task(&'a str),
    Project(&'a str),
    /// What the owner agrees to. An unconfirmed link can block an action,
    /// but removing it must never broaden what was on the approval card.
    Terms {
        artifact: &'a str,
        task: &'a str,
    },
    /// Done for this task. It also changes what every other task sees that has the artifact, so theirs
    /// count too.
    Artifact {
        artifact: &'a str,
        task: &'a str,
    },
}

/// The settings that keep `action` for a person, the widest first.
async fn holders(
    tx: &mut SqliteConnection,
    space: &str,
    action: Action,
    about: About<'_>,
) -> Result<Vec<NeedsPerson>> {
    let (tasks, project, id, also) = match about {
        About::Phase(id) => (
            "SELECT task FROM phase_owners WHERE space=?1 AND phase=?3",
            "SELECT project FROM phases WHERE space=?1 AND id=?3",
            id,
            "",
        ),
        About::Task(id) => ("SELECT ?3", "NULL", id, ""),
        About::Project(id) => ("NULL", "SELECT ?3", id, ""),
        About::Terms { artifact, task } => (
            "SELECT ?4 UNION SELECT task FROM artifact_links
                WHERE space=?1 AND artifact=?3 AND ended IS NULL AND confirmed",
            "NULL",
            artifact,
            task,
        ),
        About::Artifact { artifact, task } => (
            "SELECT ?4 UNION SELECT task FROM artifact_links
                WHERE space=?1 AND artifact=?3 AND ended IS NULL",
            "NULL",
            artifact,
            task,
        ),
    };
    let sql = format!(
        "SELECT n.number, n.project, n.initiative, coalesce(i.name, j.name, ''), n.at, n.by
        FROM needs_person n
        LEFT JOIN projects j ON j.space=n.space AND j.id=n.project
        LEFT JOIN initiatives i ON i.space=n.space AND i.id=n.initiative
        WHERE n.space=?1 AND n.action=?2 AND n.ended_at IS NULL AND n.artifact IS NULL AND (n.project IS NULL
            OR n.initiative IS NULL AND (n.project IN ({project})
                OR n.project IN (SELECT project FROM tasks WHERE space=?1 AND id IN ({tasks})))
            OR n.initiative IN (SELECT initiative FROM members
                WHERE space=?1 AND task IN ({tasks})))"
    );
    let rows = sqlx::query_as::<_, Row>(&sql)
        .bind(space)
        .bind(action.name())
        .bind(id)
        .bind(also)
        .fetch_all(&mut *tx)
        .await?;
    let mut all: Vec<_> = rows.into_iter().map(|row| read(action, row)).collect();
    if !matches!(about, About::Project(_)) {
        all.extend(
            crate::task_limits::holders(
                tx,
                space,
                action,
                tasks,
                id,
                also,
                matches!(about, About::Phase(_)),
            )
            .await?,
        );
    }
    all.sort_by_key(|one| one.level);
    Ok(all)
}

type Row = (i64, Option<String>, Option<String>, String, i64, String);

fn read(action: Action, (number, project, initiative, name, at, by): Row) -> NeedsPerson {
    let (level, id) = match (project, initiative) {
        (_, Some(id)) => (Level::Initiative, Some(id)),
        (Some(id), None) => (Level::Project, Some(id)),
        (None, None) => (Level::Space, None),
    };
    NeedsPerson {
        action,
        level,
        id,
        name,
        number,
        at,
        by,
    }
}

/// **The one question.** What keeps this for a person now, or `None`. Ask it in the transaction that
/// acts on the answer, so that no tap of the owner lands in between.
pub(crate) async fn held(
    tx: &mut SqliteConnection,
    space: &str,
    action: Action,
    about: About<'_>,
) -> Result<Option<NeedsPerson>> {
    held_since(tx, space, action, about, None).await
}

/// The same for something that the owner tapped at this time of the one clock, for exactly this. Only what
/// they said after it counts.
pub(crate) async fn held_since(
    tx: &mut SqliteConnection,
    space: &str,
    action: Action,
    about: About<'_>,
    tapped: Option<i64>,
) -> Result<Option<NeedsPerson>> {
    let all = holders(tx, space, action, about).await?.into_iter();
    let all = all.filter(|one| tapped.is_none_or(|at| one.at > at));
    Ok(strictest(all.map(|one| (one.level, one))).map(|(_, one)| one))
}

impl Store {
    /// Every action at this place, in the order of the page. `None` if there is no such place.
    pub async fn needs_person(
        &self,
        space: &str,
        at: NeedsAt<'_>,
    ) -> Result<Option<Vec<NeedsView>>> {
        let mut tx = self.0.begin().await?;
        let Some((project, initiative)) = place(&mut tx, space, at).await? else {
            return Ok(None);
        };
        let mut all = Vec::new();
        for action in Action::ALL {
            let rows = sqlx::query_as::<_, Row>(
                "SELECT n.number, n.project, n.initiative, coalesce(i.name, j.name, ''), n.at, n.by
                FROM needs_person n
                LEFT JOIN projects j ON j.space=n.space AND j.id=n.project
                LEFT JOIN initiatives i ON i.space=n.space AND i.id=n.initiative
                WHERE n.space=?1 AND n.action=?2 AND n.ended_at IS NULL AND n.artifact IS NULL
                AND (n.project IS NULL OR n.initiative IS NULL AND n.project IS ?3
                    OR n.initiative IS NOT NULL AND n.initiative IS ?4)",
            )
            .bind(space)
            .bind(action.name())
            .bind(&project)
            .bind(&initiative)
            .fetch_all(&mut *tx)
            .await?;
            let level = level_of(at);
            let rows = rows.into_iter().map(|row| read(action, row));
            let (here, above): (Vec<_>, Vec<_>) = rows.partition(|one| one.level == level);
            all.push(NeedsView {
                action,
                here: here.into_iter().next(),
                above: strictest(above.into_iter().map(|one| (one.level, one))).map(|(_, one)| one),
            });
        }
        Ok(Some(all))
    }

    /// The setting that keeps this run from beginning now, although it was started before. `None` if the
    /// owner tapped for it. A Lead begins if anything that it could start for is left, as in
    /// [`Store::start_lead`].
    pub async fn start_is_kept(&self, worker: &Worker) -> Result<Option<NeedsPerson>> {
        let Worker {
            space,
            phase,
            generation,
        } = worker;
        let mut tx = self.write().await?;
        let (automatic, lead, logs): (bool, bool, bool) = sqlx::query_as(
            "SELECT w.automatic, p.task IS NULL AND p.project IS NOT NULL, p.rollout IS NOT NULL FROM workers w
            JOIN phases p ON p.space=w.space AND p.id=w.phase
            WHERE w.space=? AND w.phase=? AND w.generation=?",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .fetch_one(&mut *tx)
        .await?;
        if !automatic {
            return Ok(None);
        }
        let mut kept = held(&mut tx, space, Action::Start, About::Phase(phase)).await?;
        if logs && kept.is_some() {
            // The reader was handed out before the setting changed. A retry must leave
            // this same step with the owner too, even if the setting goes away meanwhile.
            sqlx::query(
                "UPDATE log_readers SET kept=1 WHERE space=?1 AND phase=?2 AND EXISTS
                (SELECT 1 FROM log_readings g WHERE g.space=?1 AND g.rollout=log_readers.rollout
                AND g.generation=?3 AND g.says IS NULL)",
            )
            .bind(space)
            .bind(phase)
            .bind(generation)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok(kept);
        }
        if !lead || kept.is_some() {
            return Ok(kept);
        }
        for asks in leads::starts_for(&mut tx, space, phase).await? {
            kept = held(&mut tx, space, Action::Start, About::Phase(&asks)).await?;
            if kept.is_none() {
                break;
            }
        }
        Ok(kept)
    }

    /// Whether Orchard started this Lead by itself and all that it started for is gone meanwhile, such as
    /// a question that the owner answered. Then [`Store::start_lead`] would not start it now. What this
    /// very run has read is with it, and not gone.
    pub async fn lead_has_nothing(&self, worker: &Worker) -> Result<bool> {
        let mut tx = self.0.begin().await?;
        let by_itself: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM workers w JOIN phases p ON p.space=w.space AND p.id=w.phase
            WHERE w.space=? AND w.phase=? AND w.generation=? AND w.automatic=1
            AND p.task IS NULL AND p.project IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM deliveries d WHERE d.space=w.space AND d.phase=w.phase
                AND d.generation=w.generation))",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .fetch_one(&mut *tx)
        .await?;
        let starts = leads::starts_for(&mut tx, &worker.space, &worker.phase).await?;
        Ok(by_itself && starts.is_empty())
    }

    /// What is kept for a person at a task, so that its page can say why something rests.
    pub async fn kept_at_task(&self, space: &str, task: &str) -> Result<Vec<NeedsPerson>> {
        kept(&mut *self.0.begin().await?, space, About::Task(task)).await
    }

    /// The same for an artifact, by all the tasks that have it.
    pub async fn kept_at_artifact(&self, space: &str, artifact: &str) -> Result<Vec<NeedsPerson>> {
        let about = About::Artifact { artifact, task: "" };
        kept(&mut *self.0.begin().await?, space, about).await
    }

    /// The owner keeps this for a person from here on, whatever else allows it. This only takes away, so
    /// it counts from an old page too. Gives its number.
    pub async fn always_needs_person(
        &self,
        tap: Tap<'_>,
        at: NeedsAt<'_>,
        action: Action,
    ) -> Result<Tapped<i64>> {
        let space = tap.space;
        let what = json(&("always needs a person", name_of(at), action.name()));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches(at)).await? {
            return Ok(earlier.into());
        }
        let Some((project, initiative)) = place(&mut tx, space, at).await? else {
            return Ok(Refusal::Missing.into());
        };
        let there: Option<i64> = sqlx::query_scalar(
            "SELECT number FROM needs_person WHERE space=? AND project IS ? AND initiative IS ?
            AND action=? AND ended_at IS NULL AND artifact IS NULL",
        )
        .bind(space)
        .bind(&project)
        .bind(&initiative)
        .bind(action.name())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(number) = there {
            tap.record(&mut tx, &what, &number.to_string(), project.as_deref())
                .await?;
            tx.commit().await?;
            return Ok(Tapped::Done(number));
        }
        let now = tick(&mut tx).await?;
        let number: i64 = sqlx::query_scalar(
            "INSERT INTO needs_person(space,project,initiative,action,at,by) VALUES (?,?,?,?,?,?)
            RETURNING number",
        )
        .bind(space)
        .bind(&project)
        .bind(&initiative)
        .bind(action.name())
        .bind(now)
        .bind(tap.owner)
        .fetch_one(&mut *tx)
        .await?;
        if action == Action::Start {
            interrupts::need_person(&mut tx, space).await?;
            note_rests(&mut tx, space).await?;
        }
        tap.record(&mut tx, &what, &number.to_string(), project.as_deref())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(number))
    }

    /// What would go on by itself once the setting with this number ends. The page shows it before the
    /// tap. `None` if that one does not count any more.
    pub async fn goes_on_then(&self, space: &str, number: i64) -> Result<Option<GoesOnThen>> {
        let mut tx = self.0.begin().await?;
        let Some(action) = action_of(&mut tx, space, number).await? else {
            return Ok(None);
        };
        goes_on_then(&mut tx, space, action, number).await.map(Some)
    }

    /// The setting with this number ends. If the owner said it anew since, that is another number, so an
    /// old page loosens nothing. `shown` is all of [`Store::goes_on_then`] as it was on screen, and if
    /// anything else would go on by now, nothing changes. Of that only what is in `lets` goes on. The rest
    /// waits for its own tap from now on. **This starts nothing itself.**
    pub async fn needs_no_person(
        &self,
        tap: Tap<'_>,
        at: NeedsAt<'_>,
        number: i64,
        (shown, lets): (&[ThenShown], &[ThenShown]),
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let shown: BTreeSet<_> = shown.iter().collect();
        let lets: BTreeSet<_> = lets.iter().collect();
        let what = json(&("needs no person", name_of(at), number, &shown, &lets));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, touches(at)).await? {
            return Ok(earlier.into());
        }
        let Some((project, initiative)) = place(&mut tx, space, at).await? else {
            return Ok(Refusal::Missing.into());
        };
        let action = match action_of(&mut tx, space, number).await? {
            Some(action) => action,
            None => return Ok(Refusal::Outdated.into()),
        };
        let then = goes_on_then(&mut tx, space, action, number).await?;
        let now = then.shown();
        if now.iter().collect::<BTreeSet<_>>() != shown
            || !lets.is_subset(&shown)
            || lets.iter().any(|(_, about)| about == "review")
        {
            return Ok(Refusal::Outdated.into());
        }
        let drafts = held_drafts(&mut tx, space).await?;
        let reviews = match action {
            Action::Start | Action::Answer => held_reviews(&mut tx, space).await?,
            _ => BTreeSet::new(),
        };
        let turn = tick(&mut tx).await?;
        let ended = sqlx::query(
            "UPDATE needs_person SET ended_at=?, ended_by=? WHERE space=? AND number=?
            AND project IS ? AND initiative IS ? AND ended_at IS NULL AND artifact IS NULL",
        )
        .bind(turn)
        .bind(tap.owner)
        .bind(space)
        .bind(number)
        .bind(&project)
        .bind(&initiative)
        .execute(&mut *tx)
        .await?;
        if ended.rows_affected() == 0 {
            return Ok(Refusal::Outdated.into());
        }
        // A design can publish before acceptance. Unlike a project rule it has no later acceptance
        // to separate what waited from what the owner allows next.
        if matches!(action, Action::Push | Action::Open) {
            sqlx::query(
                "UPDATE draft_rights SET ended_by=?1, ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER)
                WHERE space=?2 AND ended_at IS NULL AND task IN
                    (SELECT t.id FROM tasks t WHERE t.space=?2 AND (?3 IS NULL OR t.project=?3)
                    AND (?4 IS NULL OR t.id IN (SELECT task FROM members WHERE space=?2 AND initiative=?4)))",
            )
            .bind(tap.owner)
            .bind(space)
            .bind(&project)
            .bind(&initiative)
            .execute(&mut *tx)
            .await?;
        }
        keep(&mut tx, space, &then, &lets).await?;
        keep_reviews(&mut tx, space, &reviews).await?;
        keep_drafts(&mut tx, space, &drafts).await?;
        tap.record(&mut tx, &what, &number.to_string(), project.as_deref())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}

impl GoesOnThen {
    pub fn shown(&self) -> Vec<ThenShown> {
        let starts = self.starts.iter();
        let starts = starts.map(|one| (one.phase.clone(), format!("yes {}", one.approval)));
        let continues = self.continues.iter();
        let continues = continues.map(|one| (one.phase.clone(), format!("run {}", one.generation)));
        let limited = self.limited.iter();
        let limited = limited.map(|one| (one.phase.clone(), format!("limit {}", one.generation)));
        let flags = self.flags.iter();
        let flags = flags.map(|one| (one.rollout.clone(), step(one)));
        let agents = starts.chain(continues).chain(limited);
        let review = self
            .asks_again
            .iter()
            .map(|id| (id.clone(), "review".into()));
        agents.chain(flags).chain(review).collect()
    }
}

fn step(one: &WaitingFlag) -> String {
    format!("to {}", percent(one.to))
}

/// Whatever is not in `lets` needs its own tap from now on.
async fn keep(
    tx: &mut SqliteConnection,
    space: &str,
    then: &GoesOnThen,
    lets: &BTreeSet<&ThenShown>,
) -> Result<()> {
    let left: BTreeSet<_> = then.shown().into_iter().collect();
    let left = |id: &str, is: String| {
        let one = (id.to_owned(), is);
        left.contains(&one) && !lets.contains(&one)
    };
    for one in &then.starts {
        if left(&one.phase, format!("yes {}", one.approval)) {
            take_back(tx, one.approval).await?;
        }
    }
    set_rested(tx, &then.starts, false).await?;
    for one in &then.continues {
        if left(&one.phase, format!("run {}", one.generation)) {
            let why = "The news came. You chose to start this yourself.";
            stays_with_owner(tx, space, one, why).await?;
        }
    }
    for one in &then.limited {
        if left(&one.phase, format!("limit {}", one.generation)) {
            limits::asks_instead(tx, space, one).await?;
        }
    }
    let flags = then.flags.iter();
    let flags: Vec<_> = flags
        .filter(|one| left(&one.rollout, step(one)))
        .map(|one| &*one.rollout)
        .collect();
    pause_these(tx, space, &flags).await
}

/// What rests now and could go on by itself once this task is elsewhere, or once something outside is not
/// its own any more: what waits in it, and each flag that it has, also one that another task opens.
/// Whoever changes that reads this before, and calls [`keep_resting`] after.
pub(crate) async fn resting(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<Resting> {
    let mut all = GoesOnThen {
        starts: beforehand::resting(tx, space).await?,
        continues: artifact_links::resting(tx, space).await?,
        limited: limits::resting(tx, space).await?,
        flags: vec![],
        asks_again: BTreeSet::new(),
    };
    (all.starts).retain(|one| one.task == task);
    (all.continues).retain(|one| one.task == task);
    (all.limited).retain(|one| one.task == task);
    let shared = resting_outside(tx, space).await?;
    all.flags = shared.all.flags;
    let mut opens = Vec::new();
    for action in [Action::Push, Action::Open] {
        if held(tx, space, action, About::Task(task)).await?.is_some() {
            opens.push(action);
        }
    }
    let ended = sqlx::query_scalar(
        "SELECT max(n.ended_at) FROM needs_person n JOIN members m ON m.space=n.space
            AND m.initiative=n.initiative
        WHERE n.space=? AND m.task=? AND n.action IN ('push','open')",
    )
    .bind(space)
    .bind(task)
    .fetch_one(&mut *tx)
    .await?;
    Ok(Resting {
        all,
        opens,
        ended,
        ..shared
    })
}

/// The same for what stands outside Orchard, whoever has it. Before a project is deleted this is all: what
/// waits in it goes with it, but others can have the same flag or the same artifact.
pub(crate) async fn resting_outside(tx: &mut SqliteConnection, space: &str) -> Result<Resting> {
    let mut rests = Resting {
        drafts: held_drafts(tx, space).await?,
        reviews: held_reviews(tx, space).await?,
        ..Resting::default()
    };
    for one in waiting(tx, space).await? {
        if holds_flag(tx, space, &one).await? {
            rests.all.flags.push(one);
        }
    }
    Ok(rests)
}

// No later tap separates a waiting review from the next one. As with a draft,
// loosening a setting or leaving an initiative cannot release what rested there.
async fn held_reviews(tx: &mut SqliteConnection, space: &str) -> Result<BTreeSet<(i64, Action)>> {
    type Right = (i64, String, String, bool, Option<String>);
    let rows: Vec<Right> = sqlx::query_as(
        "SELECT DISTINCT r.number,r.task,r.builder,r.answer,s.artifact FROM review_rights r
         LEFT JOIN sendings s ON s.space=r.space AND s.task=r.task AND s.by_design=r.draft
            AND s.artifact IS NOT NULL AND s.later IS NULL
         WHERE r.space=? AND r.ended IS NULL",
    )
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    let mut found = BTreeSet::new();
    for (number, task, builder, answer, artifact) in rows {
        if held(tx, space, Action::Start, About::Phase(&builder))
            .await?
            .is_some()
        {
            found.insert((number, Action::Start));
        }
        let about = artifact
            .as_deref()
            .map_or(About::Task(&task), |artifact| About::Artifact {
                artifact,
                task: &task,
            });
        if answer && held(tx, space, Action::Answer, about).await?.is_some() {
            found.insert((number, Action::Answer));
        }
    }
    Ok(found)
}

async fn keep_reviews(
    tx: &mut SqliteConnection,
    space: &str,
    before: &BTreeSet<(i64, Action)>,
) -> Result<()> {
    if before.is_empty() {
        return Ok(());
    }
    let after = held_reviews(tx, space).await?;
    for (number, action) in before.difference(&after) {
        let sql = match action {
            Action::Start => {
                "UPDATE review_rights SET ended=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE number=? AND ended IS NULL"
            }
            Action::Answer => "UPDATE review_rights SET answer=0 WHERE number=? AND ended IS NULL",
            _ => unreachable!("only review starts and answers can rest"),
        };
        sqlx::query(sql).bind(number).execute(&mut *tx).await?;
    }
    Ok(())
}

/// What agents proposed and the owner has not answered, if a person has to do any of that. It can be with
/// the owner for another reason, such as when nobody could look, and the agent may ask again.
async fn held_drafts(tx: &mut SqliteConnection, space: &str) -> Result<Vec<String>> {
    let all: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, artifact, task, does FROM artifact_actions WHERE space=? AND state='asks'
        AND kept=0 AND by IN ('agent','lead')",
    )
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    let mut found = Vec::new();
    for (id, artifact, task, does) in all {
        let (artifact, task) = (&*artifact, task.as_deref().unwrap_or_default());
        let does: Option<Vec<String>> = does.as_deref().map(from_json).transpose()?;
        let is = |one: &Action| (does.iter().flatten()).any(|name| name == one.name());
        // An older one does not say what it is.
        let its = Action::ALL
            .into_iter()
            .chain([Action::Ready, Action::Comment, Action::Change])
            .filter(|one| does.is_none() || is(one));
        for action in its {
            let about = About::Artifact { artifact, task };
            if held(tx, space, action, about).await?.is_some() {
                found.push(id);
                break;
            }
        }
    }
    Ok(found)
}

async fn keep_drafts(tx: &mut SqliteConnection, space: &str, drafts: &[String]) -> Result<()> {
    sqlx::query(
        "UPDATE artifact_actions SET kept=1 WHERE space=? AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(space)
    .bind(json(&drafts))
    .execute(tx)
    .await?;
    Ok(())
}

/// What [`resting`] found.
#[derive(Default)]
pub(crate) struct Resting {
    all: GoesOnThen,
    /// What a right to open pull requests could not do for the task.
    opens: Vec<Action>,
    /// Until when its initiative kept that before. What waited then stays with the owner too.
    ended: Option<i64>,
    drafts: Vec<String>,
    reviews: BTreeSet<(i64, Action)>,
}

/// Whatever is not kept for a person any more by what just changed waits for its own tap. Nothing starts
/// because of that.
pub(crate) async fn keep_resting(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    Resting {
        all,
        opens,
        ended,
        drafts,
        reviews,
    }: Resting,
) -> Result<()> {
    let mut then = GoesOnThen::default();
    for one in all.starts {
        let (about, yes) = (About::Phase(&one.phase), one.answers.then_some(one.at));
        let held = held_since(tx, space, Action::Start, about, yes).await?;
        if held.is_none() {
            then.starts.push(one);
        }
    }
    for one in all.continues {
        let about = About::Phase(&one.phase);
        if held(tx, space, Action::Start, about).await?.is_none() {
            then.continues.push(one);
        }
    }
    for one in all.limited {
        let about = About::Phase(&one.phase);
        if held(tx, space, Action::Start, about).await?.is_none() {
            then.limited.push(one);
        }
    }
    for one in all.flags {
        if !holds_flag(tx, space, &one).await? {
            then.flags.push(one);
        }
    }
    let mut until = ended;
    for action in opens {
        if held(tx, space, action, About::Task(task)).await?.is_none() {
            crate::draft_rights::end(tx, (space, task), "Orchard").await?;
            until = Some(tick(tx).await?);
        }
    }
    if let Some(until) = until {
        sqlx::query(
            "INSERT INTO opening_needed_person(space,task,until) VALUES (?,?,?)
            ON CONFLICT DO UPDATE SET until=max(until,excluded.until)",
        )
        .bind(space)
        .bind(task)
        .bind(until)
        .execute(&mut *tx)
        .await?;
    }
    keep(tx, space, &then, &BTreeSet::new()).await?;
    keep_reviews(tx, space, &reviews).await?;
    keep_drafts(tx, space, &drafts).await?;
    note_rests(tx, space).await
}

async fn holds_flag(tx: &mut SqliteConnection, space: &str, one: &WaitingFlag) -> Result<bool> {
    let all = holders_of_flag(tx, space, one).await?;
    Ok(!all.is_empty())
}

/// The settings that keep the next step for a person, without those from before the owner's yes to it.
async fn holders_of_flag(
    tx: &mut SqliteConnection,
    space: &str,
    one: &WaitingFlag,
) -> Result<Vec<NeedsPerson>> {
    let about = About::Artifact {
        artifact: &one.flag,
        task: &one.task,
    };
    let mut all = holders(tx, space, Action::Flag, about).await?;
    all.retain(|holder| one.yes.is_none_or(|yes| holder.at > yes));
    Ok(all)
}

async fn goes_on_then(
    tx: &mut SqliteConnection,
    space: &str,
    action: Action,
    number: i64,
) -> Result<GoesOnThen> {
    let mut then = GoesOnThen::default();
    // The same tasks as limits_person_removed. A flag also belongs to every
    // other task linked to it, even if only that task will need a new yes.
    let affected: Vec<String> = sqlx::query_scalar(
        "SELECT t.id FROM tasks t JOIN task_limits l ON l.space=t.space AND l.task=t.id
        JOIN needs_person n ON n.space=t.space AND n.number=?
        WHERE t.space=? AND (n.project IS NULL OR n.project=t.project)
        AND (n.initiative IS NULL OR EXISTS (SELECT 1 FROM members m
            WHERE m.space=t.space AND m.initiative=n.initiative AND m.task=t.id))",
    )
    .bind(number)
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    let affected: BTreeSet<_> = affected.into_iter().collect();
    match action {
        Action::Start => {
            let mut only = BTreeMap::new();
            for one in beforehand::resting(tx, space).await? {
                let yes = one.answers.then_some(one.at);
                if affected.contains(&one.task) {
                    then.asks_again.insert(one.task);
                } else if is_only(tx, space, action, &one.phase, (number, yes), &mut only).await? {
                    then.starts.push(one);
                }
            }
            for one in artifact_links::resting(tx, space).await? {
                // On an account that asks first it is the owner's turn anyway. A budget can come later.
                let policy = stored_policy(tx, space, &one.account).await?;
                let policy = policy.map(|policy| RoutePolicy {
                    budget: Budget::NoLimit,
                    ..policy
                });
                let may = policy.map(|policy| policy.evaluate(Trigger::Awaited, Pace::Runs));
                if affected.contains(&one.task) {
                    then.asks_again.insert(one.task);
                } else if may == Some(Disposition::EligibleForDispatch)
                    && is_only(tx, space, action, &one.phase, (number, None), &mut only).await?
                {
                    then.continues.push(one);
                }
            }
            for one in limits::resting(tx, space).await? {
                if affected.contains(&one.task) {
                    then.asks_again.insert(one.task);
                } else if is_only(tx, space, action, &one.phase, (number, None), &mut only).await? {
                    then.limited.push(one);
                }
            }
        }
        Action::Flag => {
            for one in waiting(tx, space).await? {
                let by = holders_of_flag(tx, space, &one).await?;
                let shared: Vec<String> = sqlx::query_scalar(
                    "SELECT task FROM artifact_links WHERE space=? AND artifact=? AND ended IS NULL",
                ).bind(space).bind(&one.flag).fetch_all(&mut *tx).await?;
                if affected.contains(&one.task) || shared.iter().any(|id| affected.contains(id)) {
                    then.asks_again.insert(one.task);
                } else if matches!(&by[..], [only] if only.number == number) {
                    then.flags.push(one);
                }
            }
        }
        // A result, a question, a pull request and whatever a rule would do outside went to the owner
        // when their turn came, and stays there.
        Action::Accept
        | Action::Push
        | Action::Open
        | Action::Answer
        | Action::Merge
        | Action::Outside
        | Action::Ready
        | Action::Change
        | Action::Comment => {}
    }
    Ok(then)
}

/// Whether nothing but this setting keeps the phase from starting.
async fn is_only(
    tx: &mut SqliteConnection,
    space: &str,
    action: Action,
    phase: &str,
    (number, tapped): (i64, Option<i64>),
    known: &mut BTreeMap<String, Vec<(i64, i64)>>,
) -> Result<bool> {
    if !known.contains_key(phase) {
        let all = holders(tx, space, action, About::Phase(phase)).await?;
        let all = all.iter().map(|one| (one.number, one.at)).collect();
        known.insert(phase.to_owned(), all);
    }
    let count = known[phase].iter();
    let mut count = count.filter(|(_, at)| tapped.is_none_or(|tapped| *at > tapped));
    Ok(count.next().is_some_and(|(one, _)| *one == number) && count.next().is_none())
}

async fn kept(
    tx: &mut SqliteConnection,
    space: &str,
    about: About<'_>,
) -> Result<Vec<NeedsPerson>> {
    let mut all = Vec::new();
    for action in Action::ALL {
        all.extend(held(tx, space, action, about).await?);
    }
    Ok(all)
}

async fn action_of(tx: &mut SqliteConnection, space: &str, number: i64) -> Result<Option<Action>> {
    let name: Option<String> = sqlx::query_scalar(
        "SELECT action FROM needs_person WHERE space=? AND number=? AND ended_at IS NULL AND artifact IS NULL",
    )
    .bind(space)
    .bind(number)
    .fetch_optional(tx)
    .await?;
    let read = |name: String| {
        let unknown = || Error::Decode(format!("nobody knows the action {name}").into());
        Action::named(&name).ok_or_else(unknown)
    };
    name.map(read).transpose()
}

fn level_of(at: NeedsAt<'_>) -> Level {
    match at {
        NeedsAt::Space => Level::Space,
        NeedsAt::Project(_) => Level::Project,
        NeedsAt::Initiative(_) => Level::Initiative,
    }
}

fn name_of<'a>(at: NeedsAt<'a>) -> (&'static str, &'a str) {
    match at {
        NeedsAt::Space => ("space", ""),
        NeedsAt::Project(id) => ("project", id),
        NeedsAt::Initiative(id) => ("initiative", id),
    }
}

fn touches(at: NeedsAt<'_>) -> Touches<'_> {
    match at {
        NeedsAt::Space => Touches::NoWork,
        NeedsAt::Project(id) => Touches::Project(id),
        NeedsAt::Initiative(id) => Touches::Initiative(id),
    }
}

/// The project and the initiative of a place, if it is there.
async fn place(
    tx: &mut SqliteConnection,
    space: &str,
    at: NeedsAt<'_>,
) -> Result<Option<(Option<String>, Option<String>)>> {
    let (sql, id) = match at {
        NeedsAt::Space => return Ok(Some((None, None))),
        NeedsAt::Project(id) => ("SELECT id FROM projects WHERE space=? AND id=?", id),
        NeedsAt::Initiative(id) => ("SELECT project FROM initiatives WHERE space=? AND id=?", id),
    };
    let project: Option<String> = sqlx::query_scalar(sql)
        .bind(space)
        .bind(id)
        .fetch_optional(tx)
        .await?;
    let initiative = matches!(at, NeedsAt::Initiative(_)).then(|| id.to_owned());
    Ok(project.map(|project| (Some(project), initiative)))
}
