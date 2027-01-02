//! Who may trigger an action outside without a tap. The owner's choice is in the store, what it means in
//! [`orchard_core::artifact`], and here Orchard looks once more right before anything happens.

use std::{collections::BTreeMap, sync::Arc};

use orchard_core::{
    artifact::{
        Asker, Choice, Condition as OfCore, Drafted, IN_A_ROW, Limit, Needs, No, Of, Reach, Reason,
        Standing, Test, Titled, Value, Values, Who, condition_says, needs, says,
    },
    effective::{Again as OfCoreAgain, Place, Where},
    merging::Merging,
    needs_person::{Action, Does},
    request::{Unmet, in_the_way},
};
use orchard_packs::CREATE;
use orchard_store::{
    self as store, ArtifactView, AskedByRule, ByRule, Draft, DraftYes, NewRule, RulePlace,
    RuleView, ToActFor, ToLook,
};
use tokio::sync::OwnedMutexGuard;

use super::{
    Orchard, Reply, SPACE,
    acting::{Asked, Last, account_of, can_happen, operation, words},
    artifacts::LookAs,
    fault,
    kinds::{AllKinds, Known, number, scalar, value},
    kinds_different::from_you,
    needs_person, nothing_here,
    owner::{did, outdated, tap},
    runs::now,
    show::moment,
};
use crate::types::*;

/// Whether the owner read everything that can happen by itself now. One that ended since is no reason to
/// refuse, but another one is, and also the same one if it does something else now.
pub(super) fn has_read(shown: Option<&[ActsThen]>, now: &[ActsThen]) -> bool {
    let shown = shown.unwrap_or_default();
    (now.iter()).all(|now| {
        let mut shown = shown.iter();
        shown.any(|one| {
            let same = (
                &one.action,
                &one.shown,
                one.who,
                &one.permission,
                &one.task_id,
                &one.decision,
            ) == (
                &now.action,
                &now.shown,
                now.who,
                &now.permission,
                &now.task_id,
                &now.decision,
            );
            same && (now.asks == Some(true)
                || one.asks != Some(true)
                    && (one.asks_to_merge != Some(true) || now.asks_to_merge == Some(true)))
        })
    })
}

fn in_order(mut all: Vec<ActsThen>) -> Vec<ActsThen> {
    let place = |one: &ActsThen| {
        (
            one.who.map(|who| who as u8),
            one.title.clone(),
            one.shown.clone(),
            one.task_id.clone(),
            one.decision.clone(),
        )
    };
    all.sort_by_key(place);
    all.dedup();
    all
}

/// For a tap that lets rules act. Whoever asks holds [`Orchard::owner_turn`] until the tap is saved.
pub(super) fn read_all(shown: Option<&[ActsThen]>, now: &[ActsThen]) -> Reply<()> {
    match has_read(shown, now) {
        true => Ok(()),
        false => Err(outdated(
            "Your rules let something else happen by itself now.",
        )),
    }
}

/// Each term of an after-draft approval must still be the one on screen.
pub(super) fn read_draft(shown: Option<&[ActsThen]>, now: &[ActsThen]) -> Reply<()> {
    if shown.unwrap_or_default() != now {
        return Err(outdated(
            "What your rules can do has changed. Read them again.",
        ));
    }
    Ok(())
}

/// The same for rules that let the Lead or a worker trigger an action without asking.
pub(super) fn read_all_agents(
    (lead_shown, lead_now): (Option<&[ActsThen]>, &[ActsThen]),
    (worker_shown, worker_now): (Option<&[ActsThen]>, &[ActsThen]),
) -> Reply<()> {
    match has_read(lead_shown, lead_now) && has_read(worker_shown, worker_now) {
        true => Ok(()),
        false => Err(outdated("Your rules let an agent do something else now.")),
    }
}

pub(super) fn of_core(who: WhoMay) -> Who {
    match who {
        WhoMay::Owner => Who::Owner,
        WhoMay::Lead => Who::Lead,
        WhoMay::Worker => Who::Worker,
        WhoMay::ByItself => Who::ByItself,
    }
}

fn for_access(access: store::RuleAccess, words: String) -> String {
    match access {
        store::RuleAccess::Ended(_)
        | store::RuleAccess::ApproveFirst(_)
        | store::RuleAccess::PossibleMerge {
            before_approval: true,
        } => {
            format!("The rule says “{words}”")
        }
        _ => words,
    }
}

struct WhereRule {
    task_id: Option<String>,
    name: String,
}

impl WhereRule {
    fn decision(&self, asks: bool, access: store::RuleAccess, who: Who, title: &str) -> String {
        use store::RuleAccess::*;
        let actor = match who {
            Who::ByItself => "Orchard",
            Who::Lead => "The Lead",
            Who::Worker => "The worker",
            Who::Owner => "Only you",
        };
        let line = match access {
            Allowed | ApproveFirst(None) if asks => {
                format!("“{title}” asks you first, because you chose that it needs a person here.")
            }
            Allowed if who == Who::ByItself => {
                format!("Orchard can do “{title}” by itself, even right away.")
            }
            Allowed => format!("{actor} can do “{title}” without asking."),
            Needs(_) | ApproveFirst(Some(_)) if asks => {
                format!("For “{title}”, Orchard still asks you first.")
            }
            Needs(which) | ApproveFirst(Some(which)) => {
                let tick = if which == "comment" {
                    "Comment"
                } else {
                    "Change"
                };
                if matches!(access, ApproveFirst(_)) {
                    format!("Before {actor} can do “{title}”, approve the task and allow {tick}.")
                } else {
                    format!("{actor} needs {tick} to do “{title}”.")
                }
            }
            Owner => format!("Only you can do “{title}”."),
            ApproveFirst(None) => {
                format!("“{title}” starts once you approve the task and its conditions hold.")
            }
            Ended(_) => format!("“{title}” stopped. {}", access.asks_once().unwrap()),
            PossibleMerge { .. } => format!("“{title}” might merge work. Orchard asks you first."),
            EndsDraft => format!("“{title}” ends the draft. {ONLY_YOU}"),
        };
        format!("{} — {line}", self.name)
    }

    fn then(
        &self,
        needs: store::RuleQuestions,
        access: store::RuleAccess,
        rule: RuleView,
        title: String,
    ) -> ActsThen {
        ActsThen {
            decision: Some(rule_words(
                self.decision(needs.always.is_some(), access, rule.choice.who, &title),
                needs.asks_to_merge,
            )),
            asks: needs.always.map(|_| true),
            asks_to_merge: needs.asks_to_merge.then_some(true),
            waits_for_link: None,
            task_id: self.task_id.clone(),
            permission: access.missing().map(str::to_owned),
            title,
            action: rule.action,
            shown: rule.digest,
            who: Some(who(rule.choice.who)).filter(|who| *who != WhoMay::ByItself),
        }
    }
}

const OTHER: &str = "your rule’s other conditions are met";

fn condition_words(condition: &OfCore, fields: &[Titled]) -> String {
    match (&*condition.of.key(), &condition.test) {
        ("checks_ended_well", Test::Is(Value::YesNo(true))) => {
            "the checks finish without failure".into()
        }
        ("checks", Test::Is(Value::Text(value))) if value == "passed" => "the checks pass".into(),
        ("approvals", Test::AtLeast(1.0)) => "a reviewer approves".into(),
        ("approvals", Test::AtLeast(n)) if *n >= 2. && n.fract() == 0. => {
            format!("{n} people have approved")
        }
        ("draft", Test::Is(Value::YesNo(false))) => "it is no draft".into(),
        ("stacked", Test::Is(Value::YesNo(false))) => {
            "it does not build on another open pull request".into()
        }
        ("asked_without_approval", Test::AtMost(0.0)) => "every requested reviewer approves".into(),
        ("open_conversations", Test::AtMost(0.0)) => "all conversations are resolved".into(),
        _ if fields.iter().any(|field| {
            matches!(&condition.of,Of::Field(name) if field.field.name==*name)
                && !field.title.trim().is_empty()
        }) =>
        {
            condition_says(condition, fields)
        }
        _ => OTHER.into(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Following {
    pub fact: AcceptanceAction,
    pub title: String,
    pub rule: Option<String>,
}

pub(super) fn following_words(then: &[Following]) -> String {
    then.iter()
        .map(|one| one.title.as_str())
        .collect::<Vec<_>>()
        .join(" and ")
}

pub(super) fn unchecked_opening(then: &[Following]) -> String {
    let mut says =
        "Your rule for opening a pull request can't be checked now. It may act later.".to_owned();
    if !then.is_empty() {
        says.push_str(&format!(" Orchard may then {}.", following_words(then)));
    }
    says
}

pub(super) fn unchecked_rules<'a>(
    actions: impl Iterator<Item = &'a str>,
    return_to: Option<&str>,
) -> String {
    let names = actions.collect::<std::collections::BTreeSet<_>>();
    let single = names.len() == 1;
    let names = names.into_iter().collect::<Vec<_>>().join(", ");
    let (subject, who) = if single {
        ("rule", "It")
    } else {
        ("rules", "They")
    };
    let mut says = format!("Your {subject} for {names} can't be checked now. {who} may act");
    if let Some(place) = return_to {
        says.push_str(&format!(
            " without another tap only if the artifact returns to “{place}”."
        ));
    } else {
        says.push_str(" later.");
    }
    says
}

pub(super) fn follows_rule(rule: &RuleView, title: &str, fields: &[Titled]) -> Following {
    let mut title = if rule.action == "merge" {
        "merge it".to_owned()
    } else {
        format!("run “{title}”")
    };
    let mut waits = vec![];
    for condition in &rule.choice.conditions {
        match (&*condition.of.key(), &condition.test) {
            ("state", Test::Is(Value::Text(state))) if state == "open" => continue,
            ("draft", Test::Is(Value::YesNo(false))) => continue,
            _ => {}
        }
        let says = condition_words(condition, fields);
        if !waits.contains(&says) {
            waits.push(says);
        }
    }
    if !waits.is_empty() {
        title.push_str(" when ");
        title.push_str(&waits.join(" and "));
    }
    Following {
        fact: AcceptanceAction {
            action: rule.action.clone(),
            shown: rule.digest.clone(),
            conditions: rule
                .choice
                .conditions
                .iter()
                .map(super::kinds::condition)
                .collect(),
        },
        title,
        rule: waits
            .iter()
            .any(|one| one == OTHER)
            .then(|| rule.says.clone()),
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Merge {
    pub on_acceptance: bool,
    pub later: bool,
    pub says: String,
    pub rule: Option<Following>,
}

impl Merge {
    fn new(says: &str) -> Self {
        Self {
            says: says.into(),
            on_acceptance: false,
            later: false,
            rule: None,
        }
    }
}

impl Orchard {
    async fn for_task(&self, task: &str) -> Reply<WhereRule> {
        let t = self.task_view(task).await?.summary;
        Ok(WhereRule {
            task_id: Some(t.id),
            name: format!(
                "{} · {} {}",
                t.project_name,
                t.short_name,
                super::rollouts::quoted(&t.title)
            ),
        })
    }

    pub(super) async fn preview_rule(&self, id: &str, look: LookAtRule) -> Reply<RuleLook> {
        let there = self
            .store
            .artifact(SPACE, id)
            .await?
            .ok_or_else(|| nothing_here("artifact"))?
            .artifact;
        if !there
            .links
            .iter()
            .any(|l| l.task == look.task_id && l.confirmed)
        {
            return Err(nothing_here("link"));
        }
        let all = self.all_kinds().await?;
        let known = all.usable(&there.kind)?;
        let action = known
            .action_at(&there, &look.action)
            .ok_or_else(|| nothing_here("action"))?;
        if known.shown(&action) != look.shown {
            return Err(outdated("What this does has changed since."));
        }
        let reach = match look.scope.as_str() {
            "one" => Reach::Artifact,
            "task" => Reach::Task,
            "project" => Reach::Project,
            "place" => Reach::Place(there.place.counted().ok_or_else(|| nothing_here("place"))?),
            "everywhere" => Reach::Everywhere,
            _ => return Err(nothing_here("scope")),
        };
        let fields = known.fields_at(&there);
        let choice = Choice {
            who: of_core(look.who),
            conditions: look
                .conditions
                .iter()
                .map(condition)
                .collect::<Reply<_>>()?,
            input: limits(&look.input)?,
            every_hours: look.every_hours,
            ready: look.when,
            again: look.again.map(|again| OfCoreAgain {
                tries: again.tries,
                minutes: again.minutes,
            }),
        };
        let choice = action
            .choice(choice, &fields)
            .map_err(|why| Refusal::new(Problem::Invalid, why))?;
        let (access, needs) = self
            .store
            .rule_access(
                SPACE,
                id,
                &look.task_id,
                (&there.kind, &known.of_kind(&there)),
                &look.action,
                &choice,
            )
            .await?;
        let at = self.for_task(&look.task_id).await?;
        Ok(RuleLook {
            decision: store::place_rest(&there.place).map_or_else(
                || at.decision(needs.always.is_some(), access, choice.who, &action.title),
                |why| format!("{} — “{}” waits. {why}", at.name, action.title),
            ),
            rule: for_access(
                access,
                rule_words(action.rule(&choice, reach, &fields), needs.asks_to_merge),
            ),
        })
    }
}

fn merge_by_rule(
    one: &store::RuleHere,
    kind: &store::OfKind,
    fields: &[Titled],
    after: Merging,
    below: Option<&str>,
) -> Option<Merge> {
    use store::MergeWhen;
    let when = one.merge_when_after(kind, after)?;
    let says = match when {
        MergeWhen::Owner => {
            let mut merge = Merge::new(Merging::UNREVIEWED);
            if let Some(below) = below {
                merge
                    .says
                    .insert_str(0, &format!("Merge “{below}” first. "));
            }
            return Some(merge);
        }
        MergeWhen::Now => "Orchard will merge it automatically.".to_owned(),
        MergeWhen::Retry => "Orchard will try the merge again.".into(),
        MergeWhen::Push => "Orchard is still checking what reached GitHub.".into(),
        MergeWhen::Checks => "Orchard is waiting for the checks before it can merge.".into(),
        MergeWhen::Review
            if !one
                .rule
                .choice
                .conditions
                .iter()
                .any(|c| &*c.of.key() == "approvals" && c.holds(&one.fields) != Some(true)) =>
        {
            "Orchard is waiting for a review before it can merge.".into()
        }
        MergeWhen::Review | MergeWhen::Conditions => {
            let mut why = vec![];
            for condition in one
                .rule
                .choice
                .conditions
                .iter()
                .filter(|c| c.holds(&one.fields) != Some(true))
                .chain(one.unrequested_approval(kind, after))
            {
                let words = condition_words(condition, fields);
                if !why.contains(&words) {
                    why.push(words);
                }
            }
            format!("It merges by itself once {}.", why.join(" and "))
        }
    };
    let rule = follows_rule(&one.rule, "Merge", fields);
    let later = one.standing.paused;
    let before = one.standing.merging;
    let mut says = if later {
        format!("When the project goes on, Orchard can {}.", rule.title)
    } else {
        says
    };
    if let Some(below) = below {
        if !later && matches!(when, MergeWhen::Now) {
            says = format!("Once “{below}” is merged, Orchard will merge this change.");
        } else {
            says.insert_str(0, &format!("Merge “{below}” first. "));
        }
    } else if before != after {
        if before == Merging::TakenBack {
            says.insert_str(0, "You are accepting the same files again. ");
        } else if after == Merging::Free {
            says.insert_str(0, "Your acceptance counts as the review. ");
        }
    }
    Some(Merge {
        on_acceptance: before != after,
        later,
        rule: Some(rule),
        says,
    })
}

fn ongoing(there: &ArtifactView) -> Option<Merge> {
    if there.why.is_some() {
        // A failed refresh cannot disprove a receipt, or establish that a rule can still act.
        None
    } else if there.fields.get("in_queue") == Some(&Value::YesNo(true)) {
        Some(Merge::new("It is in the merge queue."))
    } else if there.fields.get("auto_merge") == Some(&Value::YesNo(true)) {
        Some(Merge::new("GitHub can merge it automatically."))
    } else {
        None
    }
}

fn merge_progress(
    automatic: Option<Merge>,
    progress: Option<store::ActionProgress>,
) -> Option<Merge> {
    match progress {
        Some(store::ActionProgress::Done) => {
            Some(Merge::new("Merged. Waiting for a new reading from GitHub."))
        }
        Some(store::ActionProgress::Unknown) => Some(Merge::new(
            "It is not yet known whether the merge happened.",
        )),
        Some(store::ActionProgress::Running) => Some(Merge::new("The merge is in progress.")),
        None => automatic,
    }
}

impl Orchard {
    /// Only a confirmed, current reading can put a merge in the owner's hands.
    pub(super) async fn merging(
        &self,
        known: &Known,
        there: &ArtifactView,
        accepting: Option<&str>,
    ) -> Reply<Option<Merge>> {
        let mut automatic = ongoing(there);
        if automatic.is_none() && there.why.is_none() {
            automatic = self.merge_rule_for(known, there, accepting).await?;
        }
        // Look last. A tap or a rule can have started since the rules were read.
        let pending = self.store.action_progress(SPACE, there, "merge").await?;
        Ok(merge_progress(automatic, pending))
    }

    async fn merge_rule_for(
        &self,
        known: &Known,
        there: &ArtifactView,
        accepting: Option<&str>,
    ) -> Reply<Option<Merge>> {
        let mut automatic = None;
        if known.may_run()
            && let Some(action) = known.action_at(there, "merge")
            && action.rests.is_none()
        {
            let kind = known.of_kind(there);
            let here = self
                .store
                .rules_here(SPACE, &there.id, &kind, now())
                .await?;
            for one in here.into_iter().filter(|one| one.rule.action == "merge") {
                if action.impossible(&one.fields).is_none() {
                    let (after, below) = match (one.standing.merging, accepting) {
                        (Merging::OnOpen, _) => {
                            let Some((after, title)) = self
                                .store
                                .merge_after_lower(SPACE, there, &kind, accepting)
                                .await?
                            else {
                                continue;
                            };
                            (after, Some(title))
                        }
                        (_, Some(result)) => (
                            self.store
                                .merge_after_acceptance(SPACE, there, &kind, result)
                                .await?,
                            None,
                        ),
                        (now, None) => (now, None),
                    };
                    automatic = merge_by_rule(
                        &one,
                        &kind,
                        &known.fields_at(there),
                        after,
                        below.as_deref(),
                    );
                    if let Some(merge) = &mut automatic {
                        merge.on_acceptance &= accepting.is_some();
                        break;
                    }
                }
            }
        }
        Ok(automatic)
    }

    pub(super) async fn show_rules(&self, project: &str) -> Reply<Rules> {
        let all = self.all_kinds().await?;
        let paused = self.project_view(project).await?.pause.now.is_some();
        let kept = self.kept_in(project).await?;
        let there = self.store.rules(SPACE, project).await?;
        let artifacts = self.store.artifacts(SPACE).await?;
        let mut everywhere: Vec<_> = all
            .known
            .iter()
            .filter(|known| {
                !known
                    .different
                    .as_ref()
                    .is_some_and(|over| over.view.grants_rest)
            })
            .flat_map(|known| Self::everywhere(known))
            .collect();
        everywhere.retain(|one| {
            let mut of_project = there
                .iter()
                .filter(|rule| rule.task.is_none() && rule.artifact.is_none());
            !of_project.any(|rule| rule.kind == one.kind_id && rule.action == one.action)
        });
        let rules = there.into_iter();
        let rules = rules.map(|rule| shown(&all, &artifacts, rule, paused, &kept));
        Ok(Rules {
            rules: rules.collect(),
            everywhere,
        })
    }

    pub(super) async fn keep_rule(&self, owner: &str, project: &str, new: SetRule) -> Reply<Rules> {
        let tap = tap(owner, &new.request_id);
        // A tap that links something is a yes to the rules that its page named.
        let _turn = self.owner_turn.lock().await;
        let refuse = |why: String| Err(Refusal::new(Problem::Invalid, why));
        let place = match (&new.task_id, &new.artifact_id) {
            (None, None) => RulePlace::Project,
            (Some(task), None) => RulePlace::Task(task),
            (None, Some(artifact)) => RulePlace::Artifact(artifact),
            _ => return refuse("An exception is for a task or for an artifact.".into()),
        };
        let all = self.all_kinds().await?;
        // To keep or take back a right always works, also if the artifact type is broken or gone.
        let loosens = new.who.is_some_and(|who| who != WhoMay::Owner);
        let creates = all
            .named(&new.kind_id)
            .is_some_and(|known| known.kind.creates.is_some());
        // Another artifact type can have an action of its own with this name.
        if loosens && creates && new.action == CREATE {
            return refuse(
                "Who may open something new has its own setting, because that names the place and the \
                 author."
                    .into(),
            );
        }
        let reach = match place {
            RulePlace::Project => Reach::Project,
            RulePlace::Task(_) => Reach::Task,
            RulePlace::Artifact(_) => Reach::Artifact,
        };
        let known = match loosens && !self.store.was_made(tap).await? {
            true => Some(all.usable(&new.kind_id)?),
            false => all.named(&new.kind_id),
        };
        let there = match &new.artifact_id {
            Some(id) => self.store.artifact(SPACE, id).await?,
            None => None,
        };
        // One for a project or a task holds wherever the action is as it was on screen.
        let action = known.and_then(|known| match &there {
            Some(there) => known.action_at(&there.artifact, &new.action),
            None => (known.action_shown(&new.action, &new.shown))
                .or_else(|| known.action_everywhere(&new.action)),
        });
        let action = known.zip(action);
        if loosens && let Some((known, action)) = &action {
            if known.shown(action) != new.shown {
                return Err(outdated("What this does has changed since."));
            }
            can_happen(action)?;
            if known.is_yes_after_draft(action) {
                return refuse(format!(
                    "“{}” is always your own tap, because your rules act there from then on.",
                    action.title
                ));
            }
        }
        let fields = known.map(|known| match &there {
            Some(there) => known.fields_at(&there.artifact),
            None => known.fields_in(Place::Everywhere),
        });
        let fields = fields.unwrap_or_default();
        let choice = match new.who {
            None => None,
            Some(who) => Some(Choice {
                who: of_core(who),
                conditions: match loosens {
                    true => new.conditions.iter().map(condition).collect::<Reply<_>>()?,
                    false => vec![],
                },
                input: BTreeMap::new(),
                every_hours: new.every_hours.filter(|_| loosens),
                ready: new.when.filter(|_| loosens),
                again: new.again.filter(|_| loosens).map(|again| OfCoreAgain {
                    tries: again.tries,
                    minutes: again.minutes,
                }),
            }),
        };
        let words = match (choice, action) {
            (Some(mut choice), Some((_, action))) => {
                if loosens {
                    choice.input = limits(&new.input)?;
                    choice = match action.choice(choice, &fields) {
                        Ok(choice) => choice,
                        Err(why) => return refuse(why),
                    };
                }
                let says = action.rule(&choice, reach, &fields);
                Some((choice, says))
            }
            (Some(_), None) if loosens => return Err(nothing_here("action")),
            (Some(choice), None) => {
                let says = says(&choice, reach, &new.action, &[], &[]);
                Some((choice, says))
            }
            (None, _) => None,
        };
        let rule = NewRule {
            kind: &new.kind_id,
            action: &new.action,
            place,
            choice: words.as_ref().map(|(choice, _)| choice),
            says: words.as_ref().map_or("", |(_, says)| says),
            digest: &new.shown,
            was: new.number,
        };
        did(self.store.set_rule(tap, project, rule, now()).await?)?;
        self.changed();
        if new.who == Some(WhoMay::ByItself) {
            self.look_for_rules(new.kind_id, Some(project)).await;
        } else {
            self.asks_anew_soon().await?;
        }
        self.show_rules(project).await
    }

    pub(super) async fn stop_rules(
        &self,
        owner: &str,
        project: &str,
        end: EndRules,
    ) -> Reply<Rules> {
        let tap = tap(owner, &end.request_id);
        let _turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        let words = |kind: &str, action: &str| {
            let known = all.named(kind);
            let there = known.and_then(|known| Some((known, known.action_everywhere(action)?)));
            let title = there.as_ref().map_or(action, |(_, action)| &action.title);
            let digest = there.as_ref().map(|(known, action)| known.shown(action));
            let only_me = Choice {
                who: Who::Owner,
                conditions: vec![],
                input: BTreeMap::new(),
                every_hours: None,
                ready: None,
                again: None,
            };
            let says = says(&only_me, Reach::Project, title, &[], &[]);
            (says, digest.unwrap_or_default())
        };
        did((self.store.end_rules(tap, project, &words, now())).await?)?;
        self.changed();
        self.show_rules(project).await
    }

    /// For the page of an artifact. The owner's own choices are the start, so they are left out.
    pub(super) async fn rules_at(
        &self,
        known: Option<&Arc<Known>>,
        there: &store::ArtifactView,
    ) -> Reply<(Vec<RuleHere>, Vec<String>)> {
        let Some(known) = known else {
            return Ok((vec![], vec![]));
        };
        let of_kind = known.of_kind(there);
        let titled = known.fields_at(there);
        let actions = known.actions_at(there);
        let here = self.store.rules_here(SPACE, &there.id, &of_kind, now());
        let mut all: Vec<RuleHere> = Vec::new();
        let mut names = BTreeMap::new();
        let mut auto_merge = Vec::new();
        let conditions = |one: &store::RuleHere, of_kind: &store::OfKind, titled: &[Titled]| {
            let choice = &one.rule.choice;
            let standing = one.standing;
            let part = of_kind
                .acts
                .get(&one.rule.action)
                .and_then(|a| a.later.as_ref())
                .and_then(|l| l.later.part.as_deref());
            let unmet = choice.conditions.iter().filter(|condition| {
                let own_part = matches!(&condition.of,Of::Part(name) if Some(&**name)==part);
                let ordinary = of_kind.merge.as_ref().is_some_and(|merge| {
                    merge.checked.contains(condition)
                        || merge.reviewed.contains(condition)
                        || merge.unopposed.contains(condition)
                });
                !ordinary
                    && condition.holds(&one.fields) != Some(true)
                    && !(own_part && standing.is_next_try())
            });
            unmet
                .map(|one| condition_says(one, titled))
                .collect::<Vec<_>>()
                .join(" and ")
        };
        if let Some(before) = &there.place.before
            && known.may_run()
        {
            let mut back = there.clone();
            back.place = there.place.after(Some(before));
            let kind = known.of_kind(&back);
            let titles = known.fields_at(&back);
            for rule in self
                .store
                .merges_on_return(SPACE, &there.id, &kind, now())
                .await?
            {
                let more = conditions(&rule, &kind, &titles);
                let mut when = format!("the artifact returns to “{before}”");
                if !more.is_empty() {
                    when.push_str(&format!(" and {more}"));
                }
                auto_merge.push(when);
            }
        }
        for one in here.await? {
            if known.may_run() && (one.merges_by_itself || one.merges_after_lower) {
                auto_merge.push(conditions(&one, &of_kind, &titled));
            }
            let store::RuleHere {
                rule,
                task,
                standing,
                fields,
                needs: person,
                access,
                asks_to_merge,
                ..
            } = one;
            if rule.choice.who == Who::Owner {
                continue;
            }
            let action = actions.iter().find(|one| one.name == rule.action);
            let later = action.and_then(|action| action.later.as_ref());
            let part = later.and_then(|later| later.part.as_ref());
            // What the first ask made of its own part does not matter for the next one.
            let counts = |one: &&OfCore| {
                let is_own = matches!(&one.of, Of::Part(name) if Some(name) == part);
                !is_own || !standing.last.is_some_and(|last| last.same_version)
            };
            let waits_for = (rule.choice.conditions.iter())
                .filter(|one| one.holds(&fields) != Some(true))
                .filter(counts)
                .map(|one| {
                    let Needs { title, needs, is } = needs(one, &titled, &fields);
                    NeededHere { title, needs, is }
                });
            let waits_for = waits_for.collect();
            let conditions = rule.choice.conditions.iter().map(|one| ConditionHere {
                says: condition_says(one, &titled),
                holds: one.holds(&fields),
            });
            let from = action.and_then(|one| from_you(*one.from.get("who")?));
            let title = action.map_or(rule.action.as_str(), |one| &one.title);
            let at = match names.entry(task.clone()) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(self.for_task(&task).await?)
                }
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            };
            let wait = store::place_rest(&there.place);
            let decision = wait.map_or_else(
                || at.decision(person.is_some(), access, rule.choice.who, title),
                |why| format!("{} — “{title}” waits. {why}", at.name),
            );
            all.push(RuleHere {
                decision: Some(decision),
                missing: access.missing().map(str::to_owned),
                from: from.filter(|_| rule.number == 0),
                conditions: conditions.collect(),
                waits_for,
                rests: match access {
                    _ if let Some(why) = wait => Some(why.into()),
                    store::RuleAccess::EndsDraft => Some(ONLY_YOU.to_owned()),
                    store::RuleAccess::PossibleMerge {
                        before_approval: false,
                    } => match standing.merging {
                        Merging::Unchecked => Some(
                            "Orchard cannot confirm that the checks passed. Only you can do it."
                                .into(),
                        ),
                        Merging::Unreviewed | Merging::NeedsApproval => {
                            Some("Orchard cannot confirm a review. Only you can do it.".into())
                        }
                        other @ (Merging::Free
                        | Merging::Held
                        | Merging::HoldUnknown
                        | Merging::OnOpen
                        | Merging::Out
                        | Merging::OnAnother
                        | Merging::Opposed
                        | Merging::TakenBack
                        | Merging::Replaced
                        | Merging::Unaccepted
                        | Merging::Sending) => of_merge(other)
                            .or_else(|| access.asks_once())
                            .map(str::to_owned),
                    },
                    store::RuleAccess::Ended(_) => access.asks_once().map(str::to_owned),
                    store::RuleAccess::ApproveFirst(_)
                    | store::RuleAccess::PossibleMerge {
                        before_approval: true,
                    } => Some("Waiting for the first approval.".into()),
                    _ if !known.may_run() => Some(FILES.into()),
                    _ => rests(&rule.choice, standing).or_else(|| {
                        access
                            .missing()
                            .map(|_| "Needs permission for this task.".into())
                    }),
                },
                kept: person.as_ref().map(needs_person::kept),
                who: who(rule.choice.who),
                project_id: rule.project,
                task_id: task,
                number: rule.number,
                action: rule.action,
                says: for_access(access, rule_words(rule.says, asks_to_merge)),
            });
        }
        Ok((all, auto_merge))
    }

    /// What the owner's rules let happen by itself for this project or task at one of these places. It only reads
    /// what the owner chose, so nobody has to look at the artifact for it.
    pub(super) async fn acts_then(
        &self,
        known: &Known,
        places: Vec<Place<'_>>,
        at: store::RulesFor<'_>,
    ) -> Reply<Vec<ActsThen>> {
        self.acts_for(known, places, at, &[Who::ByItself], &[])
            .await
    }

    async fn acts_for(
        &self,
        known: &Known,
        places: Vec<Place<'_>>,
        at: store::RulesFor<'_>,
        whose: &[Who],
        draft_rules: &[RuleHere],
    ) -> Reply<Vec<ActsThen>> {
        let mut all = Vec::new();
        let where_rule = match at {
            store::RulesFor::Project(project) => WhereRule {
                task_id: None,
                name: self.project_view(project).await?.name,
            },
            store::RulesFor::Task(task, _) | store::RulesFor::Link(task, _) => {
                self.for_task(task).await?
            }
        };
        for place in places {
            let of_kind = known.of_kind_in(place);
            let kind = (&*known.kind.name, &of_kind);
            let here = self.store.without_asking(SPACE, at, kind, whose);
            for (rule, needs, permission) in here.await? {
                let title = known.action_in(place, &rule.action).map(|one| one.title);
                let mut one = where_rule.then(needs, permission, rule, title.unwrap_or_default());
                if permission == store::RuleAccess::Allowed
                    && one.who.is_none()
                    && one.asks.is_none()
                    && draft_rules.iter().any(|rule| {
                        Some(&rule.task_id) == one.task_id.as_ref()
                            && rule.action == one.action
                            && rule.who == WhoMay::ByItself
                            && rule
                                .kept
                                .as_ref()
                                .is_some_and(|kept| matches!(kept.action, KeptAction::Merge))
                    })
                {
                    one.waits_for_link = Some(true);
                    one.title = format!("{} — {}", where_rule.name, one.title);
                }
                all.push(one);
            }
        }
        Ok(in_order(all))
    }

    /// What the owner's rules allow for one that an artifact type found (by itself, by the Lead, or by a worker),
    /// whether Orchard has it already or not, and the place that this is about. `place` is where the artifact type
    /// said that it is, and counts only if Orchard knows none.
    pub(super) async fn rules_once_linked(
        &self,
        known: &Known,
        (theirs, place): (&str, Option<&str>),
        task: &str,
    ) -> Reply<(WouldAct, Option<String>)> {
        let mut there = self.store.artifacts(SPACE).await?.into_iter();
        let there = there.find(|one| one.kind == known.kind.name && one.theirs == theirs);
        let counted = there.as_ref().and_then(|one| one.place.counted());
        let of = Where {
            place: counted.or(place).map(Into::into),
            before: None,
        };
        let rules = self
            .link_rules(known, there.as_ref(), task, known.places(&of))
            .await?;
        Ok((rules, of.place))
    }

    /// The same permissions appear on an owner's new link and on an agent's link awaiting confirmation.
    pub(super) async fn link_rules(
        &self,
        known: &Known,
        there: Option<&ArtifactView>,
        task: &str,
        places: Vec<Place<'_>>,
    ) -> Reply<WouldAct> {
        let mut would = WouldAct {
            by_itself: vec![],
            lead: vec![],
            worker: vec![],
            ends_yes: None,
        };
        if there.is_some_and(|one| known.names_later(one)) {
            return Ok(would);
        }
        let at = store::RulesFor::Link(task, there.map(|one| &*one.id));
        let whose = [Who::ByItself, Who::Lead, Who::Worker];
        for mut act in self.acts_for(known, places, at, &whose, &[]).await? {
            let list = match act.who.take() {
                Some(WhoMay::Lead) => &mut would.lead,
                Some(WhoMay::Worker) => &mut would.worker,
                _ => &mut would.by_itself,
            };
            list.push(act);
        }
        if let Some(one) = there.filter(|one| one.draft.given) {
            would.ends_yes = self
                .store
                .link_ends_yes(SPACE, &one.id, task, true)
                .await?
                .then_some(true);
        }
        Ok(would)
    }

    /// The same at a place where the artifact is now, once the owner says that this is right. For every
    /// task that it belongs to, because the yes is for all of them.
    pub(super) async fn acts_once_there(
        &self,
        known: &Known,
        there: &ArtifactView,
        place: &str,
    ) -> Reply<Vec<ActsThen>> {
        let mut all = Vec::new();
        if !known.names_later(there) {
            for link in there.links.iter().filter(|link| link.confirmed) {
                let at = store::RulesFor::Task(&link.task, Some(&there.id));
                all.extend(
                    self.acts_for(
                        known,
                        vec![Place::At(place)],
                        at,
                        &[Who::ByItself, Who::Lead, Who::Worker],
                        &[],
                    )
                    .await?,
                );
            }
        }
        let mut later = |task: String, action: &str, title: &str, shown: String| {
            all.push(ActsThen {
                task_id: Some(task),
                action: action.into(),
                title: title.into(),
                shown,
                decision: Some(format!("{title}.")),
                who: None,
                asks: None,
                asks_to_merge: None,
                waits_for_link: None,
                permission: None,
            });
        };
        for review in self
            .store
            .reviews_after_move(SPACE, &there.id)
            .await?
            .into_iter()
            .filter(|r| r.armed)
        {
            let (action, title) = super::behind::review_name(review.action);
            later(review.task, action, title, review.identity);
        }
        for (task, number, accepts, retries) in
            self.store.checks_after_move(SPACE, &there.id).await?
        {
            let title = match (accepts, retries) {
                (true, true) => "Use the pull request checks to accept work or retry a failed step",
                (true, false) => "Use the pull request checks to accept work",
                (false, true) => "Use the pull request checks to retry a failed step",
                (false, false) => "Use the pull request checks before starting the next step",
            };
            later(task, "request_checks", title, number.to_string());
        }
        for (task, number) in self.store.drafts_after_move(SPACE, &there.id).await? {
            later(
                task,
                "update_draft",
                "Update the draft with new work",
                number.to_string(),
            );
        }
        if let Some(yes) = self.store.confirmation(SPACE, &there.id).await?
            && yes.ended.is_none()
            && matches!(
                yes.progress,
                orchard_core::merging::confirmed::Progress::Pending
                    | orchard_core::merging::confirmed::Progress::MadeReady
            )
        {
            let title = if there.fields.get("draft") == Some(&Value::YesNo(true)) {
                "If your earlier confirmation still applies, make the draft ready and merge it when checks and reviews pass"
            } else {
                "If your earlier confirmation still applies, merge when checks and reviews pass"
            };
            later(yes.task, "confirmed_merge", title, yes.number.to_string());
        }
        for rollout in self.store.rollouts(SPACE).await?.into_iter().filter(|r| {
            r.flag == there.id || r.logs.as_ref().is_some_and(|l| l.artifact == there.id)
        }) {
            let title = if rollout.flag != there.id {
                "Read these logs before a flag step"
            } else if rollout.logs.is_some() {
                "Read logs and follow the flag schedule"
            } else {
                "Follow the flag schedule"
            };
            later(
                rollout.task,
                "flag",
                title,
                format!("{}@{}", rollout.id, rollout.digest),
            );
        }
        Ok(in_order(all))
    }

    /// The same once the owner says yes to what is there after a draft, for every task that it belongs to.
    /// Until then the Lead and the worker may do nothing there without asking either, so it names theirs.
    pub(super) async fn acts_after_draft(
        &self,
        known: &Arc<Known>,
        there: &ArtifactView,
        shown: Option<&[RuleHere]>,
    ) -> Reply<Vec<ActsThen>> {
        if !known.can_name_actions(there) {
            return Err(outdated("Look again at what your rules can do."));
        }
        // The card and the tap use the same answer. A temporary link changes
        // what the owner reads today without changing the terms saved by a yes.
        let fresh;
        let rules = match shown {
            Some(rules) => rules,
            None if there.links.iter().any(|link| !link.confirmed) => {
                fresh = self.rules_at(Some(known), there).await?.0;
                &fresh
            }
            None => &[],
        };
        let mut all = Vec::new();
        for link in there.links.iter().filter(|link| link.confirmed) {
            let at = store::RulesFor::Task(&link.task, Some(&there.id));
            let whose = [Who::ByItself, Who::Lead, Who::Worker];
            let here = self.acts_for(known, known.places(&there.place), at, &whose, rules);
            all.extend(here.await?);
        }
        if !all.is_empty() {
            let terms = self
                .store
                .draft_terms(SPACE, &there.id, &known.draft_places(there))
                .await?;
            for one in &mut all {
                one.shown.push_str(&terms);
            }
        }
        Ok(in_order(all))
    }

    /// Something was a draft, and somebody else than the owner ended that, or it is another version since.
    pub(super) async fn say_yes_after_draft(
        &self,
        owner: &str,
        artifact: &str,
        yes: YesAfterDraft,
    ) -> Reply<Artifact> {
        let tap = tap(owner, &yes.request_id);
        let turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        let there = self.store.artifact(SPACE, artifact).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let known = all.usable(&there.kind)?;
        if !self.store.was_made(tap).await? {
            let then = self.acts_after_draft(known, &there, None).await?;
            if then.is_empty() {
                return Err(outdated("Look again at what your rules can do."));
            }
            read_draft(yes.by_itself.as_deref(), &then)?;
        }
        let of_kind = known.of_kind(&there);
        let said = DraftYes {
            artifact,
            version: &yes.version,
            reading: yes.reading.unwrap_or_default(),
            again: yes.again,
            names: &titles(yes.by_itself.as_deref()),
            places: &known.draft_places(&there),
            tasks: &tasks_of(&there),
            kind: &of_kind,
        };
        did(self.store.say_yes_after_draft(tap, said, now()).await?)?;
        drop(turn);
        self.changed();
        self.rules_soon(artifact);
        self.show_artifact(&all, artifact).await
    }

    /// What a new rule waits for can be there already, and the last look may be from before.
    /// Without a project everything of the artifact type may be different, so Orchard looks at all of it.
    ///
    /// Which ones that are is known before the owner hears back: whatever comes later is looked at with
    /// what counts then, and a second look would cost a part of somebody's limit for nothing.
    pub(super) async fn look_for_rules(&self, kind: String, project: Option<&str>) {
        let project = project.map(str::to_owned);
        let there = self.store.to_look(SPACE, now()).await;
        self.spawn(|orchard| async move {
            fault::point("looks for rules");
            let looked = match there {
                Ok(mut there) => {
                    there.retain(|one| one.kind == kind);
                    orchard
                        .look_for_rules_of(&kind, project.as_deref(), there)
                        .await
                }
                Err(error) => Err(error.into()),
            };
            if let Err(refusal) = looked {
                eprintln!("Nobody looked for what may act: {}", refusal.message);
            }
        });
    }

    async fn look_for_rules_of(
        &self,
        kind: &str,
        project: Option<&str>,
        there: Vec<ToLook>,
    ) -> Reply<()> {
        let all = self.all_kinds().await?;
        let Some(known) = all.named(kind).filter(|known| known.may_run()) else {
            return Ok(());
        };
        let Some(project) = project else {
            self.look_and_act(known, &there, LookAs::Different).await;
            return Ok(());
        };
        let mut covered = vec![];
        for one in there {
            let Some(there) = self.store.artifact(SPACE, &one.id).await? else {
                continue;
            };
            let of_kind = known.of_kind(&there.artifact);
            let here = self.store.rules_here(SPACE, &one.id, &of_kind, now());
            let mut here = here.await?.into_iter().map(|here| here.rule);
            if here.any(|rule| rule.project == project && rule.choice.who == Who::ByItself) {
                covered.push(one);
            }
        }
        self.look_and_act(known, &covered, LookAs::Different).await;
        Ok(())
    }

    /// Something changed at which the next regular look would ask only later: another rule, another yes to an artifact type or the
    /// end of a pause.
    pub(super) async fn asks_anew_soon(&self) -> Reply<()> {
        for artifact in self.store.artifacts_that_rest(SPACE).await? {
            self.rules_soon(&artifact);
        }
        Ok(())
    }

    /// Something changed at this artifact that can let a rule act.
    pub(super) fn rules_soon(&self, artifact: &str) {
        let artifact = artifact.to_owned();
        self.spawn(|orchard| async move { orchard.act_by_rules(&[artifact]).await });
    }

    /// Does what the owner's rules want by themselves at these. The last reading only says where it is
    /// worth looking again.
    pub(super) async fn act_by_rules(&self, ids: &[String]) {
        for id in ids {
            if self.is_closing() {
                return;
            }
            if let Err(refusal) = self.continue_merge(id).await {
                eprintln!("A confirmed merge could not continue: {}", refusal.message);
            }
            if let Err(refusal) = self.act_by_rules_at(id, false).await {
                eprintln!("A rule could not act: {}", refusal.message);
            }
        }
    }

    /// What rules would do here for tasks that came back is with the owner after this. It does nothing else.
    pub(super) async fn only_ask(&self, id: &str) {
        if let Err(refusal) = self.act_by_rules_at(id, true).await {
            eprintln!("A rule could not ask: {}", refusal.message);
        }
    }

    async fn act_by_rules_at(&self, id: &str, only_asks: bool) -> Reply<()> {
        // Before everything else, because this knows nothing about a question that comes later.
        let asked = self.store.asked_by_rules(SPACE, id).await?;
        if !self.store.acts_by_itself(SPACE).await? {
            return self.ask_no_more(asked, &[]).await;
        }
        let Some(there) = self.store.artifact(SPACE, id).await? else {
            return Ok(());
        };
        let all = self.all_kinds().await?;
        let Some(known) = all
            .named(&there.artifact.kind)
            .filter(|known| known.may_run())
        else {
            return self.ask_no_more(asked, &[]).await;
        };
        let of_kind = known.of_kind(&there.artifact);
        let mut here = self.store.rules_here(SPACE, id, &of_kind, now()).await?;

        // What still goes on for a task that was always there needs no question for another one.
        here.sort_by_key(|one| one.came_back.is_some());
        let mut wanted = vec![];
        for one in here {
            let of = (one.task.clone(), one.rule.action.clone());
            if only_asks && one.came_back.is_none() {
                if one.asked_owner {
                    wanted.push(of);
                }
                continue;
            }
            let choice = &one.rule.choice;
            let may = &one.may;
            let action = known.action_at(&there.artifact, &one.rule.action);
            let impossible = action.as_ref().and_then(|it| it.impossible(&one.fields));
            if may.is_err() || impossible.is_some() {
                let no = may.as_ref().err();
                if let Some(why) = in_the_way(choice, no, impossible, &one.fields)
                    && one.next_try.is_some()
                    && (self.store.next_try_waits(SPACE, &one, id, why, now())).await?
                {
                    self.changed();
                }
                // A tap still works in a paused project, so the question stays there. And one look that could not
                // read it says nothing about what the rule waits for.
                let unknown = there.artifact.why.is_some() && !there.artifact.gone;
                if one.asked_owner && (unknown || matches!(no, Some(No::Paused))) {
                    wanted.push(of);
                }
                continue;
            }
            let has_answer = one.asked_owner && !one.asks_anew;
            if one.came_back.is_some()
                || one.needs.is_some()
                || one.access.asks_once().is_some()
                || one.asked_owner
            {
                wanted.push(of);
            }
            if !one.without_owner() {
                // Whoever waits for the next try of a request hears that it takes longer, and why is with the owner.
                let waits = Unmet::Passes;
                if one.next_try.is_some()
                    && (self.store.next_try_waits(SPACE, &one, id, waits, now())).await?
                {
                    self.changed();
                }
            }
            if has_answer {
                continue;
            }
            // Whatever changes it through Orchard comes before this look, or after the action.
            let turn = self.artifacts.turn(id).await;
            let look = self.look_with(&turn, &all, id).await?;
            fault::point("looked for a rule");
            let to_act = ToActFor {
                artifact: id,
                action: &one.rule.action,
                task: &one.task,
                draft: None,
            };
            self.act_as_allowed(known, to_act, look, turn).await?;
            if one.came_back.is_some() || one.needs.is_some() || one.access.asks_once().is_some() {
                self.changed();
            }
        }
        fault::point("rules looked at");
        self.ask_no_more(asked, &wanted).await
    }

    /// Takes back these questions of rules, except for the tasks and actions for which they still want it.
    async fn ask_no_more(&self, asked: Vec<AskedByRule>, wanted: &[(String, String)]) -> Reply<()> {
        let over = asked.into_iter().filter(|one| !wanted.contains(&one.of));
        let over: Vec<_> = over.map(|one| one.question).collect();
        if !over.is_empty() && self.store.ask_no_more(SPACE, &over, now()).await? {
            self.changed();
        }
        Ok(())
    }

    /// The same for what an agent proposed. It stays a draft if no rule of the owner allows it.
    pub(super) async fn act_for_agent(
        &self,
        all: &AllKinds,
        known: &Arc<Known>,
        draft: &store::ActionView,
        (worker, asker): (&store::Worker, Asker),
    ) -> Reply<()> {
        let Some(task) = draft.task.as_deref() else {
            return Ok(());
        };
        let Some(there) = self.store.artifact(SPACE, &draft.artifact).await? else {
            return Ok(());
        };
        let of_kind = known.of_kind(&there.artifact);
        let here = self
            .store
            .rules_here(SPACE, &draft.artifact, &of_kind, now());
        let theirs = match asker {
            Asker::Lead => Who::Lead,
            Asker::Worker => Who::Worker,
            Asker::Orchard => Who::ByItself,
        };
        let mut here = here.await?.into_iter();
        let is_theirs = here.any(|one| {
            one.task == task && one.rule.action == draft.action && one.rule.choice.who == theirs
        });
        if !is_theirs {
            return Ok(());
        }
        // If nobody can look now, the owner decides.
        let turn = self.artifacts.turn(&draft.artifact).await;
        let Ok(look) = self.look_with(&turn, all, &draft.artifact).await else {
            return Ok(());
        };
        fault::point("looked for a rule");
        let wanted = ToActFor {
            artifact: &draft.artifact,
            action: &draft.action,
            task,
            draft: Some(Draft {
                id: &draft.id,
                asker,
                worker,
            }),
        };
        self.act_as_allowed(known, wanted, look, turn).await
    }

    async fn act_as_allowed(
        &self,
        known: &Arc<Known>,
        what: ToActFor<'_>,
        look: i64,
        turn: OwnedMutexGuard<()>,
    ) -> Reply<()> {
        let there = self.store.artifact(SPACE, what.artifact).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let action = known.action_at(&there, what.action);
        let Some(action) = action.filter(|action| known.impossible(&there, action).is_none())
        else {
            return Ok(());
        };
        let of_kind = known.of_kind(&there);
        let nameable = self.nameable(what.artifact).await?;
        let operation = operation();
        let by_agent = what.draft.is_some();
        let said = |given: &Values, version: &str| {
            if by_agent && let Some(same) = known.same_as(&there, (&action, given)) {
                return Err(format!("This does the same as “{same}”."));
            }
            if by_agent {
                action.check_credit(given, super::acting::posting_name(&there).as_deref())?;
            }
            let input = action.sent(given, version)?;
            nameable.check(&action, given)?;
            let words = words(&action, &input, there.acts_as.clone());
            Ok((input, words))
        };
        let wanted = ByRule {
            what,
            look,
            kind: &of_kind,
            operation: &operation,
            words: &said,
        };
        let Some(plan) = self.store.prepare_action(SPACE, wanted, now()).await? else {
            return Ok(());
        };
        let merges = store::merges((&known.kind.name, &of_kind), what.action, &plan.input);
        let asked = Asked {
            id: None,
            version: plan.version.clone(),
            input: plan.input.clone(),
            last: Last::Rule(Arc::new(plan)),
            account: account_of(&there),
            theirs: there.theirs,
            runs: action.runs.clone(),
            did_it: action.did_it,
            only_asks: action.only_asks(),
            settings: of_kind.settings,
            merges,
            operation,
        };
        self.carry_out(known, asked, what.artifact, turn).await;
        Ok(())
    }
}

pub(super) fn who(who: Who) -> WhoMay {
    match who {
        Who::Owner => WhoMay::Owner,
        Who::Lead => WhoMay::Lead,
        Who::Worker => WhoMay::Worker,
        Who::ByItself => WhoMay::ByItself,
    }
}

fn rule_words(mut says: String, asks_to_merge: bool) -> String {
    if asks_to_merge {
        says.push_str(" Orchard asks you before a merge.");
    }
    says
}

const FILES: &str = "The files of this artifact type changed and need your agreement.";
const CHANGED: &str = "The files of its artifact type, or what you changed about it, have changed. Save it again to say yes to \
                       that.";
const UNPLACED: &str = "Nobody knows for sure where this is, and at some places you changed this action. So only you can \
                        do it until that is known.";
const PAUSED: &str = "The project is paused.";
const ONLY_YOU: &str = "Only you can do this now, because your rules act there from then on.";

/// What the owner read, for what is kept with their yes.
pub(super) fn titles(shown: Option<&[ActsThen]>) -> Vec<String> {
    let shown = shown.unwrap_or_default().iter();
    let named = shown
        .filter(|one| one.asks != Some(true))
        .map(|one| match one.who {
            Some(WhoMay::Lead) => format!("The Lead: {}", one.title),
            Some(WhoMay::Worker) => format!("The worker: {}", one.title),
            _ => one.title.clone(),
        });
    named.collect()
}

/// The tasks that [`Orchard::acts_after_draft`] asks.
pub(super) fn tasks_of(there: &ArtifactView) -> Vec<String> {
    let links = there.links.iter().filter(|link| link.confirmed);
    links.map(|link| link.task.clone()).collect()
}

/// Why no rule acts at what is or was a draft.
fn of_draft(drafted: Drafted) -> Option<&'static str> {
    match drafted {
        Drafted::No => None,
        Drafted::Still => Some("It is a draft, and nothing happens at a draft by itself."),
        Drafted::Unknown => {
            Some("Nobody knows now whether it is a draft, so nothing happens here by itself.")
        }
        Drafted::Untold => Some(
            "This is a pull request, and its artifact type does not say whether it is a draft. So nothing happens here by itself.",
        ),
        Drafted::Unapproved => Some(
            "It was a draft, or can have been one. It acts here only after your yes to exactly what is there now.",
        ),
    }
}

/// Why nobody but the owner merges it now, and if it is on hold not even they.
pub(super) fn of_merge(merging: Merging) -> Option<&'static str> {
    match merging {
        Merging::Free => None,
        Merging::Replaced => Some(Merging::REPLACED),
        Merging::Unaccepted => Some(Merging::UNACCEPTED),
        Merging::Sending => Some("Orchard is still checking what reached GitHub."),
        Merging::TakenBack => Some("You took this work back. It cannot merge by itself."),
        Merging::Held => Some("It is on hold, so nothing merges it."),
        Merging::HoldUnknown => {
            Some("Nobody can tell now whether somebody holds this merge, so nothing merges it.")
        }
        Merging::OnOpen => Some(Merging::ON_OPEN),
        Merging::Out => Some(Merging::OUT),
        Merging::OnAnother => Some(Merging::ON_ANOTHER),
        Merging::Opposed => Some(
            "Somebody still wants changes in it, or nobody can tell. So nothing merges it by itself.",
        ),
        Merging::Unchecked => Some(
            "It merges by itself only once exactly what is there now has passed its checks, where it is or in Orchard.",
        ),
        Merging::Unreviewed => Some(Merging::UNREVIEWED),
        Merging::NeedsApproval => Some(
            "It merges by itself only once somebody has reviewed exactly what is there now, where it is or in Orchard.",
        ),
    }
}

/// Why a rule does nothing here now, although all of its conditions may hold.
fn rests(choice: &Choice, standing: Standing) -> Option<String> {
    let by_itself = choice.who == Who::ByItself;
    let hours = choice.every_hours.unwrap_or(0);
    let why = if standing.rests {
        CHANGED
    } else if let Some(why) = of_draft(standing.drafted) {
        why
    } else if let Some(why) = of_merge(standing.merging) {
        why
    } else if standing.unplaced {
        UNPLACED
    } else if standing.paused {
        PAUSED
    } else if !standing.confirmed {
        "You did not confirm this link yet. Do that first."
    } else if let Some(last) = standing.interrupted {
        if last {
            "The program stopped three times before it could send the merge. You can try again."
        } else {
            "The program stopped before it could send the merge. Orchard will try again after a pause."
        }
    } else if standing.in_a_row >= IN_A_ROW {
        return Some(format!(
            "It happened {IN_A_ROW} times in a row. It goes on once you did something here."
        ));
    } else if standing.at_work {
        "What it would ask for is at work already."
    } else if by_itself && standing.is_next_try() {
        match standing.last.and_then(|last| last.next_in) {
            None => "It failed, and Orchard does not try again by itself for this version.",
            Some(0) => return None,
            Some(_) => "It failed. The next try comes after a pause.",
        }
    } else if standing.last.is_some_and(|last| last.same_version) {
        "It was asked for already."
    } else if by_itself && standing.acted_on_version {
        "It was done or tried for this version already."
    } else if standing
        .last_ago
        .is_some_and(|ago| ago < hours * 60 * 60_000)
    {
        "It happened not long ago, so it waits."
    } else if by_itself && standing.same_grounds && !choice.goes_on() {
        "It was done or tried already, and nothing that it names is different since."
    } else {
        return None;
    };
    Some(why.into())
}

fn shown(
    all: &AllKinds,
    artifacts: &[store::ArtifactView],
    rule: RuleView,
    paused: bool,
    kept: &BTreeMap<Action, KeptForPerson>,
) -> ActionRule {
    let known = all.named(&rule.kind);
    let there = |id: &String| artifacts.iter().find(|one| one.id == *id);
    let there = rule.artifact.as_ref().and_then(there);
    let as_it_was = known.and_then(|known| match there {
        Some(there) => {
            let now = known.action_at(there, &rule.action);
            now.filter(|now| known.shown(now) == rule.digest)
        }
        None => known.action_shown(&rule.action, &rule.digest),
    });
    let holds = as_it_was.is_some();
    let action = as_it_was.or_else(|| match (known?, there) {
        (known, Some(there)) => known.action_at(there, &rule.action),
        (known, None) => known.action_everywhere(&rule.action),
    });
    let choice = &rule.choice;
    let is_owner = choice.who == Who::Owner;
    let is_yes = |known: &&Arc<Known>| {
        (action.as_ref()).is_some_and(|action| known.is_yes_after_draft(action))
    };
    let rests = match known {
        None => Some("Its artifact type is not there."),
        Some(_) if known.as_ref().is_some_and(is_yes) => Some(ONLY_YOU),
        Some(known) if !known.may_run() => Some(FILES),
        Some(_) if !holds => Some(CHANGED),
        Some(_) if paused => Some(PAUSED),
        Some(_) => None,
    };
    let limit = |(name, limit): (&String, &Limit)| {
        let (mut is, mut from, mut steps) = (None, None, None);
        let (mut least, mut most) = (None, None);
        match limit {
            Limit::Is(value) => is = Some(scalar(value)),
            Limit::Step {
                from: field,
                step,
                at_least,
                at_most,
            } => {
                from = Some(field.clone());
                steps = Some(number(*step));
                (least, most) = (*at_least, *at_most);
            }
            Limit::Within { at_least, at_most } => (least, most) = (*at_least, *at_most),
            Limit::Open => return None,
        }
        Some(InputLimit {
            name: name.clone(),
            is,
            from,
            step: steps,
            at_least: least.map(number),
            at_most: most.map(number),
        })
    };
    let always = (action.as_ref().filter(|_| !is_owner)).and_then(|action| {
        let does = Does {
            kind: &rule.kind,
            name: &action.name,
            runs: &action.runs,
            later: action.later.as_ref(),
            share: known.and_then(|known| known.kind.share.as_ref()),
            said: [&action.fixed_at(None), &choice.says_already()],
        };
        does.all().iter().find_map(|one| kept.get(one)).cloned()
    });
    let asks_to_merge =
        !is_owner && always.is_none() && choice.leaves_open() && kept.contains_key(&Action::Merge);
    ActionRule {
        who: who(choice.who),
        conditions: (choice.conditions.iter())
            .map(super::kinds::condition)
            .collect(),
        input: choice.input.iter().filter_map(limit).collect(),
        every_hours: choice.every_hours,
        when: choice.ready.clone(),
        again: choice.again.map(|again| Again {
            tries: again.tries,
            minutes: again.minutes,
        }),
        rests: rests.filter(|_| !is_owner).map(Into::into),
        kept: always,
        save_again: (!is_owner && rests == Some(CHANGED) && action.is_some()).then_some(true),
        title: action.map_or_else(|| rule.action.clone(), |action| action.title),
        kind_id: rule.kind,
        action: rule.action,
        says: rule_words(rule.says, asks_to_merge),
        by: rule.by,
        at: moment(rule.at),
        number: rule.number,
        task_id: rule.task,
        artifact_id: rule.artifact,
    }
}

fn a_number(name: &str, given: &Scalar) -> Reply<f64> {
    match value(name, given)? {
        Value::Number(n) => Ok(n),
        _ => {
            let why = format!("{name} needs a number as its limit.");
            Err(Refusal::new(Problem::Invalid, why))
        }
    }
}

fn condition(given: &Condition) -> Reply<OfCore> {
    let name = &*given.field;
    let test = match (&given.is, &given.at_least, &given.at_most) {
        (Some(is), None, None) => Test::Is(value(name, is)?),
        (None, Some(least), None) => Test::AtLeast(a_number(name, least)?),
        (None, None, Some(most)) => Test::AtMost(a_number(name, most)?),
        _ => {
            let why = "A condition has exactly one of `is`, `atLeast` and `atMost`.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
    };
    Ok(OfCore {
        of: Of::at(&given.field),
        test,
    })
}

/// What each input may be, as far as the owner limited it.
fn limits(given: &[InputLimit]) -> Reply<BTreeMap<String, Limit>> {
    let refuse = |why: String| Err(Refusal::new(Problem::Invalid, why));
    let mut all = BTreeMap::new();
    for one in given {
        let of = |n: &Option<Scalar>| n.as_ref().map(|n| a_number(&one.name, n)).transpose();
        let (at_least, at_most) = (of(&one.at_least)?, of(&one.at_most)?);
        let bounded = at_least.is_some() || at_most.is_some();
        let limit = match (&one.is, &one.from, &one.step) {
            (Some(is), None, None) if !bounded => Limit::Is(value(&one.name, is)?),
            (None, Some(from), Some(step)) => Limit::Step {
                from: from.clone(),
                step: a_number(&one.name, step)?,
                at_least,
                at_most,
            },
            (None, None, None) if bounded => Limit::Within { at_least, at_most },
            _ => return refuse(format!("The limit of {} makes no sense.", one.name)),
        };
        if all.insert(one.name.clone(), limit).is_some() {
            return refuse(format!("{} is there twice.", one.name));
        }
    }
    Ok(all)
}

fn approval_words(
    decision: &orchard_core::artifact::Decision,
    merge: bool,
    follows: &str,
    possible: Option<&OfCore>,
    fields: &[Titled],
    below: Option<&str>,
) -> Option<String> {
    if !decision.armed() {
        return None;
    }
    let reasons = &decision.reasons;
    if merge && reasons.is_empty() {
        return Some("Orchard will merge it automatically.".into());
    }
    let mut waits = Vec::new();
    for &why in reasons {
        let words = match why {
            // The rule itself names its conditions.
            Reason::Condition => continue,
            Reason::Possible | Reason::Checks | Reason::Review
                if reasons.contains(&Reason::Unreadable) =>
            {
                continue;
            }
            Reason::Possible => possible.map_or_else(
                || why.ends_when().to_owned(),
                |test| condition_words(test, fields),
            ),
            Reason::Lower => below.map_or_else(
                || why.ends_when().to_owned(),
                |title| format!("“{title}” is merged"),
            ),
            _ => why.ends_when().to_owned(),
        };
        if !waits.contains(&words) {
            waits.push(words);
        }
    }
    let when = if waits.is_empty() {
        String::new()
    } else {
        format!("Once {}, ", waits.join(" and "))
    };
    if merge && reasons == &[Reason::Lower] {
        Some(format!("{when}Orchard will merge this change."))
    } else {
        Some(format!("{when}Orchard may {follows}."))
    }
}

#[derive(Default)]
pub(super) struct ApprovalLines {
    pub checked: Vec<AcceptanceEffect>,
    pub unchecked: Option<AcceptanceEffect>,
}

impl AllKinds {
    pub(super) fn at_approval(&self, task: &str, at: &store::AtApproval) -> Option<ApprovalLines> {
        use orchard_core::merging::confirmed::Step;
        use store::RuleOutcome::{Impossible, OnCard, OwnerOnly};
        enum Line<'a> {
            Action(AcceptanceEffect),
            Unchecked(&'a store::StoredRule),
            InProgress,
        }
        let there = &at.artifact;
        let known = self.named(&there.kind).filter(|k| k.may_run());
        let mut list = vec![];
        let target = format!("{}@{}", there.id, there.version);
        let progress = merge_progress(ongoing(there), at.progress);
        if let Some(merge) = &progress
            && super::show::is_open_for(task, there)
        {
            list.push(AcceptanceEffect {
                says: super::artifacts::merge_words(there, &merge.says),
                fact: AcceptanceFact {
                    kind: AcceptanceKind::Merge,
                    target: target.clone(),
                    later: false,
                    then: vec![],
                },
                rules: None,
            });
        }
        if let Some((number, step, paused)) = at.confirmed {
            let when = if paused {
                "when the project goes on"
            } else {
                "now"
            };
            let what = match step {
                Step::MakeReady => "make the draft ready and merge it",
                Step::Merge => "merge it",
            };
            list.push(AcceptanceEffect {
                says: super::artifacts::merge_words(
                    there,
                    &format!("Your earlier confirmation may {what} {when}."),
                ),
                fact: AcceptanceFact {
                    kind: AcceptanceKind::Action,
                    target: format!("{target}@yes{number}@{step:?}"),
                    later: paused,
                    then: vec![],
                },
                rules: None,
            });
        }
        let resolved = known.map(|k| (k, k.of_kind(there), k.fields_at(there)));
        let rows = at.rules.stored.iter().map(|stored| {
            let unchecked = OnCard(Line::Unchecked(stored));
            let one = match at.rules.resolve(stored, there) {
                OwnerOnly => return OwnerOnly,
                Impossible => return Impossible,
                OnCard(None) => return unchecked,
                OnCard(Some(one)) => one,
            };
            let rule = &one.rule;
            let Some((known, kind, fields)) = &resolved else {
                return unchecked;
            };
            let Some(action) = known.action_at(there, &rule.action) else {
                return unchecked;
            };
            let state = there.fields.get("state");
            let merge = rule.action == "merge" && kind.merge.is_some();
            if merge && progress.is_some() && super::show::is_open_for(task, there) {
                return OnCard(Line::InProgress);
            }
            let mut decision = one.automatic_decision(kind);
            let possible = decision.at_action(&action, &one.fields);
            let follows = follows_rule(rule, &action.title, fields);
            let below = one.source.as_ref().map(|(_, title)| title.as_str());
            let Some(words) =
                approval_words(&decision, merge, &follows.title, possible, fields, below)
            else {
                return OwnerOnly;
            };
            let words = if merge && matches!(state, Some(Value::Text(s)) if s == "closed") {
                "The merge rule waits for this pull request to reopen.".into()
            } else {
                words
            };
            let (what, says) = if merge {
                (
                    AcceptanceKind::Merge,
                    super::artifacts::merge_words(there, &words),
                )
            } else {
                (
                    AcceptanceKind::Action,
                    format!("“{}” · {words}", there.title),
                )
            };
            let target = format!(
                "{target}@{}@{}@{}@{}",
                one.task,
                rule.number,
                rule.action,
                crate::hash(&says)
            );
            OnCard(Line::Action(AcceptanceEffect {
                fact: AcceptanceFact {
                    kind: what,
                    target,
                    later: one.standing.paused,
                    then: vec![follows.fact],
                },
                rules: Some(vec![rule.says.clone()]),
                says,
            }))
        });
        let mut unknown = Vec::new();
        let reviews = at.rules.reviews.iter().map(|rule| {
            if rule.armed {
                OnCard(Line::Action(super::behind::review_effect(rule)))
            } else {
                OwnerOnly
            }
        });
        for line in at.rules.account(rows.chain(reviews))? {
            match line {
                Line::Action(effect) => list.push(effect),
                Line::InProgress => {}
                Line::Unchecked(row) => unknown.push(row),
            }
        }
        let unchecked = (!unknown.is_empty()).then(|| {
            let says = unchecked_rules(
                unknown.iter().map(|r| r.action.as_str()),
                there.place.before.as_deref(),
            );
            let keys: Vec<_> = unknown.iter().map(|r| &r.identity).collect();
            let mut identity = serde_json::to_string(&keys).expect("rule identities are text");
            if let Some(place) = &there.place.before {
                identity.push_str(place);
            }
            let key = crate::hash(&identity);
            AcceptanceEffect {
                says,
                fact: AcceptanceFact {
                    kind: AcceptanceKind::Action,
                    target: format!("{target}@unchecked@{key}"),
                    later: true,
                    then: vec![],
                },
                rules: None,
            }
        });
        Some(ApprovalLines {
            checked: list,
            unchecked,
        })
    }
}

impl store::ListRules for AllKinds {
    fn kind(&self, there: &ArtifactView) -> Option<store::OfKind> {
        let known = self.named(&there.kind)?;
        (known.kind.icon.as_deref() == Some("pull_request")
            && known.may_run()
            && there.why.is_none())
        .then(|| known.of_kind(there))
    }

    fn says(
        &self,
        there: &ArtifactView,
        one: &store::RuleHere,
        after: Merging,
        below: Option<&str>,
        progress: Option<store::ActionProgress>,
    ) -> Option<String> {
        let known = self.named(&there.kind)?;
        let action = known.action_at(there, "merge")?;
        if action.rests.is_some() || action.impossible(&one.fields).is_some() {
            return None;
        }
        let automatic = merge_by_rule(
            one,
            &known.of_kind(there),
            &known.fields_at(there),
            after,
            below,
        );
        let merge = merge_progress(automatic, progress)?;
        merge
            .on_acceptance
            .then(|| super::artifacts::merge_words(there, &merge.says))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_asks_first_is_no_yes_to_the_same_by_itself() {
        let one = |asks| ActsThen {
            decision: None,
            task_id: None,
            permission: None,
            action: "merge".into(),
            title: "Merge".into(),
            shown: "k1".into(),
            asks,
            asks_to_merge: None,
            waits_for_link: None,
            who: None,
        };
        let (acts, asks) = ([one(None)], [one(Some(true))]);
        assert!(has_read(Some(&acts), &acts) && has_read(Some(&asks), &asks));
        assert!(has_read(Some(&acts), &asks), "less is no news");
        assert!(!has_read(Some(&asks), &acts));
        let sometimes = [ActsThen {
            asks_to_merge: Some(true),
            ..one(None)
        }];
        assert!(!has_read(Some(&asks), &sometimes));
        assert!(!has_read(Some(&sometimes), &acts));
        assert!(has_read(Some(&sometimes), &asks));
        assert!(has_read(Some(&acts), &sometimes));
        assert_eq!(titles(Some(&acts)), ["Merge"]);
        assert!(titles(Some(&asks)).is_empty(), "nobody said yes to it");
    }

    fn merge_rule() -> store::RuleHere {
        store::RuleHere {
            moved: false,
            source: None,
            unreadable: false,
            draft: Default::default(),
            access: store::RuleAccess::Allowed,
            may: Ok(Values::new()),
            merges_by_itself: true,
            merges_after_lower: false,
            task: "t".into(),
            rule: RuleView {
                project: "p".into(),
                number: 1,
                kind: "orchard/pull-request".into(),
                action: "merge".into(),
                task: None,
                artifact: None,
                choice: Choice {
                    who: Who::ByItself,
                    conditions: vec![OfCore {
                        of: Of::Field("approvals".into()),
                        test: Test::AtLeast(1.),
                    }],
                    input: BTreeMap::new(),
                    every_hours: None,
                    ready: None,
                    again: None,
                },
                says: String::new(),
                digest: "a".into(),
                by: "owner".into(),
                at: 1,
            },
            fields: Values::from([
                ("approvals".into(), Value::Number(0.)),
                ("reviews_awaited".into(), Value::Number(1.)),
            ]),
            standing: Standing {
                confirmed: true,
                ..Standing::default()
            },
            next_try: None,
            came_back: None,
            rests_until_change: false,
            asked_owner: false,
            asks_anew: false,
            needs: None,
            asks_to_merge: false,
        }
    }

    #[test]
    fn every_reason_is_compared_before_approval_and_after_the_wait() {
        use Reason::*;
        use orchard_core::{
            artifact::DecidedBy,
            merging::{InOrchard, MergeOf, Place, Work},
            needs_person::Level,
        };

        #[derive(Clone)]
        struct Case {
            rule: store::RuleHere,
            here: InOrchard,
            possible: bool,
        }
        enum Ends {
            Tap(fn(&mut Case)),
            Outside(fn(&mut Case)),
        }
        use Ends::*;

        fn block(c: &mut Case, why: Reason) -> Ends {
            let r = &mut c.rule;
            let at = &mut r.standing;
            match why {
                AsksFirst => {
                    r.rule.choice.who = Who::Owner;
                    Tap(|c| c.rule.rule.choice.who = Who::ByItself)
                }
                Access => {
                    r.access = store::RuleAccess::Needs("change");
                    Tap(|c| c.rule.access = store::RuleAccess::Allowed)
                }
                ProjectLimit => {
                    r.needs = Some(store::NeedsPerson {
                        action: Action::Merge,
                        level: Level::Space,
                        id: None,
                        name: String::new(),
                        number: 1,
                        at: 1,
                        by: "owner".into(),
                    });
                    Tap(|c| c.rule.needs = None)
                }
                Draft => {
                    at.drafted = Drafted::Unapproved;
                    Tap(|c| c.rule.standing.drafted = Drafted::No)
                }
                Changed => {
                    at.rests = true;
                    Tap(|c| c.rule.standing.rests = false)
                }
                TooOften => {
                    at.in_a_row = IN_A_ROW;
                    Tap(|c| c.rule.standing.in_a_row = 0)
                }
                Held => {
                    c.here.held = true;
                    Tap(|c| c.here.held = false)
                }
                Out => {
                    c.here.place = Place::Out;
                    Tap(|c| c.here.place = Place::Free)
                }
                Opposed => {
                    c.here.opposed = true;
                    Tap(|c| c.here.opposed = false)
                }
                TakenBack => {
                    c.here.taken_back = true;
                    Tap(|c| c.here.taken_back = false)
                }
                Question => {
                    r.asked_owner = true;
                    Outside(|c| c.rule.asked_owner = false)
                }
                Already => {
                    at.acted_on_version = true;
                    at.same_grounds = true;
                    Outside(|c| {
                        c.rule.standing.acted_on_version = false;
                        c.rule.standing.same_grounds = false;
                    })
                }
                NoMoreTries => {
                    at.interrupted = Some(true);
                    Outside(|c| c.rule.standing.interrupted = None)
                }
                DifferentWork => {
                    c.here.work = Work::Replaced;
                    Outside(|c| c.here.work = Work::Accepted)
                }
                ReviewInOrchard => {
                    c.here.awaited = true;
                    Outside(|c| c.here.awaited = false)
                }
                Acceptance => {
                    c.here.work = Work::Unaccepted;
                    Outside(|c| c.here.work = Work::Accepted)
                }
                Unlisted => {
                    r.came_back = Some(store::CameBack::TakenUp);
                    r.rests_until_change = true;
                    Outside(|c| {
                        c.rule.came_back = None;
                        c.rule.rests_until_change = false;
                    })
                }
                Moved => {
                    r.moved = true;
                    Tap(|c| c.rule.moved = false)
                }
                Unplaced => {
                    at.unplaced = true;
                    if r.access == store::RuleAccess::Allowed {
                        r.access = store::RuleAccess::Owner;
                    }
                    Outside(|c| {
                        c.rule.standing.unplaced = false;
                        if c.rule.access == store::RuleAccess::Owner {
                            c.rule.access = store::RuleAccess::Allowed;
                        }
                    })
                }
                OtherCard => {
                    c.here.held_on_other_card = true;
                    Outside(|c| c.here.held_on_other_card = false)
                }
                SourceHold => {
                    r.fields.insert("hold".into(), Value::YesNo(true));
                    Outside(|c| {
                        c.rule.fields.insert("hold".into(), Value::YesNo(false));
                    })
                }
                SourceObjection => {
                    r.fields.insert("clear".into(), Value::YesNo(false));
                    Outside(|c| {
                        c.rule.fields.insert("clear".into(), Value::YesNo(true));
                    })
                }
                Unreadable => {
                    r.fields.remove("hold");
                    Outside(|c| {
                        c.rule.fields.insert("hold".into(), Value::YesNo(false));
                    })
                }
                Possible => {
                    c.possible = false;
                    Outside(|c| c.possible = true)
                }
                Paused => {
                    at.paused = true;
                    Outside(|c| c.rule.standing.paused = false)
                }
                Condition => {
                    r.rule.choice.conditions = merge_rule().rule.choice.conditions;
                    Outside(|c| {
                        c.rule.fields.insert("approvals".into(), Value::Number(1.));
                    })
                }
                Time => {
                    r.rule.choice.every_hours = Some(1);
                    at.last_ago = Some(10);
                    Outside(|c| c.rule.standing.last_ago = Some(3_600_000))
                }
                Retry => {
                    at.interrupted = Some(false);
                    Outside(|c| c.rule.standing.interrupted = None)
                }
                AtWork => {
                    at.at_work = true;
                    Outside(|c| c.rule.standing.at_work = false)
                }
                Checks => {
                    r.fields.insert("checked".into(), Value::YesNo(false));
                    Outside(|c| {
                        c.rule.fields.insert("checked".into(), Value::YesNo(true));
                    })
                }
                Review => {
                    c.here.reviewed = false;
                    Outside(|c| {
                        c.rule.fields.insert("approvals".into(), Value::Number(1.));
                    })
                }
                Push => {
                    c.here.sending = true;
                    Outside(|c| c.here.sending = false)
                }
                Lower => {
                    if c.here.place == Place::Free {
                        c.here.place = Place::OnOpen;
                    }
                    Outside(|c| {
                        if c.here.place == Place::OnOpen {
                            c.here.place = Place::Free;
                        }
                    })
                }
            }
        }

        let yes = |field: &str| {
            vec![OfCore {
                of: Of::Field(field.into()),
                test: Test::Is(Value::YesNo(true)),
            }]
        };
        let source = MergeOf {
            hold: "hold".into(),
            unopposed: yes("clear"),
            checked: yes("checked"),
            reviewed: merge_rule().rule.choice.conditions,
            ..MergeOf::default()
        };
        let kind = store::OfKind {
            merge: Some(source.clone()),
            ..store::OfKind::default()
        };
        let mut rule = merge_rule();
        rule.rule.choice.conditions.clear();
        for field in ["hold", "clear", "checked"] {
            rule.fields
                .insert(field.into(), Value::YesNo(field != "hold"));
        }
        let clear = Case {
            rule,
            here: InOrchard {
                reviewed: true,
                ..InOrchard::default()
            },
            possible: true,
        };
        let acts = |c: &Case| {
            let r = &c.rule;
            let merging = Merging::of(Some(&source), &r.fields, c.here);
            c.possible
                && r.without_owner()
                && r.rule
                    .choice
                    .allows(
                        Asker::Orchard,
                        &Values::new(),
                        &r.fields,
                        Standing {
                            merging,
                            ..r.standing
                        },
                        None,
                    )
                    .is_ok()
        };
        let decision = |c: &Case| {
            let mut rule = c.rule.clone();
            rule.source = Some((c.here, String::new()));
            let mut d = rule.automatic_decision(&kind);
            d.add(!c.possible, Possible);
            assert_eq!(!rule.actions_without_owner(&kind).is_empty(), d.armed());
            d
        };
        let card = |c: &Case| {
            let follows = follows_rule(&c.rule.rule, "Merge", &[]);
            approval_words(&decision(c), true, &follows.title, None, &[], None)
        };
        assert!(acts(&clear));
        let mut other_link = clear.clone();
        other_link.here.held_at_source = true;
        assert!(!acts(&other_link));
        assert_eq!(decision(&other_link).reasons, [SourceHold]);
        assert!(card(&other_link).unwrap().contains(SourceHold.ends_when()));
        other_link.here.held_at_source = false;
        assert!(acts(&other_link));
        for &why in Reason::ALL {
            let mut c = clear.clone();
            let end = block(&mut c, why);
            assert!(!acts(&c), "{why:?}");
            assert_eq!(decision(&c).reasons, [why]);
            let line = card(&c);
            match end {
                Outside(change) => {
                    change(&mut c);
                    assert!(acts(&c), "{why:?}");
                    assert_eq!(why.decided_by(), DecidedBy::Itself);
                    let words = line.unwrap_or_else(|| panic!("missing {why:?}"));
                    let action = if why == Lower {
                        "will merge this change"
                    } else {
                        "may merge it"
                    };
                    assert!(words.contains(action), "{why:?} {words}");
                    assert!(
                        words.contains(if why == Condition {
                            "when "
                        } else {
                            why.ends_when()
                        }),
                        "{why:?} {words}"
                    );
                }
                Tap(tap) => {
                    assert_eq!(why.decided_by(), DecidedBy::Person);
                    assert!(line.is_none(), "{why:?}");
                    for &other in Reason::ALL {
                        let mut both = c.clone();
                        if let Outside(change) = block(&mut both, other) {
                            assert!(!acts(&both), "{why:?} + {other:?}");
                            // Until the place is known, its own action might still match the rule.
                            assert_eq!(
                                card(&both).is_some(),
                                why == Changed && other == Unplaced,
                                "{why:?} + {other:?}"
                            );
                            change(&mut both);
                            assert!(
                                card(&both).is_none() && !acts(&both),
                                "{why:?} after {other:?}"
                            );
                            tap(&mut both);
                            assert!(acts(&both), "{why:?} after {other:?} and tap");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_announced_merge_matches_the_rule_after_acceptance() {
        use Merging::*;
        let kind = store::OfKind::default();
        for (after, wait, words) in [
            (Free, "", Some("merge it automatically")),
            (Free, "retry", Some("try the merge again")),
            (Free, "time", Some("try the merge again")),
            (Free, "paused", Some("When the project goes on")),
            (Free, "changed", None),
            (Free, "last try", None),
            (Unchecked, "waiting", Some("waiting for the checks")),
            (Unchecked, "failed", None),
            (Unchecked, "unknown", None),
            (NeedsApproval, "requested", Some("waiting for a review")),
            (NeedsApproval, "", None),
            (Sending, "", Some("checking what reached GitHub")),
            (Held, "", None),
            (HoldUnknown, "", None),
            (TakenBack, "", None),
            (Replaced, "", None),
            (Opposed, "", None),
            (Unaccepted, "", None),
            (OnOpen, "", None),
            (OnAnother, "", None),
            (Out, "", None),
            (Free, "lower", Some("Once “Data” is merged")),
            (
                Sending,
                "lower",
                Some("Merge “Data” first. Orchard is still checking what reached GitHub."),
            ),
            (Held, "lower", None),
            (Unaccepted, "lower", None),
        ] {
            let mut one = merge_rule();
            one.rule.choice.conditions.clear();
            let below = (wait == "lower").then_some("Data");
            one.standing.merging = if below.is_some() { OnOpen } else { Unaccepted };
            one.merges_by_itself = false;
            one.standing.paused = wait == "paused";
            one.standing.rests = wait == "changed";
            one.standing.interrupted = match wait {
                "retry" => Some(false),
                "last try" => Some(true),
                _ => None,
            };
            if wait == "time" {
                one.rule.choice.every_hours = Some(1);
                one.standing.last_ago = Some(1);
            }
            one.fields.insert("checks".into(), Value::Text(wait.into()));
            one.fields.insert(
                "reviews_awaited".into(),
                Value::Number(if wait == "requested" { 1. } else { 0. }),
            );
            let preview = merge_by_rule(&one, &kind, &[], after, below);
            let case = format!("{after:?} {wait}");
            assert_eq!(preview.is_some(), words.is_some(), "{case}");
            if let (Some(effect), Some(words)) = (&preview, words) {
                assert!(effect.says.contains(words), "{case} {effect:?}");
                assert!(effect.on_acceptance && effect.rule.is_some(), "{case}");
            }
            let acts = |one: &store::RuleHere| {
                one.rule
                    .choice
                    .allows(
                        Asker::Orchard,
                        &Values::new(),
                        &one.fields,
                        one.standing,
                        None,
                    )
                    .is_ok()
            };
            assert!(!acts(&one), "{case}");
            one.standing.merging = after;
            one.merges_by_itself = true;
            let accepted = merge_by_rule(&one, &kind, &[], after, below);
            assert_eq!(accepted.is_some(), preview.is_some(), "{case}");
            assert_eq!(
                acts(&one),
                after == Free && (wait.is_empty() || below.is_some()),
                "{case}"
            );
            if let Some(effect) = accepted {
                assert!(!effect.on_acceptance, "{case}");
                assert!(preview.unwrap().says.ends_with(&effect.says), "{case}");
                one.standing.merging = Free;
                one.standing.paused = false;
                one.standing.interrupted = None;
                one.standing.last_ago = None;
                assert!(acts(&one), "{case}");
            }
        }
    }

    #[test]
    fn the_merge_promise_matches_what_an_approval_can_actually_clear() {
        use Merging::*;
        use orchard_core::merging::{InOrchard, MergeOf, Place, Work};
        let yes = |name: &str| {
            vec![OfCore {
                of: Of::Field(name.into()),
                test: Test::Is(Value::YesNo(true)),
            }]
        };
        let kind = store::OfKind {
            merge: Some(MergeOf {
                hold: "hold".into(),
                unopposed: yes("unopposed"),
                checked: yes("checked"),
                reviewed: merge_rule().rule.choice.conditions,
                ..MergeOf::default()
            }),
            ..store::OfKind::default()
        };
        for reason in [
            Free,
            Held,
            HoldUnknown,
            OnOpen,
            Out,
            Opposed,
            OnAnother,
            Unchecked,
            Unreviewed,
            NeedsApproval,
            TakenBack,
            Replaced,
            Unaccepted,
            Sending,
        ] {
            for explicit in [false, true] {
                let mut one = merge_rule();
                if !explicit {
                    one.rule.choice.conditions.clear();
                }
                one.fields.extend([
                    ("hold".into(), Value::YesNo(false)),
                    ("unopposed".into(), Value::YesNo(true)),
                    ("checked".into(), Value::YesNo(reason != Unchecked)),
                    ("checks".into(), Value::Text("waiting".into())),
                    ("reviews_awaited".into(), Value::Number(0.)),
                ]);
                let mut here = InOrchard::default();
                match reason {
                    Free => here.reviewed = true,
                    Held => here.held = true,
                    HoldUnknown => here.hold_unknown = true,
                    OnOpen => here.place = Place::OnOpen,
                    Out => here.place = Place::Out,
                    Opposed => here.opposed = true,
                    OnAnother => here.place = Place::OnAnother,
                    Unchecked | NeedsApproval => {}
                    Unreviewed => here.awaited = true,
                    TakenBack => here.taken_back = true,
                    Replaced => here.work = Work::Replaced,
                    Unaccepted => here.work = Work::Unaccepted,
                    Sending => here.sending = true,
                }
                for approved in [false, true] {
                    one.fields.insert(
                        "approvals".into(),
                        Value::Number(if approved { 1. } else { 0. }),
                    );
                    let at = Merging::of(kind.merge.as_ref(), &one.fields, here);
                    let case = format!("{reason:?} explicit={explicit} approved={approved}");
                    assert_eq!(
                        at,
                        if approved && reason == NeedsApproval {
                            Free
                        } else {
                            reason
                        },
                        "{case}"
                    );
                    one.standing.merging = at;
                    let page = merge_by_rule(&one, &kind, &[], at, None);
                    let acts = one
                        .rule
                        .choice
                        .allows(
                            Asker::Orchard,
                            &Values::new(),
                            &one.fields,
                            one.standing,
                            None,
                        )
                        .is_ok();
                    let words = match at {
                        Free if approved || !explicit => {
                            Some("Orchard will merge it automatically.")
                        }
                        Free | NeedsApproval => {
                            Some("It merges by itself once a reviewer approves.")
                        }
                        Unreviewed => Some(
                            "The review in Orchard is not clear. Only you can merge this change.",
                        ),
                        Unchecked => Some("Orchard is waiting for the checks before it can merge."),
                        Sending => Some("Orchard is still checking what reached GitHub."),
                        Held | HoldUnknown | OnOpen | Out | Opposed | OnAnother | TakenBack
                        | Replaced | Unaccepted => None,
                    };
                    assert_eq!(page.as_ref().map(|m| m.says.as_str()), words, "{case}");
                    assert_eq!(acts, at == Free && (approved || !explicit), "{case}");
                    if at == Unreviewed {
                        assert!(page.unwrap().rule.is_none());
                        assert!(store::RuleHere::owner_next(
                            std::slice::from_ref(&one),
                            &kind,
                            None,
                            false
                        ));
                    }
                }
            }
        }
    }

    #[test]
    fn a_rule_can_merge_even_if_nobody_requested_the_approval() {
        let kind = store::OfKind::default();
        for merging in [Merging::Free, Merging::NeedsApproval, Merging::Sending] {
            for (asked, owner) in [(0., true), (1., false)] {
                let mut one = merge_rule();
                one.standing.merging = merging;
                one.fields
                    .insert("reviews_awaited".into(), Value::Number(asked));
                let preview = merge_by_rule(&one, &kind, &[], merging, None)
                    .expect("the rule can still merge");
                assert!(preview.rule.is_some());
                assert_eq!(
                    preview.says,
                    if merging == Merging::Sending {
                        "Orchard is still checking what reached GitHub."
                    } else {
                        "It merges by itself once a reviewer approves."
                    }
                );
                assert_eq!(
                    store::RuleHere::owner_next(std::slice::from_ref(&one), &kind, None, false),
                    owner
                );
            }
        }
    }

    #[test]
    fn a_manual_merge_is_needed_only_when_nothing_else_is_merging() {
        use super::super::show::{AfterYes, LastSent, Way, after_yes};
        use orchard_core::needs_person::Level;
        use store::{SendingState, Stood};

        let table: serde_json::Value =
            serde_json::from_str(include_str!("../../../../web/tests/merge-cases.json")).unwrap();
        let mut one = merge_rule();
        let kind = store::OfKind::default();
        for row in table["rules"].as_array().unwrap() {
            let rule = row["rule"].as_str().unwrap();
            one.rule.choice.who = if rule == "none" {
                Who::Owner
            } else {
                Who::ByItself
            };
            one.standing.rests = rule == "resting";
            one.standing.acted_on_version = rule == "merging";
            one.needs = (rule == "person").then(|| store::NeedsPerson {
                action: Action::Merge,
                level: Level::Space,
                id: None,
                name: String::new(),
                number: 1,
                at: 1,
                by: "owner".into(),
            });
            for draft in [false, true] {
                one.standing.drafted = if draft { Drafted::Still } else { Drafted::No };
                let automatic = merge_by_rule(&one, &kind, &[], one.standing.merging, None);
                let progress =
                    (!draft && rule == "merging").then_some(store::ActionProgress::Running);
                let state = merge_progress(automatic, progress);
                let expected = (!draft).then(|| row["merging"].as_str()).flatten();
                assert_eq!(
                    state.as_ref().map(|one| one.says.as_str()),
                    expected,
                    "{rule} draft={draft}"
                );
                let fields = Values::from([
                    ("merge".into(), Value::Text("ready".into())),
                    ("draft".into(), Value::YesNo(draft)),
                ]);
                let owner =
                    store::RuleHere::owner_next(std::slice::from_ref(&one), &kind, progress, false);
                assert_eq!(owner, state.is_none(), "{rule} draft={draft}");
                let manual = super::super::sending::needs_merge(&fields) && owner;
                for by_hand in [false, true] {
                    let sent = SendingState::Opened {
                        number: 7,
                        as_sent: true,
                        draft,
                        stood: Stood::Open,
                        merged_as: None,
                        by_us: true,
                        created: true,
                    };
                    let last = (!by_hand).then_some(LastSent {
                        state: &sent,
                        base: "main",
                        newest: true,
                        let_be: false,
                    });
                    for opening in table["opening"].as_array().unwrap() {
                        let current = opening["reachable"] == true;
                        let way = Way {
                            opens_itself: by_hand && opening["right"] == true,
                            owner_merges: !by_hand && manual && current,
                            linked_merge: (by_hand && manual && current).then_some(7),
                            has_other: by_hand,
                            has_place: true,
                            ..Way::default()
                        };
                        assert_eq!(
                            after_yes(last, way) == AfterYes::Merge(7),
                            current && !draft && row["needsYou"] == true,
                            "{rule} draft={draft} by_hand={by_hand} {opening}"
                        );
                    }
                }
            }
        }
        one.needs = None;
        one.standing = Standing {
            confirmed: true,
            ..Standing::default()
        };
        one.fields
            .insert("reviews_awaited".into(), Value::Number(0.));
        assert!(store::RuleHere::owner_next(
            std::slice::from_ref(&one),
            &kind,
            None,
            false
        ));
        one.fields
            .insert("checks".into(), Value::Text("none".into()));
        one.rule.choice.conditions = vec![OfCore {
            of: Of::Field("checks_ended_well".into()),
            test: Test::Is(Value::YesNo(true)),
        }];
        assert_eq!(
            merge_by_rule(&one, &kind, &[], one.standing.merging, None),
            None
        );
        assert!(store::RuleHere::owner_next(&[one], &kind, None, false));
    }

    #[test]
    fn whoever_read_that_the_lead_may_did_not_read_that_it_happens_by_itself() {
        let merge = |who| ActsThen {
            decision: None,
            task_id: None,
            asks_to_merge: None,
            waits_for_link: None,
            asks: None,
            action: "merge".into(),
            title: "Merge".into(),
            shown: "k1".into(),
            permission: None,
            who,
        };
        let all = [None, Some(WhoMay::Lead), Some(WhoMay::Worker)];
        for (read, now) in all.iter().flat_map(|one| all.map(|other| (*one, other))) {
            assert_eq!(has_read(Some(&[merge(read)]), &[merge(now)]), read == now);
        }
        let waiting = ActsThen {
            permission: Some("change".into()),
            ..merge(None)
        };
        assert!(!has_read(Some(&[waiting]), &[merge(None)]));
        let every = in_order(all.map(merge).to_vec());
        assert_eq!(
            every.len(),
            3,
            "each is there, although the action is the same"
        );
        let kept = ["Merge", "The Lead: Merge", "The worker: Merge"];
        assert_eq!(titles(Some(&every)), kept);
    }
}
