// Decides: data, rights, start
//! One owner decision for a list. Each row uses the same acceptance and
//! confirmation as a single change. Only the receipt belongs to the list.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{merging::Merging, phase::Status, point::Stage};
use serde::{Deserialize, Serialize};
use sqlx::{Acquire, Result, SqliteConnection};

use crate::{
    ActionProgress, ArtifactView, OfKind, Refusal, ReviewAt, RuleHere, Store, Tap, Tapped,
    commands::{Earlier, Touches},
    drafted::mark,
    values::{from_json, json},
};

#[derive(Clone, Debug, Serialize)]
pub struct Pick {
    pub line: String,
    pub artifact: String,
    pub head: String,
    pub review: String,
    pub merge: bool,
    pub without_checks: bool,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RowDecision {
    pub line: String,
    pub head: String,
    pub confirmation: Option<i64>,
    pub refused: Option<String>,
    pub effects: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListDecision {
    pub rows: Vec<RowDecision>,
    pub shown: Option<String>,
}

/// The Host resolves artifact types and renders the same rule that appears beside one change.
/// Neither call can look outside the reading in this transaction.
pub trait ListRules: Sync {
    fn kind(&self, there: &ArtifactView) -> Option<OfKind>;
    fn says(
        &self,
        there: &ArtifactView,
        rule: &RuleHere,
        after: Merging,
        below: Option<&str>,
        progress: Option<ActionProgress>,
    ) -> Option<String>;
}

pub enum ListRow<'a> {
    Moved,
    Reviewed {
        at: ReviewAt<'a>,
        effects: &'a str,
        audience: Option<&'a str>,
    },
}

#[derive(Serialize, Deserialize)]
struct Seen {
    selection: String,
    effects: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Default)]
struct Effects(BTreeMap<String, String>);

impl Effects {
    fn add(&mut self, key: &str, words: String) {
        self.0.insert(mark(&json(&(key, &words))), words);
    }
}

async fn next_steps(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<Effects> {
    let mut effects = Effects::default();
    let Some(summary) = crate::read::summaries(tx, space, Some(task)).await?.pop() else {
        return Err(sqlx::Error::RowNotFound);
    };
    match summary.plan.stage {
        Stage::Done => effects.add("done", "This finishes the task.".into()),
        Stage::OnItsWay => effects.add(
            "accepted",
            "All changes of this task will be accepted.".into(),
        ),
        _ => {}
    }
    for phase in summary.phases.iter().filter(|p| p.status == Status::Ready) {
        let label = summary
            .plan
            .changes
            .iter()
            .find(|line| Some(&line.id) == phase.line.as_ref())
            .and_then(|line| line.title.as_deref())
            .unwrap_or(&summary.title);
        let mut words = format!("“{label}” can begin {}.", phase.name);
        let starts = summary
            .plan
            .starts
            .as_ref()
            .filter(|yes| yes.ended.is_none() && yes.phases.contains(&phase.id));
        if let Some(yes) = starts {
            words.push(' ');
            words.push_str(&yes.says);
        }
        let key = json(&(&phase.id, starts.map(|yes| (yes.number, &yes.account))));
        effects.add(&key, words);
    }
    Ok(effects)
}

async fn rules(
    tx: &mut SqliteConnection,
    space: &str,
    at: ReviewAt<'_>,
    line: &str,
    kinds: &impl ListRules,
    now: i64,
) -> Result<Effects> {
    let mut effects = Effects::default();
    let there = crate::artifacts::views(tx, space, None).await?;
    let ids: Vec<_> = there
        .iter()
        .filter(|a| a.links.iter().any(|l| l.confirmed && l.task == at.task))
        .map(|a| a.id.as_str())
        .collect();
    let links = Store::linked_changes_in(tx, space, &ids).await?;
    for a in &there {
        if !links.get(&a.id).is_some_and(|lines| lines.contains(line)) {
            continue;
        }
        let Some(kind) = kinds.kind(a) else { continue };
        let progress = Store::action_progress_in(tx, space, a, "merge").await?;
        for rule in Store::rules_here_in(tx, space, &a.id, &kind, now).await? {
            if rule.rule.action != "merge" {
                continue;
            }
            let (after, below) = if rule.standing.merging == Merging::OnOpen {
                let Some((after, title)) =
                    Store::merge_after_lower_in(tx, space, a, &kind, Some(at.result)).await?
                else {
                    continue;
                };
                (after, Some(title))
            } else {
                (
                    Store::merge_after_acceptance_in(tx, space, a, &kind, at.result).await?,
                    None,
                )
            };
            if let Some(words) = kinds.says(a, &rule, after, below.as_deref(), progress) {
                let key = json(&(
                    &a.id,
                    &a.version,
                    &rule.task,
                    rule.rule.number,
                    &rule.rule.digest,
                    &rule.rule.says,
                ));
                effects.add(&key, words);
                break;
            }
        }
    }
    Ok(effects)
}

pub struct ChangeList<'a> {
    pub task: &'a str,
    pub picks: &'a [Pick],
    /// Absent for a preview, which always rolls back.
    pub shown: Option<&'a str>,
}

impl ChangeList<'_> {
    fn what(&self) -> String {
        json(&("yes to all", self.task, self.picks, self.shown))
    }
}

impl Store {
    /// Look up the original receipt before refreshing a pull request that might already be gone.
    pub async fn list_receipt(
        &self,
        tap: Tap<'_>,
        list: &ChangeList<'_>,
    ) -> Result<Option<Tapped<ListDecision>>> {
        let mut tx = self.0.begin().await?;
        match tap
            .earlier(&mut tx, &list.what(), Touches::Task(list.task))
            .await?
        {
            Some(Earlier::Same(receipt)) => Ok(Some(Tapped::Done(from_json(&receipt)?))),
            Some(other) => Ok(Some(other.into())),
            None => Ok(None),
        }
    }

    pub async fn decide_changes(
        &self,
        tap: Tap<'_>,
        list: &ChangeList<'_>,
        readings: &BTreeMap<String, ListRow<'_>>,
        kinds: &impl ListRules,
        now: i64,
    ) -> Result<Tapped<ListDecision>> {
        let mut tx = self.write().await?;
        let space = tap.space;
        let what = list.what();
        if let Some(before) = tap
            .earlier(&mut tx, &what, Touches::Task(list.task))
            .await?
        {
            return Ok(before.into());
        }
        let mut ordered = crate::lines::of_task(&mut tx, space, list.task).await?;
        let mut lines = BTreeSet::new();
        let mut artifacts = BTreeSet::new();
        if list.picks.is_empty()
            || list
                .picks
                .iter()
                .any(|p| !lines.insert(&p.line) || !artifacts.insert(&p.artifact))
        {
            return Ok(Refusal::Outdated.into());
        }
        let selection = |effects: &BTreeMap<String, BTreeSet<String>>| {
            mark(&json(&(list.task, list.picks, effects)))
        };
        let mut seen = Seen {
            selection: String::new(),
            effects: BTreeMap::new(),
        };
        let prior = match list.shown {
            Some(raw) => match serde_json::from_str::<Seen>(raw) {
                Ok(old)
                    if old.selection == selection(&old.effects)
                        && old.effects.keys().eq(lines.iter().copied()) =>
                {
                    Some(old)
                }
                _ => return Ok(Refusal::Outdated.into()),
            },
            None => None,
        };
        for pick in list.picks {
            if !ordered.contains(&pick.line) {
                ordered.push(pick.line.clone());
            }
        }
        let mut project = None;
        let mut rows = vec![];
        let mut dropped = false;
        for line in ordered {
            let Some(pick) = list.picks.iter().find(|p| p.line == line) else {
                continue;
            };
            let mut save = tx.begin().await?;
            let mut outcome = RowDecision {
                line: line.clone(),
                head: pick.head.clone(),
                confirmation: None,
                refused: None,
                effects: vec![],
            };
            let take = async {
                let Some(row) = readings.get(&line) else {
                    return Ok(Err("The pull request could not be read again."));
                };
                let ListRow::Reviewed {
                    at,
                    effects,
                    audience,
                } = *row
                else {
                    return Ok(Err("The change or its commit moved."));
                };
                if at.task != list.task
                    || at.artifact != pick.artifact
                    || at.target.head != pick.head
                    || crate::lines::of_sending(&mut save, space, (list.task, at.sending))
                        .await?
                        .as_deref()
                        != Some(&line)
                {
                    return Ok(Err("The change or its commit moved."));
                }
                let Some(basis) = at.read(&mut save, space).await? else {
                    return Ok(Err("The review is no longer current."));
                };
                if !basis.can_confirm() || basis.shown_with(&at, effects) != pick.review {
                    return Ok(Err("The review, checks or terms changed."));
                }
                if basis.accepted && !pick.merge {
                    return Ok(Err("Already accepted."));
                }
                if pick.without_checks != (pick.merge && basis.no_checks) {
                    return Ok(Err("Confirm merging without checks for this change."));
                }
                let receipt = effects;
                let (before, mut effects) = if basis.accepted {
                    (None, Effects::default())
                } else {
                    (
                        Some(next_steps(&mut save, space, list.task).await?),
                        rules(&mut save, space, at, &line, kinds, now).await?,
                    )
                };
                if let Some(words) = audience {
                    effects.add(receipt, words.to_owned());
                }
                let (confirmation, of) = match Self::accept_reviewed(
                    &mut save, tap.space, tap.owner, at, &basis, pick.merge, receipt,
                )
                .await?
                {
                    Ok(done) => done,
                    Err(Refusal::StillUnsure) => {
                        return Ok(Err("An earlier confirmation or action is still pending."));
                    }
                    Err(_) => return Ok(Err("The result changed before acceptance.")),
                };
                if let Some(before) = before {
                    for (key, words) in next_steps(&mut save, space, list.task).await?.0 {
                        if !before.0.contains_key(&key) {
                            effects.0.insert(key, words);
                        }
                    }
                }
                let keys = effects.0.keys().cloned().collect::<BTreeSet<_>>();
                if let Some(old) = &prior
                    && !old
                        .effects
                        .get(&line)
                        .is_some_and(|shown| keys == *shown || dropped && keys.is_subset(shown))
                {
                    return Ok(Err("What would happen after acceptance changed."));
                }
                seen.effects.insert(line, keys);
                outcome.effects = effects.0.into_values().collect();
                outcome.confirmation = confirmation;
                project = of;
                Ok::<_, sqlx::Error>(Ok(()))
            }
            .await?;
            match take {
                Ok(()) => save.commit().await?,
                Err(why) => {
                    save.rollback().await?;
                    dropped = true;
                    outcome.refused = Some(why.into());
                }
            }
            rows.push(outcome);
        }
        let preview = list.shown.is_none();
        let shown = (preview && rows.iter().all(|row| row.refused.is_none())).then(|| {
            seen.selection = selection(&seen.effects);
            json(&seen)
        });
        if preview {
            for row in &mut rows {
                row.confirmation = None;
            }
        }
        let result = ListDecision { rows, shown };
        if preview {
            tx.rollback().await?;
        } else {
            tap.record(&mut tx, &what, &json(&result), project.as_deref())
                .await?;
            tx.commit().await?;
        }
        Ok(Tapped::Done(result))
    }
}
