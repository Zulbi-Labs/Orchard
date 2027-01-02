//! Who may trigger an action of an artifact type without a tap, as the owner set it. Everything that decides it is
//! read in the step that saves the action as running, so a crash cannot make a rule act twice.

use std::collections::BTreeMap;

use orchard_core::{
    artifact::{
        Asker, Choice, Condition, Decision, DraftKept, Drafted, Field, Grounds, Limit, No, Of,
        Reading, Reason, Standing, Test, Value, Values, Who,
    },
    effective::{Again, Effect},
    merging::{InOrchard, Merging, Place as MergePlace},
    needs_person::{Action, Does, strictest},
    request::Unmet,
};
use serde::{Deserialize, Serialize};
use sqlx::{Error, Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    RuleAccess, Store, Worker,
    artifact_access::decide,
    artifact_actions::{ActionWords, done_since},
    artifacts::{OfKind, to_json, value_of, values, values_json},
    came_back::{ByItself, CameBack, asked_there, came_back, rest_for, still_asks},
    commands::{Refusal, Tap, Tapped, Touches},
    drafted::{HAS_YES, kept_of},
    holds::{MergeBy, Start, merge_gate, merging, says_now},
    leads::may_act,
    needs_person::{About, NeedsPerson, held},
    overrides::{self, BY_ITSELF},
    pauses::{For, pace},
    requests_outside::{self, Bound, Held},
    rollouts::is_moved,
    tasks::project_of,
    values::{from_json, json, new_id},
};

/// Where a rule counts. The one for an artifact counts first, and then the one for a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulePlace<'a> {
    Project,
    Task(&'a str),
    Artifact(&'a str),
}

/// Where an action would count, also before a pull request has a task or an artifact.
#[derive(Clone, Copy, Debug)]
pub enum RulesFor<'a> {
    /// A new link to something that already exists, even if no other task has it yet.
    Link(&'a str, Option<&'a str>),
    Project(&'a str),
    Task(&'a str, Option<&'a str>),
}

#[derive(Clone, Copy, Debug)]
pub struct NewRule<'a> {
    pub kind: &'a str,
    pub action: &'a str,
    pub place: RulePlace<'a>,
    /// `None` takes the choice for this place away, so the next wider one counts.
    pub choice: Option<&'a Choice>,
    /// The whole rule in words. Each action that it allows keeps them.
    pub says: &'a str,
    /// The files of the artifact type on screen.
    pub digest: &'a str,
    /// The number of the rule for this place on screen, and 0 if there was none.
    pub was: i64,
}

/// One that counts now.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleView {
    pub project: String,
    /// Every change in a project has a new one. So a right that was given again is another right. It is
    /// 0 for what the owner chose in an override, which counts where a project has no choice of its own.
    pub number: i64,
    pub kind: String,
    pub action: String,
    pub task: Option<String>,
    pub artifact: Option<String>,
    pub choice: Choice,
    pub says: String,
    pub digest: String,
    pub by: String,
    pub at: i64,
}

impl OfKind {
    /// The rows this artifact can affect, including actions with no rule.
    pub fn task_actions(&self, name: &str) -> impl Iterator<Item = Action> {
        self.acts
            .keys()
            .flat_map(move |action| what_it_is((name, self), action, &Values::new()))
    }
}

impl RuleView {
    pub fn actions(&self, kind: &OfKind) -> Vec<Action> {
        what_it_is(
            (&self.kind, kind),
            &self.action,
            &self.choice.says_already(),
        )
    }
}

/// A rule, and how things stand for it at one artifact that is linked to one task.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleHere {
    pub moved: bool,
    pub source: Option<(InOrchard, String)>,
    pub unreadable: bool,
    pub draft: DraftKept,
    pub rule: RuleView,
    pub task: String,
    pub standing: Standing,
    /// What this rule can start now, and what the same reading promises after a hold.
    pub may: Result<Values, No>,
    pub merges_by_itself: bool,
    pub merges_after_lower: bool,
    /// What is known now, so nothing if nobody could read it.
    pub fields: Values,
    /// The request that failed and is due for its next try by this rule.
    pub next_try: Option<String>,
    /// The task came back, so the rule asks the owner first.
    pub came_back: Option<CameBack>,
    pub rests_until_change: bool,
    /// See [`NotNow::AskedOwner`].
    pub asked_owner: bool,
    /// But something new was read since, so it can want something else by now.
    pub asks_anew: bool,
    /// The owner keeps this for a person, so the rule rests.
    pub needs: Option<NeedsPerson>,
    pub access: RuleAccess,
    /// The owner only needs to be asked if the input orders a merge.
    pub asks_to_merge: bool,
}

/// Who can take the next step on a merge rule. The warning when
/// releasing a hold covers more, including checks or reviews not yet arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeWhen {
    Now,
    Retry,
    Conditions,
    Checks,
    Review,
    Push,
    Owner,
}

impl RuleHere {
    fn rights(&self, decision: &mut Decision) {
        decision.add(
            self.came_back.is_some(),
            if self.rests_until_change {
                Reason::Unlisted
            } else {
                Reason::AsksFirst
            },
        );
        decision.add(self.moved, Reason::Moved);
        decision.add(self.needs.is_some(), Reason::ProjectLimit);
        decision.add(self.asked_owner && !self.asks_anew, Reason::Question);
        if self.standing.unplaced && self.access == RuleAccess::Owner {
            decision.add(true, Reason::Unplaced);
        } else {
            decision.add(self.access != RuleAccess::Allowed, Reason::Access);
        }
    }

    pub fn without_owner(&self) -> bool {
        let mut decision = Decision::default();
        self.rights(&mut decision);
        decision.reasons.is_empty()
    }

    fn at_stop(&self, kind: &OfKind, merging: Merging) -> Decision {
        let part = kind
            .later(&self.rule.action)
            .and_then(|one| one.later.part.as_deref());
        let mut decision = self.rule.choice.decision(
            Standing {
                merging,
                ..self.standing
            },
            &self.fields,
            part,
        );
        self.rights(&mut decision);
        decision
    }

    pub fn decision(&self, kind: &OfKind, merging: Merging) -> Decision {
        // The first stop alone cannot tell whose hold it is.
        if merging == self.standing.merging
            && let Some((here, _)) = &self.source
            && let Some(of) = &kind.merge
        {
            let mut decision = self.at_stop(kind, Merging::Free);
            decision.at_source(of, &self.fields, *here);
            return decision;
        }
        self.at_stop(kind, merging)
    }

    /// Both the task and an approval count every wait that can clear without a tap.
    pub fn automatic_decision(&self, kind: &OfKind) -> Decision {
        let mut decision = self.decision(kind, self.standing.merging);
        decision.add(self.unreadable, Reason::Unreadable);
        // Losing a reading does not undo a known draft.
        decision.add(
            self.unreadable && self.draft.was && !self.draft.yes,
            Reason::Draft,
        );
        decision
    }

    /// What can act without another yes. A rule still applies after it has
    /// acted on this version or while it waits for its conditions.
    pub fn actions_without_owner(&self, kind: &OfKind) -> Vec<Action> {
        let choice = &self.rule.choice;
        let asker = match choice.who {
            Who::Owner => return vec![],
            Who::ByItself => {
                return if self.automatic_decision(kind).armed() {
                    self.rule.actions(kind)
                } else {
                    vec![]
                };
            }
            Who::Lead => Asker::Lead,
            Who::Worker => Asker::Worker,
        };
        if !self.without_owner() {
            return vec![];
        }
        let may = choice.allows(
            asker,
            &choice.says_already(),
            &self.fields,
            self.standing,
            None,
        );
        match may {
            Ok(_)
            | Err(
                No::Already
                | No::AtWork
                | No::Condition(_)
                | No::TooSoon
                | No::Pause
                | No::Input(_),
            ) => {}
            Err(No::Merging(_)) if matches!(self.merge_when(kind), Some(when) if when != MergeWhen::Owner) =>
                {}
            Err(_) => return vec![],
        }
        self.rule.actions(kind)
    }

    pub fn owner_next(
        rules: &[Self],
        kind: &OfKind,
        progress: Option<crate::ActionProgress>,
        left_push: bool,
    ) -> bool {
        // What Home needs from the owner is independent of the first wait named on the page.
        progress.is_none()
            && rules.iter().all(|one| {
                let at = one.standing.merging;
                matches!(one.merge_when(kind), None | Some(MergeWhen::Owner))
                    || one.unrequested_approval(kind, at).is_some()
                    || at == Merging::Sending && left_push
            })
    }

    fn requested(&self) -> bool {
        ["reviews_awaited", "asked_without_approval"]
            .iter()
            .any(|name| matches!(self.fields.get(*name), Some(Value::Number(n)) if *n > 0.))
    }

    /// A review in Orchard can already satisfy the artifact type, but never replaces
    /// a condition on approvals that the owner put on the rule itself.
    pub fn unrequested_approval<'a>(
        &'a self,
        kind: &'a OfKind,
        after: Merging,
    ) -> Option<&'a Condition> {
        if self.requested() {
            return None;
        }
        let of_kind = kind
            .merge
            .iter()
            .filter(|_| after == Merging::NeedsApproval)
            .flat_map(|merge| &merge.reviewed);
        self.rule
            .choice
            .conditions
            .iter()
            .chain(of_kind)
            .find(|one| &*one.of.key() == "approvals" && one.holds(&self.fields) != Some(true))
    }

    pub fn merge_when(&self, kind: &OfKind) -> Option<MergeWhen> {
        self.merge_when_after(kind, self.standing.merging)
    }

    /// A preview does not change the standing that permits the act.
    pub fn merge_when_after(&self, kind: &OfKind, after: Merging) -> Option<MergeWhen> {
        if self.rule.action != "merge"
            || after == self.standing.merging && after != Merging::Free && !self.merges_by_itself
        {
            return None;
        }
        // Home asks for the next step. During a push, only the next reading
        // can tell what will still stand in the way of the new commit.
        let decision = self.at_stop(kind, after);
        if !decision
            .reasons
            .iter()
            .all(|why| why.waits_on_this_version())
        {
            return (decision
                .reasons
                .iter()
                .filter(|why| !why.waits_on_this_version())
                .copied()
                .eq([Reason::ReviewInOrchard]))
            .then_some(MergeWhen::Owner);
        }
        let choice = &self.rule.choice;
        let checks = self.fields.get("checks");
        // Home describes the next step now. A warning at approval also covers
        // rules that have no next step until a new reading arrives.
        let by_rule = if decision
            .reasons
            .iter()
            .any(|why| matches!(why, Reason::Retry | Reason::Time | Reason::AtWork))
        {
            MergeWhen::Retry
        } else if decision.reasons.contains(&Reason::Condition) {
            if matches!(checks, Some(Value::Text(value)) if value == "none")
                && choice.conditions.iter().any(|condition| {
                    matches!(&*condition.of.key(), "checks" | "checks_ended_well")
                        && condition.holds(&self.fields) != Some(true)
                })
            {
                return None;
            }
            MergeWhen::Conditions
        } else {
            MergeWhen::Now
        };
        match after {
            Merging::Free => Some(by_rule),
            Merging::Sending => Some(MergeWhen::Push),
            Merging::Unchecked => matches!(checks, Some(Value::Text(value)) if value == "waiting")
                .then_some(MergeWhen::Checks),
            Merging::NeedsApproval if self.unrequested_approval(kind, after).is_some() => {
                Some(MergeWhen::Conditions)
            }
            Merging::Unreviewed => Some(MergeWhen::Owner),
            Merging::NeedsApproval => self.requested().then_some(MergeWhen::Review),
            Merging::OnOpen
            | Merging::Out
            | Merging::OnAnother
            | Merging::Held
            | Merging::HoldUnknown
            | Merging::Opposed
            | Merging::TakenBack
            | Merging::Replaced
            | Merging::Unaccepted => None,
        }
    }
}

/// What the owner must be asked before a rule acts.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleQuestions {
    pub always: Option<NeedsPerson>,
    pub asks_to_merge: bool,
}

/// Something that nobody taps now.
#[derive(Clone, Copy, Debug)]
pub struct ToActFor<'a> {
    pub artifact: &'a str,
    pub action: &'a str,
    /// The task whose link and project count.
    pub task: &'a str,
    /// What the agent wants. By itself there is none.
    pub draft: Option<Draft<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Draft<'a> {
    pub id: &'a str,
    pub asker: Asker,
    /// Its right ends with its run.
    pub worker: &'a Worker,
}

#[derive(Clone, Copy)]
pub struct ByRule<'a> {
    pub what: ToActFor<'a>,
    /// The number of the look that was made for this. The conditions are compared with what it read.
    pub look: i64,
    pub kind: &'a OfKind,
    /// Its source can recognize a second try of the same one by this.
    pub operation: &'a str,
    /// All that its program gets for this input and version, and the words of the artifact type for that, or why
    /// it does not take that.
    pub words: &'a (dyn Fn(&Values, &str) -> Sent + Sync),
}

pub type Sent = std::result::Result<(Values, ActionWords), String>;

#[derive(Clone, Debug, PartialEq)]
pub enum Allowed {
    /// It is saved as running, and its program may start.
    Now {
        id: String,
        version: String,
        input: Values,
    },
    /// A draft goes on waiting for the owner.
    No(NotNow),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotNow {
    /// Nobody could read it with these files.
    Unknown,
    /// What is known is not from the look that was made for this.
    NotLooked,
    /// The run of the agent is over.
    Fenced,
    /// The draft was answered, or is for another version, or the owner changed what the action does.
    Outdated,
    /// The task was dropped, its initiative is complete, or its result was accepted, which ends the
    /// right of the Lead and of the worker.
    TaskIsOver,
    /// It was done since the agent decided on its draft.
    DoneMeanwhile,
    /// Nobody knows yet whether the last one happened.
    Unsure,
    /// It can only ask, and nobody may now.
    Held(Held),
    /// Orchard moves this flag by the schedule of a design, and nobody beside it but the owner.
    HasSchedule,
    /// Everything else lets it, but the task came back, and the owner has not let their rules act for it again.
    CameBack(CameBack),
    /// Everything else lets it, but the owner keeps it for a person.
    NeedsPerson(Box<NeedsPerson>),
    /// It asked the owner about this version already, or an agent did, and they have not said yes. That
    /// stays so when it needs no person any more.
    AskedOwner,
    NeedsAccess,
    /// The artifact type does not take this input.
    Input(String),
    Rule(No),
}

impl NotNow {
    /// It can be over without anybody deciding anew.
    fn passes(&self) -> bool {
        match self {
            Self::Unknown | Self::Held(_) | Self::Input(_) | Self::HasSchedule => true,
            Self::CameBack(_) | Self::NeedsPerson(_) | Self::AskedOwner | Self::NeedsAccess => true,
            // The reading that a rule is compared with next says whether a condition passes.
            Self::Rule(no) => !matches!(no, No::NotTheirs | No::Condition(_)),
            _ => false,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StoredTest {
    Is(serde_json::Value),
    AtLeast(f64),
    AtMost(f64),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StoredLimit {
    Is(serde_json::Value),
    Step {
        from: String,
        step: f64,
        at_least: Option<f64>,
        at_most: Option<f64>,
    },
    Within {
        at_least: Option<f64>,
        at_most: Option<f64>,
    },
    Open,
}

#[derive(Serialize, Deserialize)]
struct StoredAgain {
    tries: u32,
    minutes: u32,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    /// Each by [`Of::key`].
    conditions: Vec<(String, StoredTest)>,
    input: BTreeMap<String, StoredLimit>,
    every_hours: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ready: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    again: Option<StoredAgain>,
}

const WHO: [(Who, &str); 4] = [
    (Who::Owner, "owner"),
    (Who::Lead, "lead"),
    (Who::Worker, "worker"),
    (Who::ByItself, "by_itself"),
];

pub(crate) fn name(who: Who) -> &'static str {
    let mut all = WHO.into_iter();
    all.find(|(one, _)| *one == who)
        .map_or("owner", |(_, name)| name)
}

pub(crate) fn who_of(name: &str) -> Result<Who> {
    let known = WHO.into_iter().find(|(_, its)| *its == name);
    let (who, _) = known.ok_or_else(|| Error::Decode(format!("nobody acts as {name}").into()))?;
    Ok(who)
}

pub(crate) fn tests(conditions: &[Condition]) -> Vec<(String, StoredTest)> {
    let all = conditions.iter().map(|one| {
        let test = match &one.test {
            Test::Is(value) => StoredTest::Is(to_json(value)),
            Test::AtLeast(n) => StoredTest::AtLeast(*n),
            Test::AtMost(n) => StoredTest::AtMost(*n),
        };
        (one.of.key().into_owned(), test)
    });
    all.collect()
}

pub(crate) fn conditions(stored: Vec<(String, StoredTest)>) -> Result<Vec<Condition>> {
    let all = stored.into_iter().map(|(key, test)| {
        let test = match test {
            StoredTest::Is(value) => Test::Is(value_of(value)?),
            StoredTest::AtLeast(n) => Test::AtLeast(n),
            StoredTest::AtMost(n) => Test::AtMost(n),
        };
        Ok(Condition {
            of: Of::at(&key),
            test,
        })
    });
    all.collect()
}

pub(crate) fn stored(choice: &Choice) -> String {
    let input = choice.input.iter().map(|(name, limit)| {
        let limit = match limit.clone() {
            Limit::Is(value) => StoredLimit::Is(to_json(&value)),
            Limit::Step {
                from,
                step,
                at_least,
                at_most,
            } => StoredLimit::Step {
                from,
                step,
                at_least,
                at_most,
            },
            Limit::Within { at_least, at_most } => StoredLimit::Within { at_least, at_most },
            Limit::Open => StoredLimit::Open,
        };
        (name.clone(), limit)
    });
    json(&Stored {
        conditions: tests(&choice.conditions),
        input: input.collect(),
        every_hours: choice.every_hours,
        ready: choice.ready.clone(),
        again: (choice.again).map(|Again { tries, minutes }| StoredAgain { tries, minutes }),
    })
}

/// A word that this Orchard does not know is an error, and never the owner's yes to something.
pub(crate) fn choice(who: &str, text: &str) -> Result<Choice> {
    let who = who_of(who)?;
    let Stored {
        conditions: tests,
        input,
        every_hours,
        ready,
        again,
    } = from_json(text)?;
    let input = input.into_iter().map(|(name, limit)| {
        let limit = match limit {
            StoredLimit::Is(value) => Limit::Is(value_of(value)?),
            StoredLimit::Step {
                from,
                step,
                at_least,
                at_most,
            } => Limit::Step {
                from,
                step,
                at_least,
                at_most,
            },
            StoredLimit::Within { at_least, at_most } => Limit::Within { at_least, at_most },
            StoredLimit::Open => Limit::Open,
        };
        Ok((name, limit))
    });
    Ok(Choice {
        who,
        conditions: conditions(tests)?,
        input: input.collect::<Result<_>>()?,
        every_hours,
        ready,
        again: again.map(|StoredAgain { tries, minutes }| Again { tries, minutes }),
    })
}

fn view(row: &SqliteRow) -> Result<RuleView> {
    Ok(RuleView {
        project: row.try_get("project")?,
        number: row.try_get("number")?,
        kind: row.try_get("kind")?,
        action: row.try_get("action")?,
        task: row.try_get("task")?,
        artifact: row.try_get("artifact")?,
        choice: choice(row.try_get("who")?, row.try_get("choice")?)?,
        says: row.try_get("says")?,
        digest: crate::overrides::grant_digest(row)?,
        by: row.try_get("set_by")?,
        at: row.try_get("set_at")?,
    })
}

type StoredGrounds = BTreeMap<String, (serde_json::Value, Option<String>)>;

fn grounds_json(grounds: &Grounds) -> String {
    let all = grounds.0.iter();
    let all: StoredGrounds = all
        .map(|(name, (value, version))| (name.clone(), (to_json(value), version.clone())))
        .collect();
    json(&all)
}

fn grounds(text: &str) -> Result<Grounds> {
    let all: StoredGrounds = from_json(text)?;
    let all = all
        .into_iter()
        .map(|(name, (value, version))| Ok((name, (value_of(value)?, version))));
    Ok(Grounds(all.collect::<Result<BTreeMap<_, (Value, _)>>>()?))
}

/// The last reading, as far as a rule can rest on it.
struct Now {
    moved: bool,
    kind: String,
    look: i64,
    /// Without any field if nobody could read it the last time, because then nobody knows them.
    reading: Reading,
    readable: bool,
    draft: DraftKept,
}

pub(crate) async fn rules_for(
    tx: &mut SqliteConnection,
    space: &str,
    at: RulesFor<'_>,
    kind: (&str, &OfKind),
    whose: &[Who],
) -> Result<Vec<RuleView>> {
    let (name, of_kind) = kind;
    let (project, task, artifact) = match at {
        RulesFor::Project(project) => (project.to_owned(), "", None),
        RulesFor::Task(task, artifact) | RulesFor::Link(task, artifact) => {
            let Some(project) = project_of(tx, space, task).await? else {
                return Ok(vec![]);
            };
            (project, task, artifact)
        }
    };
    let mut all = Vec::new();
    let acts = of_kind.acts.iter();
    for (action, act) in acts.filter(|(_, act)| !act.may_differ && !of_kind.ends_draft(&act.runs)) {
        let place = Place {
            space,
            project: &project,
            task,
            artifact: artifact.unwrap_or_default(),
            action,
        };
        let rule = counts(tx, place, name, of_kind).await?;
        let Some(rule) =
            rule.filter(|rule| whose.contains(&rule.choice.who) && rule.digest == act.digest)
        else {
            continue;
        };
        // Opening accepted work again ends each yes to it, and nothing else that comes back does.
        if rule.choice.who != Who::ByItself && is_accepted(tx, space, task).await? {
            continue;
        }
        all.push(rule);
    }
    Ok(all)
}

impl Store {
    /// The owner says who may trigger an action. Another choice for the same place ends with this.
    pub async fn set_rule(
        &self,
        tap: Tap<'_>,
        project: &str,
        new: NewRule<'_>,
        now: i64,
    ) -> Result<Tapped<()>> {
        let text = new.choice.map(stored);
        let who = new.choice.map(|choice| name(choice.who));
        let (task, artifact) = match new.place {
            RulePlace::Project => (None, None),
            RulePlace::Task(task) => (Some(task), None),
            RulePlace::Artifact(artifact) => (None, Some(artifact)),
        };
        let what = json(&(
            ("set rule", project, new.kind, new.action),
            (task, artifact, who, &text),
            (new.digest, new.was),
        ));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(project))
            .await?
        {
            return Ok(earlier.into());
        }
        let there: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM projects WHERE space=?1 AND id=?2)
            AND (?3 IS NULL OR EXISTS (SELECT 1 FROM tasks
                WHERE space=?1 AND project=?2 AND id=?3))
            AND (?4 IS NULL OR EXISTS (SELECT 1 FROM artifacts a
                JOIN artifact_links l ON l.space=a.space AND l.artifact=a.id AND l.ended IS NULL
                JOIN tasks t ON t.space=l.space AND t.id=l.task
                WHERE a.space=?1 AND a.id=?4 AND a.kind=?5 AND t.project=?2))",
        )
        .bind(tap.space)
        .bind(project)
        .bind(task)
        .bind(artifact)
        .bind(new.kind)
        .fetch_one(&mut *tx)
        .await?;
        if !there {
            return Ok(Refusal::Missing.into());
        }
        let number: Option<i64> = sqlx::query_scalar(
            "SELECT number FROM action_rules WHERE space=? AND project=? AND kind=? AND action=?
            AND task IS ? AND artifact IS ? AND ended_at IS NULL AND binds IS NULL",
        )
        .bind(tap.space)
        .bind(project)
        .bind(new.kind)
        .bind(new.action)
        .bind(task)
        .bind(artifact)
        .fetch_optional(&mut *tx)
        .await?;
        if number.unwrap_or(0) != new.was {
            return Ok(Refusal::Outdated.into());
        }
        let lead: Option<String> =
            sqlx::query_scalar("SELECT lead_account FROM projects WHERE space=? AND id=?")
                .bind(tap.space)
                .bind(project)
                .fetch_one(&mut *tx)
                .await?;
        let for_lead = new.choice.is_some_and(|choice| choice.who == Who::Lead);
        if for_lead && lead.is_none() {
            return Ok(Refusal::NoLead.into());
        }
        if number.is_some() {
            end(&mut tx, tap, project, number, now).await?;
        }
        if let (Some(who), Some(text)) = (who, text) {
            sqlx::query(
                "INSERT INTO action_rules(space,project,number,kind,action,task,artifact,who,choice,
                    says,digest,lead_account,set_by,set_at)
                SELECT ?1,?2,coalesce(max(number),0)+1,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13
                FROM action_rules WHERE space=?1 AND project=?2",
            )
            .bind(tap.space)
            .bind(project)
            .bind(new.kind)
            .bind(new.action)
            .bind(task)
            .bind(artifact)
            .bind(who)
            .bind(text)
            .bind(new.says)
            .bind(new.digest)
            .bind(lead.filter(|_| for_lead))
            .bind(tap.owner)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            // The owner did something about everything that it counts for.
            sqlx::query(
                "UPDATE artifacts SET in_a_row=0 WHERE space=?1 AND kind=?2
                AND (?3 IS NULL OR id=?3) AND id IN (SELECT l.artifact FROM artifact_links l
                    JOIN tasks t ON t.space=l.space AND t.id=l.task
                    WHERE l.space=?1 AND l.ended IS NULL AND t.project=?4
                    AND (?5 IS NULL OR t.id=?5))",
            )
            .bind(tap.space)
            .bind(new.kind)
            .bind(artifact)
            .bind(project)
            .bind(task)
            .execute(&mut *tx)
            .await?;
        }
        requests_outside::reconsider(&mut tx, tap.space, project, now).await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// Only the owner may again, for every action in the project. An override can allow somebody one
    /// too, so for each of those the project gets a choice of its own. `words` has its sentence, and what
    /// stands for the action.
    pub async fn end_rules(
        &self,
        tap: Tap<'_>,
        project: &str,
        words: &(dyn Fn(&str, &str) -> (String, String) + Sync),
        now: i64,
    ) -> Result<Tapped<()>> {
        let what = json(&("end rules", project));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(project))
            .await?
        {
            return Ok(earlier.into());
        }
        end(&mut tx, tap, project, None, now).await?;
        let owner = Choice {
            who: Who::Owner,
            conditions: vec![],
            input: BTreeMap::new(),
            every_hours: None,
            ready: None,
            again: None,
        };
        let allowed: Vec<(String, String)> = sqlx::query_as(
            "SELECT DISTINCT o.kind, j.key FROM kind_overrides o, json_tree(o.text) j
            WHERE o.space=? AND o.ended_at IS NULL AND j.type='object'
            AND json_extract(j.value,'$.who.may')<>'owner' ORDER BY o.kind, j.key",
        )
        .bind(tap.space)
        .fetch_all(&mut *tx)
        .await?;
        for (kind, action) in allowed {
            let (says, digest) = words(&kind, &action);
            sqlx::query(
                "INSERT INTO action_rules(space,project,number,kind,action,who,choice,says,digest,
                    set_by,set_at)
                SELECT ?1,?2,coalesce(max(number),0)+1,?3,?4,'owner',?5,?6,?7,?8,?9
                FROM action_rules WHERE space=?1 AND project=?2",
            )
            .bind(tap.space)
            .bind(project)
            .bind(kind)
            .bind(action)
            .bind(stored(&owner))
            .bind(says)
            .bind(digest)
            .bind(tap.owner)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        requests_outside::reconsider(&mut tx, tap.space, project, now).await?;
        tap.record(&mut tx, &what, project, Some(project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// Those that count now for what is there already, the newest one first. The right to open something
    /// new is [`Store::create_rule`].
    pub async fn rules(&self, space: &str, project: &str) -> Result<Vec<RuleView>> {
        let rows = sqlx::query(
            "SELECT * FROM action_rules WHERE space=? AND project=? AND ended_at IS NULL
            AND binds IS NULL ORDER BY number DESC",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&self.0)
        .await?;
        rows.iter().map(view).collect()
    }

    /// Whether anything may happen by itself anywhere.
    pub async fn acts_by_itself(&self, space: &str) -> Result<bool> {
        sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM action_rules
                WHERE space=?1 AND who='by_itself' AND binds IS NULL
                AND ended_at IS NULL) OR EXISTS ({BY_ITSELF})"
        ))
        .bind(space)
        .fetch_one(&self.0)
        .await
    }

    /// The rules that count at an artifact, for each task that it is linked to. Without one only the
    /// owner may.
    pub async fn rules_here(
        &self,
        space: &str,
        artifact: &str,
        kind: &OfKind,
        now: i64,
    ) -> Result<Vec<RuleHere>> {
        Self::rules_here_in(&mut *self.0.begin().await?, space, artifact, kind, now).await
    }

    pub(crate) async fn rules_here_in(
        tx: &mut SqliteConnection,
        space: &str,
        artifact: &str,
        kind: &OfKind,
        now: i64,
    ) -> Result<Vec<RuleHere>> {
        Self::rules_for_card(tx, space, artifact, kind, now, false).await
    }

    /// What releasing a hold may allow without another tap, if the source returns to its previous place.
    pub async fn merges_on_return(
        &self,
        space: &str,
        artifact: &str,
        kind: &OfKind,
        now: i64,
    ) -> Result<Vec<RuleHere>> {
        let mut tx = self.0.begin().await?;
        let rules = Self::rules_for_card(&mut tx, space, artifact, kind, now, true).await?;
        Ok(rules
            .into_iter()
            .filter(|r| r.merges_by_itself || r.merges_after_lower)
            .collect())
    }

    async fn rules_for_card(
        tx: &mut SqliteConnection,
        space: &str,
        artifact: &str,
        kind: &OfKind,
        now: i64,
        returning: bool,
    ) -> Result<Vec<RuleHere>> {
        let Some(there) = known(tx, space, artifact).await? else {
            return Ok(vec![]);
        };
        let tasks: Vec<(String, String)> = sqlx::query_as(
            "SELECT DISTINCT l.task, t.project FROM artifact_links l
            JOIN tasks t ON t.space=l.space AND t.id=l.task
            WHERE l.space=? AND l.artifact=? AND l.ended IS NULL ORDER BY l.at, l.id",
        )
        .bind(space)
        .bind(artifact)
        .fetch_all(&mut *tx)
        .await?;
        let mut all = Vec::new();
        for (task, project) in &tasks {
            let access = crate::artifact_access::read(tx, space, artifact, task, kind).await?;
            for action in kind.acts.keys() {
                let place = Place {
                    space,
                    project,
                    task,
                    artifact,
                    action,
                };
                let Some(rule) = counts(tx, place, &there.kind, kind).await? else {
                    continue;
                };
                if is_over(tx, space, (task, artifact), rule.choice.who).await? {
                    continue;
                }
                let says = rule.choice.says_already();
                let of = (&rule, &says);
                let (standing, source) = standing(tx, place, of, &there, kind, now).await?;
                let next_try = match standing.last.and_then(|last| last.next_in) {
                    Some(0) => requests_outside::due(tx, (space, artifact, action), now).await?,
                    _ => None,
                };
                let (came_back, rests_until_change) = match rule.choice.who {
                    Who::ByItself => {
                        let what = (ByItself::Act(artifact, action), rule.number);
                        rest_for(tx, space, task, what).await?
                    }
                    _ => (came_back(tx, space, task).await?, false),
                };
                let here = (space, artifact, action.as_str());
                let of = (&**task, &*rule.says);
                let asked = asked_owner(tx, here, &there.reading.version, of).await?;
                let questions = rule_questions(
                    tx,
                    space,
                    About::Artifact { artifact, task },
                    (&there.kind, kind),
                    (&rule.action, &rule.choice),
                )
                .await?;
                let outcome = kind.later(action);
                let part = outcome.and_then(|one| one.later.part.as_deref());
                let fields = &there.reading.fields;
                let answer = |at| {
                    rule.choice
                        .allows(Asker::Orchard, &Values::new(), fields, at, part)
                };
                let merges = crate::holds::merges((&there.kind, kind), action, &says);
                let needs_answer = !asked.is_empty()
                    || merges && took_it_back(tx, here, &there.reading.version).await?;
                // A rest or an unanswered push can end without another tap. The
                // warning at release must cover what the rule can do then.
                let access = decide(
                    (&there.kind, kind),
                    action,
                    &rule.choice,
                    access.as_ref(),
                    None,
                );
                let asks = for_question(standing, access);
                let may = answer(asks);
                let after_hold = if (!there.moved || returning)
                    && merges
                    && access == RuleAccess::Allowed
                    && standing.interrupted != Some(true)
                    && questions.always.is_none()
                    && came_back.is_none()
                    && !needs_answer
                    && rule.choice.after_wait(
                        Standing {
                            merging: Merging::Free,
                            unplaced: !returning && standing.unplaced,
                            ..standing
                        },
                        fields,
                    ) {
                    crate::holds::after_hold(tx, space, artifact, &there.reading.version).await?
                } else {
                    None
                };
                all.push(RuleHere {
                    moved: there.moved,
                    source,
                    unreadable: !there.readable,
                    draft: there.draft,
                    access,
                    may,
                    merges_by_itself: after_hold == Some(MergePlace::Free),
                    merges_after_lower: after_hold == Some(MergePlace::OnOpen),
                    asked_owner: needs_answer,
                    asks_anew: needs_answer && !is_settled(&asked),
                    came_back,
                    rests_until_change,
                    needs: questions.always,
                    asks_to_merge: questions.asks_to_merge,
                    next_try,
                    rule,
                    task: task.clone(),
                    standing,
                    fields: there.reading.fields.clone(),
                });
            }
        }
        Ok(all)
    }

    /// What these may do for a project or task without asking the owner, at an artifact or where none is yet.
    /// `kind` is as it is at that place. Whether anything holds them back now is another question.
    pub async fn without_asking(
        &self,
        space: &str,
        at: RulesFor<'_>,
        kind: (&str, &OfKind),
        whose: &[Who],
    ) -> Result<Vec<(RuleView, RuleQuestions, RuleAccess)>> {
        let mut tx = self.0.begin().await?;
        let rules = rules_for(&mut tx, space, at, kind, whose).await?;
        let access = match at {
            RulesFor::Link(task, id) => {
                crate::artifact_access::read(&mut tx, space, id.unwrap_or_default(), task, kind.1)
                    .await?
            }
            RulesFor::Task(task, Some(id)) => {
                crate::artifact_access::read(&mut tx, space, id, task, kind.1).await?
            }
            RulesFor::Project(_) | RulesFor::Task(_, None) => None,
        };
        let mut all = Vec::new();
        for rule in rules {
            let about = match at {
                RulesFor::Project(project) => About::Project(project),
                RulesFor::Task(task, artifact) | RulesFor::Link(task, artifact) => About::Terms {
                    artifact: artifact.unwrap_or_default(),
                    task,
                },
            };
            let needs =
                rule_questions(&mut tx, space, about, kind, (&rule.action, &rule.choice)).await?;
            let access = decide(kind, &rule.action, &rule.choice, access.as_ref(), None);
            all.push((rule, needs, access));
        }
        Ok(all)
    }

    /// Save an action as running, if the owner's rule allows exactly this now. For a draft that is what
    /// the agent wrote, and otherwise the rule says the input.
    pub async fn begin_by_rule(
        &self,
        space: &str,
        wanted: ByRule<'_>,
        now: i64,
    ) -> Result<Allowed> {
        let mut tx = self.write().await?;
        let (rule, there, _, input, words) = match ready(&mut tx, space, wanted, now).await? {
            Ok(found) => found,
            Err(why) => {
                tx.commit().await?;
                return Ok(Allowed::No(why));
            }
        };
        let started = save(&mut tx, space, wanted, now, rule, there, (input, words)).await?;
        tx.commit().await?;
        Ok(started)
    }

    /// What rules asked the owner first here and nobody answered.
    pub async fn asked_by_rules(&self, space: &str, artifact: &str) -> Result<Vec<AskedByRule>> {
        let all: Vec<(String, Option<i64>, String, String)> = sqlx::query_as(
            "SELECT id, reading, task, action FROM artifact_actions
            WHERE space=? AND artifact=? AND by='rule' AND state='asks'",
        )
        .bind(space)
        .bind(artifact)
        .fetch_all(&self.0)
        .await?;
        let one = |(id, reading, task, action)| AskedByRule {
            question: (id, reading),
            of: (task, action),
        };
        Ok(all.into_iter().map(one).collect())
    }

    /// Rules want what they [asked](Self::asked_by_rules) with these questions no more, except for one that a rule wanted
    /// again since, at another reading. Says whether that took any back.
    pub async fn ask_no_more(
        &self,
        space: &str,
        questions: &[(String, Option<i64>)],
        now: i64,
    ) -> Result<bool> {
        let ended = self
            .change(
                sqlx::query(
                    "UPDATE artifact_actions SET state='outdated',
                    why='What your rule waits for is different now.', ended_at=?
                    WHERE space=? AND json_array(id,reading) IN (SELECT value FROM json_each(?)) AND by='rule' AND state='asks'",
                )
                .bind(now)
                .bind(space)
                .bind(json(&questions)),
            )
            .await?;
        Ok(ended.rows_affected() > 0)
    }

    /// What a rule can ask the owner about first. Whoever changes rules takes their questions back, so these are
    /// looked at again.
    pub async fn artifacts_that_rest(&self, space: &str) -> Result<Vec<String>> {
        sqlx::query_scalar(
            "SELECT l.artifact FROM resting_rules r JOIN artifact_links l
                ON l.space=r.space AND l.task=r.task AND l.ended IS NULL WHERE r.space=?1
            UNION SELECT artifact FROM still_resting WHERE space=?1 AND artifact<>''",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await
    }

    /// Only actions held before a send. A draft still belongs to its run.
    pub async fn stopped_actions(&self, space: &str, project: &str) -> Result<Vec<String>> {
        sqlx::query_scalar(
            "SELECT DISTINCT x.artifact FROM artifact_actions x
            JOIN tasks t ON t.space=x.space AND t.id=x.task
            JOIN artifact_links l ON l.space=x.space AND l.task=x.task AND l.artifact=x.artifact
            WHERE x.space=? AND t.project=? AND x.by='rule' AND (x.state='outdated' OR x.merge_send IN ('stopped','waiting'))
            AND l.ended IS NULL AND l.confirmed=1
            AND NOT EXISTS (SELECT 1 FROM artifact_actions newer WHERE newer.space=x.space
                AND newer.artifact=x.artifact AND newer.action=x.action AND newer.rowid>x.rowid)",
        )
        .bind(space)
        .bind(project)
        .fetch_all(&self.0)
        .await
    }

    /// Preparation consumes no try. A change during a slow read can still stop this operation.
    pub async fn prepare_action(
        &self,
        space: &str,
        wanted: ByRule<'_>,
        now: i64,
    ) -> Result<Option<PreparedAction>> {
        let mut tx = self.write().await?;
        let Ok((rule, there, given, input, words)) = ready(&mut tx, space, wanted, now).await?
        else {
            tx.commit().await?;
            return Ok(None);
        };
        let version = there.reading.version;
        let what = wanted.what;
        let stamp = stamp(&mut tx, space, what, &rule.project).await?;
        let accepted = if crate::holds::merges((&there.kind, wanted.kind), what.action, &input) {
            crate::holds::work_at(&mut tx, space, what.artifact, &version)
                .await?
                .1
        } else {
            None
        };
        tx.commit().await?;
        Ok(Some(PreparedAction {
            artifact: what.artifact.into(),
            action: what.action.into(),
            task: what.task.into(),
            draft: what
                .draft
                .map(|d| (d.id.to_owned(), d.asker, d.worker.clone())),
            kind: wanted.kind.clone(),
            look: wanted.look,
            operation: wanted.operation.into(),
            rule,
            version,
            input,
            given,
            words,
            stamp,
            accepted,
        }))
    }

    pub async fn rule_did_not_start(
        &self,
        space: &str,
        plan: &PreparedAction,
        now: i64,
        why: &str,
        refused: bool,
    ) -> Result<()> {
        let mut tx = self.write().await?;
        plan.stopped(&mut tx, space, now, why, refused).await?;
        tx.commit().await
    }

    pub async fn send_prepared(
        &self,
        space: &str,
        plan: &PreparedAction,
        now: i64,
    ) -> Result<std::result::Result<String, &'static str>> {
        self.before_request(async |tx| {
            let what = plan.what();
            let said = |_: &Values, _: &str| Ok((plan.input.clone(), plan.words.clone()));
            let wanted = ByRule {
                what,
                kind: &plan.kind,
                operation: &plan.operation,
                look: plan.look,
                words: &said,
            };
            let checked = allowed(tx, space, wanted, now).await?;
            if let Err(Not {
                instead: Some(instead),
                why,
            }) = &checked
                && (&instead.version, &instead.input) == (&plan.version, &plan.given)
            {
                let sent = (plan.input.clone(), plan.words.clone());
                ask_owner(tx, space, wanted, instead, sent, now).await?;
                return Ok(Err(match why {
                    NotNow::NeedsPerson(_) => "You chose that this needs a person here.",
                    NotNow::CameBack(_) => BACK,
                    _ => "This waits for you now.",
                }));
            }
            let reason = match checked.map_err(|not| not.why) {
                Ok((_, ref there, _))
                    if crate::holds::merges(
                        (&there.kind, &plan.kind),
                        what.action,
                        &plan.input,
                    ) && crate::holds::work_at(tx, space, what.artifact, &plan.version)
                        .await?
                        .1
                        != plan.accepted =>
                {
                    Merging::REPLACED
                }
                Ok((rule, there, given))
                    if rule == plan.rule
                        && there.reading.version == plan.version
                        && given == plan.given
                        && stamp(tx, space, what, &rule.project).await? == plan.stamp
                        && kind_allowed(tx, space, what.artifact, &plan.kind.digest).await? =>
                {
                    if let Some(d) = what.draft
                        && !may_act(tx, d.worker).await?
                    {
                        "The run that asked for it ended."
                    } else {
                        let started = save(
                            tx,
                            space,
                            wanted,
                            now,
                            rule,
                            there,
                            (plan.input.clone(), plan.words.clone()),
                        )
                        .await?;
                        if let Allowed::Now { id, .. } = started {
                            return Ok(Ok(id));
                        }
                        "Somebody holds this merge, or nobody can tell."
                    }
                }
                Err(NotNow::Rule(No::Unplaced)) => {
                    crate::artifacts::place_rest_in(tx, space, what.artifact)
                        .await?
                        .unwrap_or("The place is unknown.")
                }
                Err(NotNow::Rule(No::Paused)) => "The project is paused.",
                Err(NotNow::NeedsPerson(_)) => "You chose that this needs a person here.",
                Err(NotNow::TaskIsOver) => "The task or its initiative ended.",
                Err(NotNow::CameBack(_)) => BACK,
                Err(NotNow::Rule(No::NotConfirmed)) => "The link is no longer confirmed.",
                Err(NotNow::Rule(No::Draft(_))) => {
                    "It is a draft, or it was one and you did not say yes to what is there now."
                }
                Err(NotNow::Rule(No::Merging(Merging::Held | Merging::HoldUnknown))) => {
                    "Somebody holds this merge, or nobody can tell."
                }
                Err(NotNow::Rule(No::Merging(Merging::OnOpen))) => Merging::ON_OPEN,
                Err(NotNow::Rule(No::Merging(Merging::OnAnother))) => Merging::ON_ANOTHER,
                Err(NotNow::Rule(No::Merging(Merging::Out))) => Merging::OUT,
                Err(NotNow::Rule(No::Merging(Merging::Replaced))) => Merging::REPLACED,
                Err(NotNow::Rule(No::Merging(Merging::Unaccepted))) => Merging::UNACCEPTED,
                Err(NotNow::Rule(No::Merging(Merging::TakenBack))) => "You took this work back.",
                Err(NotNow::Rule(No::Merging(_))) => {
                    "Exactly this commit is not checked and reviewed any more."
                }
                Err(NotNow::Rule(No::OnlyOwner)) => "Only you can end a draft.",
                Err(NotNow::Held(_)) => "Another request is in the way.",
                _ => "The rule, approval or work changed before it could be sent.",
            };
            plan.stopped(tx, space, now, reason, false).await?;
            Ok(Err(reason))
        })
        .await
    }

    /// Record a program that ended without a handoff, including one that
    /// never reached its first question. Never replace a refusal already saved.
    pub async fn merge_interrupted(
        &self,
        space: &str,
        plan: &PreparedAction,
        reserved: Option<&str>,
        why: &str,
        closing: bool,
        now: i64,
    ) -> Result<()> {
        let mut tx = self.write().await?;
        let id = if let Some(id) = reserved {
            if crate::holds::stop_waiting(&mut tx, space, crate::holds::Stop::One(id, why)).await?
                == 0
            {
                return Ok(());
            }
            id.to_owned()
        } else {
            let Some(id) = plan.record_stop(&mut tx, space, now, why, false).await? else {
                return Ok(());
            };
            id
        };
        if !closing
            && match stamp(&mut tx, space, plan.what(), &plan.rule.project).await {
                Ok(current) => current == plan.stamp,
                Err(Error::RowNotFound) => false,
                Err(other) => return Err(other),
            }
            && pace(&mut tx, space, For::Lead(&plan.rule.project), None).await?
                != orchard_core::Pace::Paused
            && merge_gate(
                &mut tx,
                (space, &plan.artifact),
                (&plan.rule.kind, &plan.kind),
                (&plan.action, &plan.given),
                MergeBy::Rule,
            )
            .await?
            .is_none()
        {
            let failures: Option<u32> = sqlx::query_scalar(
                "SELECT failures FROM merge_failures WHERE space=? AND artifact=? AND action=? AND version=?",
            ).bind(space).bind(&plan.artifact).bind(&plan.action).bind(&plan.version).fetch_optional(&mut *tx).await?;
            let again = Again::default();
            let count = (failures.unwrap_or(0) + 1).min(again.tries);
            let next = orchard_core::request::next_try(again, count, now);
            sqlx::query("INSERT INTO merge_failures(space,artifact,action,version,last,failures,next_at)
                VALUES (?,?,?,?,?,?,?) ON CONFLICT(space,artifact,action,version)
                DO UPDATE SET last=excluded.last, failures=excluded.failures, next_at=excluded.next_at
                WHERE merge_failures.next_at IS NOT NULL")
                .bind(space).bind(&plan.artifact).bind(&plan.action).bind(&plan.version)
                .bind(id).bind(count).bind(next).execute(&mut *tx).await?;
        }
        tx.commit().await
    }

    /// A tap can still act in a paused project. It must be the same outstanding operation.
    pub async fn send_tapped(
        &self,
        space: &str,
        id: &str,
        operation: &str,
        kind: &OfKind,
        now: i64,
    ) -> Result<bool> {
        self.before_request(async |tx| {
            let row: Option<(String, String, String, String)> = sqlx::query_as(
                "SELECT a.id,a.kind,x.action,x.input FROM artifact_actions x
                JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
                WHERE x.space=? AND x.id=? AND x.operation=? AND x.state='running'
                AND x.rule IS NULL AND x.digest=? AND x.version=a.version AND a.gone=0
                AND x.permission=(SELECT number FROM kind_yes WHERE space=a.space AND kind=a.kind AND ended_at IS NULL)",
            )
            .bind(space)
            .bind(id)
            .bind(operation)
            .bind(&kind.digest)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((artifact, name, action, input)) = row else {
                return Ok(false);
            };
            let says = values(&input)?;
            let what = (&*action, &says);
            // Only a merge waits for a hold, and not the comment that says why it has to.
            if let Some(why) = merge_gate(
                tx,
                (space, &artifact),
                (&name, kind),
                what,
                MergeBy::Running,
            )
            .await?
            {
                crate::holds::stop_waiting(
                    tx,
                    space,
                    crate::holds::Stop::One(id, gate_reason(why)),
                )
                .await?;
                return Ok(false);
            }
            if !kind_allowed(tx, space, &artifact, &kind.digest).await?
                || overrides::counts(tx, space, &name).await?.unwrap_or(0) != kind.over
                || crate::artifact_actions::only_archived(&mut *tx, space, &artifact).await?
            {
                return Ok(false);
            }
            if let Some(outcome) = kind.later(&action)
                && requests_outside::held(tx, space, &artifact, outcome)
                    .await?
                    .is_some()
            {
                return Ok(false);
            }
            sqlx::query("UPDATE artifact_actions SET decided_at=? WHERE space=? AND id=?")
                .bind(now)
                .bind(space)
                .bind(id)
                .execute(tx)
                .await?;
            Ok(true)
        })
        .await
    }

    /// Last permission, after the source checked its labels or just before starting a program that
    /// never asks. A hold and this handoff are ordered by the same write lock.
    pub async fn may_still_merge(
        &self,
        space: &str,
        id: &str,
        operation: &str,
        kind: &OfKind,
        prepared: Option<&PreparedAction>,
    ) -> Result<Result<(), &'static str>> {
        self.before_request(async |tx| {
            let answer = last_permission(tx, space, id, operation, kind, prepared).await?;
            if let Err(why) = answer {
                crate::holds::stop_waiting(tx, space, crate::holds::Stop::One(id, why)).await?;
            } else if !finish_attempt(tx, space, id, true).await? {
                return Ok(Err("This merge is no longer waiting."));
            }
            Ok(answer)
        })
        .await
    }

    /// Its next try is due, and this is in its way. That passes, or it is the end. Says whether
    /// anything is different now, so not if somebody else said it or another request took its place.
    pub async fn next_try_waits(
        &self,
        space: &str,
        here: &RuleHere,
        artifact: &str,
        unmet: Unmet,
        now: i64,
    ) -> Result<bool> {
        let Some(request) = &here.next_try else {
            return Ok(false);
        };
        let mut tx = self.write().await?;
        let there = known(&mut tx, space, artifact).await?;
        // Whatever is different since then, the next look sees it.
        let is_same = there.is_some_and(|there| there.reading.fields == here.fields);
        let place = (space, artifact);
        let changed =
            is_same && requests_outside::cannot_ask(&mut tx, place, request, unmet, now).await?;
        tx.commit().await?;
        Ok(changed)
    }
}

fn gate_reason(reason: Refusal) -> &'static str {
    match reason {
        Refusal::BelowNotMerged(_) => Merging::ON_OPEN,
        Refusal::Held => "Somebody holds this merge.",
        Refusal::HoldUnknown => "Orchard could not tell whether somebody holds this merge.",
        _ => "The work changed before this merge could be sent.",
    }
}

async fn last_permission(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    operation: &str,
    kind: &OfKind,
    prepared: Option<&PreparedAction>,
) -> Result<Result<(), &'static str>> {
    type Row = (String, String, String, String, String, bool, Option<String>);
    let row: Option<Row> = sqlx::query_as(
        "SELECT a.id,a.kind,x.action,x.input,x.version,x.rule IS NOT NULL,x.task
            FROM artifact_actions x JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
            WHERE x.space=? AND x.id=? AND x.operation=? AND x.state='running' AND x.digest=?
            AND x.version=a.version AND a.gone=0 AND x.merge_send='waiting'
            AND NOT EXISTS (SELECT 1 FROM merge_yes y WHERE y.space=x.space
                AND (y.ready_action=x.id OR y.merge_action=x.id))",
    )
    .bind(space)
    .bind(id)
    .bind(operation)
    .bind(&kind.digest)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((artifact, name, action, input, version, by_rule, task)) = row else {
        return Ok(Err(
            "The approval or the work changed before this merge could be sent.",
        ));
    };
    let (says, here) = (values(&input)?, (space, &*artifact));
    let (of_kind, what) = ((&*name, kind), (&*action, &says));
    let by = if by_rule {
        MergeBy::Rule
    } else {
        MergeBy::Running
    };
    if let Some(reason) = merge_gate(tx, here, of_kind, what, by).await? {
        return Ok(Err(gate_reason(reason)));
    }
    if !kind_allowed(tx, space, &artifact, &kind.digest).await?
        || overrides::counts(tx, space, &name).await?.unwrap_or(0) != kind.over
        || crate::artifact_actions::only_archived(&mut *tx, space, &artifact).await?
    {
        return Ok(Err(
            "The approval or the work changed before this merge could be sent.",
        ));
    }
    if by_rule {
        if let Some(why) = crate::artifacts::place_rest_in(tx, space, &artifact).await? {
            return Ok(Err(why));
        }
        let now = says_now(tx, space, &artifact).await?;
        let (free, _) = merging(tx, here, of_kind, what, (&version, &now)).await?;
        match free {
            Merging::Free => {}
            Merging::Held => return Ok(Err("Somebody holds this merge.")),
            Merging::HoldUnknown => {
                return Ok(Err(
                    "Orchard could not tell whether somebody holds this merge.",
                ));
            }
            Merging::OnOpen => return Ok(Err(Merging::ON_OPEN)),
            Merging::OnAnother => return Ok(Err(Merging::ON_ANOTHER)),
            Merging::Out => return Ok(Err(Merging::OUT)),
            Merging::Opposed => return Ok(Err("Somebody may still want changes in this commit.")),
            Merging::Unchecked => return Ok(Err("This commit needs to pass its checks.")),
            Merging::Sending => return Ok(Err("Orchard is still checking what reached GitHub.")),
            Merging::Replaced => return Ok(Err(Merging::REPLACED)),
            Merging::Unaccepted => return Ok(Err(Merging::UNACCEPTED)),
            Merging::TakenBack => return Ok(Err("You took this work back.")),
            Merging::Unreviewed => return Ok(Err(Merging::UNREVIEWED)),
            Merging::NeedsApproval => return Ok(Err("This commit still needs a review.")),
        }
        let reserved: Option<String> = sqlx::query_scalar(
            "SELECT json_extract(merge_grounds,'$[1]') FROM artifact_actions WHERE space=? AND id=?"
        ).bind(space).bind(id).fetch_one(&mut *tx).await?;
        let current = crate::holds::work_at(tx, space, &artifact, &version)
            .await?
            .1;
        if reserved != current.as_ref().map(json) {
            return Ok(Err(Merging::REPLACED));
        }
        let Some(task) = task else {
            return Ok(Err("The task is gone."));
        };
        let Some(project) = project_of(tx, space, &task).await? else {
            return Ok(Err("The project is gone."));
        };
        if pace(tx, space, For::Lead(&project), None).await? == orchard_core::Pace::Paused {
            return Ok(Err("The project is paused."));
        }
        let at = (space, &*artifact, &*action);
        if needs(tx, at, (&task, &says), of_kind).await?.is_some() {
            return Ok(Err("You chose that this needs a person here."));
        }
        if crate::drafted::drafted(tx, space, &artifact, kind).await? != Drafted::No {
            return Ok(Err(
                "It is a draft, or it was one and you did not say yes to what is there now.",
            ));
        }
        if let Some(plan) = prepared {
            let place = Place {
                space,
                project: &plan.rule.project,
                task: &task,
                artifact: &artifact,
                action: &action,
            };
            if plan.operation != operation
                || plan.task != task
                || plan.artifact != artifact
                || is_over(tx, space, (&task, &artifact), plan.rule.choice.who).await?
                || counts(tx, place, &name, kind).await?.as_ref() != Some(&plan.rule)
                || stamp(tx, space, plan.what(), &plan.rule.project).await? != plan.stamp
            {
                return Ok(Err(
                    "The approval or the work changed before this merge could be sent.",
                ));
            }
            if let Some(draft) = plan.what().draft
                && !may_act(tx, draft.worker).await?
            {
                return Ok(Err(
                    "The approval or the work changed before this merge could be sent.",
                ));
            }
        }
    }
    Ok(Ok(()))
}

pub struct PreparedAction {
    artifact: String,
    action: String,
    task: String,
    draft: Option<(String, Asker, Worker)>,
    kind: OfKind,
    look: i64,
    operation: String,
    rule: RuleView,
    given: Values,
    words: ActionWords,
    stamp: (String, i64, i64, i64),
    accepted: Option<(String, String)>,
    pub version: String,
    pub input: Values,
}

impl PreparedAction {
    pub fn kind(&self) -> &OfKind {
        &self.kind
    }

    fn what(&self) -> ToActFor<'_> {
        ToActFor {
            artifact: &self.artifact,
            action: &self.action,
            task: &self.task,
            draft: self.draft.as_ref().map(|(id, asker, worker)| Draft {
                id,
                asker: *asker,
                worker,
            }),
        }
    }

    async fn stopped(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
        now: i64,
        reason: &str,
        refused: bool,
    ) -> Result<()> {
        if let Some((id, _, _)) = &self.draft {
            sqlx::query(
                "UPDATE artifact_actions SET says=? WHERE space=? AND id=? AND state='asks'",
            )
            .bind(reason)
            .bind(space)
            .bind(id)
            .execute(tx)
            .await?;
        } else {
            self.record_stop(tx, space, now, reason, refused).await?;
        }
        Ok(())
    }

    async fn record_stop(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
        now: i64,
        reason: &str,
        refused: bool,
    ) -> Result<Option<String>> {
        let id = new_id(tx, "x").await?;
        let saved = sqlx::query("INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,task,at,ended_at,says,operation,decided_by,rule,decided_at)
                SELECT ?,?,?,?,?,?,?,?,?,'rule',?,?,?,?,?,?,?,? WHERE EXISTS(SELECT 1 FROM tasks WHERE space=? AND id=?)
                AND EXISTS(SELECT 1 FROM artifacts WHERE space=? AND id=?)")
                .bind(space).bind(&id).bind(&self.artifact).bind(&self.action).bind(values_json(&self.input)).bind(&self.version)
                .bind(&self.kind.digest).bind(json(&self.words)).bind(if refused {"refused"} else {"outdated"})
                .bind(&self.task).bind(now).bind(now).bind(reason)
                .bind(refused.then_some(&self.operation)).bind(refused.then_some(&self.rule.by))
                .bind(refused.then_some(&self.rule.says)).bind(refused.then_some(now))
                .bind(space).bind(&self.task).bind(space).bind(&self.artifact).execute(tx).await?;
        Ok((saved.rows_affected() == 1).then_some(id))
    }
}

async fn stamp(
    tx: &mut SqliteConnection,
    space: &str,
    what: ToActFor<'_>,
    project: &str,
) -> Result<(String, i64, i64, i64)> {
    sqlx::query_as("SELECT l.id,l.number,coalesce((SELECT max(number) FROM pauses WHERE space=?1 AND project=?4),0),
        coalesce((SELECT number FROM kind_yes WHERE space=?1 AND kind=a.kind AND ended_at IS NULL),0)
        FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
        WHERE l.space=?1 AND l.artifact=?2 AND l.task=?3 AND l.ended IS NULL")
        .bind(space).bind(what.artifact).bind(what.task).bind(project).fetch_one(tx).await
}

pub(crate) async fn kind_allowed(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    digest: &str,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM artifacts a JOIN kind_yes y USING(space,kind)
        WHERE a.space=? AND a.id=? AND y.ended_at IS NULL AND y.digest=?)",
    )
    .bind(space)
    .bind(artifact)
    .bind(digest)
    .fetch_one(tx)
    .await
}

type Ready = (RuleView, Now, Values, Values, ActionWords);

async fn ready(
    tx: &mut SqliteConnection,
    space: &str,
    wanted: ByRule<'_>,
    now: i64,
) -> Result<std::result::Result<Ready, NotNow>> {
    if let Some(draft) = wanted.what.draft
        && !may_act(tx, draft.worker).await?
    {
        return Ok(Err(NotNow::Fenced));
    }
    let found = allowed(tx, space, wanted, now).await?;
    if let Err(Not {
        instead: Some(instead),
        ..
    }) = &found
        && let Ok(sent) = (wanted.words)(&instead.input, &instead.version)
    {
        ask_owner(tx, space, wanted, instead, sent, now).await?;
    }
    let found = found
        .map_err(|not| not.why)
        .and_then(|(rule, there, given)| {
            let (input, words) =
                (wanted.words)(&given, &there.reading.version).map_err(NotNow::Input)?;
            Ok((rule, there, given, input, words))
        });
    if let Err(why) = &found
        && wanted.what.draft.is_none()
        && why.passes()
    {
        let place = (space, wanted.what.artifact, wanted.what.action);
        if let Some(one) = requests_outside::due(tx, place, now).await? {
            requests_outside::cannot_ask(
                tx,
                (space, wanted.what.artifact),
                &one,
                Unmet::Passes,
                now,
            )
            .await?;
        }
    }
    Ok(found)
}

async fn save(
    tx: &mut SqliteConnection,
    space: &str,
    wanted: ByRule<'_>,
    now: i64,
    rule: RuleView,
    there: Now,
    (input, words): (Values, ActionWords),
) -> Result<Allowed> {
    let version = there.reading.version.clone();
    let artifact = wanted.what.artifact;
    let start = Start {
        space,
        artifact,
        kind: (&there.kind, wanted.kind),
        version: &version,
        action: wanted.what.action,
        input: &input,
        runs: wanted
            .kind
            .acts
            .get(wanted.what.action)
            .map(|act| act.runs.as_str()),
        words: &words,
        operation: wanted.operation,
        owner: &rule.by,
        proposal: wanted.what.draft.map(|draft| draft.id),
        again_of: None,
        rule: Some((wanted.what.task, &rule.says)),
    };
    let id = match start.begin(tx, MergeBy::Rule, now).await? {
        Ok(id) => id,
        Err(Refusal::Outdated) => return Ok(Allowed::No(NotNow::Outdated)),
        Err(no) => {
            let why = match no {
                Refusal::Held => Merging::Held,
                Refusal::HoldUnknown => Merging::HoldUnknown,
                Refusal::BelowNotMerged(_) => Merging::OnOpen,
                _ => return Ok(Allowed::No(NotNow::Outdated)),
            };
            return Ok(Allowed::No(NotNow::Rule(No::Merging(why))));
        }
    };
    if wanted.what.draft.is_none() {
        let grounds = rule.choice.grounds(&wanted.kind.fields, &there.reading);
        keep_grounds(tx, space, &id, &grounds).await?;
    }
    // The same head can come back with another acceptance. A reservation
    // is for this sending and result, even while it waits in the Host.
    if crate::holds::merges((&there.kind, wanted.kind), wanted.what.action, &input)
        && let Some(pair) = crate::holds::work_at(tx, space, artifact, &version)
            .await?
            .1
    {
        sqlx::query(
            "UPDATE artifact_actions SET merge_grounds=json_array(json(merge_grounds),?)
              WHERE space=? AND id=? AND merge_send='waiting'",
        )
        .bind(json(&pair))
        .bind(space)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(outcome) = wanted.kind.later(wanted.what.action) {
        let here = (space, artifact, wanted.what.action);
        let by_itself = match rule.choice.who {
            Who::ByItself => Some(rule),
            _ => rule_by_itself(tx, here, wanted.kind).await?,
        };
        let bound = Bound::to(tx, here, wanted.kind, by_itself.as_ref()).await?;
        requests_outside::begin(tx, space, &id, outcome, &bound, false).await?;
    }
    Ok(Allowed::Now { id, version, input })
}

pub(crate) struct LinkedRule {
    pub project: String,
    pub rule: Option<RuleView>,
    pub confirmed: bool,
    pub stopped: bool,
    pub back: Option<i64>,
}

/// A stopped task still has its rule. Only a confirmed link can use one.
pub(crate) async fn linked_rules(
    tx: &mut SqliteConnection,
    (space, artifact, action): (&str, &str, &str),
    of_kind: Option<&OfKind>,
) -> Result<Vec<LinkedRule>> {
    let tasks = sqlx::query(
        "SELECT l.task, t.project, a.kind, l.confirmed, r.at FROM artifact_links l
        JOIN tasks t ON t.space=l.space AND t.id=l.task
        JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
        LEFT JOIN resting_rules r ON r.space=l.space AND r.task=l.task
        WHERE l.space=? AND l.artifact=? AND l.ended IS NULL ORDER BY l.at, l.id",
    )
    .bind(space)
    .bind(artifact)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = Vec::new();
    for row in tasks {
        let task = row.try_get("task")?;
        let kind = row.try_get("kind")?;
        let project = row.try_get("project")?;
        let place = Place {
            space,
            project,
            task,
            artifact,
            action,
        };
        let rule = match of_kind {
            Some(known) => counts(tx, place, kind, known).await?,
            None => project_rule(tx, place, kind).await?,
        };
        all.push(LinkedRule {
            rule,
            project: project.into(),
            confirmed: row.try_get("confirmed")?,
            stopped: is_over(tx, space, (task, artifact), Who::ByItself).await?,
            back: row.try_get("at")?,
        });
    }
    Ok(all)
}

pub(crate) async fn rule_by_itself(
    tx: &mut SqliteConnection,
    here: (&str, &str, &str),
    kind: &OfKind,
) -> Result<Option<RuleView>> {
    let all = linked_rules(tx, here, Some(kind)).await?;
    Ok(all
        .into_iter()
        .filter(|link| link.confirmed && !link.stopped)
        .filter_map(|link| link.rule)
        .find(|rule| rule.choice.who == Who::ByItself))
}

/// One action at one artifact, for one of its tasks.
#[derive(Clone, Copy)]
struct Place<'a> {
    space: &'a str,
    project: &'a str,
    task: &'a str,
    artifact: &'a str,
    action: &'a str,
}

// Proof for an automatic merge is not needed to ask the owner about a
// possible bot command. Holds, other blockers and the send itself still count.
fn for_question(mut standing: Standing, access: RuleAccess) -> Standing {
    use Merging::*;
    if let RuleAccess::PossibleMerge {
        before_approval: false,
    } = access
    {
        match standing.merging {
            Unchecked | Unreviewed | NeedsApproval | Opposed => standing.merging = Free,
            Free | Held | HoldUnknown | OnOpen | Out | OnAnother | TakenBack | Replaced
            | Unaccepted | Sending => {}
        }
    }
    standing
}

async fn allowed(
    tx: &mut SqliteConnection,
    space: &str,
    wanted: ByRule<'_>,
    now: i64,
) -> Result<std::result::Result<(RuleView, Now, Values), Not>> {
    let who = match wanted.what.draft {
        None => Who::ByItself,
        Some(draft) if draft.asker == Asker::Lead => Who::Lead,
        Some(_) => Who::Worker,
    };
    let of = (wanted.what.task, wanted.what.artifact);
    let is_over = is_over(tx, space, of, who).await?;
    let project = project_of(tx, space, wanted.what.task).await?;
    let Some(project) = project.filter(|_| !is_over) else {
        return Ok(Err(NotNow::TaskIsOver.into()));
    };
    let there = known(tx, space, wanted.what.artifact).await?;
    let Some(there) = there.filter(|there| there.readable) else {
        return Ok(Err(NotNow::Unknown.into()));
    };
    if there.draft.was && !there.draft.given {
        // A task can leave an initiative and come back. Once a rule found other
        // terms, returning to the same ones must not restore the yes.
        crate::drafted::end_changed_terms(tx, space, wanted.what.artifact).await?;
    }
    if there.look != wanted.look {
        return Ok(Err(NotNow::NotLooked.into()));
    }
    if is_moved(tx, space, wanted.what.artifact).await? {
        return Ok(Err(NotNow::HasSchedule.into()));
    }
    let place = Place {
        space,
        project: &project,
        task: wanted.what.task,
        artifact: wanted.what.artifact,
        action: wanted.what.action,
    };
    let over = overrides::counts(tx, space, &there.kind).await?;
    if over.unwrap_or(0) != wanted.kind.over {
        return Ok(Err(NotNow::Outdated.into()));
    }
    let not_theirs = Err(NotNow::Rule(No::NotTheirs).into());
    let Some(rule) = counts(tx, place, &there.kind, wanted.kind).await? else {
        return Ok(not_theirs);
    };
    let unsure: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM open_actions WHERE space=? AND artifact=? AND action=?
            AND state IN ('running','unsure','asked'))",
    )
    .bind(space)
    .bind(wanted.what.artifact)
    .bind(wanted.what.action)
    .fetch_one(&mut *tx)
    .await?;
    if unsure {
        return Ok(Err(NotNow::Unsure.into()));
    }
    // It went to the owner because the task came back. An agent that says the same again does not take it from them.
    let mut is_left = false;
    let here = (space, place.artifact, place.action);
    let (asker, wants) = match wanted.what.draft {
        None => (Asker::Orchard, Values::new()),
        Some(Draft {
            id: draft, asker, ..
        }) => {
            let found: Option<(String, i64, bool)> = sqlx::query_as(
                "SELECT input, reading, rests IS NOT NULL FROM artifact_actions WHERE space=? AND id=? AND state='asks'
                AND artifact=? AND action=? AND version=? AND task=?",
            )
            .bind(space)
            .bind(draft)
            .bind(wanted.what.artifact)
            .bind(wanted.what.action)
            .bind(&there.reading.version)
            .bind(wanted.what.task)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((input, reading, was_left)) = found else {
                return Ok(Err(NotNow::Outdated.into()));
            };
            is_left = was_left;
            if done_since(tx, space, place.artifact, place.action, reading).await? {
                return Ok(Err(NotNow::DoneMeanwhile.into()));
            }
            let mut wants = values(&input)?;
            if let Some(act) = wanted.kind.acts.get(place.action) {
                wants.retain(|name, _| !act.fixed.contains_key(name));
            }
            // Whatever else is in its way: the owner has it by now, and that stays so.
            let of_kind = (&*there.kind, wanted.kind);
            let kept = needs(tx, here, (place.task, &wants), of_kind).await?;
            if keep_draft(tx, space, draft, kept.is_some()).await? && kept.is_none() {
                return Ok(Err(NotNow::AskedOwner.into()));
            }
            (asker, wants)
        }
    };
    let because = match wanted.what.draft {
        None => {
            let what = (ByItself::Act(place.artifact, place.action), rule.number);
            still_asks(tx, space, place.task, what).await?
        }
        Some(_) => came_back(tx, space, place.task).await?,
    };
    let of = (place.task, &*rule.says);
    let asked = match wanted.what.draft {
        None => asked_owner(tx, here, &there.reading.version, of).await?,
        Some(_) => vec![],
    };
    if is_left && because.is_none() || is_settled(&asked) {
        return Ok(Err(NotNow::AskedOwner.into()));
    }
    let says = match wanted.what.draft {
        None => rule.choice.says_already(),
        Some(_) => wants.clone(),
    };
    let (standing, _) = standing(tx, place, (&rule, &says), &there, wanted.kind, now).await?;
    let outcome = wanted.kind.later(place.action);
    let part = outcome.and_then(|one| one.later.part.as_deref());
    let fields = &there.reading.fields;
    let of_kind = (&*there.kind, wanted.kind);
    let access =
        crate::artifact_access::read(tx, space, place.artifact, place.task, wanted.kind).await?;
    let check = if wanted.what.draft.is_none() && standing.merging != Merging::Free {
        for_question(
            standing,
            decide(of_kind, place.action, &rule.choice, access.as_ref(), None),
        )
    } else {
        standing
    };
    let input = match rule.choice.allows(asker, &wants, fields, check, part) {
        Ok(input) => input,
        Err(no) => return Ok(Err(NotNow::Rule(no).into())),
    };
    if let Some(outcome) = outcome
        && let Some(held) = requests_outside::held(tx, space, place.artifact, outcome).await?
    {
        return Ok(Err(NotNow::Held(held).into()));
    }
    if !asked.is_empty()
        && let Ok((sent, _)) = (wanted.words)(&input, &there.reading.version)
    {
        let sent = values_json(&sent);
        if let Some(same) = asked.iter().find(|one| one.input == sent) {
            // What was read since makes no difference to it.
            sqlx::query(
                "UPDATE artifact_actions SET reading=(SELECT reading FROM artifacts WHERE space=?1 AND id=?3)
                WHERE space=?1 AND id=?2",
            )
            .bind(space)
            .bind(&same.id)
            .bind(place.artifact)
            .execute(&mut *tx)
            .await?;
            wants_other(tx, space, wanted.what, &same.id, now).await?;
            return Ok(Err(NotNow::AskedOwner.into()));
        }
    }
    // A task that came back can be the first to ask about an action shared with other
    // tasks. Keep both reasons so that a task that never went away cannot send it either.
    let needs = needs(tx, here, (place.task, &input), of_kind).await?;
    let kept = asked.iter().any(|one| one.kept)
        || (wanted.what.draft.is_none() && took_it_back(tx, here, &there.reading.version).await?);
    if let Some(because) = because {
        return Ok(Err(Not {
            why: NotNow::CameBack(because),
            instead: Some(Instead {
                why: because.says().into(),
                only_link: false,
                kept: needs.is_some() || kept,
                rule: rule.says,
                version: there.reading.version,
                input,
            }),
        }));
    }
    if let Some(needs) = needs {
        // Only a rule's own question can lapse. A draft, a previous question or a
        // setting on a confirmed link still needs its own answer.
        let only_link = !kept
            && wanted.what.draft.is_none()
            && needs.action == Action::Merge
            && needs_at(
                tx,
                space,
                About::Terms {
                    artifact: place.artifact,
                    task: place.task,
                },
                what_it_is(of_kind, place.action, &input),
            )
            .await?
            .is_none();
        return Ok(Err(Not {
            instead: Some(Instead {
                only_link,
                why: needs.says(),
                rule: rule.says,
                kept: true,
                version: there.reading.version,
                input,
            }),
            why: NotNow::NeedsPerson(Box::new(needs)),
        }));
    }
    if kept {
        return Ok(Err(Not {
            instead: Some(Instead {
                rule: rule.says,
                kept: true,
                only_link: false,
                why: "You were asked about this before, and have not answered.".into(),
                version: there.reading.version,
                input,
            }),
            why: NotNow::AskedOwner,
        }));
    }
    let decision = decide(
        of_kind,
        place.action,
        &rule.choice,
        access.as_ref(),
        Some(&input),
    );
    if let Some(reason) = decision.asks_once() {
        if wanted.what.draft.is_some() {
            return Ok(not_theirs);
        }
        return Ok(Err(Not {
            instead: Some(Instead {
                only_link: false,
                rule: rule.says,
                kept: true,
                why: reason.into(),
                version: there.reading.version,
                input,
            }),
            why: if matches!(decision, RuleAccess::Ended(_)) {
                NotNow::NeedsAccess
            } else {
                NotNow::AskedOwner
            },
        }));
    }
    if decision == RuleAccess::Owner && wanted.what.draft.is_some() {
        return Ok(not_theirs);
    }
    if decision != RuleAccess::Allowed {
        return Ok(Err(NotNow::NeedsAccess.into()));
    }
    if standing.merging != Merging::Free {
        return Ok(Err(NotNow::Rule(No::Merging(standing.merging)).into()));
    }
    Ok(Ok((rule, there, input)))
}

const BACK: &str = "The task came back, so your rules ask you first.";

/// Why nothing happens now.
struct Not {
    why: NotNow,
    /// What the owner can do instead, because only this keeps the rule from it.
    instead: Option<Instead>,
}

struct Instead {
    only_link: bool,
    why: String,
    kept: bool,
    /// The words of the rule.
    rule: String,
    version: String,
    input: Values,
}

impl From<NotNow> for Not {
    fn from(why: NotNow) -> Self {
        Self { why, instead: None }
    }
}

/// All that this action of an artifact type counts as, see [`Does::all`].
pub(crate) fn what_it_is(kind: (&str, &OfKind), action: &str, says: &Values) -> Vec<Action> {
    effects(kind, action, says, None)
}

pub(crate) fn what_rule_covers(kind: (&str, &OfKind), rule: &RuleView) -> Vec<Action> {
    effects(
        kind,
        &rule.action,
        &rule.choice.says_already(),
        Some(&rule.choice),
    )
}

fn effects(
    (name, kind): (&str, &OfKind),
    action: &str,
    says: &Values,
    choice: Option<&Choice>,
) -> Vec<Action> {
    let (act, none) = (kind.acts.get(action), Values::new());
    let does = Does {
        kind: name,
        name: action,
        runs: act.map_or(action, |act| &act.runs),
        later: kind.later(action).map(|one| &one.later),
        share: kind.share.as_ref(),
        said: [act.map_or(&none, |act| &act.fixed), says],
    };
    let mut all = match choice {
        Some(choice) => does.for_choice(choice),
        None => does.all(),
    };
    if act.is_some_and(|one| one.effect == Effect::Merge) && !all.contains(&Action::Merge) {
        all.push(Action::Merge);
    }
    if !all.is_empty()
        && let Some(act) = act
    {
        if kind.ends_draft(&act.runs) {
            all.push(Action::Ready);
        } else if act.effect != Effect::Merge && !all.contains(&Action::Flag) {
            all.push(if crate::artifact_access::plain_words(kind, action, says) {
                Action::Comment
            } else {
                Action::Change
            });
        }
    }
    all
}

/// What the page can promise about every use of a rule. The terms of a draft
/// also cover the actions that depend on the words an agent supplies later.
pub(crate) async fn rule_questions(
    tx: &mut SqliteConnection,
    space: &str,
    about: About<'_>,
    kind: (&str, &OfKind),
    (action, choice): (&str, &Choice),
) -> Result<RuleQuestions> {
    let fixed = what_it_is(kind, action, &choice.says_already());
    let always = needs_at(tx, space, about, fixed).await?;
    let asks_to_merge = always.is_none()
        && choice.leaves_open()
        && held(tx, space, Action::Merge, about).await?.is_some();
    Ok(RuleQuestions {
        always,
        asks_to_merge,
    })
}

pub(crate) async fn needs_at(
    tx: &mut SqliteConnection,
    space: &str,
    about: About<'_>,
    actions: Vec<Action>,
) -> Result<Option<NeedsPerson>> {
    let mut all = Vec::new();
    for one in actions {
        all.extend(held(tx, space, one, about).await?);
    }
    Ok(strictest(all.into_iter().map(|one| (one.level, one))).map(|(_, one)| one))
}

/// Questions to the owner from before Orchard wrote down what they do. Only their artifact type can tell all of it.
pub(crate) async fn name_older(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    kind: &OfKind,
) -> Result<()> {
    let older: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT x.id, a.kind, x.action, x.input FROM artifact_actions x
        JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
        WHERE x.space=? AND x.artifact=? AND x.state='asks' AND x.does IS NULL AND x.digest=?",
    )
    .bind(space)
    .bind(artifact)
    .bind(&kind.digest)
    .fetch_all(&mut *tx)
    .await?;
    for (id, name, action, input) in older {
        let does = what_it_is((&name, kind), &action, &values(&input)?);
        let does: Vec<_> = does.into_iter().map(Action::name).collect();
        sqlx::query("UPDATE artifact_actions SET does=? WHERE space=? AND id=?")
            .bind(json(&does))
            .bind(space)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

async fn needs(
    tx: &mut SqliteConnection,
    (space, artifact, action): (&str, &str, &str),
    (task, says): (&str, &Values),
    kind: (&str, &OfKind),
) -> Result<Option<NeedsPerson>> {
    let about = About::Artifact { artifact, task };
    needs_at(tx, space, about, what_it_is(kind, action, says)).await
}

/// A question of a rule that waits for the owner.
#[derive(Clone, Debug)]
pub struct AskedByRule {
    /// Its ID, and the reading at which a rule wanted it last.
    pub question: (String, Option<i64>),
    /// Its task and its action.
    pub of: (String, String),
}

/// One time that a rule asked the owner.
struct AskedOnce {
    id: String,
    input: String,
    /// Nothing new was read since, so the rule wants the same.
    is_fresh: bool,
    /// The owner did not answer it so far.
    is_open: bool,
    /// A personal setting applies across every task that shares the artifact.
    kept: bool,
}

/// Whether they say all about what the rule wants now. Beside a newer no, a question from before can still be there.
fn is_settled(asked: &[AskedOnce]) -> bool {
    asked.iter().any(|one| one.is_fresh) && !asked.iter().any(|one| one.is_open && !one.is_fresh)
}

/// What this rule would do by itself for this version and is with the owner for this task, or they said no to it.
/// That no counts for each task of the project, also for one that never went: it is the same thing.
async fn asked_owner(
    tx: &mut SqliteConnection,
    (space, artifact, action): (&str, &str, &str),
    version: &str,
    (task, rule): (&str, &str),
) -> Result<Vec<AskedOnce>> {
    let asked: Vec<(String, String, bool, bool, bool)> = sqlx::query_as(
        "SELECT x.id, x.input, x.reading IS a.reading, x.state='asks', x.kept AND NOT x.only_link FROM artifact_actions x
            JOIN tasks t ON t.space=x.space AND t.id=x.task
            JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
            WHERE x.space=? AND x.artifact=? AND x.action=? AND x.version=? AND x.by='rule'
            AND (x.kept=1 AND x.state IN ('asks','declined')
                OR x.rests=?5 AND (x.state='asks' AND x.task=?6 OR x.state='declined'
                    AND t.project=(SELECT project FROM tasks WHERE space=x.space AND id=?6)))",
    )
    .bind(space)
    .bind(artifact)
    .bind(action)
    .bind(version)
    .bind(rule)
    .bind(task)
    .fetch_all(tx)
    .await?;
    Ok(asked
        .into_iter()
        .map(|(id, input, is_fresh, is_open, kept)| AskedOnce {
            id,
            input,
            is_fresh,
            is_open,
            kept,
        })
        .collect())
}

/// At an earlier reading of the same version the rule asked about something else than this one. If this is a no, that
/// counts for each task of the project, and so does the end of what the same rule asked there.
async fn wants_other(
    tx: &mut SqliteConnection,
    space: &str,
    of: ToActFor<'_>,
    this: &str,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE artifact_actions SET state='outdated', why='Your rule wants something else now.', ended_at=?1
        WHERE space=?2 AND artifact=?3 AND action=?4 AND by='rule' AND state='asks' AND id<>?6 AND (task=?5
            OR rests=(SELECT rests FROM artifact_actions WHERE space=?2 AND id=?6 AND state='declined')
                AND task IN (SELECT t.id FROM tasks t JOIN tasks o ON o.space=t.space AND o.project=t.project
                    WHERE o.space=?2 AND o.id=?5))",
    )
    .bind(now)
    .bind(space)
    .bind(of.artifact)
    .bind(of.action)
    .bind(of.task)
    .bind(this)
    .execute(tx)
    .await?;
    Ok(())
}

/// Whether the newest question of the rule about this version went away without an answer, such as when
/// one look could not read it. Then the owner is asked again, also if it needs no person any more.
async fn took_it_back(
    tx: &mut SqliteConnection,
    (space, artifact, action): (&str, &str, &str),
    version: &str,
) -> Result<bool> {
    let newest: Option<bool> = sqlx::query_scalar(
        "SELECT kept=1 AND NOT only_link AND by='rule' AND state='outdated' FROM artifact_actions
        WHERE space=? AND artifact=? AND action=? AND version=?
        AND merge_send IS NOT 'stopped'
        -- What an agent only proposes answers nothing.
        AND (by='rule' OR state NOT IN ('asks','declined','outdated'))
        ORDER BY rowid DESC LIMIT 1",
    )
    .bind(space)
    .bind(artifact)
    .bind(action)
    .bind(version)
    .fetch_optional(tx)
    .await?;
    Ok(newest == Some(true))
}

/// Whether what an agent proposed is with the owner because a person has to do it, now or before.
async fn keep_draft(
    tx: &mut SqliteConnection,
    space: &str,
    draft: &str,
    now: bool,
) -> Result<bool> {
    sqlx::query_scalar(
        "UPDATE artifact_actions SET kept=max(kept,?) WHERE space=? AND id=? RETURNING kept",
    )
    .bind(now)
    .bind(space)
    .bind(draft)
    .fetch_one(tx)
    .await
}

/// A rule would do this now, so its exact words wait for the tap of the owner.
async fn ask_owner(
    tx: &mut SqliteConnection,
    space: &str,
    wanted: ByRule<'_>,
    instead: &Instead,
    (input, words): (Values, ActionWords),
    now: i64,
) -> Result<()> {
    if let Some(draft) = wanted.what.draft {
        if instead.kept {
            return Ok(());
        }
        sqlx::query("UPDATE artifact_actions SET rests=? WHERE space=? AND id=? AND state='asks'")
            .bind(&instead.rule)
            .bind(space)
            .bind(draft.id)
            .execute(tx)
            .await?;
        return Ok(());
    }
    wants_other(tx, space, wanted.what, "", now).await?;
    let id = new_id(tx, "x").await?;
    let name: String = sqlx::query_scalar("SELECT kind FROM artifacts WHERE space=? AND id=?")
        .bind(space)
        .bind(wanted.what.artifact)
        .fetch_one(&mut *tx)
        .await?;
    let does = what_it_is((&name, wanted.kind), wanted.what.action, &input).into_iter();
    let does: Vec<_> = does.map(Action::name).collect();
    sqlx::query(
        "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,
            task,at,why,rests,reading,kept,only_link,does)
        SELECT ?1,?2,id,?4,?5,?6,?7,?8,'asks','rule',?9,?10,?11,?12,reading,?13,?14,?15 FROM artifacts
        WHERE space=?1 AND id=?3",
    )
    .bind(space)
    .bind(id)
    .bind(wanted.what.artifact)
    .bind(wanted.what.action)
    .bind(values_json(&input))
    .bind(&instead.version)
    .bind(&wanted.kind.digest)
    .bind(json(&words))
    .bind(wanted.what.task)
    .bind(now)
    .bind(&instead.why)
    .bind(&instead.rule)
    .bind(instead.kept)
    .bind(instead.only_link)
    .bind(json(&does))
    .execute(&mut *tx)
    .await?;
    let there = ByItself::Act(wanted.what.artifact, wanted.what.action);
    asked_there(tx, space, wanted.what.task, there).await
}

/// Whether nobody may act for this task any more without the owner. The accepted result of the whole
/// task ends the right of the Lead and of the worker. What the owner lets happen by itself goes on,
/// because a merge often can only happen then. It ends with a dropped task, a complete initiative and a
/// design that left out the change that this is the pull request of.
pub(crate) async fn is_over(
    tx: &mut SqliteConnection,
    space: &str,
    (task, artifact): (&str, &str),
    who: Who,
) -> Result<bool> {
    if Touches::Task(task)
        .stops_request(tx, space)
        .await?
        .is_some()
        || is_of_what_is_out(tx, space, artifact).await?
    {
        return Ok(true);
    }
    Ok(who != Who::ByItself && is_accepted(tx, space, task).await?)
}

/// Whether nobody works any more on whatever this is the pull request of. If Orchard did not open it, the steps
/// where the owner has it say that. Without one nobody can tell, and then it is of the whole task.
async fn is_of_what_is_out(tx: &mut SqliteConnection, space: &str, artifact: &str) -> Result<bool> {
    sqlx::query_scalar(
        "WITH its AS (SELECT line FROM changes_of_artifacts WHERE space=?1 AND artifact=?2
            UNION ALL SELECT line FROM linked_changes WHERE space=?1 AND artifact=?2)
        SELECT count(*)>0 AND count(*)=count(l.out_by) FROM its JOIN lines l ON l.space=?1 AND l.id=its.line",
    )
    .bind(space)
    .bind(artifact)
    .fetch_one(tx)
    .await
}

async fn is_accepted(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM accepted_tasks WHERE space=? AND task=?)")
        .bind(space)
        .bind(task)
        .fetch_one(tx)
        .await
}

async fn known(tx: &mut SqliteConnection, space: &str, artifact: &str) -> Result<Option<Now>> {
    let row = sqlx::query(&format!(
        "SELECT kind, kept, version, fields, place, place_before, (gone=0 AND why IS NULL AND read_at IS NOT NULL) AS readable,
            link, was_draft, drafted_again, {HAS_YES}
        FROM artifacts a WHERE space=? AND id=?"
    ))
    .bind(space)
    .bind(artifact)
    .fetch_optional(tx)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let readable = row.try_get("readable")?;
    Ok(Some(Now {
        moved: crate::place_rest(&crate::artifacts::place_of(&row)?).is_some(),
        kind: row.try_get("kind")?,
        look: row.try_get("kept")?,
        draft: kept_of(&row)?,
        reading: Reading {
            version: row.try_get("version")?,
            source_at: None,
            fields: match readable {
                true => values(row.try_get("fields")?)?,
                false => Values::new(),
            },
            entries: vec![],
            more: false,
        },
        readable,
    }))
}

/// The rule for exactly this one: the narrowest of the project, or else what an override says. There is
/// none for an action that nobody can do here, such as a hidden one.
async fn counts(
    tx: &mut SqliteConnection,
    place: Place<'_>,
    kind: &str,
    of_kind: &OfKind,
) -> Result<Option<RuleView>> {
    let Some(act) = of_kind.acts.get(place.action) else {
        return Ok(None);
    };
    if let Some(rule) = project_rule(tx, place, kind).await? {
        return Ok(Some(rule));
    }
    Ok(act.who.as_ref().map(|chosen| RuleView {
        project: place.project.into(),
        number: 0,
        kind: kind.into(),
        action: place.action.into(),
        task: None,
        artifact: None,
        choice: chosen.choice.clone(),
        says: chosen.says.clone(),
        digest: act.digest.clone(),
        by: chosen.by.clone(),
        at: chosen.at,
    }))
}

async fn project_rule(
    tx: &mut SqliteConnection,
    place: Place<'_>,
    kind: &str,
) -> Result<Option<RuleView>> {
    let row = sqlx::query(
        "SELECT * FROM action_rules WHERE space=?1 AND project=?2 AND kind=?3 AND action=?4
        AND ended_at IS NULL AND binds IS NULL AND (task IS NULL OR task=?5) AND (artifact IS NULL OR artifact=?6)
        ORDER BY artifact IS NULL, task IS NULL LIMIT 1",
    )
    .bind(place.space)
    .bind(place.project)
    .bind(kind)
    .bind(place.action)
    .bind(place.task)
    .bind(place.artifact)
    .fetch_optional(tx)
    .await?;
    row.as_ref().map(view).transpose()
}

async fn standing(
    tx: &mut SqliteConnection,
    place: Place<'_>,
    (rule, says): (&RuleView, &Values),
    there: &Now,
    kind: &OfKind,
    now: i64,
) -> Result<(Standing, Option<(InOrchard, String)>)> {
    let Place {
        space,
        project,
        task,
        artifact,
        action,
    } = place;
    let confirmed = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artifact_links WHERE space=? AND artifact=? AND task=?
            AND ended IS NULL AND confirmed=1)",
    )
    .bind(space)
    .bind(artifact)
    .bind(task)
    .fetch_one(&mut *tx)
    .await?;
    let paused = pace(tx, space, For::Lead(project), None).await? == orchard_core::Pace::Paused;
    let (acted_on_version, before, in_a_row): (bool, Option<i64>, i64) = sqlx::query_as(
        "WITH here AS (SELECT * FROM artifact_actions WHERE space=?1 AND artifact=?2
            AND merge_send IS NOT 'stopped')
        SELECT EXISTS (SELECT 1 FROM here WHERE action=?3 AND version=?4
                AND state NOT IN ('asks','declined','outdated')),
            (SELECT max(decided_at) FROM here WHERE action=?3 AND rule IS NOT NULL),
            (SELECT in_a_row FROM artifacts WHERE space=?1 AND id=?2)",
    )
    .bind(space)
    .bind(artifact)
    .bind(action)
    .bind(&there.reading.version)
    .fetch_one(&mut *tx)
    .await?;
    let here = (space, artifact, action);
    let bound = Bound::to(tx, here, kind, Some(rule)).await?;
    let last = requests_outside::last(tx, here, &there.reading.version, &bound, now).await?;
    let at_work = match kind.later(action) {
        Some(one) => requests_outside::at_work(tx, space, artifact, &one.later).await?,
        None => None,
    };
    let interrupted: Option<bool> = sqlx::query_scalar(
        "SELECT next_at IS NULL FROM merge_failures
        WHERE space=? AND artifact=? AND action=? AND version=? AND (next_at IS NULL OR next_at>?)",
    )
    .bind(space)
    .bind(artifact)
    .bind(action)
    .bind(&there.reading.version)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?;
    let (merging, source) = merging(
        tx,
        (space, artifact),
        (&there.kind, kind),
        (action, says),
        (&there.reading.version, &there.reading.fields),
    )
    .await?;
    Ok((
        Standing {
            interrupted,
            last,
            at_work: at_work.is_some(),
            confirmed,
            ends_draft: (kind.acts.get(action)).is_some_and(|act| kind.ends_draft(&act.runs)),
            drafted: Drafted::of(kind.draft.as_ref(), &there.reading.fields, there.draft),
            merging,
            paused,
            rests: (kind.acts.get(action)).is_none_or(|act| act.digest != rule.digest),
            unplaced: there.moved || (kind.acts.get(action)).is_some_and(|act| act.may_differ),
            acted_on_version,
            same_grounds: same_grounds(tx, place, rule, there, kind).await?,
            last_ago: before.map(|before| now - before),
            in_a_row,
        },
        source,
    ))
}

/// The owner does what a rule could do here by itself. For that rule it is the same as if it had done
/// it, or it would do the same once more as soon as there is another version.
pub(crate) async fn rest_on(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    kind: &OfKind,
) -> Result<()> {
    let (artifact, name, by_rule): (String, String, bool) = sqlx::query_as(
        "SELECT x.artifact, x.action, EXISTS (SELECT 1 FROM artifact_links l
            JOIN tasks t ON t.space=l.space AND t.id=l.task
            JOIN action_rules r ON r.space=l.space AND r.project=t.project AND r.kind=a.kind
                AND r.action=x.action AND r.who='by_itself' AND r.ended_at IS NULL
                AND r.binds IS NULL
            WHERE l.space=x.space AND l.artifact=x.artifact AND l.ended IS NULL)
        FROM artifact_actions x JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
        WHERE x.space=? AND x.id=?",
    )
    .bind(space)
    .bind(action)
    .fetch_one(&mut *tx)
    .await?;
    let over = kind.acts.get(&name).and_then(|act| act.who.as_ref());
    if !by_rule && over.is_none_or(|over| over.choice.who != Who::ByItself) {
        return Ok(());
    }
    let Some(there) = known(tx, space, &artifact).await? else {
        return Ok(());
    };
    // More than a rule names does no harm, because only what it names is compared. Too little would
    // make a field that nobody knew at first a new reason.
    keep_grounds(
        tx,
        space,
        action,
        &Grounds::of_all(&kind.fields, &there.reading),
    )
    .await
}

async fn keep_grounds(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    grounds: &Grounds,
) -> Result<()> {
    let grounds = grounds_json(grounds);
    let waiting = sqlx::query(
        "UPDATE artifact_actions SET merge_grounds=?
        WHERE space=? AND id=? AND merge_send='waiting'",
    )
    .bind(&grounds)
    .bind(space)
    .bind(action)
    .execute(&mut *tx)
    .await?;
    if waiting.rows_affected() == 0 {
        record_grounds(tx, space, action, &grounds).await?;
    }
    Ok(())
}

pub(crate) async fn finish_attempt(
    tx: &mut SqliteConnection,
    space: &str,
    id: &str,
    sent: bool,
) -> Result<bool> {
    let waiting: Option<(String, bool, Option<String>)> = sqlx::query_as(
        "SELECT artifact, rule IS NOT NULL, CASE WHEN json_type(merge_grounds)='array'
            THEN json_extract(merge_grounds,'$[0]') ELSE merge_grounds END FROM artifact_actions
        WHERE space=? AND id=? AND merge_send='waiting'",
    )
    .bind(space)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((artifact, by_rule, grounds)) = waiting else {
        return Ok(false);
    };
    sqlx::query(
        "UPDATE artifact_actions SET merge_send=iif(?,'sent',NULL), merge_grounds=NULL
        WHERE space=? AND id=?",
    )
    .bind(sent)
    .bind(space)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM merge_failures WHERE space=?1 AND artifact=?2 AND (action,version)=
        (SELECT action,version FROM artifact_actions WHERE space=?1 AND id=?3)",
    )
    .bind(space)
    .bind(&artifact)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    crate::holds::count_attempt(tx, space, &artifact, by_rule).await?;
    if let Some(grounds) = grounds {
        record_grounds(tx, space, id, &grounds).await?;
    }
    Ok(true)
}

async fn record_grounds(
    tx: &mut SqliteConnection,
    space: &str,
    action: &str,
    grounds: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO rule_grounds(space,artifact,action,grounds,last,settled)
        SELECT space, artifact, action, ?, id, 0 FROM artifact_actions WHERE space=? AND id=?
        ON CONFLICT(space,artifact,action)
        DO UPDATE SET grounds=excluded.grounds, last=excluded.last, settled=0",
    )
    .bind(grounds)
    .bind(space)
    .bind(action)
    .execute(tx)
    .await?;
    Ok(())
}

/// Whether it ran here by itself, and nothing that the rule names is different since. What its own
/// action changed is in the first reading after that, so until then nobody knows.
async fn same_grounds(
    tx: &mut SqliteConnection,
    place: Place<'_>,
    rule: &RuleView,
    there: &Now,
    kind: &OfKind,
) -> Result<bool> {
    let before: Option<(String, bool)> = sqlx::query_as(
        "SELECT grounds, settled FROM rule_grounds WHERE space=? AND artifact=? AND action=?",
    )
    .bind(place.space)
    .bind(place.artifact)
    .bind(place.action)
    .fetch_optional(tx)
    .await?;
    let Some((before, settled)) = before else {
        return Ok(false);
    };
    let present = rule.choice.grounds(&kind.fields, &there.reading);
    Ok(!settled || !present.differ_from(&grounds(&before)?))
}

/// What a new reading means for the grounds. In the first one after an action, whatever is different
/// counts as its own work and is no reason to do it again. Nobody looks while an action runs.
pub(crate) async fn settle_grounds(
    tx: &mut SqliteConnection,
    space: &str,
    artifact: &str,
    fields: &[Field],
    now: &Reading,
) -> Result<()> {
    let all: Vec<(String, String, bool, String, Option<String>)> = sqlx::query_as(
        "SELECT g.action, g.grounds, g.settled, x.state, x.after FROM rule_grounds g
        JOIN artifact_actions x ON x.space=g.space AND x.id=g.last
        WHERE g.space=? AND g.artifact=? AND x.state<>'running'",
    )
    .bind(space)
    .bind(artifact)
    .fetch_all(&mut *tx)
    .await?;
    let present = Grounds::of_all(fields, now);
    for (action, before, settled, state, after) in all {
        let before = grounds(&before)?;
        let next = if settled {
            before.still_so(&present)
        } else if matches!(&*state, "refused" | "did_not") {
            // One that did nothing changed nothing.
            before
        } else {
            before.after_own(&present, after.as_deref())
        };
        sqlx::query(
            "UPDATE rule_grounds SET grounds=?, settled=1 WHERE space=? AND artifact=? AND action=?",
        )
        .bind(grounds_json(&next))
        .bind(space)
        .bind(artifact)
        .bind(action)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// One, or all of a project.
async fn end(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    project: &str,
    number: Option<i64>,
    now: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE action_rules SET ended_by=?1, ended_at=?2 WHERE space=?3 AND project=?4
        AND (?5 IS NULL OR number=?5) AND ended_at IS NULL",
    )
    .bind(tap.owner)
    .bind(now)
    .bind(tap.space)
    .bind(project)
    .bind(number)
    .execute(tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_on_the_supplied_pull_request_also_counts_as_a_reply() {
        let mut kind = OfKind::default();
        let comment = crate::CanAct {
            effect: Effect::Comment,
            accepts_words: true,
            digest: String::new(),
            runs: "comment".into(),
            fixed: Values::new(),
            who: None,
            later: None,
            may_differ: false,
        };
        kind.acts.insert("comment".into(), comment);
        for (name, other) in [
            ("orchard/pull-request", Action::Answer),
            ("cafe/pull", Action::Outside),
        ] {
            assert_eq!(
                what_it_is((name, &kind), "comment", &Values::new()),
                [other, Action::Comment]
            );
        }
    }

    #[test]
    fn a_rule_from_before_reads_and_writes_as_it_was() -> Result<()> {
        let before = r#"{"conditions":[["checks",{"is":"passed"}]],"input":{},"every_hours":null}"#;
        let old = choice("by_itself", before)?;
        assert_eq!((&old.ready, old.again), (&None, None));
        assert_eq!(stored(&old), before);

        let part = Condition {
            of: Of::Part("acme/e2e".into()),
            test: Test::Is(Value::Text("passed".into())),
        };
        let new = Choice {
            conditions: vec![part],
            ready: Some("all_agreed".into()),
            again: Some(Again {
                tries: 2,
                minutes: 9,
            }),
            ..old
        };
        assert_eq!(choice("by_itself", &stored(&new))?, new);
        Ok(())
    }
}
