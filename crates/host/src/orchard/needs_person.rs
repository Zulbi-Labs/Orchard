//! What the owner keeps for a person, for the pages and for their taps. The rule is in
//! [`orchard_core::needs_person`], and the store asks it before anything happens by itself, so nothing here
//! decides whether something may happen. See decision 021.

use std::collections::{BTreeMap, BTreeSet};

use orchard_core::{
    Budget as Spending, RunFor,
    artifact::Who,
    limit::counts_the_rest,
    needs_person::{Action, Level},
    rollout::percent,
};
use orchard_store::{self as store, NeedsAt, Refusal as No, Tapped};

use super::{
    Orchard, Reply, SPACE, nothing_here,
    owner::{did, outdated, tap},
    runs::End,
    show::title_of,
};
use crate::types::*;

/// Of the limit of its account, see [`orchard_core::limit::rest`].
const ENOUGH_LEFT: &str = " once enough of its account's limit is left";

pub(super) fn kept(one: &store::NeedsPerson) -> KeptForPerson {
    KeptForPerson {
        action: action(one.action),
        says: one.says(),
        level: match one.level {
            Level::Workflow => KeptAt::Workflow,
            Level::Task | Level::Changed => KeptAt::Task,
            Level::Space => KeptAt::Space,
            Level::Project => KeptAt::Project,
            Level::Initiative => KeptAt::Initiative,
        },
        id: one.id.clone(),
    }
}

fn action(is: Action) -> KeptAction {
    match is {
        Action::Start => KeptAction::Start,
        Action::Accept => KeptAction::Accept,
        Action::Push => KeptAction::Push,
        Action::Open => KeptAction::Open,
        Action::Answer => KeptAction::Answer,
        Action::Merge => KeptAction::Merge,
        Action::Flag => KeptAction::Flag,
        Action::Outside | Action::Ready | Action::Change | Action::Comment => KeptAction::Outside,
    }
}

fn of_core(is: KeptAction) -> Action {
    match is {
        KeptAction::Start => Action::Start,
        KeptAction::Accept => Action::Accept,
        KeptAction::Push => Action::Push,
        KeptAction::Open => Action::Open,
        KeptAction::Answer => Action::Answer,
        KeptAction::Merge => Action::Merge,
        KeptAction::Flag => Action::Flag,
        KeptAction::Outside => Action::Outside,
    }
}

fn pairs(all: Vec<ThenShown>) -> Vec<store::ThenShown> {
    all.into_iter().map(|one| (one.id, one.about)).collect()
}

impl Orchard {
    pub(super) async fn show_needs_person(&self, at: NeedsAt<'_>) -> Reply<Vec<NeedsPerson>> {
        let all = self.store.needs_person(SPACE, at).await?;
        let all = all.ok_or_else(|| nothing_here("place"))?;
        let all = all.into_iter().map(|one| NeedsPerson {
            action: action(one.action),
            title: one.action.title().into(),
            here: one.here.map(|here| KeptHere {
                number: here.number,
                by: here.by,
                at: super::show::moment(here.at),
            }),
            above: one.above.as_ref().map(kept),
        });
        Ok(all.collect())
    }

    /// What the project or the space keeps for a person, whatever a rule of the project says.
    pub(super) async fn kept_in(&self, project: &str) -> Reply<BTreeMap<Action, KeptForPerson>> {
        let all = self.store.needs_person(SPACE, NeedsAt::Project(project));
        let all = all.await?.unwrap_or_default().into_iter();
        Ok(all
            .filter_map(|one| Some((one.action, kept(&one.above.or(one.here)?))))
            .collect())
    }

    /// What would go on by itself without the setting with this number. Reading it changes nothing. Nothing
    /// would if it ended, and the page still asks at that moment.
    pub(super) async fn show_goes_on_without(&self, number: &str) -> Reply<Vec<WouldGoOn>> {
        let number = number.parse().map_err(|_| nothing_here("setting"))?;
        let then = self.store.goes_on_then(SPACE, number).await?;
        let then = then.unwrap_or_default();
        let tasks = self.store.task_lines(SPACE, None).await?;
        let phase = |id: &str| {
            let mut phases = tasks.iter().flat_map(|task| &task.phases);
            let phase = phases.find(|phase| phase.id == id);
            phase.map(|phase| phase.name.clone()).unwrap_or_default()
        };
        let mut shown = then.shown().into_iter();
        let mut one = |task: &str, says: String| {
            let (id, about) = shown.next().unwrap_or_default();
            WouldGoOn {
                asks_again: (about == "review").then_some(true),
                id,
                about,
                title: title_of(&tasks, task),
                task_id: task.into(),
                says,
            }
        };
        let mut all = vec![];
        for start in &then.starts {
            if !start.away && !start.paused {
                let account = self.account(&start.account).await?;
                if let Some(why) = self.why_not_right_then(start, &account).await? {
                    all.push(one(&start.task, why));
                    continue;
                }
            }
            let when = match () {
                () if start.away => " once it has its turn again",
                () if start.paused => " once its project goes on",
                () if !start.answers && self.waits_for_the_rest(&start.account).await? => {
                    ENOUGH_LEFT
                }
                () => "",
            };
            let says = format!(
                "“{}” starts{when}, as you approved it.",
                phase(&start.phase)
            );
            all.push(one(&start.task, says));
        }
        for goes_on in &then.continues {
            let account = self.account(&goes_on.account).await?;
            let budget = account.budget;
            if !goes_on.away
                && !goes_on.paused
                && !goes_on.limited
                && !matches!(budget, Spending::NotSet | Spending::Spent)
                && let Err(why) = self.after_news(goes_on, &account, true).await
            {
                all.push(one(&goes_on.task, why.message));
                continue;
            }
            let after = match () {
                () if goes_on.away => " once it has its turn again",
                () if goes_on.paused => " once its project goes on",
                () if goes_on.limited => " once the limit of its account ends",
                () if matches!(budget, Spending::NotSet | Spending::Spent) => {
                    " once you allow its account to spend"
                }
                () if self.waits_for_the_rest(&goes_on.account).await? => ENOUGH_LEFT,
                () => "",
            };
            let says = format!(
                "“{}” goes on{after}, because the news came that it waited for.",
                phase(&goes_on.phase)
            );
            all.push(one(&goes_on.task, says));
        }
        for limited in &then.limited {
            if !limited.away
                && !limited.paused
                && !limited.waits
                && let Err(why) = self
                    .after_reset(limited, &self.account(&limited.account).await?, true)
                    .await
            {
                all.push(one(&limited.task, why.message));
                continue;
            }
            let when = match () {
                () if limited.away => " once it has its turn again",
                () if limited.paused => " once its project goes on",
                () if limited.waits => " after the reset",
                () if counts_the_rest(limited.step)
                    && self.waits_for_the_rest(&limited.account).await? =>
                {
                    ENOUGH_LEFT
                }
                () => "",
            };
            let says = format!(
                "“{}” goes on{when}, as you chose it for the limit of {}.",
                phase(&limited.phase),
                self.account(&limited.own).await?.name
            );
            all.push(one(&limited.task, says));
        }
        for flag in &then.flags {
            let says = format!("“{}” goes to {}.", flag.title, percent(flag.to));
            all.push(one(&flag.task, says));
        }
        for task in &then.asks_again {
            all.push(one(task, "Needs your approval again.".into()));
        }
        Ok(all)
    }

    async fn waits_for_the_rest(&self, account: &str) -> Reply<bool> {
        let account = self.account(account).await?;
        Ok(self.known_to_be_kept(&account).await?.is_some())
    }

    pub(super) async fn keep_for_person(
        &self,
        owner: &str,
        at: NeedsAt<'_>,
        keep: AlwaysNeedsPerson,
    ) -> Reply<Vec<NeedsPerson>> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &keep.request_id);
        let kept = self
            .store
            .always_needs_person(tap, at, of_core(keep.action));
        did(kept.await?)?;
        self.wake_after_kept();
        self.show_needs_person(at).await
    }

    pub(super) async fn keep_no_more(
        &self,
        owner: &str,
        at: NeedsAt<'_>,
        no: NeedsNoPerson,
    ) -> Reply<Vec<NeedsPerson>> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &no.request_id);
        let (shown, lets) = (pairs(no.shown), pairs(no.lets));
        let ended = self
            .store
            .needs_no_person(tap, at, no.number, (&shown, &lets));
        match ended.await? {
            Tapped::Refused(No::Outdated) => {
                return Err(outdated("This setting or what would go on has changed."));
            }
            done => did(done)?,
        };
        self.wake_after_kept();
        self.show_needs_person(at).await
    }

    /// Right before an agent begins that nobody tapped for now. Getting ready can take hours, such as on a
    /// full disk, and a setting that came in between still stops it.
    pub(super) async fn needs_no_tap(&self, worker: &store::Worker) -> Reply<()> {
        let why = self.why_not_now(worker).await?;
        why.map_or(Ok(()), |why| Err(Refusal::new(Problem::Blocked, why)))
    }

    async fn why_not_now(&self, worker: &store::Worker) -> Reply<Option<String>> {
        if let Some(kept) = self.store.start_is_kept(worker).await? {
            return Ok(Some(kept.says()));
        }
        let nothing = self.store.lead_has_nothing(worker).await?;
        Ok(nothing.then(|| "Nothing waits for it any more.".into()))
    }

    /// The end of a Lead that did not begin because of [`Self::needs_no_tap`]. It counts as a usual one:
    /// after a failed run no Lead would start by itself, also not for what nothing keeps. The next look
    /// gives the owner what is kept, with the words of the setting.
    pub(super) async fn lead_was_kept(&self, worker: &store::Worker, why: &Refusal) -> Option<End> {
        let standing = self.standing(worker).await.ok()?;
        let still = self.why_not_now(worker).await.ok()??;
        let is_lead = matches!(standing.is_for, RunFor::Lead { .. });
        (is_lead && still == why.message).then(|| {
            let detail = format!("It did not begin. {}", why.message);
            End::new(store::Ending::Finished, detail).because(store::Reason::NotStarted)
        })
    }

    /// Each of these asks the store again, so this only makes them look sooner.
    fn wake_after_kept(&self) {
        self.changed();
        self.maybe_free.notify_one();
        self.create_soon();
    }
}

fn row(step: &str, effect: Action, rules: &store::TaskLimits) -> ActionRow {
    // Sending by a rule checks both limits before either operation.
    let effects = match effect {
        Action::Push | Action::Open => &[Action::Push, Action::Open][..],
        _ => std::slice::from_ref(&effect),
    };
    let at = effects
        .iter()
        .filter_map(|&action| rules.at(step, action))
        .min();
    // The workflow editor saves exactly the checked actions, including
    // when only one of opening and pushing was selected.
    let workflow = orchard_core::needs_person::restriction(
        effect,
        Some(step),
        &rules.workflow,
        &[],
        false,
        None,
    )
    .is_some();
    let title = match effect {
        Action::Open => "Open a draft",
        Action::Answer => "Reply",
        Action::Merge => "Merge",
        _ => effect.title(),
    };
    ActionRow {
        step: step.into(),
        action: effect.name().into(),
        title: title.into(),
        workflow: if workflow { "Ask me" } else { "No limit" }.into(),
        task: match (at, effect) {
            (Some(_), _) => "Ask me",
            (_, Action::Start | Action::Open | Action::Push | Action::Flag) => "If approved",
            _ => "By rule",
        }
        .into(),
        source: at.map(|level| {
            match level {
                Level::Space => "Space",
                Level::Project => "Project",
                Level::Initiative => "Initiative",
                Level::Task => "This task",
                Level::Workflow => "Workflow",
                Level::Changed => "Review what changed",
            }
            .into()
        }),
    }
}

pub(super) fn workflow_actions(step: &orchard_packs::Step) -> Vec<ActionRow> {
    let mut rules = store::TaskLimits::default();
    rules.workflow = step
        .ask_me
        .iter()
        .map(|a| format!("{a}:{}", step.name))
        .collect();
    Action::TASK
        .into_iter()
        .map(|a| row(&step.name, a, &rules))
        .collect()
}

pub(super) fn comparison<'a>(
    rules: &store::TaskLimits,
    steps: impl Iterator<Item = &'a str>,
) -> ActionComparison {
    let mut rows = vec![];
    for step in steps {
        for action in [Action::Start, Action::Accept] {
            rows.push(row(step, action, rules));
        }
    }
    for action in Action::TASK.into_iter().skip(2) {
        rows.push(row("This task", action, rules));
    }
    ActionComparison {
        rows,
        shown: rules.shown.clone(),
        changed: rules.changed.clone(),
    }
}

#[derive(Default)]
pub(super) struct Grants {
    sources: BTreeMap<Action, Vec<&'static str>>,
    unchecked: BTreeMap<Action, BTreeSet<String>>,
    asks: BTreeMap<Action, BTreeSet<String>>,
    opens_ready: bool,
    repairs: BTreeSet<(String, i64)>,
    reviews: BTreeSet<store::ReviewAction>,
}

impl Grants {
    pub(super) fn repair(&mut self, phase: &str, generation: i64) {
        self.repairs.insert((phase.to_owned(), generation));
    }

    fn record(&mut self, action: Action, who: Who, source: &'static str) {
        let name = match who {
            Who::Owner => return,
            Who::ByItself => source,
            Who::Lead => "Lead",
            Who::Worker => "Worker",
        };
        let names = self.sources.entry(action).or_default();
        if !names.contains(&name) {
            names.push(name);
        }
    }

    pub(super) fn unchecked_opening(&mut self) {
        for action in [Action::Open, Action::Push] {
            self.unchecked
                .entry(action)
                .or_default()
                .insert("a new pull request".into());
        }
    }

    pub(super) fn unchecked_following(&mut self, name: &str) {
        let mut unknown = |action| {
            self.unchecked
                .entry(action)
                .or_default()
                .insert("a new pull request".into());
        };
        if let Some(action) = Action::TASK.into_iter().find(|a| a.name() == name) {
            unknown(action);
        } else {
            unknown(Action::Comment);
            unknown(Action::Change);
        }
    }

    pub(super) fn opening(&mut self, who: Who, design: bool, draft: bool) {
        let source = if design {
            "Approved design"
        } else {
            "Project rule"
        };
        self.opens_ready = !draft;
        for action in [Action::Push, Action::Open] {
            self.record(action, who, source);
        }
    }

    pub(super) fn linked(
        &mut self,
        task: &str,
        there: &store::ArtifactView,
        kind: Option<&store::OfKind>,
        rules: &store::ApprovalRules,
    ) {
        use store::RuleOutcome::OnCard;
        self.reviews.extend(
            rules
                .reviews
                .iter()
                .filter(|r| r.task == task && r.armed)
                .map(|r| r.action),
        );
        let target = super::rollouts::quoted(&there.title);
        let mut unknown = |action| {
            self.unchecked
                .entry(action)
                .or_default()
                .insert(target.clone());
        };
        let mut grants = Vec::new();
        for row in rules.stored.iter().filter(|row| row.task == task) {
            match rules.resolve(row, there) {
                OnCard(None) => {
                    if let Some(action) = Action::TASK.into_iter().find(|a| a.name() == row.action)
                    {
                        unknown(action);
                    } else if kind.is_some_and(|k| k.share.is_some())
                        || there.kind == "orchard/flag-file"
                    {
                        unknown(Action::Flag);
                    } else {
                        unknown(Action::Comment);
                        unknown(Action::Change);
                    }
                }
                OnCard(Some(rule)) => {
                    if let Some(kind) = kind {
                        grants.push((&rule.rule, rule.actions_without_owner(kind)));
                    }
                }
                _ => {}
            }
        }
        if let Some(kind) = kind {
            grants.extend(
                rules
                    .effective
                    .iter()
                    .filter(|r| r.task == task && r.rule.choice.who != Who::ByItself)
                    .map(|r| (&r.rule, r.actions_without_owner(kind))),
            );
            self.artifact(&target, &there.kind, kind, grants.into_iter());
        }
    }

    pub(super) fn artifact<'a>(
        &mut self,
        target: &str,
        name: &str,
        kind: &store::OfKind,
        rules: impl Iterator<Item = (&'a store::RuleView, Vec<Action>)>,
    ) {
        let mut asks: BTreeSet<_> = kind
            .task_actions(name)
            .filter(|a| {
                matches!(
                    a,
                    Action::Comment | Action::Change | Action::Answer | Action::Merge
                )
            })
            .collect();
        for (rule, actions) in rules {
            let source = if rule.number == 0 {
                "Artifact type"
            } else if rule.artifact.is_some() {
                "Artifact rule"
            } else if rule.task.is_some() {
                "Task rule"
            } else {
                "Project rule"
            };
            for action in actions {
                asks.remove(&action);
                self.record(action, rule.choice.who, source);
            }
        }
        for action in asks {
            if !self
                .unchecked
                .get(&action)
                .is_some_and(|targets| targets.contains(target))
            {
                self.asks.entry(action).or_default().insert(target.into());
            }
        }
    }

    fn source(&self, action: Action) -> Option<String> {
        let mut source = self.sources.get(&action)?.join(", ");
        for (words, targets) in [
            (" · Ask me for ", self.asks.get(&action)),
            (" · Can't tell for ", self.unchecked.get(&action)),
        ] {
            if let Some(targets) = targets {
                source.push_str(words);
                source.push_str(
                    &targets
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            }
        }
        Some(source)
    }

    pub(super) fn schedule(&mut self, source: &'static str) {
        self.record(Action::Flag, Who::ByItself, source);
    }
}

pub(super) fn on_task(
    rules: &store::TaskLimits,
    flow: &orchard_packs::Workflow,
    task: &Task,
    grants: Grants,
) -> ActionComparison {
    let mut limits = comparison(rules, flow.steps.iter().map(|s| s.name.as_str()));
    for row in &mut limits.rows {
        if task.design.publication.is_none() || row.source.is_some() {
            continue;
        }
        let phases = || task.phase_details.iter().filter(|p| p.name == row.step);
        let source = match Action::TASK.into_iter().find(|a| a.name() == row.action) {
            Some(Action::Start) => task
                .starts_itself
                .as_ref()
                .filter(|s| s.holds && phases().any(|p| s.phase_ids.contains(&p.id)))
                .map(|_| "Approval".into()),
            Some(Action::Accept) => phases().find_map(|p| {
                if p.run
                    .as_ref()
                    .is_some_and(|run| grants.repairs.contains(&(p.id.clone(), run.generation)))
                {
                    return None;
                }
                let key = if task.changes.is_some() {
                    &p.id
                } else {
                    &p.name
                };
                accepted_by(
                    key,
                    p.lead_accepts_if.is_some(),
                    task.checks_choice,
                    task.checks_under.as_deref(),
                )
                .map(String::from)
            }),
            Some(action) => {
                if action == Action::Open && grants.opens_ready {
                    row.title = action.title().into();
                }
                grants.source(action)
            }
            None => None,
        };
        row.task = if source.is_some() {
            "By itself"
        } else if grants.unchecked.keys().any(|a| a.name() == row.action) {
            "Can't tell"
        } else {
            "Ask me"
        }
        .into();
        row.source = source;
    }
    use store::ReviewAction::*;
    let builder = task
        .drafts
        .as_ref()
        .and_then(|d| d.reviews.as_ref())
        .and_then(|right| task.phase_details.iter().find(|p| p.id == right.phase_id))
        .map(|p| p.name.as_str())
        .or_else(|| {
            flow.steps
                .iter()
                .rev()
                .find(|p| !p.read_only && p.designs != Some(true))
                .map(|p| p.name.as_str())
        })
        .unwrap_or("This task");
    for (review, guard) in [
        (Read, Action::Start),
        (Reply, Action::Answer),
        (Repair, Action::Start),
    ] {
        let (action, title) = super::behind::review_name(review);
        let mut one = row(
            if guard == Action::Start {
                builder
            } else {
                "This task"
            },
            guard,
            rules,
        );
        one.action = action.into();
        one.title = title.into();
        if one.source.is_none() {
            one.task = if task.design.publication.is_none() {
                "If approved"
            } else if grants.reviews.contains(&review) {
                one.source = Some("Approved design".into());
                "By itself"
            } else {
                "Ask me"
            }
            .into();
        }
        limits.rows.push(one);
    }
    limits
}

fn accepted_by(
    key: &str,
    lead: bool,
    checked: Option<bool>,
    checks: Option<&[String]>,
) -> Option<&'static str> {
    let names = |steps: &[String]| steps.iter().any(|name| name == key);
    if lead {
        Some("Lead")
    } else {
        (checked == Some(true) && checks.is_some_and(names)).then_some("Checks")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_limit_stops_the_send_and_the_workflow_keeps_just_the_choice() {
        for selected in [Action::Open, Action::Push] {
            let mut rules = store::TaskLimits::default();
            rules.workflow.push(format!("{}:Build", selected.name()));
            for action in [Action::Open, Action::Push] {
                let shown = row("Build", action, &rules);
                assert_eq!(shown.task, "Ask me");
                assert_eq!(shown.workflow == "Ask me", action == selected);
            }
        }
    }

    #[test]
    fn an_available_check_alone_never_accepts_a_step() {
        let steps = ["Build".to_owned()];
        for checked in [None, Some(false), Some(true)] {
            assert_eq!(
                accepted_by(&steps[0], false, checked, Some(&steps)),
                (checked == Some(true)).then_some("Checks")
            );
            assert_eq!(accepted_by("Review", false, checked, Some(&steps)), None);
        }
        assert_eq!(accepted_by(&steps[0], true, None, None), Some("Lead"));
    }
}
